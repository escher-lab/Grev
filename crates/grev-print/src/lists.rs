//! A book's lists as files: each as CSV, and all of them as one workbook with a sheet for each.
//!
//! A row goes into both as it is read, and is then let go of. A long list takes no more memory than
//! a short one, apart from the words that a workbook keeps once for all of its cells. Until the
//! workbook is saved, each sheet waits in a file of its own that nobody sees.

use std::any::Any;
use std::borrow::Cow;
use std::io::{self, Write};
use std::panic::{self, AssertUnwindSafe};
use std::path::Path;

use grev_app::{AboutLists, Cell, Column, Holds, ListFacts, ListHead, WriteLists};
use rust_xlsxwriter::{ExcelDateTime, Format, FormatAlign, Workbook, Worksheet, XlsxError};

use crate::csv;
use crate::xlsx::{Formats, column, number_format};

/// The most rows a sheet has, the one with the heads among them.
const MOST_ROWS: u64 = 1_048_576;

/// The longest text a cell holds, counted as a spreadsheet does, in units of UTF-16.
const LONGEST_TEXT: usize = 32_767;

/// How hard the workbook is packed, from 1 to 9. More takes much longer and saves little.
const PACKED: u8 = 3;

/// The first sheet, which says what the others hold.
const ABOUT: &str = "About";

pub(crate) struct Lists {
    workbook: Workbook,
    most_rows: u64,
    now: Option<Now>,
}

/// The list that is being written.
struct Now {
    columns: Vec<Column>,
    /// None if a sheet cannot hold it.
    sheet: Option<Sheet>,
    marked: u64,
    /// Kept from row to row, so that each does not need memory of its own.
    line: String,
}

impl Lists {
    /// `place` is a folder with room for what is on its way.
    pub(crate) fn begin(place: &Path) -> io::Result<Self> {
        Self::with_rows(place, MOST_ROWS)
    }

    fn with_rows(place: &Path, most_rows: u64) -> io::Result<Self> {
        let mut workbook = Workbook::new();
        caught(|| {
            workbook.set_tempdir(place)?;
            workbook.set_zip_compression_level(PACKED);
            // It comes first, and what it says is known last.
            workbook.add_worksheet().set_name(ABOUT)?;
            Ok(())
        })?;
        Ok(Self {
            workbook,
            most_rows,
            now: None,
        })
    }
}

impl WriteLists for Lists {
    fn begin(&mut self, list: &ListHead<'_>, csv: &mut dyn Write) -> io::Result<()> {
        let mut line = String::new();
        csv::line(&mut line, list.columns.iter().map(|column| column.name));
        csv.write_all(line.as_bytes())?;
        let workbook = &mut self.workbook;
        let sheet = if list.rows < self.most_rows {
            Some(caught(|| Sheet::begin(workbook, list))?)
        } else {
            caught(|| {
                let sheet = workbook.add_worksheet().set_name(list.title)?;
                sheet.write_string_with_format(0, 0, list.too_long, &Formats::base())?;
                Ok(())
            })?;
            None
        };
        self.now = Some(Now {
            columns: list.columns.to_vec(),
            sheet,
            marked: 0,
            line,
        });
        Ok(())
    }

    fn row(&mut self, cells: &[Cell<'_>], csv: &mut dyn Write) -> io::Result<()> {
        let now = self.now.as_mut().ok_or_else(no_list)?;
        let mut fields = Vec::with_capacity(cells.len());
        for (cell, column) in cells.iter().zip(&now.columns) {
            fields.push(match *cell {
                Cell::Nothing => Cow::Borrowed(""),
                Cell::Text(words) if column.holds == Holds::Words => {
                    let field = csv::text_field(words);
                    now.marked += u64::from(field.len() != words.len());
                    field
                }
                Cell::Text(text) => Cow::Borrowed(text),
                Cell::YesNo(yes) => Cow::Borrowed(yes_or_no(yes)),
                figure => Cow::Owned(figure.decimal().unwrap_or_default()),
            });
        }
        now.line.clear();
        csv::line(&mut now.line, fields.iter());
        csv.write_all(now.line.as_bytes())?;
        match &mut now.sheet {
            Some(sheet) => caught(|| sheet.row(cells, &fields)),
            None => Ok(()),
        }
    }

    fn end(&mut self) -> io::Result<ListFacts> {
        let now = self.now.take().ok_or_else(no_list)?;
        let mut facts = ListFacts {
            in_workbook: now.sheet.is_some(),
            cut: 0,
            marked: now.marked,
        };
        if let Some(sheet) = now.sheet {
            facts.cut = sheet.cut;
            let sheet = caught(|| sheet.end())?;
            self.workbook.push_worksheet(sheet);
        }
        Ok(facts)
    }

    fn finish(
        mut self: Box<Self>,
        about: &AboutLists,
        to: &mut (dyn Write + Send),
    ) -> io::Result<()> {
        caught(|| {
            say_what_is_here(self.workbook.worksheet_from_index(0)?, about)?;
            self.workbook.save_to_writer(to)
        })
    }
}

fn no_list() -> io::Error {
    io::Error::other("no list was begun")
}

fn yes_or_no(yes: bool) -> &'static str {
    if yes { "yes" } else { "no" }
}

