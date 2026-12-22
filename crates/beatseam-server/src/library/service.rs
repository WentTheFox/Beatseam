use std::sync::Arc;

use beatseam_api::{LyricsDto, LyricsSourceDto, Page, PlaylistDto, RootDto, TrackDto};
use beatseam_core::file_access::{CallOptions, FileAccess as _};
use beatseam_core::library_store::LibraryStore;
use beatseam_core::lyrics::{LyricLine, ParsedLyrics, format_lrc, parse_lrc};
use laravel::db;
use laravel::time::Timestamp;

use crate::api_error::ApiFailure;
use crate::auth::AuthGuard;
use crate::auth::principal::dt;
use crate::clock;
use crate::library::files::ServerFileAccess;
use crate::library::store::ServerStore;

pub struct LibraryState {
    pub files: Arc<ServerFileAccess>,
    pub store: Arc<ServerStore>,
}

impl LibraryState {
    pub fn new(files: ServerFileAccess, store: ServerStore) -> Self {
        Self {
            files: Arc::new(files),
            store: Arc::new(store),
        }
    }
}

impl ServerFileAccess {
    pub async fn absolute_path_for_id(&self, file_id: &str) -> Result<std::path::PathBuf, ApiFailure> {
        let Some((root_id, relative_path)) = file_id.split_once(':') else {
            return Err(ApiFailure::not_found("No such track"));
        };
        let file = beatseam_core::file_access::FileRef {
            id: file_id.to_owned(),
            name: relative_path.rsplit('/').next().unwrap_or(relative_path).to_owned(),
            relative_path: relative_path.to_owned(),
            size_bytes: 0,
            last_modified_ms: 0.0,
        };
        let _ = root_id;
        self.absolute_path_of(&file).await.map_err(|_| ApiFailure::not_found("No such track"))
    }
}

#[derive(db::FromRow)]
struct TrackDtoRow {
    file_id: String,
    root_id: String,
    relative_path: String,
    size_bytes: i64,
    last_modified_ms: f64,
    missing: bool,
    title: Option<String>,
    #[db(json)]
    artists: Option<Vec<String>>,
    album: Option<String>,
    duration_seconds: Option<f64>,
    content_hash: Option<String>,
    normalization_gain: Option<f64>,
    has_cover: bool,
    has_lyrics: bool,
}

impl TrackDtoRow {
    fn into_dto(self) -> TrackDto {
        TrackDto {
            id: beatseam_api::encode_track_key(&self.file_id),
            root_id: self.root_id,
            relative_path: self.relative_path,
            size_bytes: self.size_bytes.max(0) as u64,
            last_modified_ms: self.last_modified_ms,
            missing: self.missing,
            title: self.title,
            artists: self.artists.unwrap_or_default(),
            album: self.album,
            duration_seconds: self.duration_seconds,
            content_hash: self.content_hash,
            normalization_gain: self.normalization_gain,
            has_cover: self.has_cover,
            has_lyrics: self.has_lyrics,
        }
    }
}

fn like_pattern(q: &str) -> String {
    let mut pattern = String::with_capacity(q.len() + 2);
    pattern.push('%');
    for ch in q.chars() {
        if matches!(ch, '\\' | '%' | '_') {
            pattern.push('\\');
        }
        pattern.push(ch);
    }
    pattern.push('%');
    pattern
}

fn internal(error: impl std::fmt::Display) -> laravel::Error {
    ApiFailure::bad_request(error.to_string()).into()
}

pub async fn list_roots(state: &LibraryState) -> laravel::Result<Vec<RootDto>> {
    let roots = state.files.discover_roots().await.map_err(internal)?;
    Ok(roots
        .into_iter()
        .map(|root| RootDto {
            id: root.id,
            display_name: root.display_name,
            kind: match root.kind {
                beatseam_core::file_access::RootKind::Library => beatseam_api::RootKind::Library,
                beatseam_core::file_access::RootKind::Lyrics => beatseam_api::RootKind::Lyrics,
            },
        })
        .collect())
}

