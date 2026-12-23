//! Delimited text, which banks call CSV.
//!
//! Every bank lays its file out differently, so a CSV file is read through a [`CsvLayout`]
//! that says which column holds what. For a file whose layout is not known, one is
//! proposed from the file itself, for the person to check and correct in the preview.

use csv::{ReaderBuilder, Trim};
use serde::{Deserialize, Serialize};

use super::text::{self, DateOrder, DecimalMark, Marks};
use super::{
    Balance, CsvReading, DateChoice, Format, LineProblem, Note, ReadOptions, Statement,
    StatementLine,
};

/// The version of the layout description this reader writes and reads.
pub const LAYOUT_VERSION: u32 = 1;

/// How many of a file's rows the preview shows as they are written.
const SHOWN_ROWS: usize = 20;

/// How many rows are looked at to propose a layout.
const SAMPLED_ROWS: usize = 200;

/// How to read one bank's CSV files.
///
/// Stored with the book as JSON, in this form, which is also the form a pack of known
/// banks' layouts would ship in. Columns count from 0.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CsvLayout {
    pub version: u32,
    /// The text encoding, by its WHATWG label, such as `windows-1252`. Empty to work it
    /// out from the file.
    pub encoding: String,
    /// What separates the columns: a comma, semicolon, tab or bar.
    pub delimiter: char,
    /// Lines before the first row, such as a bank's own title and account lines.
    pub skip: u32,
    /// Whether the first row names the columns.
    pub header: bool,
    pub date: Option<u32>,
    pub date_order: DateOrder,
    pub amount: AmountColumns,
    pub decimal: DecimalMark,
    /// Whether charges are written as positive figures and money in as negative ones, as
    /// some card issuers do. The book counts money in as positive.
    pub negate: bool,
    /// Columns whose text, joined, says who was paid or who paid.
    pub payee: Vec<u32>,
    /// Columns whose text, joined, is the memo.
    pub memo: Vec<u32>,
    /// A cheque or other number.
    pub number: Option<u32>,
    /// The bank's own id for each line, if it gives one.
    pub reference: Option<u32>,
    /// The account's balance after each line.
    pub balance: Option<u32>,
}

/// Where a CSV file keeps its amounts.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum AmountColumns {
    /// Not yet known.
    Missing,
    /// One column, negative for money out.
    Signed { column: u32 },
    /// Money in and money out each in a column of their own.
    InOut { money_in: u32, money_out: u32 },
    /// One column of sizes, and another that says which way each went: the values listed
    /// in `out`, such as `D` or `Debit`, mean money out, and anything else money in.
    Marked {
        column: u32,
        marker: u32,
        out: Vec<String>,
    },
}

impl CsvLayout {
    /// A layout that reads nothing yet.
    pub fn empty(delimiter: char) -> Self {
        CsvLayout {
            version: LAYOUT_VERSION,
            encoding: String::new(),
            delimiter,
            skip: 0,
            header: true,
            date: None,
            date_order: DateOrder::Ymd,
            amount: AmountColumns::Missing,
            decimal: DecimalMark::Point,
            negate: false,
            payee: Vec::new(),
            memo: Vec::new(),
            number: None,
            reference: None,
            balance: None,
        }
    }

    /// Whether it says enough to read lines from a file with this many columns: where the
    /// date is, and where the amount is.
    pub fn complete(&self, columns: u32) -> bool {
        let fits = |column: u32| column < columns;
        let amount = match &self.amount {
            AmountColumns::Missing => false,
            AmountColumns::Signed { column } => fits(*column),
            AmountColumns::InOut {
                money_in,
                money_out,
            } => fits(*money_in) && fits(*money_out),
            AmountColumns::Marked { column, marker, .. } => fits(*column) && fits(*marker),
        };
        let encoding = self.encoding.trim().is_empty() || text::known_encoding(&self.encoding);
        self.date.is_some_and(fits) && amount && encoding
    }

    pub(crate) fn delimiter_byte(&self) -> u8 {
        u8::try_from(self.delimiter)
            .ok()
            .filter(u8::is_ascii)
            .unwrap_or(b',')
    }

