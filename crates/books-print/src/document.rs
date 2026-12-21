//! A business document as a PDF/A-3b, set by Typst: an invoice, a credit note or an expense
//! claim, from what the engine says it says.
//!
//! The document goes to the template as JSON, every word and figure already written out, with
//! the business's logo beside it. The template is the book's own where it keeps one, or the
//! one Books comes with. The file takes the document's id and date as its own, and nothing
//! from the clock, so the same document set twice gives the same file.
//!
//! A Factur-X is the same PDF/A-3b with the invoice's data attached as `factur-x.xml`, the
//! alternative to its pages, and its metadata finished by [`crate::facturx`].
//!
//! A letter to a contact, a statement of account or a reminder, is set the same way, from its
//! own template and its own JSON.

use books_app::api::{InvoicePrint, LetterPrint};
use books_app::{Picture, PrintFailure};
use typst::diag::{FileResult, SourceDiagnostic};
use typst::foundations::{Bytes, Datetime, Duration, Smart};
use typst::syntax::{FileId, RootedPath, Source, VirtualPath, VirtualRoot};
use typst::text::{Font, FontBook};
use typst::utils::LazyHash;
use typst::{Library, World, WorldExt};
use typst_layout::PagedDocument;
use typst_pdf::{PdfOptions, PdfStandard, PdfStandards, Timestamp};

use crate::facturx;
use crate::pdf::{Typesetter, not_found};

/// The template Books sets its business documents with.
pub const INVOICE_TEMPLATE: &str = include_str!("../templates/invoice.typ");

/// The template Books sets its letters with: statements of account and reminders.
pub const LETTER_TEMPLATE: &str = include_str!("../templates/letter.typ");

/// Where the template finds the document's JSON, and a letter's.
const DATA: &str = "invoice.json";
const LETTER_DATA: &str = "letter.json";

/// What a Factur-X's template is given at its end: the invoice's data, attached as the
/// alternative to the pages. Set after the template's last word, it adds nothing to a page.
const ATTACH: &str = "\n#pdf.attach(\"/factur-x.xml\", relationship: \"alternative\", \
    mime-type: \"text/xml\", description: \"Factur-X invoice\")\n";

/// The document set as a PDF/A-3b, with `template` or else the built-in one.
pub(crate) fn set(
    setter: &Typesetter,
    print: &InvoicePrint,
    template: Option<&str>,
    logo: Option<&Picture>,
) -> Result<Vec<u8>, PrintFailure> {
    set_counting(setter, print, template, logo).map(|(pdf, _)| pdf)
}

/// The document set as a PDF/A-3b, and how many pages it took.
pub(crate) fn set_counting(
    setter: &Typesetter,
    print: &InvoicePrint,
    template: Option<&str>,
    logo: Option<&Picture>,
) -> Result<(Vec<u8>, usize), PrintFailure> {
    set_with(setter, print, template, logo, None)
}

/// The document set as a Factur-X: the PDF/A-3b with `xml`, the invoice as data, attached
/// and named in the file's metadata.
pub(crate) fn set_factur_x(
    setter: &Typesetter,
    print: &InvoicePrint,
    template: Option<&str>,
    logo: Option<&Picture>,
    xml: &[u8],
) -> Result<Vec<u8>, PrintFailure> {
    let (pdf, _) = set_with(setter, print, template, logo, Some(xml))?;
    facturx::finish(&pdf)
}

/// The document set as a PDF/A-3b with `attached` as its Factur-X data, where there is any,
/// and how many pages it took.
fn set_with(
    setter: &Typesetter,
    print: &InvoicePrint,
    template: Option<&str>,
    logo: Option<&Picture>,
    attached: Option<&[u8]>,
) -> Result<(Vec<u8>, usize), PrintFailure> {
    let data = serde_json::to_vec(print).map_err(|error| PrintFailure::new(error.to_string()))?;
    let mut text = template.unwrap_or(INVOICE_TEMPLATE).to_owned();
    if attached.is_some() {
        text.push_str(ATTACH);
    }
    set_sheet(
        setter,
        Sheet {
            template: text,
            data_name: DATA,
            data,
            ident: &print.id,
            date: &print.date,
        },
        logo,
        attached,
    )
}

