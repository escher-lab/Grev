//! Prices and exchange rates from the internet: EODHD's end-of-day prices, the European Central
//! Bank's euro reference rates, and the EODHD key kept in the system's keychain.
//!
//! Only the command line and the desktop shell link this crate. The engine plans a fetch and
//! stores what comes back, and never opens a connection itself; its tests never link a
//! network client. Fetching is off for every book on every computer until the person turns it
//! on, and what it sends is only what the plan names: to `eodhd.com`, over HTTPS, the key and
//! each security's symbol with the days wanted; to `www.ecb.europa.eu`, a request for one of
//! its published files. Nothing else in the book leaves the computer.
//!
//! Tests and the development server answer from recorded responses, written by hand from each
//! service's documentation with made-up figures, so neither ever reaches the services.

pub mod ecb;
pub mod eodhd;
pub mod keychain;
mod run;
pub mod settings;
pub mod transport;

use std::time::Duration;

use books_app::api::{
    AddFetchedPrices, ErrorReport, FetchReport, FetchSettings, FetchSettingsView, PriceFetchPlan,
    SymbolFound,
};

pub use keychain::{InMemory, Keychain, KeychainError, System};
pub use run::{Gathered, gather, problem, search};
pub use transport::{Https, Recorded, Reply, Transport, TransportError};

/// A refusal made before anything is asked, in the same form as the engine's.
pub fn refused(code: &str, message: &str) -> ErrorReport {
    ErrorReport {
        code: code.to_owned(),
        message: message.to_owned(),
        details: Default::default(),
    }
}

/// The keychain's failure as a refusal: what it could not do, and where. Never the key.
pub fn keychain_refusal(error: &KeychainError) -> ErrorReport {
    let why = error.to_string();
    let code = match error {
        KeychainError::BadKey => "fetch.bad_key",
        KeychainError::Unreachable { .. } | KeychainError::Refused { .. } => "fetch.keychain",
    };
    let mut report = refused(code, &why);
    report.details.insert("why".to_owned(), why);
    report
}

/// The refusal when no EODHD key is saved.
pub fn no_key() -> ErrorReport {
    refused("fetch.no_key", "No EODHD key is saved.")
}

/// Asks EODHD for the securities a name or an ISIN finds, with the key saved in `keychain`:
/// one call.
pub fn find_symbols(
    words: &str,
    keychain: &dyn Keychain,
    transport: &dyn Transport,
) -> Result<Vec<SymbolFound>, ErrorReport> {
    let key = keychain
        .key()
        .map_err(|error| keychain_refusal(&error))?
        .ok_or_else(no_key)?;
    search(words, &key, transport).map_err(|problem| ErrorReport {
        message: format!("The search was not answered ({}).", problem.code),
        code: problem.code,
        details: problem.details,
    })
}

/// One fetch: the plan from the book, the calls made without holding it, and what came stored
/// in it in one change. Refused while fetching is off for the book. The key is read from
/// `keychain` only where a security is asked for, and goes nowhere but to EODHD.
pub fn fetch(
    settings: &FetchSettings,
    keychain: &dyn Keychain,
    transport: &dyn Transport,
    wait: &dyn Fn(Duration),
    plan: impl FnOnce() -> Result<PriceFetchPlan, ErrorReport>,
    store: impl FnOnce(AddFetchedPrices) -> Result<(), ErrorReport>,
) -> Result<FetchReport, ErrorReport> {
    if !settings.on {
        return Err(refused(
            "fetch.off",
            "Fetching prices from the internet is off for this book.",
        ));
    }
    let plan = plan()?;
    let mut unreachable = None;
    let key = if plan.securities.is_empty() {
        None
    } else {
        match keychain.key() {
            Ok(key) => key,
            Err(error) => {
                unreachable = Some(error);
                None
            }
        }
    };
    let mut gathered = gather(&plan, settings.rates, key.as_deref(), transport, wait);
    if let Some(error) = unreachable {
        // Not that no key is saved: that the keychain could not be asked.
        gathered
            .problems
            .retain(|problem| problem.code != "fetch.no_key");
        gathered.problems.insert(
            0,
            problem("EODHD", "fetch.keychain", &[("why", error.to_string())]),
        );
    }
    if let Some(command) = gathered.command() {
        store(command)?;
    }
    Ok(gathered.report(&plan, settings.rates))
}

/// Fetching as the screens see it: the book's settings, where the key is kept, and what the
/// last fetch did. The key itself is not in it.
pub fn view(
    settings: FetchSettings,
    keychain: &dyn Keychain,
    last_report: Option<FetchReport>,
) -> FetchSettingsView {
    let (key_saved, key_problem) = match keychain.key() {
        Ok(key) => (key.is_some(), None),
        Err(error) => (false, Some(error.to_string())),
    };
    FetchSettingsView {
        settings,
        key_store: keychain.store().to_owned(),
        key_saved,
        key_problem,
        last_report,
    }
}
