//! Open items: a contact's parts in a receivable or payable account, what is still open on
//! each once the allocations that pair them are counted, on any day; how a payment is best
//! shared out among them; and how long what is owed has been waiting.
//!
//! An item is one transaction's part in such an account: an invoice, a credit note, a bill, a
//! payment, a refund, an opening balance. An allocation pairs a debit item with a credit item
//! of one contact in one account, for an amount, and counts from the later of the two items'
//! dates. Nothing is cut or moved: what is open on an item is what it put in the account less
//! what is paired with it.

use std::collections::HashMap;

use books_domain::{AccountId, Date, Rounding, TransactionId};

use crate::Terms;

/// An item is known by its transaction and the account its part is in.
pub type ItemKey = (TransactionId, AccountId);

/// One transaction's part in a receivable or payable account.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Item {
    pub txn: TransactionId,
    pub account: AccountId,
    /// The day it was posted.
    pub date: Date,
    /// What it put in the account, in the account's own currency, debits positive.
    pub amount: i64,
}

impl Item {
    pub const fn key(&self) -> ItemKey {
        (self.txn, self.account)
    }
}

/// An allocation: a debit item and a credit item in one account, paired for an amount.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pairing {
    pub account: AccountId,
    /// The item that put a debit in the account: an invoice; a payment of a bill.
    pub debit: TransactionId,
    /// The item that put a credit there: a payment received; a credit note; a bill.
    pub credit: TransactionId,
    /// More than nought.
    pub amount: i64,
}

/// What is still open on each item, with the sign of its amount: what it put in the account
/// less what is paired with it.
///
/// With `on`, only what had happened by the end of that day counts: the items posted by then,
/// and the pairings both of whose items were, since a pairing counts from the later of their
/// dates. A pairing whose items are not among `items` is passed over.
pub fn open_amounts(
    items: &[Item],
    pairings: &[Pairing],
    on: Option<Date>,
) -> HashMap<ItemKey, i64> {
    let counted = |date: Date| on.is_none_or(|on| date <= on);
    let mut open: HashMap<ItemKey, i64> = items
        .iter()
        .filter(|item| counted(item.date))
        .map(|item| (item.key(), item.amount))
        .collect();
    for pairing in pairings {
        let debit = (pairing.debit, pairing.account);
        let credit = (pairing.credit, pairing.account);
        if !(open.contains_key(&debit) && open.contains_key(&credit)) {
            continue;
        }
        if let Some(left) = open.get_mut(&debit) {
            *left -= pairing.amount;
        }
        if let Some(left) = open.get_mut(&credit) {
            *left += pairing.amount;
        }
    }
    open
}

/// An item a payment or a credit might settle, with what is open on it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Candidate {
    pub key: ItemKey,
    /// What is open on it, as a positive figure.
    pub open: i64,
    /// When it falls due; its own date where it has no due date.
    pub due: Date,
    /// The day it was posted.
    pub date: Date,
}

/// How `amount` is best shared out among `candidates`, as each item and its share.
///
/// All of it goes to one item whose open amount it equals, the earliest due of them, since a
/// payment of exactly what one invoice asks is that invoice's. Otherwise it goes to the
/// earliest due first, each as far as what is open on it, until it runs out. What is left over
/// is shared out to nothing: it stays as credit on account.
pub fn share_payment(amount: i64, candidates: &[Candidate]) -> Vec<(ItemKey, i64)> {
    if amount <= 0 {
        return Vec::new();
    }
    let mut order: Vec<&Candidate> = candidates
        .iter()
        .filter(|candidate| candidate.open > 0)
        .collect();
    order.sort_by(|a, b| {
        a.due
            .cmp(&b.due)
            .then(a.date.cmp(&b.date))
            .then(a.key.cmp(&b.key))
    });
    if let Some(exact) = order.iter().find(|candidate| candidate.open == amount) {
        return vec![(exact.key, amount)];
    }
    let mut left = amount;
    let mut shares = Vec::new();
    for candidate in order {
        if left == 0 {
            break;
        }
        let share = candidate.open.min(left);
        shares.push((candidate.key, share));
        left -= share;
    }
    shares
}

/// What ageing counts an item's days from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AgeBasis {
    /// The day it fell due, or will: its own date where it has none.
    Due,
    /// The day it was posted.
    Issued,
}

