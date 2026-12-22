//! A single-threaded executor and timer wheel. The clock is a plain number the host advances from the wall clock on
//! every UI tick; tasks are polled by `run_until_stalled`. Used by the hosts behind every UI, the browser included.

use std::cell::{Cell, RefCell};
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, OnceLock};
use std::sync::atomic::{AtomicBool, Ordering};
use std::task::{Context, Poll, Wake, Waker};
use std::thread::ThreadId;

use super::Runtime;

type Notify = Arc<OnceLock<Box<dyn Fn() + Send + Sync>>>;

struct Flag {
    woken: AtomicBool,
    /// The thread that polls. It needs no telling about wakes it causes itself.
    owner: ThreadId,
    notify: Notify,
    /// Set while tasks are being polled, when whoever polls will pick the wake up itself.
    polling: Arc<AtomicBool>,
}

impl Wake for Flag {
    fn wake(self: Arc<Self>) {
        self.woken.store(true, Ordering::SeqCst);
        // In the browser there is one thread, and a reply arrives while nothing is polling: without being told, the
        // host would not look again until its next timer.
        let idle = cfg!(target_arch = "wasm32") && !self.polling.load(Ordering::SeqCst);
        if (idle || std::thread::current().id() != self.owner)
            && let Some(notify) = self.notify.get()
        {
            notify();
        }
    }
}

struct Task {
    /// `None` once it has finished (or while it is being polled).
    future: Option<Pin<Box<dyn Future<Output = ()>>>>,
    woken: Arc<Flag>,
    finished: bool,
}

#[derive(Default)]
pub struct LocalRuntime {
    tasks: RefCell<Vec<Task>>,
    timers: RefCell<Vec<(u64, Waker)>>,
    now_ms: Cell<u64>,
    notify: Notify,
    polling: Arc<AtomicBool>,
}

impl LocalRuntime {
    // `PlaylistPlayer` takes its runtime as an `Arc`, even though everything here stays on one thread.
    #[allow(clippy::arc_with_non_send_sync)]
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    /// Calls `notify` when a task is woken from another thread, so a host blocked waiting for input can poll it.
    /// Only the first call takes effect.
    pub fn set_wake_notifier(&self, notify: impl Fn() + Send + Sync + 'static) {
        let _ = self.notify.set(Box::new(notify));
    }

    /// Moves the clock to `now_ms` and wakes the timers that are due.
    pub fn set_now(&self, now_ms: u64) {
        self.now_ms.set(now_ms);
        let due: Vec<Waker> = {
            let mut timers = self.timers.borrow_mut();
            let (due, later): (Vec<_>, Vec<_>) =
                timers.drain(..).partition(|(at, _)| *at <= now_ms);
            *timers = later;
            due.into_iter().map(|(_, waker)| waker).collect()
        };
        for waker in due {
            waker.wake();
        }
    }

    /// Polls every woken task until none is runnable.
    pub fn run_until_stalled(&self) {
        for _ in 0..100_000 {
            if !self.run_pass() {
                return;
            }
        }
        panic!("a task is spinning");
    }

    /// Like [`run_until_stalled`](Self::run_until_stalled), but gives up once `budget` has passed, so a long
    /// background pass that yields between steps doesn't keep its host from handling input.
    /// [`has_ready_tasks`](Self::has_ready_tasks) says whether it left work behind.
    pub fn run_for(&self, budget: std::time::Duration) {
        let started = web_time::Instant::now();
        while self.run_pass() && started.elapsed() < budget {}
    }

    pub fn has_ready_tasks(&self) -> bool {
        self.tasks.borrow().iter().any(|t| t.woken.woken.load(Ordering::SeqCst))
    }

