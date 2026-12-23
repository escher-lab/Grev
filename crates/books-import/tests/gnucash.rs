//! Reading GnuCash books and planning their import.

use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};

use books_domain::{AccountKind, Date, ErrorCode, PriceSource, ReconcileState};
use books_import::gnucash::{self, Format, Rational};
use books_import::{ImportError, ImportPlan, plan};
use jiff::ZonedDateTime;
use jiff::tz::TimeZone;
use uuid::Uuid;

fn fixture() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/household.gnucash")
}

fn now() -> ZonedDateTime {
    "2026-11-17T12:00:00+00:00[UTC]".parse().unwrap()
}

fn planned(path: &Path) -> ImportPlan {
    let book = gnucash::read(path, &TimeZone::UTC).unwrap();
    let mut next = 0_u128;
    let mut new_id = || {
        next += 1;
        Uuid::from_u128(0xFFFF_0000_0000 + next)
    };
    plan(&book, "household", &now(), &mut new_id).unwrap()
}

fn guid(text: &str) -> Uuid {
    Uuid::parse_str(text).unwrap()
}

/// Each planned account's own balance, by path.
fn balances(plan: &ImportPlan) -> HashMap<String, i64> {
    let names: HashMap<_, _> = plan
        .accounts
        .iter()
        .map(|(account, _)| (account.id, (account.parent, account.name.clone())))
        .collect();
    let path_of = |id| {
        let mut parts = Vec::new();
        let mut current = Some(id);
        while let Some(id) = current {
            let (parent, name) = &names[&id];
            parts.push(name.clone());
            current = *parent;
        }
        parts.reverse();
        parts.join(":")
    };
    plan.accounts
        .iter()
        .map(|(account, _)| {
            (
                path_of(account.id),
                plan.expected_balances
                    .get(&account.id)
                    .copied()
                    .unwrap_or(0),
            )
        })
        .collect()
}

fn note(plan: &ImportPlan, code: &str) -> u64 {
    plan.report
        .notes
        .iter()
        .find(|note| note.code == code)
        .map_or(0, |note| note.count)
}

// ---------------------------------------------------------------------------------------
// Reading
// ---------------------------------------------------------------------------------------

#[test]
fn an_xml_book_is_read_whole_except_for_templates() {
    let book = gnucash::read(&fixture(), &TimeZone::UTC).unwrap();

    assert_eq!(book.format, Format::Xml);
    assert_eq!(book.commodities.len(), 3);
    let acme = book
        .commodities
        .iter()
        .find(|commodity| commodity.reference.code == "ACME")
        .unwrap();
    assert_eq!(acme.reference.space, "NASDAQ");
    assert_eq!(acme.fraction, Some(10_000));
    // The root is there; the template root inside the templates is not.
    assert_eq!(book.accounts.len(), 20);
    assert!(
        book.accounts
            .iter()
            .all(|account| account.name != "Template Root")
    );
    assert_eq!(book.transactions.len(), 13);

    let checking = book
        .accounts
        .iter()
        .find(|account| account.name == "Checking")
        .unwrap();
    assert_eq!(checking.code, "1010");
    assert_eq!(checking.description, "Everyday account");
    assert_eq!(checking.notes, "Joint with Sam");
    let cash = book
        .accounts
        .iter()
        .find(|account| account.name == "Cash")
        .unwrap();
    assert!(cash.hidden && !cash.placeholder);
    let assets = book
        .accounts
        .iter()
        .find(|account| account.name == "Assets")
        .unwrap();
    assert!(assets.placeholder);

    let pay = &book.transactions[1];
    assert_eq!(pay.description, "Pay & bonus \u{2014} January");
    assert_eq!(pay.number, "1001");
    assert_eq!(pay.posted, Some(Date::constant(2026, 1, 31)));
    assert_eq!(pay.splits[0].state, 'c');
    assert_eq!(pay.splits[1].action, "Salary");

    let groceries = &book.transactions[2];
    // Written at local midnight five hours behind UTC: the date as written is kept.
    assert_eq!(groceries.posted, Some(Date::constant(2026, 2, 2)));
    assert_eq!(
        groceries.entered.unwrap().to_string(),
        "2026-02-02T05:00:00Z"
    );
    assert!(book.transactions[6].voided);

    // The price database, read whole.
    assert_eq!(book.prices.len(), 2);
    let first = &book.prices[0];
    assert_eq!(first.commodity.as_ref().unwrap().code, "ACME");
    assert_eq!(first.currency.as_ref().unwrap().code, "USD");
    assert_eq!(first.date, Some(Date::constant(2026, 2, 10)));
    assert_eq!(first.source, "user:price");
    assert_eq!(
        first.value,
        Some(Rational {
            num: 15000,
            den: 100
        })
    );
    // Read whole, for the plan to bring across where it can.
    assert_eq!((book.schedules.len(), book.templates.len()), (1, 1));
    assert_eq!((book.budgets.len(), book.lots.len()), (1, 1));
    assert_eq!(book.business.customers.len(), 1);
    assert_eq!(book.left_behind, gnucash::LeftBehind::default());
}

#[test]
fn a_business_record_of_a_kind_not_known_is_counted() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("later.gnucash");
    let text = std::fs::read_to_string(fixture()).unwrap().replace(
        "</gnc:book>",
        "<gnc:GncWarehouse version=\"2.0.0\"><a:b>c</a:b></gnc:GncWarehouse>\n</gnc:book>",
    );
    std::fs::write(&path, text).unwrap();

    let plan = planned(&path);
    let business = plan
        .report
        .notes
        .iter()
        .find(|note| note.code == "import.business")
        .unwrap();
    assert_eq!(
        (business.count, business.detail.as_str()),
        (1, "Warehouse 1")
    );
}

#[test]
fn a_compressed_book_reads_exactly_like_the_plain_one() {
    let dir = tempfile::tempdir().unwrap();
    let compressed = dir.path().join("household.gnucash");
    let mut encoder = flate2::write::GzEncoder::new(
        std::fs::File::create(&compressed).unwrap(),
        flate2::Compression::default(),
    );
    encoder
        .write_all(&std::fs::read(fixture()).unwrap())
        .unwrap();
    encoder.finish().unwrap();

    let plain = gnucash::read(&fixture(), &TimeZone::UTC).unwrap();
    let packed = gnucash::read(&compressed, &TimeZone::UTC).unwrap();

    assert_eq!(packed.format, Format::CompressedXml);
    assert_eq!(packed.accounts, plain.accounts);
    assert_eq!(packed.transactions, plain.transactions);
    assert_eq!(packed.left_behind, plain.left_behind);
    assert_eq!(packed.prices, plain.prices);
}

