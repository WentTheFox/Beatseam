//! Desktop and Android: SQLite, `ureq`, and `cpal` for sound.

use std::path::Path;
use std::sync::Arc;

use beatseam_audio::MixerEngine;
#[cfg(not(target_os = "android"))]
use beatseam_core::discord::DEFAULT_DISCORD_APPLICATION_ID;
use beatseam_core::discord::DiscordNowPlayingInfo;
use beatseam_core::file_access::FileAccess;
use beatseam_native::SqliteLibraryStore;
use platform_desktop::{CpalOutput, default_output_format};

pub(crate) use platform_desktop::random_bytes;

pub(crate) type Store = SqliteLibraryStore;
pub(crate) type Transport = platform_desktop::UreqTransport;
pub(crate) type OfflineBackend = platform_desktop::FsOfflineBackend;

/// Signed in with a device token against whatever address was typed.
pub(crate) const SAME_ORIGIN: bool = false;

pub(crate) async fn open_store(data_dir: &Path) -> Result<Store, String> {
    std::fs::create_dir_all(data_dir).map_err(|e| format!("{}: {e}", data_dir.display()))?;
    SqliteLibraryStore::open(&data_dir.join("beatseam.db")).map_err(|e| e.to_string())
}

pub(crate) fn transport() -> Transport {
    Transport::new()
}

pub(crate) fn offline_backend(data_dir: &Path) -> OfflineBackend {
    OfflineBackend::new(data_dir.join("offline"))
}

pub(crate) fn new_engine<F: FileAccess>(files: Arc<F>) -> Result<(MixerEngine<F>, AudioDevice), String> {
    let (rate, _channels) = default_output_format().unwrap_or((48_000, 2));
    Ok((MixerEngine::new(files, rate), AudioDevice { _output: None }))
}

/// Discord's local IPC exists on the desktop only; Android talks to Discord through its own service.
pub(crate) fn discord_presence() -> Option<Box<dyn Fn(Option<DiscordNowPlayingInfo>)>> {
    #[cfg(target_os = "android")]
    return None;
    #[cfg(not(target_os = "android"))]
    {
        let presence = platform_desktop::DiscordPresence::new(DEFAULT_DISCORD_APPLICATION_ID);
        Some(Box::new(move |info| presence.set(info)))
    }
}

#[cfg(not(target_os = "android"))]
pub(crate) use platform_desktop::media_controls::SystemMediaControls;

pub(crate) struct AudioDevice {
    _output: Option<CpalOutput>,
}

impl AudioDevice {
    pub fn start<F: FileAccess>(&mut self, engine: &MixerEngine<F>) {
        self._output = CpalOutput::start(engine.core()).inspect_err(|e| eprintln!("audio output unavailable: {e}")).ok();
    }
}
