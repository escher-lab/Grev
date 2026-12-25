//! Securities and prices, driven the way the interface drives them.

use std::sync::atomic::{AtomicU64, Ordering};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use grev_app::api::{
    AddFetchedPrices, Command, CommandResult, CreateAccount, EditSecurity, FetchedPrice,
    PriceFetchQuery, PriceFileInput, PriceHistoryQuery, PriceIds, PriceSourceView, SecurityInput,
    SecurityRef, SetPrice,
};
use grev_app::{App, AppError, Environment, Identity, NewBook};
use grev_domain::ErrorCode;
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
    App::in_memory(&new, identity, Box::<TestEnvironment>::default()).unwrap()
}

fn security(code: &str, exchange: &str) -> SecurityInput {
    SecurityInput {
        code: code.into(),
        name: format!("{code} (made up)"),
        exchange: exchange.into(),
        places: 4,
        identifier: String::new(),
        quote_symbol: String::new(),
        quote_currency: None,
        fetch: false,
    }
}

fn create(app: &mut App, input: SecurityInput) -> Result<String, AppError> {
    match app.dispatch(Command::CreateSecurity(input))?.result {
        CommandResult::SecurityCreated(created) => Ok(created.id),
        other => panic!("expected a security, got {other:?}"),
    }
}

fn set_price(app: &mut App, commodity: &str, date: &str, price: &str) -> Result<String, AppError> {
    match app
        .dispatch(Command::SetPrice(SetPrice {
            commodity: commodity.into(),
            currency: None,
            date: date.into(),
            price: price.into(),
            replaces: None,
        }))?
        .result
    {
        CommandResult::PriceSet(created) => Ok(created.id),
        other => panic!("expected a price, got {other:?}"),
    }
}

fn history(app: &App, commodity: &str) -> Vec<(String, String, PriceSourceView)> {
    app.price_history_view(&PriceHistoryQuery {
        commodity: commodity.into(),
        currency: None,
        from: None,
        to: None,
    })
    .unwrap()
    .prices
    .into_iter()
    .map(|price| (price.date, price.price, price.source))
    .collect()
}

fn file(name: &str, text: &str) -> PriceFileInput {
    PriceFileInput {
        file_name: name.into(),
        content: STANDARD.encode(text),
        layout: None,
        commodity: None,
        currency: None,
        usual_date_order: None,
    }
}

#[test]
fn a_security_is_added_changed_and_listed_and_undo_takes_each_step_back() {
    let mut app = book();
    let start = app.content_digest().unwrap();
    let id = create(&mut app, security("NWT", "NYSE")).unwrap();
    let added = app.content_digest().unwrap();

    let mut changed = security("NWT", "NYSE");
    changed.name = "Northwind Tools (made up)".into();
    changed.identifier = "XX0000000001".into();
    changed.fetch = true;
    app.dispatch(Command::EditSecurity(EditSecurity {
        id: id.clone(),
        security: changed,
    }))
    .unwrap();

    let listed = app.securities_view().unwrap();
    let nwt = &listed.securities[0];
    assert_eq!(nwt.commodity.code, "NWT");
    assert_eq!(nwt.commodity.name, "Northwind Tools (made up)");
    assert_eq!(nwt.exchange, "NYSE");
    assert_eq!(nwt.identifier, "XX0000000001");
    assert!(nwt.fetch && nwt.deletable && nwt.accounts.is_empty());

    app.dispatch(Command::Undo).unwrap();
    assert_eq!(app.content_digest().unwrap(), added);
    app.dispatch(Command::Undo).unwrap();
    assert_eq!(app.content_digest().unwrap(), start);
    app.dispatch(Command::Redo).unwrap();
    assert_eq!(app.content_digest().unwrap(), added);
}

#[test]
fn one_exchange_lists_a_symbol_once_but_two_exchanges_may_share_it() {
    let mut app = book();
    create(&mut app, security("NWT", "NYSE")).unwrap();
    let again = create(&mut app, security("nwt", "NYSE")).unwrap_err();
    assert_eq!(again.code(), "security.code_taken");
    create(&mut app, security("NWT", "LSE")).unwrap();

    // Two listings of one symbol are told apart by their exchange.
    let named = |commodity: &str| {
        app.price_history_view(&PriceHistoryQuery {
            commodity: commodity.into(),
            currency: None,
            from: None,
            to: None,
        })
    };
    assert_eq!(named("NWT").unwrap_err().code(), "commodity.ambiguous");
    assert_eq!(named("LSE:NWT").unwrap().exchange, "LSE");
}

