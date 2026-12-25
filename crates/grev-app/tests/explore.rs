//! The Explorer, driven the way the interface drives it, with the promise that every figure is
//! the sum of the register rows it opens; and reports saved by name, with undo.

use std::collections::HashSet;
use std::sync::atomic::{AtomicU64, Ordering};

use grev_app::api::{
    Command, CommandResult, ContactInput, CreateAccount, DatePreset, DocumentFormat, EditReport,
    ExploreKey, ExploreLine, ExploreMeasure, ExploreQuery, ExploreValue, ExploreView, NewSplit,
    PostTransaction, RegisterQuery, ReportBy, ReportQuery, SaveReport, SavedDefinition, SavedKind,
    SavedReportRef, SetCleared,
};
use grev_app::{App, AppError, Environment, Identity, NewBook};
use grev_domain::{Amount, ErrorCode, Scale};
use jiff::Timestamp;
use proptest::prelude::*;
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
    let mut app = App::in_memory(&new, identity, Box::<TestEnvironment>::default()).unwrap();
    for (name, parent) in [("Fresh", "Groceries"), ("Pantry", "Groceries")] {
        create(&mut app, name, parent, None);
    }
    app
}

fn create(app: &mut App, name: &str, parent: &str, commodity: Option<&str>) {
    app.dispatch(Command::CreateAccount(CreateAccount {
        name: name.into(),
        parent: Some(parent.into()),
        kind: None,
        commodity: commodity.map(Into::into),
        code: None,
        placeholder: false,
        ..Default::default()
    }))
    .unwrap();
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

fn post(app: &mut App, date: &str, description: &str, to: &str, from: &str, amount: &str) {
    post_splits(
        app,
        date,
        description,
        vec![split(to, amount), split(from, &format!("-{amount}"))],
    );
}

fn post_splits(app: &mut App, date: &str, description: &str, splits: Vec<NewSplit>) {
    post_in(app, date, description, None, splits);
}

fn post_in(
    app: &mut App,
    date: &str,
    description: &str,
    currency: Option<&str>,
    splits: Vec<NewSplit>,
) {
    app.dispatch(Command::PostTransaction(PostTransaction {
        contact: None,
        date: date.into(),
        description: description.into(),
        number: None,
        currency: currency.map(Into::into),
        notes: None,
        splits,
    }))
    .unwrap();
}

/// A transaction with someone, or with no one.
fn post_with(
    app: &mut App,
    date: &str,
    description: &str,
    contact: Option<&str>,
    splits: Vec<NewSplit>,
) {
    app.dispatch(Command::PostTransaction(PostTransaction {
        contact: contact.map(Into::into),
        date: date.into(),
        description: description.into(),
        number: None,
        currency: None,
        notes: None,
        splits,
    }))
    .unwrap();
}

/// A year of household money, and a little of the next.
fn lived_in() -> App {
    let mut app = book();
    post(
        &mut app,
        "2025-01-01",
        "Opening",
        "Checking",
        "Opening balances",
        "1000.00",
    );
    for month in 1..=12 {
        let day = |d: u8| format!("2025-{month:02}-{d:02}");
        post(&mut app, &day(1), "Pay", "Checking", "Salary", "3000.00");
        post(&mut app, &day(3), "Rent", "Housing", "Checking", "1200.00");
        post(&mut app, &day(9), "Market", "Fresh", "Checking", "150.25");
        post(
            &mut app,
            &day(16),
            "Corner shop",
            "Pantry",
            "Credit card",
            "60.00",
        );
        post(
            &mut app,
            &day(20),
            "Card",
            "Credit card",
            "Checking",
            "60.00",
        );
    }
    post(
        &mut app,
        "2026-01-01",
        "Pay",
        "Checking",
        "Salary",
        "3100.00",
    );
    app
}

fn explore(app: &App, query: &ExploreQuery) -> ExploreView {
    app.explore_view(query)
        .unwrap_or_else(|error| panic!("{query:?}: {error}"))
}

fn query(rows: &[&str], columns: Option<&str>) -> ExploreQuery {
    ExploreQuery {
        rows: rows.iter().map(|row| (*row).to_owned()).collect(),
        columns: columns.map(Into::into),
        today: Some("2026-11-21".into()),
        ..Default::default()
    }
}

/// A key in words, as a test names it.
fn name(key: &ExploreKey) -> String {
    match &key.value {
        ExploreValue::Account(account) => account.account.path.clone(),
        ExploreValue::Other(account) => format!("other {}", account.path),
        ExploreValue::Several => "several".into(),
        ExploreValue::NoOther => "no other".into(),
        ExploreValue::Description(description) => description.text.clone(),
        ExploreValue::Period(period) => format!("{}..{}", period.from, period.to),
        ExploreValue::State(state) => format!("{:?}", state.state),
        ExploreValue::Document(document) => format!("document {}", document.linked),
        ExploreValue::Contact(contact) => format!("contact {}", contact.name),
        ExploreValue::NoContact => "no contact".into(),
        ExploreValue::Rest(rest) => format!("{} more", rest.count),
    }
}

fn line<'a>(view: &'a ExploreView, wanted: &str) -> &'a ExploreLine {
    view.lines
        .iter()
        .find(|line| line.keys.iter().map(name).collect::<Vec<_>>().join(" / ") == wanted)
        .unwrap_or_else(|| {
            let names: Vec<String> = view
                .lines
                .iter()
                .map(|line| line.keys.iter().map(name).collect::<Vec<_>>().join(" / "))
                .collect();
            panic!("no line {wanted} among {names:?}")
        })
}

