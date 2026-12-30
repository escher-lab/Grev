//! Reading documents in the background, with a stand-in for the reading helper: the queue, what
//! the screens are told and can ask, reading again, files with nothing to read, and a helper
//! that cannot be locked in, so that nothing is read.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, mpsc};
use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use grev_app::api::{
    AddDocuments, AddedDocuments, Command, CommandResult, ConfirmAction, ConfirmDocument,
    ConfirmedFields, DocumentFile, DocumentIds, DocumentKind, DocumentOrigin, DocumentState,
    DocumentsQuery, EnterDraft, PageSource, ReadingProgress, ReadingStatus, ReviewStatus,
};
use grev_app::{App, AppError, Environment, Identity, NewBook};
use grev_docs::helper::{ReadFiles, Refusal, Request};
use grev_docs::invoice::{Invoice, InvoiceSyntax, Party, Payment};
use grev_docs::reading::{
    Area, Line, PageText, Picture, PictureFormat, Reading, TextSource, Word, codes,
};
use grev_domain::ErrorCode;
use jiff::Timestamp;
use uuid::Uuid;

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

fn book() -> App {
    let new = NewBook {
        name: "Household".into(),
        currency: "EUR".into(),
        chart: Some("household".to_owned()),
    };
    let identity = Identity {
        device_id: "device-a".into(),
        actor: "tester".into(),
    };
    App::in_memory(&new, identity, Box::<TestEnvironment>::default()).unwrap()
}

/// A stand-in for the reading helper: a PDF reads as one page saying who it is from, a
/// picture whose bytes end "FAIL" cannot be read, and XML is an e-invoice.
struct Stand {
    read: std::sync::Arc<AtomicU64>,
}

impl ReadFiles for Stand {
    fn read(
        &mut self,
        request: &Request,
        bytes: &[u8],
    ) -> Result<(Reading, Vec<Vec<u8>>), Refusal> {
        self.read.fetch_add(1, Ordering::Relaxed);
        if bytes.ends_with(b"FAIL") {
            return Err(Refusal::new(codes::UNREADABLE, Some("made to fail".into())));
        }
        if request.media_type == "application/xml" {
            let invoice = Invoice {
                syntax: InvoiceSyntax::Ubl,
                profile: None,
                credit_note: false,
                number: Some("F-2026-0315".into()),
                issued_on: Some("2026-10-15".into()),
                due_on: None,
                currency: Some("EUR".into()),
                seller: Party {
                    name: Some("Jardins Rousseau SARL".into()),
                    vat_id: None,
                    country: Some("FR".into()),
                    ..Party::default()
                },
                buyer: Party::default(),
                net: Some("180.00".into()),
                tax: Some("36.00".into()),
                gross: Some("216.00".into()),
                due: Some("216.00".into()),
                taxes: Vec::new(),
                payment: Payment::default(),
                lines: Vec::new(),
                ..Invoice::default()
            };
            let reading = Reading {
                pages: Vec::new(),
                page_count: 0,
                engine: None,
                invoice: Some(invoice),
                pictures: Vec::new(),
            };
            return Ok((reading, Vec::new()));
        }
        let line = |text: &str, y: f32| Line {
            text: text.into(),
            area: Area {
                x: 0.1,
                y,
                width: 0.5,
                height: 0.02,
            },
            words: vec![Word {
                text: text.into(),
                area: Area::default(),
                confidence: Some(0.98),
            }],
        };
        let reading = Reading {
            pages: vec![PageText {
                width: 595.0,
                height: 842.0,
                source: if request.media_type == "application/pdf" {
                    TextSource::Embedded
                } else {
                    TextSource::Recognised
                },
                lines: vec![line("Corner Grocer", 0.05), line("Total 84.12", 0.4)],
            }],
            page_count: 1,
            engine: (request.media_type != "application/pdf").then(|| "Stand-in OCR".into()),
            invoice: None,
            pictures: vec![
                Picture {
                    page: Some(0),
                    format: PictureFormat::Png,
                    width: 1400,
                    height: 1981,
                },
                Picture {
                    page: None,
                    format: PictureFormat::Jpeg,
                    width: 170,
                    height: 240,
                },
            ],
        };
        Ok((reading, vec![b"page".to_vec(), b"thumb".to_vec()]))
    }
}

