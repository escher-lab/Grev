//! What the program prints.
//!
//! A reader may stop reading before the end, as `books --json register ... | head` does. What
//! is left is then dropped: the command still finishes its work, and ends as it would have,
//! without a word about the output.

use std::io::{self, Write};
use std::sync::{Mutex, MutexGuard, PoisonError};

/// Why writing stopped, once it has.
enum Stopped {
    /// The reader closed the output: nothing more is wanted.
    Closed,
    /// The output could not be written, as when a disk is full.
    Failed(io::Error),
}

static STOPPED: Mutex<Option<Stopped>> = Mutex::new(None);

fn stopped() -> MutexGuard<'static, Option<Stopped>> {
    STOPPED.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Writes text to standard output, unless writing has stopped.
pub(crate) fn say(text: &str) {
    let mut stopped = stopped();
    if stopped.is_some() {
        return;
    }
    let mut out = io::stdout().lock();
    if let Err(error) = out.write_all(text.as_bytes()).and_then(|()| out.flush()) {
        *stopped = Some(if error.kind() == io::ErrorKind::BrokenPipe {
            Stopped::Closed
        } else {
            Stopped::Failed(error)
        });
    }
}

/// Writes what went wrong to standard error. If no one is reading that either, it is dropped.
pub(crate) fn complain(text: &str) {
    let mut out = io::stderr().lock();
    let _ = out.write_all(text.as_bytes()).and_then(|()| out.flush());
}

/// Whether the output was all written, or wanted no more. Output that could not be written
/// is the command's failure.
pub(crate) fn finished() -> io::Result<()> {
    match stopped().take() {
        Some(Stopped::Failed(error)) => Err(error),
        Some(Stopped::Closed) | None => Ok(()),
    }
}
