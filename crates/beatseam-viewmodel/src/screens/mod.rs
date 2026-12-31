//! Per-screen view models. Every struct here is plain derived data plus the actions its controls dispatch; no
//! screen contains I/O or toolkit state.

pub mod app;
pub mod library;
pub mod lyrics_picker;
pub mod lyrics_sync;
pub mod mini_player;
pub mod notifications;
pub mod now_playing;
pub mod playlist;
pub mod restoring;
pub mod server;
pub mod settings;
pub mod track_list;

pub use app::{AppExtras, AppOptions, AppViewModel, HeaderModel, LyricsMenuModel, PaneState, ScreenModel, build_app, theme_mode};
pub use library::{AutomaticPlaylistModel, ContinueCardModel, LibraryModel, LyricsScopeModel, PlaylistRowModel, RootSectionModel, build_library};
pub use lyrics_picker::{LyricsCandidateModel, LyricsPickerInput, LyricsPickerModel, build_lyrics_picker};
pub use lyrics_sync::{EdgeSeekPreview, EdgeZoneModel, LegendItem, LyricsSyncInput, LyricsSyncModel, SyncInputModality, build_lyrics_sync, legend_for};
pub use mini_player::{MiniPlayerModel, build_mini_player};
pub use notifications::{NotificationBellModel, NotificationRowModel, NotificationsModel, build_notifications};
pub use now_playing::{LyricsLineModel, LyricsModel, NowPlayingModel, PlayerControlsModel, build_now_playing, current_lyrics_line_index};
pub use playlist::{PlaylistScreenModel, build_playlist_screen};
pub use restoring::{RestoringModel, RestoringStepModel, StepVisualState, build_restoring};
pub use server::{
    DeviceCodeView, OnboardingInput, OnboardingModel, ServerAccountModel, ServerScreenModel, ServerSignInInput, ServerSignInModel, SetupRequiredModel,
    SignInPhase, build_onboarding, build_server_screen, build_server_sign_in,
};
pub use settings::{AccentSwatchModel, ResetConfirmModel, SettingsChoice, SettingsLinkRow, SettingsModel, SettingsNavRow, SettingsToggle, build_settings};
pub use track_list::{TrackDetails, TrackDetailsMap, TrackListModel, TrackListOptions, TrackRowModel, build_track_list, build_track_row};
