//! What a renderer needs from whatever owns the app state: a view model to draw and somewhere to send actions.

use crate::{Action, AppViewModel};

/// A playlist's own `.m3u8` file, open in the raw editor.
#[derive(Clone, Debug, PartialEq)]
pub struct RawPlaylist {
    pub root_id: String,
    pub playlist_id: String,
    pub relative_path: String,
    pub name: String,
    /// With `\n` line endings, whatever the file uses.
    pub text: String,
    /// The file uses `\r\n`, which saving puts back.
    pub crlf: bool,
}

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
    /// Whether the person's playlists are their own, kept by the server, rather than made from folders.
    fn user_playlists_active(&self) -> bool {
        false
    }
    /// Creates a playlist of the person's own and opens it.
    fn create_user_playlist(&mut self, _name: String) {}
    /// Renames the open playlist, one of the person's own.
    fn rename_playlist(&mut self, _name: String) {}
    /// The file [`Action::EditRawPlaylist`] asked for, once it has been read; taken once.
    fn take_raw_playlist(&mut self) -> Option<Result<RawPlaylist, String>> {
        None
    }
    fn save_raw_playlist(&mut self, _playlist: RawPlaylist) {}
    /// How the last [`save_raw_playlist`](Self::save_raw_playlist) went, once it has; taken once.
    fn take_raw_save(&mut self) -> Option<Result<(), String>> {
        None
    }
    /// Puts a failure the view found in the notifications.
    fn report_error(&mut self, _title: &str, _message: &str) {}
    /// A URL the host wants opened in the browser (e.g. "Manage your account"), taken once.
    fn take_open_url(&mut self) -> Option<String> {
        None
    }
}
