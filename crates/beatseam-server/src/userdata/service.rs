use std::collections::{HashMap, HashSet};

use beatseam_api::mutations::{MutationDto, MutationResultDto, MutationStatus, MAX_PLAYBACK_STATE_BYTES, MAX_SETTING_VALUE_BYTES};
use beatseam_api::sync::{PlaybackStateDto, UserPlaylistDto, UserSettingDto};
use laravel::db;
use laravel::time::Timestamp;
use serde_json::{Map, Value};

use crate::auth::principal::ms;

const MAX_PLAYLISTS_PER_USER: i64 = 1000;
const MAX_SETTINGS_PER_USER: i64 = 500;

fn json_ids(ids: &[String]) -> String {
    serde_json::to_string(ids).unwrap_or_else(|_| "[]".to_owned())
}

// ---------------------------------------------------------------- reads for the sync feed

#[derive(db::FromRow)]
struct UserPlaylistRow {
    id: String,
    name: String,
    #[db(json)]
    track_file_ids: Option<Vec<String>>,
    updated_at: Timestamp,
}

impl UserPlaylistRow {
    fn into_dto(self) -> UserPlaylistDto {
        UserPlaylistDto {
            id: self.id,
            name: self.name,
            track_ids: self
                .track_file_ids
                .unwrap_or_default()
                .into_iter()
                .map(|id| beatseam_api::encode_track_key(&id))
                .collect(),
            updated_at_ms: ms(self.updated_at) as f64,
        }
    }
}

pub async fn get_playlists(user_id: &str, ids: &[String]) -> laravel::Result<HashMap<String, UserPlaylistDto>> {
    if ids.is_empty() {
        return Ok(HashMap::new());
    }
    let user_id = user_id.to_owned();
    let ids = ids.to_vec();
    let rows = db::query!(
        "SELECT id, name, array_to_json(track_file_ids) AS track_file_ids, updated_at
         FROM user_playlists
         WHERE owner_id = {user_id} AND id IN ({...ids})"
    )
    .select_as::<UserPlaylistRow>()
    .await?;
    Ok(rows.into_iter().map(|row| (row.id.clone(), row.into_dto())).collect())
}

pub async fn playlists_after(user_id: &str, after_id: Option<String>, limit: u32) -> laravel::Result<Vec<UserPlaylistDto>> {
    let user_id = user_id.to_owned();
    let after_id = after_id.filter(|value| !value.is_empty());
    let limit = i64::from(limit);
    let rows = db::query!(
        "SELECT id, name, array_to_json(track_file_ids) AS track_file_ids, updated_at
         FROM user_playlists
         WHERE owner_id = {user_id} AND ({after_id}::text IS NULL OR id > {after_id})
         ORDER BY id ASC LIMIT {limit}"
    )
    .select_as::<UserPlaylistRow>()
    .await?;
    Ok(rows.into_iter().map(UserPlaylistRow::into_dto).collect())
}

#[derive(db::FromRow)]
struct PlaybackStateRow {
    device_id: String,
    #[db(json)]
    state: Map<String, Value>,
    updated_at: Timestamp,
}

fn to_playback_state_dto(row: PlaybackStateRow) -> PlaybackStateDto {
    PlaybackStateDto {
        device_id: row.device_id,
        state: row.state,
        updated_at_ms: ms(row.updated_at) as f64,
    }
}

pub async fn get_playback_states(user_id: &str, device_ids: &[String]) -> laravel::Result<HashMap<String, PlaybackStateDto>> {
    if device_ids.is_empty() {
        return Ok(HashMap::new());
    }
    let user_id = user_id.to_owned();
    let device_ids = device_ids.to_vec();
    let rows = db::query!(
        "SELECT device_id, state, updated_at FROM playback_states
         WHERE user_id = {user_id} AND device_id IN ({...device_ids})"
    )
    .select_as::<PlaybackStateRow>()
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| (row.device_id.clone(), to_playback_state_dto(row)))
        .collect())
}

