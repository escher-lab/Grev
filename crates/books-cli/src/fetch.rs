//! Prices from the internet, at a terminal: `books fetch-prices` and `books price-key`.
//!
//! Fetching is off for every book until it is turned on with `--on`. `--what` says what a
//! fetch would send, and to whom, without sending it. The EODHD key is read from standard
//! input by `books price-key --set` and kept in the system's keychain, the same entry the
//! desktop app uses; it is never printed.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io::{self, BufRead};
use std::path::{Path, PathBuf};

use books_app::Identity;
use books_app::api::{
    Command, ErrorReport, FetchReport, FetchSettings, PriceFetchPlan, PriceFetchQuery, SymbolFound,
};
use books_fetch::{Https, InMemory, Keychain, Recorded, System, Transport};

use crate::{Failure, open, print};

/// What `books fetch-prices` was asked.
pub(crate) struct FetchArguments<'a> {
    pub on: bool,
    pub off: bool,
    pub rates: Option<bool>,
    pub on_open: Option<bool>,
    pub what: bool,
    pub search: Option<&'a str>,
    pub fixtures: Option<&'a Path>,
    pub today: Option<&'a str>,
}

fn config_dir() -> Result<PathBuf, Failure> {
    Identity::config_dir()
        .ok_or_else(|| Failure::usage("this system has no folder for application settings"))
}

pub(crate) fn fetch_prices(
    dir: &Path,
    json: bool,
    given: &FetchArguments<'_>,
) -> Result<(), Failure> {
    let mut app = open(dir)?;
    let book_id = app.book_id()?;
    let config = config_dir()?;
    let mut settings = books_fetch::settings::load(&config, &book_id);

    if given.on || given.off || given.rates.is_some() || given.on_open.is_some() {
        settings.on = (settings.on || given.on) && !given.off;
        if let Some(rates) = given.rates {
            settings.rates = rates;
        }
        if let Some(on_open) = given.on_open {
            settings.on_open = on_open;
        }
        books_fetch::settings::save(&config, &book_id, &settings)
            .map_err(Failure::io("could not keep the settings"))?;
        print(json, &settings, || render_settings(&settings));
        return Ok(());
    }

    let plan = app.price_fetch_plan(&PriceFetchQuery {
        today: given.today.map(str::to_owned),
    })?;
    if given.what {
        print(json, &plan, || render_plan(&plan, &settings));
        return Ok(());
    }

    // Recorded responses answer for any key but the one they refuse.
    let (transport, keychain): (Box<dyn Transport>, Box<dyn Keychain>) = match given.fixtures {
        Some(folder) => (
            Box::new(
                Recorded::open(folder)
                    .map_err(Failure::io(format!("could not read {}", folder.display())))?,
            ),
            Box::new(InMemory::holding("recorded")),
        ),
        None => (Box::new(Https::new()), Box::new(System)),
    };

    if let Some(words) = given.search {
        let found = books_fetch::find_symbols(words, keychain.as_ref(), transport.as_ref())
            .map_err(refusal)?;
        print(json, &found, || render_found(&found));
        return Ok(());
    }

    let report = books_fetch::fetch(
        &settings,
        keychain.as_ref(),
        transport.as_ref(),
        &std::thread::sleep,
        move || Ok(plan),
        |command| {
            app.dispatch(Command::AddFetchedPrices(command))
                .map(|_| ())
                .map_err(|error| error.report())
        },
    )
    .map_err(refusal)?;
    books_fetch::settings::note_fetched(&config, &book_id, &report.day)
        .map_err(Failure::io("could not keep the settings"))?;
    print(json, &report, || render_report(&report));
    Ok(())
}

/// Where the EODHD key is kept, and whether one is.
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct KeyView {
    store: String,
    saved: bool,
}

/// `books price-key`: saves the key read from standard input, forgets it, or says whether one
/// is saved. The key is never printed.
pub(crate) fn price_key(json: bool, set: bool, forget: bool) -> Result<(), Failure> {
    let keychain = System;
    let failed = |error: books_fetch::KeychainError| refusal(books_fetch::keychain_refusal(&error));
    if set {
        let mut line = String::new();
        io::stdin()
            .lock()
            .read_line(&mut line)
            .map_err(Failure::io("could not read the key"))?;
        keychain.save(&line).map_err(failed)?;
    } else if forget {
        keychain.forget().map_err(failed)?;
    }
    let view = KeyView {
        store: keychain.store().to_owned(),
        saved: keychain.key().map_err(failed)?.is_some(),
    };
    print(json, &view, || {
        if view.saved {
            format!("An EODHD key is saved in {}.\n", view.store)
        } else {
            format!("No EODHD key is saved in {}.\n", view.store)
        }
    });
    Ok(())
}

