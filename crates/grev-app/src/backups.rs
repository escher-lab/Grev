//! When a book is copied, which of its copies are kept, and the second place they go to.
//!
//! The store makes a copy and checks it. What is here decides: a copy is made once a day if the
//! book has changed, and whenever somebody asks; of those made, one is kept for each of the last
//! seven days, four weeks and twelve months. The second place is a folder the person chooses, on
//! another disk or one that is kept in the cloud. It gets the documents as well, and is laid out
//! as a book's own folder is, so that a book can be brought back from it alone.
//!
//! Nothing here needs the book to be closed or holds it up: everything reads it, or its copies,
//! beside whoever has it open.

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError, TryLockError};

use grev_store::{
    BookBefore, Copies, CopyFacts, CopyName, CopyReason, Found, KeptCopy, LastChange, Originals,
    SCHEMA_VERSION, Store, StoreError, book_facts, finish_move, go_back, make_copy,
};
use jiff::civil::{Date, Weekday};
use jiff::tz::TimeZone;
use jiff::{Timestamp, ToSpan};
use serde::{Deserialize, Serialize};

use crate::api::{
    BackupAttention, BackupAttentionKind, BackupReason, BackupView, BackupsView, BookTrouble,
    GoneBackView, MissingDocument, SecondPlaceView, Session,
};
use crate::app::App;
use crate::bring_back;
use crate::environment::Identity;
use crate::error::AppError;
use crate::keeping::kilobytes;
use crate::settings;

/// Where each book's copies go on this computer, by the book's key.
const BACKUPS_FILE: &str = "backups.json";

/// The note in a book's folder in a second place that says whose copies are there.
const PLACE_NOTE: &str = "grev-copies.json";

/// How many days, weeks and months back one copy of each is kept, besides today's.
const DAYS: i64 = 7;
const WEEKS: i64 = 4;
const MONTHS: i64 = 12;

/// How much room all of a book's copies may take, and how many are kept whatever they take.
const MOST_BYTES: u64 = 2 * 1024 * 1024 * 1024;
const FEWEST: usize = 3;

/// After how many days without one that something is said about it.
const OVERDUE: i64 = 7;

/// The time, and the time zone of whoever is at the computer, which says what day it is there.
#[derive(Clone, Debug)]
pub struct Moment {
    pub at: Timestamp,
    pub zone: TimeZone,
}

impl Moment {
    pub fn now() -> Self {
        Self {
            at: Timestamp::now(),
            zone: TimeZone::system(),
        }
    }

    /// The day that `at` is on, where the person is.
    pub(crate) fn day(&self, at: Timestamp) -> Date {
        self.zone.to_datetime(at).date()
    }

    pub(crate) fn today(&self) -> Date {
        self.day(self.at)
    }
}

// ---------------------------------------------------------------------------------------
// When a copy is made, and which are kept
// ---------------------------------------------------------------------------------------

/// Whether a book that ends with this change has one coming by itself: it has changed since the
/// latest copy, and there has been no daily one today.
fn is_due(copies: &[KeptCopy], last_change: Option<&LastChange>, now: &Moment) -> bool {
    let copied = copies.iter().any(|copy| {
        copy.facts
            .as_ref()
            .is_some_and(|facts| facts.last_change.as_ref() == last_change)
    });
    let today = now.today();
    let daily = copies
        .iter()
        .any(|copy| copy.name.reason == CopyReason::Daily && now.day(copy.name.at) == today);
    last_change.is_some() && !copied && !daily
}

/// The copies that are no longer needed, once the one called `made` is there.
///
/// Kept are today's; the last of each of the last seven days, of each of the last four weeks and
/// this one, and of each of the last twelve months and this one; and for a year, those from
/// before an upgrade or a going back. Should all that take more room than there is for it, the
/// oldest go too. At least three always stay, whatever room they take: of a book that is seldom
/// changed the last three, however old they are.
///
/// Only copies of this very book are ever counted or let go. A file that cannot be read may be
/// anything, and stays.
fn outlived(copies: &[KeptCopy], book: &str, made: CopyName, now: &Moment) -> Vec<CopyName> {
    let mut ours: Vec<(&KeptCopy, Date)> = copies
        .iter()
        .filter(|copy| facts_of(copy).is_some_and(|facts| facts.book == book))
        .map(|copy| (copy, now.day(copy.name.at)))
        .collect();
    ours.sort_by_key(|(copy, _)| copy.name);

    let today = now.today();
    let since = |span: jiff::Span| today.checked_sub(span).unwrap_or(Date::MIN);
    let a_year_ago = since(1.year());
    // A state of the book that something was about to replace. It is kept for what it is, and is
    // not the one that stands for its day unless there is no other.
    let replaced = |copy: &KeptCopy| {
        matches!(
            copy.name.reason,
            CopyReason::Upgrade | CopyReason::GoingBack
        )
    };

    let mut kept: HashSet<CopyName> = ours
        .iter()
        .filter(|(copy, day)| {
            *day >= today || copy.name == made || (replaced(copy) && *day >= a_year_ago)
        })
        .map(|(copy, _)| copy.name)
        .collect();
    let periods: [(&dyn Fn(Date) -> Date, Date); 3] = [
        (&|day| day, since(DAYS.days())),
        (&week_of, week_of(since(WEEKS.weeks()))),
        (&month_of, month_of(since(MONTHS.months()))),
    ];
    for (period_of, first) in periods {
        // The later of two stands for a period, and so the last one to be put in here.
        let mut stands: BTreeMap<Date, &KeptCopy> = BTreeMap::new();
        for (copy, day) in &ours {
            let period = period_of(*day);
            let held = stands.get(&period);
            if period >= first && (!replaced(copy) || held.is_none_or(|held| replaced(held))) {
                stands.insert(period, copy);
            }
        }
        kept.extend(stands.values().map(|copy| copy.name));
    }
    // A book that is seldom changed may have none from the last year but this one.
    for (copy, _) in ours.iter().rev() {
        if kept.len() < FEWEST {
            kept.insert(copy.name);
        }
    }

    // What takes too much room goes in this order: a copy that holds the same as a later one,
    // then all of today's but the last, then whatever is oldest.
    let staying: Vec<_> = ours
        .iter()
        .filter(|(copy, _)| kept.contains(&copy.name))
        .collect();
    let same_as_later = staying.iter().enumerate().filter(|(index, (copy, _))| {
        staying[index + 1..].iter().any(|(later, _)| {
            facts_of(later).map(|facts| &facts.last_change)
                == facts_of(copy).map(|facts| &facts.last_change)
        })
    });
    let earlier_today = staying
        .iter()
        .filter(|(copy, day)| *day == today && !replaced(copy));
    let in_order: Vec<&KeptCopy> = same_as_later
        .map(|(_, (copy, _))| *copy)
        .chain(earlier_today.map(|(copy, _)| *copy))
        .chain(staying.iter().map(|(copy, _)| *copy))
        .filter(|copy| copy.name != made)
        .collect();
    let mut room: u64 = staying.iter().map(|(copy, _)| copy.size).sum();
    for copy in in_order {
        if room <= MOST_BYTES || kept.len() <= FEWEST {
            break;
        }
        if kept.remove(&copy.name) {
            room -= copy.size;
        }
    }

    ours.iter()
        .map(|(copy, _)| copy.name)
        .filter(|name| !kept.contains(name))
        .collect()
}

