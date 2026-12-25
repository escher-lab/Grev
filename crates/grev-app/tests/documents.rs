//! Keeping documents with the book, driven the way the interface drives it.

use std::sync::atomic::{AtomicU64, Ordering};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use grev_app::api::{
    AddDocuments, AddedDocuments, Command, CommandResult, CountedFrom, DocumentChange,
    DocumentFile, DocumentIds, DocumentKind, DocumentLink, DocumentLinkView, DocumentOrigin,
    DocumentQuery, DocumentState, DocumentTargetRef, DocumentsQuery, DocumentsView, EditDocument,
    FinishReconciliation, ImportStatement, NewSplit, PostTransaction, ReconcileQuery,
    RegisterQuery, SetRetention, StatementFile, StatementReading, TargetId, TransactionChange,
};
use grev_app::{App, AppError, Environment, Identity, NewBook};
use grev_domain::ErrorCode;
use jiff::Timestamp;
use jiff::tz::TimeZone;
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

/// New York on the evening of 31 December 2026, from eight o'clock, when it is 2027 in UTC.
#[derive(Default)]
struct NewYearsEve {
    ticks: AtomicU64,
}

impl Environment for NewYearsEve {
    fn now(&self) -> Timestamp {
        let tick = self.ticks.fetch_add(1, Ordering::Relaxed) + 1;
        Timestamp::from_second(1_798_765_200 + tick as i64).unwrap()
    }

    fn new_uuid(&self) -> Uuid {
        Uuid::from_u128(u128::from(self.ticks.fetch_add(1, Ordering::Relaxed) + 1))
    }

    fn time_zone(&self) -> TimeZone {
        TimeZone::get("America/New_York").unwrap()
    }
}

fn book() -> App {
    book_in(Box::<TestEnvironment>::default())
}

fn book_in(environment: Box<dyn Environment>) -> App {
    let new = NewBook {
        name: "Household".into(),
        currency: "USD".into(),
        chart: Some("household".to_owned()),
    };
    let identity = Identity {
        device_id: "device-a".into(),
        actor: "tester".into(),
    };
    App::in_memory(&new, identity, environment).unwrap()
}

const RECEIPT: &[u8] = b"%PDF-1.4\n% A made-up receipt from the Corner Grocer\n";
const PHOTO: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR made-up photo";

fn file(name: &str, content: &[u8]) -> DocumentFile {
    DocumentFile {
        file_name: name.into(),
        content: STANDARD.encode(content),
    }
}

