//! Keeping documents: periods that hold filed documents, newer versions, and originals
//! removed for good.

use std::sync::atomic::{AtomicU64, Ordering};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use grev_app::api::{
    AddDocuments, Command, CommandResult, CountedFrom, DeleteTransaction, DocumentFile,
    DocumentIds, DocumentKind, DocumentLink, DocumentOrigin, DocumentQuery, DocumentState,
    DocumentTargetRef, EditDocument, NewSplit, PostTransaction, RemoveOriginals, SetRetention,
    SupersedeDocument, TargetId,
};
use grev_app::{App, AppError, Environment, Identity, NewBook};
use grev_domain::ErrorCode;
use jiff::Timestamp;
use uuid::Uuid;

#[derive(Default)]
struct TestEnvironment {
    ticks: AtomicU64,
}

impl Environment for TestEnvironment {
    /// Mid-January 2027, a second later each time it is asked.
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

fn file(name: &str, content: &str) -> DocumentFile {
    DocumentFile {
        file_name: name.into(),
        content: STANDARD.encode(format!("%PDF-1.4\n{content}\n")),
    }
}

/// Adds a made-up PDF, dated and from a supplier as given, and gives its id.
fn add(app: &mut App, name: &str, kind: DocumentKind, issued_on: &str) -> String {
    let outcome = app
        .dispatch(Command::AddDocuments(AddDocuments {
            files: vec![file(name, name)],
            origin: DocumentOrigin::Dropped,
            kind: Some(kind),
            link: None,
        }))
        .unwrap();
    let CommandResult::DocumentsAdded(added) = outcome.result else {
        panic!("expected documents added");
    };
    let id = added.added[0].clone();
    app.dispatch(Command::EditDocument(EditDocument {
        id: id.clone(),
        kind,
        title: String::new(),
        issued_on: Some(issued_on.into()),
        due_on: None,
        supplier: "Corner Grocer".into(),
        number: None,
        currency: None,
        total: Some("54.20".into()),
        tax: None,
        notes: String::new(),
    }))
    .unwrap();
    id
}

fn file_it(app: &mut App, id: &str) {
    app.dispatch(Command::FileDocuments(DocumentIds {
        ids: vec![id.into()],
    }))
    .unwrap();
}

fn keep(app: &mut App, kind: DocumentKind, years: Option<u32>, counted_from: CountedFrom) {
    app.dispatch(Command::SetRetention(SetRetention {
        kind,
        years,
        counted_from,
    }))
    .unwrap();
}

fn delete(app: &mut App, ids: &[&str]) -> Result<(), AppError> {
    app.dispatch(Command::DeleteDocuments(DocumentIds {
        ids: ids.iter().map(|id| (*id).to_owned()).collect(),
    }))
    .map(|_| ())
}

fn post(app: &mut App, description: &str) -> String {
    let split = |account: &str, quantity: &str| NewSplit {
        id: None,
        account: account.into(),
        quantity: quantity.into(),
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
                split("Expenses:Groceries", "54.20"),
                split("Assets:Checking", "-54.20"),
            ],
        }))
        .unwrap();
    let CommandResult::TransactionPosted(created) = outcome.result else {
        panic!("expected a posting");
    };
    created.id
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

