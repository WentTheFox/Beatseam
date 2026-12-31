//! The top-level app view model: which screen/base layer is showing and all per-screen models derived from the
//! core state plus external display inputs.

use std::collections::HashSet;

use beatseam_app::{AppState, ScreenState, ThemeMode};
use beatseam_core::playback::PlaylistPlayerState;
use beatseam_server_mode::{RemotePlayback, ServerStatus};

use crate::actions::{Action, Control, Icon};
use crate::layout::{PaneLayout, ViewportTier, pane_layout};
use crate::screens::library::{LibraryModel, build_library};
use crate::screens::lyrics_picker::{LyricsPickerInput, LyricsPickerModel, build_lyrics_picker};
use crate::screens::lyrics_sync::{LyricsSyncInput, LyricsSyncModel, build_lyrics_sync};
use crate::screens::mini_player::{MiniPlayerModel, build_mini_player};
use crate::screens::notifications::{NotificationBellModel, NotificationsModel, build_notifications};
use crate::screens::now_playing::{NowPlayingModel, build_now_playing};
use crate::screens::playlist::{PlaylistScreenModel, build_playlist_screen};
use crate::screens::restoring::{RestoringModel, build_restoring};
use crate::screens::server::{OnboardingInput, OnboardingModel, ServerScreenModel, ServerSignInInput, build_onboarding, build_server_screen};
use crate::screens::settings::{SettingsModel, build_settings};
use crate::screens::track_list::TrackDetailsMap;
use crate::tokens::{Colors, colors_for};

/// Pane arrangement as `PaneState` (an alias so screen builders do not import the layout module directly).
pub type PaneState = PaneLayout;

/// The extra non-core state the view models need: display metadata/art/lyrics, the clock used for relative times,
/// other devices' playback, server status, in-flight scan ids and the settled track keys the title debounce picks.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AppExtras {
    /// Fixed clock in milliseconds (real time in the app, a frozen timestamp in fixtures).
    pub now_ms: f64,
    pub tracks: TrackDetailsMap,
    /// What `PlaylistPlayer::get_next_file_id()` currently answers (not part of `AppState` because shuffle order lives in the player).
    pub next_file_id: Option<String>,
    /// Debounced "settled" current/next track keys (`useSettledKey` after `CROSSFADE_ART_TRANSITION_MS`); `None` falls back to
    /// the outgoing/incoming track itself so a fresh build still shows the right text.
    pub settled_current_file_id: Option<String>,
    pub settled_next_file_id: Option<String>,
    pub remote_playback: Vec<RemotePlayback>,
    pub server_status: Option<ServerStatus>,
    pub scanning_root_ids: HashSet<String>,
    pub is_adding_folder: bool,
    pub continue_error: Option<String>,
    pub lyrics_error: Option<String>,
}

/// Ephemeral UI state the view models need beyond `AppState` (overlays, in-progress edits, reorder selection).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AppOptions {
    pub tier: ViewportTier,
    pub onboarding: Option<OnboardingInput>,
    pub server_sign_in: ServerSignInInput,
    pub reorder_mode: bool,
    pub selected_file_ids: HashSet<String>,
    pub lyrics_sync: Option<LyricsSyncInput>,
    pub lyrics_picker: Option<LyricsPickerInput>,
    /// Whether the notification bell's dropdown panel is showing.
    pub notifications_open: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Enum))]
pub enum ScreenModel {
    Restoring,
    Onboarding,
    Library,
    Playlist,
}

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct LyricsMenuModel {
    pub label: &'static str,
    pub icon: Icon,
    pub items: Vec<Control>,
}

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct HeaderModel {
    pub settings: Control,
    pub lyrics_menu: Option<LyricsMenuModel>,
    pub bell: NotificationBellModel,
}

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct AppViewModel {
    pub tier: ViewportTier,
    pub layout: PaneLayout,
    pub colors: Colors,
    pub screen: ScreenModel,
    pub restoring: Option<RestoringModel>,
    pub onboarding: Option<OnboardingModel>,
    pub library: Option<LibraryModel>,
    pub playlist: Option<PlaylistScreenModel>,
    pub now_playing: Option<NowPlayingModel>,
    pub mini_player: MiniPlayerModel,
    pub settings: Option<SettingsModel>,
    pub server_screen: Option<ServerScreenModel>,
    pub notifications: NotificationsModel,
    pub lyrics_sync: Option<LyricsSyncModel>,
    pub lyrics_picker: Option<LyricsPickerModel>,
    pub header: HeaderModel,
    pub reorder_mode: bool,
    pub selected_file_ids: HashSet<String>,
    pub notifications_open: bool,
}

