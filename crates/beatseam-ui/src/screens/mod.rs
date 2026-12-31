mod dialogs;
mod header;
mod library;
mod lyrics_picker;
mod lyrics_sync;
mod mini_player;
mod notifications;
mod now_playing;
mod onboarding;
mod playlist;
mod restoring;
mod server;
mod settings;

pub use lyrics_sync::bind_lyrics_sync_keys;

pub(crate) use dialogs::*;
pub(crate) use header::*;
pub(crate) use library::*;
pub(crate) use lyrics_picker::*;
pub(crate) use lyrics_sync::*;
pub(crate) use mini_player::*;
pub(crate) use notifications::*;
pub(crate) use now_playing::*;
pub(crate) use onboarding::*;
pub(crate) use playlist::*;
pub(crate) use restoring::*;
pub(crate) use server::*;
pub(crate) use settings::*;
