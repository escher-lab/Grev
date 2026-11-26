//! What the United States' rules make of the sales: how long each part was held, and the losses
//! that a purchase of the same security within thirty days may make wash sales.
//!
//! Nothing here changes a lot or a gain. A wash sale is only listed, as possible, with the part
//! of the loss that may not be allowed: whether it is, and what it adds to the new shares' cost,
//! is for the person to decide.

use std::collections::HashMap;

use books_domain::{AccountId, Amount, CommodityId, Date, Rounding, SplitId};
use jiff::ToSpan;

use crate::lots::{Lot, Lots};

/// How long shares were held when they were sold.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Term {
    /// A year or less.
    Short,
    /// More than a year.
    Long,
}

/// How long shares acquired on one day and sold on another were held: long once more than a
/// year has passed, so shares bought on 15 March and sold on 15 March a year later are still
/// short term, and sold a day later long term.
pub fn term(acquired: Date, sold: Date) -> Term {
    match acquired.checked_add(1.year()) {
        Ok(year_on) if sold > year_on => Term::Long,
        _ => Term::Short,
    }
}

/// A part of a sale at a loss with shares of the same security bought within thirty days before
/// or after it, in any account.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct WashSale {
    /// The part of the sale, by its place in [`Lots::disposals`].
    pub disposal: usize,
    /// The loss, as a positive amount in the sale's currency.
    pub loss: i64,
    /// How many of the shares sold the purchases replace.
    pub replaced: i64,
    /// The part of the loss that may not be allowed: the loss times the shares replaced over
    /// the shares sold, rounded half away from nought.
    pub disallowed: i64,
    /// The purchases that replace them: each lot, by its account and the split that bought
    /// it, with how many of its shares.
    pub replacements: Vec<(AccountId, SplitId, i64)>,
}

/// Every part of a sale at a loss that shares of the same security bought within thirty days
/// before or after it may make a wash sale, in the order the sales happened. Each share bought
/// replaces at most one share sold, the earliest sales first. Shares that only moved, or came
/// from a merger or spin-off, were not bought, and the shares a sale took are not their own
/// replacement.
pub fn wash_sales(lots: &Lots) -> Vec<WashSale> {
    // Every purchase, by security, in the order bought, with the shares it still has to give.
    let mut bought: HashMap<CommodityId, Vec<(&Lot, i64)>> = HashMap::new();
    for lot in &lots.lots {
        if lot.opened_on == lot.acquired && lot.quantity > 0 {
            bought
                .entry(lot.commodity)
                .or_default()
                .push((lot, lot.quantity));
        }
    }
    for purchases in bought.values_mut() {
        purchases.sort_by_key(|(lot, _)| lot.acquired);
    }

    let mut found = Vec::new();
    for (at, disposal) in lots.disposals.iter().enumerate() {
        let Some(gain) = disposal.gain() else {
            continue;
        };
        if gain >= 0 || disposal.quantity <= 0 {
            continue;
        }
        let Some(purchases) = bought.get_mut(&disposal.commodity) else {
            continue;
        };
        let (Ok(from), Ok(to)) = (
            disposal.date.checked_sub(30.days()),
            disposal.date.checked_add(30.days()),
        ) else {
            continue;
        };
        let mut wanted = disposal.quantity;
        let mut replacements = Vec::new();
        for (lot, left) in purchases.iter_mut() {
            if wanted == 0 {
                break;
            }
            let own = lot.account == disposal.account && Some(lot.id) == disposal.lot;
            if own || *left == 0 || lot.acquired < from || lot.acquired > to {
                continue;
            }
            // A purchase on the day of the sale, in the sale's own transaction, is not one.
            if lot.opened == disposal.sale {
                continue;
            }
            let taking = (*left).min(wanted);
            *left -= taking;
            wanted -= taking;
            replacements.push((lot.account, lot.id, taking));
        }
        if replacements.is_empty() {
            continue;
        }
        let loss = -gain;
        let replaced = disposal.quantity - wanted;
        let disallowed = if replaced == disposal.quantity {
            loss
        } else {
            Amount::from_minor(loss)
                .share(replaced, disposal.quantity, Rounding::HalfAwayFromZero)
                .map_or(0, Amount::minor)
        };
        found.push(WashSale {
            disposal: at,
            loss,
            replaced,
            disallowed,
            replacements,
        });
    }
    found
}
