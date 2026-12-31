//! The tap-to-sync manual lyrics timing screen.

use beatseam_core::lyrics::LyricLine;

use crate::actions::{Action, Control, Icon};
use crate::format::format_seconds;

/// How many upcoming lines to preview below the current one.
pub const UPCOMING_PREVIEW_COUNT: usize = 5;
/// Swipe distance threshold in pixels below which a gesture is a tap.
pub const SWIPE_THRESHOLD_PX: f32 = 24.0;
/// Drag distance that reaches full preview intensity.
pub const DRAG_PREVIEW_COMMIT_PX: f32 = 110.0;
pub const DRAG_MAX_SLIDE_PX: f32 = 48.0;
pub const REVEAL_BAR_MAX_PX: f32 = 72.0;
pub const EDGE_ZONE_WIDTH_PX: f32 = 64.0;
pub const EDGE_SEEK_STEP_SECONDS: f64 = 5.0;
pub const EDGE_TAP_STREAK_WINDOW_MS: u64 = 700;
pub const EDGE_FAST_SEEK_INTERVAL_MS: u64 = 200;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Enum))]
pub enum SyncInputModality {
    #[default]
    Touch,
    Keyboard,
}

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct LegendItem {
    pub key: &'static str,
    pub icon: Icon,
    pub label: &'static str,
    pub description: &'static str,
}