#[test]
fn a_held_security_keeps_its_places_and_cannot_be_deleted() {
    let mut app = book();
    let id = create(&mut app, security("NWT", "NYSE")).unwrap();
    app.dispatch(Command::CreateAccount(CreateAccount {
        name: "Northwind".into(),
        parent: Some("Assets".into()),
        kind: None,
        commodity: Some(id.clone()),
        code: None,
        placeholder: false,
        ..Default::default()
    }))
    .unwrap();
    let view = app.securities_view().unwrap();
    assert_eq!(view.securities[0].accounts[0].path, "Assets:Northwind");
    assert!(!view.securities[0].deletable);

    let mut fewer = security("NWT", "NYSE");
    fewer.places = 2;
    let refused = app
        .dispatch(Command::EditSecurity(EditSecurity {
            id: id.clone(),
            security: fewer,
        }))
        .unwrap_err();
    assert_eq!(refused.code(), "security.places_fixed");

    let refused = app
        .dispatch(Command::DeleteSecurity(SecurityRef { id }))
        .unwrap_err();
    assert_eq!(refused.code(), "security.in_use");
}

#[test]
fn typed_prices_are_kept_exactly_replaced_by_day_and_deleted() {
    let mut app = book();
    let id = create(&mut app, security("NWT", "NYSE")).unwrap();
    let first = set_price(&mut app, "NWT", "2026-11-02", "187.45").unwrap();
    set_price(&mut app, "NWT", "2026-11-03", "190.1").unwrap();
    // The same day again takes the first one's place.
    let again = set_price(&mut app, "NWT", "2026-11-02", "188").unwrap();
    assert_eq!(again, first);
    assert_eq!(
        history(&app, &id),
        [
            ("2026-11-03".into(), "190.1".into(), PriceSourceView::Typed),
            ("2026-11-02".into(), "188".into(), PriceSourceView::Typed),
        ]
    );

    // A price moved to another day.
    app.dispatch(Command::SetPrice(SetPrice {
        commodity: id.clone(),
        currency: Some("USD".into()),
        date: "2026-11-01".into(),
        price: "186".into(),
        replaces: Some(first.clone()),
    }))
    .unwrap();
    assert_eq!(history(&app, "NWT").last().unwrap().0, "2026-11-01");

    let deleting = app
        .price_history_view(&PriceHistoryQuery {
            commodity: "NWT".into(),
            currency: None,
            from: None,
            to: None,
        })
        .unwrap()
        .prices
        .into_iter()
        .map(|price| price.id)
        .collect();
    app.dispatch(Command::DeletePrices(PriceIds { ids: deleting }))
        .unwrap();
    assert!(history(&app, "NWT").is_empty());
    app.dispatch(Command::Undo).unwrap();
    assert_eq!(history(&app, "NWT").len(), 2);
}

#[test]
fn a_price_needs_a_currency_other_than_what_it_prices() {
    let mut app = book();
    create(&mut app, security("NWT", "NYSE")).unwrap();
    let same = set_price(&mut app, "USD", "2026-11-02", "1").unwrap_err();
    assert_eq!(same.code(), "price.same_commodity");
    let not_a_price = set_price(&mut app, "NWT", "2026-11-02", "-3").unwrap_err();
    assert_eq!(not_a_price.code(), "price.invalid");

    let refused = app
        .dispatch(Command::SetPrice(SetPrice {
            commodity: "USD".into(),
            currency: Some("NWT".into()),
            date: "2026-11-02".into(),
            price: "0.005".into(),
            replaces: None,
        }))
        .unwrap_err();
    assert_eq!(refused.code(), "price.not_in_currency");
}

#[test]
fn a_rate_in_a_currency_the_book_lacks_adds_the_currency_with_it() {
    let mut app = book();
    app.dispatch(Command::SetPrice(SetPrice {
        commodity: "EUR".into(),
        currency: Some("USD".into()),
        date: "2026-11-02".into(),
        price: "1.0823".into(),
        replaces: None,
    }))
    .unwrap_err();

    // Pricing a currency in a currency the book lacks adds that currency.
    app.dispatch(Command::SetPrice(SetPrice {
        commodity: "USD".into(),
        currency: Some("EUR".into()),
        date: "2026-11-02".into(),
        price: "0.924".into(),
        replaces: None,
    }))
    .unwrap();
    let list = app.price_list_view().unwrap();
    let euro = list
        .entries
        .iter()
        .find(|entry| entry.commodity.code == "EUR")
        .expect("the euro is in the book now");
    assert_eq!(euro.count, 0, "the euro has no price of its own");
    app.dispatch(Command::Undo).unwrap();
    assert!(
        !app.price_list_view()
            .unwrap()
            .entries
            .iter()
            .any(|entry| entry.commodity.code == "EUR")
    );
}