fn facts_of(copy: &KeptCopy) -> Option<&CopyFacts> {
    copy.facts.as_ref()
}

/// The Monday a day's week began on.
fn week_of(day: Date) -> Date {
    let since_monday = i64::from(day.weekday().since(Weekday::Monday));
    day.checked_sub(since_monday.days()).unwrap_or(day)
}

fn month_of(day: Date) -> Date {
    day.first_of_month()
}

// ---------------------------------------------------------------------------------------
// The copies of one book
// ---------------------------------------------------------------------------------------

/// A book that was taken back to a copy, and is open again.
pub struct GoneBack {
    pub app: App,
    /// The copy that the book as it was has become.
    pub kept: Option<BackupView>,
    /// Where its files are, if it was damaged.
    pub aside: Option<PathBuf>,
    /// The documents it names again whose files were removed since.
    pub missing: Vec<MissingDocument>,
    /// How many documents it had and no longer knows. Their files are still in its folder.
    pub loose: usize,
}

impl GoneBack {
    /// What to tell of it, and the book itself.
    pub fn into_view(self) -> Result<(GoneBackView, App), AppError> {
        let view = GoneBackView {
            session: Session::with(Some(self.app.book_view()?)),
            kept: self.kept,
            aside: self.aside.map(|folder| folder.display().to_string()),
            missing: self.missing,
            loose: u32::try_from(self.loose).unwrap_or(u32::MAX),
        };
        Ok((view, self.app))
    }
}

/// What this computer keeps about a book's copies.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Kept {
    second_place: Option<Place>,
    /// Since when, and why, no copy could be made in the book's own folder.
    failing: Option<Failing>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Place {
    /// The folder the person chose.
    folder: PathBuf,
    /// The book's own folder in it.
    name: String,
    chosen_at: Timestamp,
    /// When everything there was to bring was last there.
    reached_at: Option<Timestamp>,
    /// Why the last try did not get so far.
    trouble: Option<String>,
}

impl Place {
    fn dir(&self) -> PathBuf {
        self.folder.join(&self.name)
    }
}

#[derive(Clone, Serialize, Deserialize)]
struct Failing {
    since: Timestamp,
    reason: String,
}

/// Whose copies a folder in a second place holds. The same book can be on two computers, or twice
/// on one, and each goes its own way: a folder is written in only by the book it was made for.
#[derive(PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PlaceNote {
    book: String,
    name: String,
    /// The installation of the app, and the book's key in its settings.
    device: String,
    key: String,
}

/// The copies of the book in one folder, as this computer keeps them.
pub struct Backups {
    dir: PathBuf,
    config_dir: PathBuf,
    /// What the book's settings are kept under. Empty for a book that does not say which it is,
    /// and was never open here: nothing is kept about that one.
    key: String,
    device_id: String,
    /// Held while a copy is made or let go, and while the book is taken back to one.
    copying: Mutex<()>,
    /// Held while the second place gets what it does not have yet.
    bringing: Mutex<()>,
    /// Set when the book is closed: what is under way for the second place then ends early.
    closing: AtomicBool,
    /// How often another second place was chosen, or none. What is being brought to the one
    /// before ends once this changes.
    changes_of_place: AtomicU32,
    /// Set once the book has moved to another folder, where these are no longer its copies.
    /// Whatever waited here for the move to end then does nothing.
    left: AtomicBool,
}

/// Held by whoever needs the book's folder to itself: no copy is made meanwhile, or brought to the
/// second place.
pub(crate) struct Quiet<'a> {
    _none_is_made: MutexGuard<'a, ()>,
    _none_is_brought: MutexGuard<'a, ()>,
}

impl Backups {
    /// `key` is the book's, from [`settings::book_key`].
    pub fn new(dir: &Path, config_dir: &Path, key: &str, identity: &Identity) -> Self {
        Self {
            dir: dir.to_owned(),
            config_dir: config_dir.to_owned(),
            key: key.to_owned(),
            device_id: identity.device_id.clone(),
            copying: Mutex::new(()),
            bringing: Mutex::new(()),
            closing: AtomicBool::new(false),
            changes_of_place: AtomicU32::new(0),
            left: AtomicBool::new(false),
        }
    }

