//! The work as a whole, with a made-up writer in place of the printer: what is left when it is
//! stopped or fails anywhere, and that it tells of one moment. What the files say is tried beside
//! the printer that writes them.

use std::cell::Cell as Shared;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use grev_domain::ErrorCode;
use grev_store::{Cell, Store};
use jiff::Timestamp;
use jiff::tz::TimeZone;
use uuid::Uuid;

use super::*;
use crate::api::{
    AddDocuments, Command, DocumentFile, DocumentOrigin, NewSplit, PostTransaction, PrintedReport,
};
use crate::app::NewBook;
use crate::environment::Environment;
use crate::print::PrintFailure;

#[derive(Default)]
struct TestEnvironment {
    ticks: AtomicU64,
}

impl Environment for TestEnvironment {
    fn now(&self) -> Timestamp {
        let tick = self.ticks.fetch_add(1, Ordering::Relaxed) + 1;
        Timestamp::from_second(1_800_000_000 + tick as i64).unwrap()
    }

    fn new_uuid(&self) -> Uuid {
        Uuid::from_u128(u128::from(self.ticks.fetch_add(1, Ordering::Relaxed) + 1))
    }
}

/// Where the made-up writer finds the disk full.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum FullAt {
    Nowhere,
    Printer,
    Begin,
    Row,
    End,
    Finish,
}

/// Writes down how many rows each list has.
struct MadeUp {
    full_at: FullAt,
    heard: Mutex<Vec<(String, u64)>>,
}

impl MadeUp {
    fn new(full_at: FullAt) -> Self {
        Self {
            full_at,
            heard: Mutex::default(),
        }
    }

    fn rows(&self, list: &str) -> Option<u64> {
        let heard = self.heard.lock().unwrap();
        heard
            .iter()
            .find(|(title, _)| title == list)
            .map(|(_, rows)| *rows)
    }
}

impl PrintReports for MadeUp {
    fn print(
        &self,
        _report: &PrintedReport,
        _format: crate::api::FileFormat,
    ) -> Result<Vec<u8>, PrintFailure> {
        unreachable!("no report is printed here")
    }

    fn lists(&self, place: &Path) -> io::Result<Box<dyn WriteLists>> {
        assert!(place.is_dir());
        let writer = Writer {
            full_at: self.full_at,
            title: String::new(),
            rows: 0,
        };
        writer.goes_on(FullAt::Printer)?;
        self.heard.lock().unwrap().clear();
        Ok(Box::new(Heard {
            writer,
            // The trait has no room for a borrow, and the test wants to know.
            told: place.join("heard.txt"),
        }))
    }
}

struct Writer {
    full_at: FullAt,
    title: String,
    rows: u64,
}

impl Writer {
    fn goes_on(&self, at: FullAt) -> io::Result<()> {
        if self.full_at == at {
            Err(io::ErrorKind::StorageFull.into())
        } else {
            Ok(())
        }
    }
}

struct Heard {
    writer: Writer,
    told: PathBuf,
}

impl WriteLists for Heard {
    fn begin(&mut self, list: &ListHead<'_>, csv: &mut dyn Write) -> io::Result<()> {
        self.writer.goes_on(FullAt::Begin)?;
        self.writer.title = list.title.to_owned();
        self.writer.rows = 0;
        csv.write_all(b"made up\r\n")
    }

    fn row(&mut self, cells: &[Cell<'_>], csv: &mut dyn Write) -> io::Result<()> {
        assert!(!cells.is_empty());
        self.writer.goes_on(FullAt::Row)?;
        self.writer.rows += 1;
        csv.write_all(b"a row\r\n")
    }

    fn end(&mut self) -> io::Result<ListFacts> {
        self.writer.goes_on(FullAt::End)?;
        let mut told = fs::read_to_string(&self.told).unwrap_or_default();
        told.push_str(&format!("{}={}\n", self.writer.title, self.writer.rows));
        fs::write(&self.told, told)?;
        Ok(ListFacts {
            in_workbook: true,
            ..ListFacts::default()
        })
    }

    fn finish(self: Box<Self>, about: &AboutLists, to: &mut (dyn Write + Send)) -> io::Result<()> {
        to.write_all(about.title.as_bytes())?;
        self.writer.goes_on(FullAt::Finish)
    }
}

/// A household's book with a transaction and two documents, and a place beside it.
struct Home {
    work: tempfile::TempDir,
    app: App,
}

impl Home {
    fn new() -> Self {
        let work = tempfile::tempdir().unwrap();
        fs::create_dir(work.path().join("out")).unwrap();
        let app = App::create_with(
            &work.path().join("Household"),
            &NewBook {
                name: "Household".into(),
                currency: "USD".into(),
                chart: Some("household".to_owned()),
            },
            identity(),
            Box::<TestEnvironment>::default(),
        )
        .unwrap();
        let mut home = Self { work, app };
        home.shop("First");
        for name in ["one.pdf", "two.pdf"] {
            home.add(name);
        }
        home
    }

