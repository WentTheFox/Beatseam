//! [`Host`]: the app state behind a native UI. All background work runs on the host's single-threaded local
//! executor, driven from `pump` (called whenever the UI ticks or a timer is due).

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use beatseam_api::client::{DeviceSignInProgress, DeviceSignInResult};
use beatseam_api::mutations::MutationDto;
use beatseam_app::{
    App, LivePlayback, PLAYBACK_TICK_MS, PlaybackPatch, PlaybackTicker, PlaybackTickerOptions, PlaylistActionCallbacks, SettingsPatch, Store, ThemeMode,
};
use beatseam_app::{AppState, PlaylistContext, ScreenState};
use beatseam_audio::MixerEngine;
use beatseam_core::discord::DiscordNowPlayingInfo;
use beatseam_core::file_access::{FileAccess, RootKind};
use beatseam_core::library_scan::{find_playlist_candidate_tracks, find_playlist_file, write_playlist_file};
use beatseam_core::library_store::{LibraryStore, LoopMode, TrackRecord};
use beatseam_core::lyrics::{LyricsLoader, format_lrc};
use beatseam_core::metadata::track_to_file_ref;
use beatseam_core::offline::{LocalMatches, OfflineLibrary};
use beatseam_core::playback::{PlaylistOptions, PlaylistPlayer, PlaylistPlayerOptions, ResolveTrack, TrackPlayerStatus};
use beatseam_core::tasks::{AbortHandle, LocalRuntime, Runtime, SharedRuntime};
use beatseam_server_mode::{DEFAULT_ID_LENGTH, EditedLine, ModeAwareFileAccess, ServerCovers, ServerLyricsEditing, ServerMode, ServerModeDeps, random_id};
use beatseam_tags::LoftyTagReader;
use beatseam_viewmodel::{
    Action, AppExtras, AppOptions, AppViewModel, LyricsPickerInput, LyricsSyncInput, OnboardingInput, RawPlaylist, ServerSignInInput, SignInPhase,
    SyncInputModality, TrackDetails, UiHost, ViewportTier, build_app,
};
use web_time::{Instant, SystemTime, UNIX_EPOCH};

use crate::jobs::{CoverSource, DownloadSource, HostApp, HostJobs, HostOffline, HostPlayer, HostServer, HostStore, Scanned, ServerCell};
use crate::platform::{self, AudioDevice, Folders, Store as PlatformStore};
use crate::secrets::{HostSecretStore, SecretBackend};

const ONBOARDING_DONE_KEY: &str = "desktop:onboarding_done";

/// Drives `future` to completion on the local runtime against the wall clock (startup only, for the server
/// and offline-library opens, which read only local storage).
/// The clock the app runs on: milliseconds since 1970, because it stamps sync times and the playback state other
/// devices read, and advancing monotonically, because timers hang off it.
fn clock_ms() -> u64 {
    static START: std::sync::OnceLock<(Instant, u64)> = std::sync::OnceLock::new();
    let (started, epoch_ms) = *START.get_or_init(|| {
        let since_epoch = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
        (Instant::now(), since_epoch.as_millis() as u64)
    });
    epoch_ms + started.elapsed().as_millis() as u64
}

/// What [`Host::boot_web`] fails with when nobody is signed in.
pub const SIGNED_OUT: &str = "signed-out";

