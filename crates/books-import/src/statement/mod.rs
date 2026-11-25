//! Bank statements: what a bank's file says happened in an account.
//!
//! Banks give statements in many forms. Each reader here turns one form into the same plain
//! [`Statement`]: the account as the bank names it, the period, the balances the file gives,
//! and a [`StatementLine`] for each entry, with its amount as exact decimal text. Nothing is
//! interpreted yet. Which of the book's accounts the statement belongs to, whether a line
//! is new, and where its money went are questions for the application.
//!
//! | Form | Reader |
//! |---|---|
//! | OFX 1 and 2, and Quicken's QFX | `ofx` |
//! | QIF | `qif` |
//! | CSV, through a [`CsvLayout`] | `delimited` |
//! | ISO 20022 CAMT.053, and the .052 and .054 that share its entries | `camt` |
//! | SWIFT MT940 | `mt940` |
//!
//! Amounts are as the account holder sees them: money into the account is positive, money
//! out negative, for a bank account and a card alike.
//!
//! A statement is never refused for one bad line. A line that cannot be read is reported as
//! a [`LineProblem`] and left out, and the rest come through.

mod camt;
pub(crate) mod delimited;
mod mt940;
mod ofx;
mod qif;
pub(crate) mod text;
mod xml;

use books_domain::{Date, ErrorCode};

pub use delimited::{AmountColumns, CsvLayout, CsvTable, LAYOUT_VERSION, header as csv_header};
pub use text::{DateOrder, DecimalMark};

/// Which form a file is in.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Format {
    Ofx,
    Qif,
    Csv,
    Camt,
    Mt940,
}

impl Format {
    pub const ALL: [Format; 5] = [
        Format::Ofx,
        Format::Qif,
        Format::Csv,
        Format::Camt,
        Format::Mt940,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Format::Ofx => "ofx",
            Format::Qif => "qif",
            Format::Csv => "csv",
            Format::Camt => "camt",
            Format::Mt940 => "mt940",
        }
    }

    pub fn from_stored(text: &str) -> Option<Self> {
        Format::ALL
            .into_iter()
            .find(|format| format.as_str() == text)
    }
}

/// What a statement file says, read but not interpreted.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Statement {
    pub format: Format,
    /// How the bank names the account: an account number, an IBAN, a card's last digits.
    pub account: Option<String>,
    /// The account's currency, as an ISO code, where the file says.
    pub currency: Option<String>,
    pub starts_on: Option<Date>,
    pub ends_on: Option<Date>,
    pub opening: Option<Balance>,
    pub closing: Option<Balance>,
    /// Every line that could be read, in the file's order.
    pub lines: Vec<StatementLine>,
    /// Every line that could not.
    pub problems: Vec<LineProblem>,
    /// Lines left out on purpose, counted: pending entries, entries of nothing.
    pub notes: Vec<Note>,
    /// When the file holds statements for several accounts, each of them. Empty otherwise.
    pub parts: Vec<Part>,
    /// For a file whose dates could be read day first or month first, how they were read.
    pub date_order: Option<DateChoice>,
    /// For a CSV file, the layout it was read with and the rows as written.
    pub csv: Option<CsvReading>,
}

impl Statement {
    fn new(format: Format) -> Self {
        Statement {
            format,
            account: None,
            currency: None,
            starts_on: None,
            ends_on: None,
            opening: None,
            closing: None,
            lines: Vec::new(),
            problems: Vec::new(),
            notes: Vec::new(),
            parts: Vec::new(),
            date_order: None,
            csv: None,
        }
    }

    fn add_note(&mut self, code: &'static str, count: u32) {
        if count > 0 {
            self.notes.push(Note { code, count });
        }
    }

    /// Stretches the period to cover these dates.
    fn widen(&mut self, from: Option<Date>, to: Option<Date>) {
        if let Some(from) = from {
            self.starts_on = Some(self.starts_on.map_or(from, |seen| seen.min(from)));
        }
        if let Some(to) = to {
            self.ends_on = Some(self.ends_on.map_or(to, |seen| seen.max(to)));
        }
    }

    /// Where the file gives no period, it is the span of its lines.
    fn finish(&mut self) {
        let first = self.lines.iter().map(|line| line.date).min();
        let last = self.lines.iter().map(|line| line.date).max();
        if self.starts_on.is_none() {
            self.starts_on = first;
        }
        if self.ends_on.is_none() {
            self.ends_on = last;
        }
    }
}

