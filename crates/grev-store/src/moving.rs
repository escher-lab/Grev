//! Moving a book to another folder.
//!
//! A book is moved by copying it, and the old one is never deleted. What lies beside it comes
//! first, while it is still in use: its documents, each checked against its hash, and its copies.
//! Then, once nothing has it open, the book itself follows, and is checked as a copy that is gone
//! back to is. It takes its place last, so until then the new folder holds no book. Whoever asked
//! for the move opens the new book and checks it. Only after that is the old folder given another
//! name, which says where the book went.
//!
//! The new folder holds a note meanwhile, of where its content comes from. By it, a move that was
//! stopped part way is gone on with, a book that was moved is known for the one it was, and an old
//! folder that still has its name gets the new one later. Stopped at any point, the old book is
//! whole in its place, or the new one is, or both are and are the same.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsStr;
use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::{self, Read, Seek, Write};
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use crate::copies::{
    ASIDE, BESIDE, COPIES_DIR, CopyFacts, INCOMING_FILE, LIST_FILE, NOTE_FILE, Note, Present, Told,
    book_facts, bring_in, copy_file, fold_in, io_error, move_file, open_copy, remove_if_there,
    settle,
};
use crate::error::StoreError;
use crate::originals::{DOCUMENTS_DIR, is_original, sync_folder};
use crate::store::Store;
use crate::unfinished::{is_unfinished, unfinished};

/// The note in the new folder.
const MARK_FILE: &str = "moving.json";

/// What is left in the old folder, for whoever looks there for the book.
const WHERE_FILE: &str = "moved-to.txt";

/// What reading the documents found, which can always be found again.
const CACHE_DIR: &str = "cache";

/// What Windows and other systems put into folders by themselves.
const DROPPINGS: [&str; 3] = ["desktop.ini", "thumbs.db", ".ds_store"];

/// How many folders deep a book's own folders go, with one to spare.
const DEEPEST: usize = 4;

/// Told how many bytes are done, and of how many. False ends the move.
type Went<'a> = &'a mut dyn FnMut(u64, u64) -> bool;

/// What became of the folder that a book was moved from. The book in it is whole, whichever it is.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum OldFolder {
    /// It is this one now. Its name says where the book went.
    Renamed(PathBuf),
    /// It has kept its name, as there is more in it than the book, or something has it open. The
    /// book's own file in it is this one now, so that it is no longer taken for the book.
    BookRenamed {
        file: PathBuf,
        /// Whether there is more in the folder.
        shared: bool,
    },
    /// Nothing in it could be renamed, as something has it open.
    AsItWas,
    /// The book is no longer there, or somebody has gone on with it there.
    LeftAlone,
}

/// A book on its way to another folder.
///
/// First [`Moving::begin`], then [`Moving::bring_files`], both with the book in use, and then
/// [`Moving::bring_book`] once this program has closed it. When the new book has been opened and
/// checked, [`Moving::end`] lets go of the old one. Should anything go wrong before that,
/// [`Moving::undo`] leaves the book where it was.
pub struct Moving {
    from: PathBuf,
    to: PathBuf,
    /// The folders that were made for it, the innermost first.
    made: Vec<PathBuf>,
    mark: Mark,
    /// Keeps other programs from the old book, from when this one has closed it.
    note: Option<Note>,
    /// Set once a file of the cache would not come: then none does.
    without_cache: bool,
    /// The hashes of the documents that came and were no longer what theirs says.
    damaged: BTreeSet<String>,
}

impl Moving {
    /// Whether the book in `from` can go to `to`: a folder that is not there yet or is empty, or
    /// one that an earlier try at this very move has left. None inside the book's own folder can
    /// be it, as that one gets another name.
    pub fn can_go_to(from: &Path, to: &Path) -> bool {
        if to.ancestors().any(|folder| is_same_folder(folder, from)) {
            return false;
        }
        match fs::exists(to) {
            Ok(false) => true,
            Ok(true) if to.join(MARK_FILE).exists() => {
                Mark::open(to).is_ok_and(|mut mark| is_free(from, to, mark.read().as_ref()))
            }
            Ok(true) => is_free(from, to, None),
            // On a disk that is not ready, say. To begin there says what is wrong.
            Err(_) => true,
        }
    }

    /// Makes the new folder, or takes up the one that an earlier try has left.
    pub fn begin(from: &Path, to: &Path) -> Result<Self, StoreError> {
        Self::begin_in_steps(from, to, &mut |_| Ok(()))
    }

    fn begin_in_steps(from: &Path, to: &Path, told: Told<'_>) -> Result<Self, StoreError> {
        let whole = |path: &Path| std::path::absolute(path).map_err(io_error(path));
        let (from, to) = (whole(from)?, whole(to)?);
        let taken = || StoreError::AlreadyExists { path: to.clone() };
        // Asked before anything is written there, and again once no other program can.
        if !Self::can_go_to(&from, &to) {
            return Err(taken());
        }
        let made: Vec<_> = to
            .ancestors()
            .take_while(|folder| !folder.exists())
            .map(Path::to_owned)
            .collect();
        let mut mark = fs::create_dir_all(&to)
            .map_err(io_error(&to))
            .and_then(|()| Mark::open(&to))
            .inspect_err(|_| remove_empty(&made))?;
        if !is_free(&from, &to, mark.read().as_ref()) {
            return Err(taken());
        }
        let begun = told("the new folder is made").and_then(|()| {
            // An earlier try may have been stopped with the book itself in its place, and before
            // anybody went on with it there. The old one is still that book, and may have moved on.
            remove_book(&to)?;
            told("nothing is in the book's place")?;
            mark.write(&from, None)?;
            told("the new folder says what it is for")
        });
        let moving = Self {
            from,
            to,
            made,
            mark,
            note: None,
            without_cache: false,
            damaged: BTreeSet::new(),
        };
        match begun {
            Ok(()) => Ok(moving),
            Err(error) => {
                moving.undo();
                Err(error)
            }
        }
    }

    /// Brings what lies beside the book and does not change once it is there. The book can be in
    /// use meanwhile. False if `went` ended it.
    pub fn bring_files(&mut self, went: Went<'_>) -> Result<bool, StoreError> {
        self.bring_files_in_steps(went, &mut |_| Ok(()))
    }