/// A stand-in for a helper that can be locked in only for as many files as are `left`.
#[derive(Clone, Default)]
struct Unlocked {
    left: Arc<AtomicU64>,
    read: Arc<AtomicU64>,
}

impl ReadFiles for Unlocked {
    fn check(&mut self) -> Result<(), Refusal> {
        if self.left.load(Ordering::Relaxed) > 0 {
            return Ok(());
        }
        let why = "made to refuse";
        Err(Refusal::new(codes::NOT_LOCKED, Some(why.into())))
    }

    fn read(
        &mut self,
        request: &Request,
        bytes: &[u8],
    ) -> Result<(Reading, Vec<Vec<u8>>), Refusal> {
        self.check()?;
        self.left.fetch_sub(1, Ordering::Relaxed);
        let read = Arc::clone(&self.read);
        Stand { read }.read(request, bytes)
    }
}

/// Starts reading with a stand-in, and gives a way to wait for each document read.
fn start_with(app: &mut App, reader: impl ReadFiles + 'static) -> mpsc::Receiver<String> {
    let (told, hear) = mpsc::channel();
    app.start_reading(
        Box::new(reader),
        Box::new(move |news| {
            let _ = told.send(news.hash().to_owned());
        }),
    )
    .unwrap();
    hear
}

fn start(app: &mut App) -> (mpsc::Receiver<String>, Arc<AtomicU64>) {
    let read = Arc::new(AtomicU64::new(0));
    let hear = start_with(
        app,
        Stand {
            read: Arc::clone(&read),
        },
    );
    (hear, read)
}

/// Waits until it turns out that no document can be read, or that they can be after all.
fn wait_for_turn(hear: &mpsc::Receiver<String>) {
    let told = hear.recv_timeout(Duration::from_secs(10));
    assert_eq!(told.as_deref(), Ok(""), "no document was read");
}

fn wait_for(hear: &mpsc::Receiver<String>, count: usize) {
    for _ in 0..count {
        hear.recv_timeout(Duration::from_secs(10))
            .expect("a document to be read");
    }
}

fn add(app: &mut App, files: &[(&str, &[u8])]) -> AddedDocuments {
    let outcome = app
        .dispatch(Command::AddDocuments(AddDocuments {
            files: files
                .iter()
                .map(|(name, bytes)| DocumentFile {
                    file_name: (*name).into(),
                    content: STANDARD.encode(bytes),
                })
                .collect(),
            origin: DocumentOrigin::Added,
            kind: None,
            link: None,
        }))
        .unwrap();
    match outcome.result {
        CommandResult::DocumentsAdded(added) => added,
        other => panic!("{other:?}"),
    }
}

fn statuses(app: &App) -> Vec<(String, ReadingStatus)> {
    app.documents_view(&DocumentsQuery {
        filter: String::new(),
        state: None,
        kind: None,
        offset: 0,
        limit: 100,
        locale: None,
        review: None,
    })
    .unwrap()
    .rows
    .into_iter()
    .map(|row| (row.file_name, row.reading))
    .collect()
}

const PDF: &[u8] = b"%PDF-1.4\n% made up\n";
const PNG: &[u8] = b"\x89PNG\r\n\x1a\nFAIL";
const OFX: &[u8] = b"OFXHEADER:100\nDATA:OFXSGML\n<OFX></OFX>";