fn total(line: &ExploreLine) -> String {
    line.figures.last().cloned().flatten().unwrap_or_default()
}

#[test]
fn spending_by_category_by_month() {
    let app = lived_in();
    let mut asked = query(&["account:2"], Some("month"));
    asked.accounts = vec!["Expenses".into()];
    asked.preset = Some(DatePreset::LastYear);
    let view = explore(&app, &asked);

    assert_eq!(
        (view.from.as_str(), view.to.as_str()),
        ("2025-01-01", "2025-12-31")
    );
    assert_eq!(view.heads.len(), 12);
    assert_eq!(name(&view.heads[0]), "2025-01-01..2025-01-31");
    assert_eq!(view.heads[0].terms, "from:2025-01-01 to:2025-01-31");
    let names: Vec<String> = view.lines.iter().map(|line| name(&line.keys[0])).collect();
    assert_eq!(names, ["Expenses:Groceries", "Expenses:Housing"]);

    let groceries = line(&view, "Expenses:Groceries");
    assert_eq!(groceries.figures.len(), 13);
    assert_eq!(groceries.figures[0].as_deref(), Some("210.25"));
    assert_eq!(total(groceries), "2523.00");
    let register = groceries.keys[0].register.as_ref().unwrap();
    assert!(register.subaccounts);
    assert_eq!(total(line(&view, "Expenses:Housing")), "14400.00");
    assert_eq!(view.totals[0].as_deref(), Some("1410.25"));
    assert_eq!(
        view.totals.last().cloned().flatten().as_deref(),
        Some("16923.00")
    );
    assert_eq!(view.terms, "from:2025-01-01 to:2025-12-31");
    assert_eq!(view.notes.entries, 36);
    assert_eq!(view.accounts.len(), 1);
    assert!(
        view.register
            .as_ref()
            .is_some_and(|drill| drill.subaccounts)
    );
}

#[test]
fn income_and_debts_read_the_way_a_person_reads_them() {
    let app = lived_in();
    let mut asked = query(&["account:1"], None);
    asked.preset = Some(DatePreset::LastYear);
    let view = explore(&app, &asked);
    assert_eq!(total(line(&view, "Income")), "36000.00");
    assert_eq!(total(line(&view, "Expenses")), "16923.00");
    // The card was charged 720.00 and paid 720.00.
    assert_eq!(total(line(&view, "Liabilities")), "0.00");
    // Nothing is opened from every account at once.
    assert!(view.register.is_none());
    assert!(
        view.lines
            .iter()
            .all(|line| line.keys[0].register.is_some())
    );
}