fn build_header(state: &AppState, extras: &AppExtras, notifications: NotificationsModel) -> HeaderModel {
    let current_id = state.playback.coarse.current_file_id.as_deref();
    let has_lyrics = current_id.and_then(|id| extras.tracks.get(id)).is_some_and(|d| d.has_lyrics);
    let from_server = extras.server_status.as_ref().is_some_and(|s| s.active);
    let can_edit = extras.server_status.as_ref().is_none_or(|s| s.is_admin != Some(false));
    let lyrics_menu = if let Some(id) = current_id.filter(|_| has_lyrics) {
        let may_change = !from_server || can_edit;
        let mut items = Vec::new();
        if may_change {
            items.push(Control::new("Lyrics editor", None, Action::OpenLyricsEditor));
            items.push(Control::new("Change lyrics file...", None, Action::OpenLyricsPicker));
        }
        if from_server {
            items.push(Control::new("Report bad lyrics", None, Action::ReportLyrics { file_id: id.to_owned() }));
        }
        Some(LyricsMenuModel { label: "Lyrics", icon: Icon::Subtitles, items })
    } else {
        None
    };
    HeaderModel { settings: Control::icon(Icon::Settings, "Settings", Action::OpenSettings), lyrics_menu, bell: notifications.bell.clone() }
}

pub fn build_app(state: &AppState, live: &PlaylistPlayerState, extras: &AppExtras, options: &AppOptions) -> AppViewModel {
    let settings_values = &state.settings.values;
    let colors = colors_for(settings_values.theme_mode, &settings_values.accent_color);
    let notifications = build_notifications(state, extras);
    let header = build_header(state, extras, notifications.clone());
    let mini_player = build_mini_player(state, live, extras);

    if state.restore.is_restoring {
        return AppViewModel {
            tier: options.tier,
            layout: pane_layout(options.tier, false, state.navigation.now_playing_open),
            colors,
            screen: ScreenModel::Restoring,
            restoring: Some(build_restoring(&state.restore)),
            onboarding: None,
            library: None,
            playlist: None,
            now_playing: None,
            mini_player,
            settings: None,
            server_screen: None,
            notifications,
            lyrics_sync: None,
            lyrics_picker: None,
            header,
            reorder_mode: options.reorder_mode,
            selected_file_ids: options.selected_file_ids.clone(),
            notifications_open: options.notifications_open,
        };
    }

    if let Some(onboarding_input) = &options.onboarding {
        return AppViewModel {
            tier: options.tier,
            layout: pane_layout(options.tier, false, false),
            colors,
            screen: ScreenModel::Onboarding,
            restoring: None,
            onboarding: Some(build_onboarding(onboarding_input, colors)),
            library: None,
            playlist: None,
            now_playing: None,
            mini_player,
            settings: None,
            server_screen: None,
            notifications,
            lyrics_sync: None,
            lyrics_picker: None,
            header,
            reorder_mode: options.reorder_mode,
            selected_file_ids: options.selected_file_ids.clone(),
            notifications_open: options.notifications_open,
        };
    }

    let has_playlist_screen = matches!(state.navigation.screen, ScreenState::Playlist(_));
    let layout = pane_layout(options.tier, has_playlist_screen, state.navigation.now_playing_open);
    let pane = PaneState::from(layout.clone());
    let screen = if has_playlist_screen { ScreenModel::Playlist } else { ScreenModel::Library };
    let library = Some(build_library(state, extras));
    let playlist = build_playlist_screen(state, live, extras, options.reorder_mode, Some(&options.selected_file_ids));
    let now_playing = Some(build_now_playing(state, live, extras, pane));
    let settings = state.navigation.settings_open.then(|| build_settings(state, extras));
    let server_screen = state
        .navigation
        .server_screen_open
        .then(|| extras.server_status.as_ref().map(|status| build_server_screen(status, &options.server_sign_in, extras)))
        .flatten();
    let lyrics_sync = options.lyrics_sync.as_ref().map(build_lyrics_sync);
    let lyrics_picker = options.lyrics_picker.as_ref().map(build_lyrics_picker);

    AppViewModel {
        tier: options.tier,
        layout,
        colors,
        screen,
        restoring: None,
        onboarding: None,
        library,
        playlist,
        now_playing,
        mini_player,
        settings,
        server_screen,
        notifications,
        lyrics_sync,
        lyrics_picker,
        header,
        reorder_mode: options.reorder_mode,
        selected_file_ids: options.selected_file_ids.clone(),
        notifications_open: options.notifications_open,
    }
}