    pub(crate) fn decode(&self, bytes: &[u8]) -> String {
        let label = (!self.encoding.trim().is_empty()).then_some(self.encoding.as_str());
        text::decode(bytes, label)
    }
}

/// A file's rows as written, for the preview to show beside the layout.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct CsvTable {
    /// The column names from the header row, or nothing when the file has none.
    pub header: Vec<String>,
    /// The first rows.
    pub rows: Vec<Vec<String>>,
    /// How many columns the widest row has.
    pub columns: u32,
    /// How many rows the file holds, the header aside.
    pub total: u32,
}

/// The names of a file's columns in a form that recognises the same bank's next file: in
/// lower case, with single spaces, joined.
pub(crate) fn signature(cells: &[String]) -> String {
    cells
        .iter()
        .map(|cell| text::tidy(cell).to_lowercase())
        .collect::<Vec<_>>()
        .join("\u{1f}")
}

/// The header of a file as `layout` reads it, in the form [`signature`] gives. `None` for a
/// layout without a header row, or a file with no rows.
pub fn header(bytes: &[u8], layout: &CsvLayout) -> Option<String> {
    if !layout.header {
        return None;
    }
    let text = layout.decode(bytes);
    let first = rows(&text, layout.delimiter_byte(), layout.skip, Some(1))
        .into_iter()
        .next()?;
    Some(signature(&first.1))
}

/// The rows after the first `skip` lines, each with the line it starts on, counting from 1.
pub(crate) fn rows(
    text: &str,
    delimiter: u8,
    skip: u32,
    limit: Option<usize>,
) -> Vec<(u64, Vec<String>)> {
    let mut offset = 0;
    for _ in 0..skip {
        match text[offset..].find('\n') {
            Some(end) => offset += end + 1,
            None => {
                offset = text.len();
                break;
            }
        }
    }
    let body = &text[offset..];
    let mut reader = ReaderBuilder::new()
        .delimiter(delimiter)
        .has_headers(false)
        .flexible(true)
        .trim(Trim::All)
        .from_reader(body.as_bytes());
    let mut found = Vec::new();
    // The reader passes over blank lines without counting them, so the line a row starts
    // on is counted here from where it starts.
    let mut counted_to = 0;
    let mut line = u64::from(skip) + 1;
    for record in reader.records() {
        if limit.is_some_and(|limit| found.len() >= limit) {
            break;
        }
        let Ok(record) = record else {
            continue;
        };
        // The reader places a row at the blank lines before it, if any.
        let mut start = record
            .position()
            .and_then(|position| usize::try_from(position.byte()).ok())
            .unwrap_or(counted_to)
            .min(body.len());
        while matches!(body.as_bytes().get(start), Some(b'\n' | b'\r')) {
            start += 1;
        }
        if start >= counted_to {
            line += body.as_bytes()[counted_to..start]
                .iter()
                .filter(|byte| **byte == b'\n')
                .count() as u64;
            counted_to = start;
        }
        found.push((line, record.iter().map(str::to_owned).collect()));
    }
    found
}

pub(crate) fn blank(cells: &[String]) -> bool {
    cells.iter().all(|cell| cell.is_empty())
}

pub(super) fn read(bytes: &[u8], options: &ReadOptions) -> Statement {
    let mut statement = Statement::new(Format::Csv);
    let layout = match &options.layout {
        Some(layout) => layout.clone(),
        None => {
            let (layout, choice) = propose(&text::decode(bytes, None), options.usual_date_order);
            statement.date_order = choice;
            layout
        }
    };
    let text = layout.decode(bytes);
    let mut all = rows(&text, layout.delimiter_byte(), layout.skip, None);
    let header = if layout.header && !all.is_empty() {
        all.remove(0).1
    } else {
        Vec::new()
    };
    let data: Vec<Vec<String>> = all
        .into_iter()
        .map(|(_, cells)| cells)
        .filter(|cells| !blank(cells))
        .collect();
    let widest = data
        .iter()
        .map(Vec::len)
        .chain([header.len()])
        .max()
        .unwrap_or(0);
    let columns = u32::try_from(widest).unwrap_or(u32::MAX);
    let table = CsvTable {
        header,
        rows: data.iter().take(SHOWN_ROWS).cloned().collect(),
        columns,
        total: u32::try_from(data.len()).unwrap_or(u32::MAX),
    };
    let complete = layout.complete(columns);
    if complete {
        lines(&mut statement, &layout, &data);
    }
    statement.csv = Some(CsvReading {
        layout,
        complete,
        table,
    });
    statement.finish();
    statement
}