#[test]
fn the_other_account_says_where_money_came_from_and_went() {
    let mut app = lived_in();
    // Pay split three ways: the salary, tax withheld, and the account.
    post_splits(
        &mut app,
        "2025-12-31",
        "Bonus",
        vec![
            split("Checking", "800.00"),
            split("Salary", "-1000.00"),
            split("Other expenses", "200.00"),
        ],
    );
    let mut asked = query(&["other"], None);
    asked.accounts = vec!["Checking".into()];
    asked.preset = Some(DatePreset::LastYear);
    let view = explore(&app, &asked);
    assert_eq!(total(line(&view, "other Income:Salary")), "36000.00");
    assert_eq!(total(line(&view, "other Expenses:Housing")), "-14400.00");
    assert_eq!(
        total(line(&view, "other Equity:Opening balances")),
        "1000.00"
    );
    assert_eq!(total(line(&view, "several")), "800.00");
    let salary = &line(&view, "other Income:Salary").keys[0];
    assert_eq!(salary.terms, "split:no");
    assert_eq!(salary.with.len(), 1);
    assert_eq!(line(&view, "several").keys[0].terms, "split:yes");

    // Money in and out, and how many transactions.
    asked.measure = ExploreMeasure::MoneyOut;
    let out = explore(&app, &asked);
    assert_eq!(out.measure_terms, "money:out");
    assert_eq!(total(line(&out, "other Expenses:Housing")), "14400.00");
    assert!(
        out.lines
            .iter()
            .find(|line| name(&line.keys[0]) == "other Income:Salary")
            .is_none_or(|line| line.figures[0].is_none() || total(line) == "0.00")
    );
    asked.measure = ExploreMeasure::Transactions;
    let counted = explore(&app, &asked);
    assert_eq!(total(line(&counted, "other Income:Salary")), "12");
    assert_eq!(
        counted.totals.last().cloned().flatten().as_deref(),
        Some("50")
    );
    asked.measure = ExploreMeasure::Average;
    let average = explore(&app, &asked);
    assert_eq!(
        total(line(&average, "other Expenses:Groceries:Fresh")),
        "-150.25"
    );
}

#[test]
fn descriptions_states_and_documents_are_groups_a_register_can_open() {
    let mut app = lived_in();
    // The first rent is cleared.
    let rows = app
        .register_view(&RegisterQuery {
            account: "Housing".into(),
            filter: String::new(),
            offset: 0,
            limit: 1,
            ..Default::default()
        })
        .unwrap();
    app.dispatch(Command::SetCleared(SetCleared {
        transaction: rows.rows[0].transaction_id.clone(),
        account: "Housing".into(),
        cleared: true,
    }))
    .unwrap();

    let mut asked = query(&["description", "state"], None);
    asked.accounts = vec!["Expenses".into()];
    asked.preset = Some(DatePreset::LastYear);
    let view = explore(&app, &asked);
    assert_eq!(total(line(&view, "Rent / Cleared")), "1200.00");
    assert_eq!(total(line(&view, "Rent / Unreconciled")), "13200.00");
    let rent = &line(&view, "Rent / Cleared").keys;
    assert_eq!(rent[0].terms, "description:\"Rent\"");
    assert_eq!(rent[1].terms, "state:cleared");

    let mut asked = query(&["document"], None);
    asked.accounts = vec!["Expenses".into()];
    asked.preset = Some(DatePreset::LastYear);
    let view = explore(&app, &asked);
    assert_eq!(total(line(&view, "document false")), "16923.00");
    assert_eq!(line(&view, "document false").keys[0].terms, "document:no");
}

#[test]
fn other_currencies_and_closing_entries_are_left_out_and_said_to_be() {
    let mut app = lived_in();
    create(&mut app, "Euro account", "Assets", Some("EUR"));
    create(&mut app, "Travel", "Expenses", Some("EUR"));
    post_in(
        &mut app,
        "2025-06-01",
        "Hotel",
        Some("EUR"),
        vec![split("Travel", "300.00"), split("Euro account", "-300.00")],
    );
    let mut asked = query(&["account"], None);
    asked.accounts = vec!["Expenses".into()];
    asked.preset = Some(DatePreset::LastYear);
    let view = explore(&app, &asked);
    assert_eq!(view.notes.left_out.len(), 1);
    assert_eq!(view.notes.left_out[0].commodity.code, "EUR");
    assert_eq!(view.notes.left_out[0].entries, 1);
    assert_eq!(view.currencies.len(), 2);
    asked.currency = Some("EUR".into());
    let euros = explore(&app, &asked);
    assert_eq!(total(line(&euros, "Expenses:Travel")), "300.00");
    assert_eq!(euros.currency.code, "EUR");
}

