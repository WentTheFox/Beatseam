//! The app host's [`LibraryJobs`]: what a library refresh asks for (server check-ins, the Unplaylisted list and the
//! person's own playlists), driven on the host's local executor.

use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;
use std::sync::{Arc, Mutex};

use beatseam_app::{App, LibraryJobs};
use beatseam_audio::MixerEngine;
use beatseam_core::library_scan::prune_orphaned_root_data;
use beatseam_core::library_store::{LibraryStore, PlaylistRecord, TrackRecord};
use beatseam_core::lyrics::LyricsLoader;
use beatseam_core::offline::{DownloadTarget, OfflineLibrary, OfflineSource};
use beatseam_core::playback::PlaylistPlayer;
use beatseam_core::tasks::Runtime;
use beatseam_core::tasks::{LocalRuntime, SharedRuntime};
use beatseam_server_mode::{CoverFetch, CoverFetchError, DEFAULT_ID_LENGTH, ServerFileAccess, ServerMode, SyncKind, UserPlaylistDeps, random_id};

use crate::platform;
use crate::secrets::HostSecretStore;

pub type HostStore = platform::Store;
pub type HostServer = ServerMode<HostStore, platform::Transport, SharedRuntime, HostSecretStore>;
pub type HostOffline = OfflineLibrary<platform::OfflineBackend, HostStore, DownloadSource, SharedRuntime>;
pub type HostFiles = ServerFileAccess<HostServer, HostOffline>;
pub type HostEngine = MixerEngine<HostFiles>;
pub type HostPlayer = PlaylistPlayer<HostEngine, LocalRuntime>;
pub type HostApp = App<HostFiles, HostFiles, HostStore, HostEngine, LocalRuntime, HostJobs>;

/// The server connection, created at startup (inactive until signed in) and shared by file access, the jobs
/// and the host's server actions.
pub type ServerCell = Rc<RefCell<Option<HostServer>>>;

/// The signed-in server's cover endpoint.
#[derive(Clone)]
pub struct CoverSource {
    pub server: ServerCell,
}

impl CoverFetch for CoverSource {
    async fn fetch_cover(&self, file_id: &str) -> Option<Result<(Vec<u8>, String), CoverFetchError>> {
        let api = self.server.borrow().as_ref()?.get_api()?;
        api.fetch_cover(file_id).await
    }
}

/// Where offline downloads fetch from: the signed-in server's stream endpoint, with its auth headers.
#[derive(Clone)]
pub struct DownloadSource {
    pub server: ServerCell,
}

impl OfflineSource for DownloadSource {
    fn download_target(&self, file_id: &str) -> Option<DownloadTarget> {
        let cell = self.server.borrow();
        let mode = cell.as_ref()?;
        let api = mode.get_api()?;
        Some(DownloadTarget { url: api.url(&api.stream_path_for_file_id(file_id)), headers: api.auth_headers(&[]) })
    }
}

pub struct HostJobs {
    store: Arc<HostStore>,
    runtime: Arc<LocalRuntime>,
    loader: Arc<LyricsLoader<HostFiles, HostStore>>,
    server: ServerCell,
    scanned: Scanned,
}

/// File ids whose tags were (re)read since the host last looked.
pub type Scanned = Arc<Mutex<Vec<String>>>;

impl HostJobs {
    pub fn new(files: Arc<HostFiles>, store: Arc<HostStore>, runtime: Arc<LocalRuntime>, server: ServerCell, scanned: Scanned) -> Self {
        let started = web_time::Instant::now();
        let loader = Arc::new(LyricsLoader::new(files, store.clone(), move || started.elapsed().as_millis() as u64));
        Self { store, runtime, loader, server, scanned }
    }

    pub fn loader(&self) -> Arc<LyricsLoader<HostFiles, HostStore>> {
        self.loader.clone()
    }

    fn spawn(&self, future: impl std::future::Future<Output = ()> + 'static) {
        self.runtime.spawn(Box::pin(future));
    }

    fn server_active(&self) -> bool {
        self.server.borrow().as_ref().is_some_and(|m| m.is_active())
    }
}

impl LibraryJobs for HostJobs {
    fn prune_orphans(&self, granted_root_ids: Vec<String>) {
        let store = self.store.clone();
        self.spawn(async move {
            let _ = prune_orphaned_root_data(&*store, &granted_root_ids).await;
        });
    }

