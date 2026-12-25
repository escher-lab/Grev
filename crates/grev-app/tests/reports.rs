//! Statements, driven the way the interface drives them, and the promise that every figure is
//! the sum of the register rows it opens.

use std::sync::atomic::{AtomicU64, Ordering};

use grev_app::api::{
    ColumnKind, Command, CreateAccount, DatePreset, Drill, NewSplit, PostTransaction,
    RegisterQuery, ReportBy, ReportCompare, ReportQuery, ReportRow, ReportRowKind, ReportView,
    SetCleared, SetYearStart,
};
use grev_app::{App, Environment, Identity, NewBook};
use grev_domain::Amount;
use grev_domain::Scale;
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
    // A level deeper, so that parents add up children.
    for (name, parent) in [("Fresh", "Groceries"), ("Pantry", "Groceries")] {
        app.dispatch(Command::CreateAccount(CreateAccount {
            name: name.into(),
            parent: Some(parent.into()),
            kind: None,
            commodity: None,
            code: None,
            placeholder: false,
            ..Default::default()
        }))
        .unwrap();
    }
    app
}

fn post(app: &mut App, date: &str, description: &str, to: &str, from: &str, amount: &str) {
    let split = |account: &str, quantity: String| NewSplit {
        id: None,
        account: account.into(),
        quantity,
        value: None,
        memo: None,
        action: None,
    };
    app.dispatch(Command::PostTransaction(PostTransaction {
        contact: None,
        date: date.into(),
        description: description.into(),
        number: None,
        currency: None,
        notes: None,
        splits: vec![split(to, amount.into()), split(from, format!("-{amount}"))],
    }))
    .unwrap();
}

fn query(report: &str) -> ReportQuery {
    ReportQuery {
        report: report.into(),
        today: Some("2026-11-21".into()),
        ..Default::default()
    }
}

fn report(app: &App, query: &ReportQuery) -> ReportView {
    app.statement_view(query)
        .unwrap_or_else(|error| panic!("{}: {error}", query.report))
}

/// The row for an account, by the end of its path, or for a section's total or a line.
fn row<'a>(view: &'a ReportView, name: &str) -> &'a ReportRow {
    view.rows
        .iter()
        .find(|row| match &row.account {
            Some(account) => account.path.ends_with(name),
            None => {
                row.key == name && matches!(row.kind, ReportRowKind::Total | ReportRowKind::Line)
            }
        })
        .unwrap_or_else(|| panic!("no row {name}"))
}

fn figure(view: &ReportView, name: &str) -> String {
    row(view, name).figures[0].clone().unwrap_or_default()
}

/// A year and a bit of household money.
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
    post(
        &mut app,
        "2026-01-02",
        "Saving",
        "Savings",
        "Checking",
        "500.00",
    );
    app
}

#[test]
fn the_balance_sheet_balances_with_this_year_s_earnings_in_equity() {
    let app = lived_in();
    let mut asked = query("balance-sheet");
    asked.to = Some("2025-12-31".into());
    let view = report(&app, &asked);
    // Checking: 1000 + 12 × (3000 − 1200 − 150.25 − 60).
    assert_eq!(figure(&view, "Checking"), "20077.00");
    assert_eq!(figure(&view, "assets"), "20077.00");
    assert_eq!(figure(&view, "liabilities"), "0.00");
    // Earnings: 36,000 of pay less 14,400 + 1,803 + 720 spent.
    assert_eq!(figure(&view, "earnings"), "19077.00");
    assert_eq!(figure(&view, "equity"), "20077.00");
    let check = view
        .rows
        .iter()
        .find(|row| row.kind == ReportRowKind::Check)
        .unwrap();
    assert_eq!(check.figures[0].as_deref(), Some("0.00"));
    let tiles: Vec<(&str, &str)> = view
        .tiles
        .iter()
        .map(|tile| (tile.key.as_str(), tile.figure.as_str()))
        .collect();
    assert_eq!(
        tiles,
        [
            ("assets", "20077.00"),
            ("liabilities", "0.00"),
            ("net-worth", "20077.00")
        ]
    );
}