/// A letter set as a PDF/A-3b, with the template Books comes with, and how many pages it took.
pub(crate) fn set_letter(
    setter: &Typesetter,
    print: &LetterPrint,
    logo: Option<&Picture>,
) -> Result<(Vec<u8>, usize), PrintFailure> {
    let data = serde_json::to_vec(print).map_err(|error| PrintFailure::new(error.to_string()))?;
    set_sheet(
        setter,
        Sheet {
            template: LETTER_TEMPLATE.to_owned(),
            data_name: LETTER_DATA,
            data,
            ident: &print.id,
            date: &print.date,
        },
        logo,
        None,
    )
}

/// What is set: a template's text, the JSON it reads and where, and the id and date the file
/// takes as its own.
struct Sheet<'a> {
    template: String,
    data_name: &'static str,
    data: Vec<u8>,
    ident: &'a str,
    date: &'a str,
}

/// A sheet set as a PDF/A-3b with `attached` as its Factur-X data, where there is any, and how
/// many pages it took.
fn set_sheet(
    setter: &Typesetter,
    sheet: Sheet<'_>,
    logo: Option<&Picture>,
    attached: Option<&[u8]>,
) -> Result<(Vec<u8>, usize), PrintFailure> {
    let path = VirtualPath::new("/invoice.typ").expect("a plain path");
    let id = FileId::new(RootedPath::new(VirtualRoot::Project, path));
    let paper = Paper {
        setter,
        template: Source::new(id, sheet.template),
        data_name: sheet.data_name,
        data: Bytes::new(sheet.data),
        attached: attached.map(|xml| Bytes::new(xml.to_vec())),
        logo: logo.map(|picture| {
            (
                format!("logo.{}", picture.extension),
                Bytes::new(picture.bytes.clone()),
            )
        }),
    };
    let document = typst::compile::<PagedDocument>(&paper)
        .output
        .map_err(|errors| paper.failure(&errors))?;
    let standards = PdfStandards::new(&[PdfStandard::A_3b])
        .map_err(|error| PrintFailure::new(error.message().to_string()))?;
    let options = PdfOptions {
        ident: Smart::Custom(sheet.ident.to_owned()),
        timestamp: timestamp(sheet.date),
        standards,
        ..PdfOptions::default()
    };
    let pdf = typst_pdf::pdf(&document, &options).map_err(|errors| paper.failure(&errors))?;
    comemo::evict(8);
    Ok((pdf, document.pages().len()))
}

/// The document's own date, as the file's: `2027-01-15`, at midnight UTC.
fn timestamp(date: &str) -> Option<Timestamp> {
    let mut parts = date.splitn(3, '-');
    let year = parts.next()?.parse().ok()?;
    let month = parts.next()?.parse().ok()?;
    let day = parts.next()?.parse().ok()?;
    Datetime::from_ymd(year, month, day).map(Timestamp::new_utc)
}

/// What Typst sees: the template, the document, the typeface, the logo, and a Factur-X's
/// data. Nothing else.
struct Paper<'a> {
    setter: &'a Typesetter,
    template: Source,
    /// Where the template finds its JSON, without the leading slash.
    data_name: &'static str,
    data: Bytes,
    /// The invoice as data, for a Factur-X.
    attached: Option<Bytes>,
    /// The logo's path, without its leading slash, and its bytes.
    logo: Option<(String, Bytes)>,
}

impl Paper<'_> {
    /// What went wrong, with the line of the template it went wrong on, so that whoever wrote
    /// a template of their own can find it.
    fn failure(&self, errors: &[SourceDiagnostic]) -> PrintFailure {
        PrintFailure::new(
            errors
                .iter()
                .map(|error| {
                    let line = (error.span.id() == Some(self.template.id()))
                        .then(|| self.range(error.span))
                        .flatten()
                        .and_then(|range| self.template.lines().byte_to_line(range.start));
                    let mut said = match line {
                        Some(line) => format!("line {}: {}", line + 1, error.message),
                        None => error.message.to_string(),
                    };
                    for hint in &error.hints {
                        said.push_str(&format!(" ({})", hint.v));
                    }
                    said
                })
                .collect::<Vec<_>>()
                .join("; "),
        )
    }
}

