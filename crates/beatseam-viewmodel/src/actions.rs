//! Actions a control dispatches and the canonical icon each control shows.
//!
//! The view models carry these values; each renderer turns [`Action`] variants into calls on the app layer
//! (`beatseam-app` thunks / store dispatch) and draws [`Icon`] from the matching MDI glyph.

use beatseam_app::ThemeMode;
use beatseam_core::library_store::LoopMode;

/// Canonical MDI icon names (the `@mdi/js` export name, e.g. `mdiPlay`). Renderers map these to their own
/// representation: SVG paths on GPUI/web, generated vectors on Compose.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Enum))]
pub enum Icon {
    Back,
    Play,
    Pause,
    SkipNext,
    SkipPrevious,
    Shuffle,
    Repeat,
    RepeatOnce,
    VolumeOff,
    VolumeLow,
    VolumeMedium,
    VolumeHigh,
    Settings,
    Bell,
    Close,
    Check,
    Plus,
    Minus,
    Refresh,
    Folder,
    FolderMusic,
    PlaylistMusic,
    MusicNote,
    Subtitles,
    Edit,
    Delete,
    Download,
    ChevronUp,
    ChevronDown,
    Alert,
    AlertOutline,
    ProgressClock,
    ExternalLink,
    SwapVertical,
    Undo,
    KeyboardReturn,
    Backspace,
    ArrowDownBold,
    ArrowUpBold,
    GestureSwipeUp,
    GestureSwipeDown,
    GestureSwipeHorizontal,
    GestureTap,
    FastForward,
    Rewind,
    FolderPlus,
    PlaylistPlus,
    Lock,
}

impl Icon {
    pub fn mdi_name(self) -> &'static str {
        match self {
            Self::Back => "mdiArrowLeft",
            Self::Play => "mdiPlay",
            Self::Pause => "mdiPause",
            Self::SkipNext => "mdiSkipNext",
            Self::SkipPrevious => "mdiSkipPrevious",
            Self::Shuffle => "mdiShuffle",
            Self::Repeat => "mdiRepeat",
            Self::RepeatOnce => "mdiRepeatOnce",
            Self::VolumeOff => "mdiVolumeOff",
            Self::VolumeLow => "mdiVolumeLow",
            Self::VolumeMedium => "mdiVolumeMedium",
            Self::VolumeHigh => "mdiVolumeHigh",
            Self::Settings => "mdiCog",
            Self::Bell => "mdiBellOutline",
            Self::Close => "mdiClose",
            Self::Check => "mdiCheck",
            Self::Plus => "mdiPlus",
            Self::Minus => "mdiMinus",
            Self::Refresh => "mdiRefresh",
            Self::Folder => "mdiFolder",
            Self::FolderMusic => "mdiFolderMusic",
            Self::PlaylistMusic => "mdiPlaylistMusic",
            Self::MusicNote => "mdiMusicNote",
            Self::Subtitles => "mdiSubtitles",
            Self::Edit => "mdiPencilOutline",
            Self::Delete => "mdiTrashCanOutline",
            Self::Download => "mdiDownload",
            Self::ChevronUp => "mdiChevronUp",
            Self::ChevronDown => "mdiChevronDown",
            Self::Alert => "mdiAlertCircle",
            Self::AlertOutline => "mdiAlertCircleOutline",
            Self::ProgressClock => "mdiProgressClock",
            Self::ExternalLink => "mdiOpenInNew",
            Self::SwapVertical => "mdiSwapVertical",
            Self::Undo => "mdiUndo",
            Self::KeyboardReturn => "mdiKeyboardReturn",
            Self::Backspace => "mdiBackspaceOutline",
            Self::ArrowDownBold => "mdiArrowDownBold",
            Self::ArrowUpBold => "mdiArrowUpBold",
            Self::GestureSwipeUp => "mdiGestureSwipeUp",
            Self::GestureSwipeDown => "mdiGestureSwipeDown",
            Self::GestureSwipeHorizontal => "mdiGestureSwipeHorizontal",
            Self::GestureTap => "mdiGestureTap",
            Self::FastForward => "mdiFastForward",
            Self::Rewind => "mdiRewind",
            Self::FolderPlus => "mdiFolderPlus",
            Self::PlaylistPlus => "mdiPlaylistPlus",
            Self::Lock => "mdiLock",
        }
    }
}

