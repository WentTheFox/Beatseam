//! Design tokens shared by every renderer: colours for the four themes, the accent palette, spacing, radii,
//! font sizes, explicit whole-pixel line heights and icon sizes.
//!
//! Colours mirror `packages/ui/src/theme.ts` exactly. Line heights are explicit pixel tokens (not a multiplier)
//! so GPUI, CSS and Compose agree - see the Phase 0 parity notes in `docs/rust-gpui-rewrite-plan.md`.

use beatseam_app::{ThemeMode, get_accent_color_hex};

pub use beatseam_app::{ACCENT_COLOR_OPTIONS, DEFAULT_ACCENT_COLOR, DEFAULT_ACCENT_COLOR_ID};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct Colors {
    pub background: &'static str,
    pub text: &'static str,
    pub subtle_text: &'static str,
    pub accent: &'static str,
}

/// The four fixed theme backgrounds/text colours from the TypeScript theme, with the accent resolved from the
/// settings' accent id (falling back to the signature glaucous blue for an unknown id).
pub fn colors_for(mode: ThemeMode, accent_id: &str) -> Colors {
    let accent = get_accent_color_hex(accent_id);
    match mode {
        ThemeMode::Light => Colors { background: "#ffffff", text: "#111111", subtle_text: "#111111", accent },
        ThemeMode::Flux => Colors { background: "#fbf1de", text: "#3a2c17", subtle_text: "#3a2c17", accent },
        ThemeMode::Dark => Colors { background: "#111111", text: "#f5f5f5", subtle_text: "#f5f5f5", accent },
        ThemeMode::Amoled => Colors { background: "#000000", text: "#f5f5f5", subtle_text: "#f5f5f5", accent },
    }
}

/// `rgba(r, g, b, a)` from a `#rrggbb` colour - the translucency tints/fills the TypeScript builds with `withAlpha`.
pub fn with_alpha(hex: &str, alpha: f32) -> String {
    let clean = hex.trim_start_matches('#');
    let channel = |start: usize| u8::from_str_radix(clean.get(start..start + 2).unwrap_or("00"), 16).unwrap_or(0);
    format!("rgba({}, {}, {}, {alpha})", channel(0), channel(2), channel(4))
}

/// A darkened `rgb(r, g, b)` variant of a `#rrggbb` colour - mixes toward black by `amount` (0-1), mirroring the
/// TypeScript `darken` used behind the primary transport button.
pub fn darken(hex: &str, amount: f32) -> String {
    let clean = hex.trim_start_matches('#');
    let channel = |start: usize| {
        let value = u8::from_str_radix(clean.get(start..start + 2).unwrap_or("00"), 16).unwrap_or(0) as f32;
        (value * (1.0 - amount)).round() as u8
    };
    format!("rgb({}, {}, {})", channel(0), channel(2), channel(4))
}

/// The fixed sans-serif family the visual parity fixtures bundle (see the Phase 0 parity notes): renderers must load
/// only this family for fixture captures so text shapes identically across platforms.
pub mod font_family {
    pub const SANS: &str = "IBM Plex Sans";
}

/// Spacing scale in logical pixels.
pub mod spacing {
    pub const XS: f32 = 4.0;
    pub const SM: f32 = 8.0;
    pub const MD: f32 = 12.0;
    pub const LG: f32 = 16.0;
    pub const XL: f32 = 20.0;
    pub const XXL: f32 = 24.0;
    pub const XXXL: f32 = 32.0;
    pub const HUGE: f32 = 48.0;
    /// Horizontal padding of the Now Playing content column.
    pub const NOW_PLAYING_PADDING: f32 = 24.0;
    /// Horizontal padding of the Settings/Onboarding content column.
    pub const SETTINGS_PADDING: f32 = 16.0;
    pub const ONBOARDING_PADDING: f32 = 20.0;
    /// Maximum width of a single content column (`NowPlayingScreen`, `TrackList`, Settings, ...).
    pub const MAX_CONTENT_WIDTH: f32 = 480.0;
    /// Maximum width of the mini player's inner row.
    pub const MINI_PLAYER_MAX_WIDTH: f32 = 900.0;
}

/// Corner radii in logical pixels.
pub mod radius {
    pub const SM: f32 = 4.0;
    pub const MD: f32 = 8.0;
    pub const LG: f32 = 12.0;
    pub const CARD: f32 = 10.0;
    pub const ROUND: f32 = 9999.0;
    pub const TRANSPORT: f32 = 24.0;
    pub const TRANSPORT_PRIMARY: f32 = 36.0;
    pub const SECONDARY_TRANSPORT: f32 = 18.0;
}

/// Font sizes in logical pixels.
pub mod font {
    pub const XS: f32 = 11.0;
    pub const SM: f32 = 13.0;
    pub const MD: f32 = 15.0;
    pub const LG: f32 = 17.0;
    pub const XL: f32 = 22.0;
    pub const XXL: f32 = 28.0;
    pub const CODE: f32 = 32.0;
    pub const BODY: f32 = 14.0;
    pub const TITLE: f32 = 18.0;
    pub const LABEL: f32 = 16.0;
}