    /// Waits for a copy that is being made, and ends what is under way for the second place after
    /// the file it is at. That is gone on with later. Refused once the book has moved away.
    pub(crate) fn have_quiet(&self) -> Result<Quiet<'_>, AppError> {
        let made = held(&self.copying);
        self.closing.store(true, Ordering::Relaxed);
        let brought = held(&self.bringing);
        self.closing.store(false, Ordering::Relaxed);
        if self.is_left() {
            return Err(AppError::NoBookOpen);
        }
        Ok(Quiet {
            _none_is_made: made,
            _none_is_brought: brought,
        })
    }

    /// The book has moved to another folder.
    pub(crate) fn leave(&self) {
        self.left.store(true, Ordering::Relaxed);
    }

    fn is_left(&self) -> bool {
        self.left.load(Ordering::Relaxed)
    }

    /// The copies of the book in `dir`, for whoever does not have it open. One that cannot be read
    /// is known by its place, if it was ever open here.
    pub fn of(dir: &Path, config_dir: &Path, identity: &Identity) -> Self {
        let key = match book_facts(dir) {
            Ok(facts) => settings::book_key(config_dir, &facts.book, dir),
            Err(_) => settings::key_of_place(config_dir, dir).unwrap_or_default(),
        };
        Self::new(dir, config_dir, &key, identity)
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// What this computer's settings for the book are kept under.
    pub fn key(&self) -> &str {
        &self.key
    }

    fn copies(&self) -> Copies {
        Copies::of_book(&self.dir)
    }

    fn kept(&self) -> Kept {
        let mut all: BTreeMap<String, Kept> = settings::read(&self.config_dir.join(BACKUPS_FILE));
        all.remove(&self.key).unwrap_or_default()
    }

    fn change(&self, with: impl FnOnce(&mut Kept)) -> Result<(), AppError> {
        if self.key.is_empty() {
            return Ok(());
        }
        settings::change(
            &self.config_dir.join(BACKUPS_FILE),
            |all: &mut BTreeMap<String, Kept>| with(all.entry(self.key.clone()).or_default()),
        )
        .map_err(|error| AppError::SettingsNotKept {
            why: error.to_string(),
        })
    }

    /// Makes a copy of the book as it is now, and lets go of those that are no longer needed.
    pub fn make(&self, reason: CopyReason, now: &Moment) -> Result<KeptCopy, AppError> {
        let _one_at_a_time = held(&self.copying);
        if self.is_left() {
            return Err(AppError::NoBookOpen);
        }
        self.make_held(reason, now)
    }

    fn make_held(&self, reason: CopyReason, now: &Moment) -> Result<KeptCopy, AppError> {
        match make_copy(&self.dir, now.at, reason) {
            Ok(copy) => {
                if self.kept().failing.is_some() {
                    // The copy is there, whether or not this can be noted.
                    let _ = self.change(|kept| kept.failing = None);
                }
                self.tidy(&self.copies(), &copy, now);
                Ok(copy)
            }
            Err(error) => {
                let reason = error.hindrance().to_owned();
                // What went wrong with the copy matters more than failing to note it.
                let _ = self.change(|kept| {
                    let since = kept.failing.take().map_or(now.at, |failing| failing.since);
                    kept.failing = Some(Failing { since, reason });
                });
                Err(error.into())
            }
        }
    }

    /// Makes the day's copy if one is due.
    pub fn make_if_due(&self, now: &Moment) -> Result<Option<KeptCopy>, AppError> {
        let _one_at_a_time = held(&self.copying);
        if self.is_left() {
            return Ok(None);
        }
        let facts = book_facts(&self.dir)?;
        if is_due(&self.copies().list()?, facts.last_change.as_ref(), now) {
            self.make_held(CopyReason::Daily, now).map(Some)
        } else {
            Ok(None)
        }
    }

    /// Lets go of the copies in a folder that are no longer needed now that `made` is there. One
    /// that will not go, as another program has it open, goes the next time.
    fn tidy(&self, copies: &Copies, made: &KeptCopy, now: &Moment) {
        let (Ok(all), Some(facts)) = (copies.list(), facts_of(made)) else {
            return;
        };
        for name in outlived(&all, &facts.book, made.name, now) {
            let _ = copies.remove(name);
        }
        copies.clear_unfinished(now.at);
        Originals::in_book(&self.dir).clear_unfinished(now.at);
    }

    /// Does what the app does by itself, as a book opens and every so often after that: makes the
    /// day's copy if one is due, and brings the second place what it does not have yet. True if
    /// there is anything new to show.
    ///
    /// If the book was moved here and something had the old folder open then, that one gets the
    /// name that says so now.
    pub fn tend(&self, now: &Moment) -> bool {
        let _ = finish_move(&self.dir);
        let before = self.kept();
        let copied = !matches!(self.make_if_due(now), Ok(None));
        let place = before.second_place.is_some();
        if place {
            // What stood in the way is noted, and said where the second place is shown.
            let _ = self.bring_to_second_place(now);
        }
        copied || place
    }

    /// Takes the book back to the copy called `name`, and opens it again. The book as it is now
    /// becomes a copy first.
    ///
    /// `close` is to let go of every connection to the book that this program has. It is called
    /// once a copy being made is done and the one asked for is found. Should going back fail
    /// after that, the book is as it was, and closed.
    pub fn go_back(
        &self,
        name: &str,
        identity: Identity,
        now: &Moment,
        close: impl FnOnce(),
    ) -> Result<GoneBack, AppError> {
        // What is under way for the second place reads the book now and then.
        let _quiet = self.have_quiet()?;
        let copy = bring_back::find(&self.copies(), name)?;
        // A book that is damaged may not say what documents it had.
        let had = Store::open_to_read(&self.dir)
            .and_then(|store| store.read().documents())
            .unwrap_or_default();
        close();
        let before = go_back(&self.dir, copy, now.at)?;
        let app = App::open(&self.dir, identity)?;
        let has: HashSet<String> = app
            .store
            .read()
            .documents()?
            .into_iter()
            .map(|row| row.hash)
            .collect();
        let missing = app.missing_documents()?;
        let mut loose = 0;
        for row in had.iter().filter(|row| !has.contains(&row.hash)) {
            let file = app
                .store
                .originals()
                .check(&row.hash, &row.media_type, row.size)?;
            loose += usize::from(file == Found::Present);
        }
        let (kept, aside) = match before {
            BookBefore::Copy(copy) => (Some(copy_view(&copy, None)), None),
            BookBefore::Aside(folder) => (None, Some(folder)),
            BookBefore::Nothing => (None, None),
        };
        Ok(GoneBack {
            app,
            kept,
            aside,
            missing,
            loose,
        })
    }

    /// The book is being closed. What is under way for the second place ends after the file it is
    /// at; the rest is brought the next time.
    pub fn close(&self) {
        self.closing.store(true, Ordering::Relaxed);
    }

    // -----------------------------------------------------------------------------------
    // The second place
    // -----------------------------------------------------------------------------------

    /// Has the copies, and the documents, go to `folder` too from now on. What an earlier second
    /// place holds stays there.
    pub fn choose_second_place(&self, folder: &Path, now: &Moment) -> Result<(), AppError> {
        let refused = |reason| AppError::BackupPlace {
            folder: folder.display().to_string(),
            reason,
        };
        if !folder.is_dir() {
            return Err(refused("missing"));
        }
        // It is found again by this path from wherever the program is started next.
        let whole_path = std::path::absolute(folder).unwrap_or_else(|_| folder.to_owned());
        // One that a second place has for a book stands for the place around it.
        let folder = match whole_path.parent() {
            Some(around) if is_second_place(&whole_path) => around,
            _ => &whole_path,
        };
        // Inside the book's own folder, it would be no other place, and copy its own copies.
        let whole = |path: &Path| fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
        if whole(folder).starts_with(whole(&self.dir)) {
            return Err(refused("inside"));
        }
        let facts = book_facts(&self.dir)?;
        let name = self
            .folder_in(folder, &facts)
            .map_err(|error| refused(error.hindrance()))?;
        self.change(|kept| {
            kept.second_place = Some(Place {
                folder: folder.to_owned(),
                name,
                chosen_at: now.at,
                reached_at: None,
                trouble: None,
            });
        })?;
        self.changes_of_place.fetch_add(1, Ordering::Relaxed);
        Ok(())
    }

    /// Has the copies stay in the book's own folder from now on. Those in the second place are
    /// left there.
    pub fn leave_second_place(&self) -> Result<(), AppError> {
        self.change(|kept| kept.second_place = None)?;
        self.changes_of_place.fetch_add(1, Ordering::Relaxed);
        Ok(())
    }

    /// The book's own folder in a second place: the one made for it before, or a new one.
    fn folder_in(&self, place: &Path, facts: &CopyFacts) -> Result<String, StoreError> {
        let ours = PlaceNote {
            book: facts.book.clone(),
            name: facts.name.clone(),
            device: self.device_id.clone(),
            key: self.key.clone(),
        };
        let (name, dir) = settings::folder_names(&facts.name)
            .map(|name| (name.clone(), place.join(name)))
            .find(|(_, dir)| {
                !dir.exists()
                    || settings::is_empty(dir)
                    || read_note(dir).is_some_and(|note| {
                        (note.book, note.device, note.key)
                            == (ours.book.clone(), ours.device.clone(), ours.key.clone())
                    })
            })
            .expect("there is always another number");
        let failed = |source| StoreError::Io {
            path: dir.clone(),
            source,
        };
        fs::create_dir_all(&dir).map_err(failed)?;
        if read_note(&dir).as_ref() != Some(&ours) {
            let note = serde_json::to_string_pretty(&ours).map_err(|error| failed(error.into()))?;
            settings::write_whole(&dir.join(PLACE_NOTE), &note).map_err(failed)?;
        }
        Ok(name)
    }

    /// Brings the second place every copy and document it does not have yet, and lets go there of
    /// copies no longer needed. True if it got to the end; false if there is no second place, or
    /// the book was closed first, or another place was chosen, or none.
    pub fn bring_to_second_place(&self, now: &Moment) -> Result<bool, AppError> {
        let _one_at_a_time = held(&self.bringing);
        if self.is_left() {
            return Ok(false);
        }
        let changes = self.changes_of_place.load(Ordering::Relaxed);
        let Some(mut place) = self.kept().second_place else {
            return Ok(false);
        };
        let is_over = || {
            self.closing.load(Ordering::Relaxed)
                || self.changes_of_place.load(Ordering::Relaxed) != changes
        };
        let brought = self.bring_all(&mut place, now, &is_over);
        let outcome = match &brought {
            Ok(false) => return Ok(false),
            Ok(true) => None,
            Err(error) => Some(error.hindrance().to_owned()),
        };
        self.change(|kept| {
            // Unless another was chosen meanwhile.
            if let Some(current) = &mut kept.second_place
                && current.folder == place.folder
            {
                current.name.clone_from(&place.name);
                if outcome.is_none() {
                    current.reached_at = Some(now.at);
                }
                current.trouble = outcome;
            }
        })?;
        brought.map_err(|error| AppError::BackupPlace {
            folder: place.folder.display().to_string(),
            reason: error.hindrance(),
        })
    }

    /// Ends early, with false, once `is_over` says so.
    fn bring_all(
        &self,
        place: &mut Place,
        now: &Moment,
        is_over: &dyn Fn() -> bool,
    ) -> Result<bool, StoreError> {
        // The folder that was chosen is never made anew: where it is not there, what is in its
        // place may be another disk with the same letter.
        if !place.folder.is_dir() {
            return Err(StoreError::Io {
                path: place.folder.clone(),
                source: std::io::ErrorKind::NotFound.into(),
            });
        }
        let facts = book_facts(&self.dir)?;
        place.name = self.folder_in(&place.folder, &facts)?;
        let (ours, theirs) = (self.copies(), Copies::of_book(&place.dir()));

        // A name stands for one copy. Where both have it, one that can be read is as good as the
        // other, and a file there that cannot be read is brought again.
        let here = ours.list()?;
        let there = theirs.list()?;
        let all: Vec<KeptCopy> = here
            .iter()
            .chain(there.iter().filter(|copy| !is_among(copy, &here)))
            .cloned()
            .collect();
        // As in the book's own folder, a copy goes when a later one is made, and never because days
        // go by: a book that nobody changes any more would lose them all but the last.
        let latest = all
            .iter()
            .filter(|copy| facts_of(copy).is_some_and(|held| held.book == facts.book))
            .map(|copy| copy.name)
            .max();
        let unneeded = match latest {
            Some(latest) => {
                let then = Moment {
                    at: latest.at.min(now.at),
                    zone: now.zone.clone(),
                };
                outlived(&all, &facts.book, latest, &then)
            }
            None => Vec::new(),
        };
        let wanted = here
            .iter()
            .filter(|copy| facts_of(copy).is_some_and(|held| held.book == facts.book))
            .filter(|copy| !unneeded.contains(&copy.name) && !is_among(copy, &there));
        let let_go = || {
            for copy in &there {
                if unneeded.contains(&copy.name) {
                    let _ = theirs.remove(copy.name);
                }
            }
        };
        // The latest first, as it is the one that matters most.
        for copy in wanted {
            if is_over() {
                return Ok(false);
            }
            match theirs.bring(&ours, copy) {
                Ok(()) => {}
                // It was let go here in the meantime.
                Err(_) if !ours.path(copy.name).exists() => {}
                // Damaged since it was made. It stays here, and does not keep back the others.
                Err(StoreError::CopyUnreadable { .. }) => {}
                // Room can be made by what is no longer needed there.
                Err(error) if error.hindrance() == "full" => {
                    let_go();
                    theirs.bring(&ours, copy)?;
                }
                Err(error) => return Err(error),
            }
        }
        let_go();
        theirs.clear_unfinished(now.at);
        Originals::in_book(&place.dir()).clear_unfinished(now.at);

        self.bring_documents(place, is_over)
    }

    /// Brings the second place the documents' files it does not have, and takes away there those
    /// that were removed from the book for good.
    fn bring_documents(
        &self,
        place: &Place,
        is_over: &dyn Fn() -> bool,
    ) -> Result<bool, StoreError> {
        let (ours, theirs) = (
            Originals::in_book(&self.dir),
            Originals::in_book(&place.dir()),
        );
        let here = ours.list()?;
        let there: BTreeMap<String, u64> = theirs
            .list()?
            .into_iter()
            .map(|file| (file.hash, file.size))
            .collect();
        let mut held_back = None;
        for file in &here {
            if is_over() {
                return Ok(false);
            }
            if there.get(&file.hash) != Some(&file.size) {
                // One that is no longer what its hash says stays here: damage does not travel.
                match theirs.bring(&ours, &file.hash) {
                    Ok(_) => {}
                    // Nothing more fits there, or the place has gone.
                    Err(error) if error.hindrance() == "full" || !place.folder.is_dir() => {
                        return Err(error);
                    }
                    // Another program may have this one open. The others need not wait for it.
                    Err(error) => {
                        held_back.get_or_insert(error);
                    }
                }
            }
        }
        if let Some(error) = held_back {
            return Err(error);
        }
        let here: HashSet<&String> = here.iter().map(|file| &file.hash).collect();
        let mut gone: Vec<&String> = there.keys().filter(|hash| !here.contains(hash)).collect();
        if !gone.is_empty() {
            // Gone from here is not enough: a file may be missing by accident, and then the one
            // in the second place is the only one left.
            let removed: HashSet<String> = Store::open_to_read(&self.dir)?
                .read()
                .removed_originals()?
                .into_iter()
                .map(|original| original.hash)
                .collect();
            gone.retain(|hash| removed.contains(*hash));
            for hash in gone {
                theirs.remove(hash)?;
            }
        }
        Ok(true)
    }

    // -----------------------------------------------------------------------------------
    // What there is to see
    // -----------------------------------------------------------------------------------

    /// The book's copies, latest first, its second place, and what is wrong with either.
    pub fn view(&self, now: &Moment) -> Result<BackupsView, AppError> {
        let copies = self.copies();
        let listed = copies.list()?;
        // A book that cannot be read now still has its copies.
        let facts = book_facts(&self.dir).ok();
        let kept = self.kept();
        Ok(BackupsView {
            folder: copies.folder().display().to_string(),
            kilobytes: kilobytes(listed.iter().map(|copy| copy.size).sum()),
            attention: self.attention(&kept, &listed, now),
            copies: listed
                .iter()
                .map(|copy| copy_view(copy, facts.as_ref()))
                .collect(),
            failing: kept.failing.map(|failing| failing.reason),
            second_place: kept.second_place.map(|place| SecondPlaceView {
                folder: place.folder.display().to_string(),
                book_folder: place.dir().display().to_string(),
                reached_at: place.reached_at.map(|at| at.to_string()),
                trouble: place.trouble,
                busy: matches!(self.bringing.try_lock(), Err(TryLockError::WouldBlock)),
            }),
        })
    }

    /// What the Overview says about the copies: nothing, unless there has been trouble for a week.
    fn attention(&self, kept: &Kept, copies: &[KeptCopy], now: &Moment) -> Option<BackupAttention> {
        let long_ago = |at: Timestamp| {
            now.day(at) <= now.today().checked_sub(OVERDUE.days()).unwrap_or(Date::MIN)
        };
        if let Some(failing) = &kept.failing {
            let latest = copies.iter().map(|copy| copy.name.at).max();
            if long_ago(latest.unwrap_or(failing.since)) {
                return Some(BackupAttention {
                    kind: BackupAttentionKind::NotCopied,
                    folder: self.copies().folder().display().to_string(),
                    since: latest.map(|at| at.to_string()),
                    reason: failing.reason.clone(),
                });
            }
        }
        let place = kept.second_place.as_ref()?;
        let reason = place.trouble.clone()?;
        long_ago(place.reached_at.unwrap_or(place.chosen_at)).then(|| BackupAttention {
            kind: BackupAttentionKind::PlaceNotReached,
            folder: place.folder.display().to_string(),
            since: place.reached_at.map(|at| at.to_string()),
            reason,
        })
    }
}

