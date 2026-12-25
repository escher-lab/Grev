//! Fetching against recorded responses: what is asked for, what comes back and is stored, what
//! each refusal says, and that the key is never shown. Nothing here reaches the real services.

use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use grev_app::api::{
    Command, CommandResult, CommodityKind, CommodityView, CreateAccount, FetchRate, FetchSecurity,
    FetchSettings, PriceFetchPlan, PriceFetchQuery, PriceSourceView, SecurityInput,
};
use grev_app::{App, Environment, Identity, NewBook};
use grev_fetch::{InMemory, Keychain, Recorded, gather};
use jiff::Timestamp;
use uuid::Uuid;

const KEY: &str = "made-up-key-123";
const TODAY: &str = "2026-11-26";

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

fn recorded() -> Recorded {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/responses");
    Recorded::open(&root).expect("the recorded responses")
}

fn never_wait(_: Duration) {}

fn security(app: &mut App, code: &str, exchange: &str, quoted: Option<&str>, fetch: bool) {
    app.dispatch(Command::CreateSecurity(SecurityInput {
        code: code.into(),
        name: format!("{code} (made up)"),
        exchange: exchange.into(),
        places: 0,
        identifier: String::new(),
        quote_symbol: String::new(),
        quote_currency: quoted.map(Into::into),
        fetch,
    }))
    .unwrap();
}

/// A household in dollars with a euro account, a made-up share listed in New York and one in
/// London quoted in pence, both set to be fetched, and one not.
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
    security(&mut app, "NWT", "NYSE", None, true);
    security(&mut app, "BRLO", "LSE", Some("GBX"), true);
    security(&mut app, "QUIET", "NYSE", None, false);
    app
}

fn plan_of(app: &App) -> PriceFetchPlan {
    app.price_fetch_plan(&PriceFetchQuery {
        today: Some(TODAY.into()),
    })
    .unwrap()
}

#[test]
fn a_fetch_asks_only_for_what_the_plan_names_and_stores_it_in_one_change() {
    let mut app = book();
    let plan = plan_of(&app);
    let symbols: Vec<&str> = plan
        .securities
        .iter()
        .map(|security| security.symbol.as_str())
        .collect();
    assert_eq!(symbols, ["BRLO.LSE", "NWT.US"]);
    let london = &plan.securities[0];
    assert_eq!(
        (london.quoted_in.as_str(), london.currency.as_str()),
        ("GBX", "GBP")
    );
    let rates: Vec<&str> = plan
        .rates
        .iter()
        .map(|rate| rate.currency.code.as_str())
        .collect();
    assert_eq!(rates, ["USD"]);

    let transport = recorded();
    let gathered = gather(&plan, true, Some(KEY), &transport, &never_wait);
    assert!(gathered.problems.is_empty(), "{:?}", gathered.problems);
    // Only the two symbols set to be fetched, and the bank's latest day.
    assert_eq!(
        transport.asked(),
        [
            "https://eodhd.com/api/eod/BRLO.LSE?api_token=…&from=2026-11-26&to=2026-11-26&fmt=json&order=a",
            "https://eodhd.com/api/eod/NWT.US?api_token=…&from=2026-11-26&to=2026-11-26&fmt=json&order=a",
            "https://www.ecb.europa.eu/stats/eurofxref/eurofxref-daily.xml",
        ]
    );
    let shown = |source: PriceSourceView| -> Vec<(String, String, String)> {
        gathered
            .prices
            .iter()
            .filter(|price| price.source == source)
            .map(|price| {
                (
                    price.currency.clone(),
                    price.date.clone(),
                    price.price.clone(),
                )
            })
            .collect()
    };
    let shares = shown(PriceSourceView::Eodhd);
    assert_eq!(shares.len(), 2);
    // Pence kept as pounds: about 1,530 pence is about 15 pounds.
    assert_eq!(shares[0].0, "GBP");
    assert!(shares[0].2.starts_with("15."), "{}", shares[0].2);
    assert_eq!(shares[1].0, "USD");
    let rates = shown(PriceSourceView::Ecb);
    assert_eq!(rates.len(), 1);
    assert_eq!(
        (rates[0].1.as_str(), rates[0].2.as_str()),
        (TODAY, "1.0841")
    );

    // Stored together, the pound added for the shares quoted in pence, and undone as one.
    let before = app.price_list_view().unwrap().entries.len();
    let outcome = app
        .dispatch(Command::AddFetchedPrices(gathered.command().unwrap()))
        .unwrap();
    assert!(
        matches!(outcome.result, CommandResult::PricesFetched(ref counted) if counted.count == 3)
    );
    let list = app.price_list_view().unwrap();
    let nwt = list
        .entries
        .iter()
        .find(|entry| entry.commodity.code == "NWT")
        .and_then(|entry| entry.latest.clone())
        .expect("a price for NWT");
    assert_eq!(nwt.source, PriceSourceView::Eodhd);
    assert!(
        list.entries
            .iter()
            .any(|entry| entry.commodity.code == "GBP")
    );
    app.dispatch(Command::Undo).unwrap();
    assert_eq!(app.price_list_view().unwrap().entries.len(), before);

    // Nothing shown holds the key.
    let report = gathered.report(&plan, true);
    assert_eq!((report.prices, report.rates), (2, 1));
    for words in [
        format!("{gathered:?}"),
        serde_json::to_string(&report).unwrap(),
        format!("{:?}", transport.asked()),
    ] {
        assert!(!words.contains(KEY), "the key shows in {words}");
    }

    // Asked again the next day, each starts after what it has.
    app.dispatch(Command::Redo).unwrap();
    let later = app
        .price_fetch_plan(&PriceFetchQuery {
            today: Some("2026-11-27".into()),
        })
        .unwrap();
    assert!(
        later
            .securities
            .iter()
            .all(|security| security.from == "2026-11-27")
    );
    assert!(later.rates.iter().all(|rate| rate.from == "2026-11-27"));
}

