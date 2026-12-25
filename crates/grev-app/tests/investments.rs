//! The Investments screen, a security's page and returns, worked out from made-up trades and
//! prices.

use std::sync::atomic::{AtomicU64, Ordering};

use grev_app::api::{
    Command, CommandResult, CreateAccount, Drill, InvestmentsQuery, NewSplit, PerformanceQuery,
    PostTransaction, PriceStatus, ReportQuery, ReportRowKind, ReportView, ReturnPeriod,
    SecurityInput, SecurityPageQuery, SetPrice, TradeInput, TradeKind,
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

const SHARES: &str = "Assets:Brokerage:NWT";
const CASH: &str = "Assets:Brokerage cash";

fn account(app: &mut App, name: &str, parent: &str, commodity: Option<&str>, placeholder: bool) {
    app.dispatch(Command::CreateAccount(CreateAccount {
        name: name.into(),
        parent: Some(parent.into()),
        kind: None,
        commodity: commodity.map(Into::into),
        code: None,
        placeholder,
        ..Default::default()
    }))
    .unwrap();
}

fn security(app: &mut App, code: &str) {
    app.dispatch(Command::CreateSecurity(SecurityInput {
        code: code.into(),
        name: format!("{code} (made up)"),
        exchange: "NYSE".into(),
        places: 3,
        identifier: String::new(),
        quote_symbol: String::new(),
        quote_currency: None,
        fetch: false,
    }))
    .unwrap();
}

/// A household book with a brokerage holding a made-up company, NWT, its cash beside it.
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
    security(&mut app, "NWT");
    account(&mut app, "Brokerage", "Assets", None, true);
    account(&mut app, "NWT", "Assets:Brokerage", Some("NWT"), false);
    account(&mut app, "Brokerage cash", "Assets", None, false);
    account(&mut app, "Dividends", "Income", None, false);
    app.dispatch(Command::PostTransaction(PostTransaction {
        contact: None,
        date: "2026-01-02".into(),
        description: "Fund the brokerage".into(),
        number: None,
        currency: None,
        notes: None,
        splits: vec![
            NewSplit {
                id: None,
                account: CASH.into(),
                quantity: "10000".into(),
                value: None,
                memo: None,
                action: None,
            },
            NewSplit {
                id: None,
                account: "Assets:Checking".into(),
                quantity: "-10000".into(),
                value: None,
                memo: None,
                action: None,
            },
        ],
    }))
    .unwrap();
    app
}

fn trade(kind: TradeKind, date: &str, account: &str) -> TradeInput {
    TradeInput {
        kind,
        date: date.into(),
        account: account.into(),
        shares: None,
        price: None,
        total: None,
        fees: None,
        cash: None,
        income: None,
        withheld: None,
        withheld_account: None,
        to_account: None,
        acquired: None,
        ratio_new: None,
        ratio_old: None,
        cost_share: None,
        lots: Vec::new(),
        description: None,
        memo: None,
    }
}

fn enter(app: &mut App, input: TradeInput) {
    let outcome = app.dispatch(Command::EnterTrade(Box::new(input))).unwrap();
    assert!(matches!(outcome.result, CommandResult::TradeEntered(_)));
}

fn buy(app: &mut App, date: &str, shares: &str, price: &str) {
    enter(
        app,
        TradeInput {
            shares: Some(shares.into()),
            price: Some(price.into()),
            cash: Some(CASH.into()),
            ..trade(TradeKind::Buy, date, SHARES)
        },
    );
}

fn price(app: &mut App, code: &str, date: &str, price: &str) {
    app.dispatch(Command::SetPrice(SetPrice {
        commodity: code.into(),
        currency: None,
        date: date.into(),
        price: price.into(),
        replaces: None,
    }))
    .unwrap();
}

/// Ten shares at 100, ten more at 110 when the price is 110, and a dividend of 20 paid into
/// cash when the price is 121.
fn half_a_year() -> App {
    let mut app = book();
    price(&mut app, "NWT", "2026-01-05", "100");
    buy(&mut app, "2026-01-05", "10", "100");
    price(&mut app, "NWT", "2026-03-31", "110");
    buy(&mut app, "2026-03-31", "10", "110");
    price(&mut app, "NWT", "2026-06-30", "121");
    enter(
        &mut app,
        TradeInput {
            total: Some("20".into()),
            cash: Some(CASH.into()),
            income: Some("Income:Dividends".into()),
            ..trade(TradeKind::Dividend, "2026-06-30", SHARES)
        },
    );
    app
}

