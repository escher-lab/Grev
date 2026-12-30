//! The book that a program has open, for everything in it that uses the book at once: its window,
//! the watch on a folder, a check, and the copies made in the background.
//!
//! The desktop app has one of these, and so has `grev serve`. What must be right is here, once:
//! that everything lets go of a book before an earlier copy takes its place or it goes to another
//! folder, that nobody finds the book gone meanwhile, and that it is open again afterwards, however
//! that went.
//!
//! A thread that needs more than one of the locks here takes the book's first.

mod moving;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use jiff::Timestamp;

use crate::api::{
    BookCheckView, BookTrouble, BookWhereaboutsView, BringBackRequest, BroughtBackView,
    ExportedView, GoneBackView, ImportOutcome, NewBookRequest, PlaceView, RecentBookView, Session,
};
use crate::app::{App, NewBook};
use crate::backups::{
    Backups, GoneBack, Moment, book_trouble, has_book_or_copies, is_second_place,
};
use crate::bring_back::{bring_back, place_to_bring_back_to};
use crate::check::BookCheck;
use crate::environment::Identity;
use crate::error::AppError;
use crate::export::{Export, TakeOut};
use crate::log::Word;
use crate::place::{new_folder, place_of, refuse_unsafe};
use crate::settings::{self, Opening};
use crate::work::UnderWay;

pub use moving::MoveSteps;

/// What a program does with a book it has opened before anything else gets to use it, such as
/// starting to read its documents.
pub type Prepare<'a> = &'a dyn Fn(&mut App);

/// The book a program has open, if any, with its copies and what is under way beside it.
pub struct OpenBook {
    config_dir: PathBuf,
    identity: Identity,
    app: Mutex<Option<App>>,
    backups: Mutex<Option<Arc<Backups>>>,
    checking: UnderWay,
    exporting: UnderWay,
    /// Set to end the move that is under way.
    moving: Mutex<Option<Arc<AtomicBool>>>,
    /// How many books are being made just now, brought back, or taken back to a copy.
    making: AtomicU32,
    /// The book that should have opened and did not.
    trouble: Mutex<Option<Trouble>>,
}

/// A book that did not open.
struct Trouble {
    dir: PathBuf,
    view: BookTrouble,
    /// Why, as the log has it.
    why: Vec<Word>,
}

/// Held while a book is made, which nobody can stop.
struct Making<'a>(&'a AtomicU32);

impl<'a> Making<'a> {
    fn one(count: &'a AtomicU32) -> Self {
        count.fetch_add(1, Ordering::Relaxed);
        Self(count)
    }
}

impl Drop for Making<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::Relaxed);
    }
}

impl OpenBook {
    pub fn new(config_dir: PathBuf, identity: Identity) -> Self {
        Self {
            config_dir,
            identity,
            app: Mutex::new(None),
            backups: Mutex::new(None),
            checking: UnderWay::default(),
            exporting: UnderWay::default(),
            moving: Mutex::new(None),
            making: AtomicU32::new(0),
            trouble: Mutex::new(None),
        }
    }