#[test]
fn documents_added_are_read_in_the_background_and_the_screens_are_told() {
    let mut app = book();
    let (hear, _) = start(&mut app);
    let added = add(&mut app, &[("receipt.pdf", PDF)]);
    wait_for(&hear, 1);

    assert_eq!(
        statuses(&app),
        [("receipt.pdf".to_owned(), ReadingStatus::Read)]
    );
    let view = app.document_view(&added.added[0]).unwrap();
    let reading = view.reading;
    assert_eq!(reading.status, ReadingStatus::Read);
    assert_eq!(reading.text, "Corner Grocer\nTotal 84.12\n");
    assert_eq!(reading.page_count, 1);
    assert_eq!(reading.pages[0].source, PageSource::Text);
    assert!(reading.pages[0].picture && reading.thumbnail);
    assert_eq!(reading.engine, None);

    let page = app.document_page(&added.added[0], 1).unwrap();
    assert_eq!(
        page.picture.as_deref(),
        Some(format!("data:image/png;base64,{}", STANDARD.encode(b"page")).as_str())
    );
    assert_eq!((page.width, page.height), (1400, 1981));
    assert_eq!(page.lines[1].text, "Total 84.12");
    assert_eq!((page.lines[1].x, page.lines[1].y), (1000, 4000));
    assert_eq!(
        app.document_page(&added.added[0], 2).unwrap_err().code(),
        "document.page_not_found"
    );
    let thumbnail = app.document_thumbnail(&added.added[0]).unwrap();
    assert!(
        thumbnail
            .picture
            .unwrap()
            .starts_with("data:image/jpeg;base64,")
    );
    assert_eq!(app.documents_view(&all()).unwrap().reading.waiting, 0);
}

fn all() -> DocumentsQuery {
    DocumentsQuery {
        filter: String::new(),
        state: None,
        kind: None,
        offset: 0,
        limit: 100,
        locale: None,
        review: None,
    }
}

#[test]
fn a_file_that_cannot_be_read_says_why_and_can_be_read_again() {
    let mut app = book();
    let (hear, read) = start(&mut app);
    let added = add(&mut app, &[("photo.png", PNG)]);
    wait_for(&hear, 1);

    let reading = app.document_view(&added.added[0]).unwrap().reading;
    assert_eq!(reading.status, ReadingStatus::Failed);
    assert_eq!(reading.code.as_deref(), Some(codes::UNREADABLE));

    // Reading again changes nothing in the book, so there is nothing to undo.
    let outcome = app
        .dispatch(Command::ReadAgain(DocumentIds {
            ids: added.added.clone(),
        }))
        .unwrap();
    assert!(outcome.change_set.is_none());
    assert!(
        matches!(outcome.result, CommandResult::ReadingAgain(ref counted) if counted.count == 1)
    );
    wait_for(&hear, 1);
    assert_eq!(read.load(Ordering::Relaxed), 2);
}

#[test]
fn files_with_nothing_to_read_are_not_queued() {
    let mut app = book();
    let (hear, read) = start(&mut app);
    add(
        &mut app,
        &[("statement.ofx", OFX), ("invoice.xml", b"<Invoice/>")],
    );
    wait_for(&hear, 1);
    assert_eq!(read.load(Ordering::Relaxed), 1);
    let mut found = statuses(&app);
    found.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(
        found,
        [
            ("invoice.xml".to_owned(), ReadingStatus::Read),
            ("statement.ofx".to_owned(), ReadingStatus::NothingToRead),
        ]
    );
}

#[test]
fn documents_not_yet_read_are_queued_when_reading_starts() {
    let mut app = book();
    let added = add(&mut app, &[("receipt.pdf", PDF)]);
    // Nothing is reading yet.
    assert_eq!(
        app.document_view(&added.added[0]).unwrap().reading.status,
        ReadingStatus::NotRead
    );
    assert!(!app.documents_view(&all()).unwrap().reading.on);

    let (hear, read) = start(&mut app);
    wait_for(&hear, 1);
    assert_eq!(statuses(&app)[0].1, ReadingStatus::Read);
    assert!(app.documents_view(&all()).unwrap().reading.on);

    // A document read already is not read again when reading starts once more.
    let (_hear, _) = start(&mut app);
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(read.load(Ordering::Relaxed), 1);
}