#[test]
fn the_income_statement_adds_children_into_parents_month_by_month() {
    let app = lived_in();
    let mut asked = query("income-statement");
    asked.preset = Some(DatePreset::LastYear);
    let view = report(&app, &asked);
    assert_eq!(view.from.as_deref(), Some("2025-01-01"));
    assert_eq!(figure(&view, "Salary"), "36000.00");
    assert_eq!(figure(&view, "Fresh"), "1803.00");
    assert_eq!(figure(&view, "Pantry"), "720.00");
    assert_eq!(figure(&view, "Groceries"), "2523.00");
    assert_eq!(figure(&view, "net-income"), "19077.00");

    asked.by = ReportBy::Quarter;
    let view = report(&app, &asked);
    let kinds: Vec<ColumnKind> = view.columns.iter().map(|column| column.kind).collect();
    assert_eq!(
        kinds,
        [
            ColumnKind::Period,
            ColumnKind::Period,
            ColumnKind::Period,
            ColumnKind::Period,
            ColumnKind::Total
        ]
    );
    let groceries = &row(&view, "Groceries").figures;
    assert_eq!(groceries[0].as_deref(), Some("630.75"));
    assert_eq!(groceries[4].as_deref(), Some("2523.00"));
    assert_eq!(view.columns[1].terms, "from:2025-04-01 to:2025-06-30");

    // Folded to one level below the section, Groceries keeps its children's figures.
    asked.by = ReportBy::One;
    asked.depth = Some(1);
    let view = report(&app, &asked);
    assert!(view.rows.iter().all(|row| {
        row.account
            .as_ref()
            .is_none_or(|a| !a.path.ends_with("Fresh"))
    }));
    assert_eq!(figure(&view, "Groceries"), "2523.00");
}

#[test]
fn a_comparison_sets_the_year_against_the_one_before() {
    let mut app = lived_in();
    post(
        &mut app,
        "2024-06-01",
        "Pay",
        "Checking",
        "Salary",
        "2000.00",
    );
    let mut asked = query("income-statement");
    asked.preset = Some(DatePreset::LastYear);
    asked.compare = ReportCompare::Previous;
    let view = report(&app, &asked);
    let salary = &row(&view, "Salary").figures;
    assert_eq!(
        salary,
        &[
            Some("36000.00".to_owned()),
            Some("2000.00".to_owned()),
            Some("34000.00".to_owned())
        ]
    );
    assert_eq!(view.columns[1].from, "2024-01-01");
}

#[test]
fn the_trial_balance_s_debits_and_credits_agree() {
    let app = lived_in();
    let mut asked = query("trial-balance");
    asked.to = Some("2025-12-31".into());
    let view = report(&app, &asked);
    let totals = view
        .rows
        .iter()
        .find(|row| row.kind == ReportRowKind::Total)
        .unwrap();
    assert_eq!(totals.figures[0], totals.figures[1]);
    let check = view
        .rows
        .iter()
        .find(|row| row.kind == ReportRowKind::Check)
        .unwrap();
    assert_eq!(check.figures[0].as_deref(), Some("0.00"));
    let salary = row(&view, "Salary");
    assert_eq!(salary.figures, [None, Some("36000.00".to_owned())]);
}

#[test]
fn cash_flow_opens_and_closes_with_the_cash_it_moved() {
    let app = lived_in();
    let mut asked = query("cash-flow");
    asked.preset = Some(DatePreset::ThisYear);
    asked.cash = vec!["Checking".into(), "Savings".into()];
    let view = report(&app, &asked);
    assert_eq!(figure(&view, "opening-cash"), "20077.00");
    assert_eq!(figure(&view, "Salary"), "3100.00");
    // The move into savings stays inside the cash accounts.
    assert_eq!(figure(&view, "net-change"), "3100.00");
    assert_eq!(figure(&view, "closing-cash"), "23177.00");
    let check = view
        .rows
        .iter()
        .find(|row| row.kind == ReportRowKind::Check)
        .unwrap();
    assert_eq!(check.figures[0].as_deref(), Some("0.00"));
}