/// A sheet that is being written.
struct Sheet {
    sheet: Worksheet,
    columns: Vec<SheetColumn>,
    /// The next row.
    row: u32,
    cut: u64,
}

struct SheetColumn {
    holds: Holds,
    /// The most characters that any cell shows.
    widest: usize,
    /// The decimal places that its format has, from the first amount on.
    places: Option<u8>,
}

impl Sheet {
    fn begin(workbook: &mut Workbook, list: &ListHead<'_>) -> Result<Self, XlsxError> {
        let mut sheet = workbook.new_worksheet_with_low_memory()?;
        sheet.set_name(list.title)?;
        let mut columns = Vec::with_capacity(list.columns.len());
        for (index, told) in list.columns.iter().enumerate() {
            let head = head(told);
            sheet.set_column_format(column(index), &usual_format(told.holds))?;
            let format = head_format(is_figure(told.holds));
            sheet.write_string_with_format(0, column(index), &head, &format)?;
            columns.push(SheetColumn {
                holds: told.holds,
                widest: head.chars().count(),
                places: None,
            });
        }
        Ok(Self {
            sheet,
            columns,
            row: 1,
            cut: 0,
        })
    }

    /// `fields` are the cells as the CSV file has them.
    fn row(&mut self, cells: &[Cell<'_>], fields: &[Cow<'_, str>]) -> Result<(), XlsxError> {
        for (index, (cell, field)) in cells.iter().zip(fields).enumerate() {
            self.cell(index, cell, field)?;
        }
        self.row += 1;
        Ok(())
    }

    fn cell(&mut self, index: usize, cell: &Cell<'_>, field: &str) -> Result<(), XlsxError> {
        let (sheet, row, at) = (&mut self.sheet, self.row, column(index));
        let told = &mut self.columns[index];
        match *cell {
            Cell::Nothing => return Ok(()),
            Cell::Text(text) => {
                let day = match told.holds {
                    Holds::Day => day(text),
                    Holds::Moment => moment(text),
                    _ => None,
                };
                if let Some(day) = day {
                    sheet.write_datetime(row, at, &day)?;
                } else if told.holds == Holds::Term {
                    sheet.write_string(row, at, text.replace('_', " "))?;
                } else if !text.is_empty() {
                    let text = with_plain_breaks(text);
                    let shown = as_long_as_a_cell(&text);
                    self.cut += u64::from(shown.len() != text.len());
                    sheet.write_string(row, at, shown)?;
                }
            }
            Cell::YesNo(yes) => {
                sheet.write_string(row, at, yes_or_no(yes))?;
            }
            Cell::Amount(_, scale) => {
                let places = scale.places();
                let figure = as_figure(field);
                if told.places.is_none() {
                    told.places = Some(places);
                    sheet.set_column_format(at, &amount_format(places))?;
                }
                if told.places == Some(places) {
                    sheet.write_number(row, at, figure)?;
                } else {
                    sheet.write_number_with_format(row, at, figure, &amount_format(places))?;
                }
            }
            Cell::Count(_) | Cell::Fraction(..) | Cell::Percent(..) => {
                sheet.write_number(row, at, as_figure(field))?;
            }
        }
        // There are never more characters than bytes, so most texts need no counting.
        if field.len() > told.widest {
            told.widest = told.widest.max(characters(field));
        }
        Ok(())
    }

