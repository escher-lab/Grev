//! The European Central Bank's euro reference rates.
//!
//! The bank publishes, on each working day around 16:00 Central European Time, what one euro
//! is worth in some thirty currencies. It offers three files, none needing a key: the latest
//! day's rates, the last 90 days', and the whole history since 4 January 1999, zipped. The
//! smallest that covers the days wanted is asked for. Its terms ask that it be named as the
//! source wherever its rates are shown.

use std::io::{Cursor, Read};

use books_domain::{Date, Price};
use jiff::ToSpan;
use quick_xml::events::{BytesStart, Event};
use quick_xml::{Reader, XmlVersion};

/// The latest day's rates.
pub const DAILY: &str = "https://www.ecb.europa.eu/stats/eurofxref/eurofxref-daily.xml";
/// The last 90 days' rates.
pub const NINETY_DAYS: &str = "https://www.ecb.europa.eu/stats/eurofxref/eurofxref-hist-90d.xml";
/// Every day's rates since 1999, as a CSV file in a zip archive.
pub const HISTORY: &str = "https://www.ecb.europa.eu/stats/eurofxref/eurofxref-hist.zip";

/// One day's rates: what one euro was worth in each currency, by its code.
pub type Day = (Date, Vec<(String, Price)>);

/// The file that covers the days from `from` to `today`: the latest day's, where only the last
/// working days are wanted; the last 90 days', within those; else the whole history.
pub fn file_for(from: Date, today: Date) -> &'static str {
    let back = |days: i64| today.checked_sub(days.days()).unwrap_or(today);
    if from >= back(3) {
        DAILY
    } else if from >= back(85) {
        NINETY_DAYS
    } else {
        HISTORY
    }
}

/// Why a file could not be read.
#[derive(Clone, PartialEq, Eq, Debug, thiserror::Error)]
#[error("the European Central Bank's file could not be read: {0}")]
pub struct Unreadable(pub String);

/// The rates in the latest day's file or the 90 days' file: each `Cube` with a `time` starts a
/// day, and each with a `currency` and a `rate` gives one rate.
pub fn read_xml(body: &[u8]) -> Result<Vec<Day>, Unreadable> {
    let mut reader = Reader::from_reader(body);
    reader.config_mut().expand_empty_elements = true;
    let mut buffer = Vec::new();
    let mut days: Vec<Day> = Vec::new();
    loop {
        let event = reader.read_event_into(&mut buffer).map_err(|error| {
            Unreadable(format!("near byte {}: {error}", reader.buffer_position()))
        })?;
        match event {
            Event::Start(start) if local_name(&start) == "Cube" => {
                if let Some(time) = attribute(&start, "time") {
                    let date: Date = time
                        .parse()
                        .map_err(|_| Unreadable(format!("`{time}` is not a day")))?;
                    days.push((date, Vec::new()));
                } else if let (Some(currency), Some(rate)) =
                    (attribute(&start, "currency"), attribute(&start, "rate"))
                {
                    let rate = Price::parse_decimal(rate.trim())
                        .map_err(|_| Unreadable(format!("`{rate}` is not a rate")))?;
                    match days.last_mut() {
                        Some((_, rates)) => rates.push((currency, rate)),
                        None => return Err(Unreadable("a rate comes before its day".to_owned())),
                    }
                }
            }
            Event::Eof => break,
            _ => {}
        }
        buffer.clear();
    }
    if days.is_empty() {
        return Err(Unreadable("it holds no day's rates".to_owned()));
    }
    Ok(days)
}

/// The rates in the history: a zip archive holding one CSV file, a day to a line, with a
/// column for each currency and `N/A` where the bank gave no rate.
pub fn read_history(body: &[u8]) -> Result<Vec<Day>, Unreadable> {
    let mut archive = zip::ZipArchive::new(Cursor::new(body))
        .map_err(|error| Unreadable(format!("the archive: {error}")))?;
    let mut text = String::new();
    archive
        .by_index(0)
        .map_err(|error| Unreadable(format!("the archive: {error}")))?
        .read_to_string(&mut text)
        .map_err(|error| Unreadable(format!("the archive's file: {error}")))?;
    read_csv(&text)
}