#[test]
fn a_keeping_period_holds_a_filed_document_but_never_one_waiting() {
    let mut app = book();
    let receipt = add(
        &mut app,
        "Corner Grocer.pdf",
        DocumentKind::Receipt,
        "2026-06-01",
    );
    round_trip(
        &mut app,
        Command::SetRetention(SetRetention {
            kind: DocumentKind::Receipt,
            years: Some(7),
            counted_from: CountedFrom::YearEnd,
        }),
    );

    // Waiting to be reviewed, it is not yet part of the books.
    delete(&mut app, &[&receipt]).unwrap();
    app.dispatch(Command::Undo).unwrap();

    file_it(&mut app, &receipt);
    let view = app.document_view(&receipt).unwrap();
    assert_eq!(view.kept_until.as_deref(), Some("2034-01-01"));
    let refused = delete(&mut app, &[&receipt]).unwrap_err();
    assert_eq!(refused.code(), "document.retained");
    let report = refused.report();
    assert_eq!(report.details["title"], "Corner Grocer.pdf");
    assert_eq!(report.details["date"], "2034-01-01");

    // Counted from the date on it instead.
    keep(&mut app, DocumentKind::Receipt, Some(7), CountedFrom::Date);
    assert_eq!(
        app.document_view(&receipt).unwrap().kept_until.as_deref(),
        Some("2033-06-01")
    );

    // With no period, it may go.
    keep(&mut app, DocumentKind::Receipt, None, CountedFrom::Date);
    assert_eq!(app.document_view(&receipt).unwrap().kept_until, None);
    delete(&mut app, &[&receipt]).unwrap();

    let out_of_range = app
        .dispatch(Command::SetRetention(SetRetention {
            kind: DocumentKind::Invoice,
            years: Some(0),
            counted_from: CountedFrom::Date,
        }))
        .unwrap_err();
    assert_eq!(out_of_range.code(), "retention.years");
}

#[test]
fn a_document_a_keeping_period_holds_never_goes_back_to_review() {
    let mut app = book();
    keep(
        &mut app,
        DocumentKind::Receipt,
        Some(7),
        CountedFrom::YearEnd,
    );
    let receipt = add(&mut app, "Receipt.pdf", DocumentKind::Receipt, "2026-11-16");
    let contract = add(
        &mut app,
        "Contract.pdf",
        DocumentKind::Contract,
        "2026-11-16",
    );
    let shop = post(&mut app, "Corner Grocer");
    for document in [&receipt, &contract] {
        app.dispatch(Command::LinkDocument(DocumentLink {
            document: document.clone(),
            target: DocumentTargetRef::Transaction(TargetId { id: shop.clone() }),
        }))
        .unwrap();
    }

    // Back in review it could be deleted, so it stays filed.
    let refused = app
        .dispatch(Command::ReturnDocuments(DocumentIds {
            ids: vec![receipt.clone(), contract.clone()],
        }))
        .unwrap_err();
    assert_eq!(refused.code(), "document.retained_return");
    assert_eq!(refused.report().details["title"], "Receipt.pdf");
    assert_eq!(refused.report().details["date"], "2034-01-01");

    // Nor does its transaction going leave it waiting; a document no period holds goes back.
    round_trip(
        &mut app,
        Command::DeleteTransaction(DeleteTransaction {
            id: shop,
            confirm_reconciled: false,
        }),
    );
    let kept = app.document_view(&receipt).unwrap();
    assert_eq!(kept.state, DocumentState::Filed);
    assert!(kept.links.is_empty());
    assert_eq!(
        app.document_view(&contract).unwrap().state,
        DocumentState::Waiting
    );
    assert_eq!(
        delete(&mut app, &[&receipt]).unwrap_err().code(),
        "document.retained"
    );
}

#[test]
fn documents_past_their_period_are_listed_with_the_day_they_could_go() {
    let mut app = book();
    let old = add(
        &mut app,
        "Old receipt.pdf",
        DocumentKind::Receipt,
        "2018-02-10",
    );
    let new = add(
        &mut app,
        "New receipt.pdf",
        DocumentKind::Receipt,
        "2026-06-01",
    );
    let waiting = add(&mut app, "Waiting.pdf", DocumentKind::Receipt, "2015-01-01");
    let invoice = add(&mut app, "Invoice.pdf", DocumentKind::Invoice, "2010-01-01");
    for id in [&old, &new, &invoice] {
        file_it(&mut app, id);
    }
    keep(&mut app, DocumentKind::Receipt, Some(5), CountedFrom::Date);

    let keeping = app.keeping_view().unwrap();
    let receipts = &keeping.kinds[0];
    assert_eq!(receipts.kind, DocumentKind::Receipt);
    assert_eq!(
        (receipts.years, receipts.kept, receipts.past),
        (Some(5), 1, 1)
    );
    let invoices = &keeping.kinds[1];
    assert_eq!((invoices.years, invoices.kept, invoices.past), (None, 0, 0));
    assert_eq!(keeping.past_count, 1);
    assert_eq!(keeping.past[0].id, old);
    assert_eq!(keeping.past[0].dated, "2018-02-10");
    assert_eq!(keeping.past[0].may_go_on, "2023-02-10");
    let space = app.document_space_view().unwrap();
    assert_eq!(space.originals.count, 4);
    assert_eq!(space.loose.count, 0);

    // Past its period, a document goes as any other does.
    delete(&mut app, &[&old, &waiting]).unwrap();
    assert_eq!(app.document_space_view().unwrap().loose.count, 2);
    assert!(delete(&mut app, &[&invoice, &new]).is_err());
}