/// What to say of the book in `dir`, which `error` kept from being opened: its name, as well as it
/// can be told, and the copies that it can be taken back to.
pub fn book_trouble(dir: &Path, config_dir: &Path, error: &AppError) -> BookTrouble {
    let copies = Copies::of_book(dir).look().unwrap_or_default();
    let named = copies
        .iter()
        .find_map(facts_of)
        .map(|facts| facts.name.clone());
    let second_place = settings::key_of_place(config_dir, dir)
        .and_then(|key| {
            let mut all: BTreeMap<String, Kept> = settings::read(&config_dir.join(BACKUPS_FILE));
            all.remove(&key)?.second_place
        })
        .map(|place| place.dir())
        .filter(|there| {
            Copies::of_book(there)
                .look()
                .is_ok_and(|copies| copies.iter().any(|copy| copy.facts.is_some()))
        });
    BookTrouble {
        folder: dir.display().to_string(),
        name: named.unwrap_or_else(|| {
            dir.file_name()
                .unwrap_or(dir.as_os_str())
                .to_string_lossy()
                .into_owned()
        }),
        gone: !dir.join(Store::DATABASE_FILE).exists(),
        error: error.report(),
        copies: copies.iter().map(|copy| copy_view(copy, None)).collect(),
        second_place: second_place.map(|there| there.display().to_string()),
    }
}

