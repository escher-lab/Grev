//! The documented views, the book's public face for other programs: every column
//! docs/views.md describes is there, in its order and nothing else, and the views add up to
//! what the engine works out, the business's included. Every name and figure is made up.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicU64, Ordering};

use grev_app::api::{
    BusinessDetailsInput, Command, CommandResult, ContactInput, ContactsQuery, CreateAccount,
    DatePreset, DocumentFormat, ExploreMeasure, ExploreQuery, ExploreValue, ExploreView,
    InvoiceKind, InvoiceLineInput, InvoiceSide, InvoicesQuery, IssueInvoice, NewSplit,
    OpenItemsQuery, PaymentKind, PaymentShare, PostTransaction, RecordPayment, SaveInvoice,
};
use grev_app::{App, Environment, Identity, NewBook};
use grev_domain::{Amount, Scale};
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
        chart: Some("household".to_owned()),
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
        ..Default::default()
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
            "report_prices",
            "report_contacts",
            "report_invoices",
            "report_open_items",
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

const BAKERY: &str = "Harbor Lane Bakery (made up)";
const FLORIST: &str = "Cedar Row Florist (made up)";
const PAPER: &str = "Northmill Paper (made up)";

fn result(app: &mut App, command: Command) -> CommandResult {
    app.dispatch(command).unwrap().result
}

fn contact(name: &str, customer: bool, supplier: bool) -> ContactInput {
    ContactInput {
        name: name.into(),
        customer,
        supplier,
        employee: false,
        customer_number: String::new(),
        supplier_number: String::new(),
        employee_number: String::new(),
        contact: String::new(),
        email: String::new(),
        phone: String::new(),
        address: Default::default(),
        delivery: Default::default(),
        vat_id: String::new(),
        tax_number: String::new(),
        registration: String::new(),
        endpoint_scheme: String::new(),
        endpoint_id: String::new(),
        buyer_reference: String::new(),
        iban: String::new(),
        bic: String::new(),
        currency: String::new(),
        terms: String::new(),
        tax_code: String::new(),
        exempt_reason: String::new(),
        exempt_certificate: String::new(),
        exempt_until: String::new(),
        income_account: String::new(),
        expense_account: String::new(),
        card_account: String::new(),
        prices_include_tax: false,
        discount: String::new(),
        credit_limit: String::new(),
        language: String::new(),
        document_format: DocumentFormat::Pdf,
        notes: String::new(),
        active: true,
    }
}

/// A document of one untaxed line, issued or entered: the document and its transaction.
fn document(
    app: &mut App,
    kind: InvoiceKind,
    contact: &str,
    date: &str,
    price: &str,
    credits: Option<&str>,
) -> (String, String) {
    let account = match kind {
        InvoiceKind::Bill | InvoiceKind::SupplierCredit => "Expenses:Other expenses",
        _ => "Income:Other income",
    };
    let saved = result(
        app,
        Command::SaveInvoice(Box::new(SaveInvoice {
            id: None,
            kind,
            contact: contact.into(),
            date: Some(date.into()),
            supply_date: None,
            due_date: None,
            currency: None,
            prices_include_tax: None,
            terms: None,
            their_number: if kind == InvoiceKind::Bill {
                "NP-4471".into()
            } else {
                String::new()
            },
            order_ref: String::new(),
            buyer_ref: String::new(),
            notes: String::new(),
            memo: String::new(),
            credits: credits.map(Into::into),
            lines: vec![InvoiceLineInput {
                description: "Design work".into(),
                quantity: "1".into(),
                price: price.into(),
                account: account.into(),
                ..InvoiceLineInput::default()
            }],
            job: String::new(),
            costs: Vec::new(),
        })),
    );
    let CommandResult::InvoiceSaved(made) = saved else {
        panic!("expected a draft, got {saved:?}");
    };
    let issue = IssueInvoice {
        id: made.id.clone(),
        rate: None,
    };
    let posted = if kind == InvoiceKind::Bill {
        result(app, Command::PostBill(issue))
    } else {
        result(app, Command::IssueInvoice(issue))
    };
    match posted {
        CommandResult::InvoiceIssued(issued) | CommandResult::BillPosted(issued) => {
            (made.id, issued.transaction)
        }
        other => panic!("expected it posted, got {other:?}"),
    }
}

