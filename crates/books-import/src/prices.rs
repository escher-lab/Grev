//! Files of prices: a date and a price on each line, and often what is priced and in what.
//!
//! A file of one security's prices, as a broker or a quote site exports it, names neither the
//! security nor the currency: whoever imports it says which. A file of many securities'
//! prices names each on its line, by its symbol or an identifier such as its ISIN. Either way
//! the file is read through a [`PriceLayout`], proposed from the file the first time, as a
//! statement's CSV layout is, and open to correction in the preview.
//!
//! What a line names is not looked up here: matching symbols to the book's securities is the
//! application's work. Figures come out as exact decimal text.

use books_domain::Date;
use serde::{Deserialize, Serialize};

use crate::statement::DateChoice;
use crate::statement::delimited::{self, blank, named, rows};
use crate::statement::text::{self, DateOrder, DecimalMark, Marks};

/// How many of a file's rows the preview shows as they are written.
const SHOWN_ROWS: usize = 20;

/// How many rows are looked at to propose a layout.
const SAMPLED_ROWS: usize = 200;

/// How to read a file of prices. Columns count from 0.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PriceLayout {
    /// The text encoding, by its WHATWG label. Empty to work it out from the file.
    pub encoding: String,
    /// What separates the columns: a comma, semicolon, tab or bar.
    pub delimiter: char,
    /// Lines before the first row.
    pub skip: u32,
    /// Whether the first row names the columns.
    pub header: bool,
    pub date: Option<u32>,
    pub date_order: DateOrder,
    pub price: Option<u32>,
    pub decimal: DecimalMark,
    /// What each line prices, by symbol or identifier, where the file says.
    pub symbol: Option<u32>,
    /// What each price is in, by currency code, where the file says.
    pub currency: Option<u32>,
}

impl PriceLayout {
    /// Whether it says enough to read prices from a file with this many columns.
    pub fn complete(&self, columns: u32) -> bool {
        let fits = |column: Option<u32>| column.is_none_or(|column| column < columns);
        self.date.is_some()
            && self.price.is_some()
            && fits(self.date)
            && fits(self.price)
            && fits(self.symbol)
            && fits(self.currency)
            && (self.encoding.trim().is_empty() || text::known_encoding(&self.encoding))
    }

    fn csv(&self) -> delimited::CsvLayout {
        let mut layout = delimited::CsvLayout::empty(self.delimiter);
        layout.encoding = self.encoding.clone();
        layout
    }
}

/// One price a file gives.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct PriceLine {
    /// The line of the file it is on, counting from 1.
    pub line: u64,
    pub date: Date,
    /// The price as exact decimal text, such as `187.45`.
    pub price: String,
    /// What it prices, as the file writes it. Empty where the file does not say.
    pub symbol: String,
    /// What it is in, as the file writes it. Empty where the file does not say.
    pub currency: String,
}

/// What reading a file of prices found.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct PriceFile {
    /// The layout given, or the one proposed.
    pub layout: PriceLayout,
    /// Whether the layout says where the dates and prices are. Until it does, no lines are
    /// read.
    pub complete: bool,
    /// How the dates were read, where the order of day and month was in question.
    pub date_choice: Option<DateChoice>,
    /// The column names from the header row, or nothing when the file has none.
    pub header: Vec<String>,
    /// The first rows, as written.
    pub rows: Vec<Vec<String>>,
    /// How many columns the widest row has.
    pub columns: u32,
    pub lines: Vec<PriceLine>,
    /// Lines that could not be read, each with why.
    pub problems: Vec<PriceProblem>,
}

/// A line that could not be read.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct PriceProblem {
    /// The line of the file it is on, counting from 1.
    pub line: u64,
    /// [`PriceProblem::DATE`] or [`PriceProblem::PRICE`].
    pub code: &'static str,
    /// What was written where the date or price should be.
    pub text: String,
}

impl PriceProblem {
    /// No date that can be read.
    pub const DATE: &'static str = "prices.line_date";
    /// No price that can be read, or one not above nought.
    pub const PRICE: &'static str = "prices.line_price";
}

