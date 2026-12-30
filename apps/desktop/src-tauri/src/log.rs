//! What the shell writes down in this computer's log, and the details of a fault for a report.
//! What the log can hold, and what it never does, is `grev_app::Log`'s.

use std::path::Path;
use std::sync::OnceLock;

use grev_app::{AboutThisComputer, Log, Version, Word};

/// This program's log, once it is known where it goes.
static LOG: OnceLock<Log> = OnceLock::new();

/// Keeps a log in the folder of this computer's settings from now on, as `version`.
pub(crate) fn begin(config_dir: &Path, version: Version) {
    // There is one for as long as the program runs.
    let _ = LOG.set(Log::new(config_dir, version));
}

/// Writes down what happened.
pub(crate) fn note(what: &'static str, more: &[Word]) {
    if let Some(log) = LOG.get() {
        log.note(what, more);
    }
}

/// The codes that `grev_fetch` gives, which come from it as text.
const OF_FETCHING: [&str; 13] = [
    "fetch.bad_key",
    "fetch.key_refused",
    "fetch.keychain",
    "fetch.limit",
    "fetch.network",
    "fetch.no_key",
    "fetch.no_rate",
    "fetch.not_in_plan",
    "fetch.off",
    "fetch.service",
    "fetch.symbol",
    "fetch.too_fast",
    "fetch.unreadable",
];

/// Writes down why a price was not fetched, by the code of it. One that is not `grev_fetch`'s is
/// written down where it comes from.
pub(crate) fn note_fetching(code: &str) {
    if let Some(known) = OF_FETCHING.into_iter().find(|known| *known == code) {
        note("failed", &[known.into()]);
    }
}

/// The details of a fault for a report: what this computer is, and what went on lately.
pub(crate) fn details() -> String {
    let about = AboutThisComputer {
        system_name: "Windows",
        system: version_of_windows(),
        pages: tauri::webview_version()
            .ok()
            .and_then(|version| Version::parse(&version)),
    };
    LOG.get().map(|log| log.report(&about)).unwrap_or_default()
}

#[cfg(windows)]
fn version_of_windows() -> Option<Version> {
    let windows = windows_version::OsVersion::current();
    Version::parse(&format!(
        "{}.{}.{}.{}",
        windows.major,
        windows.minor,
        windows.build,
        windows_version::revision()
    ))
}

#[cfg(not(windows))]
fn version_of_windows() -> Option<Version> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_code_that_fetching_can_give_is_known() {
        let code = [
            include_str!("../../../../crates/grev-fetch/src/eodhd.rs"),
            include_str!("../../../../crates/grev-fetch/src/lib.rs"),
            include_str!("../../../../crates/grev-fetch/src/run.rs"),
        ]
        .concat();
        let mut given: Vec<&str> = code
            .split('"')
            .filter(|text| {
                text.strip_prefix("fetch.").is_some_and(|rest| {
                    rest.bytes()
                        .all(|byte| byte == b'_' || byte.is_ascii_lowercase())
                })
            })
            .collect();
        given.sort_unstable();
        given.dedup();
        assert_eq!(given, OF_FETCHING);
    }
}
