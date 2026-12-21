//! The investment reports from the command line.
//!
//! The engine works each out; here it is set out once, in the command line's own words, as a
//! printed report. That is made into a file where one is asked for, and otherwise laid out as
//! columns of text, so the terminal and the file say the same.

use std::fmt::Write as _;
use std::path::PathBuf;
use std::process::ExitCode;

use books_app::App;
use books_app::api::{
    CostBasis, CostBasisReport, GainsPart, GainsReport, InvestmentReportBody, InvestmentReportKind,
    InvestmentReportQuery, InvestmentReportView, LotSale, LotsReport, Paper, PerformanceLine,
    PerformanceReport, PortfolioFigures, PortfolioReport, PriceHistoryReport, PriceSourceView,
    PriceStatus, PrintedCell, PrintedColumn, PrintedColumnKind, PrintedReport, PrintedRow,
    PrintedRowStyle, ReportFileQuery, ReturnPeriod, Term, TradeKind,
};

use crate::printed::{range_label, shown};
use crate::{Failure, FileArgument, PaperArgument, WrittenFile, print};

/// An investment report's name.
pub(crate) fn title(kind: InvestmentReportKind) -> &'static str {
    match kind {
        InvestmentReportKind::Portfolio => "Portfolio",
        InvestmentReportKind::Lots => "Investment lots",
        InvestmentReportKind::RealizedGains => "Realized gains",
        InvestmentReportKind::PriceHistory => "Price history",
        InvestmentReportKind::CostBasis => "Cost basis history",
        InvestmentReportKind::Performance => "Performance",
    }
}

/// Works out an investment report and shows it, or writes it to a file.
pub(crate) fn run(
    app: &mut App,
    query: &InvestmentReportQuery,
    json: bool,
    time: bool,
    format: Option<FileArgument>,
    out: &Option<PathBuf>,
    paper: PaperArgument,
) -> Result<ExitCode, Failure> {
    let started = std::time::Instant::now();
    let view = app.investment_report_view(query)?;
    let seconds = started.elapsed().as_secs_f64();
    let made_on = jiff::ZonedDateTime::now().date().to_string();
    if let (Some(format), Some(out)) = (format, out) {
        let report = printed(&view, paper.into(), &made_on);
        app.set_printer(std::sync::Arc::new(books_print::Printer::new()));
        let bytes = app.report_file(&ReportFileQuery {
            format: format.into(),
            report,
        })?;
        std::fs::write(out, &bytes).map_err(|error| {
            Failure::usage(&format!("could not write {}: {error}", out.display()))
        })?;
        let written = WrittenFile {
            path: out.display().to_string(),
            bytes: bytes.len(),
        };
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
// Cells and rows
// ---------------------------------------------------------------------------------------

pub(crate) fn text(words: &str) -> PrintedCell {
    PrintedCell {
        text: words.to_owned(),
        negative: false,
        amount: None,
        date: None,
    }
}

pub(crate) fn day(date: &str) -> PrintedCell {
    PrintedCell {
        text: date.to_owned(),
        negative: false,
        amount: None,
        date: Some(date.to_owned()),
    }
}

/// How many decimal places a figure is written with.
fn places_of(value: &str) -> u8 {
    value.split_once('.').map_or(0, |(_, fraction)| {
        u8::try_from(fraction.len()).unwrap_or(u8::MAX)
    })
}

/// A figure, with its unit where it is not the report's own currency; nothing where none.
pub(crate) fn figure(value: Option<&str>, unit: Option<&str>) -> PrintedCell {
    match value {
        Some(value) => {
            let mut words = shown(value);
            if let Some(unit) = unit {
                words = format!("{words} {unit}");
            }
            PrintedCell {
                text: words,
                negative: value.starts_with('-'),
                amount: Some(books_app::api::PrintedAmount {
                    value: value.to_owned(),
                    places: places_of(value),
                    unit: unit.map(str::to_owned),
                }),
                date: None,
            }
        }
        None => text(""),
    }
}

/// A percentage to one place.
fn percent(value: Option<&str>) -> PrintedCell {
    match value {
        Some(value) => PrintedCell {
            text: percent_text(value),
            negative: value.starts_with('-'),
            amount: Some(books_app::api::PrintedAmount {
                value: value.to_owned(),
                places: 1,
                unit: Some("%".to_owned()),
            }),
            date: None,
        },
        None => text(""),
    }
}

/// A percentage as the screen writes it: a fall in brackets with its sign, "(1.1%)".
fn percent_text(value: &str) -> String {
    match value.strip_prefix('-') {
        Some(magnitude) => format!("({}%)", shown(magnitude)),
        None => format!("{}%", shown(value)),
    }
}

fn column(head: &str, kind: PrintedColumnKind) -> PrintedColumn {
    PrintedColumn {
        head: head.to_owned(),
        group: None,
        kind,
    }
}

pub(crate) fn texts(heads: &[&str]) -> Vec<PrintedColumn> {
    heads
        .iter()
        .map(|head| column(head, PrintedColumnKind::Text))
        .collect()
}

pub(crate) fn figures(heads: &[&str]) -> Vec<PrintedColumn> {
    heads
        .iter()
        .map(|head| column(head, PrintedColumnKind::Figure))
        .collect()
}

pub(crate) fn row(style: PrintedRowStyle, depth: u32, cells: Vec<PrintedCell>) -> PrintedRow {
    PrintedRow {
        style,
        depth,
        account: None,
        cells,
    }
}

/// A heading across the table: its words in the first cell, the rest empty.
pub(crate) fn section(words: &str, width: usize) -> PrintedRow {
    let mut cells = vec![text(words)];
    cells.extend((1..width).map(|_| text("")));
    row(PrintedRowStyle::Section, 0, cells)
}

// ---------------------------------------------------------------------------------------
// Words
// ---------------------------------------------------------------------------------------

fn term_words(term: Option<Term>) -> &'static str {
    match term {
        Some(Term::Short) => "Short",
        Some(Term::Long) => "Long",
        None => "",
    }
}

fn method_words(method: CostBasis) -> &'static str {
    match method {
        CostBasis::Fifo => "first in, first out",
        CostBasis::Lifo => "last in, first out",
        CostBasis::Average => "average cost",
        CostBasis::Chosen => "lots chosen for each sale",
    }
}

