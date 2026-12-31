//! The system's media keys and "now playing" display, as each platform's adapter sees them: what the person can press
//! there, what is shown, and when the system has to be told again.

/// What the person pressed outside the app.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MediaCommand {
    Play,
    Pause,
    Toggle,
    Next,
    Previous,
    SeekBy(f64),
    SeekTo(f64),
}

/// What the controls are to show.
#[derive(Clone, Debug, PartialEq)]
pub struct MediaState {
    pub title: String,
    pub artist: String,
    pub duration_seconds: f64,
    pub position_seconds: f64,
    pub playing: bool,
}

/// A step the arrow buttons of a control without a distance of its own seek by.
pub const SEEK_STEP_SECONDS: f64 = 10.0;
/// How far the position may drift from where the system expects it before it is told again.
const DRIFT_SECONDS: f64 = 2.0;

impl MediaState {
    /// Whether this is another track than `shown`, so its description has to be sent.
    pub fn is_new_track(&self, shown: Option<&Self>) -> bool {
        shown.is_none_or(|s| (&s.title, &s.artist, s.duration_seconds) != (&self.title, &self.artist, self.duration_seconds))
    }

    /// Whether the system, which was told `shown` that many seconds ago and has advanced it on its own since, is now wrong
    /// about where playback is or whether it is running.
    pub fn has_moved(&self, shown: Option<(&Self, f64)>) -> bool {
        shown.is_none_or(|(s, seconds_ago)| {
            let expected = s.position_seconds + if s.playing { seconds_ago } else { 0.0 };
            s.playing != self.playing || (self.position_seconds - expected).abs() > DRIFT_SECONDS
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(position_seconds: f64, playing: bool) -> MediaState {
        MediaState { title: "T".into(), artist: "A".into(), duration_seconds: 90.0, position_seconds, playing }
    }

    #[test]
    fn steady_playback_is_not_reported_again_but_a_seek_or_a_pause_is() {
        let shown = state(10.0, true);
        assert!(!state(15.0, true).has_moved(Some((&shown, 5.0))));
        assert!(state(40.0, true).has_moved(Some((&shown, 5.0))));
        assert!(state(15.0, false).has_moved(Some((&shown, 5.0))));
        assert!(!state(10.0, false).has_moved(Some((&state(10.0, false), 60.0))), "a paused position doesn't advance");
        assert!(state(0.0, true).has_moved(None));
    }

    #[test]
    fn only_a_different_track_needs_its_description_again() {
        let shown = state(10.0, true);
        assert!(!state(50.0, false).is_new_track(Some(&shown)));
        assert!(MediaState { title: "U".into(), ..state(0.0, true) }.is_new_track(Some(&shown)));
        assert!(state(0.0, true).is_new_track(None));
    }
}
