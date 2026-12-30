//! Long work beside the app, such as checking a book or taking everything out of it. It can be ended
//! from another thread, and whoever ends it can wait until it has let go of the book.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use crate::api::Progress;
use crate::app::App;
use crate::error::AppError;

/// How often something long says how far it has got.
const PACE: Duration = Duration::from_millis(100);

/// Passes on how far something long has got, but no more often than anybody can read it. Its end
/// is always told.
pub fn paced(mut tell: impl FnMut(Progress)) -> impl FnMut(u32, u32) {
    let mut told: Option<Instant> = None;
    move |done, all| {
        if done == all || told.is_none_or(|at| at.elapsed() >= PACE) {
            told = Some(Instant::now());
            tell(Progress { done, all });
        }
    }
}

/// What stops a statement that is under way.
type Interrupt = Box<dyn Fn() + Send + Sync>;

/// One piece of long work.
#[derive(Default)]
pub(crate) struct Work {
    stopped: AtomicBool,
    interrupt: Mutex<Option<Interrupt>>,
    /// Held while the work goes on.
    running: Mutex<()>,
}

impl Work {
    /// Ends the work soon, wherever it is. It then fails with [`AppError::Stopped`].
    pub(crate) fn stop(&self) {
        self.stopped.store(true, Ordering::Relaxed);
        if let Some(interrupt) = &*held(&self.interrupt) {
            interrupt();
        }
    }

    /// Ends the work, and returns once it has let go of the book.
    pub(crate) fn stop_and_wait(&self) {
        self.stop();
        let _ended = held(&self.running);
    }

    /// Fails once the work is to end.
    pub(crate) fn go_on(&self) -> Result<(), AppError> {
        if self.stopped.load(Ordering::Relaxed) {
            Err(AppError::Stopped)
        } else {
            Ok(())
        }
    }

    /// From now on `app` is read, and what it is reading ends with the work.
    pub(crate) fn reads(&self, app: &App) -> Result<(), AppError> {
        *held(&self.interrupt) = Some(Box::new(app.store.interrupter()));
        self.go_on()
    }

    /// The book is not read any more.
    pub(crate) fn has_read(&self) {
        *held(&self.interrupt) = None;
    }

    /// Does the work, unless it is to end already.
    pub(crate) fn run<T>(&self, work: impl FnOnce() -> Result<T, AppError>) -> Result<T, AppError> {
        let _running = held(&self.running);
        let done = self.go_on().and_then(|()| work());
        self.has_read();
        // A statement that was stopped fails with an error of its own.
        done.map_err(|error| self.go_on().err().unwrap_or(error))
    }
}

/// The work of one kind that is under way, if there is any.
#[derive(Default)]
pub(crate) struct UnderWay(Mutex<Option<Arc<Work>>>);

impl UnderWay {
    /// Has `run` do `work`. What was under way before is ended.
    pub(crate) fn take_up<T>(&self, work: &Arc<Work>, run: impl FnOnce() -> T) -> T {
        let before = held(&self.0).replace(Arc::clone(work));
        if let Some(before) = before {
            before.stop();
        }
        let done = run();
        let mut now = held(&self.0);
        if now.as_ref().is_some_and(|now| Arc::ptr_eq(now, work)) {
            *now = None;
        }
        done
    }

    /// Whether there is any.
    pub(crate) fn is_there(&self) -> bool {
        held(&self.0).is_some()
    }

    /// Ends the work, and waits until it has let go of the book. False if there is none.
    pub(crate) fn stop(&self) -> bool {
        let work = held(&self.0).take();
        if let Some(work) = &work {
            work.stop_and_wait();
        }
        work.is_some()
    }
}

fn held<T>(lock: &Mutex<T>) -> MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(PoisonError::into_inner)
}
