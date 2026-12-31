//! PCM that arrives while it is being played.
//!
//! The stream is made of *segments*, each a run of frames appended by one decoder. There is normally just the one that
//! starts at frame 0; a seek far past it adds another from there, and a decoder that reaches the next segment stops,
//! so the two join. Writers never make the audio thread wait: a segment is a table of blocks, each published once.

use std::sync::atomic::{AtomicU8, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};

/// Frames per block.
const BLOCK_FRAMES: usize = 8192;
/// How many places one track can be decoded from; seeks beyond that wait for the data.
const MAX_SEGMENTS: usize = 8;

/// Still being appended to.
const LIVE: u8 = 0;
/// Stopped on reaching a later segment, or by failing.
const STOPPED: u8 = 1;
/// Reached the end of the track.
const ENDED: u8 = 2;

struct Segment {
    start: AtomicU64,
    ready: AtomicU64,
    state: AtomicU8,
    blocks: Box<[OnceLock<Box<[f32]>>]>,
    /// Samples that don't fill a block yet; only the writer touches them.
    pending: Mutex<Vec<f32>>,
}

impl Segment {
    fn start(&self) -> u64 {
        self.start.load(Ordering::Acquire)
    }
    fn ready(&self) -> u64 {
        self.ready.load(Ordering::Acquire)
    }
    fn end(&self) -> u64 {
        self.start() + self.ready()
    }
    fn state(&self) -> u8 {
        self.state.load(Ordering::Acquire)
    }
    fn has(&self, frame: u64) -> bool {
        frame >= self.start() && frame < self.end()
    }
}

/// Where one reader is: which segment it reads and where that segment started when it last looked.
#[derive(Clone, Copy, Debug, Default)]
pub struct PcmCursor {
    at: Option<(usize, u64)>,
}

/// What there is at a position.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PcmRead {
    Frame(f32, f32),
    /// Not here yet.
    Waiting,
    /// Past the end of the track, or somewhere nothing will fill.
    Over,
}

type Jump = Box<dyn Fn(usize, u64) + Send + Sync>;

pub struct PcmStream {
    channels: usize,
    expected_frames: u64,
    segments: [OnceLock<Segment>; MAX_SEGMENTS],
    used: AtomicUsize,
    jump: OnceLock<Jump>,
}

impl PcmStream {
    /// A stream with segment 0, starting at frame 0.
    pub fn new(channels: usize, expected_frames: u64) -> Self {
        let stream = Self { channels: channels.max(1), expected_frames, segments: Default::default(), used: AtomicUsize::new(0), jump: OnceLock::new() };
        stream.add_segment(0);
        stream
    }

    pub fn channels(&self) -> usize {
        self.channels
    }

    fn add_segment(&self, start: u64) -> Option<usize> {
        let index = self.used.try_update(Ordering::AcqRel, Ordering::Acquire, |n| (n < MAX_SEGMENTS).then_some(n + 1)).ok()?;
        // Declared lengths can be estimates: leave room for a tenth more.
        let room = (self.expected_frames + self.expected_frames / 10).saturating_sub(start);
        let blocks = (0..(room as usize).div_ceil(BLOCK_FRAMES) + 16).map(|_| OnceLock::new()).collect();
        let _ = self.segments[index].set(Segment {
            start: AtomicU64::new(start),
            ready: AtomicU64::new(0),
            state: AtomicU8::new(LIVE),
            blocks,
            pending: Mutex::default(),
        });
        Some(index)
    }

    fn all(&self) -> impl Iterator<Item = (usize, &Segment)> {
        self.segments.iter().take(self.used.load(Ordering::Acquire)).enumerate().filter_map(|(i, s)| Some((i, s.get()?)))
    }

    fn segment(&self, index: usize) -> &Segment {
        self.segments[index].get().expect("segment indices come from this stream")
    }

    // ---- writing

    /// How to start decoding somewhere else: called with the new segment and the frame it is wanted from.
    pub fn set_jump(&self, jump: impl Fn(usize, u64) + Send + Sync + 'static) {
        let _ = self.jump.set(Box::new(jump));
    }

    /// Someone is about to read from `frame`: starts decoding there if that beats waiting.
    /// `near` is how many frames short of it an ongoing decode may be and still be worth waiting for.
    pub fn request(&self, frame: u64, near: u64) {
        let Some(jump) = self.jump.get() else { return };
        if frame >= self.frames() || self.all().any(|(_, s)| s.has(frame) || (s.state() == LIVE && s.start() <= frame && frame <= s.end() + near)) {
            return;
        }
        if let Some(index) = self.add_segment(frame) {
            jump(index, frame);
        }
    }

    /// Where a segment begins, settled by its writer before the first samples (or corrected afterwards, which moves
    /// its readers along with it).
    pub fn set_start(&self, segment: usize, start: u64) {
        self.segment(segment).start.store(start, Ordering::Release);
    }