const PRICE_NAMES: &[&str] = &[
    "close", "closing", "price", "last", "nav", "rate", "value", "kurs", "cours", "clôture",
    "cierre", "precio", "koers", "prijs", "prezzo", "chiusura",
];
/// Names of figures that are not the price as traded: an adjusted close, a volume, a change.
const NOT_PRICE_NAMES: &[&str] = &[
    "adj", "adjusted", "volume", "change", "open", "high", "low", "bid", "ask", "chg", "%",
];
const SYMBOL_NAMES: &[&str] = &[
    "symbol",
    "ticker",
    "code",
    "isin",
    "cusip",
    "security",
    "instrument",
    "commodity",
    "stock",
    "fund",
    "wkn",
    "name",
    "wertpapier",
    "valeur",
];
const CURRENCY_NAMES: &[&str] = &[
    "currency", "ccy", "curr", "cur", "währung", "devise", "moneda", "divisa", "valuta",
];

/// Reads a file of prices through `layout`, or through a layout proposed from the file.
pub fn read(bytes: &[u8], layout: Option<&PriceLayout>, usual: Option<DateOrder>) -> PriceFile {
    let (layout, date_choice) = match layout {
        Some(layout) => (layout.clone(), None),
        None => propose(&text::decode(bytes, None), usual),
    };
    let text = layout.csv().decode(bytes);
    let delimiter = layout.csv().delimiter_byte();
    let mut all = rows(&text, delimiter, layout.skip, None);
    let header = if layout.header && !all.is_empty() {
        all.remove(0).1
    } else {
        Vec::new()
    };
    let data: Vec<(u64, Vec<String>)> = all.into_iter().filter(|(_, row)| !blank(row)).collect();
    let widest = data
        .iter()
        .map(|(_, row)| row.len())
        .chain([header.len()])
        .max()
        .unwrap_or(0);
    let columns = u32::try_from(widest).unwrap_or(u32::MAX);
    let complete = layout.complete(columns);
    let mut file = PriceFile {
        complete,
        date_choice,
        header,
        rows: data
            .iter()
            .take(SHOWN_ROWS)
            .map(|(_, row)| row.clone())
            .collect(),
        columns,
        lines: Vec::new(),
        problems: Vec::new(),
        layout,
    };
    if complete {
        read_lines(&mut file, &data);
    }
    file
}

fn read_lines(file: &mut PriceFile, data: &[(u64, Vec<String>)]) {
    let layout = &file.layout;
    let cell = |row: &[String], column: Option<u32>| -> String {
        column
            .and_then(|column| row.get(column as usize))
            .map(|value| text::tidy(value))
            .unwrap_or_default()
    };
    for (line, row) in data {
        let date_text = cell(row, layout.date);
        let Some(date) = text::date(&date_text, layout.date_order) else {
            file.problems.push(PriceProblem {
                line: *line,
                code: PriceProblem::DATE,
                text: date_text,
            });
            continue;
        };
        let price_text = cell(row, layout.price);
        let price = text::decimal(&price_text, Marks::Known(layout.decimal))
            .filter(|price| !price.starts_with('-') && !text::is_zero(price));
        let Some(price) = price else {
            file.problems.push(PriceProblem {
                line: *line,
                code: PriceProblem::PRICE,
                text: price_text,
            });
            continue;
        };
        file.lines.push(PriceLine {
            line: *line,
            date,
            price,
            symbol: cell(row, layout.symbol),
            currency: cell(row, layout.currency).to_uppercase(),
        });
    }
}

