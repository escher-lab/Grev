//! Turning GnuCash's lots into allocations.
//!
//! GnuCash settles an invoice by cutting payments up. Each piece goes into the lot of what it
//! pays, and a lot is settled when its pieces add up to nought. Where no money moved, as when a
//! credit note is set against an invoice, a "link" transaction puts two pieces that cancel out
//! into the two lots.
//!
//! Books leaves transactions whole, and pairs them: a debit in the account, such as an
//! invoice, with a credit, such as a payment, for an amount. So in each lot the debits are paired
//! with the credits: first what undoes something else in full, as the reversal of a payment sent
//! back does, then the oldest, and the document last. What a lot leaves open is then left on its
//! document, as GnuCash shows it. A transaction that was a debit in one lot and a credit in
//! another only passed something on between them: what it was paired with on either side is paired
//! directly, and the link drops out. So an invoice ends up paired with the credit note a link set
//! against it, and a bill with the supplier's credit that was taken off when it was paid.

use std::collections::{BTreeMap, HashMap, HashSet};

/// What one transaction put into one lot, debits positive. Transactions are numbered in the
/// order they happened.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct Piece {
    pub(super) lot: usize,
    pub(super) txn: usize,
    pub(super) quantity: i64,
}

/// Two transactions paired for an amount.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct Pair {
    pub(super) debit: usize,
    pub(super) credit: usize,
    pub(super) amount: i64,
}

#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub(super) struct Settled {
    /// The pairs, by when the later of the two happened.
    pub(super) pairs: Vec<Pair>,
    /// What could not be paired, since one of the two has too little of its own, or since they
    /// are with different contacts: each with what was left out.
    pub(super) capped: Vec<Pair>,
    /// What nothing in its lots answers, for each transaction, with its sign: what GnuCash
    /// leaves open on it.
    pub(super) unanswered: Vec<i64>,
    /// Whether any of a transaction's pieces was left unanswered, even where others cancel it.
    pub(super) loose: Vec<bool>,
}

/// Pairs one account's transactions as its lots settle them.
///
/// `wholes` is what each transaction put in the account altogether, which its pairs may never
/// exceed, and `documents` is the transaction that posts each lot's document, where it has one,
/// which is settled after any other. `may_pair` says whether two transactions are with the same
/// contact.
pub(super) fn settle(
    wholes: &[i64],
    pieces: &[Piece],
    documents: &[Option<usize>],
    may_pair: impl Fn(usize, usize) -> bool,
) -> Settled {
    let mut settled = Settled {
        unanswered: vec![0; wholes.len()],
        loose: vec![false; wholes.len()],
        ..Settled::default()
    };

    // What each transaction put into each lot, all its pieces there together.
    let mut lots: Vec<BTreeMap<usize, i64>> = vec![BTreeMap::new(); documents.len()];
    for piece in pieces {
        *lots[piece.lot].entry(piece.txn).or_default() += piece.quantity;
    }

    let mut links = Links::new(wholes.len());
    for (lot, document) in lots.iter().zip(documents) {
        let side = |sign: i64| -> Vec<(usize, i64)> {
            let mut found: Vec<(usize, i64)> = lot
                .iter()
                .filter(|(_, quantity)| quantity.signum() == sign)
                .map(|(txn, quantity)| (*txn, quantity.saturating_abs()))
                .collect();
            found.sort_by_key(|(txn, _)| (Some(*txn) == *document, *txn));
            found
        };
        let (mut debits, mut credits) = (side(1), side(-1));
        let mut met = undo(&mut debits, &mut credits, *document);
        met.extend(meet(&mut debits, &mut credits));
        for (debit, credit, amount) in met {
            links.add(Pair {
                debit,
                credit,
                amount,
            });
        }
        for (txn, left) in debits {
            settled.unanswered[txn] += left;
            settled.loose[txn] = true;
        }
        for (txn, left) in credits {
            settled.unanswered[txn] -= left;
            settled.loose[txn] = true;
        }
    }
    links.pass_on();

    // The same two can meet in more than one lot.
    let mut merged: BTreeMap<(usize, usize, usize), i64> = BTreeMap::new();
    for pair in links.left() {
        *merged
            .entry((pair.debit.max(pair.credit), pair.debit, pair.credit))
            .or_default() += pair.amount;
    }
    let mut left: Vec<i64> = wholes.to_vec();
    for ((_, debit, credit), amount) in merged {
        let given = if may_pair(debit, credit) {
            amount
                .min(left[debit].max(0))
                .min(left[credit].saturating_neg().max(0))
        } else {
            0
        };
        let pair = |amount: i64| Pair {
            debit,
            credit,
            amount,
        };
        if given > 0 {
            left[debit] -= given;
            left[credit] += given;
            settled.pairs.push(pair(given));
        }
        if given < amount {
            settled.capped.push(pair(amount - given));
        }
    }
    settled
}