#[test]
fn a_newer_version_takes_over_the_links_and_undo_puts_them_back() {
    let mut app = book();
    let shop = post(&mut app, "Corner Grocer");
    let older = add(&mut app, "Receipt.pdf", DocumentKind::Receipt, "2026-11-16");
    app.dispatch(Command::LinkDocument(DocumentLink {
        document: older.clone(),
        target: DocumentTargetRef::Transaction(TargetId { id: shop.clone() }),
    }))
    .unwrap();

    let result = round_trip(
        &mut app,
        Command::SupersedeDocument(SupersedeDocument {
            id: older.clone(),
            file: file("Receipt, corrected.pdf", "corrected"),
            origin: DocumentOrigin::Added,
        }),
    );
    let CommandResult::DocumentSuperseded(newer) = result else {
        panic!("expected a newer version");
    };
    let newer = app.document_view(&newer.id).unwrap();
    assert_eq!(newer.state, DocumentState::Filed);
    assert_eq!(newer.file_name, "Receipt, corrected.pdf");
    assert_eq!(newer.supplier, "Corner Grocer");
    assert_eq!(newer.issued_on.as_deref(), Some("2026-11-16"));
    assert_eq!(newer.links.len(), 1);
    assert_eq!(newer.supersedes[0].id, older);
    let was = app.document_view(&older).unwrap();
    assert_eq!(was.state, DocumentState::Superseded);
    assert_eq!(was.superseded_by.map(|by| by.id), Some(newer.id.clone()));
    assert!(was.links.is_empty());
    let transaction = app.transaction_view(&shop).unwrap();
    assert_eq!(transaction.documents.len(), 1);
    assert_eq!(transaction.documents[0].id, newer.id);

    // It cannot be replaced twice, nor by a file the book already holds, nor by one it
    // would not keep.
    let twice = app
        .dispatch(Command::SupersedeDocument(SupersedeDocument {
            id: older.clone(),
            file: file("Again.pdf", "again"),
            origin: DocumentOrigin::Added,
        }))
        .unwrap_err();
    assert_eq!(twice.code(), "document.superseded");
    let duplicate = app
        .dispatch(Command::SupersedeDocument(SupersedeDocument {
            id: newer.id.clone(),
            file: file("Receipt.pdf", "Receipt.pdf"),
            origin: DocumentOrigin::Added,
        }))
        .unwrap_err();
    assert_eq!(duplicate.code(), "document.duplicate");
    let refused = app
        .dispatch(Command::SupersedeDocument(SupersedeDocument {
            id: newer.id.clone(),
            file: DocumentFile {
                file_name: "notes.exe".into(),
                content: STANDARD.encode([0x4d, 0x5a, 0x90, 0x00, 0x03, 0x00, 0xff, 0xfe]),
            },
            origin: DocumentOrigin::Added,
        }))
        .unwrap_err();
    assert_eq!(refused.code(), "document.unsupported");

    // Deleting the newer version puts the older one back in its place, with its links.
    delete(&mut app, &[&newer.id]).unwrap();
    let back = app.document_view(&older).unwrap();
    assert_eq!(back.state, DocumentState::Filed);
    assert_eq!(back.superseded_by, None);
    assert_eq!(back.links.len(), 1);
    assert!(app.verify_view().unwrap().healthy);
}