/// Whether there is a book in `dir`, or at least a copy of one.
pub fn has_book_or_copies(dir: &Path) -> bool {
    dir.join(Store::DATABASE_FILE).exists()
        || Copies::of_book(dir)
            .look()
            .is_ok_and(|copies| !copies.is_empty())
}

/// Whether a list has a copy of this name that can be read.
fn is_among(copy: &KeptCopy, copies: &[KeptCopy]) -> bool {
    copies
        .iter()
        .any(|other| other.name == copy.name && other.facts.is_some())
}

/// Whether a folder is one that a second place holds a book's copies in.
pub fn is_second_place(dir: &Path) -> bool {
    dir.join(PLACE_NOTE).is_file()
}

fn read_note(dir: &Path) -> Option<PlaceNote> {
    serde_json::from_str(&fs::read_to_string(dir.join(PLACE_NOTE)).ok()?).ok()
}

fn held(lock: &Mutex<()>) -> MutexGuard<'_, ()> {
    lock.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A copy as the interface shows it, beside what its book holds now.
pub(crate) fn copy_view(copy: &KeptCopy, book: Option<&CopyFacts>) -> BackupView {
    let facts = facts_of(copy);
    let unchanged = facts
        .zip(book)
        .filter(|(copy, book)| copy.last_change == book.last_change);
    BackupView {
        name: copy.name.to_string(),
        made_at: copy.name.at.to_string(),
        reason: copy.name.reason.into(),
        kilobytes: kilobytes(copy.size),
        readable: facts.is_some(),
        transactions: facts.map(|facts| u32::try_from(facts.transactions).unwrap_or(u32::MAX)),
        last_change_at: facts
            .and_then(|facts| facts.last_change.as_ref())
            .map(|last| last.at.to_string()),
        unchanged_since: unchanged.is_some(),
        as_now: unchanged.is_some_and(|(copy, book)| copy.schema == book.schema),
        older_version: facts.is_some_and(|facts| facts.schema < SCHEMA_VERSION),
    }
}

