//! A report as a spreadsheet workbook: one sheet, with the title and the lines under it above
//! the table, the heads held in view with the names beside them, figures kept as numbers with
//! their currency's decimal places and negatives red in brackets, days kept as dates, totals
//! strong over a thin line, accounts indented by level, and the notes below.

use std::collections::HashMap;

use grev_app::PrintFailure;
use grev_app::api::{Paper, PrintedColumnKind, PrintedReport, PrintedRowStyle};
use rust_xlsxwriter::{
    Color, ExcelDateTime, Format, FormatAlign, FormatBorder, Workbook, Worksheet, XlsxError,
};

/// The type's size throughout, a point larger than a spreadsheet's own, for reading.
const SIZE: f64 = 12.0;

pub(crate) fn write(report: &PrintedReport) -> Result<Vec<u8>, PrintFailure> {
    build(report).map_err(|error| PrintFailure::new(error.to_string()))
}

fn build(report: &PrintedReport) -> Result<Vec<u8>, XlsxError> {
    let mut workbook = Workbook::new();
    let sheet = workbook.add_worksheet();
    sheet.set_name(sheet_name(&report.title))?;
    let mut formats = Formats::default();

    let mut row: u32 = 0;
    sheet.write_string_with_format(row, 0, &report.title, &formats.title())?;
    row += 1;
    for line in &report.lines {
        sheet.write_string_with_format(row, 0, line, &formats.muted())?;
        row += 1;
    }
    row += 1;

    if report.columns.iter().any(|column| column.group.is_some()) {
        let mut start = 0;
        while start < report.columns.len() {
            let head = &report.columns[start].group;
            let mut end = start;
            while head.is_some()
                && end + 1 < report.columns.len()
                && report.columns[end + 1].group == *head
            {
                end += 1;
            }
            if let Some(text) = head {
                let format = formats.group_head();
                if end > start {
                    sheet.merge_range(row, column(start), row, column(end), text, &format)?;
                } else {
                    sheet.write_string_with_format(row, column(start), text, &format)?;
                }
            }
            start = end + 1;
        }
        row += 1;
    }

    let head_row = row;
    for (index, printed) in report.columns.iter().enumerate() {
        let format = formats.head(printed.kind == PrintedColumnKind::Figure);
        sheet.write_string_with_format(row, column(index), &printed.head, &format)?;
    }
    row += 1;
    sheet.set_freeze_panes(row, 1)?;

    for printed in &report.rows {
        if printed.style == PrintedRowStyle::Section {
            if let Some(cell) = printed.cells.first() {
                sheet.write_string_with_format(row, 0, &cell.text, &formats.section())?;
            }
            row += 1;
            continue;
        }
        let total = printed.style == PrintedRowStyle::Total;
        for (index, cell) in printed.cells.iter().enumerate() {
            let figure = report.columns[index].kind == PrintedColumnKind::Figure;
            let look = Look {
                strong: total || (printed.style == PrintedRowStyle::Group && index == 0),
                ruled: total,
                indent: if index == 0 {
                    u8::try_from(printed.depth).unwrap_or(u8::MAX)
                } else {
                    0
                },
                right: figure,
                number: None,
            };
            if let Some(amount) = &cell.amount
                && let Ok(value) = amount.value.parse::<f64>()
            {
                let format = formats.get(Look {
                    number: Some(number_format(amount.places, amount.unit.as_deref())),
                    ..look
                });
                sheet.write_number_with_format(row, column(index), value, &format)?;
            } else if let Some(date) = &cell.date
                && let Ok(day) = ExcelDateTime::parse_from_str(date)
            {
                let format = formats.get(Look {
                    number: Some("yyyy-mm-dd".to_owned()),
                    ..look
                });
                sheet.write_datetime_with_format(row, column(index), &day, &format)?;
            } else if cell.text.is_empty() {
                if total {
                    sheet.write_blank(row, column(index), &formats.get(look))?;
                }
            } else {
                sheet.write_string_with_format(
                    row,
                    column(index),
                    &cell.text,
                    &formats.get(look),
                )?;
            }
        }
        row += 1;
    }

    if !report.notes.is_empty() {
        row += 1;
        for note in &report.notes {
            sheet.write_string_with_format(row, 0, note, &formats.plain())?;
            row += 1;
        }
    }

    set_widths(sheet, report)?;
    sheet.set_paper_size(match report.paper {
        Paper::A4 => 9,
        Paper::UsLetter => 1,
    });
    if report.columns.len() > 4 {
        sheet.set_landscape();
    }
    sheet.set_repeat_rows(head_row, head_row)?;
    workbook.save_to_buffer()
}

pub(crate) fn column(index: usize) -> u16 {
    u16::try_from(index).unwrap_or(u16::MAX)
}