/// Pairs each piece with the latest before it that it undoes in full, and takes both out of their
/// lists. A lot's document is left alone: the rest of its lot is there for it.
fn undo(
    debits: &mut Vec<(usize, i64)>,
    credits: &mut Vec<(usize, i64)>,
    document: Option<usize>,
) -> Vec<(usize, usize, i64)> {
    let mut pieces: Vec<(usize, i64, bool)> = debits
        .iter()
        .map(|(txn, amount)| (*txn, *amount, true))
        .chain(credits.iter().map(|(txn, amount)| (*txn, *amount, false)))
        .filter(|(txn, _, _)| Some(*txn) != document)
        .collect();
    pieces.sort_unstable();
    // What is not yet undone, by its amount and which side it is on, the latest at the end.
    let mut standing: HashMap<(i64, bool), Vec<usize>> = HashMap::new();
    let mut met = Vec::new();
    for (txn, amount, debit) in pieces {
        match standing.get_mut(&(amount, !debit)).and_then(Vec::pop) {
            Some(undone) if debit => met.push((txn, undone, amount)),
            Some(undone) => met.push((undone, txn, amount)),
            None => standing.entry((amount, debit)).or_default().push(txn),
        }
    }
    let gone: HashSet<usize> = met
        .iter()
        .flat_map(|(debit, credit, _)| [*debit, *credit])
        .collect();
    debits.retain(|(txn, _)| !gone.contains(txn));
    credits.retain(|(txn, _)| !gone.contains(txn));
    met
}

/// Pairs what is in two lists, each from its start, and leaves in them what nothing answers.
fn meet(
    debits: &mut Vec<(usize, i64)>,
    credits: &mut Vec<(usize, i64)>,
) -> Vec<(usize, usize, i64)> {
    let mut met = Vec::new();
    let (mut at, mut to) = (0, 0);
    while at < debits.len() && to < credits.len() {
        let amount = debits[at].1.min(credits[to].1);
        if amount > 0 {
            met.push((debits[at].0, credits[to].0, amount));
            debits[at].1 -= amount;
            credits[to].1 -= amount;
        }
        if debits[at].1 == 0 {
            at += 1;
        }
        if to < credits.len() && credits[to].1 == 0 {
            to += 1;
        }
    }
    debits.retain(|(_, left)| *left > 0);
    credits.retain(|(_, left)| *left > 0);
    met
}

/// The pairs while they are being worked out, found by either of their transactions.
struct Links {
    pairs: Vec<Pair>,
    as_debit: Vec<Vec<usize>>,
    as_credit: Vec<Vec<usize>>,
}

impl Links {
    fn new(transactions: usize) -> Self {
        Links {
            pairs: Vec::new(),
            as_debit: vec![Vec::new(); transactions],
            as_credit: vec![Vec::new(); transactions],
        }
    }

