//! Files of tax rates: a code and a rate on each line, often with a name and the day the rate
//! takes effect, such as a state's published table of its local rates.
//!
//! A file is read through a [`TaxRateLayout`], proposed from the file the first time, as a
//! statement's CSV layout is, and open to correction in the preview. A rate may be written as a
//! percentage (`10.35`) or as a fraction of one (`0.1035`); the layout says which, proposed from
//! whether every rate in the file is below one. What a line names is not looked up here:
//! matching codes to the book's rates is the application's work.

use books_domain::Date;
use serde::{Deserialize, Serialize};

use crate::statement::DateChoice;
use crate::statement::delimited::{self, blank, named, rows};
use crate::statement::text::{self, DateOrder, DecimalMark, Marks};

/// How many of a file's rows the preview shows as they are written.
const SHOWN_ROWS: usize = 20;

/// How many rows are looked at to propose a layout.
const SAMPLED_ROWS: usize = 200;

/// How a file writes its rates.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Written {
    /// `10.35` is 10.35%.
    Percent,
    /// `0.1035` is 10.35%.
    Fraction,
}

/// How to read a file of tax rates. Columns count from 0.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaxRateLayout {
    /// The text encoding, by its WHATWG label. Empty to work it out from the file.
    pub encoding: String,
    /// What separates the columns: a comma, semicolon, tab or bar.
    pub delimiter: char,
    /// Lines before the first row.
    pub skip: u32,
    /// Whether the first row names the columns.
    pub header: bool,
    pub code: Option<u32>,
    pub name: Option<u32>,
    pub rate: Option<u32>,
    pub written: Written,
    pub decimal: DecimalMark,
    /// The day each rate takes effect, where the file gives one.
    pub from: Option<u32>,
    pub date_order: DateOrder,
}

impl TaxRateLayout {
    /// Whether it says enough to read rates from a file with this many columns.
    pub fn complete(&self, columns: u32) -> bool {
        let fits = |column: Option<u32>| column.is_none_or(|column| column < columns);
        self.code.is_some()
            && self.rate.is_some()
            && fits(self.code)
            && fits(self.name)
            && fits(self.rate)
            && fits(self.from)
            && (self.encoding.trim().is_empty() || text::known_encoding(&self.encoding))
    }

    fn csv(&self) -> delimited::CsvLayout {
        let mut layout = delimited::CsvLayout::empty(self.delimiter);
        layout.encoding = self.encoding.clone();
        layout
    }
}

/// One rate a file gives.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct TaxRateLine {
    /// The line of the file it is on, counting from 1.
    pub line: u64,
    pub code: String,
    /// Its name, where the file gives one.
    pub name: String,
    /// The rate as exact decimal text, as the file writes it: a percentage or a fraction of
    /// one, as the layout says.
    pub rate: String,
    /// The day it takes effect, where the file gives one.
    pub from: Option<Date>,
}

/// What reading a file of tax rates found.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct TaxRateFile {
    /// The layout given, or the one proposed.
    pub layout: TaxRateLayout,
    /// Whether the layout says where the codes and rates are. Until it does, no lines are read.
    pub complete: bool,
    /// How the dates were read, where the order of day and month was in question.
    pub date_choice: Option<DateChoice>,
    /// The column names from the header row, or nothing when the file has none.
    pub header: Vec<String>,
    /// The first rows, as written.
    pub rows: Vec<Vec<String>>,
    /// How many columns the widest row has.
    pub columns: u32,
    pub lines: Vec<TaxRateLine>,
    /// Lines that could not be read, each with why.
    pub problems: Vec<TaxRateProblem>,
}

/// A line that could not be read.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct TaxRateProblem {
    /// The line of the file it is on, counting from 1.
    pub line: u64,
    /// [`TaxRateProblem::CODE`], [`TaxRateProblem::RATE`] or [`TaxRateProblem::DATE`].
    pub code: &'static str,
    /// What was written where the code, rate or date should be.
    pub text: String,
}

impl TaxRateProblem {
    /// No code.
    pub const CODE: &'static str = "tax.line_code";
    /// No rate that can be read, or one below nought.
    pub const RATE: &'static str = "tax.line_rate";
    /// A date that cannot be read.
    pub const DATE: &'static str = "tax.line_date";
}

