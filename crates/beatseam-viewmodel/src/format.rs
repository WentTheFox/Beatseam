//! Small display formatting helpers shared by the screens. Ports of `packages/ui/src/formatSeconds.ts`,
//! `formatAgo.ts` and `NotificationBell.tsx`'s relative time.

use beatseam_core::js_compat::js_round;

/// `83` -> `"1:23"`, used by seek bars and time readouts. Non-finite input reads `0:00`.
pub fn format_seconds(seconds: f64) -> String {
    if !seconds.is_finite() {
        return "0:00".to_owned();
    }
    let total = js_round(seconds).max(0.0) as u64;
    format!("{}:{:02}", total / 60, total % 60)
}

/// `"just now"`, `"5 minutes ago"`, ... - the status-line relative time used by "Continue on <device>".
pub fn format_ago(timestamp_ms: f64, now_ms: f64) -> String {
    let seconds = ((now_ms - timestamp_ms) / 1000.0).max(0.0);
    let seconds = js_round(seconds);
    if seconds < 45.0 {
        return "just now".to_owned();
    }
    let minutes = js_round(seconds / 60.0);
    if minutes < 60.0 {
        let n = minutes as i64;
        return format!("{n} minute{} ago", if n == 1 { "" } else { "s" });
    }
    let hours = js_round(minutes / 60.0);
    if hours < 48.0 {
        let n = hours as i64;
        return format!("{n} hour{} ago", if n == 1 { "" } else { "s" });
    }
    format!("{} days ago", js_round(hours / 24.0) as i64)
}

/// The notification bell's coarse, round-down relative time: `just now`, `5m ago`, `3h ago`, `2d ago`.
pub fn format_notification_ago(created_at_ms: f64, now_ms: f64) -> String {
    let seconds = ((now_ms - created_at_ms) / 1000.0).floor() as i64;
    if seconds < 60 {
        return "just now".to_owned();
    }
    let minutes = seconds / 60;
    if minutes < 60 {
        return format!("{minutes}m ago");
    }
    let hours = minutes / 60;
    if hours < 24 {
        return format!("{hours}h ago");
    }
    format!("{}d ago", hours / 24)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seconds_format_like_the_typescript() {
        assert_eq!(format_seconds(83.0), "1:23");
        assert_eq!(format_seconds(59.6), "1:00");
        assert_eq!(format_seconds(-5.0), "0:00");
        assert_eq!(format_seconds(f64::NAN), "0:00");
        assert_eq!(format_seconds(f64::INFINITY), "0:00");
        assert_eq!(format_seconds(3600.0), "60:00");
    }

    #[test]
    fn ago_uses_round_and_pluralizes() {
        assert_eq!(format_ago(1_000_000.0, 1_000_000.0), "just now");
        assert_eq!(format_ago(1_000_000.0, 1_044_000.0), "just now");
        assert_eq!(format_ago(1_000_000.0, 1_046_000.0), "1 minute ago");
        assert_eq!(format_ago(1_000_000.0, 1_120_000.0), "2 minutes ago");
        assert_eq!(format_ago(1_000_000.0, 1_000_000.0 + 3_600_000.0), "1 hour ago");
        assert_eq!(format_ago(1_000_000.0, 1_000_000.0 + 2.0 * 3_600_000.0), "2 hours ago");
        assert_eq!(format_ago(1_000_000.0, 1_000_000.0 + 49.0 * 3_600_000.0), "2 days ago");
        assert_eq!(format_ago(2_000_000.0, 1_000_000.0), "just now", "future reads as just now");
    }

    #[test]
    fn notification_ago_rounds_down_in_short_units() {
        let now = 10_000_000.0;
        assert_eq!(format_notification_ago(now, now), "just now");
        assert_eq!(format_notification_ago(now - 59_999.0, now), "just now");
        assert_eq!(format_notification_ago(now - 60_000.0, now), "1m ago");
        assert_eq!(format_notification_ago(now - 59.0 * 60_000.0, now), "59m ago");
        assert_eq!(format_notification_ago(now - 60.0 * 60_000.0, now), "1h ago");
        assert_eq!(format_notification_ago(now - 24.0 * 3_600_000.0, now), "1d ago");
    }
}