fn source_words(source: PriceSourceView) -> &'static str {
    match source {
        PriceSourceView::Typed => "Typed",
        PriceSourceView::File => "From a file",
        PriceSourceView::Ecb => "European Central Bank",
        PriceSourceView::Eodhd => "EODHD",
        PriceSourceView::GnuCash => "From GnuCash",
    }
}

/// What a trade was, from its mark, or else from which way its shares went.
fn kind_words(kind: Option<TradeKind>, shares: &str) -> &'static str {
    match kind {
        Some(TradeKind::Buy) => "Bought",
        Some(TradeKind::Sell) => "Sold",
        Some(TradeKind::Dividend) => "Dividend",
        Some(TradeKind::Reinvest) => "Dividend reinvested",
        Some(TradeKind::ReturnOfCapital) => "Capital returned",
        Some(TradeKind::Opening) => "Held from before the book",
        Some(TradeKind::Move) => "Moved",
        Some(TradeKind::Split) => "Split",
        Some(TradeKind::Merger) => "Merger",
        Some(TradeKind::SpinOff) => "Spin-off",
        None if shares.starts_with('-') => "Out",
        None => "In",
    }
}

fn warning_words(code: &str) -> &str {
    match code {
        "lots.choice_unmet" => "a lot chosen was not held, so others were taken",
        "lots.currencies" => "proceeds and cost are in different currencies",
        "lots.gains_unshared" => "a gain was posted for sales from several accounts",
        other => other,
    }
}

fn period_words(period: Option<ReturnPeriod>) -> &'static str {
    match period {
        Some(ReturnPeriod::Year) => "This year",
        Some(ReturnPeriod::OneYear) => "1 year",
        Some(ReturnPeriod::ThreeYears) => "3 years",
        Some(ReturnPeriod::FiveYears) => "5 years",
        Some(ReturnPeriod::TenYears) => "10 years",
        Some(ReturnPeriod::All) => "Since it began",
        None => "",
    }
}

/// The financial year a line of the performance covers, by the year it begins in, and the
/// next where it ends in another: 2026, or 2025–26.
fn year_words(from: &str, year_start: &str) -> String {
    let year: i32 = from
        .get(..4)
        .and_then(|year| year.parse().ok())
        .unwrap_or(0);
    if year_start == "01-01" {
        return year.to_string();
    }
    let begins = if from.get(5..).unwrap_or("") >= year_start {
        year
    } else {
        year - 1
    };
    format!("{begins}–{:02}", (begins + 1) % 100)
}

