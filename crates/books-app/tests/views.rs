//! The documented views, the book's public face for other programs: every column
//! docs/views.md describes is there, in its order and nothing else, and the views add up to
//! what the engine works out.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicU64, Ordering};

use books_app::api::{
    Command, CreateAccount, DatePreset, ExploreMeasure, ExploreQuery, ExploreValue, ExploreView,
    NewSplit, PostTransaction,
};
use books_app::{App, Environment, Identity, NewBook};
use books_domain::{Amount, Scale};
use jiff::Timestamp;
use rusqlite::{Connection, OpenFlags};
use uuid::Uuid;

const DOCUMENT: &str = include_str!("../../../docs/views.md");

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

fn split(account: &str, quantity: &str) -> NewSplit {
    NewSplit {
        id: None,
        account: account.into(),
        quantity: quantity.into(),
        value: None,
        memo: None,
        action: None,
    }
}

fn post(app: &mut App, date: &str, description: &str, splits: Vec<NewSplit>) {
    app.dispatch(Command::PostTransaction(PostTransaction {
        contact: None,
        date: date.into(),
        description: description.into(),
        number: None,
        currency: None,
        notes: None,
        splits,
    }))
    .unwrap();
}

/// A year and a bit of household money, in a book on disk.
fn lived_in() -> (tempfile::TempDir, App) {
    let dir = tempfile::tempdir().unwrap();
    let new = NewBook {
        name: "Household".into(),
        currency: "USD".into(),
        starter_accounts: true,
    };
    let identity = Identity {
        device_id: "device-a".into(),
        actor: "tester".into(),
    };
    let mut app = App::create_with(
        &dir.path().join("book"),
        &new,
        identity,
        Box::<TestEnvironment>::default(),
    )
    .unwrap();
    app.dispatch(Command::CreateAccount(CreateAccount {
        name: "Fresh".into(),
        parent: Some("Groceries".into()),
        kind: None,
        commodity: None,
        code: None,
        placeholder: false,
    }))
    .unwrap();
    post(
        &mut app,
        "2025-01-01",
        "Opening",
        vec![
            split("Checking", "1000.00"),
            split("Opening balances", "-1000.00"),
        ],
    );
    for month in 1..=12 {
        let day = |d: u8| format!("2025-{month:02}-{d:02}");
        post(
            &mut app,
            &day(1),
            "Pay",
            vec![
                split("Checking", "2600.00"),
                split("Salary", "-3000.00"),
                split("Other expenses", "400.00"),
            ],
        );
        post(
            &mut app,
            &day(3),
            "Rent",
            vec![split("Housing", "1200.00"), split("Checking", "-1200.00")],
        );
        post(
            &mut app,
            &day(9),
            "Market",
            vec![split("Fresh", "150.25"), split("Credit card", "-150.25")],
        );
        post(
            &mut app,
            &day(20),
            "Card",
            vec![split("Credit card", "150.25"), split("Checking", "-150.25")],
        );
    }
    post(
        &mut app,
        "2026-01-01",
        "Pay",
        vec![split("Checking", "3100.00"), split("Salary", "-3100.00")],
    );
    (dir, app)
}

fn read_only(dir: &tempfile::TempDir) -> Connection {
    Connection::open_with_flags(
        dir.path().join("book").join("book.db"),
        OpenFlags::SQLITE_OPEN_READ_ONLY,
    )
    .unwrap()
}

/// Each view the document describes, with its columns in order.
fn documented() -> Vec<(String, Vec<String>)> {
    let mut views: Vec<(String, Vec<String>)> = Vec::new();
    for line in DOCUMENT.lines() {
        if let Some(name) = line
            .strip_prefix("## `")
            .and_then(|rest| rest.strip_suffix('`'))
        {
            views.push((name.to_owned(), Vec::new()));
        } else if let Some(rest) = line.strip_prefix("| `")
            && let Some((column, _)) = rest.split_once('`')
            && let Some((_, columns)) = views.last_mut()
        {
            columns.push(column.to_owned());
        }
    }
    views
}