/// How many buckets ageing has.
pub const AGE_BUCKETS: usize = 5;

/// Which bucket something `days` old falls in: not yet (nought or fewer days), 1 to 30,
/// 31 to 60, 61 to 90, or over 90.
pub const fn bucket(days: i64) -> usize {
    match days {
        ..=0 => 0,
        1..=30 => 1,
        31..=60 => 2,
        61..=90 => 3,
        _ => 4,
    }
}

/// What is open on one item, as ageing looks at it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Owed {
    /// The day it was posted.
    pub date: Date,
    /// When it falls due, where it does.
    pub due: Option<Date>,
    /// What is open on it the way the account is owed: positive for what is owed, negative
    /// for a credit waiting to be set against something.
    pub amount: i64,
}

/// What is open, by how long it has been waiting.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Aged {
    /// What is owed, by [`bucket`] of the days past due, or since posted.
    pub buckets: [i64; AGE_BUCKETS],
    /// Credits waiting to be set against something, such as a payment on account or a credit
    /// note not yet used. Never more than nought.
    pub credit: i64,
    /// The day the longest waiting of what is owed is counted from: when it fell due, or was
    /// posted.
    pub oldest: Option<Date>,
}

impl Aged {
    /// Everything open: what is owed, less the credits waiting.
    pub fn total(&self) -> i64 {
        self.buckets.iter().sum::<i64>() + self.credit
    }

    /// Counts what is open on one item, as of the end of `on`.
    pub fn add(&mut self, on: Date, basis: AgeBasis, owed: &Owed) {
        if owed.amount < 0 {
            self.credit += owed.amount;
            return;
        }
        let from = match basis {
            AgeBasis::Due => owed.due.unwrap_or(owed.date),
            AgeBasis::Issued => owed.date,
        };
        self.buckets[bucket(days_from(from, on))] += owed.amount;
        if owed.amount > 0 {
            self.oldest = Some(self.oldest.map_or(from, |oldest| oldest.min(from)));
        }
    }

    /// Adds another's figures to these.
    pub fn absorb(&mut self, other: &Aged) {
        for (mine, theirs) in self.buckets.iter_mut().zip(other.buckets) {
            *mine += theirs;
        }
        self.credit += other.credit;
        self.oldest = match (self.oldest, other.oldest) {
            (Some(mine), Some(theirs)) => Some(mine.min(theirs)),
            (mine, theirs) => mine.or(theirs),
        };
    }
}

/// How many days `to` is after `from`; negative when it is before.
pub fn days_from(from: Date, to: Date) -> i64 {
    to.since(from).map_or(0, |span| i64::from(span.get_days()))
}

/// The day a discount for paying early ends, and what it comes to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EarlyDiscount {
    /// The last day a payment earns it.
    pub until: Date,
    /// What it takes off, as a positive figure in the item's currency.
    pub amount: i64,
}

/// The discount `terms` give a document dated `date` for paying what is open on it, `open`,
/// by a payment on `paid_on`: its rate of what is open, rounded half away from nought. `None`
/// where the terms give none, the day has passed, or nothing is open.
pub fn early_discount(
    terms: &Terms,
    date: Date,
    open: i64,
    paid_on: Date,
) -> Option<EarlyDiscount> {
    let until = terms.discount_until(date)?;
    if paid_on > until || open <= 0 {
        return None;
    }
    let amount = terms.discount.of(open, Rounding::HalfAwayFromZero)?;
    (amount > 0).then_some(EarlyDiscount { until, amount })
}

#[cfg(test)]
mod tests {
    use super::*;
    use books_domain::{AccountId, TransactionId};
    use proptest::prelude::*;

    fn txn(n: u128) -> TransactionId {
        id_text(n).parse().unwrap()
    }

    fn account(n: u128) -> AccountId {
        id_text(n | 1 << 64).parse().unwrap()
    }

    fn id_text(n: u128) -> String {
        let hex = format!("{n:032x}");
        format!(
            "{}-{}-{}-{}-{}",
            &hex[0..8],
            &hex[8..12],
            &hex[12..16],
            &hex[16..20],
            &hex[20..32]
        )
    }

    fn day(n: i64) -> Date {
        Date::new(2027, 1, 1)
            .unwrap()
            .checked_add(jiff::Span::new().days(n))
            .unwrap()
    }

