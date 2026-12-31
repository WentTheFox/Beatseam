//! The host behind the native UIs: owns the real app state (the `beatseam-app` thunks over the SQLite store, the
//! mode-aware file access, the mixer engine + cpal output, the server connection and the offline library),
//! builds the shared view model, and turns view actions back into app calls. What differs per platform (where data
//! lives, how secrets are kept, the input modality) comes in through [`HostConfig`].
#![allow(clippy::type_complexity, clippy::arc_with_non_send_sync, clippy::too_many_arguments)] // see beatseam-core's lib.rs

mod host;
mod jobs;
mod platform;
mod secrets;

pub use host::{CoverArtMapper, Host, HostConfig, SIGNED_OUT};
#[cfg(not(target_arch = "wasm32"))]
pub use secrets::FileSecrets;
pub use secrets::SecretBackend;
