//! Systems that have no lock yet. Nothing is started there, so there is never a program to ask
//! about either.

use std::convert::Infallible;
use std::io::{self, PipeReader, PipeWriter};
use std::process::ExitStatus;
use std::time::Duration;

use crate::{NotLocked, Start};

pub struct Process(Infallible);

impl Process {
    pub fn ended_within(&self, _limit: Duration) -> Option<ExitStatus> {
        match self.0 {}
    }

    pub fn most_held(&self) -> u64 {
        match self.0 {}
    }
}

pub fn start(_what: &Start<'_>) -> Result<(Process, PipeWriter, PipeReader), NotLocked> {
    Err(NotLocked::NoLock)
}

pub fn locked_in() -> bool {
    false
}

pub fn forget(_container: &str) -> io::Result<()> {
    Ok(())
}
