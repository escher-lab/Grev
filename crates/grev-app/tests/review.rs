//! Reviewing documents: what each says, the transaction it matches or the one drafted for it,
//! and confirming, entering and linking, each undone and redone exactly.

use std::sync::atomic::{AtomicU64, Ordering};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use grev_app::api::{
    AddDocuments, BillDraft, BusinessDetailsInput, Command, CommandResult, ConfirmAction,
    ConfirmDocument, ConfirmedFields, DocumentFile, DocumentIds, DocumentKind, DocumentLink,
    DocumentOrigin, DocumentReviewQuery, DocumentReviewView, DocumentState, DocumentTargetRef,
    DocumentsQuery, DocumentsView, EnterDraft, FieldName, FieldSource, LinkSureMatches, NewSplit,
    PostTransaction, ReviewStatus, TargetId,
};
use grev_app::{App, AppError, Environment, Identity, NewBook};
use grev_docs::helper::{ReadFiles, Refusal, Request};
use grev_docs::invoice::{Invoice, InvoiceSyntax, Party, Payment};
use grev_docs::reading::{Area, Line, PageText, Reading, TextSource, Word};
use grev_domain::ErrorCode;
use jiff::Timestamp;
use uuid::Uuid;

#[derive(Default)]
struct TestEnvironment {
    ticks: AtomicU64,
}

impl Environment for TestEnvironment {
    /// Mid-January 2027, a second later at each asking.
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

/// A page of fixed-width text: each character one unit wide, each line two units tall and
/// two and a half apart, so that three spaces stand for a wide gap.
fn page_of(text: &str) -> PageText {
    let rows: Vec<&str> = text.lines().collect();
    let width = rows
        .iter()
        .map(|row| row.chars().count())
        .max()
        .unwrap_or(0)
        .max(60) as f32
        + 2.0;
    let height = rows.len() as f32 * 2.5 + 4.0;
    let mut lines = Vec::new();
    for (at, row) in rows.iter().enumerate() {
        let top = 2.0 + at as f32 * 2.5;
        let chars: Vec<char> = row.chars().collect();
        let mut words = Vec::new();
        let mut start = None;
        for column in 0..=chars.len() {
            let blank = chars.get(column).is_none_or(|ch| ch.is_whitespace());
            match (start, blank) {
                (None, false) => start = Some(column),
                (Some(begun), true) => {
                    words.push(Word {
                        text: chars[begun..column].iter().collect(),
                        area: Area {
                            x: (begun as f32 + 1.0) / width,
                            y: top / height,
                            width: (column - begun) as f32 / width,
                            height: 2.0 / height,
                        },
                        confidence: None,
                    });
                    start = None;
                }
                _ => {}
            }
        }
        let (Some(first), Some(last)) = (words.first(), words.last()) else {
            continue;
        };
        let area = Area {
            x: first.area.x,
            y: top / height,
            width: last.area.x + last.area.width - first.area.x,
            height: 2.0 / height,
        };
        lines.push(Line {
            text: words
                .iter()
                .map(|word| word.text.as_str())
                .collect::<Vec<_>>()
                .join(" "),
            area,
            words,
        });
    }
    PageText {
        width,
        height,
        source: TextSource::Embedded,
        lines,
    }
}

/// A stand-in for the reading helper: a PDF's text is the lines after its first, and XML is
/// an e-invoice from a French supplier.
struct Stand;

impl ReadFiles for Stand {
    fn read(
        &mut self,
        request: &Request,
        bytes: &[u8],
    ) -> Result<(Reading, Vec<Vec<u8>>), Refusal> {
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
        let text = String::from_utf8_lossy(bytes);
        let body = text.split_once('\n').map_or("", |(_, body)| body);
        let reading = Reading {
            pages: vec![page_of(body)],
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
    add_file(app, name, format!("%PDF-1.4\n{text}").as_bytes())
}

fn add_file(app: &mut App, name: &str, bytes: &[u8]) -> String {
    let outcome = app
        .dispatch(Command::AddDocuments(AddDocuments {
            files: vec![DocumentFile {
                file_name: name.into(),
                content: STANDARD.encode(bytes),
            }],
            origin: DocumentOrigin::Dropped,
            kind: None,
            link: None,
        }))
        .unwrap();
    let id = match outcome.result {
        CommandResult::DocumentsAdded(added) => added.added[0].clone(),
        other => panic!("expected documents added, got {other:?}"),
    };
    app.read_now(&mut Stand, std::slice::from_ref(&id)).unwrap();
    id
}

fn post(app: &mut App, date: &str, description: &str, to: &str, amount: &str) -> String {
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
            date: date.into(),
            description: description.into(),
            number: None,
            currency: None,
            notes: None,
            splits: vec![
                split(to, amount.into()),
                split("Assets:Checking", format!("-{amount}")),
            ],
        }))
        .unwrap();
    match outcome.result {
        CommandResult::TransactionPosted(created) => created.id,
        other => panic!("expected a posting, got {other:?}"),
    }
}