impl World for Paper<'_> {
    fn library(&self) -> &LazyHash<Library> {
        &self.setter.library
    }

    fn book(&self) -> &LazyHash<FontBook> {
        &self.setter.book
    }

    fn main(&self) -> FileId {
        self.template.id()
    }

    fn source(&self, id: FileId) -> FileResult<Source> {
        if id == self.template.id() {
            Ok(self.template.clone())
        } else {
            Err(not_found(id))
        }
    }

    fn file(&self, id: FileId) -> FileResult<Bytes> {
        let path = id.get();
        if !matches!(path.root(), VirtualRoot::Project) {
            return Err(not_found(id));
        }
        let name = path.vpath().get_without_slash();
        if name == self.data_name {
            return Ok(self.data.clone());
        }
        if let Some(xml) = &self.attached
            && name == facturx::FILE_NAME
        {
            return Ok(xml.clone());
        }
        match &self.logo {
            Some((logo, bytes)) if name == logo => Ok(bytes.clone()),
            _ => Err(not_found(id)),
        }
    }

    fn font(&self, index: usize) -> Option<Font> {
        self.setter.fonts.get(index).cloned()
    }

    fn today(&self, _offset: Option<Duration>) -> Option<Datetime> {
        None
    }
}

#[cfg(test)]
mod tests {
    use books_app::api::{
        InvoiceKind, LetterRow, PrintedFact, PrintedHeads, PrintedLine, PrintedParty, PrintedTotal,
    };

    use super::*;

    /// A made-up invoice from a made-up business, with every place the template reads filled.
    pub(crate) fn sample(language: &str, paper: &str, lines: usize) -> InvoicePrint {
        let fact = |label: &str, value: &str| PrintedFact {
            label: label.to_owned(),
            value: value.to_owned(),
        };
        let line = |number: usize| PrintedLine {
            description: format!("Design work, stage {number}"),
            detail: vec!["1 January 2027 to 15 January 2027".to_owned()],
            quantity: "10 hours".to_owned(),
            price: "85.00".to_owned(),
            discount: "10%".to_owned(),
            tax: "19%".to_owned(),
            amount: "765.00".to_owned(),
        };
        InvoicePrint {
            id: "0193f4d2-0000-7000-8000-000000000001".to_owned(),
            date: "2027-01-15".to_owned(),
            language: language.to_owned(),
            kind: InvoiceKind::Invoice,
            draft: false,
            paper: paper.to_owned(),
            title: "Invoice".to_owned(),
            number: "INV-2027-0012".to_owned(),
            logo: None,
            seller: PrintedParty {
                name: "Fjord Studio".to_owned(),
                contact: "Ana Example".to_owned(),
                address: vec!["Musterstraße 1".to_owned(), "10115 Berlin".to_owned()],
            },
            buyer: PrintedParty {
                name: "Harbor Lane Bakery".to_owned(),
                contact: "Sam Example".to_owned(),
                address: vec!["Hafenweg 2".to_owned(), "20095 Hamburg".to_owned()],
            },
            buyer_label: String::new(),
            return_address: "Fjord Studio · Musterstraße 1 · 10115 Berlin".to_owned(),
            facts: vec![
                fact("Invoice number", "INV-2027-0012"),
                fact("Invoice date", "15 January 2027"),
                fact("Due date", "14 February 2027"),
                fact("Customer number", "C-0042"),
            ],
            heads: PrintedHeads {
                description: "Description".to_owned(),
                quantity: "Quantity".to_owned(),
                price: "Unit price".to_owned(),
                discount: "Discount".to_owned(),
                tax: "Tax".to_owned(),
                amount: "Amount".to_owned(),
            },
            discounts: true,
            taxes: true,
            lines: (1..=lines).map(line).collect(),
            totals: vec![
                PrintedTotal {
                    label: "Net".to_owned(),
                    value: "765.00".to_owned(),
                    strong: false,
                },
                PrintedTotal {
                    label: "VAT 19% on 765.00".to_owned(),
                    value: "145.35".to_owned(),
                    strong: false,
                },
                PrintedTotal {
                    label: "Total".to_owned(),
                    value: "EUR 910.35".to_owned(),
                    strong: true,
                },
            ],
            payment: vec![
                "Please pay EUR 910.35 by 14 February 2027.".to_owned(),
                "Please give INV-2027-0012 as the reference.".to_owned(),
            ],
            bank: vec![
                fact("IBAN", "DE00 0000 0000 0000 0000 00"),
                fact("BIC", "TESTDEFFXXX"),
            ],
            notes: vec!["Thank you for your custom.".to_owned()],
            footer: vec![
                fact("VAT ID", "DE000000000"),
                fact("Email", "studio@example.com"),
            ],
            page: "Page {page} of {pages}".to_owned(),
            draft_mark: "Draft".to_owned(),
        }
    }