// ---------------------------------------------------------------------------------------
// Planning
// ---------------------------------------------------------------------------------------

#[test]
fn the_plan_keeps_every_figure_exact() {
    let plan = planned(&fixture());
    let balances = balances(&plan);

    assert_eq!(balances["Assets:Checking"], 169_530);
    // Ten shares, at the four places GnuCash keeps Acme in.
    assert_eq!(balances["Assets:Brokerage"], 100_000);
    // Thirty-three thirty-seconds of a unit, which needs five places.
    assert_eq!(balances["Assets:Old Fund"], 103_125);
    assert_eq!(balances["Assets:Euro account"], 10_000);
    assert_eq!(balances["Equity:Opening Balances"], -100_000);
    assert_eq!(balances["Income:Salary"], -250_000);
    // The quantity GnuCash would have scrubbed to match the value.
    assert_eq!(balances["Expenses:Groceries"], 5_420);
    assert_eq!(balances["Expenses:Groceries (2)"], 1_200);
    // 5.00 short, balanced the way GnuCash does it.
    assert_eq!(balances["Imbalance-USD"], -500);
    assert_eq!(balances["Liabilities:Visa"], -2_500);

    let scales: HashMap<&str, u8> = plan
        .commodities
        .iter()
        .map(|commodity| (commodity.code.as_str(), commodity.scale.places()))
        .collect();
    assert_eq!(
        scales,
        HashMap::from([("USD", 2), ("ACME", 4), ("Old_Fund", 5), ("EUR", 2)])
    );
    let base = plan
        .commodities
        .iter()
        .find(|commodity| commodity.id == plan.base_currency)
        .unwrap();
    assert_eq!(base.code, "USD");
}

#[test]
fn the_plan_keeps_gnucash_s_ids_and_reports_what_it_brought_across() {
    let plan = planned(&fixture());

    assert_eq!(plan.report.format, Format::Xml);
    assert_eq!(
        (
            plan.report.commodities,
            plan.report.accounts,
            plan.report.transactions,
            plan.report.splits
        ),
        (4, 20, 11, 23)
    );
    let opening = &plan.transactions[0].0;
    assert_eq!(
        opening.id.as_uuid(),
        guid("e0000000000000000000000000000001")
    );
    assert_eq!(
        opening.splits[0].id.as_uuid(),
        guid("f0000000000000000000000000000101")
    );
    assert_eq!(opening.post_date, Date::constant(2025, 12, 31));
    assert_eq!(opening.splits[0].reconcile, ReconcileState::Reconciled);
    assert_eq!(plan.transactions[0].1.to_string(), "2026-01-02T09:15:00Z");

    let frozen = plan
        .transactions
        .iter()
        .find(|(transaction, _)| transaction.description == "Corner shop")
        .unwrap();
    assert_eq!(frozen.0.splits[0].reconcile, ReconcileState::Reconciled);
    let noted = plan
        .transactions
        .iter()
        .find(|(transaction, _)| transaction.description == "Cash withdrawal")
        .unwrap();
    assert_eq!(noted.0.notes, "For the market");
    let pay = plan
        .transactions
        .iter()
        .find(|(transaction, _)| transaction.number.as_deref() == Some("1001"))
        .unwrap();
    assert_eq!(pay.0.splits[0].reconcile, ReconcileState::Cleared);
}

#[test]
fn the_plan_shapes_accounts_the_way_this_app_needs_them() {
    let plan = planned(&fixture());
    let by_name = |name: &str| {
        plan.accounts
            .iter()
            .find(|(account, _)| account.name == name)
            .unwrap_or_else(|| panic!("no account named {name}"))
    };

    let top: Vec<&str> = plan
        .accounts
        .iter()
        .filter(|(account, _)| account.parent.is_none())
        .map(|(account, _)| account.name.as_str())
        .collect();
    assert_eq!(
        top,
        [
            "Assets",
            "Equity",
            "Expenses",
            "Imbalance-USD",
            "Income",
            "Liabilities",
            "Stray",
            "Trading"
        ]
    );
    // Children come straight after their parent, numbered accounts first.
    let assets_children: Vec<&str> = plan
        .accounts
        .iter()
        .filter(|(account, _)| account.parent == Some(by_name("Assets").0.id))
        .map(|(account, _)| account.name.as_str())
        .collect();
    assert_eq!(
        assets_children,
        [
            "Checking",
            "Brokerage",
            "Cash",
            "Euro account",
            "Joint- shared",
            "Old Fund"
        ]
    );

    let checking = &by_name("Checking").0;
    assert_eq!(
        checking.id.as_uuid(),
        guid("a0000000000000000000000000000002")
    );
    assert_eq!(checking.code.as_deref(), Some("1010"));
    assert_eq!(
        (checking.description.as_str(), checking.notes.as_str()),
        ("Everyday account", "Joint with Sam")
    );
    assert_eq!(by_name("Visa").0.kind, AccountKind::Liability);
    assert_eq!(by_name("Trading").0.kind, AccountKind::Equity);
    assert!(by_name("Cash").0.hidden);
    assert!(by_name("Assets").0.placeholder);
    // It holds a posting, so it can no longer be a placeholder.
    assert!(!by_name("Liabilities").0.placeholder);
}

#[test]
fn everything_adjusted_or_left_behind_is_in_the_report() {
    let plan = planned(&fixture());

    let counts: Vec<(&str, u64)> = plan
        .report
        .notes
        .iter()
        .map(|note| (note.code, note.count))
        .collect();
    assert_eq!(
        counts,
        [
            ("import.budgets", 1),
            ("import.business_details", 1),
            ("import.commodity_renamed", 1),
            ("import.imbalance", 1),
            ("import.inexact_amount", 1),
            ("import.orphan_account", 1),
            ("import.placeholder_cleared", 1),
            ("import.quantity_aligned", 1),
            ("import.renamed_account", 2),
            ("import.scheduled", 1),
            ("import.templates", 1),
            ("import.unknown_account", 1),
            ("import.voided", 1),
        ]
    );
    // It has a customer but no company name, so its business goes by the book's.
    assert_eq!(plan.report.contacts, 1);
    assert_eq!(plan.business.details.as_ref().unwrap().name, "household");
    let unknown = plan
        .report
        .notes
        .iter()
        .find(|note| note.code == "import.unknown_account")
        .unwrap();
    assert_eq!(unknown.detail, "Lost account");
    assert_eq!(note(&plan, "import.extra_precision"), 0);
}

// ---------------------------------------------------------------------------------------
// SQLite
// ---------------------------------------------------------------------------------------