    #[test]
    fn a_pairing_counts_from_the_later_of_its_two_dates() {
        let receivable = account(1);
        let invoice = Item {
            txn: txn(1),
            account: receivable,
            date: day(0),
            amount: 1_000,
        };
        let payment = Item {
            txn: txn(2),
            account: receivable,
            date: day(10),
            amount: -400,
        };
        let pairing = Pairing {
            account: receivable,
            debit: invoice.txn,
            credit: payment.txn,
            amount: 400,
        };
        let items = [invoice, payment];
        let before = open_amounts(&items, &[pairing], Some(day(9)));
        assert_eq!(before[&invoice.key()], 1_000);
        assert!(!before.contains_key(&payment.key()));
        let after = open_amounts(&items, &[pairing], Some(day(10)));
        assert_eq!(after[&invoice.key()], 600);
        assert_eq!(after[&payment.key()], 0);
    }

    #[test]
    fn a_payment_of_exactly_one_item_goes_to_it_and_otherwise_to_the_oldest_due() {
        let receivable = account(1);
        let candidate = |n: u128, open: i64, due: i64| Candidate {
            key: (txn(n), receivable),
            open,
            due: day(due),
            date: day(due - 30),
        };
        let items = [
            candidate(1, 500, 0),
            candidate(2, 300, 10),
            candidate(3, 200, 20),
        ];
        assert_eq!(
            share_payment(300, &items),
            vec![((txn(2), receivable), 300)]
        );
        assert_eq!(
            share_payment(650, &items),
            vec![((txn(1), receivable), 500), ((txn(2), receivable), 150)]
        );
        // More than everything open: the rest stays on account.
        assert_eq!(
            share_payment(1_200, &items)
                .iter()
                .map(|(_, share)| share)
                .sum::<i64>(),
            1_000
        );
        assert!(share_payment(0, &items).is_empty());
    }

    #[test]
    fn buckets_count_days_past_due_and_credits_stand_apart() {
        let on = day(100);
        let mut aged = Aged::default();
        for (due, amount) in [(100, 10), (99, 20), (69, 30), (39, 40), (9, 50), (101, 60)] {
            aged.add(
                on,
                AgeBasis::Due,
                &Owed {
                    date: day(0),
                    due: Some(day(due)),
                    amount,
                },
            );
        }
        aged.add(
            on,
            AgeBasis::Due,
            &Owed {
                date: day(50),
                due: None,
                amount: -15,
            },
        );
        assert_eq!(aged.buckets, [70, 20, 30, 40, 50]);
        assert_eq!(aged.credit, -15);
        assert_eq!(aged.total(), 195);
    }

    #[test]
    fn paying_early_takes_the_terms_discount_off_what_is_open() {
        let terms = Terms::new(
            crate::TermsKind::Days,
            30,
            0,
            10,
            books_domain::Rate::parse_percent("2").unwrap(),
        )
        .unwrap();
        let found = early_discount(&terms, day(0), 1_005, day(10)).unwrap();
        assert_eq!(found.until, day(10));
        // 2% of 10.05 is 0.201, rounded half away from nought.
        assert_eq!(found.amount, 20);
        assert_eq!(early_discount(&terms, day(0), 1_005, day(11)), None);
        assert_eq!(early_discount(&terms, day(0), 0, day(1)), None);
        let none = Terms::new(crate::TermsKind::Days, 30, 0, 0, books_domain::Rate::ZERO).unwrap();
        assert_eq!(early_discount(&none, day(0), 1_000, day(1)), None);
    }

