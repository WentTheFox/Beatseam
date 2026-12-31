//! The library store on SQLite (desktop and Android): `rusqlite` running the statements in `beatseam_core::library_store`.

use std::path::Path;
use std::sync::Mutex;

use beatseam_core::http::block_on;
#[cfg(test)]
use beatseam_core::library_store::{AnalysisResult, PlaybackState, PlaylistRecord, TrackRecord};
use beatseam_core::library_store::{SqlDriver, SqlValue, StoreError, prepare_schema};
#[cfg(test)]
use beatseam_core::metadata::{CoverArtBytes, TrackMetadata};
use rusqlite::types::{ToSqlOutput, ValueRef};
use rusqlite::{Connection, ToSql, params_from_iter};

fn err(e: impl std::fmt::Display) -> StoreError {
    StoreError(e.to_string())
}

/// A library store in a SQLite file (or in memory, for tests). Rows come back in the order they were first written - an upsert
/// keeps its row's place - which is what the screens rely on for a stable library order.
///
/// Calls are synchronous SQLite work behind a mutex; they are quick (indexed, small rows), and a host that must never block its UI
/// thread runs the whole store on a worker.
pub struct SqliteLibraryStore {
    connection: Mutex<Connection>,
}

impl SqliteLibraryStore {
    /// Opens (creating if needed) the database at `path`.
    pub fn open(path: &Path) -> Result<Self, StoreError> {
        Self::from_connection(Connection::open(path).map_err(err)?)
    }

    /// A throwaway in-memory database.
    pub fn in_memory() -> Result<Self, StoreError> {
        Self::from_connection(Connection::open_in_memory().map_err(err)?)
    }

    fn from_connection(connection: Connection) -> Result<Self, StoreError> {
        // WAL keeps readers from blocking the writer and survives a crash mid-write; ignored (stays "memory") for an in-memory database.
        let _ = connection.pragma_update(None, "journal_mode", "WAL");
        connection.pragma_update(None, "foreign_keys", "ON").map_err(err)?;
        let store = Self { connection: Mutex::new(connection) };
        block_on(prepare_schema(&store))?;
        Ok(store)
    }
}

struct Param(SqlValue);

impl ToSql for Param {
    fn to_sql(&self) -> rusqlite::Result<ToSqlOutput<'_>> {
        Ok(ToSqlOutput::Borrowed(match &self.0 {
            SqlValue::Null => ValueRef::Null,
            SqlValue::Integer(v) => ValueRef::Integer(*v),
            SqlValue::Real(v) => ValueRef::Real(*v),
            SqlValue::Text(v) => ValueRef::Text(v.as_bytes()),
            SqlValue::Blob(v) => ValueRef::Blob(v),
        }))
    }
}

