//! Reports made into files: the engine checks the printed report, hands it to whatever the
//! program gave it to make files with, and answers with the file.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use books_app::api::{
    Answer, FileFormat, Paper, PrintedCell, PrintedColumn, PrintedColumnKind, PrintedReport,
    PrintedRow, PrintedRowStyle, Query, ReportFileQuery,
};
use books_app::{
    App, Environment, Identity, MOST_PRINTED_ROWS, NewBook, PrintFailure, PrintReports,
};
use books_domain::ErrorCode;
use jiff::Timestamp;
use uuid::Uuid;

#[derive(Default)]
struct TestEnvironment {
    ticks: AtomicU64,
}

impl Environment for TestEnvironment {
    fn now(&self) -> Timestamp {
        let tick = self.ticks.fetch_add(1, Ordering::Relaxed) + 1;
        Timestamp::from_second(1_800_000_000 + tick as i64).unwrap()
    }

    fn new_uuid(&self) -> Uuid {
        Uuid::from_u128(u128::from(self.ticks.fetch_add(1, Ordering::Relaxed) + 1))
    }
}

fn book() -> App {
    let new = NewBook {
        name: "Household".into(),
        currency: "USD".into(),
        starter_accounts: true,
    };
    let identity = Identity {
        device_id: "device-a".into(),
        actor: "tester".into(),
    };
    App::in_memory(&new, identity, Box::<TestEnvironment>::default()).unwrap()
}

/// Makes every file the report's title and the format, and notes what it was asked for.
#[derive(Default)]
struct StandIn {
    asked: Mutex<Vec<(String, FileFormat)>>,
}

impl PrintReports for StandIn {
    fn print(&self, report: &PrintedReport, format: FileFormat) -> Result<Vec<u8>, PrintFailure> {
        self.asked
            .lock()
            .unwrap()
            .push((report.title.clone(), format));
        if report.title == "Broken" {
            return Err(PrintFailure::new("the template stopped"));
        }
        Ok(format!("{} as {}", report.title, format.extension()).into_bytes())
    }
}

fn cell(text: &str) -> PrintedCell {
    PrintedCell {
        text: text.to_owned(),
        negative: false,
        amount: None,
        date: None,
    }
}

fn report(title: &str, rows: usize) -> PrintedReport {
    PrintedReport {
        title: title.to_owned(),
        lines: Vec::new(),
        columns: vec![
            PrintedColumn {
                head: "Account".to_owned(),
                group: None,
                kind: PrintedColumnKind::Text,
            },
            PrintedColumn {
                head: "2026".to_owned(),
                group: None,
                kind: PrintedColumnKind::Figure,
            },
        ],
        rows: (0..rows)
            .map(|_| PrintedRow {
                style: PrintedRowStyle::Plain,
                depth: 0,
                account: None,
                cells: vec![cell("Groceries"), cell("54.20")],
            })
            .collect(),
        notes: Vec::new(),
        footer: String::new(),
        paper: Paper::A4,
    }
}

fn ask(
    app: &App,
    format: FileFormat,
    report: PrintedReport,
) -> Result<Answer, books_app::AppError> {
    app.query(Query::ReportFile(Box::new(ReportFileQuery {
        format,
        report,
    })))
}

#[test]
fn without_a_printer_no_file_is_made() {
    let app = book();
    let error = ask(&app, FileFormat::Csv, report("Balance sheet", 2)).unwrap_err();
    assert_eq!(error.code(), "report.printer_missing");
}

#[test]
fn the_printer_makes_the_file_and_it_comes_back_whole() {
    let mut app = book();
    let printer = Arc::new(StandIn::default());
    app.set_printer(printer.clone());
    for (format, media_type) in [
        (FileFormat::Csv, "text/csv"),
        (
            FileFormat::Xlsx,
            "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        ),
        (FileFormat::Pdf, "application/pdf"),
    ] {
        let Answer::ReportFile(file) = ask(&app, format, report("Balance sheet", 2)).unwrap()
        else {
            panic!("not a file");
        };
        assert_eq!(file.media_type, media_type);
        let bytes = STANDARD.decode(file.content).unwrap();
        assert_eq!(
            String::from_utf8(bytes).unwrap(),
            format!("Balance sheet as {}", format.extension())
        );
    }
    assert_eq!(printer.asked.lock().unwrap().len(), 3);
}

#[test]
fn a_report_that_cannot_be_made_into_a_file_says_why() {
    let mut app = book();
    let printer = Arc::new(StandIn::default());
    app.set_printer(printer.clone());

    // A row with too few cells never reaches the printer.
    let mut uneven = report("Balance sheet", 2);
    uneven.rows[1].cells.pop();
    let error = ask(&app, FileFormat::Pdf, uneven).unwrap_err();
    assert_eq!(error.code(), "report.print_failed");
    assert!(printer.asked.lock().unwrap().is_empty());

    let error = ask(&app, FileFormat::Pdf, report("Broken", 1)).unwrap_err();
    assert_eq!(error.code(), "report.print_failed");
    assert_eq!(
        error.report().details.get("detail").map(String::as_str),
        Some("the template stopped")
    );
}

#[test]
fn a_pdf_holds_a_few_thousand_rows_and_a_workbook_any_number() {
    let mut app = book();
    app.set_printer(Arc::new(StandIn::default()));
    let long = report("Assets:Checking", MOST_PRINTED_ROWS + 1);
    let error = ask(&app, FileFormat::Pdf, long.clone()).unwrap_err();
    assert_eq!(error.code(), "report.too_long_to_print");
    let details = error.report().details;
    assert_eq!(details.get("most").map(String::as_str), Some("5000"));
    assert_eq!(details.get("rows").map(String::as_str), Some("5001"));
    assert!(ask(&app, FileFormat::Xlsx, long.clone()).is_ok());
    assert!(ask(&app, FileFormat::Csv, long).is_ok());
}