    fn bring_files_in_steps(&mut self, went: Went<'_>, told: Told<'_>) -> Result<bool, StoreError> {
        let here = belongings(&self.from)?;
        let there = sizes(&self.to)?;
        let all = here.iter().map(|item| item.size).sum();
        let mut done = 0;
        for item in &here {
            if !went(done, all) {
                return Ok(false);
            }
            if !changes(&item.path) && there.get(&item.path) != Some(&item.size) {
                self.bring(item)?;
                told("a file is brought")?;
            }
            done += item.size;
        }
        Ok(went(done, all))
    }

    /// Brings the book itself, and whatever has changed beside it since. Nothing may have the
    /// book open, this program included, and from here on no other can open it. `with_cache` says
    /// that the cache is closed too: one that is in use stays behind.
    pub fn bring_book(&mut self, with_cache: bool) -> Result<CopyFacts, StoreError> {
        self.bring_book_in_steps(with_cache, &mut |_| Ok(()))
    }

    fn bring_book_in_steps(
        &mut self,
        with_cache: bool,
        told: Told<'_>,
    ) -> Result<CopyFacts, StoreError> {
        self.note = Some(Note::begin(&self.from)?);
        told("the book is kept from others")?;
        let facts = match fold_in(&self.from)? {
            Present::Whole(facts) => facts,
            Present::Damaged => return Err(StoreError::corrupt("the book is damaged")),
            Present::Missing => {
                return Err(StoreError::NotABook {
                    path: self.from.clone(),
                });
            }
        };
        told("the book's log is folded in")?;

        self.without_cache |= !with_cache;
        let here = belongings(&self.from)?;
        let there = sizes(&self.to)?;
        for item in &here {
            if changes(&item.path) || there.get(&item.path) != Some(&item.size) {
                self.bring(item)?;
            }
        }
        // What the book let go of meanwhile is not to come back, and what an earlier try was
        // stopped at is of no use. Nobody else is at work in that folder.
        let here: BTreeSet<_> = here.iter().map(|item| &item.path).collect();
        for path in there.keys().filter(|path| !here.contains(path)) {
            remove_file(&self.to.join(path))?;
        }
        if self.without_cache {
            remove_tree(&self.to.join(CACHE_DIR));
        }
        told("what has changed since is brought")?;

        self.mark.write(&self.from, Some(&State::of(&facts)))?;
        told("the note says which book it is")?;
        bring_in(&self.from.join(Store::DATABASE_FILE), &self.to, told)?;
        let file = self.to.join(Store::DATABASE_FILE);
        move_file(&self.to.join(INCOMING_FILE), &file).map_err(io_error(&file))?;
        sync_folder(&self.to);
        told("the book is in its place")?;
        Ok(facts)
    }

    /// Where the book is going.
    pub fn to(&self) -> &Path {
        &self.to
    }

    /// The documents that came although they were damaged, by the hash they are kept under: they
    /// are no longer what it says. They were so before, and came as they are.
    pub fn damaged(&self) -> &BTreeSet<String> {
        &self.damaged
    }

    /// Takes away what was brought. The book is where it was, and can be opened there.
    pub fn undo(self) {
        // On Windows a file that is open cannot be removed.
        drop(self.mark);
        clear(&self.to);
        remove_empty(&self.made);
        if let Some(note) = self.note {
            note.end();
        }
    }

    /// Lets go of the old book, and has the name of its folder say where the book went. To be
    /// called once the new one has been opened and checked, and is the one that will be opened
    /// from now on.
    pub fn end(self) -> OldFolder {
        self.end_in_steps(&mut |_| Ok(()))
            .unwrap_or(OldFolder::AsItWas)
    }

    fn end_in_steps(self, told: Told<'_>) -> Result<OldFolder, StoreError> {
        if let Some(note) = self.note {
            note.end();
        }
        told("the old book is let go of")?;
        let old = leave(&self.from, &self.to, told)?;
        if old != OldFolder::AsItWas {
            self.mark.end();
            told("the note is gone")?;
        }
        Ok(old)
    }

    /// Brings one file. It has its own name only once it is whole and on the disk.
    fn bring(&mut self, item: &Item) -> Result<(), StoreError> {
        let is_cache = item.path.starts_with(CACHE_DIR);
        if is_cache && self.without_cache {
            return Ok(());
        }
        let (source, target) = (self.from.join(&item.path), self.to.join(&item.path));
        match bring_file(&source, &target) {
            Ok(hash) => {
                if is_original(&item.path)
                    && let Some(name) = target.file_stem()
                    && name != hash.to_hex().as_str()
                {
                    self.damaged.insert(name.to_string_lossy().into_owned());
                }
                Ok(())
            }
            // The book let go of it in the meantime.
            Err(_) if !source.exists() => Ok(()),
            // Half a cache is worse than none. Where nothing more fits, the book will not either.
            Err(error) if is_cache && error.hindrance() != "full" => {
                self.without_cache = true;
                Ok(())
            }
            Err(error) => Err(error),
        }
    }
}

/// Where the book in `dir` was before it was moved there, while that is not quite done with: the
/// folder it came from is still there under its old name, with the book as it was then. Whatever
/// was known of a book in that folder is true of this one.
pub fn moved_from(dir: &Path) -> Option<PathBuf> {
    // Of the books opened, hardly any has such a note.
    let origin = Mark::left_in(dir)?.read()?;
    let state = origin.state?;
    let is_here = dir.join(Store::DATABASE_FILE).is_file();
    let as_then = match state_of(&origin.from) {
        Ok(now) => now == state,
        Err(_) => !origin.from.join(Store::DATABASE_FILE).exists(),
    };
    (is_here && as_then).then_some(origin.from)
}

/// Does what is left to do after a move of the book now in `dir`: a program was stopped before the
/// old folder had its new name, or something had it open. None if nothing was left.
pub fn finish_move(dir: &Path) -> Option<OldFolder> {
    let mut mark = Mark::left_in(dir)?;
    let origin = mark.read()?;
    let state = origin.state?;
    if !dir.join(Store::DATABASE_FILE).is_file() {
        return None;
    }
    let old = match state_of(&origin.from) {
        // The program that was stopped may have left the old book kept from others.
        Ok(now) if now == state => settle(&origin.from)
            .and_then(|()| leave(&origin.from, dir, &mut |_| Ok(())))
            .unwrap_or(OldFolder::AsItWas),
        // It is there and cannot be looked at now, or its disk is not there.
        Err(_) if may_have_a_book(&origin.from) => OldFolder::AsItWas,
        _ => OldFolder::LeftAlone,
    };
    if old != OldFolder::AsItWas {
        mark.end();
    }
    Some(old)
}