#[test]
fn the_financial_year_moves_the_presets_and_is_undone_like_anything_else() {
    let mut app = lived_in();
    let before = app.content_digest().unwrap();
    app.dispatch(Command::SetYearStart(SetYearStart {
        year_start: "04-06".into(),
    }))
    .unwrap();
    let mut asked = query("income-statement");
    asked.preset = Some(DatePreset::LastYear);
    let view = report(&app, &asked);
    // Today, 21 November 2026, is in the year from 6 April 2026; last year is the one before.
    assert_eq!(view.from.as_deref(), Some("2025-04-06"));
    assert_eq!(view.to, "2026-04-05");
    assert_eq!(view.year_start, "04-06");
    app.dispatch(Command::Undo).unwrap();
    assert_eq!(app.content_digest().unwrap(), before);
    assert!(
        app.dispatch(Command::SetYearStart(SetYearStart {
            year_start: "02-30".into(),
        }))
        .is_err()
    );
}

#[test]
fn a_figure_s_rows_are_its_register_with_its_terms() {
    let app = lived_in();
    let mut asked = query("income-statement");
    asked.preset = Some(DatePreset::LastYear);
    asked.filter = "market".into();
    let view = report(&app, &asked);
    let groceries = row(&view, "Groceries");
    assert_eq!(figure(&view, "Groceries"), "1803.00");
    let Some(Drill::Register(drill)) = &groceries.drill else {
        panic!("Groceries opens a register");
    };
    assert!(drill.subaccounts);
    let rows = app
        .register_view(&RegisterQuery {
            account: drill.account.clone(),
            filter: format!("{} {}", view.columns[0].terms, view.filter),
            offset: 0,
            limit: 1_000,
            subaccounts: drill.subaccounts,
            with: drill.with.clone(),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(rows.match_count, 12);
    assert!(rows.subaccounts);
    assert!(rows.rows.iter().all(|row| {
        row.account
            .as_ref()
            .is_some_and(|account| account.path.ends_with("Fresh"))
    }));
}

// ---------------------------------------------------------------------------------------
// Every figure is the sum of its rows
// ---------------------------------------------------------------------------------------

const ACCOUNTS: &[&str] = &[
    "Checking",
    "Savings",
    "Cash",
    "Credit card",
    "Salary",
    "Interest",
    "Fresh",
    "Pantry",
    "Housing",
    "Dining out",
];
const WORDS: &[&str] = &["Corner shop", "Market", "Pay day", "Transfer"];
const FILTERS: &[&str] = &[
    "",
    "amount>50",
    "money:out",
    "state:cleared",
    "corner",
    "account:checking",
    "\"pay day\" from:2025-03",
    "amount<=20 money:in",
];

fn sum_of_rows(app: &App, account: &str, subaccounts: bool, with: &[String], filter: &str) -> i128 {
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

fn minor(text: &str) -> i128 {
    i128::from(
        Amount::parse_decimal(text, Scale::new(2).unwrap())
            .unwrap()
            .minor(),
    )
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(24))]

    #[test]
    fn every_figure_is_the_sum_of_the_register_rows_it_opens(
        moves in proptest::collection::vec(
            (0..700_u32, 0..ACCOUNTS.len(), 0..ACCOUNTS.len(), 1..20_000_i64, 0..WORDS.len(), any::<bool>()),
            1..30,
        ),
        filter in 0..FILTERS.len(),
        report_index in 0..3_usize,
        by in prop_oneof![Just(ReportBy::One), Just(ReportBy::Quarter)],
    ) {
        let mut app = book();
        for (day, to, from, amount, word, clear) in &moves {
            if to == from {
                continue;
            }
            let date = jiff::civil::date(2025, 1, 1)
                .checked_add(jiff::Span::new().days(i64::from(*day)))
                .unwrap();
            post(
                &mut app,
                &date.to_string(),
                WORDS[*word],
                ACCOUNTS[*to],
                ACCOUNTS[*from],
                &Amount::from_minor(*amount).to_decimal(Scale::new(2).unwrap()),
            );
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
                if let Some(last) = register.rows.iter().find(|row| row.date == date.to_string()) {
                    let _ = app.dispatch(Command::SetCleared(SetCleared {
                        transaction: last.transaction_id.clone(),
                        account: ACCOUNTS[*to].into(),
                        cleared: true,
                    }));
                }
            }
        }
        let report = ["balance-sheet", "income-statement", "cash-flow"][report_index];
        let mut asked = query(report);
        asked.from = Some("2025-01-01".into());
        asked.to = Some("2026-06-30".into());
        asked.by = by;
        asked.filter = FILTERS[filter].into();
        if report == "cash-flow" {
            asked.cash = vec!["Checking".into(), "Savings".into(), "Cash".into()];
        }
        let view = report_view(&app, &asked);
        for row in &view.rows {
            if row.kind != ReportRowKind::Account {
                continue;
            }
            let Some(Drill::Register(drill)) = &row.drill else {
                continue;
            };
            // Each section reads its accounts' figures with the ledger's sign or turned.
            let turned = matches!(
                row.key.as_str(),
                "income" | "liabilities" | "equity" | "day-to-day" | "other-assets" | "debts-and-equity"
            );
            for (column, figure) in view.columns.iter().zip(&row.figures) {
                if column.terms.is_empty() {
                    continue;
                }
                let Some(figure) = figure else { continue };
                let rows = sum_of_rows(
                    &app,
                    &drill.account,
                    drill.subaccounts,
                    &drill.with,
                    &format!("{} {}", column.terms, view.filter),
                );
                let expected = if turned { -rows } else { rows };
                prop_assert_eq!(
                    minor(figure),
                    expected,
                    "{} {:?} {} under {:?}",
                    report,
                    row.account.as_ref().map(|a| a.path.clone()),
                    column.terms,
                    view.filter
                );
            }
        }
    }
}

