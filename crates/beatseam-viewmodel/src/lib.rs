//! Per-screen view models, actions and design tokens shared by every UI.
//!
//! Nothing in this crate depends on a UI toolkit. A renderer (GPUI, Leptos, Compose via UniFFI) receives
//! plain data structures from here and draws them; it never computes formatted titles/durations, layout
//! decisions, design token values or control actions on its own.

#[cfg(feature = "uniffi")]
mod bindings;
#[cfg(feature = "uniffi")]
uniffi::setup_scaffolding!();

pub mod actions;
pub mod crossfade_art;
pub mod format;
pub mod host;
pub mod icon_paths;
pub mod layout;
pub mod screens;
pub mod tokens;

pub use actions::{Action, Control, Icon};
pub use beatseam_app::ThemeMode;
pub use crossfade_art::{
    CROSSFADE_ART_TRANSITION_MS, DEFAULT_ART_SIZE, LOADING_TURNS_PER_SECOND, NOW_PLAYING_ART_SIZE, TONEARM_ARM_LENGTH_FRACTION, TONEARM_LIFT_FRACTION,
    TONEARM_MOVE_MS, TURNS_PER_SONG, CrossfadeArtModel, disc_angle_deg, groove_ring_diameter_fraction, outer_groove_diameter_fraction,
    tonearm_angle_for_radius, tonearm_angle_inner_deg, tonearm_angle_outer_deg, tonearm_lifted, tonearm_rotation_deg, turns_per_second,
};
pub use host::{RawPlaylist, UiHost};
pub use icon_paths::icon_path;
pub use format::{format_ago, format_notification_ago, format_seconds};
pub use layout::{MEDIUM_MIN_WIDTH, PaneLayout, WIDE_MIN_WIDTH, ViewportTier, pane_layout};
pub use screens::*;
pub use tokens::{
    Colors, ACCENT_COLOR_OPTIONS, DEFAULT_ACCENT_COLOR, DEFAULT_ACCENT_COLOR_ID, colors_for, darken, with_alpha,
};
