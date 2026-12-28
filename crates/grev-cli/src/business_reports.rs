//! The business reports and letters from the command line.
//!
//! The engine works each report out; here it is set out once, in the command line's own words,
//! as a printed report. That is made into a file where one is asked for, and otherwise laid out
//! as columns of text, so the terminal and the file say the same. The letters, statements of
//! account and reminders, are set by the engine in the contact's language and written where
//! asked; a reminder sent is recorded, with its letter kept with the book.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use grev_app::App;
use grev_app::api::{
    AgeBasis, AgeingView, BusinessReportBody, BusinessReportKind, BusinessReportQuery,
    BusinessReportView, ByContactReport, Command, CommandResult, InvoiceSide, JobLink,
    JobProfitReport, JournalReport, Paper, PrintedCell, PrintedColumn, PrintedReport, PrintedRow,
    PrintedRowStyle, RemindersQuery, RemindersView, ReportFileQuery, SalesTaxReport, SendReminder,
    StatementLetterQuery, StatementReport, TaxByCodeReport, TaxLink, UntaxedReason, UntaxedRef,
};
use serde::Serialize;

use crate::invest_reports::{day, figure, figures, render, row, section, text, texts};
use crate::printed::{range_label, shown};
use crate::{Failure, FileArgument, PaperArgument, WrittenFile, open, print};

/// A business report's name.
pub(crate) fn title(kind: BusinessReportKind) -> &'static str {
    match kind {
        BusinessReportKind::ReceivablesAgeing => "Receivables ageing",
        BusinessReportKind::PayablesAgeing => "Payables ageing",
        BusinessReportKind::ContactStatement => "Statement of account",
        BusinessReportKind::SalesByCustomer => "Sales by customer",
        BusinessReportKind::PurchasesBySupplier => "Purchases by supplier",
        BusinessReportKind::SalesTaxByJurisdiction => "Sales tax by jurisdiction",
        BusinessReportKind::TaxByCode => "Tax by code",
        BusinessReportKind::JobProfit => "Job profit",
        BusinessReportKind::InvoiceJournal => "Invoice journal",
    }
}

fn write_out(out: &Path, bytes: &[u8]) -> Result<WrittenFile, Failure> {
    std::fs::write(out, bytes)
        .map_err(|error| Failure::usage(&format!("could not write {}: {error}", out.display())))?;
    Ok(WrittenFile {
        path: out.display().to_string(),
        bytes: bytes.len(),
    })
}

/// Works out a business report and shows it, or writes it to a file.
pub(crate) fn run(
    app: &mut App,
    query: &BusinessReportQuery,
    json: bool,
    time: bool,
    format: Option<FileArgument>,
    out: &Option<PathBuf>,
    paper: PaperArgument,
) -> Result<ExitCode, Failure> {
    if query.report == BusinessReportKind::ContactStatement && query.contact.is_none() {
        return Err(Failure::usage(
            "say whose statement it is, by name, number or id, with --contact",
        ));
    }
    let started = std::time::Instant::now();
    let view = app.business_report_view(query)?;
    let seconds = started.elapsed().as_secs_f64();
    let made_on = jiff::ZonedDateTime::now().date().to_string();
    if let (Some(format), Some(out)) = (format, out) {
        let report = printed(&view, paper.into(), &made_on);
        app.set_printer(std::sync::Arc::new(grev_print::Printer::new()));
        let bytes = app.report_file(&ReportFileQuery {
            format: format.into(),
            report,
        })?;
        let written = write_out(out, &bytes)?;
        print(json, &written, || {
            format!("Wrote {} ({} bytes).\n", written.path, written.bytes)
        });
        return Ok(ExitCode::SUCCESS);
    }
    print(json, &view, || {
        let mut text = render(&printed(&view, paper.into(), &made_on));
        if time {
            let _ = writeln!(text, "\nWorked out in {:.1} ms.", seconds * 1000.0);
        }
        text
    });
    Ok(ExitCode::SUCCESS)
}

// ---------------------------------------------------------------------------------------
// Words
// ---------------------------------------------------------------------------------------

fn link_words(link: &TaxLink) -> String {
    if link.name.is_empty() || link.name == link.code {
        link.code.clone()
    } else {
        format!("{} · {}", link.code, link.name)
    }
}

fn job_words(job: &JobLink) -> String {
    if job.number.is_empty() {
        job.name.clone()
    } else {
        format!("{} {}", job.number, job.name)
    }
}