const CODE_NAMES: &[&str] = &[
    "code",
    "location code",
    "jurisdiction code",
    "juris code",
    "tax code",
    "local code",
    "fips",
    "geocode",
    "id",
];
const NAME_NAMES: &[&str] = &[
    "name",
    "location",
    "jurisdiction",
    "city",
    "county",
    "place",
    "district",
    "description",
];
const RATE_NAMES: &[&str] = &["rate", "total", "combined", "tax", "percent", "%"];
const DATE_NAMES: &[&str] = &["effective", "from", "start", "date", "begins"];

/// Reads a file of tax rates through `layout`, or through a layout proposed from the file.
pub fn read(bytes: &[u8], layout: Option<&TaxRateLayout>, usual: Option<DateOrder>) -> TaxRateFile {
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
    let mut file = TaxRateFile {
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

/// A rate as written, without a percent sign.
fn rate_text(text: &str) -> String {
    text.trim().trim_end_matches('%').trim().to_owned()
}

fn read_lines(file: &mut TaxRateFile, data: &[(u64, Vec<String>)]) {
    let layout = &file.layout;
    let cell = |row: &[String], column: Option<u32>| -> String {
        column
            .and_then(|column| row.get(column as usize))
            .map(|value| text::tidy(value))
            .unwrap_or_default()
    };
    for (line, row) in data {
        let code = cell(row, layout.code);
        if code.is_empty() {
            file.problems.push(TaxRateProblem {
                line: *line,
                code: TaxRateProblem::CODE,
                text: code,
            });
            continue;
        }
        let written = cell(row, layout.rate);
        let rate = text::decimal(&rate_text(&written), Marks::Known(layout.decimal))
            .filter(|rate| !rate.starts_with('-'));
        let Some(rate) = rate else {
            file.problems.push(TaxRateProblem {
                line: *line,
                code: TaxRateProblem::RATE,
                text: written,
            });
            continue;
        };
        let from = match layout.from {
            None => None,
            Some(_) => {
                let date_text = cell(row, layout.from);
                match text::date(&date_text, layout.date_order) {
                    Some(date) => Some(date),
                    None => {
                        file.problems.push(TaxRateProblem {
                            line: *line,
                            code: TaxRateProblem::DATE,
                            text: date_text,
                        });
                        continue;
                    }
                }
            }
        };
        file.lines.push(TaxRateLine {
            line: *line,
            code,
            name: cell(row, layout.name),
            rate,
            from,
        });
    }
}

/// A layout for a file never seen before, worked out from the file: the columns and rows as a
/// statement's are found, then which column is the rate, which the code and name, and whether
/// a date says when each takes effect.
fn propose(text: &str, usual: Option<DateOrder>) -> (TaxRateLayout, Option<DateChoice>) {
    let (csv, choice) = delimited::propose(text, usual);
    let mut layout = TaxRateLayout {
        encoding: String::new(),
        delimiter: csv.delimiter,
        skip: csv.skip,
        header: csv.header,
        code: None,
        name: None,
        rate: None,
        written: Written::Percent,
        decimal: csv.decimal,
        from: csv.date,
        date_order: csv.date_order,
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
    let values = |at: usize| -> Vec<String> {
        data.iter()
            .filter_map(|row| row.get(at))
            .map(|value| rate_text(value))
            .filter(|value| !value.is_empty())
            .collect()
    };
    // The decimal mark, from the figures that can be read only one way: `0,0725` with a comma,
    // `0.0725` with a full stop.
    let (mut points, mut commas) = (0, 0);
    for value in data.iter().flat_map(|row| row.iter()) {
        let value = rate_text(value);
        let point = text::decimal(&value, Marks::Known(DecimalMark::Point));
        let comma = text::decimal(&value, Marks::Known(DecimalMark::Comma));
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
    let share = |at: usize, fits: &dyn Fn(&str) -> bool| -> f64 {
        let found = values(at);
        if found.is_empty() {
            0.0
        } else {
            found.iter().filter(|value| fits(value)).count() as f64 / found.len() as f64
        }
    };
    let is_figure = |at: usize| share(at, &|value| text::decimal(value, marks).is_some()) >= 0.8;
    let others: Vec<usize> = (0..width)
        .filter(|at| Some(*at as u32) != layout.from)
        .collect();

    // The rate: a figure named as one, else the last figure there is, as a table's total is.
    let figures: Vec<usize> = others.iter().copied().filter(|at| is_figure(*at)).collect();
    let rate = figures
        .iter()
        .copied()
        .rev()
        .find(|at| named(name(*at), RATE_NAMES))
        .or_else(|| figures.last().copied());
    layout.rate = rate.map(|at| at as u32);
    if let Some(at) = rate {
        // Every rate below one reads as a fraction of one.
        let below_one = values(at).iter().all(|value| {
            text::decimal(value, marks).is_some_and(|figure| {
                let whole = figure
                    .trim_start_matches('-')
                    .split('.')
                    .next()
                    .unwrap_or("");
                whole.trim_start_matches('0').is_empty()
            })
        });
        if below_one && !values(at).is_empty() {
            layout.written = Written::Fraction;
        }
    }

    // The code: a column named as one, else the first column; the name: one named as such,
    // else the first text column after the code.
    let code = others
        .iter()
        .copied()
        .filter(|at| Some(*at) != rate)
        .find(|at| named(name(*at), CODE_NAMES))
        .or_else(|| others.iter().copied().find(|at| Some(*at) != rate));
    layout.code = code.map(|at| at as u32);
    let text_column = |at: usize| Some(at) != rate && Some(at) != code && !is_figure(at);
    let name_column = others
        .iter()
        .copied()
        .filter(|at| text_column(*at))
        .find(|at| named(name(*at), NAME_NAMES))
        .or_else(|| others.iter().copied().find(|at| text_column(*at)));
    layout.name = name_column.map(|at| at as u32);

    // A date only where the column is named as one, so that a code of digits is never read
    // as a day.
    if let Some(at) = layout.from
        && !names.is_empty()
        && !named(name(at as usize), DATE_NAMES)
    {
        layout.from = None;
    }
    if let Some(at) = layout.from {
        let dates: Vec<String> = data
            .iter()
            .filter_map(|row| row.get(at as usize))
            .filter(|value| !value.is_empty())
            .cloned()
            .collect();
        let dates: Vec<&str> = dates.iter().map(String::as_str).collect();
        if let Some((order, _)) = text::date_order(&dates, usual) {
            layout.date_order = order;
        }
    }
    (layout, choice)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_table_of_local_rates_is_read_by_its_named_columns() {
        let file = "Location,Location Code,Local Rate,State Rate,Combined Rate,Effective Date\n\
                    Seattle (made up),1726,3.85,6.5,10.35,04/01/2027\n\
                    Tacoma (made up),2717,3.8,6.5,10.3,04/01/2027\n";
        // Written the American way, month first, as the person who reads it writes dates.
        let read = read(file.as_bytes(), None, Some(DateOrder::Mdy));
        assert!(read.complete, "{:?}", read.layout);
        assert_eq!(read.layout.code, Some(1));
        assert_eq!(read.layout.name, Some(0));
        assert_eq!(read.layout.written, Written::Percent);
        assert_eq!(read.layout.from, Some(5));
        let lines: Vec<(&str, &str, &str)> = read
            .lines
            .iter()
            .map(|line| (line.code.as_str(), line.name.as_str(), line.rate.as_str()))
            .collect();
        assert_eq!(
            lines,
            [
                ("1726", "Seattle (made up)", "10.35"),
                ("2717", "Tacoma (made up)", "10.3")
            ]
        );
        assert_eq!(read.lines[0].from, Some(Date::constant(2027, 4, 1)));
    }

    #[test]
    fn rates_written_as_fractions_of_one_are_told_apart() {
        let file = "code;name;rate\nA1;Alpha (made up);0,0725\nB2;Beta (made up);0,0875\n";
        let read = read(file.as_bytes(), None, None);
        assert!(read.complete, "{:?}", read.layout);
        assert_eq!(read.layout.written, Written::Fraction);
        assert_eq!(read.layout.decimal, DecimalMark::Comma);
        assert_eq!(read.lines[1].rate, "0.0875");
        assert_eq!(read.lines[1].from, None);
    }

    #[test]
    fn a_line_without_a_code_or_rate_is_set_aside_with_why() {
        let layout = TaxRateLayout {
            encoding: String::new(),
            delimiter: ',',
            skip: 0,
            header: false,
            code: Some(0),
            name: None,
            rate: Some(1),
            written: Written::Percent,
            decimal: DecimalMark::Point,
            from: None,
            date_order: DateOrder::Ymd,
        };
        let read = read(b"A,5\n,6\nB,x\nC,-1\n", Some(&layout), None);
        assert_eq!(read.lines.len(), 1);
        let problems: Vec<&str> = read.problems.iter().map(|problem| problem.code).collect();
        assert_eq!(
            problems,
            [
                TaxRateProblem::CODE,
                TaxRateProblem::RATE,
                TaxRateProblem::RATE
            ]
        );
    }
}
