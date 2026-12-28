//! The lists that are taken out, by the names they go by there, and how they reach what writes them.

use std::fs;
use std::io::{self, Write};
use std::path::Path;

use grev_store::{BookList, Cell, Column};

use super::documents::{DOCUMENT_COLUMNS, Documents, LINK_COLUMNS};
use super::{LISTS_DIR, at, new_file};
use crate::app::App;
use crate::error::AppError;

/// What writes lists as they are read, a row at a time: each into a CSV file, and all of them into
/// one workbook with a sheet for each.
pub trait WriteLists {
    /// Begins a list. `csv` is its own file, and is handed over again with each row.
    fn begin(&mut self, list: &ListHead<'_>, csv: &mut dyn Write) -> io::Result<()>;

    /// The list's next row, a cell for each of its columns.
    fn row(&mut self, cells: &[Cell<'_>], csv: &mut dyn Write) -> io::Result<()>;

    /// The list has all its rows.
    fn end(&mut self) -> io::Result<ListFacts>;

    /// Writes the workbook, now that it has all its lists.
    fn finish(self: Box<Self>, about: &AboutLists, to: &mut (dyn Write + Send)) -> io::Result<()>;
}

/// A list that is about to be written.
#[derive(Clone, Copy, Debug)]
pub struct ListHead<'a> {
    /// The name of its sheet.
    pub title: &'a str,
    pub columns: &'a [Column],
    pub rows: u64,
    /// What its sheet says if there are more rows than a sheet can hold. It has none of them then.
    pub too_long: &'a str,
}

/// What became of a list as it was written.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct ListFacts {
    /// Whether its sheet has its rows.
    pub in_workbook: bool,
    /// How many texts were longer than a cell can hold, and are cut short in the workbook.
    pub cut: u64,
    /// How many texts have a mark before them in the CSV file, so that a spreadsheet does not take
    /// them for a formula.
    pub marked: u64,
}

/// What a workbook says of itself, on its first sheet.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct AboutLists {
    pub title: String,
    /// Said under the title.
    pub lines: Vec<String>,
    pub lists: Vec<AboutList>,
    /// What the reader should know, a paragraph each.
    pub notes: Vec<String>,
}

/// A list as the first sheet tells of it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct AboutList {
    pub title: String,
    pub holds: String,
    pub rows: u64,
    /// Its CSV file, by its path in the folder.
    pub file: String,
}

/// Where a list comes from.
enum Source {
    Book(BookList),
    Documents,
    DocumentLinks,
}

/// A list, and what it is called outside the book.
pub(super) struct List {
    source: Source,
    pub(super) title: &'static str,
    /// Its CSV file's name, without its end.
    file: &'static str,
    /// What it holds, in a sentence.
    pub(super) holds: &'static str,
}

impl List {
    pub(super) fn path(&self) -> String {
        format!("{LISTS_DIR}/{}.csv", self.file)
    }

    fn columns(&self) -> &'static [Column] {
        match self.source {
            Source::Book(list) => list.columns(),
            Source::Documents => DOCUMENT_COLUMNS,
            Source::DocumentLinks => LINK_COLUMNS,
        }
    }
}

const fn list(
    source: Source,
    title: &'static str,
    file: &'static str,
    holds: &'static str,
) -> List {
    List {
        source,
        title,
        file,
        holds,
    }
}

