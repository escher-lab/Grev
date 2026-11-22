//! How fast documents are found by what they say, on a book with many documents read:
//!
//!   cargo run --release -p books-app --example search-speed -- <book> [<filter>...]
//!
//! It times the documents list under each filter, given or a standard few, after a first
//! answer has worked out what the list keeps; the Keeping tab's answers; and the register's
//! `document:no` for Assets:Checking, or the account SEARCH_SPEED_ACCOUNT names. Nothing in the
//! book changes.

use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Instant;

use books_app::api::{DocumentsQuery, RegisterQuery};
use books_app::{App, Identity};

/// Filters a person might type: a word on every receipt, a word from some suppliers' names,
/// the start of one, a phrase, the terms, and a word found nowhere.
const FILTERS: &[&str] = &[
    "total",
    "lantern",
    "lant",
    "\"tea rooms\"",
    "supplier:kite",
    "kind:receipt amount>50",
    "total from:2026-01 linked:no",
    "zqxjv",
];

fn query(filter: &str) -> DocumentsQuery {
    DocumentsQuery {
        filter: filter.to_owned(),
        state: None,
        kind: None,
        offset: 0,
        limit: 200,
        locale: Some("en-US".to_owned()),
        review: None,
    }
}

fn milliseconds(started: Instant) -> f64 {
    started.elapsed().as_secs_f64() * 1000.0
}

/// Runs `work` seven times, and gives the time in the middle and the longest.
fn timed(mut work: impl FnMut()) -> (f64, f64) {
    let mut times: Vec<f64> = (0..7)
        .map(|_| {
            let started = Instant::now();
            work();
            milliseconds(started)
        })
        .collect();
    times.sort_by(f64::total_cmp);
    (times[times.len() / 2], times[times.len() - 1])
}

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let Some(dir) = args.next().map(PathBuf::from) else {
        eprintln!("search-speed: give the book's folder");
        return ExitCode::FAILURE;
    };
    let given: Vec<String> = args.collect();
    let filters: Vec<&str> = if given.is_empty() {
        FILTERS.to_vec()
    } else {
        given.iter().map(String::as_str).collect()
    };
    let identity = Identity {
        device_id: "search-speed".to_owned(),
        actor: "search-speed".to_owned(),
    };
    let app = match App::open(&dir, identity) {
        Ok(app) => app,
        Err(error) => {
            eprintln!("search-speed: {error}");
            return ExitCode::FAILURE;
        }
    };

    let started = Instant::now();
    let first = app.documents_view(&query("")).expect("the list");
    println!(
        "{} documents ({} waiting); the list's first answer: {:.0} ms",
        first.total_count,
        first.waiting,
        milliseconds(started)
    );
    let (middle, most) = timed(|| {
        app.documents_view(&query("")).expect("the list");
    });
    println!(
        "{:<32} {:>6} kept: {middle:>6.1} ms in the middle, {most:>6.1} ms at most",
        "(no filter)", first.match_count
    );

    for filter in filters {
        let found = app.documents_view(&query(filter)).expect("the list");
        let (middle, most) = timed(|| {
            app.documents_view(&query(filter)).expect("the list");
        });
        println!(
            "{filter:<32} {:>6} kept: {middle:>6.1} ms in the middle, {most:>6.1} ms at most",
            found.match_count
        );
    }

    // The Keeping tab: each kind's period and what is past it, the room taken, and the files
    // no document holds.
    let (middle, most) = timed(|| {
        app.keeping_view().expect("the keeping view");
    });
    println!("The keeping periods: {middle:.1} ms in the middle, {most:.1} ms at most");
    let started = Instant::now();
    let space = app.document_space_view().expect("the room taken");
    println!(
        "The room taken, {} originals and a cache of {} MB: {:.0} ms",
        space.originals.count,
        space.cache_kilobytes / 1024,
        milliseconds(started)
    );
    let (middle, most) = timed(|| {
        app.loose_originals_view().expect("the loose originals");
    });
    println!("The files no document holds: {middle:.1} ms in the middle, {most:.1} ms at most");

    // Spending with no receipt, in the account the receipts were paid from.
    let account =
        std::env::var("SEARCH_SPEED_ACCOUNT").unwrap_or_else(|_| "Assets:Checking".into());
    let register = |filter: &str| RegisterQuery {
        account: account.clone(),
        filter: filter.to_owned(),
        offset: 0,
        limit: 100,
        ..Default::default()
    };
    if app.register_view(&register("")).is_ok() {
        let kept = app
            .register_view(&register("document:no"))
            .expect("the register");
        let (middle, most) = timed(|| {
            app.register_view(&register("document:yes"))
                .expect("the register");
            app.register_view(&register("document:no"))
                .expect("the register");
        });
        println!(
            "The register of {account}, document:no: {} of {} kept, {:.1} ms in the middle, {:.1} ms at most",
            kept.match_count,
            kept.total_count,
            middle / 2.0,
            most / 2.0
        );
    }
    ExitCode::SUCCESS
}
