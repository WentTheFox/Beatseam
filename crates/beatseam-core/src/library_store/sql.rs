//! The library store as SQL, shared by every SQLite there is: `rusqlite` natively and SQLite-wasm in the browser. A platform
//! only says how to run one statement ([`SqlDriver`]); the schema, the queries and the row formats are here.

use serde_json::{Value, json};

use super::types::{AnalysisResult, LibraryStore, LoopMode, LyricsScope, OpenedPlaylist, PlaybackState, PlaylistRecord, StoreError, TrackRecord};
use crate::metadata::{CoverArtBytes, TrackMetadata, encode_base64};

/// The schema version this build writes (`PRAGMA user_version`). A database written by a newer build is refused rather than
/// silently misread.
const SCHEMA_VERSION: i64 = 1;

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS tracks (
    file_id TEXT PRIMARY KEY, root_id TEXT NOT NULL, relative_path TEXT NOT NULL,
    size_bytes INTEGER NOT NULL, last_modified_ms REAL NOT NULL, missing INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS tracks_by_root ON tracks (root_id);
CREATE TABLE IF NOT EXISTS playlists (
    id TEXT PRIMARY KEY, root_id TEXT NOT NULL, file_id TEXT NOT NULL, name TEXT NOT NULL, track_file_ids TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS playlists_by_root ON playlists (root_id);
CREATE TABLE IF NOT EXISTS analysis (
    file_id TEXT PRIMARY KEY, normalization_gain REAL NOT NULL, analyzed_at_ms REAL NOT NULL,
    size_bytes INTEGER NOT NULL, last_modified_ms REAL NOT NULL, algorithm_version INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS metadata (
    file_id TEXT PRIMARY KEY, title TEXT, artists TEXT NOT NULL, album TEXT, duration_seconds REAL,
    size_bytes INTEGER NOT NULL, last_modified_ms REAL NOT NULL, parser_version INTEGER NOT NULL, content_hash TEXT
);
CREATE TABLE IF NOT EXISTS cover_art (file_id TEXT PRIMARY KEY, mime_type TEXT NOT NULL, data BLOB NOT NULL);
CREATE TABLE IF NOT EXISTS playback_state (id INTEGER PRIMARY KEY CHECK (id = 1), json TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS lyrics_scopes (root_id TEXT NOT NULL, relative_path TEXT NOT NULL, PRIMARY KEY (root_id, relative_path));
CREATE TABLE IF NOT EXISTS lyrics_assignments (file_id TEXT PRIMARY KEY, lrc_file_id TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
";

/// A value bound to a statement or read from a row.
#[derive(Clone, Debug, PartialEq)]
pub enum SqlValue {
    Null,
    Integer(i64),
    Real(f64),
    Text(String),
    Blob(Vec<u8>),
}

impl From<&str> for SqlValue {
    fn from(value: &str) -> Self {
        Self::Text(value.to_owned())
    }
}
impl From<String> for SqlValue {
    fn from(value: String) -> Self {
        Self::Text(value)
    }
}
impl From<i64> for SqlValue {
    fn from(value: i64) -> Self {
        Self::Integer(value)
    }
}
impl From<f64> for SqlValue {
    fn from(value: f64) -> Self {
        Self::Real(value)
    }
}
impl<T: Into<SqlValue>> From<Option<T>> for SqlValue {
    fn from(value: Option<T>) -> Self {
        value.map_or(Self::Null, Into::into)
    }
}

/// One SQLite connection. Every implementation of this is a [`LibraryStore`].
pub trait SqlDriver {
    /// Runs one statement and returns the rows it produced.
    fn run(&self, sql: &'static str, params: Vec<SqlValue>) -> impl Future<Output = Result<Vec<Vec<SqlValue>>, StoreError>>;
}

macro_rules! params {
    ($($value:expr),* $(,)?) => { vec![$(SqlValue::from($value)),*] };
}

/// Creates the tables of a new database, or refuses one from a newer build. Safe to run again after being interrupted.
pub async fn prepare_schema<D: SqlDriver>(driver: &D) -> Result<(), StoreError> {
    let rows = driver.run("PRAGMA user_version", Vec::new()).await?;
    match rows.first().map_or(0, |row| integer(row, 0)) {
        0 => {
            for statement in SCHEMA.split(';').map(str::trim).filter(|s| !s.is_empty()) {
                driver.run(statement, Vec::new()).await?;
            }
            driver.run("PRAGMA user_version = 1", Vec::new()).await?;
            Ok(())
        }
        SCHEMA_VERSION => Ok(()),
        newer => Err(StoreError(format!(
            "This library database was written by a newer version of Beatseam (schema {newer}); this version understands schema {SCHEMA_VERSION}."
        ))),
    }
}

// SQLite types values, not columns, and JavaScript has one kind of number: either numeric kind reads as either.
fn integer(row: &[SqlValue], column: usize) -> i64 {
    match row.get(column) {
        Some(SqlValue::Integer(v)) => *v,
        Some(SqlValue::Real(v)) => *v as i64,
        _ => 0,
    }
}

fn optional_real(row: &[SqlValue], column: usize) -> Option<f64> {
    match row.get(column) {
        Some(SqlValue::Integer(v)) => Some(*v as f64),
        Some(SqlValue::Real(v)) => Some(*v),
        _ => None,
    }
}

fn real(row: &[SqlValue], column: usize) -> f64 {
    optional_real(row, column).unwrap_or_default()
}

fn optional_text(row: &[SqlValue], column: usize) -> Option<String> {
    match row.get(column) {
        Some(SqlValue::Text(v)) => Some(v.clone()),
        _ => None,
    }
}

fn text(row: &[SqlValue], column: usize) -> String {
    optional_text(row, column).unwrap_or_default()
}

fn strings(json: &str) -> Vec<String> {
    match serde_json::from_str::<Value>(json) {
        Ok(Value::Array(items)) => items.into_iter().filter_map(|v| v.as_str().map(str::to_owned)).collect(),
        _ => Vec::new(),
    }
}

fn string_array(items: &[String]) -> String {
    Value::Array(items.iter().cloned().map(Value::String).collect()).to_string()
}

fn track_from(row: &[SqlValue]) -> TrackRecord {
    TrackRecord {
        file_id: text(row, 0),
        root_id: text(row, 1),
        relative_path: text(row, 2),
        size_bytes: integer(row, 3) as u64,
        last_modified_ms: real(row, 4),
        missing: integer(row, 5) != 0,
    }
}

fn playlist_from(row: &[SqlValue]) -> PlaylistRecord {
    PlaylistRecord { id: text(row, 0), root_id: text(row, 1), file_id: text(row, 2), name: text(row, 3), track_file_ids: strings(&text(row, 4)) }
}

fn encode_playback_state(state: &PlaybackState) -> String {
    let opened = match &state.opened_playlist_id {
        OpenedPlaylist::Unset => json!({"kind": "unset"}),
        OpenedPlaylist::Library => json!({"kind": "library"}),
        OpenedPlaylist::Playlist(id) => json!({"kind": "playlist", "id": id}),
    };
    json!({
        "playlistId": state.playlist_id,
        "currentTrackFileId": state.current_track_file_id,
        "rootId": state.root_id,
        "openedPlaylistId": opened,
        "openedRootId": state.opened_root_id,
        "positionSeconds": state.position_seconds,
        "loopMode": match state.loop_mode { LoopMode::Off => "off", LoopMode::All => "all", LoopMode::One => "one" },
        "shuffleEnabled": state.shuffle_enabled,
        "shuffleOrder": state.shuffle_order,
        "volume": state.volume,
        "nowPlayingOpen": state.now_playing_open,
    })
    .to_string()
}

/// Reads a saved state, tolerating missing fields (an older build's) and unknown ones (a newer build's).
fn decode_playback_state(text: &str) -> Option<PlaybackState> {
    let v: Value = serde_json::from_str(text).ok()?;
    let string = |key: &str| v.get(key).and_then(Value::as_str).map(str::to_owned);
    Some(PlaybackState {
        playlist_id: string("playlistId"),
        current_track_file_id: string("currentTrackFileId"),
        root_id: string("rootId"),
        opened_playlist_id: match v.get("openedPlaylistId") {
            Some(Value::Object(o)) => match o.get("kind").and_then(Value::as_str) {
                Some("library") => OpenedPlaylist::Library,
                Some("playlist") => o.get("id").and_then(Value::as_str).map_or(OpenedPlaylist::Unset, |id| OpenedPlaylist::Playlist(id.to_owned())),
                _ => OpenedPlaylist::Unset,
            },
            _ => OpenedPlaylist::Unset,
        },
        opened_root_id: string("openedRootId"),
        position_seconds: v.get("positionSeconds").and_then(Value::as_f64).unwrap_or(0.0),
        loop_mode: match v.get("loopMode").and_then(Value::as_str) {
            Some("all") => LoopMode::All,
            Some("one") => LoopMode::One,
            _ => LoopMode::Off,
        },
        shuffle_enabled: v.get("shuffleEnabled").and_then(Value::as_bool).unwrap_or(false),
        shuffle_order: v.get("shuffleOrder").and_then(Value::as_array).map(|a| a.iter().filter_map(|i| i.as_str().map(str::to_owned)).collect()),
        volume: v.get("volume").and_then(Value::as_f64).unwrap_or(0.25),
        now_playing_open: v.get("nowPlayingOpen").and_then(Value::as_bool).unwrap_or(false),
    })
}

impl<D: SqlDriver> LibraryStore for D {
    async fn upsert_track(&self, track: TrackRecord) -> Result<(), StoreError> {
        self.run(
            "INSERT INTO tracks (file_id, root_id, relative_path, size_bytes, last_modified_ms, missing) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(file_id) DO UPDATE SET root_id = ?2, relative_path = ?3, size_bytes = ?4, last_modified_ms = ?5, missing = ?6",
            params![track.file_id, track.root_id, track.relative_path, track.size_bytes as i64, track.last_modified_ms, track.missing as i64],
        )
        .await
        .map(drop)
    }

    async fn delete_track(&self, file_id: &str) -> Result<(), StoreError> {
        self.run("DELETE FROM tracks WHERE file_id = ?1", params![file_id]).await.map(drop)
    }

    async fn upsert_playlist(&self, playlist: PlaylistRecord) -> Result<(), StoreError> {
        let ids = string_array(&playlist.track_file_ids);
        self.run(
            "INSERT INTO playlists (id, root_id, file_id, name, track_file_ids) VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(id) DO UPDATE SET root_id = ?2, file_id = ?3, name = ?4, track_file_ids = ?5",
            params![playlist.id, playlist.root_id, playlist.file_id, playlist.name, ids],
        )
        .await
        .map(drop)
    }

    async fn delete_playlist(&self, id: &str) -> Result<(), StoreError> {
        self.run("DELETE FROM playlists WHERE id = ?1", params![id]).await.map(drop)
    }

    async fn list_tracks(&self, root_id: &str) -> Result<Vec<TrackRecord>, StoreError> {
        let rows = self
            .run(
                "SELECT file_id, root_id, relative_path, size_bytes, last_modified_ms, missing FROM tracks WHERE root_id = ?1 ORDER BY rowid",
                params![root_id],
            )
            .await?;
        Ok(rows.iter().map(|row| track_from(row)).collect())
    }

    async fn list_playlists(&self, root_id: &str) -> Result<Vec<PlaylistRecord>, StoreError> {
        let rows = self.run("SELECT id, root_id, file_id, name, track_file_ids FROM playlists WHERE root_id = ?1 ORDER BY rowid", params![root_id]).await?;
        Ok(rows.iter().map(|row| playlist_from(row)).collect())
    }

    async fn list_all_tracks(&self) -> Result<Vec<TrackRecord>, StoreError> {
        let rows = self.run("SELECT file_id, root_id, relative_path, size_bytes, last_modified_ms, missing FROM tracks ORDER BY rowid", Vec::new()).await?;
        Ok(rows.iter().map(|row| track_from(row)).collect())
    }

    async fn list_all_playlists(&self) -> Result<Vec<PlaylistRecord>, StoreError> {
        let rows = self.run("SELECT id, root_id, file_id, name, track_file_ids FROM playlists ORDER BY rowid", Vec::new()).await?;
        Ok(rows.iter().map(|row| playlist_from(row)).collect())
    }

    async fn get_analysis(&self, file_id: &str) -> Result<Option<AnalysisResult>, StoreError> {
        let rows = self
            .run(
                "SELECT file_id, normalization_gain, analyzed_at_ms, size_bytes, last_modified_ms, algorithm_version FROM analysis WHERE file_id = ?1",
                params![file_id],
            )
            .await?;
        Ok(rows.first().map(|row| AnalysisResult {
            file_id: text(row, 0),
            normalization_gain: real(row, 1),
            analyzed_at_ms: real(row, 2),
            size_bytes: integer(row, 3) as u64,
            last_modified_ms: real(row, 4),
            algorithm_version: integer(row, 5) as u32,
        }))
    }

    async fn put_analysis(&self, r: AnalysisResult) -> Result<(), StoreError> {
        self.run(
            "INSERT OR REPLACE INTO analysis (file_id, normalization_gain, analyzed_at_ms, size_bytes, last_modified_ms, algorithm_version) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![r.file_id, r.normalization_gain, r.analyzed_at_ms, r.size_bytes as i64, r.last_modified_ms, r.algorithm_version as i64],
        )
        .await
        .map(drop)
    }

    async fn get_metadata(&self, file_id: &str) -> Result<Option<TrackMetadata>, StoreError> {
        let rows = self
            .run(
                "SELECT file_id, title, artists, album, duration_seconds, size_bytes, last_modified_ms, parser_version, content_hash FROM metadata WHERE file_id = ?1",
                params![file_id],
            )
            .await?;
        Ok(rows.first().map(|row| TrackMetadata {
            file_id: text(row, 0),
            title: optional_text(row, 1),
            artists: strings(&text(row, 2)),
            album: optional_text(row, 3),
            duration_seconds: optional_real(row, 4),
            size_bytes: integer(row, 5) as u64,
            last_modified_ms: real(row, 6),
            parser_version: integer(row, 7) as u32,
            content_hash: optional_text(row, 8),
        }))
    }

    async fn put_metadata(&self, m: TrackMetadata) -> Result<(), StoreError> {
        let artists = string_array(&m.artists);
        self.run(
            "INSERT OR REPLACE INTO metadata (file_id, title, artists, album, duration_seconds, size_bytes, last_modified_ms, parser_version, content_hash) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![m.file_id, m.title, artists, m.album, m.duration_seconds, m.size_bytes as i64, m.last_modified_ms, m.parser_version as i64, m.content_hash],
        )
        .await
        .map(drop)
    }

    async fn get_cover_art(&self, file_id: &str) -> Result<Option<String>, StoreError> {
        let rows = self.run("SELECT mime_type, data FROM cover_art WHERE file_id = ?1", params![file_id]).await?;
        Ok(rows.first().and_then(|row| match row.get(1) {
            Some(SqlValue::Blob(data)) => Some(format!("data:{};base64,{}", text(row, 0), encode_base64(data))),
            _ => None,
        }))
    }

    async fn put_cover_art(&self, file_id: &str, art: Option<CoverArtBytes>) -> Result<(), StoreError> {
        match art {
            Some(art) => {
                self.run(
                    "INSERT OR REPLACE INTO cover_art (file_id, mime_type, data) VALUES (?1, ?2, ?3)",
                    vec![file_id.into(), art.mime_type.into(), SqlValue::Blob(art.data)],
                )
                .await
            }
            None => self.run("DELETE FROM cover_art WHERE file_id = ?1", params![file_id]).await,
        }
        .map(drop)
    }

    async fn get_playback_state(&self) -> Result<Option<PlaybackState>, StoreError> {
        let rows = self.run("SELECT json FROM playback_state WHERE id = 1", Vec::new()).await?;
        Ok(rows.first().and_then(|row| decode_playback_state(&text(row, 0))))
    }

    async fn put_playback_state(&self, state: PlaybackState) -> Result<(), StoreError> {
        let json = encode_playback_state(&state);
        self.run("INSERT OR REPLACE INTO playback_state (id, json) VALUES (1, ?1)", params![json]).await.map(drop)
    }

    async fn get_lyrics_scopes(&self) -> Result<Vec<LyricsScope>, StoreError> {
        let rows = self.run("SELECT root_id, relative_path FROM lyrics_scopes ORDER BY rowid", Vec::new()).await?;
        Ok(rows.iter().map(|row| LyricsScope { root_id: text(row, 0), relative_path: text(row, 1) }).collect())
    }

    async fn add_lyrics_scope(&self, scope: LyricsScope) -> Result<(), StoreError> {
        self.run("INSERT OR IGNORE INTO lyrics_scopes (root_id, relative_path) VALUES (?1, ?2)", params![scope.root_id, scope.relative_path]).await.map(drop)
    }

    async fn remove_lyrics_scope(&self, root_id: &str, relative_path: &str) -> Result<(), StoreError> {
        self.run("DELETE FROM lyrics_scopes WHERE root_id = ?1 AND relative_path = ?2", params![root_id, relative_path]).await.map(drop)
    }

    async fn get_lyrics_assignment(&self, file_id: &str) -> Result<Option<String>, StoreError> {
        let rows = self.run("SELECT lrc_file_id FROM lyrics_assignments WHERE file_id = ?1", params![file_id]).await?;
        Ok(rows.first().and_then(|row| optional_text(row, 0)))
    }

    async fn put_lyrics_assignment(&self, file_id: &str, lrc_file_id: Option<String>) -> Result<(), StoreError> {
        match lrc_file_id {
            Some(lrc) => self.run("INSERT OR REPLACE INTO lyrics_assignments (file_id, lrc_file_id) VALUES (?1, ?2)", params![file_id, lrc]).await,
            None => self.run("DELETE FROM lyrics_assignments WHERE file_id = ?1", params![file_id]).await,
        }
        .map(drop)
    }

    async fn get_setting(&self, key: &str) -> Result<Option<String>, StoreError> {
        let rows = self.run("SELECT value FROM settings WHERE key = ?1", params![key]).await?;
        Ok(rows.first().and_then(|row| optional_text(row, 0)))
    }

    async fn put_setting(&self, key: &str, value: &str) -> Result<(), StoreError> {
        self.run("INSERT OR REPLACE INTO settings (key, value) VALUES (?1, ?2)", params![key, value]).await.map(drop)
    }
}
