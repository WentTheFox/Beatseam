//! The media keys and "now playing" display of the browser (`js/media.js`).

use std::cell::RefCell;
use std::rc::Rc;

use beatseam_core::media_controls::{MediaCommand, MediaState, SEEK_STEP_SECONDS};
use wasm_bindgen::prelude::*;

#[wasm_bindgen(module = "/js/media.js")]
extern "C" {
    type Session;

    #[wasm_bindgen(js_name = mediaSession)]
    fn media_session(on_command: &Closure<dyn FnMut(String, f64)>) -> Option<Session>;

    #[wasm_bindgen(method)]
    fn describe(this: &Session, title: &str, artist: &str);

    #[wasm_bindgen(method)]
    fn position(this: &Session, duration: f64, position: f64, playing: bool);

    #[wasm_bindgen(method)]
    fn clear(this: &Session);
}

pub struct SystemMediaControls {
    session: Session,
    commands: Rc<RefCell<Vec<MediaCommand>>>,
    shown: Option<(MediaState, f64)>,
    /// The browser holds on to this for as long as the page lives.
    _on_command: Closure<dyn FnMut(String, f64)>,
}

impl SystemMediaControls {
    /// `wake` is called after a button is pressed, so that the command gets picked up. Fails where there are no controls.
    pub fn new(wake: impl Fn() + 'static) -> Result<Self, String> {
        let commands: Rc<RefCell<Vec<MediaCommand>>> = Rc::default();
        let queue = commands.clone();
        let on_command = Closure::new(move |name: String, value: f64| {
            let step = if value > 0.0 { value } else { SEEK_STEP_SECONDS };
            let command = match name.as_str() {
                "play" => MediaCommand::Play,
                "pause" => MediaCommand::Pause,
                "next" => MediaCommand::Next,
                "previous" => MediaCommand::Previous,
                "forward" => MediaCommand::SeekBy(step),
                "backward" => MediaCommand::SeekBy(-step),
                "seekto" => MediaCommand::SeekTo(value),
                _ => return,
            };
            queue.borrow_mut().push(command);
            wake();
        });
        let session = media_session(&on_command).ok_or("this browser has no media controls")?;
        Ok(Self { session, commands, shown: None, _on_command: on_command })
    }

    pub fn commands(&self) -> Vec<MediaCommand> {
        self.commands.borrow_mut().drain(..).collect()
    }

    /// Cheap to call on every tick: the browser is only told what has changed.
    pub fn update(&mut self, state: Option<MediaState>) {
        let Some(state) = state else {
            if self.shown.take().is_some() {
                self.session.clear();
            }
            return;
        };
        let now = js_sys::Date::now() / 1000.0;
        let new_track = state.is_new_track(self.shown.as_ref().map(|(s, _)| s));
        if new_track {
            self.session.describe(&state.title, &state.artist);
        }
        if new_track || state.has_moved(self.shown.as_ref().map(|(s, at)| (s, now - at))) {
            self.session.position(state.duration_seconds, state.position_seconds, state.playing);
            self.shown = Some((state, now));
        }
    }
}