#[test]
fn the_price_list_shows_each_commodity_s_latest_in_the_book_s_currency_first() {
    let mut app = book();
    create(&mut app, security("NWT", "NYSE")).unwrap();
    create(&mut app, security("FJIX", "FUND")).unwrap();
    set_price(&mut app, "NWT", "2026-11-02", "187.45").unwrap();
    set_price(&mut app, "NWT", "2026-11-03", "190.1").unwrap();
    app.dispatch(Command::SetPrice(SetPrice {
        commodity: "NWT".into(),
        currency: Some("EUR".into()),
        date: "2026-11-04".into(),
        price: "176".into(),
        replaces: None,
    }))
    .unwrap();

    let list = app.price_list_view().unwrap();
    let codes: Vec<&str> = list
        .entries
        .iter()
        .map(|entry| entry.commodity.code.as_str())
        .collect();
    assert_eq!(
        codes,
        ["FJIX", "NWT", "EUR"],
        "securities first, then currencies"
    );
    let nwt = &list.entries[1];
    let latest = nwt.latest.as_ref().unwrap();
    assert_eq!(
        (latest.price.as_str(), latest.currency.code.as_str()),
        ("190.1", "USD")
    );
    assert_eq!(nwt.count, 3);
    assert!(list.entries[0].latest.is_none());
}

#[test]
fn a_file_of_prices_is_previewed_then_brought_in_as_one_step() {
    let mut app = book();
    let mut nwt = security("NWT", "NYSE");
    nwt.identifier = "XX0000000001".into();
    create(&mut app, nwt).unwrap();
    create(&mut app, security("FJIX", "FUND")).unwrap();
    let before = app.content_digest().unwrap();

    let input = file(
        "prices.csv",
        "Symbol,Date,Close,Currency\n\
         NWT,2026-11-02,187.45,USD\n\
         XX0000000001,2026-11-03,190.10,USD\n\
         FJIX,2026-11-02,23.05,EUR\n\
         ACME,2026-11-02,10,USD\n\
         NWT,2026-11-04,0,USD\n",
    );
    let preview = app.preview_prices(&input).unwrap();
    assert!(preview.complete);
    assert_eq!(preview.count, 3);
    let problems: Vec<(u32, &str)> = preview
        .problems
        .iter()
        .map(|problem| (problem.line, problem.code.as_str()))
        .collect();
    assert_eq!(
        problems,
        [(5, "prices.line_commodity"), (6, "prices.line_price")]
    );
    assert_eq!(preview.prices[2].currency.code, "EUR");

    let outcome = app
        .dispatch(Command::ImportPrices(Box::new(input)))
        .unwrap();
    assert!(matches!(
        outcome.result,
        CommandResult::PricesImported(ref counted) if counted.count == 3
    ));
    assert_eq!(
        history(&app, "NWT"),
        [
            ("2026-11-03".into(), "190.1".into(), PriceSourceView::File),
            ("2026-11-02".into(), "187.45".into(), PriceSourceView::File),
        ]
    );
    // The euro came in with the fund's price, and goes with it.
    app.dispatch(Command::Undo).unwrap();
    assert_eq!(app.content_digest().unwrap(), before);
}

#[test]
fn a_file_of_one_security_s_prices_needs_the_security_chosen() {
    let mut app = book();
    let id = create(&mut app, security("NWT", "NYSE")).unwrap();
    let mut input = file(
        "nwt.csv",
        "Date,Open,High,Low,Close,Adj Close,Volume\n\
         2026-11-02,186.10,188.00,185.50,187.45,186.90,120000\n",
    );
    let refused = app
        .dispatch(Command::ImportPrices(Box::new(input.clone())))
        .unwrap_err();
    assert_eq!(refused.code(), "prices.no_commodity");

    input.commodity = Some(id);
    app.dispatch(Command::ImportPrices(Box::new(input)))
        .unwrap();
    assert_eq!(history(&app, "NWT")[0].1, "187.45");
}