/// One entry on a statement.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct StatementLine {
    /// The bank's own id for the entry, where it gives one: OFX's `FITID`, CAMT's
    /// `AcctSvcrRef`, MT940's bank reference.
    pub bank_id: Option<String>,
    /// The day the bank booked it.
    pub date: Date,
    /// The day the money was available, where the file says.
    pub value_date: Option<Date>,
    /// Canonical decimal text such as `-54.2`: money in positive, money out negative.
    pub amount: String,
    /// Who was paid, or who paid, as the bank writes it.
    pub payee: String,
    pub memo: String,
    /// A cheque number or the account holder's own reference.
    pub number: Option<String>,
    /// The bank's code for the kind of entry, such as `POS` or `PMNT/ICDT/ESCT`.
    pub kind: Option<String>,
    /// A category the file itself gives, as QIF does: `Food:Groceries`, or `[Savings]` for
    /// a transfer to another account.
    pub category: Option<String>,
    /// Which entry of the file it is, counting from 1.
    pub entry: u32,
}

/// A balance the file states.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Balance {
    /// Canonical decimal text, as the account holder sees it.
    pub amount: String,
    pub date: Option<Date>,
}

/// A line that could not be read.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct LineProblem {
    /// Which entry of the file, counting from 1.
    pub entry: u32,
    /// `statement.line_date` or `statement.line_amount`.
    pub code: &'static str,
    /// What was written where the date or amount should be.
    pub text: String,
}

impl LineProblem {
    pub const DATE: &'static str = "statement.line_date";
    pub const AMOUNT: &'static str = "statement.line_amount";

    fn date(entry: u32, text: &str) -> Self {
        LineProblem {
            entry,
            code: Self::DATE,
            text: text.to_owned(),
        }
    }

    fn amount(entry: u32, text: &str) -> Self {
        LineProblem {
            entry,
            code: Self::AMOUNT,
            text: text.to_owned(),
        }
    }
}

/// Lines left out on purpose, of one kind, counted.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Note {
    pub code: &'static str,
    pub count: u32,
}

impl Note {
    /// Entries of nothing, which some banks list.
    pub const ZERO_LEFT_OUT: &'static str = "statement.zero_left_out";
    /// Entries the bank has not booked yet.
    pub const PENDING_LEFT_OUT: &'static str = "statement.pending_left_out";
    /// OFX corrections of earlier entries, which this version does not apply.
    pub const CORRECTIONS_LEFT_OUT: &'static str = "statement.corrections_left_out";
}

/// One account's statement in a file that holds several.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Part {
    pub account: Option<String>,
    pub currency: Option<String>,
    pub lines: u32,
}

/// How a file's dates were read, where the order of day and month was in question.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct DateChoice {
    pub order: DateOrder,
    /// False when the dates could be read either way, and this order was a guess.
    pub certain: bool,
}

/// How a CSV file was read.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct CsvReading {
    /// The layout given, or the one proposed for a file never seen before.
    pub layout: CsvLayout,
    /// Whether the layout says where the dates and amounts are. Until it does, no lines
    /// are read.
    pub complete: bool,
    pub table: CsvTable,
}

/// How to read a file, where the file cannot say.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct ReadOptions {
    /// For a CSV file, the layout to read it with. Without one, a layout is proposed.
    pub layout: Option<CsvLayout>,
    /// For a QIF file, the order of day and month, as the person chose it.
    pub date_order: Option<DateOrder>,
    /// The order the person usually writes dates in, taken when a file's dates could be
    /// read more than one way and nothing else decides.
    pub usual_date_order: Option<DateOrder>,
    /// For a file holding several accounts' statements, which one, counting from 0.
    pub part: usize,
}

/// Why a file could not be read as a statement at all.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum StatementError {
    #[error("the file is not a bank statement in a form this version reads")]
    Unrecognised,
    #[error("the file holds no statement")]
    Empty,
    #[error("the file holds an investment account's statement; those arrive with investments")]
    Investment,
    #[error("the file is damaged: {detail}")]
    Damaged { detail: String },
    #[error("the file holds {parts} statements, so there is no statement {}", part + 1)]
    NoSuchPart { part: usize, parts: usize },
}

