//! Statements as files from the command line.
//!
//! The engine makes a file from a printed report that whoever asks puts together in their own
//! words, as the interface does with its words and the reader's locale. These are the command
//! line's: English, as the interface says it, with days written as YYYY-MM-DD and whole months
//! and years by name.

use books_app::api::{
    ColumnKind, CommodityView, Paper, PrintedAmount, PrintedCell, PrintedColumn, PrintedColumnKind,
    PrintedReport, PrintedRow, PrintedRowStyle, ReportColumn, ReportLayout, ReportMeasure,
    ReportRow, ReportRowKind, ReportView,
};

/// A statement as a file shows it, made on the day given.
pub(crate) fn statement(view: &ReportView, paper: Paper, made_on: &str) -> PrintedReport {
    let mut lines = vec![dates(view)];
    if let Some(budget) = &view.budget {
        lines.push(budget.name.clone());
    }
    if !view.filter.trim().is_empty() {
        lines.push(format!(
            "Only what the filter keeps: {}",
            view.filter.trim()
        ));
    }
    let grouped = view.layout == ReportLayout::Budget;
    let mut columns = vec![PrintedColumn {
        head: "Account".to_owned(),
        group: None,
        kind: PrintedColumnKind::Text,
    }];
    columns.extend(view.columns.iter().map(|column| PrintedColumn {
        head: column_head(view, column),
        group: grouped.then(|| range_label(&column.from, &column.to)),
        kind: PrintedColumnKind::Figure,
    }));
    let rows = view
        .rows
        .iter()
        .map(|row| printed_row(view, row, columns.len()))
        .collect();
    PrintedReport {
        title: title(&view.report).to_owned(),
        lines,
        columns,
        rows,
        notes: notes(view),
        footer: format!("Made by Books on {made_on} · Page {{page}} of {{pages}}"),
        paper,
    }
}

/// A statement's name.
pub(crate) fn title(report: &str) -> &str {
    match report {
        "balance-sheet" => "Balance sheet",
        "income-statement" => "Income statement",
        "cash-flow" => "Cash flow",
        "trial-balance" => "Trial balance",
        "budget" => "Budget against actual",
        other => other,
    }
}

fn dates(view: &ReportView) -> String {
    match &view.from {
        Some(from) => format!("{from} to {}", view.to),
        None => format!("On {}", view.to),
    }
}

fn column_head(view: &ReportView, column: &ReportColumn) -> String {
    match column.kind {
        ColumnKind::Total => "Total".to_owned(),
        ColumnKind::Change => "Change".to_owned(),
        ColumnKind::Debit => "Debit".to_owned(),
        ColumnKind::Credit => "Credit".to_owned(),
        ColumnKind::Planned => "Planned".to_owned(),
        ColumnKind::Actual => "Actual".to_owned(),
        ColumnKind::Difference => "Left".to_owned(),
        ColumnKind::Period | ColumnKind::Compare => {
            if view.measure == ReportMeasure::Balance {
                column.to.clone()
            } else {
                range_label(&column.from, &column.to)
            }
        }
    }
}

const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// Dates in words, as short as they allow: Mar 2026; Jan – Mar 2026; 2026; or day to day.
pub(crate) fn range_label(from: &str, to: &str) -> String {
    let parts = |date: &str| -> Option<(i32, usize, u32)> {
        let mut pieces = date.split('-');
        Some((
            pieces.next()?.parse().ok()?,
            pieces.next()?.parse().ok()?,
            pieces.next()?.parse().ok()?,
        ))
    };
    let (Some((from_year, from_month, from_day)), Some((to_year, to_month, to_day))) =
        (parts(from), parts(to))
    else {
        return format!("{from} to {to}");
    };
    let whole = from_day == 1 && to_day == last_day(to_year, to_month);
    if !whole || !(1..=12).contains(&from_month) || !(1..=12).contains(&to_month) {
        return if from == to {
            from.to_owned()
        } else {
            format!("{from} to {to}")
        };
    }
    let month = |month: usize| MONTHS[month - 1];
    if from_year == to_year && from_month == to_month {
        format!("{} {from_year}", month(from_month))
    } else if from_year == to_year && from_month == 1 && to_month == 12 {
        from_year.to_string()
    } else if from_year == to_year {
        format!("{} – {} {to_year}", month(from_month), month(to_month))
    } else {
        format!(
            "{} {from_year} – {} {to_year}",
            month(from_month),
            month(to_month)
        )
    }
}

