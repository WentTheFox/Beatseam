use beatseam_api::encode_track_key;
use beatseam_core::library_store::{
    AnalysisResult, LibraryStore, LyricsScope, PlaybackState, PlaylistRecord, StoreError, TrackRecord,
};
use beatseam_core::metadata::{CoverArtBytes, TrackMetadata};
use laravel::db;

fn store_err(error: laravel::Error) -> StoreError {
    StoreError(error.to_string())
}

fn json_array(values: &[String]) -> String {
    serde_json::to_string(values).unwrap_or_else(|_| "[]".to_owned())
}

#[derive(db::FromRow)]
struct TrackRow {
    file_id: String,
    root_id: String,
    relative_path: String,
    size_bytes: i64,
    last_modified_ms: f64,
    missing: bool,
}

impl TrackRow {
    fn into_record(self) -> TrackRecord {
        TrackRecord {
            file_id: self.file_id,
            root_id: self.root_id,
            relative_path: self.relative_path,
            size_bytes: self.size_bytes.max(0) as u64,
            last_modified_ms: self.last_modified_ms,
            missing: self.missing,
        }
    }
}

#[derive(db::FromRow)]
struct PlaylistRow {
    id: String,
    root_id: String,
    file_id: String,
    name: String,
    #[db(json)]
    track_file_ids: Option<Vec<String>>,
}

impl PlaylistRow {
    fn into_record(self) -> PlaylistRecord {
        PlaylistRecord {
            id: self.id,
            root_id: self.root_id,
            file_id: self.file_id,
            name: self.name,
            track_file_ids: self.track_file_ids.unwrap_or_default(),
        }
    }
}

#[derive(db::FromRow)]
struct AnalysisRow {
    file_id: String,
    normalization_gain: f64,
    analyzed_at_ms: f64,
    size_bytes: i64,
    last_modified_ms: f64,
    algorithm_version: i32,
}

#[derive(db::FromRow)]
struct MetadataRow {
    file_id: String,
    title: Option<String>,
    #[db(json)]
    artists: Option<Vec<String>>,
    album: Option<String>,
    duration_seconds: Option<f64>,
    size_bytes: i64,
    last_modified_ms: f64,
    parser_version: i32,
    content_hash: Option<String>,
}

/// The server's [`LibraryStore`] over the shared Postgres schema.
pub struct ServerStore;

impl ServerStore {
    pub fn new() -> Self {
        Self
    }
}

impl Default for ServerStore {
    fn default() -> Self {
        Self::new()
    }
}

impl LibraryStore for ServerStore {
    async fn upsert_track(&self, track: TrackRecord) -> Result<(), StoreError> {
        let file_id = track.file_id;
        let root_id = track.root_id;
        let relative_path = track.relative_path;
        let size_bytes = track.size_bytes as i64;
        let last_modified_ms = track.last_modified_ms;
        let missing = track.missing;
        db::query!(
            "INSERT INTO tracks (file_id, root_id, relative_path, size_bytes, last_modified_ms, missing)
             VALUES ({file_id}, {root_id}, {relative_path}, {size_bytes}, {last_modified_ms}, {missing})
             ON CONFLICT (file_id) DO UPDATE SET
               root_id = EXCLUDED.root_id, relative_path = EXCLUDED.relative_path,
               size_bytes = EXCLUDED.size_bytes, last_modified_ms = EXCLUDED.last_modified_ms,
               missing = EXCLUDED.missing"
        )
        .insert()
        .await
        .map_err(store_err)?;
        Ok(())
    }

    async fn delete_track(&self, file_id: &str) -> Result<(), StoreError> {
        let file_id = file_id.to_owned();
        db::query!("DELETE FROM tracks WHERE file_id = {file_id}")
            .delete()
            .await
            .map_err(store_err)?;
        Ok(())
    }