    fn dir(&self) -> PathBuf {
        self.work.path().join("Household")
    }

    fn out(&self) -> PathBuf {
        self.work.path().join("out")
    }

    fn left(&self) -> usize {
        fs::read_dir(self.out()).unwrap().count()
    }

    fn shop(&mut self, what: &str) {
        let split = |account: &str, quantity: &str| NewSplit {
            id: None,
            account: account.into(),
            quantity: quantity.into(),
            value: None,
            memo: None,
            action: None,
        };
        self.app
            .dispatch(Command::PostTransaction(PostTransaction {
                contact: None,
                date: "2026-12-20".into(),
                description: what.into(),
                number: None,
                currency: None,
                notes: None,
                splits: vec![
                    split("Expenses:Groceries", "5.00"),
                    split("Assets:Checking", "-5.00"),
                ],
            }))
            .unwrap();
    }

    fn add(&mut self, name: &str) {
        use base64::Engine;
        let content = format!("%PDF-1.4\n% A made-up receipt: {name}\n");
        self.app
            .dispatch(Command::AddDocuments(AddDocuments {
                files: vec![DocumentFile {
                    file_name: name.into(),
                    content: base64::engine::general_purpose::STANDARD.encode(content),
                }],
                origin: DocumentOrigin::Dropped,
                kind: None,
                link: None,
            }))
            .unwrap();
    }

