//! A business's figures, worked out from what they are given.
//!
//! Nothing here reads a book, opens a file or asks the date. Given a document's lines and the
//! rates of its tax codes, [`work_out`] gives its nets, its tax by code and part, and its
//! totals; [`line_amount`] gives one line's amount from its quantity, price and discount. Given
//! a document's date and its terms, [`Terms::due_on`] says when it falls due; given a series'
//! pattern and a number, [`Pattern::format`] writes the number as the document carries it, and
//! [`Pattern::read`] reads one back. Later stages add a document's open amount and its age.

mod exact;
mod figures;
mod pattern;
mod terms;

pub use exact::{Exact, ExactError};
pub use figures::{Figures, FiguresError, Line, TaxPart, line_amount, share_out, work_out};
pub use pattern::{Pattern, PatternError};
pub use terms::{Terms, TermsError, TermsKind};