    pub fn start_of(&self, segment: usize) -> u64 {
        self.segment(segment).start()
    }

    /// The nearest other segment with audio that begins after this one does.
    pub fn next_after(&self, segment: usize) -> Option<(usize, u64)> {
        let from = self.start_of(segment);
        self.all().filter(|(i, s)| *i != segment && s.ready() > 0 && s.start() > from).map(|(i, s)| (i, s.start())).min_by_key(|(_, start)| *start)
    }

    /// Appends interleaved samples. `false` once there is no more room.
    pub fn append(&self, segment: usize, interleaved: &[f32]) -> bool {
        let segment = self.segment(segment);
        let mut pending = segment.pending.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        pending.extend_from_slice(interleaved);
        let block = BLOCK_FRAMES * self.channels;
        while pending.len() >= block {
            let rest = pending.split_off(block);
            if !self.publish(segment, std::mem::replace(&mut *pending, rest)) {
                return false;
            }
        }
        true
    }

    /// Publishes the last, partial block and closes the segment. `ended`: this was the end of the track.
    pub fn finish(&self, segment: usize, ended: bool) {
        let segment = self.segment(segment);
        let rest = std::mem::take(&mut *segment.pending.lock().unwrap_or_else(std::sync::PoisonError::into_inner));
        if !rest.is_empty() {
            self.publish(segment, rest);
        }
        segment.state.store(if ended { ENDED } else { STOPPED }, Ordering::Release);
    }

    fn publish(&self, segment: &Segment, samples: Vec<f32>) -> bool {
        let ready = segment.ready.load(Ordering::Relaxed);
        let frames = (samples.len() / self.channels) as u64;
        let Some(slot) = segment.blocks.get(ready as usize / BLOCK_FRAMES) else { return false };
        let _ = slot.set(samples.into_boxed_slice());
        segment.ready.store(ready + frames, Ordering::Release);
        true
    }

    // ---- reading

    /// Frames in segment 0, i.e. playable from the beginning without a gap.
    pub fn ready_frames(&self) -> u64 {
        self.segment(0).ready()
    }

    /// Nothing more will arrive.
    pub fn is_done(&self) -> bool {
        self.all().all(|(_, s)| s.state() != LIVE)
    }

    /// The track's length: what the file declares until a decoder has reached the end.
    pub fn frames(&self) -> u64 {
        let ended = self.all().find(|(_, s)| s.state() == ENDED).map(|(_, s)| s.end());
        ended.unwrap_or_else(|| self.all().map(|(_, s)| s.end()).fold(self.expected_frames, u64::max))
    }

    fn get(&self, segment: &Segment, frame: u64, channel: usize) -> Option<f32> {
        let local = frame.checked_sub(segment.start())?;
        if local >= segment.ready() {
            return None;
        }
        let block = segment.blocks[local as usize / BLOCK_FRAMES].get()?;
        block.get(local as usize % BLOCK_FRAMES * self.channels + channel.min(self.channels - 1)).copied()
    }

    /// One sample, from whichever segment has it.
    pub fn sample(&self, frame: u64, channel: usize) -> Option<f32> {
        self.all().find_map(|(_, s)| self.get(s, frame, channel))
    }

    /// The (left, right) frame at `position`, interpolated. A reader stays with its segment while that has data, and
    /// `position` moves with the segment if where it begins is corrected.
    pub fn read(&self, cursor: &mut PcmCursor, position: &mut f64) -> PcmRead {
        if let Some((index, start)) = cursor.at {
            let now = self.start_of(index);
            *position += now as f64 - start as f64;
            cursor.at = Some((index, now));
        }
        let frame = position.max(0.0) as u64;
        let current = cursor.at.map(|(i, _)| i).filter(|i| self.segment(*i).has(frame));
        let Some(index) = current.or_else(|| self.all().find(|(_, s)| s.has(frame)).map(|(i, _)| i)) else {
            return if self.coming(frame) { PcmRead::Waiting } else { PcmRead::Over };
        };
        let segment = self.segment(index);
        cursor.at = Some((index, segment.start()));
        let frac = position.fract() as f32;
        let at = |channel: usize| {
            let here = self.get(segment, frame, channel).unwrap_or(0.0);
            let next = self.get(segment, frame + 1, channel).or_else(|| self.sample(frame + 1, channel)).unwrap_or(here);
            here + (next - here) * frac
        };
        let left = at(0);
        PcmRead::Frame(left, if self.channels > 1 { at(1) } else { left })
    }

    fn coming(&self, frame: u64) -> bool {
        frame < self.frames() && self.all().any(|(_, s)| s.state() == LIVE && s.start() <= frame)
    }
}

impl std::fmt::Debug for PcmStream {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "PcmStream(of {} frames:", self.frames())?;
        for (_, s) in self.all() {
            write!(f, " {}..{}", s.start(), s.end())?;
        }
        write!(f, ")")
    }
}

impl PartialEq for PcmStream {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self, other)
    }
}
