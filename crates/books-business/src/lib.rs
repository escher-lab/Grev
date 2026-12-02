//! A business's figures, worked out from what they are given.
//!
//! Nothing here reads a book, opens a file or asks the date. Given a document's date and its
//! terms, [`Terms::due_on`] says when it falls due; given a series' pattern and a number,
//! [`Pattern::format`] writes the number as the document carries it, and [`Pattern::read`]
//! reads one back. Later stages add a document's tax, its open amount and its age.

mod pattern;
mod terms;

pub use pattern::{Pattern, PatternError};
pub use terms::{Terms, TermsError, TermsKind};
