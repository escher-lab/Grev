//! Taking everything out of a book, for other programs and for reading without this one: its lists as
//! a workbook and as CSV files, its ledger as plain text, its documents, and a note on all of it.
//!
//! The book is read beside the app, which stays in use. It is only ever read, and all at one moment,
//! so that what one file says of it agrees with every other. What is made goes into a new folder,
//! which gets its name once everything is in it: if the work is stopped, or fails, nothing is left.
//!
//! Words in a book can come from a stranger's paper. They are data in every file here: none of them
//! chooses where a file goes, and none becomes a line of its own in the ledger file.

mod documents;
mod ledger;
mod lists;
mod note;

use std::fs::{self, File};
use std::io::{self, BufWriter, Write};
use std::path::Path;
use std::sync::Arc;

use grev_store::{NewFolder, Originals, StoreError, Taken};

use self::documents::Documents;
use self::note::Facts;
use crate::api::ExportedView;
use crate::app::App;
use crate::backups::Moment;
use crate::environment::Identity;
use crate::error::AppError;
use crate::place::is_inside;
use crate::print::PrintReports;
use crate::settings::{folder_name, folder_names};
use crate::work::Work;

pub use lists::{AboutList, AboutLists, ListFacts, ListHead, WriteLists};

const LISTS_DIR: &str = "lists";
const DOCUMENTS_DIR: &str = "documents";
const LEDGER_FILE: &str = "ledger.journal";
const NOTE_FILE: &str = "Read me.txt";

/// The most letters that a book's name or a supplier's has in the name of a file. With a folder
/// around it, a file's whole path stays short enough for programs that cannot take a long one.
const MOST_LETTERS: usize = 60;

// How long each part takes beside the others, as measured on books of 100,000 transactions: about a
// microsecond for each of these.
const ROW: u64 = 6;
const LEDGER_TRANSACTION: u64 = 3;
const SAVED_ROW: u64 = 1;
const DOCUMENT: u64 = 3_000;
const DOCUMENT_KILOBYTE: u64 = 2;

/// What is to be taken out, and by what.
pub struct TakeOut<'a> {
    /// The folder the book is in.
    pub book: &'a Path,
    pub identity: &'a Identity,
    /// What writes the lists.
    pub printer: &'a dyn PrintReports,
    /// The folder that the new one is made in.
    pub into: &'a Path,
    pub now: &'a Moment,
}

/// One taking out of everything in a book, which can be ended from another thread.
#[derive(Default)]
pub struct Export {
    pub(crate) work: Arc<Work>,
}