#[test]
fn reading_now_is_done_before_it_returns() {
    let mut app = book();
    let added = add(&mut app, &[("receipt.pdf", PDF), ("photo.png", PNG)]);
    let read = Arc::new(AtomicU64::new(0));
    app.read_now(
        &mut Stand {
            read: Arc::clone(&read),
        },
        &added.added,
    )
    .unwrap();
    assert_eq!(read.load(Ordering::Relaxed), 2);
    let mut found = statuses(&app);
    found.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(
        found,
        [
            ("photo.png".to_owned(), ReadingStatus::Failed),
            ("receipt.pdf".to_owned(), ReadingStatus::Read),
        ]
    );
}

/// What the screens hear of reading where the helper cannot be locked in.
fn off() -> ReadingProgress {
    ReadingProgress {
        on: false,
        waiting: 0,
        why_not: Some("made to refuse".into()),
    }
}

#[test]
fn where_nothing_can_be_read_documents_are_kept_and_filled_in_by_hand() {
    let mut app = book();
    let helper = Unlocked::default();
    let hear = start_with(&mut app, helper.clone());
    let added = add(&mut app, &[("receipt.pdf", PDF)]);
    wait_for_turn(&hear);

    let id = &added.added[0];
    let list = app.documents_view(&all()).unwrap();
    assert_eq!(list.reading, off());
    assert_eq!(list.rows[0].reading, ReadingStatus::NotRead);
    assert_eq!(list.rows[0].review, Some(ReviewStatus::NeedsDetails));
    let view = app.document_view(id).unwrap();
    assert!(view.original_present);
    assert_eq!(view.reading.code.as_deref(), Some(codes::NOT_LOCKED));

    let outcome = app
        .dispatch(Command::ConfirmDocument(ConfirmDocument {
            id: id.clone(),
            fields: ConfirmedFields {
                kind: DocumentKind::Receipt,
                issued_on: Some("2026-12-01".into()),
                due_on: None,
                supplier: "Corner Grocer".into(),
                number: None,
                currency: None,
                total: Some("84.12".into()),
                tax: None,
            },
            action: ConfirmAction::Enter(EnterDraft {
                date: "2026-12-01".into(),
                description: "Corner Grocer".into(),
                amount: "84.12".into(),
                paid_from: "Assets:Checking".into(),
                other: "Expenses:Groceries".into(),
                incoming: false,
            }),
        }))
        .unwrap();
    assert!(matches!(
        outcome.result,
        CommandResult::DocumentConfirmed(confirmed) if confirmed.transaction.is_some()
    ));
    let view = app.document_view(id).unwrap();
    assert_eq!(view.state, DocumentState::Filed);
    assert_eq!(view.total.as_deref(), Some("84.12"));
    assert_eq!(helper.read.load(Ordering::Relaxed), 0);
}

#[test]
fn whether_anything_can_be_read_is_known_with_nothing_to_read() {
    let mut app = book();
    let hear = start_with(&mut app, Unlocked::default());
    // It is tried when somebody first asks.
    assert!(app.documents_view(&all()).unwrap().reading.on);
    wait_for_turn(&hear);
    assert_eq!(app.documents_view(&all()).unwrap().reading, off());
}