/// Whether there is a book in a folder, or may be one once its disk is there again.
fn may_have_a_book(dir: &Path) -> bool {
    let disk_is_here = dir.ancestors().last().is_none_or(Path::exists);
    !disk_is_here || dir.join(Store::DATABASE_FILE).exists()
}

/// Whether nothing in `to` belongs to anybody: there is nothing in it, or only what an earlier try
/// at moving the book from `from` has left there, which `origin` tells. That is no book yet, or
/// one that nobody has gone on with.
fn is_free(from: &Path, to: &Path, origin: Option<&Origin>) -> bool {
    let is_empty = fs::read_dir(to).is_ok_and(|mut entries| {
        entries.all(|entry| entry.is_ok_and(|entry| entry.file_name() == MARK_FILE))
    });
    is_empty
        || origin.is_some_and(|origin| {
            is_same_folder(&origin.from, from)
                && match (to.join(Store::DATABASE_FILE).exists(), &origin.state) {
                    (false, _) => true,
                    (true, Some(state)) => state_of(to).is_ok_and(|now| now == *state),
                    (true, None) => false,
                }
        })
}

fn is_same_folder(one: &Path, other: &Path) -> bool {
    one == other
        || fs::canonicalize(one).is_ok_and(|one| fs::canonicalize(other).is_ok_and(|b| one == b))
}

// ---------------------------------------------------------------------------------------
// The note in the new folder
// ---------------------------------------------------------------------------------------

/// Which book it is, and the last change in it: two books with the same are the same.
#[derive(Clone, PartialEq, Eq, Debug)]
struct State {
    book: String,
    change: Option<String>,
}

impl State {
    fn of(facts: &CopyFacts) -> Self {
        Self {
            book: facts.book.clone(),
            change: facts.last_change.as_ref().map(|last| last.id.clone()),
        }
    }
}

/// The state of the book in a folder. One that nobody has open is read as it is, and nothing is
/// written beside it.
fn state_of(dir: &Path) -> Result<State, StoreError> {
    let file = dir.join(Store::DATABASE_FILE);
    let has_a_log = dir.join(format!("{}-wal", Store::DATABASE_FILE)).exists();
    let facts = if has_a_log {
        book_facts(dir)?
    } else {
        open_copy(&file)?.1
    };
    Ok(State::of(&facts))
}

/// Where a folder's content comes from. Which book it is, is known from when nobody can change it
/// any more.
struct Origin {
    from: PathBuf,
    state: Option<State>,
}

/// The note in the new folder. It is locked while the move goes on, so that of two programs only
/// one goes about it there.
struct Mark {
    path: PathBuf,
    file: File,
}

impl Mark {
    fn open(dir: &Path) -> Result<Self, StoreError> {
        let path = dir.join(MARK_FILE);
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&path)
            .map_err(io_error(&path))?;
        match file.try_lock() {
            Err(TryLockError::WouldBlock) => Err(StoreError::InUse {
                path: dir.to_owned(),
            }),
            // Some file systems have no locks. There it goes without.
            Ok(()) | Err(TryLockError::Error(_)) => Ok(Self { path, file }),
        }
    }

    /// The note that a move has left in a folder. None if there is none, or the move goes on.
    fn left_in(dir: &Path) -> Option<Self> {
        dir.join(MARK_FILE)
            .is_file()
            .then(|| Self::open(dir).ok())
            .flatten()
    }

    fn read(&mut self) -> Option<Origin> {
        let mut text = String::new();
        self.file.rewind().ok()?;
        self.file.read_to_string(&mut text).ok()?;
        let note: Value = serde_json::from_str(&text).ok()?;
        let word = |key: &str| Some(note.get(key)?.as_str()?.to_owned());
        let from = PathBuf::from(word("from")?);
        from.is_absolute().then(|| Origin {
            from,
            state: word("book").map(|book| State {
                book,
                change: word("change"),
            }),
        })
    }

    fn write(&mut self, from: &Path, state: Option<&State>) -> Result<(), StoreError> {
        let mut note = json!({ "from": from.to_string_lossy() });
        if let Some(state) = state {
            note["book"] = json!(state.book);
            note["change"] = json!(state.change);
        }
        (|| {
            self.file.rewind()?;
            self.file.set_len(0)?;
            self.file.write_all(format!("{note:#}\n").as_bytes())?;
            self.file.sync_all()
        })()
        .map_err(io_error(&self.path))
    }

    fn end(self) {
        // On Windows a file that is open cannot be removed.
        drop(self.file);
        let _ = fs::remove_file(&self.path);
    }
}

// ---------------------------------------------------------------------------------------
// The old folder
// ---------------------------------------------------------------------------------------

/// Gives the folder that a book was moved from a name that says so. Where that cannot be, only
/// the book's own file in it gets one. The folder of a person's documents, say, with a book in it
/// among other things, stays what it is called.
fn leave(from: &Path, to: &Path, told: Told<'_>) -> Result<OldFolder, StoreError> {
    let shared = holds_more(from);
    if !shared
        && let (Some(around), Some(name)) = (from.parent(), from.file_name())
        && let Some(renamed) = rename(from, around, &name.to_string_lossy(), "", to)
    {
        told("the old folder has its new name")?;
        say_where(&renamed, to);
        told("it says where the book is")?;
        return Ok(OldFolder::Renamed(renamed));
    }
    let file = from.join(Store::DATABASE_FILE);
    Ok(match rename(&file, from, "book", ".db", to) {
        Some(file) => {
            told("the old book has its new name")?;
            say_where(from, to);
            told("it says where the book is")?;
            OldFolder::BookRenamed { file, shared }
        }
        None => OldFolder::AsItWas,
    })
}

/// Gives a file or folder in `folder` the first free name that says where the book went. None if
/// it will not have another.
fn rename(path: &Path, folder: &Path, name: &str, end: &str, to: &Path) -> Option<PathBuf> {
    let free = names_saying_where(name, end, to)
        .map(|name| folder.join(name))
        .find(|path| !path.exists())?;
    move_file(path, &free).ok()?;
    sync_folder(folder);
    Some(free)
}