pub async fn playback_states_after(user_id: &str, after_device_id: Option<String>, limit: u32) -> laravel::Result<Vec<PlaybackStateDto>> {
    let user_id = user_id.to_owned();
    let after_device_id = after_device_id.filter(|value| !value.is_empty());
    let limit = i64::from(limit);
    let rows = db::query!(
        "SELECT device_id, state, updated_at FROM playback_states
         WHERE user_id = {user_id} AND ({after_device_id}::text IS NULL OR device_id > {after_device_id})
         ORDER BY device_id ASC LIMIT {limit}"
    )
    .select_as::<PlaybackStateRow>()
    .await?;
    Ok(rows.into_iter().map(to_playback_state_dto).collect())
}

#[derive(db::FromRow)]
struct SettingRow {
    key: String,
    value: String,
    updated_at: Timestamp,
}

impl SettingRow {
    fn into_dto(self) -> UserSettingDto {
        UserSettingDto {
            key: self.key,
            value: self.value,
            updated_at_ms: ms(self.updated_at) as f64,
        }
    }
}

pub async fn get_settings(user_id: &str, keys: &[String]) -> laravel::Result<HashMap<String, UserSettingDto>> {
    if keys.is_empty() {
        return Ok(HashMap::new());
    }
    let user_id = user_id.to_owned();
    let keys = keys.to_vec();
    let rows = db::query!(
        "SELECT key, value, updated_at FROM user_settings WHERE user_id = {user_id} AND key IN ({...keys})"
    )
    .select_as::<SettingRow>()
    .await?;
    Ok(rows.into_iter().map(|row| (row.key.clone(), row.into_dto())).collect())
}

pub async fn settings_after(user_id: &str, after_key: Option<String>, limit: u32) -> laravel::Result<Vec<UserSettingDto>> {
    let user_id = user_id.to_owned();
    let after_key = after_key.filter(|value| !value.is_empty());
    let limit = i64::from(limit);
    let rows = db::query!(
        "SELECT key, value, updated_at FROM user_settings
         WHERE user_id = {user_id} AND ({after_key}::text IS NULL OR key > {after_key})
         ORDER BY key ASC LIMIT {limit}"
    )
    .select_as::<SettingRow>()
    .await?;
    Ok(rows.into_iter().map(SettingRow::into_dto).collect())
}

// ---------------------------------------------------------------- offline mutations

pub async fn apply_mutations(user_id: &str, mutations: Vec<MutationDto>) -> laravel::Result<Vec<MutationResultDto>> {
    let mut results = Vec::with_capacity(mutations.len());
    for mutation in mutations {
        results.push(apply_one(user_id, mutation).await?);
    }
    Ok(results)
}

async fn apply_one(user_id: &str, mutation: MutationDto) -> laravel::Result<MutationResultDto> {
    let op_id = mutation.op_id().to_owned();
    db::transaction(async |_tx| {
        let op_id_for_insert = op_id.clone();
        let user_id_owned = user_id.to_owned();
        let inserted = db::query!(
            "INSERT INTO applied_mutations (op_id, user_id) VALUES ({op_id_for_insert}, {user_id_owned})
             ON CONFLICT (op_id) DO NOTHING"
        )
        .insert()
        .await?;
        if inserted.rows_affected() == 0 {
            let earlier_user: Option<String> =
                db::query!("SELECT user_id FROM applied_mutations WHERE op_id = {op_id_for_insert}")
                    .scalar::<String>()
                    .await?;
            if earlier_user.as_deref() != Some(user_id) {
                return Ok(MutationResultDto {
                    op_id,
                    status: MutationStatus::Rejected,
                    error: Some("Operation id already used".to_owned()),
                });
            }
            return Ok(MutationResultDto {
                op_id,
                status: MutationStatus::Duplicate,
                error: None,
            });
        }
        match run_mutation(user_id, &mutation).await? {
            Ok(()) => Ok(MutationResultDto {
                op_id,
                status: MutationStatus::Applied,
                error: None,
            }),
            Err(message) => {
                let op_id_for_delete = op_id.clone();
                let user_id_owned = user_id.to_owned();
                db::query!(
                    "DELETE FROM applied_mutations WHERE op_id = {op_id_for_delete} AND user_id = {user_id_owned}"
                )
                .delete()
                .await?;
                Ok(MutationResultDto {
                    op_id,
                    status: MutationStatus::Rejected,
                    error: Some(message),
                })
            }
        }
    })
    .await
}