    fn pdf(print: &InvoicePrint, template: Option<&str>) -> Result<Vec<u8>, PrintFailure> {
        set(&Typesetter::new(), print, template, None)
    }

    #[test]
    fn an_invoice_is_set_as_pdf_a_on_either_paper() {
        for paper in ["a4", "us-letter"] {
            let file = pdf(&sample("en", paper, 2), None).unwrap();
            assert!(file.starts_with(b"%PDF-"), "{paper}");
            let text = String::from_utf8_lossy(&file);
            assert!(
                text.contains("pdfaid:part"),
                "{paper}: no PDF/A identification"
            );
        }
    }

    #[test]
    fn the_same_document_set_twice_gives_the_same_file() {
        let print = sample("de", "a4", 3);
        assert_eq!(pdf(&print, None).unwrap(), pdf(&print, None).unwrap());
    }

    #[test]
    fn a_draft_and_a_long_invoice_are_set_too() {
        let mut draft = sample("en", "a4", 40);
        draft.draft = true;
        draft.number = String::new();
        draft.title = "Draft invoice".to_owned();
        let (_, pages) = set_counting(&Typesetter::new(), &draft, None, None).unwrap();
        assert!(pages >= 2, "{pages} pages");
    }

    #[test]
    fn a_template_of_ones_own_is_used_and_its_mistakes_named_by_line() {
        let own = "#let invoice = json(\"/invoice.json\")\n= #invoice.title #invoice.number\n";
        assert!(pdf(&sample("en", "a4", 1), Some(own)).is_ok());
        let broken = "#let invoice = json(\"/invoice.json\")\n\n#invoice.nothing_here\n";
        let failure = pdf(&sample("en", "a4", 1), Some(broken)).unwrap_err();
        assert!(failure.detail.starts_with("line 3:"), "{}", failure.detail);
        let reaching = "#read(\"/etc/passwd\")";
        assert!(pdf(&sample("en", "a4", 1), Some(reaching)).is_err());
    }

