//! What is said of the files, in plain words: in the note beside them, and on the first sheet of the
//! workbook.

use std::fmt::Write as _;

use super::lists::{AboutList, AboutLists, Written};
use super::{DOCUMENTS_DIR, LEDGER_FILE, LISTS_DIR, documents, ledger};
use crate::backups::Moment;

/// How many of one kind the note names. The rest are counted.
const MOST_NAMED: usize = 100;

/// What there is to say.
pub(super) struct Facts<'a> {
    pub(super) book: &'a str,
    pub(super) now: &'a Moment,
    /// The workbook's name.
    pub(super) workbook: &'a str,
    pub(super) lists: &'a [Written],
    pub(super) ledger: &'a ledger::Facts,
    pub(super) documents: documents::Facts,
}

const HOW_TO_READ: [&str; 6] = [
    "An amount reads as it does in Grev: what was earned, what is owed and what was put in are \
     positive numbers. The column \"value\" is for adding up. What goes into an account is positive \
     there and what comes out of it is negative, so that each transaction adds up to nothing.",
    "The figures of a credit note are as they are printed on it. Multiply them by the column \
     \"sign\", which is -1 there, to add them to those of the invoices.",
    "A payment and a refund are both positive numbers. The column \"kind\" says which way the money \
     went.",
    "Rows that belong together have the same id. The splits of a transaction, for one, have its id \
     as their \"transaction id\".",
    "Times are in UTC.",
    "A workbook keeps 15 digits of a figure. The CSV files have every digit.",
];

impl Facts<'_> {
    /// When the book was as it is told of here.
    fn moment(&self) -> String {
        let then = self.now.zone.to_datetime(self.now.at);
        then.strftime("%-d %B %Y at %H:%M").to_string()
    }

    /// What the workbook says of itself.
    pub(super) fn about_lists(&self) -> AboutLists {
        let mut notes: Vec<String> = HOW_TO_READ.map(str::to_owned).into();
        notes.extend(self.cut_short());
        notes.extend(self.left_out());
        AboutLists {
            title: self.book.to_owned(),
            lines: vec![format!("Its lists as they were on {}.", self.moment())],
            lists: self
                .lists
                .iter()
                .filter(|written| written.rows > 0)
                .map(|written| AboutList {
                    title: written.list.title.to_owned(),
                    holds: written.list.holds.to_owned(),
                    rows: written.rows,
                    file: written.list.path(),
                })
                .collect(),
            notes,
        }
    }

    /// The lists that have nothing in them.
    fn left_out(&self) -> Option<String> {
        let empty: Vec<_> = self
            .lists
            .iter()
            .filter(|written| written.rows == 0)
            .map(|written| written.list.title)
            .collect();
        (!empty.is_empty()).then(|| {
            format!(
                "Lists with nothing in them are left out: {}.",
                empty.join(", ")
            )
        })
    }

    fn cut_short(&self) -> Option<String> {
        let cut: u64 = self.lists.iter().map(|written| written.facts.cut).sum();
        (cut > 0).then(|| {
            format!(
                "A cell of a workbook holds 32,767 characters. {} longer and cut short there. The \
                 CSV files have all of {}.",
                are(cut, "text"),
                if cut == 1 { "it" } else { "them" }
            )
        })
    }

    /// The note as it stands in its file.
    pub(super) fn note(&self) -> String {
        let mut note = Note::default();
        note.line(self.book);
        note.line(&format!(
            "Everything in this book, as it was on {}.",
            self.moment()
        ));
        note.paragraph(
            "These files are for other programs, and for reading without Grev. They are copies: \
             whatever is done to them, the book stays as it is.",
        );
        self.say_what_is_here(&mut note);

        note.heading("How to read the lists");
        for sentence in HOW_TO_READ {
            note.point(sentence);
        }
        self.say_what_was_changed(&mut note);
        self.say_what_is_missing(&mut note);

        note.heading("What is only in the book itself");
        note.paragraph(
            "These files do not have the history of every change, saved reports, the lines of bank \
             statements and what they were reconciled with, the lots that a sale was said to be of, \
             the details of jobs, the reminders that were sent, the business's own details, tax \
             rates, terms of payment, number series, templates and settings. All of that is in the \
             book's own folder, and in its backups.",
        );
        note.text
    }

    fn say_what_is_here(&self, note: &mut Note) {
        note.heading("What is here");
        note.file(
            self.workbook,
            "The lists as an Excel workbook, a sheet for each. The first sheet says what each of \
             them holds.",
        );
        note.file(
            LISTS_DIR,
            "The same lists as CSV files, for other programs. The text is UTF-8, the columns are \
             divided by commas, a figure has a full stop before its decimals, and a day is written \
             as 2027-03-14. To look at a list in a spreadsheet, open the workbook instead.",
        );
        note.file(
            LEDGER_FILE,
            "The ledger as plain text: every account, currency, share, price and transaction. \
             hledger reads it, and Ledger should for the most part. An asterisk marks what is \
             reconciled, and an exclamation mark what is cleared. If a day has more than one price \
             for the same thing, this file has the one that Grev goes by. The lists have them all.",
        );
        if self.documents.taken > 0 {
            note.file(
                DOCUMENTS_DIR,
                &format!(
                    "{}, named by date and by who it is from. The list of documents says which file \
                     is which, and the one after it which transaction it belongs to.",
                    counted(self.documents.taken, "document")
                ),
            );
        }
    }

    fn say_what_was_changed(&self, note: &mut Note) {
        let ledger = self.ledger;
        let mut said: Vec<(String, Vec<String>)> = Vec::new();
        for (what, renamed) in [
            ("account", &ledger.accounts),
            ("currency or share", &ledger.commodities),
        ] {
            if !renamed.is_empty() {
                said.push((
                    format!(
                        "A name in {LEDGER_FILE} cannot hold every character, and no two can be the \
                         same. This is what became of each {what} that has another name there:"
                    ),
                    renamed
                        .iter()
                        .map(|(from, to)| format!("\"{from}\" is \"{to}\""))
                        .collect(),
                ));
            }
        }
        if let Some(gains) = &ledger.gains {
            said.push((
                format!(
                    "{} a gain or a loss, but no shares. A ledger file cannot say that of an account \
                     that holds shares, so there these amounts are in an account of their own, \
                     \"{}\". Each says which account it belongs to. Every other balance is as it is \
                     in the book.",
                    counted_verb(gains.splits, "split", "carries", "carry"),
                    gains.account
                ),
                Vec::new(),
            ));
        }
        if ledger.words > 0 {
            said.push((
                format!(
                    "In {} of {LEDGER_FILE}, something that hledger or Ledger would act on was \
                     replaced: a line break, a semicolon, a bracket or a colon. The lists have the \
                     words as they are in the book.",
                    counted(ledger.words, "text")
                ),
                Vec::new(),
            ));
        }
        let marked: u64 = self.lists.iter().map(|written| written.facts.marked).sum();
        if marked > 0 {
            said.push((
                format!(
                    "In the CSV files, {} with =, +, - or @ and {} a ' before it, so that no \
                     spreadsheet takes it for a formula. The workbook has it as it is in the book.",
                    counted_verb(marked, "text", "begins", "begin"),
                    if marked == 1 { "has" } else { "have" }
                ),
                Vec::new(),
            ));
        }
        said.extend(self.cut_short().map(|cut| (cut, Vec::new())));
        for written in self.lists {
            if written.rows > 0 && !written.facts.in_workbook {
                said.push((
                    format!(
                        "{} has {} rows, more than a sheet can hold. All of them are in {}, and none \
                         in the workbook.",
                        written.list.title,
                        grouped(written.rows),
                        written.list.path()
                    ),
                    Vec::new(),
                ));
            }
        }
        if said.is_empty() {
            return;
        }
        note.heading("What had to be changed");
        for (sentence, names) in said {
            note.point(&sentence);
            note.names(&names);
        }
    }

    fn say_what_is_missing(&self, note: &mut Note) {
        let (missing, damaged) = (&self.documents.missing, &self.documents.damaged);
        let empty = self.left_out();
        if missing.is_empty() && damaged.is_empty() && empty.is_none() {
            return;
        }
        note.heading("What is missing");
        if !missing.is_empty() {
            note.point(&format!(
                "{} no file in the book's folder, and could not be taken out:",
                counted_verb(missing.len() as u64, "document", "has", "have")
            ));
            note.names(missing);
        }
        if !damaged.is_empty() {
            note.point(&format!(
                "{} no longer what it was when it was added. The file here is as it was found:",
                are(damaged.len() as u64, "document")
            ));
            note.names(damaged);
        }
        if let Some(empty) = empty {
            note.point(&empty);
        }
    }
}