fn waiting(app: &App) -> DocumentsView {
    app.documents_view(&DocumentsQuery {
        filter: String::new(),
        state: Some(DocumentState::Waiting),
        kind: None,
        offset: 0,
        limit: 100,
        locale: Some("en-GB".into()),
        review: None,
    })
    .unwrap()
}

fn review(app: &App, id: &str) -> DocumentReviewView {
    app.document_review(&DocumentReviewQuery {
        id: id.into(),
        locale: Some("en-GB".into()),
    })
    .unwrap()
}

fn value(view: &DocumentReviewView, name: FieldName) -> Option<String> {
    view.fields
        .iter()
        .find(|field| field.name == name)
        .and_then(|field| field.value.clone())
}

/// The fields as the review shows them, confirmed unchanged.
fn as_shown(view: &DocumentReviewView) -> ConfirmedFields {
    ConfirmedFields {
        kind: view.kind,
        issued_on: value(view, FieldName::IssuedOn),
        due_on: value(view, FieldName::DueOn),
        supplier: value(view, FieldName::Supplier).unwrap_or_default(),
        number: value(view, FieldName::Number),
        currency: Some(view.currency.code.clone()),
        total: value(view, FieldName::Total),
        tax: value(view, FieldName::Tax),
    }
}

/// Does a command, then undoes and redoes it, checking that each step leaves the book
/// exactly as it was before and after.
fn round_trip(app: &mut App, command: Command) -> CommandResult {
    let before = app.content_digest().unwrap();
    let outcome = app.dispatch(command).unwrap();
    assert!(outcome.change_set.is_some(), "the command changed the book");
    let after = app.content_digest().unwrap();
    app.dispatch(Command::Undo).unwrap();
    assert_eq!(
        app.content_digest().unwrap(),
        before,
        "undo restores the book"
    );
    app.dispatch(Command::Redo).unwrap();
    assert_eq!(
        app.content_digest().unwrap(),
        after,
        "redo restores it again"
    );
    assert!(app.verify_view().unwrap().healthy);
    outcome.result
}

const GROCER: &str = "CORNER GROCER
12 Mill Lane
Date   8 November 2026
Milk                       1.20
Bread                      2.40
TOTAL                     84.12
Card                      84.12";

