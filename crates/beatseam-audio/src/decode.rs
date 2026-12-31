//! Decoding to f32 PCM with symphonia: a whole file at once, or a stream that playback can start on early.

use std::collections::{HashMap, VecDeque};
use std::io::{Cursor, Read, Seek, SeekFrom};
use std::sync::{Arc, Mutex, PoisonError, Weak};
use std::task::{Poll, Waker};

use beatseam_core::audio::{DecodedAudio, MediaBytes, Pace, PcmStream};
use symphonia::core::audio::sample::Sample;
use symphonia::core::codecs::audio::{AudioDecoder, AudioDecoderOptions};
use symphonia::core::errors::Error;
use symphonia::core::formats::TrackType;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, FormatReader, SeekMode, SeekTo};
use symphonia::core::io::{MediaSource, MediaSourceStream};
use symphonia::core::meta::MetadataOptions;
use symphonia::core::units::Timestamp;

/// How much is decoded before a streamed track is handed over to be played.
const PREBUFFER_SECONDS: u64 = 2;

struct Reader(Box<dyn MediaBytes>);

impl Read for Reader {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        self.0.read(buf)
    }
}

impl Seek for Reader {
    fn seek(&mut self, to: SeekFrom) -> std::io::Result<u64> {
        self.0.seek(to)
    }
}

impl MediaSource for Reader {
    fn is_seekable(&self) -> bool {
        true
    }
    fn byte_len(&self) -> Option<u64> {
        self.0.byte_len()
    }
}

struct Info {
    sample_rate: u32,
    channels: usize,
    /// Frames, when the container says.
    declared_frames: Option<u64>,
}

/// An opened file, decoded packet by packet.
struct Decoding {
    format: Box<dyn FormatReader>,
    decoder: Box<dyn AudioDecoder>,
    track_id: u32,
    declared_frames: Option<u64>,
    /// Set once the position is a guess: the decoder trims encoder padding by position, which would cut real audio.
    untrimmed: bool,
}

struct Chunk {
    /// Where the packet's first kept sample belongs, by the file's own timestamps.
    pts: i64,
    data: Box<[u8]>,
    info: Info,
}

impl Decoding {
    fn open(mut source: Box<dyn MediaBytes>, extension: Option<&str>) -> Result<Self, String> {
        source.prepare().map_err(|e| format!("Couldn't read this audio file: {e}"))?;
        let stream = MediaSourceStream::new(Box::new(Reader(source)), Default::default());
        let mut hint = Hint::new();
        if let Some(extension) = extension {
            hint.with_extension(extension);
        }
        let format = symphonia::default::get_probe()
            .probe(&hint, stream, FormatOptions::default(), MetadataOptions::default())
            .map_err(|e| format!("Couldn't read this audio file: {e}"))?;
        let track = format.default_track(TrackType::Audio).ok_or("The file has no audio track")?;
        let (track_id, declared_frames) = (track.id, track.num_frames);
        let params = track.codec_params.as_ref().and_then(|p| p.audio()).ok_or("The file's first track is not audio")?;
        let decoder = symphonia::default::get_codecs()
            .make_audio_decoder(params, &AudioDecoderOptions::default())
            .map_err(|e| format!("No decoder for this audio format: {e}"))?;
        Ok(Self { format, decoder, track_id, declared_frames, untrimmed: false })
    }

    /// Continues from about `pts`, at or before it where the format knows exactly.
    fn seek(&mut self, pts: i64) -> Result<(), String> {
        let to = SeekTo::Timestamp { ts: Timestamp::from(pts), track_id: self.track_id };
        self.format.seek(SeekMode::Coarse, to).map_err(|e| format!("Couldn't seek in this audio file: {e}"))?;
        self.decoder.reset();
        Ok(())
    }

