use std::collections::HashMap;

use beatseam_api::encoding::{base64_url_decode, base64_url_encode};
use beatseam_api::sync::{
    PlaybackStateDto, SyncChangeDto, SyncChangesResponseDto, SyncSnapshotResponseDto, SyncTotalsDto, UserPlaylistDto,
    UserSettingDto,
};
use beatseam_api::{ListTracksQuery, RootDto};
use beatseam_core::library_store::LibraryStore as _;
use laravel::db;
use serde_json::Value;

use crate::api_error::ApiFailure;
use crate::library::service::{
    LibraryState, get_playlists_by_ids, get_tracks_by_file_ids, list_roots, list_tracks, playlists_after,
};

const PROVIDER_COUNT: usize = 5;
const FLOOR_SETTING: &str = "sync.floor";

fn internal(message: impl std::fmt::Display) -> laravel::Error {
    ApiFailure::bad_request(message.to_string()).into()
}

fn store_err(error: beatseam_core::library_store::StoreError) -> laravel::Error {
    ApiFailure::bad_request(error.to_string()).into()
}

async fn head() -> laravel::Result<i64> {
    let head: i64 = db::query!("SELECT COALESCE(MAX(rev), 0) AS head FROM changes")
        .scalar::<i64>()
        .await?
        .unwrap_or(0);
    Ok(head)
}

async fn floor(state: &LibraryState) -> laravel::Result<i64> {
    let raw = state
        .store
        .get_setting(FLOOR_SETTING)
        .await
        .map_err(store_err)?;
    Ok(raw.and_then(|value| value.parse::<i64>().ok()).unwrap_or(0))
}

fn tombstone(entity: &str, key: &str) -> Option<SyncChangeDto> {
    Some(match entity {
        "track" => SyncChangeDto::Track {
            id: beatseam_api::encode_track_key(key),
            track: None,
        },
        "playlist" => SyncChangeDto::Playlist {
            id: beatseam_api::encode_track_key(key),
            playlist: None,
        },
        "userPlaylist" => SyncChangeDto::UserPlaylist {
            id: key.to_owned(),
            user_playlist: None,
        },
        "playbackState" => SyncChangeDto::PlaybackState {
            id: key.to_owned(),
            playback_state: None,
        },
        "setting" => SyncChangeDto::Setting {
            id: key.to_owned(),
            setting: None,
        },
        _ => return None,
    })
}

async fn load_entities(
    entity: &str,
    keys: Vec<String>,
    user_id: &str,
    state: &LibraryState,
) -> laravel::Result<HashMap<String, SyncChangeDto>> {
    let mut loaded = HashMap::new();
    match entity {
        "track" => {
            for (key, track) in get_tracks_by_file_ids(state, keys).await? {
                loaded.insert(
                    key,
                    SyncChangeDto::Track {
                        id: track.id.clone(),
                        track: Some(track),
                    },
                );
            }
        }
        "playlist" => {
            for (key, playlist) in get_playlists_by_ids(state, keys).await? {
                loaded.insert(
                    key,
                    SyncChangeDto::Playlist {
                        id: playlist.id.clone(),
                        playlist: Some(playlist),
                    },
                );
            }
        }
        "userPlaylist" => {
            let playlists: HashMap<String, UserPlaylistDto> =
                crate::userdata::service::get_playlists(user_id, &keys).await?;
            for (key, playlist) in playlists {
                loaded.insert(
                    key.clone(),
                    SyncChangeDto::UserPlaylist {
                        id: key,
                        user_playlist: Some(playlist),
                    },
                );
            }
        }
        "playbackState" => {
            let states: HashMap<String, PlaybackStateDto> =
                crate::userdata::service::get_playback_states(user_id, &keys).await?;
            for (key, state_dto) in states {
                loaded.insert(
                    key.clone(),
                    SyncChangeDto::PlaybackState {
                        id: key,
                        playback_state: Some(state_dto),
                    },
                );
            }
        }
        "setting" => {
            let settings: HashMap<String, UserSettingDto> =
                crate::userdata::service::get_settings(user_id, &keys).await?;
            for (key, setting) in settings {
                loaded.insert(
                    key.clone(),
                    SyncChangeDto::Setting {
                        id: key,
                        setting: Some(setting),
                    },
                );
            }
        }
        _ => return Err(internal(format!("No sync provider for entity \"{entity}\""))),
    }
    Ok(loaded)
}

