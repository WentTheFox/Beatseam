//! The browser: the server's library over `fetch`, kept in SQLite, decoded and played by Web Audio through our mixer.

use std::path::Path;
use std::sync::Arc;

use beatseam_audio::MixerEngine;
use beatseam_core::file_access::FileAccess;
use platform_web::{WebAudio, WebStore, decode_audio};

pub(crate) use platform_web::SystemMediaControls;
pub(crate) use platform_web::random_bytes;

pub(crate) type Store = WebStore;
pub(crate) type Transport = platform_web::FetchTransport;
pub(crate) type OfflineBackend = platform_web::NoOfflineBackend;

/// The server that served the page, signed in by its session cookie.
pub(crate) const SAME_ORIGIN: bool = true;

pub(crate) async fn open_store(_data_dir: &Path) -> Result<Store, String> {
    WebStore::open().await.map_err(|e| format!("The library database couldn't be opened: {e}"))
}

pub(crate) fn transport() -> Transport {
    platform_web::FetchTransport
}

pub(crate) fn offline_backend(_data_dir: &Path) -> OfflineBackend {
    platform_web::NoOfflineBackend
}

#[derive(Clone)]
pub(crate) struct AudioDevice {
    pub audio: WebAudio,
}

pub(crate) fn new_engine<F: FileAccess>(files: Arc<F>) -> Result<(MixerEngine<F>, AudioDevice), String> {
    let audio = WebAudio::new()?;
    let decoder = audio.clone();
    let engine = MixerEngine::new(files, audio.sample_rate()).with_decoder(Box::new(move |bytes| Box::pin(decode_audio(decoder.clone(), bytes))));
    Ok((engine, AudioDevice { audio }))
}

impl AudioDevice {
    /// The page starts the output itself, since that takes waiting for the worklet to load.
    pub fn start<F: FileAccess>(&mut self, _engine: &MixerEngine<F>) {}
}

/// A page has no way to reach Discord.
pub(crate) fn discord_presence() -> Option<Box<dyn Fn(Option<beatseam_core::discord::DiscordNowPlayingInfo>)>> {
    None
}
