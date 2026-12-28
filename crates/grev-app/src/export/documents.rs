//! A book's documents outside the book, where each goes by its date and who it is from.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use grev_domain::{Commodity, CommodityId, DocumentId, TransactionId};
use grev_store::{Cell, Column, DocumentLink, DocumentRow, Found, Holds, extension_for};
use jiff::tz::TimeZone;

use super::{DOCUMENTS_DIR, shortened};
use crate::app::App;
use crate::error::AppError;
use crate::keeping::dated;
use crate::settings::safe_name;

const fn column(name: &'static str, holds: Holds) -> Column {
    Column { name, holds }
}

pub(super) const DOCUMENT_COLUMNS: &[Column] = &[
    column("date", Holds::Day),
    column("supplier", Holds::Words),
    column("title", Holds::Words),
    column("number", Holds::Words),
    column("kind", Holds::Term),
    column("state", Holds::Term),
    column("total", Holds::Amount),
    column("tax", Holds::Amount),
    column("currency", Holds::Words),
    column("due_date", Holds::Day),
    column("notes", Holds::Words),
    column("file", Holds::Words),
    column("original_name", Holds::Words),
    column("media_type", Holds::Id),
    column("bytes", Holds::Count),
    column("added_at", Holds::Moment),
    column("origin", Holds::Term),
    column("superseded_by", Holds::Id),
    column("hash", Holds::Id),
    column("id", Holds::Id),
];

pub(super) const LINK_COLUMNS: &[Column] = &[
    column("date", Holds::Day),
    column("description", Holds::Words),
    column("file", Holds::Words),
    column("transaction_id", Holds::Id),
    column("document_id", Holds::Id),
];

/// What became of the documents.
#[derive(Default)]
pub(super) struct Facts {
    pub(super) taken: u64,
    /// Those that had no file in the book's folder, in words.
    pub(super) missing: Vec<String>,
    /// The files of those that are no longer what they were when they were added.
    pub(super) damaged: Vec<String>,
}

pub(super) struct Document {
    pub(super) row: DocumentRow,
    /// What its file is called outside the book. None if the book has no file of it.
    pub(super) file: Option<String>,
}

impl Document {
    pub(super) fn kilobytes(&self) -> u64 {
        self.row.size.div_ceil(1024)
    }

    /// What a person would know it by.
    pub(super) fn words(&self) -> String {
        let row = &self.row;
        let day = row.issued_on.map(|day| day.to_string()).unwrap_or_default();
        [&day, &row.supplier, &row.title, &row.file_name]
            .into_iter()
            .map(|words| words.split_whitespace().collect::<Vec<_>>().join(" "))
            .filter(|words| !words.is_empty())
            .collect::<Vec<_>>()
            .join(", ")
    }
}

/// Every document of a book by its date, and which transactions they belong to.
pub(super) struct Documents {
    documents: Vec<Document>,
    links: Vec<DocumentLink>,
    currencies: HashMap<CommodityId, Commodity>,
    /// The paths of the documents' files in the folder.
    paths: HashMap<DocumentId, String>,
}

impl Documents {
    pub(super) fn of(app: &App, zone: &TimeZone) -> Result<Self, AppError> {
        let queries = app.store.read();
        let mut rows = queries.documents()?;
        rows.sort_by_key(|row| (dated(row, zone), row.added_at, row.id));
        let originals = app.store.originals();
        let mut names = Names::default();
        let mut documents = Vec::with_capacity(rows.len());
        for row in rows {
            let is_there = originals.check(&row.hash, &row.media_type, row.size)? != Found::Missing;
            let file = is_there.then(|| names.name(&row, zone));
            documents.push(Document { row, file });
        }
        Ok(Self {
            links: queries.document_links()?,
            currencies: queries
                .commodities()?
                .into_iter()
                .map(|commodity| (commodity.id, commodity))
                .collect(),
            paths: documents
                .iter()
                .filter_map(|document| {
                    let file = document.file.as_ref()?;
                    Some((document.row.id, format!("{DOCUMENTS_DIR}/{file}")))
                })
                .collect(),
            documents,
        })
    }

    pub(super) fn len(&self) -> usize {
        self.documents.len()
    }

    pub(super) fn kilobytes(&self) -> u64 {
        self.documents.iter().map(Document::kilobytes).sum()
    }

    pub(super) fn each(&self) -> impl Iterator<Item = &Document> {
        self.documents.iter()
    }

    pub(super) fn links(&self) -> &[DocumentLink] {
        &self.links
    }

    /// The paths of each transaction's documents.
    pub(super) fn by_transaction(&self) -> HashMap<TransactionId, Vec<&str>> {
        let mut found: HashMap<_, Vec<&str>> = HashMap::new();
        for link in &self.links {
            if let Some(path) = self.paths.get(&link.document) {
                found.entry(link.transaction).or_default().push(path);
            }
        }
        found
    }