// ---------------------------------------------------------------------------------------
// The reports
// ---------------------------------------------------------------------------------------

/// An investment report as a file shows it, made on the day given.
pub(crate) fn printed(view: &InvestmentReportView, paper: Paper, made_on: &str) -> PrintedReport {
    let mut lines = vec![match &view.from {
        Some(from) => range_label(from, &view.to),
        None => format!("On {}", view.to),
    }];
    if let Some(account) = &view.account {
        lines.push(account.path.clone());
    }
    if let Some(security) = &view.security {
        lines.push(format!("{} · {}", security.code, security.name));
    }
    lines.push(format!("In {}", view.currency.code));
    let mut notes = Vec::new();
    let (columns, rows) = match &view.body {
        InvestmentReportBody::Portfolio(report) => portfolio(view, report, &mut notes),
        InvestmentReportBody::Lots(report) => lots(view, report, &mut notes),
        InvestmentReportBody::RealizedGains(report) => {
            if let (Some(year), Some(from)) = (view.year, &view.from) {
                lines[0] = format!("Tax year {year}: {from} to {}", view.to);
            }
            gains(view, report, &mut notes)
        }
        InvestmentReportBody::PriceHistory(report) => price_history(report, &mut lines),
        InvestmentReportBody::CostBasis(report) => cost_basis(view, report, &mut notes),
        InvestmentReportBody::Performance(report) => performance(view, report, &mut notes),
        InvestmentReportBody::Empty => {
            notes.push("The book holds no security yet, so there is nothing to report.".to_owned());
            (texts(&[""]), Vec::new())
        }
    };
    for left_out in &view.left_out {
        notes.push(format!(
            "{} holding(s) in {} are left out of the totals: there is no rate into {}.",
            left_out.accounts, left_out.commodity.code, view.currency.code
        ));
    }
    if !view.problems.is_empty() {
        notes.push(format!(
            "The lots could not follow {} transaction(s) exactly: the Investments screen says which.",
            view.problems.len()
        ));
    }
    PrintedReport {
        title: title(view.report).to_owned(),
        lines,
        columns,
        rows,
        notes,
        footer: format!("Made by Books on {made_on} · Page {{page}} of {{pages}}"),
        paper,
    }
}

fn portfolio(
    view: &InvestmentReportView,
    report: &PortfolioReport,
    notes: &mut Vec<String>,
) -> (Vec<PrintedColumn>, Vec<PrintedRow>) {
    let mut columns = texts(&["Holding"]);
    columns.extend(figures(&[
        "Shares",
        "Price",
        "Value",
        "Cost",
        "Gain not taken",
        "Gains taken",
        "Income",
        "Fees",
        "Money in",
        "Money out",
        "Made",
        "Time-weighted",
        "Your return",
    ]));
    let width = columns.len();
    let own = view.currency.code.as_str();
    let cells = |figures: &PortfolioFigures, unit: Option<&str>| -> Vec<PrintedCell> {
        vec![
            figure(figures.value.as_deref(), unit),
            figure(figures.cost.as_deref(), unit),
            figure(figures.unrealized.as_deref(), unit),
            figure(figures.realized.as_deref(), unit),
            figure(figures.income.as_deref(), unit),
            figure(figures.fees.as_deref(), unit),
            figure(figures.money_in.as_deref(), unit),
            figure(figures.money_out.as_deref(), unit),
            figure(figures.total_return.as_deref(), unit),
            percent(figures.time_weighted.as_deref()),
            percent(figures.money_weighted.as_deref()),
        ]
    };
    let mut rows = Vec::new();
    for group in &report.groups {
        let name = group
            .account
            .as_ref()
            .map_or("At the top of the chart", |account| account.path.as_str());
        rows.push(section(name, width));
        for holding in &group.rows {
            let unit = holding
                .currency
                .as_ref()
                .map(|currency| currency.code.as_str())
                .filter(|code| *code != own);
            let mut name = format!("{} {}", holding.security.code, holding.security.name);
            match holding.price_status {
                Some(PriceStatus::Missing) => name.push_str(" (no price)"),
                Some(PriceStatus::Old) => name.push_str(" (price old)"),
                None => {}
            }
            let price_unit = holding
                .price
                .as_ref()
                .map(|price| price.currency.code.as_str())
                .filter(|code| *code != own);
            let mut line = vec![
                text(&name),
                figure(Some(&holding.shares), None),
                figure(
                    holding.price.as_ref().map(|price| price.price.as_str()),
                    price_unit,
                ),
            ];
            line.extend(cells(&holding.figures, unit));
            let mut printed = row(PrintedRowStyle::Plain, 1, line);
            printed.account = Some(holding.account.path.clone());
            rows.push(printed);
        }
        if let Some(cash) = &group.cash {
            let mut line = vec![text("Cash"), text(""), text(""), figure(Some(cash), None)];
            line.extend((4..width).map(|_| text("")));
            rows.push(row(PrintedRowStyle::Line, 1, line));
        }
        let mut line = vec![text(&format!("Total {name}")), text(""), text("")];
        line.extend(cells(&group.total, None));
        rows.push(row(PrintedRowStyle::Total, 0, line));
    }
    let mut line = vec![text("Total"), text(""), text("")];
    line.extend(cells(&report.total, None));
    rows.push(row(PrintedRowStyle::Total, 0, line));
    notes.push(
        "Made is the value at the end, less the value at the start, less money in, plus money \
         out. Returns are over the dates: time-weighted, and your own, money-weighted."
            .to_owned(),
    );
    (columns, rows)
}