fn on(day: &str) -> InvestmentsQuery {
    InvestmentsQuery {
        as_of: Some(day.into()),
        show_sold: false,
    }
}

#[test]
fn the_investments_screen_adds_up_what_is_held_and_what_the_year_made() {
    let app = half_a_year();
    let view = app.investments_view(&on("2026-06-30")).unwrap();

    assert_eq!(view.year_began, "2026-01-01");
    let tiles = &view.tiles;
    assert_eq!(
        (
            tiles.value.as_str(),
            tiles.value_before.as_str(),
            tiles.cost.as_str(),
            tiles.unrealized.as_str(),
            tiles.realized.as_str(),
            tiles.income.as_str(),
        ),
        ("2420.00", "0.00", "2100.00", "320.00", "0.00", "20.00")
    );
    // The time-weighted return links 1.1 from January to March with 2,440 over 2,200 to June:
    // 22% whatever money came when. The money-weighted one counts the second purchase's
    // shorter time.
    assert_eq!(tiles.time_weighted.as_deref(), Some("22.0"));
    assert_eq!(tiles.money_weighted.as_deref(), Some("22.1"));

    let [group] = view.groups.as_slice() else {
        panic!("one group: {:?}", view.groups);
    };
    assert_eq!(
        group.account.as_ref().map(|account| account.path.as_str()),
        Some("Assets:Brokerage")
    );
    assert_eq!(
        group.cash, None,
        "a group's own account here is a placeholder"
    );
    let [row] = group.rows.as_slice() else {
        panic!("one row");
    };
    assert_eq!(
        (
            row.shares.as_str(),
            row.value.as_deref(),
            row.cost.as_deref(),
            row.gain.as_deref(),
            row.gain_percent.as_deref(),
            row.share.as_deref(),
        ),
        (
            "20.000",
            Some("2420.00"),
            Some("2100.00"),
            Some("320.00"),
            Some("15.2"),
            Some("100.0")
        )
    );
    assert_eq!(row.price_status, None);
    assert!(view.attention.is_empty(), "{:?}", view.attention);
    assert_eq!(view.total.gain_percent.as_deref(), Some("15.2"));
}

#[test]
fn an_old_or_missing_price_is_said_and_needs_attention() {
    let mut app = half_a_year();
    security(&mut app, "LALA");
    account(&mut app, "LALA", "Assets:Brokerage", Some("LALA"), false);
    app.dispatch(Command::PostTransaction(PostTransaction {
        contact: None,
        date: "2026-07-01".into(),
        description: "Shares given".into(),
        number: None,
        currency: None,
        notes: None,
        splits: vec![
            NewSplit {
                id: None,
                account: "Assets:Brokerage:LALA".into(),
                quantity: "5".into(),
                value: Some("0".into()),
                memo: None,
                action: None,
            },
            NewSplit {
                id: None,
                account: "Income:Dividends".into(),
                quantity: "0".into(),
                value: None,
                memo: None,
                action: None,
            },
        ],
    }))
    .unwrap();
    // Two weeks on, the last price of NWT is ten working days old, and LALA has none.
    let view = app.investments_view(&on("2026-07-14")).unwrap();
    let statuses: Vec<(&str, Option<PriceStatus>)> = view.groups[0]
        .rows
        .iter()
        .map(|row| (row.security.code.as_str(), row.price_status))
        .collect();
    assert_eq!(
        statuses,
        [
            ("NWT", Some(PriceStatus::Old)),
            ("LALA", Some(PriceStatus::Missing))
        ]
    );
    let codes: Vec<&str> = view
        .attention
        .iter()
        .map(|item| item.code.as_str())
        .collect();
    assert_eq!(codes, ["price.old", "price.missing"]);
    assert_eq!(view.attention[0].date.as_deref(), Some("2026-06-30"));
}

#[test]
fn a_holding_sold_in_full_shows_only_when_asked_and_its_gain_counts() {
    let mut app = half_a_year();
    price(&mut app, "NWT", "2026-09-01", "130");
    enter(
        &mut app,
        TradeInput {
            shares: Some("20".into()),
            price: Some("130".into()),
            cash: Some(CASH.into()),
            ..trade(TradeKind::Sell, "2026-09-01", SHARES)
        },
    );
    let view = app.investments_view(&on("2026-09-30")).unwrap();
    assert!(view.groups.is_empty());
    // 2,600 for what cost 2,100.
    assert_eq!(view.tiles.realized, "500.00");
    assert_eq!(view.tiles.value, "0.00");
    let sold = app
        .investments_view(&InvestmentsQuery {
            as_of: Some("2026-09-30".into()),
            show_sold: true,
        })
        .unwrap();
    assert_eq!(sold.groups[0].rows[0].shares, "0.000");
}