/// A small book laid out as GnuCash's SQLite backend lays one out.
fn sqlite_book(path: &Path) {
    let conn = rusqlite::Connection::open(path).unwrap();
    conn.execute_batch(
        r#"
        CREATE TABLE versions (table_name text(50) PRIMARY KEY NOT NULL, table_version integer NOT NULL);
        CREATE TABLE books (guid text(32) PRIMARY KEY NOT NULL, root_account_guid text(32) NOT NULL,
                            root_template_guid text(32) NOT NULL);
        CREATE TABLE commodities (guid text(32) PRIMARY KEY NOT NULL, namespace text(2048) NOT NULL,
                                  mnemonic text(2048) NOT NULL, fullname text(2048), cusip text(2048),
                                  fraction integer NOT NULL, quote_flag integer NOT NULL,
                                  quote_source text(2048), quote_tz text(2048));
        CREATE TABLE accounts (guid text(32) PRIMARY KEY NOT NULL, name text(2048) NOT NULL,
                               account_type text(2048) NOT NULL, commodity_guid text(32),
                               commodity_scu integer NOT NULL, non_std_scu integer NOT NULL,
                               parent_guid text(32), code text(2048), description text(2048),
                               hidden integer, placeholder integer);
        CREATE TABLE transactions (guid text(32) PRIMARY KEY NOT NULL, currency_guid text(32) NOT NULL,
                                   num text(2048) NOT NULL, post_date text(19), enter_date text(19),
                                   description text(2048));
        CREATE TABLE splits (guid text(32) PRIMARY KEY NOT NULL, tx_guid text(32) NOT NULL,
                             account_guid text(32) NOT NULL, memo text(2048) NOT NULL,
                             action text(2048) NOT NULL, reconcile_state text(1) NOT NULL,
                             reconcile_date text(19), value_num bigint NOT NULL,
                             value_denom bigint NOT NULL, quantity_num bigint NOT NULL,
                             quantity_denom bigint NOT NULL, lot_guid text(32));
        CREATE TABLE slots (id integer PRIMARY KEY AUTOINCREMENT NOT NULL, obj_guid text(32) NOT NULL,
                            name text(4096) NOT NULL, slot_type integer NOT NULL, int64_val bigint,
                            string_val text(4096), double_val float8, timespec_val text(19),
                            guid_val text(32), numeric_val_num bigint, numeric_val_denom bigint,
                            gdate_val text(8));
        CREATE TABLE prices (guid text(32) PRIMARY KEY NOT NULL, commodity_guid text(32) NOT NULL,
                             currency_guid text(32) NOT NULL, date text(19) NOT NULL,
                             source text(2048), type text(2048), value_num bigint NOT NULL,
                             value_denom bigint NOT NULL);

        INSERT INTO books VALUES ('b1000000000000000000000000000000', 'a1000000000000000000000000000000',
                                  'a1000000000000000000000000000090');
        INSERT INTO commodities VALUES ('c1000000000000000000000000000001', 'CURRENCY', 'GBP',
                                        'Pound Sterling', '826', 100, 1, 'currency', '');
        INSERT INTO accounts VALUES
          ('a1000000000000000000000000000000', 'Root Account', 'ROOT', 'c1000000000000000000000000000001', 100, 0, NULL, '', '', 0, 0),
          ('a1000000000000000000000000000001', 'Current account', 'BANK', 'c1000000000000000000000000000001', 100, 0, 'a1000000000000000000000000000000', '', 'Main', 0, 0),
          ('a1000000000000000000000000000002', 'Rent', 'EXPENSE', 'c1000000000000000000000000000001', 100, 0, 'a1000000000000000000000000000000', '', '', 0, 0),
          ('a1000000000000000000000000000090', 'Template Root', 'ROOT', NULL, 0, 0, NULL, '', '', 0, 0),
          ('a1000000000000000000000000000091', 'template', 'BANK', 'c1000000000000000000000000000001', 100, 0, 'a1000000000000000000000000000090', '', '', 0, 0);
        INSERT INTO transactions VALUES
          ('e1000000000000000000000000000001', 'c1000000000000000000000000000001', '', '2026-01-05 10:59:00', '2026-01-05 12:00:00', 'January rent'),
          ('e1000000000000000000000000000002', 'c1000000000000000000000000000001', '7', '20260206105900', '20260206120000', 'February rent'),
          ('e1000000000000000000000000000090', 'c1000000000000000000000000000001', '', '2026-01-01 10:59:00', '2026-01-01 10:59:00', 'Rent template');
        INSERT INTO splits VALUES
          ('f1000000000000000000000000000011', 'e1000000000000000000000000000001', 'a1000000000000000000000000000002', '', '', 'n', NULL, 95000, 100, 95000, 100, NULL),
          ('f1000000000000000000000000000012', 'e1000000000000000000000000000001', 'a1000000000000000000000000000001', 'Standing order', '', 'y', '2026-01-31 10:59:00', -95000, 100, -95000, 100, NULL),
          ('f1000000000000000000000000000021', 'e1000000000000000000000000000002', 'a1000000000000000000000000000002', '', '', 'n', NULL, 95000, 100, 95000, 100, NULL),
          ('f1000000000000000000000000000022', 'e1000000000000000000000000000002', 'a1000000000000000000000000000001', '', '', 'c', NULL, -95000, 100, -95000, 100, NULL),
          ('f1000000000000000000000000000091', 'e1000000000000000000000000000090', 'a1000000000000000000000000000091', '', '', 'n', NULL, 0, 1, 0, 1, NULL);
        INSERT INTO slots (obj_guid, name, slot_type, string_val, gdate_val) VALUES
          ('a1000000000000000000000000000001', 'notes', 4, 'Joint account', NULL),
          ('e1000000000000000000000000000001', 'date-posted', 10, NULL, '20260105'),
          ('e1000000000000000000000000000002', 'notes', 4, 'Paid late', NULL);
        INSERT INTO prices VALUES
          ('91000000000000000000000000000001', 'c1000000000000000000000000000001', 'c1000000000000000000000000000001', '2026-01-01 10:59:00', 'user:price', 'last', 1, 1);
        "#,
    )
    .unwrap();
}

