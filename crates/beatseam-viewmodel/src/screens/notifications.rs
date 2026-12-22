//! The notification center (bell + panel): relative times, progress text, queued/paused markers and actions.

use beatseam_app::{AppState, NotificationEntry, NotificationKind, NotificationStatus};

use crate::actions::{Action, Control, Icon};
use crate::format::format_notification_ago;
use crate::screens::app::AppExtras;
use crate::tokens;

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct NotificationRowModel {
    pub id: String,
    pub kind: NotificationKind,
    pub is_progress: bool,
    pub is_error: bool,
    pub icon: Icon,
    pub title: String,
    pub detail: Option<String>,
    pub expandable: bool,
    /// The meta line under the title (`Queued - `, `3/10 - 30% - `, `done - `, relative time).
    pub meta_label: String,
    pub status_text: Option<&'static str>,
    pub has_total: bool,
    pub progress_fraction: Option<f32>,
    pub progress_percent: Option<u32>,
    pub progress_bar_width_percent: Option<u32>,
    pub show_progress_bar: bool,
    pub done: bool,
    pub action: Option<Control>,
    pub dismiss: Control,
}

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct NotificationBellModel {
    pub count: usize,
    pub badge_text: Option<String>,
    pub has_actionable: bool,
    pub badge_color: &'static str,
    pub icon: Icon,
    pub label: &'static str,
}

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct NotificationsModel {
    pub bell: NotificationBellModel,
    pub panel_title: &'static str,
    pub clear_all: Control,
    pub close: Control,
    pub empty_message: &'static str,
    pub rows: Vec<NotificationRowModel>,
}

fn build_row(entry: &NotificationEntry, now_ms: f64) -> NotificationRowModel {
    let is_progress = entry.kind == NotificationKind::Progress;
    let is_error = entry.kind == NotificationKind::Error;
    let progress = entry.progress;
    let has_total = progress.is_some_and(|p| p.total > 0);
    let fraction = progress.filter(|_| has_total).map_or(0.0, |p| p.current as f32 / p.total as f32);
    let status_text = match entry.status {
        Some(NotificationStatus::Queued) => Some("Queued"),
        Some(NotificationStatus::Paused) => Some("Paused"),
        None => None,
    };
    let mut meta = String::new();
    if let Some(status) = status_text {
        meta.push_str(status);
        meta.push_str(" - ");
    }
    if let Some(p) = progress.filter(|_| has_total) {
        meta.push_str(&format!("{}/{} - ", p.current, p.total));
        if p.done {
            meta.push_str("done - ");
        } else {
            meta.push_str(&format!("{}% - ", (fraction * 100.0).floor() as u32));
        }
    }
    meta.push_str(&format_notification_ago(entry.created_at as f64, now_ms));

    let done = progress.is_some_and(|p| p.done);
    let show_progress_bar = is_progress && has_total && !done;
    let progress_percent = progress.filter(|_| has_total).map(|_| (fraction * 100.0).floor() as u32);
    let progress_bar_width_percent = show_progress_bar.then(|| (fraction * 100.0).round() as u32);

    NotificationRowModel {
        id: entry.id.clone(),
        kind: entry.kind,
        is_progress,
        is_error,
        icon: if is_progress { Icon::ProgressClock } else { Icon::Alert },
        title: entry.title.clone(),
        detail: entry.detail.clone(),
        expandable: entry.detail.is_some(),
        meta_label: meta,
        status_text,
        has_total,
        progress_fraction: has_total.then_some(fraction.clamp(0.0, 1.0)),
        progress_percent,
        progress_bar_width_percent,
        show_progress_bar,
        done,
        action: entry.action_label.as_ref().map(|label| Control::new(label.clone(), None, Action::RunNotificationAction { id: entry.id.clone() })),
        dismiss: Control::icon(Icon::Close, "Dismiss", Action::DismissNotification { id: entry.id.clone() }),
    }
}