    async fn upsert_playlist(&self, playlist: PlaylistRecord) -> Result<(), StoreError> {
        let id = playlist.id;
        let root_id = playlist.root_id;
        let file_id = playlist.file_id;
        let name = playlist.name;
        let track_file_ids = json_array(&playlist.track_file_ids);
        db::query!(
            "INSERT INTO playlists (id, root_id, file_id, name, track_file_ids)
             VALUES ({id}, {root_id}, {file_id}, {name}, ARRAY(SELECT jsonb_array_elements_text({track_file_ids}::jsonb)))
             ON CONFLICT (id) DO UPDATE SET
               root_id = EXCLUDED.root_id, file_id = EXCLUDED.file_id, name = EXCLUDED.name,
               track_file_ids = EXCLUDED.track_file_ids"
        )
        .insert()
        .await
        .map_err(store_err)?;
        Ok(())
    }

    async fn delete_playlist(&self, id: &str) -> Result<(), StoreError> {
        let id = id.to_owned();
        db::query!("DELETE FROM playlists WHERE id = {id}")
            .delete()
            .await
            .map_err(store_err)?;
        Ok(())
    }

    async fn list_tracks(&self, root_id: &str) -> Result<Vec<TrackRecord>, StoreError> {
        let root_id = root_id.to_owned();
        let rows = db::query!(
            "SELECT file_id, root_id, relative_path, size_bytes, last_modified_ms, missing
             FROM tracks WHERE root_id = {root_id}"
        )
        .select_as::<TrackRow>()
        .await
        .map_err(store_err)?;
        Ok(rows.into_iter().map(TrackRow::into_record).collect())
    }

    async fn list_playlists(&self, root_id: &str) -> Result<Vec<PlaylistRecord>, StoreError> {
        let root_id = root_id.to_owned();
        let rows = db::query!(
            "SELECT id, root_id, file_id, name, array_to_json(track_file_ids) AS track_file_ids
             FROM playlists WHERE root_id = {root_id}"
        )
        .select_as::<PlaylistRow>()
        .await
        .map_err(store_err)?;
        Ok(rows.into_iter().map(PlaylistRow::into_record).collect())
    }

    async fn list_all_tracks(&self) -> Result<Vec<TrackRecord>, StoreError> {
        let rows = db::query!(
            "SELECT file_id, root_id, relative_path, size_bytes, last_modified_ms, missing FROM tracks"
        )
        .select_as::<TrackRow>()
        .await
        .map_err(store_err)?;
        Ok(rows.into_iter().map(TrackRow::into_record).collect())
    }

    async fn list_all_playlists(&self) -> Result<Vec<PlaylistRecord>, StoreError> {
        let rows = db::query!(
            "SELECT id, root_id, file_id, name, array_to_json(track_file_ids) AS track_file_ids FROM playlists"
        )
        .select_as::<PlaylistRow>()
        .await
        .map_err(store_err)?;
        Ok(rows.into_iter().map(PlaylistRow::into_record).collect())
    }

    async fn get_analysis(&self, file_id: &str) -> Result<Option<AnalysisResult>, StoreError> {
        let file_id = file_id.to_owned();
        let row = db::query!(
            "SELECT file_id, normalization_gain, analyzed_at_ms, size_bytes, last_modified_ms, algorithm_version
             FROM track_analysis WHERE file_id = {file_id}"
        )
        .select_one_as::<AnalysisRow>()
        .await
        .map_err(store_err)?;
        Ok(row.map(|row| AnalysisResult {
            file_id: row.file_id,
            normalization_gain: row.normalization_gain,
            analyzed_at_ms: row.analyzed_at_ms,
            size_bytes: row.size_bytes.max(0) as u64,
            last_modified_ms: row.last_modified_ms,
            algorithm_version: row.algorithm_version.max(0) as u32,
        }))
    }