type Rejection = Result<(), String>;

fn file_ids_of(track_keys: &[String]) -> Result<Vec<String>, String> {
    track_keys
        .iter()
        .map(|key| beatseam_api::decode_track_key(key).map_err(|_| "Malformed track id".to_owned()))
        .collect()
}

fn unique(ids: Vec<String>) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut out = Vec::with_capacity(ids.len());
    for id in ids {
        if seen.insert(id.clone()) {
            out.push(id);
        }
    }
    out
}

async fn lock_playlist(user_id: &str, id: &str) -> laravel::Result<Result<Vec<String>, String>> {
    #[derive(db::FromRow)]
    struct LockRow {
        #[db(json)]
        track_file_ids: Option<Vec<String>>,
    }
    let user_id = user_id.to_owned();
    let id = id.to_owned();
    let row = db::query!(
        "SELECT array_to_json(track_file_ids) AS track_file_ids
         FROM user_playlists WHERE id = {id} AND owner_id = {user_id} FOR UPDATE"
    )
    .select_one_as::<LockRow>()
    .await?;
    Ok(match row {
        Some(row) => Ok(row.track_file_ids.unwrap_or_default()),
        None => Err("No such playlist".to_owned()),
    })
}

async fn update_playlist_tracks(id: &str, ids: &[String]) -> laravel::Result<()> {
    let id = id.to_owned();
    let ids_json = json_ids(ids);
    db::query!(
        "UPDATE user_playlists SET track_file_ids = ARRAY(SELECT jsonb_array_elements_text({ids_json}::jsonb)),
           updated_at = now()
         WHERE id = {id}"
    )
    .update()
    .await?;
    Ok(())
}