#[test]
fn a_receipt_matches_the_payment_already_in_the_book() {
    let mut app = book();
    let paid = post(
        &mut app,
        "2026-11-10",
        "Corner Grocer",
        "Expenses:Groceries",
        "84.12",
    );
    let receipt = add_pdf(&mut app, "receipt.pdf", GROCER);

    let list = waiting(&app);
    assert_eq!(list.rows[0].review, Some(ReviewStatus::Matches));
    assert_eq!(list.review.matches, 1);

    let view = review(&app, &receipt);
    assert_eq!(view.status, ReviewStatus::Matches);
    assert_eq!(view.kind, DocumentKind::Other);
    assert_eq!(view.candidates[0].transaction.id, paid);
    assert_eq!(view.candidates[0].days, 2);
    assert!(view.candidates[0].words);
    // The name the book already knows, as the book writes it.
    assert_eq!(
        value(&view, FieldName::Supplier).as_deref(),
        Some("Corner Grocer")
    );
    assert_eq!(value(&view, FieldName::Total).as_deref(), Some("84.12"));
    assert_eq!(
        value(&view, FieldName::IssuedOn).as_deref(),
        Some("2026-11-08")
    );
    let total = view
        .fields
        .iter()
        .find(|field| field.name == FieldName::Total)
        .unwrap();
    assert_eq!(total.source, FieldSource::Read);
    assert_eq!(total.place.as_ref().unwrap().page, 1);
    assert!(view.missing.is_empty());

    let result = round_trip(
        &mut app,
        Command::LinkSureMatches(LinkSureMatches {
            locale: Some("en-GB".into()),
        }),
    );
    assert!(matches!(result, CommandResult::SureMatchesLinked(counted) if counted.count == 1));
    let document = app.document_view(&receipt).unwrap();
    assert_eq!(document.state, DocumentState::Filed);
    assert_eq!(document.supplier, "Corner Grocer");
    assert_eq!(document.total.as_deref(), Some("84.12"));
    assert_eq!(document.issued_on.as_deref(), Some("2026-11-08"));
    let transaction = app.transaction_view(&paid).unwrap();
    assert_eq!(transaction.documents.len(), 1);
    assert_eq!(waiting(&app).match_count, 0);
}

#[test]
fn a_receipt_from_a_supplier_the_book_knows_is_drafted_with_its_accounts() {
    let mut app = book();
    post(
        &mut app,
        "2026-09-01",
        "Corner Grocer",
        "Expenses:Groceries",
        "30.00",
    );
    post(
        &mut app,
        "2026-10-01",
        "Corner Grocer",
        "Expenses:Groceries",
        "25.00",
    );
    let receipt = add_pdf(&mut app, "receipt.pdf", &GROCER.replace("84.12", "12.34"));

    let view = review(&app, &receipt);
    assert_eq!(view.status, ReviewStatus::Ready);
    assert!(view.candidates.is_empty());
    let draft = view.draft.clone().unwrap();
    assert_eq!(draft.date, "2026-11-08");
    assert_eq!(draft.description, "Corner Grocer");
    assert_eq!(draft.amount, "12.34");
    assert!(!draft.incoming);
    assert_eq!(draft.paid_from.as_ref().unwrap().path, "Assets:Checking");
    assert_eq!(draft.other.as_ref().unwrap().path, "Expenses:Groceries");
    assert_eq!(draft.examples, 2);
    assert!(draft.confidence > 50);

    let result = round_trip(
        &mut app,
        Command::ConfirmDocument(ConfirmDocument {
            id: receipt.clone(),
            fields: as_shown(&view),
            action: ConfirmAction::Enter(EnterDraft {
                date: draft.date.clone(),
                description: draft.description.clone(),
                amount: draft.amount.clone(),
                paid_from: draft.paid_from.unwrap().id,
                other: draft.other.unwrap().id,
                incoming: false,
            }),
        }),
    );
    let CommandResult::DocumentConfirmed(confirmed) = result else {
        panic!("expected the document confirmed, got {result:?}");
    };
    let entered = app
        .transaction_view(confirmed.transaction.as_deref().unwrap())
        .unwrap();
    assert_eq!(entered.date, "2026-11-08");
    assert_eq!(entered.description, "Corner Grocer");
    let moved: Vec<(&str, &str)> = entered
        .splits
        .iter()
        .map(|split| (split.account_path.as_str(), split.value.as_str()))
        .collect();
    assert!(moved.contains(&("Expenses:Groceries", "12.34")));
    assert!(moved.contains(&("Assets:Checking", "-12.34")));
    assert_eq!(entered.documents.len(), 1);
    assert_eq!(
        app.document_view(&receipt).unwrap().state,
        DocumentState::Filed
    );
}