/// Explicit whole-pixel line heights. Never use a multiplier across renderers: their defaults differ widely.
pub mod line_height {
    pub const SMALL: f32 = 17.0;
    pub const CAPTION: f32 = 16.0;
    pub const BODY_SMALL: f32 = 20.0;
    pub const BODY: f32 = 21.0;
    pub const LEAD: f32 = 22.0;
    pub const HEADING: f32 = 26.0;
    pub const TITLE: f32 = 31.0;
    pub const DISPLAY: f32 = 38.0;
}

/// Icon sizes in logical pixels.
pub mod icon {
    pub const XS: f32 = 13.0;
    pub const SM: f32 = 14.0;
    pub const MD: f32 = 16.0;
    pub const NAV: f32 = 18.0;
    pub const LG: f32 = 20.0;
    pub const XL: f32 = 22.0;
    pub const PLAY: f32 = 26.0;
    pub const TRANSPORT: f32 = 30.0;
}

/// Fixed control geometry in logical pixels.
pub mod control {
    pub const CIRCLE_SM: f32 = 36.0;
    pub const CIRCLE_MD: f32 = 48.0;
    pub const CIRCLE_LG: f32 = 72.0;
    /// Height of a `TrackRow` (`art` 40 + vertical padding 8 top/bottom).
    pub const TRACK_ROW_HEIGHT: f32 = 56.0;
    pub const TRACK_ROW_ART: f32 = 40.0;
    pub const MINI_PLAYER_ART: f32 = 40.0;
    pub const MINI_PLAYER_PROGRESS_HEIGHT: f32 = 2.0;
    pub const BADGE_MIN_WIDTH: f32 = 14.0;
    pub const BADGE_HEIGHT: f32 = 14.0;
    pub const SEEKBAR_HEIGHT: f32 = 4.0;
    pub const LYRIC_LINE_HEIGHT: f32 = 26.0;
}

pub const DEFAULT_ACCENT_ID: &str = DEFAULT_ACCENT_COLOR_ID;
pub const DEFAULT_ACCENT_HEX: &str = DEFAULT_ACCENT_COLOR;

/// Error/red accent used by notification errors and destructive actions in the TypeScript.
pub const ERROR: &str = "#dc2626";
/// Neutral badge colour for a notification that is only informational (no error).
pub const MUTED_BADGE: &str = "#6b7280";
/// Sign-in device-code glyph style tokens.
pub const DEVICE_CODE_LETTER_SPACING: f32 = 4.0;

/// Every accent choice as `(id, hex, selected)` for the Settings swatch row.
pub fn accent_swatches(selected_id: &str) -> Vec<(&'static str, &'static str, bool)> {
    ACCENT_COLOR_OPTIONS.iter().map(|(id, hex)| (*id, *hex, *id == selected_id)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn themes_match_the_typescript_colours() {
        assert_eq!(
            colors_for(ThemeMode::Light, DEFAULT_ACCENT_ID),
            Colors { background: "#ffffff", text: "#111111", subtle_text: "#111111", accent: "#6181b8" }
        );
        assert_eq!(colors_for(ThemeMode::Flux, DEFAULT_ACCENT_ID).background, "#fbf1de");
        assert_eq!(colors_for(ThemeMode::Flux, DEFAULT_ACCENT_ID).text, "#3a2c17");
        assert_eq!(colors_for(ThemeMode::Dark, DEFAULT_ACCENT_ID).background, "#111111");
        assert_eq!(colors_for(ThemeMode::Dark, DEFAULT_ACCENT_ID).text, "#f5f5f5");
        assert_eq!(colors_for(ThemeMode::Amoled, DEFAULT_ACCENT_ID).background, "#000000");
        assert_eq!(colors_for(ThemeMode::Light, "rose").accent, "#c15c8f");
        assert_eq!(colors_for(ThemeMode::Light, "not-a-colour").accent, DEFAULT_ACCENT_HEX);
    }

    #[test]
    fn alpha_and_darken_track_the_accent() {
        assert_eq!(with_alpha("#6181b8", 0.5), "rgba(97, 129, 184, 0.5)");
        assert_eq!(darken("#6181b8", 0.15), "rgb(82, 110, 156)");
        assert_eq!(with_alpha("bad", 0.2), "rgba(186, 0, 0, 0.2)", "matches JavaScript parseInt's partial hex parse");
    }

    #[test]
    fn swatches_mark_exactly_the_selected_id() {
        let swatches = accent_swatches("rose");
        assert_eq!(swatches.len(), 24);
        assert_eq!(swatches.iter().filter(|(_, _, selected)| *selected).map(|(id, _, _)| *id).collect::<Vec<_>>(), ["rose"]);
    }

    #[test]
    fn line_heights_are_explicit_whole_pixels() {
        for h in [
            line_height::SMALL,
            line_height::CAPTION,
            line_height::BODY_SMALL,
            line_height::BODY,
            line_height::LEAD,
            line_height::HEADING,
            line_height::TITLE,
            line_height::DISPLAY,
        ] {
            assert_eq!(h.fract(), 0.0, "{h} must be a whole pixel");
        }
    }
}