fn made_up(symbol: &str, quoted: &str, currency: &str, from: &str) -> FetchSecurity {
    FetchSecurity {
        security: CommodityView {
            id: format!("id-{symbol}"),
            kind: CommodityKind::Security,
            code: symbol.split('.').next().unwrap_or(symbol).to_owned(),
            name: format!("{symbol} (made up)"),
            scale: 0,
        },
        symbol: symbol.into(),
        quoted_in: quoted.into(),
        currency: currency.into(),
        from: from.into(),
    }
}

fn rate(code: &str, from: &str) -> FetchRate {
    FetchRate {
        currency: CommodityView {
            id: format!("id-{code}"),
            kind: CommodityKind::Currency,
            code: code.into(),
            name: code.into(),
            scale: 2,
        },
        from: from.into(),
    }
}

fn plan(securities: Vec<FetchSecurity>, rates: Vec<FetchRate>) -> PriceFetchPlan {
    PriceFetchPlan {
        today: TODAY.into(),
        securities,
        rates,
    }
}

fn codes(gathered: &grev_fetch::Gathered) -> Vec<(String, String)> {
    gathered
        .problems
        .iter()
        .map(|problem| (problem.about.clone(), problem.code.clone()))
        .collect()
}

#[test]
fn a_refused_key_or_the_day_s_calls_used_up_stops_the_asking() {
    let both = plan(
        vec![
            made_up("NWT.US", "USD", "USD", "2026-11-20"),
            made_up("AMIN.US", "USD", "USD", "2026-11-20"),
        ],
        Vec::new(),
    );
    let transport = recorded();
    let gathered = gather(&both, true, Some("refused-key"), &transport, &never_wait);
    assert_eq!(
        codes(&gathered),
        [("EODHD".into(), "fetch.key_refused".into())]
    );
    assert!(gathered.prices.is_empty());
    assert_eq!(transport.asked().len(), 1);

    let limited = plan(
        vec![
            made_up("LIMIT.US", "USD", "USD", "2026-11-20"),
            made_up("NWT.US", "USD", "USD", "2026-11-20"),
        ],
        Vec::new(),
    );
    let transport = recorded();
    let gathered = gather(&limited, true, Some(KEY), &transport, &never_wait);
    assert_eq!(codes(&gathered), [("EODHD".into(), "fetch.limit".into())]);
    assert_eq!(transport.asked().len(), 1);
}