fn lots(
    view: &InvestmentReportView,
    report: &LotsReport,
    notes: &mut Vec<String>,
) -> (Vec<PrintedColumn>, Vec<PrintedRow>) {
    let mut columns = texts(&["Lot or sale", "Date"]);
    columns.extend(figures(&[
        "Shares",
        "Cost",
        "Cost a share",
        "Proceeds",
        "Gain",
    ]));
    columns.push(column("Term", PrintedColumnKind::Text));
    columns.extend(figures(&[
        "Shares left",
        "Cost left",
        "Value",
        "Gain not taken",
    ]));
    columns.push(column("Notes", PrintedColumnKind::Text));
    let width = columns.len();
    let own = view.currency.code.as_str();
    let unit_of = |code: &str| -> Option<String> { (code != own).then(|| code.to_owned()) };
    let sale_row = |words: &str, sale: &LotSale| -> PrintedRow {
        let unit = unit_of(&sale.currency.code);
        let cost_unit = unit_of(&sale.cost_currency.code);
        let mut said: Vec<String> = sale
            .warnings
            .iter()
            .map(|code| warning_words(code).to_owned())
            .collect();
        if let Some(wash) = &sale.wash {
            said.insert(
                0,
                format!(
                    "possible wash sale: {} may be disallowed",
                    shown(&wash.disallowed)
                ),
            );
        }
        row(
            PrintedRowStyle::Plain,
            1,
            vec![
                text(words),
                day(&sale.date),
                figure(Some(&sale.shares), None),
                figure(Some(&sale.cost), cost_unit.as_deref()),
                text(""),
                figure(Some(&sale.proceeds), unit.as_deref()),
                figure(sale.gain.as_deref(), unit.as_deref()),
                text(term_words(sale.term)),
                text(""),
                text(""),
                text(""),
                text(""),
                text(&said.join("; ")),
            ],
        )
    };
    let mut rows = Vec::new();
    for holding in &report.holdings {
        let mut heading = format!(
            "{} · {} · {}",
            holding.account.path,
            holding.security.code,
            method_words(holding.method)
        );
        if let Some(price) = &holding.price {
            let _ = write!(
                heading,
                " · price {} {} on {}",
                shown(&price.price),
                price.currency.code,
                price.date
            );
        }
        rows.push(section(&heading, width));
        for lot in &holding.lots {
            let unit = unit_of(&lot.currency.code);
            let unit = unit.as_deref();
            let mut said = Vec::new();
            if let Some(came_in) = &lot.came_in {
                said.push(format!("came into this account on {came_in}"));
            }
            if let Some(closed) = &lot.closed {
                said.push(format!("used up on {closed}"));
            }
            rows.push(row(
                PrintedRowStyle::Group,
                0,
                vec![
                    text("Bought"),
                    day(&lot.acquired),
                    figure(Some(&lot.shares), None),
                    figure(Some(&lot.cost), unit),
                    figure(lot.cost_per_share.as_deref(), unit),
                    figure(lot.proceeds.as_deref(), unit),
                    figure(lot.gain.as_deref(), unit),
                    text(term_words(lot.term)),
                    figure(Some(&lot.left), None),
                    figure(Some(&lot.left_cost), unit),
                    figure(lot.value.as_deref(), unit),
                    figure(lot.unrealized.as_deref(), unit),
                    text(&said.join("; ")),
                ],
            ));
            for sale in &lot.sales {
                rows.push(sale_row("Sold", sale));
            }
        }
        for sale in &holding.unlotted {
            rows.push(sale_row("Sold from no lot", sale));
        }
    }
    if view.us {
        notes.push(
            "Terms follow the United States' rules: long once held more than a year. A possible \
             wash sale is listed, not adjusted."
                .to_owned(),
        );
    }
    (columns, rows)
}