#[test]
fn two_receipts_never_both_claim_one_payment() {
    let mut app = book();
    post(
        &mut app,
        "2026-11-10",
        "Corner Grocer",
        "Expenses:Groceries",
        "84.12",
    );
    let same_day = add_pdf(
        &mut app,
        "same-day.pdf",
        &GROCER.replace("8 November", "10 November"),
    );
    let earlier = add_pdf(&mut app, "earlier.pdf", GROCER);

    assert_eq!(review(&app, &same_day).status, ReviewStatus::Matches);
    assert_eq!(review(&app, &earlier).status, ReviewStatus::Check);

    // Once one is linked, the other's match already has a receipt, and scores lower.
    app.dispatch(Command::LinkSureMatches(LinkSureMatches { locale: None }))
        .unwrap();
    let view = review(&app, &earlier);
    assert_eq!(view.status, ReviewStatus::Check);
    assert!(view.candidates[0].has_document);
    assert!(view.candidates[0].score < 75);
}

const INVOICE: &str = "BRIGHT POWER LTD                        INVOICE
4 Harbour Road               Invoice no.   INV-2026-1107
Invoice date   1 October 2026
Due date       31 October 2026
Electricity, September                         96.40
Amount due                                     96.40";

#[test]
fn an_invoice_is_looked_for_until_after_it_falls_due() {
    let mut app = book();
    let paid = post(
        &mut app,
        "2026-11-05",
        "BRIGHT POWER INV-2026-1107",
        "Expenses:Utilities",
        "96.40",
    );
    let invoice = add_pdf(&mut app, "invoice.pdf", INVOICE);

    let view = review(&app, &invoice);
    assert_eq!(view.kind, DocumentKind::Invoice);
    assert_eq!(
        value(&view, FieldName::DueOn).as_deref(),
        Some("2026-10-31")
    );
    assert_eq!(view.candidates[0].transaction.id, paid);
    assert!(
        view.candidates[0].number,
        "the invoice's number is in the description"
    );
    assert_eq!(view.status, ReviewStatus::Matches);

    // Said to be a receipt, it is looked for only near its date.
    let mut fields = as_shown(&view);
    fields.kind = DocumentKind::Receipt;
    app.dispatch(Command::EditDocument(grev_app::api::EditDocument {
        id: invoice.clone(),
        kind: DocumentKind::Receipt,
        title: String::new(),
        issued_on: fields.issued_on,
        due_on: fields.due_on,
        supplier: fields.supplier,
        number: fields.number,
        currency: fields.currency,
        total: fields.total,
        tax: fields.tax,
        notes: String::new(),
    }))
    .unwrap();
    let view = review(&app, &invoice);
    assert!(view.candidates.is_empty());
    // The payment taught the book where Bright Power's bills go, so one is drafted.
    assert_eq!(view.status, ReviewStatus::Ready);
    let draft = view.draft.unwrap();
    assert_eq!(draft.other.unwrap().path, "Expenses:Utilities");
    assert_eq!(draft.paid_from.unwrap().path, "Assets:Checking");
}

