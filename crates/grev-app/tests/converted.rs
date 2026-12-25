//! Statements in one currency: accounts in other currencies converted, balances at the rate on
//! their date and what moved on each transaction's own, with the lines that make them balance.

use std::sync::atomic::{AtomicU64, Ordering};

use grev_app::api::{
    Command, CreateAccount, NewSplit, OverviewQuery, PostTransaction, RegisterQuery, ReportQuery,
    ReportRow, ReportRowKind, ReportView, SetPrice,
};
use grev_app::{App, Environment, Identity, NewBook};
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

fn rate(app: &mut App, date: &str, price: &str) {
    app.dispatch(Command::SetPrice(SetPrice {
        commodity: "EUR".into(),
        currency: Some("USD".into()),
        date: date.into(),
        price: price.into(),
        replaces: None,
    }))
    .unwrap();
}

/// Each split as account, quantity and value; the transaction in `currency`.
fn post(
    app: &mut App,
    date: &str,
    description: &str,
    currency: &str,
    splits: &[(&str, &str, &str)],
) {
    app.dispatch(Command::PostTransaction(PostTransaction {
        contact: None,
        date: date.into(),
        description: description.into(),
        number: None,
        currency: Some(currency.into()),
        notes: None,
        splits: splits
            .iter()
            .map(|(account, quantity, value)| NewSplit {
                id: None,
                account: (*account).into(),
                quantity: (*quantity).into(),
                value: Some((*value).into()),
                memo: None,
                action: None,
            })
            .collect(),
    }))
    .unwrap();
}

/// A household in dollars with a euro account: euros bought, then spent on a hotel in euros and
/// on dinner kept in dollars. The euro is 1.10 dollars at the start of 2025, 1.08 from June and
/// 1.20 at the year's end.
fn travelled() -> App {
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
    create(&mut app, "Euro account", "Assets", Some("EUR"));
    create(&mut app, "Travel", "Expenses", Some("EUR"));
    rate(&mut app, "2025-01-01", "1.10");
    rate(&mut app, "2025-06-01", "1.08");
    rate(&mut app, "2025-12-31", "1.20");
    post(
        &mut app,
        "2025-01-01",
        "Opening",
        "USD",
        &[
            ("Checking", "1000.00", "1000.00"),
            ("Opening balances", "-1000.00", "-1000.00"),
        ],
    );
    // Dollars out, euros in: a transaction in dollars.
    post(
        &mut app,
        "2025-06-01",
        "Euros",
        "USD",
        &[
            ("Euro account", "460.00", "500.00"),
            ("Checking", "-500.00", "-500.00"),
        ],
    );
    // In euros alone: converted at the rate on its date, 1.08.
    post(
        &mut app,
        "2025-07-01",
        "Hotel",
        "EUR",
        &[
            ("Travel", "100.00", "100.00"),
            ("Euro account", "-100.00", "-100.00"),
        ],
    );
    // In euros, with dinner kept in dollars: the transaction's own rate, 1.10.
    post(
        &mut app,
        "2025-08-01",
        "Dinner",
        "EUR",
        &[
            ("Dining out", "55.00", "50.00"),
            ("Euro account", "-50.00", "-50.00"),
        ],
    );
    app
}

fn query(report: &str, to: &str) -> ReportQuery {
    ReportQuery {
        report: report.into(),
        from: Some("2025-01-01".into()),
        to: Some(to.into()),
        today: Some("2026-11-21".into()),
        ..Default::default()
    }
}

fn report(app: &App, query: &ReportQuery) -> ReportView {
    app.statement_view(query)
        .unwrap_or_else(|error| panic!("{}: {error}", query.report))
}

/// The row for an account, by the end of its path, or for a total, line or check.
fn row<'a>(view: &'a ReportView, name: &str) -> &'a ReportRow {
    view.rows
        .iter()
        .find(|row| match &row.account {
            Some(account) => account.path.ends_with(name),
            None => {
                row.key == name
                    && matches!(
                        row.kind,
                        ReportRowKind::Total | ReportRowKind::Line | ReportRowKind::Check
                    )
            }
        })
        .unwrap_or_else(|| panic!("no row {name}"))
}

fn figure(view: &ReportView, name: &str) -> String {
    row(view, name).figures[0].clone().unwrap_or_default()
}