/// Why nothing was charged, as a row of the sales tax report says it. The US pack's reasons
/// are given their names; a reason typed is given as typed.
/// Why no tax was charged on the sales to list, as it is typed.
pub(crate) fn untaxed_asked(text: &str) -> Result<UntaxedRef, String> {
    let text = text.trim();
    let given = |what: &str| (!what.trim().is_empty()).then(|| what.trim().to_owned());
    if text.eq_ignore_ascii_case("none") {
        return Ok(UntaxedRef::NoCode);
    }
    let asked = match text.split_once(':') {
        Some(("exempt", reason)) => given(reason).map(|reason| UntaxedRef::Exemption { reason }),
        Some(("code", code)) => given(code).map(|code| UntaxedRef::Code { code }),
        _ => None,
    };
    asked.ok_or_else(|| {
        "say exempt: and a reason, code: and a tax code, or none, such as exempt:resale".to_owned()
    })
}

fn untaxed_words(reason: &UntaxedReason) -> String {
    match reason {
        UntaxedReason::Exemption { reason } => {
            let named = match reason.as_str() {
                "resale" => "resale",
                "government" => "a government buyer",
                "nonprofit" => "a non-profit organization",
                "manufacturing" => "manufacturing",
                "agriculture" => "agriculture",
                "other" => "another reason",
                typed => typed,
            };
            format!("Exempt: {named}")
        }
        UntaxedReason::Code { code } => format!("Under {}, which charges nothing", code.code),
        UntaxedReason::NoCode => "No tax code".to_owned(),
    }
}

/// Whether a figure, as decimal text, is nought.
fn is_zero(value: &str) -> bool {
    value
        .trim_start_matches('-')
        .chars()
        .all(|character| character == '0' || character == '.')
}

/// The figure in a cell, or a count.
fn amount(value: &str) -> PrintedCell {
    figure(Some(value), None)
}

fn count(value: u32) -> PrintedCell {
    figure(Some(&value.to_string()), None)
}

/// What the report covers, in words.
fn dates(view: &BusinessReportView) -> String {
    match &view.from {
        Some(from) => range_label(from, &view.to),
        None if view.report.is_as_of() => format!("On {}", view.to),
        None => format!("Everything up to {}", view.to),
    }
}

/// The currency a report's figures are in: said once under the title where there is one, and
/// otherwise as a heading over each currency's rows.
fn in_currencies(codes: &[&str], lines: &mut Vec<String>) -> bool {
    match codes {
        [one] => {
            lines.push(format!("In {one}"));
            false
        }
        _ => true,
    }
}

// ---------------------------------------------------------------------------------------
// The reports
// ---------------------------------------------------------------------------------------

/// A business report as a file shows it, made on the day given.
pub(crate) fn printed(view: &BusinessReportView, paper: Paper, made_on: &str) -> PrintedReport {
    let mut lines = vec![dates(view)];
    if let Some(contact) = &view.contact {
        lines.push(contact.name.clone());
    }
    match (view.report, view.side) {
        (BusinessReportKind::InvoiceJournal, Some(InvoiceSide::Sales)) => {
            lines.push("Sales only".to_owned());
        }
        (BusinessReportKind::InvoiceJournal, Some(InvoiceSide::Purchases)) => {
            lines.push("Purchases only".to_owned());
        }
        (BusinessReportKind::ContactStatement, Some(InvoiceSide::Purchases)) => {
            lines.push("What the business owes them".to_owned());
        }
        _ => {}
    }
    if let Some(code) = &view.tax_code {
        lines.push(format!("Taxed under {}", link_words(code)));
    }
    if let Some(rate) = &view.jurisdiction {
        lines.push(format!("Taxed by {}", link_words(rate)));
    }
    if let Some(reason) = &view.untaxed {
        lines.push(untaxed_words(reason));
    }
    if view.no_tax_code {
        lines.push("Under no tax code".to_owned());
    }
    if let Some(job) = &view.job {
        lines.push(format!("For the job {}", job_words(job)));
    }
    let mut notes = Vec::new();
    let (columns, rows) = match &view.body {
        BusinessReportBody::Ageing(report) => ageing(report, &mut lines, &mut notes),
        BusinessReportBody::Statement(report) => statement(view, report, &mut lines, &mut notes),
        BusinessReportBody::ByContact(report) => by_contact(report, &mut lines, &mut notes),
        BusinessReportBody::SalesTax(report) => sales_tax(report, &mut lines, &mut notes),
        BusinessReportBody::TaxByCode(report) => tax_by_code(report, &mut lines, &mut notes),
        BusinessReportBody::JobProfit(report) => {
            lines.push(format!("In {}", view.currency.code));
            job_profit(report, &mut notes)
        }
        BusinessReportBody::Journal(report) => journal(view, report, &mut lines, &mut notes),
        BusinessReportBody::ChooseContact => {
            notes.push("Choose whose statement it is.".to_owned());
            (texts(&[""]), Vec::new())
        }
    };
    PrintedReport {
        title: title(view.report).to_owned(),
        lines,
        columns,
        rows,
        notes,
        footer: format!("Made by Grev on {made_on} · Page {{page}} of {{pages}}"),
        paper,
    }
}

