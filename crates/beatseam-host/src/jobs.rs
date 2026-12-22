//! The app host's [`LibraryJobs`]: the background passes a library refresh starts (root scans through the
//! scan coordinator, the idle-chunked metadata and lyrics-match passes, server check-ins, the Unplaylisted
//! walk and server-mode user playlists), all driven on the host's local executor.

use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;
use std::sync::{Arc, Mutex};

use beatseam_app::{App, LibraryJobs, LyricsMatchCallbacks};
use beatseam_audio::MixerEngine;
use beatseam_core::library_scan::ScanCoordinator;
use beatseam_core::library_scan::prune_orphaned_root_data;
use beatseam_core::library_store::{LibraryStore, PlaylistRecord, TrackRecord};
use beatseam_core::lyrics::{LyricsLoader, MatchLibraryLyricsOptions, match_library_lyrics};
use beatseam_core::metadata::{
    ImmediateIdle, MetadataService, MetadataTask, NoHttp, ScanMetadataProgress, scan_library_metadata_queued,
};
use beatseam_core::offline::{DownloadTarget, LocalMatches, OfflineLibrary, OfflineSource};
use beatseam_core::playback::PlaylistPlayer;
use beatseam_core::tasks::{Runtime, TaskQueue};
use beatseam_server_mode::{
    CoverFetch, CoverFetchError, DEFAULT_ID_LENGTH, ModeAwareFileAccess, ServerMode, SyncKind, UserPlaylistDeps, random_id,
};
use beatseam_tags::LoftyTagReader;
use beatseam_core::tasks::{LocalRuntime, SharedRuntime};

use crate::platform::{self, CoverResizer, LocalFiles};
use crate::secrets::HostSecretStore;

pub type HostStore = platform::Store;
pub type HostServer = ServerMode<HostStore, platform::Transport, SharedRuntime, HostSecretStore>;
pub type HostOffline = OfflineLibrary<platform::OfflineBackend, HostStore, DownloadSource, SharedRuntime>;
pub type HostFiles = ModeAwareFileAccess<LocalFiles, HostServer, HostOffline>;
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
        Some(DownloadTarget {
            url: api.url(&api.stream_path_for_file_id(file_id)),
            headers: api.auth_headers(&[]),
        })
    }
}

impl HostJobs {
    /// In the background: it walks the local folders and may hash many files. Rows update as it reports through
    /// `scanned`. Also worth doing when the server can't be reached, as the cached library is what gets matched.
    fn match_local_files(&self, mode: &HostServer) {
        let server_roots: Vec<String> = mode.roots().into_iter().map(|r| r.id).collect();
        let (matches, store, local, scanned) = (self.matches.clone(), self.store.clone(), self.local_files.clone(), self.scanned.clone());
        self.runtime.spawn(Box::pin(async move {
            let changed = matches
                .refresh(&*store, &local, &server_roots, |file| {
                    let local = local.clone();
                    async move { platform::hash_local(&local, file).await }
                })
                .await;
            match changed {
                Ok(changed) => scanned.lock().unwrap_or_else(std::sync::PoisonError::into_inner).extend(changed),
                Err(e) => eprintln!("matching local files failed: {e}"),
            }
        }));
    }
}

pub struct HostJobs {
    files: Arc<HostFiles>,
    store: Arc<HostStore>,
    runtime: Arc<LocalRuntime>,
    coordinator: ScanCoordinator,
    queue: TaskQueue,
    metadata: Arc<MetadataService<HostFiles, HostStore, LoftyTagReader, NoHttp, CoverResizer>>,
    loader: Arc<LyricsLoader<HostFiles, HostStore>>,
    server: ServerCell,
    scanning: Rc<RefCell<HashSet<String>>>,
    scanned: Scanned,
    /// Server tracks that are also in the person's own folders, and those folders.
    matches: Arc<LocalMatches>,
    local_files: LocalFiles,
}