/// `Household (moved to Grev)`, `Household (moved to Grev) 2` and so on.
fn names_saying_where(name: &str, end: &str, to: &Path) -> impl Iterator<Item = String> {
    let place = to.parent().map_or_else(String::new, |parent| {
        match parent.file_name().map(OsStr::to_string_lossy) {
            Some(name) => name.into_owned(),
            // A disk's own folder has no name, and is known by its letter.
            None => parent
                .to_string_lossy()
                .chars()
                .filter(|letter| letter.is_alphanumeric())
                .collect(),
        }
    });
    // No name may be longer than some 255 characters.
    let short = |text: &str| text.chars().take(80).collect::<String>().trim().to_owned();
    let went = match short(&place) {
        place if place.is_empty() => "moved".to_owned(),
        place => format!("moved to {place}"),
    };
    let (name, end) = (format!("{} ({went})", short(name)), end.to_owned());
    std::iter::once(format!("{name}{end}"))
        .chain((2_u32..).map(move |number| format!("{name} {number}{end}")))
}

/// Leaves word in the old folder. It is only a help: the name says the most of it.
fn say_where(old: &Path, to: &Path) {
    let text = format!(
        "This book was moved to\n\n    {}\n\nWhat is here is the book as it was then. Grev no \
         longer uses it.\n",
        to.display()
    );
    let _ = fs::write(old.join(WHERE_FILE), text);
}

/// Whether a folder has anything in it that is neither the book's nor put there by the system.
fn holds_more(dir: &Path) -> bool {
    let is_known = |name: &str| {
        is_own_folder(name)
            || name == NOTE_FILE
            || name == MARK_FILE
            || name == WHERE_FILE
            // The book, what SQLite keeps beside it, and one on its way in.
            || name == Store::DATABASE_FILE
            || BESIDE.iter().any(|end| name == format!("{}{end}", Store::DATABASE_FILE))
            || name.starts_with(INCOMING_FILE)
            || DROPPINGS.contains(&name.to_lowercase().as_str())
    };
    fs::read_dir(dir).map_or(true, |entries| {
        entries.into_iter().any(|entry| {
            entry.map_or(true, |entry| {
                !is_known(&entry.file_name().to_string_lossy())
            })
        })
    })
}

// ---------------------------------------------------------------------------------------
// A book's files
// ---------------------------------------------------------------------------------------

/// A file that belongs to a book, by its path within the book's folder.
struct Item {
    path: PathBuf,
    size: u64,
}

/// The folders that a book keeps beside itself.
fn is_own_folder(name: &str) -> bool {
    [DOCUMENTS_DIR, COPIES_DIR, CACHE_DIR].contains(&name) || name.starts_with(ASIDE)
}

/// Whether a file is written again and again while the book is in use: the list of the copies, and
/// the cache's own database with what is beside it.
fn changes(path: &Path) -> bool {
    path == Path::new(COPIES_DIR).join(LIST_FILE) || path.parent() == Some(Path::new(CACHE_DIR))
}

/// Every file of the book in `dir` but the book itself, in the order of their paths. One that was
/// on its way when a program was stopped is left out.
fn belongings(dir: &Path) -> Result<Vec<Item>, StoreError> {
    let mut found = files_beside(dir)?;
    found.retain(|item| {
        let name = item.path.file_name().unwrap_or_default();
        !is_unfinished(&name.to_string_lossy())
    });
    found.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(found)
}

/// The same with those that were on their way, each with its size.
fn sizes(dir: &Path) -> Result<BTreeMap<PathBuf, u64>, StoreError> {
    let files = files_beside(dir)?.into_iter();
    Ok(files.map(|item| (item.path, item.size)).collect())
}

fn files_beside(dir: &Path) -> Result<Vec<Item>, StoreError> {
    fn walk(dir: &Path, within: &Path, deep: usize, to: &mut Vec<Item>) -> Result<(), StoreError> {
        let folder = dir.join(within);
        for entry in fs::read_dir(&folder).map_err(io_error(&folder))? {
            let entry = entry.map_err(io_error(&folder))?;
            let name = entry.file_name();
            if deep == 0 && !is_own_folder(&name.to_string_lossy()) {
                continue;
            }
            let path = within.join(&name);
            // A folder of documents may be a link to another disk, and is followed.
            let metadata = match entry.file_type() {
                Ok(kind) if kind.is_symlink() => fs::metadata(entry.path()),
                _ => entry.metadata(),
            }
            .map_err(io_error(&entry.path()))?;
            if metadata.is_dir() {
                if deep < DEEPEST {
                    walk(dir, &path, deep + 1, to)?;
                }
            } else if deep > 0 {
                to.push(Item {
                    path,
                    size: metadata.len(),
                });
            }
        }
        Ok(())
    }
    let mut found = Vec::new();
    walk(dir, Path::new(""), 0, &mut found)?;
    Ok(found)
}

/// Copies one file, and returns the hash of its content. What is written is read back.
fn bring_file(source: &Path, target: &Path) -> Result<blake3::Hash, StoreError> {
    let (Some(folder), Some(name)) = (target.parent(), target.file_name()) else {
        return Err(io_error(target)(io::ErrorKind::InvalidInput.into()));
    };
    fs::create_dir_all(folder).map_err(io_error(folder))?;
    let partial = folder.join(unfinished(&name.to_string_lossy()));
    let brought = copy_file(source, &partial).and_then(|hash| {
        // What is there already is of another size, or changes.
        allow_writing(target);
        move_file(&partial, target).map_err(io_error(target))?;
        Ok(hash)
    });
    match brought {
        Ok(hash) => {
            sync_folder(folder);
            // An original is read-only, so that nothing changes it by accident.
            let permissions = fs::metadata(source).map(|metadata| metadata.permissions());
            if let Ok(permissions) = permissions
                && permissions.readonly()
            {
                fs::set_permissions(target, permissions).map_err(io_error(target))?;
            }
            Ok(hash)
        }
        Err(error) => {
            let _ = fs::remove_file(&partial);
            Err(error)
        }
    }
}

/// Lets a read-only file be replaced or removed.
fn allow_writing(path: &Path) {
    if let Ok(metadata) = fs::metadata(path)
        && metadata.permissions().readonly()
    {
        let mut permissions = metadata.permissions();
        #[allow(clippy::permissions_set_readonly_false)]
        permissions.set_readonly(false);
        let _ = fs::set_permissions(path, permissions);
    }
}

fn remove_file(path: &Path) -> Result<(), StoreError> {
    allow_writing(path);
    remove_if_there(path)
}

/// Takes the book itself out of a folder, with whatever is beside it or on its way in.
fn remove_book(dir: &Path) -> Result<(), StoreError> {
    let file = |end: &str| dir.join(format!("{}{end}", Store::DATABASE_FILE));
    remove_if_there(&file(""))?;
    for end in BESIDE {
        remove_if_there(&file(end))?;
    }
    remove_if_there(&dir.join(INCOMING_FILE))?;
    remove_if_there(&dir.join(format!("{INCOMING_FILE}.partial")))
}

