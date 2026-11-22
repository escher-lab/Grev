//! A report as CSV: UTF-8, commas, a row of heads, then a line for each row of the report.
//!
//! It is data for other programs, so figures are plain decimals with a minus sign and days
//! are YYYY-MM-DD, whatever the reader's locale; an account is named by its full path, which
//! also says how far down the tree it is. The title, the lines under it and the notes are
//! left out, so every line has the same columns.

use books_app::api::{PrintedCell, PrintedReport, PrintedRowStyle};

pub(crate) fn write(report: &PrintedReport) -> Vec<u8> {
    let mut out = String::new();
    let heads: Vec<String> = report
        .columns
        .iter()
        .map(|column| match &column.group {
            Some(group) if !group.is_empty() => format!("{group}, {}", column.head),
            _ => column.head.clone(),
        })
        .collect();
    line(&mut out, heads.iter().map(String::as_str));
    for row in &report.rows {
        if row.style == PrintedRowStyle::Section {
            // A section's name heads the rows below it; the rest of its line is empty.
            let name = row.cells.first().map_or("", |cell| cell.text.as_str());
            line(
                &mut out,
                std::iter::once(text_field(name).as_str()).chain(std::iter::repeat_n(
                    "",
                    report.columns.len().saturating_sub(1),
                )),
            );
            continue;
        }
        let fields: Vec<String> = row
            .cells
            .iter()
            .enumerate()
            .map(|(index, cell)| match (&row.account, index) {
                (Some(path), 0) => text_field(path),
                _ => field(cell),
            })
            .collect();
        line(&mut out, fields.iter().map(String::as_str));
    }
    out.into_bytes()
}

/// A cell as data: a figure's amount, a day's date, or the words.
fn field(cell: &PrintedCell) -> String {
    if let Some(amount) = &cell.amount {
        amount.value.clone()
    } else if let Some(date) = &cell.date {
        date.clone()
    } else {
        text_field(&cell.text)
    }
}

/// Words, kept from being taken for a formula by a spreadsheet that opens the file.
fn text_field(text: &str) -> String {
    if text.starts_with(['=', '+', '-', '@', '\t', '\r']) {
        format!("'{text}")
    } else {
        text.to_owned()
    }
}

/// One line, each field quoted where it holds a comma, a quote, a line break or space at
/// either end, and the line ended as RFC 4180 ends it.
fn line<'a>(out: &mut String, fields: impl Iterator<Item = &'a str>) {
    for (index, field) in fields.enumerate() {
        if index > 0 {
            out.push(',');
        }
        let quoted = field.contains([',', '"', '\n', '\r'])
            || field.starts_with(' ')
            || field.ends_with(' ');
        if quoted {
            out.push('"');
            out.push_str(&field.replace('"', "\"\""));
            out.push('"');
        } else {
            out.push_str(field);
        }
    }
    out.push_str("\r\n");
}
