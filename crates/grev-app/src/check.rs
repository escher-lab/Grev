//! Checking a book beside the app, which stays in use meanwhile.
//!
//! The book is read as it stood at one moment, over a connection of its own. Its documents' files
//! are then read whole, one after the other, with the book let go of.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use grev_store::{Found, Originals, Problem};

use crate::api::{BookCheckView, ProblemExample, ProblemGroup, ProblemView, Progress};
use crate::app::App;
use crate::environment::Identity;
use crate::error::AppError;

/// How many of one kind of problem are told of by name. The rest are counted.
const MOST_EXAMPLES: usize = 20;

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

/// One checking of a book, which can be stopped from another thread.
#[derive(Default)]
pub struct BookCheck {
    stopped: AtomicBool,
    interrupt: Mutex<Option<Interrupt>>,
    /// Held while the check runs.
    running: Mutex<()>,
}

impl BookCheck {
    /// Ends the check soon, wherever it is. It then fails with `check.stopped`.
    pub fn stop(&self) {
        self.stopped.store(true, Ordering::Relaxed);
        if let Some(interrupt) = &*self.interrupt() {
            interrupt();
        }
    }

    /// Ends the check, and returns once it has let go of the book.
    pub fn stop_and_wait(&self) {
        self.stop();
        let _ended = held(&self.running);
    }

    fn interrupt(&self) -> MutexGuard<'_, Option<Interrupt>> {
        held(&self.interrupt)
    }

    fn go_on(&self) -> Result<(), AppError> {
        if self.stopped.load(Ordering::Relaxed) {
            Err(AppError::Stopped)
        } else {
            Ok(())
        }
    }

    /// Checks the book in `dir`, and every document's file. `went` hears how many of the files
    /// are done, and of how many.
    pub fn run(
        &self,
        dir: &Path,
        identity: &Identity,
        went: &mut dyn FnMut(u32, u32),
    ) -> Result<BookCheckView, AppError> {
        let _running = held(&self.running);
        let checked = self.run_through(dir, identity, went);
        *self.interrupt() = None;
        // A statement that was stopped fails with an error of its own.
        checked.map_err(|error| self.go_on().err().unwrap_or(error))
    }

    fn run_through(
        &self,
        dir: &Path,
        identity: &Identity,
        went: &mut dyn FnMut(u32, u32),
    ) -> Result<BookCheckView, AppError> {
        self.go_on()?;
        let app = App::beside(dir, identity.clone())?;
        *self.interrupt() = Some(Box::new(app.store.interrupter()));
        self.go_on()?;
        let mut problems = app.verify_view()?.problems;
        let transactions = app.store.read().transaction_count()?;
        let documents = app.store.read().documents()?;
        *self.interrupt() = None;
        // From here on only files are read. Holding on to the book would keep its log growing.
        drop(app);

        let originals = Originals::in_book(dir);
        let all = count(documents.len());
        for (done, row) in documents.iter().enumerate() {
            self.go_on()?;
            went(count(done), all);
            // Those that are not there, or are of another size, are known by now.
            let is_there = originals.check(&row.hash, &row.media_type, row.size)?;
            if is_there == Found::Present
                && originals.rehash(&row.hash, &row.media_type)? == Some(false)
            {
                let problem = Problem::OriginalAltered {
                    document: row.id.to_string(),
                };
                let details = [
                    ("title", row.title.clone()),
                    ("file_name", row.file_name.clone()),
                    ("at", row.added_at.to_string()),
                ];
                problems.push(ProblemView {
                    code: problem.code().to_owned(),
                    message: problem.to_string(),
                    details: details
                        .into_iter()
                        .filter(|(_, value)| !value.is_empty())
                        .map(|(name, value)| (name.to_owned(), value))
                        .collect(),
                });
            }
        }
        went(all, all);
        Ok(BookCheckView {
            healthy: problems.is_empty(),
            transactions: u32::try_from(transactions).unwrap_or(u32::MAX),
            documents: all,
            problems: by_kind(problems),
        })
    }
}

/// The problems of each kind together, in the order the kinds were first met.
fn by_kind(problems: Vec<ProblemView>) -> Vec<ProblemGroup> {
    let mut groups: Vec<ProblemGroup> = Vec::new();
    for problem in problems {
        let place = groups.iter().position(|group| group.code == problem.code);
        let group = match place {
            Some(place) => &mut groups[place],
            None => {
                groups.push(ProblemGroup {
                    code: problem.code,
                    count: 0,
                    examples: Vec::new(),
                });
                groups.last_mut().expect("pushed just now")
            }
        };
        group.count = group.count.saturating_add(1);
        if group.examples.len() < MOST_EXAMPLES {
            group.examples.push(ProblemExample {
                message: problem.message,
                details: problem.details,
            });
        }
    }
    groups
}

fn held<T>(lock: &Mutex<T>) -> MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(PoisonError::into_inner)
}

fn count(value: usize) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}