    /// Items of a few transactions in two accounts, and pairings made the way the book
    /// allows them: a debit with a credit of one account, never more than either holds.
    fn ledger() -> impl Strategy<Value = (Vec<Item>, Vec<Pairing>)> {
        let item = (0u128..2, 0i64..60, 1i64..5_000, any::<bool>());
        (
            prop::collection::vec(item, 1..14),
            prop::collection::vec((0usize..14, 0usize..14, 1i64..3_000), 0..20),
        )
            .prop_map(|(raw, wanted)| {
                let items: Vec<Item> = raw
                    .iter()
                    .enumerate()
                    .map(|(at, (place, date, size, debit))| Item {
                        txn: txn(at as u128 + 1),
                        account: account(*place + 1),
                        date: day(*date),
                        amount: if *debit { *size } else { -size },
                    })
                    .collect();
                let mut left: Vec<i64> = items.iter().map(|item| item.amount.abs()).collect();
                let mut pairings = Vec::new();
                for (first, second, amount) in wanted {
                    let (Some(a), Some(b)) = (items.get(first), items.get(second)) else {
                        continue;
                    };
                    let (debit, credit, d, c) = match (a.amount > 0, b.amount > 0) {
                        (true, false) => (a, b, first, second),
                        (false, true) => (b, a, second, first),
                        _ => continue,
                    };
                    if debit.account != credit.account {
                        continue;
                    }
                    let amount = amount.min(left[d]).min(left[c]);
                    if amount == 0 {
                        continue;
                    }
                    left[d] -= amount;
                    left[c] -= amount;
                    pairings.push(Pairing {
                        account: debit.account,
                        debit: debit.txn,
                        credit: credit.txn,
                        amount,
                    });
                }
                (items, pairings)
            })
    }

    proptest! {
        #[test]
        fn what_is_open_never_passes_nought_or_the_item(
            (items, pairings) in ledger(),
            on in prop::option::of(0i64..60),
        ) {
            let open = open_amounts(&items, &pairings, on.map(day));
            for item in &items {
                if let Some(left) = open.get(&item.key()) {
                    prop_assert!(left.signum() == item.amount.signum() || *left == 0);
                    prop_assert!(left.abs() <= item.amount.abs());
                }
            }
        }

        #[test]
        fn what_is_open_on_a_day_is_what_the_items_and_pairings_then_dated_say(
            (items, pairings) in ledger(),
            on in 0i64..60,
        ) {
            let on = day(on);
            let dated: Vec<Item> = items.iter().copied().filter(|item| item.date <= on).collect();
            let date_of = |id: TransactionId| items.iter().find(|item| item.txn == id).map(|item| item.date);
            let then: Vec<Pairing> = pairings
                .iter()
                .copied()
                .filter(|pairing| {
                    date_of(pairing.debit).is_some_and(|date| date <= on)
                        && date_of(pairing.credit).is_some_and(|date| date <= on)
                })
                .collect();
            prop_assert_eq!(open_amounts(&items, &pairings, Some(on)), open_amounts(&dated, &then, None));
        }

        #[test]
        fn a_payment_is_never_shared_out_beyond_itself_or_what_is_open(
            amount in 0i64..20_000,
            raw in prop::collection::vec((1i64..5_000, 0i64..90), 0..12),
        ) {
            let receivable = account(1);
            let candidates: Vec<Candidate> = raw
                .iter()
                .enumerate()
                .map(|(at, (open, due))| Candidate {
                    key: (txn(at as u128 + 1), receivable),
                    open: *open,
                    due: day(*due),
                    date: day(0),
                })
                .collect();
            let shares = share_payment(amount, &candidates);
            let total: i64 = shares.iter().map(|(_, share)| share).sum();
            prop_assert!(total <= amount);
            let everything: i64 = candidates.iter().map(|candidate| candidate.open).sum();
            prop_assert_eq!(total, amount.min(everything));
            for (key, share) in &shares {
                let candidate = candidates.iter().find(|candidate| candidate.key == *key).unwrap();
                prop_assert!(*share > 0 && *share <= candidate.open);
            }
        }

        #[test]
        fn the_buckets_and_credits_add_up_to_everything_open(
            raw in prop::collection::vec((0i64..200, prop::option::of(0i64..200), -5_000i64..5_000), 0..30),
            on in 0i64..250,
            by_due in any::<bool>(),
        ) {
            let basis = if by_due { AgeBasis::Due } else { AgeBasis::Issued };
            let mut aged = Aged::default();
            let mut halves = (Aged::default(), Aged::default());
            for (at, (date, due, amount)) in raw.iter().enumerate() {
                let owed = Owed { date: day(*date), due: due.map(day), amount: *amount };
                aged.add(day(on), basis, &owed);
                if at % 2 == 0 {
                    halves.0.add(day(on), basis, &owed);
                } else {
                    halves.1.add(day(on), basis, &owed);
                }
            }
            prop_assert_eq!(aged.total(), raw.iter().map(|(_, _, amount)| amount).sum::<i64>());
            prop_assert!(aged.credit <= 0);
            halves.0.absorb(&halves.1);
            prop_assert_eq!(halves.0, aged);
        }
    }
}
