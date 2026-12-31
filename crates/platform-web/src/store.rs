//! The library store of the web app: SQLite-wasm in a worker (`js/store.js`, `apps/web-shell/store-worker.js`), saved in
//! the origin's private file system. Only one tab can hold that database; any other keeps its library in memory, so what
//! has to outlive a reload there - this device's id and settings - is also written to `localStorage`.

use beatseam_core::library_store::{
    AnalysisResult, LibraryStore, LyricsScope, PlaybackState, PlaylistRecord, SqlDriver, SqlValue, StoreError, TrackRecord, prepare_schema,
};
use beatseam_core::metadata::{CoverArtBytes, TrackMetadata};
use js_sys::{Array, Uint8Array};
use wasm_bindgen::prelude::*;

const PREFIX: &str = "beatseam:";

/// The sync cursor and caches must not survive the library they describe.
fn outlives_reload(key: &str) -> bool {
    !key.starts_with("serverMode.") && !key.starts_with("offline.") || key == "serverMode.deviceId" || key == "serverMode.mutationQueue"
}

fn local_storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok()?
}

#[wasm_bindgen(module = "/js/store.js")]
extern "C" {
    type Database;

    #[wasm_bindgen(js_name = openStore, catch)]
    async fn open_database() -> Result<Database, JsValue>;

    #[wasm_bindgen(method, catch)]
    async fn run(this: &Database, sql: &str, params: Array) -> Result<JsValue, JsValue>;
}

struct Worker(Database);

impl SqlDriver for Worker {
    async fn run(&self, sql: &'static str, params: Vec<SqlValue>) -> Result<Vec<Vec<SqlValue>>, StoreError> {
        let bound: Array = params.into_iter().map(to_js).collect();
        let rows = self.0.run(sql, bound).await.map_err(|e| StoreError(crate::js_message(e)))?;
        Ok(Array::from(&rows).iter().map(|row| Array::from(&row).iter().map(from_js).collect()).collect())
    }
}

/// JavaScript's numbers are doubles, which hold every size and time the store keeps.
fn to_js(value: SqlValue) -> JsValue {
    match value {
        SqlValue::Null => JsValue::NULL,
        SqlValue::Integer(v) => JsValue::from_f64(v as f64),
        SqlValue::Real(v) => JsValue::from_f64(v),
        SqlValue::Text(v) => JsValue::from_str(&v),
        SqlValue::Blob(v) => Uint8Array::from(v.as_slice()).into(),
    }
}

fn from_js(value: JsValue) -> SqlValue {
    if let Some(v) = value.as_f64() {
        SqlValue::Real(v)
    } else if let Some(v) = value.as_string() {
        SqlValue::Text(v)
    } else if value.is_instance_of::<Uint8Array>() {
        SqlValue::Blob(Uint8Array::from(value).to_vec())
    } else {
        SqlValue::Null
    }
}

pub struct WebStore(Worker);

impl WebStore {
    pub async fn open() -> Result<Self, StoreError> {
        let database = Worker(open_database().await.map_err(|e| StoreError(crate::js_message(e)))?);
        prepare_schema(&database).await?;
        Ok(Self(database))
    }
}

impl LibraryStore for WebStore {
    async fn upsert_track(&self, track: TrackRecord) -> Result<(), StoreError> {
        self.0.upsert_track(track).await
    }
    async fn delete_track(&self, file_id: &str) -> Result<(), StoreError> {
        self.0.delete_track(file_id).await
    }
    async fn upsert_playlist(&self, playlist: PlaylistRecord) -> Result<(), StoreError> {
        self.0.upsert_playlist(playlist).await
    }
    async fn delete_playlist(&self, id: &str) -> Result<(), StoreError> {
        self.0.delete_playlist(id).await
    }
    async fn list_tracks(&self, root_id: &str) -> Result<Vec<TrackRecord>, StoreError> {
        self.0.list_tracks(root_id).await
    }
    async fn list_playlists(&self, root_id: &str) -> Result<Vec<PlaylistRecord>, StoreError> {
        self.0.list_playlists(root_id).await
    }
    async fn list_all_tracks(&self) -> Result<Vec<TrackRecord>, StoreError> {
        self.0.list_all_tracks().await
    }
    async fn list_all_playlists(&self) -> Result<Vec<PlaylistRecord>, StoreError> {
        self.0.list_all_playlists().await
    }
    async fn get_analysis(&self, file_id: &str) -> Result<Option<AnalysisResult>, StoreError> {
        self.0.get_analysis(file_id).await
    }
    async fn put_analysis(&self, result: AnalysisResult) -> Result<(), StoreError> {
        self.0.put_analysis(result).await
    }
    async fn get_metadata(&self, file_id: &str) -> Result<Option<TrackMetadata>, StoreError> {
        self.0.get_metadata(file_id).await
    }
    async fn put_metadata(&self, result: TrackMetadata) -> Result<(), StoreError> {
        self.0.put_metadata(result).await
    }
    async fn get_cover_art(&self, file_id: &str) -> Result<Option<String>, StoreError> {
        self.0.get_cover_art(file_id).await
    }
    async fn put_cover_art(&self, file_id: &str, art: Option<CoverArtBytes>) -> Result<(), StoreError> {
        self.0.put_cover_art(file_id, art).await
    }
    async fn get_playback_state(&self) -> Result<Option<PlaybackState>, StoreError> {
        self.0.get_playback_state().await
    }
    async fn put_playback_state(&self, state: PlaybackState) -> Result<(), StoreError> {
        self.0.put_playback_state(state).await
    }
    async fn get_lyrics_scopes(&self) -> Result<Vec<LyricsScope>, StoreError> {
        self.0.get_lyrics_scopes().await
    }
    async fn add_lyrics_scope(&self, scope: LyricsScope) -> Result<(), StoreError> {
        self.0.add_lyrics_scope(scope).await
    }
    async fn remove_lyrics_scope(&self, root_id: &str, relative_path: &str) -> Result<(), StoreError> {
        self.0.remove_lyrics_scope(root_id, relative_path).await
    }
    async fn get_lyrics_assignment(&self, file_id: &str) -> Result<Option<String>, StoreError> {
        self.0.get_lyrics_assignment(file_id).await
    }
    async fn put_lyrics_assignment(&self, file_id: &str, lrc_file_id: Option<String>) -> Result<(), StoreError> {
        self.0.put_lyrics_assignment(file_id, lrc_file_id).await
    }
    async fn get_setting(&self, key: &str) -> Result<Option<String>, StoreError> {
        if outlives_reload(key)
            && let Some(storage) = local_storage()
            && let Ok(Some(value)) = storage.get_item(&format!("{PREFIX}{key}"))
        {
            return Ok(Some(value));
        }
        self.0.get_setting(key).await
    }

    async fn put_setting(&self, key: &str, value: &str) -> Result<(), StoreError> {
        if outlives_reload(key)
            && let Some(storage) = local_storage()
        {
            // A full or blocked storage only costs the setting its persistence.
            let _ = storage.set_item(&format!("{PREFIX}{key}"), value);
        }
        self.0.put_setting(key, value).await
    }
}