    fn add(&mut self, pair: Pair) {
        self.as_debit[pair.debit].push(self.pairs.len());
        self.as_credit[pair.credit].push(self.pairs.len());
        self.pairs.push(pair);
    }

    /// Takes out every transaction that is a debit in one pair and a credit in another, pairing
    /// what was on either side of it. Doing so never gives another transaction a side it did not
    /// have, so each is looked at once.
    fn pass_on(&mut self) {
        for txn in 0..self.as_debit.len() {
            let live = |places: &[usize], other: &dyn Fn(&Pair) -> usize| {
                let mut found: Vec<(usize, usize)> = places
                    .iter()
                    .filter(|place| self.pairs[**place].amount > 0)
                    .map(|place| (other(&self.pairs[*place]), *place))
                    .collect();
                found.sort_unstable();
                found
            };
            let before = live(&self.as_credit[txn], &|pair| pair.debit);
            let after = live(&self.as_debit[txn], &|pair| pair.credit);
            let (mut at, mut to) = (0, 0);
            while at < before.len() && to < after.len() {
                let ((debit, into), (credit, out_of)) = (before[at], after[to]);
                let amount = self.pairs[into].amount.min(self.pairs[out_of].amount);
                self.pairs[into].amount -= amount;
                self.pairs[out_of].amount -= amount;
                if debit != credit {
                    self.add(Pair {
                        debit,
                        credit,
                        amount,
                    });
                }
                if self.pairs[into].amount == 0 {
                    at += 1;
                }
                if self.pairs[out_of].amount == 0 {
                    to += 1;
                }
            }
        }
    }

