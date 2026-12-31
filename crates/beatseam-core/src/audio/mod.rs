//! Platform-independent audio types shared by the analysis code and the engine traits (more arrive with `beatseam-audio`).

use std::io::{Read, Seek};
use std::sync::Arc;

/// Decoded PCM audio, platform-independent: one `Vec<f32>` per channel, all the same length.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DecodedAudio {
    pub sample_rate: u32,
    pub channel_data: Vec<Vec<f32>>,
    /// Set when the audio is still being decoded: the samples are here and `channel_data` is empty. Only playback
    /// reads these; anything that analyses samples asks for a whole decode.
    pub stream: Option<Arc<PcmStream>>,
}

/// Where a track's encoded bytes come from when they are read as they are needed: a file, or a server.
pub trait MediaBytes: Read + Seek + Send + Sync {
    /// Does whatever is needed before the first read and before [`byte_len`](Self::byte_len) can answer. Called on
    /// the decoding thread, so it may block.
    fn prepare(&mut self) -> std::io::Result<()> {
        Ok(())
    }
    fn byte_len(&self) -> Option<u64>;
    /// A second, independent reader of the same bytes, for sources where reading further on early is worth it.
    fn reopen(&self) -> Option<Box<dyn MediaBytes>> {
        None
    }
    /// For sources still arriving that can't block a reader: what the decoder waits on. `None` when reads block.
    fn pace(&self) -> Option<Box<dyn Pace>> {
        None
    }
}

/// Holds a decoder back until it can go on without reading past what has arrived. See [`GrowingBytes`].
pub trait Pace {
    /// Ready when the next packet can be read.
    fn poll_ready(&mut self, cx: &mut std::task::Context<'_>) -> std::task::Poll<()>;
    /// Ready when the whole file is here.
    fn poll_all(&mut self, cx: &mut std::task::Context<'_>) -> std::task::Poll<()>;
    /// Another reader of the same download, from the start.
    fn restart(&self) -> Box<dyn MediaBytes>;
}

impl MediaBytes for std::fs::File {
    fn byte_len(&self) -> Option<u64> {
        self.metadata().ok().map(|m| m.len())
    }
}

impl MediaBytes for std::io::Cursor<Vec<u8>> {
    fn byte_len(&self) -> Option<u64> {
        Some(self.get_ref().len() as u64)
    }
}

impl DecodedAudio {
    pub fn number_of_channels(&self) -> usize {
        self.stream.as_ref().map_or(self.channel_data.len(), |s| s.channels())
    }

    pub fn duration_seconds(&self) -> f64 {
        let frames = self.stream.as_ref().map_or_else(|| self.channel_data.first().map_or(0, Vec::len) as u64, |s| s.frames());
        frames as f64 / f64::from(self.sample_rate)
    }
}

mod growing;
mod pcm;
pub use growing::{Breathe, GrowingBytes, GrowingWriter};
pub use pcm::{PcmCursor, PcmRead, PcmStream};