pub async fn list_tracks(state: &LibraryState, query: beatseam_api::ListTracksQuery) -> laravel::Result<Page<TrackDto>> {
    let _ = state;
    let limit = query.limit.unwrap_or(100);
    let fetch = i64::from(limit) + 1;
    let root_id = query.root_id.filter(|v| !v.is_empty());
    let cursor = query.cursor.filter(|v| !v.is_empty());
    let search = query.q.as_deref().map(like_pattern);
    let rows = db::query!(
        "SELECT t.file_id, t.root_id, t.relative_path, t.size_bytes, t.last_modified_ms, t.missing,
                m.title, array_to_json(m.artists) AS artists, m.album, m.duration_seconds, m.content_hash,
                a.normalization_gain,
                (c.file_id IS NOT NULL) AS has_cover,
                (l.lrc_file_id IS NOT NULL OR e.text IS NOT NULL) AS has_lyrics
         FROM tracks t
         LEFT JOIN track_metadata m ON m.file_id = t.file_id
         LEFT JOIN track_analysis a ON a.file_id = t.file_id
         LEFT JOIN cover_art c ON c.file_id = t.file_id
         LEFT JOIN lyrics_assignments l ON l.file_id = t.file_id
         LEFT JOIN embedded_lyrics e ON e.file_id = t.file_id
         WHERE ({root_id}::text IS NULL OR t.root_id = {root_id})
           AND ({cursor}::text IS NULL OR t.file_id > {cursor})
           AND ({search}::text IS NULL
                OR t.relative_path ILIKE {search}
                OR m.title ILIKE {search}
                OR m.album ILIKE {search}
                OR array_to_string(m.artists, ' ') ILIKE {search})
         ORDER BY t.file_id LIMIT {fetch}"
    )
    .select_as::<TrackDtoRow>()
    .await
    .map_err(internal)?;
    let has_more = rows.len() > limit as usize;
    let mut items: Vec<TrackDtoRow> = rows.into_iter().take(limit as usize).collect();
    let next_cursor = if has_more {
        items.last().map(|row| row.file_id.clone())
    } else {
        None
    };
    let items = items.drain(..).map(TrackDtoRow::into_dto).collect();
    Ok(Page { items, next_cursor })
}

pub async fn get_track(state: &LibraryState, file_id: &str) -> laravel::Result<Option<TrackDto>> {
    let _ = state;
    let file_id = file_id.to_owned();
    let row = db::query!(
        "SELECT t.file_id, t.root_id, t.relative_path, t.size_bytes, t.last_modified_ms, t.missing,
                m.title, array_to_json(m.artists) AS artists, m.album, m.duration_seconds, m.content_hash,
                a.normalization_gain,
                (c.file_id IS NOT NULL) AS has_cover,
                (l.lrc_file_id IS NOT NULL OR e.text IS NOT NULL) AS has_lyrics
         FROM tracks t
         LEFT JOIN track_metadata m ON m.file_id = t.file_id
         LEFT JOIN track_analysis a ON a.file_id = t.file_id
         LEFT JOIN cover_art c ON c.file_id = t.file_id
         LEFT JOIN lyrics_assignments l ON l.file_id = t.file_id
         LEFT JOIN embedded_lyrics e ON e.file_id = t.file_id
         WHERE t.file_id = {file_id} LIMIT 1"
    )
    .select_one_as::<TrackDtoRow>()
    .await
    .map_err(internal)?;
    Ok(row.map(TrackDtoRow::into_dto))
}

pub async fn get_tracks_by_file_ids(state: &LibraryState, file_ids: Vec<String>) -> laravel::Result<Vec<(String, TrackDto)>> {
    let _ = state;
    if file_ids.is_empty() {
        return Ok(Vec::new());
    }
    let rows = db::query!(
        "SELECT t.file_id, t.root_id, t.relative_path, t.size_bytes, t.last_modified_ms, t.missing,
                m.title, array_to_json(m.artists) AS artists, m.album, m.duration_seconds, m.content_hash,
                a.normalization_gain,
                (c.file_id IS NOT NULL) AS has_cover,
                (l.lrc_file_id IS NOT NULL OR e.text IS NOT NULL) AS has_lyrics
         FROM tracks t
         LEFT JOIN track_metadata m ON m.file_id = t.file_id
         LEFT JOIN track_analysis a ON a.file_id = t.file_id
         LEFT JOIN cover_art c ON c.file_id = t.file_id
         LEFT JOIN lyrics_assignments l ON l.file_id = t.file_id
         LEFT JOIN embedded_lyrics e ON e.file_id = t.file_id
         WHERE t.file_id IN ({...file_ids})"
    )
    .select_as::<TrackDtoRow>()
    .await
    .map_err(internal)?;
    Ok(rows
        .into_iter()
        .map(|row| (row.file_id.clone(), row.into_dto()))
        .collect())
}

#[derive(db::FromRow)]
struct PlaylistRow {
    id: String,
    root_id: String,
    name: String,
    #[db(json)]
    track_file_ids: Option<Vec<String>>,
}

