//! Every format drawn from made-up reports: CSV compared exactly, a workbook opened and its
//! cells read back, and the template set with a report of every shape, so a change to it that
//! no longer works fails here. With `BOOKS_PRINT_SAMPLES` naming a folder, the PDFs are
//! written there to be looked at.

use std::io::Read;

use books_app::PrintReports;
use books_app::api::{
    FileFormat, Paper, PrintedAmount, PrintedCell, PrintedColumn, PrintedColumnKind, PrintedReport,
    PrintedRow, PrintedRowStyle,
};
use books_print::Printer;

fn text(text: &str) -> PrintedCell {
    PrintedCell {
        text: text.to_owned(),
        negative: false,
        amount: None,
        date: None,
    }
}

/// A figure as the screen shows it, in brackets when below nought.
fn figure(value: &str) -> PrintedCell {
    let negative = value.starts_with('-');
    let magnitude = value.trim_start_matches('-');
    let (whole, fraction) = magnitude.split_once('.').unwrap_or((magnitude, ""));
    let mut grouped = String::new();
    for (index, digit) in whole.chars().enumerate() {
        if index > 0 && (whole.len() - index) % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(digit);
    }
    let shown = if fraction.is_empty() {
        grouped
    } else {
        format!("{grouped}.{fraction}")
    };
    PrintedCell {
        text: if negative {
            format!("({shown})")
        } else {
            shown
        },
        negative,
        amount: Some(PrintedAmount {
            value: value.to_owned(),
            places: u8::try_from(fraction.len()).unwrap(),
            unit: None,
        }),
        date: None,
    }
}

fn column(head: &str, kind: PrintedColumnKind) -> PrintedColumn {
    PrintedColumn {
        head: head.to_owned(),
        group: None,
        kind,
    }
}

fn row(
    style: PrintedRowStyle,
    depth: u32,
    account: Option<&str>,
    cells: Vec<PrintedCell>,
) -> PrintedRow {
    PrintedRow {
        style,
        depth,
        account: account.map(str::to_owned),
        cells,
    }
}

/// A small balance sheet: a section, a group with two accounts below it, a line, totals and
/// a check.
fn balance_sheet() -> PrintedReport {
    use PrintedRowStyle::*;
    PrintedReport {
        title: "Balance sheet".to_owned(),
        lines: vec!["On 21 November 2026".to_owned(), "In US dollars".to_owned()],
        columns: vec![
            column("Account", PrintedColumnKind::Text),
            column("21 Nov 2026", PrintedColumnKind::Figure),
        ],
        rows: vec![
            row(Section, 0, None, vec![text("Assets"), text("")]),
            row(
                Group,
                0,
                Some("Assets"),
                vec![text("Assets"), figure("1450.00")],
            ),
            row(
                Plain,
                1,
                Some("Assets:Checking"),
                vec![text("Checking"), figure("1500.00")],
            ),
            row(
                Plain,
                1,
                Some("Assets:Cash"),
                vec![text("Cash"), figure("-50.00")],
            ),
            row(
                Total,
                0,
                None,
                vec![text("Total assets"), figure("1450.00")],
            ),
            row(Section, 0, None, vec![text("Equity"), text("")]),
            row(
                Line,
                0,
                None,
                vec![text("Earnings, not yet closed"), figure("1450.00")],
            ),
            row(
                Total,
                0,
                None,
                vec![text("Total equity"), figure("1450.00")],
            ),
            row(
                Check,
                0,
                None,
                vec![text("Assets less liabilities and equity"), text("Balances")],
            ),
        ],
        notes: vec!["1 account in EUR is not added into the totals.".to_owned()],
        footer: "Made by Books on 22 November 2026 · Page {page} of {pages}".to_owned(),
        paper: Paper::A4,
    }
}