#[test]
fn a_sqlite_book_is_read_without_its_template_tree_and_without_being_changed() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("household.gnucash");
    sqlite_book(&path);
    let before = std::fs::read(&path).unwrap();

    let book = gnucash::read(&path, &TimeZone::UTC).unwrap();

    assert_eq!(book.format, Format::Sqlite);
    let names: Vec<&str> = book
        .accounts
        .iter()
        .map(|account| account.name.as_str())
        .collect();
    assert_eq!(names, ["Root Account", "Current account", "Rent"]);
    assert_eq!(book.accounts[1].notes, "Joint account");
    assert_eq!(book.accounts[1].description, "Main");
    assert_eq!(book.transactions.len(), 2);
    assert_eq!(book.templates.len(), 1);
    assert_eq!(book.prices.len(), 1);
    assert_eq!(book.prices[0].date, Some(Date::constant(2026, 1, 1)));
    let january = &book.transactions[0];
    assert_eq!(january.posted, Some(Date::constant(2026, 1, 5)));
    assert_eq!(january.entered.unwrap().to_string(), "2026-01-05T12:00:00Z");
    assert_eq!(january.splits[1].memo, "Standing order");
    assert_eq!(january.splits[1].state, 'y');
    let february = &book.transactions[1];
    // The older, digits-only layout, at GnuCash's neutral posting time.
    assert_eq!(february.posted, Some(Date::constant(2026, 2, 6)));
    assert_eq!(february.notes, "Paid late");
    assert_eq!(february.number, "7");

    assert_eq!(
        std::fs::read(&path).unwrap(),
        before,
        "the file must not be changed"
    );

    let plan = planned(&path);
    let base = plan
        .commodities
        .iter()
        .find(|commodity| commodity.id == plan.base_currency)
        .unwrap();
    assert_eq!(base.code, "GBP");
    assert_eq!(balances(&plan)["Current account"], -190_000);
    assert_eq!(note(&plan, "import.templates"), 1);
}

// ---------------------------------------------------------------------------------------
// Files that are not GnuCash books
// ---------------------------------------------------------------------------------------

fn written(dir: &Path, name: &str, contents: &[u8]) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, contents).unwrap();
    path
}

fn refusal(path: &Path) -> &'static str {
    gnucash::read(path, &TimeZone::UTC).unwrap_err().code()
}

#[test]
fn files_that_are_not_gnucash_books_are_refused_with_a_reason() {
    let dir = tempfile::tempdir().unwrap();

    let text = written(dir.path(), "notes.txt", b"Shopping list: eggs, milk");
    assert_eq!(refusal(&text), "import.not_gnucash");

    let empty = written(dir.path(), "empty.gnucash", b"");
    assert_eq!(refusal(&empty), "import.not_gnucash");

    let other_xml = written(
        dir.path(),
        "feed.xml",
        b"<?xml version=\"1.0\"?><rss><channel/></rss>",
    );
    assert_eq!(refusal(&other_xml), "import.not_gnucash");

    let first = written(
        dir.path(),
        "old.gnucash",
        b"<?xml version=\"1.0\"?><gnc><version>1</version></gnc>",
    );
    assert!(matches!(
        gnucash::read(&first, &TimeZone::UTC),
        Err(ImportError::FirstFormat)
    ));

    let cut_short = written(
        dir.path(),
        "cut.gnucash",
        b"<?xml version=\"1.0\"?><gnc-v2><gnc:book><gnc:account><act:name>Cash</act:name>",
    );
    assert_eq!(refusal(&cut_short), "import.damaged");

    let other_database = dir.path().join("photos.db");
    rusqlite::Connection::open(&other_database)
        .unwrap()
        .execute_batch("CREATE TABLE photos (id INTEGER PRIMARY KEY, path TEXT);")
        .unwrap();
    assert_eq!(refusal(&other_database), "import.not_gnucash");

    assert_eq!(refusal(&dir.path().join("missing.gnucash")), "import.io");
}

// ---------------------------------------------------------------------------------------
// Scheduled transactions
// ---------------------------------------------------------------------------------------

fn scheduled_fixture() -> PathBuf {
    fixture().with_file_name("scheduled.gnucash")
}

#[test]
fn scheduled_transactions_come_across_where_books_can_repeat_them() {
    use books_domain::recurrence::End;
    use books_domain::{MonthDay, Repeat, Weekend};

    let book = gnucash::read(&scheduled_fixture(), &TimeZone::UTC).unwrap();
    assert_eq!((book.schedules.len(), book.templates.len()), (6, 5));

    let plan = planned(&scheduled_fixture());
    let names: Vec<&str> = plan
        .schedules
        .iter()
        .map(|schedule| schedule.description.as_str())
        .collect();
    assert_eq!(names, ["Rent", "Salary", "Home insurance"]);
    assert_eq!(plan.report.schedules, 3);

    // Monthly on the 1st, made ten times, so next on 1 November.
    let rent = &plan.schedules[0];
    assert_eq!(
        rent.recurrence.repeat(),
        Repeat::Months {
            interval: 1,
            day: MonthDay::Day(1)
        }
    );
    assert_eq!(rent.done, 10);
    assert_eq!(
        rent.recurrence.occurrence(rent.done),
        Some(Date::constant(2026, 11, 1))
    );
    assert!(!rent.automatic && rent.enabled);
    let amounts: Vec<i64> = rent
        .splits
        .iter()
        .map(|split| split.amount.minor())
        .collect();
    assert_eq!(amounts, [145_000, -145_000]);
    assert_eq!(rent.splits[1].memo, "Standing order");

    // The month's last day, a weekend moved to the Friday before, made two days ahead
    // without asking. Its figures are written but not saved, as in older files.
    let pay = &plan.schedules[1];
    assert_eq!(
        pay.recurrence.repeat(),
        Repeat::Months {
            interval: 1,
            day: MonthDay::Last
        }
    );
    assert_eq!(pay.recurrence.weekend(), Weekend::Before);
    assert!(pay.automatic);
    assert_eq!(pay.days_ahead, 2);
    assert_eq!(
        pay.recurrence.occurrence(pay.done),
        Some(Date::constant(2026, 11, 30))
    );
    let amounts: Vec<i64> = pay
        .splits
        .iter()
        .map(|split| split.amount.minor())
        .collect();
    assert_eq!(amounts, [385_000, -385_000]);

    // Once a year, five times in all, two made.
    let insurance = &plan.schedules[2];
    assert_eq!(insurance.recurrence.end(), End::After(5));
    assert_eq!(insurance.done, 2);
    assert_eq!(
        insurance.recurrence.occurrence(insurance.done),
        Some(Date::constant(2026, 3, 15))
    );

    let left = plan
        .report
        .notes
        .iter()
        .find(|note| note.code == "import.scheduled")
        .unwrap();
    assert_eq!(left.count, 3);
    for expected in [
        "Electricity: its amounts are worked out by a formula",
        "Gym: it repeats in a way Books cannot yet",
        "Pocket money: it repeats in several ways at once",
    ] {
        assert!(left.detail.contains(expected), "{}", left.detail);
    }
    assert_eq!(note(&plan, "import.templates"), 0);
}

