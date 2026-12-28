//! Reports as files: CSV, spreadsheet workbooks, and PDFs.
//!
//! The engine hands a [`PrintedReport`] here through [`PrintReports`]; the command line and
//! the desktop app give it a [`Printer`]. Each format draws the same printed report, so the
//! files and the screen agree.
//!
//! PDFs are set by Typst from the templates in `templates/`, in Hanken Grotesk, which travels
//! inside the program. Typst sees only what this crate hands it: the template, the report or
//! document as JSON, the typeface, and a business document's logo. Nothing is read from the
//! disk and no package is fetched.
//!
//! Business documents (invoices, credit notes, expense claims) come here as an
//! [`InvoicePrint`] and leave as PDF/A-3b, set with the book's own template where it keeps
//! one. An invoice can also leave as a Factur-X: the same PDF with its data attached. Letters,
//! statements of account and reminders, come as a [`LetterPrint`] and leave as PDF/A-3b too.
//!
//! The lists of a whole book come a row at a time, through [`WriteLists`], and leave as CSV files and
//! one workbook.

mod csv;
mod document;
mod facturx;
mod lists;
mod measure;
mod pdf;
mod xlsx;

use std::io;
use std::path::Path;

use grev_app::api::{FileFormat, InvoicePrint, LetterPrint, PrintedReport, TemplateKind};
use grev_app::{Picture, PrintFailure, PrintReports, WriteLists};

pub use document::{INVOICE_TEMPLATE, LETTER_TEMPLATE};
pub use pdf::TEMPLATE;

/// Makes reports into files. Making one reads the typeface; each file after that takes
/// milliseconds.
pub struct Printer {
    typesetter: pdf::Typesetter,
}

impl Printer {
    pub fn new() -> Self {
        Self {
            typesetter: pdf::Typesetter::new(),
        }
    }

    /// A report set as a PDF, with how many pages it took.
    pub fn pdf(&self, report: &PrintedReport) -> Result<(Vec<u8>, usize), PrintFailure> {
        self.typesetter.set(report)
    }
}

impl Default for Printer {
    fn default() -> Self {
        Self::new()
    }
}

impl PrintReports for Printer {
    fn print(&self, report: &PrintedReport, format: FileFormat) -> Result<Vec<u8>, PrintFailure> {
        match format {
            FileFormat::Csv => Ok(csv::write(report)),
            FileFormat::Xlsx => xlsx::write(report),
            FileFormat::Pdf => self.pdf(report).map(|(pdf, _)| pdf),
        }
    }

    fn document(
        &self,
        print: &InvoicePrint,
        template: Option<&str>,
        logo: Option<&Picture>,
    ) -> Result<Vec<u8>, PrintFailure> {
        document::set(&self.typesetter, print, template, logo)
    }

    fn factur_x(
        &self,
        print: &InvoicePrint,
        template: Option<&str>,
        logo: Option<&Picture>,
        xml: &[u8],
    ) -> Result<Vec<u8>, PrintFailure> {
        document::set_factur_x(&self.typesetter, print, template, logo, xml)
    }

    fn letter(&self, print: &LetterPrint, logo: Option<&Picture>) -> Result<Vec<u8>, PrintFailure> {
        document::set_letter(&self.typesetter, print, logo).map(|(pdf, _)| pdf)
    }

    fn template(&self, kind: TemplateKind) -> Option<String> {
        match kind {
            TemplateKind::Invoice => Some(INVOICE_TEMPLATE.to_owned()),
        }
    }

    fn lists(&self, place: &Path) -> io::Result<Box<dyn WriteLists>> {
        Ok(Box::new(lists::Lists::begin(place)?))
    }
}