/// A sheet's name: at most 31 characters, none of those a spreadsheet forbids in one.
fn sheet_name(title: &str) -> String {
    let name: String = title
        .chars()
        .filter(|c| !matches!(c, '[' | ']' | ':' | '*' | '?' | '/' | '\\'))
        .take(31)
        .collect();
    let name = name.trim_matches(|c: char| c == '\'' || c.is_whitespace());
    if name.is_empty() || name.eq_ignore_ascii_case("history") {
        "Report".to_owned()
    } else {
        name.to_owned()
    }
}

/// A figure's number format: grouped thousands, the currency's decimal places, its code
/// where it is not the report's own, and a negative figure red and in brackets.
pub(crate) fn number_format(places: u8, unit: Option<&str>) -> String {
    let digits = if places == 0 {
        "#,##0".to_owned()
    } else {
        format!("#,##0.{}", "0".repeat(usize::from(places)))
    };
    let code = unit
        .map(|code| format!(" \"{}\"", code.replace('"', "")))
        .unwrap_or_default();
    format!("{digits}{code};[Red]({digits}){code}")
}

/// Each column as wide as what it holds, within reason: a name with room for its indent, a
/// figure with room for its brackets.
fn set_widths(sheet: &mut Worksheet, report: &PrintedReport) -> Result<(), XlsxError> {
    for (index, printed) in report.columns.iter().enumerate() {
        let widest = report
            .rows
            .iter()
            .filter(|row| row.style != PrintedRowStyle::Section)
            .filter_map(|row| {
                let cell = row.cells.get(index)?;
                let indent = if index == 0 {
                    row.depth as usize * 2
                } else {
                    0
                };
                Some(cell.text.chars().count() + indent)
            })
            .chain([printed.head.chars().count()])
            .max()
            .unwrap_or(10);
        let (least, most) = match printed.kind {
            PrintedColumnKind::Figure => (12, 22),
            PrintedColumnKind::Text if index == 0 => (16, 60),
            PrintedColumnKind::Text => (8, 50),
        };
        // A spreadsheet counts widths in its own type's characters, a little narrower than
        // these at 12 points.
        let width = (widest + 2).clamp(least, most) as f64 * 1.1;
        sheet.set_column_width(column(index), width)?;
    }
    Ok(())
}

/// How one cell looks.
#[derive(Clone, PartialEq, Eq, Hash)]
struct Look {
    strong: bool,
    ruled: bool,
    indent: u8,
    right: bool,
    number: Option<String>,
}

/// Each look's format, made once.
#[derive(Default)]
pub(crate) struct Formats {
    made: HashMap<Look, Format>,
}

impl Formats {
    pub(crate) fn base() -> Format {
        Format::new().set_font_size(SIZE)
    }

    fn plain(&self) -> Format {
        Self::base()
    }

    pub(crate) fn title(&self) -> Format {
        Self::base().set_bold().set_font_size(16)
    }

    pub(crate) fn muted(&self) -> Format {
        Self::base().set_font_color(Color::RGB(0x004f_4f4a))
    }

    fn section(&self) -> Format {
        Self::base().set_bold().set_font_size(13)
    }

    fn group_head(&self) -> Format {
        Self::base().set_bold().set_align(FormatAlign::Center)
    }

    pub(crate) fn head(&self, right: bool) -> Format {
        let format = Self::base()
            .set_bold()
            .set_border_bottom(FormatBorder::Medium);
        if right {
            format.set_align(FormatAlign::Right)
        } else {
            format
        }
    }

    fn get(&mut self, look: Look) -> Format {
        self.made
            .entry(look.clone())
            .or_insert_with(|| {
                let mut format = Self::base();
                if look.strong {
                    format = format.set_bold();
                }
                if look.ruled {
                    format = format.set_border_top(FormatBorder::Thin);
                }
                if look.indent > 0 {
                    format = format.set_indent(look.indent);
                }
                if look.right {
                    format = format.set_align(FormatAlign::Right);
                }
                if let Some(number) = &look.number {
                    format = format.set_num_format(number);
                }
                format
            })
            .clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_figure_keeps_its_places_and_its_code_and_a_negative_is_red_in_brackets() {
        assert_eq!(number_format(2, None), "#,##0.00;[Red](#,##0.00)");
        assert_eq!(
            number_format(0, Some("JPY")),
            "#,##0 \"JPY\";[Red](#,##0) \"JPY\""
        );
    }

    #[test]
    fn a_sheet_is_named_as_a_spreadsheet_allows() {
        assert_eq!(sheet_name("Balance sheet"), "Balance sheet");
        assert_eq!(
            sheet_name("Expenses: groceries [2026]?"),
            "Expenses groceries 2026"
        );
        assert_eq!(
            sheet_name("A very long title that goes on and on"),
            "A very long title that goes on"
        );
        assert_eq!(sheet_name("'?'"), "Report");
    }
}