#[test]
fn a_balance_sheet_converts_at_the_rate_on_its_date_and_still_balances() {
    let app = travelled();
    let view = report(&app, &query("balance-sheet", "2025-12-31"));
    assert_eq!(view.currency.code, "USD");
    // 310 euros at 1.20.
    assert_eq!(figure(&view, "Euro account"), "372.00");
    assert!(row(&view, "Euro account").converted);
    assert_eq!(figure(&view, "Checking"), "500.00");
    assert_eq!(figure(&view, "assets"), "872.00");
    // The hotel at 1.08 and dinner at its own 1.10: 163 dollars spent.
    assert_eq!(figure(&view, "earnings"), "-163.00");
    // The euros came to 500 - 108 - 55 = 337 dollars as they moved, and are worth 372.
    assert_eq!(figure(&view, "currency-gains"), "35.00");
    assert_eq!(figure(&view, "liabilities-and-equity"), "872.00");
    assert_eq!(figure(&view, "difference"), "0.00");
    assert!(view.notes.left_out.is_empty());
    assert_eq!(
        view.notes
            .converted
            .iter()
            .map(|commodity| commodity.code.as_str())
            .collect::<Vec<_>>(),
        ["EUR"]
    );
    // Nothing about investments in a book that holds none.
    assert!(view.rows.iter().all(|row| row.key != "investment-gains"));
}

#[test]
fn an_income_statement_converts_each_transaction_on_its_own_date() {
    let app = travelled();
    let view = report(&app, &query("income-statement", "2025-12-31"));
    assert_eq!(figure(&view, "Travel"), "108.00");
    assert!(row(&view, "Travel").converted);
    assert_eq!(figure(&view, "Dining out"), "55.00");
    assert_eq!(figure(&view, "expenses"), "163.00");
    assert_eq!(figure(&view, "net-income"), "-163.00");
}

#[test]
fn a_trial_balance_converts_and_its_debits_equal_its_credits() {
    let app = travelled();
    let mut asked = query("trial-balance", "2025-12-31");
    asked.from = None;
    let view = report(&app, &asked);
    let debit_credit = |name: &str| -> (Option<String>, Option<String>) {
        let found = row(&view, name);
        (found.figures[0].clone(), found.figures[1].clone())
    };
    assert_eq!(debit_credit("Euro account"), (Some("372.00".into()), None));
    assert_eq!(debit_credit("Travel"), (Some("108.00".into()), None));
    assert_eq!(debit_credit("currency-gains"), (None, Some("35.00".into())));
    let tiles: Vec<&str> = view.tiles.iter().map(|tile| tile.figure.as_str()).collect();
    assert_eq!(tiles, ["1035.00", "1035.00"]);
    assert_eq!(figure(&view, "debits-less-credits"), "0.00");
}

#[test]
fn a_cash_flow_counts_cash_in_euros_and_what_rates_did_to_it() {
    let app = travelled();
    let mut asked = query("cash-flow", "2025-12-31");
    asked.cash = vec!["Checking".into(), "Euro account".into()];
    let view = report(&app, &asked);
    assert_eq!(figure(&view, "opening-cash"), "0.00");
    assert_eq!(figure(&view, "day-to-day"), "-163.00");
    assert_eq!(figure(&view, "debts-and-equity"), "1000.00");
    assert_eq!(figure(&view, "net-change"), "837.00");
    assert_eq!(figure(&view, "exchange-effect"), "35.00");
    assert_eq!(figure(&view, "closing-cash"), "872.00");
    assert_eq!(figure(&view, "cash-difference"), "0.00");
}

#[test]
fn a_statement_can_be_in_another_currency() {
    let app = travelled();
    let mut asked = query("balance-sheet", "2025-12-31");
    asked.currency = Some("EUR".into());
    let view = report(&app, &asked);
    assert_eq!(view.currency.code, "EUR");
    // 500 dollars at 1.20 the other way round.
    assert_eq!(figure(&view, "Checking"), "416.67");
    assert!(row(&view, "Checking").converted);
    assert_eq!(figure(&view, "Euro account"), "310.00");
    assert!(!row(&view, "Euro account").converted);
    assert_eq!(figure(&view, "difference"), "0.00");
}