    /// The next packet's samples, interleaved into `samples`; `None` at the end.
    /// A damaged packet is skipped rather than failing the track: a few lost milliseconds beat a track that won't play.
    fn next(&mut self, samples: &mut Vec<f32>) -> Result<Option<Chunk>, String> {
        while let Some(mut packet) = self.format.next_packet().map_err(|e| format!("Couldn't read the audio: {e}"))? {
            if packet.track_id != self.track_id {
                continue;
            }
            if self.untrimmed {
                (packet.trim_start, packet.trim_end) = Default::default();
            }
            let pts = packet.pts.get() + packet.trim_start.get() as i64;
            match self.decoder.decode(&packet) {
                Ok(buffer) => {
                    let spec = buffer.spec();
                    let info = Info { sample_rate: spec.rate(), channels: spec.channels().count().max(1), declared_frames: self.declared_frames };
                    samples.resize(buffer.samples_interleaved(), f32::MID);
                    buffer.copy_to_slice_interleaved(&mut *samples);
                    return Ok(Some(Chunk { pts, data: packet.data, info }));
                }
                Err(Error::DecodeError(_)) => continue,
                Err(e) => return Err(format!("Couldn't decode the audio: {e}")),
            }
        }
        Ok(None)
    }
}

/// Packets after a seek whose output is unreliable, until the decoder has its history back.
const WARM_UP_PACKETS: usize = 3;
/// Consecutive packets that identify a place in a file.
const ANCHOR_PACKETS: usize = 4;

/// The first packets of a segment whose position is only an estimate, and where each begins within it.
type Anchor = Vec<(Box<[u8]>, u64)>;

/// What the decoders of one stream share.
struct Shared {
    /// Weak, so that decoding stops when the track is dropped.
    pcm: Weak<PcmStream>,
    extension: Option<String>,
    /// Added to a packet's timestamp to get its frame.
    base: i64,
    rate: u32,
    /// MP3 seeks by guessing where a time is in the file; the guess is corrected when the decoders meet.
    approximate: bool,
    anchors: Mutex<HashMap<usize, Arc<Anchor>>>,
}

impl Shared {
    /// Appends one packet to `segment`. `false` when this decoder is done: it has reached the next segment (finding
    /// out here, for an estimated one, where that really begins), or nobody wants the track.
    fn append(&self, segment: usize, chunk: &Chunk, samples: &[f32], written: &mut u64, recent: &mut VecDeque<(Box<[u8]>, u64)>) -> bool {
        let Some(pcm) = self.pcm.upgrade() else { return false };
        let at = pcm.start_of(segment) + *written;
        let next = pcm.next_after(segment);
        if let Some((next, start)) = next {
            if !self.approximate {
                let room = start.saturating_sub(at) as usize * chunk.info.channels;
                if room <= samples.len() {
                    pcm.append(segment, &samples[..room]);
                    return false;
                }
            } else if let Some(anchor) = self.anchors.lock().unwrap_or_else(PoisonError::into_inner).get(&next).cloned() {
                recent.push_back((chunk.data.clone(), at));
                if recent.len() > anchor.len() {
                    recent.pop_front();
                }
                if recent.len() == anchor.len() && recent.iter().zip(anchor.iter()).all(|((a, _), (b, _))| a == b) {
                    pcm.set_start(next, recent[0].1.saturating_sub(anchor[0].1));
                    pcm.append(segment, samples);
                    return false;
                }
            }
        }
        *written += (samples.len() / chunk.info.channels) as u64;
        pcm.append(segment, samples)
    }

    /// Decodes `segment` from `wanted` on: the second place a track is read from after a seek past what has arrived.
    fn jump(&self, source: Box<dyn MediaBytes>, segment: usize, wanted: u64) -> Result<bool, String> {
        let mut decoding = Decoding::open(source, self.extension.as_deref())?;
        // Half a second early, to have warmed up by the time it gets there.
        decoding.untrimmed = self.approximate;
        decoding.seek((wanted.saturating_sub(u64::from(self.rate) / 2) as i64 - self.base).max(-self.base))?;
        let mut samples = Vec::new();
        for _ in 0..WARM_UP_PACKETS {
            if decoding.next(&mut samples)?.is_none() {
                return Ok(true);
            }
        }
        let (mut written, mut recent, mut anchor) = (0u64, VecDeque::new(), Anchor::new());
        let mut first = true;
        while let Some(chunk) = decoding.next(&mut samples)? {
            let Some(pcm) = self.pcm.upgrade() else { return Ok(false) };
            if first {
                first = false;
                let start = (chunk.pts + self.base).max(0) as u64;
                // An estimate that lands past the target would leave the reader waiting just short of it.
                pcm.set_start(segment, if self.approximate { start.min(wanted) } else { start });
            }
            if self.approximate && anchor.len() < ANCHOR_PACKETS {
                anchor.push((chunk.data.clone(), written));
                if anchor.len() == ANCHOR_PACKETS {
                    // Digital silence repeats the same packet, which would match anywhere.
                    if anchor.iter().all(|(data, _)| *data == anchor[0].0) {
                        anchor.remove(0);
                    } else {
                        self.anchors.lock().unwrap_or_else(PoisonError::into_inner).insert(segment, Arc::new(anchor.clone()));
                    }
                }
            }
            if !self.append(segment, &chunk, &samples, &mut written, &mut recent) {
                return Ok(false);
            }
        }
        Ok(true)
    }
}