/// Every list, in the order they are told of.
static LISTS: [List; 17] = [
    list(
        Source::Book(BookList::Accounts),
        "Accounts",
        "accounts",
        "Every account and its balance, without the accounts inside it.",
    ),
    list(
        Source::Book(BookList::Commodities),
        "Currencies and shares",
        "currencies-and-shares",
        "What the accounts hold.",
    ),
    list(
        Source::Book(BookList::Transactions),
        "Transactions",
        "transactions",
        "Every transaction. Its amounts are in Splits.",
    ),
    list(
        Source::Book(BookList::Splits),
        "Splits",
        "splits",
        "The amounts of every transaction: a row for each account it touches.",
    ),
    list(
        Source::Book(BookList::Prices),
        "Prices",
        "prices",
        "Every price and exchange rate.",
    ),
    list(
        Source::Book(BookList::Budgets),
        "Budgets",
        "budgets",
        "What each budget plans for each account in each period.",
    ),
    list(
        Source::Book(BookList::Schedules),
        "Schedules",
        "schedules",
        "The transactions and invoices that come again and again.",
    ),
    list(
        Source::Book(BookList::ScheduleSplits),
        "Schedule splits",
        "schedule-splits",
        "The amounts each schedule enters.",
    ),
    list(
        Source::Book(BookList::Rules),
        "Rules",
        "rules",
        "The rules that sort the lines of bank statements.",
    ),
    list(
        Source::Book(BookList::Contacts),
        "Contacts",
        "contacts",
        "Customers, suppliers and employees.",
    ),
    list(
        Source::Book(BookList::Invoices),
        "Invoices and bills",
        "invoices",
        "Every invoice, bill, credit note, expense claim and quote.",
    ),
    list(
        Source::Book(BookList::InvoiceLines),
        "Invoice lines",
        "invoice-lines",
        "The lines of each of them.",
    ),
    list(
        Source::Book(BookList::InvoiceTax),
        "Invoice tax",
        "invoice-tax",
        "The tax on each of them, by rate.",
    ),
    list(
        Source::Book(BookList::Payments),
        "Payments",
        "payments",
        "Money that was paid for them, and money that was paid back.",
    ),
    list(
        Source::Book(BookList::Settlements),
        "Settlements",
        "settlements",
        "What each payment and each credit note was set against.",
    ),
    list(
        Source::Documents,
        "Documents",
        "documents",
        "Every document, and what it is called in the folder of documents.",
    ),
    list(
        Source::DocumentLinks,
        "Document links",
        "document-links",
        "Which document belongs to which transaction.",
    ),
];

/// A list that was written, or that has no rows and was not.
pub(super) struct Written {
    pub(super) list: &'static List,
    pub(super) rows: u64,
    pub(super) facts: ListFacts,
}

/// How many rows each list has.
pub(super) fn lengths(app: &App, documents: &Documents) -> Result<Vec<u64>, AppError> {
    LISTS
        .iter()
        .map(|list| match list.source {
            Source::Book(list) => Ok(app.store.read().list_length(list)?),
            Source::Documents => Ok(documents.len() as u64),
            Source::DocumentLinks => Ok(documents.links().len() as u64),
        })
        .collect()
}

/// Writes every list that has anything in it: its CSV file into `folder`, and all of them with
/// `writer`. `on` hears of each row.
pub(super) fn write(
    app: &App,
    documents: &Documents,
    lengths: &[u64],
    folder: &Path,
    writer: &mut dyn WriteLists,
    on: &mut dyn FnMut(u64) -> Result<(), AppError>,
) -> Result<Vec<Written>, AppError> {
    fs::create_dir(folder).map_err(at(folder))?;
    let mut written = Vec::with_capacity(LISTS.len());
    for (list, &rows) in LISTS.iter().zip(lengths) {
        let mut facts = ListFacts::default();
        if rows > 0 {
            let path = folder.join(format!("{}.csv", list.file));
            let failed = at(&path);
            facts = new_file(&path, |csv| {
                let too_long = format!(
                    "This list has {} rows, more than a sheet can hold. All of them are in {}.",
                    super::note::grouped(rows),
                    list.path()
                );
                let head = ListHead {
                    title: list.title,
                    columns: list.columns(),
                    rows,
                    too_long: &too_long,
                };
                writer.begin(&head, csv).map_err(&failed)?;
                let mut row = |cells: &[Cell<'_>]| {
                    writer.row(cells, csv).map_err(&failed)?;
                    on(1)
                };
                match list.source {
                    Source::Book(list) => app.store.read().each_row(list, &mut row)?,
                    Source::Documents => documents.each_row(&mut row)?,
                    Source::DocumentLinks => documents.each_link(&mut row)?,
                }
                writer.end().map_err(&failed)
            })?;
        }
        written.push(Written { list, rows, facts });
    }
    Ok(written)
}