    async fn put_analysis(&self, result: AnalysisResult) -> Result<(), StoreError> {
        let file_id = result.file_id;
        let normalization_gain = result.normalization_gain;
        let analyzed_at_ms = result.analyzed_at_ms;
        let size_bytes = result.size_bytes as i64;
        let last_modified_ms = result.last_modified_ms;
        let algorithm_version = result.algorithm_version as i32;
        db::query!(
            "INSERT INTO track_analysis (file_id, normalization_gain, analyzed_at_ms, size_bytes, last_modified_ms, algorithm_version)
             VALUES ({file_id}, {normalization_gain}, {analyzed_at_ms}, {size_bytes}, {last_modified_ms}, {algorithm_version})
             ON CONFLICT (file_id) DO UPDATE SET
               normalization_gain = EXCLUDED.normalization_gain, analyzed_at_ms = EXCLUDED.analyzed_at_ms,
               size_bytes = EXCLUDED.size_bytes, last_modified_ms = EXCLUDED.last_modified_ms,
               algorithm_version = EXCLUDED.algorithm_version"
        )
        .insert()
        .await
        .map_err(store_err)?;
        Ok(())
    }

    async fn get_metadata(&self, file_id: &str) -> Result<Option<TrackMetadata>, StoreError> {
        let file_id = file_id.to_owned();
        let row = db::query!(
            "SELECT file_id, title, array_to_json(artists) AS artists, album, duration_seconds, size_bytes,
                    last_modified_ms, parser_version, content_hash
             FROM track_metadata WHERE file_id = {file_id}"
        )
        .select_one_as::<MetadataRow>()
        .await
        .map_err(store_err)?;
        Ok(row.map(|row| TrackMetadata {
            file_id: row.file_id,
            title: row.title,
            artists: row.artists.unwrap_or_default(),
            album: row.album,
            duration_seconds: row.duration_seconds,
            size_bytes: row.size_bytes.max(0) as u64,
            last_modified_ms: row.last_modified_ms,
            parser_version: row.parser_version.max(0) as u32,
            content_hash: row.content_hash,
        }))
    }