#[test]
fn a_sqlite_book_s_scheduled_transactions_come_across_with_their_amounts() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("scheduled.gnucash");
    sqlite_book(&path);
    let conn = rusqlite::Connection::open(&path).unwrap();
    conn.execute_batch(
        r#"
        CREATE TABLE schedxactions (guid text(32) PRIMARY KEY NOT NULL, name text(2048),
                                    enabled integer NOT NULL, start_date text(8), end_date text(8),
                                    last_occur text(8), num_occur integer NOT NULL,
                                    rem_occur integer NOT NULL, auto_create integer NOT NULL,
                                    auto_notify integer NOT NULL, adv_creation integer NOT NULL,
                                    adv_notify integer NOT NULL, instance_count integer NOT NULL,
                                    template_act_guid text(32) NOT NULL);
        CREATE TABLE recurrences (id integer PRIMARY KEY AUTOINCREMENT NOT NULL,
                                  obj_guid text(32) NOT NULL, recurrence_mult integer NOT NULL,
                                  recurrence_period_type text(2048) NOT NULL,
                                  recurrence_period_start text(8) NOT NULL,
                                  recurrence_weekend_adjust text(2048) NOT NULL);
        INSERT INTO schedxactions VALUES ('51000000000000000000000000000001', 'Rent', 1,
            '20260105', NULL, '20260205', 0, 0, 0, 0, 0, 0, 2, 'a1000000000000000000000000000091');
        INSERT INTO recurrences (obj_guid, recurrence_mult, recurrence_period_type,
                                 recurrence_period_start, recurrence_weekend_adjust)
        VALUES ('51000000000000000000000000000001', 1, 'month', '20260105', 'none');
        -- The template's second split, and what each stands for, in frames of slots.
        INSERT INTO splits VALUES ('f1000000000000000000000000000092',
            'e1000000000000000000000000000090', 'a1000000000000000000000000000091', '', '', 'n',
            NULL, 0, 1, 0, 1, NULL);
        INSERT INTO slots (obj_guid, name, slot_type, guid_val) VALUES
          ('f1000000000000000000000000000091', 'sched-xaction', 9, '71000000000000000000000000000091'),
          ('f1000000000000000000000000000092', 'sched-xaction', 9, '71000000000000000000000000000092');
        INSERT INTO slots (obj_guid, name, slot_type, string_val, guid_val, numeric_val_num,
                           numeric_val_denom) VALUES
          ('71000000000000000000000000000091', 'sched-xaction/account', 5, NULL, 'a1000000000000000000000000000002', NULL, NULL),
          ('71000000000000000000000000000091', 'sched-xaction/debit-formula', 4, '950', NULL, NULL, NULL),
          ('71000000000000000000000000000091', 'sched-xaction/debit-numeric', 3, NULL, NULL, 950, 1),
          ('71000000000000000000000000000092', 'sched-xaction/account', 5, NULL, 'a1000000000000000000000000000001', NULL, NULL),
          ('71000000000000000000000000000092', 'sched-xaction/credit-formula', 4, '950', NULL, NULL, NULL),
          ('71000000000000000000000000000092', 'sched-xaction/credit-numeric', 3, NULL, NULL, 950, 1);
        "#,
    )
    .unwrap();
    drop(conn);

    let plan = planned(&path);
    assert_eq!(plan.schedules.len(), 1);
    let rent = &plan.schedules[0];
    assert_eq!(rent.description, "Rent template");
    assert_eq!(
        rent.recurrence.occurrence(rent.done),
        Some(Date::constant(2026, 3, 5))
    );
    let amounts: Vec<i64> = rent
        .splits
        .iter()
        .map(|split| split.amount.minor())
        .collect();
    assert_eq!(amounts, [95_000, -95_000]);
    assert_eq!(note(&plan, "import.templates"), 0);
    assert_eq!(note(&plan, "import.scheduled"), 0);
}

// ---------------------------------------------------------------------------------------
// Budgets
// ---------------------------------------------------------------------------------------

fn budgeted_fixture() -> PathBuf {
    fixture().with_file_name("budgeted.gnucash")
}

#[test]
fn budgets_come_across_where_books_can_plan_by_their_periods() {
    use books_domain::{AccountId, BudgetId, BudgetPeriod};

    let book = gnucash::read(&budgeted_fixture(), &TimeZone::UTC).unwrap();
    assert_eq!(book.budgets.len(), 5);
    assert_eq!(book.features, ["Use natural signs in budget amounts"]);

    let plan = planned(&budgeted_fixture());
    let names: Vec<&str> = plan
        .budgets
        .iter()
        .map(|budget| budget.name.as_str())
        .collect();
    assert_eq!(names, ["2026", "Quarterly", "Yearly"]);
    assert_eq!(plan.report.budgets, 3);

    let year = &plan.budgets[0];
    assert_eq!(
        year.id,
        BudgetId::from_uuid(guid("63000000000000000000000000000001"))
    );
    assert_eq!(year.notes, "What the household means to spend this year");
    assert_eq!(
        (
            year.periods.period(),
            year.periods.count(),
            year.periods.start()
        ),
        (BudgetPeriod::Month, 12, Date::constant(2026, 1, 1))
    );
    let amounts = |account: &str| -> Vec<(u16, i64)> {
        let account = AccountId::from_uuid(guid(account));
        year.lines
            .iter()
            .find(|line| line.account == account)
            .unwrap()
            .amounts
            .iter()
            .map(|amount| (amount.period, amount.amount.minor()))
            .collect()
    };
    // The amount for a period past the last is no longer part of the budget.
    assert_eq!(
        amounts("a3000000000000000000000000000004"),
        [(0, 60_000), (1, 60_000), (2, 60_000), (11, 90_000)]
    );
    // The book keeps budget amounts with the ledger's signs: pay planned is a credit.
    assert_eq!(
        amounts("a3000000000000000000000000000008"),
        [(0, -385_000), (1, -385_000), (2, -385_000)]
    );
    assert_eq!(year.lines.len(), 3);

    assert_eq!(plan.budgets[1].periods.period(), BudgetPeriod::Quarter);
    let yearly = &plan.budgets[2];
    assert_eq!(
        (yearly.periods.period(), yearly.periods.end()),
        (BudgetPeriod::Year, Date::constant(2027, 12, 31))
    );

    let left = plan
        .report
        .notes
        .iter()
        .find(|note| note.code == "import.budgets")
        .unwrap();
    assert_eq!(left.count, 2);
    for expected in [
        "Weekly: its periods are not months, quarters or years",
        "Mid-month: its periods are not months, quarters or years",
    ] {
        assert!(left.detail.contains(expected), "{}", left.detail);
    }
    // The amount for an account the book does not have.
    assert_eq!(note(&plan, "import.budget_amounts"), 1);
    assert_eq!(note(&plan, "import.budget_signs"), 0);
}