/// Reads every row through a complete layout.
fn lines(statement: &mut Statement, layout: &CsvLayout, data: &[Vec<String>]) {
    let marks = Marks::Known(layout.decimal);
    let cell = |row: &[String], column: Option<u32>| -> String {
        column
            .and_then(|column| row.get(column as usize))
            .cloned()
            .unwrap_or_default()
    };
    let joined = |row: &[String], columns: &[u32]| -> String {
        let parts: Vec<String> = columns
            .iter()
            .map(|column| cell(row, Some(*column)))
            .filter(|part| !part.is_empty())
            .collect();
        text::tidy(&parts.join(" "))
    };

    let mut balances: Vec<Option<String>> = Vec::new();
    let mut zero = 0;
    for (index, row) in data.iter().enumerate() {
        let entry = u32::try_from(index + 1).unwrap_or(u32::MAX);
        let written = cell(row, layout.date);
        let Some(date) = text::date(&written, layout.date_order) else {
            statement.problems.push(LineProblem::date(entry, &written));
            continue;
        };
        let amount: Result<String, String> = match &layout.amount {
            AmountColumns::Missing => Err(String::new()),
            AmountColumns::Signed { column } => {
                let written = cell(row, Some(*column));
                text::decimal(&written, marks).ok_or(written)
            }
            AmountColumns::InOut {
                money_in,
                money_out,
            } => {
                // Each column holds a size; an empty cell is nothing.
                let size = |column: u32| -> Option<String> {
                    let written = cell(row, Some(column));
                    if written.is_empty() {
                        return Some("0".to_owned());
                    }
                    text::decimal(&written, marks)
                        .map(|value| value.trim_start_matches('-').to_owned())
                };
                match (size(*money_in), size(*money_out)) {
                    (Some(money_in), Some(money_out)) => text::subtract(&money_in, &money_out)
                        .ok_or_else(|| amount_text(row, layout)),
                    _ => Err(amount_text(row, layout)),
                }
            }
            AmountColumns::Marked {
                column,
                marker,
                out,
            } => {
                let written = cell(row, Some(*column));
                match text::decimal(&written, marks) {
                    Some(value) => {
                        let size = value.trim_start_matches('-').to_owned();
                        let mark = cell(row, Some(*marker));
                        let goes_out = out
                            .iter()
                            .any(|value| value.trim().eq_ignore_ascii_case(mark.trim()));
                        Ok(if goes_out { text::negate(&size) } else { size })
                    }
                    None => Err(written),
                }
            }
        };
        let amount = match amount {
            Ok(amount) => amount,
            Err(written) => {
                statement
                    .problems
                    .push(LineProblem::amount(entry, &written));
                continue;
            }
        };
        let amount = if layout.negate {
            text::negate(&amount)
        } else {
            amount
        };
        if text::is_zero(&amount) {
            zero += 1;
            continue;
        }
        balances.push(
            layout
                .balance
                .map(|column| cell(row, Some(column)))
                .and_then(|written| text::decimal(&written, marks))
                .map(|balance| {
                    if layout.negate {
                        text::negate(&balance)
                    } else {
                        balance
                    }
                }),
        );
        statement.lines.push(StatementLine {
            bank_id: Some(cell(row, layout.reference)).filter(|id| !id.is_empty()),
            date,
            value_date: None,
            amount,
            payee: joined(row, &layout.payee),
            memo: joined(row, &layout.memo),
            number: Some(cell(row, layout.number)).filter(|number| !number.is_empty()),
            kind: None,
            category: None,
            entry,
        });
    }
    statement.add_note(Note::ZERO_LEFT_OUT, zero);
    balances_from(statement, &balances);
}