#[test]
fn a_security_s_page_has_its_lots_trades_prices_and_returns() {
    let app = half_a_year();
    let page = app
        .security_page_view(&SecurityPageQuery {
            security: "NWT".into(),
            as_of: Some("2026-06-30".into()),
        })
        .unwrap();
    assert_eq!(
        (
            page.shares.as_str(),
            page.value.as_deref(),
            page.cost.as_deref(),
            page.unrealized.as_deref(),
            page.income.as_str(),
        ),
        (
            "20.000",
            Some("2420.00"),
            Some("2100.00"),
            Some("320.00"),
            "20.00"
        )
    );
    let prices: Vec<(&str, &str)> = page
        .prices
        .iter()
        .map(|point| (point.date.as_str(), point.price.as_str()))
        .collect();
    assert_eq!(
        prices,
        [
            ("2026-01-05", "100"),
            ("2026-03-31", "110"),
            ("2026-06-30", "121")
        ]
    );
    let lots: Vec<(&str, &str, Option<&str>)> = page
        .lots
        .iter()
        .map(|lot| {
            (
                lot.acquired.as_str(),
                lot.cost.as_str(),
                lot.gain.as_deref(),
            )
        })
        .collect();
    assert_eq!(
        lots,
        [
            ("2026-01-05", "1000.00", Some("210.00")),
            ("2026-03-31", "1100.00", Some("110.00"))
        ]
    );
    // Newest first: the dividend, then the purchases.
    let trades: Vec<(Option<TradeKind>, &str, Option<&str>)> = page
        .trades
        .iter()
        .map(|trade| (trade.kind, trade.shares.as_str(), trade.income.as_deref()))
        .collect();
    assert_eq!(
        trades,
        [
            (Some(TradeKind::Dividend), "0.000", Some("20.00")),
            (Some(TradeKind::Buy), "10.000", None),
            (Some(TradeKind::Buy), "10.000", None)
        ]
    );
    let returns: Vec<(ReturnPeriod, Option<&str>)> = page
        .returns
        .iter()
        .map(|period| (period.period, period.time_weighted.as_deref()))
        .collect();
    assert_eq!(
        returns,
        [
            (ReturnPeriod::Year, Some("22.0")),
            (ReturnPeriod::All, Some("22.0"))
        ]
    );
}

#[test]
fn a_merger_s_premium_is_the_old_company_s_return_not_the_new_one_s() {
    let mut app = book();
    security(&mut app, "NEWCO");
    account(&mut app, "NEWCO", "Assets:Brokerage", Some("NEWCO"), false);
    price(&mut app, "NWT", "2026-01-05", "100");
    buy(&mut app, "2026-01-05", "10", "100");
    // Ten old shares, worth 1,000, for 18 new ones worth 900 and 200 in cash: 10% more.
    price(&mut app, "NWT", "2026-04-01", "100");
    price(&mut app, "NEWCO", "2026-04-01", "50");
    enter(
        &mut app,
        TradeInput {
            to_account: Some("Assets:Brokerage:NEWCO".into()),
            shares: Some("18".into()),
            price: Some("50".into()),
            total: Some("200".into()),
            cash: Some(CASH.into()),
            ..trade(TradeKind::Merger, "2026-04-01", SHARES)
        },
    );
    price(&mut app, "NEWCO", "2026-06-30", "55");
    let returns = |security: &str| {
        app.performance_view(&PerformanceQuery {
            account: None,
            security: Some(security.into()),
            as_of: Some("2026-06-30".into()),
        })
        .unwrap()
        .periods
        .into_iter()
        .find(|period| period.period == ReturnPeriod::Year)
        .and_then(|period| period.time_weighted)
    };
    assert_eq!(returns("NWT").as_deref(), Some("10.0"));
    assert_eq!(returns("NEWCO").as_deref(), Some("10.0"));
    // Together, the premium and the new shares' rise: 1.1 x 1.1.
    let all = app
        .performance_view(&PerformanceQuery {
            as_of: Some("2026-06-30".into()),
            ..PerformanceQuery::default()
        })
        .unwrap();
    let year = all
        .periods
        .iter()
        .find(|period| period.period == ReturnPeriod::Year)
        .unwrap();
    assert_eq!(year.time_weighted.as_deref(), Some("21.0"));
}