impl PlaylistRow {
    fn into_dto(self) -> PlaylistDto {
        PlaylistDto {
            id: beatseam_api::encode_track_key(&self.id),
            root_id: self.root_id,
            name: self.name,
            track_ids: self
                .track_file_ids
                .unwrap_or_default()
                .into_iter()
                .map(|id| beatseam_api::encode_track_key(&id))
                .collect(),
        }
    }
}

pub async fn list_playlists(state: &LibraryState, root_id: Option<String>) -> laravel::Result<Vec<PlaylistDto>> {
    let _ = state;
    let root_id = root_id.filter(|value| !value.is_empty());
    let rows = db::query!(
        "SELECT id, root_id, name, array_to_json(track_file_ids) AS track_file_ids
         FROM playlists WHERE ({root_id}::text IS NULL OR root_id = {root_id}) ORDER BY id ASC"
    )
    .select_as::<PlaylistRow>()
    .await
    .map_err(internal)?;
    Ok(rows.into_iter().map(PlaylistRow::into_dto).collect())
}

pub async fn get_playlist(state: &LibraryState, playlist_id: &str) -> laravel::Result<Option<PlaylistDto>> {
    let _ = state;
    let id = playlist_id.to_owned();
    let row = db::query!(
        "SELECT id, root_id, name, array_to_json(track_file_ids) AS track_file_ids FROM playlists WHERE id = {id}"
    )
    .select_one_as::<PlaylistRow>()
    .await
    .map_err(internal)?;
    Ok(row.map(PlaylistRow::into_dto))
}

pub async fn get_playlists_by_ids(state: &LibraryState, ids: Vec<String>) -> laravel::Result<Vec<(String, PlaylistDto)>> {
    let _ = state;
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let rows = db::query!(
        "SELECT id, root_id, name, array_to_json(track_file_ids) AS track_file_ids
         FROM playlists WHERE id IN ({...ids}) ORDER BY id ASC"
    )
    .select_as::<PlaylistRow>()
    .await
    .map_err(internal)?;
    Ok(rows.into_iter().map(|row| (row.id.clone(), row.into_dto())).collect())
}

pub async fn playlists_after(state: &LibraryState, after_id: Option<String>, limit: u32) -> laravel::Result<Vec<(String, PlaylistDto)>> {
    let _ = state;
    let limit = i64::from(limit);
    let after_id = after_id.filter(|v| !v.is_empty());
    let rows = db::query!(
        "SELECT id, root_id, name, array_to_json(track_file_ids) AS track_file_ids
         FROM playlists WHERE ({after_id}::text IS NULL OR id > {after_id})
         ORDER BY id ASC LIMIT {limit}"
    )
    .select_as::<PlaylistRow>()
    .await
    .map_err(internal)?;
    Ok(rows.into_iter().map(|row| (row.id.clone(), row.into_dto())).collect())
}

#[derive(db::FromRow)]
struct AudioRow {
    file_id: String,
    relative_path: String,
    missing: bool,
}

pub async fn resolve_audio_path(state: &LibraryState, file_id: &str) -> laravel::Result<Option<std::path::PathBuf>> {
    let file_id_owned = file_id.to_owned();
    let row = db::query!("SELECT file_id, relative_path, missing FROM tracks WHERE file_id = {file_id_owned}")
        .select_one_as::<AudioRow>()
        .await
        .map_err(internal)?;
    let Some(row) = row.filter(|row| !row.missing) else {
        return Ok(None);
    };
    let name = row.relative_path.rsplit('/').next().unwrap_or(&row.relative_path).to_owned();
    let file = beatseam_core::file_access::FileRef {
        id: row.file_id,
        name,
        relative_path: row.relative_path,
        size_bytes: 0,
        last_modified_ms: 0.0,
    };
    match state.files.absolute_path_of(&file).await {
        Ok(path) => Ok(Some(path)),
        Err(_) => Ok(None),
    }
}

#[derive(db::FromRow)]
struct CoverRow {
    mime_type: String,
    data: Vec<u8>,
}

pub async fn get_cover(state: &LibraryState, file_id: &str) -> laravel::Result<Option<(String, Vec<u8>)>> {
    let _ = state;
    let file_id = file_id.to_owned();
    let row = db::query!("SELECT mime_type, data FROM cover_art WHERE file_id = {file_id}")
        .select_one_as::<CoverRow>()
        .await
        .map_err(internal)?;
    Ok(row.map(|row| (row.mime_type, row.data)))
}

