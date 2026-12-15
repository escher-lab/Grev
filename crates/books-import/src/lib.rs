//! Reading other programs' books, and banks' statements.
//!
//! A GnuCash book is read in two steps, so that each can be tested alone:
//!
//! 1. [`gnucash::read`] reads a GnuCash file, in any of its three formats, into a plain
//!    picture of what the file holds: [`gnucash::GnuCashBook`]. Nothing is interpreted yet.
//! 2. [`plan`] turns that picture into this app's own commodities, accounts and
//!    transactions, ready to be written, with a report of everything that had to be
//!    adjusted or left behind.
//!
//! A bank statement, in any of the forms banks give them, is read by [`statement::read`]
//! into the same plain picture whatever its form. Deciding what each line means is the
//! application's work.
//!
//! The files are only ever read.

mod error;
mod plan;

pub mod gnucash;
pub mod prices;
pub mod statement;
pub mod tax_rates;

pub use error::ImportError;
pub use plan::{
    ContactRole, ExpectedOpen, ImportNote, ImportPlan, ImportReport, PlannedAllocation,
    PlannedBudget, PlannedBudgetAmount, PlannedBudgetLine, PlannedBusiness, PlannedContact,
    PlannedDetails, PlannedDocument, PlannedInvesting, PlannedJob, PlannedLine, PlannedLotChoice,
    PlannedMark, PlannedNumbering, PlannedPosting, PlannedPrice, PlannedSchedule,
    PlannedScheduleSplit, PlannedSeries, PlannedTax, PlannedTaxCode, PlannedTaxRate, PlannedTerms,
    plan,
};