/// File ids whose tags were (re)read since the host last looked.
pub type Scanned = Arc<Mutex<Vec<String>>>;

impl HostJobs {
    pub fn new(
        files: Arc<HostFiles>,
        store: Arc<HostStore>,
        runtime: Arc<LocalRuntime>,
        server: ServerCell,
        scanning: Rc<RefCell<HashSet<String>>>,
        scanned: Scanned,
        matches: Arc<LocalMatches>,
        local_files: LocalFiles,
    ) -> Self {
        // The queue's clock must be `Send + Sync`; the local runtime is single-threaded, so use a wall clock
        // (the queue only needs monotonic milliseconds for its own bookkeeping).
        let queue_started = web_time::Instant::now();
        let queue = TaskQueue::new(move || queue_started.elapsed().as_millis() as u64);
        let coordinator = ScanCoordinator::new(queue.clone());
        let metadata = Arc::new(MetadataService::with_parts(
            files.clone(),
            store.clone(),
            Arc::new(LoftyTagReader),
            Arc::new(NoHttp),
            Arc::new(CoverResizer),
        ));
        let started = web_time::Instant::now();
        let loader = Arc::new(LyricsLoader::new(files.clone(), store.clone(), move || {
            started.elapsed().as_millis() as u64
        }));
        Self { files, store, runtime, coordinator, queue, metadata, loader, server, scanning, scanned, matches, local_files }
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
    async fn scan_root(
        &self,
        root_id: &str,
        display_name: &str,
    ) -> Result<(), beatseam_core::library_scan::LibraryError> {
        self.scanning.borrow_mut().insert(root_id.to_owned());
        let result = self
            .coordinator
            .scan_root_coordinated(&*self.files, &*self.store, root_id, Some(display_name))
            .await
            .map(drop);
        self.scanning.borrow_mut().remove(root_id);
        result
    }

    fn prune_orphans(&self, granted_root_ids: Vec<String>) {
        let store = self.store.clone();
        self.spawn(async move {
            let _ = prune_orphaned_root_data(&*store, &granted_root_ids).await;
        });
    }

    fn match_lyrics(
        &self,
        scopes: Vec<beatseam_core::library_store::LyricsScope>,
        tracks: Vec<TrackRecord>,
        callbacks: LyricsMatchCallbacks,
        _priority_file_ids: Rc<dyn Fn() -> Vec<String>>,
    ) {
        let loader = self.loader.clone();
        self.spawn(async move {
            let on_progress = callbacks.on_progress.clone();
            let on_anomaly = callbacks.on_anomaly.clone();
            let on_settled = callbacks.on_settled.clone();
            let mut progress = move |matched: usize, _processed: usize, _total: usize| on_progress(matched);
            let mut anomaly = move || on_anomaly();
            let mut settled = move |matched: usize, _total: usize| on_settled(matched);
            let options = MatchLibraryLyricsOptions {
                on_progress: Some(&mut progress),
                on_anomaly: Some(&mut anomaly),
                on_settled: Some(&mut settled),
                ..Default::default()
            };
            let _ = match_library_lyrics(&loader, &ImmediateIdle, &scopes, tracks, options).await;
        });
    }

    fn scan_metadata(&self, tracks: Vec<TrackRecord>, _priority_file_ids: Rc<dyn Fn() -> Vec<String>>) {
        let queue = self.queue.clone();
        let metadata = self.metadata.clone();
        let scanned = self.scanned.clone();
        let on_progress = Arc::new(Mutex::new(move |progress: ScanMetadataProgress| {
            if !progress.skipped {
                scanned.lock().unwrap_or_else(std::sync::PoisonError::into_inner).push(progress.track.file_id);
            }
        }));
        self.spawn(async move {
            let _ = scan_library_metadata_queued(
                &queue,
                MetadataTask::background("metadata", "Scanning metadata"),
                metadata,
                Arc::new(ImmediateIdle),
                tracks,
                false,
                None,
                Some(on_progress),
            )
            .await;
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
        self.match_local_files(&mode);
        match outcome.kind {
            SyncKind::Snapshot | SyncKind::Delta => Some(outcome.changed),
            _ => Some(false),
        }
    }

    async fn find_unplaylisted(&self, root_id: &str, root_display_name: &str) -> Result<Vec<TrackRecord>, String> {
        if !self.server_active() {
            self.coordinator
                .scan_root_coordinated(&*self.files, &*self.store, root_id, Some(root_display_name))
                .await
                .map_err(|e| e.to_string())?;
        }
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
        let deps = UserPlaylistDeps {
            store: &*self.store,
            queue: mode.mutations(),
            first_root_id: mode.roots().first().map(|r| r.id.clone()),
            new_id: &new_id,
        };
        deps.create(name, file_ids).await.map_err(|e| e.to_string())
    }

    async fn user_playlist_add(&self, id: &str, file_ids: &[String], at_start: bool) -> Result<PlaylistRecord, String> {
        let mode = self.server.borrow().clone().ok_or("not signed in")?;
        let new_id = || random_id(&mut platform::random_bytes, DEFAULT_ID_LENGTH);
        let deps = UserPlaylistDeps {
            store: &*self.store,
            queue: mode.mutations(),
            first_root_id: mode.roots().first().map(|r| r.id.clone()),
            new_id: &new_id,
        };
        deps.add_tracks(id, file_ids, at_start).await.map_err(|e| e.to_string())
    }

    async fn user_playlist_remove(&self, id: &str, file_ids: &[String]) -> Result<PlaylistRecord, String> {
        let mode = self.server.borrow().clone().ok_or("not signed in")?;
        let new_id = || random_id(&mut platform::random_bytes, DEFAULT_ID_LENGTH);
        let deps = UserPlaylistDeps {
            store: &*self.store,
            queue: mode.mutations(),
            first_root_id: mode.roots().first().map(|r| r.id.clone()),
            new_id: &new_id,
        };
        deps.remove_tracks(id, file_ids).await.map_err(|e| e.to_string())
    }

    async fn user_playlist_set(&self, id: &str, file_ids: &[String]) -> Result<PlaylistRecord, String> {
        let mode = self.server.borrow().clone().ok_or("not signed in")?;
        let new_id = || random_id(&mut platform::random_bytes, DEFAULT_ID_LENGTH);
        let deps = UserPlaylistDeps {
            store: &*self.store,
            queue: mode.mutations(),
            first_root_id: mode.roots().first().map(|r| r.id.clone()),
            new_id: &new_id,
        };
        deps.set_tracks(id, file_ids).await.map_err(|e| e.to_string())
    }

    async fn user_playlist_rename(&self, id: &str, name: &str) -> Result<PlaylistRecord, String> {
        let mode = self.server.borrow().clone().ok_or("not signed in")?;
        let new_id = || random_id(&mut platform::random_bytes, DEFAULT_ID_LENGTH);
        let deps = UserPlaylistDeps {
            store: &*self.store,
            queue: mode.mutations(),
            first_root_id: mode.roots().first().map(|r| r.id.clone()),
            new_id: &new_id,
        };
        deps.rename(id, name).await.map_err(|e| e.to_string())
    }

    async fn user_playlist_delete(&self, id: &str) -> Result<(), String> {
        let mode = self.server.borrow().clone().ok_or("not signed in")?;
        let new_id = || random_id(&mut platform::random_bytes, DEFAULT_ID_LENGTH);
        let deps = UserPlaylistDeps {
            store: &*self.store,
            queue: mode.mutations(),
            first_root_id: mode.roots().first().map(|r| r.id.clone()),
            new_id: &new_id,
        };
        deps.delete(id).await.map_err(|e| e.to_string())
    }
}