#[test]
fn a_suppliers_invoice_is_entered_as_a_bill_that_keeps_it() {
    let mut app = book();
    app.dispatch(Command::SetBusinessDetails(BusinessDetailsInput {
        name: "Harbor Lane Studio (made up)".into(),
        receivable: "Assets:Accounts receivable".into(),
        payable: "Liabilities:Accounts payable".into(),
        ..BusinessDetailsInput::default()
    }))
    .unwrap();
    let invoice = add_pdf(&mut app, "invoice.pdf", INVOICE);
    let view = review(&app, &invoice);
    let supplier = value(&view, FieldName::Supplier).unwrap();

    let result = round_trip(
        &mut app,
        Command::ConfirmDocument(ConfirmDocument {
            id: invoice.clone(),
            fields: as_shown(&view),
            action: ConfirmAction::Bill(BillDraft {
                supplier: String::new(),
                account: "Expenses:Utilities".into(),
                tax_code: String::new(),
                rate: None,
            }),
        }),
    );
    let CommandResult::DocumentConfirmed(confirmed) = result else {
        panic!("expected the document confirmed, got {result:?}");
    };
    let transaction = confirmed.transaction.unwrap();
    let entered = app.transaction_view(&transaction).unwrap();
    // A bill to the supplier the document names, made as a contact, posted at its date.
    assert_eq!(entered.description, supplier);
    assert_eq!(entered.date, "2026-10-01");
    let held = entered.held.unwrap();
    assert_eq!(held.number, "BILL-2026-0001");
    let moved: Vec<(&str, &str)> = entered
        .splits
        .iter()
        .map(|split| (split.account_path.as_str(), split.value.as_str()))
        .collect();
    assert_eq!(
        moved,
        [
            ("Liabilities:Accounts payable", "-96.40"),
            ("Expenses:Utilities", "96.40")
        ]
    );
    assert_eq!(entered.documents.len(), 1);
    let bill = app
        .invoice_view(&grev_app::api::InvoiceRef {
            id: held.invoice.clone(),
        })
        .unwrap();
    assert_eq!(bill.their_number, "INV-2026-1107");
    assert_eq!(bill.due_date.as_deref(), Some("2026-10-31"));
    assert_eq!(
        bill.document.as_ref().map(|document| document.id.as_str()),
        Some(invoice.as_str())
    );
    // Its one line says who it is from and their number for it.
    assert_eq!(
        bill.lines[0].description,
        format!("{supplier} INV-2026-1107")
    );
    assert!(bill.contact.supplier);

    // The document stays with the bill: it cannot be taken off it, or deleted.
    let unlinked = app.dispatch(Command::UnlinkDocument(DocumentLink {
        document: invoice.clone(),
        target: DocumentTargetRef::Transaction(TargetId {
            id: transaction.clone(),
        }),
    }));
    assert_eq!(unlinked.unwrap_err().code(), "invoice.document_kept");
    // Nor sent back to review, where it could be entered again.
    let returned = app.dispatch(Command::ReturnDocuments(DocumentIds {
        ids: vec![invoice.clone()],
    }));
    assert_eq!(returned.unwrap_err().code(), "invoice.document_kept");
    let deleted = app.dispatch(Command::DeleteDocuments(DocumentIds {
        ids: vec![invoice.clone()],
    }));
    assert_eq!(deleted.unwrap_err().code(), "invoice.document_kept");
    // The document says which bill keeps it.
    let kept = app.document_view(&invoice).unwrap().bill.unwrap();
    assert_eq!(kept.number, "BILL-2026-0001");

    // Taken back to a draft, the bill keeps the document still, filed, so it is not entered
    // twice; entered again, the bill links it to its new transaction.
    app.dispatch(Command::ReopenBill(grev_app::api::InvoiceRef {
        id: held.invoice.clone(),
    }))
    .unwrap();
    let reopened = app.document_view(&invoice).unwrap();
    assert_eq!(reopened.state, DocumentState::Filed);
    assert!(reopened.bill.is_some());
    let returned = app.dispatch(Command::ReturnDocuments(DocumentIds {
        ids: vec![invoice.clone()],
    }));
    assert_eq!(returned.unwrap_err().code(), "invoice.document_kept");
    app.dispatch(Command::PostBill(grev_app::api::IssueInvoice {
        id: held.invoice.clone(),
        rate: None,
    }))
    .unwrap();
    assert_eq!(app.document_view(&invoice).unwrap().links.len(), 1);
}