/// Convenience: the theme mode the view model's colours were resolved for.
pub fn theme_mode(state: &AppState) -> ThemeMode {
    state.settings.values.theme_mode
}

#[cfg(test)]
mod tests {
    use beatseam_app::AppState;
    use beatseam_core::library_store::LoopMode;
    use beatseam_core::playback::{PlaylistPlayerState, TrackPlayerState, TrackPlayerStatus};

    use super::*;

    fn idle_live() -> PlaylistPlayerState {
        PlaylistPlayerState {
            total_tracks: 0,
            position: -1,
            current_file_id: None,
            loop_mode: LoopMode::Off,
            shuffle_enabled: false,
            track: TrackPlayerState {
                status: TrackPlayerStatus::Idle,
                is_audible: false,
                position_seconds: 0.0,
                duration_seconds: 0.0,
                pending_incoming: None,
            },
            pending_crossfade_file_ids: None,
            is_loading_for_playback: false,
        }
    }

    #[test]
    fn restoring_takes_over_everything_else() {
        let state = AppState::default();
        assert!(state.restore.is_restoring);
        let model = build_app(&state, &idle_live(), &AppExtras::default(), &AppOptions::default());
        assert_eq!(model.screen, ScreenModel::Restoring);
        assert!(model.restoring.is_some());
        assert!(model.library.is_none() && model.now_playing.is_none());
        assert_eq!(model.layout.tier, ViewportTier::Narrow);
    }

    #[test]
    fn finished_restore_shows_the_library_with_wide_layout_panes() {
        let mut state = AppState::default();
        state.restore.finished();
        state.library.library_loaded(Vec::new());
        let options = AppOptions { tier: ViewportTier::Wide, ..Default::default() };
        let model = build_app(&state, &idle_live(), &AppExtras::default(), &options);
        assert_eq!(model.screen, ScreenModel::Library);
        assert!(model.restoring.is_none() && model.library.is_some() && model.now_playing.is_some());
        assert!(model.layout.show_library_pane && model.layout.show_playlist_pane && model.layout.now_playing_docked);
        assert!(model.now_playing.as_ref().unwrap().docked);
        assert_eq!(model.mini_player.title, "Nothing playing");
        assert!(model.settings.is_none() && model.server_screen.is_none());
    }

    #[test]
    fn onboarding_hides_the_main_screens() {
        let mut state = AppState::default();
        state.restore.finished();
        let options = AppOptions { onboarding: Some(OnboardingInput { sign_in: ServerSignInInput::default(), setup_required: false }), ..Default::default() };
        let model = build_app(&state, &idle_live(), &AppExtras::default(), &options);
        assert_eq!(model.screen, ScreenModel::Onboarding);
        assert!(model.onboarding.is_some() && model.library.is_none() && model.now_playing.is_none());
    }

    #[test]
    fn settings_and_server_screen_layers_open_from_navigation_and_header_offers_lyrics_menu() {
        let mut state = AppState::default();
        state.restore.finished();
        state.settings.values.theme_mode = ThemeMode::Flux;
        state.persistence.ready = true;
        state.persistence.playback_patched(&beatseam_app::PlaybackPatch { volume: Some(0.8), ..Default::default() });
        state.navigation.settings_opened();
        state.navigation.server_screen_opened();
        state.playback.coarse.current_file_id = Some("t".into());
        let mut extras = AppExtras::default();
        extras.tracks.insert("t".into(), crate::screens::track_list::TrackDetails { has_lyrics: true, ..Default::default() });
        extras.server_status = Some(ServerStatus {
            active: false,
            url: String::new(),
            user_name: None,
            is_admin: None,
            last_synced_at_ms: None,
            syncing: false,
            offline: false,
            error: None,
        });
        let model = build_app(&state, &idle_live(), &extras, &AppOptions::default());
        assert_eq!(model.colors.background, "#fbf1de");
        assert!(model.settings.is_some() && model.server_screen.is_some());
        let menu = model.header.lyrics_menu.unwrap();
        assert_eq!(menu.items.iter().map(|i| i.label.as_str()).collect::<Vec<_>>(), ["Lyrics editor", "Change lyrics file..."]);
        assert_eq!(model.header.settings.action, Action::OpenSettings);
    }
}