/// Lets the stream start a second decoder, where the source can be read twice.
fn allow_jumps(pcm: &Arc<PcmStream>, shared: &Arc<Shared>, spare: Box<dyn MediaBytes>) {
    let (shared, spare) = (shared.clone(), Mutex::new(spare));
    pcm.set_jump(move |segment, wanted| {
        let Some(source) = spare.lock().unwrap_or_else(PoisonError::into_inner).reopen() else { return };
        let shared = shared.clone();
        std::thread::spawn(move || {
            let ended = shared.jump(source, segment, wanted).unwrap_or_else(|error| {
                eprintln!("audio stream ended early: {error}");
                false
            });
            if let Some(pcm) = shared.pcm.upgrade() {
                pcm.finish(segment, ended);
            }
        });
    });
}

/// Samples collected into planar channels.
#[derive(Default)]
struct Whole {
    sample_rate: u32,
    planar: Vec<Vec<f32>>,
}

impl Whole {
    fn push(&mut self, info: &Info, interleaved: &[f32]) {
        self.sample_rate = info.sample_rate;
        if self.planar.is_empty() {
            self.planar = vec![Vec::new(); info.channels];
        }
        for frame in interleaved.chunks(info.channels) {
            for (channel, sample) in self.planar.iter_mut().zip(frame) {
                channel.push(*sample);
            }
        }
    }

    fn finish(self) -> Result<DecodedAudio, String> {
        if self.sample_rate == 0 || self.planar.first().is_none_or(Vec::is_empty) {
            return Err("The file contains no audio".into());
        }
        Ok(DecodedAudio { sample_rate: self.sample_rate, channel_data: self.planar, stream: None })
    }
}

/// Decodes an entire audio file held in memory. `extension` (e.g. `"mp3"`) is a hint that makes probing cheaper and more reliable.
/// Mono stays mono and everything else keeps its channels, at the file's own sample rate (the mixer resamples on the way out).
pub fn decode_audio(bytes: Vec<u8>, extension: Option<&str>) -> Result<DecodedAudio, String> {
    let mut decoding = Decoding::open(Box::new(Cursor::new(bytes)), extension)?;
    let (mut whole, mut samples) = (Whole::default(), Vec::new());
    while let Some(chunk) = decoding.next(&mut samples)? {
        whole.push(&chunk.info, &samples);
    }
    whole.finish()
}

type Outcome = Result<Arc<DecodedAudio>, String>;

#[derive(Default)]
struct Slot {
    outcome: Option<Outcome>,
    waker: Option<Waker>,
}

fn deliver(slot: &Mutex<Slot>, outcome: Outcome) {
    let waker = {
        let mut slot = slot.lock().unwrap_or_else(PoisonError::into_inner);
        slot.outcome = Some(outcome);
        slot.waker.take()
    };
    if let Some(waker) = waker {
        waker.wake();
    }
}

