//! Reports as files: CSV, a spreadsheet workbook, or a PDF.
//!
//! What a file shows is a [`PrintedReport`]: the words as the reader reads them and the
//! figures as the book keeps them. Whoever asks puts it together from what they show (the
//! interface with its words and the reader's locale, the command line with its own), so a
//! file says what the screen said. The engine hands it to a [`PrintReports`], which the
//! command line and the desktop app give it: setting PDFs takes a typesetter many times the
//! size of the engine, kept out of it as the document reader is.

use std::io;
use std::path::Path;
use std::sync::Arc;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;

use crate::api::{
    FileFormat, InvoicePrint, LetterPrint, PrintedReport, ReportFileQuery, ReportFileView,
    TemplateKind,
};
use crate::app::App;
use crate::error::AppError;
use crate::export::WriteLists;

/// The most rows a PDF is set with: some hundred pages. A spreadsheet or CSV file takes any
/// number.
pub const MOST_PRINTED_ROWS: usize = 5_000;

/// Something that makes a printed report into a file of one format, and, where it can, sets
/// the business's documents.
pub trait PrintReports: Send + Sync {
    fn print(&self, report: &PrintedReport, format: FileFormat) -> Result<Vec<u8>, PrintFailure>;

    /// A business document set as a PDF with `template`, Typst's text, or with the template
    /// this printer comes with where that is none. `logo` is the business's picture, which the
    /// document names in its `logo`. A printer that sets no documents refuses.
    fn document(
        &self,
        print: &InvoicePrint,
        template: Option<&str>,
        logo: Option<&Picture>,
    ) -> Result<Vec<u8>, PrintFailure> {
        let _ = (print, template, logo);
        Err(PrintFailure::new("documents cannot be set here"))
    }

    /// An invoice or credit note set as a Factur-X: the PDF/A-3b [`Self::document`] sets, with
    /// `xml`, the invoice as data in CII, attached as `factur-x.xml` and named in the file's
    /// metadata. A printer that sets no documents refuses.
    fn factur_x(
        &self,
        print: &InvoicePrint,
        template: Option<&str>,
        logo: Option<&Picture>,
        xml: &[u8],
    ) -> Result<Vec<u8>, PrintFailure> {
        let _ = (print, template, logo, xml);
        Err(PrintFailure::new("documents cannot be set here"))
    }

    /// A letter to a contact set as a PDF: a statement of their account, or a reminder of what
    /// is overdue. `logo` is the business's picture, which the letter names in its `logo`. A
    /// printer that sets no letters refuses.
    fn letter(&self, print: &LetterPrint, logo: Option<&Picture>) -> Result<Vec<u8>, PrintFailure> {
        let _ = (print, logo);
        Err(PrintFailure::new("letters cannot be set here"))
    }

    /// The template this printer sets a kind of document with, as Typst's text; none where it
    /// sets no documents.
    fn template(&self, kind: TemplateKind) -> Option<String> {
        let _ = kind;
        None
    }

    /// What writes the lists of a whole book. `place` is a folder on the disk they go to, for what
    /// has to wait there. A printer that writes no lists refuses.
    fn lists(&self, place: &Path) -> io::Result<Box<dyn WriteLists>> {
        let _ = place;
        Err(io::Error::other("lists cannot be written here"))
    }
}

/// A picture handed to a template, such as the business's logo.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Picture {
    pub bytes: Vec<u8>,
    /// What kind of picture it is, as a file's extension: png, jpg, gif or webp.
    pub extension: &'static str,
}

/// Why a file could not be made.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct PrintFailure {
    pub detail: String,
}

impl PrintFailure {
    pub fn new(detail: impl Into<String>) -> Self {
        Self {
            detail: detail.into(),
        }
    }
}

impl std::fmt::Display for PrintFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.detail)
    }
}

impl App {
    /// Hands over what makes reports into files. Without it, asking for one is refused.
    pub fn set_printer(&mut self, printer: Arc<dyn PrintReports>) {
        self.printer = Some(printer);
    }

    /// A report made into a file of the format asked for.
    pub fn report_file(&self, query: &ReportFileQuery) -> Result<Vec<u8>, AppError> {
        let report = &query.report;
        if let Some(row) = report
            .rows
            .iter()
            .position(|row| row.cells.len() != report.columns.len())
        {
            return Err(AppError::PrintFailed {
                detail: format!(
                    "row {} has {} cells for {} columns",
                    row + 1,
                    report.rows[row].cells.len(),
                    report.columns.len()
                ),
            });
        }
        if query.format == FileFormat::Pdf && report.rows.len() > MOST_PRINTED_ROWS {
            return Err(AppError::TooLongToPrint {
                rows: report.rows.len(),
                most: MOST_PRINTED_ROWS,
            });
        }
        let printer = self.printer.as_ref().ok_or(AppError::PrinterMissing)?;
        printer
            .print(report, query.format)
            .map_err(|failure| AppError::PrintFailed {
                detail: failure.detail,
            })
    }

    pub(crate) fn report_file_view(
        &self,
        query: &ReportFileQuery,
    ) -> Result<ReportFileView, AppError> {
        let bytes = self.report_file(query)?;
        Ok(ReportFileView {
            media_type: query.format.media_type().to_owned(),
            content: STANDARD.encode(bytes),
        })
    }
}