fn report_view(app: &App, query: &ReportQuery) -> ReportView {
    report(app, query)
}

// ---------------------------------------------------------------------------------------
// Closing entries, budgets and other currencies
// ---------------------------------------------------------------------------------------

#[test]
fn closing_entries_from_gnucash_are_left_out_of_income_and_kept_in_the_balance() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("closed.gnucash");
    std::fs::write(&file, CLOSED_YEAR).unwrap();
    let identity = Identity {
        device_id: "device-a".into(),
        actor: "tester".into(),
    };
    let (app, report_of_import) = App::import_gnucash_with(
        &dir.path().join("book"),
        &file,
        identity,
        Box::<TestEnvironment>::default(),
    )
    .unwrap();
    assert!(
        report_of_import
            .notes
            .iter()
            .any(|note| note.code == "import.closing" && note.count == 1)
    );

    let mut income = query("income-statement");
    income.from = Some("2025-01-01".into());
    income.to = Some("2025-12-31".into());
    let view = report(&app, &income);
    assert_eq!(figure(&view, "Salary"), "2500.00");
    assert!(view.notes.closing_left_out);
    assert!(view.columns[0].terms.ends_with("closing:no"));
    // The salary's rows, without the closing entry, add up to its figure.
    let Some(Drill::Register(drill)) = &row(&view, "Salary").drill else {
        panic!("Salary opens a register");
    };
    let rows = sum_of_rows(&app, &drill.account, false, &[], &view.columns[0].terms);
    assert_eq!(rows, -250_000);

    let mut balance = query("balance-sheet");
    balance.to = Some("2025-12-31".into());
    let view = report(&app, &balance);
    assert_eq!(figure(&view, "Retained earnings"), "2500.00");
    let earnings = view
        .rows
        .iter()
        .find(|row| row.kind == ReportRowKind::Line && row.key == "earnings")
        .unwrap();
    assert_eq!(earnings.figures[0].as_deref(), Some("0.00"));
    assert_eq!(figure(&view, "equity"), "2500.00");
}