    /// A made-up statement of account from a made-up business, with every place the letter
    /// template reads filled, and `rows` lines in its table.
    fn statement(paper: &str, rows: usize) -> LetterPrint {
        let fact = |label: &str, value: &str| PrintedFact {
            label: label.to_owned(),
            value: value.to_owned(),
        };
        let mut lines = vec![LetterRow {
            cells: vec![
                "1 January 2027".to_owned(),
                "Balance brought forward".to_owned(),
                String::new(),
                String::new(),
                "1,250.00".to_owned(),
            ],
            strong: true,
        }];
        lines.extend((1..=rows).map(|number| LetterRow {
            cells: vec![
                "15 January 2027".to_owned(),
                format!("Invoice INV-2027-{number:04}"),
                "14 February 2027".to_owned(),
                "910.35".to_owned(),
                "2,160.35".to_owned(),
            ],
            strong: false,
        }));
        LetterPrint {
            id: "0193f4d2-0000-7000-8000-000000000002-statement".to_owned(),
            date: "2027-03-31".to_owned(),
            language: "en".to_owned(),
            kind: "statement".to_owned(),
            paper: paper.to_owned(),
            title: "Statement of account".to_owned(),
            logo: None,
            seller: PrintedParty {
                name: "Fjord Studio".to_owned(),
                contact: "Ana Example".to_owned(),
                address: vec!["1 Example Road".to_owned(), "Seattle, WA 98101".to_owned()],
            },
            buyer: PrintedParty {
                name: "Harbor Lane Bakery".to_owned(),
                contact: "Sam Example".to_owned(),
                address: vec!["2 Harbor Lane".to_owned(), "Tacoma, WA 98402".to_owned()],
            },
            return_address: "Fjord Studio · 1 Example Road · Seattle, WA 98101".to_owned(),
            facts: vec![
                fact("Date", "31 March 2027"),
                fact("Customer number", "C-0042"),
            ],
            opening: vec![
                "Dear Sam Example,".to_owned(),
                "Here is your account with us from 1 January 2027 to 31 March 2027.".to_owned(),
            ],
            heads: ["Date", "Item", "Due", "Amount", "Balance"]
                .map(str::to_owned)
                .to_vec(),
            figures: vec![false, false, false, true, true],
            wide: 1,
            rows: lines,
            totals: vec![PrintedTotal {
                label: "Balance on 31 March 2027".to_owned(),
                value: "USD 2,160.35".to_owned(),
                strong: true,
            }],
            ageing_title: "The balance by due date".to_owned(),
            ageing: vec![
                fact("Not yet due", "910.35"),
                fact("1 to 30 days overdue", "1,250.00"),
                fact("31 to 60 days overdue", "0.00"),
                fact("61 to 90 days overdue", "0.00"),
                fact("Over 90 days overdue", "0.00"),
            ],
            closing: vec![
                "You owe USD 2,160.35.".to_owned(),
                "Of this, USD 1,250.00 is overdue.".to_owned(),
            ],
            bank: vec![
                fact("Account", "000123456789"),
                fact("Routing", "000000000"),
            ],
            sign_off: "Kind regards,".to_owned(),
            signer: "Fjord Studio".to_owned(),
            footer: vec![fact("Email", "studio@example.com")],
            page: "Page {page} of {pages}".to_owned(),
        }
    }

    /// With `BOOKS_PRINT_SAMPLES` naming a folder, each letter set on either paper is written
    /// there to be looked at.
    #[test]
    fn a_letter_is_set_as_pdf_a_on_either_paper() {
        for paper in ["a4", "us-letter"] {
            let (file, pages) = set_letter(&Typesetter::new(), &statement(paper, 3), None).unwrap();
            assert!(file.starts_with(b"%PDF-"), "{paper}");
            let text = String::from_utf8_lossy(&file);
            assert!(
                text.contains("pdfaid:part"),
                "{paper}: no PDF/A identification"
            );
            assert_eq!(pages, 1, "{paper}");
            if let Some(folder) = std::env::var_os("BOOKS_PRINT_SAMPLES") {
                let name = format!("statement-{paper}.pdf");
                std::fs::write(std::path::PathBuf::from(folder).join(name), &file).unwrap();
            }
        }
    }

    #[test]
    fn the_same_letter_set_twice_gives_the_same_file() {
        let letter = statement("a4", 4);
        let setter = Typesetter::new();
        assert_eq!(
            set_letter(&setter, &letter, None).unwrap().0,
            set_letter(&setter, &letter, None).unwrap().0
        );
    }

    #[test]
    fn a_long_statement_runs_on_and_a_letter_with_no_table_is_set_too() {
        let (_, pages) = set_letter(&Typesetter::new(), &statement("a4", 60), None).unwrap();
        assert!(pages >= 2, "{pages} pages");
        let mut settled = statement("us-letter", 0);
        settled.rows.clear();
        settled.totals.clear();
        settled.ageing.clear();
        settled.bank.clear();
        settled.closing = vec!["Your account is settled.".to_owned()];
        assert!(set_letter(&Typesetter::new(), &settled, None).is_ok());
    }
}