const BUCKETS: [&str; 4] = [
    "1 to 30 days",
    "31 to 60 days",
    "61 to 90 days",
    "Over 90 days",
];

/// Ageing's buckets by due date, as a sentence lists what is owed in them.
const OWED: [&str; 5] = [
    "not yet due",
    "1 to 30 days overdue",
    "31 to 60 days overdue",
    "61 to 90 days overdue",
    "over 90 days overdue",
];

fn ageing(
    report: &AgeingView,
    lines: &mut Vec<String>,
    notes: &mut Vec<String>,
) -> (Vec<PrintedColumn>, Vec<PrintedRow>) {
    let (first, oldest) = match report.basis {
        AgeBasis::Due => ("Not yet due", "Oldest due"),
        AgeBasis::Issued => ("Today", "Oldest issued"),
    };
    lines.push(match report.basis {
        AgeBasis::Due => "Days past due".to_owned(),
        AgeBasis::Issued => "Days since issued".to_owned(),
    });
    let mut columns = texts(&["Contact"]);
    let mut heads = vec![first];
    heads.extend(BUCKETS);
    heads.extend(["Credit", "Total"]);
    columns.extend(figures(&heads));
    columns.extend(texts(&[oldest]));
    let width = columns.len();
    let codes: Vec<&str> = report
        .groups
        .iter()
        .map(|group| group.currency.code.as_str())
        .collect();
    let headed = in_currencies(&codes, lines);
    let mut rows = Vec::new();
    for group in &report.groups {
        if headed {
            rows.push(section(&format!("In {}", group.currency.code), width));
        }
        for line in &group.rows {
            let name = if line.contact_name.is_empty() {
                "(no contact)"
            } else {
                line.contact_name.as_str()
            };
            let mut cells = vec![text(name)];
            cells.extend(line.buckets.iter().map(|value| amount(value)));
            cells.push(amount(&line.credit));
            cells.push(amount(&line.total));
            cells.push(line.oldest.as_deref().map_or_else(|| text(""), day));
            rows.push(row(PrintedRowStyle::Plain, 0, cells));
        }
        let mut cells = vec![text("Total")];
        cells.extend(group.total.buckets.iter().map(|value| amount(value)));
        cells.push(amount(&group.total.credit));
        cells.push(amount(&group.total.total));
        cells.push(text(""));
        rows.push(row(PrintedRowStyle::Total, 0, cells));
    }
    if report.groups.iter().all(|group| group.rows.is_empty()) {
        notes.push(format!("Nothing was open on {}.", report.on));
    }
    (columns, rows)
}