fn parsed_to_dto(parsed: ParsedLyrics) -> LyricsDto {
    let mut tags = std::collections::BTreeMap::new();
    for (key, value) in parsed.tags.iter() {
        tags.insert(key.to_owned(), value.to_owned());
    }
    LyricsDto {
        synced: parsed.synced,
        tags,
        lines: parsed
            .lines
            .into_iter()
            .map(|line| beatseam_api::LyricLineDto {
                time_seconds: line.time_seconds,
                text: line.text,
                translation: line.translation,
            })
            .collect(),
    }
}

fn lyrics_loader(state: &LibraryState) -> beatseam_core::lyrics::LyricsLoader<ServerFileAccess, ServerStore> {
    beatseam_core::lyrics::LyricsLoader::new(state.files.clone(), state.store.clone(), || clock::now_ms().max(0) as u64)
}

pub async fn get_lyrics(state: &LibraryState, file_id: &str) -> laravel::Result<Option<LyricsDto>> {
    let scopes = state.store.get_lyrics_scopes().await.map_err(internal)?;
    if !scopes.is_empty() {
        let loader = lyrics_loader(state);
        let lyrics = loader.load_assigned_lyrics(&scopes, file_id).await.map_err(internal)?;
        if let Some(parsed) = lyrics {
            return Ok(Some(parsed_to_dto(parsed)));
        }
    }
    let file_id = file_id.to_owned();
    #[derive(db::FromRow)]
    struct EmbeddedRow {
        text: Option<String>,
    }
    let embedded = db::query!("SELECT text FROM embedded_lyrics WHERE file_id = {file_id}")
        .select_one_as::<EmbeddedRow>()
        .await
        .map_err(internal)?;
    let Some(text) = embedded.and_then(|row| row.text).filter(|text| !text.is_empty()) else {
        return Ok(None);
    };
    Ok(Some(parsed_to_dto(parse_lrc(&text))))
}

pub async fn report_lyrics(state: &LibraryState, file_id: &str, user_id: &str, reason: Option<String>) -> laravel::Result<()> {
    let _ = state;
    let file_id_owned = file_id.to_owned();
    #[derive(db::FromRow)]
    struct TrackPathRow {
        relative_path: String,
    }
    let track = db::query!("SELECT relative_path FROM tracks WHERE file_id = {file_id_owned}")
        .select_one_as::<TrackPathRow>()
        .await
        .map_err(internal)?;
    let Some(track) = track else {
        return Err(ApiFailure::not_found("No such track").into());
    };
    let relative_path = track.relative_path;
    let user_id = user_id.to_owned();
    let reason = reason.filter(|value| !value.is_empty());
    let created_at = dt(clock::now_ms());
    let id = crate::auth::crypto::tokens::uuid_v4();
    db::query!(
        "INSERT INTO lyrics_reports (id, file_id, relative_path, user_id, reason, created_at)
         VALUES ({id}, {file_id_owned}, {relative_path}, {user_id}, {reason}, {created_at})
         ON CONFLICT (user_id, file_id) DO UPDATE SET
           relative_path = EXCLUDED.relative_path, reason = EXCLUDED.reason, created_at = EXCLUDED.created_at"
    )
    .insert()
    .await
    .map_err(internal)?;
    Ok(())
}

#[derive(db::FromRow)]
struct ReportRow {
    id: String,
    file_id: String,
    relative_path: String,
    display_name: String,
    reason: Option<String>,
    created_at: Timestamp,
}

pub async fn list_lyrics_reports(state: &LibraryState) -> laravel::Result<Vec<beatseam_api::LyricsReportDto>> {
    let _ = state;
    let rows = db::query!(
        "SELECT r.id, r.file_id, r.relative_path, u.display_name, r.reason, r.created_at
         FROM lyrics_reports r JOIN users u ON u.id = r.user_id ORDER BY r.created_at DESC"
    )
    .select_as::<ReportRow>()
    .await
    .map_err(internal)?;
    Ok(rows
        .into_iter()
        .map(|row| beatseam_api::LyricsReportDto {
            id: row.id,
            track_id: beatseam_api::encode_track_key(&row.file_id),
            relative_path: row.relative_path,
            reported_by: row.display_name,
            reason: row.reason,
            created_at: row.created_at.to_string(),
        })
        .collect())
}

