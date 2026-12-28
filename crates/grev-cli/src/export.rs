//! `grev export`: takes everything out of a book, for other programs and for reading without this
//! one.

use std::fmt::Write as _;
use std::path::Path;

use grev_app::api::ExportedView;
use grev_app::{Export, Moment, TakeOut};
use grev_print::Printer;

use crate::{Failure, identity, open, print};

/// Takes everything out of the book in `dir`, into a new folder in `into`.
pub(crate) fn export(dir: &Path, json: bool, into: &Path) -> Result<(), Failure> {
    // Opening it says why it does not open, and brings one from an older version up to this one.
    open(dir)?;
    let wanted = TakeOut {
        book: dir,
        identity: &identity()?,
        printer: &Printer::new(),
        into,
        now: &Moment::now(),
    };
    // Nobody stops it here but by ending the program.
    if let Some(taken) = Export::default().run(&wanted, &mut |_, _| {})? {
        print(json, &taken, || render(&taken));
    }
    Ok(())
}

fn render(taken: &ExportedView) -> String {
    let mut out = format!(
        "Took everything out into {}: {} transactions, with {} document(s).\n`Read me.txt` there \
         says what each file holds.\n",
        taken.folder, taken.transactions, taken.documents
    );
    if taken.missing > 0 {
        let _ = writeln!(
            out,
            "{} document(s) had no file in the book's folder, and could not be taken out. \
             `Read me.txt` names them.",
            taken.missing
        );
    }
    if taken.damaged > 0 {
        let _ = writeln!(
            out,
            "{} document(s) are no longer what they were when they were added. `Read me.txt` names \
             them.",
            taken.damaged
        );
    }
    out
}
