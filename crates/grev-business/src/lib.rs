//! A business's figures, worked out from what they are given.
//!
//! Nothing here reads a book, opens a file or asks the date. Given a document's lines and the
//! rates of its tax codes, [`work_out`] gives its nets, its tax by code and part, and its
//! totals; [`line_amount`] gives one line's amount from its quantity, price and discount. Given
//! a document's date and its terms, [`Terms::due_on`] says when it falls due; given a series'
//! pattern and a number, [`Pattern::format`] writes the number as the document carries it, and
//! [`Pattern::read`] reads one back. Given a contact's items in a receivable or payable account
//! and the allocations that pair them, [`open_amounts`] says what is still open on each on any
//! day, [`share_payment`] shares a payment out among them, [`Aged`] says how long what is owed has
//! been waiting, and [`early_discount`] what paying early takes off. [`iban_is_sound`] shows a slip
//! in an IBAN.

mod exact;
mod figures;
mod iban;
mod open;
mod pattern;
mod terms;

pub use exact::{Exact, ExactError};
pub use figures::{Figures, FiguresError, Line, TaxPart, line_amount, share_out, work_out};
pub use iban::{check_digits, iban_is_sound};
pub use open::{
    AGE_BUCKETS, AgeBasis, Aged, Candidate, EarlyDiscount, Item, ItemKey, Owed, Pairing, bucket,
    days_from, early_discount, open_amounts, share_payment,
};
pub use pattern::{Pattern, PatternError};
pub use terms::{Terms, TermsError, TermsKind};
