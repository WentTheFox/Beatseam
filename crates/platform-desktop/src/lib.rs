//! Desktop platform services for the GPUI app: the
//! `ureq` HTTP transport, persistent granted roots, a file-backed secret store, the cpal output stream and Discord presence.
#![allow(clippy::type_complexity, clippy::arc_with_non_send_sync, clippy::too_many_arguments)] // see beatseam-core's lib.rs

pub mod audio;
pub mod covers;
pub mod discord;
pub mod media;
#[cfg(not(target_os = "android"))]
pub mod media_controls;
pub mod offload;
pub mod files;
pub mod offline;
pub mod roots;
pub mod secrets;
pub mod transport;

pub use covers::ImageCoverResizer;
pub use audio::{CpalOutput, default_output_format};
pub use discord::DiscordPresence;
pub use files::SharedStdFileAccess;
pub use offline::FsOfflineBackend;
pub use roots::PersistentRoots;
pub use beatseam_core::tasks::{LocalRuntime, SharedRuntime};
pub use secrets::FileSecretStore;
pub use transport::UreqTransport;

use std::path::PathBuf;

/// The per-user data directory (`%LOCALAPPDATA%\Beatseam` on Windows, `$XDG_DATA_HOME/beatseam` or
/// `~/.local/share/beatseam` elsewhere), created on demand by the callers that write into it.
pub fn data_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("BEATSEAM_DATA_DIR") {
        return PathBuf::from(dir);
    }
    #[cfg(windows)]
    {
        if let Some(base) = std::env::var_os("LOCALAPPDATA") {
            return PathBuf::from(base).join("Beatseam");
        }
    }
    if let Some(base) = std::env::var_os("XDG_DATA_HOME") {
        return PathBuf::from(base).join("beatseam");
    }
    if let Some(home) = std::env::var_os("HOME") {
        return PathBuf::from(home).join(".local").join("share").join("beatseam");
    }
    PathBuf::from(".beatseam")
}

pub fn random_bytes(buf: &mut [u8]) {
    getrandom::fill(buf).expect("the OS has a random source");
}
