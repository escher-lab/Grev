//! Copies of a book, and going back to one.
//!
//! A copy is a whole `book.db`, written by SQLite's `VACUUM INTO`, which reads a book as it
//! stands at one moment while the book stays in use. It is written under a name ending in
//! `.partial`, checked, and only then given its own, so that a file with a copy's name is always
//! a whole one. Copies are kept in the book's `backups` folder. They hold no documents: those
//! are files beside the book, and are never rewritten.
//!
//! Going back puts a copy in the book's place. The book that was there is never deleted: it is
//! moved among the copies, or where it is damaged, into a folder of its own. Stopped at any
//! point, the old book or the new one is whole, and the next opening settles which.
//!
//! What is here makes, lists, checks and removes copies. When to make one, and which to keep,
//! is for the application to say.

use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::fmt;
use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::{self, Read, Seek, Write};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

use jiff::Timestamp;
use rusqlite::{Connection, OpenFlags, OptionalExtension, params};
use serde_json::{Value, json};

use crate::error::StoreError;
use crate::originals::{Originals, sync_folder};
use crate::schema::{APPLICATION_ID, SCHEMA_VERSION};
use crate::store::{Store, connect, open_untouched};
use crate::unfinished::{clear_unfinished, unfinished};

/// The folder inside a book that holds its copies.
pub const COPIES_DIR: &str = "backups";

/// The list a folder of copies keeps of what each holds, so that showing them opens none.
pub(crate) const LIST_FILE: &str = "copies.json";

/// A book on its way in: whole and checked, but not in its place yet.
pub(crate) const INCOMING_FILE: &str = "book.db.incoming";

/// The note kept in a book's folder while it is taken back to a copy, or moved to another folder.
pub(crate) const NOTE_FILE: &str = "going-back.json";

/// How the folder begins that a damaged book's files are moved to.
pub(crate) const ASIDE: &str = "set-aside-";

/// What SQLite may keep beside a database, by how the names end. A log belongs to the very file
/// it was written for: beside any other it would damage it.
pub(crate) const BESIDE: [&str; 3] = ["-wal", "-shm", "-journal"];

/// Told the name of each step once it is done. Tests stop there, as a power cut would, or have
/// the next one fail, as on a full disk.
pub(crate) type Told<'a> = &'a mut dyn FnMut(&'static str) -> Result<(), StoreError>;

// ---------------------------------------------------------------------------------------
// What a copy is
// ---------------------------------------------------------------------------------------

/// Why a copy was made.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum CopyReason {
    /// Made by itself, once a day, as the book had changed.
    Daily,
    /// The book as it was before a newer version brought it up to its schema.
    Upgrade,
    /// Somebody asked for it.
    Asked,
    /// The book as it was before it was taken back to an earlier copy.
    GoingBack,
}

impl CopyReason {
    pub const ALL: [CopyReason; 4] = [
        CopyReason::Daily,
        CopyReason::Upgrade,
        CopyReason::Asked,
        CopyReason::GoingBack,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            CopyReason::Daily => "daily",
            CopyReason::Upgrade => "upgrade",
            CopyReason::Asked => "asked",
            CopyReason::GoingBack => "going-back",
        }
    }

    pub fn from_stored(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|reason| reason.as_str() == text)
    }
}

/// A copy's name: when it was made, to the second, and why, such as
/// `2026-12-25T14-03-22Z-daily`. Its file ends in `.db`.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct CopyName {
    pub at: Timestamp,
    pub reason: CopyReason,
}

impl CopyName {
    /// The name of a copy made at `at`, cut to the second, as a name holds no more.
    pub fn new(at: Timestamp, reason: CopyReason) -> Self {
        Self {
            at: Timestamp::from_second(at.as_second()).unwrap_or(at),
            reason,
        }
    }

    /// Reads a name exactly as it is written here, and nothing else.
    pub fn parse(text: &str) -> Option<Self> {
        let (at, reason) = text.split_once("Z-")?;
        let name = Self {
            at: read_moment(&format!("{at}Z"))?,
            reason: CopyReason::from_stored(reason)?,
        };
        (name.to_string() == text).then_some(name)
    }

    /// The copy a file is by its name, if it is one.
    pub fn of_file(file_name: &str) -> Option<Self> {
        Self::parse(file_name.strip_suffix(".db")?)
    }

    pub fn file_name(self) -> String {
        format!("{self}.db")
    }
}

impl fmt::Display for CopyName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}-{}", moment(self.at), self.reason.as_str())
    }
}

/// A moment as it goes into a file's name, where Windows allows no colon.
fn moment(at: Timestamp) -> String {
    at.strftime("%Y-%m-%dT%H-%M-%SZ").to_string()
}

fn read_moment(text: &str) -> Option<Timestamp> {
    let (date, time) = text.split_once('T')?;
    let at: Timestamp = format!("{date}T{}", time.replace('-', ":")).parse().ok()?;
    (moment(at) == text).then_some(at)
}

/// The latest change recorded in a book or a copy.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct LastChange {
    /// Its place in the history.
    pub seq: i64,
    pub id: String,
    pub at: Timestamp,
}

/// What a copy holds.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct CopyFacts {
    /// The book's id and its name.
    pub book: String,
    pub name: String,
    /// The schema it is at: that of the version of Grev that wrote it.
    pub schema: i32,
    pub transactions: u64,
    pub last_change: Option<LastChange>,
}

/// A copy, as found in its folder.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct KeptCopy {
    pub name: CopyName,
    /// In bytes.
    pub size: u64,
    /// What it holds, or nothing for a file with a copy's name that cannot be read as one.
    pub facts: Option<CopyFacts>,
}

impl CopyFacts {
    fn read(conn: &Connection) -> Result<Self, StoreError> {
        let Some((book, name)) = conn
            .query_row("SELECT book_id, name FROM book WHERE id = 1", [], |row| {
                Ok((row.get(0)?, row.get(1)?))
            })
            .optional()?
        else {
            return Err(StoreError::corrupt("there is no book in the database"));
        };
        let transactions: i64 = conn.query_row("SELECT COUNT(*) FROM txn", [], |row| row.get(0))?;
        Ok(Self {
            book,
            name,
            schema: conn.pragma_query_value(None, "user_version", |row| row.get(0))?,
            transactions: transactions.unsigned_abs(),
            last_change: last_change(conn)?,
        })
    }

    fn to_json(&self, size: u64) -> Value {
        json!({
            "size": size,
            "book": self.book,
            "name": self.name,
            "schema": self.schema,
            "transactions": self.transactions,
            "change": self.last_change.as_ref().map(|last| json!({
                "seq": last.seq,
                "id": last.id,
                "at": last.at.to_string(),
            })),
        })
    }

    fn from_json(value: &Value) -> Option<(u64, Self)> {
        let text = |value: &Value, key: &str| Some(value.get(key)?.as_str()?.to_owned());
        let last_change = match value.get("change")? {
            Value::Null => None,
            change => Some(LastChange {
                seq: change.get("seq")?.as_i64()?,
                id: text(change, "id")?,
                at: text(change, "at")?.parse().ok()?,
            }),
        };
        let facts = Self {
            book: text(value, "book")?,
            name: text(value, "name")?,
            schema: i32::try_from(value.get("schema")?.as_i64()?).ok()?,
            transactions: value.get("transactions")?.as_u64()?,
            last_change,
        };
        Some((value.get("size")?.as_u64()?, facts))
    }
}

pub(crate) fn last_change(conn: &Connection) -> Result<Option<LastChange>, StoreError> {
    let last: Option<(i64, String, String)> = conn
        .query_row(
            "SELECT seq, id, created_at FROM change_set ORDER BY seq DESC LIMIT 1",
            [],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()?;
    last.map(|(seq, id, at)| {
        Ok(LastChange {
            seq,
            id,
            at: at.parse().map_err(StoreError::corrupt)?,
        })
    })
    .transpose()
}

// ---------------------------------------------------------------------------------------
// A folder of copies
// ---------------------------------------------------------------------------------------

/// A folder that copies of one book are kept in.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Copies {
    folder: PathBuf,
}

impl Copies {
    /// The copies a book keeps in its own folder.
    pub fn of_book(dir: &Path) -> Self {
        Self::in_folder(&dir.join(COPIES_DIR))
    }

    pub fn in_folder(folder: &Path) -> Self {
        Self {
            folder: folder.to_owned(),
        }
    }

    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// Where a copy is, or would be.
    pub fn path(&self, name: CopyName) -> PathBuf {
        self.folder.join(name.file_name())
    }