impl From<CopyReason> for BackupReason {
    fn from(reason: CopyReason) -> Self {
        match reason {
            CopyReason::Daily => BackupReason::Daily,
            CopyReason::Upgrade => BackupReason::Upgrade,
            CopyReason::Asked => BackupReason::Asked,
            CopyReason::GoingBack => BackupReason::GoingBack,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BOOK: &str = "book-a";

    /// A moment by the clock on the wall, in a time zone where days end five hours after UTC's.
    fn moment(text: &str) -> Moment {
        let zone = TimeZone::get("America/Toronto").unwrap();
        let at = text
            .parse::<jiff::civil::DateTime>()
            .unwrap()
            .to_zoned_datetime(zone.clone())
            .unwrap()
            .timestamp();
        Moment { at, zone }
    }

    fn copy(now: &Moment, reason: CopyReason, change: i64, size: u64) -> KeptCopy {
        KeptCopy {
            name: CopyName::new(now.at, reason),
            size,
            facts: Some(CopyFacts {
                book: BOOK.into(),
                name: "Household".into(),
                schema: SCHEMA_VERSION,
                transactions: 1,
                last_change: Some(LastChange {
                    seq: change,
                    id: format!("change-{change}"),
                    at: now.at,
                }),
            }),
        }
    }

    /// The copies left once those outlived by the latest of them have gone.
    fn left(copies: &[KeptCopy], now: &Moment) -> Vec<KeptCopy> {
        let made = copies.iter().map(|copy| copy.name).max().unwrap();
        let gone = outlived(copies, BOOK, made, now);
        copies
            .iter()
            .filter(|copy| !gone.contains(&copy.name))
            .cloned()
            .collect()
    }

    fn days(copies: &[KeptCopy], now: &Moment) -> Vec<String> {
        copies
            .iter()
            .map(|copy| now.day(copy.name.at).to_string())
            .collect()
    }

    #[test]
    fn a_copy_from_before_an_update_holds_all_there_is_but_not_as_the_book_does_now() {
        let now = moment("2026-12-25T12:00");
        let mut before = copy(&now, CopyReason::Upgrade, 7, 1);
        let book = before.facts.clone().unwrap();
        before.facts.as_mut().unwrap().schema = SCHEMA_VERSION - 1;
        let view = copy_view(&before, Some(&book));
        assert!(view.unchanged_since && view.older_version && !view.as_now);

        let same = copy_view(&copy(&now, CopyReason::Daily, 7, 1), Some(&book));
        assert!(same.unchanged_since && same.as_now);
        let earlier = copy_view(&copy(&now, CopyReason::Daily, 6, 1), Some(&book));
        assert!(!earlier.unchanged_since && !earlier.as_now);
        // Beside a book that does not open, nothing can be said of either.
        let alone = copy_view(&before, None);
        assert!(!alone.unchanged_since && !alone.as_now);
    }

    #[test]
    fn a_copy_is_due_once_a_day_and_only_if_the_book_has_changed() {
        let noon = moment("2026-12-25T12:00");
        let change = |seq| {
            copy(&noon, CopyReason::Daily, seq, 1)
                .facts
                .unwrap()
                .last_change
        };
        assert!(!is_due(&[], None, &noon), "there is nothing in the book");
        assert!(is_due(&[], change(1).as_ref(), &noon));

        // The change the latest copy ends with is asked, and no file's time.
        let yesterday = copy(&moment("2026-12-24T09:00"), CopyReason::Daily, 1, 1);
        let ends_with = |seq| {
            let mut change = yesterday.facts.clone().unwrap().last_change.unwrap();
            change.seq = seq;
            Some(change)
        };
        let copies = [yesterday.clone()];
        assert!(!is_due(&copies, ends_with(1).as_ref(), &noon));
        assert!(is_due(&copies, ends_with(2).as_ref(), &noon));

        // Late in the evening it is tomorrow in London, but not here.
        let today = copy(&moment("2026-12-25T08:00"), CopyReason::Daily, 2, 1);
        let evening = moment("2026-12-25T23:30");
        let copies = [today, yesterday.clone()];
        assert!(!is_due(&copies, ends_with(3).as_ref(), &evening));
        assert!(is_due(
            &copies,
            ends_with(3).as_ref(),
            &moment("2026-12-26T00:10")
        ));

        // One that somebody asked for is no daily copy, but holds what it holds.
        let asked = [copy(&moment("2026-12-25T08:00"), CopyReason::Asked, 5, 1)];
        let held = asked[0].facts.clone().unwrap().last_change;
        assert!(!is_due(&asked, held.as_ref(), &noon));
        assert!(is_due(&asked, ends_with(6).as_ref(), &noon));
    }

    #[test]
    fn one_copy_is_kept_for_each_of_the_last_days_weeks_and_months() {
        // One each morning for two years, let go of day by day as the app does.
        let mut copies = Vec::new();
        let first = Date::constant(2024, 12, 26);
        let mut now = moment("2024-12-26T09:00");
        for index in 0..730 {
            let day = first.checked_add(index.days()).unwrap();
            now = moment(&format!("{day}T09:00"));
            copies.push(copy(&now, CopyReason::Daily, index, 1_000_000));
            copies = left(&copies, &now);
        }
        assert_eq!(now.today().to_string(), "2026-12-25");
        assert_eq!(
            days(&copies, &now),
            [
                // The last of each month, from the same one a year ago.
                "2025-12-31",
                "2026-01-31",
                "2026-02-28",
                "2026-03-31",
                "2026-04-30",
                "2026-05-31",
                "2026-06-30",
                "2026-07-31",
                "2026-08-31",
                "2026-09-30",
                "2026-10-31",
                // The Sundays that ended the last four weeks; the last of them is a day as well.
                "2026-11-29",
                "2026-11-30",
                "2026-12-06",
                "2026-12-13",
                // Seven days, and today.
                "2026-12-18",
                "2026-12-19",
                "2026-12-20",
                "2026-12-21",
                "2026-12-22",
                "2026-12-23",
                "2026-12-24",
                "2026-12-25",
            ]
        );
    }

    #[test]
    fn whatever_happens_each_period_keeps_one_and_a_state_that_was_replaced_stays_a_year() {
        // Four years of somebody who is not there every day, makes copies by hand on some days,
        // and now and then upgrades or goes back. The numbers are made up, the same each time.
        let mut seed: u32 = 20_261_225;
        let mut roll = |sides: u32| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 16) % sides
        };
        let (mut copies, mut made): (Vec<KeptCopy>, Vec<KeptCopy>) = (Vec::new(), Vec::new());
        let first = Date::constant(2022, 12, 30);
        for index in 0..1_460_i64 {
            if roll(3) == 0 {
                continue;
            }
            let day = first.checked_add(index.days()).unwrap();
            let mut now = moment(&format!("{day}T00:05"));
            for hour in 0..=roll(3) {
                now = moment(&format!("{day}T{:02}:05", hour * 11));
                let reason = match roll(40) {
                    0 => CopyReason::GoingBack,
                    1 => CopyReason::Upgrade,
                    2..12 => CopyReason::Asked,
                    _ => CopyReason::Daily,
                };
                let next = copy(&now, reason, index * 3 + i64::from(hour), 1_000_000);
                copies.push(next.clone());
                made.push(next);
                copies = left(&copies, &now);
            }

            let today = now.today();
            for (period_of, length) in [
                ((&|day| day) as &dyn Fn(Date) -> Date, 7.days()),
                (&week_of, 4.weeks()),
                (&month_of, 12.months()),
            ] {
                let from = period_of(today.checked_sub(length).unwrap());
                let periods = |copies: &[KeptCopy]| -> HashSet<Date> {
                    copies
                        .iter()
                        .map(|copy| period_of(now.day(copy.name.at)))
                        .filter(|period| *period >= from)
                        .collect()
                };
                assert_eq!(periods(&copies), periods(&made), "on {today}");
            }
            let a_year_ago = today.checked_sub(1.year()).unwrap();
            for copy in &made {
                let replaced = matches!(
                    copy.name.reason,
                    CopyReason::GoingBack | CopyReason::Upgrade
                );
                if replaced && now.day(copy.name.at) >= a_year_ago {
                    assert!(copies.contains(copy), "on {today}: {}", copy.name);
                }
            }
            // It never grows beyond what those rules ask for.
            let ordinary = copies
                .iter()
                .filter(|copy| now.day(copy.name.at) < today)
                .filter(|copy| matches!(copy.name.reason, CopyReason::Daily | CopyReason::Asked))
                .count();
            assert!(ordinary <= 7 + 5 + 13, "on {today}: {ordinary}");
        }
        assert!(made.len() > 1_500);
    }