    async fn sync_server(&self) -> Option<bool> {
        let mode = { self.server.borrow().clone()? };
        if !mode.is_active() {
            return None;
        }
        let outcome = mode.sync().await;
        // The sync brought tags and lyrics marks the app has not read from the store yet.
        if outcome.changed
            && let Ok(tracks) = self.store.list_all_tracks().await
        {
            self.scanned.lock().unwrap_or_else(std::sync::PoisonError::into_inner).extend(tracks.into_iter().map(|t| t.file_id));
        }
        match outcome.kind {
            SyncKind::Snapshot | SyncKind::Delta => Some(outcome.changed),
            _ => Some(false),
        }
    }

    async fn find_unplaylisted(&self, root_id: &str, _root_display_name: &str) -> Result<Vec<TrackRecord>, String> {
        let playlists = self.store.list_playlists(root_id).await.map_err(|e| e.to_string())?;
        let referenced: HashSet<&str> = playlists.iter().flat_map(|p| p.track_file_ids.iter().map(String::as_str)).collect();
        let tracks = self.store.list_tracks(root_id).await.map_err(|e| e.to_string())?;
        Ok(tracks.into_iter().filter(|t| !referenced.contains(t.file_id.as_str())).collect())
    }

    fn user_playlists_active(&self) -> bool {
        self.server_active()
    }

    async fn user_playlist_create(&self, name: &str, file_ids: &[String]) -> Result<PlaylistRecord, String> {
        let mode = self.server.borrow().clone().ok_or("not signed in")?;
        let new_id = || random_id(&mut platform::random_bytes, DEFAULT_ID_LENGTH);
        let deps =
            UserPlaylistDeps { store: &*self.store, queue: mode.mutations(), first_root_id: mode.roots().first().map(|r| r.id.clone()), new_id: &new_id };
        deps.create(name, file_ids).await.map_err(|e| e.to_string())
    }

    async fn user_playlist_add(&self, id: &str, file_ids: &[String], at_start: bool) -> Result<PlaylistRecord, String> {
        let mode = self.server.borrow().clone().ok_or("not signed in")?;
        let new_id = || random_id(&mut platform::random_bytes, DEFAULT_ID_LENGTH);
        let deps =
            UserPlaylistDeps { store: &*self.store, queue: mode.mutations(), first_root_id: mode.roots().first().map(|r| r.id.clone()), new_id: &new_id };
        deps.add_tracks(id, file_ids, at_start).await.map_err(|e| e.to_string())
    }

    async fn user_playlist_remove(&self, id: &str, file_ids: &[String]) -> Result<PlaylistRecord, String> {
        let mode = self.server.borrow().clone().ok_or("not signed in")?;
        let new_id = || random_id(&mut platform::random_bytes, DEFAULT_ID_LENGTH);
        let deps =
            UserPlaylistDeps { store: &*self.store, queue: mode.mutations(), first_root_id: mode.roots().first().map(|r| r.id.clone()), new_id: &new_id };
        deps.remove_tracks(id, file_ids).await.map_err(|e| e.to_string())
    }

    async fn user_playlist_set(&self, id: &str, file_ids: &[String]) -> Result<PlaylistRecord, String> {
        let mode = self.server.borrow().clone().ok_or("not signed in")?;
        let new_id = || random_id(&mut platform::random_bytes, DEFAULT_ID_LENGTH);
        let deps =
            UserPlaylistDeps { store: &*self.store, queue: mode.mutations(), first_root_id: mode.roots().first().map(|r| r.id.clone()), new_id: &new_id };
        deps.set_tracks(id, file_ids).await.map_err(|e| e.to_string())
    }

    async fn user_playlist_rename(&self, id: &str, name: &str) -> Result<PlaylistRecord, String> {
        let mode = self.server.borrow().clone().ok_or("not signed in")?;
        let new_id = || random_id(&mut platform::random_bytes, DEFAULT_ID_LENGTH);
        let deps =
            UserPlaylistDeps { store: &*self.store, queue: mode.mutations(), first_root_id: mode.roots().first().map(|r| r.id.clone()), new_id: &new_id };
        deps.rename(id, name).await.map_err(|e| e.to_string())
    }

    async fn user_playlist_delete(&self, id: &str) -> Result<(), String> {
        let mode = self.server.borrow().clone().ok_or("not signed in")?;
        let new_id = || random_id(&mut platform::random_bytes, DEFAULT_ID_LENGTH);
        let deps =
            UserPlaylistDeps { store: &*self.store, queue: mode.mutations(), first_root_id: mode.roots().first().map(|r| r.id.clone()), new_id: &new_id };
        deps.delete(id).await.map_err(|e| e.to_string())
    }
}