fn gains(
    view: &InvestmentReportView,
    report: &GainsReport,
    notes: &mut Vec<String>,
) -> (Vec<PrintedColumn>, Vec<PrintedRow>) {
    let mut columns = texts(&["Description", "Date acquired", "Date sold"]);
    columns.extend(figures(&["Proceeds", "Cost"]));
    columns.push(column("Code", PrintedColumnKind::Text));
    columns.extend(figures(&["Gain or loss", "May be disallowed"]));
    let width = columns.len();
    let mut rows = Vec::new();
    let mut part = |heading: &str, total: &str, part: &GainsPart| {
        rows.push(section(heading, width));
        for line in &part.rows {
            rows.push(row(
                PrintedRowStyle::Plain,
                0,
                vec![
                    text(&gains_words(line)),
                    day(&line.acquired),
                    day(&line.sold),
                    figure(Some(&line.proceeds), None),
                    figure(Some(&line.cost), None),
                    text(line.code.as_deref().unwrap_or("")),
                    figure(Some(&line.gain), None),
                    figure(line.disallowed.as_deref(), None),
                ],
            ));
        }
        rows.push(row(
            PrintedRowStyle::Total,
            0,
            vec![
                text(total),
                text(""),
                text(""),
                figure(Some(&part.proceeds), None),
                figure(Some(&part.cost), None),
                text(""),
                figure(Some(&part.gain), None),
                figure(Some(&part.disallowed), None),
            ],
        ));
    };
    part(
        "Part I · Short term: held a year or less",
        "Total, Part I",
        &report.short,
    );
    part(
        "Part II · Long term: held more than a year",
        "Total, Part II",
        &report.long,
    );
    notes.push(
        "W marks a possible wash sale: shares of the same security bought within thirty days \
         before or after a sale at a loss. It is listed and not adjusted: whether the loss is \
         disallowed, and by how much, is for you to decide."
            .to_owned(),
    );
    if !view.us {
        notes.push(
            "Short and long term follow the United States' rules, though the book does not."
                .to_owned(),
        );
    }
    if report.unlisted > 0 {
        notes.push(format!(
            "{} part(s) of sales are not listed: shares sold beyond what was held, or with no \
             rate into {}.",
            report.unlisted, view.currency.code
        ));
    }
    if !report.untaxed_accounts.is_empty() {
        let names: Vec<&str> = report
            .untaxed_accounts
            .iter()
            .map(|account| account.path.as_str())
            .collect();
        notes.push(format!("Left out as outside tax: {}.", names.join(", ")));
    }
    (columns, rows)
}

/// What a line of the realized gains sold: so many shares, or cash for part of them, as a
/// merger's cash or capital returned beyond cost is.
fn gains_words(line: &books_app::api::GainsRow) -> String {
    if line.shares.trim_start_matches(['0', '.']).is_empty() {
        format!(
            "Cash for part of {} · {}",
            line.security.code, line.security.name
        )
    } else {
        format!(
            "{} sh. {} · {}",
            shown(&line.shares),
            line.security.code,
            line.security.name
        )
    }
}

