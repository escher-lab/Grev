//! EODHD's end-of-day prices.
//!
//! One call asks for a security's closing prices over any run of days. Each day's `close` is
//! the price as traded, which is what is kept; its `adjusted_close` is worked out again as
//! splits and dividends come, and is left alone. A search by name, symbol or ISIN gives the
//! symbol EODHD knows a security by, and the currency its prices come in.
//!
//! What its answers mean: 401, the key was refused; 402, the day's calls are used up (the free
//! plan has 20, counted again after midnight GMT); 403, the symbol is not in the plan; 404, it
//! knows no such symbol; 429, too many calls at once, to be tried again after the seconds it
//! says.

use books_domain::{Date, Price};
use serde::Deserialize;
use serde_json::value::RawValue;

/// Where EODHD answers.
pub const HOST: &str = "https://eodhd.com";

/// The address of a security's closing prices from `from` to `to`.
pub fn prices_url(symbol: &str, key: &str, from: Date, to: Date) -> String {
    format!(
        "{HOST}/api/eod/{}?api_token={}&from={from}&to={to}&fmt=json&order=a",
        encoded(symbol),
        encoded(key)
    )
}

/// The address of a search for securities by name, symbol or ISIN.
pub fn search_url(words: &str, key: &str) -> String {
    format!(
        "{HOST}/api/search/{}?api_token={}&fmt=json",
        encoded(words),
        encoded(key)
    )
}

/// `text` as part of an address: letters, digits and `-._~` as they are, the rest
/// percent-encoded.
fn encoded(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// What EODHD's status says, as a fetch problem's code.
pub fn problem_of(status: u16) -> &'static str {
    match status {
        401 => "fetch.key_refused",
        402 => "fetch.limit",
        403 => "fetch.not_in_plan",
        404 => "fetch.symbol",
        429 => "fetch.too_fast",
        _ => "fetch.service",
    }
}

/// Why an answer could not be read.
#[derive(Clone, PartialEq, Eq, Debug, thiserror::Error)]
#[error("EODHD's answer could not be read: {0}")]
pub struct Unreadable(pub String);

#[derive(Deserialize)]
struct Day<'a> {
    date: String,
    #[serde(borrow, default)]
    close: Option<&'a RawValue>,
}

/// The closing prices in an answer, from `from` to `to`, oldest first. A day with no close, or
/// none above nought, is passed over.
pub fn read_prices(body: &[u8], from: Date, to: Date) -> Result<Vec<(Date, Price)>, Unreadable> {
    let text = std::str::from_utf8(body).map_err(|_| Unreadable("it is not text".to_owned()))?;
    let days: Vec<Day<'_>> =
        serde_json::from_str(text).map_err(|error| Unreadable(error.to_string()))?;
    let mut prices = Vec::with_capacity(days.len());
    for day in days {
        let date: Date = day
            .date
            .parse()
            .map_err(|_| Unreadable(format!("`{}` is not a day", day.date)))?;
        if date < from || date > to {
            continue;
        }
        // The figure as written, read exactly, not through a binary fraction.
        let Some(close) = day.close.map(|raw| raw.get().trim().trim_matches('"')) else {
            continue;
        };
        if let Ok(price) = Price::parse_decimal(close) {
            prices.push((date, price));
        }
    }
    prices.sort_by_key(|(date, _)| *date);
    prices.dedup_by_key(|(date, _)| *date);
    Ok(prices)
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Found {
    code: String,
    #[serde(default)]
    exchange: String,
    #[serde(default)]
    name: String,
    #[serde(default, rename = "Type")]
    kind: String,
    #[serde(default)]
    currency: String,
    #[serde(default, rename = "ISIN")]
    isin: Option<String>,
}

/// The securities a search found, as `books_app` shows them.
pub fn read_search(body: &[u8]) -> Result<Vec<books_app::api::SymbolFound>, Unreadable> {
    let found: Vec<Found> =
        serde_json::from_slice(body).map_err(|error| Unreadable(error.to_string()))?;
    Ok(found
        .into_iter()
        .map(|found| books_app::api::SymbolFound {
            symbol: if found.exchange.is_empty() {
                found.code.clone()
            } else {
                format!("{}.{}", found.code, found.exchange)
            },
            name: found.name,
            exchange: found.exchange,
            kind: found.kind,
            currency: found.currency,
            isin: found.isin.unwrap_or_default(),
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(month: i8, day: i8) -> Date {
        Date::constant(2026, month, day)
    }

    #[test]
    fn closing_prices_are_read_exactly_and_kept_to_the_days_asked() {
        let body = br#"[
            {"date":"2026-11-19","open":186.1,"high":188,"low":185.5,"close":187.45,"adjusted_close":187.45,"volume":1200},
            {"date":"2026-11-20","open":187.5,"high":189.25,"low":187,"close":188.123456789,"adjusted_close":180.0,"volume":900},
            {"date":"2026-11-23","close":null},
            {"date":"2026-11-24","close":0}
        ]"#;
        let prices = read_prices(body, day(11, 20), day(11, 26)).expect("readable");
        assert_eq!(
            prices,
            [(day(11, 20), Price::parse_decimal("188.123456789").unwrap())]
        );
        assert!(read_prices(b"<html>", day(1, 1), day(12, 31)).is_err());
    }

    #[test]
    fn a_key_in_an_address_is_encoded() {
        assert_eq!(
            prices_url("NWT.US", "a b&c", day(11, 20), day(11, 26)),
            "https://eodhd.com/api/eod/NWT.US?api_token=a%20b%26c&from=2026-11-20&to=2026-11-26&fmt=json&order=a"
        );
    }

    #[test]
    fn a_search_gives_each_symbol_with_its_exchange() {
        let body = br#"[{"Code":"NWT","Exchange":"US","Name":"Northwind Tools","Type":"Common Stock","Country":"USA","Currency":"USD","ISIN":"US0000000001","previousClose":187.45}]"#;
        let found = read_search(body).expect("readable");
        assert_eq!(found[0].symbol, "NWT.US");
        assert_eq!(found[0].currency, "USD");
    }
}
