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
//! - shares in or out with no value, where some are held: a split;
//! - nothing at all: a mark, such as a dividend's, that changes no lot.
//!
//! A merger, a spin-off, a split with cash in lieu, and a gain posted on its own for a sale are
//! told by the transaction's [`EventKind`], which its mark gives.
//!
//! A sale's proceeds are what left the security account, plus any gain the transaction posted
//! to an account marked as a gains account. So a sale entered by Books (at its price, gain
//! worked out), a sale typed at its cost with its gain posted beside it, and a sale from GnuCash
//! with its gain posted all read the same.

mod lots;
mod model;
mod returns;
mod tax;

pub use lots::{Disposal, Lot, Lots, Problem, Step, trace, work_out};
pub use model::{Event, EventKind, Holding, Inputs, Leg, Method};
pub use returns::{
    Fixed, Point, Rate, compound, days_between, money_weighted, rate, time_weighted,
};
pub use tax::{Term, WashSale, term, wash_sales};