fn on_off(on: bool) -> &'static str {
    if on { "on" } else { "off" }
}

fn render_settings(settings: &FetchSettings) -> String {
    let mut text = String::new();
    let _ = writeln!(
        text,
        "Fetching prices from the internet: {}.",
        on_off(settings.on)
    );
    let _ = writeln!(
        text,
        "Rates from the European Central Bank: {}.",
        on_off(settings.rates)
    );
    let _ = writeln!(text, "When the book opens: {}.", on_off(settings.on_open));
    let _ = writeln!(
        text,
        "Last fetched: {}.",
        settings.last.as_deref().unwrap_or("never")
    );
    text
}

fn render_plan(plan: &PriceFetchPlan, settings: &FetchSettings) -> String {
    let mut text = String::new();
    let rates = settings.rates && !plan.rates.is_empty();
    if plan.securities.is_empty() && !rates {
        text.push_str("Nothing would be asked for: every price is up to date, ");
        text.push_str("or no security is set to be fetched.\n");
    }
    if !plan.securities.is_empty() {
        text.push_str("To eodhd.com, over HTTPS: your key, and for each security its symbol ");
        text.push_str("and the days wanted:\n");
        for security in &plan.securities {
            let _ = writeln!(
                text,
                "  {:<14} {} to {}, in {}",
                security.symbol, security.from, plan.today, security.quoted_in
            );
        }
    }
    if rates {
        let codes: Vec<&str> = plan
            .rates
            .iter()
            .map(|rate| rate.currency.code.as_str())
            .collect();
        let from = plan
            .rates
            .iter()
            .map(|rate| rate.from.as_str())
            .min()
            .unwrap_or_default();
        let _ = writeln!(
            text,
            "To www.ecb.europa.eu: a request for its published file of exchange rates, \
             for {} from {from}.",
            codes.join(", ")
        );
    }
    text.push_str("Nothing else in the book leaves this computer.\n");
    if !settings.on {
        text.push_str("Fetching is off for this book: turn it on with --on.\n");
    }
    text
}

/// A refusal, in the command line's words.
fn refusal(report: ErrorReport) -> Failure {
    Failure::Fetch(ErrorReport {
        message: words_for(&report.code, &report.details),
        ..report
    })
}

/// `text` with its first letter a capital.
fn capitalised(text: &str) -> String {
    let mut letters = text.chars();
    letters.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(letters).collect()
    })
}

/// A problem in words, as the command line says it.
fn words_for(code: &str, details: &BTreeMap<String, String>) -> String {
    let detail = |name: &str| details.get(name).cloned().unwrap_or_default();
    match code {
        "fetch.off" => {
            "Fetching prices from the internet is off for this book: turn it on with --on."
                .to_owned()
        }
        "fetch.no_key" => {
            "No EODHD key is saved: save one with `books price-key --set`.".to_owned()
        }
        "fetch.bad_key" => "A key is letters, digits and signs, with no spaces.".to_owned(),
        "fetch.keychain" => format!("{}.", capitalised(&detail("why"))),
        "fetch.key_refused" => "EODHD refused the key.".to_owned(),
        "fetch.limit" => "The day's calls to EODHD are used up. The free plan allows 20 a day, \
                          counted again after midnight GMT."
            .to_owned(),
        "fetch.not_in_plan" => "Not in your EODHD plan.".to_owned(),
        "fetch.symbol" => "EODHD knows no such symbol.".to_owned(),
        "fetch.too_fast" => format!(
            "Asked too fast: EODHD asked for a wait of {} seconds.",
            detail("seconds")
        ),
        "fetch.network" => format!("No connection: {}.", detail("why")),
        "fetch.unreadable" => format!("The answer could not be read: {}.", detail("why")),
        "fetch.no_rate" => "The European Central Bank gives no rate for it.".to_owned(),
        _ => format!("The service answered with status {}.", detail("status")),
    }
}

fn render_report(report: &FetchReport) -> String {
    let mut text = format!(
        "Stored {} price(s) and {} rate(s), up to {}.\n",
        report.prices, report.rates, report.day
    );
    for problem in &report.problems {
        let _ = writeln!(
            text,
            "  {}: {}",
            problem.about,
            words_for(&problem.code, &problem.details)
        );
    }
    text
}

fn render_found(found: &[SymbolFound]) -> String {
    if found.is_empty() {
        return "EODHD found nothing by those words.\n".to_owned();
    }
    let mut text = String::new();
    for one in found {
        let _ = writeln!(
            text,
            "{:<14} {}  {}  in {}  {}",
            one.symbol, one.name, one.kind, one.currency, one.isin
        );
    }
    text
}
