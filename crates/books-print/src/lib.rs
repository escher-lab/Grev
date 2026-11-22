//! Reports as files: CSV, spreadsheet workbooks, and PDFs.
//!
//! The engine hands a [`PrintedReport`] here through [`PrintReports`]; the command line and
//! the desktop app give it a [`Printer`]. Each format draws the same printed report, so the
//! files and the screen agree.
//!
//! PDFs are set by Typst from the template in `templates/`, in Hanken Grotesk, which travels
//! inside the program. Typst sees only what this crate hands it: the template, the report as
//! JSON, and the typeface. Nothing is read from the disk and no package is fetched.

mod csv;
mod measure;
mod pdf;
mod xlsx;

use books_app::api::{FileFormat, PrintedReport};
use books_app::{PrintFailure, PrintReports};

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
}