#[test]
fn an_account_with_no_rate_is_left_out_with_the_date_that_has_none() {
    let mut app = travelled();
    // Before the first rate, and nothing in it kept in dollars.
    post(
        &mut app,
        "2024-12-15",
        "Early hotel",
        "EUR",
        &[
            ("Travel", "10.00", "10.00"),
            ("Euro account", "-10.00", "-10.00"),
        ],
    );
    let view = report(&app, &query("balance-sheet", "2025-12-31"));
    // Shown in its own currency, and left out of the totals.
    assert_eq!(figure(&view, "Euro account"), "300.00");
    assert!(!row(&view, "Euro account").converted);
    assert_eq!(figure(&view, "assets"), "500.00");
    assert_eq!(view.notes.left_out.len(), 1);
    let left = &view.notes.left_out[0];
    assert_eq!(left.commodity.code, "EUR");
    assert_eq!(left.accounts, 2);
    assert_eq!(left.on.as_deref(), Some("2024-12-15"));
}

#[test]
fn a_converted_figure_opens_rows_that_add_up_to_it() {
    let app = travelled();
    let register = |account: &str, filter: &str| {
        app.register_view(&RegisterQuery {
            account: account.into(),
            filter: filter.into(),
            offset: 0,
            limit: 100,
            currency: Some("USD".into()),
            on: Some("2025-12-31".into()),
            ..Default::default()
        })
        .unwrap()
    };

    // The hotel, as the income statement converted it.
    let travel = register("Travel", "from:2025-01-01 to:2025-12-31");
    let converted = travel.converted.as_ref().expect("in dollars");
    assert_eq!(converted.currency.code, "USD");
    assert_eq!(travel.rows[0].converted.as_deref(), Some("108.00"));
    assert_eq!(converted.sum.as_deref(), Some("108.00"));

    // The euro account's rows, each on its own date, and its balance at the year end's rate:
    // what the balance sheet shows.
    let euros = register("Euro account", "to:2025-12-31");
    let rows: Vec<Option<&str>> = euros
        .rows
        .iter()
        .map(|row| row.converted.as_deref())
        .collect();
    assert_eq!(rows, [Some("500.00"), Some("-108.00"), Some("-55.00")]);
    let converted = euros.converted.as_ref().expect("in dollars");
    assert_eq!(converted.sum.as_deref(), Some("337.00"));
    assert_eq!(converted.balance.as_deref(), Some("372.00"));
    assert_eq!(converted.on, "2025-12-31");
    assert_eq!(converted.missing, None);

    // An account kept in dollars needs nothing converted.
    let checking = register("Checking", "");
    assert!(checking.converted.is_none());
    assert!(checking.rows.iter().all(|row| row.converted.is_none()));
}

#[test]
fn the_accounts_screen_and_the_overview_count_the_euros_at_today_s_rate() {
    let app = travelled();
    let view = app.accounts_view().unwrap();
    // 310 euros at the latest rate, 1.20, with checking's 500 dollars.
    assert_eq!(view.totals.assets, "872.00");
    assert_eq!(view.totals.net_worth, "872.00");
    assert_eq!(view.totals.accounts_left_out, 0);
    let worth = |path: &str| {
        view.accounts
            .iter()
            .find(|account| account.path == path)
            .unwrap_or_else(|| panic!("no account {path}"))
            .worth
            .clone()
    };
    assert_eq!(worth("Assets:Euro account").as_deref(), Some("372.00"));
    assert_eq!(worth("Assets").as_deref(), Some("872.00"));
    // The hotel's 100 euros at today's rate, and dinner's 55 dollars.
    assert_eq!(worth("Expenses").as_deref(), Some("175.00"));
    // Nothing to convert below it.
    assert_eq!(worth("Assets:Checking"), None);

    let overview = app
        .overview_view(&OverviewQuery {
            today: Some("2026-11-21".into()),
        })
        .unwrap();
    assert_eq!(overview.net_worth, "872.00");
    assert!(overview.left_out.is_empty());
}

#[test]
fn a_new_rate_shows_at_once_though_rates_are_kept_between_answers() {
    let mut app = travelled();
    let asked = query("balance-sheet", "2025-12-31");
    assert_eq!(figure(&report(&app, &asked), "Euro account"), "372.00");
    // A transaction changes no rate: what was read is kept.
    post(
        &mut app,
        "2025-12-30",
        "Coffee",
        "EUR",
        &[
            ("Travel", "10.00", "10.00"),
            ("Euro account", "-10.00", "-10.00"),
        ],
    );
    assert_eq!(figure(&report(&app, &asked), "Euro account"), "360.00");
    // A price does.
    rate(&mut app, "2025-12-31", "1.25");
    assert_eq!(figure(&report(&app, &asked), "Euro account"), "375.00");
    assert_eq!(figure(&report(&app, &asked), "difference"), "0.00");
}
