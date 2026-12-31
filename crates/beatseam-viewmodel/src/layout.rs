//! Viewport-width layout decisions and pane arrangement shared by every platform.
//!
//! Mirrors `packages/ui/src/useViewportTier.ts` and `MultiPaneLayout.tsx`: narrow keeps a single screen plus
//! overlays; medium docks Now Playing next to the library/playlist pane; wide shows Library, Playlist and Now
//! Playing as three side-by-side panes.

/// The three responsive tiers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Enum))]
pub enum ViewportTier {
    #[default]
    Narrow,
    Medium,
    Wide,
}

/// Both the app's own ~480px column width plus breathing room for the pane divider.
pub const MEDIUM_MIN_WIDTH: f32 = 820.0;
/// Library + playlist + docked Now Playing, three columns at once.
pub const WIDE_MIN_WIDTH: f32 = 1180.0;

impl ViewportTier {
    pub fn from_width(width: f32) -> Self {
        if width >= WIDE_MIN_WIDTH {
            Self::Wide
        } else if width >= MEDIUM_MIN_WIDTH {
            Self::Medium
        } else {
            Self::Narrow
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Narrow => "narrow",
            Self::Medium => "medium",
            Self::Wide => "wide",
        }
    }

    pub fn is_docked(self) -> bool {
        !matches!(self, Self::Narrow)
    }
}

/// Which panes a renderer draws in the main content area.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct PaneLayout {
    pub tier: ViewportTier,
    pub show_library_pane: bool,
    pub show_playlist_pane: bool,
    /// On the wide tier the playlist pane's space is reserved even with no playlist open, showing this placeholder.
    pub playlist_placeholder: Option<String>,
    /// Narrow tiers only show Now Playing as a full-screen overlay when it is open; docked tiers always show it.
    pub show_now_playing_pane: bool,
    pub now_playing_docked: bool,
}

/// The layout decision from the viewport tier, whether a playlist screen is open, and (on narrow) whether the
/// Now Playing overlay is showing.
pub fn pane_layout(tier: ViewportTier, has_playlist_screen: bool, now_playing_open: bool) -> PaneLayout {
    match tier {
        ViewportTier::Narrow => PaneLayout {
            tier,
            show_library_pane: !has_playlist_screen,
            show_playlist_pane: has_playlist_screen,
            playlist_placeholder: None,
            show_now_playing_pane: now_playing_open,
            now_playing_docked: false,
        },
        ViewportTier::Medium => PaneLayout {
            tier,
            show_library_pane: !has_playlist_screen,
            show_playlist_pane: has_playlist_screen,
            playlist_placeholder: None,
            show_now_playing_pane: true,
            now_playing_docked: true,
        },
        ViewportTier::Wide => PaneLayout {
            tier,
            show_library_pane: true,
            show_playlist_pane: true,
            playlist_placeholder: (!has_playlist_screen).then(|| "Select a playlist to view its tracks.".to_owned()),
            show_now_playing_pane: true,
            now_playing_docked: true,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thresholds_match_the_typescript() {
        assert_eq!(ViewportTier::from_width(390.0), ViewportTier::Narrow);
        assert_eq!(ViewportTier::from_width(819.9), ViewportTier::Narrow);
        assert_eq!(ViewportTier::from_width(820.0), ViewportTier::Medium);
        assert_eq!(ViewportTier::from_width(1179.9), ViewportTier::Medium);
        assert_eq!(ViewportTier::from_width(1180.0), ViewportTier::Wide);
    }

    #[test]
    fn narrow_shows_one_primary_pane_and_now_playing_as_an_overlay() {
        let library = pane_layout(ViewportTier::Narrow, false, false);
        assert!(library.show_library_pane && !library.show_playlist_pane && !library.show_now_playing_pane && !library.now_playing_docked);
        let playlist = pane_layout(ViewportTier::Narrow, true, true);
        assert!(!playlist.show_library_pane && playlist.show_playlist_pane && playlist.show_now_playing_pane && !playlist.now_playing_docked);
    }

    #[test]
    fn medium_docks_now_playing_and_swaps_the_primary_pane() {
        let none = pane_layout(ViewportTier::Medium, false, false);
        assert!(none.show_library_pane && !none.show_playlist_pane && none.show_now_playing_pane && none.now_playing_docked);
        let open = pane_layout(ViewportTier::Medium, true, false);
        assert!(!open.show_library_pane && open.show_playlist_pane && open.playlist_placeholder.is_none());
    }

    #[test]
    fn wide_always_shows_three_panes_and_reserves_the_playlist_space() {
        let open = pane_layout(ViewportTier::Wide, true, false);
        assert!(open.show_library_pane && open.show_playlist_pane && open.playlist_placeholder.is_none());
        let empty = pane_layout(ViewportTier::Wide, false, false);
        assert!(empty.show_library_pane && empty.show_playlist_pane && empty.now_playing_docked);
        assert_eq!(empty.playlist_placeholder.as_deref(), Some("Select a playlist to view its tracks."));
    }
}
