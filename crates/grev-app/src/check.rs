//! Checking a book beside the app, which stays in use meanwhile.
//!
//! The book is read as it stood at one moment, over a connection of its own. Its documents' files
//! are then read whole, one after the other, with the book let go of.

use std::path::Path;
use std::sync::Arc;

use grev_store::{Found, Originals, Problem};

use crate::api::{BookCheckView, ProblemExample, ProblemGroup, ProblemView};
use crate::app::App;
use crate::environment::Identity;
use crate::error::AppError;
use crate::work::Work;

/// How many of one kind of problem are told of by name. The rest are counted.
const MOST_EXAMPLES: usize = 20;

/// One checking of a book, which can be stopped from another thread.
#[derive(Default)]
pub struct BookCheck {
    pub(crate) work: Arc<Work>,
}

impl BookCheck {
    /// Ends the check soon, wherever it is. It then fails with `check.stopped`.
    pub fn stop(&self) {
        self.work.stop();
    }

    /// Ends the check, and returns once it has let go of the book.
    pub fn stop_and_wait(&self) {
        self.work.stop_and_wait();
    }

    /// Checks the book in `dir`, and every document's file. `went` hears how many of the files
    /// are done, and of how many.
    pub fn run(
        &self,
        dir: &Path,
        identity: &Identity,
        went: &mut dyn FnMut(u32, u32),
    ) -> Result<BookCheckView, AppError> {
        self.work.run(|| self.run_through(dir, identity, went))
    }

    fn run_through(
        &self,
        dir: &Path,
        identity: &Identity,
        went: &mut dyn FnMut(u32, u32),
    ) -> Result<BookCheckView, AppError> {
        let app = App::beside(dir, identity.clone())?;
        self.work.reads(&app)?;
        let mut problems = app.verify_view()?.problems;
        let transactions = app.store.read().transaction_count()?;
        let documents = app.store.read().documents()?;
        self.work.has_read();
        // From here on only files are read. Holding on to the book would keep its log growing.
        drop(app);

        let originals = Originals::in_book(dir);
        let all = count(documents.len());
        for (done, row) in documents.iter().enumerate() {
            self.work.go_on()?;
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

fn count(value: usize) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}