#[test]
fn originals_no_document_holds_are_listed_and_removed_for_good() {
    let mut app = book();
    let gone = add(&mut app, "Gone.pdf", DocumentKind::Receipt, "2026-11-01");
    let kept = add(&mut app, "Kept.pdf", DocumentKind::Receipt, "2026-11-02");
    let gone_hash = app.document_view(&gone).unwrap().hash;
    let kept_hash = app.document_view(&kept).unwrap().hash;
    delete(&mut app, &[&gone]).unwrap();

    let loose = app.loose_originals_view().unwrap().originals;
    assert_eq!(loose.len(), 1);
    assert_eq!(loose[0].hash, gone_hash);
    assert_eq!(loose[0].file_name, "Gone.pdf");
    assert_eq!(loose[0].supplier, "Corner Grocer");
    assert_eq!(loose[0].issued_on.as_deref(), Some("2026-11-01"));
    assert!(loose[0].left_at.is_some());

    let in_use = app
        .dispatch(Command::RemoveOriginals(RemoveOriginals {
            hashes: vec![kept_hash.clone()],
        }))
        .unwrap_err();
    assert_eq!(in_use.code(), "document.original_in_use");

    let outcome = app
        .dispatch(Command::RemoveOriginals(RemoveOriginals {
            hashes: vec![gone_hash.clone(), gone_hash.clone()],
        }))
        .unwrap();
    let CommandResult::OriginalsRemoved(removed) = outcome.result else {
        panic!("expected originals removed");
    };
    assert_eq!(removed.count, 1);
    assert!(removed.kilobytes >= 1);
    assert!(removed.failed.is_empty());
    assert!(app.loose_originals_view().unwrap().originals.is_empty());
    assert!(app.verify_view().unwrap().healthy);

    // Undo does not go back past it, even once something after it has been undone.
    assert_eq!(outcome.undo.undo, None);
    keep(&mut app, DocumentKind::Receipt, Some(3), CountedFrom::Date);
    app.dispatch(Command::Undo).unwrap();
    let again = app.dispatch(Command::Undo).unwrap();
    assert_eq!(again.result, CommandResult::NothingToUndo);
    assert!(app.document_view(&gone).is_err());
    let history = app.history_view(5).unwrap();
    assert!(history.entries.iter().any(|entry| entry.change_set.command
        == "document.remove_original"
        && entry.change_set.detail == "Gone.pdf"));

    // Removing what is already gone does nothing.
    let nothing = app
        .dispatch(Command::RemoveOriginals(RemoveOriginals {
            hashes: vec![gone_hash],
        }))
        .unwrap();
    assert!(nothing.change_set.is_none());
}

#[test]
fn a_document_the_book_has_lost_is_reported_rather_than_shown() {
    let app = book();
    let missing = app
        .query(grev_app::api::Query::Document(DocumentQuery {
            id: Uuid::from_u128(9).to_string(),
        }))
        .unwrap_err();
    assert_eq!(missing.code(), "document.not_found");
}

#[test]
fn files_from_a_watched_folder_are_added_unless_the_book_has_ever_held_them() {
    let mut app = book();
    let kept = add(&mut app, "Kept.pdf", DocumentKind::Receipt, "2026-11-02");
    let deleted = add(&mut app, "Deleted.pdf", DocumentKind::Receipt, "2026-11-03");
    delete(&mut app, &[&deleted]).unwrap();
    let found = |name: &str| grev_app::FoundFile {
        file_name: name.into(),
        bytes: format!("%PDF-1.4\n{name}\n").into_bytes(),
    };

    let outcomes = app
        .add_from_folder(vec![
            found("Kept.pdf"),
            found("Deleted.pdf"),
            found("New scan.pdf"),
            found("New scan.pdf"),
        ])
        .unwrap();

    assert_eq!(outcomes.len(), 1);
    let CommandResult::DocumentsAdded(added) = &outcomes[0].result else {
        panic!("expected documents added");
    };
    assert_eq!(added.added.len(), 1);
    let view = app.document_view(&added.added[0]).unwrap();
    assert_eq!(view.file_name, "New scan.pdf");
    assert_eq!(view.origin, DocumentOrigin::Folder);
    assert_eq!(view.state, DocumentState::Waiting);
    assert!(app.document_view(&kept).is_ok());
    assert!(
        app.add_from_folder(vec![found("New scan.pdf")])
            .unwrap()
            .is_empty()
    );
}