    /// The copies in the folder, latest first. None if there is no such folder.
    ///
    /// What each holds comes from the folder's own list where that has it. A copy the list
    /// leaves out, or has at another size, is opened and read, and the list brought up to date.
    pub fn list(&self) -> Result<Vec<KeptCopy>, StoreError> {
        let (copies, in_step) = self.read()?;
        if !in_step {
            self.write_list(&copies);
        }
        Ok(copies)
    }

    /// The same, writing nothing: for a folder that is not this book's own.
    pub fn look(&self) -> Result<Vec<KeptCopy>, StoreError> {
        Ok(self.read()?.0)
    }

    /// The copies found, and whether the folder's list says the same.
    fn read(&self) -> Result<(Vec<KeptCopy>, bool), StoreError> {
        let entries = match fs::read_dir(&self.folder) {
            Ok(entries) => entries,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok((Vec::new(), true)),
            Err(error) => return Err(io_error(&self.folder)(error)),
        };
        let mut listed = self.read_list();
        let mut in_step = true;
        let mut copies = Vec::new();
        for entry in entries {
            let entry = entry.map_err(io_error(&self.folder))?;
            let file_name = entry.file_name().to_string_lossy().into_owned();
            let Some(name) = CopyName::of_file(&file_name) else {
                continue;
            };
            let metadata = entry.metadata().map_err(io_error(&entry.path()))?;
            if !metadata.is_file() {
                continue;
            }
            let size = metadata.len();
            let facts = match listed.remove(&file_name) {
                Some((as_listed, facts)) if as_listed == size => Some(facts),
                _ => {
                    let read = open_copy(&entry.path()).map(|(_, facts)| facts).ok();
                    in_step &= read.is_none();
                    read
                }
            };
            copies.push(KeptCopy { name, size, facts });
        }
        copies.sort_by_key(|copy| Reverse(copy.name));
        Ok((copies, in_step && listed.is_empty()))
    }

    fn read_list(&self) -> BTreeMap<String, (u64, CopyFacts)> {
        fs::read_to_string(self.folder.join(LIST_FILE))
            .ok()
            .and_then(|text| serde_json::from_str::<Value>(&text).ok())
            .and_then(|list| {
                Some(
                    list.as_object()?
                        .iter()
                        .filter_map(|(name, copy)| {
                            Some((name.clone(), CopyFacts::from_json(copy)?))
                        })
                        .collect(),
                )
            })
            .unwrap_or_default()
    }

    /// Writes down what each copy holds. It is only a help, so a failure here is no failure:
    /// what is not listed is read from the copies again.
    fn write_list(&self, copies: &[KeptCopy]) {
        let list: serde_json::Map<String, Value> = copies
            .iter()
            .filter_map(|copy| {
                let facts = copy.facts.as_ref()?;
                Some((copy.name.file_name(), facts.to_json(copy.size)))
            })
            .collect();
        let partial = self.folder.join(unfinished(LIST_FILE));
        let written = fs::write(&partial, format!("{:#}\n", Value::Object(list)))
            .and_then(|()| fs::rename(&partial, self.folder.join(LIST_FILE)));
        if written.is_err() {
            let _ = fs::remove_file(&partial);
        }
    }

    /// Adds a copy to the folder's list, or puts right what it says of it.
    fn remember(&self, copy: &KeptCopy) {
        let Ok((mut copies, _)) = self.read() else {
            return;
        };
        if let Some(found) = copies.iter_mut().find(|found| found.name == copy.name) {
            *found = copy.clone();
        }
        self.write_list(&copies);
    }

    /// Deletes a copy.
    pub fn remove(&self, name: CopyName) -> Result<(), StoreError> {
        let path = self.path(name);
        match fs::remove_file(&path) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(io_error(&path)(error)),
        }
        let _ = self.list();
        Ok(())
    }

    /// Keeps a copy that another folder has here too, under the same name and the same to the
    /// last byte. Refused if the copy is no longer sound, so that damage does not travel.
    pub fn bring(&self, from: &Copies, copy: &KeptCopy) -> Result<(), StoreError> {
        fs::create_dir_all(&self.folder).map_err(io_error(&self.folder))?;
        let (source, partial, path) = (
            from.path(copy.name),
            self.partial(copy.name),
            self.path(copy.name),
        );
        let unreadable = |what: String| StoreError::CopyUnreadable {
            path: source.clone(),
            what,
        };
        let brought = copy_file(&source, &partial).and_then(|_| {
            let (conn, facts) =
                open_copy(&partial).map_err(|error| unreadable(error.to_string()))?;
            match damage(&conn, "quick_check") {
                Ok(None) => {}
                Ok(Some(what)) => return Err(unreadable(what)),
                Err(error) => return Err(unreadable(error.to_string())),
            }
            if copy.facts.as_ref() != Some(&facts) {
                return Err(unreadable("it does not hold what it is said to".to_owned()));
            }
            drop(conn);
            move_file(&partial, &path).map_err(io_error(&path))
        });
        if let Err(error) = brought {
            let _ = fs::remove_file(&partial);
            return Err(error);
        }
        sync_folder(&self.folder);
        self.remember(copy);
        Ok(())
    }

    /// Takes away what copies stopped part way have left behind. Anything written to within a
    /// day of `now` may still be another program's work, and stays.
    pub fn clear_unfinished(&self, now: Timestamp) {
        clear_unfinished(&self.folder, now, |name| {
            CopyName::of_file(name).is_some() || name == LIST_FILE
        });
    }

    /// What a copy is called until it is whole.
    fn partial(&self, name: CopyName) -> PathBuf {
        self.folder.join(unfinished(&name.file_name()))
    }

    /// The name for a copy made at `at`: the next second's, where that one is taken.
    fn free_name(&self, at: Timestamp, reason: CopyReason) -> CopyName {
        let mut name = CopyName::new(at, reason);
        while self.path(name).exists() {
            let Ok(next) = Timestamp::from_second(name.at.as_second() + 1) else {
                break;
            };
            name.at = next;
        }
        name
    }

    fn make(
        &self,
        conn: &Connection,
        at: Timestamp,
        reason: CopyReason,
        told: Told<'_>,
    ) -> Result<KeptCopy, StoreError> {
        fs::create_dir_all(&self.folder).map_err(io_error(&self.folder))?;
        let name = self.free_name(at, reason);
        let (partial, path) = (self.partial(name), self.path(name));
        told("the folder is made")?;
        let made = write_out(conn, &partial, told).and_then(|facts| {
            let size = fs::metadata(&partial).map_err(io_error(&partial))?.len();
            told("the copy is checked")?;
            move_file(&partial, &path).map_err(io_error(&path))?;
            Ok(KeptCopy {
                name,
                size,
                facts: Some(facts),
            })
        });
        let copy = match made {
            Ok(copy) => copy,
            Err(error) => {
                let _ = fs::remove_file(&partial);
                return Err(error);
            }
        };
        sync_folder(&self.folder);
        told("the copy has its name")?;
        self.remember(&copy);
        told("the copy is listed")?;
        Ok(copy)
    }
}

// ---------------------------------------------------------------------------------------
// Making one
// ---------------------------------------------------------------------------------------

/// Makes a copy of the book in `dir` as it stands, and keeps it with the book's others under the
/// time `at`. It has a connection of its own, so the book can be read and written meanwhile.
pub fn make_copy(dir: &Path, at: Timestamp, reason: CopyReason) -> Result<KeptCopy, StoreError> {
    settle(dir)?;
    make(&connect(dir)?, dir, at, reason, &mut |_| Ok(()))
}

/// What the book in `dir` holds now, read beside whoever has it open.
pub fn book_facts(dir: &Path) -> Result<CopyFacts, StoreError> {
    CopyFacts::read(&connect(dir)?)
}

/// The copy of a book that is about to be upgraded. It is made now, unless an upgrade that did
/// not come to its end left one of the book as it still is.
pub(crate) fn before_upgrade(
    conn: &Connection,
    dir: &Path,
    at: Timestamp,
) -> Result<KeptCopy, StoreError> {
    let copies = Copies::of_book(dir);
    let facts = CopyFacts::read(conn)?;
    // Where the folder cannot even be looked into, making the copy says why.
    let left = copies.list().unwrap_or_default().into_iter().find(|copy| {
        copy.name.reason == CopyReason::Upgrade
            && open_copy(&copies.path(copy.name)).is_ok_and(|(_, held)| held == facts)
    });
    match left {
        Some(copy) => Ok(copy),
        None => make(conn, dir, at, CopyReason::Upgrade, &mut |_| Ok(())),
    }
}

/// The same, of the book `conn` has open.
pub(crate) fn make(
    conn: &Connection,
    dir: &Path,
    at: Timestamp,
    reason: CopyReason,
    told: Told<'_>,
) -> Result<KeptCopy, StoreError> {
    let copies = Copies::of_book(dir);
    copies
        .make(conn, at, reason, told)
        .map_err(|source| StoreError::CopyFailed {
            folder: copies.folder,
            source: Box::new(source),
        })
}