    fn left(&self) -> impl Iterator<Item = &Pair> {
        self.pairs.iter().filter(|pair| pair.amount > 0)
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    fn anyone(_: usize, _: usize) -> bool {
        true
    }

    /// Pieces as (lot, transaction, quantity), with each lot's document, and nothing outside any
    /// lot.
    fn run(documents: &[Option<usize>], pieces: &[(usize, usize, i64)]) -> Settled {
        let transactions = pieces.iter().map(|(_, txn, _)| txn + 1).max().unwrap_or(0);
        let mut wholes = vec![0; transactions];
        for (_, txn, quantity) in pieces {
            wholes[*txn] += quantity;
        }
        let pieces: Vec<Piece> = pieces
            .iter()
            .map(|(lot, txn, quantity)| Piece {
                lot: *lot,
                txn: *txn,
                quantity: *quantity,
            })
            .collect();
        settle(&wholes, &pieces, documents, anyone)
    }

    fn pairs(settled: &Settled) -> Vec<(usize, usize, i64)> {
        settled
            .pairs
            .iter()
            .map(|pair| (pair.debit, pair.credit, pair.amount))
            .collect()
    }

    #[test]
    fn payments_are_paired_with_the_invoices_whose_lots_they_are_in() {
        // Two invoices, the first paid in part, then both by one payment.
        let found = run(
            &[Some(0), Some(2)],
            &[
                (0, 0, 1_000),
                (0, 1, -400),
                (1, 2, 300),
                (0, 3, -500),
                (1, 3, -300),
            ],
        );
        assert_eq!(pairs(&found), [(0, 1, 400), (0, 3, 500), (2, 3, 300)]);
        assert!(found.capped.is_empty());
        assert_eq!(found.unanswered, [100, 0, 0, 0]);
    }

    #[test]
    fn money_paid_ahead_is_paired_with_the_invoice_that_took_it() {
        // Paid first, and cut in two when the invoice was posted.
        let found = run(&[None, Some(1)], &[(0, 0, -250), (1, 1, 950), (1, 0, -950)]);
        assert_eq!(pairs(&found), [(1, 0, 950)]);
        assert_eq!(found.unanswered, [-250, 0]);
    }

    #[test]
    fn a_link_pairs_the_two_documents_it_links() {
        // An invoice, a credit note, and the link that sets one against the other.
        let found = run(
            &[Some(0), Some(1)],
            &[(0, 0, 500), (1, 1, -60), (1, 2, 60), (0, 2, -60)],
        );
        assert_eq!(pairs(&found), [(0, 1, 60)]);
        assert!(found.capped.is_empty());
        assert_eq!(found.unanswered, [440, 0, 0]);
        assert_eq!(found.loose, [true, false, false]);
    }

    #[test]
    fn a_payment_less_a_credit_pairs_the_credit_with_the_bill() {
        // In a payable account: a bill of 566.90, a credit of 41.25, and 525.65 paid.
        let found = run(
            &[Some(0), Some(1)],
            &[
                (0, 0, -56_690),
                (1, 1, 4_125),
                (0, 2, 56_690),
                (1, 2, -4_125),
            ],
        );
        assert_eq!(pairs(&found), [(1, 0, 4_125), (2, 0, 52_565)]);
        assert!(found.capped.is_empty());
        assert_eq!(found.unanswered, [0, 0, 0]);
    }

    #[test]
    fn links_in_a_row_are_followed_to_the_ends() {
        // Money paid ahead (0), moved on by one link (2) to another lot, and by a second (3) to
        // the invoice (1).
        let found = run(
            &[None, Some(1), None],
            &[
                (0, 0, -800),
                (0, 2, 800),
                (2, 2, -800),
                (2, 3, 800),
                (1, 1, 1_000),
                (1, 3, -800),
            ],
        );
        assert_eq!(pairs(&found), [(1, 0, 800)]);
        assert!(found.capped.is_empty());
        assert_eq!(found.unanswered, [0, 200, 0, 0]);
    }

    #[test]
    fn a_refund_in_an_invoice_s_lot_is_paired_with_what_it_refunds() {
        // Paid 50 too much, and paid back.
        let found = run(&[Some(0)], &[(0, 0, 100), (0, 1, -150), (0, 2, 50)]);
        assert_eq!(pairs(&found), [(0, 1, 100), (2, 1, 50)]);
        assert_eq!(found.unanswered, [0, 0, 0]);
    }

    #[test]
    fn a_payment_sent_back_leaves_its_invoice_open() {
        // Paid in full, and the payment reversed in the same lot.
        let found = run(&[Some(0)], &[(0, 0, 194), (0, 1, -194), (0, 2, 194)]);
        assert_eq!(pairs(&found), [(2, 1, 194)]);
        assert_eq!(found.unanswered, [194, 0, 0]);

        // Then paid again: the new payment settles it.
        let found = run(
            &[Some(0)],
            &[(0, 0, 194), (0, 1, -194), (0, 2, 194), (0, 3, -194)],
        );
        assert_eq!(pairs(&found), [(2, 1, 194), (0, 3, 194)]);
        assert_eq!(found.unanswered, [0, 0, 0, 0]);

        // A bill's, the other way about.
        let found = run(&[Some(0)], &[(0, 0, -80), (0, 1, 80), (0, 2, -80)]);
        assert_eq!(pairs(&found), [(1, 2, 80)]);
        assert_eq!(found.unanswered, [-80, 0, 0]);
    }

    #[test]
    fn a_reversal_is_paired_with_the_payment_it_undoes() {
        // Paid 60 and then 40, and the 40 sent back.
        let found = run(
            &[Some(0)],
            &[(0, 0, 100), (0, 1, -60), (0, 2, -40), (0, 3, 40)],
        );
        assert_eq!(pairs(&found), [(0, 1, 60), (3, 2, 40)]);
        assert_eq!(found.unanswered, [40, 0, 0, 0]);
    }

    #[test]
    fn what_a_lot_leaves_open_is_left_on_its_document() {
        // An old debit got into the invoice's lot, and only as much as the invoice was paid.
        let found = run(&[Some(1)], &[(0, 0, 40), (0, 1, 100), (0, 2, -100)]);
        assert_eq!(pairs(&found), [(0, 2, 40), (1, 2, 60)]);
        assert_eq!(found.unanswered, [0, 40, 0]);
    }

    #[test]
    fn what_a_transaction_does_not_have_is_left_out_and_said() {
        // A link whose other piece answers nothing: the invoice's lot is settled by a
        // transaction that put nothing in the account altogether.
        let found = run(&[Some(0), None], &[(0, 0, 100), (0, 1, -100), (1, 1, 100)]);
        assert_eq!(pairs(&found), []);
        assert_eq!(
            found.capped,
            [Pair {
                debit: 0,
                credit: 1,
                amount: 100
            }]
        );
        assert_eq!(found.unanswered, [0, 100]);
        assert_eq!(found.loose, [false, true]);
    }

    #[test]
    fn two_contacts_are_never_paired() {
        let wholes = [100, -100];
        let pieces = [
            Piece {
                lot: 0,
                txn: 0,
                quantity: 100,
            },
            Piece {
                lot: 0,
                txn: 1,
                quantity: -100,
            },
        ];
        let found = settle(&wholes, &pieces, &[Some(0)], |_, _| false);
        assert!(found.pairs.is_empty());
        assert_eq!(found.capped.len(), 1);
    }

    proptest! {
        /// However the pieces fall, a transaction is never paired for more than it has, and
        /// where nothing had to be left out, what is open on it is just what its lots leave open.
        #[test]
        fn pairs_never_exceed_what_there_is(
            given in prop::collection::vec((0_usize..6, 0_usize..10, -500_i64..500), 1..60),
            documents in prop::collection::vec(prop::option::of(0_usize..10), 6),
        ) {
            let mut wholes = vec![0_i64; 10];
            let mut in_lot = vec![vec![0_i64; 10]; 6];
            let pieces: Vec<Piece> = given
                .iter()
                .map(|(lot, txn, quantity)| {
                    wholes[*txn] += quantity;
                    in_lot[*lot][*txn] += quantity;
                    Piece { lot: *lot, txn: *txn, quantity: *quantity }
                })
                .collect();
            let found = settle(&wholes, &pieces, &documents, anyone);
            let mut open = wholes.clone();
            for pair in &found.pairs {
                prop_assert!(pair.amount > 0);
                prop_assert!(pair.debit != pair.credit);
                open[pair.debit] -= pair.amount;
                open[pair.credit] += pair.amount;
            }
            for (left, whole) in open.iter().zip(&wholes) {
                prop_assert!(left.signum() * whole.signum() >= 0);
                prop_assert!(left.abs() <= whole.abs());
            }
            // A lot leaves open what its pieces add up to, whatever was left out of the pairs.
            let balances: i64 = in_lot.iter().map(|lot| lot.iter().sum::<i64>()).sum();
            prop_assert_eq!(open.iter().sum::<i64>(), balances);
            if found.capped.is_empty() {
                prop_assert_eq!(&open, &found.unanswered);
            }
        }

        /// A document is as open as its lot's balance, as GnuCash has it, but never by more than
        /// it came to, nor the other way: anything beyond that is open on the rest of its lot.
        #[test]
        fn a_document_is_as_open_as_its_lot(
            total in 1_i64..500,
            rest in prop::collection::vec(-500_i64..500, 0..12),
            place in 0_usize..12,
            payable in any::<bool>(),
        ) {
            let sign = if payable { -1 } else { 1 };
            let document = place.min(rest.len());
            let mut quantities = rest;
            quantities.insert(document, total);
            let pieces: Vec<(usize, usize, i64)> = quantities
                .iter()
                .enumerate()
                .map(|(txn, quantity)| (0, txn, sign * quantity))
                .collect();
            let found = run(&[Some(document)], &pieces);
            let balance: i64 = quantities.iter().sum();
            prop_assert!(found.capped.is_empty());
            prop_assert_eq!(found.unanswered[document], sign * balance.clamp(0, total));
        }
    }
}