#[cfg(not(target_arch = "wasm32"))]
fn drive<T: 'static>(runtime: &Arc<LocalRuntime>, future: impl std::future::Future<Output = T> + 'static) -> T {
    let slot = Rc::new(RefCell::new(None));
    let out = slot.clone();
    runtime.spawn(Box::pin(async move {
        *out.borrow_mut() = Some(future.await);
    }));
    loop {
        runtime.set_now(clock_ms());
        runtime.run_until_stalled();
        if let Some(value) = slot.borrow_mut().take() {
            return value;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
}

/// What a platform decides about its host.
pub struct HostConfig {
    /// Where the database, granted folders and downloads live.
    pub data_dir: PathBuf,
    /// How this device is listed on the server.
    pub device_name: String,
    pub secrets: Box<dyn SecretBackend>,
    /// Which gestures the lyrics sync screen should teach.
    pub input_modality: SyncInputModality,
    /// Turns a stored cover (a `data:` URI) into what the view models should carry. A renderer that fetches art
    /// by key hands out the key here, so the images are not copied into every snapshot.
    pub cover_art: CoverArtMapper,
}

pub type CoverArtMapper = Arc<dyn Fn(String) -> String + Send + Sync>;

#[derive(Default)]
struct DiscordStatus {
    /// Made on first use, where the platform can reach Discord.
    send: Option<Box<dyn Fn(Option<DiscordNowPlayingInfo>)>>,
    /// The file, title and artist last sent.
    shown: Option<(String, String, String)>,
    started_at_ms: u64,
}

pub struct Host {
    input_modality: SyncInputModality,
    cover_art: CoverArtMapper,
    scanned: Scanned,
    /// Set when the player moved to another track by itself.
    advanced: Rc<Cell<bool>>,
    live: Rc<LivePlayback>,
    app: HostApp,
    player: HostPlayer,
    engine: Rc<MixerEngine<crate::jobs::HostFiles>>,
    /// Kept for as long as the host: dropping it stops the sound.
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    audio: AudioDevice,
    _ticker: PlaybackTicker<MixerEngine<crate::jobs::HostFiles>, LocalRuntime>,
    files: Arc<crate::jobs::HostFiles>,
    store: Arc<HostStore>,
    runtime: Arc<LocalRuntime>,
    folders: Folders,
    server: ServerCell,
    offline: HostOffline,
    matches: Arc<LocalMatches>,
    loader: Arc<LyricsLoader<crate::jobs::HostFiles, HostStore>>,

    viewport_width: f32,
    search: String,
    server_address: String,
    sign_in: Rc<RefCell<ServerSignInInput>>,
    sign_in_abort: Rc<RefCell<Option<AbortHandle>>>,
    onboarding_dismissed: bool,
    notifications_open: bool,
    reorder: bool,
    selected: HashSet<String>,
    sync_input: Option<LyricsSyncInput>,
    sync_track: Option<String>,
    sync_tags: beatseam_core::lyrics::Tags,

    details: Rc<RefCell<HashMap<String, TrackDetails>>>,
    details_fill_started: bool,
    last_details_ms: u64,
    lyrics_requested: Rc<RefCell<HashSet<String>>>,
    /// The open lyrics file picker (server libraries).
    picker: Rc<RefCell<Option<LyricsPickerInput>>>,
    covers: Rc<ServerCovers<CoverSource>>,
    /// The tracks of the last view model that had no art: what is on screen is what gets fetched.
    covers_wanted: RefCell<Vec<String>>,
    covers_requested: HashSet<String>,
    scanning: Rc<RefCell<HashSet<String>>>,
    remote: Rc<RefCell<Vec<beatseam_server_mode::RemotePlayback>>>,
    last_remote_ms: u64,
    is_adding_folder: bool,
    continue_error: Option<String>,
    pending_open_url: Option<String>,
    player_errors: Rc<RefCell<Vec<String>>>,
    pending_sync_open: Option<Rc<RefCell<Option<(String, LyricsSyncInput, beatseam_core::lyrics::Tags)>>>>,
    discord: DiscordStatus,
    raw_load: Rc<RefCell<Option<Result<RawPlaylist, String>>>>,
    raw_save: Rc<RefCell<Option<Result<(), String>>>>,
    #[cfg(not(target_os = "android"))]
    media: Option<platform::SystemMediaControls>,
}

impl Host {
    /// Opens everything and starts restoring, blocking until it is ready to be drawn.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn boot(config: HostConfig) -> Result<Self, String> {
        let runtime = LocalRuntime::new();
        drive(&runtime.clone(), Self::boot_on(runtime, config))
    }

    /// [`boot`](Self::boot) where nothing may block: the browser.
    #[cfg(target_arch = "wasm32")]
    pub async fn boot_web(config: HostConfig) -> Result<Self, String> {
        Self::boot_on(LocalRuntime::new(), config).await
    }

    async fn boot_on(runtime: Arc<LocalRuntime>, config: HostConfig) -> Result<Self, String> {
        let HostConfig { data_dir, device_name, secrets, input_modality, cover_art } = config;
        let store: Arc<PlatformStore> = Arc::new(platform::open_store(&data_dir).await?);
        runtime.set_now(clock_ms());
        let folders = Folders::open(&data_dir);

        let server: ServerCell = Rc::new(RefCell::new(None));
        let covers = Rc::new({
            let (source, active) = (server.clone(), server.clone());
            ServerCovers::new(CoverSource { server: source }, move || active.borrow().as_ref().is_some_and(|m| m.is_active()))
        });
        let mode: HostServer = ServerMode::open(ServerModeDeps {
            store: store.clone(),
            transport: platform::transport(),
            runtime: SharedRuntime(runtime.clone()),
            secret_store: HostSecretStore(secrets),
            device_name: Box::new(move || device_name.clone()),
            new_id: Box::new(|| random_id(&mut platform::random_bytes, DEFAULT_ID_LENGTH)),
            same_origin: platform::SAME_ORIGIN,
        })
        .await
        .map_err(|e| e.to_string())?;
        // The browser's session cookie is the sign-in; without one the page sends the person to sign in.
        if platform::SAME_ORIGIN && !mode.connect_same_origin().await.map_err(|e| e.to_string())? {
            return Err(SIGNED_OUT.to_owned());
        }
        *server.borrow_mut() = Some(mode.clone());

        let offline: HostOffline = OfflineLibrary::open(
            platform::offline_backend(&data_dir),
            store.clone(),
            DownloadSource { server: server.clone() },
            SharedRuntime(runtime.clone()),
            beatseam_core::offline::OfflineOptions::default(),
        )
        .await
        .map_err(|e| e.to_string())?;

        let matches = Arc::new(LocalMatches::default());
        matches.load(&*store).await;
        let files = Arc::new(ModeAwareFileAccess::new(folders.files(), mode.clone(), offline.clone()).with_local_matches(matches.clone()));
        let scanning = Rc::new(RefCell::new(HashSet::new()));
        let scanned = Scanned::default();
        let jobs = Rc::new(HostJobs::new(
            files.clone(),
            store.clone(),
            runtime.clone(),
            server.clone(),
            scanning.clone(),
            scanned.clone(),
            matches.clone(),
            folders.files(),
        ));
        let loader = jobs.loader();

        let (engine, mut audio) = platform::new_engine(files.clone())?;
        let engine = Rc::new(engine);
        let player_errors: Rc<RefCell<Vec<String>>> = Rc::default();
        let resolve: ResolveTrack = {
            let store = store.clone();
            Rc::new(move |id: &str| {
                let id = id.to_owned();
                let store = store.clone();
                Box::pin(async move {
                    let tracks = store.list_all_tracks().await.map_err(|e| e.to_string())?;
                    tracks.iter().find(|t| t.file_id == id).map(track_to_file_ref).ok_or_else(|| format!("unknown track {id}"))
                })
            })
        };
        let errors = player_errors.clone();
        // The player calls this from inside its own callbacks, so the host acts on it from `pump`.
        let advanced = Rc::new(Cell::new(false));
        let on_advance = advanced.clone();
        let player = PlaylistPlayer::new(
            engine.clone(),
            runtime.clone(),
            resolve,
            PlaylistPlayerOptions {
                on_advance: Some(Rc::new(move || on_advance.set(true))),
                on_error: Some(Rc::new(move |message, id| {
                    errors.borrow_mut().push(match id {
                        Some(id) => format!("{message} ({id})"),
                        None => message.to_owned(),
                    });
                })),
                ..Default::default()
            },
        );
        let live = Rc::new(LivePlayback::new(player.get_state()));

        let server_active = {
            let cell = server.clone();
            Rc::new(move || cell.borrow().as_ref().is_some_and(|m| m.is_active()))
        };
        let always_rescan_root = {
            let cell = server.clone();
            Rc::new(move |root_id: &str| cell.borrow().as_ref().is_some_and(|m| m.roots().iter().any(|r| r.id == root_id)))
        };
        let on_playback_persisted = {
            let cell = server.clone();
            let player = player.clone();
            Some(Rc::new(move |state: &beatseam_core::library_store::PlaybackState| {
                if let Some(mode) = cell.borrow().as_ref() {
                    let playing = player.get_state().track.status == TrackPlayerStatus::Playing;
                    mode.push_playback_state(state, playing);
                }
            }) as Rc<dyn Fn(&beatseam_core::library_store::PlaybackState)>)
        };
        let on_synced_setting = {
            let cell = server.clone();
            let runtime = runtime.clone();
            Some(Rc::new(move |key: &str, value: &str| {
                let key = key.to_owned();
                let value = value.to_owned();
                let cell = cell.clone();
                runtime.spawn(Box::pin(async move {
                    let mode = cell.borrow().clone();
                    if let Some(mode) = mode {
                        mode.mutations()
                            .enqueue(MutationDto::SettingSet { op_id: random_id(&mut platform::random_bytes, DEFAULT_ID_LENGTH), key, value })
                            .await;
                    }
                }));
            }) as Rc<dyn Fn(&str, &str)>)
        };

        let app = App::new(beatseam_app::AppConfig {
            store: Rc::new(Store::new(AppState::default())),
            file_access: files.clone(),
            background_file_access: files.clone(),
            library_store: store.clone(),
            player: player.clone(),
            live: live.clone(),
            jobs,
            runtime: runtime.clone(),
            server_active,
            always_rescan_root,
            on_playback_persisted,
            on_synced_setting,
        });

        let ticker = {
            let app = app.clone();
            PlaybackTicker::start(PlaybackTickerOptions {
                live: live.clone(),
                player: player.clone(),
                runtime: runtime.clone(),
                on_tick: Some(Rc::new(move |state| app.persist_position_if_due(state))),
                interval_ms: PLAYBACK_TICK_MS,
                background: None,
            })
        };
        audio.start(&engine);

        let onboarding_store = store.clone();
        let onboarding_dismissed = onboarding_store.get_setting(ONBOARDING_DONE_KEY).await.ok().flatten().is_some();

        let host = Self {
            input_modality,
            cover_art,
            scanned,
            advanced,
            live: live.clone(),
            app: app.clone(),
            player,
            engine,
            audio,
            _ticker: ticker,
            files,
            store: store.clone(),
            runtime: runtime.clone(),
            folders,
            server,
            offline,
            matches,
            loader,
            viewport_width: 1100.0,
            search: String::new(),
            server_address: String::new(),
            sign_in: Rc::new(RefCell::new(ServerSignInInput { uses_browser_session: platform::SAME_ORIGIN, ..Default::default() })),
            sign_in_abort: Rc::new(RefCell::new(None)),
            onboarding_dismissed,
            notifications_open: false,
            reorder: false,
            selected: HashSet::new(),
            sync_input: None,
            sync_track: None,
            sync_tags: beatseam_core::lyrics::Tags::default(),
            details: Rc::new(RefCell::new(HashMap::new())),
            details_fill_started: false,
            last_details_ms: 0,
            lyrics_requested: Rc::default(),
            picker: Rc::default(),
            covers,
            covers_wanted: RefCell::default(),
            covers_requested: HashSet::new(),
            scanning,
            remote: Rc::new(RefCell::new(Vec::new())),
            last_remote_ms: 0,
            is_adding_folder: false,
            continue_error: None,
            pending_open_url: None,
            player_errors,
            pending_sync_open: None,
            discord: DiscordStatus::default(),
            raw_load: Rc::default(),
            raw_save: Rc::default(),
            #[cfg(not(target_os = "android"))]
            media: None,
        };

        // Startup restore: settings, then the last playback state (which refreshes the library behind it).
        let app2 = app.clone();
        let store2 = store.clone();
        runtime.spawn(Box::pin(async move {
            let _ = app2.load_settings(ThemeMode::Light).await;
            let stored = store2.get_playback_state().await.ok().flatten();
            app2.restore_playback(stored, Rc::new(|| false)).await;
        }));

        Ok(host)
    }

    /// The browser's audio output and the mixer it is to play; the page starts it.
    #[cfg(target_arch = "wasm32")]
    pub fn web_audio(&self) -> (platform_web::WebAudio, Arc<std::sync::Mutex<beatseam_audio::MixerCore>>) {
        (self.audio.audio.clone(), self.engine.core())
    }

    /// How long until a timer needs the host pumped again. `None` when only an outside event can change anything.
    pub fn next_wake(&self) -> Option<std::time::Duration> {
        if self.runtime.has_ready_tasks() {
            return Some(std::time::Duration::ZERO);
        }
        let at = self.runtime.next_deadline_ms()?;
        Some(std::time::Duration::from_millis(at.saturating_sub(clock_ms())))
    }

    /// Calls `notify` from another thread when the host has something to do before its next timer: a track or
    /// crossfade source finished, or a server request was answered.
    pub fn set_wake_notifier(&self, notify: Arc<dyn Fn() + Send + Sync>) {
        let on_reply = notify.clone();
        self.runtime.set_wake_notifier(move || on_reply());
        self.engine.core().lock().unwrap_or_else(std::sync::PoisonError::into_inner).set_ended_notifier(notify);
    }

    fn spawn(&self, future: impl std::future::Future<Output = ()> + 'static) {
        self.runtime.spawn(Box::pin(future));
    }

    fn store_dispatch(&self, f: impl FnOnce(&mut AppState) + 'static) {
        self.app.store().dispatch(f);
    }

    fn callbacks(&self) -> PlaylistActionCallbacks {
        let app = self.app.clone();
        let runtime = self.runtime.clone();
        PlaylistActionCallbacks {
            rescan: Some(Rc::new(move |root_id: &str| {
                let app = app.clone();
                let root_id = root_id.to_owned();
                runtime.spawn(Box::pin(async move {
                    let _ = app.rescan_root(&root_id).await;
                }));
            })),
            on_opened: Some({
                let app = self.app.clone();
                Rc::new(move |playlist: &beatseam_core::library_store::PlaylistRecord, root_id: &str| {
                    app.patch_playback(
                        PlaybackPatch {
                            opened_playlist_id: Some(beatseam_core::library_store::OpenedPlaylist::Playlist(playlist.id.clone())),
                            opened_root_id: Some(Some(root_id.to_owned())),
                            ..Default::default()
                        },
                        0,
                    );
                })
            }),
        }
    }

    fn context_for(&self, root_id: &str, playlist_id: &str) -> Option<PlaylistContext> {
        self.app.store().read(|s| {
            let root = s.library.roots_with_library().into_iter().find(|r| r.root.id == root_id)?;
            let playlist = root.playlists.iter().find(|p| p.id == playlist_id)?.clone();
            let tracks: Vec<TrackRecord> = playlist.track_file_ids.iter().filter_map(|id| root.tracks_by_id.get(id).cloned()).collect();
            Some(PlaylistContext { root: root.root.clone(), playlist, tracks })
        })
    }

    fn show_onboarding(&self) -> bool {
        if self.onboarding_dismissed {
            return false;
        }
        if self.server.borrow().as_ref().is_some_and(|m| m.is_active()) {
            return false;
        }
        // The web app is only ever used signed in.
        !platform::SAME_ORIGIN && self.folders.is_empty()
    }

    fn mode(&self) -> Option<HostServer> {
        self.server.borrow().clone()
    }

    /// Loads the display details of `ids`, or of every track when `None`.
    fn spawn_fill_details(&self, ids: Option<Vec<String>>) {
        let store = self.store.clone();
        let details = self.details.clone();
        let offline = self.offline.clone();
        let matches = self.matches.clone();
        let cover_art = self.cover_art.clone();
        self.spawn(async move {
            let ids = match ids {
                Some(ids) => ids,
                None => match store.list_all_tracks().await {
                    Ok(tracks) => tracks.into_iter().map(|t| t.file_id).collect(),
                    Err(_) => return,
                },
            };
            for (i, id) in ids.iter().enumerate() {
                let metadata = store.get_metadata(id).await.ok().flatten();
                let cover = store.get_cover_art(id).await.ok().flatten().map(|uri| cover_art(uri));
                let has_lyrics = store.get_lyrics_assignment(id).await.ok().flatten().is_some();
                {
                    let mut map = details.borrow_mut();
                    let entry = map.entry(id.clone()).or_default();
                    entry.metadata = metadata.or_else(|| entry.metadata.take());
                    entry.cover_art_uri = cover.or_else(|| entry.cover_art_uri.take());
                    entry.has_lyrics = entry.has_lyrics || has_lyrics;
                    entry.offline_available = offline.is_available(id) || matches.contains(id);
                }
                if i % 8 == 7 {
                    beatseam_core::tasks::yield_now().await;
                }
            }
        });
    }

    /// Server art is fetched only once a track is shown, one at a time.
    fn fetch_wanted_covers(&mut self) {
        let wanted: Vec<String> = self.covers_wanted.take().into_iter().filter(|id| self.covers_requested.insert(id.clone())).collect();
        if wanted.is_empty() {
            return;
        }
        let (covers, store, details, cover_art) = (self.covers.clone(), self.store.clone(), self.details.clone(), self.cover_art.clone());
        self.spawn(async move {
            for id in wanted {
                if let Ok(Some(uri)) = covers.get_cover_art(&*store, &id).await {
                    details.borrow_mut().entry(id).or_default().cover_art_uri = Some(cover_art(uri));
                }
            }
        });
    }

    fn ensure_current_lyrics(&mut self) {
        let Some(current) = self.player.get_state().current_file_id else { return };
        if self.lyrics_requested.borrow().contains(&current) {
            return;
        }
        self.lyrics_requested.borrow_mut().insert(current.clone());
        {
            let mut map = self.details.borrow_mut();
            map.entry(current.clone()).or_default().lyrics_loading = true;
        }
        let loader = self.loader.clone();
        let store = self.store.clone();
        let details = self.details.clone();
        self.spawn(async move {
            let scopes = store.get_lyrics_scopes().await.unwrap_or_default();
            let lyrics = loader.load_assigned_lyrics(&scopes, &current).await.ok().flatten();
            let mut map = details.borrow_mut();
            let entry = map.entry(current).or_default();
            entry.lyrics_loading = false;
            if lyrics.is_some() {
                entry.has_lyrics = true;
                entry.lyrics = lyrics;
            }
        });
    }

    fn sync_cursor(&self) -> Option<usize> {
        let input = self.sync_input.as_ref()?;
        Some(input.cursor.unwrap_or_else(|| input.entries.iter().position(|e| e.time_seconds.is_none()).unwrap_or(input.entries.len())))
    }

    /// The file, title and artist of the loaded track.
    fn current_text(&self) -> Option<(String, String, String)> {
        let id = self.player.get_state().current_file_id?;
        let details = self.details.borrow();
        let details = details.get(&id);
        let (title, artist) = self.app.store().read(|s| {
            let track = s.navigation.playing_context.as_ref()?.tracks.iter().find(|t| t.file_id == id)?;
            let title = details.map_or_else(|| TrackDetails::default().title(track), |d| d.title(track));
            let artist = details.and_then(|d| d.metadata.as_ref()).map(|m| m.artists.join(", ")).filter(|a| !a.is_empty());
            Some((title, artist.unwrap_or_else(|| "Unknown artist".to_owned())))
        })?;
        Some((id, title, artist))
    }

    /// Shows the playing track as the person's Discord status, and clears it on pause or when turned off.
    fn update_discord(&mut self, now_ms: u64, current: Option<&(String, String, String)>) {
        let enabled = self.app.store().read(|s| s.settings.values.discord_rich_presence_enabled);
        if !enabled {
            // Dropping the connection clears whatever it showed.
            self.discord = DiscordStatus::default();
            return;
        }
        let live = self.player.get_state();
        let playing = live.track.status == TrackPlayerStatus::Playing || live.pending_crossfade_file_ids.is_some();
        let text = current.filter(|_| playing).cloned();
        if text == self.discord.shown {
            return;
        }
        // The elapsed time Discord counts restarts with each track, not with a late title or a resume of another.
        let started_at_ms = match (&self.discord.shown, &text) {
            (Some(before), Some(after)) if before.0 == after.0 => self.discord.started_at_ms,
            _ => now_ms.saturating_sub((self.player.get_state().track.position_seconds * 1000.0) as u64),
        };
        self.discord.started_at_ms = started_at_ms;
        self.discord.shown = text;
        if self.discord.send.is_none() {
            self.discord.send = platform::discord_presence();
        }
        if let Some(send) = &self.discord.send {
            send(self.discord.shown.as_ref().map(|(_, title, artist)| DiscordNowPlayingInfo {
                title: title.clone(),
                artist: artist.clone(),
                started_at_unix_ms: started_at_ms as i64,
                // Local covers are `data:` URIs, which Discord's servers can't fetch.
                album_art_url: None,
            }));
        }
    }

    /// Connects the system's media keys and overlay. `window` is the app window's handle where the system needs one.
    #[cfg(not(any(target_os = "android", target_arch = "wasm32")))]
    pub fn attach_media_controls(&mut self, window: Option<*mut std::ffi::c_void>) {
        self.media = platform::SystemMediaControls::new(window).inspect_err(|e| eprintln!("media controls unavailable: {e}")).ok();
    }

    /// Connects the browser's media keys and "now playing" display. `wake` is to pump the host.
    #[cfg(target_arch = "wasm32")]
    pub fn attach_media_controls(&mut self, wake: impl Fn() + 'static) {
        self.media = platform::SystemMediaControls::new(wake).ok();
    }

    #[cfg(not(target_os = "android"))]
    fn update_media_controls(&mut self, current: Option<(String, String, String)>) {
        use beatseam_core::media_controls::{MediaCommand, MediaState};

        let Some(media) = &self.media else { return };
        for command in media.commands() {
            let state = self.player.get_state();
            let playing = state.track.status == TrackPlayerStatus::Playing;
            match command {
                MediaCommand::Play if !playing => self.dispatch(Action::PlayPause),
                MediaCommand::Pause if playing => self.dispatch(Action::PlayPause),
                MediaCommand::Play | MediaCommand::Pause => {}
                MediaCommand::Toggle => self.dispatch(Action::PlayPause),
                MediaCommand::Next => self.dispatch(Action::NextTrack),
                MediaCommand::Previous => self.dispatch(Action::PreviousTrack),
                MediaCommand::SeekTo(position_seconds) => self.dispatch(Action::SeekTo { position_seconds }),
                MediaCommand::SeekBy(by) => {
                    self.dispatch(Action::SeekTo { position_seconds: (state.track.position_seconds + by).clamp(0.0, state.track.duration_seconds) })
                }
            }
        }
        let live = self.player.get_state();
        let state = current.map(|(_, title, artist)| MediaState {
            title,
            artist,
            duration_seconds: live.track.duration_seconds,
            position_seconds: live.track.position_seconds,
            playing: live.track.status == TrackPlayerStatus::Playing || live.pending_crossfade_file_ids.is_some(),
        });
        if let Some(media) = &mut self.media {
            media.update(state);
        }
    }

    /// Reads the open playlist's own file for the raw editor.
    fn load_raw_playlist(&mut self) {
        let open = self.app.store().read(|s| match &s.navigation.screen {
            ScreenState::Playlist(c) => Some((c.root.id.clone(), c.playlist.clone())),
            ScreenState::Library => None,
        });
        let Some((root_id, playlist)) = open else { return };
        let files = self.files.clone();
        let slot = self.raw_load.clone();
        self.spawn(async move {
            let loaded = async {
                let file = find_playlist_file(&*files, &root_id, &playlist).await.map_err(|e| e.to_string())?;
                let text = files.read_file_text(&file, Default::default()).await.map_err(|e| e.to_string())?;
                // Saving would write the replacement characters over whatever was really there.
                if text.contains('\u{fffd}') {
                    return Err("This file isn't UTF-8 text, so it can't be edited here without damaging it.".to_owned());
                }
                Ok(RawPlaylist {
                    crlf: text.contains("\r\n"),
                    text: text.replace("\r\n", "\n"),
                    root_id,
                    playlist_id: playlist.id.clone(),
                    relative_path: file.relative_path,
                    name: playlist.name.clone(),
                })
            }
            .await;
            *slot.borrow_mut() = Some(loaded);
        });
    }

    /// Lists the server's lyrics files for the current track. A local library's view asks for a file itself, so
    /// getting here without a server means it had no dialog to ask with.
    fn open_lyrics_picker(&mut self) {
        let Some(mode) = self.mode().filter(|mode| mode.is_active()) else {
            self.app.add_error("Lyrics picker", Some("Choose a lyrics file from the file dialog."));
            return;
        };
        let Some(track) = self.player.get_state().current_file_id else { return };
        *self.picker.borrow_mut() = Some(LyricsPickerInput { track_file_id: track.clone(), ..Default::default() });
        let (picker, app) = (self.picker.clone(), self.app.clone());
        self.spawn(async move {
            let source = mode.source(&track).await;
            let mut open = picker.borrow_mut();
            // Closed or reopened for another track while the server was answering.
            let Some(input) = open.as_mut().filter(|input| input.track_file_id == track) else { return };
            match source {
                Ok(source) => {
                    input.candidates = Some(source.candidates.into_iter().map(|file| (file.id, file.name)).collect());
                    input.assigned = source.assigned;
                }
                Err(e) => {
                    *open = None;
                    app.add_error("Lyrics picker", Some(&e.to_string()));
                }
            }
        });
    }

    fn assign_lyrics(&mut self, lrc_file_id: Option<String>) {
        let Some(mode) = self.mode().filter(|mode| mode.is_active()) else { return };
        let Some(track) = self.picker.borrow_mut().as_mut().filter(|input| !input.saving).map(|input| {
            input.saving = true;
            input.track_file_id.clone()
        }) else {
            return;
        };
        let (picker, app) = (self.picker.clone(), self.app.clone());
        let (details, requested) = (self.details.clone(), self.lyrics_requested.clone());
        self.spawn(async move {
            match mode.assign(&track, lrc_file_id.as_deref()).await {
                Ok(()) => {
                    if let Some(entry) = details.borrow_mut().get_mut(&track) {
                        entry.has_lyrics = lrc_file_id.is_some();
                        entry.lyrics = None;
                        entry.lyrics_loading = false;
                    }
                    requested.borrow_mut().remove(&track);
                    picker.borrow_mut().take_if(|input| input.track_file_id == track);
                }
                Err(e) => {
                    if let Some(input) = picker.borrow_mut().as_mut() {
                        input.saving = false;
                    }
                    app.add_error("Lyrics file", Some(&e.to_string()));
                }
            }
        });
    }

    fn open_lyrics_editor(&mut self) {
        let Some(current) = self.player.get_state().current_file_id else { return };
        let loader = self.loader.clone();
        let store = self.store.clone();
        let app = self.app.clone();
        let details = self.details.clone();
        // The editor's input lands through a shared slot the pump drains (the spawn runs on the local executor).
        let slot: Rc<RefCell<Option<(String, LyricsSyncInput, beatseam_core::lyrics::Tags)>>> = Rc::new(RefCell::new(None));
        let slot2 = slot.clone();
        let player = self.player.clone();
        let modality = self.input_modality;
        self.spawn(async move {
            let scopes = store.get_lyrics_scopes().await.unwrap_or_default();
            match loader.load_assigned_lyrics(&scopes, &current).await {
                Ok(Some(parsed)) => {
                    let state = player.get_state();
                    *slot2.borrow_mut() = Some((
                        current.clone(),
                        LyricsSyncInput {
                            entries: parsed.lines,
                            cursor: None,
                            position_seconds: state.track.position_seconds,
                            duration_seconds: state.track.duration_seconds,
                            modality,
                            saving: false,
                            tooltip_key: None,
                            edge_preview: None,
                            pressed_edge: None,
                        },
                        parsed.tags,
                    ));
                }
                _ => {
                    app.add_error("Lyrics editor", Some("No lyrics to sync for this track."));
                }
            }
            let _ = details;
        });
        self.pending_sync_open = Some(slot);
    }
}

impl UiHost for Host {
    fn model(&self) -> AppViewModel {
        let live = self.player.get_state();
        let mut tracks = std::mem::take(&mut *self.details.borrow_mut());
        for (id, details) in tracks.iter_mut() {
            details.offline_available = self.offline.is_available(id) || self.matches.contains(id);
        }
        let extras = AppExtras {
            now_ms: self.runtime.now_ms() as f64,
            tracks,
            next_file_id: self.player.get_next_file_id(),
            settled_current_file_id: None,
            settled_next_file_id: None,
            remote_playback: self.remote.borrow().clone(),
            server_status: self.server.borrow().as_ref().map(|m| m.get_status()),
            scanning_root_ids: self.scanning.borrow().clone(),
            is_adding_folder: self.is_adding_folder,
            continue_error: self.continue_error.clone(),
            lyrics_error: None,
        };
        let sign_in = self.sign_in.borrow().clone();
        let options = AppOptions {
            tier: ViewportTier::from_width(self.viewport_width),
            onboarding: self.show_onboarding().then(|| OnboardingInput { sign_in: sign_in.clone(), setup_required: false }),
            server_sign_in: sign_in,
            reorder_mode: self.reorder,
            selected_file_ids: self.selected.clone(),
            lyrics_sync: self.sync_input.clone().map(|mut s| {
                s.position_seconds = live.track.position_seconds;
                s.duration_seconds = live.track.duration_seconds;
                s
            }),
            notifications_open: self.notifications_open,
            lyrics_picker: self.picker.borrow().clone(),
        };
        let mut model = self.app.store().read(|s| build_app(s, &live, &extras, &options));
        *self.details.borrow_mut() = extras.tracks;
        // The shared view model has no search query (the TS screens filter before building tracks), so the
        // desktop filters the built rows by the details strings they already carry.
        let query = self.search.trim().to_lowercase();
        if !query.is_empty()
            && let Some(playlist) = &mut model.playlist
        {
            playlist
                .track_list
                .rows
                .retain(|row| row.title.to_lowercase().contains(&query) || row.subtitle.as_deref().is_some_and(|s| s.to_lowercase().contains(&query)));
        }
        {
            let mut wanted = self.covers_wanted.borrow_mut();
            wanted.clear();
            let has_art = |id: &str| self.details.borrow().get(id).is_some_and(|d| d.cover_art_uri.is_some());
            wanted.extend([live.current_file_id.clone(), self.player.get_next_file_id()].into_iter().flatten().filter(|id| !has_art(id)));
            if let Some(playlist) = &model.playlist {
                wanted.extend(playlist.track_list.rows.iter().filter(|r| r.art_uri.is_none()).map(|r| r.file_id.clone()));
            }
        }
        model
    }

    fn pump(&mut self) {
        let now = clock_ms();
        self.runtime.set_now(now);
        self.engine.poll_events();
        self.runtime.run_for(std::time::Duration::from_millis(8));
        // Every change to the player has to be published: the store mirrors it from there, and the position timer
        // only starts again on a publish.
        if self.advanced.take() {
            self.app.player_advanced();
        } else if self.player.get_state() != self.live.snapshot() {
            self.app.publish_live();
        }

        let errors: Vec<String> = self.player_errors.borrow_mut().drain(..).collect();
        for error in errors {
            self.app.add_error("Playback error", Some(&error));
        }

        if !self.details_fill_started {
            self.details_fill_started = true;
            self.spawn_fill_details(None);
        }
        // Tags read by the background pass show up as they come in, a batch at a time.
        let now_ids = {
            let mut scanned = self.scanned.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            if scanned.len() >= 16 || now.saturating_sub(self.last_details_ms) >= 500 { std::mem::take(&mut *scanned) } else { Vec::new() }
        };
        if !now_ids.is_empty() {
            self.last_details_ms = now;
            self.spawn_fill_details(Some(now_ids));
        }
        self.ensure_current_lyrics();
        self.fetch_wanted_covers();
        let current = self.current_text();
        self.update_discord(now, current.as_ref());
        #[cfg(not(target_os = "android"))]
        self.update_media_controls(current);

        let drained = self.pending_sync_open.as_ref().and_then(|slot| slot.borrow_mut().take());
        if let Some((track, input, tags)) = drained {
            self.sync_track = Some(track);
            self.sync_input = Some(input);
            self.sync_tags = tags;
            self.pending_sync_open = None;
        }

        if now.saturating_sub(self.last_remote_ms) > 30_000 {
            self.last_remote_ms = now;
            if let Some(mode) = self.mode()
                && mode.is_active()
            {
                let remote = self.remote.clone();
                self.spawn(async move {
                    if let Ok(list) = mode.other_devices_playback().await {
                        *remote.borrow_mut() = list;
                    }
                });
            }
        }
    }

    fn search_query(&self) -> String {
        self.search.clone()
    }

    fn set_search_query(&mut self, query: String) {
        self.search = query;
    }

    fn set_server_address(&mut self, address: String) {
        {
            let mut input = self.sign_in.borrow_mut();
            // What went wrong was about the address as it was.
            if address != input.address {
                input.error_message = None;
            }
            input.address = address.clone();
        }
        self.server_address = address;
    }

    fn set_viewport_width(&mut self, width: f32) {
        self.viewport_width = width;
    }

    fn toggle_notifications(&mut self) {
        self.notifications_open = !self.notifications_open;
    }

    fn take_open_url(&mut self) -> Option<String> {
        self.pending_open_url.take()
    }

    fn add_folder_path(&mut self, path: PathBuf) {
        self.is_adding_folder = true;
        match self.folders.add(&path, RootKind::Library) {
            Ok(_) => {
                let app = self.app.clone();
                self.spawn(async move {
                    let _ = app.refresh_library(false).await;
                });
            }
            Err(e) => self.app.add_error("Couldn't add that folder", Some(&e)),
        }
        self.is_adding_folder = false;
    }

    fn add_lyrics_folder_path(&mut self, path: PathBuf) {
        match self.folders.add(&path, RootKind::Lyrics) {
            Ok(root) => {
                let store = self.store.clone();
                let app = self.app.clone();
                let root_id = root.id.clone();
                self.spawn(async move {
                    let _ = store.add_lyrics_scope(beatseam_core::library_store::LyricsScope { root_id, relative_path: String::new() }).await;
                    let _ = app.refresh_library(false).await;
                });
            }
            Err(e) => self.app.add_error("Couldn't add that lyrics folder", Some(&e)),
        }
    }

    fn pick_lyrics_file_path(&mut self, path: PathBuf) {
        let Some(current) = self.player.get_state().current_file_id else { return };
        let Some((root_id, relative)) = self.root_and_relative(&path) else {
            self.app.add_error("Lyrics file", Some("that file isn't inside a library folder"));
            return;
        };
        let file_id = format!("{root_id}:{relative}");
        let store = self.store.clone();
        let details = self.details.clone();
        self.lyrics_requested.borrow_mut().remove(&current);
        self.spawn(async move {
            let _ = store.put_lyrics_assignment(&current, Some(file_id)).await;
            let mut map = details.borrow_mut();
            let entry = map.entry(current).or_default();
            entry.has_lyrics = true;
            entry.lyrics = None;
            entry.lyrics_loading = false;
        });
    }

    fn create_playlist_folder(&mut self, root_id: String, path: PathBuf) {
        let Some((_root_path, relative)) = self.relative_to_roots(&path) else {
            self.app.add_error("Create playlist", Some("that folder isn't inside this library"));
            return;
        };
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "Playlist".to_owned());
        let files = self.files.clone();
        let app = self.app.clone();
        self.spawn(async move {
            match find_playlist_candidate_tracks(&*files, &root_id, &relative, &LoftyTagReader).await {
                Ok(candidates) => match write_playlist_file(&*files, &root_id, &relative, &name, &candidates).await {
                    Ok(_) => {
                        let _ = app.refresh_library(false).await;
                    }
                    Err(e) => app.add_error("Create playlist", Some(&e.to_string())),
                },
                Err(e) => app.add_error("Create playlist", Some(&e.to_string())),
            }
        });
    }

    fn report_error(&mut self, title: &str, message: &str) {
        self.app.add_error(title, Some(message));
    }

    fn user_playlists_active(&self) -> bool {
        self.mode().is_some_and(|m| m.is_active())
    }

    fn create_user_playlist(&mut self, name: String) {
        if name.trim().is_empty() {
            return;
        }
        let callbacks = self.callbacks();
        let app = self.app.clone();
        self.spawn(async move {
            app.create_user_playlist_and_open(&name, &[], &callbacks).await;
        });
    }

    fn rename_playlist(&mut self, name: String) {
        if name.trim().is_empty() {
            return;
        }
        let app = self.app.clone();
        self.spawn(async move {
            app.rename_open_user_playlist(&name).await;
        });
    }

    fn take_raw_playlist(&mut self) -> Option<Result<RawPlaylist, String>> {
        self.raw_load.borrow_mut().take()
    }

    fn take_raw_save(&mut self) -> Option<Result<(), String>> {
        self.raw_save.borrow_mut().take()
    }

    fn save_raw_playlist(&mut self, playlist: RawPlaylist) {
        let files = self.files.clone();
        let app = self.app.clone();
        let slot = self.raw_save.clone();
        self.spawn(async move {
            let text = if playlist.crlf { playlist.text.replace('\n', "\r\n") } else { playlist.text };
            let result = files.write_file_text(&playlist.root_id, &playlist.relative_path, &text).await.map_err(|e| e.to_string());
            let saved = result.is_ok();
            *slot.borrow_mut() = Some(result);
            if !saved {
                return;
            }
            let _ = app.rescan_root(&playlist.root_id).await;
            // A rescan leaves the open screen as it was, so the playlist is opened again from what it found.
            let id = playlist.playlist_id;
            let root_id = playlist.root_id;
            let found = app.store().read(|s| {
                let ScreenState::Playlist(open) = &s.navigation.screen else { return None };
                let root = s.library.roots_with_library().into_iter().find(|r| r.root.id == root_id)?;
                let record = root.playlists.iter().find(|p| p.id == id && open.playlist.id == id)?.clone();
                Some((root.root.clone(), record))
            });
            let Some((root, record)) = found else { return };
            let tracks = app
                .store()
                .read(|s| s.library.roots_with_library().iter().find(|r| r.root.id == root.id).map(|r| r.tracks_by_id.values().cloned().collect::<Vec<_>>()));
            if let Some(tracks) = tracks {
                app.store().dispatch(move |s| s.navigation.playlist_screen_opened(PlaylistContext { root, playlist: record, tracks }));
            }
        });
    }

    fn dispatch(&mut self, action: Action) {
        match action {
            // Navigation / overlays
            Action::OpenNowPlaying => self.store_dispatch(|s| s.navigation.now_playing_open_changed(true)),
            Action::CloseNowPlaying => self.store_dispatch(|s| s.navigation.now_playing_open_changed(false)),
            Action::OpenSettings => self.store_dispatch(|s| s.navigation.settings_opened()),
            Action::CloseSettings => self.store_dispatch(|s| s.navigation.settings_closed()),
            Action::OpenServerScreen => self.store_dispatch(|s| s.navigation.server_screen_opened()),
            Action::CloseServerScreen => self.store_dispatch(|s| s.navigation.server_screen_closed()),
            Action::OpenExternalConnections => self.store_dispatch(|s| s.navigation.external_connections_opened()),
            Action::CloseExternalConnections => self.store_dispatch(|s| s.navigation.external_connections_closed()),
            Action::OpenLibrary => self.store_dispatch(|s| s.navigation.library_screen_opened()),
            Action::Back => self.go_back(),
            Action::OpenLyricsEditor => self.open_lyrics_editor(),
            Action::CloseLyricsEditor => {
                self.sync_input = None;
                self.store_dispatch(|s| s.navigation.lyrics_editor_open_changed(false));
            }
            Action::CloseLyricsPicker => {
                *self.picker.borrow_mut() = None;
                self.store_dispatch(|s| s.navigation.lyrics_picker_open_changed(false));
            }
            Action::OpenLyricsPicker => self.open_lyrics_picker(),
            Action::AssignLyrics { lrc_file_id } => self.assign_lyrics(lrc_file_id),
            Action::Backspace => {}
            Action::OpenUrl { url } => self.pending_open_url = Some(url),
            Action::OpenApprovalPage { url } => self.pending_open_url = Some(url),
            Action::CreateFirstAccount { url } => self.pending_open_url = Some(url),
            Action::ReportLyrics { file_id } => {
                let app = self.app.clone();
                if let Some(mode) = self.mode() {
                    self.spawn(async move {
                        if let Err(e) = mode.report_lyrics(&file_id, None).await {
                            app.add_error("Report lyrics", Some(&e.to_string()));
                        } else {
                            app.add_error("Lyrics reported", Some("Thanks — an admin will take a look."));
                        }
                    });
                }
            }

            // Playback
            Action::PlayTrack { file_id } => self.play_track(file_id),
            Action::PlayPause => {
                if self.player.get_state().track.status == TrackPlayerStatus::Playing {
                    self.player.pause();
                } else {
                    self.player.play();
                }
            }
            Action::NextTrack => {
                let player = self.player.clone();
                self.spawn(async move {
                    player.next(false).await;
                });
            }
            Action::PreviousTrack => {
                let player = self.player.clone();
                self.spawn(async move {
                    player.previous(false).await;
                });
            }
            Action::SeekTo { position_seconds } => self.player.seek(position_seconds),
            Action::SetVolume { volume } => {
                self.player.set_volume(volume);
                self.app.patch_playback(PlaybackPatch { volume: Some(volume), ..Default::default() }, beatseam_app::RAPID_PLAYBACK_PATCH_DEBOUNCE_MS);
            }
            Action::ToggleShuffle => {
                let enabled = !self.player.get_state().shuffle_enabled;
                self.player.set_shuffle(enabled);
                self.app.patch_playback(PlaybackPatch { shuffle_enabled: Some(enabled), ..Default::default() }, 0);
            }
            Action::CycleLoop { from } => {
                let next = match from {
                    LoopMode::Off => LoopMode::All,
                    LoopMode::All => LoopMode::One,
                    LoopMode::One => LoopMode::Off,
                };
                self.player.set_loop_mode(next);
                self.app.patch_playback(PlaybackPatch { loop_mode: Some(next), ..Default::default() }, 0);
            }
            Action::ToggleLyricsEnabled => {
                let current = self.app.store().read(|s| s.settings.values.lyrics_enabled);
                self.app.update_settings(SettingsPatch { lyrics_enabled: Some(!current), ..Default::default() });
            }

            // Library
            Action::AddFolder | Action::AddLyricsFolder | Action::AddLyricsFolderScope => {
                // Intercepted by the view's file dialog.
            }
            Action::RescanRoot { root_id } => {
                let app = self.app.clone();
                self.spawn(async move {
                    let _ = app.rescan_root(&root_id).await;
                });
            }
            Action::RemoveRoot { root_id } => {
                self.folders.remove(&root_id);
                let files = self.files.clone();
                let app = self.app.clone();
                self.spawn(async move {
                    let _ = files.revoke_root(&root_id).await;
                    let _ = app.refresh_library(false).await;
                });
            }
            Action::StartCreatePlaylist { .. } => {
                // Intercepted by the view's folder dialog.
            }
            Action::OpenUnplaylisted { root_id } => {
                let callbacks = self.callbacks();
                let app = self.app.clone();
                self.spawn(async move {
                    app.show_unplaylisted(&root_id, &callbacks).await;
                });
            }
            Action::OpenNowPlayingPlaylist => {
                let context = self.app.store().read(|s| s.navigation.playing_context.clone());
                if let Some(context) = context {
                    let callbacks = self.callbacks();
                    self.app.open_playlist(context, &callbacks);
                }
            }
            Action::OpenPlaylist { root_id, playlist_id } => {
                if let Some(context) = self.context_for(&root_id, &playlist_id) {
                    let callbacks = self.callbacks();
                    self.app.open_playlist(context, &callbacks);
                }
            }
            Action::ContinueOnDevice { device_id } => {
                let remote = self.remote.borrow().iter().find(|r| r.device_id == device_id).cloned();
                if let Some(remote) = remote {
                    let app = self.app.clone();
                    self.spawn(async move {
                        if let Err(e) = app.continue_playback(&remote).await {
                            app.add_error("Couldn't continue playback", Some(&e));
                        }
                    });
                } else {
                    self.continue_error = Some("That device's playback is no longer available.".into());
                }
            }
            Action::RemoveLyricsScope { root_id, relative_path } => {
                let store = self.store.clone();
                let app = self.app.clone();
                self.spawn(async move {
                    let _ = store.remove_lyrics_scope(&root_id, &relative_path).await;
                    let _ = app.refresh_library(false).await;
                });
            }

            // Playlist screen
            Action::ToggleReorderMode => {
                self.reorder = !self.reorder;
                if !self.reorder {
                    self.selected.clear();
                }
            }
            Action::ToggleSelectTrack { file_id } => {
                if !self.selected.insert(file_id.clone()) {
                    self.selected.remove(&file_id);
                }
            }
            Action::RemoveSelectedTracks => {
                let ids: Vec<String> = self.selected.drain().collect();
                let callbacks = self.callbacks();
                let app = self.app.clone();
                self.reorder = false;
                self.spawn(async move {
                    app.remove_open_playlist_tracks(&ids, &callbacks).await;
                });
            }
            Action::EditRawPlaylist => self.load_raw_playlist(),
            // The view asks for the name and calls `rename_playlist`.
            Action::RenamePlaylist => {}
            Action::DeletePlaylist => {
                let app = self.app.clone();
                self.spawn(async move {
                    app.delete_open_user_playlist().await;
                });
            }
            Action::AddPendingTrackToPlaylist { playlist_id, at_start } => {
                let record =
                    self.app.store().read(|s| s.library.roots_with_library().iter().flat_map(|r| r.playlists.iter()).find(|p| p.id == playlist_id).cloned());
                if let Some(record) = record {
                    let callbacks = self.callbacks();
                    let app = self.app.clone();
                    self.spawn(async move {
                        app.add_pending_track_to_playlist(&record, at_start, &callbacks).await;
                    });
                }
            }
            Action::OpenAddToPlaylistDialog { file_id } => {
                let track = self.app.store().read(|s| {
                    s.library
                        .roots_with_library()
                        .iter()
                        .find_map(|r| r.tracks_by_id.get(&file_id).cloned())
                        .or_else(|| s.navigation.playing_context.as_ref().and_then(|c| c.tracks.iter().find(|t| t.file_id == file_id).cloned()))
                });
                self.store_dispatch(move |s| s.navigation.add_to_playlist_track_set(track));
            }
            Action::DismissAddToPlaylistDialog => {
                self.store_dispatch(|s| s.navigation.add_to_playlist_track_set(None));
            }

            // Settings
            Action::SetTheme { theme_mode } => {
                self.app.update_settings(SettingsPatch { theme_mode: Some(theme_mode), ..Default::default() });
            }
            Action::SetAccent { accent_id } => {
                self.app.update_settings(SettingsPatch { accent_color: Some(accent_id), ..Default::default() });
            }
            Action::SetVolumeNormalization { enabled } => {
                self.app.update_settings(SettingsPatch { volume_normalization_enabled: Some(enabled), ..Default::default() });
            }
            Action::SetCrossfadeSeconds { seconds } => {
                self.player.set_crossfade_seconds(seconds);
                self.app.update_settings(SettingsPatch { crossfade_seconds: Some(seconds), ..Default::default() });
            }
            Action::SetShowVolumeButtonOnNowPlaying { enabled } => {
                self.app.update_settings(SettingsPatch { show_volume_button_on_now_playing: Some(enabled), ..Default::default() });
            }
            Action::SetDiscordRichPresence { enabled } => {
                self.app.update_settings(SettingsPatch { discord_rich_presence_enabled: Some(enabled), ..Default::default() });
            }
            Action::ResetSettings => {
                self.app.reset_settings(ThemeMode::Light);
            }
            Action::CloseResetConfirm => {}

            // Server
            Action::SyncServer => {
                let app = self.app.clone();
                self.spawn(async move {
                    app.sync_server_library().await;
                });
            }
            // In the browser the account, and signing out of it, live on the server's own pages.
            Action::SignOutServer | Action::ManageAccount if platform::SAME_ORIGIN => {
                self.pending_open_url = Some("/account".to_owned());
            }
            Action::SignOutServer => {
                let app = self.app.clone();
                if let Some(mode) = self.mode() {
                    self.spawn(async move {
                        let _ = mode.sign_out().await;
                        let _ = app.refresh_library(false).await;
                    });
                }
            }
            Action::ManageAccount => {
                if let Some(mode) = self.mode() {
                    let url = mode.get_status().url;
                    if !url.is_empty() {
                        self.pending_open_url = Some(url);
                    }
                }
            }
            Action::SetCacheOnPlay { enabled } => {
                let offline = self.offline.clone();
                self.spawn(async move {
                    let _ = offline.set_cache_on_play(enabled).await;
                });
            }
            Action::SetStorageBudget { bytes } => {
                let offline = self.offline.clone();
                self.spawn(async move {
                    let _ = offline.set_budget_bytes(bytes).await;
                });
            }
            Action::ResumeOfflineDownloads => self.offline.resume(),
            Action::ClearDownloads => {
                let offline = self.offline.clone();
                self.spawn(async move {
                    offline.clear().await;
                });
            }

            // Notifications
            Action::DismissNotification { id } => self.app.dismiss_notification(&id),
            Action::ClearNotifications => self.app.clear_all_notifications(),
            Action::RunNotificationAction { id } => self.app.run_notification_action(&id),
            Action::CloseNotifications => self.notifications_open = false,

            // Server sign-in / onboarding
            Action::SignIn { address } => self.sign_in(address),
            Action::CancelSignIn => {
                if let Some(handle) = self.sign_in_abort.borrow_mut().take() {
                    handle.abort();
                }
                self.sign_in.borrow_mut().phase = SignInPhase::Idle;
                self.sign_in.borrow_mut().pending_code = None;
            }
            Action::UseLocalFolders => {
                self.onboarding_dismissed = true;
                let store = self.store.clone();
                self.spawn(async move {
                    let _ = store.put_setting(ONBOARDING_DONE_KEY, "1").await;
                });
            }

            // Lyrics sync editor
            Action::SyncMark => self.sync_mark(),
            Action::SyncBack => self.sync_back(),
            Action::SyncBreak => self.sync_break(),
            Action::SyncSkip => self.sync_skip(),
            Action::SyncSave => self.sync_save(),
            Action::SyncCancel => {
                self.sync_input = None;
                self.sync_track = None;
            }
            Action::SyncSeekBy { delta_seconds } => {
                let state = self.player.get_state();
                let next = (state.track.position_seconds + delta_seconds).clamp(0.0, state.track.duration_seconds.max(0.0));
                self.player.seek(next);
                if let Some(input) = &mut self.sync_input {
                    input.position_seconds = next;
                }
            }
        }
    }
}