    /// The open book. A panic elsewhere must not lock the book away for good, so a poisoned lock
    /// is taken as it is.
    pub fn app(&self) -> MutexGuard<'_, Option<App>> {
        held(&self.app)
    }

    /// The open book's copies.
    pub fn backups(&self) -> Option<Arc<Backups>> {
        held(&self.backups).clone()
    }

    /// What this computer's settings for the open book are kept under.
    pub fn key(&self) -> Option<String> {
        self.backups().map(|backups| backups.key().to_owned())
    }

    /// The folder the open book is in.
    pub fn dir(&self) -> Option<PathBuf> {
        self.backups().map(|backups| backups.dir().to_owned())
    }

    /// Which book is open, or which one should be and why it is not.
    pub fn session(&self) -> Result<Session, AppError> {
        let app = self.app();
        let book = app.as_ref().map(App::book_view).transpose()?;
        let trouble = match book {
            Some(_) => None,
            None => held(&self.trouble)
                .as_ref()
                .map(|trouble| trouble.view.clone()),
        };
        Ok(Session { book, trouble })
    }

    /// Why the book that should be open is not, as the log has it. None if there is no such book.
    pub fn why_not_open(&self) -> Option<Vec<Word>> {
        held(&self.trouble)
            .as_ref()
            .map(|trouble| trouble.why.clone())
    }

    /// Makes `app`, the book in `dir`, the one that is open, in place of any other.
    fn put(&self, app: App, dir: &Path) -> Result<(), AppError> {
        let known = Known::of(&app)?;
        self.let_go();
        self.put_in(self.app(), app, &known, dir, None);
        Ok(())
    }

    /// `from` is the folder that the book was moved from just now, if it was.
    fn put_in(
        &self,
        mut place: MutexGuard<'_, Option<App>>,
        app: App,
        known: &Known,
        dir: &Path,
        from: Option<&Path>,
    ) {
        let opening = Opening {
            name: &known.name,
            at: Timestamp::now(),
            from,
        };
        let key = settings::note_opening(&self.config_dir, &known.id, dir, &opening);
        let backups = Backups::new(dir, &self.config_dir, &key, &self.identity);
        *place = Some(app);
        *held(&self.backups) = Some(Arc::new(backups));
        *held(&self.trouble) = None;
    }

    /// Opens the book again that was closed for something that then failed.
    fn put_back(&self, place: MutexGuard<'_, Option<App>>, dir: &Path, prepare: Prepare<'_>) {
        let opened =
            App::open(dir, self.identity.clone()).and_then(|app| Ok((Known::of(&app)?, app)));
        match opened {
            Ok((known, mut app)) => {
                prepare(&mut app);
                self.put_in(place, app, &known, dir, None);
            }
            Err(closed) => {
                *held(&self.backups) = None;
                self.say_trouble(dir, &closed);
            }
        }
    }

    /// Ends what is under way with the open book, which is about to go.
    fn let_go(&self) {
        self.stop_move();
        self.stop_reading_beside();
        if let Some(backups) = self.backups() {
            backups.close();
        }
    }

    /// Closes the book, and puts away what was said of one that did not open.
    pub fn close(&self) {
        self.let_go();
        let mut app = self.app();
        *app = None;
        *held(&self.backups) = None;
        *held(&self.trouble) = None;
    }

    /// Closes the book for a program that ends at once. When this returns, nothing is left half
    /// done: a copy that is being made is waited for, and none is begun any more.
    pub fn close_to_end(&self) {
        if let Some(backups) = self.backups()
            && let Ok(_quiet) = backups.have_quiet()
        {
            backups.leave();
        }
        self.close();
    }

    /// Refuses if something goes on that would be left half done, or have been for nothing, if this
    /// program ended now.
    pub fn nothing_goes_on(&self) -> Result<(), AppError> {
        let with = if self.making.load(Ordering::Relaxed) > 0 {
            "making"
        } else if held(&self.moving).is_some() {
            "moving"
        } else if self.exporting.is_there() {
            "taking_out"
        } else if self.checking.is_there() {
            "checking"
        } else {
            return Ok(());
        };
        Err(AppError::UpdateBusy { with })
    }

    /// Opens the book in `dir`, which somebody chose. If there is one and it does not open, the
    /// session says which book it is, why, and what copies of it there are. While another book is
    /// open, that one stays open and the failure is returned.
    pub fn open(&self, dir: &Path, prepare: Prepare<'_>) -> Result<Session, AppError> {
        match App::open(dir, self.identity.clone()) {
            Ok(app) => self.put_prepared(app, dir, prepare),
            Err(error) => {
                let is_a_book = has_book_or_copies(dir) && !is_second_place(dir);
                if !is_a_book || self.app().is_some() {
                    return Err(error);
                }
                self.say_trouble(dir, &error);
                self.session()
            }
        }
    }

    /// Opens the book that was open last, in `dir`. If it does not open, the session says so, also
    /// where nothing is left of it.
    pub fn open_again(&self, dir: &Path, prepare: Prepare<'_>) -> Result<Session, AppError> {
        match App::open(dir, self.identity.clone()) {
            Ok(app) => self.put_prepared(app, dir, prepare),
            Err(error) => {
                self.say_trouble(dir, &error);
                self.session()
            }
        }
    }

    /// Opens the book that is known by `key`, one of those opened lately. If it does not open, the
    /// session says so.
    pub fn open_recent(&self, key: &str, prepare: Prepare<'_>) -> Result<Session, AppError> {
        match settings::place_of_key(&self.config_dir, key) {
            Some(dir) => self.open_again(&dir, prepare),
            None => Err(AppError::NoBookOpen),
        }
    }

    /// The books that somebody opened on this computer last, the latest first. This looks for them
    /// on their disks, which may be slow: it is nothing for a window's own thread.
    pub fn recent(&self) -> Vec<RecentBookView> {
        settings::recent_books(&self.config_dir)
    }

    /// Makes a new book in a folder of its own in `parent`, and opens it.
    pub fn create(
        &self,
        wanted: &NewBookRequest,
        parent: &Path,
        prepare: Prepare<'_>,
    ) -> Result<Session, AppError> {
        let _making = Making::one(&self.making);
        let dir = new_folder(parent, &wanted.name)?;
        let app = App::create(&dir, &NewBook::from(wanted), self.identity.clone())?;
        self.put_prepared(app, &dir, prepare)
    }

    /// Makes a new book from a GnuCash file, in a folder in `parent` that is named after the file,
    /// and opens it.
    pub fn import(
        &self,
        file: &Path,
        parent: &Path,
        prepare: Prepare<'_>,
    ) -> Result<ImportOutcome, AppError> {
        let _making = Making::one(&self.making);
        let name = file.file_stem().unwrap_or_default().to_string_lossy();
        let dir = new_folder(parent, &name)?;
        let (app, report) = App::import_gnucash(&dir, file, self.identity.clone())?;
        Ok(ImportOutcome {
            session: self.put_prepared(app, &dir, prepare)?,
            report,
        })
    }

    /// Tries once more to open the book that did not.
    pub fn retry(&self, prepare: Prepare<'_>) -> Result<Session, AppError> {
        let dir = held(&self.trouble)
            .as_ref()
            .map(|trouble| trouble.dir.clone());
        match dir {
            Some(dir) => self.open_again(&dir, prepare),
            None => self.session(),
        }
    }

    fn put_prepared(
        &self,
        mut app: App,
        dir: &Path,
        prepare: Prepare<'_>,
    ) -> Result<Session, AppError> {
        prepare(&mut app);
        self.put(app, dir)?;
        self.session()
    }

    fn say_trouble(&self, dir: &Path, error: &AppError) {
        let trouble = Trouble {
            dir: dir.to_owned(),
            view: book_trouble(dir, &self.config_dir, error),
            why: error.words(),
        };
        *held(&self.trouble) = Some(trouble);
    }

    /// Takes the open book back to the copy called `name`, or the one that did not open. Whoever
    /// asks for the book meanwhile waits until it is open again. If it cannot be taken back, it is
    /// opened as it was.
    ///
    /// Nothing that waits for the book may be waited for by `prepare`, nor by whoever calls this.
    pub fn go_back(
        &self,
        name: &str,
        now: &Moment,
        prepare: Prepare<'_>,
    ) -> Result<GoneBackView, AppError> {
        let _making = Making::one(&self.making);
        let in_trouble = || {
            let trouble = held(&self.trouble);
            let dir = &trouble.as_ref()?.dir;
            Some(Arc::new(Backups::of(dir, &self.config_dir, &self.identity)))
        };
        let backups = self
            .backups()
            .or_else(in_trouble)
            .ok_or(AppError::NoBookOpen)?;
        self.stop_reading_beside();

        // Held from when the book is closed until it is open again.
        let mut place = None;
        let gone = backups
            .go_back(name, self.identity.clone(), now, || {
                let mut app = self.app();
                *app = None;
                place = Some(app);
            })
            .and_then(GoneBack::into_view);
        match (gone, place) {
            (Ok((view, mut app)), place) => {
                let known = Known::of(&app)?;
                prepare(&mut app);
                let place = place.unwrap_or_else(|| self.app());
                self.put_in(place, app, &known, backups.dir(), None);
                Ok(view)
            }
            // It never came to closing the book.
            (Err(error), None) => Err(error),
            (Err(error), Some(place)) => {
                self.put_back(place, backups.dir(), prepare);
                Err(error)
            }
        }
    }

    /// Makes a book from a copy, in a new folder in `parent`, and opens it. `went` hears how many
    /// documents are done, and of how many.
    pub fn bring_back(
        &self,
        wanted: &BringBackRequest,
        parent: &Path,
        went: &mut dyn FnMut(u32, u32),
        prepare: Prepare<'_>,
    ) -> Result<BroughtBackView, AppError> {
        let _making = Making::one(&self.making);
        let folder = Path::new(&wanted.folder);
        let dir = place_to_bring_back_to(folder, &wanted.name, parent)?;
        let brought = bring_back(folder, &wanted.name, &dir, went)?;
        Ok(BroughtBackView {
            session: self.open(&dir, prepare)?,
            folder: dir.display().to_string(),
            documents: brought.documents,
            missing: brought.missing,
        })
    }

    /// What a folder is like as a place for a book: for the open one, if that is to be `moving`, or
    /// for a new one. Refused where it cannot go there. This is as slow as
    /// [`OpenBook::whereabouts`].
    pub fn judge_place(&self, moving: bool, folder: &Path) -> Result<PlaceView, AppError> {
        if moving {
            self.judge_move(folder)
        } else {
            refuse_unsafe(folder)
        }
    }

    /// Whether the open book is in a good place. This asks other programs, and a disk that may be
    /// slow: it is nothing for a window's own thread.
    pub fn whereabouts(&self) -> Result<BookWhereaboutsView, AppError> {
        let backups = self.backups().ok_or(AppError::NoBookOpen)?;
        Ok(BookWhereaboutsView {
            place: place_of(backups.dir()),
            stays: settings::stays(&self.config_dir, backups.key()),
        })
    }

    /// Has the open book stay where it is, although that is no good place for it. Nothing more is
    /// said of it then, until it is moved.
    pub fn have_stay(&self) -> Result<(), AppError> {
        let key = self.key().ok_or(AppError::NoBookOpen)?;
        settings::have_stay(&self.config_dir, &key).map_err(|error| AppError::SettingsNotKept {
            why: error.to_string(),
        })
    }

    /// Checks the open book, beside whatever else is done with it. `went` hears how many of its
    /// documents' files are done, and of how many. A check that is under way already is stopped.
    pub fn check(&self, went: &mut dyn FnMut(u32, u32)) -> Result<BookCheckView, AppError> {
        let dir = self.dir().ok_or(AppError::NoBookOpen)?;
        let check = BookCheck::default();
        self.checking
            .take_up(&check.work, || check.run(&dir, &self.identity, went))
    }

    /// Stops the check that is under way, if there is one, and waits until it has let go of the
    /// book.
    pub fn stop_check(&self) {
        self.checking.stop();
    }

    /// Takes everything out of the open book, into a new folder in `into`, beside whatever else is
    /// done with the book. `went` hears how much of the work is done, and of how much. None if
    /// [`OpenBook::stop_export`] ended it. What was being taken out already is stopped.
    pub fn take_out(
        &self,
        into: &Path,
        went: &mut (dyn FnMut(u32, u32) + Send),
    ) -> Result<Option<ExportedView>, AppError> {
        let export = Export::default();
        // It is under way from here on, so that it can be stopped while it still waits for whoever
        // is using the book.
        self.exporting.take_up(&export.work, || {
            let printer = match &*self.app() {
                Some(app) => app.printer.clone().ok_or(AppError::PrinterMissing)?,
                None => return Err(AppError::NoBookOpen),
            };
            let dir = self.dir().ok_or(AppError::NoBookOpen)?;
            let wanted = TakeOut {
                book: &dir,
                identity: &self.identity,
                printer: &*printer,
                into,
                now: &Moment::now(),
            };
            export.run(&wanted, went)
        })
    }

    /// Stops the taking out that is under way, and waits until nothing is left of it. False if there
    /// is none.
    pub fn stop_export(&self) -> bool {
        self.exporting.stop()
    }

    /// Ends what reads the book beside the app. It must before the book's files are moved, or
    /// others take their place.
    fn stop_reading_beside(&self) {
        self.stop_check();
        self.stop_export();
    }
}

/// What the settings know a book by.
struct Known {
    id: String,
    name: String,
}

impl Known {
    fn of(app: &App) -> Result<Self, AppError> {
        Ok(Self {
            id: app.book_id()?,
            name: app.book_name()?,
        })
    }
}

fn held<T>(lock: &Mutex<T>) -> MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(PoisonError::into_inner)
}
