//! The library store of the web app. The library itself is held in memory and synced from the server on every load
//! (SQLite in the browser is still to come); what has to outlive a reload - this device's id and settings - is also
//! written to `localStorage`.

use beatseam_core::library_store::{AnalysisResult, LibraryStore, LyricsScope, MemoryLibraryStore, PlaybackState, PlaylistRecord, StoreError, TrackRecord};
use beatseam_core::metadata::{CoverArtBytes, TrackMetadata};

const PREFIX: &str = "beatseam:";

/// The sync cursor and caches must not survive the library they describe.
fn outlives_reload(key: &str) -> bool {
    !key.starts_with("serverMode.") && !key.starts_with("offline.") || key == "serverMode.deviceId" || key == "serverMode.mutationQueue"
}

fn local_storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok()?
}

#[derive(Default)]
pub struct WebStore(MemoryLibraryStore);

impl WebStore {
    pub fn new() -> Self {
        Self(MemoryLibraryStore::new())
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