#[test]
fn closing_entries_are_left_out_unless_the_filter_asks_for_them() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("closed.gnucash");
    std::fs::write(&file, CLOSED_YEAR).unwrap();
    let identity = Identity {
        device_id: "device-a".into(),
        actor: "tester".into(),
    };
    let (app, _) = App::import_gnucash_with(
        &dir.path().join("book"),
        &file,
        identity,
        Box::<TestEnvironment>::default(),
    )
    .unwrap();
    let mut asked = query(&["account"], None);
    asked.from = Some("2025-01-01".into());
    asked.to = Some("2025-12-31".into());
    asked.accounts = vec!["Salary".into()];
    let view = explore(&app, &asked);
    assert_eq!(view.notes.closing_left_out, 1);
    assert!(view.terms.ends_with("closing:no"));
    assert_eq!(total(line(&view, "Salary")), "2500.00");
    asked.filter = "closing:yes".into();
    let closing = explore(&app, &asked);
    assert_eq!(closing.notes.closing_left_out, 0);
    assert_eq!(total(line(&closing, "Salary")), "-2500.00");
}

const CLOSED_YEAR: &str = include_str!("../../grev-import/tests/fixtures/closed-year.gnucash");

#[test]
fn past_two_hundred_rows_the_rest_are_put_together() {
    let mut app = book();
    for number in 0..205 {
        post(
            &mut app,
            "2025-03-01",
            &format!("Shop {number:03}"),
            "Dining out",
            "Checking",
            &format!("{}.00", number + 1),
        );
    }
    let mut asked = query(&["description"], None);
    asked.accounts = vec!["Dining out".into()];
    asked.from = Some("2025-01-01".into());
    asked.to = Some("2025-12-31".into());
    let view = explore(&app, &asked);
    assert_eq!(view.lines.len(), 200);
    assert_eq!(view.notes.rows_together, 6);
    // The six smallest: 1.00 to 6.00.
    let rest = view.lines.last().unwrap();
    assert_eq!(name(&rest.keys[0]), "6 more");
    assert!(!rest.keys[0].opens);
    assert_eq!(total(rest), "21.00");
    assert_eq!(name(&view.lines[0].keys[0]), "Shop 006");
}

#[test]
fn what_cannot_be_grouped_by_is_refused() {
    let app = lived_in();
    let code = |query: &ExploreQuery| match app.explore_view(query) {
        Err(error) => error.code().to_owned(),
        Ok(_) => "accepted".into(),
    };
    assert_eq!(code(&query(&["colour"], None)), "explore.dimension");
    assert_eq!(code(&query(&[], None)), "explore.dimension");
    assert_eq!(
        code(&query(&["account", "month", "state"], None)),
        "explore.dimension"
    );
    assert_eq!(code(&query(&["month"], Some("month"))), "explore.dimension");
    let mut long = query(&["account:1"], Some("month"));
    long.from = Some("2019-01-01".into());
    long.to = Some("2025-12-31".into());
    assert_eq!(code(&long), "report.too_many_columns");
}

// ---------------------------------------------------------------------------------------
// Every figure is the sum of its rows
// ---------------------------------------------------------------------------------------

const ACCOUNTS: &[&str] = &[
    "Checking",
    "Savings",
    "Credit card",
    "Salary",
    "Interest",
    "Fresh",
    "Pantry",
    "Housing",
    "Dining out",
];
const WORDS: &[&str] = &["Corner shop", "Market", "Pay day", "Transfer"];
/// Whom each of the words' transactions is with, if anyone.
const CONTACTS: &[Option<&str>] = &[
    Some("Corner Shop (made up)"),
    Some("Harbor Lane Bakery (made up)"),
    // A name the bakery's holds whole, whose figures cannot open apart from the bakery's.
    Some("Bakery (made up)"),
    None,
];
const FILTERS: &[&str] = &[
    "",
    "amount>50",
    "state:cleared",
    "corner",
    "money:out",
    "contact:bakery",
];
const SCOPES: &[&[&str]] = &[&[], &["Expenses"], &["Checking"], &["Groceries", "Housing"]];
const DIMENSIONS: &[&str] = &[
    "account",
    "account:1",
    "account:2",
    "account:3",
    "other",
    "description",
    "quarter",
    "state",
    "contact",
];

/// A made-up customer, with nothing but a name.
fn customer(app: &mut App, name: &str) {
    app.dispatch(Command::CreateContact(ContactInput {
        name: name.into(),
        customer: true,
        supplier: false,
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
    }))
    .unwrap();
}