#[test]
fn the_overview_shows_what_the_holdings_are_worth() {
    let app = half_a_year();
    let overview = app
        .overview_view(&grev_app::api::OverviewQuery {
            today: Some("2026-06-30".into()),
        })
        .unwrap();
    let investments = overview.investments.expect("the book holds securities");
    assert_eq!(investments.value, "2420.00");
    assert_eq!(overview.attention.investments, 0);
}

#[test]
fn lots_kept_up_after_changes_are_the_lots_worked_out_afresh() {
    use grev_app::api::{HoldingsView, LotsQuery};

    let dir = tempfile::tempdir().unwrap();
    let identity = || Identity {
        device_id: "device-a".into(),
        actor: "tester".into(),
    };
    let mut app = App::create_spread_sample_with(
        &dir.path().join("book"),
        &grev_app::SpreadSpec {
            transactions: 1_200,
            years: 2,
            seed: 5,
            until: grev_domain::Date::constant(2026, 11, 20),
            securities: 6,
        },
        identity(),
        Box::<TestEnvironment>::default(),
    )
    .unwrap();
    let everything = LotsQuery { account: None };
    app.lots_view(&everything).unwrap();
    let holdings: HoldingsView = app.holdings_view().unwrap();
    let held = holdings.holdings[0].account.path.clone();
    let cash = "Assets:Investments:Brokerage cash";

    // A purchase, a household payment, an undo, a redo and a price, each followed by a look.
    enter(
        &mut app,
        TradeInput {
            shares: Some("2".into()),
            price: Some("10".into()),
            cash: Some(cash.into()),
            ..trade(TradeKind::Buy, "2026-02-03", &held)
        },
    );
    app.lots_view(&everything).unwrap();
    app.dispatch(Command::PostTransaction(PostTransaction {
        contact: None,
        date: "2026-03-04".into(),
        description: "Groceries".into(),
        number: None,
        currency: None,
        notes: None,
        splits: vec![
            NewSplit {
                id: None,
                account: "Assets:Current:Checking".into(),
                quantity: "-12.34".into(),
                value: None,
                memo: None,
                action: None,
            },
            NewSplit {
                id: None,
                account: "Expenses:Food:Groceries".into(),
                quantity: "12.34".into(),
                value: None,
                memo: None,
                action: None,
            },
        ],
    }))
    .unwrap();
    app.lots_view(&everything).unwrap();
    app.dispatch(Command::Undo).unwrap();
    app.dispatch(Command::Undo).unwrap();
    app.lots_view(&everything).unwrap();
    app.dispatch(Command::Redo).unwrap();
    app.lots_view(&everything).unwrap();
    price(&mut app, "AMIN", "2026-11-19", "12.5");
    let kept = serde_json::to_string(&app.lots_view(&everything).unwrap()).unwrap();
    let kept_holdings = serde_json::to_string(&app.holdings_view().unwrap()).unwrap();
    drop(app);

    let afresh = App::open_with(
        &dir.path().join("book"),
        identity(),
        Box::<TestEnvironment>::default(),
    )
    .unwrap();
    assert_eq!(
        kept,
        serde_json::to_string(&afresh.lots_view(&everything).unwrap()).unwrap()
    );
    assert_eq!(
        kept_holdings,
        serde_json::to_string(&afresh.holdings_view().unwrap()).unwrap()
    );
}

/// A statement's figure for an account, by the end of its path, or for a total or line.
fn figure(view: &ReportView, name: &str) -> String {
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
        .and_then(|row| row.figures[0].clone())
        .unwrap_or_else(|| panic!("no figure {name}"))
}