    pub(super) fn each_row(
        &self,
        row: &mut dyn FnMut(&[Cell<'_>]) -> Result<(), AppError>,
    ) -> Result<(), AppError> {
        for Document { row: document, .. } in &self.documents {
            let currency = document.currency.and_then(|id| self.currencies.get(&id));
            let amount = |amount: Option<grev_domain::Amount>| match (amount, currency) {
                (Some(amount), Some(currency)) => Cell::Amount(amount, currency.scale),
                _ => Cell::Nothing,
            };
            let day = |day: Option<jiff::civil::Date>| day.map(|day| day.to_string());
            let (issued, due) = (day(document.issued_on), day(document.due_on));
            let added = document.added_at.to_string();
            let superseded = document.superseded_by.map(|id| id.to_string());
            let id = document.id.to_string();
            row(&[
                text(issued.as_deref()),
                Cell::Text(&document.supplier),
                Cell::Text(&document.title),
                text(document.number.as_deref()),
                Cell::Text(document.kind.as_str()),
                Cell::Text(document.state.as_str()),
                amount(document.total),
                amount(document.tax),
                text(currency.map(|currency| currency.code.as_str())),
                text(due.as_deref()),
                Cell::Text(&document.notes),
                text(self.paths.get(&document.id).map(String::as_str)),
                Cell::Text(&document.file_name),
                Cell::Text(&document.media_type),
                Cell::Count(i64::try_from(document.size).unwrap_or(i64::MAX)),
                Cell::Text(&added),
                Cell::Text(document.origin.as_str()),
                text(superseded.as_deref()),
                Cell::Text(&document.hash),
                Cell::Text(&id),
            ])?;
        }
        Ok(())
    }

    pub(super) fn each_link(
        &self,
        row: &mut dyn FnMut(&[Cell<'_>]) -> Result<(), AppError>,
    ) -> Result<(), AppError> {
        for link in &self.links {
            row(&[
                Cell::Text(&link.date.to_string()),
                Cell::Text(&link.description),
                text(self.paths.get(&link.document).map(String::as_str)),
                Cell::Text(&link.transaction.to_string()),
                Cell::Text(&link.document.to_string()),
            ])?;
        }
        Ok(())
    }
}

fn text(words: Option<&str>) -> Cell<'_> {
    words.map_or(Cell::Nothing, Cell::Text)
}

/// The names given so far, as a disk compares them: to many, a capital is the same as a small letter.
#[derive(Default)]
struct Names(HashSet<String>);

impl Names {
    /// A name for a document's file that no other has: its day, who it is from, and the end that
    /// goes with what it was found to be.
    fn name(&mut self, row: &DocumentRow, zone: &TimeZone) -> String {
        let stem = Path::new(&row.file_name).file_stem();
        let stem = stem.unwrap_or_default().to_string_lossy();
        let who = [row.supplier.as_str(), row.title.as_str(), &stem]
            .into_iter()
            .find_map(plain_words)
            .unwrap_or_else(|| "Document".to_owned());
        let (day, end) = (dated(row, zone), extension_for(&row.media_type));
        let mut name = format!("{day} {who}.{end}");
        let mut number = 2;
        while !self.0.insert(name.to_uppercase().to_lowercase()) {
            name = format!("{day} {who} {number}.{end}");
            number += 1;
        }
        name
    }
}

/// Words from a paper as part of a file's name. None if nothing is left of them.
fn plain_words(words: &str) -> Option<String> {
    // Some characters are not seen, and turn round what follows them: a name could then be read as
    // another than it is.
    let seen: String = words.chars().filter(|c| !is_unseen(*c)).collect();
    // Dots at its beginning would say nothing, or that it is hidden.
    let short = shortened(safe_name(&seen)?.trim_start_matches(['.', ' ']));
    (!short.is_empty()).then_some(short)
}

fn is_unseen(c: char) -> bool {
    matches!(
        c,
        '\u{ad}' | '\u{61c}' | '\u{180e}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}'
            | '\u{2060}'..='\u{206f}' | '\u{feff}' | '\u{fff9}'..='\u{fffb}'
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_from_a_paper_stays_in_the_folder_and_says_what_it_is() {
        for (words, expected) in [
            ("Stadtwerke Köln", Some("Stadtwerke Köln")),
            ("東京電力", Some("東京電力")),
            ("Ελληνικά Ταχυδρομεία", Some("Ελληνικά Ταχυδρομεία")),
            (r"..\..\Windows\System32", Some("Windows System32")),
            ("../../etc/passwd", Some("etc passwd")),
            ("C:\\", Some("C")),
            ("AT&T / Wireless: \"bill\"?", Some("AT&T Wireless bill")),
            ("two\r\nlines\tand more", Some("two lines and more")),
            ("Smith & Sons Ltd.", Some("Smith & Sons Ltd")),
            // Read from right to left, the end of it would look like another.
            ("Invoice\u{202e}fdp.exe", Some("Invoicefdp.exe")),
            ("zero\u{200b}width", Some("zerowidth")),
            ("CON", None),
            ("nul.pdf", None),
            ("…", Some("…")),
            ("...", None),
            (" \t ", None),
            ("", None),
        ] {
            assert_eq!(plain_words(words).as_deref(), expected, "{words:?}");
        }
        let long = plain_words(&"A very long name. ".repeat(20)).unwrap();
        assert!(long.chars().count() <= 60 && !long.ends_with(['.', ' ']));
    }
}