    fn end(mut self) -> Result<Worksheet, XlsxError> {
        for (index, told) in self.columns.iter().enumerate() {
            let characters = match told.holds {
                // Nobody reads an id: it is for finding a row in another list.
                Holds::Id => 14,
                Holds::Moment => 20,
                Holds::Amount => (told.widest + told.widest / 3 + 3).clamp(12, 26),
                Holds::Count | Holds::Fraction | Holds::Percent => told.widest.clamp(8, 22) + 1,
                _ => told.widest.clamp(8, 50),
            };
            self.sheet
                .set_column_width(column(index), width(characters))?;
        }
        self.sheet.set_freeze_panes(1, 0)?;
        let last = column(self.columns.len().saturating_sub(1));
        self.sheet.autofilter(0, 0, self.row - 1, last)?;
        Ok(self.sheet)
    }
}

/// A column's width for so many characters, with room beside them. A spreadsheet counts in its own
/// type's characters, a little narrower than these at 12 points.
fn width(characters: usize) -> f64 {
    (characters + 2) as f64 * 1.1
}

/// How many characters wide a text is. One of Chinese, Japanese or Korean takes the room of two.
fn characters(text: &str) -> usize {
    let is_broad = |c| {
        matches!(c,
            '\u{1100}'..='\u{115f}'
            | '\u{2e80}'..='\u{a4cf}'
            | '\u{ac00}'..='\u{d7a3}'
            | '\u{f900}'..='\u{faff}'
            | '\u{fe30}'..='\u{fe6f}'
            | '\u{ff00}'..='\u{ff60}'
            | '\u{1f300}'..='\u{1faff}'
            | '\u{20000}'..='\u{3ffff}')
    };
    text.chars().map(|c| if is_broad(c) { 2 } else { 1 }).sum()
}

/// A column's name in words.
fn head(column: &Column) -> String {
    let words: Vec<String> = column
        .name
        .split('_')
        .enumerate()
        .map(|(place, word)| match word {
            "id" | "vat" | "iban" | "bic" => word.to_uppercase(),
            "percent" => "%".to_owned(),
            word if place == 0 => {
                let mut letters = word.chars();
                let first = letters.next().map(|letter| letter.to_ascii_uppercase());
                first.into_iter().chain(letters).collect()
            }
            word => word.to_owned(),
        })
        .collect();
    let head = words.join(" ");
    if column.holds == Holds::Moment {
        format!("{head} (UTC)")
    } else {
        head
    }
}

fn is_figure(holds: Holds) -> bool {
    matches!(
        holds,
        Holds::Count | Holds::Amount | Holds::Fraction | Holds::Percent
    )
}

/// How the cells of a column look, unless one says otherwise.
fn usual_format(holds: Holds) -> Format {
    let format = Formats::base();
    match holds {
        Holds::Day => format
            .set_num_format("yyyy-mm-dd")
            .set_align(FormatAlign::Left),
        Holds::Moment => format
            .set_num_format("yyyy-mm-dd hh:mm:ss")
            .set_align(FormatAlign::Left),
        _ if is_figure(holds) => apart(format),
        _ => format,
    }
}

fn amount_format(places: u8) -> Format {
    apart(Formats::base().set_num_format(number_format(places, None)))
}

fn head_format(of_figures: bool) -> Format {
    let format = Formats::default().head(of_figures);
    if of_figures { apart(format) } else { format }
}

/// Figures stand on the right, a little away from the words that the next column may begin with.
fn apart(format: Format) -> Format {
    format.set_align(FormatAlign::Right).set_indent(1)
}

fn as_figure(field: &str) -> f64 {
    field.parse().unwrap_or_default()
}

/// A day, if it is one that a spreadsheet knows. They begin with the year 1900.
fn day(text: &str) -> Option<ExcelDateTime> {
    let mut parts = text.split('-');
    let year: u16 = parts.next()?.parse().ok()?;
    let (month, day) = (parts.next()?.parse().ok()?, parts.next()?.parse().ok()?);
    if year < 1900 || parts.next().is_some() {
        return None;
    }
    ExcelDateTime::from_ymd(year, month, day).ok()
}

fn moment(text: &str) -> Option<ExcelDateTime> {
    let (date, time) = text.strip_suffix('Z')?.split_once('T')?;
    let mut parts = time.split(':');
    let (hour, minute) = (parts.next()?.parse().ok()?, parts.next()?.parse().ok()?);
    let second: f64 = parts.next()?.parse().ok()?;
    day(date)?.and_hms(hour, minute, second.floor()).ok()
}

/// A text with its lines ended as a cell ends them.
fn with_plain_breaks(text: &str) -> Cow<'_, str> {
    if text.contains('\r') {
        Cow::Owned(text.replace("\r\n", "\n").replace('\r', "\n"))
    } else {
        Cow::Borrowed(text)
    }
}