#[test]
fn statements_count_investments_at_their_worth_with_the_gains_they_made() {
    let mut app = half_a_year();
    // Five of the shares bought at 100 sold at 130: a gain of 150 no account is posted with.
    price(&mut app, "NWT", "2026-07-15", "130");
    enter(
        &mut app,
        TradeInput {
            shares: Some("5".into()),
            price: Some("130".into()),
            cash: Some(CASH.into()),
            ..trade(TradeKind::Sell, "2026-07-15", SHARES)
        },
    );
    let statement = |report: &str| {
        app.statement_view(&ReportQuery {
            report: report.into(),
            from: Some("2026-01-01".into()),
            to: Some("2026-07-31".into()),
            today: Some("2026-11-21".into()),
            ..Default::default()
        })
        .unwrap()
    };

    let sheet = statement("balance-sheet");
    // Fifteen shares at 130.
    assert_eq!(figure(&sheet, "NWT"), "1950.00");
    assert_eq!(figure(&sheet, "earnings"), "20.00");
    assert_eq!(figure(&sheet, "investment-gains"), "150.00");
    // Worth 1,950, and what is left cost 500 + 1,100.
    assert_eq!(figure(&sheet, "unrealized-investments"), "350.00");
    assert_eq!(figure(&sheet, "difference"), "0.00");
    let line = sheet
        .rows
        .iter()
        .find(|row| row.key == "investment-gains")
        .unwrap();
    assert_eq!(line.drill, Some(Drill::Investments));

    // The year's income: the dividend, and the gain on what was sold.
    let income = statement("income-statement");
    assert_eq!(figure(&income, "investment-gains"), "150.00");
    assert_eq!(figure(&income, "income"), "170.00");

    let trial = app
        .statement_view(&ReportQuery {
            report: "trial-balance".into(),
            to: Some("2026-07-31".into()),
            today: Some("2026-11-21".into()),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(figure(&trial, "debits-less-credits"), "0.00");
}

#[test]
fn a_share_priced_in_euros_counts_in_the_totals_at_the_day_s_rate() {
    let mut app = half_a_year();
    account(&mut app, "Euro cash", "Assets", Some("EUR"), false);
    security(&mut app, "KTOP");
    account(&mut app, "KTOP", "Assets:Brokerage", Some("KTOP"), false);
    let rate = |app: &mut App, date: &str, figure: &str| {
        app.dispatch(Command::SetPrice(SetPrice {
            commodity: "EUR".into(),
            currency: Some("USD".into()),
            date: date.into(),
            price: figure.into(),
            replaces: None,
        }))
        .unwrap();
    };
    let euro_price = |app: &mut App, date: &str, figure: &str| {
        app.dispatch(Command::SetPrice(SetPrice {
            commodity: "KTOP".into(),
            currency: Some("EUR".into()),
            date: date.into(),
            price: figure.into(),
            replaces: None,
        }))
        .unwrap();
    };
    rate(&mut app, "2026-01-02", "1.10");
    rate(&mut app, "2026-06-30", "1.20");
    app.dispatch(Command::PostTransaction(PostTransaction {
        contact: None,
        date: "2026-01-02".into(),
        description: "Euros".into(),
        number: None,
        currency: None,
        notes: None,
        splits: vec![
            NewSplit {
                id: None,
                account: "Assets:Euro cash".into(),
                quantity: "1000".into(),
                value: Some("1100".into()),
                memo: None,
                action: None,
            },
            NewSplit {
                id: None,
                account: "Assets:Checking".into(),
                quantity: "-1100".into(),
                value: None,
                memo: None,
                action: None,
            },
        ],
    }))
    .unwrap();
    euro_price(&mut app, "2026-01-05", "50");
    enter(
        &mut app,
        TradeInput {
            shares: Some("10".into()),
            price: Some("50".into()),
            cash: Some("Assets:Euro cash".into()),
            ..trade(TradeKind::Buy, "2026-01-05", "Assets:Brokerage:KTOP")
        },
    );
    euro_price(&mut app, "2026-06-30", "60");

    let view = app.investments_view(&on("2026-06-30")).unwrap();
    assert!(view.left_out.is_empty(), "{:?}", view.left_out);
    let row = view.groups[0]
        .rows
        .iter()
        .find(|row| row.security.code == "KTOP")
        .expect("the euro share");
    // Ten shares at 60 euros, at 1.20; they cost 500 euros when the euro was 1.10.
    assert_eq!(row.currency.as_ref().map(|c| c.code.as_str()), Some("USD"));
    assert_eq!(
        (
            row.value.as_deref(),
            row.cost.as_deref(),
            row.gain.as_deref()
        ),
        (Some("720.00"), Some("550.00"), Some("170.00"))
    );
    // Its price stays in euros.
    assert_eq!(
        row.price.as_ref().map(|price| price.currency.code.as_str()),
        Some("EUR")
    );
    // NWT's 2,420 and 2,100 with it.
    assert_eq!(view.tiles.value, "3140.00");
    assert_eq!(view.tiles.cost, "2650.00");
    assert_eq!(view.tiles.unrealized, "490.00");
}
