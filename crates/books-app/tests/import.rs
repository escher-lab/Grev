//! Making a book from a GnuCash file, then living in it.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use books_app::api::{
    Command, CommandResult, DeleteTransaction, EditTransaction, NewSplit, RegisterQuery,
};
use books_app::{App, Environment, Identity};
use books_domain::ErrorCode;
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

fn identity() -> Identity {
    Identity {
        device_id: "device-a".into(),
        actor: "tester".into(),
    }
}

fn fixture() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../books-import/tests/fixtures/household.gnucash")
}

fn imported() -> (tempfile::TempDir, App, books_app::api::ImportReport) {
    let dir = tempfile::tempdir().unwrap();
    let (app, report) = App::import_gnucash_with(
        &dir.path().join("household"),
        &fixture(),
        identity(),
        Box::<TestEnvironment>::default(),
    )
    .unwrap();
    (dir, app, report)
}

fn checking_rows(app: &App) -> books_app::api::RegisterView {
    app.register_view(&RegisterQuery {
        account: "Assets:Checking".into(),
        filter: String::new(),
        offset: 0,
        limit: 100,
        ..Default::default()
    })
    .unwrap()
}

#[test]
fn an_imported_book_opens_with_gnucash_s_accounts_and_balances() {
    let (_dir, app, report) = imported();

    assert_eq!(report.source, "household.gnucash");
    assert_eq!(report.format, "xml");
    assert_eq!(
        (
            report.accounts,
            report.transactions,
            report.splits,
            report.balances_checked
        ),
        (20, 11, 23, 20)
    );
    assert_eq!(report.prices, 2);
    assert!(
        !report
            .notes
            .iter()
            .any(|note| note.code.starts_with("import.price"))
    );

    let book = app.book_view().unwrap();
    assert_eq!(book.name, "household");
    assert_eq!(book.base_currency.code, "USD");

    let accounts = app.accounts_view().unwrap();
    let find = |path: &str| {
        accounts
            .accounts
            .iter()
            .find(|account| account.path == path)
            .unwrap_or_else(|| panic!("no account at {path}"))
    };
    assert_eq!(find("Assets:Checking").balance, "1695.30");
    assert_eq!(find("Assets:Brokerage").balance, "10.0000");
    assert_eq!(find("Assets:Brokerage").commodity.code, "ACME");
    assert_eq!(find("Assets:Old Fund").balance, "1.03125");
    assert_eq!(find("Liabilities:Visa").balance, "25.00");
    assert_eq!(find("Income:Salary").balance, "2500.00");
    assert_eq!(find("Imbalance-USD").balance, "-5.00");
    assert!(find("Assets:Cash").hidden);

    let register = checking_rows(&app);
    assert_eq!(register.rows[0].description, "Opening balance");
    assert_eq!(register.rows[0].date, "2025-12-31");
    assert_eq!(register.rows.last().unwrap().balance, "1695.30");
    assert_eq!(register.reconciled, "988.00");

    let verify = app.verify_view().unwrap();
    assert!(verify.healthy, "{:?}", verify.problems);
}

#[test]
fn the_import_is_one_entry_in_the_history_and_cannot_be_undone() {
    let (_dir, mut app, _) = imported();

    let history = app.history_view(10).unwrap();
    assert_eq!(history.entries.len(), 1);
    assert_eq!(history.entries[0].change_set.command, "book.import");
    assert_eq!(history.entries[0].change_set.detail, "household.gnucash");

    let outcome = app.dispatch(Command::Undo).unwrap();
    assert_eq!(outcome.result, CommandResult::NothingToUndo);
}

#[test]
fn a_reconciled_split_is_only_changed_once_the_person_confirms() {
    let (_dir, mut app, _) = imported();
    let opening = checking_rows(&app).rows[0].transaction_id.clone();
    let view = app.transaction_view(&opening).unwrap();

    let edit = |confirm: bool| EditTransaction {
        id: view.id.clone(),
        date: view.date.clone(),
        description: view.description.clone(),
        number: None,
        notes: None,
        currency: None,
        splits: view
            .splits
            .iter()
            .map(|split| NewSplit {
                id: Some(split.id.clone()),
                account: split.account_id.clone(),
                quantity: if split.quantity.starts_with('-') {
                    "-1200.00".into()
                } else {
                    "1200.00".into()
                },
                value: None,
                memo: None,
                action: None,
            })
            .collect(),
        confirm_reconciled: confirm,
    };

    let refused = app
        .dispatch(Command::EditTransaction(edit(false)))
        .unwrap_err();
    assert_eq!(refused.code(), "transaction.reconciled");
    assert!(refused.to_string().contains("Assets:Checking"));

    let deleted = app
        .dispatch(Command::DeleteTransaction(DeleteTransaction {
            id: opening.clone(),
            confirm_reconciled: false,
        }))
        .unwrap_err();
    assert_eq!(deleted.code(), "transaction.reconciled");

    app.dispatch(Command::EditTransaction(edit(true))).unwrap();
    assert_eq!(
        app.transaction_view(&opening).unwrap().splits[0].quantity,
        "1200.00"
    );

    // Undo takes it back to what GnuCash had.
    app.dispatch(Command::Undo).unwrap();
    assert_eq!(
        app.transaction_view(&opening).unwrap().splits[0].quantity,
        "1000.00"
    );
}