#[test]
fn a_document_below_nothing_is_a_bill_the_supplier_owes_and_a_credit_only_a_credit() {
    let mut app = book();
    app.dispatch(Command::SetBusinessDetails(BusinessDetailsInput {
        name: "Harbor Lane Studio (made up)".into(),
        receivable: "Assets:Accounts receivable".into(),
        payable: "Liabilities:Accounts payable".into(),
        ..BusinessDetailsInput::default()
    }))
    .unwrap();
    // A final bill that gives back more than it charges, and a credit whose paper prints its
    // figures below nought: a credit for as much, not for less than nothing.
    for (kind, number, total) in [
        (DocumentKind::Invoice, "1108", "-96.40"),
        (DocumentKind::CreditNote, "1109", "96.40"),
    ] {
        let words = INVOICE.replace("1107", number);
        let document = add_pdf(&mut app, &format!("{number}.pdf"), &words);
        let mut fields = as_shown(&review(&app, &document));
        fields.kind = kind;
        fields.total = Some("-96.40".into());
        let confirmed = app
            .dispatch(Command::ConfirmDocument(ConfirmDocument {
                id: document,
                fields,
                action: ConfirmAction::Bill(BillDraft {
                    supplier: String::new(),
                    account: "Expenses:Utilities".into(),
                    tax_code: String::new(),
                    rate: None,
                }),
            }))
            .unwrap();
        let CommandResult::DocumentConfirmed(confirmed) = confirmed.result else {
            panic!("expected the document confirmed");
        };
        let entered = app
            .transaction_view(&confirmed.transaction.unwrap())
            .unwrap();
        let splits: Vec<(&str, &str)> = entered
            .splits
            .iter()
            .map(|split| (split.account_path.as_str(), split.value.as_str()))
            .collect();
        assert_eq!(
            splits,
            [
                ("Liabilities:Accounts payable", "96.40"),
                ("Expenses:Utilities", "-96.40"),
            ]
        );
        let id = entered.held.unwrap().invoice;
        let bill = app
            .invoice_view(&grev_app::api::InvoiceRef { id: id.clone() })
            .unwrap();
        assert_eq!((bill.total.as_str(), bill.open.as_str()), (total, total));
        // Its line is one a person could have typed: how many may be below nought, a price not.
        let line = &bill.lines[0];
        let quantity = if total.starts_with('-') { "-1" } else { "1" };
        assert_eq!(
            [&line.quantity, &line.price, &line.amount].map(String::as_str),
            [quantity, "96.4", total]
        );
    }
    assert!(app.verify_view().unwrap().healthy);
}

#[test]
fn a_document_without_a_date_or_total_needs_details_and_can_be_filed() {
    let mut app = book();
    let note = add_pdf(
        &mut app,
        "note.pdf",
        "Thank you for shopping with us\nSee you soon",
    );

    let view = review(&app, &note);
    assert_eq!(view.status, ReviewStatus::NeedsDetails);
    assert!(view.missing.contains(&"issuedOn".to_owned()));
    assert!(view.missing.contains(&"total".to_owned()));
    assert!(view.draft.is_none());
    assert_eq!(waiting(&app).review.needs_details, 1);

    let result = round_trip(
        &mut app,
        Command::ConfirmDocument(ConfirmDocument {
            id: note.clone(),
            fields: ConfirmedFields {
                kind: DocumentKind::Receipt,
                issued_on: Some("2026-11-02".into()),
                due_on: None,
                supplier: "Corner Grocer".into(),
                number: None,
                currency: None,
                total: Some("5.00".into()),
                tax: None,
            },
            action: ConfirmAction::File,
        }),
    );
    assert!(
        matches!(result, CommandResult::DocumentConfirmed(confirmed) if confirmed.transaction.is_none())
    );
    let document = app.document_view(&note).unwrap();
    assert_eq!(document.state, DocumentState::Filed);
    assert_eq!(document.kind, DocumentKind::Receipt);
    assert_eq!(document.total.as_deref(), Some("5.00"));
    assert_eq!(document.currency.unwrap().code, "USD");
    assert!(document.links.is_empty());
}