    /// Polls each woken task once. `false` when there was none.
    fn run_pass(&self) -> bool {
        {
            let mut polled = false;
            // Futures may spawn more tasks while polled, so each one is taken out of the list for its poll.
            let mut i = 0;
            loop {
                let task = {
                    let mut tasks = self.tasks.borrow_mut();
                    if i >= tasks.len() {
                        break;
                    }
                    if tasks[i].woken.woken.swap(false, Ordering::SeqCst) {
                        let flag = tasks[i].woken.clone();
                        tasks[i].future.take().map(|future| (future, flag))
                    } else {
                        None
                    }
                };
                if let Some((mut future, flag)) = task {
                    polled = true;
                    let waker = Waker::from(flag);
                    self.polling.store(true, Ordering::SeqCst);
                    let done =
                        future.as_mut().poll(&mut Context::from_waker(&waker)) == Poll::Ready(());
                    self.polling.store(false, Ordering::SeqCst);
                    let mut tasks = self.tasks.borrow_mut();
                    if done {
                        tasks[i].finished = true;
                    } else {
                        tasks[i].future = Some(future);
                    }
                }
                i += 1;
            }
            self.tasks.borrow_mut().retain(|t| !t.finished);
            polled
        }
    }

    /// When the earliest sleeping task is due, on the clock [`set_now`](Self::set_now) moves. `None` when nothing
    /// is waiting for time to pass, so a host thread can block until something else happens.
    pub fn next_deadline_ms(&self) -> Option<u64> {
        self.timers.borrow().iter().map(|(at, _)| *at).min()
    }
}

impl Runtime for LocalRuntime {
    fn spawn(&self, future: Pin<Box<dyn Future<Output = ()>>>) {
        self.tasks.borrow_mut().push(Task {
            future: Some(future),
            woken: Arc::new(Flag { woken: AtomicBool::new(true), owner: std::thread::current().id(), notify: self.notify.clone(), polling: self.polling.clone() }),
            finished: false,
        });
    }

    fn sleep(&self, millis: u64) -> Pin<Box<dyn Future<Output = ()>>> {
        let at = self.now_ms.get() + millis;
        // `Rc` to the runtime isn't available from `&self`; the timer list is reached through a pointer-free handle instead.
        Box::pin(Sleep {
            at,
            runtime: self as *const LocalRuntime,
            registered: false,
        })
    }

    fn now_ms(&self) -> u64 {
        self.now_ms.get()
    }
}

struct Sleep {
    at: u64,
    runtime: *const LocalRuntime,
    registered: bool,
}

impl Future for Sleep {
    type Output = ();

    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<()> {
        // SAFETY: the runtime is held in an `Arc` by the host for as long as any task it spawned can run (`main` drops tasks first).
        let runtime = unsafe { &*self.runtime };
        if runtime.now_ms.get() >= self.at {
            return Poll::Ready(());
        }
        if !self.registered {
            runtime
                .timers
                .borrow_mut()
                .push((self.at, cx.waker().clone()));
            self.registered = true;
        }
        Poll::Pending
    }
}

/// A shared handle to the runtime, for APIs that take their runtime by value (`ServerMode`) while the host keeps driving it.
#[derive(Clone)]
pub struct SharedRuntime(pub Arc<LocalRuntime>);

impl Runtime for SharedRuntime {
    fn spawn(&self, future: Pin<Box<dyn Future<Output = ()>>>) {
        self.0.spawn(future)
    }

    fn sleep(&self, millis: u64) -> Pin<Box<dyn Future<Output = ()>>> {
        self.0.sleep(millis)
    }

    fn now_ms(&self) -> u64 {
        self.0.now_ms()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_budgeted_run_returns_with_a_yielding_task_still_ready() {
        let runtime = LocalRuntime::new();
        runtime.spawn(Box::pin(async {
            loop {
                crate::tasks::yield_now().await;
            }
        }));
        runtime.run_for(std::time::Duration::from_millis(1));
        assert!(runtime.has_ready_tasks());
    }

    #[test]
    fn finished_tasks_are_dropped_and_the_next_timer_is_reported() {
        let runtime = LocalRuntime::new();
        assert_eq!(runtime.next_deadline_ms(), None);
        let slow = runtime.sleep(500);
        let quick = runtime.sleep(200);
        runtime.spawn(Box::pin(slow));
        runtime.spawn(Box::pin(quick));
        runtime.run_until_stalled();
        assert_eq!(runtime.next_deadline_ms(), Some(200));
        runtime.set_now(200);
        runtime.run_until_stalled();
        assert_eq!((runtime.next_deadline_ms(), runtime.tasks.borrow().len()), (Some(500), 1));
        runtime.set_now(500);
        runtime.run_until_stalled();
        assert_eq!((runtime.next_deadline_ms(), runtime.tasks.borrow().len()), (None, 0));
    }
}