/// Takes away all that a move has brought to `to`, and the folder itself if nothing else is in it.
/// What will not go is left: it is no book, and the next try takes it up.
fn clear(to: &Path) {
    let _ = remove_book(to);
    for entry in fs::read_dir(to).into_iter().flatten().flatten() {
        let is_folder = entry.file_type().is_ok_and(|kind| kind.is_dir());
        if is_folder && is_own_folder(&entry.file_name().to_string_lossy()) {
            remove_tree(&entry.path());
        }
    }
    // Without the note nobody would know what the rest is, so it goes last.
    let left = fs::read_dir(to)
        .into_iter()
        .flatten()
        .flatten()
        .any(|entry| is_own_folder(&entry.file_name().to_string_lossy()));
    if !left {
        let _ = fs::remove_file(to.join(MARK_FILE));
        let _ = fs::remove_dir(to);
    }
}

/// Removes those of the folders that have nothing in them, in this order.
fn remove_empty(folders: &[PathBuf]) {
    for folder in folders {
        let _ = fs::remove_dir(folder);
    }
}

/// Removes a folder with all that is in it, and follows no links out of it.
pub(crate) fn remove_tree(dir: &Path) {
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            remove_tree(&path);
        } else {
            let _ = remove_file(&path);
        }
    }
    let _ = fs::remove_dir(dir);
}

#[cfg(test)]
pub(crate) mod tests {
    use tempfile::TempDir;

    use super::*;
    use crate::copies::tests::{
        add, at, damage_book, digest, files, full, household, stopped, waiting,
    };
    use crate::{Originals, hash_of};

    /// A whole move, as the application goes about it.
    pub(crate) fn move_in_steps(
        from: &Path,
        to: &Path,
        told: Told<'_>,
    ) -> Result<OldFolder, StoreError> {
        let mut moving = Moving::begin_in_steps(from, to, told)?;
        let brought = moving
            .bring_files_in_steps(&mut |_, _| true, told)
            .and_then(|_| moving.bring_book_in_steps(true, told))
            .and_then(|_| {
                assert_eq!(Store::open(to, at(9_000))?.verify()?, []);
                told("the new book is opened and checked")
            });
        match brought {
            Ok(()) => moving.end_in_steps(told),
            Err(error) => {
                moving.undo();
                Err(error)
            }
        }
    }

    fn moved(from: &Path, to: &Path) -> OldFolder {
        move_in_steps(from, to, &mut |_| Ok(())).unwrap()
    }

    /// Two made-up folders of one person: one with a book that has everything beside it that a
    /// book can have, and one that it is to go to.
    struct Home {
        folder: TempDir,
        from: PathBuf,
        to: PathBuf,
        /// What the book holds.
        now: String,
        /// The original that is no longer what its hash says.
        damaged: PathBuf,
    }

    impl Home {
        /// What the old folder is called afterwards.
        fn renamed(&self) -> PathBuf {
            self.from.with_file_name("Household (moved to Grev)")
        }
    }

