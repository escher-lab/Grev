//! What made-up receipts for a book should say, so that reviewing documents can be shown and
//! measured on the book's own transactions.
//!
//! The receipts cover the weeks before the latest transaction in an account, in a fixed mix:
//! half are for spending already in the account, printed on the day or up to two days before
//! the bank took the money; some are from shops the account has paid before, for amounts it
//! has not seen, to be entered from what the book has learned; and the rest are from places it
//! has never seen. The same seed always makes the same plans. Drawing the receipts is the
//! reader's work, which the engine does not link.

use std::collections::HashSet;

use books_domain::Date;
use jiff::ToSpan;

use crate::accounts::AccountIndex;
use crate::app::App;
use crate::error::AppError;
use crate::sample::Random;

/// What to plan.
#[derive(Clone, Debug)]
pub struct DocumentsSpec {
    /// How many receipts.
    pub count: u32,
    /// The same seed makes the same plans.
    pub seed: u64,
    /// The account the receipts were paid from, by path.
    pub account: String,
}

/// One made-up receipt: who it is from, when, and for how much.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DocumentPlan {
    /// As printed at its head.
    pub supplier: String,
    pub date: Date,
    /// In the smallest unit of the book's currency.
    pub total: i64,
    /// The transaction already in the book it is for, if any.
    pub transaction: Option<String>,
}

/// The plans, the book's currency, and how many of each sort there are.
#[derive(Clone, Debug)]
pub struct DocumentPlans {
    /// The ISO code of the account's currency.
    pub currency: String,
    pub plans: Vec<DocumentPlan>,
    /// For transactions already in the book.
    pub matching: u32,
    /// From shops the book knows.
    pub known: u32,
    /// From places the book has never seen.
    pub unknown: u32,
}

/// Places a book has never seen, written as their receipts print them.
const STRANGERS: &[&str] = &[
    "Harbour Kite Shop",
    "Lantern Tea Rooms",
    "Northern Lights Gallery",
    "Pebble Beach Surf",
    "Quiet Pine Camping",
    "Willow Bookbinders",
];

/// How many days back the receipts reach.
const DAYS: i64 = 60;

impl App {
    /// Plans made-up receipts for an account of the book.
    pub fn plan_sample_documents(&self, spec: &DocumentsSpec) -> Result<DocumentPlans, AppError> {
        let index = AccountIndex::load(self.store.read())?;
        let account = index.resolve(&spec.account)?.account.id;
        let currency = index.commodity_of(account)?.code.clone();
        let all = self.store.read().register(account)?;
        let Some(until) = all.iter().map(|entry| entry.post_date).max() else {
            return Ok(DocumentPlans {
                currency,
                plans: Vec::new(),
                matching: 0,
                known: 0,
                unknown: 0,
            });
        };
        let first = until.checked_sub(DAYS.days()).unwrap_or(until);
        // Spending: money that left the account for an income or expense account, as a
        // receipt shows a payment. Moves between the household's own accounts have none.
        let spent = |entry: &&books_store::RegisterEntry| {
            entry.quantity.is_negative()
                && entry
                    .others
                    .iter()
                    .any(|other| index.is_category(other.account))
        };
        let paid: Vec<_> = all
            .iter()
            .filter(|entry| entry.post_date >= first)
            .filter(spent)
            .collect();
        // The shops the account has paid before, each once, as the book last wrote them.
        let mut known: Vec<&str> = Vec::new();
        for entry in all.iter().rev().filter(spent) {
            let name = entry.description.trim();
            if !name.is_empty() && !known.iter().any(|seen| seen.eq_ignore_ascii_case(name)) {
                known.push(name);
            }
        }
        let mut random = Random::new(spec.seed);
        let mut used = HashSet::new();
        let mut made = DocumentPlans {
            currency,
            plans: Vec::with_capacity(spec.count as usize),
            matching: 0,
            known: 0,
            unknown: 0,
        };
        let day = |random: &mut Random| {
            first
                .checked_add(
                    i64::try_from(random.below(DAYS as u64 + 1))
                        .unwrap_or(0)
                        .days(),
                )
                .unwrap_or(until)
        };
        for _ in 0..spec.count {
            let roll = random.below(100);
            if roll < 50 && !paid.is_empty() {
                let at = random.below(paid.len() as u64) as usize;
                if used.insert(at) {
                    let entry = paid[at];
                    let before = random.between(0, 2);
                    made.matching += 1;
                    made.plans.push(DocumentPlan {
                        supplier: entry.description.clone(),
                        date: entry
                            .post_date
                            .checked_sub(before.days())
                            .unwrap_or(entry.post_date),
                        total: entry.quantity.minor().saturating_abs(),
                        transaction: Some(entry.transaction.to_string()),
                    });
                    continue;
                }
            }
            if roll < 80 && !known.is_empty() {
                made.known += 1;
                let shop = known[random.below(known.len() as u64) as usize];
                made.plans.push(DocumentPlan {
                    supplier: shop.to_owned(),
                    date: day(&mut random),
                    total: random.between(300, 12_000),
                    transaction: None,
                });
            } else {
                made.unknown += 1;
                let place = STRANGERS[random.below(STRANGERS.len() as u64) as usize];
                made.plans.push(DocumentPlan {
                    supplier: place.to_owned(),
                    date: day(&mut random),
                    total: random.between(500, 9_000),
                    transaction: None,
                });
            }
        }
        Ok(made)
    }
}