/// The text of a row's amount, for a problem's report.
fn amount_text(row: &[String], layout: &CsvLayout) -> String {
    let at = |column: u32| row.get(column as usize).cloned().unwrap_or_default();
    match &layout.amount {
        AmountColumns::Missing => String::new(),
        AmountColumns::Signed { column } | AmountColumns::Marked { column, .. } => at(*column),
        AmountColumns::InOut {
            money_in,
            money_out,
        } => text::tidy(&format!("{} {}", at(*money_in), at(*money_out))),
    }
}

/// The opening and closing balances, from a column of the balance after each line.
///
/// Banks list lines oldest first or newest first. Which it is shows in the balances
/// themselves: oldest first, each balance is the one before it plus its own line.
fn balances_from(statement: &mut Statement, balances: &[Option<String>]) {
    let lines = &statement.lines;
    if lines.is_empty() || balances.len() != lines.len() {
        return;
    }
    let follows = |earlier: usize, later: usize| -> bool {
        match (&balances[earlier], &balances[later]) {
            (Some(before), Some(after)) => {
                text::subtract(after, before).as_deref() == Some(lines[later].amount.as_str())
            }
            _ => false,
        }
    };
    let mut oldest_first = 0;
    let mut newest_first = 0;
    for at in 1..lines.len() {
        if follows(at - 1, at) {
            oldest_first += 1;
        }
        if follows(at, at - 1) {
            newest_first += 1;
        }
    }
    let newest_on_top = match oldest_first.cmp(&newest_first) {
        std::cmp::Ordering::Greater => false,
        std::cmp::Ordering::Less => true,
        std::cmp::Ordering::Equal => lines[0].date > lines[lines.len() - 1].date,
    };
    let (first, last) = if newest_on_top {
        (lines.len() - 1, 0)
    } else {
        (0, lines.len() - 1)
    };
    if let Some(balance) = &balances[last] {
        statement.closing = Some(Balance {
            amount: balance.clone(),
            date: Some(lines[last].date),
        });
    }
    if let Some(balance) = &balances[first]
        && let Some(opening) = text::subtract(balance, &lines[first].amount)
    {
        statement.opening = Some(Balance {
            amount: opening,
            date: None,
        });
    }
}

// ---------------------------------------------------------------------------------------
// Proposing a layout
// ---------------------------------------------------------------------------------------

const DATE_NAMES: &[&str] = &[
    "date",
    "posted",
    "posting",
    "booking",
    "buchung",
    "transaction",
    "datum",
    "fecha",
    "data",
];
const VALUE_DATE_NAMES: &[&str] = &["value", "valuta", "wertstellung", "valeur"];
const IN_NAMES: &[&str] = &[
    "money in",
    "paid in",
    "credit",
    "credits",
    "deposit",
    "deposits",
    "in",
    "receipts",
    "gutschrift",
    "haben",
    "eingang",
    "crédit",
    "entrée",
    "entrées",
    "bij",
    "ingresos",
];
const OUT_NAMES: &[&str] = &[
    "money out",
    "paid out",
    "debit",
    "debits",
    "withdrawal",
    "withdrawals",
    "out",
    "payments",
    "lastschrift",
    "soll",
    "ausgang",
    "débit",
    "sortie",
    "sorties",
    "af",
    "gastos",
];
const AMOUNT_NAMES: &[&str] = &[
    "amount", "betrag", "montant", "importe", "bedrag", "importo", "belopp", "beløb", "beløp",
    "kwota", "value", "sum", "umsatz",
];
const BALANCE_NAMES: &[&str] = &["balance", "saldo", "solde", "kontostand"];
const PAYEE_NAMES: &[&str] = &[
    "payee",
    "description",
    "merchant",
    "name",
    "beneficiary",
    "counterparty",
    "details",
    "narrative",
    "particulars",
    "empfänger",
    "auftraggeber",
    "beschreibung",
    "buchungstext",
    "libellé",
    "omschrijving",
    "naam",
    "descripción",
    "concepto",
    "descrizione",
    "beskrivning",
];
const MEMO_NAMES: &[&str] = &[
    "memo",
    "notes",
    "note",
    "reference",
    "verwendungszweck",
    "purpose",
    "remittance",
    "mitteilung",
    "référence",
    "mededelingen",
    "message",
];
const NUMBER_NAMES: &[&str] = &["check", "cheque", "chq", "number", "no.", "nr"];
const REFERENCE_NAMES: &[&str] = &[
    "transaction id",
    "fitid",
    "id",
    "unique id",
    "bank reference",
];
const OUT_MARKS: &[&str] = &["d", "dr", "db", "debit", "s", "soll", "débit", "out"];
const MARKS: &[&str] = &[
    "d", "c", "dr", "cr", "db", "debit", "credit", "s", "h", "soll", "haben", "débit", "crédit",
    "in", "out",
];