impl ErrorCode for StatementError {
    fn code(&self) -> &'static str {
        match self {
            StatementError::Unrecognised => "statement.unrecognised",
            StatementError::Empty => "statement.empty",
            StatementError::Investment => "statement.investment",
            StatementError::Damaged { .. } => "statement.damaged",
            StatementError::NoSuchPart { .. } => "statement.no_such_part",
        }
    }
}

/// The form a file is in, from its content, with its name's extension as a hint where the
/// content alone could be more than one.
pub fn detect(bytes: &[u8], file_name: &str) -> Option<Format> {
    let start = &bytes[..bytes.len().min(16 * 1024)];
    let head = text::decode(start, None);
    let upper = head.to_ascii_uppercase();
    if upper.contains("<OFX>") || upper.trim_start().starts_with("OFXHEADER") {
        return Some(Format::Ofx);
    }
    if head.contains("camt.05")
        || head.contains("<BkToCstmrStmt")
        || head.contains("BkToCstmrAcctRpt")
        || head.contains("BkToCstmrDbtCdtNtfctn")
    {
        return Some(Format::Camt);
    }
    let lines: Vec<&str> = head.lines().map(str::trim).collect();
    if lines.iter().any(|line| {
        let lower = line.to_ascii_lowercase();
        lower.starts_with("!type:") || lower.starts_with("!account") || lower.starts_with("!option")
    }) {
        return Some(Format::Qif);
    }
    let tag = |prefix: &str| lines.iter().any(|line| line.contains(prefix));
    if tag(":20:") && (tag(":61:") || tag(":60F:") || tag(":60M:")) {
        return Some(Format::Mt940);
    }
    let extension = file_name
        .rsplit_once('.')
        .map(|(_, extension)| extension.to_ascii_lowercase())
        .unwrap_or_default();
    match extension.as_str() {
        "ofx" | "qfx" => return Some(Format::Ofx),
        "qif" => return Some(Format::Qif),
        "sta" | "940" | "mt940" => return Some(Format::Mt940),
        _ => {}
    }
    // Anything else that is text with a separator on most of its lines may be CSV.
    let separated = lines
        .iter()
        .filter(|line| !line.is_empty())
        .filter(|line| line.contains([',', ';', '\t', '|']))
        .count();
    let filled = lines.iter().filter(|line| !line.is_empty()).count();
    // Zero bytes mean a binary file, unless a byte-order mark says it is UTF-16 text.
    let utf16 = encoding_rs::Encoding::for_bom(start).is_some();
    let zeros = start.iter().filter(|byte| **byte == 0).count();
    let binary = !utf16 && zeros * 10 > start.len();
    (filled > 0 && separated * 2 >= filled && !binary).then_some(Format::Csv)
}

/// Reads a statement file in whatever form it is in.
pub fn read(
    bytes: &[u8],
    file_name: &str,
    options: &ReadOptions,
) -> Result<Statement, StatementError> {
    let format = detect(bytes, file_name).ok_or(StatementError::Unrecognised)?;
    match format {
        Format::Ofx => ofx::read(bytes, options.part),
        Format::Qif => qif::read(&text::decode(bytes, None), options),
        Format::Csv => Ok(delimited::read(bytes, options)),
        Format::Camt => camt::read(&text::decode(bytes, None), options.part),
        Format::Mt940 => mt940::read(&text::decode(bytes, None), options.part),
    }
}

/// One statement of those a file holds, listing them all when there is more than one.
fn choose(mut statements: Vec<Statement>, part: usize) -> Result<Statement, StatementError> {
    if statements.is_empty() {
        return Err(StatementError::Empty);
    }
    if part >= statements.len() {
        return Err(StatementError::NoSuchPart {
            part,
            parts: statements.len(),
        });
    }
    let parts: Vec<Part> = if statements.len() > 1 {
        statements
            .iter()
            .map(|statement| Part {
                account: statement.account.clone(),
                currency: statement.currency.clone(),
                lines: u32::try_from(statement.lines.len()).unwrap_or(u32::MAX),
            })
            .collect()
    } else {
        Vec::new()
    };
    let mut chosen = statements.swap_remove(part);
    chosen.parts = parts;
    Ok(chosen)
}