fn price_history(
    report: &PriceHistoryReport,
    lines: &mut Vec<String>,
) -> (Vec<PrintedColumn>, Vec<PrintedRow>) {
    lines.push(format!(
        "{} in {}",
        report.commodity.code, report.currency.code
    ));
    if let (Some(first), Some(last), Some(low), Some(high)) =
        (&report.first, &report.last, &report.low, &report.high)
    {
        let mut summary = format!(
            "First {} on {}, last {} on {}, lowest {} on {}, highest {} on {}",
            shown(&first.price),
            first.date,
            shown(&last.price),
            last.date,
            shown(&low.price),
            low.date,
            shown(&high.price),
            high.date
        );
        if let Some(change) = &report.change {
            let _ = write!(summary, ", a change of {}", percent_text(change));
        }
        lines.push(summary);
    }
    let mut columns = texts(&["Date"]);
    columns.push(column("Price", PrintedColumnKind::Figure));
    columns.push(column("Source, or the trade", PrintedColumnKind::Text));
    let mut rows: Vec<PrintedRow> = report
        .prices
        .iter()
        .map(|price| {
            row(
                PrintedRowStyle::Plain,
                0,
                vec![
                    day(&price.date),
                    figure(Some(&price.price), None),
                    text(source_words(price.source)),
                ],
            )
        })
        .collect();
    if !report.trades.is_empty() {
        rows.push(section("Your trades", 3));
        for trade in &report.trades {
            let unit = (trade.currency.code != report.currency.code)
                .then_some(trade.currency.code.as_str());
            rows.push(row(
                PrintedRowStyle::Plain,
                0,
                vec![
                    day(&trade.date),
                    figure(trade.price.as_deref(), unit),
                    text(&format!(
                        "{} {} · {}",
                        kind_words(trade.kind, &trade.shares),
                        shown(trade.shares.trim_start_matches('-')),
                        trade.account.path
                    )),
                ],
            ));
        }
    }
    (columns, rows)
}

fn cost_basis(
    view: &InvestmentReportView,
    report: &CostBasisReport,
    notes: &mut Vec<String>,
) -> (Vec<PrintedColumn>, Vec<PrintedRow>) {
    let mut columns = texts(&["Date", "What"]);
    columns.extend(figures(&[
        "Shares in",
        "Shares out",
        "Shares held",
        "Cost added",
        "Cost removed",
        "Cost held",
        "Cost a share",
        "Proceeds",
        "Gain",
    ]));
    let unit =
        (report.currency.code != view.currency.code).then_some(report.currency.code.as_str());
    let mut rows = Vec::new();
    if let Some(opening) = &report.opening {
        rows.push(row(
            PrintedRowStyle::Line,
            0,
            vec![
                day(&opening.date),
                text("Held at the end of the day"),
                text(""),
                text(""),
                figure(Some(&opening.held), None),
                text(""),
                text(""),
                figure(Some(&opening.cost), unit),
                figure(opening.cost_per_share.as_deref(), unit),
                text(""),
                text(""),
            ],
        ));
    }
    for step in &report.steps {
        let what = if step.description.is_empty() {
            kind_words(step.kind, step.shares_out.as_deref().map_or("", |_| "-")).to_owned()
        } else {
            step.description.clone()
        };
        rows.push(row(
            PrintedRowStyle::Plain,
            0,
            vec![
                day(&step.date),
                text(&what),
                figure(step.shares_in.as_deref(), None),
                figure(step.shares_out.as_deref(), None),
                figure(Some(&step.held), None),
                figure(step.cost_added.as_deref(), unit),
                figure(step.cost_removed.as_deref(), unit),
                figure(Some(&step.cost), unit),
                figure(step.cost_per_share.as_deref(), unit),
                figure(step.proceeds.as_deref(), unit),
                figure(step.gain.as_deref(), unit),
            ],
        ));
    }
    rows.push(row(
        PrintedRowStyle::Total,
        0,
        vec![
            text("Total"),
            text(""),
            figure(Some(&report.shares_in), None),
            figure(Some(&report.shares_out), None),
            text(""),
            figure(Some(&report.cost_added), unit),
            figure(Some(&report.cost_removed), unit),
            text(""),
            text(""),
            figure(Some(&report.proceeds), unit),
            figure(Some(&report.gain), unit),
        ],
    ));
    if report.other_currencies {
        notes.push(format!(
            "Some of its lots cost another currency than {}, and are left out of these figures.",
            report.currency.code
        ));
    }
    (columns, rows)
}