fn statement(
    view: &BusinessReportView,
    report: &StatementReport,
    lines: &mut Vec<String>,
    notes: &mut Vec<String>,
) -> (Vec<PrintedColumn>, Vec<PrintedRow>) {
    // Most transactions say only whom they are with, which the engine leaves out; a column of
    // nothing is left out too.
    let described = report
        .accounts
        .iter()
        .flat_map(|account| &account.lines)
        .any(|line| !line.description.is_empty());
    let mut columns = texts(&["Date", "What", "Number"]);
    if described {
        columns.extend(texts(&["Description"]));
    }
    columns.extend(texts(&["Due"]));
    columns.extend(figures(&["Amount", "Balance"]));
    let width = columns.len();
    let codes: Vec<&str> = report
        .accounts
        .iter()
        .map(|account| account.currency.code.as_str())
        .collect();
    let headed = in_currencies(&codes, lines);
    let before = view.from.as_deref().unwrap_or(&view.to);
    let mut rows = Vec::new();
    for account in &report.accounts {
        if headed {
            rows.push(section(
                &format!("In {}: {}", account.currency.code, account.account.path),
                width,
            ));
        }
        let mut cells = vec![text(&format!("Owed before {before}"))];
        cells.extend((1..width - 1).map(|_| text("")));
        cells.push(amount(&account.before));
        rows.push(row(PrintedRowStyle::Line, 0, cells));
        for line in &account.lines {
            let mut cells = vec![
                day(&line.date),
                text(crate::payments::kind_words(line.kind)),
                text(&line.number),
            ];
            if described {
                cells.push(text(&line.description));
            }
            cells.extend([
                line.due.as_deref().map_or_else(|| text(""), day),
                amount(&line.amount),
                amount(&line.balance),
            ]);
            rows.push(row(PrintedRowStyle::Plain, 0, cells));
        }
        let mut cells = vec![text(&format!("Owed on {}", view.to))];
        cells.extend((1..width - 1).map(|_| text("")));
        cells.push(amount(&account.after));
        rows.push(row(PrintedRowStyle::Total, 0, cells));

        let open: Vec<String> = account
            .buckets
            .iter()
            .zip(OWED)
            .filter(|(value, _)| !is_zero(value))
            .map(|(value, words)| format!("{} {words}", shown(value)))
            .collect();
        let currency = if headed {
            format!(" in {}", account.currency.code)
        } else {
            String::new()
        };
        if open.is_empty() {
            notes.push(format!("Nothing was owed{currency} on {}.", view.to));
        } else {
            notes.push(format!(
                "What was owed{currency} on {}, by due date: {}.",
                view.to,
                open.join(", ")
            ));
        }
        if !is_zero(&account.credit) {
            notes.push(format!(
                "Credits of {}{currency} wait to be set against something.",
                shown(account.credit.trim_start_matches('-'))
            ));
        }
    }
    if report.accounts.is_empty() {
        notes.push(format!(
            "{} has had nothing in their account up to {}.",
            report.contact.name, view.to
        ));
    }
    (columns, rows)
}

fn by_contact(
    report: &ByContactReport,
    lines: &mut Vec<String>,
    notes: &mut Vec<String>,
) -> (Vec<PrintedColumn>, Vec<PrintedRow>) {
    let sales = report.side == InvoiceSide::Sales;
    let mut columns = texts(&[if sales { "Customer" } else { "Supplier" }]);
    columns.extend(figures(&["Documents", "Net", "Tax", "Total"]));
    if sales {
        columns.extend(figures(&["Costs charged on", "Margin"]));
    }
    let width = columns.len();
    let codes: Vec<&str> = report
        .groups
        .iter()
        .map(|group| group.currency.code.as_str())
        .collect();
    let headed = in_currencies(&codes, lines);
    let mut rows = Vec::new();
    for group in &report.groups {
        if headed {
            rows.push(section(&format!("In {}", group.currency.code), width));
        }
        for line in group.rows.iter().chain([&group.total]) {
            let mut cells = vec![text(
                line.contact
                    .as_ref()
                    .map_or("Total", |contact| contact.name.as_str()),
            )];
            cells.extend([
                count(line.documents),
                amount(&line.net),
                amount(&line.tax),
                amount(&line.total),
            ]);
            if sales {
                cells.push(figure(line.costs.as_deref(), None));
                cells.push(figure(line.margin.as_deref(), None));
            }
            let style = if line.contact.is_some() {
                PrintedRowStyle::Plain
            } else {
                PrintedRowStyle::Total
            };
            rows.push(row(style, 0, cells));
        }
    }
    if report.groups.iter().all(|group| group.rows.is_empty()) {
        notes.push(if sales {
            "Nothing was invoiced over these dates.".to_owned()
        } else {
            "Nothing was billed over these dates.".to_owned()
        });
    }
    (columns, rows)
}