async fn run_mutation(user_id: &str, mutation: &MutationDto) -> laravel::Result<Rejection> {
    match mutation {
        MutationDto::PlaylistCreate { id, name, track_ids, .. } => {
            #[derive(db::FromRow)]
            struct ExistingRow {
                owner_id: String,
            }
            let id_owned = id.clone();
            let existing = db::query!("SELECT owner_id FROM user_playlists WHERE id = {id_owned}")
                .select_one_as::<ExistingRow>()
                .await?;
            if let Some(existing) = existing {
                if existing.owner_id != user_id {
                    return Ok(Err("That playlist id is taken".to_owned()));
                }
                return Ok(Ok(()));
            }
            let file_ids = match file_ids_of(track_ids) {
                Ok(ids) => ids,
                Err(message) => return Ok(Err(message)),
            };
            let user_id_owned = user_id.to_owned();
            let count: i64 = db::query!("SELECT COUNT(*) AS count FROM user_playlists WHERE owner_id = {user_id_owned}")
                .scalar::<i64>()
                .await?
                .unwrap_or(0);
            if count >= MAX_PLAYLISTS_PER_USER {
                return Ok(Err("Too many playlists".to_owned()));
            }
            let name = name.clone();
            let ids_json = json_ids(&file_ids);
            db::query!(
                "INSERT INTO user_playlists (id, owner_id, name, track_file_ids, updated_at)
                 VALUES ({id_owned}, {user_id_owned}, {name},
                         ARRAY(SELECT jsonb_array_elements_text({ids_json}::jsonb)), now())"
            )
            .insert()
            .await?;
            Ok(Ok(()))
        }
        MutationDto::PlaylistRename { id, name, .. } => {
            let id_owned = id.clone();
            let user_id_owned = user_id.to_owned();
            let name = name.clone();
            let affected = db::query!(
                "UPDATE user_playlists SET name = {name}, updated_at = now() WHERE id = {id_owned} AND owner_id = {user_id_owned}"
            )
            .update()
            .await?;
            if affected == 0 {
                return Ok(Err("No such playlist".to_owned()));
            }
            Ok(Ok(()))
        }
        MutationDto::PlaylistDelete { id, .. } => {
            let id_owned = id.clone();
            let user_id_owned = user_id.to_owned();
            db::query!("DELETE FROM user_playlists WHERE id = {id_owned} AND owner_id = {user_id_owned}")
                .delete()
                .await?;
            Ok(Ok(()))
        }
        MutationDto::PlaylistAddTracks { id, track_ids, .. } => {
            let current = match lock_playlist(user_id, id).await? {
                Ok(current) => current,
                Err(message) => return Ok(Err(message)),
            };
            let requested = match file_ids_of(track_ids) {
                Ok(ids) => ids,
                Err(message) => return Ok(Err(message)),
            };
            let present: HashSet<&str> = current.iter().map(String::as_str).collect();
            let additions: Vec<String> = unique(requested)
                .into_iter()
                .filter(|id| !present.contains(id.as_str()))
                .collect();
            if !additions.is_empty() {
                let mut next = current;
                next.extend(additions);
                update_playlist_tracks(id, &next).await?;
            }
            Ok(Ok(()))
        }
        MutationDto::PlaylistRemoveTracks { id, track_ids, .. } => {
            let current = match lock_playlist(user_id, id).await? {
                Ok(current) => current,
                Err(message) => return Ok(Err(message)),
            };
            let removed: HashSet<String> = match file_ids_of(track_ids) {
                Ok(ids) => ids.into_iter().collect(),
                Err(message) => return Ok(Err(message)),
            };
            let remaining: Vec<String> = current
                .iter()
                .filter(|id| !removed.contains(id.as_str()))
                .cloned()
                .collect();
            if remaining.len() != current.len() {
                update_playlist_tracks(id, &remaining).await?;
            }
            Ok(Ok(()))
        }
        MutationDto::PlaylistSetTracks { id, track_ids, .. } => {
            if let Err(message) = lock_playlist(user_id, id).await? {
                return Ok(Err(message));
            }
            let file_ids = match file_ids_of(track_ids) {
                Ok(ids) => ids,
                Err(message) => return Ok(Err(message)),
            };
            update_playlist_tracks(id, &file_ids).await?;
            Ok(Ok(()))
        }
        MutationDto::PlaybackStateSet { device_id, state, .. } => {
            let serialized = serde_json::to_string(state).unwrap_or_else(|_| "{}".to_owned());
            if serialized.encode_utf16().count() > MAX_PLAYBACK_STATE_BYTES {
                return Ok(Err("Playback state too large".to_owned()));
            }
            let user_id_owned = user_id.to_owned();
            let device_id = device_id.clone();
            let state_value = Value::Object(state.clone());
            db::query!(
                "INSERT INTO playback_states (user_id, device_id, state, updated_at)
                 VALUES ({user_id_owned}, {device_id}, {state_value}, now())
                 ON CONFLICT (user_id, device_id) DO UPDATE SET state = EXCLUDED.state, updated_at = now()"
            )
            .insert()
            .await?;
            Ok(Ok(()))
        }
        MutationDto::SettingSet { key, value, .. } => {
            if value.len() > MAX_SETTING_VALUE_BYTES {
                return Ok(Err("Setting value too large".to_owned()));
            }
            let user_id_owned = user_id.to_owned();
            let key_owned = key.clone();
            let value = value.clone();
            let exists: Option<String> = db::query!(
                "SELECT key FROM user_settings WHERE user_id = {user_id_owned} AND key = {key_owned}"
            )
            .scalar::<String>()
            .await?;
            if exists.is_none() {
                let count: i64 = db::query!("SELECT COUNT(*) AS count FROM user_settings WHERE user_id = {user_id_owned}")
                    .scalar::<i64>()
                    .await?
                    .unwrap_or(0);
                if count >= MAX_SETTINGS_PER_USER {
                    return Ok(Err("Too many settings".to_owned()));
                }
            }
            db::query!(
                "INSERT INTO user_settings (user_id, key, value, updated_at)
                 VALUES ({user_id_owned}, {key_owned}, {value}, now())
                 ON CONFLICT (user_id, key) DO UPDATE SET value = EXCLUDED.value, updated_at = now()"
            )
            .insert()
            .await?;
            Ok(Ok(()))
        }
        MutationDto::SettingDelete { key, .. } => {
            let user_id_owned = user_id.to_owned();
            let key_owned = key.clone();
            db::query!("DELETE FROM user_settings WHERE user_id = {user_id_owned} AND key = {key_owned}")
                .delete()
                .await?;
            Ok(Ok(()))
        }
    }
}