fn last_day(year: i32, month: usize) -> u32 {
    match month {
        2 if (year % 4 == 0 && year % 100 != 0) || year % 400 == 0 => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

fn printed_row(view: &ReportView, row: &ReportRow, width: usize) -> PrintedRow {
    let commodity: &CommodityView = row
        .account
        .as_ref()
        .map_or(&view.currency, |account| &account.commodity);
    let other = commodity.id != view.currency.id;
    let mut name = row_name(view, row);
    if other {
        name = format!("{name} · {}", commodity.code);
    }
    if row.left_out > 0 {
        let below = if row.left_out == 1 {
            "1 below in another currency, not added in".to_owned()
        } else {
            format!("{} below in other currencies, not added in", row.left_out)
        };
        name = format!("{name} ({below})");
    }
    let mut cells = vec![text(&name)];
    for figure in &row.figures {
        cells.push(match figure {
            None => text(""),
            Some(value) if row.kind == ReportRowKind::Check => check(view, value),
            Some(value) => figure_cell(
                value,
                commodity.scale,
                other.then(|| commodity.code.clone()),
            ),
        });
    }
    cells.resize_with(width, || text(""));
    PrintedRow {
        style: match row.kind {
            ReportRowKind::Section => PrintedRowStyle::Section,
            ReportRowKind::Total => PrintedRowStyle::Total,
            ReportRowKind::Line => PrintedRowStyle::Line,
            ReportRowKind::Check => PrintedRowStyle::Check,
            ReportRowKind::Account if row.has_children => PrintedRowStyle::Group,
            ReportRowKind::Account => PrintedRowStyle::Plain,
        },
        depth: row.depth,
        account: row.account.as_ref().map(|account| account.path.clone()),
        cells,
    }
}

/// A row's name: an account's own, or the words for a section, a line, a total or a check.
pub(crate) fn row_name(view: &ReportView, row: &ReportRow) -> String {
    if let Some(account) = &row.account {
        return if view.layout == ReportLayout::DebitCredit {
            account.path.clone()
        } else {
            account
                .path
                .rsplit(':')
                .next()
                .unwrap_or(&account.path)
                .to_owned()
        };
    }
    let words = match (row.kind, row.key.as_str()) {
        (ReportRowKind::Section, "assets") => "Assets",
        (ReportRowKind::Section, "liabilities") => "Liabilities",
        (ReportRowKind::Section, "equity") => "Equity",
        (ReportRowKind::Section, "income") => "Income",
        (ReportRowKind::Section, "expenses") => "Expenses",
        (ReportRowKind::Section, "day-to-day") => "Day to day",
        (ReportRowKind::Section, "other-assets") => "Other assets",
        (ReportRowKind::Section, "debts-and-equity") => "Debts and equity",
        (ReportRowKind::Section, "transfers") => "Savings and other accounts",
        (ReportRowKind::Section, "accounts") => "Accounts",
        (ReportRowKind::Total, "assets") => "Total assets",
        (ReportRowKind::Total, "liabilities") => "Total liabilities",
        (ReportRowKind::Total, "equity") => "Total equity",
        (ReportRowKind::Total, "income") => "Total income",
        (ReportRowKind::Total, "expenses") => "Total expenses",
        (ReportRowKind::Total, "day-to-day") => "Day to day, in all",
        (ReportRowKind::Total, "other-assets") => "Other assets, in all",
        (ReportRowKind::Total, "debts-and-equity") => "Debts and equity, in all",
        (ReportRowKind::Total, "transfers") => "Savings and other accounts, in all",
        (ReportRowKind::Total, "accounts") => "Totals",
        (ReportRowKind::Total, "net-worth") => "Net worth",
        (ReportRowKind::Total, "liabilities-and-equity") => "Liabilities and equity",
        (ReportRowKind::Total, "net-income") => "Net income",
        (ReportRowKind::Total, "net-change") => "Change in cash",
        (ReportRowKind::Line, "earnings") => "Earnings not yet closed",
        (ReportRowKind::Line, "opening-cash") => "Cash at the start",
        (ReportRowKind::Line, "closing-cash") => "Cash at the end",
        (ReportRowKind::Check, "difference") => "Assets less liabilities and equity",
        (ReportRowKind::Check, "cash-difference") => {
            "Cash at the start and its change, less cash at the end"
        }
        (ReportRowKind::Check, "debits-less-credits") => "Debits less credits",
        _ => row.key.as_str(),
    };
    words.to_owned()
}

fn text(text: &str) -> PrintedCell {
    PrintedCell {
        text: text.to_owned(),
        negative: false,
        amount: None,
        date: None,
    }
}

/// A figure as it reads, grouped in thousands and in brackets below nought.
pub(crate) fn shown(value: &str) -> String {
    let negative = value.starts_with('-');
    let magnitude = value.trim_start_matches('-');
    let (whole, fraction) = magnitude.split_once('.').unwrap_or((magnitude, ""));
    let mut grouped = String::with_capacity(whole.len() + whole.len() / 3);
    for (index, digit) in whole.chars().enumerate() {
        if index > 0 && (whole.len() - index) % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(digit);
    }
    if !fraction.is_empty() {
        grouped.push('.');
        grouped.push_str(fraction);
    }
    if negative {
        format!("({grouped})")
    } else {
        grouped
    }
}

fn figure_cell(value: &str, places: u8, unit: Option<String>) -> PrintedCell {
    PrintedCell {
        text: shown(value),
        negative: value.starts_with('-'),
        amount: Some(PrintedAmount {
            value: value.to_owned(),
            places,
            unit,
        }),
        date: None,
    }
}

/// Whether a figure that must be nought is, in words. Where accounts in other currencies were
/// left out, the notes below the table say why it differs.
fn check(view: &ReportView, value: &str) -> PrintedCell {
    if value
        .trim_start_matches('-')
        .chars()
        .all(|c| c == '0' || c == '.')
    {
        return text("Balances");
    }
    let amount = shown(value.trim_start_matches('-'));
    if view.notes.left_out.is_empty() {
        PrintedCell {
            negative: true,
            ..text(&format!("Out by {amount}"))
        }
    } else {
        text(&format!("Differs by {amount}"))
    }
}

fn notes(view: &ReportView) -> Vec<String> {
    let mut notes = Vec::new();
    for left_out in &view.notes.left_out {
        let code = &left_out.commodity.code;
        notes.push(if left_out.accounts == 1 {
            format!(
                "1 account in {code} is shown in {code} and not added into the totals, until prices come to Books."
            )
        } else {
            format!(
                "{} accounts in {code} are shown in {code} and not added into the totals, until prices come to Books.",
                left_out.accounts
            )
        });
    }
    if view.notes.closing_left_out {
        notes.push(
            "Closing entries in these dates are left out, as GnuCash leaves them out.".to_owned(),
        );
    }
    if view.notes.cash_lines_left_out {
        notes
            .push("Cash at the start and at the end are not worked out under a filter.".to_owned());
    }
    if !view.cash.is_empty() {
        let accounts: Vec<&str> = view
            .cash
            .iter()
            .map(|account| account.path.as_str())
            .collect();
        notes.push(format!("Counted as cash: {}", accounts.join(", ")));
    }
    if !view.notes.ignored.is_empty() {
        notes.push(format!(
            "Not understood, so left out: {}",
            view.notes.ignored.join(", ")
        ));
    }
    notes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_are_as_short_as_they_allow() {
        assert_eq!(range_label("2026-03-01", "2026-03-31"), "Mar 2026");
        assert_eq!(range_label("2026-01-01", "2026-12-31"), "2026");
        assert_eq!(range_label("2026-01-01", "2026-03-31"), "Jan – Mar 2026");
        assert_eq!(
            range_label("2025-11-01", "2026-02-28"),
            "Nov 2025 – Feb 2026"
        );
        assert_eq!(range_label("2024-02-01", "2024-02-29"), "Feb 2024");
        assert_eq!(
            range_label("2026-04-06", "2027-04-05"),
            "2026-04-06 to 2027-04-05"
        );
        assert_eq!(range_label("2026-11-21", "2026-11-21"), "2026-11-21");
    }

    #[test]
    fn figures_are_grouped_and_negatives_bracketed() {
        assert_eq!(shown("1234567.89"), "1,234,567.89");
        assert_eq!(shown("-50.00"), "(50.00)");
        assert_eq!(shown("100"), "100");
        assert_eq!(shown("-1000"), "(1,000)");
    }
}