#[test]
fn a_sqlite_book_s_budgets_come_across_with_older_signs_turned() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("budgeted.gnucash");
    sqlite_book(&path);
    let conn = rusqlite::Connection::open(&path).unwrap();
    conn.execute_batch(
        r#"
        CREATE TABLE budgets (guid text(32) PRIMARY KEY NOT NULL, name text(2048) NOT NULL,
                              description text(2048), num_periods integer NOT NULL);
        CREATE TABLE budget_amounts (id integer PRIMARY KEY AUTOINCREMENT NOT NULL,
                                     budget_guid text(32) NOT NULL,
                                     account_guid text(32) NOT NULL, period_num integer NOT NULL,
                                     amount_num bigint NOT NULL, amount_denom bigint NOT NULL);
        CREATE TABLE recurrences (id integer PRIMARY KEY AUTOINCREMENT NOT NULL,
                                  obj_guid text(32) NOT NULL, recurrence_mult integer NOT NULL,
                                  recurrence_period_type text(2048) NOT NULL,
                                  recurrence_period_start text(8) NOT NULL,
                                  recurrence_weekend_adjust text(2048) NOT NULL);
        INSERT INTO accounts VALUES ('a1000000000000000000000000000003', 'Salary', 'INCOME',
            'c1000000000000000000000000000001', 100, 0, 'a1000000000000000000000000000000', '', '', 0, 0);
        INSERT INTO budgets VALUES ('61000000000000000000000000000001', 'Household', NULL, 12);
        INSERT INTO recurrences (obj_guid, recurrence_mult, recurrence_period_type,
                                 recurrence_period_start, recurrence_weekend_adjust)
        VALUES ('61000000000000000000000000000001', 1, 'month', '20260101', 'none');
        -- Saved before GnuCash kept the ledger's signs: the pay is positive, as it was shown.
        -- February's rent is finer than a penny.
        INSERT INTO budget_amounts (budget_guid, account_guid, period_num, amount_num,
                                    amount_denom) VALUES
          ('61000000000000000000000000000001', 'a1000000000000000000000000000002', 0, 95000, 100),
          ('61000000000000000000000000000001', 'a1000000000000000000000000000003', 0, 250000, 100),
          ('61000000000000000000000000000001', 'a1000000000000000000000000000002', 1, 95005, 1000);
        "#,
    )
    .unwrap();
    drop(conn);

    let book = gnucash::read(&path, &TimeZone::UTC).unwrap();
    assert!(book.features.is_empty());
    let plan = planned(&path);
    assert_eq!(plan.budgets.len(), 1);
    let household = &plan.budgets[0];
    assert_eq!(household.name, "Household");
    let amounts: Vec<(u16, i64)> = household
        .lines
        .iter()
        .flat_map(|line| {
            line.amounts
                .iter()
                .map(|amount| (amount.period, amount.amount.minor()))
        })
        .collect();
    assert_eq!(amounts, [(0, 95_000), (1, 9_501), (0, -250_000)]);
    assert_eq!(note(&plan, "import.budget_signs"), 1);
    assert_eq!(note(&plan, "import.budget_rounded"), 1);
}

// ---------------------------------------------------------------------------------------
// Closing entries
// ---------------------------------------------------------------------------------------

/// A small XML book whose year was closed in GnuCash.
fn closed_year() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/closed-year.gnucash")
}

/// The descriptions of the transactions a plan marks as closing entries.
fn closing_descriptions(plan: &ImportPlan) -> Vec<String> {
    plan.transactions
        .iter()
        .filter(|(transaction, _)| plan.closing.contains(&transaction.id))
        .map(|(transaction, _)| transaction.description.clone())
        .collect()
}

#[test]
fn closing_entries_come_across_marked_from_both_kinds_of_file() {
    let dir = tempfile::tempdir().unwrap();
    let plan = planned(&closed_year());
    assert_eq!(plan.transactions.len(), 2);
    assert_eq!(closing_descriptions(&plan), ["Closing Entries"]);
    assert_eq!(note(&plan, "import.closing"), 1);

    let sqlite = dir.path().join("closed-sqlite.gnucash");
    sqlite_book(&sqlite);
    let conn = rusqlite::Connection::open(&sqlite).unwrap();
    conn.execute(
        "INSERT INTO slots (obj_guid, name, slot_type, int64_val)
         VALUES ('e1000000000000000000000000000002', 'book_closing', 1, 1)",
        [],
    )
    .unwrap();
    drop(conn);
    let plan = planned(&sqlite);
    assert_eq!(closing_descriptions(&plan), ["February rent"]);
    assert_eq!(note(&plan, "import.closing"), 1);
}

// ---------------------------------------------------------------------------------------
// Prices
// ---------------------------------------------------------------------------------------

#[test]
fn prices_and_securities_details_come_across() {
    let plan = planned(&fixture());

    let acme = plan
        .commodities
        .iter()
        .find(|commodity| commodity.code == "ACME")
        .unwrap();
    assert_eq!(acme.exchange, "NASDAQ");
    let usd = plan
        .commodities
        .iter()
        .find(|commodity| commodity.code == "USD")
        .unwrap();
    assert_eq!(usd.exchange, "", "a currency is listed on no exchange");

    assert_eq!(plan.report.prices, 2);
    let prices: Vec<(Date, String, PriceSource)> = plan
        .prices
        .iter()
        .map(|price| {
            assert_eq!((price.commodity, price.currency), (acme.id, usd.id));
            (price.date, price.price.to_string(), price.source)
        })
        .collect();
    assert_eq!(
        prices,
        [
            (
                Date::constant(2026, 2, 10),
                "150".to_owned(),
                PriceSource::Typed
            ),
            (
                Date::constant(2026, 3, 1),
                "160".to_owned(),
                PriceSource::Typed
            ),
        ]
    );
    // GnuCash's own ids are kept.
    assert_eq!(
        plan.prices[0].id.as_uuid(),
        guid("c0000000000000000000000000000001")
    );
}