pub async fn changes_since(
    state: &LibraryState,
    since: i64,
    limit: u32,
    user_id: &str,
) -> laravel::Result<SyncChangesResponseDto> {
    let head = head().await?;
    let floor = floor(state).await?;
    if since < floor || since > head {
        return Err(ApiFailure::gone_code(
            "resync_required",
            "Your sync position is too old to continue from; fetch a snapshot",
        )
        .into());
    }
    let limit_i64 = i64::from(limit);
    let fetch = limit_i64 + 1;
    let user_id_owned = user_id.to_owned();
    #[derive(db::FromRow)]
    struct ChangeRow {
        entity: String,
        key: String,
        rev: i64,
    }
    let rows = db::query!(
        "SELECT entity, key, MAX(rev) AS rev FROM changes
         WHERE rev > {since} AND rev <= {head} AND (user_id IS NULL OR user_id = {user_id_owned})
         GROUP BY entity, key
         ORDER BY MAX(rev) ASC
         LIMIT {fetch}"
    )
    .select_as::<ChangeRow>()
    .await?;
    let has_more = rows.len() > limit as usize;
    let page: Vec<ChangeRow> = rows.into_iter().take(limit as usize).collect();

    let mut by_entity: HashMap<String, Vec<String>> = HashMap::new();
    for row in &page {
        by_entity
            .entry(row.entity.clone())
            .or_default()
            .push(row.key.clone());
    }
    let mut loaded: HashMap<String, HashMap<String, SyncChangeDto>> = HashMap::new();
    for (entity, keys) in by_entity {
        let entities = load_entities(&entity, keys, user_id, state).await?;
        loaded.insert(entity, entities);
    }
    let mut changes = Vec::with_capacity(page.len());
    for row in &page {
        let change = loaded
            .get(&row.entity)
            .and_then(|map| map.get(&row.key))
            .cloned()
            .or_else(|| tombstone(&row.entity, &row.key))
            .ok_or_else(|| internal(format!("No sync provider for entity \"{}\"", row.entity)))?;
        changes.push(change);
    }
    let cursor = if has_more {
        page.last().map(|row| row.rev).unwrap_or(head)
    } else {
        head
    };
    let roots = list_roots(state).await?;
    let tracks: i64 = db::query!("SELECT COUNT(*) AS count FROM tracks")
        .scalar::<i64>()
        .await?
        .unwrap_or(0);
    let playlists: i64 = db::query!("SELECT COUNT(*) AS count FROM playlists")
        .scalar::<i64>()
        .await?
        .unwrap_or(0);
    Ok(SyncChangesResponseDto {
        changes,
        cursor: cursor.to_string(),
        has_more,
        roots,
        totals: SyncTotalsDto {
            tracks: tracks.max(0) as u64,
            playlists: playlists.max(0) as u64,
        },
    })
}

fn encode_token(provider_index: usize, after_key: &Option<String>) -> String {
    let json = serde_json::to_string(&(provider_index, after_key)).unwrap_or_else(|_| "[0,null]".to_owned());
    base64_url_encode(json.as_bytes())
}

fn decode_token(token: &str) -> Result<(usize, Option<String>), ApiFailure> {
    let invalid = || {
        ApiFailure::gone_code(
            "resync_required",
            "That snapshot position is not valid; start the snapshot again",
        )
    };
    let bytes = base64_url_decode(token).map_err(|_| invalid())?;
    let text = String::from_utf8(bytes).map_err(|_| invalid())?;
    let value: Value = serde_json::from_str(&text).map_err(|_| invalid())?;
    let Value::Array(items) = value else {
        return Err(invalid());
    };
    if items.len() < 2 {
        return Err(invalid());
    }
    let index = items[0].as_i64().ok_or_else(invalid)?;
    if index < 0 || index as usize > PROVIDER_COUNT {
        return Err(invalid());
    }
    let after = match &items[1] {
        Value::String(text) => Some(text.clone()),
        Value::Null => None,
        _ => return Err(invalid()),
    };
    Ok((index as usize, after))
}