fn fetch_plan(app: &App, today: &str) -> grev_app::api::PriceFetchPlan {
    app.price_fetch_plan(&PriceFetchQuery {
        today: Some(today.into()),
    })
    .unwrap()
}

#[test]
fn a_fetch_plan_names_only_the_securities_set_to_be_fetched_from_after_their_latest_price() {
    let mut app = book();
    create(
        &mut app,
        SecurityInput {
            fetch: true,
            ..security("NWT", "NYSE")
        },
    )
    .unwrap();
    create(
        &mut app,
        SecurityInput {
            fetch: true,
            quote_symbol: "SAPX.XETRA".into(),
            ..security("SAPX", "Frankfurt")
        },
    )
    .unwrap();
    create(&mut app, security("QUIET", "NYSE")).unwrap();
    set_price(&mut app, "NWT", "2026-11-20", "187.45").unwrap();

    let plan = fetch_plan(&app, "2026-11-26");
    let named: Vec<(&str, &str)> = plan
        .securities
        .iter()
        .map(|found| (found.symbol.as_str(), found.from.as_str()))
        .collect();
    // Its own symbol where it has one; a share never held starts today.
    assert_eq!(
        named,
        [("NWT.US", "2026-11-21"), ("SAPX.XETRA", "2026-11-26")]
    );
    // A book of one currency wants no rates.
    assert!(plan.rates.is_empty());

    // A share whose prices are up to date is not asked for.
    set_price(&mut app, "NWT", "2026-11-26", "190").unwrap();
    let plan = fetch_plan(&app, "2026-11-26");
    assert!(plan.securities.iter().all(|found| found.symbol != "NWT.US"));
}

#[test]
fn fetched_prices_are_stored_in_one_change_with_the_euro_they_need() {
    let mut app = book();
    let nwt = create(
        &mut app,
        SecurityInput {
            fetch: true,
            ..security("NWT", "NYSE")
        },
    )
    .unwrap();
    app.dispatch(Command::CreateAccount(CreateAccount {
        name: "Pound account".into(),
        parent: Some("Assets".into()),
        kind: None,
        commodity: Some("GBP".into()),
        code: None,
        placeholder: false,
        ..Default::default()
    }))
    .unwrap();
    // Dollars and pounds: the bank's rates for both, against a euro the book does not have yet.
    let plan = fetch_plan(&app, "2026-11-26");
    let wanted: Vec<&str> = plan
        .rates
        .iter()
        .map(|rate| rate.currency.code.as_str())
        .collect();
    assert_eq!(wanted, ["GBP", "USD"]);

    let before = app.content_digest().unwrap();
    let fetched = |commodity: &str, currency: &str, price: &str, source| FetchedPrice {
        commodity: commodity.into(),
        currency: currency.into(),
        date: "2026-11-26".into(),
        price: price.into(),
        source,
    };
    let outcome = app
        .dispatch(Command::AddFetchedPrices(AddFetchedPrices {
            prices: vec![
                fetched(&nwt, "USD", "188.12", PriceSourceView::Eodhd),
                fetched("EUR", "USD", "1.0841", PriceSourceView::Ecb),
                fetched("EUR", "GBP", "0.8706", PriceSourceView::Ecb),
            ],
        }))
        .unwrap();
    assert!(
        matches!(outcome.result, CommandResult::PricesFetched(ref counted) if counted.count == 3)
    );
    let after = app.content_digest().unwrap();
    let euro = app
        .price_list_view()
        .unwrap()
        .entries
        .into_iter()
        .find(|entry| entry.commodity.code == "EUR")
        .expect("the euro, added for its rates");
    assert_eq!(euro.count, 2);
    // Undone and done again as one.
    app.dispatch(Command::Undo).unwrap();
    assert_eq!(app.content_digest().unwrap(), before);
    app.dispatch(Command::Redo).unwrap();
    assert_eq!(app.content_digest().unwrap(), after);
    // Next time, each starts after what it has.
    let plan = fetch_plan(&app, "2026-11-27");
    assert!(plan.rates.iter().all(|rate| rate.from == "2026-11-27"));

    // Only what was fetched is stored this way.
    let refused = app
        .dispatch(Command::AddFetchedPrices(AddFetchedPrices {
            prices: vec![fetched(&nwt, "USD", "1", PriceSourceView::Typed)],
        }))
        .unwrap_err();
    assert_eq!(refused.code(), "prices.not_fetched");
}