#[test]
fn a_sqlite_book_s_prices_keep_one_a_day_from_each_source_and_skip_what_cannot_be_kept() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("prices.gnucash");
    sqlite_book(&path);
    let conn = rusqlite::Connection::open(&path).unwrap();
    conn.execute_batch(
        r#"
        INSERT INTO commodities VALUES
          ('c1000000000000000000000000000002', 'LSE', 'NWT', 'Northwind Tools (made up)',
           'XX0000000001', 10000, 1, 'alphavantage', ''),
          ('c1000000000000000000000000000003', 'CURRENCY', 'EUR', 'Euro', '978', 100, 0, '', '');
        INSERT INTO prices VALUES
          ('91000000000000000000000000000002', 'c1000000000000000000000000000002', 'c1000000000000000000000000000001', '2026-03-02 10:59:00', 'Finance::Quote', 'last', 1501, 10),
          ('91000000000000000000000000000003', 'c1000000000000000000000000000002', 'c1000000000000000000000000000001', '2026-03-02 16:30:00', 'Finance::Quote', 'last', 1525, 10),
          ('91000000000000000000000000000004', 'c1000000000000000000000000000002', 'c1000000000000000000000000000001', '2026-03-02 10:59:00', 'user:price-editor', 'last', 151, 1),
          ('91000000000000000000000000000005', 'c1000000000000000000000000000003', 'c1000000000000000000000000000001', '2026-03-02 10:59:00', 'Finance::Quote', 'last', 8592, 10000),
          ('91000000000000000000000000000006', 'c1000000000000000000000000000002', 'c1000000000000000000000000000001', '2026-03-03 10:59:00', 'Finance::Quote', 'last', 0, 1),
          ('91000000000000000000000000000007', 'c1000000000000000000000000000001', 'c1000000000000000000000000000002', '2026-03-03 10:59:00', 'user:price-editor', 'last', 1, 151);
        "#,
    )
    .unwrap();
    drop(conn);

    let plan = planned(&path);
    let nwt = plan
        .commodities
        .iter()
        .find(|commodity| commodity.code == "NWT")
        .unwrap();
    assert_eq!(nwt.exchange, "LSE");
    assert_eq!(nwt.listing.identifier, "XX0000000001");
    assert!(nwt.listing.fetch);

    let kept: Vec<(String, String, PriceSource)> = plan
        .prices
        .iter()
        .map(|price| {
            let code = |id| {
                plan.commodities
                    .iter()
                    .find(|commodity| commodity.id == id)
                    .unwrap()
                    .code
                    .clone()
            };
            (
                format!("{} in {}", code(price.commodity), code(price.currency)),
                price.price.to_string(),
                price.source,
            )
        })
        .collect();
    assert_eq!(
        kept,
        [
            // Two fetched the same day: the later is kept.
            (
                "NWT in GBP".to_owned(),
                "152.5".to_owned(),
                PriceSource::GnuCash
            ),
            // Typed in GnuCash's price editor: kept as typed, beside the fetched one.
            (
                "NWT in GBP".to_owned(),
                "151".to_owned(),
                PriceSource::Typed
            ),
            (
                "EUR in GBP".to_owned(),
                "0.8592".to_owned(),
                PriceSource::GnuCash
            ),
        ]
    );
    // A price of nought, a pound priced in shares, and the fixture's pound in pounds.
    let skipped = plan
        .report
        .notes
        .iter()
        .find(|note| note.code == "import.price_skipped")
        .unwrap();
    assert_eq!(skipped.count, 3);
}

// ---------------------------------------------------------------------------------------
// Lots and gains
// ---------------------------------------------------------------------------------------

fn investing_fixture() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/investments.gnucash")
}

/// Each lot choice as the sale's split, its shares and the purchase it takes from.
fn choices(plan: &ImportPlan) -> Vec<(Uuid, i64, Uuid)> {
    plan.lot_choices
        .iter()
        .map(|choice| {
            (
                choice.split.as_uuid(),
                choice.quantity,
                choice.lot_split.as_uuid(),
            )
        })
        .collect()
}

/// Each planned account setting as its guid, its method and its role.
fn settings(plan: &ImportPlan) -> Vec<(Uuid, Option<&'static str>, &'static str)> {
    plan.investing
        .iter()
        .map(|setting| (setting.account.as_uuid(), setting.cost_basis, setting.role))
        .collect()
}

#[test]
fn an_xml_book_s_lots_and_the_links_between_sales_and_gains_are_read() {
    let book = gnucash::read(&investing_fixture(), &TimeZone::UTC).unwrap();

    let lots: Vec<(&str, &str, bool)> = book
        .lots
        .iter()
        .map(|lot| (lot.guid.as_str(), lot.account.as_str(), lot.titled))
        .collect();
    assert_eq!(
        lots,
        [
            (
                "d5000000000000000000000000000001",
                "a5000000000000000000000000000003",
                true
            ),
            (
                "d5000000000000000000000000000002",
                "a5000000000000000000000000000003",
                false
            ),
            (
                "d5000000000000000000000000000003",
                "a5000000000000000000000000000004",
                false
            ),
            (
                "d5000000000000000000000000000004",
                "a5000000000000000000000000000004",
                true
            ),
        ]
    );
    let split = |guid: &str| {
        book.transactions
            .iter()
            .flat_map(|transaction| &transaction.splits)
            .find(|split| split.guid == guid)
            .unwrap()
    };
    assert_eq!(
        split("f5000000000000000000000000000402").lot.as_deref(),
        Some("d5000000000000000000000000000002")
    );
    assert_eq!(split("f5000000000000000000000000000403").lot, None);
    // A gain posted on its own, and one posted inside its sale.
    assert_eq!(
        split("f5000000000000000000000000000501")
            .gains_source
            .as_deref(),
        Some("f5000000000000000000000000000401")
    );
    assert_eq!(
        split("f5000000000000000000000000000902")
            .gains_source
            .as_deref(),
        Some("f5000000000000000000000000000901")
    );
    assert_eq!(split("f5000000000000000000000000000401").gains_source, None);
}

