//! Lots, gains and returns, worked out from a book's trades.
//!
//! Nothing here is stored. Given the transactions that touch accounts holding securities, in
//! the order they happened, how each account works out its cost, and the lots a person chose
//! for a sale, [`work_out`] says what lots each account holds, what each sale took from them,
//! and what it gained. The same transactions always give the same answer, so the figures can be
//! worked out again whenever they are wanted, and nothing can fall out of step with the ledger.
//!
//! A transaction is read by what it does to each account holding a security, all of its splits
//! in that account added together:
//!
//! - shares in, at a cost: a purchase, which opens a lot;
//! - shares out: a sale, which takes from the lots by the account's method;
//! - the same security out of one account and into another: a move, which carries lots across
//!   with their dates and cost;
//! - value with no shares: cost taken back (a return of capital) or added to what is held;
//! - nothing at all: a mark, such as a dividend's, that changes no lot.
//!
//! A sale's proceeds are what left the security account, plus any gain the transaction posted
//! to an account marked as a gains account. So a sale entered by Books (at its price, gain
//! worked out), a sale typed at its cost with its gain posted beside it, and a sale from GnuCash
//! with its gain posted all read the same.

mod lots;
mod model;

pub use lots::{Disposal, Lot, Lots, Problem, work_out};
pub use model::{Event, Holding, Inputs, Leg, Method};
