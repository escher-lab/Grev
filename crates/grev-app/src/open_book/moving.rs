//! Moving the open book to another folder.
//!
//! The store copies the book and lets go of the old one: see [`Moving`]. What is here sees to the
//! rest of this program. Whatever reads the book, or its files, ends first; whoever asks for the
//! book while it is closed waits; and in the end the new one is open, or the old one as it was.
//! The new one is opened and checked before anything is done to the old one, and by then it is the
//! one that will be opened next time.

use std::collections::BTreeSet;
use std::io;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use grev_store::{Moving, OldFolder, StoreError, finish_move};

use super::{Known, OpenBook, Prepare, held};
use crate::api::{MovedBookView, OldFolderKind, OldFolderView, PlaceView, ProblemView, Session};
use crate::app::App;
use crate::backups::Backups;
use crate::error::AppError;
use crate::keeping::kilobytes;
use crate::place::{is_inside, refuse_unsafe};
use crate::settings::folder_names;

/// How long a document that is being read can hold up a move. After that, what was read so far is
/// left behind, and is read again in the new place.
const PATIENCE: Duration = Duration::from_secs(10);

/// What this program does as a book is moved.
pub struct MoveSteps<'a> {
    /// Hears how many kilobytes of what lies beside the book are done, and of how many. It hears
    /// that all of them are when it comes to the book itself: that takes a moment, and is seen
    /// through.
    pub went: &'a mut dyn FnMut(u32, u32),
    /// Has the book in this folder be the one that is opened next time. By then it was opened and
    /// checked there, and the old one is still in its place.
    pub switch: &'a dyn Fn(&Path) -> io::Result<()>,
    pub prepare: Prepare<'a>,
}

/// The new book, open and checked.
struct Arrived {
    app: App,
    known: Known,
    session: Session,
    /// How many of its documents came with it, how many had no file to come, and how many came
    /// damaged.
    documents: usize,
    missing: usize,
    damaged: usize,
}

impl OpenBook {
    /// Moves the open book to a folder of its own in `parent`, with its documents and its copies.
    /// None if [`OpenBook::stop_move`] ended it first. If it cannot be moved, it is open as it was.
    ///
    /// Nothing that waits for the book may be waited for by `steps`, nor by whoever calls this.
    pub fn move_book(
        &self,
        parent: &Path,
        mut steps: MoveSteps<'_>,
    ) -> Result<Option<MovedBookView>, AppError> {
        self.judge_move(parent)?;
        let backups = self.backups().ok_or(AppError::NoBookOpen)?;
        let stop = Arc::new(AtomicBool::new(false));
        *held(&self.moving) = Some(Arc::clone(&stop));
        let moved = self.move_to(parent, &backups, &stop, &mut steps);
        *held(&self.moving) = None;
        moved.map_err(|error| match error {
            AppError::NoBookOpen => error,
            error => failed(parent, error.hindrance()),
        })
    }

    /// What a folder is like as a place to move the open book to. Refused where it cannot go.
    pub(super) fn judge_move(&self, parent: &Path) -> Result<PlaceView, AppError> {
        let dir = self.dir().ok_or(AppError::NoBookOpen)?;
        let place = refuse_unsafe(parent)?;
        if is_inside(parent, &dir) {
            return Err(failed(parent, "inside"));
        }
        if dir
            .parent()
            .is_some_and(|around| is_inside(parent, around) && is_inside(around, parent))
        {
            return Err(failed(parent, "here"));
        }
        Ok(place)
    }

    /// Ends the move that is under way, if there is one and it has not come to the book itself.
    pub fn stop_move(&self) {
        if let Some(stop) = &*held(&self.moving) {
            stop.store(true, Ordering::Relaxed);
        }
    }