    #[test]
    fn copies_of_a_large_book_stay_within_their_room_but_three_always_stay() {
        const MB: u64 = 1024 * 1024;
        let every_morning = |days: i64, size: u64| {
            let mut copies = Vec::new();
            let mut now = moment("2026-01-01T09:00");
            for index in 0..days {
                let day = Date::constant(2026, 1, 1)
                    .checked_add(index.days())
                    .unwrap();
                now = moment(&format!("{day}T09:00"));
                copies.push(copy(&now, CopyReason::Daily, index, size));
                copies = left(&copies, &now);
                let room: u64 = copies.iter().map(|copy| copy.size).sum();
                assert!(room <= MOST_BYTES || copies.len() == FEWEST);
            }
            (copies, now)
        };
        // Nine of 220 MB go into 2 GB: the oldest have gone.
        let (copies, now) = every_morning(90, 220 * MB);
        assert_eq!(copies.len(), 9);
        assert_eq!(days(&copies, &now)[8], "2026-03-31");
        assert_eq!(days(&copies, &now)[2], "2026-03-25");
        // Of 1 GB each, three stay.
        let (copies, now) = every_morning(30, 1024 * MB);
        assert_eq!(
            days(&copies, &now),
            ["2026-01-28", "2026-01-29", "2026-01-30"]
        );
    }