fn sales_tax(
    report: &SalesTaxReport,
    lines: &mut Vec<String>,
    notes: &mut Vec<String>,
) -> (Vec<PrintedColumn>, Vec<PrintedRow>) {
    let mut columns = texts(&["Jurisdiction", "Rate"]);
    columns.extend(figures(&["Documents", "Sales", "Tax"]));
    let width = columns.len();
    let codes: Vec<&str> = report
        .groups
        .iter()
        .map(|group| group.currency.code.as_str())
        .collect();
    let headed = in_currencies(&codes, lines);
    let mut rows = Vec::new();
    for group in &report.groups {
        if headed {
            rows.push(section(&format!("In {}", group.currency.code), width));
        }
        if !group.jurisdictions.is_empty() {
            rows.push(section("Taxed", width));
        }
        for line in &group.jurisdictions {
            let rate = line
                .percents
                .iter()
                .map(|percent| format!("{percent}%"))
                .collect::<Vec<_>>()
                .join(", ");
            rows.push(row(
                PrintedRowStyle::Plain,
                1,
                vec![
                    text(&link_words(&line.rate)),
                    text(&rate),
                    count(line.documents),
                    amount(&line.taxable),
                    amount(&line.tax),
                ],
            ));
        }
        if !group.untaxed.is_empty() {
            rows.push(section("Not taxed", width));
        }
        for line in &group.untaxed {
            rows.push(row(
                PrintedRowStyle::Plain,
                1,
                vec![
                    text(&untaxed_words(&line.reason)),
                    text(""),
                    count(line.documents),
                    amount(&line.amount),
                    text(""),
                ],
            ));
        }
        let summary = |words: &str, sales: &str, tax: Option<&str>, style| {
            row(
                style,
                0,
                vec![
                    text(words),
                    text(""),
                    text(""),
                    amount(sales),
                    figure(tax, None),
                ],
            )
        };
        rows.push(summary(
            "Taxable sales",
            &group.taxable,
            None,
            PrintedRowStyle::Line,
        ));
        rows.push(summary(
            "Sales not taxed",
            &group.untaxed_total,
            None,
            PrintedRowStyle::Line,
        ));
        rows.push(summary(
            "All sales",
            &group.sales,
            Some(&group.tax),
            PrintedRowStyle::Total,
        ));
    }
    notes.push(
        "A sale taxed by more than one jurisdiction is counted under each, but once in the \
         taxable sales."
            .to_owned(),
    );
    (columns, rows)
}

fn tax_by_code(
    report: &TaxByCodeReport,
    lines: &mut Vec<String>,
    notes: &mut Vec<String>,
) -> (Vec<PrintedColumn>, Vec<PrintedRow>) {
    let mut columns = texts(&["Tax code"]);
    columns.extend(figures(&[
        "Sales",
        "Tax on sales",
        "Purchases",
        "Tax on purchases",
        "Reclaimed",
    ]));
    let width = columns.len();
    let codes: Vec<&str> = report
        .groups
        .iter()
        .map(|group| group.currency.code.as_str())
        .collect();
    let headed = in_currencies(&codes, lines);
    let mut rows = Vec::new();
    for group in &report.groups {
        if headed {
            rows.push(section(&format!("In {}", group.currency.code), width));
        }
        for line in group.rows.iter().chain([&group.total]) {
            let name = match (&line.code, line.total) {
                (_, true) => "Total".to_owned(),
                (Some(code), false) => link_words(code),
                (None, false) => "No tax code".to_owned(),
            };
            let style = if line.total {
                PrintedRowStyle::Total
            } else {
                PrintedRowStyle::Plain
            };
            rows.push(row(
                style,
                0,
                vec![
                    text(&name),
                    amount(&line.sales_net),
                    amount(&line.sales_tax),
                    amount(&line.purchases_net),
                    amount(&line.purchases_tax),
                    amount(&line.reclaimed),
                ],
            ));
        }
    }
    notes.push(
        "Tax on purchases that is reclaimed is kept in an account of its own; the rest is part \
         of what the purchases cost."
            .to_owned(),
    );
    (columns, rows)
}

fn job_profit(
    report: &JobProfitReport,
    notes: &mut Vec<String>,
) -> (Vec<PrintedColumn>, Vec<PrintedRow>) {
    let mut columns = texts(&["Job", "Contact"]);
    columns.extend(figures(&["Income", "Costs", "Margin"]));
    let mut rows = Vec::new();
    for line in report.rows.iter().chain([&report.total]) {
        let name = match &line.job {
            Some(job) if line.open => job_words(job),
            Some(job) => format!("{} (closed)", job_words(job)),
            None => "Total".to_owned(),
        };
        let style = if line.job.is_some() {
            PrintedRowStyle::Plain
        } else {
            PrintedRowStyle::Total
        };
        rows.push(row(
            style,
            0,
            vec![
                text(&name),
                text(
                    line.contact
                        .as_ref()
                        .map_or("", |contact| contact.name.as_str()),
                ),
                amount(&line.income),
                amount(&line.costs),
                amount(&line.margin),
            ],
        ));
    }
    if report.rows.is_empty() {
        notes.push("No document names a job.".to_owned());
    }
    if report.other_currencies > 0 {
        notes.push(format!(
            "{} document(s) in other currencies are left out.",
            report.other_currencies
        ));
    }
    notes.push(
        "Income is invoices less credit notes, and costs are bills and vouchers less \
         suppliers' credits, each before tax."
            .to_owned(),
    );
    (columns, rows)
}