impl Host {
    fn go_back(&mut self) {
        if self.sync_input.is_some() {
            self.sync_input = None;
            self.sync_track = None;
            return;
        }
        let (external, server, settings, now_open, is_playlist) = self.app.store().read(|s| {
            (
                s.navigation.external_connections_open,
                s.navigation.server_screen_open,
                s.navigation.settings_open,
                s.navigation.now_playing_open,
                matches!(s.navigation.screen, ScreenState::Playlist(_)),
            )
        });
        if external {
            self.store_dispatch(|s| s.navigation.external_connections_closed());
        } else if server {
            self.store_dispatch(|s| s.navigation.server_screen_closed());
        } else if settings {
            self.store_dispatch(|s| s.navigation.settings_closed());
        } else if now_open && ViewportTier::from_width(self.viewport_width) == ViewportTier::Narrow {
            self.store_dispatch(|s| s.navigation.now_playing_open_changed(false));
        } else if is_playlist {
            self.store_dispatch(|s| s.navigation.library_screen_opened());
        }
    }

    fn play_track(&mut self, file_id: String) {
        let context = self.app.store().read(|s| {
            let contains = |c: &PlaylistContext| c.tracks.iter().any(|t| t.file_id == file_id);
            match &s.navigation.screen {
                ScreenState::Playlist(c) if contains(c) => Some(c.clone()),
                _ => s.navigation.playing_context.as_ref().filter(|c| contains(c)).cloned(),
            }
        });
        let context = context.or_else(|| {
            let found = self.app.store().read(|s| {
                s.library
                    .roots_with_library()
                    .iter()
                    .find_map(|r| r.playlists.iter().find(|p| p.track_file_ids.contains(&file_id)).map(|p| (r.root.id.clone(), p.id.clone())))
            });
            found.and_then(|(root_id, playlist_id)| self.context_for(&root_id, &playlist_id))
        });
        let Some(context) = context else {
            self.app.add_error("Play track", Some("That track isn't in a playlist here."));
            return;
        };
        let callbacks = self.callbacks();
        self.app.open_playlist(context.clone(), &callbacks);
        self.store_dispatch(|s| s.navigation.playing_context_set_from_screen());
        let ids: Vec<String> = context.ordered_tracks().into_iter().map(|t| t.file_id).collect();
        let player = self.player.clone();
        let app = self.app.clone();
        let patch = PlaybackPatch {
            playlist_id: Some(Some(context.playlist.id.clone())),
            root_id: Some(Some(context.root.id.clone())),
            current_track_file_id: Some(Some(file_id.clone())),
            ..Default::default()
        };
        self.spawn(async move {
            player.set_playlist(ids, Some(&file_id), PlaylistOptions::default()).await;
            player.play();
            app.patch_playback(patch, 0);
            app.player_advanced();
        });
    }

