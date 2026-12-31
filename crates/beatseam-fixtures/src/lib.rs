//! Deterministic fixture states for tests, screenshots and structural parity checks.
//!
//! Every fixture fixes the clock, ids, metadata, cover art, fonts and animation state. Building the same kind/tier twice
//! produces identical values, so a renderer can capture the same screen byte-for-byte across runs and platforms.

use std::collections::HashMap;

use beatseam_app::{
    AppSettings, AppState, CoarsePlayback, LibraryRootData, NotificationEntry, NotificationKind, NotificationProgress, NotificationStatus, PlaylistContext,
    SettingsState,
};
use beatseam_core::file_access::{GrantedRoot, RootKind};
use beatseam_core::library_store::{LoopMode, PlaylistRecord, TrackRecord};
use beatseam_core::lyrics::{LyricLine, ParsedLyrics, Tags};
use beatseam_core::metadata::{TrackMetadata, encode_base64};
use beatseam_core::playback::{CrossfadeFileIds, PendingIncoming, PlaylistPlayerState, TrackPlayerState, TrackPlayerStatus};
use beatseam_server_mode::{RemotePlayback, ServerStatus};
use beatseam_viewmodel::tokens;
use beatseam_viewmodel::{
    AppExtras, AppOptions, AppViewModel, LyricsSyncInput, OnboardingInput, ServerSignInInput, SignInPhase, SyncInputModality, ThemeMode, ViewportTier,
    build_app,
};

/// The fixed clock every fixture uses (2023-11-14T22:13:20Z in milliseconds).
pub const FIXED_NOW_MS: f64 = 1_700_000_000_000.0;
pub const FIXED_NOW_MS_U64: u64 = 1_700_000_000_000;
/// Fixed default playback volume for fixtures.
pub const FIXED_VOLUME: f64 = 0.6;
/// Every continuous animation a fixture renderer starts is frozen at this timestamp (milliseconds since its start).
pub const FIXED_ANIMATION_TIME_MS: u64 = 0;
/// Fixed last-modified stamp on every fixture track.
pub const FIXED_MTIME_MS: f64 = 1_690_000_000_000.0;
/// The one bundled font family fixtures declare; renderers must not fall back to system fonts during captures.
pub const FIXED_FONT_FAMILY: &str = tokens::font_family::SANS;
pub const ROOT_ID: &str = "root-music";
pub const MORNING_PLAYLIST_ID: &str = "playlist-morning";
pub const FOCUS_PLAYLIST_ID: &str = "playlist-focus";
pub const LONG_PLAYLIST_ID: &str = "playlist-long";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ParityTier {
    /// Playback-facing screens (now playing, crossfade art, track lists, mini player, lyrics): tight SSIM threshold.
    Strict,
    /// Forms and overlays (settings, sign-in, onboarding, notifications): looser threshold.
    Loose,
}

