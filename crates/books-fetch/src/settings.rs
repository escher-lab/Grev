//! How prices are fetched for each book on this computer, kept in `price-fetching.json` beside
//! the shell's other settings, by the book's id. A book not named there fetches nothing.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::Path;

use books_app::api::FetchSettings;
use serde::{Deserialize, Serialize};

/// The file the settings are kept in.
pub const FILE: &str = "price-fetching.json";

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Kept {
    #[serde(default)]
    on: bool,
    #[serde(default = "yes")]
    rates: bool,
    #[serde(default)]
    on_open: bool,
    #[serde(default)]
    last: Option<String>,
}

fn yes() -> bool {
    true
}

fn read_all(config_dir: &Path) -> BTreeMap<String, Kept> {
    fs::read_to_string(config_dir.join(FILE))
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

/// The settings for the book with `book_id`: off, unless the person turned fetching on.
pub fn load(config_dir: &Path, book_id: &str) -> FetchSettings {
    match read_all(config_dir).remove(book_id) {
        Some(kept) => FetchSettings {
            on: kept.on,
            rates: kept.rates,
            on_open: kept.on_open,
            last: kept.last,
        },
        None => FetchSettings::default(),
    }
}

/// Keeps the settings for the book with `book_id`.
pub fn save(config_dir: &Path, book_id: &str, settings: &FetchSettings) -> io::Result<()> {
    let mut all = read_all(config_dir);
    all.insert(
        book_id.to_owned(),
        Kept {
            on: settings.on,
            rates: settings.rates,
            on_open: settings.on_open,
            last: settings.last.clone(),
        },
    );
    fs::create_dir_all(config_dir)?;
    fs::write(
        config_dir.join(FILE),
        serde_json::to_string_pretty(&all).map_err(io::Error::other)?,
    )
}

/// Notes that the book with `book_id` fetched up to `day`, keeping its other settings as they
/// are now: they may have changed while the fetch ran.
pub fn note_fetched(config_dir: &Path, book_id: &str, day: &str) -> io::Result<()> {
    let mut settings = load(config_dir, book_id);
    settings.last = Some(day.to_owned());
    save(config_dir, book_id, &settings)
}

/// Today by the computer's clock, in its own time zone, as the engine counts days.
fn today() -> String {
    jiff::Timestamp::now()
        .to_zoned_datetime(jiff::tz::TimeZone::system())
        .date()
        .to_string()
}

/// Whether a book fetches as it opens: fetching and fetching on open are both on, and nothing
/// was fetched today by the computer's clock.
pub fn due_on_open(settings: &FetchSettings) -> bool {
    let today = today();
    settings.on && settings.on_open && settings.last.as_deref() != Some(today.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_book_fetches_nothing_until_turned_on_and_its_settings_are_its_own() {
        let dir = tempfile::tempdir().unwrap();
        let off = load(dir.path(), "book-a");
        assert!(!off.on && off.rates && !off.on_open && off.last.is_none());
        let on = FetchSettings {
            on: true,
            rates: false,
            on_open: true,
            last: Some("2026-11-26".into()),
        };
        save(dir.path(), "book-a", &on).unwrap();
        assert_eq!(load(dir.path(), "book-a"), on);
        assert!(!load(dir.path(), "book-b").on);
    }

    #[test]
    fn a_book_fetches_as_it_opens_at_most_once_a_day_and_only_when_asked_to() {
        let dir = tempfile::tempdir().unwrap();
        let today = today();
        let mut settings = FetchSettings {
            on: true,
            on_open: true,
            ..FetchSettings::default()
        };
        assert!(due_on_open(&settings));
        settings.last = Some("2000-01-03".into());
        assert!(due_on_open(&settings));
        save(dir.path(), "book-a", &settings).unwrap();
        note_fetched(dir.path(), "book-a", &today).unwrap();
        let noted = load(dir.path(), "book-a");
        assert_eq!(noted.last.as_deref(), Some(today.as_str()));
        assert!(noted.on && noted.on_open, "the other settings are kept");
        assert!(!due_on_open(&noted));
        settings.last = None;
        settings.on_open = false;
        assert!(!due_on_open(&settings));
        settings.on_open = true;
        settings.on = false;
        assert!(!due_on_open(&settings));
    }
}
