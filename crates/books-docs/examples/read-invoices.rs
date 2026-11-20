//! Reads every XML file in a folder, and those below it, as an e-invoice, and says what each
//! gave: a check of the reader against invoices from elsewhere, such as the XRechnung test
//! suite, or one's own. Nothing leaves this computer.
//!
//!   cargo run -p books-docs --example read-invoices -- <folder>

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use books_docs::read_invoice;

fn files(folder: &Path, found: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            files(&path, found);
        } else if path
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("xml"))
        {
            found.push(path);
        }
    }
}

fn main() -> ExitCode {
    let Some(folder) = std::env::args().nth(1) else {
        eprintln!("read-invoices: give a folder of XML files");
        return ExitCode::FAILURE;
    };
    let mut found = Vec::new();
    files(Path::new(&folder), &mut found);
    found.sort();

    let (mut read, mut complete) = (0, 0);
    for path in &found {
        let name = path.strip_prefix(&folder).unwrap_or(path).display();
        let Ok(bytes) = std::fs::read(path) else {
            println!("{name}: could not be opened");
            continue;
        };
        match read_invoice(&bytes) {
            Some(invoice) => {
                read += 1;
                let whole = invoice.number.is_some()
                    && invoice.issued_on.is_some()
                    && invoice.currency.is_some()
                    && invoice.seller.name.is_some()
                    && invoice.gross.is_some()
                    && invoice.due.is_some();
                complete += usize::from(whole);
                println!(
                    "{name}: {:?}{} {} of {}, {} {} gross, {} due, from {}, {} lines{}",
                    invoice.syntax,
                    if invoice.credit_note {
                        " credit note"
                    } else {
                        ""
                    },
                    invoice.number.as_deref().unwrap_or("(no number)"),
                    invoice.issued_on.as_deref().unwrap_or("(no date)"),
                    invoice.currency.as_deref().unwrap_or("(no currency)"),
                    invoice.gross.as_deref().unwrap_or("(none)"),
                    invoice.due.as_deref().unwrap_or("(none)"),
                    invoice.seller.name.as_deref().unwrap_or("(no seller)"),
                    invoice.lines.len(),
                    if whole { "" } else { "  <- something missing" },
                );
            }
            None => println!("{name}: not an invoice"),
        }
    }
    println!(
        "\n{} files: {read} read as invoices, {complete} with number, date, currency, seller, gross and amount due.",
        found.len()
    );
    ExitCode::SUCCESS
}