pub async fn resolve_lyrics_report(state: &LibraryState, id: &str) -> laravel::Result<()> {
    let _ = state;
    let id = id.to_owned();
    let affected = db::query!("DELETE FROM lyrics_reports WHERE id = {id}")
        .delete()
        .await
        .map_err(internal)?;
    if affected == 0 {
        return Err(ApiFailure::not_found("No such report").into());
    }
    Ok(())
}

async fn assert_track(_state: &LibraryState, file_id: &str) -> laravel::Result<()> {
    let file_id = file_id.to_owned();
    let present: Option<String> = db::query!("SELECT file_id FROM tracks WHERE file_id = {file_id}")
        .scalar::<String>()
        .await
        .map_err(internal)?;
    if present.is_none() {
        return Err(ApiFailure::not_found("No such track").into());
    }
    Ok(())
}

async fn lyrics_scopes(state: &LibraryState) -> laravel::Result<Vec<beatseam_core::library_store::LyricsScope>> {
    let scopes = state.store.get_lyrics_scopes().await.map_err(internal)?;
    if scopes.is_empty() {
        return Err(ApiFailure::conflict_code(
            "no_lyrics_folder",
            "This server has no lyrics folder (see BEATSEAM_LYRICS_ROOTS)",
        )
        .into());
    }
    Ok(scopes)
}

pub async fn lyrics_source(state: &LibraryState, file_id: &str) -> laravel::Result<LyricsSourceDto> {
    assert_track(state, file_id).await?;
    let scopes = lyrics_scopes(state).await?;
    let loader = lyrics_loader(state);
    let files = loader.get_lyrics_file_index(&scopes).await.map_err(internal)?;
    let assigned = state.store.get_lyrics_assignment(file_id).await.map_err(internal)?;
    Ok(LyricsSourceDto {
        assigned,
        candidates: files
            .into_iter()
            .map(|entry| beatseam_api::LyricsFileDto {
                id: entry.file.id,
                name: entry.file.name,
                relative_path: entry.file.relative_path,
                root_id: entry.root_id,
            })
            .collect(),
    })
}

pub async fn assign_lyrics(state: &LibraryState, file_id: &str, lrc_file_id: Option<String>) -> laravel::Result<()> {
    assert_track(state, file_id).await?;
    if let Some(lrc_file_id) = &lrc_file_id {
        let scopes = lyrics_scopes(state).await?;
        let loader = lyrics_loader(state);
        let files = loader.get_lyrics_file_index(&scopes).await.map_err(internal)?;
        if !files.iter().any(|entry| &entry.file.id == lrc_file_id) {
            return Err(ApiFailure::not_found("No such lyrics file").into());
        }
    }
    state
        .store
        .put_lyrics_assignment(file_id, lrc_file_id)
        .await
        .map_err(internal)?;
    Ok(())
}

pub async fn save_lyrics(
    state: &LibraryState,
    file_id: &str,
    lines: beatseam_api::LyricsSaveRequestDto,
) -> laravel::Result<()> {
    assert_track(state, file_id).await?;
    let scopes = lyrics_scopes(state).await?;
    let loader = lyrics_loader(state);
    let resolved = loader.resolve_assigned_lyrics_file(&scopes, file_id).await.map_err(internal)?;
    let Some((root_id, file)) = resolved else {
        return Err(ApiFailure::conflict_code(
            "no_lyrics_assigned",
            "This track has no lyrics file to save into; link one first",
        )
        .into());
    };
    let current = state
        .files
        .read_file_text(&file, CallOptions::default())
        .await
        .map_err(internal)?;
    let tags = parse_lrc(&current).tags;
    let lyric_lines: Vec<LyricLine> = lines
        .lines
        .into_iter()
        .map(|line| LyricLine::new(line.time_seconds, line.text))
        .collect();
    let contents = format_lrc(&lyric_lines, &tags);
    if let Err(error) = state.files.write_file_text(&root_id, &file.relative_path, &contents).await {
        if error.to_string() == "read-only" {
            return Err(ApiFailure::conflict_code(
                "lyrics_read_only",
                "The server's lyrics folder is read-only; mount it writable to edit lyrics",
            )
            .into());
        }
        return Err(internal(error));
    }
    Ok(())
}

pub fn admin_device_guard() -> AuthGuard {
    AuthGuard {
        public: false,
        allow_unenrolled: false,
        device_accessible: true,
        admin_only: true,
    }
}

pub fn device_guard() -> AuthGuard {
    AuthGuard {
        public: false,
        allow_unenrolled: false,
        device_accessible: true,
        admin_only: false,
    }
}