    async fn put_metadata(&self, result: TrackMetadata) -> Result<(), StoreError> {
        let file_id = result.file_id;
        let title = result.title;
        let artists = json_array(&result.artists);
        let album = result.album;
        let duration_seconds = result.duration_seconds;
        let size_bytes = result.size_bytes as i64;
        let last_modified_ms = result.last_modified_ms;
        let parser_version = result.parser_version as i32;
        let content_hash = result.content_hash;
        db::query!(
            "INSERT INTO track_metadata (file_id, title, artists, album, duration_seconds, size_bytes,
                                         last_modified_ms, parser_version, content_hash)
             VALUES ({file_id}, {title}, ARRAY(SELECT jsonb_array_elements_text({artists}::jsonb)), {album},
                     {duration_seconds}, {size_bytes}, {last_modified_ms}, {parser_version}, {content_hash})
             ON CONFLICT (file_id) DO UPDATE SET
               title = EXCLUDED.title, artists = EXCLUDED.artists, album = EXCLUDED.album,
               duration_seconds = EXCLUDED.duration_seconds, size_bytes = EXCLUDED.size_bytes,
               last_modified_ms = EXCLUDED.last_modified_ms, parser_version = EXCLUDED.parser_version,
               content_hash = EXCLUDED.content_hash"
        )
        .insert()
        .await
        .map_err(store_err)?;
        Ok(())
    }

    async fn get_cover_art(&self, file_id: &str) -> Result<Option<String>, StoreError> {
        let file_id = file_id.to_owned();
        let present: Option<String> = db::query!("SELECT file_id FROM cover_art WHERE file_id = {file_id}")
            .scalar::<String>()
            .await
            .map_err(store_err)?;
        Ok(present.map(|id| format!("/api/v1/tracks/{}/cover", encode_track_key(&id))))
    }

    async fn put_cover_art(&self, file_id: &str, art: Option<CoverArtBytes>) -> Result<(), StoreError> {
        let file_id = file_id.to_owned();
        match art {
            None => {
                db::query!("DELETE FROM cover_art WHERE file_id = {file_id}")
                    .delete()
                    .await
                    .map_err(store_err)?;
            }
            Some(art) => {
                let mime_type = art.mime_type;
                let data = art.data;
                db::query!(
                    "INSERT INTO cover_art (file_id, mime_type, data) VALUES ({file_id}, {mime_type}, {data})
                     ON CONFLICT (file_id) DO UPDATE SET mime_type = EXCLUDED.mime_type, data = EXCLUDED.data"
                )
                .insert()
                .await
                .map_err(store_err)?;
            }
        }
        Ok(())
    }

    async fn get_playback_state(&self) -> Result<Option<PlaybackState>, StoreError> {
        Ok(None)
    }

    async fn put_playback_state(&self, _state: PlaybackState) -> Result<(), StoreError> {
        Ok(())
    }

    async fn get_lyrics_scopes(&self) -> Result<Vec<LyricsScope>, StoreError> {
        #[derive(db::FromRow)]
        struct ScopeRow {
            root_id: String,
            relative_path: String,
        }
        let rows = db::query!("SELECT root_id, relative_path FROM lyrics_scopes")
            .select_as::<ScopeRow>()
            .await
            .map_err(store_err)?;
        Ok(rows
            .into_iter()
            .map(|row| LyricsScope {
                root_id: row.root_id,
                relative_path: row.relative_path,
            })
            .collect())
    }

    async fn add_lyrics_scope(&self, scope: LyricsScope) -> Result<(), StoreError> {
        let root_id = scope.root_id;
        let relative_path = scope.relative_path;
        db::query!(
            "INSERT INTO lyrics_scopes (root_id, relative_path) VALUES ({root_id}, {relative_path})
             ON CONFLICT (root_id, relative_path) DO NOTHING"
        )
        .insert()
        .await
        .map_err(store_err)?;
        Ok(())
    }

    async fn remove_lyrics_scope(&self, root_id: &str, relative_path: &str) -> Result<(), StoreError> {
        let root_id = root_id.to_owned();
        let relative_path = relative_path.to_owned();
        db::query!(
            "DELETE FROM lyrics_scopes WHERE root_id = {root_id} AND relative_path = {relative_path}"
        )
        .delete()
        .await
        .map_err(store_err)?;
        Ok(())
    }

    async fn get_lyrics_assignment(&self, file_id: &str) -> Result<Option<String>, StoreError> {
        let file_id = file_id.to_owned();
        #[derive(db::FromRow)]
        struct AssignmentRow {
            lrc_file_id: Option<String>,
        }
        let row = db::query!("SELECT lrc_file_id FROM lyrics_assignments WHERE file_id = {file_id}")
            .select_one_as::<AssignmentRow>()
            .await
            .map_err(store_err)?;
        Ok(row.and_then(|row| row.lrc_file_id))
    }

    async fn put_lyrics_assignment(&self, file_id: &str, lrc_file_id: Option<String>) -> Result<(), StoreError> {
        let file_id = file_id.to_owned();
        db::query!(
            "INSERT INTO lyrics_assignments (file_id, lrc_file_id) VALUES ({file_id}, {lrc_file_id})
             ON CONFLICT (file_id) DO UPDATE SET lrc_file_id = EXCLUDED.lrc_file_id"
        )
        .insert()
        .await
        .map_err(store_err)?;
        Ok(())
    }

    async fn get_setting(&self, key: &str) -> Result<Option<String>, StoreError> {
        let key = format!("setting:{key}");
        let row: Option<String> = db::query!("SELECT value FROM kv WHERE key = {key}")
            .scalar::<String>()
            .await
            .map_err(store_err)?;
        Ok(row)
    }

    async fn put_setting(&self, key: &str, value: &str) -> Result<(), StoreError> {
        let key = format!("setting:{key}");
        let value = value.to_owned();
        db::query!(
            "INSERT INTO kv (key, value) VALUES ({key}, {value})
             ON CONFLICT (key) DO UPDATE SET value = EXCLUDED.value"
        )
        .insert()
        .await
        .map_err(store_err)?;
        Ok(())
    }
}