pub fn legend_for(modality: SyncInputModality) -> Vec<LegendItem> {
    match modality {
        SyncInputModality::Keyboard => vec![
            LegendItem {
                key: "mark",
                icon: Icon::KeyboardReturn,
                label: "mark",
                description: "Press Enter or Space to mark the current line at the current playback position and move to the next one.",
            },
            LegendItem {
                key: "break",
                icon: Icon::ArrowDownBold,
                label: "break",
                description: "Press \u{2193} to insert a timed break here, for an instrumental gap worth marking.",
            },
            LegendItem {
                key: "back",
                icon: Icon::ArrowUpBold,
                label: "back",
                description: "Press \u{2191} to go back to the previous line and clear its mark.",
            },
            LegendItem {
                key: "skip",
                icon: Icon::Backspace,
                label: "skip",
                description: "Press Delete or Backspace to drop this line entirely, without timing it. \u{2190} and \u{2192} seek the track instead.",
            },
        ],
        SyncInputModality::Touch => vec![
            LegendItem {
                key: "mark",
                icon: Icon::GestureTap,
                label: "mark",
                description: "Tap anywhere in the lyrics area to mark the current line at the current playback position and move to the next one.",
            },
            LegendItem {
                key: "break",
                icon: Icon::GestureSwipeUp,
                label: "break",
                description: "Swipe up to insert a timed break here, for an instrumental gap worth marking.",
            },
            LegendItem {
                key: "back",
                icon: Icon::GestureSwipeDown,
                label: "back",
                description: "Swipe down to go back to the previous line and clear its mark.",
            },
            LegendItem {
                key: "skip",
                icon: Icon::GestureSwipeHorizontal,
                label: "skip",
                description: "Swipe left or right to drop this line entirely, without timing it.",
            },
        ],
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct EdgeSeekPreview {
    /// -1 backward, +1 forward.
    pub direction: i8,
    pub total_seconds: u32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct LyricsSyncInput {
    pub entries: Vec<LyricLine>,
    /// Explicit cursor; when `None`, resumes at the first untimed entry (or the end if all timed).
    pub cursor: Option<usize>,
    pub position_seconds: f64,
    pub duration_seconds: f64,
    pub modality: SyncInputModality,
    pub saving: bool,
    pub tooltip_key: Option<String>,
    pub edge_preview: Option<EdgeSeekPreview>,
    pub pressed_edge: Option<i8>,
}

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct EdgeZoneModel {
    pub direction: i8,
    pub accessibility_label: &'static str,
    pub icon: Icon,
    /// `-Ns`/`+Ns` streak preview label shown in place of the icon while a streak is active.
    pub preview_label: Option<String>,
    pub pressed: bool,
    pub disabled: bool,
}

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct LyricsSyncModel {
    pub cursor: usize,
    pub entry_count: usize,
    pub finished: bool,
    pub saving: bool,
    pub progress_label: String,
    pub done_label: &'static str,
    pub legend: Vec<LegendItem>,
    pub tooltip: Option<&'static str>,
    pub previous_text: Option<String>,
    pub current_text: String,
    pub next_text: Option<String>,
    pub upcoming: Vec<String>,
    pub all_lines_synced_label: &'static str,
    pub edge_backward: EdgeZoneModel,
    pub edge_forward: EdgeZoneModel,
    /// Down, up, left, right.
    pub reveal_labels: Vec<&'static str>,
    pub position_label: String,
    pub duration_label: String,
    pub back: Control,
    pub skip_line: Control,
    pub insert_break: Control,
    pub seek_bar_enabled: bool,
}

fn line_text(line: &LyricLine) -> String {
    if line.text.is_empty() { "(break)".to_owned() } else { line.text.clone() }
}

pub fn build_lyrics_sync(input: &LyricsSyncInput) -> LyricsSyncModel {
    let cursor = input.cursor.unwrap_or_else(|| {
        let first_untimed = input.entries.iter().position(|e| e.time_seconds.is_none());
        first_untimed.unwrap_or(input.entries.len())
    });
    let entry_count = input.entries.len();
    let finished = cursor >= entry_count;
    let previous_text = (cursor > 0).then(|| line_text(&input.entries[cursor - 1]));
    let current_text = if !finished { line_text(&input.entries[cursor]) } else { String::new() };
    let next_text = (!finished && cursor + 1 < entry_count).then(|| line_text(&input.entries[cursor + 1]));
    let upcoming: Vec<String> = if finished { Vec::new() } else { input.entries.iter().skip(cursor + 1).take(UPCOMING_PREVIEW_COUNT).map(line_text).collect() };
    let legend = legend_for(input.modality);
    let tooltip = input.tooltip_key.as_ref().and_then(|key| legend.iter().find(|item| item.key == key.as_str()).map(|item| item.description));
    let edge_zone = |direction: i8, label: &'static str, icon: Icon| {
        let preview = input.edge_preview.filter(|p| p.direction == direction).map(|p| format!("{}{}s", if direction < 0 { "-" } else { "+" }, p.total_seconds));
        EdgeZoneModel {
            direction,
            accessibility_label: label,
            icon,
            preview_label: preview,
            pressed: input.pressed_edge == Some(direction),
            disabled: input.saving,
        }
    };
    LyricsSyncModel {
        cursor,
        entry_count,
        finished,
        saving: input.saving,
        progress_label: if finished { "Done".to_owned() } else { format!("Line {} of {}", cursor + 1, entry_count) },
        done_label: "Done",
        legend,
        tooltip,
        previous_text,
        current_text,
        next_text,
        upcoming,
        all_lines_synced_label: "All lines synced",
        edge_backward: edge_zone(-1, "Seek backward", Icon::Rewind),
        edge_forward: edge_zone(1, "Seek forward", Icon::FastForward),
        reveal_labels: vec!["Break", "Back", "Skip", "Skip"],
        position_label: format_seconds(input.position_seconds),
        duration_label: format_seconds(input.duration_seconds),
        back: Control::icon(Icon::Undo, "Back", Action::SyncBack).enabled(!input.saving && cursor > 0),
        skip_line: Control::icon(Icon::Delete, "Skip line", Action::SyncSkip).enabled(!input.saving && !finished),
        insert_break: Control::icon(Icon::PlaylistPlus, "Insert break", Action::SyncBreak).enabled(!input.saving && !finished),
        seek_bar_enabled: true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(t: Option<f64>, text: &str) -> LyricLine {
        LyricLine::new(t, text)
    }

    #[test]
    fn derives_cursor_progress_neighbors_and_disabled_actions() {
        let entries = vec![line(Some(1.0), "one"), line(None, ""), line(None, "three"), line(None, "four")];
        let model = build_lyrics_sync(&LyricsSyncInput { entries: entries.clone(), position_seconds: 65.0, duration_seconds: 125.0, ..Default::default() });
        assert_eq!(model.cursor, 1);
        assert!(!model.finished);
        assert_eq!(model.progress_label, "Line 2 of 4");
        assert_eq!(model.previous_text.as_deref(), Some("one"));
        assert_eq!(model.current_text, "(break)");
        assert_eq!(model.next_text.as_deref(), Some("three"));
        assert_eq!(model.upcoming, ["three", "four"]);
        assert!(model.back.enabled && model.skip_line.enabled && model.insert_break.enabled);
        assert_eq!(model.position_label, "1:05");
        assert_eq!(model.duration_label, "2:05");

        let finished = build_lyrics_sync(&LyricsSyncInput { entries: entries.clone(), cursor: Some(4), ..Default::default() });
        assert!(finished.finished && finished.progress_label == "Done");
        assert!(finished.current_text.is_empty() && finished.next_text.is_none() && finished.upcoming.is_empty());
        assert!(!finished.skip_line.enabled && !finished.insert_break.enabled);
        let first = build_lyrics_sync(&LyricsSyncInput { entries, cursor: Some(0), ..Default::default() });
        assert!(!first.back.enabled);
    }

    #[test]
    fn legend_swaps_between_touch_and_keyboard_and_tooltips_resolve() {
        let touch = build_lyrics_sync(&LyricsSyncInput { modality: SyncInputModality::Touch, tooltip_key: Some("mark".into()), ..Default::default() });
        assert_eq!(touch.legend.iter().map(|i| i.label).collect::<Vec<_>>(), ["mark", "break", "back", "skip"]);
        assert!(touch.legend[0].description.starts_with("Tap anywhere"));
        assert_eq!(touch.tooltip, Some(touch.legend[0].description));
        let keyboard = build_lyrics_sync(&LyricsSyncInput { modality: SyncInputModality::Keyboard, tooltip_key: Some("skip".into()), ..Default::default() });
        assert_eq!(keyboard.legend[0].icon, Icon::KeyboardReturn);
        assert!(keyboard.tooltip.unwrap().contains('\u{2190}'));
    }

    #[test]
    fn edge_zone_previews_and_saving_disable() {
        let model = build_lyrics_sync(&LyricsSyncInput {
            entries: vec![line(None, "a"), line(None, "b")],
            edge_preview: Some(EdgeSeekPreview { direction: -1, total_seconds: 15 }),
            pressed_edge: Some(-1),
            ..Default::default()
        });
        assert_eq!(model.edge_backward.preview_label.as_deref(), Some("-15s"));
        assert!(model.edge_backward.pressed && !model.edge_backward.disabled);
        assert_eq!(model.edge_forward.preview_label, None);
        assert_eq!(model.edge_forward.icon, Icon::FastForward);
        let saving = build_lyrics_sync(&LyricsSyncInput { entries: vec![line(None, "a")], saving: true, ..Default::default() });
        assert!(saving.saving && !saving.back.enabled && saving.edge_backward.disabled && saving.edge_forward.disabled);
    }
}