fn add(app: &mut App, files: Vec<DocumentFile>, link: Option<DocumentTargetRef>) -> AddedDocuments {
    let outcome = app
        .dispatch(Command::AddDocuments(AddDocuments {
            files,
            origin: DocumentOrigin::Dropped,
            kind: None,
            link,
        }))
        .unwrap();
    match outcome.result {
        CommandResult::DocumentsAdded(added) => added,
        other => panic!("expected documents added, got {other:?}"),
    }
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

fn documents(app: &App, query: DocumentsQuery) -> DocumentsView {
    app.documents_view(&query).unwrap()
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

/// Does a command, then undoes and redoes it, checking that each step leaves the book
/// exactly as it was before and after.
fn round_trip(app: &mut App, command: Command) {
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
}

fn transaction_target(id: &str) -> DocumentTargetRef {
    DocumentTargetRef::Transaction(TargetId { id: id.into() })
}

#[test]
fn files_are_kept_once_and_what_cannot_be_kept_is_said_file_by_file() {
    let mut app = book();
    let before = app.content_digest().unwrap();

    let added = add(
        &mut app,
        vec![
            file("receipt.pdf", RECEIPT),
            file("photo.png", PHOTO),
            file("again.pdf", RECEIPT),
            file("letter.docx", b"PK\x03\x04\x14\0\x06\0"),
            file("empty.pdf", b""),
            DocumentFile {
                file_name: "garbled.pdf".into(),
                content: "not base64!".into(),
            },
        ],
        None,
    );

    assert_eq!(added.added.len(), 2);
    assert_eq!(added.duplicates.len(), 1);
    assert_eq!(added.duplicates[0].file_name, "again.pdf");
    assert_eq!(added.duplicates[0].id, added.added[0]);
    let refused: Vec<(&str, &str)> = added
        .refused
        .iter()
        .map(|refused| (refused.file_name.as_str(), refused.code.as_str()))
        .collect();
    assert_eq!(
        refused,
        [
            ("letter.docx", "document.unsupported"),
            ("empty.pdf", "document.empty"),
            ("garbled.pdf", "document.not_base64"),
        ]
    );

    let view = documents(&app, all());
    assert_eq!((view.total_count, view.waiting), (2, 2));
    let receipt = app.document_view(&added.added[0]).unwrap();
    assert_eq!(receipt.media_type, "application/pdf");
    assert_eq!(receipt.kind, DocumentKind::Other);
    assert_eq!(receipt.state, DocumentState::Waiting);
    assert_eq!(receipt.origin, DocumentOrigin::Dropped);
    assert!(receipt.original_present);
    assert_eq!(app.book_view().unwrap().documents_to_review, 2);

    // Offered again, the same content is not added: the book names the one it has.
    let again = add(&mut app, vec![file("receipt (1).pdf", RECEIPT)], None);
    assert!(again.added.is_empty());
    assert_eq!(again.duplicates[0].title, "receipt.pdf");

    // Undone, the records go; the originals stay, so redo finds them.
    app.dispatch(Command::Undo).unwrap();
    assert_eq!(app.content_digest().unwrap(), before);
    app.dispatch(Command::Redo).unwrap();
    let original = app
        .query(grev_app::api::Query::DocumentOriginal(DocumentQuery {
            id: added.added[0].clone(),
        }))
        .unwrap();
    match original {
        grev_app::api::Answer::DocumentOriginal(original) => {
            assert_eq!(STANDARD.decode(original.content).unwrap(), RECEIPT);
            assert_eq!(original.file_name, "receipt.pdf");
        }
        other => panic!("expected the original, got {other:?}"),
    }
}

#[test]
fn a_document_s_details_are_typed_in_and_its_history_follows_them() {
    let mut app = book();
    let id = add(&mut app, vec![file("receipt.pdf", RECEIPT)], None).added[0].clone();

    let edit = |total: &str, date: &str| {
        Command::EditDocument(EditDocument {
            id: id.clone(),
            kind: DocumentKind::Receipt,
            title: "  Weekly shop  ".into(),
            issued_on: Some(date.into()),
            due_on: None,
            supplier: "Corner Grocer".into(),
            number: Some(" ".into()),
            currency: None,
            total: Some(total.into()),
            tax: Some("3.10".into()),
            notes: String::new(),
        })
    };
    round_trip(&mut app, edit("54.20", "2026-11-05"));

    let view = app.document_view(&id).unwrap();
    assert_eq!(view.title, "Weekly shop");
    assert_eq!(view.kind, DocumentKind::Receipt);
    assert_eq!(view.issued_on.as_deref(), Some("2026-11-05"));
    assert_eq!(view.number, None, "blank is no number");
    assert_eq!(view.total.as_deref(), Some("54.20"));
    assert_eq!(view.tax.as_deref(), Some("3.10"));
    assert_eq!(
        view.currency.map(|currency| currency.code).as_deref(),
        Some("USD")
    );

    let error = app.dispatch(edit("54.20", "5 Nov")).unwrap_err();
    assert_eq!(error.code(), "transaction.invalid_date");
    let error = app.dispatch(edit("54.205", "2026-11-05")).unwrap_err();
    assert_eq!(error.code(), "amount.too_precise");

    let history = app.document_history_view(&id).unwrap();
    assert_eq!(history.entries[0].changes, [DocumentChange::Added]);
    let fields: Vec<&str> = history.entries[1]
        .changes
        .iter()
        .map(|change| match change {
            DocumentChange::Field(field) => field.field.as_str(),
            other => panic!("expected a field, got {other:?}"),
        })
        .collect();
    assert_eq!(
        fields,
        [
            "kind", "title", "issuedOn", "supplier", "currency", "total", "tax"
        ]
    );
}

#[test]
fn a_receipt_linked_to_a_transaction_shows_in_its_register_and_its_history() {
    let mut app = book();
    let shop = post(
        &mut app,
        "2026-11-05",
        "Corner grocer",
        "Expenses:Groceries",
        "54.20",
    );
    let receipt = add(&mut app, vec![file("receipt.pdf", RECEIPT)], None).added[0].clone();

    let link = DocumentLink {
        document: receipt.clone(),
        target: transaction_target(&shop),
    };
    round_trip(&mut app, Command::LinkDocument(link.clone()));

    let view = app.document_view(&receipt).unwrap();
    assert_eq!(view.state, DocumentState::Filed);
    match view.links.as_slice() {
        [DocumentLinkView::Transaction(linked)] => {
            assert_eq!(linked.description, "Corner grocer");
            assert_eq!(linked.amount, "54.20");
        }
        other => panic!("expected one transaction, got {other:?}"),
    }
    let transaction = app.transaction_view(&shop).unwrap();
    assert_eq!(transaction.documents[0].title, "receipt.pdf");
    let register = app
        .register_view(&RegisterQuery {
            account: "Assets:Checking".into(),
            filter: String::new(),
            offset: 0,
            limit: 10,
            ..Default::default()
        })
        .unwrap();
    assert_eq!(register.rows[0].documents, 1);
    let history = app.transaction_history_view(&shop).unwrap();
    assert!(history.entries.iter().any(|entry| {
        entry.changes.iter().any(|change| {
            matches!(change, TransactionChange::DocumentLinked(document)
                if document.title == "receipt.pdf")
        })
    }));

    round_trip(&mut app, Command::UnlinkDocument(link));
    assert!(app.document_view(&receipt).unwrap().links.is_empty());
}

#[test]
fn deleting_a_transaction_sends_its_receipt_back_to_review() {
    let mut app = book();
    let shop = post(
        &mut app,
        "2026-11-05",
        "Corner grocer",
        "Expenses:Groceries",
        "54.20",
    );
    let added = add(
        &mut app,
        vec![file("receipt.pdf", RECEIPT)],
        Some(transaction_target(&shop)),
    );
    let receipt = &added.added[0];
    assert_eq!(
        app.document_view(receipt).unwrap().state,
        DocumentState::Filed
    );

    round_trip(
        &mut app,
        Command::DeleteTransaction(grev_app::api::DeleteTransaction {
            id: shop.clone(),
            confirm_reconciled: false,
        }),
    );
    // Redone, the transaction is gone again.
    let view = app.document_view(receipt).unwrap();
    assert_eq!(view.state, DocumentState::Waiting);
    assert!(view.links.is_empty());
}

#[test]
fn documents_are_filed_sent_back_and_deleted_each_as_one_step() {
    let mut app = book();
    let added = add(
        &mut app,
        vec![file("receipt.pdf", RECEIPT), file("photo.png", PHOTO)],
        None,
    );
    let ids = DocumentIds {
        ids: added.added.clone(),
    };

    round_trip(&mut app, Command::FileDocuments(ids.clone()));
    assert_eq!(documents(&app, all()).filed, 2);
    round_trip(&mut app, Command::ReturnDocuments(ids.clone()));
    assert_eq!(documents(&app, all()).waiting, 2);
    round_trip(&mut app, Command::DeleteDocuments(ids));
    assert_eq!(documents(&app, all()).total_count, 0);

    let missing = app.document_view(&added.added[0]).unwrap_err();
    assert_eq!(missing.code(), "document.not_found");
}

#[test]
fn the_documents_list_is_filtered_by_words_state_and_kind() {
    let mut app = book();
    let added = add(
        &mut app,
        vec![file("receipt.pdf", RECEIPT), file("photo.png", PHOTO)],
        None,
    );
    app.dispatch(Command::EditDocument(EditDocument {
        id: added.added[0].clone(),
        kind: DocumentKind::Receipt,
        title: String::new(),
        issued_on: Some("2026-11-05".into()),
        due_on: None,
        supplier: "Corner Grocer".into(),
        number: None,
        currency: None,
        total: Some("54.20".into()),
        tax: None,
        notes: String::new(),
    }))
    .unwrap();
    app.dispatch(Command::FileDocuments(DocumentIds {
        ids: vec![added.added[1].clone()],
    }))
    .unwrap();

    let titles = |query: DocumentsQuery| -> Vec<String> {
        documents(&app, query)
            .rows
            .into_iter()
            .map(|row| row.title)
            .collect()
    };
    let filtered = |filter: &str| DocumentsQuery {
        filter: filter.into(),
        ..all()
    };
    assert_eq!(titles(filtered("grocer")), ["receipt.pdf"]);
    assert_eq!(titles(filtered("amount>50")), ["receipt.pdf"]);
    assert_eq!(titles(filtered("photo")), ["photo.png"]);
    // The photo has no date of its own, so it goes by when it was added: in 2027 here.
    assert!(titles(filtered("to:2026-10")).is_empty());
    assert_eq!(titles(filtered("from:2026-11 to:2026-11")), ["receipt.pdf"]);
    assert_eq!(
        titles(DocumentsQuery {
            state: Some(DocumentState::Filed),
            ..all()
        }),
        ["photo.png"]
    );
    assert_eq!(
        titles(DocumentsQuery {
            kind: Some(DocumentKind::Receipt),
            ..all()
        }),
        ["receipt.pdf"]
    );
    let view = documents(&app, filtered("grocer amount>lots"));
    assert_eq!(view.ignored, ["amount>lots"]);
}

#[test]
fn a_document_with_no_date_goes_by_the_day_it_was_added_where_the_person_is() {
    let mut app = book_in(Box::<NewYearsEve>::default());
    let mut keep = |name: &str, issued_on: Option<&str>| {
        let content = format!("%PDF-1.4\n% {name}, made up\n");
        let added = add(&mut app, vec![file(name, content.as_bytes())], None);
        let id = added.added[0].clone();
        if let Some(date) = issued_on {
            app.dispatch(Command::EditDocument(EditDocument {
                id: id.clone(),
                kind: DocumentKind::Other,
                title: String::new(),
                issued_on: Some(date.into()),
                due_on: None,
                supplier: String::new(),
                number: None,
                currency: None,
                total: None,
                tax: None,
                notes: String::new(),
            }))
            .unwrap();
        }
        id
    };
    let undated = keep("undated.pdf", None);
    keep("today.pdf", Some("2026-12-31"));
    keep("tomorrow.pdf", Some("2027-01-01"));

    let titles = |filter: &str| -> Vec<String> {
        let query = DocumentsQuery {
            filter: filter.into(),
            ..all()
        };
        let rows = documents(&app, query).rows;
        rows.into_iter().map(|row| row.title).collect()
    };
    // The one with no date is today's too: listed after the other, as it was added first, and
    // found among December's rather than January's.
    assert_eq!(titles(""), ["tomorrow.pdf", "today.pdf", "undated.pdf"]);
    assert_eq!(titles("to:2026-12"), ["today.pdf", "undated.pdf"]);
    assert_eq!(titles("from:2027-01"), ["tomorrow.pdf"]);

    // Kept for a year from the end of 2026, not of 2027.
    app.dispatch(Command::SetRetention(SetRetention {
        kind: DocumentKind::Other,
        years: Some(1),
        counted_from: CountedFrom::YearEnd,
    }))
    .unwrap();
    app.dispatch(Command::FileDocuments(DocumentIds {
        ids: vec![undated.clone()],
    }))
    .unwrap();
    let kept = app.document_view(&undated).unwrap();
    assert_eq!(kept.kept_until.as_deref(), Some("2028-01-01"));
    assert_eq!(app.keeping_view().unwrap().today, "2026-12-31");
}

fn import(app: &mut App, name: &str, content: &str) -> grev_app::api::ImportedStatement {
    let outcome = app
        .dispatch(Command::ImportStatement(ImportStatement {
            file: StatementFile {
                file_name: name.into(),
                content: STANDARD.encode(content),
            },
            reading: StatementReading::default(),
            account: "Assets:Checking".into(),
        }))
        .unwrap();
    match outcome.result {
        CommandResult::StatementImported(imported) => imported,
        other => panic!("expected an import, got {other:?}"),
    }
}

const STATEMENT: &str = "OFXHEADER:100\n\n<OFX><BANKMSGSRSV1><STMTTRNRS><STMTRS><CURDEF>USD\
    <BANKACCTFROM><ACCTID>1</BANKACCTFROM><BANKTRANLIST><STMTTRN><TRNTYPE>DEBIT\
    <DTPOSTED>20261102<TRNAMT>-3.00<FITID>F1<NAME>CAFE</STMTTRN></BANKTRANLIST>\
    <LEDGERBAL><BALAMT>-3.00<DTASOF>20261130</LEDGERBAL>\
    </STMTRS></STMTTRNRS></BANKMSGSRSV1></OFX>";

#[test]
fn an_imported_statement_keeps_its_file_as_a_document() {
    let mut app = book();
    import(&mut app, "november.ofx", STATEMENT);

    let statements = app.statements_view().unwrap();
    let kept = statements.statements[0]
        .document
        .clone()
        .expect("the file is kept");
    assert_eq!(kept.title, "november.ofx");
    assert_eq!(kept.kind, DocumentKind::Statement);
    assert_eq!(kept.state, DocumentState::Filed);
    let view = app.document_view(&kept.id).unwrap();
    assert_eq!(view.media_type, "application/x-ofx");
    assert_eq!(view.issued_on.as_deref(), Some("2026-11-30"));
    assert!(matches!(
        view.links.as_slice(),
        [DocumentLinkView::Statement(_)]
    ));

    // A statement whose file is no longer kept gets it back when the file comes again.
    app.dispatch(Command::DeleteDocuments(DocumentIds {
        ids: vec![kept.id.clone()],
    }))
    .unwrap();
    assert!(
        app.statements_view().unwrap().statements[0]
            .document
            .is_none()
    );
    let again = import(&mut app, "november.ofx", STATEMENT);
    assert!(again.kept);
    assert_eq!(again.added, 0);
    assert!(
        app.statements_view().unwrap().statements[0]
            .document
            .is_some()
    );
    assert!(app.verify_view().unwrap().healthy);
}

#[test]
fn a_reconciliation_keeps_one_bank_statement() {
    let mut app = book();
    post(
        &mut app,
        "2026-11-05",
        "Corner grocer",
        "Expenses:Groceries",
        "54.20",
    );
    let splits = app
        .reconcile_view(&ReconcileQuery {
            account: "Assets:Checking".into(),
            statement: None,
        })
        .unwrap()
        .entries
        .into_iter()
        .map(|entry| entry.split_id)
        .collect();
    let outcome = app
        .dispatch(Command::FinishReconciliation(FinishReconciliation {
            account: "Assets:Checking".into(),
            statement_date: "2026-11-30".into(),
            closing: "-54.20".into(),
            splits,
            statement: None,
            adjustment: None,
        }))
        .unwrap();
    let reconciliation = match outcome.result {
        CommandResult::ReconciliationFinished(created) => created.id,
        other => panic!("expected a reconciliation, got {other:?}"),
    };
    let target = DocumentTargetRef::Reconciliation(TargetId {
        id: reconciliation.clone(),
    });

    let error = app
        .dispatch(Command::AddDocuments(AddDocuments {
            files: vec![file("one.pdf", RECEIPT), file("two.png", PHOTO)],
            origin: DocumentOrigin::Added,
            kind: None,
            link: Some(target.clone()),
        }))
        .unwrap_err();
    assert_eq!(error.code(), "document.one_for_reconciliation");

    let before = app.content_digest().unwrap();
    let added = add(&mut app, vec![file("statement.pdf", RECEIPT)], Some(target));
    let view = app.document_view(&added.added[0]).unwrap();
    assert_eq!(view.kind, DocumentKind::Statement);
    assert!(matches!(
        view.links.as_slice(),
        [DocumentLinkView::Reconciliation(linked)] if linked.id == reconciliation
    ));
    let reconciliations = app
        .reconcile_view(&ReconcileQuery {
            account: "Assets:Checking".into(),
            statement: None,
        })
        .unwrap()
        .reconciliations;
    assert_eq!(
        reconciliations[0]
            .document
            .as_ref()
            .map(|document| document.title.as_str()),
        Some("statement.pdf")
    );
    app.dispatch(Command::Undo).unwrap();
    assert_eq!(app.content_digest().unwrap(), before);
}

#[test]
fn linking_to_something_that_is_not_there_is_refused_by_code() {
    let mut app = book();
    let receipt = add(&mut app, vec![file("receipt.pdf", RECEIPT)], None).added[0].clone();
    let missing: Result<_, AppError> = app.dispatch(Command::LinkDocument(DocumentLink {
        document: receipt,
        target: transaction_target("01937e5a-0000-7000-8000-000000000000"),
    }));
    assert_eq!(missing.unwrap_err().code(), "transaction.not_found");
    let missing = app.dispatch(Command::FileDocuments(DocumentIds {
        ids: vec!["01937e5a-0000-7000-8000-000000000001".into()],
    }));
    assert_eq!(missing.unwrap_err().code(), "document.not_found");
}
