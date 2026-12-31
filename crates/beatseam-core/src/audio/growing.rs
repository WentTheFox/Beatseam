//! A file that is read while it is still arriving, for hosts that can't block a thread on it (the browser). The
//! decoder asks [`Pace`] before each step, so that a read never runs past what is here.

use std::io::{Error, Read, Seek, SeekFrom};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::task::{Context, Poll, Waker};

use super::{MediaBytes, Pace};

/// How far past the decoder's position must have arrived before it takes a step: more than any packet, together
/// with what the format reader reads ahead.
const MARGIN: u64 = 256 * 1024;
/// Steps between pauses that let the rest of the program run.
const STEPS_PER_BREATH: u32 = 64;

/// Wakes a waker once the program has had a turn.
pub type Breathe = Arc<dyn Fn(Waker) + Send + Sync>;

#[derive(Default)]
struct State {
    data: Vec<u8>,
    total: Option<u64>,
    /// The file's last bytes, fetched on their own: decoders look there for trailing tags.
    tail: Vec<u8>,
    /// Set once nothing more will arrive; an error when it stopped short.
    done: Option<Result<(), String>>,
    wakers: Vec<Waker>,
}

#[derive(Clone, Default)]
struct Shared(Arc<Mutex<State>>);

impl State {
    /// Kept once, however often the same task asks.
    fn wake_later(&mut self, waker: &Waker) {
        if !self.wakers.iter().any(|w| w.will_wake(waker)) {
            self.wakers.push(waker.clone());
        }
    }
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The end that receives the file.
pub struct GrowingWriter(Shared);

impl GrowingWriter {
    fn change(&self, change: impl FnOnce(&mut State)) {
        let wakers = {
            let mut state = self.0.lock();
            change(&mut state);
            std::mem::take(&mut state.wakers)
        };
        wakers.into_iter().for_each(Waker::wake);
    }

    pub fn set_total(&self, total: u64) {
        self.change(|s| s.total = Some(total));
    }

    pub fn set_tail(&self, tail: Vec<u8>) {
        self.change(|s| s.tail = tail);
    }

    pub fn push(&self, chunk: &[u8]) {
        self.change(|s| s.data.extend_from_slice(chunk));
    }

    pub fn finish(&self, result: Result<(), String>) {
        self.change(|s| {
            if result.is_ok() {
                s.total = Some(s.data.len() as u64);
            }
            s.done = Some(result);
        });
    }

    /// Nothing reads this any more, so the download can stop.
    pub fn abandoned(&self) -> bool {
        Arc::strong_count(&self.0.0) == 1
    }
}

/// The end that reads it.
pub struct GrowingBytes {
    shared: Shared,
    position: Arc<Mutex<u64>>,
    breathe: Option<Breathe>,
}

impl GrowingBytes {
    pub fn new(breathe: Option<Breathe>) -> (GrowingWriter, Self) {
        let shared = Shared::default();
        (GrowingWriter(shared.clone()), Self { shared, position: Arc::default(), breathe })
    }

    fn position(&self) -> u64 {
        *self.position.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn set_position(&self, position: u64) {
        *self.position.lock().unwrap_or_else(PoisonError::into_inner) = position;
    }
}

impl Read for GrowingBytes {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let at = self.position();
        let state = self.shared.lock();
        let tail_start = state.total.map(|t| t.saturating_sub(state.tail.len() as u64));
        let from = if at < state.data.len() as u64 {
            &state.data[at as usize..]
        } else if let Some(start) = tail_start.filter(|start| at >= *start && at - start < state.tail.len() as u64) {
            &state.tail[(at - start) as usize..]
        } else if state.total.is_some_and(|t| at >= t) {
            &[]
        } else {
            return Err(Error::other(match &state.done {
                Some(Err(message)) => message.clone(),
                _ => "that part of the file hasn't arrived".into(),
            }));
        };
        let n = from.len().min(buf.len());
        buf[..n].copy_from_slice(&from[..n]);
        drop(state);
        self.set_position(at + n as u64);
        Ok(n)
    }
}

impl Seek for GrowingBytes {
    fn seek(&mut self, to: SeekFrom) -> std::io::Result<u64> {
        let total = self.shared.lock().total;
        let next = match to {
            SeekFrom::Start(at) => Some(at),
            SeekFrom::Current(by) => self.position().checked_add_signed(by),
            SeekFrom::End(by) => total.and_then(|t| t.checked_add_signed(by)),
        };
        let next = next.ok_or_else(|| Error::other("can't seek there"))?;
        self.set_position(next);
        Ok(next)
    }
}

impl MediaBytes for GrowingBytes {
    fn byte_len(&self) -> Option<u64> {
        self.shared.lock().total
    }

    fn pace(&self) -> Option<Box<dyn Pace>> {
        Some(Box::new(Pacing { shared: self.shared.clone(), position: self.position.clone(), breathe: self.breathe.clone(), steps: 0 }))
    }
}

struct Pacing {
    shared: Shared,
    position: Arc<Mutex<u64>>,
    breathe: Option<Breathe>,
    steps: u32,
}

impl Pace for Pacing {
    fn poll_ready(&mut self, cx: &mut Context<'_>) -> Poll<()> {
        let at = *self.position.lock().unwrap_or_else(PoisonError::into_inner);
        {
            let mut state = self.shared.lock();
            // Without a known length there is nothing to decode against until it has all come.
            if state.done.is_none() && (state.total.is_none() || (state.data.len() as u64) < at + MARGIN) {
                state.wake_later(cx.waker());
                return Poll::Pending;
            }
        }
        self.steps += 1;
        match &self.breathe {
            Some(breathe) if self.steps >= STEPS_PER_BREATH => {
                self.steps = 0;
                breathe(cx.waker().clone());
                Poll::Pending
            }
            _ => Poll::Ready(()),
        }
    }

    fn poll_all(&mut self, cx: &mut Context<'_>) -> Poll<()> {
        let mut state = self.shared.lock();
        if state.done.is_some() {
            return Poll::Ready(());
        }
        state.wake_later(cx.waker());
        Poll::Pending
    }

    fn restart(&self) -> Box<dyn MediaBytes> {
        Box::new(GrowingBytes { shared: self.shared.clone(), position: Arc::default(), breathe: self.breathe.clone() })
    }
}