#[test]
fn contacts_are_groups_a_register_can_open() {
    let mut app = lived_in();
    let bakery = "Harbor Lane Bakery (made up)";
    let grocer = "Corner \"Best\" Grocer (made up)";
    // A name the bakery's holds whole.
    let short = "Bakery (made up)";
    customer(&mut app, bakery);
    customer(&mut app, grocer);
    customer(&mut app, short);
    let with = |app: &mut App, date: &str, description: &str, contact: &str, amount: &str| {
        post_with(
            app,
            date,
            description,
            Some(contact),
            vec![
                split("Fresh", amount),
                split("Checking", &format!("-{amount}")),
            ],
        );
    };
    with(
        &mut app,
        "2025-06-10",
        "Bread for the office",
        bakery,
        "40.00",
    );
    with(&mut app, "2025-07-10", "Bread again", bakery, "35.00");
    with(&mut app, "2025-08-10", "Fruit", grocer, "12.00");
    with(&mut app, "2025-09-10", "Rolls", short, "9.00");

    let mut asked = query(&["contact"], None);
    asked.accounts = vec!["Expenses".into()];
    asked.preset = Some(DatePreset::LastYear);
    let view = explore(&app, &asked);
    let named = |wanted: &str| line(&view, &format!("contact {wanted}"));
    assert_eq!(total(named(bakery)), "75.00");
    assert_eq!(total(named(grocer)), "12.00");
    assert_eq!(total(named(short)), "9.00");
    // By name, and those with no one last.
    let order: Vec<String> = view.lines.iter().map(|line| name(&line.keys[0])).collect();
    assert_eq!(
        order,
        [
            format!("contact {short}"),
            format!("contact {grocer}"),
            format!("contact {bakery}"),
            "no contact".to_owned()
        ]
    );

    // A contact opens the register of the entries with them, which add up to the figure.
    let key = &named(bakery).keys[0];
    assert_eq!(key.terms, format!("contact:\"{bakery}\""));
    let (account, subaccounts, with, filter) = opened(&view, &[key]).unwrap();
    let opened_rows = rows(&app, &account, subaccounts, &with, &filter);
    assert_eq!(opened_rows.len(), 2);
    assert_eq!(
        opened_rows.iter().map(|(amount, _)| amount).sum::<i128>(),
        minor("75.00")
    );
    // A name a term cannot hold, a name another's holds whole, and those with no one, open
    // nothing.
    assert!(!named(grocer).keys[0].opens);
    assert!(!named(short).keys[0].opens);
    assert!(!line(&view, "no contact").keys[0].opens);

    // The Explorer's filter knows contacts as a register's does.
    asked.filter = "contact:\"harbor lane\"".into();
    let view = explore(&app, &asked);
    assert!(view.notes.ignored.is_empty());
    let order: Vec<String> = view.lines.iter().map(|line| name(&line.keys[0])).collect();
    assert_eq!(order, [format!("contact {bakery}")]);
    assert_eq!(
        view.totals.last().cloned().flatten().as_deref(),
        Some("75.00")
    );
}

/// Whether an account, by the last part of its path, is read as credits.
fn turned(path: &str) -> bool {
    let last = path.rsplit(':').next().unwrap_or(path);
    matches!(
        last,
        "Credit card" | "Salary" | "Interest" | "Opening balances"
    ) || path.starts_with("Income")
        || path.starts_with("Liabilities")
        || path.starts_with("Equity")
}

/// The rows a register shows: each one's amount as read and its transaction.
fn rows(
    app: &App,
    account: &str,
    subaccounts: bool,
    with: &[String],
    filter: &str,
) -> Vec<(i128, String)> {
    let scale = Scale::new(2).unwrap();
    let mut found = Vec::new();
    let mut offset = 0;
    loop {
        let page = app
            .register_view(&RegisterQuery {
                account: account.into(),
                filter: filter.into(),
                offset,
                limit: 1_000,
                subaccounts,
                with: with.to_vec(),
                ..Default::default()
            })
            .unwrap();
        let own = page.account.path.clone();
        for row in &page.rows {
            let path = row
                .account
                .as_ref()
                .map_or(own.as_str(), |a| a.path.as_str());
            let amount = i128::from(Amount::parse_decimal(&row.amount, scale).unwrap().minor());
            found.push((
                if turned(path) { -amount } else { amount },
                row.transaction_id.clone(),
            ));
        }
        offset += page.rows.len() as u32;
        if page.rows.is_empty() || offset >= page.match_count {
            return found;
        }
    }
}