impl SqlDriver for SqliteLibraryStore {
    async fn run(&self, sql: &'static str, params: Vec<SqlValue>) -> Result<Vec<Vec<SqlValue>>, StoreError> {
        let connection = self.connection.lock().map_err(|_| err("the library database lock was poisoned by a panic"))?;
        let mut statement = connection.prepare_cached(sql).map_err(err)?;
        let columns = statement.column_count();
        let mut rows = statement.query(params_from_iter(params.into_iter().map(Param))).map_err(err)?;
        let mut out = Vec::new();
        while let Some(row) = rows.next().map_err(err)? {
            let mut values = Vec::with_capacity(columns);
            for column in 0..columns {
                values.push(match row.get_ref(column).map_err(err)? {
                    ValueRef::Null => SqlValue::Null,
                    ValueRef::Integer(v) => SqlValue::Integer(v),
                    ValueRef::Real(v) => SqlValue::Real(v),
                    ValueRef::Text(v) => SqlValue::Text(String::from_utf8_lossy(v).into_owned()),
                    ValueRef::Blob(v) => SqlValue::Blob(v.to_vec()),
                });
            }
            out.push(values);
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use beatseam_core::http::block_on;
    use beatseam_core::library_store::{LibraryStore, LoopMode, LyricsScope, MemoryLibraryStore, OpenedPlaylist};

    use super::*;

    fn track(id: &str, root: &str, size: u64) -> TrackRecord {
        TrackRecord {
            file_id: id.into(),
            root_id: root.into(),
            relative_path: format!("Music/{id}.mp3"),
            size_bytes: size,
            last_modified_ms: 1_700_000_000_123.5,
            missing: false,
        }
    }

    fn playlist(id: &str, root: &str, ids: &[&str]) -> PlaylistRecord {
        PlaylistRecord {
            id: id.into(),
            root_id: root.into(),
            file_id: id.into(),
            name: format!("Mix {id}"),
            track_file_ids: ids.iter().map(|s| s.to_string()).collect(),
        }
    }

    fn state() -> PlaybackState {
        PlaybackState {
            playlist_id: Some("p".into()),
            current_track_file_id: Some("t".into()),
            root_id: Some("r".into()),
            opened_playlist_id: OpenedPlaylist::Playlist("q".into()),
            opened_root_id: Some("r2".into()),
            position_seconds: 12.75,
            loop_mode: LoopMode::One,
            shuffle_enabled: true,
            shuffle_order: Some(vec!["t".into(), "u".into()]),
            volume: 0.4,
            now_playing_open: true,
        }
    }

    /// Everything a store must do, run against both implementations: SQLite has to behave exactly like the in-memory reference.
    async fn conformance<S: LibraryStore>(store: &S) {
        // Tracks: insertion order is kept through an upsert, lists are per root.
        for id in ["a", "b", "c"] {
            store.upsert_track(track(id, "r1", 1)).await.unwrap();
        }
        store.upsert_track(track("x", "r2", 1)).await.unwrap();
        store.upsert_track(TrackRecord { missing: true, ..track("a", "r1", 99) }).await.unwrap();
        let listed = store.list_tracks("r1").await.unwrap();
        assert_eq!(
            listed.iter().map(|t| (t.file_id.as_str(), t.size_bytes, t.missing)).collect::<Vec<_>>(),
            [("a", 99, true), ("b", 1, false), ("c", 1, false)]
        );
        assert_eq!(listed[1].last_modified_ms, 1_700_000_000_123.5);
        assert_eq!(store.list_all_tracks().await.unwrap().len(), 4);
        store.delete_track("b").await.unwrap();
        store.delete_track("never-existed").await.unwrap();
        assert_eq!(store.list_tracks("r1").await.unwrap().len(), 2);
        assert!(store.list_tracks("nope").await.unwrap().is_empty());

        // Playlists keep their track order, duplicates included.
        store.upsert_playlist(playlist("p1", "r1", &["a", "c", "a"])).await.unwrap();
        store.upsert_playlist(playlist("p2", "r2", &[])).await.unwrap();
        store.upsert_playlist(PlaylistRecord { name: "Renamed".into(), ..playlist("p1", "r1", &["c", "a"]) }).await.unwrap();
        let playlists = store.list_playlists("r1").await.unwrap();
        assert_eq!((playlists.len(), playlists[0].name.as_str(), playlists[0].track_file_ids.clone()), (1, "Renamed", vec!["c".to_string(), "a".to_string()]));
        assert_eq!(store.list_all_playlists().await.unwrap().len(), 2);
        store.delete_playlist("p2").await.unwrap();
        assert_eq!(store.list_all_playlists().await.unwrap().len(), 1);

        // Analysis and metadata round trip every field, including optional ones.
        assert_eq!(store.get_analysis("a").await.unwrap(), None);
        let analysis = AnalysisResult {
            file_id: "a".into(),
            normalization_gain: 0.8123,
            analyzed_at_ms: 5.5,
            size_bytes: 99,
            last_modified_ms: 1.5,
            algorithm_version: 2,
        };
        store.put_analysis(analysis.clone()).await.unwrap();
        store.put_analysis(AnalysisResult { normalization_gain: 0.9, ..analysis.clone() }).await.unwrap();
        assert_eq!(store.get_analysis("a").await.unwrap().map(|a| a.normalization_gain), Some(0.9));
        let full = TrackMetadata {
            file_id: "a".into(),
            title: Some("T \"quoted\" é".into()),
            artists: vec!["A".into(), "B".into()],
            album: Some("Alb".into()),
            duration_seconds: Some(200.25),
            size_bytes: 99,
            last_modified_ms: 1.5,
            parser_version: 6,
            content_hash: Some("abc".into()),
        };
        let bare = TrackMetadata {
            file_id: "b".into(),
            title: None,
            artists: vec![],
            album: None,
            duration_seconds: None,
            size_bytes: 1,
            last_modified_ms: 2.0,
            parser_version: 6,
            content_hash: None,
        };
        store.put_metadata(full.clone()).await.unwrap();
        store.put_metadata(bare.clone()).await.unwrap();
        assert_eq!(store.get_metadata("a").await.unwrap(), Some(full));
        assert_eq!(store.get_metadata("b").await.unwrap(), Some(bare));
        assert_eq!(store.get_metadata("zzz").await.unwrap(), None);

        // Cover art comes back as a data URI, and None clears it.
        assert_eq!(store.get_cover_art("a").await.unwrap(), None);
        store.put_cover_art("a", Some(CoverArtBytes { mime_type: "image/png".into(), data: vec![1, 2, 3, 250] })).await.unwrap();
        assert_eq!(store.get_cover_art("a").await.unwrap().as_deref(), Some("data:image/png;base64,AQID+g=="));
        store.put_cover_art("a", None).await.unwrap();
        assert_eq!(store.get_cover_art("a").await.unwrap(), None);

        // Playback state, lyrics scopes and assignments, settings.
        assert_eq!(store.get_playback_state().await.unwrap(), None);
        store.put_playback_state(state()).await.unwrap();
        assert_eq!(store.get_playback_state().await.unwrap(), Some(state()));
        let library_screen = PlaybackState { opened_playlist_id: OpenedPlaylist::Library, shuffle_order: None, ..state() };
        store.put_playback_state(library_screen.clone()).await.unwrap();
        assert_eq!(store.get_playback_state().await.unwrap(), Some(library_screen));

        let scope = LyricsScope { root_id: "r".into(), relative_path: "Lyrics".into() };
        store.add_lyrics_scope(scope.clone()).await.unwrap();
        store.add_lyrics_scope(scope.clone()).await.unwrap();
        store.add_lyrics_scope(LyricsScope { root_id: "r".into(), relative_path: String::new() }).await.unwrap();
        assert_eq!(store.get_lyrics_scopes().await.unwrap().len(), 2);
        store.remove_lyrics_scope("r", "Lyrics").await.unwrap();
        assert_eq!(store.get_lyrics_scopes().await.unwrap(), [LyricsScope { root_id: "r".into(), relative_path: String::new() }]);

        assert_eq!(store.get_lyrics_assignment("a").await.unwrap(), None);
        store.put_lyrics_assignment("a", Some("a.lrc".into())).await.unwrap();
        store.put_lyrics_assignment("a", Some("other.lrc".into())).await.unwrap();
        assert_eq!(store.get_lyrics_assignment("a").await.unwrap().as_deref(), Some("other.lrc"));
        store.put_lyrics_assignment("a", None).await.unwrap();
        assert_eq!(store.get_lyrics_assignment("a").await.unwrap(), None);

        assert_eq!(store.get_setting("k").await.unwrap(), None);
        store.put_setting("k", "v1").await.unwrap();
        store.put_setting("k", "v2").await.unwrap();
        store.put_setting("empty", "").await.unwrap();
        assert_eq!((store.get_setting("k").await.unwrap().as_deref(), store.get_setting("empty").await.unwrap().as_deref()), (Some("v2"), Some("")));
    }

    #[test]
    fn the_in_memory_reference_passes_the_conformance_suite() {
        block_on(conformance(&MemoryLibraryStore::new()));
    }

    #[test]
    fn sqlite_behaves_exactly_like_the_reference() {
        block_on(conformance(&SqliteLibraryStore::in_memory().unwrap()));
    }

    fn temp_path(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("beatseam-native-test-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir.join("library.db")
    }

    #[test]
    fn data_survives_closing_and_reopening_the_database_file() {
        let path = temp_path("reopen");
        {
            let store = SqliteLibraryStore::open(&path).unwrap();
            block_on(async {
                store.upsert_track(track("a", "r", 5)).await.unwrap();
                store.put_playback_state(state()).await.unwrap();
                store.put_setting("k", "v").await.unwrap();
            });
        }
        let store = SqliteLibraryStore::open(&path).unwrap();
        block_on(async {
            assert_eq!(store.list_all_tracks().await.unwrap().len(), 1);
            assert_eq!(store.get_playback_state().await.unwrap(), Some(state()));
            assert_eq!(store.get_setting("k").await.unwrap().as_deref(), Some("v"));
        });
        drop(store); // Windows will not delete a database file that is still open
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    #[test]
    fn a_database_from_a_newer_build_is_refused_not_misread() {
        let path = temp_path("newer");
        Connection::open(&path).unwrap().pragma_update(None, "user_version", 99).unwrap();
        let error = SqliteLibraryStore::open(&path).err().expect("refused");
        assert!(error.0.contains("newer version"), "{error}");
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    #[test]
    fn a_playback_state_written_by_an_older_or_newer_build_still_reads() {
        let store = SqliteLibraryStore::in_memory().unwrap();
        block_on(
            store.run("INSERT INTO playback_state (id, json) VALUES (1, ?1)", vec![r#"{"playlistId":"p","currentTrackFileId":"t","somethingNew":42}"#.into()]),
        )
        .unwrap();
        let read = block_on(store.get_playback_state()).unwrap().unwrap();
        assert_eq!(
            (read.playlist_id.as_deref(), read.volume, read.opened_playlist_id, read.loop_mode),
            (Some("p"), 0.25, OpenedPlaylist::Unset, LoopMode::Off)
        );
        block_on(store.run("UPDATE playback_state SET json = 'not json'", Vec::new())).unwrap();
        assert_eq!(block_on(store.get_playback_state()).unwrap(), None, "unreadable state means none, not a crash");
    }
}