pub fn build_notifications(state: &AppState, extras: &AppExtras) -> NotificationsModel {
    let rows: Vec<NotificationRowModel> = state.notifications.items.iter().map(|n| build_row(n, extras.now_ms)).collect();
    let count = rows.len();
    let has_actionable = rows.iter().any(|r| r.is_error);
    NotificationsModel {
        bell: NotificationBellModel {
            count,
            badge_text: (count > 0).then(|| if count > 99 { "99+".to_owned() } else { count.to_string() }),
            has_actionable,
            badge_color: if has_actionable { tokens::ERROR } else { tokens::MUTED_BADGE },
            icon: Icon::Bell,
            label: "Notifications",
        },
        panel_title: "Notifications",
        clear_all: Control::new("Clear all", None, Action::ClearNotifications).enabled(count > 0),
        close: Control::icon(Icon::Close, "Close", Action::CloseNotifications),
        empty_message: "Nothing to report.",
        rows,
    }
}

#[cfg(test)]
mod tests {
    use beatseam_app::{NotificationEntry, NotificationKind, NotificationProgress, NotificationStatus};

    use super::*;

    fn entry(id: &str, kind: NotificationKind, created_at: u64) -> NotificationEntry {
        NotificationEntry { id: id.into(), kind, title: "Title".into(), detail: None, created_at, progress: None, action_label: None, status: None }
    }

    #[test]
    fn formats_progress_queued_paused_done_and_error_rows() {
        let mut state = AppState::default();
        let now = 10_000_000.0;
        let mut progress = entry("scan", NotificationKind::Progress, (now - 125_000.0) as u64);
        progress.progress = Some(NotificationProgress { current: 3, total: 10, done: false });
        state.notifications.items.push(progress);
        let mut queued = entry("q", NotificationKind::Progress, now as u64);
        queued.status = Some(NotificationStatus::Queued);
        state.notifications.items.push(queued);
        let mut done = entry("d", NotificationKind::Progress, (now - 20_000.0) as u64);
        done.progress = Some(NotificationProgress { current: 10, total: 10, done: true });
        done.action_label = Some("Cancel".into());
        state.notifications.items.push(done);
        let mut error = entry("e", NotificationKind::Error, (now - 2.0 * 3_600_000.0) as u64);
        error.detail = Some("raw error".into());
        state.notifications.items.push(error);
        let extras = AppExtras { now_ms: now, ..Default::default() };
        let model = build_notifications(&state, &extras);
        assert_eq!(model.bell.count, 4);
        assert_eq!(model.bell.badge_text.as_deref(), Some("4"));
        assert!(model.bell.has_actionable);
        assert_eq!(model.bell.badge_color, tokens::ERROR);
        assert_eq!(model.rows[0].meta_label, "3/10 - 30% - 2m ago");
        assert!(model.rows[0].show_progress_bar);
        assert_eq!(model.rows[0].progress_percent, Some(30));
        assert_eq!(model.rows[0].progress_bar_width_percent, Some(30));
        assert_eq!(model.rows[1].meta_label, "Queued - just now");
        assert_eq!(model.rows[2].meta_label, "10/10 - done - just now");
        assert!(!model.rows[2].show_progress_bar);
        assert_eq!(model.rows[2].action.as_ref().map(|c| c.label.as_str()), Some("Cancel"));
        assert_eq!(model.rows[3].meta_label, "2h ago");
        assert!(model.rows[3].expandable && model.rows[3].is_error);
        assert_eq!(model.clear_all.action, Action::ClearNotifications);
    }

    #[test]
    fn empty_list_has_no_badge_and_neutral_colour() {
        let model = build_notifications(&AppState::default(), &AppExtras::default());
        assert_eq!(model.bell.count, 0);
        assert_eq!(model.bell.badge_text, None);
        assert!(!model.bell.has_actionable);
        assert_eq!(model.bell.badge_color, tokens::MUTED_BADGE);
        assert!(!model.clear_all.enabled);
        assert_eq!(model.empty_message, "Nothing to report.");
    }

    #[test]
    fn badge_caps_at_99_plus() {
        let mut state = AppState::default();
        for i in 0..120 {
            state.notifications.items.push(entry(&i.to_string(), NotificationKind::Progress, 1));
        }
        let model = build_notifications(&state, &AppExtras::default());
        assert_eq!(model.bell.badge_text.as_deref(), Some("99+"));
    }
}