/// An income statement by month: twelve months and a total, too wide for one page across.
fn by_month() -> PrintedReport {
    use PrintedRowStyle::*;
    let months = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let mut columns = vec![column("Account", PrintedColumnKind::Text)];
    columns.extend(
        months
            .iter()
            .map(|month| column(&format!("{month} 2026"), PrintedColumnKind::Figure)),
    );
    columns.push(column("Total", PrintedColumnKind::Figure));
    let line = |style, depth, account: Option<&str>, name: &str, base: i64| {
        let mut cells = vec![text(name)];
        let mut total = 0;
        for month in 0..12 {
            let cents = base * 100 + month * 1_234 + 56;
            total += cents;
            cells.push(figure(&format!("{}.{:02}", cents / 100, cents % 100)));
        }
        cells.push(figure(&format!("{}.{:02}", total / 100, total % 100)));
        row(style, depth, account, cells)
    };
    let blank = |name: &str| {
        let mut cells = vec![text(name)];
        cells.extend((0..13).map(|_| text("")));
        row(Section, 0, None, cells)
    };
    PrintedReport {
        title: "Income statement".to_owned(),
        lines: vec!["1 January to 31 December 2026, by month".to_owned()],
        columns,
        rows: vec![
            blank("Expenses"),
            line(Group, 0, Some("Expenses"), "Expenses", 3_456),
            line(Plain, 1, Some("Expenses:Groceries"), "Groceries", 812),
            line(
                Plain,
                1,
                Some("Expenses:Home:Mortgage interest"),
                "Home",
                2_100,
            ),
            line(
                Plain,
                2,
                Some("Expenses:Home:Mortgage interest"),
                "Mortgage interest",
                1_650,
            ),
            line(Total, 0, None, "Total expenses", 3_456),
        ],
        notes: Vec::new(),
        footer: "Page {page} of {pages}".to_owned(),
        paper: Paper::UsLetter,
    }
}

/// A budget's periods, each with what was planned, what happened and what is left beneath it.
fn budget() -> PrintedReport {
    use PrintedRowStyle::*;
    let mut columns = vec![column("Account", PrintedColumnKind::Text)];
    for period in ["January 2026", "February 2026"] {
        for head in ["Planned", "Actual", "Left"] {
            columns.push(PrintedColumn {
                head: head.to_owned(),
                group: Some(period.to_owned()),
                kind: PrintedColumnKind::Figure,
            });
        }
    }
    PrintedReport {
        title: "Budget against actual".to_owned(),
        lines: vec!["Household 2026".to_owned()],
        columns,
        rows: vec![row(
            Plain,
            0,
            Some("Expenses:Groceries"),
            vec![
                text("Groceries"),
                figure("600.00"),
                figure("654.20"),
                figure("-54.20"),
                figure("600.00"),
                figure("512.10"),
                figure("87.90"),
            ],
        )],
        notes: Vec::new(),
        footer: String::new(),
        paper: Paper::A4,
    }
}

/// A register's rows: several columns of words beside the figures, many pages long.
fn register(rows: usize) -> PrintedReport {
    let heads = [
        ("Date", PrintedColumnKind::Text),
        ("No.", PrintedColumnKind::Text),
        ("Description", PrintedColumnKind::Text),
        ("Account", PrintedColumnKind::Text),
        ("Status", PrintedColumnKind::Text),
        ("Money in", PrintedColumnKind::Figure),
        ("Money out", PrintedColumnKind::Figure),
        ("Balance", PrintedColumnKind::Figure),
    ];
    let mut balance: i64 = 250_000;
    let rows = (0..rows)
        .map(|index| {
            let amount = ((index as i64 * 7_919) % 40_000) - 25_000;
            balance += amount;
            let day = format!("2026-{:02}-{:02}", index % 12 + 1, index % 28 + 1);
            let shown = |cents: i64| format!("{}.{:02}", cents / 100, cents % 100);
            row(
                PrintedRowStyle::Plain,
                0,
                None,
                vec![
                    PrintedCell {
                        text: day.clone(),
                        negative: false,
                        amount: None,
                        date: Some(day),
                    },
                    text(if index % 5 == 0 { "1042" } else { "" }),
                    text(&format!(
                        "Payment number {index} to a shop with a rather long name, Ltd"
                    )),
                    text(if index % 3 == 0 {
                        "Expenses:Groceries"
                    } else {
                        "Income:Salary"
                    }),
                    text(if index % 4 == 0 { "Reconciled" } else { "" }),
                    if amount > 0 {
                        figure(&shown(amount))
                    } else {
                        text("")
                    },
                    if amount < 0 {
                        figure(&shown(-amount))
                    } else {
                        text("")
                    },
                    figure(&shown(balance)),
                ],
            )
        })
        .collect();
    PrintedReport {
        title: "Assets:Checking".to_owned(),
        lines: vec!["Transactions in 2026".to_owned()],
        columns: heads
            .iter()
            .map(|(head, kind)| column(head, *kind))
            .collect(),
        rows,
        notes: Vec::new(),
        footer: "Page {page} of {pages}".to_owned(),
        paper: Paper::A4,
    }
}

fn print(report: &PrintedReport, format: FileFormat) -> Vec<u8> {
    Printer::new()
        .print(report, format)
        .unwrap_or_else(|failure| panic!("{} could not be made: {failure}", report.title))
}

