//! Reading documents in the background, with a stand-in for the reading helper: the queue, what
//! the screens are told and can ask, reading again, and files with nothing to read.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use grev_app::api::{
    AddDocuments, AddedDocuments, Command, CommandResult, DocumentFile, DocumentIds,
    DocumentOrigin, DocumentsQuery, PageSource, ReadingStatus,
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

/// Starts reading with the stand-in, and gives a way to wait for each document read.
fn start(app: &mut App) -> (mpsc::Receiver<String>, std::sync::Arc<AtomicU64>) {
    let (told, hear) = mpsc::channel();
    let read = std::sync::Arc::new(AtomicU64::new(0));
    app.start_reading(
        Box::new(Stand {
            read: std::sync::Arc::clone(&read),
        }),
        Box::new(move |hash: &str| {
            let _ = told.send(hash.to_owned());
        }),
    )
    .unwrap();
    (hear, read)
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
    let read = std::sync::Arc::new(AtomicU64::new(0));
    app.read_now(
        &mut Stand {
            read: std::sync::Arc::clone(&read),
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
