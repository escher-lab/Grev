//! Reading other programs' books, starting with GnuCash.
//!
//! Reading happens in two steps, so that each can be tested alone:
//!
//! 1. [`gnucash::read`] reads a GnuCash file, in any of its three formats, into a plain
//!    picture of what the file holds: [`gnucash::GnuCashBook`]. Nothing is interpreted yet.
//! 2. [`plan`] turns that picture into this app's own commodities, accounts and
//!    transactions, ready to be written, with a report of everything that had to be
//!    adjusted or left behind.
//!
//! The GnuCash file is only ever opened for reading.

mod error;
mod plan;

pub mod gnucash;

pub use error::ImportError;
pub use plan::{ImportNote, ImportPlan, ImportReport, plan};
