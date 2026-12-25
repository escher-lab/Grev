//! The investment reports, worked out from made-up trades whose figures can be checked by hand:
//! ten shares bought at 100 and ten at 110, a dividend of 20, fifteen sold at 105 less fees of 5,
//! which loses on the shares that cost 110, and three bought back at 105 three weeks later.

use std::sync::atomic::{AtomicU64, Ordering};

use grev_app::api::{
    AccountInvestingInput, AccountRole, AccountTax, Command, CostBasis, CreateAccount,
    InvestmentReportBody, InvestmentReportKind, InvestmentReportQuery, InvestmentReportView,
    InvestmentSettingsInput, NewSplit, PostTransaction, ReturnPeriod, SaveReport, SavedDefinition,
    SavedKind, SavedReportRef, SecurityInput, SetPrice, TaxRules, Term, TradeInput, TradeKind,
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
const OLD: &str = "Assets:Brokerage:OLDC";
const CASH: &str = "Assets:Brokerage cash";
const TODAY: &str = "2026-09-30";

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

fn trade(kind: TradeKind, date: &str, account: &str) -> TradeInput {
    TradeInput {
        kind,
        date: date.into(),
        account: account.into(),
        shares: None,
        price: None,
        total: None,
        fees: None,
        cash: Some(CASH.into()),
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
    app.dispatch(Command::EnterTrade(Box::new(input))).unwrap();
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

fn buy(app: &mut App, date: &str, shares: &str, at: &str) {
    price(app, "NWT", date, at);
    enter(
        app,
        TradeInput {
            shares: Some(shares.into()),
            price: Some(at.into()),
            ..trade(TradeKind::Buy, date, SHARES)
        },
    );
}

/// The story, under the United States' rules.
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
    app.dispatch(Command::SetInvestmentSettings(InvestmentSettingsInput {
        cost_basis: CostBasis::Fifo,
        tax_rules: TaxRules::Us,
        accounts: Vec::new(),
    }))
    .unwrap();
    let split = |account: &str, quantity: &str| NewSplit {
        id: None,
        account: account.into(),
        quantity: quantity.into(),
        value: None,
        memo: None,
        action: None,
    };
    app.dispatch(Command::PostTransaction(PostTransaction {
        contact: None,
        date: "2026-01-02".into(),
        description: "Fund the brokerage".into(),
        number: None,
        currency: None,
        notes: None,
        splits: vec![split(CASH, "10000"), split("Assets:Checking", "-10000")],
    }))
    .unwrap();
    buy(&mut app, "2026-01-05", "10", "100");
    buy(&mut app, "2026-03-31", "10", "110");
    price(&mut app, "NWT", "2026-06-30", "121");
    enter(
        &mut app,
        TradeInput {
            total: Some("20".into()),
            income: Some("Income:Dividends".into()),
            ..trade(TradeKind::Dividend, "2026-06-30", SHARES)
        },
    );
    price(&mut app, "NWT", "2026-09-01", "105");
    enter(
        &mut app,
        TradeInput {
            shares: Some("15".into()),
            price: Some("105".into()),
            fees: Some("5".into()),
            ..trade(TradeKind::Sell, "2026-09-01", SHARES)
        },
    );
    buy(&mut app, "2026-09-20", "3", "105");
    app
}

fn query(report: InvestmentReportKind) -> InvestmentReportQuery {
    InvestmentReportQuery {
        report,
        to: Some(TODAY.into()),
        today: Some(TODAY.into()),
        ..InvestmentReportQuery::default()
    }
}

fn report(app: &App, query: &InvestmentReportQuery) -> InvestmentReportView {
    app.investment_report_view(query).unwrap()
}

#[test]
fn the_portfolio_says_what_is_held_and_what_it_made_over_the_dates() {
    let app = book();
    let view = report(&app, &query(InvestmentReportKind::Portfolio));
    assert_eq!(
        (view.from.as_deref(), view.to.as_str()),
        (Some("2026-01-01"), TODAY)
    );
    let InvestmentReportBody::Portfolio(portfolio) = &view.body else {
        panic!("a portfolio: {:?}", view.body);
    };
    let [group] = portfolio.groups.as_slice() else {
        panic!("one group");
    };
    assert_eq!(
        group.account.as_ref().map(|account| account.path.as_str()),
        Some("Assets:Brokerage")
    );
    let [row] = group.rows.as_slice() else {
        panic!("one row");
    };
    assert_eq!(
        (row.shares.as_str(), row.exchange.as_str()),
        ("8.000", "NYSE")
    );
    let figures = &row.figures;
    // Eight shares at 105 that cost 550 and 315; 20 gained on the sale, 20 of dividends, 5 of
    // fees; 2,415 put in and 1,590 taken out, so 15 made in all.
    assert_eq!(
        (
            figures.value.as_deref(),
            figures.cost.as_deref(),
            figures.unrealized.as_deref(),
            figures.realized.as_deref(),
            figures.income.as_deref(),
            figures.fees.as_deref(),
            figures.money_in.as_deref(),
            figures.money_out.as_deref(),
            figures.total_return.as_deref(),
        ),
        (
            Some("840.00"),
            Some("865.00"),
            Some("-25.00"),
            Some("20.00"),
            Some("20.00"),
            Some("5.00"),
            Some("2415.00"),
            Some("1590.00"),
            Some("15.00"),
        )
    );
    assert!(figures.time_weighted.is_some() && figures.money_weighted.is_some());
    assert_eq!(
        group.total, portfolio.total,
        "one holding: the group is the whole"
    );
    assert_eq!(portfolio.total.total_return.as_deref(), Some("15.00"));
}

#[test]
fn the_lots_set_each_sale_under_its_lot_with_a_possible_wash_sale_beside_it() {
    let app = book();
    let view = report(
        &app,
        &InvestmentReportQuery {
            sold: true,
            ..query(InvestmentReportKind::Lots)
        },
    );
    let InvestmentReportBody::Lots(lots) = &view.body else {
        panic!("lots: {:?}", view.body);
    };
    let [holding] = lots.holdings.as_slice() else {
        panic!("one holding");
    };
    assert_eq!(holding.method, CostBasis::Fifo);
    let shown: Vec<_> = holding
        .lots
        .iter()
        .map(|lot| {
            (
                lot.acquired.as_str(),
                lot.shares.as_str(),
                lot.sold.as_str(),
                lot.left.as_str(),
                lot.gain.as_deref(),
                lot.left_cost.as_str(),
            )
        })
        .collect();
    assert_eq!(
        shown,
        [
            (
                "2026-01-05",
                "10.000",
                "10.000",
                "0.000",
                Some("46.67"),
                "0.00"
            ),
            (
                "2026-03-31",
                "10.000",
                "5.000",
                "5.000",
                Some("-26.67"),
                "550.00"
            ),
            // Nothing sold of it: no gain to show.
            ("2026-09-20", "3.000", "0.000", "3.000", None, "315.00"),
        ]
    );
    let second = &holding.lots[1];
    assert_eq!(second.cost_per_share.as_deref(), Some("110.00"));
    assert_eq!(
        (second.value.as_deref(), second.unrealized.as_deref()),
        (Some("525.00"), Some("-25.00"))
    );
    assert_eq!(second.term, Some(Term::Short));
    let wash = second.sales[0].wash.as_ref().expect("a possible wash sale");
    assert_eq!(
        (wash.replaced.as_str(), wash.disallowed.as_str()),
        ("3.000", "16.00")
    );
    assert_eq!(holding.lots[0].closed.as_deref(), Some("2026-09-01"));
    // Without lots used up, only those still held.
    let held = report(&app, &query(InvestmentReportKind::Lots));
    let InvestmentReportBody::Lots(held) = &held.body else {
        panic!("lots");
    };
    assert_eq!(held.holdings[0].lots.len(), 2);
}

#[test]
fn the_gains_of_a_tax_year_are_set_out_as_form_8949_sets_them() {
    let mut app = book();
    // Shares held from before the book began, bought more than a year before they are sold.
    security(&mut app, "OLDC");
    account(&mut app, "OLDC", "Assets:Brokerage", Some("OLDC"), false);
    enter(
        &mut app,
        TradeInput {
            shares: Some("10".into()),
            total: Some("500".into()),
            cash: Some("Equity:Opening balances".into()),
            acquired: Some("2024-02-01".into()),
            ..trade(TradeKind::Opening, "2026-01-02", OLD)
        },
    );
    price(&mut app, "OLDC", "2026-05-01", "70");
    enter(
        &mut app,
        TradeInput {
            shares: Some("10".into()),
            price: Some("70".into()),
            ..trade(TradeKind::Sell, "2026-05-01", OLD)
        },
    );
    let year = InvestmentReportQuery {
        year: Some(2026),
        ..query(InvestmentReportKind::RealizedGains)
    };
    let view = report(&app, &year);
    assert_eq!(
        (view.from.as_deref(), view.to.as_str(), view.year),
        (Some("2026-01-01"), "2026-12-31", Some(2026))
    );
    let InvestmentReportBody::RealizedGains(gains) = &view.body else {
        panic!("gains: {:?}", view.body);
    };
    let short: Vec<_> = gains
        .short
        .rows
        .iter()
        .map(|row| {
            (
                row.acquired.as_str(),
                row.proceeds.as_str(),
                row.cost.as_str(),
                row.gain.as_str(),
                row.code.as_deref(),
                row.security.code.as_str(),
            )
        })
        .collect();
    assert_eq!(
        short,
        [
            ("2026-01-05", "1046.67", "1000.00", "46.67", None, "NWT"),
            ("2026-03-31", "523.33", "550.00", "-26.67", Some("W"), "NWT"),
        ]
    );
    assert_eq!(gains.short.rows[1].disallowed.as_deref(), Some("16.00"));
    assert_eq!(
        (
            gains.short.proceeds.as_str(),
            gains.short.cost.as_str(),
            gains.short.gain.as_str(),
            gains.short.disallowed.as_str(),
        ),
        ("1570.00", "1550.00", "20.00", "16.00")
    );
    // Held since 2024: long term, in Part II.
    let [long] = gains.long.rows.as_slice() else {
        panic!("one long-term sale: {:?}", gains.long.rows);
    };
    assert_eq!(
        (
            long.acquired.as_str(),
            long.sold.as_str(),
            long.gain.as_str()
        ),
        ("2024-02-01", "2026-05-01", "200.00")
    );

    // An account outside tax is left out unless asked for, and said to be.
    app.dispatch(Command::SetInvestmentSettings(InvestmentSettingsInput {
        cost_basis: CostBasis::Fifo,
        tax_rules: TaxRules::Us,
        accounts: vec![AccountInvestingInput {
            account: OLD.into(),
            cost_basis: None,
            tax: AccountTax::Deferred,
            role: AccountRole::None,
        }],
    }))
    .unwrap();
    let view = report(&app, &year);
    let InvestmentReportBody::RealizedGains(gains) = &view.body else {
        panic!("gains");
    };
    assert!(gains.long.rows.is_empty());
    assert_eq!(gains.untaxed_accounts[0].path, OLD);
    let counted = report(
        &app,
        &InvestmentReportQuery {
            untaxed: true,
            ..year.clone()
        },
    );
    let InvestmentReportBody::RealizedGains(gains) = &counted.body else {
        panic!("gains");
    };
    assert_eq!(gains.long.rows.len(), 1);
    // Another year has nothing.
    let earlier = report(
        &app,
        &InvestmentReportQuery {
            year: Some(2025),
            ..year
        },
    );
    let InvestmentReportBody::RealizedGains(gains) = &earlier.body else {
        panic!("gains");
    };
    assert!(gains.short.rows.is_empty() && gains.long.rows.is_empty());
}

#[test]
fn a_price_history_has_one_price_a_day_and_the_trades_made_at_them() {
    let mut app = book();
    let view = report(
        &app,
        &InvestmentReportQuery {
            security: Some("NWT".into()),
            preset: Some(grev_app::api::DatePreset::ThisYear),
            to: None,
            ..query(InvestmentReportKind::PriceHistory)
        },
    );
    let InvestmentReportBody::PriceHistory(history) = &view.body else {
        panic!("a price history: {:?}", view.body);
    };
    let days: Vec<(&str, &str)> = history
        .prices
        .iter()
        .map(|day| (day.date.as_str(), day.price.as_str()))
        .collect();
    assert_eq!(
        days,
        [
            ("2026-01-05", "100"),
            ("2026-03-31", "110"),
            ("2026-06-30", "121"),
            ("2026-09-01", "105"),
            ("2026-09-20", "105"),
        ]
    );
    assert_eq!(
        history.high.as_ref().map(|day| day.price.as_str()),
        Some("121")
    );
    assert_eq!(
        history.low.as_ref().map(|day| day.date.as_str()),
        Some("2026-01-05")
    );
    assert_eq!(history.change.as_deref(), Some("5.0"));
    let paid: Vec<(&str, Option<&str>)> = history
        .trades
        .iter()
        .map(|trade| (trade.shares.as_str(), trade.price.as_deref()))
        .collect();
    assert_eq!(
        paid,
        [
            ("10.000", Some("100")),
            ("10.000", Some("110")),
            ("-15.000", Some("104.666666666667")),
            ("3.000", Some("105")),
        ]
    );
    // A currency's rates have no trades.
    account(&mut app, "Euro account", "Assets", Some("EUR"), false);
    app.dispatch(Command::SetPrice(SetPrice {
        commodity: "EUR".into(),
        currency: Some("USD".into()),
        date: "2026-06-01".into(),
        price: "1.08".into(),
        replaces: None,
    }))
    .unwrap();
    let euro = report(
        &app,
        &InvestmentReportQuery {
            security: Some("EUR".into()),
            ..query(InvestmentReportKind::PriceHistory)
        },
    );
    let InvestmentReportBody::PriceHistory(euro) = &euro.body else {
        panic!("a price history");
    };
    assert_eq!(euro.prices.len(), 1);
    assert!(euro.trades.is_empty());
}

#[test]
fn a_cost_basis_history_follows_the_cost_trade_by_trade() {
    let app = book();
    let view = report(
        &app,
        &InvestmentReportQuery {
            account: Some(SHARES.into()),
            to: None,
            ..query(InvestmentReportKind::CostBasis)
        },
    );
    let InvestmentReportBody::CostBasis(history) = &view.body else {
        panic!("a cost basis history: {:?}", view.body);
    };
    let steps: Vec<_> = history
        .steps
        .iter()
        .map(|step| {
            (
                step.date.as_str(),
                step.shares_in.as_deref(),
                step.shares_out.as_deref(),
                step.held.as_str(),
                step.cost.as_str(),
                step.cost_per_share.as_deref(),
                step.gain.as_deref(),
            )
        })
        .collect();
    // The dividend changed nothing, and is not a step.
    assert_eq!(
        steps,
        [
            (
                "2026-01-05",
                Some("10.000"),
                None,
                "10.000",
                "1000.00",
                Some("100.00"),
                None
            ),
            (
                "2026-03-31",
                Some("10.000"),
                None,
                "20.000",
                "2100.00",
                Some("105.00"),
                None
            ),
            (
                "2026-09-01",
                None,
                Some("15.000"),
                "5.000",
                "550.00",
                Some("110.00"),
                Some("20.00")
            ),
            (
                "2026-09-20",
                Some("3.000"),
                None,
                "8.000",
                "865.00",
                Some("108.125"),
                None
            ),
        ]
    );
    assert_eq!(history.steps[2].cost_removed.as_deref(), Some("1550.00"));
    assert_eq!(history.steps[2].proceeds.as_deref(), Some("1570.00"));
    assert_eq!(
        (
            history.shares_in.as_str(),
            history.shares_out.as_str(),
            history.cost_added.as_str(),
            history.cost_removed.as_str(),
        ),
        ("23.000", "15.000", "2415.00", "1550.00")
    );
    assert!(history.opening.is_none());
    // From April, it opens on what was held at the end of March.
    let later = report(
        &app,
        &InvestmentReportQuery {
            account: Some(SHARES.into()),
            from: Some("2026-04-01".into()),
            ..query(InvestmentReportKind::CostBasis)
        },
    );
    let InvestmentReportBody::CostBasis(later) = &later.body else {
        panic!("a cost basis history");
    };
    let opening = later.opening.as_ref().expect("an opening line");
    assert_eq!(
        (
            opening.date.as_str(),
            opening.held.as_str(),
            opening.cost.as_str()
        ),
        ("2026-03-31", "20.000", "2100.00")
    );
    assert_eq!(later.steps.len(), 2);
}

#[test]
fn performance_gives_every_period_and_every_year() {
    let app = book();
    let view = report(&app, &query(InvestmentReportKind::Performance));
    let InvestmentReportBody::Performance(performance) = &view.body else {
        panic!("performance: {:?}", view.body);
    };
    let periods: Vec<Option<ReturnPeriod>> =
        performance.periods.iter().map(|line| line.period).collect();
    assert_eq!(periods, [Some(ReturnPeriod::Year), Some(ReturnPeriod::All)]);
    let [year] = performance.years.as_slice() else {
        panic!("one year: {:?}", performance.years);
    };
    assert_eq!(
        (year.from.as_str(), year.to.as_str()),
        ("2026-01-05", TODAY)
    );
    assert_eq!(
        (
            year.start_value.as_str(),
            year.end_value.as_str(),
            year.money_in.as_str(),
            year.money_out.as_str(),
            year.income.as_str(),
            year.realized.as_str(),
            year.total_return.as_str(),
        ),
        (
            "0.00", "840.00", "2415.00", "1590.00", "20.00", "20.00", "15.00"
        )
    );
    assert_eq!(year.time_weighted, performance.periods[0].time_weighted);
}

#[test]
fn an_investment_report_is_saved_by_name_with_its_choices() {
    let mut app = book();
    let definition = SavedDefinition::Investment(InvestmentReportQuery {
        report: InvestmentReportKind::RealizedGains,
        year: Some(2026),
        untaxed: true,
        today: Some(TODAY.into()),
        ..InvestmentReportQuery::default()
    });
    let outcome = app
        .dispatch(Command::SaveReport(SaveReport {
            name: "Gains for taxes".into(),
            notes: String::new(),
            definition,
        }))
        .unwrap();
    let grev_app::api::CommandResult::ReportSaved(created) = outcome.result else {
        panic!("saved");
    };
    let saved = app
        .saved_report_view(&SavedReportRef {
            id: created.id.clone(),
        })
        .unwrap();
    let SavedDefinition::Investment(kept) = &saved.definition else {
        panic!("an investment report");
    };
    assert_eq!(kept.report, InvestmentReportKind::RealizedGains);
    assert_eq!(
        (kept.year, kept.untaxed, kept.today.as_deref()),
        (Some(2026), true, None)
    );
    let listed = app.reports_view().unwrap().saved;
    assert_eq!(listed[0].kind, SavedKind::Investment);
    assert_eq!(listed[0].report.as_deref(), Some("realized-gains"));
    app.dispatch(Command::Undo).unwrap();
    assert!(app.reports_view().unwrap().saved.is_empty());
}

#[test]
fn a_book_with_no_securities_has_nothing_to_report() {
    let new = NewBook {
        name: "Household".into(),
        currency: "USD".into(),
        chart: Some("household".to_owned()),
    };
    let identity = Identity {
        device_id: "device-a".into(),
        actor: "tester".into(),
    };
    let app = App::in_memory(&new, identity, Box::<TestEnvironment>::default()).unwrap();
    for kind in InvestmentReportKind::ALL {
        let view = report(&app, &query(kind));
        assert_eq!(view.body, InvestmentReportBody::Empty, "{kind:?}");
    }
}

#[test]
fn shares_held_from_before_the_book_count_at_their_worth_when_they_come_in() {
    let mut app = book();
    security(&mut app, "OLDC");
    account(&mut app, "OLDC", "Assets:Brokerage", Some("OLDC"), false);
    // Bought for 2,000 in 2020; the book first prices them at 40 a share, after they came in.
    enter(
        &mut app,
        TradeInput {
            shares: Some("100".into()),
            total: Some("2000".into()),
            cash: Some("Equity:Opening balances".into()),
            acquired: Some("2020-01-01".into()),
            ..trade(TradeKind::Opening, "2026-01-02", OLD)
        },
    );
    price(&mut app, "OLDC", "2026-01-05", "40");
    price(&mut app, "OLDC", "2026-06-30", "44");
    let view = report(
        &app,
        &InvestmentReportQuery {
            security: Some("OLDC".into()),
            to: Some("2026-06-30".into()),
            ..query(InvestmentReportKind::Performance)
        },
    );
    let InvestmentReportBody::Performance(performance) = &view.body else {
        panic!("performance: {:?}", view.body);
    };
    let year = &performance.periods[0];
    assert_eq!(year.period, Some(ReturnPeriod::Year));
    // They came in worth 4,000, not the 2,000 they cost: what they made before the book is
    // not counted as made in its first days.
    assert_eq!(
        (
            year.money_in.as_str(),
            year.end_value.as_str(),
            year.total_return.as_str(),
        ),
        ("4000.00", "4400.00", "400.00")
    );
    assert_eq!(year.time_weighted.as_deref(), Some("10.0"));
    // Their cost, and so their gains, are still what they cost.
    let lots = report(
        &app,
        &InvestmentReportQuery {
            account: Some(OLD.into()),
            ..query(InvestmentReportKind::Lots)
        },
    );
    let InvestmentReportBody::Lots(lots) = &lots.body else {
        panic!("lots");
    };
    assert_eq!(lots.holdings[0].lots[0].cost, "2000.00");
}
