//! The operating system's media controls and media keys: System Media Transport Controls on Windows, MPRIS on Linux,
//! Now Playing on macOS.

use std::ffi::c_void;
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use souvlaki::{MediaControlEvent, MediaControls, MediaMetadata, MediaPlayback, MediaPosition, PlatformConfig, SeekDirection};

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
const SEEK_STEP_SECONDS: f64 = 10.0;
/// How far the position may drift from where the system expects it before it is told again.
const DRIFT_SECONDS: f64 = 2.0;

pub struct SystemMediaControls {
    controls: MediaControls,
    commands: Receiver<MediaCommand>,
    shown: Option<(MediaState, Instant)>,
}

impl SystemMediaControls {
    /// `window` is the app window's `HWND` on Windows, which needs one, and `None` elsewhere.
    pub fn new(window: Option<*mut c_void>) -> Result<Self, String> {
        let mut controls = MediaControls::new(PlatformConfig { dbus_name: "tf.went.beatseam", display_name: "Beatseam", hwnd: window })
            .map_err(|e| format!("{e:?}"))?;
        let (sender, commands) = channel();
        controls
            .attach(move |event| {
                if let Some(command) = command(event) {
                    let _ = sender.send(command);
                }
            })
            .map_err(|e| format!("{e:?}"))?;
        Ok(Self { controls, commands, shown: None })
    }

    pub fn commands(&self) -> Vec<MediaCommand> {
        self.commands.try_iter().collect()
    }

    /// Cheap to call on every tick: the system is only told what has changed.
    pub fn update(&mut self, state: Option<MediaState>) {
        let Some(state) = state else {
            if self.shown.take().is_some() {
                let _ = self.controls.set_playback(MediaPlayback::Stopped);
                let _ = self.controls.set_metadata(MediaMetadata::default());
            }
            return;
        };
        let before = self.shown.as_ref();
        let new_track = before.is_none_or(|(s, _)| (&s.title, &s.artist, s.duration_seconds) != (&state.title, &state.artist, state.duration_seconds));
        let moved = before.is_none_or(|(s, at)| {
            let expected = s.position_seconds + if s.playing { at.elapsed().as_secs_f64() } else { 0.0 };
            s.playing != state.playing || (state.position_seconds - expected).abs() > DRIFT_SECONDS
        });
        if new_track {
            let _ = self.controls.set_metadata(MediaMetadata {
                title: Some(&state.title),
                artist: Some(&state.artist),
                duration: (state.duration_seconds > 0.0).then(|| Duration::from_secs_f64(state.duration_seconds)),
                ..Default::default()
            });
        }
        if new_track || moved {
            let progress = Some(MediaPosition(Duration::from_secs_f64(state.position_seconds.max(0.0))));
            let _ = self.controls.set_playback(if state.playing { MediaPlayback::Playing { progress } } else { MediaPlayback::Paused { progress } });
            self.shown = Some((state, Instant::now()));
        }
    }
}

fn command(event: MediaControlEvent) -> Option<MediaCommand> {
    let signed = |direction, seconds: f64| match direction {
        SeekDirection::Forward => seconds,
        SeekDirection::Backward => -seconds,
    };
    Some(match event {
        MediaControlEvent::Play => MediaCommand::Play,
        MediaControlEvent::Pause | MediaControlEvent::Stop => MediaCommand::Pause,
        MediaControlEvent::Toggle => MediaCommand::Toggle,
        MediaControlEvent::Next => MediaCommand::Next,
        MediaControlEvent::Previous => MediaCommand::Previous,
        MediaControlEvent::Seek(direction) => MediaCommand::SeekBy(signed(direction, SEEK_STEP_SECONDS)),
        MediaControlEvent::SeekBy(direction, by) => MediaCommand::SeekBy(signed(direction, by.as_secs_f64())),
        MediaControlEvent::SetPosition(MediaPosition(to)) => MediaCommand::SeekTo(to.as_secs_f64()),
        _ => return None,
    })
}
