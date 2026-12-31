//! The operating system's media controls and media keys: System Media Transport Controls on Windows, MPRIS on Linux,
//! Now Playing on macOS.

use std::ffi::c_void;
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use beatseam_core::media_controls::SEEK_STEP_SECONDS;
pub use beatseam_core::media_controls::{MediaCommand, MediaState};
use souvlaki::{MediaControlEvent, MediaControls, MediaMetadata, MediaPlayback, MediaPosition, PlatformConfig, SeekDirection};

pub struct SystemMediaControls {
    controls: MediaControls,
    commands: Receiver<MediaCommand>,
    shown: Option<(MediaState, Instant)>,
}

impl SystemMediaControls {
    /// `window` is the app window's `HWND` on Windows, which needs one, and `None` elsewhere.
    pub fn new(window: Option<*mut c_void>) -> Result<Self, String> {
        let mut controls =
            MediaControls::new(PlatformConfig { dbus_name: "tf.went.beatseam", display_name: "Beatseam", hwnd: window }).map_err(|e| format!("{e:?}"))?;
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
        let new_track = state.is_new_track(self.shown.as_ref().map(|(s, _)| s));
        let moved = state.has_moved(self.shown.as_ref().map(|(s, at)| (s, at.elapsed().as_secs_f64())));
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