fn minor(text: &str) -> i128 {
    i128::from(
        Amount::parse_decimal(text, Scale::new(2).unwrap())
            .unwrap()
            .minor(),
    )
}

/// Where a figure's rows are, as the interface works it out: the narrowest register its keys
/// name, or the account explored; every key's terms; the accounts they must touch.
fn opened(view: &ExploreView, keys: &[&ExploreKey]) -> Option<(String, bool, Vec<String>, String)> {
    if keys.iter().any(|key| !key.opens) {
        return None;
    }
    let register = keys
        .iter()
        .filter_map(|key| {
            let drill = key.register.as_ref()?;
            let depth = match &key.value {
                ExploreValue::Account(account) => account.account.path.matches(':').count(),
                _ => 0,
            };
            Some((depth, !drill.subaccounts, drill))
        })
        .max_by_key(|(depth, narrow, _)| (*depth, *narrow))
        .map(|(_, _, drill)| drill)
        .or(view.register.as_ref())?;
    let mut terms = vec![view.terms.clone()];
    terms.extend(keys.iter().map(|key| key.terms.clone()));
    terms.push(view.measure_terms.clone());
    terms.push(view.filter.clone());
    let filter = terms
        .into_iter()
        .filter(|term| !term.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    let with = keys.iter().flat_map(|key| key.with.clone()).collect();
    Some((register.account.clone(), register.subaccounts, with, filter))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(24))]

    #[test]
    fn every_figure_is_the_sum_of_the_register_rows_it_opens(
        moves in proptest::collection::vec(
            (0..500_u32, 0..ACCOUNTS.len(), 0..ACCOUNTS.len(), 1..20_000_i64, 0..WORDS.len(), any::<bool>(), any::<bool>()),
            1..30,
        ),
        filter in 0..FILTERS.len(),
        scope in 0..SCOPES.len(),
        row in 0..DIMENSIONS.len(),
        inner in proptest::option::of(0..DIMENSIONS.len()),
        column in proptest::option::of(0..DIMENSIONS.len()),
        measure in prop_oneof![
            Just(ExploreMeasure::Total),
            Just(ExploreMeasure::MoneyIn),
            Just(ExploreMeasure::MoneyOut),
            Just(ExploreMeasure::Transactions),
        ],
    ) {
        let mut app = book();
        for contact in CONTACTS.iter().flatten() {
            customer(&mut app, contact);
        }
        for (day, to, from, amount, word, clear, three) in &moves {
            if to == from {
                continue;
            }
            let date = jiff::civil::date(2025, 1, 1)
                .checked_add(jiff::Span::new().days(i64::from(*day)))
                .unwrap()
                .to_string();
            let cents = Amount::from_minor(*amount).to_decimal(Scale::new(2).unwrap());
            if *three {
                // Split three ways: half to one account, half to another.
                let half = Amount::from_minor(*amount / 2).to_decimal(Scale::new(2).unwrap());
                let rest = Amount::from_minor(*amount - *amount / 2).to_decimal(Scale::new(2).unwrap());
                let third = ACCOUNTS[(*to + 1) % ACCOUNTS.len()];
                if third == ACCOUNTS[*from] {
                    continue;
                }
                post_with(&mut app, &date, WORDS[*word], CONTACTS[*word], vec![
                    split(ACCOUNTS[*to], &half),
                    split(third, &rest),
                    split(ACCOUNTS[*from], &format!("-{cents}")),
                ]);
            } else {
                post_with(&mut app, &date, WORDS[*word], CONTACTS[*word], vec![
                    split(ACCOUNTS[*to], &cents),
                    split(ACCOUNTS[*from], &format!("-{cents}")),
                ]);
            }
            if *clear {
                let register = app
                    .register_view(&RegisterQuery {
                        account: ACCOUNTS[*to].into(),
                        filter: String::new(),
                        offset: 0,
                        limit: 1_000,
                        ..Default::default()
                    })
                    .unwrap();
                if let Some(last) = register.rows.iter().find(|row| row.date == date) {
                    let _ = app.dispatch(Command::SetCleared(SetCleared {
                        transaction: last.transaction_id.clone(),
                        account: ACCOUNTS[*to].into(),
                        cleared: true,
                    }));
                }
            }
        }
        let mut rows_asked = vec![DIMENSIONS[row]];
        if let Some(inner) = inner && inner != row {
            rows_asked.push(DIMENSIONS[inner]);
        }
        let columns = column
            .filter(|column| !rows_asked.contains(&DIMENSIONS[*column]))
            .map(|column| DIMENSIONS[column]);
        let mut asked = query(&rows_asked, columns);
        asked.accounts = SCOPES[scope].iter().map(|account| (*account).to_owned()).collect();
        asked.from = Some("2025-01-01".into());
        asked.to = Some("2026-06-30".into());
        asked.filter = FILTERS[filter].into();
        asked.measure = measure;
        let view = explore(&app, &asked);

        let check = |keys: &[&ExploreKey], figure: &Option<String>| -> Result<(), TestCaseError> {
            let Some(figure) = figure else { return Ok(()) };
            let Some((account, subaccounts, with, filter)) = opened(&view, keys) else {
                return Ok(());
            };
            // Money in and out are what went in and out as the ledger keeps it; the total is
            // read as each account reads; transactions are counted once each.
            let expected = match measure {
                ExploreMeasure::Transactions => {
                    let found = rows(&app, &account, subaccounts, &with, &filter);
                    let distinct: HashSet<&String> = found.iter().map(|(_, id)| id).collect();
                    distinct.len() as i128
                }
                ExploreMeasure::MoneyIn => raw_rows(&app, &account, subaccounts, &with, &filter),
                ExploreMeasure::MoneyOut => -raw_rows(&app, &account, subaccounts, &with, &filter),
                _ => rows(&app, &account, subaccounts, &with, &filter)
                    .iter()
                    .map(|(amount, _)| *amount)
                    .sum(),
            };
            let shown = if measure == ExploreMeasure::Transactions {
                figure.parse::<i128>().unwrap()
            } else {
                minor(figure)
            };
            prop_assert_eq!(
                shown,
                expected,
                "{:?} at {} {} {:?} under {}",
                keys.iter().map(|key| name(key)).collect::<Vec<_>>(),
                account,
                subaccounts,
                with,
                filter
            );
            Ok(())
        };

        for line in &view.lines {
            let keys: Vec<&ExploreKey> = line.keys.iter().collect();
            if view.heads.is_empty() {
                check(&keys, &line.figures[0])?;
                continue;
            }
            for (head, figure) in view.heads.iter().zip(&line.figures) {
                let mut cell = keys.clone();
                cell.push(head);
                check(&cell, figure)?;
            }
            check(&keys, line.figures.last().unwrap())?;
        }
        for (head, figure) in view.heads.iter().zip(&view.totals) {
            check(&[head], figure)?;
        }
    }
}

