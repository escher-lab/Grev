//! Making a book from a GnuCash file, then living in it.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use books_app::api::{
    Command, CommandResult, DeleteTransaction, EditTransaction, NewSplit, RegisterQuery,
};
use books_app::{App, Environment, Identity};
use books_domain::ErrorCode;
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

/// The same, for somebody in Berlin.
#[derive(Default)]
struct InBerlin(TestEnvironment);

impl Environment for InBerlin {
    fn now(&self) -> Timestamp {
        self.0.now()
    }

    fn new_uuid(&self) -> Uuid {
        self.0.new_uuid()
    }

    fn time_zone(&self) -> TimeZone {
        TimeZone::get("Europe/Berlin").unwrap()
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
fn an_older_entry_has_the_day_it_was_where_the_person_is() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("older.gnucash");
    // Before 2.6, GnuCash kept a day as its midnight: here 2 March 2009 in Berlin.
    rusqlite::Connection::open(&file)
        .unwrap()
        .execute_batch(
            r#"
            CREATE TABLE books (guid, root_account_guid, root_template_guid);
            CREATE TABLE commodities (guid, namespace, mnemonic, fullname, cusip, fraction,
                                      quote_flag);
            CREATE TABLE accounts (guid, name, account_type, commodity_guid, parent_guid, code,
                                   description, hidden, placeholder);
            CREATE TABLE transactions (guid, currency_guid, num, post_date, enter_date,
                                       description);
            CREATE TABLE splits (guid, tx_guid, account_guid, memo, action, reconcile_state,
                                 value_num, value_denom, quantity_num, quantity_denom, lot_guid);
            CREATE TABLE slots (id INTEGER PRIMARY KEY, obj_guid, name, slot_type, int64_val,
                                string_val, timespec_val, guid_val, numeric_val_num,
                                numeric_val_denom, gdate_val);
            INSERT INTO books VALUES ('b1000000000000000000000000000000',
                                      'a1000000000000000000000000000000', NULL);
            INSERT INTO commodities VALUES ('c1000000000000000000000000000001', 'CURRENCY', 'EUR',
                                            'Euro', '978', 100, 0);
            INSERT INTO accounts VALUES
              ('a1000000000000000000000000000000', 'Root Account', 'ROOT', NULL, NULL, '', '', 0, 0),
              ('a1000000000000000000000000000001', 'Assets', 'ASSET',
               'c1000000000000000000000000000001', 'a1000000000000000000000000000000', '', '', 0, 0),
              ('a1000000000000000000000000000002', 'Checking', 'BANK',
               'c1000000000000000000000000000001', 'a1000000000000000000000000000001', '', '', 0, 0),
              ('a1000000000000000000000000000003', 'Rent', 'EXPENSE',
               'c1000000000000000000000000000001', 'a1000000000000000000000000000000', '', '', 0, 0);
            INSERT INTO transactions VALUES
              ('e1000000000000000000000000000001', 'c1000000000000000000000000000001', '',
               '2009-03-01 23:00:00', '2009-03-02 09:00:00', 'March rent');
            INSERT INTO splits VALUES
              ('f1000000000000000000000000000001', 'e1000000000000000000000000000001',
               'a1000000000000000000000000000003', '', '', 'n', 95000, 100, 95000, 100, NULL),
              ('f1000000000000000000000000000002', 'e1000000000000000000000000000001',
               'a1000000000000000000000000000002', '', '', 'n', -95000, 100, -95000, 100, NULL);
            "#,
        )
        .unwrap();
    let (app, _report) = App::import_gnucash_with(
        &dir.path().join("book"),
        &file,
        identity(),
        Box::<InBerlin>::default(),
    )
    .unwrap();
    assert_eq!(checking_rows(&app).rows[0].date, "2009-03-02");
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
        contact: None,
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

/// A sale as the test reads it: account, lot, shares, proceeds, cost and gain.
type SaleLine<'a> = (
    &'a str,
    Option<&'a str>,
    &'a str,
    &'a str,
    &'a str,
    Option<&'a str>,
);

#[test]
fn a_gnucash_book_s_lots_and_gains_come_across_and_its_posted_gains_are_checked() {
    use books_app::api::{AccountRole, CostBasis, LotsQuery};

    let dir = tempfile::tempdir().unwrap();
    let file = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../books-import/tests/fixtures/investments.gnucash");
    let (app, report) = App::import_gnucash_with(
        &dir.path().join("investing"),
        &file,
        identity(),
        Box::<TestEnvironment>::default(),
    )
    .unwrap();
    assert_eq!(report.lots, 4);
    let note = |code: &str| {
        report
            .notes
            .iter()
            .find(|note| note.code == code)
            .unwrap_or_else(|| panic!("no note {code}"))
    };
    assert_eq!(note("import.gains_joined").count, 2);
    assert_eq!(note("import.lot_titles").count, 2);
    // The second piece's gain was posted ten short of what its lot gives; the fund's gain,
    // posted inside its sale, agrees.
    let differ = note("import.gains_differ");
    assert_eq!(differ.count, 1);
    assert_eq!(
        differ.detail,
        "Sold PBMN on 2025-08-01: posted 640.00, worked out 650.00"
    );
    let codes: Vec<&str> = report.notes.iter().map(|note| note.code.as_str()).collect();
    let mut sorted = codes.clone();
    sorted.sort_unstable();
    assert_eq!(codes, sorted, "notes come in order of their codes");

    // Each sale takes the lots GnuCash's lots gave it.
    let lots = app.lots_view(&LotsQuery { account: None }).unwrap();
    let sales: Vec<SaleLine<'_>> = lots
        .sales
        .iter()
        .map(|sale| {
            (
                sale.account.path.as_str(),
                sale.lot.as_deref(),
                sale.shares.as_str(),
                sale.proceeds.as_str(),
                sale.cost.as_str(),
                sale.gain.as_deref(),
            )
        })
        .collect();
    assert_eq!(
        sales,
        [
            (
                "Assets:PBMN",
                Some("f5000000-0000-0000-0000-000000000201"),
                "10.0000",
                "1500.00",
                "1000.00",
                Some("500.00")
            ),
            (
                "Assets:PBMN",
                Some("f5000000-0000-0000-0000-000000000301"),
                "5.0000",
                "750.00",
                "600.00",
                Some("150.00")
            ),
            (
                "Assets:QBIX",
                Some("f5000000-0000-0000-0000-000000000801"),
                "5.000",
                "200.00",
                "150.00",
                Some("50.00")
            ),
        ]
    );

    // What is held after the two-for-one split and the purchase made with trading accounts,
    // which hold the share only to balance it and are no holding.
    let holdings = app.holdings_view().unwrap();
    let held: Vec<(&str, &str, Option<&str>, CostBasis)> = holdings
        .holdings
        .iter()
        .map(|holding| {
            (
                holding.account.path.as_str(),
                holding.shares.as_str(),
                holding.cost.as_deref(),
                holding.method,
            )
        })
        .collect();
    assert_eq!(
        held,
        [
            ("Assets:PBMN", "12.0000", Some("920.00"), CostBasis::Chosen),
            ("Assets:QBIX", "5.000", Some("100.00"), CostBasis::Chosen),
        ]
    );

    let settings = app.investment_settings_view().unwrap();
    let accounts: Vec<(&str, Option<CostBasis>, AccountRole)> = settings
        .accounts
        .iter()
        .map(|account| {
            (
                account.account.path.as_str(),
                account.cost_basis,
                account.role,
            )
        })
        .collect();
    assert_eq!(
        accounts,
        [
            ("Assets:PBMN", Some(CostBasis::Chosen), AccountRole::None),
            ("Assets:QBIX", Some(CostBasis::Chosen), AccountRole::None),
            ("Income:Capital Gains", None, AccountRole::Gains),
            ("Orphaned Gains-USD", None, AccountRole::Gains),
        ]
    );

    let verified = app.verify_view().unwrap();
    assert!(verified.healthy, "{:?}", verified.problems);
}