async fn provider_page(
    index: usize,
    after_key: Option<String>,
    limit: u32,
    user_id: &str,
    state: &LibraryState,
) -> laravel::Result<Vec<(String, SyncChangeDto)>> {
    match index {
        0 => {
            let page = list_tracks(
                state,
                ListTracksQuery {
                    root_id: None,
                    q: None,
                    cursor: after_key,
                    limit: Some(limit),
                },
            )
            .await?;
            let mut rows = Vec::with_capacity(page.items.len());
            for track in page.items {
                let key = beatseam_api::decode_track_key(&track.id).map_err(|_| internal("invalid track key"))?;
                let change = SyncChangeDto::Track {
                    id: track.id.clone(),
                    track: Some(track),
                };
                rows.push((key, change));
            }
            Ok(rows)
        }
        1 => {
            let rows = playlists_after(state, after_key, limit).await?;
            Ok(rows
                .into_iter()
                .map(|(key, playlist)| {
                    let change = SyncChangeDto::Playlist {
                        id: playlist.id.clone(),
                        playlist: Some(playlist),
                    };
                    (key, change)
                })
                .collect())
        }
        2 => {
            let rows = crate::userdata::service::playlists_after(user_id, after_key, limit).await?;
            Ok(rows
                .into_iter()
                .map(|playlist| {
                    let key = playlist.id.clone();
                    let change = SyncChangeDto::UserPlaylist {
                        id: playlist.id.clone(),
                        user_playlist: Some(playlist),
                    };
                    (key, change)
                })
                .collect())
        }
        3 => {
            let rows = crate::userdata::service::playback_states_after(user_id, after_key, limit).await?;
            Ok(rows
                .into_iter()
                .map(|state_dto| {
                    let key = state_dto.device_id.clone();
                    let change = SyncChangeDto::PlaybackState {
                        id: state_dto.device_id.clone(),
                        playback_state: Some(state_dto),
                    };
                    (key, change)
                })
                .collect())
        }
        _ => {
            let rows = crate::userdata::service::settings_after(user_id, after_key, limit).await?;
            Ok(rows
                .into_iter()
                .map(|setting| {
                    let key = setting.key.clone();
                    let change = SyncChangeDto::Setting {
                        id: setting.key.clone(),
                        setting: Some(setting),
                    };
                    (key, change)
                })
                .collect())
        }
    }
}

pub async fn snapshot(
    state: &LibraryState,
    after: Option<String>,
    limit: u32,
    user_id: &str,
) -> laravel::Result<SyncSnapshotResponseDto> {
    let cursor = head().await?.to_string();
    let (mut provider_index, mut after_key) = match after.as_deref() {
        Some(token) => decode_token(token)?,
        None => (0usize, None),
    };
    let mut entities = Vec::new();
    while provider_index < PROVIDER_COUNT && entities.len() < limit as usize {
        let remaining = limit - entities.len() as u32;
        let rows = provider_page(provider_index, after_key.clone(), remaining, user_id, state).await?;
        let fetched = rows.len();
        if let Some((last_key, _)) = rows.last() {
            after_key = Some(last_key.clone());
        }
        for (_, change) in rows {
            entities.push(change);
        }
        if fetched < remaining as usize {
            provider_index += 1;
            after_key = None;
        }
    }
    let next = if provider_index >= PROVIDER_COUNT {
        None
    } else {
        Some(encode_token(provider_index, &after_key))
    };
    let roots: Vec<RootDto> = list_roots(state).await?;
    Ok(SyncSnapshotResponseDto {
        entities,
        next,
        cursor,
        roots,
    })
}

pub async fn compact(state: &LibraryState) -> laravel::Result<u64> {
    let max: i64 = db::query!(
        "SELECT COALESCE(MAX(rev), 0) AS max FROM changes WHERE at < now() - interval '90 days'"
    )
    .scalar::<i64>()
    .await?
    .unwrap_or(0);
    if max <= 0 {
        return Ok(0);
    }
    state
        .store
        .put_setting(FLOOR_SETTING, &max.to_string())
        .await
        .map_err(store_err)?;
    let removed = db::query!("DELETE FROM changes WHERE rev <= {max}")
        .delete()
        .await?;
    Ok(removed)
}