/// Writes the book `conn` has open out as one file, and checks what was written.
fn write_out(conn: &Connection, partial: &Path, told: Told<'_>) -> Result<CopyFacts, StoreError> {
    let target = as_text(partial)?;
    // SQLite writes into no file that already holds something.
    remove_if_there(partial)?;
    let before = last_change(conn)?.map_or(0, |last| last.seq);
    conn.execute("VACUUM INTO ?1", [target])?;
    told("the copy is written")?;
    flush(partial)?;

    let (copy, facts) = open_copy(partial)?;
    let (book, schema): (String, i32) = (
        conn.query_row("SELECT book_id FROM book WHERE id = 1", [], |row| {
            row.get(0)
        })?,
        conn.pragma_query_value(None, "user_version", |row| row.get(0))?,
    );
    if facts.book != book || facts.schema != schema {
        return Err(StoreError::corrupt("what was written is not this book"));
    }
    if let Some(damage) = damage(&copy, "quick_check")? {
        return Err(StoreError::corrupt(damage));
    }
    // The book may have moved on while it was copied, but what the copy ends with is in its
    // history, and nothing recorded before the copy began is left out.
    let ends_with = match &facts.last_change {
        None => before == 0,
        Some(last) => {
            last.seq >= before
                && conn.query_row(
                    "SELECT EXISTS (SELECT 1 FROM change_set WHERE seq = ?1 AND id = ?2)",
                    params![last.seq, last.id],
                    |row| row.get(0),
                )?
        }
    };
    if !ends_with {
        return Err(StoreError::corrupt(
            "what was written does not end where the book does",
        ));
    }
    Ok(facts)
}

/// Opens a copy, only to read it, and reads what it holds. Refused without a book's mark.
pub(crate) fn open_copy(path: &Path) -> Result<(Connection, CopyFacts), StoreError> {
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY
        | OpenFlags::SQLITE_OPEN_URI
        | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let conn = Connection::open_with_flags(unchanging(path)?, flags)?;
    conn.pragma_update(None, "trusted_schema", false)?;
    let mark: i32 = conn.pragma_query_value(None, "application_id", |row| row.get(0))?;
    if mark != APPLICATION_ID {
        return Err(StoreError::NotABook {
            path: path.to_owned(),
        });
    }
    let facts = CopyFacts::read(&conn)?;
    Ok((conn, facts))
}

/// The address by which SQLite opens a file that nothing changes while it is read, as is true of
/// a copy. It then takes no locks, which some network and cloud folders do not have, and needs to
/// write nothing beside the file.
fn unchanging(path: &Path) -> Result<String, StoreError> {
    let whole = std::path::absolute(path).map_err(io_error(path))?;
    let text = as_text(&whole)?;
    let mut address = "file://".to_owned();
    if !text.starts_with(['/', '\\']) {
        address.push('/');
    }
    for character in text.chars() {
        match character {
            '\\' if cfg!(windows) => address.push('/'),
            '%' => address.push_str("%25"),
            '?' => address.push_str("%3F"),
            '#' => address.push_str("%23"),
            other => address.push(other),
        }
    }
    address.push_str("?immutable=1");
    Ok(address)
}

/// SQLite takes the names of files only as text.
fn as_text(path: &Path) -> Result<&str, StoreError> {
    path.to_str().ok_or_else(|| {
        let what = "the file's name is not text";
        io_error(path)(io::Error::new(io::ErrorKind::InvalidInput, what))
    })
}

/// The first thing wrong with a database's file, by one of SQLite's own checks.
///
/// Only the file is judged here, not what its rows say. A value the schema does not allow was in
/// the book before it was copied, and a copy of such a book is still worth having:
/// [`Store::verify`] reports what is wrong with it.
fn damage(conn: &Connection, check: &str) -> Result<Option<String>, StoreError> {
    let about_a_value = |line: &str| {
        [
            "NULL value in ",
            "NUMERIC value in ",
            "TEXT value in ",
            "CHECK constraint failed in ",
            // Not of its column's type, or not unique in its index.
            "non-",
        ]
        .iter()
        .any(|start| line.starts_with(start))
    };
    let mut statement = conn.prepare(&format!("PRAGMA {check}"))?;
    let mut rows = statement.query([])?;
    while let Some(row) = rows.next()? {
        let line: String = row.get(0)?;
        if line != "ok" && !about_a_value(&line) {
            return Ok(Some(line));
        }
    }
    Ok(None)
}

// ---------------------------------------------------------------------------------------
// Going back to one
// ---------------------------------------------------------------------------------------

/// What became of the book that was in place before going back.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum BookBefore {
    /// It is among the copies now, and can be gone back to in its turn.
    Copy(KeptCopy),
    /// It was damaged. Its files are together in this folder, as they were.
    Aside(PathBuf),
    /// There was none.
    Nothing,
}

/// Where the book that was in place goes, as the note has it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Goes {
    AmongCopies(CopyName),
    Aside(Timestamp),
}

/// Takes the book in `dir` back to one of its copies. The copy stays where it is.
///
/// Nothing else may have the book open, this program included. The book that is in place now is
/// moved among the copies, under the time `at`.
pub fn go_back(dir: &Path, name: CopyName, at: Timestamp) -> Result<BookBefore, StoreError> {
    go_back_in_steps(dir, name, at, &mut |_| Ok(()))
}

fn go_back_in_steps(
    dir: &Path,
    name: CopyName,
    at: Timestamp,
    told: Told<'_>,
) -> Result<BookBefore, StoreError> {
    settle(dir)?;
    let mut note = Note::begin(dir)?;
    let taken = told("the note is made").and_then(|()| take_back(dir, name, at, &mut note, told));
    match taken {
        Ok(before) => {
            note.end();
            told("the note is gone")?;
            Ok(before)
        }
        Err(error) => {
            // What is there says what to do, as it does after a stop. A book that was already on
            // its way out is seen through, and then nothing went wrong after all.
            let goes = note.goes;
            match (settle_files(dir, goes)?, goes) {
                (Settled::Finished, Some(goes)) => {
                    note.end();
                    Ok(before_of(dir, goes))
                }
                _ => {
                    note.end();
                    Err(error)
                }
            }
        }
    }
}

fn take_back(
    dir: &Path,
    name: CopyName,
    at: Timestamp,
    note: &mut Note,
    told: Told<'_>,
) -> Result<BookBefore, StoreError> {
    let copies = Copies::of_book(dir);
    let facts = bring_in(&copies.path(name), dir, told)?;

    let present = fold_in(dir)?;
    told("the book's log is folded in")?;
    let goes = match &present {
        Present::Whole(book) => {
            if book.book != facts.book {
                return Err(StoreError::CopyUnreadable {
                    path: copies.path(name),
                    what: "it is a copy of another book".to_owned(),
                });
            }
            Goes::AmongCopies(copies.free_name(at, CopyReason::GoingBack))
        }
        Present::Damaged | Present::Missing => Goes::Aside(free_aside(dir, at)),
    };
    note.write(goes)?;
    told("the note says where the book goes")?;

    move_out(dir, goes, told)?;
    told("the book is out of the way")?;
    let file = dir.join(Store::DATABASE_FILE);
    move_file(&dir.join(INCOMING_FILE), &file).map_err(io_error(&file))?;
    sync_folder(dir);
    told("the copy is in place")?;

    if let (Goes::AmongCopies(name), Present::Whole(facts)) = (goes, present) {
        let path = copies.path(name);
        let copy = KeptCopy {
            name,
            size: fs::metadata(&path).map_err(io_error(&path))?.len(),
            facts: Some(facts),
        };
        copies.remember(&copy);
        return Ok(BookBefore::Copy(copy));
    }
    Ok(before_of(dir, goes))
}

/// What became of the book, from where it went.
fn before_of(dir: &Path, goes: Goes) -> BookBefore {
    match goes {
        Goes::AmongCopies(name) => Copies::of_book(dir)
            .list()
            .ok()
            .and_then(|copies| copies.into_iter().find(|copy| copy.name == name))
            .map_or(BookBefore::Nothing, BookBefore::Copy),
        Goes::Aside(at) => {
            let folder = aside(dir, at);
            if folder.is_dir() {
                BookBefore::Aside(folder)
            } else {
                BookBefore::Nothing
            }
        }
    }
}