fn journal(
    view: &BusinessReportView,
    report: &JournalReport,
    lines: &mut Vec<String>,
    notes: &mut Vec<String>,
) -> (Vec<PrintedColumn>, Vec<PrintedRow>) {
    // Drilled into from a tax report, each document shows what was taxed and its tax, or what
    // was not, which add up to the row it came from, beside its own total; what was settled is
    // beside the point.
    let by_tax = report.by_tax;
    let untaxed = view.untaxed.is_some() || view.no_tax_code;
    let mut columns = texts(&[
        if by_tax { "Tax point" } else { "Date" },
        "Number",
        "What",
        "Contact",
    ]);
    if untaxed {
        columns.extend(figures(&["Not taxed", "Document total"]));
    } else if by_tax {
        columns.extend(figures(&["Taxed", "Tax", "Document total"]));
    } else {
        columns.extend(figures(&["Net", "Tax", "Total", "Settled", "Open"]));
    }
    let width = columns.len();
    let codes: Vec<&str> = report
        .groups
        .iter()
        .map(|group| group.currency.code.as_str())
        .collect();
    let headed = in_currencies(&codes, lines);
    let mut rows = Vec::new();
    for group in &report.groups {
        if headed {
            rows.push(section(&format!("In {}", group.currency.code), width));
        }
        for line in &group.rows {
            let mut cells = vec![
                day(if by_tax {
                    &line.tax_point
                } else {
                    &line.invoice.date
                }),
                text(&line.invoice.number),
                text(crate::invoices::kind_words(line.invoice.kind)),
                text(&line.contact.name),
                amount(&line.net),
            ];
            if !untaxed {
                cells.push(amount(&line.tax));
            }
            cells.push(amount(&line.total));
            if !by_tax {
                cells.push(amount(&line.settled));
                cells.push(amount(&line.open));
            }
            rows.push(row(PrintedRowStyle::Plain, 0, cells));
        }
        let total = &group.total;
        let documents = if total.documents == 1 {
            "1 document".to_owned()
        } else {
            format!("{} documents", total.documents)
        };
        let mut cells = vec![
            text("Total"),
            text(""),
            text(""),
            text(&documents),
            amount(&total.net),
        ];
        if !untaxed {
            cells.push(amount(&total.tax));
        }
        cells.push(amount(&total.total));
        if !by_tax {
            cells.push(amount(&total.settled));
            cells.push(amount(&total.open));
        }
        rows.push(row(PrintedRowStyle::Total, 0, cells));
    }
    if view.no_tax_code {
        notes.push(
            "Not taxed is the part of each document that has no tax code, dated by its tax point."
                .to_owned(),
        );
    } else if untaxed {
        notes.push(
            "Not taxed is the part of each document that no tax was charged on for this reason, \
             dated by its tax point."
                .to_owned(),
        );
    } else if by_tax {
        let what = view
            .tax_code
            .as_ref()
            .or(view.jurisdiction.as_ref())
            .map_or_else(String::new, |link| format!(" by {}", link.code));
        notes.push(format!(
            "Taxed and tax are each document's part taxed{what}, dated by its tax point."
        ));
    } else {
        notes.push(format!(
            "Settled and open count the payments and credits dated up to {}. Credits count \
             against the rest.",
            view.to
        ));
    }
    (columns, rows)
}

// ---------------------------------------------------------------------------------------
// Letters
// ---------------------------------------------------------------------------------------

fn level_words(level: u8) -> &'static str {
    match level {
        1 => "first reminder",
        2 => "second reminder",
        _ => "final notice",
    }
}

/// Who is owed reminding on a day, and the reminders sent.
pub(crate) fn reminders(dir: &Path, json: bool, on: Option<&str>) -> Result<(), Failure> {
    let app = open(dir)?;
    let view = app.reminders_view(&RemindersQuery {
        on: on.map(str::to_owned),
    })?;
    print(json, &view, || render_reminders(&view));
    Ok(())
}