/// Hears of each step that is done, by its name, and can fail it.
type Told<'a> = &'a mut dyn FnMut(&'static str) -> Result<(), AppError>;

impl Export {
    /// Ends the work soon, wherever it is.
    pub fn stop(&self) {
        self.work.stop();
    }

    /// Ends the work, and returns once nothing is left of it.
    pub fn stop_and_wait(&self) {
        self.work.stop_and_wait();
    }

    /// Takes everything out, into a new folder. `went` hears how much of the work is done, and of how
    /// much. None if it was stopped: then there is no folder.
    pub fn run(
        &self,
        wanted: &TakeOut<'_>,
        went: &mut (dyn FnMut(u32, u32) + Send),
    ) -> Result<Option<ExportedView>, AppError> {
        self.run_in_steps(wanted, went, &mut |_| Ok(()))
    }

    fn run_in_steps(
        &self,
        wanted: &TakeOut<'_>,
        went: &mut (dyn FnMut(u32, u32) + Send),
        told: Told<'_>,
    ) -> Result<Option<ExportedView>, AppError> {
        let failed = |reason| AppError::ExportFailed {
            folder: wanted.into.display().to_string(),
            reason,
        };
        if is_inside(wanted.into, wanted.book) {
            return Err(failed("inside"));
        }
        match self.work.run(|| self.take_out(wanted, went, told)) {
            Ok(taken) => Ok(Some(taken)),
            Err(AppError::Stopped) => Ok(None),
            Err(error) => Err(failed(error.hindrance())),
        }
    }

    fn take_out(
        &self,
        wanted: &TakeOut<'_>,
        went: &mut (dyn FnMut(u32, u32) + Send),
        told: Told<'_>,
    ) -> Result<ExportedView, AppError> {
        let app = App::beside(wanted.book, wanted.identity.clone())?;
        self.work.reads(&app)?;
        let book = app.book_name()?;
        let transactions = app.store.read().transaction_count()?;
        let transactions = u64::try_from(transactions).unwrap_or_default();
        let documents = Documents::of(&app, &wanted.now.zone)?;
        let lengths = lists::lengths(&app, &documents)?;
        let rows: u64 = lengths.iter().sum();
        let mut way = Way {
            work: &self.work,
            tell: went,
            done: 0,
            part: 0,
            all: rows * ROW
                + transactions * LEDGER_TRANSACTION
                + rows * SAVED_ROW
                + documents.kilobytes() * DOCUMENT_KILOBYTE
                + documents.len() as u64 * DOCUMENT
                + 1,
        };

        let name = shortened(&folder_name(&book));
        let called = format!("{name} export {}", wanted.now.today());
        let folder = NewFolder::begin(wanted.into, &called)?;
        let place = folder.path().to_owned();
        told("begin")?;

        let mut writer = wanted.printer.lists(&place).map_err(at(&place))?;
        way.next(rows * ROW);
        let written = lists::write(
            &app,
            &documents,
            &lengths,
            &place.join(LISTS_DIR),
            writer.as_mut(),
            &mut |more| way.on(more * ROW),
        )?;
        told("lists")?;
        way.next(transactions * LEDGER_TRANSACTION);
        let ledger = new_file(&place.join(LEDGER_FILE), |file| {
            ledger::write(&app, &documents, file, &mut |more| {
                way.on(more * LEDGER_TRANSACTION)
            })
        })?;
        told("ledger")?;
        // From here on only files are read. Holding on to the book would keep its log growing.
        self.work.has_read();
        drop(app);

        let workbook = format!("{name}.xlsx");
        let mut facts = Facts {
            book: &book,
            now: wanted.now,
            workbook: &workbook,
            lists: &written,
            ledger: &ledger,
            documents: documents::Facts::default(),
        };
        way.next(rows * SAVED_ROW);
        let to = place.join(&workbook);
        new_file(&to, |file| {
            let about = facts.about_lists();
            let mut file = Saving {
                file,
                way: &mut way,
                bytes: 0,
            };
            writer.finish(&about, &mut file).map_err(at(&to))
        })?;
        told("workbook")?;

        let taken = take_documents(
            wanted.book,
            &documents,
            &place.join(DOCUMENTS_DIR),
            &mut way,
        )?;
        facts.documents = taken;
        told("documents")?;

        new_file(&place.join(NOTE_FILE), |file| {
            file.write_all(facts.note().as_bytes())
                .map_err(at(&place.join(NOTE_FILE)))
        })?;
        told("note")?;

        self.work.go_on()?;
        let made = folder.finish(folder_names(&called))?;
        let all = way.all;
        (way.tell)(count(all), count(all));
        Ok(ExportedView {
            folder: made.display().to_string(),
            at: wanted.now.at.to_string(),
            transactions: count(transactions),
            documents: count(facts.documents.taken),
            missing: count(facts.documents.missing.len() as u64),
            damaged: count(facts.documents.damaged.len() as u64),
        })
    }
}

/// Copies the documents' files, each under the name it has outside the book.
fn take_documents(
    book: &Path,
    documents: &Documents,
    folder: &Path,
    way: &mut Way<'_>,
) -> Result<documents::Facts, AppError> {
    let mut facts = documents::Facts::default();
    let originals = Originals::in_book(book);
    for document in documents.each() {
        let row = &document.row;
        way.next(DOCUMENT + document.kilobytes() * DOCUMENT_KILOBYTE);
        way.on(0)?;
        let taken = match &document.file {
            Some(file) => {
                if facts.taken == 0 {
                    fs::create_dir_all(folder).map_err(at(folder))?;
                }
                originals.take_out(&row.hash, &row.media_type, &folder.join(file))?
            }
            None => Taken::Missing,
        };
        match taken {
            Taken::Missing => facts.missing.push(document.words()),
            Taken::Damaged => {
                facts.taken += 1;
                facts.damaged.extend(document.file.clone());
            }
            Taken::Whole => facts.taken += 1,
        }
    }
    Ok(facts)
}

/// How far the work has got.
struct Way<'a> {
    work: &'a Work,
    tell: &'a mut (dyn FnMut(u32, u32) + Send),
    done: u64,
    /// Where the part that is under way ends.
    part: u64,
    all: u64,
}

impl Way<'_> {
    /// The part under way is done, and the next one is so long.
    fn next(&mut self, long: u64) {
        self.done = self.part;
        self.part += long;
    }

    /// So much more of the part is done. Fails once the work is to end.
    fn on(&mut self, more: u64) -> Result<(), AppError> {
        self.work.go_on()?;
        self.done = (self.done + more).min(self.part);
        (self.tell)(count(self.done), count(self.all));
        Ok(())
    }
}

/// The workbook's file while it is saved, which is done in one go. It says how far that has got, and
/// ends it when the work is to end.
struct Saving<'a, 'w, W> {
    file: W,
    way: &'a mut Way<'w>,
    bytes: u64,
}

/// About how many bytes of a workbook a row of a list makes.
const SAVED_ROW_BYTES: u64 = 50;

impl<W: Write> Write for Saving<'_, '_, W> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let written = self.file.write(bytes)?;
        self.bytes += written as u64;
        let rows = self.bytes / SAVED_ROW_BYTES;
        self.bytes %= SAVED_ROW_BYTES;
        self.way
            .on(rows * SAVED_ROW)
            .map_err(|stopped| io::Error::other(stopped.to_string()))?;
        Ok(written)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}

/// Makes a new file, has `fill` write it, and sees it onto the disk.
fn new_file<T>(
    path: &Path,
    fill: impl FnOnce(&mut BufWriter<File>) -> Result<T, AppError>,
) -> Result<T, AppError> {
    let mut file = BufWriter::with_capacity(1 << 16, File::create_new(path).map_err(at(path))?);
    let filled = fill(&mut file)?;
    file.flush()
        .and_then(|()| file.get_ref().sync_all())
        .map_err(at(path))?;
    Ok(filled)
}

/// What went wrong with a file or folder, as an error of the engine's.
fn at(path: &Path) -> impl Fn(io::Error) -> AppError {
    let path = path.to_owned();
    move |source| {
        let path = path.clone();
        StoreError::Io { path, source }.into()
    }
}

/// A name with no more letters than a file's name may take from it.
fn shortened(name: &str) -> String {
    let short: String = name.chars().take(MOST_LETTERS).collect();
    short.trim_end_matches(['.', ' ']).to_owned()
}

fn count(value: u64) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests;