/// Brings a copy into a book's folder, whole and checked, ready to be put in the book's place.
pub(crate) fn bring_in(copy: &Path, dir: &Path, told: Told<'_>) -> Result<CopyFacts, StoreError> {
    let unreadable = |what: String| StoreError::CopyUnreadable {
        path: copy.to_owned(),
        what,
    };
    // A copy that cannot be opened, or that a newer version wrote, is refused before it is
    // copied over.
    let (_, facts) = open_copy(copy).map_err(|error| unreadable(error.to_string()))?;
    if facts.schema > SCHEMA_VERSION {
        return Err(StoreError::NewerSchema {
            found: facts.schema,
            supported: SCHEMA_VERSION,
        });
    }
    let partial = dir.join(format!("{INCOMING_FILE}.partial"));
    copy_file(copy, &partial)?;
    told("the copy is written into the folder")?;
    // The very file that will be the book is checked, not only the one it comes from.
    let (conn, brought) = open_copy(&partial).map_err(|error| unreadable(error.to_string()))?;
    match damage(&conn, "integrity_check") {
        Ok(None) => {}
        Ok(Some(what)) => return Err(unreadable(what)),
        Err(error) => return Err(unreadable(error.to_string())),
    }
    drop(conn);
    if brought != facts {
        return Err(unreadable("it changed while it was read".to_owned()));
    }
    let incoming = dir.join(INCOMING_FILE);
    move_file(&partial, &incoming).map_err(io_error(&incoming))?;
    told("the copy is checked in the folder")?;
    Ok(facts)
}

/// What is in a book's place.
pub(crate) enum Present {
    Whole(CopyFacts),
    /// Something is there that cannot be read as a whole book.
    Damaged,
    Missing,
}

/// Checks the book and folds its log into its file, so that the file is the whole book and
/// nothing is left beside it. Refused while anything else has the book open. A damaged book is
/// left as it is.
pub(crate) fn fold_in(dir: &Path) -> Result<Present, StoreError> {
    let file = dir.join(Store::DATABASE_FILE);
    if !file.is_file() {
        return Ok(Present::Missing);
    }
    let folded = (|| {
        let conn = open_untouched(&file)?;
        conn.busy_timeout(Duration::from_secs(2))?;
        let mark: i32 = conn.pragma_query_value(None, "application_id", |row| row.get(0))?;
        if mark != APPLICATION_ID || damage(&conn, "quick_check")?.is_some() {
            return Ok(Present::Damaged);
        }
        // Leaving write-ahead logging empties the log into the file and takes it away. SQLite
        // does so only for the last program that has the book open.
        let mode: String =
            conn.pragma_update_and_check(None, "journal_mode", "DELETE", |row| row.get(0))?;
        if mode != "delete" {
            return Err(StoreError::InUse {
                path: dir.to_owned(),
            });
        }
        let facts = CopyFacts::read(&conn)?;
        conn.close().map_err(|(_, error)| error)?;
        Ok(Present::Whole(facts))
    })();
    match folded {
        Ok(present) => Ok(present),
        Err(error) => match error.hindrance() {
            "in_use" => Err(StoreError::InUse {
                path: dir.to_owned(),
            }),
            // Nothing is known against the book: something else stood in the way.
            "full" | "denied" | "missing" => Err(error),
            _ => Ok(Present::Damaged),
        },
    }
}

/// Moves the book out of its place: its file first, so that while that is there nothing has
/// moved, and then whatever is beside it.
fn move_out(dir: &Path, goes: Goes, told: Told<'_>) -> Result<(), StoreError> {
    let file = dir.join(Store::DATABASE_FILE);
    if let Goes::AmongCopies(name) = goes {
        let copies = Copies::of_book(dir);
        fs::create_dir_all(&copies.folder).map_err(io_error(&copies.folder))?;
        if file.is_file() {
            move_file(&file, &copies.path(name)).map_err(|error| in_the_way(dir, error))?;
        }
        sync_folder(&copies.folder);
        // Its log is folded in, and nothing should be left. A log another program has left
        // there since is no part of either book.
        return move_beside(dir, name.at, told);
    }
    let Goes::Aside(at) = goes else {
        return Ok(());
    };
    if file.is_file() {
        let folder = aside(dir, at);
        fs::create_dir_all(&folder).map_err(io_error(&folder))?;
        move_file(&file, &folder.join(Store::DATABASE_FILE))
            .map_err(|error| in_the_way(dir, error))?;
        told("the damaged file is out of the way")?;
    }
    move_beside(dir, at, told)
}

/// Moves whatever SQLite left beside the book into the folder for a damaged one.
fn move_beside(dir: &Path, at: Timestamp, told: Told<'_>) -> Result<(), StoreError> {
    for end in BESIDE {
        let name = format!("{}{end}", Store::DATABASE_FILE);
        let path = dir.join(&name);
        if path.is_file() {
            let folder = aside(dir, at);
            fs::create_dir_all(&folder).map_err(io_error(&folder))?;
            move_file(&path, &folder.join(name)).map_err(|error| in_the_way(dir, error))?;
            told("a file beside the damaged one is out of the way")?;
        }
    }
    Ok(())
}

/// The folder a damaged book's files go to.
fn aside(dir: &Path, at: Timestamp) -> PathBuf {
    dir.join(format!("{ASIDE}{}", moment(at)))
}

fn free_aside(dir: &Path, at: Timestamp) -> Timestamp {
    let mut at = Timestamp::from_second(at.as_second()).unwrap_or(at);
    while aside(dir, at).exists() {
        let Ok(next) = Timestamp::from_second(at.as_second() + 1) else {
            break;
        };
        at = next;
    }
    at
}

/// A file of the book's that will not move is one another program has open.
fn in_the_way(dir: &Path, error: io::Error) -> StoreError {
    if is_held(&error) {
        StoreError::InUse {
            path: dir.to_owned(),
        }
    } else {
        io_error(&dir.join(Store::DATABASE_FILE))(error)
    }
}

// ---------------------------------------------------------------------------------------
// After a stop
// ---------------------------------------------------------------------------------------

/// The note a book's folder holds while it is taken back to a copy, or moved away. It is locked
/// while that goes on, so a note that can be locked was left by a program that was stopped. No
/// program opens a book with such a note, so that it cannot change meanwhile.
pub(crate) struct Note {
    path: PathBuf,
    file: File,
    goes: Option<Goes>,
}

impl Note {
    pub(crate) fn begin(dir: &Path) -> Result<Self, StoreError> {
        let path = dir.join(NOTE_FILE);
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&path)
            .map_err(io_error(&path))?;
        Self::lock(dir, path, file)
    }

    /// The note a stopped program left, if there is one.
    fn left_behind(dir: &Path) -> Result<Option<Self>, StoreError> {
        let path = dir.join(NOTE_FILE);
        match OpenOptions::new().read(true).write(true).open(&path) {
            Ok(file) => Self::lock(dir, path, file).map(Some),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(io_error(&path)(error)),
        }
    }

    fn lock(dir: &Path, path: PathBuf, mut file: File) -> Result<Self, StoreError> {
        match file.try_lock() {
            Ok(()) => {}
            Err(TryLockError::WouldBlock) => {
                return Err(StoreError::InUse {
                    path: dir.to_owned(),
                });
            }
            // A file system without locks: there the note alone has to do.
            Err(TryLockError::Error(_)) => {}
        }
        let mut text = String::new();
        let _ = file.read_to_string(&mut text);
        Ok(Self {
            path,
            file,
            goes: Self::read(&text),
        })
    }

    /// What the note says, which is data: it is taken only as one of the places this program
    /// gives a name itself.
    fn read(text: &str) -> Option<Goes> {
        let note: Value = serde_json::from_str(text).ok()?;
        if let Some(copy) = note.get("copy").and_then(Value::as_str) {
            return CopyName::parse(copy).map(Goes::AmongCopies);
        }
        let at = note.get("aside").and_then(Value::as_str)?;
        read_moment(at).map(Goes::Aside)
    }

    fn write(&mut self, goes: Goes) -> Result<(), StoreError> {
        let note = match goes {
            Goes::AmongCopies(name) => json!({ "copy": name.to_string() }),
            Goes::Aside(at) => json!({ "aside": moment(at) }),
        };
        (|| {
            self.file.rewind()?;
            self.file.set_len(0)?;
            self.file.write_all(format!("{note}\n").as_bytes())?;
            self.file.sync_all()
        })()
        .map_err(io_error(&self.path))?;
        self.goes = Some(goes);
        Ok(())
    }

    pub(crate) fn end(self) {
        let _ = fs::remove_file(&self.path);
    }
}

/// Whether a book is being taken back to a copy or moved away now, or was when that was stopped.
pub(crate) fn under_way(dir: &Path) -> bool {
    dir.join(NOTE_FILE).exists()
}