fn render_reminders(view: &RemindersView) -> String {
    let mut out = format!("Overdue on {}\n", view.on);
    if view.due.is_empty() {
        out.push_str("\nNo customer has anything overdue.\n");
    }
    for due in &view.due {
        let _ = writeln!(
            out,
            "\n{}  {} {} overdue: a {} is due next.",
            due.contact.name,
            shown(&due.total),
            due.currency.code,
            level_words(due.level)
        );
        for item in &due.items {
            let days = if item.days == 1 {
                "1 day".to_owned()
            } else {
                format!("{} days", item.days)
            };
            let _ = writeln!(
                out,
                "  {:<16} due {}  {days:>9} overdue  {:>12}",
                item.invoice.number,
                item.due,
                shown(&item.open)
            );
        }
        if !is_zero(&due.credit) {
            let _ = writeln!(
                out,
                "  They have {} {} in credits to set against it first.",
                shown(due.credit.trim_start_matches('-')),
                due.currency.code
            );
        }
        if let Some(last) = &due.last {
            let _ = writeln!(
                out,
                "  Last reminded on {}, with a {}.",
                last.date,
                level_words(last.level)
            );
        }
    }
    if !view.sent.is_empty() {
        out.push_str("\nSent:\n");
        for sent in &view.sent {
            let documents = if sent.items == 1 {
                "1 document".to_owned()
            } else {
                format!("{} documents", sent.items)
            };
            let _ = writeln!(
                out,
                "  {}  {:<16} {}, {} {} ({documents})",
                sent.date,
                level_words(sent.level),
                sent.contact.name,
                shown(&sent.total),
                sent.currency.code
            );
        }
    }
    out
}

/// A letter written to a file, and whether it was recorded as sent.
#[derive(Serialize)]
struct WrittenLetter {
    path: String,
    bytes: usize,
    /// Whether the reminder was recorded, with the letter kept with the book.
    recorded: bool,
    /// Which reminder it was: 1, 2 or 3 for a final notice.
    level: Option<u8>,
}

/// Writes a customer's reminder of what is overdue to `out`. Unless `preview`, the reminder is
/// recorded as sent, with the letter kept with the book, so that the next is a level up.
pub(crate) fn remind(
    dir: &Path,
    json: bool,
    request: &SendReminder,
    out: &Path,
    preview: bool,
) -> Result<(), Failure> {
    let mut app = open(dir)?;
    app.set_printer(std::sync::Arc::new(grev_print::Printer::new()));
    let (bytes, level) = if preview {
        let (_, bytes) = app.reminder_letter_bytes(request)?;
        (bytes, None)
    } else {
        let outcome = app.dispatch(Command::SendReminder(request.clone()))?;
        let CommandResult::ReminderSent(sent) = &outcome.result else {
            return Err(Failure::usage("the reminder was not recorded"));
        };
        let content = app.document_original(&sent.copy)?.content;
        let bytes = STANDARD.decode(content).map_err(|error| {
            Failure::usage(&format!("the letter could not be read back: {error}"))
        })?;
        (bytes, Some(sent.level))
    };
    let file = write_out(out, &bytes)?;
    let written = WrittenLetter {
        path: file.path,
        bytes: file.bytes,
        recorded: level.is_some(),
        level,
    };
    print(json, &written, || {
        let mut text = format!("Wrote {} ({} bytes).\n", written.path, written.bytes);
        match written.level {
            Some(level) => {
                let _ = writeln!(
                    text,
                    "The {} is recorded as sent, with the letter kept with the book.",
                    level_words(level)
                );
            }
            None => text.push_str("Nothing was recorded: the letter is only written.\n"),
        }
        text
    });
    Ok(())
}

/// Writes a contact's statement of account, as a letter to send them, to `out`. Nothing is
/// recorded.
pub(crate) fn statement_letter(
    dir: &Path,
    json: bool,
    query: &StatementLetterQuery,
    out: &Path,
) -> Result<(), Failure> {
    let mut app = open(dir)?;
    app.set_printer(std::sync::Arc::new(grev_print::Printer::new()));
    let (_, bytes) = app.statement_letter_bytes(query)?;
    let written = write_out(out, &bytes)?;
    print(json, &written, || {
        format!("Wrote {} ({} bytes).\n", written.path, written.bytes)
    });
    Ok(())
}