    fn move_to(
        &self,
        parent: &Path,
        backups: &Arc<Backups>,
        stop: &AtomicBool,
        steps: &mut MoveSteps<'_>,
    ) -> Result<Option<MovedBookView>, AppError> {
        let from = backups.dir();
        self.stop_reading_beside();
        let _quiet = backups.have_quiet()?;
        // Where it was before that. Word of it is in the folder that the book now leaves.
        let _ = finish_move(from);
        let (name, before) = {
            let book = App::beside(from, self.identity.clone())?;
            (book.book_name()?, book.verify_view()?.problems)
        };
        let to = folder_names(&name)
            .map(|name| parent.join(name))
            .find(|to| Moving::can_go_to(from, to))
            .expect("there is always another number");

        let is_still_open = || self.backups().is_some_and(|now| Arc::ptr_eq(&now, backups));
        // What was read of the documents can only come along if nothing goes on with it.
        let reading = self.app().as_mut().and_then(App::stop_reading);
        let read_again = || {
            if let Some(app) = &mut *self.app()
                && is_still_open()
            {
                (steps.prepare)(app);
            }
        };
        let mut moving = match Moving::begin(from, &to) {
            Ok(moving) => moving,
            Err(error) => {
                read_again();
                return Err(error.into());
            }
        };
        let mut all = 0;
        let brought = moving.bring_files(&mut |done, of| {
            all = kilobytes(of);
            // The last of them is not done until all of it is.
            (steps.went)(kilobytes(done).min(all.saturating_sub(1)), all);
            !stop.load(Ordering::Relaxed)
        });
        if !matches!(brought, Ok(true)) {
            moving.undo();
            read_again();
            return brought.map(|_| None).map_err(AppError::from);
        }
        (steps.went)(all, all);
        let with_cache = reading.is_none_or(|reading| reading.has_ended_in(PATIENCE));

        // From here on whoever asks for the book waits.
        self.stop_reading_beside();
        let mut place = self.app();
        if !is_still_open() {
            // It was closed, or another was opened.
            moving.undo();
            return Err(AppError::NoBookOpen);
        }
        *place = None;
        let arrived = moving
            .bring_book(with_cache)
            .map_err(AppError::from)
            .and_then(|_| self.arrive(&to, &before, moving.damaged()))
            .and_then(|arrived| match (steps.switch)(&to) {
                Ok(()) => Ok(arrived),
                Err(source) => {
                    let path = to.clone();
                    Err(StoreError::Io { path, source }.into())
                }
            });
        let mut arrived = match arrived {
            Ok(arrived) => arrived,
            Err(error) => {
                moving.undo();
                self.put_back(place, from, steps.prepare);
                return Err(error);
            }
        };

        // The new one is the book now, and nothing can fail any more.
        (steps.prepare)(&mut arrived.app);
        backups.leave();
        self.put_in(place, arrived.app, &arrived.known, &to, Some(from));
        Ok(Some(MovedBookView {
            session: arrived.session,
            folder: to.display().to_string(),
            documents: count(arrived.documents),
            missing: count(arrived.missing),
            damaged: count(arrived.damaged),
            old: old_folder_view(from, moving.end()),
        }))
    }

    /// Opens the book in its new place, and checks it. It may have the problems it had before, and
    /// no other. `damaged` are the hashes of what came damaged.
    fn arrive(
        &self,
        to: &Path,
        before: &[ProblemView],
        damaged: &BTreeSet<String>,
    ) -> Result<Arrived, AppError> {
        let app = App::open(to, self.identity.clone())?;
        let had: BTreeSet<&str> = before
            .iter()
            .map(|problem| problem.message.as_str())
            .collect();
        let problems = app.verify_view()?.problems;
        if let Some(new) = problems
            .iter()
            .find(|problem| !had.contains(problem.message.as_str()))
        {
            return Err(StoreError::Io {
                path: to.to_owned(),
                source: io::Error::other(new.message.clone()),
            }
            .into());
        }
        // Files that no document of the book has are not counted, though they came as well.
        let documents = app.store.read().documents()?;
        let missing = app.missing_documents()?.len();
        let is_damaged = |hash: &String| damaged.contains(hash);
        Ok(Arrived {
            known: Known::of(&app)?,
            session: Session::with(Some(app.book_view()?)),
            documents: documents.len() - missing,
            missing,
            damaged: documents.iter().filter(|row| is_damaged(&row.hash)).count(),
            app,
        })
    }
}

fn failed(parent: &Path, reason: &'static str) -> AppError {
    AppError::MoveFailed {
        folder: parent.display().to_string(),
        reason,
    }
}

fn old_folder_view(from: &Path, old: OldFolder) -> OldFolderView {
    let (kind, path) = match old {
        OldFolder::Renamed(folder) => (OldFolderKind::Renamed, folder),
        OldFolder::BookRenamed { file, shared: true } => (OldFolderKind::Shared, file),
        OldFolder::BookRenamed { file, .. } => (OldFolderKind::Held, file),
        OldFolder::AsItWas | OldFolder::LeftAlone => (OldFolderKind::AsItWas, from.to_owned()),
    };
    OldFolderView {
        kind,
        path: path.display().to_string(),
    }
}

fn count(value: usize) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}