    fn sign_in(&mut self, address: String) {
        let address = if address.trim().is_empty() { self.server_address.clone() } else { address };
        let Some(mode) = self.mode() else {
            self.app.add_error("Sign in", Some("The server connection isn't ready yet."));
            return;
        };
        {
            let mut input = self.sign_in.borrow_mut();
            input.phase = SignInPhase::Starting;
            input.error_message = None;
            input.address = address.clone();
        }
        let handle = AbortHandle::new();
        let signal = handle.signal();
        *self.sign_in_abort.borrow_mut() = Some(handle);
        let cell = self.sign_in.clone();
        let cancelled = signal.clone();
        let app = self.app.clone();
        self.spawn(async move {
            let progress_cell = cell.clone();
            let result = mode
                .sign_in_with_device_code(
                    &address,
                    move |progress| {
                        let mut input = progress_cell.borrow_mut();
                        match progress {
                            DeviceSignInProgress::Code { user_code, verification_uri, .. } => {
                                input.phase = SignInPhase::AwaitingApproval;
                                input.pending_code = Some((user_code, verification_uri));
                            }
                            DeviceSignInProgress::Waiting => {
                                if input.phase == SignInPhase::Starting {
                                    input.phase = SignInPhase::AwaitingApproval;
                                }
                            }
                        }
                    },
                    Some(&signal),
                )
                .await;
            // Cancelled: the form is already reset, or belongs to a newer attempt.
            if cancelled.is_aborted() {
                return;
            }
            {
                let mut input = cell.borrow_mut();
                input.pending_code = None;
                match &result {
                    Ok(DeviceSignInResult::SignedIn { .. }) => input.phase = SignInPhase::Idle,
                    Ok(DeviceSignInResult::Denied) => input.phase = SignInPhase::Denied,
                    Ok(DeviceSignInResult::Expired) => input.phase = SignInPhase::Expired,
                    Err(e) => {
                        input.phase = SignInPhase::Failed;
                        input.error_message = Some(e.to_string());
                    }
                }
            }
            if matches!(result, Ok(DeviceSignInResult::SignedIn { .. })) {
                app.sync_server_library().await;
            }
        });
    }