#[test]
fn each_symbol_that_fails_is_said_and_the_rest_still_come() {
    let mixed = plan(
        vec![
            made_up("PLAN.LSE", "GBX", "GBP", "2026-11-20"),
            made_up("NONE.US", "USD", "USD", "2026-11-20"),
            made_up("FAST.US", "USD", "USD", "2026-11-20"),
            made_up("NWT.US", "USD", "USD", "2026-11-20"),
        ],
        Vec::new(),
    );
    let transport = recorded();
    let waited = RefCell::new(Vec::new());
    let wait = |how_long: Duration| waited.borrow_mut().push(how_long);
    let gathered = gather(&mixed, true, Some(KEY), &transport, &wait);
    assert_eq!(
        codes(&gathered),
        [
            ("PLAN.LSE".into(), "fetch.not_in_plan".into()),
            ("NONE.US".into(), "fetch.symbol".into()),
            ("FAST.US".into(), "fetch.too_fast".into()),
        ]
    );
    // Too fast: it waited as told, and asked once more.
    assert_eq!(*waited.borrow(), [Duration::from_secs(2)]);
    assert_eq!(gathered.problems[2].details["seconds"], "2");
    assert_eq!(transport.asked().len(), 5);
    // NWT's five working days from the 20th to the 26th.
    assert_eq!(gathered.prices.len(), 5);
}

#[test]
fn rates_come_from_the_smallest_file_that_covers_them() {
    let transport = recorded();
    let recent = plan(
        Vec::new(),
        vec![rate("USD", "2026-10-01"), rate("GBP", "2026-11-24")],
    );
    let gathered = gather(&recent, true, None, &transport, &never_wait);
    assert!(gathered.problems.is_empty(), "{:?}", gathered.problems);
    assert_eq!(
        transport.asked(),
        ["https://www.ecb.europa.eu/stats/eurofxref/eurofxref-hist-90d.xml"]
    );
    let gbp: Vec<&str> = gathered
        .prices
        .iter()
        .filter(|price| price.currency == "id-GBP")
        .map(|price| price.date.as_str())
        .collect();
    assert_eq!(gbp, ["2026-11-26", "2026-11-25", "2026-11-24"]);

    let transport = recorded();
    let long = plan(
        Vec::new(),
        vec![rate("CAD", "2020-01-01"), rate("XYZ", "2020-01-01")],
    );
    let gathered = gather(&long, true, None, &transport, &never_wait);
    assert_eq!(
        transport.asked(),
        ["https://www.ecb.europa.eu/stats/eurofxref/eurofxref-hist.zip"]
    );
    assert_eq!(codes(&gathered), [("XYZ".into(), "fetch.no_rate".into())]);
    assert!(gathered.prices.iter().all(|price| price.commodity == "EUR"));
    assert!(gathered.prices.len() > 500);

    // Rates turned off: the bank is not asked.
    let transport = recorded();
    let gathered = gather(&recent, false, None, &transport, &never_wait);
    assert!(gathered.prices.is_empty() && transport.asked().is_empty());
}

#[test]
fn nothing_is_asked_while_fetching_is_off_and_without_a_key_only_rates_come() {
    let app = book();
    let keychain = InMemory::default();
    let transport = recorded();
    let off = FetchSettings::default();
    let refused = grev_fetch::fetch(
        &off,
        &keychain,
        &transport,
        &never_wait,
        || Ok(plan_of(&app)),
        |_| Ok(()),
    )
    .unwrap_err();
    assert_eq!(refused.code, "fetch.off");
    assert!(transport.asked().is_empty());

    let on = FetchSettings {
        on: true,
        ..FetchSettings::default()
    };
    let stored = RefCell::new(None);
    let report = grev_fetch::fetch(
        &on,
        &keychain,
        &transport,
        &never_wait,
        || Ok(plan_of(&app)),
        |command| {
            *stored.borrow_mut() = Some(command);
            Ok(())
        },
    )
    .unwrap();
    assert_eq!(report.problems[0].code, "fetch.no_key");
    assert_eq!((report.prices, report.rates), (0, 1));
    assert!(stored.borrow().is_some());

    // With the key saved, the shares come too.
    keychain.save(KEY).unwrap();
    let report = grev_fetch::fetch(
        &on,
        &keychain,
        &recorded(),
        &never_wait,
        || Ok(plan_of(&app)),
        |_| Ok(()),
    )
    .unwrap();
    assert!(report.problems.is_empty(), "{:?}", report.problems);
    assert_eq!((report.prices, report.rates), (2, 1));
}

#[test]
fn a_search_gives_each_symbol_and_the_currency_it_is_quoted_in() {
    let found = grev_fetch::search("Northwind", KEY, &recorded()).unwrap();
    let symbols: Vec<(&str, &str)> = found
        .iter()
        .map(|found| (found.symbol.as_str(), found.currency.as_str()))
        .collect();
    assert_eq!(symbols, [("NWT.US", "USD"), ("NWT.LSE", "GBX")]);
    let refused = grev_fetch::search("Northwind", "refused-key", &recorded()).unwrap_err();
    assert_eq!(refused.code, "fetch.key_refused");
}