    /// Takes everything out into `into`, telling `told` of each step.
    fn take_out(
        &self,
        export: &Export,
        printer: &MadeUp,
        into: &Path,
        told: Told<'_>,
    ) -> Result<Option<ExportedView>, AppError> {
        take_out(&self.dir(), export, printer, into, told)
    }
}

fn identity() -> Identity {
    Identity {
        device_id: "device-a".into(),
        actor: "tester".into(),
    }
}

fn take_out(
    book: &Path,
    export: &Export,
    printer: &MadeUp,
    into: &Path,
    told: Told<'_>,
) -> Result<Option<ExportedView>, AppError> {
    let wanted = TakeOut {
        book,
        identity: &identity(),
        printer,
        into,
        now: &Moment {
            at: "2026-12-27T12:00:00Z".parse().unwrap(),
            zone: TimeZone::UTC,
        },
    };
    let taken = export.run_in_steps(&wanted, &mut |_, _| {}, told)?;
    if let Some(taken) = &taken {
        let told = fs::read_to_string(Path::new(&taken.folder).join("heard.txt")).unwrap();
        *printer.heard.lock().unwrap() = told
            .lines()
            .map(|line| {
                let (title, rows) = line.split_once('=').unwrap();
                (title.to_owned(), rows.parse().unwrap())
            })
            .collect();
    }
    Ok(taken)
}

fn full(path: &Path) -> AppError {
    at(path)(io::ErrorKind::StorageFull.into())
}

/// What a failure says, by its code, its reason and the folder it names.
fn said(error: &AppError) -> (&'static str, String, String) {
    let mut details = error.report().details;
    let mut take = |name: &str| details.remove(name).unwrap_or_default();
    (error.code(), take("reason"), take("folder"))
}

const STEPS: [&str; 6] = ["begin", "lists", "ledger", "workbook", "documents", "note"];

#[test]
fn stopped_or_failing_after_any_step_it_leaves_nothing_and_the_book_as_it_was() {
    let home = Home::new();
    let before = home.app.content_digest().unwrap();
    let printer = MadeUp::new(FullAt::Nowhere);
    let out = home.out();

    let mut met = Vec::new();
    let whole = home
        .take_out(&Export::default(), &printer, &out, &mut |step| {
            met.push(step);
            Ok(())
        })
        .unwrap()
        .unwrap();
    assert_eq!(met, STEPS);
    assert_eq!((whole.transactions, whole.documents), (1, 2));
    assert_eq!((whole.missing, whole.damaged), (0, 0));
    assert_eq!(home.left(), 1);
    fs::remove_dir_all(&whole.folder).unwrap();

    for at in STEPS {
        let export = Export::default();
        let stopped = home.take_out(&export, &printer, &out, &mut |step| {
            if step == at {
                export.stop();
            }
            Ok(())
        });
        assert_eq!(stopped.unwrap(), None, "stopped after {at}");
        assert_eq!(home.left(), 0, "stopped after {at}");

        let failed = home
            .take_out(&Export::default(), &printer, &out, &mut |step| {
                if step == at { Err(full(&out)) } else { Ok(()) }
            })
            .unwrap_err();
        let place = out.display().to_string();
        assert_eq!(said(&failed), ("export.failed", "full".to_owned(), place));
        assert_eq!(home.left(), 0, "failed after {at}");
    }
    assert_eq!(home.app.content_digest().unwrap(), before);
}

#[test]
fn a_writer_without_room_ends_it_wherever_that_is() {
    let home = Home::new();
    for at in [
        FullAt::Printer,
        FullAt::Begin,
        FullAt::Row,
        FullAt::End,
        FullAt::Finish,
    ] {
        let failed = home
            .take_out(
                &Export::default(),
                &MadeUp::new(at),
                &home.out(),
                &mut |_| Ok(()),
            )
            .unwrap_err();
        assert_eq!(said(&failed).1, "full", "{at:?}");
        assert_eq!(home.left(), 0, "{at:?}");
    }
}

/// Somebody goes on with the book meanwhile. Every file has it as it was at the beginning.
#[test]
fn it_tells_of_one_moment_while_the_book_goes_on() {
    let mut home = Home::new();
    let (dir, out) = (home.dir(), home.out());
    let printer = MadeUp::new(FullAt::Nowhere);
    let taken = take_out(&dir, &Export::default(), &printer, &out, &mut |step| {
        home.shop(&format!("Later, after {step}"));
        if step == "begin" {
            home.add("three.pdf");
        }
        Ok(())
    })
    .unwrap()
    .unwrap();
    assert_eq!((taken.transactions, taken.documents), (1, 2));
    assert_eq!(printer.rows("Transactions"), Some(1));
    assert_eq!(printer.rows("Splits"), Some(2));
    assert_eq!(printer.rows("Documents"), Some(2));
    // Lists with nothing in them are left out.
    assert_eq!(printer.rows("Invoices and bills"), None);
    let folder = Path::new(&taken.folder);
    let ledger = fs::read_to_string(folder.join(LEDGER_FILE)).unwrap();
    assert!(ledger.contains("First") && !ledger.contains("Later"));
    let note = fs::read_to_string(folder.join(NOTE_FILE)).unwrap();
    assert!(note.contains("Lists with nothing in them are left out: "));
    assert_eq!(home.app.book_view().unwrap().transaction_count, 7);
    // Reading beside the app did not hold on to the book.
    assert!(home.app.verify_view().unwrap().healthy);
    let digest = home.app.content_digest().unwrap();
    assert_eq!(
        Store::open_to_read(&dir).unwrap().content_digest().unwrap(),
        digest
    );
}

#[test]
fn it_goes_into_no_folder_of_the_books_and_says_so_when_there_is_none() {
    let home = Home::new();
    let printer = MadeUp::new(FullAt::Nowhere);
    let reason = |into: &Path| {
        let failed = home
            .take_out(&Export::default(), &printer, into, &mut |_| Ok(()))
            .unwrap_err();
        said(&failed).1
    };
    assert_eq!(reason(&home.dir()), "inside");
    let within = home.dir().join("mine");
    fs::create_dir(&within).unwrap();
    assert_eq!(reason(&within), "inside");
    assert_eq!(reason(&home.out().join("gone")), "missing");
    // A file is no folder.
    let file = home.out().join("a file");
    fs::write(&file, "words").unwrap();
    assert!(!reason(&file).is_empty());
    assert_eq!(home.left(), 1);
}

/// A name that somebody has already is left to them, also when it is taken while the work goes on.
#[test]
fn nothing_that_is_there_already_is_written_over() {
    let home = Home::new();
    let printer = MadeUp::new(FullAt::Nowhere);
    let out = home.out();
    let theirs = out.join("Household export 2026-12-27");
    let taken = Shared::new(false);
    let made = home
        .take_out(&Export::default(), &printer, &out, &mut |step| {
            if step == "note" {
                fs::create_dir(&theirs).unwrap();
                fs::write(theirs.join("mine.txt"), "mine").unwrap();
                taken.set(true);
            }
            Ok(())
        })
        .unwrap()
        .unwrap();
    assert!(taken.get());
    assert_eq!(
        Path::new(&made.folder),
        out.join("Household export 2026-12-27 2")
    );
    assert_eq!(fs::read_to_string(theirs.join("mine.txt")).unwrap(), "mine");
    assert_eq!(fs::read_dir(theirs).unwrap().count(), 1);
}
