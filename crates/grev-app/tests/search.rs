//! Finding documents by what they say, and transactions by whether they have one.

use std::sync::atomic::{AtomicU64, Ordering};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use grev_app::api::{
    AddDocuments, Command, CommandResult, DocumentFile, DocumentIds, DocumentKind, DocumentLink,
    DocumentOrigin, DocumentTargetRef, DocumentsQuery, EditDocument, NewSplit, PostTransaction,
    RegisterQuery, TargetId,
};
use grev_app::{App, Environment, Identity, NewBook};
use grev_docs::helper::{ReadFiles, Refusal, Request};
use grev_docs::reading::{Area, Line, PageText, Reading, TextSource, Word};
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
        currency: "USD".into(),
        chart: Some("household".to_owned()),
    };
    let identity = Identity {
        device_id: "device-a".into(),
        actor: "tester".into(),
    };
    App::in_memory(&new, identity, Box::<TestEnvironment>::default()).unwrap()
}

/// A stand-in for the reading helper: a PDF's text is its lines after the first, each a line on
/// one page.
struct Stand;

impl ReadFiles for Stand {
    fn read(
        &mut self,
        _request: &Request,
        bytes: &[u8],
    ) -> Result<(Reading, Vec<Vec<u8>>), Refusal> {
        let text = String::from_utf8_lossy(bytes);
        let lines = text
            .lines()
            .skip(1)
            .enumerate()
            .map(|(at, row)| Line {
                text: row.into(),
                area: Area {
                    x: 0.1,
                    y: 0.05 + at as f32 * 0.03,
                    width: 0.6,
                    height: 0.02,
                },
                words: row
                    .split_whitespace()
                    .map(|word| Word {
                        text: word.into(),
                        area: Area::default(),
                        confidence: None,
                    })
                    .collect(),
            })
            .collect();
        let reading = Reading {
            pages: vec![PageText {
                width: 595.0,
                height: 842.0,
                source: TextSource::Embedded,
                lines,
            }],
            page_count: 1,
            engine: None,
            invoice: None,
            pictures: Vec::new(),
        };
        Ok((reading, Vec::new()))
    }
}

/// Adds a made-up PDF with these lines of text, reads it, and gives its id.
fn add_pdf(app: &mut App, name: &str, text: &str) -> String {
    let outcome = app
        .dispatch(Command::AddDocuments(AddDocuments {
            files: vec![DocumentFile {
                file_name: name.into(),
                content: STANDARD.encode(format!("%PDF-1.4\n{text}")),
            }],
            origin: DocumentOrigin::Dropped,
            kind: None,
            link: None,
        }))
        .unwrap();
    let CommandResult::DocumentsAdded(added) = outcome.result else {
        panic!("expected documents added");
    };
    let id = added.added[0].clone();
    app.read_now(&mut Stand, std::slice::from_ref(&id)).unwrap();
    id
}

fn found(app: &App, filter: &str) -> Vec<String> {
    let mut titles: Vec<String> = app
        .documents_view(&DocumentsQuery {
            filter: filter.into(),
            state: None,
            kind: None,
            offset: 0,
            limit: 100,
            locale: Some("en-US".into()),
            review: None,
        })
        .unwrap()
        .rows
        .into_iter()
        .map(|row| row.file_name)
        .collect();
    titles.sort();
    titles
}

fn ignored(app: &App, filter: &str) -> Vec<String> {
    app.documents_view(&DocumentsQuery {
        filter: filter.into(),
        state: None,
        kind: None,
        offset: 0,
        limit: 100,
        locale: None,
        review: None,
    })
    .unwrap()
    .ignored
}

fn post(app: &mut App, description: &str, amount: &str) -> String {
    let split = |account: &str, quantity: String| NewSplit {
        id: None,
        account: account.into(),
        quantity,
        value: None,
        memo: None,
        action: None,
    };
    let outcome = app
        .dispatch(Command::PostTransaction(PostTransaction {
            contact: None,
            date: "2026-11-16".into(),
            description: description.into(),
            number: None,
            currency: None,
            notes: None,
            splits: vec![
                split("Expenses:Groceries", amount.into()),
                split("Assets:Checking", format!("-{amount}")),
            ],
        }))
        .unwrap();
    let CommandResult::TransactionPosted(created) = outcome.result else {
        panic!("expected a posting");
    };
    created.id
}

fn the_grocer_and_the_garage(app: &mut App) -> (String, String) {
    let grocer = add_pdf(
        app,
        "scan-0001.pdf",
        "CORNER GROCER\nOat milk 2.40\nSourdough loaf 4.10\nTotal 6.50\n16/11/2026",
    );
    let garage = add_pdf(
        app,
        "scan-0002.pdf",
        "Hillside Garage Ltd\nInvoice No. HG-2207\nMOT test and brake pads\nAmount due 212.00\nDate 2026-10-02",
    );
    (grocer, garage)
}