    fn sync_mark(&mut self) {
        let Some(cursor) = self.sync_cursor() else { return };
        if let Some(input) = &mut self.sync_input
            && cursor < input.entries.len()
        {
            let at = input.position_seconds;
            input.entries[cursor].time_seconds = Some(at);
            input.cursor = Some(cursor + 1);
        }
    }

    fn sync_back(&mut self) {
        let Some(cursor) = self.sync_cursor() else { return };
        if cursor == 0 {
            return;
        }
        if let Some(input) = &mut self.sync_input {
            input.entries[cursor - 1].time_seconds = None;
            input.cursor = Some(cursor - 1);
        }
    }

    fn sync_break(&mut self) {
        let Some(cursor) = self.sync_cursor() else { return };
        if let Some(input) = &mut self.sync_input
            && cursor < input.entries.len()
        {
            let at = input.position_seconds;
            input.entries.insert(cursor, beatseam_core::lyrics::LyricLine { time_seconds: Some(at), text: String::new(), translation: None });
            input.cursor = Some(cursor + 1);
        }
    }

    fn sync_skip(&mut self) {
        let Some(cursor) = self.sync_cursor() else { return };
        if let Some(input) = &mut self.sync_input
            && cursor < input.entries.len()
        {
            input.entries.remove(cursor);
        }
    }