    fn home() -> Home {
        let folder = tempfile::tempdir().unwrap();
        let (from, to) = (
            folder.path().join("Cloud").join("Household"),
            folder.path().join("Grev").join("Household"),
        );
        let book = household();
        let write = |name: &str, content: &[u8]| {
            let path = from.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, content).unwrap();
        };
        for (name, content) in files(book.dir.path()) {
            write(&name, &content);
        }
        let originals = Originals::in_book(&from);
        for bytes in [b"GIF89a, a receipt", b"GIF89a, a payslip"] {
            originals.keep(&hash_of(bytes), "image/gif", bytes).unwrap();
        }
        let hash = hash_of(b"GIF89a, a payslip");
        let damaged = originals.path(&hash, "image/gif").unwrap().unwrap();
        allow_writing(&damaged);
        fs::write(&damaged, b"GIF89a, a paysl!p").unwrap();
        write("cache/documents.db", b"what was read");
        write(&format!("cache/pages/{hash}/0.png"), b"a picture");
        write("set-aside-20260101T000000Z/book.db", b"a damaged book");
        Home {
            folder,
            from,
            to,
            now: book.now,
            damaged,
        }
    }

    /// Every file under a folder with the hash of its content. The index of the book's log is
    /// left out, as SQLite writes that anew whenever it opens a book.
    fn content(dir: &Path) -> BTreeMap<String, String> {
        files(dir)
            .into_iter()
            .filter(|(name, _)| name != "book.db-shm")
            .map(|(name, content)| (name, hash_of(&content)))
            .collect()
    }

    /// The same without the book itself, and without what SQLite keeps beside it.
    fn besides(dir: &Path) -> BTreeMap<String, String> {
        let mut found = content(dir);
        found.retain(|name, _| !name.starts_with("book.db"));
        found
    }

    #[test]
    fn a_moved_book_is_the_same_book_and_the_old_one_stays_whole_under_another_name() {
        let home = home();
        let before = besides(&home.from);
        let mut moving = Moving::begin(&home.from, &home.to).unwrap();
        let mut heard = Vec::new();
        let went_on = moving.bring_files(&mut |done, all| {
            heard.push((done, all));
            true
        });
        assert!(went_on.unwrap());
        // It gets on from nothing to the end, where only the book itself is left.
        let (done, all) = heard[heard.len() - 1];
        assert!(heard.is_sorted() && heard[0] == (0, all) && done == all);
        assert!(!home.to.join("book.db").exists(), "it is no book yet");

        let facts = moving.bring_book(true).unwrap();
        assert_eq!(facts.name, "Household");
        let hash = hash_of(b"GIF89a, a payslip");
        assert_eq!(moving.damaged(), &BTreeSet::from([hash]));
        assert_eq!(digest(&home.to), home.now);
        assert_eq!(moving.end(), OldFolder::Renamed(home.renamed()));

        assert_eq!(besides(&home.to), before);
        assert!(!home.from.exists());
        assert_eq!(digest(&home.renamed()), home.now);
        let word = fs::read_to_string(home.renamed().join(WHERE_FILE)).unwrap();
        assert!(word.contains(&home.to.display().to_string()), "{word}");
        let mut left = besides(&home.renamed());
        left.remove(WHERE_FILE).unwrap();
        assert_eq!(left, before);
        // An original is read-only wherever it is, also one that came damaged.
        let damaged = home.damaged.strip_prefix(&home.from).unwrap();
        for file in [home.to.join(damaged), home.renamed().join(damaged)] {
            assert_eq!(fs::read(&file).unwrap(), b"GIF89a, a paysl!p");
        }
        let receipt = Originals::in_book(&home.to)
            .path(&hash_of(b"GIF89a, a receipt"), "image/gif")
            .unwrap()
            .unwrap();
        assert!(fs::metadata(receipt).unwrap().permissions().readonly());
        // Nothing more is known of a move here, and nothing is left to do.
        assert_eq!((moved_from(&home.to), finish_move(&home.to)), (None, None));
    }

    #[test]
    fn a_move_stopped_after_any_step_leaves_the_old_book_or_the_new_one_whole() {
        let mut steps = Vec::new();
        'steps: loop {
            for goes_on_in_new in [false, true] {
                let home = home();
                let before = besides(&home.from);
                let Some(step) = stopped("move", &home.to, &home.from, steps.len() + 1) else {
                    break 'steps;
                };
                let was_renamed = home.renamed().exists();
                assert_ne!(was_renamed, home.from.exists(), "after {step}");
                if goes_on_in_new && home.to.join("book.db").exists() {
                    // The new book is opened. What is known of the old one is true of it, and the
                    // old one gets its name now, if it did not before.
                    let known = moved_from(&home.to);
                    assert!(known.is_none_or(|from| from == home.from), "after {step}");
                    assert_eq!(digest(&home.to), home.now, "after {step}");
                    let old = finish_move(&home.to);
                    if !was_renamed {
                        assert_eq!(old, Some(OldFolder::Renamed(home.renamed())), "{step}");
                    }
                } else if !was_renamed {
                    // The old book is opened, and moved another time.
                    assert_eq!(digest(&home.from), home.now, "after {step}");
                    assert_eq!(besides(&home.from), before, "after {step}");
                    let old = moved(&home.from, &home.to);
                    assert_eq!(old, OldFolder::Renamed(home.renamed()), "after {step}");
                } else {
                    finish_move(&home.to);
                }
                // Nothing is left over, before either is opened again.
                for dir in [&home.to, &home.renamed()] {
                    for name in [
                        MARK_FILE,
                        NOTE_FILE,
                        INCOMING_FILE,
                        "book.db.incoming.partial",
                    ] {
                        assert!(!dir.join(name).exists(), "after {step}: {name}");
                    }
                }
                assert_eq!(digest(&home.renamed()), home.now, "after {step}");
                assert_eq!(digest(&home.to), home.now, "after {step}");
                assert_eq!(besides(&home.to), before, "after {step}");
                if goes_on_in_new {
                    steps.push(step);
                }
            }
        }
        steps.dedup();
        assert_eq!(
            steps,
            [
                "the new folder is made",
                "nothing is in the book's place",
                "the new folder says what it is for",
                "a file is brought",
                "the book is kept from others",
                "the book's log is folded in",
                "what has changed since is brought",
                "the note says which book it is",
                "the copy is written into the folder",
                "the copy is checked in the folder",
                "the book is in its place",
                "the new book is opened and checked",
                "the old book is let go of",
                "the old folder has its new name",
                "it says where the book is",
                "the note is gone",
            ]
        );
    }

    #[test]
    fn what_a_move_was_stopped_at_is_not_left_over() {
        let home = home();
        let step = stopped("move", &home.to, &home.from, 6).unwrap();
        assert_eq!(step, "a file is brought");
        // Each folder can have a file that was half there.
        let hash = hash_of(b"GIF89a, a payslip");
        let half = [
            format!("documents/{}/{}", &hash[..2], unfinished(&hash)),
            format!("cache/pages/{hash}/{}", unfinished("0.png")),
            format!("cache/{}", unfinished("documents.db")),
            format!("set-aside-20260101T000000Z/{}", unfinished("book.db")),
        ];
        for name in &half {
            for dir in [&home.from, &home.to] {
                let path = dir.join(name);
                fs::create_dir_all(path.parent().unwrap()).unwrap();
                fs::write(path, "half of it").unwrap();
            }
        }
        moved(&home.from, &home.to);
        let is_half = |dir: &Path| {
            let found = besides(dir);
            half.iter().filter(|name| found.contains_key(*name)).count()
        };
        assert_eq!(is_half(&home.to), 0);
        // One in the old folder may still be somebody's work. It is neither taken nor touched.
        assert_eq!(is_half(&home.renamed()), half.len());
        assert_eq!(digest(&home.to), home.now);
    }

    #[test]
    fn a_disk_that_is_full_at_any_step_costs_nothing_and_leaves_nothing_behind() {
        let mut stop = 0;
        loop {
            stop += 1;
            let home = home();
            let before = besides(&home.from);
            let mut steps = 0;
            let mut last = "";
            let went = move_in_steps(&home.from, &home.to, &mut |step| {
                steps += 1;
                last = step;
                if steps == stop {
                    Err(full(&home.to))
                } else {
                    Ok(())
                }
            });
            // Once the old book is let go of, the move is done.
            if last == "the old book is let go of" {
                assert_eq!(stop, 17);
                break;
            }
            assert_eq!(went.unwrap_err().hindrance(), "full", "{last}");
            assert!(!home.to.parent().unwrap().exists(), "after {last}");
            assert_eq!(digest(&home.from), home.now, "after {last}");
            assert_eq!(besides(&home.from), before, "after {last}");
            // With room again, it goes as if nothing had been.
            let old = moved(&home.from, &home.to);
            assert_eq!(old, OldFolder::Renamed(home.renamed()));
            assert_eq!(digest(&home.to), home.now);
        }
    }

    #[test]
    fn a_move_that_is_ended_part_way_leaves_nothing_behind() {
        let home = home();
        let mut moving = Moving::begin(&home.from, &home.to).unwrap();
        let mut calls = 0;
        let went_on = moving.bring_files(&mut |_, _| {
            calls += 1;
            calls < 4
        });
        assert!(!went_on.unwrap());
        assert!(home.to.join(COPIES_DIR).is_dir(), "something was brought");
        moving.undo();
        assert!(!home.to.exists());
        assert_eq!(digest(&home.from), home.now);
        // A folder that was there, or has something else in it by now, is not taken away.
        let around = home.to.parent().unwrap();
        let moving = Moving::begin(&home.from, &home.to).unwrap();
        fs::write(around.join("letter.txt"), "Dear Sam").unwrap();
        moving.undo();
        assert!(!home.to.exists() && around.join("letter.txt").exists());
        // Where no folder can be made, none is left half made.
        let to = around.join("new").join("letter.txt").join("Household");
        fs::create_dir(around.join("new")).unwrap();
        fs::write(around.join("new").join("letter.txt"), "Dear Sam").unwrap();
        let refused = Moving::begin(&home.from, &to).err().unwrap();
        assert!(matches!(refused, StoreError::Io { .. }), "{refused}");
        assert!(around.join("new").join("letter.txt").is_file());
        assert_eq!(digest(&home.from), home.now);
    }

    /// As on a memory stick that is pulled out before its folder has the new name.
    #[cfg(windows)]
    #[test]
    fn an_old_folder_on_a_disk_that_is_not_there_is_not_forgotten() {
        let home = home();
        let mut moving = Moving::begin(&home.from, &home.to).unwrap();
        moving.bring_files(&mut |_, _| true).unwrap();
        moving.bring_book(true).unwrap();
        // The program is stopped here.
        drop(moving);
        let away = ('D'..='Z')
            .map(|letter| PathBuf::from(format!("{letter}:\\")))
            .find(|disk| !disk.exists())
            .unwrap()
            .join("Household");
        let mark = home.to.join(MARK_FILE);
        let said = fs::read_to_string(&mark).unwrap();
        let mut note: Value = serde_json::from_str(&said).unwrap();
        note["from"] = json!(away);
        fs::write(&mark, note.to_string()).unwrap();
        assert_eq!(finish_move(&home.to), Some(OldFolder::AsItWas));
        assert_eq!(moved_from(&home.to), Some(away));
        // Once the disk is there again, that is made up for.
        fs::write(&mark, said).unwrap();
        let old = finish_move(&home.to);
        assert_eq!(old, Some(OldFolder::Renamed(home.renamed())));
        assert_eq!(digest(&home.to), home.now);
    }

    #[test]
    fn what_changes_in_the_book_during_a_move_goes_with_it() {
        let home = home();
        let mut store = Store::open(&home.from, at(9_000)).unwrap();
        let mut moving = Moving::begin(&home.from, &home.to).unwrap();
        moving.bring_files(&mut |_, _| true).unwrap();
        // One document comes, one goes for good, and the list of the copies is written again.
        let originals = Originals::in_book(&home.from);
        let (gone, new) = (hash_of(b"GIF89a, a receipt"), hash_of(b"GIF89a, a bill"));
        originals
            .keep(&new, "image/gif", b"GIF89a, a bill")
            .unwrap();
        originals.remove(&gone).unwrap();
        fs::write(home.from.join("backups/copies.json"), "{}").unwrap();
        add(&mut store, 77);
        let now = store.content_digest().unwrap();
        // While it is open here, it does not go.
        let refused = moving.bring_book(true).unwrap_err();
        assert!(matches!(refused, StoreError::InUse { .. }), "{refused}");
        moving.undo();
        drop(store);

        let mut moving = Moving::begin(&home.from, &home.to).unwrap();
        moving.bring_files(&mut |_, _| true).unwrap();
        originals.remove(&new).unwrap();
        // The cache may be in use to the end. Then it stays, and is made again there.
        moving.bring_book(false).unwrap();
        moving.end();
        assert_eq!(digest(&home.to), now);
        let kept = besides(&home.to);
        assert!(!kept.keys().any(|name| name.starts_with("cache")));
        assert!(
            !kept
                .keys()
                .any(|name| name.contains(&gone) || name.contains(&new))
        );
        assert_eq!(kept["backups/copies.json"], hash_of(b"{}"));
    }

    #[test]
    fn a_book_somebody_went_on_with_is_neither_written_over_nor_renamed() {
        // Stopped with both books whole, and before either was gone on with.
        let stopped_there = |home: &Home| {
            let step = stopped("move", &home.to, &home.from, 16).unwrap();
            assert_eq!(step, "the new book is opened and checked");
            assert_eq!(moved_from(&home.to), Some(home.from.clone()));
            assert!(Moving::can_go_to(&home.from, &home.to));
        };
        // The old one is gone on with. The new one is no longer the same book.
        let home_a = home();
        stopped_there(&home_a);
        add(&mut Store::open(&home_a.from, at(9_000)).unwrap(), 77);
        let now = digest(&home_a.from);
        assert_eq!(moved_from(&home_a.to), None);
        assert_eq!(finish_move(&home_a.to), Some(OldFolder::LeftAlone));
        assert_eq!(digest(&home_a.from), now);
        assert!(!home_a.to.join(MARK_FILE).exists());

        // The new one is. It is not taken for something to go on with, nor written over.
        let home_b = home();
        stopped_there(&home_b);
        add(&mut Store::open(&home_b.to, at(9_000)).unwrap(), 77);
        let now = digest(&home_b.to);
        assert!(!Moving::can_go_to(&home_b.from, &home_b.to));
        let refused = Moving::begin(&home_b.from, &home_b.to).err().unwrap();
        assert!(matches!(refused, StoreError::AlreadyExists { .. }));
        assert_eq!(digest(&home_b.to), now);
        // The old one is as it was, so it is known to be the one that this came from.
        assert_eq!(moved_from(&home_b.to), Some(home_b.from.clone()));
        let old = finish_move(&home_b.to);
        assert_eq!(old, Some(OldFolder::Renamed(home_b.renamed())));
    }

    #[test]
    fn a_book_goes_only_to_a_folder_that_is_free() {
        let home = home();
        let free = |to: &Path| Moving::can_go_to(&home.from, to);
        assert!(free(&home.to));
        fs::create_dir_all(&home.to).unwrap();
        assert!(free(&home.to), "an empty one");
        fs::write(home.to.join("letter.txt"), "Dear Sam").unwrap();
        assert!(!free(&home.to));
        assert!(Moving::begin(&home.from, &home.to).is_err());
        assert_eq!(files(&home.to).len(), 1, "nothing was written there");
        // Its own folder, and any inside it.
        assert!(!free(&home.from));
        assert!(!free(&home.from.join("new").join("Household")));
        // Another book, even where it was brought by a move of its own.
        let other = home.folder.path().join("Other").join("Household");
        let step = stopped("move", &other, &home.from, 9).unwrap();
        assert_eq!(step, "the book is kept from others");
        assert!(free(&other));
        assert!(!Moving::can_go_to(&home.to, &other));
        // While one move goes on, no other goes there.
        let moving = Moving::begin(&home.from, &other).unwrap();
        assert!(!free(&other));
        assert!(Moving::begin(&home.from, &other).is_err());
        moving.undo();
        assert!(!other.exists());
    }

    #[test]
    fn no_other_program_opens_the_old_book_from_when_it_is_closed_until_it_has_gone() {
        let mut open = Vec::new();
        for stop in 9..=17 {
            let home = home();
            let other = waiting("move", &home.to, &home.from, stop).unwrap();
            match Store::open(&home.from, at(9_000)).map(drop) {
                Err(StoreError::InUse { .. }) => {}
                Err(error) => panic!("{}: {error}", other.step),
                Ok(()) => open.push(other.step.clone()),
            }
            other.go_on();
            assert_eq!(digest(&home.to), home.now);
        }
        assert_eq!(open, ["the old book is let go of"]);
    }

    #[test]
    fn a_book_that_another_program_has_open_or_that_is_damaged_stays() {
        let home_a = home();
        let other = waiting("hold", &home_a.from, &home_a.from, 1).unwrap();
        let refused = move_in_steps(&home_a.from, &home_a.to, &mut |_| Ok(())).unwrap_err();
        assert!(matches!(refused, StoreError::InUse { .. }), "{refused}");
        assert!(!home_a.to.exists() && !home_a.from.join(NOTE_FILE).exists());
        other.go_on();
        moved(&home_a.from, &home_a.to);
        assert_eq!(digest(&home_a.to), home_a.now);

        let home_b = home();
        damage_book(&home_b.from, false);
        let before = content(&home_b.from);
        let refused = move_in_steps(&home_b.from, &home_b.to, &mut |_| Ok(())).unwrap_err();
        assert_eq!(refused.hindrance(), "damaged", "{refused}");
        assert!(!home_b.to.exists());
        assert_eq!(content(&home_b.from), before);
    }

    #[test]
    fn a_folder_with_more_in_it_than_the_book_keeps_its_name() {
        let home = home();
        // What the system puts there does not count, and what a person does counts.
        fs::write(home.from.join("Desktop.ini"), "[.ShellClassInfo]").unwrap();
        assert!(!holds_more(&home.from));
        fs::write(home.from.join("letter.txt"), "Dear Sam").unwrap();
        let old = moved(&home.from, &home.to);
        let file = home.from.join("book (moved to Grev).db");
        let shared = true;
        assert_eq!(
            old,
            OldFolder::BookRenamed {
                file: file.clone(),
                shared
            }
        );
        assert!(file.is_file() && home.from.join(WHERE_FILE).is_file());
        assert_eq!(fs::read(home.from.join("letter.txt")).unwrap(), b"Dear Sam");
        assert!(!home.to.join("letter.txt").exists());
        assert_eq!(digest(&home.to), home.now);
        // It is no book any more, and is still there whole.
        let refused = Store::open(&home.from, at(9_000)).err().unwrap();
        assert!(matches!(refused, StoreError::NotABook { .. }));
        fs::rename(file, home.from.join("book.db")).unwrap();
        assert_eq!(digest(&home.from), home.now);
    }

    /// As a service that keeps the old folder in the cloud may do with it.
    #[cfg(windows)]
    #[test]
    fn an_old_folder_that_something_has_open_costs_the_new_book_nothing() {
        use std::os::windows::fs::OpenOptionsExt;

        // A document is open: the folder cannot be renamed, and the book's file in it can.
        let home_a = home();
        let held = File::open(&home_a.damaged).unwrap();
        let file = home_a.from.join("book (moved to Grev).db");
        let shared = false;
        assert_eq!(
            moved(&home_a.from, &home_a.to),
            OldFolder::BookRenamed { file, shared }
        );
        drop(held);
        assert_eq!(digest(&home_a.to), home_a.now);

        // The book's own file is, so that nothing can be. That is done later.
        let home_b = home();
        let mut held = None;
        let old = move_in_steps(&home_b.from, &home_b.to, &mut |step| {
            if step == "the old book is let go of" {
                let file = home_b.from.join("book.db");
                held = OpenOptions::new().read(true).share_mode(3).open(file).ok();
                assert!(held.is_some());
            }
            Ok(())
        });
        assert_eq!(old.unwrap(), OldFolder::AsItWas);
        assert_eq!(digest(&home_b.to), home_b.now);
        assert_eq!(moved_from(&home_b.to), Some(home_b.from.clone()));
        assert_eq!(finish_move(&home_b.to), Some(OldFolder::AsItWas));
        drop(held);
        let old = finish_move(&home_b.to);
        assert_eq!(old, Some(OldFolder::Renamed(home_b.renamed())));
        assert_eq!(digest(&home_b.renamed()), home_b.now);
        assert_eq!(finish_move(&home_b.to), None);
    }

    #[test]
    fn a_note_that_says_something_else_is_nothing_to_go_by() {
        for text in [
            "",
            "not a note",
            "{}",
            r#"{ "from": 7 }"#,
            r#"{ "from": "C:/Windows" }"#,
            r#"{ "from": "nowhere", "book": "another" }"#,
        ] {
            let home = home();
            fs::write(home.from.join(MARK_FILE), text).unwrap();
            let old = finish_move(&home.from);
            assert!(matches!(old, None | Some(OldFolder::LeftAlone)), "{text}");
            assert_eq!(digest(&home.from), home.now);
            assert!(!Moving::can_go_to(&home.to, &home.from), "{text}");
        }
    }

    #[test]
    fn the_new_name_says_where_the_book_went() {
        let names = |name: &str, to: PathBuf| -> Vec<String> {
            names_saying_where(name, "", &to).take(2).collect()
        };
        let root = PathBuf::from(if cfg!(windows) { "D:\\" } else { "/" });
        assert_eq!(
            names("Household", root.join("Grev").join("Household")),
            ["Household (moved to Grev)", "Household (moved to Grev) 2"]
        );
        let on_disk = if cfg!(windows) {
            "Household (moved to D)"
        } else {
            "Household (moved)"
        };
        assert_eq!(names("Household", root.join("Household"))[0], on_disk);
        let long = "very ".repeat(60);
        let name = &names(&long, root.join(&long).join("Household"))[1];
        assert!(name.chars().count() < 200, "{name}");
        let file = names_saying_where("book", ".db", &root.join("Grev").join("x")).nth(1);
        assert_eq!(file.unwrap(), "book (moved to Grev) 2.db");
    }
}