impl ParityTier {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Strict => "strict",
            Self::Loose => "loose",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Viewport {
    pub width: f32,
    pub height: f32,
    pub scale: f32,
}

impl Viewport {
    pub fn for_tier(tier: ViewportTier) -> Self {
        match tier {
            ViewportTier::Narrow => Self { width: 390.0, height: 844.0, scale: 2.0 },
            ViewportTier::Medium => Self { width: 900.0, height: 800.0, scale: 1.0 },
            ViewportTier::Wide => Self { width: 1280.0, height: 800.0, scale: 1.0 },
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FixtureKind {
    Restoring,
    EmptyLibrary,
    Onboarding,
    LibraryWithPlaylist,
    LongTrackList,
    NowPlayingLyrics,
    Crossfade,
    SettingsLight,
    SettingsFlux,
    SettingsDark,
    SettingsAmoled,
    ServerSignIn,
    LyricsSync,
    NotificationCenter,
}

impl FixtureKind {
    pub const ALL: [FixtureKind; 14] = [
        FixtureKind::Restoring,
        FixtureKind::EmptyLibrary,
        FixtureKind::Onboarding,
        FixtureKind::LibraryWithPlaylist,
        FixtureKind::LongTrackList,
        FixtureKind::NowPlayingLyrics,
        FixtureKind::Crossfade,
        FixtureKind::SettingsLight,
        FixtureKind::SettingsFlux,
        FixtureKind::SettingsDark,
        FixtureKind::SettingsAmoled,
        FixtureKind::ServerSignIn,
        FixtureKind::LyricsSync,
        FixtureKind::NotificationCenter,
    ];

    pub fn all() -> &'static [FixtureKind] {
        &Self::ALL
    }

    pub fn slug(self) -> &'static str {
        match self {
            Self::Restoring => "restoring",
            Self::EmptyLibrary => "empty-library",
            Self::Onboarding => "onboarding",
            Self::LibraryWithPlaylist => "library-with-playlist",
            Self::LongTrackList => "long-track-list",
            Self::NowPlayingLyrics => "now-playing-lyrics",
            Self::Crossfade => "crossfade",
            Self::SettingsLight => "settings-light",
            Self::SettingsFlux => "settings-flux",
            Self::SettingsDark => "settings-dark",
            Self::SettingsAmoled => "settings-amoled",
            Self::ServerSignIn => "server-sign-in",
            Self::LyricsSync => "lyrics-sync",
            Self::NotificationCenter => "notification-center",
        }
    }

    pub fn parity_tier(self) -> ParityTier {
        match self {
            Self::EmptyLibrary | Self::LibraryWithPlaylist | Self::LongTrackList | Self::NowPlayingLyrics | Self::Crossfade | Self::LyricsSync => {
                ParityTier::Strict
            }
            Self::Restoring
            | Self::Onboarding
            | Self::SettingsLight
            | Self::SettingsFlux
            | Self::SettingsDark
            | Self::SettingsAmoled
            | Self::ServerSignIn
            | Self::NotificationCenter => ParityTier::Loose,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct FixtureDescriptor {
    pub key: String,
    pub kind: FixtureKind,
    pub tier: ViewportTier,
    pub parity_tier: ParityTier,
    pub viewport: Viewport,
    pub font_family: &'static str,
    pub animation_time_ms: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Fixture {
    pub kind: FixtureKind,
    pub tier: ViewportTier,
    pub state: AppState,
    pub live: PlaylistPlayerState,
    pub extras: AppExtras,
    pub options: AppOptions,
    pub viewport: Viewport,
    pub font_family: &'static str,
    pub animation_time_ms: u64,
}

impl Fixture {
    pub fn view_model(&self) -> AppViewModel {
        build_app(&self.state, &self.live, &self.extras, &self.options)
    }

    pub fn key(&self) -> String {
        format!("{}@{}", self.kind.slug(), self.tier.as_str())
    }

    pub fn descriptor(&self) -> FixtureDescriptor {
        FixtureDescriptor {
            key: self.key(),
            kind: self.kind,
            tier: self.tier,
            parity_tier: self.kind.parity_tier(),
            viewport: self.viewport,
            font_family: self.font_family,
            animation_time_ms: self.animation_time_ms,
        }
    }
}

/// Every fixture kind at every layout tier, in a stable order.
pub fn catalog() -> Vec<Fixture> {
    let mut out = Vec::with_capacity(FixtureKind::ALL.len() * 3);
    for kind in FixtureKind::ALL {
        for tier in [ViewportTier::Narrow, ViewportTier::Medium, ViewportTier::Wide] {
            out.push(fixture(kind, tier));
        }
    }
    out
}

/// Build one fixture. Deterministic: no wall clock, randomness or iteration over hash maps affects output.
pub fn fixture(kind: FixtureKind, tier: ViewportTier) -> Fixture {
    let mut options = AppOptions { tier, ..Default::default() };
    let mut extras = AppExtras { now_ms: FIXED_NOW_MS, ..Default::default() };
    let mut state;
    let live;

    match kind {
        FixtureKind::Restoring => {
            state = base_state(Vec::new(), Vec::new(), ThemeMode::Light);
            state.restore = Default::default();
            state.restore.lyrics_scopes_known(true);
            state.restore.step_advanced(beatseam_app::RestoringStep::ListingFolders);
            state.restore.step_advanced(beatseam_app::RestoringStep::ScanningLibrary);
            state.restore.step_advanced(beatseam_app::RestoringStep::ScanningLyrics);
            state.restore.step_advanced(beatseam_app::RestoringStep::RestoringPlayback);
            live = idle_live();
        }
        FixtureKind::EmptyLibrary => {
            state = base_state(Vec::new(), Vec::new(), ThemeMode::Light);
            state.library.granted_roots_loaded(Vec::new());
            state.library.library_loaded(Vec::new());
            extras.server_status = Some(inactive_server());
            live = idle_live();
        }
        FixtureKind::Onboarding => {
            state = base_state(Vec::new(), Vec::new(), ThemeMode::Light);
            state.library.granted_roots_loaded(Vec::new());
            state.library.library_loaded(Vec::new());
            extras.server_status = Some(inactive_server());
            options.onboarding = Some(OnboardingInput {
                sign_in: ServerSignInInput { address: "https://music.example.com".into(), ..Default::default() },
                setup_required: false,
            });
            live = idle_live();
        }
        FixtureKind::LibraryWithPlaylist => {
            let tracks = make_tracks(12);
            let playlists = base_playlists();
            state = base_state(tracks.clone(), playlists.clone(), ThemeMode::Light);
            let context = PlaylistContext { root: fixture_root(), playlist: playlists[0].clone(), tracks: tracks.clone() };
            state.navigation.playing_context_set(Some(context));
            live = make_live(Some(0), tracks.len(), TrackPlayerStatus::Playing, 47.0, seed(0).duration, LoopMode::Off, false);
            sync_coarse(&mut state, &live);
            extras.tracks = details_map(tracks.len());
            extras.next_file_id = Some(file_id(1));
            extras.server_status = Some(inactive_server());
            extras.remote_playback = vec![RemotePlayback {
                device_id: "device-kitchen".into(),
                device_name: "Kitchen Speaker".into(),
                updated_at_ms: FIXED_NOW_MS - 10_000.0,
                playlist_id: MORNING_PLAYLIST_ID.into(),
                root_id: Some(ROOT_ID.into()),
                current_track_file_id: file_id(1),
                position_seconds: 83.0,
                loop_mode: LoopMode::Off,
                shuffle_enabled: false,
                shuffle_order: None,
                playing: true,
            }];
        }
        FixtureKind::LongTrackList => {
            let tracks = make_tracks(40);
            let playlist = PlaylistRecord {
                id: LONG_PLAYLIST_ID.into(),
                root_id: ROOT_ID.into(),
                file_id: format!("{LONG_PLAYLIST_ID}.m3u8"),
                name: "Long Mix".into(),
                track_file_ids: tracks.iter().map(|t| t.file_id.clone()).collect(),
            };
            state = base_state(tracks.clone(), vec![playlist.clone()], ThemeMode::Light);
            let context = PlaylistContext { root: fixture_root(), playlist, tracks: tracks.clone() };
            state.navigation.playlist_screen_opened(context.clone());
            state.navigation.playing_context_set(Some(context));
            live = make_live(Some(15), tracks.len(), TrackPlayerStatus::Playing, 73.0, seed(15).duration, LoopMode::All, false);
            sync_coarse(&mut state, &live);
            extras.tracks = details_map(tracks.len());
            extras.next_file_id = Some(file_id(16));
            extras.server_status = Some(inactive_server());
        }
        FixtureKind::NowPlayingLyrics => {
            let tracks = make_tracks(8);
            let playlists = base_playlists();
            state = base_state(tracks.clone(), playlists.clone(), ThemeMode::Light);
            let context = PlaylistContext { root: fixture_root(), playlist: playlists[0].clone(), tracks: tracks.clone() };
            state.navigation.playing_context_set(Some(context));
            state.navigation.now_playing_open_changed(true);
            live = make_live(Some(0), tracks.len(), TrackPlayerStatus::Playing, 24.0, seed(0).duration, LoopMode::Off, false);
            sync_coarse(&mut state, &live);
            extras.tracks = details_map(tracks.len());
            extras.next_file_id = Some(file_id(1));
            extras.server_status = Some(inactive_server());
        }
        FixtureKind::Crossfade => {
            let tracks = make_tracks(8);
            let playlists = base_playlists();
            state = base_state(tracks.clone(), playlists.clone(), ThemeMode::Light);
            let context = PlaylistContext { root: fixture_root(), playlist: playlists[0].clone(), tracks: tracks.clone() };
            state.navigation.playing_context_set(Some(context));
            state.navigation.now_playing_open_changed(true);
            live = PlaylistPlayerState {
                total_tracks: tracks.len(),
                position: 0,
                current_file_id: Some(file_id(0)),
                loop_mode: LoopMode::Off,
                shuffle_enabled: false,
                track: TrackPlayerState {
                    status: TrackPlayerStatus::Playing,
                    is_audible: true,
                    position_seconds: 180.0,
                    duration_seconds: seed(0).duration,
                    pending_incoming: Some(PendingIncoming { position_seconds: 4.0, duration_seconds: seed(1).duration, fade_duration_seconds: 8.0 }),
                },
                pending_crossfade_file_ids: Some(CrossfadeFileIds { outgoing: file_id(0), incoming: file_id(1) }),
                is_loading_for_playback: false,
            };
            sync_coarse(&mut state, &live);
            extras.tracks = details_map(tracks.len());
            extras.next_file_id = Some(file_id(1));
            extras.server_status = Some(inactive_server());
        }
        FixtureKind::SettingsLight | FixtureKind::SettingsFlux | FixtureKind::SettingsDark | FixtureKind::SettingsAmoled => {
            let theme = match kind {
                FixtureKind::SettingsLight => ThemeMode::Light,
                FixtureKind::SettingsFlux => ThemeMode::Flux,
                FixtureKind::SettingsDark => ThemeMode::Dark,
                FixtureKind::SettingsAmoled => ThemeMode::Amoled,
                _ => unreachable!(),
            };
            let tracks = make_tracks(12);
            state = base_state(tracks.clone(), base_playlists(), theme);
            state.navigation.settings_opened();
            live = idle_live();
            extras.tracks = details_map(tracks.len());
            extras.server_status = Some(inactive_server());
        }
        FixtureKind::ServerSignIn => {
            state = base_state(Vec::new(), Vec::new(), ThemeMode::Light);
            state.navigation.settings_opened();
            state.navigation.server_screen_opened();
            extras.server_status = Some(inactive_server());
            options.server_sign_in = ServerSignInInput { address: "https://music.example.com".into(), phase: SignInPhase::Idle, ..Default::default() };
            live = idle_live();
        }
        FixtureKind::LyricsSync => {
            let tracks = make_tracks(8);
            let playlists = base_playlists();
            state = base_state(tracks.clone(), playlists.clone(), ThemeMode::Light);
            let context = PlaylistContext { root: fixture_root(), playlist: playlists[0].clone(), tracks: tracks.clone() };
            state.navigation.playing_context_set(Some(context));
            state.navigation.now_playing_open_changed(true);
            state.navigation.lyrics_editor_open_changed(true);
            live = make_live(Some(0), tracks.len(), TrackPlayerStatus::Playing, 22.0, seed(0).duration, LoopMode::Off, false);
            sync_coarse(&mut state, &live);
            extras.tracks = details_map(tracks.len());
            if let Some(details) = extras.tracks.get_mut(&file_id(0)) {
                details.lyrics = Some(plain_sync_lyrics());
                details.has_lyrics = true;
            }
            extras.next_file_id = Some(file_id(1));
            extras.server_status = Some(inactive_server());
            options.lyrics_sync = Some(LyricsSyncInput {
                entries: vec![
                    LyricLine::new(Some(4.0), "City lights are waking up"),
                    LyricLine::new(Some(10.0), "We leave the quiet behind"),
                    LyricLine::new(None, "Neon signs across the avenue"),
                    LyricLine::new(None, "Every mile a different view"),
                    LyricLine::new(None, "Hold the moment, let it run"),
                    LyricLine::new(None, "Midnight drive into the sun"),
                ],
                cursor: None,
                position_seconds: 22.0,
                duration_seconds: seed(0).duration,
                modality: SyncInputModality::Touch,
                ..Default::default()
            });
        }
        FixtureKind::NotificationCenter => {
            let tracks = make_tracks(12);
            let playlists = base_playlists();
            state = base_state(tracks.clone(), playlists.clone(), ThemeMode::Light);
            let context = PlaylistContext { root: fixture_root(), playlist: playlists[0].clone(), tracks: tracks.clone() };
            state.navigation.playing_context_set(Some(context));
            live = make_live(Some(0), tracks.len(), TrackPlayerStatus::Paused, 31.0, seed(0).duration, LoopMode::Off, false);
            sync_coarse(&mut state, &live);
            extras.tracks = details_map(tracks.len());
            extras.next_file_id = Some(file_id(1));
            extras.server_status = Some(inactive_server());
            options.notifications_open = true;
            state.notifications.items = vec![
                NotificationEntry {
                    id: "notif-error-1".into(),
                    kind: NotificationKind::Error,
                    title: "Couldn't play that track".into(),
                    detail: Some("The file could not be decoded.".into()),
                    created_at: FIXED_NOW_MS_U64 - 300_000,
                    progress: None,
                    action_label: None,
                    status: None,
                },
                NotificationEntry {
                    id: "notif-scan".into(),
                    kind: NotificationKind::Progress,
                    title: "Scanning library".into(),
                    detail: None,
                    created_at: FIXED_NOW_MS_U64 - 125_000,
                    progress: Some(NotificationProgress { current: 12, total: 40, done: false }),
                    action_label: Some("Cancel".into()),
                    status: None,
                },
                NotificationEntry {
                    id: "notif-lyrics".into(),
                    kind: NotificationKind::Progress,
                    title: "Matching lyrics".into(),
                    detail: None,
                    created_at: FIXED_NOW_MS_U64 - 30_000,
                    progress: None,
                    action_label: None,
                    status: Some(NotificationStatus::Queued),
                },
                NotificationEntry {
                    id: "notif-meta".into(),
                    kind: NotificationKind::Progress,
                    title: "Reading metadata".into(),
                    detail: None,
                    created_at: FIXED_NOW_MS_U64 - 7_200_000,
                    progress: Some(NotificationProgress { current: 40, total: 40, done: true }),
                    action_label: None,
                    status: None,
                },
            ];
        }
    }

    Fixture {
        kind,
        tier,
        state,
        live,
        extras,
        options,
        viewport: Viewport::for_tier(tier),
        font_family: FIXED_FONT_FAMILY,
        animation_time_ms: FIXED_ANIMATION_TIME_MS,
    }
}

// ---------------------------------------------------------------- seeded data

fn fixture_root() -> GrantedRoot {
    GrantedRoot { id: ROOT_ID.into(), display_name: "Music".into(), kind: RootKind::Library, removable: true }
}

pub fn file_id(index: usize) -> String {
    format!("file-{:04}", index + 1)
}

struct Seed {
    title: String,
    artist: &'static str,
    album: &'static str,
    duration: f64,
}

const TITLES: [&str; 12] = [
    "Midnight Drive",
    "Golden Hour",
    "Paper Lanterns",
    "Slow Rivers",
    "Neon Avenue",
    "Static Bloom",
    "Afterglow",
    "Glass Harbor",
    "Quiet Machines",
    "Maps of Morning",
    "Velvet Signal",
    "Open Skies",
];
const SUFFIXES: [&str; 4] = ["", " II", " III", " IV"];
const ARTISTS: [&str; 6] = ["The Fixture Band", "Paper Cities", "Lumen", "Night Archive", "Aster & Co.", "Mono Lake"];
const ALBUMS: [&str; 6] = ["Fixture Nights", "Small Hours", "Signal / Noise", "Northern Lines", "Soft Static", "Daybreak"];

fn seed(index: usize) -> Seed {
    let title = format!("{}{}", TITLES[index % TITLES.len()], SUFFIXES[(index / TITLES.len()) % SUFFIXES.len()]);
    Seed { title, artist: ARTISTS[index % ARTISTS.len()], album: ALBUMS[index % ALBUMS.len()], duration: 214.0 + ((index * 17) % 140) as f64 }
}

fn make_track(index: usize) -> TrackRecord {
    let s = seed(index);
    TrackRecord {
        file_id: file_id(index),
        root_id: ROOT_ID.into(),
        relative_path: format!("{}/{:02} - {}.mp3", s.artist, index + 1, s.title),
        size_bytes: 4_000_000 + index as u64 * 1_024,
        last_modified_ms: FIXED_MTIME_MS,
        // One deliberately missing placeholder in the 12+ track lists, so missing-row rendering is exercised.
        missing: index == 11,
    }
}

fn make_tracks(count: usize) -> Vec<TrackRecord> {
    (0..count).map(make_track).collect()
}

fn make_metadata(index: usize, track: &TrackRecord) -> TrackMetadata {
    let s = seed(index);
    TrackMetadata {
        file_id: track.file_id.clone(),
        title: Some(s.title),
        artists: vec![s.artist.to_owned()],
        album: Some(s.album.to_owned()),
        duration_seconds: Some(s.duration),
        size_bytes: track.size_bytes,
        last_modified_ms: track.last_modified_ms,
        parser_version: 1,
        content_hash: Some(format!("fixture-hash-{index:04}")),
    }
}

const COVER_COLORS: [&str; 8] = ["#6181b8", "#c15c8f", "#c1765c", "#5cc176", "#8f5cc1", "#5ca8c1", "#c1a85c", "#5cc1c1"];

fn cover_art(index: usize) -> String {
    let base = COVER_COLORS[index % COVER_COLORS.len()];
    let inner = COVER_COLORS[(index + 3) % COVER_COLORS.len()];
    let svg = format!(
        "<svg xmlns='http://www.w3.org/2000/svg' width='256' height='256'><rect width='256' height='256' fill='{base}'/><circle cx='128' cy='128' r='72' fill='{inner}'/><rect x='116' y='20' width='24' height='216' fill='#ffffff' fill-opacity='0.25'/></svg>"
    );
    format!("data:image/svg+xml;base64,{}", encode_base64(svg.as_bytes()))
}

fn midnight_lyrics() -> ParsedLyrics {
    let lines: [(&str, Option<&str>); 12] = [
        ("City lights are waking up", None),
        ("We leave the quiet behind", Some("Nous laissons le calme derrière nous")),
        ("Windows down, the radio hums", None),
        ("Neon signs across the avenue", Some("Les néons traversent l'avenue")),
        ("Every mile a different view", None),
        ("Hold the moment, let it run", None),
        ("Midnight drive into the sun", None),
        ("Headlights paint the open road", Some("Les phares peignent la route")),
        ("Carry nothing but the glow", None),
        ("Every mile a different view", None),
        ("Hold the moment, let it run", None),
        ("Midnight drive into the sun", None),
    ];
    let parsed_lines = lines
        .iter()
        .enumerate()
        .map(|(i, (text, translation))| LyricLine { translation: translation.map(str::to_owned), ..LyricLine::new(Some(i as f64 * 8.0), *text) })
        .collect();
    ParsedLyrics { synced: true, tags: Tags::from([("ti", "Midnight Drive"), ("ar", "The Fixture Band")]), lines: parsed_lines }
}

fn golden_lyrics() -> ParsedLyrics {
    let lines: [(&str, Option<&str>); 6] = [
        ("Morning breaks in amber light", None),
        ("Golden hour, hold on tight", Some("L'heure dorée, tiens bon")),
        ("Shadows lean across the wall", None),
        ("We were never meant to fall", None),
        ("Golden hour, hold on tight", None),
        ("Morning breaks in amber light", None),
    ];
    ParsedLyrics {
        synced: true,
        tags: Tags::from([("ti", "Golden Hour"), ("ar", "Paper Cities")]),
        lines: lines
            .iter()
            .enumerate()
            .map(|(i, (text, translation))| LyricLine { translation: translation.map(str::to_owned), ..LyricLine::new(Some(i as f64 * 10.0), *text) })
            .collect(),
    }
}

fn plain_lyrics_for(title: &str) -> ParsedLyrics {
    ParsedLyrics {
        synced: false,
        tags: Tags::from([("ti", title)]),
        lines: vec![
            LyricLine::new(None, format!("First verse of {title}.")),
            LyricLine::new(None, format!("Second line of {title}.")),
            LyricLine::new(None, format!("Final line of {title}.")),
        ],
    }
}

fn plain_sync_lyrics() -> ParsedLyrics {
    let lines = [
        "City lights are waking up",
        "We leave the quiet behind",
        "Neon signs across the avenue",
        "Every mile a different view",
        "Hold the moment, let it run",
        "Midnight drive into the sun",
    ];
    ParsedLyrics { synced: false, tags: Tags::from([("ti", "Midnight Drive")]), lines: lines.iter().map(|t| LyricLine::new(None, *t)).collect() }
}

fn details_map(count: usize) -> HashMap<String, beatseam_viewmodel::TrackDetails> {
    let mut map = HashMap::new();
    for index in 0..count {
        let track = make_track(index);
        let lyrics = match index {
            0 => Some(midnight_lyrics()),
            1 => Some(golden_lyrics()),
            i if i % 4 == 0 => Some(plain_lyrics_for(&seed(i).title)),
            _ => None,
        };
        map.insert(
            track.file_id.clone(),
            beatseam_viewmodel::TrackDetails {
                metadata: Some(make_metadata(index, &track)),
                cover_art_uri: Some(cover_art(index)),
                has_lyrics: lyrics.is_some(),
                lyrics,
                lyrics_loading: false,
                offline_available: index % 5 == 0,
                decode_failed: false,
            },
        );
    }
    map
}

fn playlist(id: &str, name: &str, indices: &[usize]) -> PlaylistRecord {
    PlaylistRecord {
        id: id.into(),
        root_id: ROOT_ID.into(),
        file_id: format!("{id}.m3u8"),
        name: name.into(),
        track_file_ids: indices.iter().map(|i| file_id(*i)).collect(),
    }
}

fn base_playlists() -> Vec<PlaylistRecord> {
    vec![playlist(MORNING_PLAYLIST_ID, "Morning Mix", &[0, 1, 2, 3, 4, 5, 6, 7]), playlist(FOCUS_PLAYLIST_ID, "Focus Flow", &[8, 9, 10, 11])]
}

fn applied_settings(theme: ThemeMode) -> SettingsState {
    SettingsState { values: AppSettings { theme_mode: theme, ..Default::default() }, loaded: true }
}

fn base_state(tracks: Vec<TrackRecord>, playlists: Vec<PlaylistRecord>, theme: ThemeMode) -> AppState {
    let mut state = AppState::default();
    state.restore.finished();
    state.settings = applied_settings(theme);
    state.persistence.ready = true;
    state.persistence.state.volume = FIXED_VOLUME;
    let root = fixture_root();
    state.library.granted_roots_loaded(vec![root.clone()]);
    state.library.library_loaded(vec![LibraryRootData { root, playlists, tracks }]);
    state
}

fn make_live(
    current_index: Option<usize>,
    total_tracks: usize,
    status: TrackPlayerStatus,
    position: f64,
    duration: f64,
    loop_mode: LoopMode,
    shuffle_enabled: bool,
) -> PlaylistPlayerState {
    PlaylistPlayerState {
        total_tracks,
        position: current_index.map_or(-1, |i| i as i64),
        current_file_id: current_index.map(file_id),
        loop_mode,
        shuffle_enabled,
        track: TrackPlayerState {
            status,
            is_audible: status == TrackPlayerStatus::Playing,
            position_seconds: position,
            duration_seconds: duration,
            pending_incoming: None,
        },
        pending_crossfade_file_ids: None,
        is_loading_for_playback: false,
    }
}

fn idle_live() -> PlaylistPlayerState {
    make_live(None, 0, TrackPlayerStatus::Idle, 0.0, 0.0, LoopMode::Off, false)
}

fn sync_coarse(state: &mut AppState, live: &PlaylistPlayerState) {
    state.playback.synced(CoarsePlayback::from(live));
}

fn inactive_server() -> ServerStatus {
    ServerStatus { active: false, url: String::new(), user_name: None, is_admin: None, last_synced_at_ms: None, syncing: false, offline: false, error: None }
}

#[cfg(test)]
mod tests {
    use beatseam_viewmodel::{Action, ScreenModel, StepVisualState};

    use super::*;

    fn find(kind: FixtureKind, tier: ViewportTier) -> Fixture {
        fixture(kind, tier)
    }

    #[test]
    fn catalog_is_deterministic_unique_and_covers_every_kind_at_every_tier() {
        let a = catalog();
        let b = catalog();
        assert_eq!(a, b);
        assert_eq!(a.len(), FixtureKind::ALL.len() * 3);
        let mut keys: Vec<String> = a.iter().map(Fixture::key).collect();
        keys.sort();
        keys.dedup();
        assert_eq!(keys.len(), a.len());
        for tier in [ViewportTier::Narrow, ViewportTier::Medium, ViewportTier::Wide] {
            assert_eq!(tier, fixture(FixtureKind::NowPlayingLyrics, tier).tier);
        }
        for f in &a {
            assert_eq!(f.font_family, "IBM Plex Sans");
            assert_eq!(f.animation_time_ms, FIXED_ANIMATION_TIME_MS);
            assert_eq!(f.view_model(), f.view_model(), "building twice is identical");
            let descriptor = f.descriptor();
            assert_eq!(descriptor.key, f.key());
            assert_eq!(descriptor.animation_time_ms, 0);
            assert!(descriptor.viewport.width >= 320.0 && descriptor.viewport.height >= 640.0);
            assert!(!descriptor.parity_tier.as_str().is_empty());
        }
    }

    #[test]
    fn every_fixture_builds_on_every_tier_with_the_requested_layout() {
        for f in catalog() {
            let vm = f.view_model();
            assert_eq!(vm.tier, f.tier);
            assert_eq!(vm.layout.tier, f.tier);
            assert_eq!(vm.colors, colors_of(f.kind));
        }
    }

    fn colors_of(kind: FixtureKind) -> beatseam_viewmodel::Colors {
        let theme = match kind {
            FixtureKind::SettingsFlux => ThemeMode::Flux,
            FixtureKind::SettingsDark => ThemeMode::Dark,
            FixtureKind::SettingsAmoled => ThemeMode::Amoled,
            _ => ThemeMode::Light,
        };
        beatseam_viewmodel::colors_for(theme, beatseam_viewmodel::DEFAULT_ACCENT_COLOR_ID)
    }

    #[test]
    fn restoring_shows_the_checklist_with_lyrics_scopes() {
        let vm = find(FixtureKind::Restoring, ViewportTier::Narrow).view_model();
        assert_eq!(vm.screen, ScreenModel::Restoring);
        let restoring = vm.restoring.unwrap();
        assert_eq!(restoring.steps.len(), 5);
        assert_eq!(restoring.steps[0].state, StepVisualState::Done);
        assert_eq!(restoring.steps[1].state, StepVisualState::Done);
        assert_eq!(restoring.steps[2].state, StepVisualState::Done);
        assert_eq!(restoring.steps[3].label, "Restoring playback");
        assert_eq!(restoring.steps[3].state, StepVisualState::Current);
        assert_eq!(restoring.steps[4].state, StepVisualState::Pending);
    }

    #[test]
    fn empty_library_offers_add_folder_and_wide_reserves_playlist_space() {
        let vm = find(FixtureKind::EmptyLibrary, ViewportTier::Narrow).view_model();
        assert_eq!(vm.screen, ScreenModel::Library);
        let library = vm.library.as_ref().unwrap();
        assert!(library.roots.is_empty() && !library.is_loading_roots);
        assert_eq!(library.add_folder.as_ref().unwrap().action, Action::AddFolder);
        assert_eq!(library.add_folder.as_ref().unwrap().label, "Add Folder");
        assert!(vm.now_playing.as_ref().unwrap().disabled);
        assert_eq!(vm.mini_player.title, "Nothing playing");
        let wide = find(FixtureKind::EmptyLibrary, ViewportTier::Wide).view_model();
        assert_eq!(wide.layout.playlist_placeholder.as_deref(), Some("Select a playlist to view its tracks."));
    }

    #[test]
    fn onboarding_shows_the_sign_in_form_and_setup_link() {
        let vm = find(FixtureKind::Onboarding, ViewportTier::Narrow).view_model();
        assert_eq!(vm.screen, ScreenModel::Onboarding);
        let onboarding = vm.onboarding.unwrap();
        assert_eq!(onboarding.title, "Welcome to Beatseam");
        let sign_in = onboarding.sign_in.unwrap();
        assert!(sign_in.sign_in.enabled);
        assert_eq!(sign_in.sign_in.action, Action::SignIn { address: "https://music.example.com".into() });
        assert_eq!(onboarding.create_account_link.unwrap().action, Action::CreateFirstAccount { url: "https://music.example.com/setup".into() });
        assert_eq!(onboarding.use_local_folders.action, Action::UseLocalFolders);
        assert!(vm.library.is_none());
    }

    #[test]
    fn library_with_playlist_shows_roots_playlists_continue_cards_and_mini_player() {
        let f = find(FixtureKind::LibraryWithPlaylist, ViewportTier::Narrow);
        let vm = f.view_model();
        let library = vm.library.as_ref().unwrap();
        let section = &library.roots[0];
        assert_eq!(section.display_name, "Music");
        let names: Vec<&str> = section.playlists.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["Morning Mix", "Focus Flow"]);
        assert_eq!(section.playlists[0].track_count_label, "8 track(s)");
        assert_eq!(section.playlists[0].action, Action::OpenPlaylist { root_id: ROOT_ID.into(), playlist_id: MORNING_PLAYLIST_ID.into() });
        assert_eq!(section.automatic.iter().map(|a| a.label.as_str()).collect::<Vec<_>>(), ["Now Playing", "Unplaylisted"]);
        let card = &library.continue_elsewhere[0];
        assert_eq!(card.heading, "Playing now on Kitchen Speaker");
        assert_eq!(card.title, "Golden Hour - Paper Cities");
        assert!(card.meta.starts_with("1:23 in") && card.meta.contains("tap to play"));
        let now = vm.now_playing.as_ref().unwrap();
        assert_eq!(now.title, "Midnight Drive \u{2022} The Fixture Band");
        assert_eq!(now.up_next_title.as_deref(), Some("Golden Hour \u{2022} Paper Cities"));
        let mini = &vm.mini_player;
        assert_eq!(mini.title, "Midnight Drive");
        assert_eq!(mini.artist.as_deref(), Some("The Fixture Band"));
        assert!(mini.art_uri.as_deref().unwrap().starts_with("data:image/svg+xml;base64,"));
        assert_eq!(mini.play_pause.label, "Pause");
        assert_eq!(mini.volume, FIXED_VOLUME);
    }

    #[test]
    fn long_track_list_has_forty_rows_metadata_and_a_missing_placeholder() {
        let vm = find(FixtureKind::LongTrackList, ViewportTier::Narrow).view_model();
        let playlist = vm.playlist.unwrap();
        assert_eq!(playlist.title, "Long Mix");
        assert_eq!(playlist.track_list.rows.len(), 40);
        assert_eq!(playlist.track_list.search_placeholder, "Search tracks.");
        let row = &playlist.track_list.rows[0];
        assert_eq!(row.title, "Midnight Drive");
        assert_eq!(row.subtitle.as_deref(), Some("The Fixture Band - Fixture Nights"));
        assert_eq!(row.duration_label.as_deref(), Some("3:34"));
        assert!(row.has_lyrics && row.offline_available);
        assert!(playlist.track_list.rows[11].is_missing);
        assert!(!playlist.track_list.rows[11].has_lyrics);
        let current = &playlist.track_list.rows[15];
        assert!(current.is_current && current.is_playing);
        assert_eq!(current.primary_action, Action::PlayTrack { file_id: file_id(15) });
        assert_eq!(playlist.track_list.toolbar[0].label, "Reorder");
    }

    #[test]
    fn now_playing_fixture_highlights_the_mid_track_lyric_line() {
        let f = find(FixtureKind::NowPlayingLyrics, ViewportTier::Narrow);
        assert!(f.state.navigation.now_playing_open);
        let vm = f.view_model();
        assert!(vm.layout.show_now_playing_pane);
        let now = vm.now_playing.unwrap();
        assert_eq!(now.title, "Midnight Drive \u{2022} The Fixture Band");
        assert_eq!(now.up_next_title.as_deref(), Some("Golden Hour \u{2022} Paper Cities"));
        assert_eq!((now.position_label.as_str(), now.duration_label.as_str()), ("0:24", "3:34"));
        assert!(now.seek_enabled && !now.is_loading);
        assert_eq!(now.art.current_art_uri.as_deref(), Some(cover_art(0).as_str()));
        assert_eq!(now.art.next_art_uri.as_deref(), Some(cover_art(1).as_str()));
        let lyrics = now.lyrics.unwrap();
        assert!(lyrics.available && lyrics.synced);
        assert_eq!(lyrics.current_line_index, Some(3));
        let current = &lyrics.lines[3];
        assert!(current.is_current && current.opacity == 1.0);
        assert_eq!(current.text, "Neon signs across the avenue");
        assert_eq!(current.translation.as_deref(), Some("Les néons traversent l'avenue"));
        assert!((current.translation_opacity.unwrap() - 0.75).abs() < 1e-6);
        assert_eq!(lyrics.lines[2].opacity, 0.35);
        assert!((lyrics.lines[4].opacity - 0.85).abs() < 1e-6);
    }

    #[test]
    fn crossfade_fixture_freezes_the_art_and_gains_at_half_progress() {
        let vm = find(FixtureKind::Crossfade, ViewportTier::Narrow).view_model();
        let now = vm.now_playing.unwrap();
        assert!(now.art.crossfading && !now.art.tonearm_lifted);
        // Equal-power curve at fraction 0.5 over an 8 s fade (the core curve's eased values, not a plain sqrt(1/2)).
        assert!((now.art.current_gain - 0.671_559_f32).abs() < 1e-4, "{}", now.art.current_gain);
        assert!((now.art.next_gain - 0.740_951_1_f32).abs() < 1e-4, "{}", now.art.next_gain);
        assert!((now.art.current_gain.powi(2) + now.art.next_gain.powi(2) - 1.0).abs() < 1e-4);
        assert_eq!((now.position_label.as_str(), now.duration_label.as_str()), ("0:04", "3:51"));
        assert!(!now.seek_enabled, "seeking is disabled while crossfading");
        assert_eq!(now.lyrics_track_key.as_deref(), Some(file_id(1).as_str()));
        assert_eq!(now.title, "Midnight Drive \u{2022} The Fixture Band");
        assert_eq!(now.up_next_title.as_deref(), Some("Golden Hour \u{2022} Paper Cities"));
        assert!((now.art.tonearm_rotation_deg - beatseam_viewmodel::tonearm_angle_outer_deg()).abs() < 1e-4);
        assert_eq!(now.art.next_art_uri.as_deref(), Some(cover_art(1).as_str()));
        assert!(!now.controls.disabled);
    }

    #[test]
    fn settings_fixtures_cover_each_theme_with_expected_colours() {
        let cases = [
            (FixtureKind::SettingsLight, ThemeMode::Light, "#ffffff", "Light"),
            (FixtureKind::SettingsFlux, ThemeMode::Flux, "#fbf1de", "Flux"),
            (FixtureKind::SettingsDark, ThemeMode::Dark, "#111111", "Dark"),
            (FixtureKind::SettingsAmoled, ThemeMode::Amoled, "#000000", "AMOLED"),
        ];
        for (kind, theme, background, label) in cases {
            let vm = find(kind, ViewportTier::Narrow).view_model();
            assert_eq!(vm.colors.background, background);
            let settings = vm.settings.unwrap();
            assert_eq!(settings.theme_choices.iter().find(|c| c.selected).unwrap().label, label);
            assert_eq!(settings.theme_choices.iter().find(|c| c.selected).unwrap().action, Action::SetTheme { theme_mode: theme });
            assert_eq!(settings.accent_swatches.iter().filter(|s| s.selected).map(|s| s.id).collect::<Vec<_>>(), ["glaucous"]);
            assert_eq!(settings.crossfade_value_label, "8s");
            assert_eq!(settings.volume_value_label, "60%");
            assert_eq!(settings.server_row.as_ref().unwrap().value.as_deref(), Some("Not connected"));
            assert!(settings.server_hint.is_some());
        }
    }

    #[test]
    fn server_sign_in_fixture_shows_an_editable_address_and_enabled_sign_in() {
        let vm = find(FixtureKind::ServerSignIn, ViewportTier::Narrow).view_model();
        let screen = vm.server_screen.unwrap();
        assert_eq!(screen.title, "Beatseam server");
        assert!(screen.active.is_none());
        let form = screen.sign_in.unwrap();
        assert_eq!(form.address.as_deref(), Some("https://music.example.com"));
        assert!(form.address_editable && form.sign_in.enabled);
        assert_eq!(form.sign_in.action, Action::SignIn { address: "https://music.example.com".into() });
        assert!(form.cancel.is_none() && form.awaiting.is_none());
    }

    #[test]
    fn lyrics_sync_fixture_resumes_at_the_first_untimed_line() {
        let vm = find(FixtureKind::LyricsSync, ViewportTier::Narrow).view_model();
        let sync = vm.lyrics_sync.unwrap();
        assert_eq!(sync.cursor, 2);
        assert!(!sync.finished && !sync.saving);
        assert_eq!(sync.progress_label, "Line 3 of 6");
        assert_eq!(sync.previous_text.as_deref(), Some("We leave the quiet behind"));
        assert_eq!(sync.current_text, "Neon signs across the avenue");
        assert_eq!(sync.next_text.as_deref(), Some("Every mile a different view"));
        assert_eq!((sync.position_label.as_str(), sync.duration_label.as_str()), ("0:22", "3:34"));
        assert_eq!(sync.legend.iter().map(|l| l.label).collect::<Vec<_>>(), ["mark", "break", "back", "skip"]);
        assert!(sync.back.enabled && sync.skip_line.enabled && sync.insert_break.enabled);
        assert!(vm.now_playing.unwrap().editor_open);
    }

    #[test]
    fn notification_center_fixture_formats_all_rows_and_shows_the_badge() {
        let vm = find(FixtureKind::NotificationCenter, ViewportTier::Narrow).view_model();
        assert!(vm.notifications_open);
        let notifications = vm.notifications;
        assert_eq!(notifications.bell.count, 4);
        assert_eq!(notifications.bell.badge_text.as_deref(), Some("4"));
        assert!(notifications.bell.has_actionable);
        assert_eq!(notifications.rows[0].meta_label, "5m ago");
        assert!(notifications.rows[0].expandable && notifications.rows[0].is_error);
        assert_eq!(notifications.rows[1].meta_label, "12/40 - 30% - 2m ago");
        assert!(notifications.rows[1].show_progress_bar);
        assert_eq!(notifications.rows[1].action.as_ref().unwrap().label, "Cancel");
        assert_eq!(notifications.rows[2].meta_label, "Queued - just now");
        assert_eq!(notifications.rows[3].meta_label, "40/40 - done - 2h ago");
        assert!(notifications.clear_all.enabled);
        assert_eq!(vm.mini_player.play_pause.label, "Play");
    }
}