/// A layout for a file never seen before, worked out from the file: the columns, rows and
/// date as a statement's are found, then which column is the price, and which, if any, say
/// what is priced and in what.
fn propose(text: &str, usual: Option<DateOrder>) -> (PriceLayout, Option<DateChoice>) {
    let (csv, choice) = delimited::propose(text, usual);
    let mut layout = PriceLayout {
        encoding: String::new(),
        delimiter: csv.delimiter,
        skip: csv.skip,
        header: csv.header,
        date: csv.date,
        date_order: csv.date_order,
        price: None,
        decimal: csv.decimal,
        symbol: None,
        currency: None,
    };
    let sample = rows(text, csv.delimiter_byte(), csv.skip, Some(SAMPLED_ROWS + 1));
    let Some((_, first)) = sample.first() else {
        return (layout, choice);
    };
    let names: Vec<String> = if layout.header {
        first
            .iter()
            .map(|name| text::tidy(name).to_lowercase())
            .collect()
    } else {
        Vec::new()
    };
    let data: Vec<&Vec<String>> = sample
        .iter()
        .skip(usize::from(layout.header))
        .map(|(_, row)| row)
        .filter(|row| !blank(row))
        .collect();
    let width = data.iter().map(|row| row.len()).max().unwrap_or(0);
    let name = |at: usize| names.get(at).map_or("", String::as_str);
    let share = |at: usize, fits: &dyn Fn(&str) -> bool| -> f64 {
        let values: Vec<&String> = data
            .iter()
            .filter_map(|row| row.get(at))
            .filter(|value| !value.is_empty())
            .collect();
        if values.is_empty() {
            0.0
        } else {
            values.iter().filter(|value| fits(value)).count() as f64 / values.len() as f64
        }
    };
    // The decimal mark, from the figures that can be read only one way: `187,45` with a comma,
    // `187.45` with a full stop. A figure such as `1,234` could be either, and decides nothing.
    let (mut points, mut commas) = (0, 0);
    for value in data.iter().flat_map(|row| row.iter()) {
        let point = text::decimal(value, Marks::Known(DecimalMark::Point));
        let comma = text::decimal(value, Marks::Known(DecimalMark::Comma));
        match (point, comma) {
            (Some(_), None) => points += 1,
            (None, Some(_)) => commas += 1,
            _ => {}
        }
    }
    if points != commas {
        layout.decimal = if commas > points {
            DecimalMark::Comma
        } else {
            DecimalMark::Point
        };
    }
    let marks = Marks::Known(layout.decimal);
    // Most of a column's values are figures: a line or two that cannot be read does not stop
    // it being the price.
    let is_figure = |at: usize| share(at, &|value| text::decimal(value, marks).is_some()) >= 0.6;
    let is_date = |at: usize| {
        DateOrder::ALL
            .iter()
            .any(|order| share(at, &|value| text::date(value, *order).is_some()) >= 0.6)
    };
    let others: Vec<usize> = (0..width)
        .filter(|at| Some(*at as u32) != layout.date)
        .collect();

    // The price: a figure named as one, not an adjusted close or a volume; else the only
    // figure there is.
    let figures: Vec<usize> = others
        .iter()
        .copied()
        .filter(|at| is_figure(*at) && !is_date(*at))
        .collect();
    let price = figures
        .iter()
        .copied()
        .find(|at| named(name(*at), PRICE_NAMES) && !named(name(*at), NOT_PRICE_NAMES))
        .or_else(|| (figures.len() == 1).then(|| figures[0]));
    layout.price = price.map(|at| at as u32);

    // A currency: a column named as one, or of three letters throughout.
    let is_code = |value: &str| value.len() == 3 && value.bytes().all(|b| b.is_ascii_alphabetic());
    let text_columns: Vec<usize> = others
        .iter()
        .copied()
        .filter(|at| Some(*at) != price && !is_figure(*at) && !is_date(*at))
        .collect();
    let currency = text_columns
        .iter()
        .copied()
        .find(|at| named(name(*at), CURRENCY_NAMES) && share(*at, &is_code) >= 0.8)
        .or_else(|| {
            text_columns
                .iter()
                .copied()
                .find(|at| !named(name(*at), SYMBOL_NAMES) && share(*at, &is_code) >= 0.95)
        });
    layout.currency = currency.map(|at| at as u32);

    // What is priced: a column named as a symbol, or the first other text column.
    let symbol = text_columns
        .iter()
        .copied()
        .filter(|at| Some(*at) != currency)
        .find(|at| named(name(*at), SYMBOL_NAMES))
        .or_else(|| {
            text_columns
                .iter()
                .copied()
                .find(|at| Some(*at) != currency && share(*at, &|value| !value.is_empty()) > 0.0)
        });
    layout.symbol = symbol.map(|at| at as u32);

    let dates: Vec<&str> = layout
        .date
        .map(|at| {
            data.iter()
                .filter_map(|row| row.get(at as usize))
                .map(String::as_str)
                .filter(|value| !value.is_empty())
                .collect()
        })
        .unwrap_or_default();
    let choice = choice.or_else(|| {
        text::date_order(&dates, usual).map(|(order, certain)| DateChoice { order, certain })
    });
    if let Some(choice) = choice {
        layout.date_order = choice.order;
    }
    (layout, choice)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(year: i16, month: i8, day: i8) -> Date {
        Date::constant(year, month, day)
    }

    #[test]
    fn a_quote_site_s_export_of_one_security_is_read_from_its_close() {
        let file = "Date,Open,High,Low,Close,Adj Close,Volume\n\
                    2026-11-02,186.10,188.00,185.50,187.45,186.90,120000\n\
                    2026-11-03,187.45,190.20,187.00,190.10,189.55,98000\n";
        let read = read(file.as_bytes(), None, None);
        assert!(read.complete);
        assert_eq!(
            read.layout.price,
            Some(4),
            "the close, not the adjusted close"
        );
        assert_eq!(read.layout.symbol, None);
        assert_eq!(read.layout.currency, None);
        let prices: Vec<(Date, &str)> = read
            .lines
            .iter()
            .map(|line| (line.date, line.price.as_str()))
            .collect();
        assert_eq!(
            prices,
            [(day(2026, 11, 2), "187.45"), (day(2026, 11, 3), "190.1")]
        );
    }

    #[test]
    fn a_file_of_many_securities_names_each_and_its_currency() {
        let file = "Symbol;Datum;Kurs;Währung\n\
                    NWT;02.11.2026;187,45;USD\n\
                    FJIX;02.11.2026;23,05;EUR\n\
                    NWT;03.11.2026;x;USD\n";
        let read = read(file.as_bytes(), None, None);
        assert!(read.complete, "{:?}", read.layout);
        assert_eq!(read.layout.delimiter, ';');
        assert_eq!(read.layout.decimal, DecimalMark::Comma);
        assert_eq!(read.layout.date_order, DateOrder::Dmy);
        assert_eq!(
            (read.layout.symbol, read.layout.price, read.layout.currency),
            (Some(0), Some(2), Some(3))
        );
        let lines: Vec<(&str, &str, &str)> = read
            .lines
            .iter()
            .map(|line| {
                (
                    line.symbol.as_str(),
                    line.price.as_str(),
                    line.currency.as_str(),
                )
            })
            .collect();
        assert_eq!(lines, [("NWT", "187.45", "USD"), ("FJIX", "23.05", "EUR")]);
        assert_eq!(
            read.problems,
            [PriceProblem {
                line: 4,
                code: PriceProblem::PRICE,
                text: "x".to_owned(),
            }]
        );
    }

    #[test]
    fn a_layout_without_a_price_column_reads_no_lines_until_one_is_chosen() {
        let file = "When,Note\n2026-11-02,steady\n";
        let read = read(file.as_bytes(), None, None);
        assert!(!read.complete);
        assert!(read.lines.is_empty());
        assert_eq!(read.rows.len(), 1);
    }

    #[test]
    fn a_price_of_nought_or_below_is_a_problem_not_a_price() {
        let layout = PriceLayout {
            encoding: String::new(),
            delimiter: ',',
            skip: 0,
            header: false,
            date: Some(0),
            date_order: DateOrder::Ymd,
            price: Some(1),
            decimal: DecimalMark::Point,
            symbol: None,
            currency: None,
        };
        let read = read(
            b"2026-11-02,0\n2026-11-03,-5\n2026-11-04,5\n",
            Some(&layout),
            None,
        );
        assert_eq!(read.lines.len(), 1);
        assert_eq!(read.problems.len(), 2);
    }
}