    fn sync_save(&mut self) {
        let (Some(input), Some(track)) = (self.sync_input.clone(), self.sync_track.clone()) else { return };
        let entries = input.entries.clone();
        let tags = std::mem::take(&mut self.sync_tags);
        if let Some(input) = &mut self.sync_input {
            input.saving = true;
        }
        let loader = self.loader.clone();
        let store = self.store.clone();
        let files = self.files.clone();
        let app = self.app.clone();
        let details = self.details.clone();
        let server = self.mode().filter(|mode| mode.is_active());
        let requested = self.lyrics_requested.clone();
        self.spawn(async move {
            // The next look at the track loads what was just written.
            let reload = |details: &mut HashMap<String, TrackDetails>| {
                if let Some(entry) = details.get_mut(&track) {
                    entry.lyrics = None;
                    entry.lyrics_loading = false;
                }
                requested.borrow_mut().remove(&track);
            };
            // A server's library has its lyrics files on the server, which keeps their tags itself.
            if let Some(mode) = server {
                let lines: Vec<EditedLine> = entries.iter().map(|line| EditedLine { time_seconds: line.time_seconds, text: line.text.clone() }).collect();
                match mode.save(&track, &lines).await {
                    Ok(()) => reload(&mut details.borrow_mut()),
                    Err(e) => app.add_error("Save lyrics", Some(&e.to_string())),
                }
                return;
            }
            let scopes = store.get_lyrics_scopes().await.unwrap_or_default();
            let resolved = loader.resolve_assigned_lyrics_file(&scopes, &track).await;
            match resolved {
                Ok(Some((_file_id, file))) => {
                    let text = format_lrc(&entries, &tags);
                    let root_id = file.id.split(':').next().unwrap_or_default().to_owned();
                    match files.write_file_text(&root_id, &file.relative_path, &text).await {
                        Ok(()) => reload(&mut details.borrow_mut()),
                        Err(e) => app.add_error("Save lyrics", Some(&e.to_string())),
                    }
                }
                _ => app.add_error("Save lyrics", Some("No lyrics file is assigned to this track yet.")),
            }
        });
        // The sync overlay closes on save (the TS screen finishes back on Now Playing); clearing here keeps the
        // model in sync even though the write itself lands on the executor.
        self.sync_input = None;
        self.sync_track = None;
    }

