//! How fast the review of documents answers, on a book with many documents waiting, and how
//! often it is right:
//!
//!   cargo run --release -p books-app --example review-speed -- <book> [<receipts>]
//!
//! It times the documents list's first answer, which works out every waiting document's
//! proposal; a later answer; one document's review and its first page; and the list again
//! after a change to the book, which is then undone. The book is otherwise left as it was.
//!
//! Given the folder `books sample-documents --book` wrote, it also checks each waiting
//! document's proposal against the transaction its receipt was made for, if any.

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Instant;

use books_app::api::{
    Command, ConfirmAction, ConfirmDocument, ConfirmedFields, DocumentKind, DocumentReviewQuery,
    DocumentRowView, DocumentState, DocumentsQuery, ReviewStatus,
};
use books_app::{App, Identity};

fn waiting(limit: u32) -> DocumentsQuery {
    window(0, limit)
}

fn window(offset: u32, limit: u32) -> DocumentsQuery {
    DocumentsQuery {
        filter: String::new(),
        state: Some(DocumentState::Waiting),
        kind: None,
        offset,
        limit,
        locale: Some("en-US".to_owned()),
        review: None,
    }
}

/// Checks each waiting document's proposal against what its receipt was made for.
fn check(app: &App, folder: &Path) {
    let mut rows: Vec<DocumentRowView> = Vec::new();
    loop {
        let page = app
            .documents_view(&window(rows.len() as u32, 500))
            .expect("the list");
        if page.rows.is_empty() {
            break;
        }
        rows.extend(page.rows);
    }
    // For a transaction in the book: surely it, rightly or wrongly; to check, with it among
    // those offered; or missed. For none: drafted or left needing details, or wrongly sure.
    let (mut sure, mut wrong, mut check, mut missed) = (0, 0, 0, 0);
    let (mut none, mut none_sure, mut none_ready) = (0, 0, 0);
    for row in &rows {
        let truth = folder.join(Path::new(&row.file_name).with_extension("json"));
        let Ok(text) = std::fs::read_to_string(&truth) else {
            continue;
        };
        let Ok(said) = serde_json::from_str::<serde_json::Value>(&text) else {
            continue;
        };
        let made_for = said["transaction"].as_str().map(str::to_owned);
        let review = app
            .document_review(&DocumentReviewQuery {
                id: row.id.clone(),
                locale: Some("en-US".to_owned()),
            })
            .expect("a review");
        let offered = |id: &str| review.candidates.iter().any(|c| c.transaction.id == id);
        let first = review.candidates.first().map(|c| c.transaction.id.as_str());
        match (made_for.as_deref(), review.status) {
            (Some(id), ReviewStatus::Matches) if first == Some(id) => sure += 1,
            (Some(_), ReviewStatus::Matches) => wrong += 1,
            (Some(id), ReviewStatus::Check) if offered(id) => check += 1,
            (Some(_), _) => missed += 1,
            (None, ReviewStatus::Matches) => {
                none += 1;
                none_sure += 1;
            }
            (None, ReviewStatus::Ready) => {
                none += 1;
                none_ready += 1;
            }
            (None, _) => none += 1,
        }
    }
    println!(
        "Receipts for a transaction in the book: {} surely matched to it, {} to check with it \
         offered, {} wrongly sure, {} missed",
        sure, check, wrong, missed
    );
    println!(
        "Receipts for none: {} in all, {} ready to enter, {} wrongly sure",
        none, none_ready, none_sure
    );
}

fn milliseconds(started: Instant) -> f64 {
    started.elapsed().as_secs_f64() * 1000.0
}

fn main() -> ExitCode {
    let Some(dir) = std::env::args().nth(1).map(PathBuf::from) else {
        eprintln!("review-speed: give the book's folder");
        return ExitCode::FAILURE;
    };
    let identity = Identity {
        device_id: "review-speed".to_owned(),
        actor: "review-speed".to_owned(),
    };
    let started = Instant::now();
    let mut app = match App::open(&dir, identity) {
        Ok(app) => app,
        Err(error) => {
            eprintln!("review-speed: {error}");
            return ExitCode::FAILURE;
        }
    };
    println!("Opening the book: {:.0} ms", milliseconds(started));

    let started = Instant::now();
    let first = app.documents_view(&waiting(200)).expect("the list");
    println!(
        "The list's first answer, {} waiting ({} match, {} to check, {} ready, {} need details): {:.0} ms",
        first.waiting,
        first.review.matches,
        first.review.check,
        first.review.ready,
        first.review.needs_details,
        milliseconds(started)
    );
    let mut later = Vec::new();
    for _ in 0..5 {
        let started = Instant::now();
        app.documents_view(&waiting(200)).expect("the list");
        later.push(milliseconds(started));
    }
    println!(
        "Later answers: {:.1} to {:.1} ms",
        later.iter().copied().fold(f64::MAX, f64::min),
        later.iter().copied().fold(0.0, f64::max)
    );

    let mut reviews = Vec::new();
    let mut pages = Vec::new();
    for row in first.rows.iter().take(50) {
        let started = Instant::now();
        app.document_review(&DocumentReviewQuery {
            id: row.id.clone(),
            locale: Some("en-US".to_owned()),
        })
        .expect("a review");
        reviews.push(milliseconds(started));
        let started = Instant::now();
        app.document_page(&row.id, 1).expect("a page");
        pages.push(milliseconds(started));
    }
    reviews.sort_by(f64::total_cmp);
    pages.sort_by(f64::total_cmp);
    let middle = |list: &[f64]| list.get(list.len() / 2).copied().unwrap_or(0.0);
    let most = |list: &[f64]| list.last().copied().unwrap_or(0.0);
    println!(
        "One document's review, {} of them: {:.1} ms in the middle, {:.1} ms at most",
        reviews.len(),
        middle(&reviews),
        most(&reviews)
    );
    println!(
        "Its first page with its picture: {:.1} ms in the middle, {:.1} ms at most",
        middle(&pages),
        most(&pages)
    );

    if let Some(folder) = std::env::args().nth(2).map(PathBuf::from) {
        check(&app, &folder);
    }

    // A change to the book: one document filed. Every proposal is worked out again, from the
    // field rules' findings kept from before.
    if let Some(row) = first.rows.first() {
        app.dispatch(Command::ConfirmDocument(ConfirmDocument {
            id: row.id.clone(),
            fields: ConfirmedFields {
                kind: DocumentKind::Receipt,
                issued_on: row.issued_on.clone(),
                due_on: None,
                supplier: row.supplier.clone(),
                number: None,
                currency: row.currency.clone(),
                total: row.total.clone(),
                tax: None,
            },
            action: ConfirmAction::File,
        }))
        .expect("filing a document");
        let started = Instant::now();
        app.documents_view(&waiting(200)).expect("the list");
        println!(
            "The list after a change to the book: {:.0} ms",
            milliseconds(started)
        );
        app.dispatch(Command::Undo).expect("undoing it");
    }
    ExitCode::SUCCESS
}