#[test]
fn a_book_imported_once_reopens_from_disk_unchanged() {
    let (dir, app, _) = imported();
    let before = app.accounts_view().unwrap();
    drop(app);

    let reopened = App::open(&dir.path().join("household"), identity()).unwrap();

    assert_eq!(reopened.accounts_view().unwrap(), before);
}

#[test]
fn a_file_that_is_not_a_gnucash_book_leaves_nothing_behind() {
    let dir = tempfile::tempdir().unwrap();
    let notes = dir.path().join("notes.txt");
    std::fs::write(&notes, "eggs, milk").unwrap();
    let target = dir.path().join("book");

    let refused = App::import_gnucash(&target, &notes, identity())
        .err()
        .unwrap();

    assert_eq!(refused.code(), "import.not_gnucash");
    assert!(!target.join("book.db").exists());
}

#[test]
fn a_gnucash_book_s_schedules_come_across_ready_to_go_on() {
    use books_app::api::{ScheduleDay, ScheduleEntryKind};

    let dir = tempfile::tempdir().unwrap();
    let file = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../books-import/tests/fixtures/scheduled.gnucash");
    let (mut app, report) = App::import_gnucash_with(
        &dir.path().join("scheduled"),
        &file,
        identity(),
        Box::<TestEnvironment>::default(),
    )
    .unwrap();
    assert_eq!(report.schedules, 3);

    let view = app
        .schedules_view(&ScheduleDay {
            today: Some("2026-11-29".into()),
        })
        .unwrap();
    let listed: Vec<(&str, Option<&str>, ScheduleEntryKind)> = view
        .schedules
        .iter()
        .map(|schedule| {
            (
                schedule.description.as_str(),
                schedule.next.as_deref(),
                schedule.entry,
            )
        })
        .collect();
    assert_eq!(
        listed,
        [
            ("Home insurance", Some("2026-03-15"), ScheduleEntryKind::Ask),
            ("Rent", Some("2026-11-01"), ScheduleEntryKind::Ask),
            ("Salary", Some("2026-11-30"), ScheduleEntryKind::Automatic),
        ]
    );
    // Insurance from March, rent from November, and pay two days ahead of the 30th.
    let due: Vec<&str> = view.due.iter().map(|due| due.date.as_str()).collect();
    assert_eq!(due, ["2026-03-15", "2026-11-01", "2026-11-30"]);

    let outcome = app
        .dispatch(Command::EnterDueSchedules(ScheduleDay {
            today: Some("2026-11-29".into()),
        }))
        .unwrap();
    assert!(matches!(
        outcome.result,
        CommandResult::DueSchedulesEntered(ref counted) if counted.count == 1
    ));
    let verified = app.verify_view().unwrap();
    assert!(verified.healthy, "{:?}", verified.problems);
}

#[test]
fn a_gnucash_book_s_budgets_come_across_and_set_against_its_transactions() {
    use books_app::api::{BudgetQuery, BudgetSpan};

    let dir = tempfile::tempdir().unwrap();
    let file = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../books-import/tests/fixtures/budgeted.gnucash");
    let (app, report) = App::import_gnucash_with(
        &dir.path().join("budgeted"),
        &file,
        identity(),
        Box::<TestEnvironment>::default(),
    )
    .unwrap();
    assert_eq!(report.budgets, 3);

    let budgets = app.budgets_view().unwrap().budgets;
    let names: Vec<&str> = budgets.iter().map(|budget| budget.name.as_str()).collect();
    assert_eq!(names, ["2026", "Quarterly", "Yearly"]);
    let year = &budgets[0];
    assert_eq!((year.lines, year.ends_on.as_str()), (3, "2026-12-31"));

    // January: the shopping in the file set against what was planned for it.
    let january = app
        .budget_view(&BudgetQuery {
            id: year.id.clone(),
            period: Some(0),
            span: BudgetSpan::Period,
            today: Some("2026-11-18".into()),
        })
        .unwrap();
    let groceries = january
        .rows
        .iter()
        .find(|row| row.account.path == "Expenses:Groceries")
        .unwrap();
    assert_eq!(
        (
            groceries.budget.as_deref(),
            groceries.actual.as_deref(),
            groceries.left.as_deref()
        ),
        (Some("600.00"), Some("54.20"), Some("545.80"))
    );
    // Pay planned reads as a positive figure, as income does everywhere in the app.
    assert_eq!(january.income.budget, "3850.00");
    assert_eq!(january.spending.budget, "2050.00");
    let verified = app.verify_view().unwrap();
    assert!(verified.healthy, "{:?}", verified.problems);
}