/// Every user action a screen control can dispatch. Variants carry the id/value the app layer needs, so a
/// thin renderer never has to reconstruct one from local UI state.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Enum))]
pub enum Action {
    // Navigation / overlays
    OpenNowPlaying,
    CloseNowPlaying,
    OpenSettings,
    CloseSettings,
    OpenServerScreen,
    CloseServerScreen,
    OpenExternalConnections,
    CloseExternalConnections,
    OpenLyricsEditor,
    OpenLyricsPicker,
    CloseLyricsEditor,
    CloseLyricsPicker,
    /// Gives the picker's track that `.lrc` file, or none.
    AssignLyrics {
        lrc_file_id: Option<String>,
    },
    Back,
    OpenLibrary,
    Backspace,
    OpenUrl {
        url: String,
    },
    ReportLyrics {
        file_id: String,
    },
    // Playback
    PlayTrack {
        file_id: String,
    },
    PlayPause,
    NextTrack,
    PreviousTrack,
    SeekTo {
        position_seconds: f64,
    },
    SetVolume {
        volume: f64,
    },
    ToggleShuffle,
    CycleLoop {
        from: LoopMode,
    },
    ToggleLyricsEnabled,
    // Library
    AddFolder,
    AddLyricsFolder,
    RescanRoot {
        root_id: String,
    },
    RemoveRoot {
        root_id: String,
    },
    StartCreatePlaylist {
        root_id: String,
    },
    OpenUnplaylisted {
        root_id: String,
    },
    OpenNowPlayingPlaylist,
    OpenPlaylist {
        root_id: String,
        playlist_id: String,
    },
    ContinueOnDevice {
        device_id: String,
    },
    RemoveLyricsScope {
        root_id: String,
        relative_path: String,
    },
    AddLyricsFolderScope,
    // Playlist screen
    ToggleReorderMode,
    ToggleSelectTrack {
        file_id: String,
    },
    RemoveSelectedTracks,
    EditRawPlaylist,
    RenamePlaylist,
    DeletePlaylist,
    AddPendingTrackToPlaylist {
        playlist_id: String,
        at_start: bool,
    },
    OpenAddToPlaylistDialog {
        file_id: String,
    },
    DismissAddToPlaylistDialog,
    // Settings
    SetTheme {
        theme_mode: ThemeMode,
    },
    SetAccent {
        accent_id: String,
    },
    SetVolumeNormalization {
        enabled: bool,
    },
    SetCrossfadeSeconds {
        seconds: f64,
    },
    SetShowVolumeButtonOnNowPlaying {
        enabled: bool,
    },
    SetDiscordRichPresence {
        enabled: bool,
    },
    ResetSettings,
    CloseResetConfirm,
    // Server
    SyncServer,
    SignOutServer,
    ManageAccount,
    SetCacheOnPlay {
        enabled: bool,
    },
    SetStorageBudget {
        bytes: u64,
    },
    ResumeOfflineDownloads,
    ClearDownloads,
    // Notifications
    DismissNotification {
        id: String,
    },
    ClearNotifications,
    RunNotificationAction {
        id: String,
    },
    CloseNotifications,
    // Server sign-in / onboarding
    SignIn {
        address: String,
    },
    CancelSignIn,
    OpenApprovalPage {
        url: String,
    },
    UseLocalFolders,
    CreateFirstAccount {
        url: String,
    },
    // Lyrics sync editor
    SyncMark,
    SyncBack,
    SyncBreak,
    SyncSkip,
    SyncSave,
    SyncCancel,
    SyncSeekBy {
        delta_seconds: f64,
    },
}

/// One interactive control: its label, optional icon, action and enabled state.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct Control {
    pub label: String,
    pub icon: Option<Icon>,
    pub action: Action,
    pub enabled: bool,
}

impl Control {
    pub fn new(label: impl Into<String>, icon: Option<Icon>, action: Action) -> Self {
        Self { label: label.into(), icon, action, enabled: true }
    }

    pub fn icon(icon: Icon, label: impl Into<String>, action: Action) -> Self {
        Self::new(label, Some(icon), action)
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icon_names_are_canonical_mdi_names() {
        for icon in [Icon::Play, Icon::Pause, Icon::Settings, Icon::Bell, Icon::Subtitles, Icon::GestureSwipeUp] {
            assert!(icon.mdi_name().starts_with("mdi"), "{}", icon.mdi_name());
        }
        assert_eq!(Icon::Play.mdi_name(), "mdiPlay");
        assert_eq!(Icon::RepeatOnce.mdi_name(), "mdiRepeatOnce");
    }

    #[test]
    fn controls_default_enabled_and_chain() {
        let c = Control::icon(Icon::Plus, "Add Folder", Action::AddFolder);
        assert!(c.enabled);
        let c = c.enabled(false);
        assert!(!c.enabled);
        assert_eq!(c.label, "Add Folder");
    }
}