/// Decodes on a thread of its own (in the browser, between the page's other work) and resolves as soon as there is enough to start playing; the rest goes on
/// arriving in the result's [`PcmStream`]. A file that doesn't say how long it is gets decoded whole first. The thread
/// gives up once nothing holds the audio any more.
pub async fn open_streaming(source: Box<dyn MediaBytes>, extension: Option<String>) -> Outcome {
    let slot = Arc::new(Mutex::new(Slot::default()));
    let shared = slot.clone();
    #[cfg(not(target_arch = "wasm32"))]
    std::thread::spawn(move || beatseam_core::http::block_on(run(source, extension.as_deref(), shared)));
    #[cfg(target_arch = "wasm32")]
    wasm_bindgen_futures::spawn_local(async move { run(source, extension.as_deref(), shared).await });
    std::future::poll_fn(move |cx| {
        let mut slot = slot.lock().unwrap_or_else(PoisonError::into_inner);
        match slot.outcome.take() {
            Some(outcome) => Poll::Ready(outcome),
            None => {
                slot.waker = Some(cx.waker().clone());
                Poll::Pending
            }
        }
    })
    .await
}

async fn ready(pace: &mut Option<Box<dyn Pace>>) {
    if let Some(pace) = pace {
        std::future::poll_fn(|cx| pace.poll_ready(cx)).await;
    }
}

async fn run(source: Box<dyn MediaBytes>, extension: Option<&str>, slot: Arc<Mutex<Slot>>) {
    // Taken before the source is read, and only used if it turns out to be needed.
    let spare = source.reopen();
    let mut pace = source.pace();
    ready(&mut pace).await;
    let mut opened = Decoding::open(source, extension);
    // Some files can't be opened from their beginning alone, such as one whose index is at the end.
    if opened.is_err()
        && let Some(pace) = &mut pace
    {
        std::future::poll_fn(|cx| pace.poll_all(cx)).await;
        opened = Decoding::open(pace.restart(), extension);
    }
    let outcome = match opened {
        Ok(decoding) => stream_from_start(decoding, pace, extension, spare, &slot).await,
        Err(error) => Some(Err(error)),
    };
    if let Some(outcome) = outcome {
        deliver(&slot, outcome);
    }
}

/// The decoder of segment 0. Returns what is still to be handed over, if it never got as far as playing.
async fn stream_from_start(
    mut decoding: Decoding,
    mut pace: Option<Box<dyn Pace>>,
    extension: Option<&str>,
    mut spare: Option<Box<dyn MediaBytes>>,
    slot: &Arc<Mutex<Slot>>,
) -> Option<Outcome> {
    let mut whole = Whole::default();
    let mut stream: Option<(Arc<PcmStream>, Arc<Shared>)> = None;
    let mut waiting: Option<Arc<DecodedAudio>> = None;
    let mut delivered = false;
    let (mut samples, mut written, mut recent) = (Vec::new(), 0, VecDeque::new());
    // The caller dropped its future: before there was anything to hand over, or without ever taking it.
    let abandoned = |slot: &Arc<Mutex<Slot>>, delivered: bool| {
        Arc::strong_count(slot) == 1 && (!delivered || slot.lock().unwrap_or_else(PoisonError::into_inner).outcome.is_some())
    };
    let result = loop {
        ready(&mut pace).await;
        let chunk = match decoding.next(&mut samples) {
            Ok(Some(chunk)) => chunk,
            Ok(None) => break Ok(true),
            Err(error) => break Err(error),
        };
        if abandoned(slot, delivered) {
            break Ok(false);
        }
        let Some(declared) = chunk.info.declared_frames.filter(|f| *f > 0) else {
            whole.push(&chunk.info, &samples);
            continue;
        };
        if stream.is_none() {
            let pcm = Arc::new(PcmStream::new(chunk.info.channels, declared));
            let shared = Arc::new(Shared {
                pcm: Arc::downgrade(&pcm),
                extension: extension.map(str::to_owned),
                base: -chunk.pts,
                rate: chunk.info.sample_rate,
                approximate: extension == Some("mp3"),
                anchors: Mutex::default(),
            });
            if let Some(spare) = spare.take() {
                allow_jumps(&pcm, &shared, spare);
            }
            waiting = Some(Arc::new(DecodedAudio { sample_rate: chunk.info.sample_rate, channel_data: Vec::new(), stream: Some(pcm.clone()) }));
            stream = Some((pcm, shared));
        }
        let Some((pcm, shared)) = &stream else { continue };
        let more = shared.append(0, &chunk, &samples, &mut written, &mut recent);
        // A file shorter than the head start is handed over after the loop.
        if pcm.ready_frames() >= u64::from(shared.rate) * PREBUFFER_SECONDS
            && let Some(audio) = waiting.take()
        {
            delivered = true;
            deliver(slot, Ok(audio));
        }
        // `delivered` and only the handles held here left: the track was dropped.
        if !more || (delivered && Arc::strong_count(pcm) == 1) {
            break Ok(false);
        }
    };
    let ended = matches!(result, Ok(true));
    if let Some((pcm, _)) = &stream {
        pcm.finish(0, ended);
    }
    if delivered {
        // Too late to fail the load: the track ends where the data did.
        if let Err(error) = result {
            eprintln!("audio stream ended early: {error}");
        }
        return None;
    }
    Some(result.and_then(|_| match waiting.take() {
        Some(audio) if audio.duration_seconds() > 0.0 => Ok(audio),
        Some(_) => Err("The file contains no audio".into()),
        None => whole.finish().map(Arc::new),
    }))
}