#[test]
fn documents_that_wait_for_the_lock_are_read_once_there_is_one() {
    let mut app = book();
    let helper = Unlocked::default();
    // It holds for the first of two documents, and not for the second.
    helper.left.store(1, Ordering::Relaxed);
    let files: [(&str, &[u8]); 2] = [("receipt.pdf", PDF), ("invoice.xml", b"<Invoice/>")];
    add(&mut app, &files);
    let hear = start_with(&mut app, helper.clone());
    wait_for(&hear, 1);
    wait_for_turn(&hear);
    let mut found: Vec<ReadingStatus> = statuses(&app).into_iter().map(|row| row.1).collect();
    found.sort_by_key(|status| *status == ReadingStatus::NotRead);
    assert_eq!(found, [ReadingStatus::Read, ReadingStatus::NotRead]);

    // A new document has it tried again, and the one that waited is read first.
    helper.left.store(9, Ordering::Relaxed);
    add(&mut app, &[("photo.pdf", b"%PDF-1.4\n% another\n")]);
    wait_for_turn(&hear);
    wait_for(&hear, 2);
    assert!(
        statuses(&app)
            .iter()
            .all(|(_, status)| *status == ReadingStatus::Read)
    );
    let reading = app.documents_view(&all()).unwrap().reading;
    assert_eq!((reading.on, reading.why_not), (true, None));
    assert_eq!(helper.read.load(Ordering::Relaxed), 3);
}

#[test]
fn what_was_read_before_is_kept_where_it_cannot_be_read_again() {
    let mut app = book();
    let added = add(&mut app, &[("receipt.pdf", PDF)]);
    let read = Arc::new(AtomicU64::new(0));
    app.read_now(&mut Stand { read }, &added.added).unwrap();
    let helper = Unlocked::default();
    let hear = start_with(&mut app, helper.clone());
    assert!(app.documents_view(&all()).unwrap().reading.on);
    wait_for_turn(&hear);

    let again = Command::ReadAgain(DocumentIds { ids: added.added });
    let refused = app.dispatch(again.clone()).unwrap_err();
    assert_eq!(refused.code(), "reader.not_locked");
    assert_eq!(refused.report().details["why"], "made to refuse");
    assert_eq!(statuses(&app)[0].1, ReadingStatus::Read);

    // Asking has it tried once more, so that it can be done as soon as there is a lock.
    helper.left.store(9, Ordering::Relaxed);
    let mut tries = 0;
    while app.dispatch(again.clone()).is_err() {
        tries += 1;
        assert!(tries < 1000, "it is never tried again");
        std::thread::sleep(Duration::from_millis(10));
    }
    wait_for_turn(&hear);
    wait_for(&hear, 1);
    assert_eq!(helper.read.load(Ordering::Relaxed), 1);
    assert_eq!(statuses(&app)[0].1, ReadingStatus::Read);
}

#[test]
fn reading_now_says_when_nothing_can_be_read() {
    let mut app = book();
    let added = add(&mut app, &[("receipt.pdf", PDF), ("statement.ofx", OFX)]);
    let refused = app
        .read_now(&mut Unlocked::default(), &added.added)
        .unwrap_err();
    assert_eq!(
        refused.to_string(),
        "no document can be read, as the reading helper cannot be locked in: made to refuse"
    );
    // That says nothing about the document, so it is not kept as unreadable.
    let found = statuses(&app);
    assert!(found.contains(&("receipt.pdf".to_owned(), ReadingStatus::NotRead)));
    // With nothing to read, there is nothing to refuse.
    let statement = &added.added[1..];
    assert!(app.read_now(&mut Unlocked::default(), statement).is_ok());
}

#[test]
fn a_document_not_read_yet_has_pages_with_nothing_on_them() {
    let mut app = book();
    let added = add(&mut app, &[("receipt.pdf", PDF)]);
    let page = app.document_page(&added.added[0], 1).unwrap();
    assert_eq!(page.picture, None);
    assert!(page.lines.is_empty());
    assert_eq!(
        app.document_thumbnail(&added.added[0]).unwrap().picture,
        None
    );
}

#[test]
fn an_unknown_document_has_no_page_or_thumbnail() {
    let app = book();
    let missing = "00000000-0000-0000-0000-000000000001";
    assert!(matches!(
        app.document_page(missing, 1),
        Err(AppError::DocumentNotFound { .. })
    ));
    assert!(matches!(
        app.document_thumbnail(missing),
        Err(AppError::DocumentNotFound { .. })
    ));
}