/// Finishes going back where it was stopped part way, or undoes it, so that the folder holds one
/// whole book in its place. Refused while another program is still at it.
pub(crate) fn settle(dir: &Path) -> Result<(), StoreError> {
    if let Some(note) = Note::left_behind(dir)? {
        settle_files(dir, note.goes)?;
        note.end();
    }
    Ok(())
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Settled {
    /// The book that was in place is still there.
    Undone,
    /// The copy is in place.
    Finished,
}

/// Goes by what is there. The book's own file moves out before anything else does, so while it
/// is in place nothing has moved; and the copy is brought in whole before anything moves.
fn settle_files(dir: &Path, goes: Option<Goes>) -> Result<Settled, StoreError> {
    let file = dir.join(Store::DATABASE_FILE);
    let incoming = dir.join(INCOMING_FILE);
    let settled = match (file.is_file(), incoming.is_file(), goes) {
        // Out of the way, or on its way there: the copy goes in.
        (false, true, Some(goes)) => {
            move_out(dir, goes, &mut |_| Ok(()))?;
            move_file(&incoming, &file).map_err(io_error(&file))?;
            sync_folder(dir);
            Settled::Finished
        }
        // In place already, with only the note to clear away.
        (true, false, Some(goes)) if is_out(dir, goes) => Settled::Finished,
        // Nothing is in place, and no copy to put there: the old book comes back.
        (false, false, Some(Goes::AmongCopies(name))) => {
            let kept = Copies::of_book(dir).path(name);
            if kept.is_file() {
                move_file(&kept, &file).map_err(io_error(&file))?;
            }
            Settled::Undone
        }
        _ => Settled::Undone,
    };
    remove_if_there(&incoming)?;
    remove_if_there(&dir.join(format!("{INCOMING_FILE}.partial")))?;
    Ok(settled)
}

/// Whether the book that was in place is where the note says it goes.
fn is_out(dir: &Path, goes: Goes) -> bool {
    match goes {
        Goes::AmongCopies(name) => Copies::of_book(dir).path(name).is_file(),
        Goes::Aside(at) => aside(dir, at).is_dir(),
    }
}

// ---------------------------------------------------------------------------------------
// A book made from a copy
// ---------------------------------------------------------------------------------------

/// A document a copy names.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct NamedDocument {
    pub id: String,
    pub title: String,
    pub file_name: String,
    pub hash: String,
}

/// What came of making a book from a copy.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct BroughtBack {
    /// How many of its documents came with it.
    pub documents: usize,
    /// Those that did not: their files are not there, or are not what they were.
    pub missing: Vec<NamedDocument>,
}

/// Makes a book in `to` from a copy, with the documents it names, taken from `originals`. Each is
/// checked against its hash. `went` is told how many are done, of how many.
///
/// The book takes its place last, so one stopped part way is no book yet, and can be begun again.
pub fn book_from_copy(
    copy: &Path,
    originals: &Originals,
    to: &Path,
    went: &mut dyn FnMut(usize, usize),
) -> Result<BroughtBack, StoreError> {
    book_from_copy_in_steps(copy, originals, to, went, &mut |_| Ok(()))
}

fn book_from_copy_in_steps(
    copy: &Path,
    originals: &Originals,
    to: &Path,
    went: &mut dyn FnMut(usize, usize),
    told: Told<'_>,
) -> Result<BroughtBack, StoreError> {
    let file = to.join(Store::DATABASE_FILE);
    if file.exists() {
        return Err(StoreError::AlreadyExists {
            path: to.to_owned(),
        });
    }
    fs::create_dir_all(to).map_err(io_error(to))?;
    let made = (|| {
        bring_in(copy, to, told)?;
        let incoming = to.join(INCOMING_FILE);
        let named = {
            let (conn, _) = open_copy(&incoming)?;
            documents_named(&conn)?
        };
        let kept = Originals::in_book(to);
        let mut brought = BroughtBack::default();
        let all = named.len();
        for (done, document) in named.into_iter().enumerate() {
            went(done, all);
            if kept.bring(originals, &document.hash)? {
                brought.documents += 1;
            } else {
                brought.missing.push(document);
            }
            told("a document is brought")?;
        }
        went(all, all);
        move_file(&incoming, &file).map_err(io_error(&file))?;
        sync_folder(to);
        told("the copy is in place")?;
        Ok(brought)
    })();
    if made.is_err() {
        let _ = fs::remove_file(to.join(INCOMING_FILE));
        let _ = fs::remove_file(to.join(format!("{INCOMING_FILE}.partial")));
    }
    made
}

/// The documents a copy names, whatever its schema. One from before there were documents names
/// none.
fn documents_named(conn: &Connection) -> Result<Vec<NamedDocument>, StoreError> {
    let kept: bool = conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM sqlite_schema WHERE type = 'table' AND name = 'document')",
        [],
        |row| row.get(0),
    )?;
    if !kept {
        return Ok(Vec::new());
    }
    let mut statement =
        conn.prepare("SELECT id, title, file_name, hash FROM document ORDER BY id")?;
    let documents = statement
        .query_map([], |row| {
            Ok(NamedDocument {
                id: row.get(0)?,
                title: row.get(1)?,
                file_name: row.get(2)?,
                hash: row.get(3)?,
            })
        })?
        .collect::<Result<_, _>>()?;
    Ok(documents)
}

// ---------------------------------------------------------------------------------------
// Files
// ---------------------------------------------------------------------------------------

pub(crate) fn io_error(path: &Path) -> impl FnOnce(io::Error) -> StoreError {
    let path = path.to_owned();
    move |source| StoreError::Io { path, source }
}

/// Sees a file's content onto the disk itself.
fn flush(path: &Path) -> Result<(), StoreError> {
    OpenOptions::new()
        .write(true)
        .open(path)
        .and_then(|file| file.sync_all())
        .map_err(io_error(path))
}

pub(crate) fn remove_if_there(path: &Path) -> Result<(), StoreError> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(io_error(path)(error)),
        _ => Ok(()),
    }
}

/// Copies a file, sees the copy onto the disk, and reads it back to be sure that it is the same.
/// Returns the hash of its content.
pub(crate) fn copy_file(from: &Path, to: &Path) -> Result<blake3::Hash, StoreError> {
    let mut source = File::open(from).map_err(io_error(from))?;
    let mut target = File::create(to).map_err(io_error(to))?;
    let mut hasher = blake3::Hasher::new();
    let mut block = vec![0; 1024 * 1024];
    loop {
        let read = source.read(&mut block).map_err(io_error(from))?;
        if read == 0 {
            break;
        }
        hasher.update(&block[..read]);
        target.write_all(&block[..read]).map_err(io_error(to))?;
    }
    target.sync_all().map_err(io_error(to))?;
    drop(target);

    let mut written = blake3::Hasher::new();
    let mut target = File::open(to).map_err(io_error(to))?;
    loop {
        let read = target.read(&mut block).map_err(io_error(to))?;
        if read == 0 {
            break;
        }
        written.update(&block[..read]);
    }
    let hash = hasher.finalize();
    if written.finalize() != hash {
        return Err(io_error(to)(io::Error::other(
            "what was written is not what was read",
        )));
    }
    Ok(hash)
}

/// Moves a file. A program that looks at every new file, such as a virus scanner, may have it
/// open for a moment, so on Windows a refusal is only believed after two seconds.
pub(crate) fn move_file(from: &Path, to: &Path) -> io::Result<()> {
    let mut waits = 20;
    loop {
        match fs::rename(from, to) {
            Err(error) if waits > 0 && is_held(&error) => {
                waits -= 1;
                thread::sleep(Duration::from_millis(100));
            }
            done => return done,
        }
    }
}

/// Whether Windows refused because another program has the file open: access denied, a sharing
/// violation, or a lock.
fn is_held(error: &io::Error) -> bool {
    cfg!(windows) && matches!(error.raw_os_error(), Some(5 | 32 | 33))
}

#[cfg(test)]
pub(crate) mod tests {
    use std::env;
    use std::io::{BufRead, BufReader};
    use std::process::{Child, ChildStdin, Command, Stdio, exit};
    use std::sync::LazyLock;

    use grev_domain::{
        BookId, ChangeSetId, Commodity, CommodityId, CommodityKind, ErrorCode, Scale,
    };
    use uuid::Uuid;

    use super::*;
    use crate::{NewChangeSet, Stamp};

    /// How the other process ends: where it was told to, or with its part played to the end.
    const STOPPED: i32 = 41;
    const DONE: i32 = 42;

    pub(crate) fn at(second: i64) -> Timestamp {
        Timestamp::from_second(1_790_000_000 + second).unwrap()
    }

    fn change(tick: u128, command: &str) -> NewChangeSet {
        NewChangeSet {
            stamp: Stamp {
                id: ChangeSetId::from_uuid(Uuid::from_u128(1_000 + tick)),
                at: at(i64::try_from(tick).unwrap()),
                actor: "tester".into(),
                device_id: "device-a".into(),
            },
            command: command.into(),
            detail: String::new(),
        }
    }

