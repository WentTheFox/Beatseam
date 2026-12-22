//! The cpal output stream feeding the shared [`MixerCore`] (rendered on the audio thread, driven by the
//! mixer engine the player owns). Keeping the stream alive in the host is what keeps sound coming out.

use std::sync::{Arc, Mutex};

use beatseam_audio::MixerCore;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};

pub struct CpalOutput {
    _stream: cpal::Stream,
    pub sample_rate: u32,
    pub channels: usize,
}

/// The default output device's `(sample_rate, channels)`, for constructing the mixer engine before there is a
/// core to render from. `None` when there is no output device (the engine then runs at 48 kHz, silent).
pub fn default_output_format() -> Option<(u32, usize)> {
    let device = cpal::default_host().default_output_device()?;
    let config = device.default_output_config().ok()?;
    Some((config.sample_rate(), config.channels() as usize))
}

impl CpalOutput {
    /// Opens the default output device and starts rendering `core` into it. Only f32 devices are handled (the
    /// desktop default on Windows/macOS/Linux); anything else is reported as an error and the app runs silent.
    pub fn start(core: Arc<Mutex<MixerCore>>) -> Result<Self, String> {
        let device = cpal::default_host()
            .default_output_device()
            .ok_or("no output device")?;
        let config = device.default_output_config().map_err(|e| e.to_string())?;
        if config.sample_format() != cpal::SampleFormat::F32 {
            return Err(format!("only f32 output is handled, the device gives {:?}", config.sample_format()));
        }
        let (sample_rate, channels) = (config.sample_rate(), config.channels() as usize);
        let stream = device
            .build_output_stream(
                config.into(),
                move |data: &mut [f32], _| {
                    core.lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner)
                        .render(data, channels)
                },
                |e| eprintln!("audio stream error: {e}"),
                None,
            )
            .map_err(|e| e.to_string())?;
        stream.play().map_err(|e| e.to_string())?;
        Ok(Self { _stream: stream, sample_rate, channels })
    }
}
