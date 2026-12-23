//! An invented book with every kind of GnuCash's business records.
//!
//! `tools/gnucash-crosscheck/make_business_fixture.py` writes it twice, as GnuCash's XML and as
//! the tables of its SQLite backend, from one model, and works out its figures by GnuCash's own
//! rules.

use std::path::{Path, PathBuf};

use books_import::gnucash::{self, GnuCashBook, Rational};
use jiff::tz::TimeZone;

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

pub fn xml_book() -> GnuCashBook {
    gnucash::read(&fixtures().join("business.gnucash"), &TimeZone::UTC).unwrap()
}

/// The same book as GnuCash's SQLite backend keeps it.
pub fn write_sqlite_book(path: &Path) {
    let sql = std::fs::read_to_string(fixtures().join("business-sqlite.sql")).unwrap();
    rusqlite::Connection::open(path)
        .unwrap()
        .execute_batch(&sql)
        .unwrap();
}

pub fn ratio(num: i64, den: i64) -> Option<Rational> {
    Some(Rational { num, den })
}