#[test]
fn documents_are_found_by_the_words_read_from_them() {
    let mut app = book();
    the_grocer_and_the_garage(&mut app);

    assert_eq!(found(&app, "sourdough"), ["scan-0001.pdf"]);
    // A word is found from its start, and case does not matter.
    assert_eq!(found(&app, "SOURD"), ["scan-0001.pdf"]);
    assert_eq!(found(&app, "brake"), ["scan-0002.pdf"]);
    // Every word must be found, in the record or in the text read.
    assert_eq!(found(&app, "oat milk"), ["scan-0001.pdf"]);
    assert!(found(&app, "oat brake").is_empty());
    assert_eq!(found(&app, "scan oat"), ["scan-0001.pdf"]);
    // A phrase is found whole.
    assert_eq!(found(&app, "\"brake pads\""), ["scan-0002.pdf"]);
    assert!(found(&app, "\"pads brake\"").is_empty());
    // A word inside another is not found in the text read.
    assert!(found(&app, "ough").is_empty());
}

#[test]
fn the_terms_for_documents_look_at_what_reading_found_until_a_person_says() {
    let mut app = book();
    let (grocer, garage) = the_grocer_and_the_garage(&mut app);

    // Waiting to be reviewed, each is known by what reading found in it.
    assert_eq!(found(&app, "supplier:grocer"), ["scan-0001.pdf"]);
    assert_eq!(found(&app, "amount>100"), ["scan-0002.pdf"]);
    assert_eq!(found(&app, "from:2026-11"), ["scan-0001.pdf"]);
    assert_eq!(found(&app, "kind:invoice"), ["scan-0002.pdf"]);
    // The choice of kind beside the filter looks at the same.
    let invoices = app
        .documents_view(&DocumentsQuery {
            filter: String::new(),
            state: None,
            kind: Some(DocumentKind::Invoice),
            offset: 0,
            limit: 100,
            locale: Some("en-US".into()),
            review: None,
        })
        .unwrap();
    assert_eq!(invoices.rows.len(), 1);
    assert_eq!(invoices.rows[0].kind, DocumentKind::Invoice);
    assert_eq!(found(&app, "state:waiting").len(), 2);
    assert_eq!(found(&app, "linked:no").len(), 2);

    // What a person says comes first.
    app.dispatch(Command::EditDocument(EditDocument {
        id: grocer.clone(),
        kind: DocumentKind::Receipt,
        title: "Weekly shop".into(),
        issued_on: Some("2026-11-16".into()),
        due_on: None,
        supplier: "The Corner Shop".into(),
        number: None,
        currency: None,
        total: Some("6.50".into()),
        tax: None,
        notes: String::new(),
    }))
    .unwrap();
    assert!(found(&app, "supplier:grocer").is_empty());
    assert_eq!(found(&app, "supplier:\"corner shop\""), ["scan-0001.pdf"]);
    assert_eq!(found(&app, "weekly"), ["scan-0001.pdf"]);

    let shop = post(&mut app, "Weekly shop", "6.50");
    app.dispatch(Command::LinkDocument(DocumentLink {
        document: grocer.clone(),
        target: DocumentTargetRef::Transaction(TargetId { id: shop }),
    }))
    .unwrap();
    assert_eq!(found(&app, "linked:yes"), ["scan-0001.pdf"]);
    assert_eq!(found(&app, "state:filed"), ["scan-0001.pdf"]);
    app.dispatch(Command::FileDocuments(DocumentIds { ids: vec![garage] }))
        .unwrap();
    assert_eq!(found(&app, "state:filed linked:no"), ["scan-0002.pdf"]);

    assert_eq!(
        ignored(&app, "kind:napkin account:food state:cleared"),
        ["kind:napkin", "account:food", "state:cleared"]
    );
}

#[test]
fn the_register_finds_spending_with_no_receipt() {
    let mut app = book();
    let shop = post(&mut app, "Weekly shop", "6.50");
    post(&mut app, "Petrol", "48.00");
    let receipt = add_pdf(&mut app, "receipt.pdf", "Corner Grocer\nTotal 6.50");
    app.dispatch(Command::LinkDocument(DocumentLink {
        document: receipt,
        target: DocumentTargetRef::Transaction(TargetId { id: shop }),
    }))
    .unwrap();

    let register = |filter: &str| {
        let view = app
            .register_view(&RegisterQuery {
                account: "Assets:Checking".into(),
                filter: filter.into(),
                offset: 0,
                limit: 100,
                ..Default::default()
            })
            .unwrap();
        let descriptions: Vec<String> = view
            .rows
            .iter()
            .map(|row| row.description.clone())
            .collect();
        (descriptions, view.ignored)
    };
    assert_eq!(register("document:no").0, ["Petrol"]);
    assert_eq!(register("document:yes").0, ["Weekly shop"]);
    assert_eq!(register("document:maybe").1, ["document:maybe"]);
}