#[cfg(test)]
mod tests {
    use std::sync::Condvar;

    use beatseam_core::audio::{PcmCursor, PcmRead};

    use super::*;

    /// A file whose bytes past `available` arrive only when the test says so - except the very end, which the decoder
    /// looks at for trailing tags and a server hands out as readily as any other range.
    struct Trickle {
        data: Cursor<Vec<u8>>,
        available: Arc<(Mutex<u64>, Condvar)>,
    }

    impl Read for Trickle {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            let at = self.data.position();
            let (lock, arrived) = &*self.available;
            let length = self.data.get_ref().len() as u64;
            let tail = length - 64 * 1024;
            let available = arrived.wait_while(lock.lock().unwrap(), |a| at >= *a && at < tail).unwrap();
            let available = if at >= tail { length } else { *available };
            let room = available.saturating_sub(at).min(buf.len() as u64) as usize;
            self.data.read(&mut buf[..room])
        }
    }

    impl Seek for Trickle {
        fn seek(&mut self, to: SeekFrom) -> std::io::Result<u64> {
            self.data.seek(to)
        }
    }

    impl MediaBytes for Trickle {
        fn byte_len(&self) -> Option<u64> {
            Some(self.data.get_ref().len() as u64)
        }

        /// A second request gets whatever it asks for at once, as a range request past a slow download does.
        fn reopen(&self) -> Option<Box<dyn MediaBytes>> {
            Some(Box::new(Trickle { data: Cursor::new(self.data.get_ref().clone()), available: Arc::new((Mutex::new(u64::MAX), Condvar::new())) }))
        }
    }

    fn wait_for(what: &str, ready: impl Fn() -> bool) {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while !ready() {
            assert!(std::time::Instant::now() < deadline, "{what} never happened");
            std::thread::yield_now();
        }
    }

    /// Seeks far past what has arrived, then lets the first download catch up with the second.
    fn seek_ahead_and_join(bytes: Vec<u8>, extension: &str, tolerance: f32) {
        let whole = decode_audio(bytes.clone(), Some(extension)).unwrap();
        let (total, rate) = (whole.channel_data[0].len() as u64, u64::from(whole.sample_rate));
        let available = Arc::new((Mutex::new(bytes.len() as u64 / 5), Condvar::new()));
        let source = Trickle { data: Cursor::new(bytes), available: available.clone() };
        let audio = beatseam_core::http::block_on(open_streaming(Box::new(source), Some(extension.into()))).unwrap();
        let stream = audio.stream.clone().unwrap();

        let target = total * 3 / 4;
        assert_eq!(stream.sample(target, 0), None);
        stream.request(target, rate * 5);
        wait_for("audio at the seek target", || stream.sample(target + rate, 0).is_some());
        assert_eq!(stream.sample(total / 2, 0), None, "what lies between is still to come: {stream:?}");

        // A reader that is already playing from the seek target.
        let (mut cursor, mut position) = (PcmCursor::default(), target as f64);
        assert!(matches!(stream.read(&mut cursor, &mut position), PcmRead::Frame(..)));

        *available.0.lock().unwrap() = u64::MAX;
        available.1.notify_all();
        wait_for("the join", || stream.is_done());

        // It has been moved along with its segment, so it is still on the same audio and now knows where that is.
        let PcmRead::Frame(left, _) = stream.read(&mut cursor, &mut position) else { panic!("{stream:?}") };
        assert!((left - whole.channel_data[0][position as usize]).abs() <= tolerance, "at {position}: {stream:?}");
        // An estimated read keeps the encoder's padding at the very end: under one MP3 frame.
        let slack = if extension == "mp3" { 1152 } else { 0 };
        assert!(stream.frames().abs_diff(total) <= slack, "{} frames, not {total}", stream.frames());
        for frame in (0..total - 2).step_by(997) {
            let sample = stream.sample(frame, 0).unwrap_or_else(|| panic!("a gap at {frame}: {stream:?}"));
            assert!((sample - whole.channel_data[0][frame as usize]).abs() <= tolerance, "frame {frame} differs: {stream:?}");
        }
    }

    #[test]
    fn a_seek_past_the_download_reads_there_and_the_two_join_exactly() {
        // A period that doesn't divide the block size, so that a shifted join would show.
        seek_ahead_and_join(wav(2, 8000, 8000 * 60, |i, _| ((i % 1009) as i16) * 20), "wav", 0.0);
    }

    #[test]
    fn a_variable_bitrate_mp3_has_its_estimated_position_corrected_on_joining() {
        seek_ahead_and_join(include_bytes!("../tests/fixtures/vbr.mp3").to_vec(), "mp3", 1e-3);
    }

    #[test]
    fn a_stream_is_handed_over_before_all_of_it_has_arrived() {
        let bytes = wav(2, 8000, 8000 * 20, |i, c| ((i % 1000) as i16) * if c == 0 { 1 } else { -1 });
        let whole = decode_audio(bytes.clone(), Some("wav")).unwrap();
        // Five of the twenty seconds.
        let available = Arc::new((Mutex::new(bytes.len() as u64 / 4), Condvar::new()));
        let source = Trickle { data: Cursor::new(bytes), available: available.clone() };

        let audio = beatseam_core::http::block_on(open_streaming(Box::new(source), Some("wav".into()))).unwrap();
        let stream = audio.stream.clone().unwrap();
        assert!(!stream.is_done());
        assert_eq!(audio.duration_seconds(), 20.0, "the whole length is known from the start");
        assert!((8000 * 2..8000 * 6).contains(&stream.ready_frames()));
        assert_eq!(stream.sample(8000 * 19, 0), None);

        *available.0.lock().unwrap() = u64::MAX;
        available.1.notify_all();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while !stream.is_done() {
            assert!(std::time::Instant::now() < deadline, "the rest never arrived: {stream:?}");
            std::thread::yield_now();
        }
        assert_eq!(stream.ready_frames(), 8000 * 20);
        for frame in [0, 8191, 8192, 99_999, 159_999] {
            for (channel, samples) in whole.channel_data.iter().enumerate() {
                assert_eq!(stream.sample(frame as u64, channel), Some(samples[frame]));
            }
        }
    }

    #[test]
    fn a_stream_of_something_else_fails_like_a_whole_file_does() {
        let source = Box::new(Cursor::new(b"not audio at all".to_vec()));
        assert!(beatseam_core::http::block_on(open_streaming(source, Some("mp3".into()))).is_err());
    }

    /// Feeds a source that can't block, as the browser's download does, and checks what comes out.
    fn download_in_pieces(bytes: Vec<u8>, extension: &str) {
        use beatseam_core::audio::GrowingBytes;

        let whole = decode_audio(bytes.clone(), Some(extension)).unwrap();
        let (writer, source) = GrowingBytes::new(None);
        writer.set_tail(bytes[bytes.len() - 64 * 1024..].to_vec());
        writer.set_total(bytes.len() as u64);
        // A short file is only decoded once it is all here.
        let early = bytes.len() > 1024 * 1024;
        let half = if early { bytes.len() / 2 } else { bytes.len() };
        writer.push(&bytes[..half]);
        if !early {
            writer.finish(Ok(()));
        }

        let audio = beatseam_core::http::block_on(open_streaming(Box::new(source), Some(extension.into()))).unwrap();
        let stream = audio.stream.clone().unwrap();
        if early {
            assert!(!stream.is_done(), "ready to play while half is still to come");
            for chunk in bytes[half..].chunks(50_000) {
                writer.push(chunk);
            }
            writer.finish(Ok(()));
        }
        wait_for("the decode finished", || stream.is_done());
        assert_eq!(stream.frames(), whole.channel_data[0].len() as u64);
        let last = stream.frames() - 1;
        assert_eq!(stream.sample(last, 0), Some(whole.channel_data[0][last as usize]));
    }

    #[test]
    fn a_download_that_is_read_as_it_arrives_decodes_the_same_as_the_whole_file() {
        download_in_pieces(wav(2, 44_100, 44_100 * 20, |i, _| (i % 2000) as i16), "wav");
        download_in_pieces(include_bytes!("../tests/fixtures/vbr.mp3").to_vec(), "mp3");
    }

    #[test]
    fn a_download_that_stops_short_ends_the_track_where_it_stopped() {
        use beatseam_core::audio::GrowingBytes;

        let bytes = wav(1, 44_100, 44_100 * 20, |i, _| (i % 2000) as i16);
        let (writer, source) = GrowingBytes::new(None);
        writer.set_tail(bytes[bytes.len() - 64 * 1024..].to_vec());
        writer.set_total(bytes.len() as u64);
        writer.push(&bytes[..bytes.len() / 2]);
        let audio = beatseam_core::http::block_on(open_streaming(Box::new(source), Some("wav".into()))).unwrap();
        writer.finish(Err("the connection dropped".into()));
        let stream = audio.stream.clone().unwrap();
        wait_for("the decode gave up", || stream.is_done());
        assert!(stream.ready_frames() > 0 && stream.ready_frames() < 44_100 * 11);
    }

    fn wav(channels: u16, rate: u32, frames: usize, sample: impl Fn(usize, u16) -> i16) -> Vec<u8> {
        let mut bytes = Vec::new();
        let spec = hound::WavSpec { channels, sample_rate: rate, bits_per_sample: 16, sample_format: hound::SampleFormat::Int };
        {
            let mut writer = hound::WavWriter::new(Cursor::new(&mut bytes), spec).unwrap();
            for i in 0..frames {
                for c in 0..channels {
                    writer.write_sample(sample(i, c)).unwrap();
                }
            }
            writer.finalize().unwrap();
        }
        bytes
    }

    #[test]
    fn a_stereo_wav_decodes_to_planar_channels_at_its_own_rate() {
        let audio = decode_audio(wav(2, 22_050, 1000, |i, c| if c == 0 { i as i16 } else { -(i as i16) }), Some("wav")).unwrap();
        assert_eq!((audio.sample_rate, audio.number_of_channels(), audio.channel_data[0].len()), (22_050, 2, 1000));
        assert!((audio.channel_data[0][500] - 500.0 / 32768.0).abs() < 1e-6);
        assert!((audio.channel_data[1][500] + 500.0 / 32768.0).abs() < 1e-6);
        assert!((audio.duration_seconds() - 1000.0 / 22_050.0).abs() < 1e-9);
    }

    #[test]
    fn mono_stays_mono_and_the_extension_hint_is_optional() {
        let audio = decode_audio(wav(1, 8000, 100, |i, _| (i * 100) as i16), None).unwrap();
        assert_eq!((audio.number_of_channels(), audio.sample_rate), (1, 8000));
    }

    #[test]
    fn things_that_are_not_audio_fail_with_a_message() {
        for bytes in [b"just some text, not audio at all".to_vec(), Vec::new(), vec![0u8; 64]] {
            let error = decode_audio(bytes, Some("mp3")).unwrap_err();
            assert!(!error.is_empty(), "{error}");
        }
    }

    #[test]
    fn a_wav_with_no_samples_is_reported_as_empty() {
        assert!(decode_audio(wav(2, 44_100, 0, |_, _| 0), Some("wav")).is_err());
    }
}