    #[test]
    fn copies_made_over_and_over_today_do_not_push_out_the_older_ones() {
        const MB: u64 = 1024 * 1024;
        let mut copies: Vec<KeptCopy> = (18..25)
            .map(|day| {
                let now = moment(&format!("2026-12-{day}T09:00"));
                copy(&now, CopyReason::Daily, day, 220 * MB)
            })
            .collect();
        let older = copies.clone();
        // The same book ten times, and then one with a change between each.
        for index in 0..20_i64 {
            let now = moment(&format!(
                "2026-12-25T{:02}:{:02}",
                10 + index / 10,
                index % 10
            ));
            let change = if index < 10 { 100 } else { 100 + index };
            copies.push(copy(&now, CopyReason::Asked, change, 220 * MB));
            copies = left(&copies, &now);
            assert!(older.iter().all(|copy| copies.contains(copy)), "{index}");
            assert_eq!(copies.last().unwrap().name.at, now.at);
        }
        assert_eq!(copies.len(), 9);
    }

    #[test]
    fn a_book_that_is_seldom_changed_keeps_the_last_three() {
        let mut copies = Vec::new();
        for (index, day) in ["2017-03-01", "2019-05-07", "2022-08-30", "2024-02-11"]
            .iter()
            .enumerate()
        {
            let now = moment(&format!("{day}T09:00"));
            let change = i64::try_from(index).unwrap();
            copies.push(copy(&now, CopyReason::Daily, change, 1));
            copies = left(&copies, &now);
        }
        let now = moment("2026-12-25T09:00");
        assert_eq!(
            days(&copies, &now),
            ["2019-05-07", "2022-08-30", "2024-02-11"]
        );
    }

    #[test]
    fn what_is_not_this_book_s_or_cannot_be_read_is_never_let_go() {
        let now = moment("2026-12-25T09:00");
        let long_ago = moment("2019-05-05T09:00");
        let mut theirs = copy(&long_ago, CopyReason::Daily, 1, 1);
        theirs.facts.as_mut().unwrap().book = "book-b".into();
        let unreadable = KeptCopy {
            facts: None,
            ..copy(&moment("2019-05-06T09:00"), CopyReason::Daily, 1, 1)
        };
        // Of its own, the first is one too many.
        let ours = [7, 8, 9].map(|day| {
            copy(
                &moment(&format!("2019-05-0{day}T09:00")),
                CopyReason::Daily,
                day,
                1,
            )
        });
        let made = copy(&now, CopyReason::Daily, 10, 1);
        let [first, second, third] = ours;
        let copies = [
            theirs.clone(),
            unreadable.clone(),
            first,
            second.clone(),
            third.clone(),
            made.clone(),
        ];
        assert_eq!(
            left(&copies, &now),
            [theirs, unreadable, second, third, made]
        );

        // A clock that was a year ahead made one that is not from today. It waits for its day.
        let ahead = copy(&moment("2027-12-25T09:00"), CopyReason::Daily, 1, 1);
        let made = copy(&now, CopyReason::Daily, 2, 1);
        let gone = outlived(&[ahead, made.clone()], BOOK, made.name, &now);
        assert_eq!(gone, []);
    }
}
