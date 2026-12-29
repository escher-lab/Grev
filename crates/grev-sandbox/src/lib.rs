//! Starts a program locked in, so that a file it reads can do no harm through it.
//!
//! On Windows the lock is an AppContainer that has been granted nothing. From before its first
//! instruction, what runs in it can open none of the person's files, reach no network, start no
//! other program, and use neither the windows of other programs nor the clipboard. It can see
//! the screen, and read what Windows lets every such program read, which is Windows' own files
//! and those of programs installed for everyone, and the few files it is let read here. It holds
//! two pipes to the program that started it, can hold so much memory and no more, and ends when
//! that program does.
//!
//! There is no lock for any other system yet, and none is claimed: nothing is started there.
//!
//! This is the one crate that may use `unsafe` code, as Windows can be asked for all this in no
//! other way. It is kept to a single module, and each block says why it holds.

use std::ffi::OsString;
use std::io::{self, PipeReader, PipeWriter};
use std::path::{Path, PathBuf};
use std::process::ExitStatus;
use std::time::Duration;

#[cfg_attr(windows, path = "windows.rs")]
#[cfg_attr(windows, allow(unsafe_code))]
#[cfg_attr(not(windows), path = "elsewhere.rs")]
mod system;

/// What to start, and the little it may have.
#[derive(Clone, Copy, Debug)]
pub struct Start<'a> {
    /// The name Windows knows the container by: up to 64 letters, digits, dots and dashes. What
    /// is let be read under a name can be read by everything started under it.
    pub container: &'a str,
    pub program: &'a Path,
    pub arguments: &'a [String],
    /// Variables to give it, besides the few that Windows needs. It is given no others, since
    /// those of the program that starts it can hold names, folders and keys.
    pub variables: &'a [(&'a str, OsString)],
    /// The files it may read. The right is added to the files themselves, for this container
    /// alone, and stays with them.
    pub may_read: &'a [PathBuf],
    /// The most memory it can hold, in bytes. When it asks for more it is refused, as it would
    /// be on a computer that had no more.
    pub most_memory: u64,
}

/// Why nothing was started.
#[derive(Debug, thiserror::Error)]
pub enum NotLocked {
    #[error("there is no lock for this system yet")]
    NoLock,
    #[error("Windows would not make the lock: {0}")]
    Making(#[source] io::Error),
    #[error("Windows would not let {file} be read inside the lock: {error}")]
    Reading {
        /// Its name without its folder, as a folder can say whose it is.
        file: String,
        #[source]
        error: io::Error,
    },
    #[error("Windows would not start a program inside the lock: {0}")]
    Starting(#[source] io::Error),
}

/// A program inside the lock. It ends when this is dropped, and when the program that holds
/// this ends, however that comes about.
pub struct Locked(system::Process);

impl Locked {
    /// How it ended, if it does so within `limit`.
    pub fn ended_within(&self, limit: Duration) -> Option<ExitStatus> {
        self.0.ended_within(limit)
    }

    /// The most memory it has held at any moment so far, in bytes.
    pub fn most_held(&self) -> u64 {
        self.0.most_held()
    }
}

/// Starts a program inside the lock, with a pipe to its input and one from its output. If the
/// lock cannot be made whole, nothing is started.
pub fn start(what: &Start<'_>) -> Result<(Locked, PipeWriter, PipeReader), NotLocked> {
    let (process, input, output) = system::start(what)?;
    Ok((Locked(process), input, output))
}

/// Whether this program is itself running inside such a lock.
pub fn locked_in() -> bool {
    system::locked_in()
}

/// Takes a container out of Windows' own list, along with the folder Windows made for it. It is
/// entered again whenever something is started in it.
pub fn forget(container: &str) -> io::Result<()> {
    system::forget(container)
}

/// What other systems get. It is built and tried here too, so that it cannot break unseen.
#[cfg(all(test, windows))]
#[path = "elsewhere.rs"]
#[allow(dead_code)]
mod elsewhere;

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(not(windows))]
    use super::system as elsewhere;

    #[test]
    fn where_there_is_no_lock_nothing_starts_and_none_is_claimed() {
        let program = std::env::current_exe().unwrap();
        let refused = elsewhere::start(&Start {
            container: "grev-test",
            program: &program,
            arguments: &[],
            variables: &[],
            may_read: &[],
            most_memory: 1 << 30,
        });
        assert!(matches!(refused, Err(NotLocked::NoLock)));
        assert!(!elsewhere::locked_in());
        assert!(elsewhere::forget("grev-test").is_ok());
    }

    #[test]
    fn a_program_started_like_any_other_is_not_locked_in() {
        assert!(!locked_in());
    }
}