#[test]
fn gnucash_s_lots_become_the_lots_each_sale_chose_and_its_gains_join_their_sales() {
    let plan = planned(&investing_fixture());

    // The sale cut across two lots takes ten shares from the first and five from the
    // second; the fund's sale takes the lot bought second, as GnuCash's lot says.
    assert_eq!(
        choices(&plan),
        [
            (
                guid("f5000000000000000000000000000401"),
                10_0000,
                guid("f5000000000000000000000000000201")
            ),
            (
                guid("f5000000000000000000000000000402"),
                5_0000,
                guid("f5000000000000000000000000000301")
            ),
            (
                guid("f5000000000000000000000000000901"),
                5_000,
                guid("f5000000000000000000000000000801")
            ),
        ]
    );
    for choice in &plan.lot_choices {
        let sale = plan
            .transactions
            .iter()
            .find(|(transaction, _)| {
                transaction
                    .splits
                    .iter()
                    .any(|split| split.id == choice.split)
            })
            .unwrap();
        assert_eq!(choice.txn, sale.0.id, "each choice belongs to its sale");
    }

    // Each gains transaction posted on its own is marked and joined to its sale; the gain
    // inside the fund's sale needs no mark.
    let sale = guid("e5000000000000000000000000000004");
    let marks: Vec<(Uuid, &str, String)> = plan
        .marks
        .iter()
        .map(|mark| (mark.txn.as_uuid(), mark.kind, mark.details.clone()))
        .collect();
    let joined = format!(r#"{{"sale":"{sale}"}}"#);
    assert_eq!(
        marks,
        [
            (
                guid("e5000000000000000000000000000005"),
                "gain",
                joined.clone()
            ),
            (guid("e5000000000000000000000000000006"), "gain", joined),
        ]
    );

    // The accounts with lots choose them; both income accounts gains went to receive gains,
    // the orphaned gains account included. The trading account is neither.
    assert_eq!(
        settings(&plan),
        [
            (guid("a5000000000000000000000000000003"), Some("chosen"), ""),
            (guid("a5000000000000000000000000000004"), Some("chosen"), ""),
            (guid("a5000000000000000000000000000012"), None, "gains"),
            (guid("a5000000000000000000000000000013"), None, "gains"),
        ]
    );

    assert_eq!(plan.report.lots, 4);
    assert_eq!(note(&plan, "import.lot_titles"), 2);
    assert_eq!(note(&plan, "import.gains_joined"), 2);
    assert_eq!(
        note(&plan, "import.lots"),
        0,
        "lots are no longer left behind"
    );
}

#[test]
fn a_sqlite_book_s_lots_and_gains_come_across_as_an_xml_book_s_do() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("investing.gnucash");
    sqlite_book(&path);
    let conn = rusqlite::Connection::open(&path).unwrap();
    conn.execute_batch(
        r#"
        CREATE TABLE lots (guid text(32) PRIMARY KEY NOT NULL, account_guid text(32),
                           is_closed integer NOT NULL);
        INSERT INTO commodities VALUES
          ('c1000000000000000000000000000002', 'LSE', 'NWT', 'Northwind Tools (made up)',
           'XX0000000001', 100, 0, '', '');
        INSERT INTO accounts VALUES
          ('a1000000000000000000000000000003', 'Brokerage', 'BANK', 'c1000000000000000000000000000001', 100, 0, 'a1000000000000000000000000000000', '', '', 0, 0),
          ('a1000000000000000000000000000004', 'NWT', 'STOCK', 'c1000000000000000000000000000002', 100, 0, 'a1000000000000000000000000000003', '', '', 0, 0),
          ('a1000000000000000000000000000005', 'Capital gains', 'INCOME', 'c1000000000000000000000000000001', 100, 0, 'a1000000000000000000000000000000', '', '', 0, 0);
        INSERT INTO transactions VALUES
          ('e1000000000000000000000000000003', 'c1000000000000000000000000000001', '', '2026-03-02 10:59:00', '2026-03-02 12:00:00', 'Bought NWT'),
          ('e1000000000000000000000000000004', 'c1000000000000000000000000000001', '', '2026-03-03 10:59:00', '2026-03-03 12:00:00', 'Bought NWT'),
          ('e1000000000000000000000000000005', 'c1000000000000000000000000000001', '', '2026-04-01 10:59:00', '2026-04-01 12:00:00', 'Sold NWT'),
          ('e1000000000000000000000000000006', 'c1000000000000000000000000000001', '', '2026-04-01 10:59:00', '2026-04-01 12:00:01', 'Realized Gain/Loss');
        INSERT INTO splits VALUES
          ('f1000000000000000000000000000031', 'e1000000000000000000000000000003', 'a1000000000000000000000000000004', '', 'Buy', 'n', NULL, 100000, 100, 1000, 100, 'd1000000000000000000000000000001'),
          ('f1000000000000000000000000000032', 'e1000000000000000000000000000003', 'a1000000000000000000000000000003', '', '', 'n', NULL, -100000, 100, -100000, 100, NULL),
          ('f1000000000000000000000000000041', 'e1000000000000000000000000000004', 'a1000000000000000000000000000004', '', 'Buy', 'n', NULL, 120000, 100, 1000, 100, 'd1000000000000000000000000000001'),
          ('f1000000000000000000000000000042', 'e1000000000000000000000000000004', 'a1000000000000000000000000000003', '', '', 'n', NULL, -120000, 100, -120000, 100, NULL),
          ('f1000000000000000000000000000051', 'e1000000000000000000000000000005', 'a1000000000000000000000000000004', '', 'Sell', 'n', NULL, -225000, 100, -1500, 100, 'd1000000000000000000000000000001'),
          ('f1000000000000000000000000000052', 'e1000000000000000000000000000005', 'a1000000000000000000000000000003', '', '', 'n', NULL, 225000, 100, 225000, 100, NULL),
          ('f1000000000000000000000000000061', 'e1000000000000000000000000000006', 'a1000000000000000000000000000004', '', '', 'n', NULL, 65000, 100, 0, 100, 'd1000000000000000000000000000001'),
          ('f1000000000000000000000000000062', 'e1000000000000000000000000000006', 'a1000000000000000000000000000005', '', '', 'n', NULL, -65000, 100, -65000, 100, NULL);
        INSERT INTO lots VALUES ('d1000000000000000000000000000001', 'a1000000000000000000000000000004', 0);
        INSERT INTO slots (obj_guid, name, slot_type, string_val, guid_val) VALUES
          ('d1000000000000000000000000000001', 'title', 4, 'Spring purchases', NULL),
          ('f1000000000000000000000000000051', 'gains-split', 5, NULL, 'f1000000000000000000000000000061'),
          ('f1000000000000000000000000000061', 'gains-source', 5, NULL, 'f1000000000000000000000000000051');
        "#,
    )
    .unwrap();
    drop(conn);

    let book = gnucash::read(&path, &TimeZone::UTC).unwrap();
    assert_eq!(book.lots.len(), 1);
    assert!(book.lots[0].titled);
    assert_eq!(book.lots[0].account, "a1000000000000000000000000000004");

    let plan = planned(&path);
    // One lot of two purchases: the sale takes the older first.
    assert_eq!(
        choices(&plan),
        [
            (
                guid("f1000000000000000000000000000051"),
                10_00,
                guid("f1000000000000000000000000000031")
            ),
            (
                guid("f1000000000000000000000000000051"),
                5_00,
                guid("f1000000000000000000000000000041")
            ),
        ]
    );
    assert_eq!(plan.marks.len(), 1);
    assert_eq!(
        plan.marks[0].txn.as_uuid(),
        guid("e1000000000000000000000000000006")
    );
    assert_eq!(
        plan.marks[0].details,
        format!(
            r#"{{"sale":"{}"}}"#,
            guid("e1000000000000000000000000000005")
        )
    );
    assert_eq!(
        settings(&plan),
        [
            (guid("a1000000000000000000000000000004"), Some("chosen"), ""),
            (guid("a1000000000000000000000000000005"), None, "gains"),
        ]
    );
    assert_eq!(plan.report.lots, 1);
    assert_eq!(note(&plan, "import.lot_titles"), 1);
    assert_eq!(note(&plan, "import.gains_joined"), 1);
}