#[test]
fn an_e_invoice_in_a_currency_the_book_does_not_keep_says_so() {
    let mut app = book();
    let invoice = add_file(
        &mut app,
        "facture.xml",
        br#"<?xml version="1.0" encoding="UTF-8"?><Invoice xmlns="urn:oasis:names:specification:ubl:schema:xsd:Invoice-2"></Invoice>"#,
    );
    let view = review(&app, &invoice);
    assert_eq!(view.kind, DocumentKind::Invoice);
    assert_eq!(view.currency.code, "EUR");
    assert_eq!(view.currency.id, "");
    assert_eq!(view.status, ReviewStatus::NeedsDetails);
    assert_eq!(view.missing, ["currency"]);
    let supplier = view
        .fields
        .iter()
        .find(|field| field.name == FieldName::Supplier)
        .unwrap();
    assert_eq!(supplier.value.as_deref(), Some("Jardins Rousseau SARL"));
    assert_eq!(supplier.source, FieldSource::Invoice);
    assert!(supplier.place.is_none());
}

#[test]
fn the_review_follows_the_book() {
    let mut app = book();
    post(
        &mut app,
        "2026-09-01",
        "Corner Grocer",
        "Expenses:Groceries",
        "30.00",
    );
    let receipt = add_pdf(&mut app, "receipt.pdf", GROCER);
    assert_eq!(review(&app, &receipt).status, ReviewStatus::Ready);

    // The payment is entered from the bank's statement: the receipt now matches it.
    let paid = post(
        &mut app,
        "2026-11-09",
        "CORNER GROCER",
        "Expenses:Groceries",
        "84.12",
    );
    assert_eq!(review(&app, &receipt).status, ReviewStatus::Matches);

    // Linked by hand, it leaves the review.
    app.dispatch(Command::LinkDocument(DocumentLink {
        document: receipt.clone(),
        target: DocumentTargetRef::Transaction(TargetId { id: paid }),
    }))
    .unwrap();
    let list = waiting(&app);
    assert_eq!(list.match_count, 0);
    assert_eq!(list.review.matches, 0);

    // Sent back, it is reviewed again.
    app.dispatch(Command::ReturnDocuments(DocumentIds {
        ids: vec![receipt.clone()],
    }))
    .unwrap();
    assert_eq!(waiting(&app).match_count, 1);
}

#[test]
fn entering_a_draft_checks_its_accounts_and_amount() {
    let mut app = book();
    let receipt = add_pdf(&mut app, "receipt.pdf", GROCER);
    let view = review(&app, &receipt);
    let enter = |paid_from: &str, other: &str, amount: &str| {
        Command::ConfirmDocument(ConfirmDocument {
            id: receipt.clone(),
            fields: as_shown(&view),
            action: ConfirmAction::Enter(EnterDraft {
                date: "2026-11-08".into(),
                description: "Corner Grocer".into(),
                amount: amount.into(),
                paid_from: paid_from.into(),
                other: other.into(),
                incoming: false,
            }),
        })
    };
    let code = |result: Result<_, AppError>| result.err().map(|error| error.code().to_owned());
    let before = app.content_digest().unwrap();
    assert_eq!(
        code(app.dispatch(enter("Assets:Checking", "Assets:Checking", "84.12"))).as_deref(),
        Some("document.same_account")
    );
    assert_eq!(
        code(app.dispatch(enter("Assets:Checking", "Expenses:Groceries", "0"))).as_deref(),
        Some("document.amount_required")
    );
    assert_eq!(app.content_digest().unwrap(), before);

    // A refund comes in: money into the account it was paid from.
    let result = app
        .dispatch(Command::ConfirmDocument(ConfirmDocument {
            id: receipt.clone(),
            fields: as_shown(&view),
            action: ConfirmAction::Enter(EnterDraft {
                date: "2026-11-08".into(),
                description: "Corner Grocer refund".into(),
                amount: "84.12".into(),
                paid_from: "Checking".into(),
                other: "Groceries".into(),
                incoming: true,
            }),
        }))
        .unwrap()
        .result;
    let CommandResult::DocumentConfirmed(confirmed) = result else {
        panic!("expected the document confirmed, got {result:?}");
    };
    let entered = app
        .transaction_view(confirmed.transaction.as_deref().unwrap())
        .unwrap();
    let checking = entered
        .splits
        .iter()
        .find(|split| split.account_path == "Assets:Checking")
        .unwrap();
    assert_eq!(checking.value, "84.12");
}