/// As much of a text as a cell holds.
fn as_long_as_a_cell(text: &str) -> &str {
    // There are never more units of UTF-16 than bytes.
    if text.len() <= LONGEST_TEXT {
        return text;
    }
    let mut units = 0;
    let end = text.char_indices().find_map(|(at, letter)| {
        units += letter.len_utf16();
        (units > LONGEST_TEXT).then_some(at)
    });
    &text[..end.unwrap_or(text.len())]
}

/// The first sheet: what the workbook is, which lists are in it, and what to know of them.
fn say_what_is_here(sheet: &mut Worksheet, about: &AboutLists) -> Result<(), XlsxError> {
    let (formats, plain) = (Formats::default(), Formats::base());
    sheet.write_string_with_format(0, 0, &about.title, &formats.title())?;
    let mut row = 1;
    for line in &about.lines {
        sheet.write_string_with_format(row, 0, line, &formats.muted())?;
        row += 1;
    }
    row += 1;
    for (at, head) in (0_u16..).zip(["Sheet", "What it holds", "Rows", "CSV file"]) {
        sheet.write_string_with_format(row, at, head, &head_format(head == "Rows"))?;
    }
    row += 1;
    let counted = apart(Formats::base().set_num_format("#,##0"));
    let mut widest = [0; 4];
    for list in &about.lists {
        sheet.write_string_with_format(row, 0, &list.title, &plain)?;
        sheet.write_string_with_format(row, 1, &list.holds, &plain)?;
        sheet.write_number_with_format(row, 2, list.rows as f64, &counted)?;
        sheet.write_string_with_format(row, 3, &list.file, &plain)?;
        for (widest, text) in
            widest
                .iter_mut()
                .zip([&list.title, &list.holds, "1,000,000", &list.file])
        {
            *widest = text.chars().count().max(*widest);
        }
        row += 1;
    }
    for (at, characters) in (0_u16..).zip(widest) {
        sheet.set_column_width(at, width(characters))?;
    }
    row += 1;
    // Each is a paragraph across the table. A spreadsheet does not find the height of such a row by
    // itself. In running words, a little more than one character goes into the width of a figure.
    let across = widest.into_iter().map(width).sum::<f64>() * 1.05;
    let paragraph = Formats::base().set_text_wrap().set_align(FormatAlign::Top);
    for note in &about.notes {
        sheet.merge_range(row, 0, row, 3, note, &paragraph)?;
        let lines = (characters(note) as f64 / across).ceil();
        sheet.set_row_height(row, lines * 17.0 + 8.0)?;
        row += 1;
    }
    Ok(())
}

/// Does some of the work on the workbook. What writes it does not say when a sheet's own file cannot
/// be written, on a full disk for one: it panics.
fn caught<T>(work: impl FnOnce() -> Result<T, XlsxError>) -> io::Result<T> {
    panic::catch_unwind(AssertUnwindSafe(work))
        .map_err(|panicked| why_it_panicked(&*panicked))?
        .map_err(why_it_failed)
}

fn why_it_panicked(panicked: &(dyn Any + Send)) -> io::Error {
    let said = panicked
        .downcast_ref::<String>()
        .map(String::as_str)
        .or_else(|| panicked.downcast_ref::<&str>().copied())
        .unwrap_or("the workbook could not be written");
    let kind = [
        ("StorageFull", io::ErrorKind::StorageFull),
        ("QuotaExceeded", io::ErrorKind::QuotaExceeded),
        ("PermissionDenied", io::ErrorKind::PermissionDenied),
    ]
    .into_iter()
    .find_map(|(name, kind)| said.contains(name).then_some(kind))
    .unwrap_or(io::ErrorKind::Other);
    io::Error::new(kind, said.to_owned())
}

