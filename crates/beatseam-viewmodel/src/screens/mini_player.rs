//! The always-visible bottom mini player bar.

use beatseam_app::AppState;
use beatseam_core::playback::PlaylistPlayerState;

use crate::actions::{Action, Control, Icon};
use crate::screens::app::AppExtras;
use crate::screens::now_playing::{derive_playback_display, volume_icon};

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct MiniPlayerModel {
    pub title: String,
    pub artist: Option<String>,
    pub art_uri: Option<String>,
    pub is_playing: bool,
    /// Waiting for audio: the track is on its way, or has run out of what arrived.
    pub is_loading: bool,
    pub position_seconds: f64,
    pub duration_seconds: f64,
    /// Clamped 0-1 progress fraction for the thin bar along the top edge.
    pub progress: f32,
    pub volume: f64,
    pub volume_icon: Icon,
    pub volume_min: f64,
    pub volume_max: f64,
    /// True when nothing is loaded: the transport buttons are dimmed and disabled.
    pub disabled: bool,
    /// Tapping art/title opens the full Now Playing screen (always reachable, even with nothing loaded).
    pub open_now_playing: Action,
    pub play_pause: Control,
    pub previous: Control,
    pub next: Control,
    pub max_width: f32,
}

pub fn build_mini_player(state: &AppState, live: &PlaylistPlayerState, extras: &AppExtras) -> MiniPlayerModel {
    let display = derive_playback_display(state, live, extras);
    let position_seconds = display.fast.display_position_seconds;
    let duration_seconds = display.fast.display_duration_seconds;
    let progress = if duration_seconds > 0.0 { (position_seconds / duration_seconds).clamp(0.0, 1.0) as f32 } else { 0.0 };
    let disabled = live.current_file_id.is_none();
    let is_playing = live.track.status == beatseam_core::playback::TrackPlayerStatus::Playing;
    let volume = state.persistence.state.volume;
    MiniPlayerModel {
        title: if display.current_name.is_empty() { "Nothing playing".to_owned() } else { display.current_name },
        artist: if display.is_loading { Some("Loading...".to_owned()) } else { display.current_artist },
        art_uri: display.outgoing_art_uri,
        is_playing,
        is_loading: display.is_loading,
        position_seconds,
        duration_seconds,
        progress,
        volume,
        volume_icon: volume_icon(volume),
        volume_min: 0.0,
        volume_max: 1.0,
        disabled,
        open_now_playing: Action::OpenNowPlaying,
        play_pause: Control::icon(if is_playing { Icon::Pause } else { Icon::Play }, if is_playing { "Pause" } else { "Play" }, Action::PlayPause)
            .enabled(!disabled),
        previous: Control::icon(Icon::SkipPrevious, "Previous", Action::PreviousTrack).enabled(!disabled),
        next: Control::icon(Icon::SkipNext, "Next", Action::NextTrack).enabled(!disabled),
        max_width: crate::tokens::spacing::MINI_PLAYER_MAX_WIDTH,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_player_shows_nothing_playing_with_disabled_transport() {
        let state = AppState::default();
        let live = PlaylistPlayerState {
            total_tracks: 0,
            position: -1,
            current_file_id: None,
            loop_mode: beatseam_core::library_store::LoopMode::Off,
            shuffle_enabled: false,
            track: beatseam_core::playback::TrackPlayerState {
                status: beatseam_core::playback::TrackPlayerStatus::Idle,
                is_audible: false,
                position_seconds: 0.0,
                duration_seconds: 0.0,
                pending_incoming: None,
            },
            pending_crossfade_file_ids: None,
            is_loading_for_playback: false,
        };
        let model = build_mini_player(&state, &live, &AppExtras::default());
        assert_eq!(model.title, "Nothing playing");
        assert_eq!(model.artist, None);
        assert!(model.disabled);
        assert!(!model.play_pause.enabled && !model.previous.enabled && !model.next.enabled);
        assert_eq!(model.progress, 0.0);
        assert_eq!(model.volume_icon, Icon::VolumeLow, "default volume is 0.25");
    }
}