/// The rates in the history's CSV file.
pub fn read_csv(text: &str) -> Result<Vec<Day>, Unreadable> {
    let mut lines = text.lines().filter(|line| !line.trim().is_empty());
    let header = lines
        .next()
        .ok_or_else(|| Unreadable("the history is empty".to_owned()))?;
    let codes: Vec<&str> = header.split(',').map(str::trim).collect();
    if codes
        .first()
        .map(|first| first.eq_ignore_ascii_case("date"))
        != Some(true)
    {
        return Err(Unreadable(
            "the history's first column is not the date".to_owned(),
        ));
    }
    let mut days = Vec::new();
    for line in lines {
        let mut cells = line.split(',').map(str::trim);
        let date_text = cells.next().unwrap_or_default();
        let date: Date = date_text
            .parse()
            .map_err(|_| Unreadable(format!("`{date_text}` is not a day")))?;
        let mut rates = Vec::new();
        for (code, cell) in codes.iter().skip(1).zip(cells) {
            if code.is_empty() || cell.is_empty() || cell.eq_ignore_ascii_case("N/A") {
                continue;
            }
            let rate = Price::parse_decimal(cell)
                .map_err(|_| Unreadable(format!("`{cell}` is not a rate")))?;
            rates.push(((*code).to_owned(), rate));
        }
        days.push((date, rates));
    }
    Ok(days)
}

fn local_name(start: &BytesStart<'_>) -> String {
    start.local_name().as_ref().to_owned()
}

fn attribute(start: &BytesStart<'_>, name: &str) -> Option<String> {
    start
        .attributes()
        .flatten()
        .find(|attribute| attribute.key.as_ref() == name)
        .and_then(|attribute| {
            attribute
                .normalized_value(XmlVersion::Implicit1_0)
                .ok()
                .map(|value| value.into_owned())
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(month: i8, day: i8) -> Date {
        Date::constant(2026, month, day)
    }

    #[test]
    fn the_smallest_file_that_covers_the_days_is_asked_for() {
        let today = day(11, 26);
        assert_eq!(file_for(day(11, 25), today), DAILY);
        assert_eq!(file_for(day(10, 1), today), NINETY_DAYS);
        assert_eq!(file_for(Date::constant(2020, 1, 1), today), HISTORY);
    }

    #[test]
    fn a_day_s_file_gives_each_currency_s_rate() {
        let xml = br#"<?xml version="1.0" encoding="UTF-8"?>
<gesmes:Envelope xmlns:gesmes="http://www.gesmes.org/xml/2002-08-01" xmlns="http://www.ecb.int/vocabulary/2002-08-01/eurofxref">
  <gesmes:subject>Reference rates</gesmes:subject>
  <Cube>
    <Cube time="2026-11-25">
      <Cube currency="USD" rate="1.0823"/>
      <Cube currency="GBP" rate="0.8712"/>
    </Cube>
  </Cube>
</gesmes:Envelope>"#;
        let days = read_xml(xml).expect("readable");
        assert_eq!(days.len(), 1);
        assert_eq!(days[0].0, day(11, 25));
        assert_eq!(
            days[0].1,
            [
                ("USD".to_owned(), Price::parse_decimal("1.0823").unwrap()),
                ("GBP".to_owned(), Price::parse_decimal("0.8712").unwrap()),
            ]
        );
    }

    #[test]
    fn the_history_skips_what_the_bank_did_not_give() {
        let csv = "Date,USD,JPY,CYP,\n2026-11-25,1.0823,162.1,N/A,\n2026-11-24,1.0810,161.9,N/A,\n";
        let days = read_csv(csv).expect("readable");
        assert_eq!(days.len(), 2);
        assert_eq!(days[1].0, day(11, 24));
        assert_eq!(days[1].1.len(), 2);
        assert!(read_csv("Currency,USD\n").is_err());
    }
}