fn received(app: &mut App, contact: &str, date: &str, amount: &str, shares: &[(&str, &str)]) {
    result(
        app,
        Command::RecordPayment(Box::new(RecordPayment {
            contact: contact.into(),
            kind: PaymentKind::Received,
            date: date.into(),
            account: "Assets:Checking".into(),
            amount: amount.into(),
            owed_account: None,
            shares: shares
                .iter()
                .map(|(item, amount)| PaymentShare {
                    item: (*item).into(),
                    amount: (*amount).into(),
                    discount: String::new(),
                })
                .collect(),
            write_off: String::new(),
            rate: None,
            number: String::new(),
            description: String::new(),
            line: None,
        })),
    );
}

/// A made-up studio's first months on disk: invoices to two customers, one paid in part and
/// one credited in part, money on account, a bill, and a draft.
fn business_book() -> (tempfile::TempDir, App, Vec<String>) {
    let dir = tempfile::tempdir().unwrap();
    let new = NewBook {
        name: "Studio".into(),
        currency: "USD".into(),
        chart: Some("household".to_owned()),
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
    result(
        &mut app,
        Command::SetBusinessDetails(BusinessDetailsInput {
            name: "Harbor Lane Studio (made up)".into(),
            receivable: "Assets:Accounts receivable".into(),
            payable: "Liabilities:Accounts payable".into(),
            ..BusinessDetailsInput::default()
        }),
    );
    for (name, customer, supplier) in [
        (BAKERY, true, false),
        (FLORIST, true, true),
        (PAPER, false, true),
    ] {
        result(
            &mut app,
            Command::CreateContact(contact(name, customer, supplier)),
        );
    }
    let (first, first_txn) = document(
        &mut app,
        InvoiceKind::Invoice,
        BAKERY,
        "2027-01-04",
        "1000",
        None,
    );
    let (_, second_txn) = document(
        &mut app,
        InvoiceKind::Invoice,
        FLORIST,
        "2027-01-11",
        "400",
        None,
    );
    document(
        &mut app,
        InvoiceKind::CreditNote,
        BAKERY,
        "2027-01-12",
        "100",
        Some(&first),
    );
    received(
        &mut app,
        BAKERY,
        "2027-01-20",
        "300",
        &[(&first_txn, "300")],
    );
    received(&mut app, FLORIST, "2027-01-21", "50", &[]);
    let (_, bill_txn) = document(
        &mut app,
        InvoiceKind::Bill,
        PAPER,
        "2027-01-15",
        "250",
        None,
    );
    result(
        &mut app,
        Command::SaveInvoice(Box::new(SaveInvoice {
            id: None,
            kind: InvoiceKind::Invoice,
            contact: FLORIST.into(),
            date: Some("2027-01-25".into()),
            supply_date: None,
            due_date: None,
            currency: None,
            prices_include_tax: None,
            terms: None,
            their_number: String::new(),
            order_ref: String::new(),
            buyer_ref: String::new(),
            notes: String::new(),
            memo: String::new(),
            credits: None,
            lines: Vec::new(),
            job: String::new(),
            costs: Vec::new(),
        })),
    );
    post(
        &mut app,
        "2027-01-26",
        "Coffee",
        vec![split("Other expenses", "4.50"), split("Checking", "-4.50")],
    );
    (dir, app, vec![first_txn, second_txn, bill_txn])
}

/// What serde calls a kind or a state, as the views write it.
fn code_of<T: serde::Serialize>(value: &T) -> String {
    serde_json::to_value(value)
        .unwrap()
        .as_str()
        .unwrap()
        .to_owned()
}

#[test]
fn the_business_views_say_what_the_engine_says() {
    let (dir, app, transactions) = business_book();
    let conn = read_only(&dir);

    // Every contact, with its roles and numbers, in the book's currency.
    let engine: BTreeSet<(String, bool, bool, String)> = app
        .contacts_view(&ContactsQuery {
            role: None,
            search: String::new(),
            inactive: true,
        })
        .unwrap()
        .contacts
        .into_iter()
        .map(|c| (c.name, c.customer, c.supplier, c.customer_number))
        .collect();
    let viewed: BTreeSet<(String, bool, bool, String)> = conn
        .prepare(
            "SELECT name, customer, supplier, COALESCE(customer_number, '') FROM report_contacts
              WHERE currency = 'USD' AND terms IS NULL AND active = 1",
        )
        .unwrap()
        .query_map([], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
        })
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert_eq!(viewed.len(), 3);
    assert_eq!(viewed, engine);

    // Every document, the draft too, with its number, kind, state and total.
    let mut engine = BTreeSet::new();
    for side in [InvoiceSide::Sales, InvoiceSide::Purchases] {
        let listed = app
            .invoices_view(&InvoicesQuery {
                side,
                kind: None,
                state: None,
                overdue: false,
                due: false,
                contact: None,
                job: None,
                search: String::new(),
                offset: 0,
                limit: None,
            })
            .unwrap();
        for doc in listed.invoices {
            engine.insert((
                doc.id,
                doc.number,
                code_of(&doc.kind),
                code_of(&doc.state),
                minor(&doc.total),
            ));
        }
    }
    let viewed: BTreeSet<(String, String, String, String, i64)> = conn
        .prepare("SELECT id, number, kind, state, total FROM report_invoices")
        .unwrap()
        .query_map([], |row| {
            Ok((
                row.get(0)?,
                row.get(1)?,
                row.get(2)?,
                row.get(3)?,
                row.get(4)?,
            ))
        })
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert_eq!(viewed.len(), 5);
    assert_eq!(viewed, engine);
    // A credit note's figures, turned by its sign, are taken off the rest.
    let sales: i64 = conn
        .query_row(
            "SELECT SUM(sign * net) FROM report_invoices
              WHERE kind IN ('invoice', 'credit_note') AND state <> 'draft'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(sales, 130_000);

    // Every item, settled or not, with what is still open on it.
    let engine: BTreeSet<(String, String, String, String, i64, i64)> = app
        .open_items_view(&OpenItemsQuery {
            contact: None,
            side: None,
            on: None,
            settled: true,
        })
        .unwrap()
        .items
        .into_iter()
        .map(|item| {
            (
                item.transaction,
                item.account.id,
                code_of(&item.kind),
                item.number,
                minor(&item.amount),
                minor(&item.open),
            )
        })
        .collect();
    let viewed: BTreeSet<(String, String, String, String, i64, i64)> = conn
        .prepare(
            "SELECT transaction_id, account_id, kind, COALESCE(number, ''), amount, open
               FROM report_open_items",
        )
        .unwrap()
        .query_map([], |row| {
            Ok((
                row.get(0)?,
                row.get(1)?,
                row.get(2)?,
                row.get(3)?,
                row.get(4)?,
                row.get(5)?,
            ))
        })
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert_eq!(viewed.len(), 6);
    assert_eq!(viewed, engine);
    let open = grouped(
        &conn,
        "SELECT transaction_id, open FROM report_open_items WHERE side = 'sales'",
    );
    // 1,000 less 100 credited and 300 paid; 400 not yet paid; 50 on account.
    assert_eq!(open.get(&transactions[0]), Some(&60_000));
    assert_eq!(open.get(&transactions[1]), Some(&40_000));
    assert_eq!(open.values().sum::<i64>(), 60_000 + 40_000 - 5_000);
    // An account's open items add up to its balance.
    let open = grouped(
        &conn,
        "SELECT account, SUM(open) FROM report_open_items GROUP BY account",
    );
    let balances = grouped(
        &conn,
        "SELECT account, SUM(amount) FROM report_splits
          WHERE account IN (SELECT account FROM report_open_items) GROUP BY account",
    );
    assert_eq!(open, balances);
    assert_eq!(open.get("Liabilities:Accounts payable"), Some(&25_000));

    // Who each transaction is with, and nobody for the coffee.
    let with: BTreeMap<String, Option<String>> = conn
        .prepare("SELECT id, contact FROM report_transactions")
        .unwrap()
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert_eq!(with.get(&transactions[0]), Some(&Some(BAKERY.to_owned())));
    assert_eq!(with.get(&transactions[2]), Some(&Some(PAPER.to_owned())));
    let nobody: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM report_transactions WHERE contact IS NULL AND description = 'Coffee'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(nobody, 1);
}