    /// Records one more change in a book: a share called after its number.
    pub(crate) fn add(store: &mut Store, tick: u128) {
        let share = Commodity::new(
            CommodityId::from_uuid(Uuid::from_u128(tick)),
            CommodityKind::Security,
            format!("S{tick}"),
            "A share (made up)",
            Scale::new(0).unwrap(),
        )
        .unwrap();
        store
            .write(&change(tick, "security.create"), |writer| {
                writer.insert_commodity(&share)
            })
            .unwrap();
    }

    fn new_book(dir: &Path, id: u128) -> Store {
        let mut store = Store::create(dir).unwrap();
        let usd = Commodity::new(
            CommodityId::from_uuid(Uuid::from_u128(1)),
            CommodityKind::Currency,
            "USD",
            "US dollar",
            Scale::new(2).unwrap(),
        )
        .unwrap();
        store
            .write(&change(1, "book.create"), |writer| {
                writer.insert_commodity(&usd)?;
                writer.insert_book(
                    BookId::from_uuid(Uuid::from_u128(id)),
                    "Household",
                    usd.id,
                    at(1),
                )
            })
            .unwrap();
        store
    }

    /// The contents of a book in a folder, or of a copy, opened as a book of its own.
    pub(crate) fn digest(dir: &Path) -> String {
        let store = Store::open(dir, at(9_000)).unwrap();
        assert_eq!(store.verify().unwrap(), []);
        store.content_digest().unwrap()
    }

    fn digest_of(copy: &Path) -> String {
        let folder = tempfile::tempdir().unwrap();
        fs::copy(copy, folder.path().join(Store::DATABASE_FILE)).unwrap();
        digest(folder.path())
    }