#[test]
fn the_budget_report_agrees_with_the_budgets_screen() {
    use grev_app::api::{
        BudgetInput, BudgetPeriodKind, BudgetQuery, BudgetSpan, CommandResult, SetBudgetAmounts,
    };
    let mut app = lived_in();
    let created = app
        .dispatch(Command::CreateBudget(BudgetInput {
            name: "2025".into(),
            notes: None,
            period: BudgetPeriodKind::Month,
            starts_on: "2025-01".into(),
            periods: 12,
            from_last_year: false,
        }))
        .unwrap();
    let CommandResult::BudgetCreated(created) = created.result else {
        panic!("a budget");
    };
    app.dispatch(Command::SetBudgetAmounts(SetBudgetAmounts {
        budget: created.id.clone(),
        account: "Groceries".into(),
        amounts: vec!["200".into(); 12],
    }))
    .unwrap();

    let mut asked = query("budget");
    asked.budget = Some(created.id.clone());
    asked.from = Some("2025-03-01".into());
    asked.to = Some("2025-03-31".into());
    let view = report(&app, &asked);
    let groceries = &row(&view, "Groceries").figures;
    let screen = app
        .budget_view(&BudgetQuery {
            id: created.id,
            period: Some(2),
            span: BudgetSpan::Period,
            today: Some("2026-11-21".into()),
        })
        .unwrap();
    let on_screen = screen
        .rows
        .iter()
        .find(|row| row.account.path.ends_with("Groceries"))
        .unwrap();
    assert_eq!(groceries[0], on_screen.budget);
    assert_eq!(groceries[1], on_screen.actual);
    assert_eq!(groceries[2], on_screen.left);
    assert_eq!(groceries[1].as_deref(), Some("210.25"));
}

#[test]
fn an_account_in_another_currency_is_shown_and_left_out_of_totals() {
    let mut app = lived_in();
    app.dispatch(Command::CreateAccount(CreateAccount {
        name: "Euro account".into(),
        parent: Some("Assets".into()),
        kind: None,
        commodity: Some("EUR".into()),
        code: None,
        placeholder: false,
        ..Default::default()
    }))
    .unwrap();
    let split = |account: &str, quantity: &str, value: &str| NewSplit {
        id: None,
        account: account.into(),
        quantity: quantity.into(),
        value: Some(value.into()),
        memo: None,
        action: None,
    };
    app.dispatch(Command::PostTransaction(PostTransaction {
        contact: None,
        date: "2025-06-01".into(),
        description: "Euros".into(),
        number: None,
        currency: None,
        notes: None,
        splits: vec![
            split("Euro account", "460.00", "500.00"),
            split("Checking", "-500.00", "-500.00"),
        ],
    }))
    .unwrap();
    let mut asked = query("balance-sheet");
    asked.to = Some("2025-12-31".into());
    let view = report(&app, &asked);
    assert_eq!(figure(&view, "Euro account"), "460.00");
    // Checking gave the 500 dollars; the euros are not added in.
    assert_eq!(figure(&view, "assets"), "19577.00");
    assert_eq!(view.notes.left_out.len(), 1);
    assert_eq!(view.notes.left_out[0].commodity.code, "EUR");
}

/// A small GnuCash book whose year was closed: pay in, then the closing entry that moves the
/// year's income into equity, marked as GnuCash marks it. Invented for these tests.
const CLOSED_YEAR: &str = include_str!("../../grev-import/tests/fixtures/closed-year.gnucash");
