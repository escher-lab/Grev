//! Statements as files from the command line.
//!
//! The engine makes a file from a printed report that whoever asks puts together in their own
//! words, as the interface does with its words and the reader's locale. These are the command
//! line's: English, as the interface says it, with days written as YYYY-MM-DD and whole months
//! and years by name.

use books_app::api::{
    AccountKind, ColumnKind, CommodityKind, CommodityView, ExploreKey, ExploreMeasure,
    ExploreValue, ExploreView, Paper, PrintedAmount, PrintedCell, PrintedColumn, PrintedColumnKind,
    PrintedReport, PrintedRow, PrintedRowStyle, ReconcileState, ReconciledLine,
    ReconciliationReport, ReconciliationReportView, ReportColumn, ReportLayout, ReportMeasure,
    ReportRow, ReportRowKind, ReportView,
};
use jiff::ZonedDateTime;

use crate::day_in;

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
        "sales-tax" => "Sales tax, VAT or GST",
        "tax-lines" => "Tax lines",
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
    let holds: &CommodityView = row
        .account
        .as_ref()
        .map_or(&view.currency, |account| &account.commodity);
    // An account converted into the report's currency shows it; one left out, its own.
    let commodity = if row.converted { &view.currency } else { holds };
    let other = commodity.id != view.currency.id;
    let mut name = row_name(view, row);
    if holds.id != view.currency.id && name != holds.code {
        name = format!("{name} · {}", holds.code);
    }
    if row.left_out > 0 {
        let below = if row.left_out == 1 {
            "1 below left out".to_owned()
        } else {
            format!("{} below left out", row.left_out)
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
        return if matches!(view.layout, ReportLayout::DebitCredit | ReportLayout::Lines) {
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
        (ReportRowKind::Section, "sales") => "Sales",
        (ReportRowKind::Section, "tax-on-sales") => "Tax on sales",
        (ReportRowKind::Section, "purchases") => "Purchases",
        (ReportRowKind::Section, "tax-on-purchases") => "Tax on purchases",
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
        (ReportRowKind::Total, "sales") => "Total sales",
        (ReportRowKind::Total, "tax-on-sales") => "Total tax on sales",
        (ReportRowKind::Total, "purchases") => "Total purchases",
        (ReportRowKind::Total, "tax-on-purchases") => "Total tax on purchases",
        (ReportRowKind::Total, "tax-due") => "Tax due",
        (ReportRowKind::Total, "net-worth") => "Net worth",
        (ReportRowKind::Total, "liabilities-and-equity") => "Liabilities and equity",
        (ReportRowKind::Total, "net-income") => "Net income",
        (ReportRowKind::Total, "net-change") => "Change in cash",
        (ReportRowKind::Line, "earnings") => "Earnings not yet closed",
        (ReportRowKind::Line, "opening-cash") => "Cash at the start",
        (ReportRowKind::Line, "closing-cash") => "Cash at the end",
        (ReportRowKind::Line, "investment-gains") => "Gains on investments sold",
        (ReportRowKind::Line, "unrealized-investments") => "Unrealized gains on investments",
        (ReportRowKind::Line, "currency-gains") => "Gains on other currencies",
        (ReportRowKind::Line, "exchange-effect") => "Effect of exchange rates on cash",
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

/// Codes in words: `EUR`, `EUR and GBP`, `EUR, GBP and NWT`.
fn listed(codes: &[&str]) -> String {
    match codes {
        [] => String::new(),
        [only] => (*only).to_owned(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

/// What was converted, as a note begins: the currencies by code after `held` (`Accounts in`),
/// the securities by how many after `alone` (`Holdings of`) or, after currencies, `also`
/// (`holdings of`).
fn converted_words(converted: &[CommodityView], held: &str, alone: &str, also: &str) -> String {
    let currencies: Vec<&str> = converted
        .iter()
        .filter(|commodity| commodity.kind == CommodityKind::Currency)
        .map(|commodity| commodity.code.as_str())
        .collect();
    let count = converted.len() - currencies.len();
    let securities = if count == 1 {
        "1 security".to_owned()
    } else {
        format!("{count} securities")
    };
    match (currencies.is_empty(), count) {
        (false, 0) => format!("{held} {}", listed(&currencies)),
        (true, _) => format!("{alone} {securities}"),
        (false, _) => format!("{held} {} and {also} {securities}", listed(&currencies)),
    }
}

fn notes(view: &ReportView) -> Vec<String> {
    let mut notes = Vec::new();
    if !view.notes.converted.is_empty() {
        notes.push(format!(
            "{} are converted into {}: what they hold or owe at the prices and rates on each date, and what moved on each transaction's own date.",
            converted_words(&view.notes.converted, "Accounts in", "Holdings of", "holdings of"),
            view.currency.code
        ));
    }
    for left_out in &view.notes.left_out {
        let code = &left_out.commodity.code;
        let (count, are) = if left_out.accounts == 1 {
            ("1 account".to_owned(), "is")
        } else {
            (format!("{} accounts", left_out.accounts), "are")
        };
        notes.push(match &left_out.on {
            Some(on) => format!(
                "{count} in {code} {are} shown in {code} and not added into the totals: there is no rate or price on or before {on}."
            ),
            None => format!("{count} in {code} {are} shown in {code} and not added into the totals."),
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

/// An exploration as a file shows it, made on the day given.
pub(crate) fn exploration(view: &ExploreView, paper: Paper, made_on: &str) -> PrintedReport {
    let mut lines = vec![format!("{} to {}", view.from, view.to), explored(view)];
    if !view.filter.trim().is_empty() {
        lines.push(format!(
            "Only what the filter keeps: {}",
            view.filter.trim()
        ));
    }
    let count = view.measure == ExploreMeasure::Transactions;
    let mut columns: Vec<PrintedColumn> = view
        .rows
        .iter()
        .map(|dimension| PrintedColumn {
            head: dimension_words(dimension).to_owned(),
            group: None,
            kind: PrintedColumnKind::Text,
        })
        .collect();
    for head in &view.heads {
        columns.push(PrintedColumn {
            head: key_words(head),
            group: None,
            kind: PrintedColumnKind::Figure,
        });
    }
    columns.push(PrintedColumn {
        head: if view.heads.is_empty() {
            measure_words(view.measure).to_owned()
        } else {
            "Total".to_owned()
        },
        group: None,
        kind: PrintedColumnKind::Figure,
    });
    let figure = |value: &Option<String>| match value {
        None => text(""),
        Some(value) if count => figure_cell(value, 0, None),
        Some(value) => figure_cell(value, view.currency.scale, None),
    };
    let mut rows: Vec<PrintedRow> = view
        .lines
        .iter()
        .map(|line| {
            let mut cells: Vec<PrintedCell> =
                line.keys.iter().map(|key| text(&key_words(key))).collect();
            cells.extend(line.figures.iter().map(figure));
            PrintedRow {
                style: PrintedRowStyle::Plain,
                depth: 0,
                account: line.keys.iter().find_map(|key| match &key.value {
                    ExploreValue::Account(account) => Some(account.account.path.clone()),
                    _ => None,
                }),
                cells,
            }
        })
        .collect();
    let mut cells = vec![text("Total")];
    cells.extend(view.rows.iter().skip(1).map(|_| text("")));
    cells.extend(view.totals.iter().map(figure));
    rows.push(PrintedRow {
        style: PrintedRowStyle::Total,
        depth: 0,
        account: None,
        cells,
    });
    PrintedReport {
        title: "Exploration".to_owned(),
        lines,
        columns,
        rows,
        notes: explore_notes(view),
        footer: format!("Made by Books on {made_on} · Page {{page}} of {{pages}}"),
        paper,
    }
}

/// What an exploration adds up, and over which accounts, in words.
pub(crate) fn explored(view: &ExploreView) -> String {
    let accounts = if view.accounts.is_empty() {
        "every account".to_owned()
    } else {
        view.accounts
            .iter()
            .map(|account| account.path.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    };
    let mut by: Vec<&str> = view.rows.iter().map(|row| dimension_words(row)).collect();
    if let Some(columns) = &view.columns {
        by.push(dimension_words(columns));
    }
    format!(
        "{} in {}, by {}, in {}",
        measure_words(view.measure),
        accounts,
        by.join(" and ").to_lowercase(),
        view.currency.code
    )
}

pub(crate) fn measure_words(measure: ExploreMeasure) -> &'static str {
    match measure {
        ExploreMeasure::Total => "Total",
        ExploreMeasure::MoneyIn => "Money in",
        ExploreMeasure::MoneyOut => "Money out",
        ExploreMeasure::Transactions => "Transactions",
        ExploreMeasure::Average => "Average",
    }
}

pub(crate) fn dimension_words(dimension: &str) -> &str {
    match dimension {
        "account" => "Account",
        "account:1" => "Account, top level",
        "account:2" => "Account, second level",
        "account:3" => "Account, third level",
        "other" => "Other account",
        "description" => "Description",
        "year" => "Year",
        "quarter" => "Quarter",
        "month" => "Month",
        "state" => "State",
        "document" => "Document",
        other => other,
    }
}

/// A row's or column's group in words.
pub(crate) fn key_words(key: &ExploreKey) -> String {
    match &key.value {
        ExploreValue::Account(account) => account.account.path.clone(),
        ExploreValue::Other(account) => account.path.clone(),
        ExploreValue::Several => "Split among several".to_owned(),
        ExploreValue::NoOther => "No other account".to_owned(),
        ExploreValue::Description(description) if description.text.is_empty() => {
            "(no description)".to_owned()
        }
        ExploreValue::Description(description) => description.text.clone(),
        ExploreValue::Period(period) => range_label(&period.from, &period.to),
        ExploreValue::State(state) => match state.state {
            ReconcileState::Unreconciled => "Not cleared",
            ReconcileState::Cleared => "Cleared",
            ReconcileState::Reconciled => "Reconciled",
        }
        .to_owned(),
        ExploreValue::Document(document) => if document.linked {
            "With a document"
        } else {
            "Without a document"
        }
        .to_owned(),
        ExploreValue::Contact(contact) => contact.name.clone(),
        ExploreValue::NoContact => "No contact".to_owned(),
        ExploreValue::Rest(rest) => format!("{} more", rest.count),
    }
}

pub(crate) fn explore_notes(view: &ExploreView) -> Vec<String> {
    let mut notes = Vec::new();
    if !view.notes.converted.is_empty() {
        notes.push(format!(
            "{} are converted into {} on their own dates.",
            converted_words(&view.notes.converted, "Entries in", "Entries in", "in"),
            view.currency.code
        ));
    }
    for left_out in &view.notes.left_out {
        let code = &left_out.commodity.code;
        let (count, are) = if left_out.entries == 1 {
            ("1 entry".to_owned(), "is")
        } else {
            (format!("{} entries", left_out.entries), "are")
        };
        notes.push(match &left_out.on {
            Some(on) => {
                format!("{count} in {code} {are} not added in: there is no rate on or before {on}.")
            }
            None => format!(
                "{count} in {code} {are} not added in: the figures are in {}.",
                view.currency.code
            ),
        });
    }
    if view.notes.closing_left_out > 0 {
        notes.push(
            "Closing entries in these dates are left out, as an income statement leaves them out."
                .to_owned(),
        );
    }
    if view.notes.rows_together > 0 {
        notes.push(format!(
            "The {} smallest rows are put together as one.",
            view.notes.rows_together
        ));
    }
    if view.notes.columns_together > 0 {
        notes.push(format!(
            "The {} smallest columns are put together as one.",
            view.notes.columns_together
        ));
    }
    if !view.notes.ignored.is_empty() {
        notes.push(format!(
            "Not understood, so left out: {}",
            view.notes.ignored.join(", ")
        ));
    }
    notes
}

/// What adds to an account's balance and what takes off it, in the words its statement uses.
fn movements(kind: AccountKind) -> (&'static str, &'static str) {
    match kind {
        AccountKind::Asset => ("Money in", "Money out"),
        AccountKind::Liability => ("Charges", "Payments"),
        _ => ("Added", "Taken off"),
    }
}

/// How a reconciliation's statement balance comes to the book's, line by line, in words, each
/// figure as the account reads.
pub(crate) fn reconciliation_summary(
    report: &ReconciliationReport,
    kind: AccountKind,
) -> Vec<(String, String)> {
    let date = &report.statement_date;
    let (added, taken_off) = movements(kind);
    let mut lines = vec![
        ("Reconciled before".to_owned(), report.opening.clone()),
        (format!("{added} on the statement"), report.added.clone()),
        (
            format!("{taken_off} on the statement"),
            report.taken_off.clone(),
        ),
        (
            format!("Statement balance on {date}"),
            report.closing.clone(),
        ),
        (
            format!("{added} not yet on the statement"),
            report.outstanding_added.clone(),
        ),
        (
            format!("{taken_off} not yet on the statement"),
            report.outstanding_taken_off.clone(),
        ),
    ];
    if !report
        .booked_later
        .trim_start_matches('-')
        .trim_matches(['0', '.'])
        .is_empty()
    {
        lines.push((
            "On the statement, dated later in the book".to_owned(),
            report.booked_later.clone(),
        ));
    }
    lines.push((
        format!("Balance in the book on {date}"),
        report.book_balance.clone(),
    ));
    lines
}

/// A reconciliation as a file shows it, made now, where the reader is; `None` where nothing has
/// been reconciled.
pub(crate) fn reconciliation(
    view: &ReconciliationReportView,
    paper: Paper,
    now: &ZonedDateTime,
) -> Option<PrintedReport> {
    let account = view.account.as_ref()?;
    let report = view.report.as_ref()?;
    let made_on = now.date();
    let places = account.commodity.scale;
    let columns = vec![
        PrintedColumn {
            head: "Date".to_owned(),
            group: None,
            kind: PrintedColumnKind::Text,
        },
        PrintedColumn {
            head: "Description".to_owned(),
            group: None,
            kind: PrintedColumnKind::Text,
        },
        PrintedColumn {
            head: "Amount".to_owned(),
            group: None,
            kind: PrintedColumnKind::Figure,
        },
    ];
    let row = |style: PrintedRowStyle, date: &str, words: &str, figure: Option<&str>| {
        // A section's heading is its first cell, which the page sets across the table.
        let (first, second) = if style == PrintedRowStyle::Section {
            (words, "")
        } else {
            (date, words)
        };
        PrintedRow {
            style,
            depth: 0,
            account: None,
            cells: vec![
                text(first),
                text(second),
                figure.map_or_else(|| text(""), |figure| figure_cell(figure, places, None)),
            ],
        }
    };
    let mut rows = vec![row(
        PrintedRowStyle::Section,
        "",
        "From the statement to the book",
        None,
    )];
    for (words, figure) in reconciliation_summary(report, account.kind) {
        let style = if words.starts_with("Statement balance") || words.starts_with("Balance in") {
            PrintedRowStyle::Total
        } else {
            PrintedRowStyle::Plain
        };
        rows.push(row(style, "", &words, Some(&figure)));
    }
    rows.push(PrintedRow {
        style: PrintedRowStyle::Check,
        depth: 0,
        account: None,
        cells: vec![
            text(""),
            text("Statement and book"),
            if report
                .difference
                .trim_start_matches('-')
                .trim_matches(['0', '.'])
                .is_empty()
            {
                text("Agree")
            } else {
                PrintedCell {
                    negative: true,
                    ..text(&format!("Differ by {}", shown(&report.difference)))
                }
            },
        ],
    });
    let listed = |rows: &mut Vec<PrintedRow>, title: &str, lines: &[ReconciledLine]| {
        rows.push(row(PrintedRowStyle::Section, "", title, None));
        if lines.is_empty() {
            rows.push(row(PrintedRowStyle::Plain, "", "None", None));
        }
        for line in lines {
            let mut words = line.description.clone();
            if let Some(later) = &line.reconciled_on {
                words = format!("{words} (on the statement of {later})");
            }
            rows.push(row(
                PrintedRowStyle::Plain,
                &line.date,
                &words,
                Some(&line.amount),
            ));
        }
    };
    listed(&mut rows, "On the statement", &report.covered);
    listed(
        &mut rows,
        &format!("Not yet on the statement on {}", report.statement_date),
        &report.outstanding,
    );
    let mut notes = Vec::new();
    if report.changed {
        notes.push(
            "A transaction this reconciliation covered has been changed or deleted since."
                .to_owned(),
        );
    }
    notes.push(format!(
        "Amounts are as the account reads: {}, and {} in brackets. Finished by {} on {}.",
        movements(account.kind).0.to_lowercase(),
        movements(account.kind).1.to_lowercase(),
        report.finished_by,
        day_in(&report.finished_at, now.time_zone())
    ));
    Some(PrintedReport {
        title: format!("Reconciliation of {}", account.path),
        lines: vec![format!("Statement of {}", report.statement_date)],
        columns,
        rows,
        notes,
        footer: format!("Made by Books on {made_on} · Page {{page}} of {{pages}}"),
        paper,
    })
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
    fn a_reconciliation_says_the_day_it_was_finished_where_the_reader_is() {
        let account = serde_json::json!({
            "id": "checking",
            "path": "Assets:Checking",
            "kind": "asset",
            "commodity": {
                "id": "usd", "kind": "currency", "code": "USD", "name": "US dollar", "scale": 2,
            },
        });
        // Finished at half past eight in the evening on 22 December in New York.
        let view = serde_json::from_value(serde_json::json!({
            "accounts": [account],
            "account": account,
            "reconciliations": [],
            "report": {
                "id": "november",
                "statementDate": "2026-11-30",
                "opening": "0.00",
                "closing": "0.00",
                "added": "0.00",
                "takenOff": "0.00",
                "covered": [],
                "outstanding": [],
                "outstandingAdded": "0.00",
                "outstandingTakenOff": "0.00",
                "bookedLater": "0.00",
                "bookBalance": "0.00",
                "difference": "0.00",
                "changed": false,
                "finishedAt": "2026-12-23T01:30:00.1234567Z",
                "finishedBy": "owner",
                "statementFile": null,
                "document": null,
            },
        }))
        .unwrap();
        let now = "2026-12-22T21:00:00-05:00[America/New_York]"
            .parse()
            .unwrap();
        let printed = reconciliation(&view, Paper::A4, &now).unwrap();
        let last = printed.notes.last().unwrap();
        assert!(last.ends_with("Finished by owner on 2026-12-22."), "{last}");
        assert!(printed.footer.starts_with("Made by Books on 2026-12-22 "));
    }

    #[test]
    fn figures_are_grouped_and_negatives_bracketed() {
        assert_eq!(shown("1234567.89"), "1,234,567.89");
        assert_eq!(shown("-50.00"), "(50.00)");
        assert_eq!(shown("100"), "100");
        assert_eq!(shown("-1000"), "(1,000)");
    }
}