fn performance(
    view: &InvestmentReportView,
    report: &PerformanceReport,
    notes: &mut Vec<String>,
) -> (Vec<PrintedColumn>, Vec<PrintedRow>) {
    let mut columns = texts(&["Period", "From", "To"]);
    columns.extend(figures(&[
        "Value at the start",
        "Value at the end",
        "Money in",
        "Money out",
        "Income",
        "Gains taken",
        "Made",
        "Time-weighted",
        "A year",
        "Your return",
        "A year",
    ]));
    let width = columns.len();
    let line = |name: &str, line: &PerformanceLine| -> PrintedRow {
        row(
            PrintedRowStyle::Plain,
            0,
            vec![
                text(name),
                day(&line.from),
                day(&line.to),
                figure(Some(&line.start_value), None),
                figure(Some(&line.end_value), None),
                figure(Some(&line.money_in), None),
                figure(Some(&line.money_out), None),
                figure(Some(&line.income), None),
                figure(Some(&line.realized), None),
                figure(Some(&line.total_return), None),
                percent(line.time_weighted.as_deref()),
                percent(line.time_weighted_per_year.as_deref()),
                percent(line.money_weighted.as_deref()),
                percent(line.money_weighted_per_year.as_deref()),
            ],
        )
    };
    let mut rows = vec![section("Periods", width)];
    for period in &report.periods {
        rows.push(line(period_words(period.period), period));
    }
    rows.push(section("Year by year", width));
    for year in &report.years {
        rows.push(line(&year_words(&year.from, &view.year_start), year));
    }
    notes.push(
        "Made is the value at the end, less the value at the start, less money in, plus money \
         out. A period longer than a year also gives its return a year."
            .to_owned(),
    );
    (columns, rows)
}

// ---------------------------------------------------------------------------------------
// As text
// ---------------------------------------------------------------------------------------

/// A printed report laid out as columns of text: words from the left, figures to the right.
pub(crate) fn render(report: &PrintedReport) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "{}", report.title);
    for line in &report.lines {
        let _ = writeln!(out, "{line}");
    }
    let count = report.columns.len();
    let indent = |row: &PrintedRow, at: usize| if at == 0 { row.depth as usize * 2 } else { 0 };
    let mut widths: Vec<usize> = report
        .columns
        .iter()
        .map(|column| column.head.chars().count())
        .collect();
    for row in &report.rows {
        if row.style == PrintedRowStyle::Section {
            continue;
        }
        for (at, cell) in row.cells.iter().enumerate().take(count) {
            widths[at] = widths[at].max(cell.text.chars().count() + indent(row, at));
        }
    }
    let laid = |cells: &[(String, usize)]| -> String {
        let mut line = String::new();
        for (at, (words, pad)) in cells.iter().enumerate() {
            let width = widths[at].saturating_sub(*pad);
            let figure = report.columns[at].kind == PrintedColumnKind::Figure;
            if at > 0 {
                line.push_str("  ");
            }
            line.push_str(&" ".repeat(*pad));
            if figure {
                let _ = write!(line, "{words:>width$}");
            } else {
                let _ = write!(line, "{words:<width$}");
            }
        }
        line.trim_end().to_owned()
    };
    out.push('\n');
    let heads: Vec<(String, usize)> = report
        .columns
        .iter()
        .map(|column| (column.head.clone(), 0))
        .collect();
    let _ = writeln!(out, "{}", laid(&heads));
    for row in &report.rows {
        if row.style == PrintedRowStyle::Section {
            let _ = writeln!(
                out,
                "\n{}",
                row.cells.first().map_or("", |cell| cell.text.as_str())
            );
            continue;
        }
        let cells: Vec<(String, usize)> = (0..count)
            .map(|at| {
                (
                    row.cells
                        .get(at)
                        .map(|cell| cell.text.clone())
                        .unwrap_or_default(),
                    indent(row, at),
                )
            })
            .collect();
        let _ = writeln!(out, "{}", laid(&cells));
    }
    if !report.notes.is_empty() {
        out.push('\n');
        for note in &report.notes {
            let _ = writeln!(out, "{note}");
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::percent_text;

    #[test]
    fn a_fall_is_bracketed_with_its_sign_as_the_screen_writes_it() {
        assert_eq!(percent_text("-1.1"), "(1.1%)");
        assert_eq!(percent_text("81.3"), "81.3%");
        assert_eq!(percent_text("1234.5"), "1,234.5%");
    }
}