#[test]
fn every_documented_column_is_there_in_order_and_nothing_else() {
    let (dir, _app) = lived_in();
    let conn = read_only(&dir);
    let views = documented();
    let names: Vec<&str> = views.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(
        names,
        [
            "report_accounts",
            "report_transactions",
            "report_splits",
            "report_months",
            "report_prices"
        ]
    );
    let in_book: BTreeSet<String> = conn
        .prepare("SELECT name FROM sqlite_schema WHERE type = 'view'")
        .unwrap()
        .query_map([], |row| row.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert_eq!(
        in_book,
        names
            .iter()
            .map(|name| (*name).to_owned())
            .collect::<BTreeSet<_>>()
    );
    for (view, columns) in &views {
        let actual: Vec<String> = conn
            .prepare("SELECT name FROM pragma_table_info(?1) ORDER BY cid")
            .unwrap()
            .query_map([view], |row| row.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(&actual, columns, "{view}");
    }
}

fn explore(app: &App, rows: &[&str], accounts: &[&str], measure: ExploreMeasure) -> ExploreView {
    app.explore_view(&ExploreQuery {
        rows: rows.iter().map(|row| (*row).to_owned()).collect(),
        accounts: accounts
            .iter()
            .map(|account| (*account).to_owned())
            .collect(),
        measure,
        preset: Some(DatePreset::LastYear),
        today: Some("2026-11-21".into()),
        ..Default::default()
    })
    .unwrap()
}

fn minor(text: &str) -> i64 {
    Amount::parse_decimal(text, Scale::new(2).unwrap())
        .unwrap()
        .minor()
}

/// Each line's first key in words, with its total.
fn totals(view: &ExploreView) -> BTreeMap<String, i64> {
    view.lines
        .iter()
        .map(|line| {
            let key = match &line.keys[0].value {
                ExploreValue::Account(account) => account.account.path.clone(),
                ExploreValue::Other(account) => account.path.clone(),
                other => format!("{other:?}"),
            };
            let total = line.figures.last().cloned().flatten().unwrap_or_default();
            (key, minor(&total))
        })
        .collect()
}

fn grouped(conn: &Connection, sql: &str) -> BTreeMap<String, i64> {
    conn.prepare(sql)
        .unwrap()
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
}

#[test]
fn the_views_add_up_to_what_the_engine_works_out() {
    let (dir, app) = lived_in();
    let conn = read_only(&dir);

    // Every account's year, as the Explorer adds it up and as the splits and months do.
    let engine = totals(&explore(&app, &["account"], &[], ExploreMeasure::Total));
    let splits = grouped(
        &conn,
        "SELECT account, SUM(amount) FROM report_splits
          WHERE year = 2025 AND closing = 0 GROUP BY account HAVING COUNT(*) > 0",
    );
    let months = grouped(
        &conn,
        "SELECT account, SUM(amount) FROM report_months
          WHERE month BETWEEN '2025-01' AND '2025-12' GROUP BY account",
    );
    assert_eq!(splits, engine);
    // A month whose splits come to nought is not kept: the card, charged and paid each month.
    let moved: BTreeMap<String, i64> = engine
        .iter()
        .filter(|(_, total)| **total != 0)
        .map(|(account, total)| (account.clone(), *total))
        .collect();
    assert_eq!(months, moved);
    assert_eq!(engine.get("Liabilities:Credit card"), Some(&0));
    assert_eq!(engine.get("Income:Salary"), Some(&3_600_000));
    assert_eq!(engine.get("Expenses:Groceries:Fresh"), Some(&180_300));

    // The decimal amount is the amount in units.
    let decimal: f64 = conn
        .query_row(
            "SELECT SUM(decimal_amount) FROM report_splits WHERE account = 'Expenses:Housing'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert!((decimal - 14_400.0).abs() < 1e-6);

    // Where the checking account's money came from and went, by the other account.
    let others = totals(&explore(
        &app,
        &["other"],
        &["Checking"],
        ExploreMeasure::Total,
    ));
    let other_accounts = grouped(
        &conn,
        "SELECT other_account, SUM(amount) FROM report_splits
          WHERE account = 'Assets:Checking' AND year = 2025 AND other_account IS NOT NULL
          GROUP BY other_account",
    );
    let engine_others: BTreeMap<String, i64> = others
        .into_iter()
        .filter(|(key, _)| !key.starts_with("Several"))
        .collect();
    assert_eq!(other_accounts, engine_others);

    // As many transactions as the Explorer counts.
    let counted = explore(&app, &["account:1"], &[], ExploreMeasure::Transactions);
    let transactions: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM report_transactions WHERE year = 2025",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(
        counted.totals.last().cloned().flatten(),
        Some(transactions.to_string())
    );

    // Every account, with its path and level.
    let accounts = grouped(&conn, "SELECT path, level FROM report_accounts");
    assert_eq!(accounts.get("Expenses"), Some(&1));
    assert_eq!(accounts.get("Expenses:Groceries:Fresh"), Some(&3));
    let tops = grouped(
        &conn,
        "SELECT path, sign FROM report_accounts WHERE level = 1",
    );
    assert_eq!(tops.get("Income"), Some(&-1));
    assert_eq!(tops.get("Assets"), Some(&1));
}