#[test]
fn csv_is_data_with_full_account_names_and_plain_figures() {
    let csv = String::from_utf8(print(&balance_sheet(), FileFormat::Csv)).unwrap();
    assert_eq!(
        csv,
        "Account,21 Nov 2026\r\n\
         Assets,\r\n\
         Assets,1450.00\r\n\
         Assets:Checking,1500.00\r\n\
         Assets:Cash,-50.00\r\n\
         Total assets,1450.00\r\n\
         Equity,\r\n\
         \"Earnings, not yet closed\",1450.00\r\n\
         Total equity,1450.00\r\n\
         Assets less liabilities and equity,Balances\r\n"
    );
}

#[test]
fn csv_heads_say_their_group_and_words_are_never_taken_for_formulas() {
    let csv = String::from_utf8(print(&budget(), FileFormat::Csv)).unwrap();
    let head = csv.lines().next().unwrap();
    assert_eq!(
        head,
        "Account,\"January 2026, Planned\",\"January 2026, Actual\",\"January 2026, Left\",\
         \"February 2026, Planned\",\"February 2026, Actual\",\"February 2026, Left\""
    );
    let mut report = register(1);
    report.rows[0].cells[2] = text("=HYPERLINK(\"x\")");
    let csv = String::from_utf8(print(&report, FileFormat::Csv)).unwrap();
    let line = csv.lines().nth(1).unwrap();
    assert!(line.contains("\"'=HYPERLINK(\"\"x\"\")\""), "{line}");
    assert!(line.starts_with("2026-01-01,1042,"), "{line}");
}

/// The text of one part of a workbook.
fn part(workbook: &[u8], name: &str) -> String {
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(workbook)).unwrap();
    let mut file = archive.by_name(name).unwrap();
    let mut text = String::new();
    file.read_to_string(&mut text).unwrap();
    text
}

#[test]
fn a_workbook_keeps_figures_as_numbers_and_days_as_dates() {
    let workbook = print(&balance_sheet(), FileFormat::Xlsx);
    let sheet = part(&workbook, "xl/worksheets/sheet1.xml");
    let strings = part(&workbook, "xl/sharedStrings.xml");
    let styles = part(&workbook, "xl/styles.xml");
    for words in [
        "Balance sheet",
        "Checking",
        "Total assets",
        "Balances",
        "1 account in EUR",
    ] {
        assert!(strings.contains(words), "{words} is missing from {strings}");
    }
    for number in ["<v>1500</v>", "<v>-50</v>", "<v>1450</v>"] {
        assert!(sheet.contains(number), "{number} is missing from {sheet}");
    }
    assert!(styles.contains("#,##0.00;[Red](#,##0.00)"), "{styles}");
    assert!(
        sheet.contains("<pane"),
        "the heads are not held in view: {sheet}"
    );
    let workbook = print(&register(3), FileFormat::Xlsx);
    let styles = part(&workbook, "xl/styles.xml");
    assert!(styles.contains("yyyy-mm-dd"), "{styles}");
    let names = part(&workbook, "xl/workbook.xml");
    assert!(names.contains("name=\"AssetsChecking\""), "{names}");
}

#[test]
fn the_template_sets_every_shape_of_report() {
    let printer = Printer::new();
    let samples = std::env::var_os("BOOKS_PRINT_SAMPLES").map(std::path::PathBuf::from);
    let mut empty = balance_sheet();
    empty.rows.clear();
    empty.notes.clear();
    let mut marked = balance_sheet();
    marked.title = "#set page(paper: \"a0\") *strong* _em_ $x$ <label> @ref".to_owned();
    marked.rows[2].cells[0].text = "#panic(\"no\") [Brackets] {braces} \\".to_owned();
    for (name, report, least) in [
        ("balance-sheet", balance_sheet(), 1),
        ("by-month", by_month(), 2),
        ("budget", budget(), 1),
        ("register", register(400), 8),
        ("register-short", register(24), 1),
        ("empty", empty, 1),
        ("marked", marked, 1),
    ] {
        let started = std::time::Instant::now();
        let (pdf, count) = printer
            .pdf(&report)
            .unwrap_or_else(|failure| panic!("{name} could not be set: {failure}"));
        let took = started.elapsed();
        if let Some(folder) = &samples {
            std::fs::create_dir_all(folder).unwrap();
            std::fs::write(folder.join(format!("{name}.pdf")), &pdf).unwrap();
            println!("{name}: {count} pages, {} bytes, {took:?}", pdf.len());
        }
        assert!(pdf.starts_with(b"%PDF-"), "{name} is not a PDF");
        assert!(
            count >= least,
            "{name} has {count} pages, fewer than {least}"
        );
        assert_eq!(
            printer.print(&report, FileFormat::Pdf).unwrap(),
            pdf,
            "{name} came out differently the second time"
        );
    }
}