/// Whether a column's name is one of these, or, for names of more than three letters,
/// contains one.
pub(crate) fn named(name: &str, names: &[&str]) -> bool {
    names
        .iter()
        .any(|wanted| name == *wanted || (wanted.len() > 3 && name.contains(wanted)))
}

/// What one column of a file looks like.
struct Column {
    name: String,
    values: Vec<String>,
    /// The share of its values each date order reads, in the order of [`DateOrder::ALL`].
    dates: [f64; 3],
    /// The share of its values that read as figures.
    figures: f64,
    /// How long its values are on average.
    length: f64,
}

impl Column {
    /// Most of its values are dates: a total at the foot, or a mistyped day, does not stop
    /// a column being the date.
    fn is_date(&self) -> bool {
        self.dates.iter().any(|share| *share >= 0.6)
    }

    fn is_figure(&self) -> bool {
        !self.is_date() && self.figures >= 0.8
    }

    fn is_text(&self) -> bool {
        !self.is_date() && !self.is_figure() && !self.values.is_empty()
    }
}

/// A layout for a file never seen before, worked out from the file: which character
/// separates its columns, where its rows begin, and what each column seems to hold, from
/// its name where it has one and its values where not. Also the date order it found, and
/// whether the dates left a choice open.
pub(crate) fn propose(text: &str, usual: Option<DateOrder>) -> (CsvLayout, Option<DateChoice>) {
    // The separator that gives the most rows of the same width, of two columns or more.
    let mut best = (b',', 0_usize, 0_usize);
    for &delimiter in b",;\t|" {
        let sample = rows(text, delimiter, 0, Some(SAMPLED_ROWS));
        let mut counts: Vec<(usize, usize)> = Vec::new();
        for (_, cells) in &sample {
            let width = cells.len();
            if width < 2 {
                continue;
            }
            match counts.iter_mut().find(|(seen, _)| *seen == width) {
                Some((_, count)) => *count += 1,
                None => counts.push((width, 1)),
            }
        }
        let Some(&(width, count)) = counts.iter().max_by_key(|(width, count)| (*count, *width))
        else {
            continue;
        };
        if (count, width) > (best.1, best.2) {
            best = (delimiter, count, width);
        }
    }
    let (delimiter, _, width) = best;
    let mut layout = CsvLayout::empty(char::from(delimiter));
    if width < 2 {
        return (layout, None);
    }

    // The first row of that width begins the table: anything above it is the bank's own
    // title lines. It names the columns if none of it reads as a date or a figure.
    let sample = rows(text, delimiter, 0, Some(SAMPLED_ROWS + 20));
    let Some(start) = sample.iter().position(|(_, cells)| cells.len() == width) else {
        return (layout, None);
    };
    layout.skip = u32::try_from(sample[start].0.saturating_sub(1)).unwrap_or(0);
    let first = &sample[start].1;
    layout.header = first
        .iter()
        .any(|cell| cell.chars().any(char::is_alphabetic))
        && !first.iter().any(|cell| {
            text::decimal(cell, Marks::Guess).is_some()
                || DateOrder::ALL
                    .iter()
                    .any(|order| text::date(cell, *order).is_some())
        });
    let data: Vec<&Vec<String>> = sample[start + usize::from(layout.header)..]
        .iter()
        .map(|(_, cells)| cells)
        .filter(|cells| !blank(cells))
        .take(SAMPLED_ROWS)
        .collect();

    let columns: Vec<Column> = (0..width)
        .map(|index| {
            let values: Vec<String> = data
                .iter()
                .filter_map(|row| row.get(index))
                .filter(|value| !value.is_empty())
                .cloned()
                .collect();
            let share = |fits: &dyn Fn(&str) -> bool| -> f64 {
                if values.is_empty() {
                    0.0
                } else {
                    values.iter().filter(|value| fits(value)).count() as f64 / values.len() as f64
                }
            };
            let dates =
                DateOrder::ALL.map(|order| share(&|value| text::date(value, order).is_some()));
            let figures = share(&|value| text::decimal(value, Marks::Guess).is_some());
            let length = if values.is_empty() {
                0.0
            } else {
                values
                    .iter()
                    .map(|value| value.chars().count())
                    .sum::<usize>() as f64
                    / values.len() as f64
            };
            Column {
                name: if layout.header {
                    text::tidy(&first[index]).to_lowercase()
                } else {
                    String::new()
                },
                values,
                dates,
                figures,
                length,
            }
        })
        .collect();
    let index = |at: usize| u32::try_from(at).unwrap_or(u32::MAX);
    let find = |names: &[&str], fits: &dyn Fn(&Column) -> bool| -> Option<usize> {
        columns
            .iter()
            .position(|column| fits(column) && named(&column.name, names))
    };

    // The date: a booking date rather than a value date where there are both.
    let date_columns: Vec<usize> = (0..width).filter(|at| columns[*at].is_date()).collect();
    let date = date_columns
        .iter()
        .copied()
        .find(|at| {
            named(&columns[*at].name, DATE_NAMES) && !named(&columns[*at].name, VALUE_DATE_NAMES)
        })
        .or_else(|| {
            date_columns
                .iter()
                .copied()
                .find(|at| !named(&columns[*at].name, VALUE_DATE_NAMES))
        })
        .or_else(|| date_columns.first().copied());
    let mut choice = None;
    if let Some(at) = date {
        layout.date = Some(index(at));
        let values: Vec<&str> = columns[at].values.iter().map(String::as_str).collect();
        if let Some((order, certain)) = text::date_order(&values, usual) {
            layout.date_order = order;
            choice = Some(DateChoice { order, certain });
        }
    }

    // The decimal mark, from how the figures end.
    let mut commas = 0;
    let mut points = 0;
    for column in columns.iter().filter(|column| column.is_figure()) {
        for value in &column.values {
            let digits_after = |mark: char| {
                value.rfind(mark).map(|at| {
                    value[at + 1..]
                        .chars()
                        .take_while(char::is_ascii_digit)
                        .count()
                })
            };
            match (digits_after(','), digits_after('.')) {
                (Some(1..=2), None) => commas += 1,
                (None, Some(1..=2)) => points += 1,
                (Some(after_comma), Some(_))
                    if value.rfind(',') > value.rfind('.') && after_comma <= 2 =>
                {
                    commas += 1
                }
                (Some(_), Some(_)) => points += 1,
                _ => {}
            }
        }
    }
    if commas > points {
        layout.decimal = DecimalMark::Comma;
    }

    let figure = |column: &Column| column.is_figure();
    let balance = find(BALANCE_NAMES, &figure);
    layout.balance = balance.map(index);
    let money_in = find(IN_NAMES, &|column| {
        figure(column) && !named(&column.name, OUT_NAMES)
    });
    let money_out = find(OUT_NAMES, &|column| {
        figure(column) && !named(&column.name, IN_NAMES)
    });
    layout.amount = match (money_in, money_out) {
        (Some(money_in), Some(money_out)) if money_in != money_out => AmountColumns::InOut {
            money_in: index(money_in),
            money_out: index(money_out),
        },
        _ => {
            let amount = find(AMOUNT_NAMES, &figure)
                .filter(|at| Some(*at) != balance)
                .or_else(|| (0..width).find(|at| columns[*at].is_figure() && Some(*at) != balance));
            match amount {
                None => AmountColumns::Missing,
                Some(column) => {
                    // A column that only ever says which way the money went.
                    let marker = (0..width).find(|at| {
                        let candidate = &columns[*at];
                        *at != column
                            && !candidate.values.is_empty()
                            && candidate
                                .values
                                .iter()
                                .all(|value| MARKS.contains(&value.trim().to_lowercase().as_str()))
                    });
                    match marker {
                        Some(marker) => {
                            let mut out: Vec<String> = Vec::new();
                            for value in &columns[marker].values {
                                let lower = value.trim().to_lowercase();
                                if OUT_MARKS.contains(&lower.as_str())
                                    && !out
                                        .iter()
                                        .any(|seen| seen.eq_ignore_ascii_case(value.trim()))
                                {
                                    out.push(value.trim().to_owned());
                                }
                            }
                            AmountColumns::Marked {
                                column: index(column),
                                marker: index(marker),
                                out,
                            }
                        }
                        None => AmountColumns::Signed {
                            column: index(column),
                        },
                    }
                }
            }
        }
    };

    let used = |at: usize, layout: &CsvLayout| -> bool {
        let at = index(at);
        layout.date == Some(at)
            || layout.balance == Some(at)
            || match &layout.amount {
                AmountColumns::Missing => false,
                AmountColumns::Signed { column } => *column == at,
                AmountColumns::InOut {
                    money_in,
                    money_out,
                } => *money_in == at || *money_out == at,
                AmountColumns::Marked { column, marker, .. } => *column == at || *marker == at,
            }
    };
    layout.number = find(NUMBER_NAMES, &|column| !column.is_date()).map(index);
    layout.reference = find(REFERENCE_NAMES, &|column| {
        let mut values: Vec<&String> = column.values.iter().collect();
        let all = values.len();
        values.sort();
        values.dedup();
        all > 0 && values.len() == all
    })
    .filter(|at| !used(*at, &layout))
    .map(index);
    let payee = find(PAYEE_NAMES, &Column::is_text)
        .filter(|at| !used(*at, &layout))
        .or_else(|| {
            (0..width)
                .filter(|at| columns[*at].is_text() && !used(*at, &layout))
                .filter(|at| {
                    layout.reference != Some(index(*at)) && layout.number != Some(index(*at))
                })
                .max_by(|a, b| columns[*a].length.total_cmp(&columns[*b].length))
        });
    layout.payee = payee.map(index).into_iter().collect();
    layout.memo = (0..width)
        .filter(|at| {
            Some(*at) != payee
                && columns[*at].is_text()
                && named(&columns[*at].name, MEMO_NAMES)
                && !used(*at, &layout)
                && layout.reference != Some(index(*at))
        })
        .map(index)
        .collect();
    (layout, choice)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_layout_survives_being_stored_as_json() {
        let mut layout = CsvLayout::empty(';');
        layout.amount = AmountColumns::InOut {
            money_in: 3,
            money_out: 4,
        };
        layout.date = Some(0);
        layout.date_order = DateOrder::Dmy;
        layout.decimal = DecimalMark::Comma;
        let json = serde_json::to_string(&layout).unwrap();
        assert!(json.contains("\"type\":\"inOut\""), "{json}");
        assert!(json.contains("\"moneyIn\":3"), "{json}");
        assert!(json.contains("\"dateOrder\":\"dmy\""), "{json}");
        assert!(json.contains("\"delimiter\":\";\""), "{json}");
        let back: CsvLayout = serde_json::from_str(&json).unwrap();
        assert_eq!(back, layout);
    }

    #[test]
    fn names_match_whole_or_by_a_longer_word() {
        assert!(named("amount", AMOUNT_NAMES));
        assert!(named("transaction amount", AMOUNT_NAMES));
        assert!(named("in", IN_NAMES));
        assert!(!named("interest", IN_NAMES));
        assert!(named("paid out", OUT_NAMES));
    }

    #[test]
    fn a_row_after_a_blank_line_is_counted_on_its_own_line() {
        let text = "Title;x\n\nDate;Amount\n2026-11-01;5\n";
        let lines: Vec<u64> = rows(text, b';', 0, None)
            .into_iter()
            .map(|(line, _)| line)
            .collect();
        assert_eq!(lines, [1, 3, 4]);
        let skipped: Vec<u64> = rows(text, b';', 2, None)
            .into_iter()
            .map(|(line, _)| line)
            .collect();
        assert_eq!(skipped, [3, 4]);
    }
}