/// What a register's rows add up to as the ledger keeps them: debits positive.
fn raw_rows(app: &App, account: &str, subaccounts: bool, with: &[String], filter: &str) -> i128 {
    let scale = Scale::new(2).unwrap();
    let mut sum = 0_i128;
    let mut offset = 0;
    loop {
        let page = app
            .register_view(&RegisterQuery {
                account: account.into(),
                filter: filter.into(),
                offset,
                limit: 1_000,
                subaccounts,
                with: with.to_vec(),
                ..Default::default()
            })
            .unwrap();
        for row in &page.rows {
            sum += i128::from(Amount::parse_decimal(&row.amount, scale).unwrap().minor());
        }
        offset += page.rows.len() as u32;
        if page.rows.is_empty() || offset >= page.match_count {
            return sum;
        }
    }
}

// ---------------------------------------------------------------------------------------
// Saved reports
// ---------------------------------------------------------------------------------------

fn statement() -> SavedDefinition {
    SavedDefinition::Statement(ReportQuery {
        report: "income-statement".into(),
        preset: Some(DatePreset::LastYear),
        by: ReportBy::Month,
        today: Some("2026-11-21".into()),
        ..Default::default()
    })
}

fn saved_id(outcome: &grev_app::api::Outcome) -> String {
    match &outcome.result {
        CommandResult::ReportSaved(created) | CommandResult::ReportEdited(created) => {
            created.id.clone()
        }
        other => panic!("not saved: {other:?}"),
    }
}