    /// `(granted root id, root-relative path)` for a picked absolute path, by longest persisted-root prefix.
    fn root_and_relative(&self, path: &Path) -> Option<(String, String)> {
        let canonical = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
        let clean = PathBuf::from(canonical.to_string_lossy().trim_start_matches(r"\\?\").to_owned());
        let mut best: Option<(String, String)> = None;
        for (id, root) in self.folders.entries() {
            let root_clean = std::fs::canonicalize(&root).unwrap_or_else(|_| root.clone());
            let root_clean = PathBuf::from(root_clean.to_string_lossy().trim_start_matches(r"\\?\").to_owned());
            if let Ok(relative) = clean.strip_prefix(&root_clean) {
                let relative = relative.to_string_lossy().replace('\\', "/");
                if best.as_ref().is_none_or(|(_, r)| relative.len() < r.len()) {
                    best = Some((id, relative));
                }
            }
        }
        best
    }

    fn relative_to_roots(&self, path: &Path) -> Option<(PathBuf, String)> {
        let canonical = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
        let clean = PathBuf::from(canonical.to_string_lossy().trim_start_matches(r"\\?\").to_owned());
        for (_id, root) in self.folders.entries() {
            let root_clean = std::fs::canonicalize(&root).unwrap_or_else(|_| root.clone());
            let root_clean = PathBuf::from(root_clean.to_string_lossy().trim_start_matches(r"\\?\").to_owned());
            if let Ok(relative) = clean.strip_prefix(&root_clean) {
                return Some((root_clean, relative.to_string_lossy().replace('\\', "/")));
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_clock_is_calendar_time() {
        // Some time after 2020, and nowhere near "milliseconds since start".
        assert!(super::clock_ms() > 1_577_836_800_000);
    }
}