fn why_it_failed(error: XlsxError) -> io::Error {
    match error {
        XlsxError::IoError(error) | XlsxError::TempFileError(_, error) => error,
        error => {
            let within = std::error::Error::source(&error)
                .and_then(|source| source.downcast_ref::<io::Error>())
                .map(io::Error::kind);
            io::Error::new(within.unwrap_or(io::ErrorKind::Other), error.to_string())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const COLUMNS: &[Column] = &[
        Column {
            name: "date",
            holds: Holds::Day,
        },
        Column {
            name: "vat_id",
            holds: Holds::Words,
        },
    ];

    fn list(rows: u64) -> ListHead<'static> {
        ListHead {
            title: "Splits",
            columns: COLUMNS,
            rows,
            too_long: "It is too long.",
        }
    }

    #[test]
    fn a_list_too_long_for_a_sheet_is_whole_in_its_csv_file_and_the_sheet_says_so() {
        let place = tempfile::tempdir().unwrap();
        for (most_rows, in_workbook) in [(3, false), (4, true)] {
            let mut lists = Lists::with_rows(place.path(), most_rows).unwrap();
            let mut csv = Vec::new();
            lists.begin(&list(3), &mut csv).unwrap();
            for day in ["2027-01-01", "2027-01-02", "2027-01-03"] {
                let cells = [Cell::Text(day), Cell::Text("+1")];
                lists.row(&cells, &mut csv).unwrap();
            }
            let facts = lists.end().unwrap();
            assert_eq!((facts.in_workbook, facts.marked), (in_workbook, 3));
            let csv = String::from_utf8(csv).unwrap();
            assert_eq!(csv.lines().next(), Some("date,vat_id"));
            assert_eq!(csv.lines().last(), Some("2027-01-03,'+1"));
            assert_eq!(csv.lines().count(), 4);
        }
        // What waited there is gone with what wrote it.
        assert_eq!(std::fs::read_dir(place.path()).unwrap().count(), 0);
    }

    #[test]
    fn a_columns_head_is_its_name_in_words() {
        for (name, holds, expected) in [
            ("tax_point", Holds::Day, "Tax point"),
            ("vat_id", Holds::Words, "VAT ID"),
            ("contact_id", Holds::Id, "Contact ID"),
            ("iban", Holds::Words, "IBAN"),
            ("discount_percent", Holds::Percent, "Discount %"),
            ("entered_at", Holds::Moment, "Entered at (UTC)"),
        ] {
            assert_eq!(head(&Column { name, holds }), expected);
        }
    }

    #[test]
    fn a_column_has_room_for_letters_that_are_broader_than_figures() {
        for (text, expected) in [("Größe", 5), ("東京 12", 7), ("서울", 4), ("Obst 🍏", 7)]
        {
            assert_eq!(characters(text), expected, "{text}");
            assert!(characters(text) <= text.len());
        }
    }

    #[test]
    fn a_text_is_cut_where_a_cell_ends_and_never_within_a_character() {
        let fits = "a".repeat(LONGEST_TEXT);
        assert_eq!(as_long_as_a_cell(&fits), fits);
        assert_eq!(as_long_as_a_cell(&format!("{fits}b")), fits);
        // As many bytes as would be too many, but not as many units.
        let umlauts = "ä".repeat(LONGEST_TEXT);
        assert_eq!(as_long_as_a_cell(&umlauts), umlauts);
        // Each of these is two units, and the last would only half fit.
        let faces = "😀".repeat(LONGEST_TEXT);
        assert_eq!(as_long_as_a_cell(&faces).chars().count(), LONGEST_TEXT / 2);
    }

    #[test]
    fn a_disk_that_is_full_is_told_as_that() {
        let full = caught::<()>(|| {
            let error = io::Error::from(io::ErrorKind::StorageFull);
            Err(XlsxError::IoError(error))
        });
        assert_eq!(full.unwrap_err().kind(), io::ErrorKind::StorageFull);
        let said = why_it_panicked(&String::from(
            "Couldn't write to xml file: Os { code: 112, kind: StorageFull, message: \"…\" }",
        ));
        assert_eq!(said.kind(), io::ErrorKind::StorageFull);
        let said = why_it_panicked(&"something else");
        assert_eq!(said.kind(), io::ErrorKind::Other);
    }

    #[test]
    fn days_and_moments_are_those_a_spreadsheet_knows() {
        assert!(day("2027-02-28").is_some());
        for text in ["1899-12-31", "2027-02-29", "2027-02", "soon", ""] {
            assert!(day(text).is_none(), "{text}");
        }
        let expected = ExcelDateTime::from_ymd(2027, 3, 14)
            .unwrap()
            .and_hms(9, 26, 53)
            .unwrap();
        for text in ["2027-03-14T09:26:53Z", "2027-03-14T09:26:53.589793Z"] {
            let shown = moment(text).map(|moment| moment.to_excel());
            assert_eq!(shown, Some(expected.to_excel()), "{text}");
        }
        assert!(moment("2027-03-14").is_none());
    }
}