#[test]
fn a_report_is_saved_renamed_and_deleted_and_each_undone() {
    let mut app = lived_in();
    let before = app.content_digest().unwrap();

    let saved = app
        .dispatch(Command::SaveReport(SaveReport {
            name: "  Monthly spending ".into(),
            notes: "For the review".into(),
            definition: statement(),
        }))
        .unwrap();
    let id = saved_id(&saved);
    assert_eq!(
        saved.undo.undo.as_ref().map(|undo| undo.command.as_str()),
        Some("report.save")
    );
    let listed = app.reports_view().unwrap().saved;
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].name, "Monthly spending");
    assert_eq!(listed[0].kind, SavedKind::Statement);
    assert_eq!(listed[0].report.as_deref(), Some("income-statement"));
    let opened = app
        .saved_report_view(&SavedReportRef { id: id.clone() })
        .unwrap();
    let SavedDefinition::Statement(query) = &opened.definition else {
        panic!("a statement was saved");
    };
    // It counts from the day it is opened, not the day it was saved.
    assert_eq!(query.today, None);
    assert_eq!(query.by, ReportBy::Month);
    let saved_digest = app.content_digest().unwrap();

    app.dispatch(Command::EditReport(EditReport {
        id: id.clone(),
        name: Some("Spending by month".into()),
        notes: None,
        definition: None,
    }))
    .unwrap();
    assert_eq!(
        app.reports_view().unwrap().saved[0].name,
        "Spending by month"
    );
    assert_eq!(app.reports_view().unwrap().saved[0].notes, "For the review");

    app.dispatch(Command::Undo).unwrap();
    assert_eq!(app.content_digest().unwrap(), saved_digest);
    app.dispatch(Command::Redo).unwrap();
    assert_eq!(
        app.reports_view().unwrap().saved[0].name,
        "Spending by month"
    );

    app.dispatch(Command::DeleteReport(SavedReportRef { id: id.clone() }))
        .unwrap();
    assert!(app.reports_view().unwrap().saved.is_empty());
    app.dispatch(Command::Undo).unwrap();
    assert_eq!(app.reports_view().unwrap().saved.len(), 1);
    app.dispatch(Command::Undo).unwrap();
    app.dispatch(Command::Undo).unwrap();
    assert_eq!(app.content_digest().unwrap(), before);
}

#[test]
fn a_saved_report_needs_a_name_of_its_own_and_stays_its_kind() {
    let mut app = lived_in();
    let code = |result: Result<grev_app::api::Outcome, AppError>| match result {
        Err(error) => error.code().to_owned(),
        Ok(_) => "accepted".into(),
    };
    let save = |name: &str, definition: SavedDefinition| {
        Command::SaveReport(SaveReport {
            name: name.into(),
            notes: String::new(),
            definition,
        })
    };
    assert_eq!(
        code(app.dispatch(save("  ", statement()))),
        "report.name_required"
    );
    let first = app.dispatch(save("Spending", statement())).unwrap();
    assert_eq!(
        code(app.dispatch(save("spending", statement()))),
        "report.name_taken"
    );
    let exploration = SavedDefinition::Exploration(query(&["account:2"], Some("month")));
    let explored = app
        .dispatch(save("By category", exploration.clone()))
        .unwrap();
    assert_eq!(
        code(app.dispatch(Command::EditReport(EditReport {
            id: saved_id(&first),
            name: None,
            notes: None,
            definition: Some(exploration),
        }))),
        "report.kind_fixed"
    );
    let bad = SavedDefinition::Exploration(query(&["colour"], None));
    assert_eq!(
        code(app.dispatch(save("Colours", bad))),
        "explore.dimension"
    );
    let unknown = SavedDefinition::Statement(ReportQuery {
        report: "horoscope".into(),
        ..Default::default()
    });
    assert_eq!(
        code(app.dispatch(save("Stars", unknown))),
        "report.not_found"
    );
    // Saving again what is already saved changes nothing.
    let same = app
        .dispatch(Command::EditReport(EditReport {
            id: saved_id(&explored),
            name: Some("By category".into()),
            notes: None,
            definition: None,
        }))
        .unwrap();
    assert!(same.change_set.is_none());
    assert_eq!(
        code(app.dispatch(Command::DeleteReport(SavedReportRef {
            id: "not-an-id".into()
        }))),
        "report.not_found"
    );
}
