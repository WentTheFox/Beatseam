//! What a renderer needs from whatever owns the app state: a view model to draw and somewhere to send actions.

use crate::{Action, AppViewModel};

/// The boundary between the renderer and the app that owns real state. The host feeds a freshly
/// built [`AppViewModel`] and handles actions/text input updates; the view never touches services.
pub trait UiHost: 'static {
    fn model(&self) -> AppViewModel;
    fn dispatch(&mut self, action: Action);
    /// Called on every UI tick (to drive timers, the local executor, local playback events...).
    fn pump(&mut self) {}
    fn search_query(&self) -> String {
        String::new()
    }
    fn set_search_query(&mut self, _query: String) {}
    fn set_server_address(&mut self, _address: String) {}
    fn toggle_notifications(&mut self) {}
    /// The window width in logical pixels, for choosing the responsive tier.
    fn set_viewport_width(&mut self, _width: f32) {}
    /// Creates a playlist of the person's own and opens it.
    fn create_user_playlist(&mut self, _name: String) {}
    /// Renames the open playlist, one of the person's own.
    fn rename_playlist(&mut self, _name: String) {}
    /// Puts a failure the view found in the notifications.
    fn report_error(&mut self, _title: &str, _message: &str) {}
    /// A URL the host wants opened in the browser (e.g. "Manage your account"), taken once.
    fn take_open_url(&mut self) -> Option<String> {
        None
    }
}