    /// Every file under a folder, by its path within it, with its content.
    pub(crate) fn files(dir: &Path) -> BTreeMap<String, Vec<u8>> {
        let mut found = BTreeMap::new();
        let mut folders = vec![dir.to_owned()];
        while let Some(folder) = folders.pop() {
            for entry in fs::read_dir(&folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    folders.push(path);
                } else {
                    let name = path.strip_prefix(dir).unwrap().to_string_lossy();
                    found.insert(name.replace('\\', "/"), fs::read(&path).unwrap());
                }
            }
        }
        found
    }

    /// A book taken back in the tests: with a copy of it as it once was, and changes since that
    /// are still in its log, as they are when the power goes.
    pub(crate) struct Household {
        pub(crate) dir: tempfile::TempDir,
        copy: CopyName,
        /// What it held when it was copied, and what it holds now.
        then: String,
        pub(crate) now: String,
    }

    /// The same, as the content of its files by name.
    struct Made {
        content: BTreeMap<String, Vec<u8>>,
        copy: CopyName,
        then: String,
        now: String,
    }

    pub(crate) fn household() -> Household {
        // Made once, and written out anew for every test that takes it apart.
        static MADE: LazyLock<Made> = LazyLock::new(make_household);
        let Made {
            content,
            copy,
            then,
            now,
        } = &*MADE;
        let dir = tempfile::tempdir().unwrap();
        for (name, content) in content {
            let path = dir.path().join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, content).unwrap();
        }
        Household {
            dir,
            copy: *copy,
            then: then.clone(),
            now: now.clone(),
        }
    }

    fn make_household() -> Made {
        let work = tempfile::tempdir().unwrap();
        let mut store = new_book(work.path(), 7);
        add(&mut store, 2);
        let then = store.content_digest().unwrap();
        let copy = make_copy(work.path(), at(10), CopyReason::Daily).unwrap();
        // Closed and opened again, so that its log holds only what comes now.
        drop(store);
        let mut store = Store::open(work.path(), at(11)).unwrap();
        add(&mut store, 3);
        add(&mut store, 4);
        let now = store.content_digest().unwrap();
        // Read from under it while it is open, so with its log.
        let content = files(work.path());
        assert!(
            !content["book.db-wal"].is_empty(),
            "the log holds the last changes"
        );
        Made {
            content,
            copy: copy.name,
            then,
            now,
        }
    }

    // -----------------------------------------------------------------------------------
    // Another process, which is stopped
    // -----------------------------------------------------------------------------------

    /// The other process's part in the tests below. What it is to do comes in its environment;
    /// run as a test like the others, it has nothing to do.
    #[test]
    fn the_part_another_process_plays() {
        let Ok(part) = env::var("GREV_TEST_PART") else {
            return;
        };
        let given = |name: &str| PathBuf::from(env::var_os(name).unwrap());
        let (dir, from) = (given("GREV_TEST_DIR"), given("GREV_TEST_FROM"));
        let stop: usize = env::var("GREV_TEST_STOP").unwrap().parse().unwrap();
        let waits = env::var_os("GREV_TEST_WAITS").is_some();
        let mut steps = 0;
        let mut told = |step: &'static str| {
            steps += 1;
            if steps == stop {
                println!("after: {step}");
                if waits {
                    // Until the test lets go of it, or ends.
                    let _ = io::stdin().read_line(&mut String::new());
                } else {
                    // At once: nothing is closed or tidied away, as when a program is killed.
                    exit(STOPPED);
                }
            }
            Ok(())
        };
        match part.as_str() {
            "copy" => {
                make(
                    &connect(&dir).unwrap(),
                    &dir,
                    at(100),
                    CopyReason::Asked,
                    &mut told,
                )
                .unwrap();
            }
            "go back" => {
                let copies = Copies::of_book(&dir).look().unwrap();
                let earliest = copies.last().unwrap().name;
                go_back_in_steps(&dir, earliest, at(100), &mut told).unwrap();
            }
            "bring back" => {
                let copies = Copies::of_book(&from);
                let latest = copies.path(copies.look().unwrap()[0].name);
                let originals = Originals::in_book(&from);
                book_from_copy_in_steps(&latest, &originals, &dir, &mut |_, _| (), &mut told)
                    .unwrap();
            }
            "move" => {
                crate::moving::tests::move_in_steps(&from, &dir, &mut told).unwrap();
            }
            "hold" => {
                let _store = Store::open(&dir, at(100)).unwrap();
                told("it is open").unwrap();
            }
            other => panic!("no part is called {other}"),
        }
        exit(DONE);
    }

    fn other_process(part: &str, dir: &Path, from: &Path, stop: usize) -> Command {
        let mut command = Command::new(env::current_exe().unwrap());
        command
            .args([
                "copies::tests::the_part_another_process_plays",
                "--exact",
                "--nocapture",
            ])
            .env("GREV_TEST_PART", part)
            .env("GREV_TEST_DIR", dir)
            .env("GREV_TEST_FROM", from)
            .env("GREV_TEST_STOP", stop.to_string());
        command
    }

    /// Has another process play a part and end after its `stop`th step. The step's name, or
    /// nothing where the part has no more.
    pub(crate) fn stopped(part: &str, dir: &Path, from: &Path, stop: usize) -> Option<String> {
        let output = other_process(part, dir, from, stop).output().unwrap();
        let said = String::from_utf8_lossy(&output.stdout).into_owned();
        match output.status.code() {
            Some(STOPPED) => Some(
                said.lines()
                    .find_map(|line| line.split_once("after: "))
                    .expect("it says where it stopped")
                    .1
                    .to_owned(),
            ),
            Some(DONE) => None,
            other => panic!(
                "{part} ended with {other:?}\n{said}\n{}",
                String::from_utf8_lossy(&output.stderr)
            ),
        }
    }

    /// Another process that plays a part up to its `stop`th step and stays there.
    pub(crate) struct Waiting {
        child: Child,
        stdin: Option<ChildStdin>,
        pub(crate) step: String,
    }

    pub(crate) fn waiting(part: &str, dir: &Path, from: &Path, stop: usize) -> Option<Waiting> {
        let mut child = other_process(part, dir, from, stop)
            .env("GREV_TEST_WAITS", "yes")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let stdin = child.stdin.take();
        let said = BufReader::new(child.stdout.take().unwrap());
        let step = said
            .lines()
            .map_while(Result::ok)
            .find_map(|line| Some(line.split_once("after: ")?.1.to_owned()));
        match step {
            Some(step) => Some(Waiting { child, stdin, step }),
            None => {
                assert_eq!(child.wait().unwrap().code(), Some(DONE));
                None
            }
        }
    }

    impl Waiting {
        /// Lets it go on, to the end of its part.
        pub(crate) fn go_on(mut self) {
            drop(self.stdin.take());
            assert_eq!(self.child.wait().unwrap().code(), Some(DONE));
        }
    }

    // -----------------------------------------------------------------------------------
    // The tests
    // -----------------------------------------------------------------------------------

    #[test]
    fn a_name_says_when_and_why_and_nothing_else_is_taken_for_one() {
        for reason in CopyReason::ALL {
            let name = CopyName::new(at(5), reason);
            assert_eq!(CopyName::parse(&name.to_string()), Some(name));
            assert_eq!(CopyName::of_file(&name.file_name()), Some(name));
        }
        let name = CopyName::new(
            "2026-12-25T14:03:22.75Z".parse().unwrap(),
            CopyReason::Daily,
        );
        assert_eq!(name.file_name(), "2026-12-25T14-03-22Z-daily.db");
        for other in [
            "book.db",
            "2026-12-25T14-03-22Z-daily.db.bak",
            "2026-12-25T14-03-22Z-weekly.db",
            "2026-12-25T14:03:22Z-daily.db",
            "2026-12-25 14-03-22Z-daily.db",
            "2026-13-25T14-03-22Z-daily.db",
            "2026-12-25T14-03-22Z-daily (1).db",
            "2026-12-25T14-03-22.5Z-daily.db",
            "copy of 2026-12-25T14-03-22Z-daily.db",
            "2026-12-25T14-03-22Z-daily.DB",
        ] {
            assert_eq!(CopyName::of_file(other), None, "{other}");
        }
    }

    #[test]
    fn a_copy_stopped_after_any_step_leaves_the_book_whole_and_only_whole_copies() {
        let mut steps = Vec::new();
        loop {
            let book = household();
            let dir = book.dir.path();
            let Some(step) = stopped("copy", dir, dir, steps.len() + 1) else {
                break;
            };
            let copies = Copies::of_book(dir).list().unwrap();
            for copy in &copies {
                let holds = digest_of(&Copies::of_book(dir).path(copy.name));
                let expected = if copy.name == book.copy {
                    &book.then
                } else {
                    &book.now
                };
                assert_eq!(&holds, expected, "after {step}");
                assert!(copy.facts.is_some(), "after {step}");
            }
            assert_eq!(digest(dir), book.now, "after {step}");
            // The next copy is made as if nothing had happened, and what the stopped one left is
            // cleared away once it is a day old.
            make_copy(dir, at(200), CopyReason::Asked).unwrap();
            let years_on = Timestamp::from_second(4_000_000_000).unwrap();
            Copies::of_book(dir).clear_unfinished(years_on);
            let left = files(&dir.join(COPIES_DIR));
            assert!(
                !left.keys().any(|name| name.ends_with(".partial")),
                "{step}"
            );
            steps.push(step);
        }
        assert_eq!(
            steps,
            [
                "the folder is made",
                "the copy is written",
                "the copy is checked",
                "the copy has its name",
                "the copy is listed",
            ]
        );
    }

    #[test]
    fn going_back_stopped_after_any_step_leaves_the_old_book_or_the_new_one_whole() {
        let (mut steps, mut undone) = (Vec::new(), 0);
        loop {
            let book = household();
            let dir = book.dir.path();
            let Some(step) = stopped("go back", dir, dir, steps.len() + 1) else {
                break;
            };
            // Opened again, it is the one or the other, with nothing left over.
            let holds = digest(dir);
            assert!([&book.then, &book.now].contains(&&holds), "after {step}");
            let left = files(dir);
            for name in [NOTE_FILE, INCOMING_FILE, "book.db.incoming.partial"] {
                assert!(!left.contains_key(name), "after {step}: {name}");
            }
            // The copy is where it was, and where the book went back, the book that was in place
            // is among the copies.
            let copies = Copies::of_book(dir);
            assert_eq!(digest_of(&copies.path(book.copy)), book.then);
            let before = copies
                .list()
                .unwrap()
                .into_iter()
                .find(|copy| copy.name.reason == CopyReason::GoingBack);
            if holds == book.then {
                let before = before.expect("the book before is kept");
                assert_eq!(digest_of(&copies.path(before.name)), book.now, "{step}");
            } else {
                assert_eq!(before, None, "after {step}");
                undone += 1;
            }
            steps.push(step);
        }
        assert_eq!(
            steps,
            [
                "the note is made",
                "the copy is written into the folder",
                "the copy is checked in the folder",
                "the book's log is folded in",
                "the note says where the book goes",
                "the book is out of the way",
                "the copy is in place",
                "the note is gone",
            ]
        );
        assert_eq!(undone, 5, "until the old book moves, it stays");
    }

    /// Writes over a part of a file with nonsense.
    fn ruin(path: &Path, part: std::ops::Range<usize>) {
        let mut content = fs::read(path).unwrap();
        let part = part.start..part.end.min(content.len());
        content[part].fill(0x5A);
        fs::write(path, content).unwrap();
    }

    /// The book's file and its log, by name. The index of the log is left out, as SQLite writes
    /// that anew whenever it opens a book.
    fn book_and_log(dir: &Path, within: &str) -> Vec<Option<Vec<u8>>> {
        ["book.db", "book.db-wal"]
            .iter()
            .map(|name| fs::read(dir.join(within).join(name)).ok())
            .collect()
    }

    /// Damages a book so that nothing in it can be read, or so that it still opens and its log
    /// is sound, but most of its pages are gone.
    pub(crate) fn damage_book(dir: &Path, beyond_reading: bool) {
        let file = dir.join("book.db");
        if beyond_reading {
            ruin(&file, 0..4096);
            ruin(&dir.join("book.db-wal"), 0..512);
        } else {
            ruin(&file, 4096..usize::MAX);
        }
    }

    #[test]
    fn a_damaged_book_and_its_log_go_aside_together_wherever_going_back_is_stopped() {
        for beyond_reading in [true, false] {
            let mut steps = Vec::new();
            loop {
                let book = household();
                let dir = book.dir.path();
                damage_book(dir, beyond_reading);
                let old = book_and_log(dir, "");
                let Some(step) = stopped("go back", dir, dir, steps.len() + 1) else {
                    break;
                };
                settle(dir).unwrap();
                let kept = format!("{ASIDE}{}", moment(at(100)));
                if dir.join(&kept).exists() {
                    assert_eq!(book_and_log(dir, &kept), old, "after {step}");
                    assert_eq!(digest(dir), book.then, "after {step}");
                    assert!(!dir.join(&kept).join(INCOMING_FILE).exists());
                } else {
                    assert_eq!(book_and_log(dir, ""), old, "after {step}");
                }
                steps.push(step);
            }
            let once = |step: &str| steps.iter().filter(|done| *done == step).count();
            assert_eq!(once("the damaged file is out of the way"), 1);
            assert_eq!(once("a file beside the damaged one is out of the way"), 2);
            assert_eq!(steps.last().unwrap(), "the note is gone");
        }
    }

    #[test]
    fn a_book_that_cannot_be_read_says_that_it_is_damaged_and_is_left_as_it_is() {
        let book = household();
        let dir = book.dir.path();
        damage_book(dir, true);
        let old = book_and_log(dir, "");
        for _ in 0..2 {
            let error = Store::open(dir, at(9_000)).map(drop).unwrap_err();
            assert_eq!(error.code(), "book.damaged", "{error}");
            assert_eq!(error.hindrance(), "damaged");
        }
        assert_eq!(book_and_log(dir, ""), old);
        // Its copies can be listed all the same, and it goes back to one.
        assert_eq!(Copies::of_book(dir).list().unwrap().len(), 1);
        let before = go_back(dir, book.copy, at(100)).unwrap();
        let BookBefore::Aside(kept) = before else {
            panic!("a damaged book is no copy: {before:?}");
        };
        assert_eq!(book_and_log(&kept, ""), old);
        assert_eq!(digest(dir), book.then);
    }

    #[test]
    fn a_book_that_has_gone_comes_back_from_a_copy_in_its_folder() {
        let book = household();
        let dir = book.dir.path();
        for name in ["book.db", "book.db-wal", "book.db-shm"] {
            fs::remove_file(dir.join(name)).unwrap();
        }
        let before = go_back(dir, book.copy, at(100)).unwrap();
        assert_eq!(before, BookBefore::Nothing);
        assert_eq!(digest(dir), book.then);
    }

    /// What a full disk gives, whichever step it is met at.
    pub(crate) fn full(path: &Path) -> StoreError {
        io_error(path)(io::Error::from(io::ErrorKind::StorageFull))
    }

    #[test]
    fn a_disk_that_is_full_at_any_step_costs_no_book_and_leaves_no_half_copy() {
        // Making a copy.
        for stop in 1..=5 {
            let book = household();
            let dir = book.dir.path();
            let mut steps = 0;
            let error = make(
                &connect(dir).unwrap(),
                dir,
                at(100),
                CopyReason::Asked,
                &mut |_| {
                    steps += 1;
                    if steps == stop {
                        Err(full(dir))
                    } else {
                        Ok(())
                    }
                },
            )
            .unwrap_err();
            assert_eq!((error.code(), error.hindrance()), ("backup.failed", "full"));
            let copies = Copies::of_book(dir);
            for copy in copies.list().unwrap() {
                let first = copy.name == book.copy;
                let held = if first { &book.then } else { &book.now };
                assert_eq!(&digest_of(&copies.path(copy.name)), held, "step {stop}");
            }
            let left = files(&dir.join(COPIES_DIR));
            assert!(
                !left.keys().any(|name| name.ends_with(".partial")),
                "{stop}"
            );
            assert_eq!(digest(dir), book.now);
        }
        // Going back. From the moment the old book moves, it is seen through.
        for stop in 1..=7 {
            let book = household();
            let dir = book.dir.path();
            let mut steps = 0;
            let went = go_back_in_steps(dir, book.copy, at(100), &mut |_| {
                steps += 1;
                if steps == stop {
                    Err(full(dir))
                } else {
                    Ok(())
                }
            });
            match went {
                Err(error) => {
                    assert!(stop <= 5, "step {stop}: {error}");
                    assert_eq!(error.hindrance(), "full");
                    assert_eq!(digest(dir), book.now, "step {stop}");
                }
                Ok(before) => {
                    assert!(stop > 5, "step {stop}");
                    let BookBefore::Copy(before) = before else {
                        panic!("the book before is a copy: {before:?}");
                    };
                    let kept = Copies::of_book(dir).path(before.name);
                    assert_eq!(digest_of(&kept), book.now, "step {stop}");
                    assert_eq!(digest(dir), book.then, "step {stop}");
                }
            }
            for name in [NOTE_FILE, INCOMING_FILE, "book.db.incoming.partial"] {
                assert!(!dir.join(name).exists(), "step {stop}: {name}");
            }
        }
    }

    #[test]
    fn a_book_brought_back_is_no_book_until_it_is_whole_and_can_be_begun_again() {
        let place = household();
        let from = place.dir.path();
        // Two documents beside the copies, neither of which this book names.
        Originals::in_book(from)
            .keep(&crate::hash_of(b"GIF89a"), "image/gif", b"GIF89a")
            .unwrap();
        let mut stops = 0;
        loop {
            let folder = tempfile::tempdir().unwrap();
            let to = folder.path().join("Household");
            let Some(step) = stopped("bring back", &to, from, stops + 1) else {
                break;
            };
            stops += 1;
            if step != "the copy is in place" {
                assert!(!to.join(Store::DATABASE_FILE).exists(), "after {step}");
                let copy = Copies::of_book(from).path(place.copy);
                let originals = Originals::in_book(from);
                book_from_copy(&copy, &originals, &to, &mut |_, _| ()).unwrap();
            }
            assert_eq!(digest(&to), place.then, "after {step}");
            assert!(!to.join(INCOMING_FILE).exists());
        }
        assert_eq!(stops, 3);
    }

    #[test]
    fn a_book_another_program_has_open_is_not_taken_back() {
        let book = household();
        let dir = book.dir.path();
        let other = waiting("hold", dir, dir, 1).unwrap();

        let refused = go_back(dir, book.copy, at(100)).unwrap_err();
        assert!(matches!(refused, StoreError::InUse { .. }), "{refused}");
        // It can be read and copied beside the other all the while, and nothing has changed.
        assert_eq!(digest(dir), book.now);
        make_copy(dir, at(101), CopyReason::Asked).unwrap();
        assert!(!under_way(dir) && !dir.join(INCOMING_FILE).exists());

        other.go_on();
        go_back(dir, book.copy, at(102)).unwrap();
        assert_eq!(digest(dir), book.then);
    }

    #[test]
    fn a_book_another_program_is_taking_back_does_not_open_until_it_is_done() {
        let mut stop = 0;
        loop {
            stop += 1;
            let book = household();
            let dir = book.dir.path();
            let Some(other) = waiting("go back", dir, dir, stop) else {
                break;
            };
            let step = other.step.clone();
            if step == "the note is gone" {
                assert_eq!(digest(dir), book.then);
            } else {
                for refused in [
                    Store::open(dir, at(9_000)).map(drop),
                    make_copy(dir, at(300), CopyReason::Asked).map(drop),
                    go_back(dir, book.copy, at(300)).map(drop),
                ] {
                    let refused = refused.expect_err(&step);
                    assert!(matches!(refused, StoreError::InUse { .. }), "{refused}");
                }
            }
            other.go_on();
            assert_eq!(digest(dir), book.then, "after waiting at {step}");
        }
        assert_eq!(stop, 9);
    }

    /// The same on a disk that is full in earnest. `GREV_SMALL_DISK` names a folder on one that
    /// has only a few megabytes, which this fills to the last byte. Without it, nothing is done.
    #[test]
    fn a_disk_that_is_really_full_costs_nothing_either() {
        let Some(disk) = env::var_os("GREV_SMALL_DISK") else {
            return;
        };
        let folder = tempfile::tempdir_in(disk).unwrap();
        let filler = folder.path().join("filler");
        // Writes until nothing more fits, and then gives back so many bytes.
        let fill = |give_back: u64| {
            let mut file = File::create(&filler).unwrap();
            // Asked of the file itself: a write that fails may have been half done.
            let written = |file: &File| file.metadata().unwrap().len();
            for size in [64 * 1024, 4096, 512, 1] {
                while file
                    .write_all(&vec![0x5A; size])
                    .and_then(|()| file.sync_all())
                    .is_ok()
                {
                    assert!(written(&file) < 64 << 20, "that is no small disk");
                }
            }
            let length = written(&file).saturating_sub(give_back);
            file.set_len(length).unwrap();
        };
        let book = household();
        let dir = book.dir.path();
        let conn = connect(dir).unwrap();
        let mut told = |_: &'static str| Ok(());
        let small = Copies::in_folder(&folder.path().join("backups"));
        let at_home = Copies::of_book(dir);
        let first = at_home.list().unwrap().remove(0);
        // Some network folders have no locks, and SQLite writes nothing there. A copy that is
        // made elsewhere can still be brought to one.
        let trial = Copies::in_folder(&folder.path().join("trial"));
        let locks = trial.make(&conn, at(99), CopyReason::Asked, &mut told);
        let has_locks = match locks {
            Ok(_) => true,
            Err(error) => {
                assert_eq!(error.hindrance(), "in_use", "{error}");
                println!("this disk has no locks: only bringing a copy there is tried");
                false
            }
        };
        fs::remove_dir_all(trial.folder()).unwrap();

        // With nothing left at all, and with room for a half and for nearly all of it.
        for give_back in [0, first.size / 2, first.size - 4096] {
            fill(give_back);
            let mut errors = vec![small.bring(&at_home, &first).unwrap_err()];
            if has_locks {
                let made = small.make(&conn, at(100), CopyReason::Asked, &mut told);
                errors.push(made.unwrap_err());
            }
            for error in errors {
                assert_eq!(error.hindrance(), "full", "{give_back}: {error}");
            }
            assert_eq!(files(folder.path()).len(), 1, "only the filler is there");
            fs::remove_file(&filler).unwrap();
        }
        // As soon as there is room, both are made as if nothing had been.
        small.bring(&at_home, &first).unwrap();
        assert_eq!(digest_of(&small.path(first.name)), book.then);
        assert_eq!(small.look().unwrap(), [first]);
        if has_locks {
            let made = small.make(&conn, at(100), CopyReason::Asked, &mut told);
            assert_eq!(digest_of(&small.path(made.unwrap().name)), book.now);
        }
        drop(conn);
        assert_eq!(digest(dir), book.now);
    }

    #[test]
    fn a_file_is_opened_by_its_name_whatever_is_in_it() {
        let folder = tempfile::tempdir().unwrap();
        // All of these mean something in an address.
        let dir = folder.path().join("100% new #1 Übung & more");
        drop(new_book(&dir, 7));
        let copy = make_copy(&dir, at(10), CopyReason::Asked).unwrap();
        let copies = Copies::of_book(&dir);
        fs::remove_file(copies.folder().join(LIST_FILE)).unwrap();
        assert_eq!(copies.list().unwrap(), [copy]);
    }

    #[test]
    fn a_note_that_says_something_else_moves_nothing() {
        for text in [
            "",
            "not a note",
            "{}",
            r#"{ "copy": "../../elsewhere" }"#,
            r#"{ "aside": "C:/Windows" }"#,
        ] {
            assert_eq!(Note::read(text), None, "{text}");
            let book = household();
            fs::write(book.dir.path().join(NOTE_FILE), text).unwrap();
            assert_eq!(digest(book.dir.path()), book.now);
            assert!(!under_way(book.dir.path()));
        }
    }
}