/// The note as it is written.
#[derive(Default)]
struct Note {
    text: String,
}

impl Note {
    fn line(&mut self, words: &str) {
        // Words from a book stay on their line here too.
        let words: Vec<_> = words.split_whitespace().collect();
        let _ = writeln!(self.text, "{}", words.join(" "));
    }

    fn paragraph(&mut self, words: &str) {
        self.text.push('\n');
        self.line(words);
    }

    fn heading(&mut self, words: &str) {
        let _ = write!(self.text, "\n\n{words}\n{}\n", "-".repeat(words.len()));
    }

    fn file(&mut self, name: &str, holds: &str) {
        let _ = write!(self.text, "\n{name}\n    {holds}\n");
    }

    fn point(&mut self, words: &str) {
        let _ = write!(self.text, "\n- {words}\n");
    }

    fn names(&mut self, names: &[String]) {
        for name in names.iter().take(MOST_NAMED) {
            self.text.push_str("    ");
            self.line(name);
        }
        if names.len() > MOST_NAMED {
            let more = (names.len() - MOST_NAMED) as u64;
            let _ = writeln!(self.text, "    and {} more", grouped(more));
        }
    }
}

/// A number with its thousands apart: `1,234,567`.
pub(super) fn grouped(number: u64) -> String {
    let digits = number.to_string();
    let mut text = String::with_capacity(digits.len() + digits.len() / 3);
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            text.push(',');
        }
        text.push(digit);
    }
    text
}

/// `1 document`, `56 documents`.
fn counted(number: u64, what: &str) -> String {
    let end = if number == 1 { "" } else { "s" };
    format!("{} {what}{end}", grouped(number))
}

fn counted_verb(number: u64, what: &str, one: &str, more: &str) -> String {
    let verb = if number == 1 { one } else { more };
    format!("{} {verb}", counted(number, what))
}

fn are(number: u64, what: &str) -> String {
    counted_verb(number, what, "is", "are")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_have_their_thousands_apart() {
        for (number, written) in [
            (0, "0"),
            (7, "7"),
            (100, "100"),
            (1_000, "1,000"),
            (56_789, "56,789"),
            (1_048_576, "1,048,576"),
        ] {
            assert_eq!(grouped(number), written);
        }
        assert_eq!(counted(1, "document"), "1 document");
        assert_eq!(are(2, "text"), "2 texts are");
    }
}
