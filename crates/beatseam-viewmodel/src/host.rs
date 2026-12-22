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
    /// A folder the person picked for "Add folder" (the view owns the platform file dialog).
    fn add_folder_path(&mut self, _path: std::path::PathBuf) {}
    /// A folder the person picked for "Add lyrics folder".
    fn add_lyrics_folder_path(&mut self, _path: std::path::PathBuf) {}
    /// A `.lrc` file the person picked for "Change lyrics file...".
    fn pick_lyrics_file_path(&mut self, _path: std::path::PathBuf) {}
    /// A folder the person picked for "Create playlist from folder" under `root_id`.
    fn create_playlist_folder(&mut self, _root_id: String, _path: std::path::PathBuf) {}
    /// A URL the host wants opened in the browser (e.g. "Manage your account"), taken once.
    fn take_open_url(&mut self) -> Option<String> {
        None
    }
}
