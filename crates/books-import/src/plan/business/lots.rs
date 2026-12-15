//! What GnuCash's receivable and payable lots become: who each transaction is with, what is set
//! against what, and what is still open.
//!
//! GnuCash cuts a payment's part in such an account into one piece for each lot it settles, so
//! the lots say everything. [`settle`] turns them into allocations between whole transactions.
//! Who a lot belongs to, or whose document it holds, is who its transactions are with.

use std::collections::{HashMap, HashSet};

use books_domain::{AccountId, AllocationId, PartyId, TransactionId};

use super::documents::Documents;
use super::settling::{Pair, Piece, settle};
use super::{Became, ExpectedOpen, Ledger, PlannedAllocation};
use crate::gnucash::{GcInvoice, GcLot};
use crate::plan::Planner;

/// What the book's receivable and payable lots become.
#[derive(Default)]
pub(super) struct Items {
    /// Who each transaction is with.
    pub(super) parties: HashMap<TransactionId, PartyId>,
    pub(super) allocations: Vec<PlannedAllocation>,
    pub(super) open: Vec<ExpectedOpen>,
}

/// One of a transaction's splits in an account for what is owed. Transactions go by their
/// places among those planned.
struct Part<'a> {
    txn: usize,
    lot: Option<&'a str>,
    quantity: i64,
}

/// What a lot is for.
struct Held {
    contact: Option<PartyId>,
    /// The transaction that posts its document, which keeps what the lot leaves open.
    document: Option<usize>,
}

/// Everything the accounts are settled from.
struct Work<'a> {
    ledger: &'a Ledger<'a>,
    lots: HashMap<&'a str, Held>,
    contacts: HashMap<usize, PartyId>,
    /// What to call each transaction that posts a document.
    documents: HashMap<usize, &'a str>,
}

impl Work<'_> {
    /// What to call a transaction: the document it posts, or what it was for and when.
    fn label(&self, txn: usize) -> String {
        if let Some(document) = self.documents.get(&txn) {
            return (*document).to_owned();
        }
        let (transaction, _) = &self.ledger.transactions[txn];
        match transaction.description.trim() {
            "" => format!("The transaction of {}", transaction.post_date),
            what => format!("{what}, {}", transaction.post_date),
        }
    }

    /// Whether a transaction only moves what is owed from one lot to another, as GnuCash does to
    /// set a credit note against an invoice.
    fn is_link(&self, txn: usize, account: AccountId) -> bool {
        !self.documents.contains_key(&txn)
            && self.ledger.transactions[txn]
                .0
                .splits
                .iter()
                .all(|split| split.account == account)
    }
}

impl Planner<'_> {
    /// Who each transaction is with, what its lots set against it, and what they leave open.
    pub(super) fn plan_lots(
        &mut self,
        ledger: &Ledger<'_>,
        documents: &Documents,
        became: &Became,
    ) -> Items {
        let lots: Vec<&GcLot> = ledger
            .book
            .lots
            .iter()
            .filter(|lot| {
                self.account_ids
                    .get(&lot.account)
                    .is_some_and(|(account, _)| ledger.is_owed(*account))
            })
            .collect();
        let accounts = self.parts_of_accounts(ledger);
        let mut work = Work {
            ledger,
            lots: held_by(&lots, &ledger.book.business.invoices, documents, became),
            contacts: documents
                .by_guid
                .values()
                .filter_map(|document| Some((document.posted?, document.contact)))
                .collect(),
            documents: documents
                .by_guid
                .values()
                .filter_map(|document| Some((document.posted?, document.label.as_str())))
                .collect(),
        };
        self.find_contacts(&mut work, &accounts);

        let mut items = Items {
            parties: work
                .contacts
                .iter()
                .map(|(txn, contact)| (ledger.transactions[*txn].0.id, *contact))
                .collect(),
            ..Items::default()
        };
        let mut loose_links = 0;
        for (account, parts) in &accounts {
            loose_links += self.settle_account(&work, *account, parts, &mut items);
        }
        let filled = accounts
            .iter()
            .flat_map(|(_, parts)| parts)
            .filter_map(|part| part.lot)
            .collect();
        self.note_repairs(ledger, &lots, &filled, loose_links);
        items
    }

    /// Every split in each account for what is owed, in the transactions' order.
    fn parts_of_accounts<'a>(&self, ledger: &Ledger<'a>) -> Vec<(AccountId, Vec<Part<'a>>)> {
        let mut accounts: Vec<(AccountId, Vec<Part<'a>>)> = ledger
            .roles
            .iter()
            .map(|(account, _)| (*account, Vec::new()))
            .collect();
        for source in &ledger.book.transactions {
            let Some(txn) = self.placed.get(&source.guid).copied() else {
                continue;
            };
            let (transaction, _) = &ledger.transactions[txn];
            for (from, split) in source.splits.iter().zip(&transaction.splits) {
                if let Some((_, parts)) = accounts
                    .iter_mut()
                    .find(|(account, _)| *account == split.account)
                {
                    parts.push(Part {
                        txn,
                        lot: from.lot.as_deref(),
                        quantity: split.quantity.minor(),
                    });
                }
            }
        }
        accounts
    }

    /// Who the transactions that post no document are with: whoever their lots belong to. One
    /// with parts in two contacts' lots is with neither, which Books cannot keep, and is said.
    fn find_contacts(&mut self, work: &mut Work<'_>, accounts: &[(AccountId, Vec<Part<'_>>)]) {
        let mut torn: HashSet<usize> = HashSet::new();
        for part in accounts.iter().flat_map(|(_, parts)| parts) {
            let Some(contact) = part.lot.and_then(|lot| work.lots.get(lot)?.contact) else {
                continue;
            };
            if torn.contains(&part.txn) || work.documents.contains_key(&part.txn) {
                continue;
            }
            match work.contacts.insert(part.txn, contact) {
                Some(other) if other != contact => {
                    work.contacts.remove(&part.txn);
                    torn.insert(part.txn);
                    self.notes.add(
                        "import.contacts",
                        &format!(
                            "{}: with two contacts at once, so kept with neither",
                            work.label(part.txn)
                        ),
                    );
                }
                _ => {}
            }
        }
    }

    /// Sets one account's transactions against each other as its lots do, and works out what
    /// GnuCash leaves open on each. Answers how many links leave something that nothing answers.
    fn settle_account(
        &mut self,
        work: &Work<'_>,
        account: AccountId,
        parts: &[Part<'_>],
        items: &mut Items,
    ) -> u64 {
        let transactions = work.ledger.transactions;
        // The account's transactions numbered as they happened, and its lots as they come up.
        let mut order: Vec<usize> = parts.iter().map(|part| part.txn).collect();
        order.sort_by_key(|txn| {
            let (transaction, entered) = &transactions[*txn];
            (transaction.post_date, *entered, *txn)
        });
        order.dedup();
        let numbers: HashMap<usize, usize> = order
            .iter()
            .enumerate()
            .map(|(number, txn)| (*txn, number))
            .collect();
        let mut lots: HashMap<&str, usize> = HashMap::new();
        let mut documents: Vec<Option<usize>> = Vec::new();
        let mut pieces = Vec::with_capacity(parts.len());
        let mut wholes = vec![0_i64; order.len()];
        // What is in no lot answers nothing, so it is open too.
        let mut apart = vec![0_i64; order.len()];
        for part in parts {
            let txn = numbers[&part.txn];
            wholes[txn] += part.quantity;
            let Some(guid) = part.lot else {
                apart[txn] += part.quantity;
                continue;
            };
            let lot = *lots.entry(guid).or_insert_with(|| {
                let document = work.lots.get(guid).and_then(|held| held.document);
                documents.push(document.and_then(|txn| numbers.get(&txn).copied()));
                documents.len() - 1
            });
            pieces.push(Piece {
                lot,
                txn,
                quantity: part.quantity,
            });
        }
        let contacts: Vec<Option<PartyId>> = order
            .iter()
            .map(|txn| work.contacts.get(txn).copied())
            .collect();
        let settled = settle(&wholes, &pieces, &documents, |a, b| {
            contacts[a].is_some() && contacts[a] == contacts[b]
        });

        for pair in &settled.pairs {
            let Some(contact) = contacts[pair.debit] else {
                continue;
            };
            let (debit, _) = &transactions[order[pair.debit]];
            let (credit, _) = &transactions[order[pair.credit]];
            items.allocations.push(PlannedAllocation {
                id: AllocationId::from_uuid(self.ids.fresh()),
                contact,
                account,
                debit: debit.id,
                credit: credit.id,
                amount: pair.amount,
                // Nothing is settled before both have happened.
                date: debit.post_date.max(credit.post_date),
            });
        }
        let commodity = self
            .account_ids
            .values()
            .find(|(id, _)| *id == account)
            .map_or(work.ledger.base, |(_, commodity)| *commodity);
        for Pair {
            debit,
            credit,
            amount,
        } in settled.capped
        {
            let note = format!(
                "{} with {}: {}",
                work.label(order[debit]),
                work.label(order[credit]),
                self.money(amount, commodity)
            );
            self.notes.add("import.allocation_capped", &note);
        }
        for (number, txn) in order.iter().enumerate() {
            items.open.push(ExpectedOpen {
                txn: transactions[*txn].0.id,
                account,
                open: settled.unanswered[number] + apart[number],
                label: work.label(*txn),
            });
        }
        order
            .iter()
            .zip(&settled.loose)
            .filter(|(txn, loose)| **loose && work.is_link(**txn, account))
            .count() as u64
    }

    /// Lists what GnuCash's own check of its business records would repair: lots with nothing
    /// in them, lots tied to an invoice another lot holds, links that link nothing, and invoices
    /// posted twice.
    fn note_repairs(
        &mut self,
        ledger: &Ledger<'_>,
        lots: &[&GcLot],
        filled: &HashSet<&str>,
        loose_links: u64,
    ) {
        let invoices: HashMap<&str, &GcInvoice> = ledger
            .book
            .business
            .invoices
            .iter()
            .map(|invoice| (invoice.guid.as_str(), invoice))
            .collect();
        let empty = lots
            .iter()
            .filter(|lot| !filled.contains(lot.guid.as_str()))
            .count() as u64;
        let misplaced = lots
            .iter()
            .filter(|lot| {
                lot.invoice.as_deref().is_some_and(|guid| {
                    invoices
                        .get(guid)
                        .is_none_or(|invoice| invoice.posted_lot.as_deref() != Some(&lot.guid))
                })
            })
            .count() as u64;
        let twice = ledger
            .book
            .transactions
            .iter()
            .filter(|transaction| {
                transaction.invoice.as_deref().is_some_and(|guid| {
                    invoices.get(guid).is_some_and(|invoice| {
                        invoice.posted_txn.as_deref() != Some(&transaction.guid)
                    })
                })
            })
            .count() as u64;
        let found = [
            (empty, "empty lot", "empty lots"),
            (
                misplaced,
                "lot tied to an invoice it does not hold",
                "lots tied to invoices they do not hold",
            ),
            (
                loose_links,
                "link between lots that links nothing",
                "links between lots that link nothing",
            ),
            (
                twice,
                "invoice posted a second time",
                "invoices posted a second time",
            ),
        ];
        let count: u64 = found.iter().map(|(count, _, _)| count).sum();
        if count > 0 {
            let detail = found
                .iter()
                .filter(|(count, _, _)| *count > 0)
                .map(|(count, one, many)| {
                    format!("{count} {}", if *count == 1 { one } else { many })
                })
                .collect::<Vec<_>>()
                .join("; ");
            self.notes
                .count_with("import.business_repairs", count, detail);
        }
    }
}

/// What each lot is for: the document posted to it, or else the one it names, or else whoever
/// it says it belongs to.
fn held_by<'a>(
    lots: &[&'a GcLot],
    invoices: &[GcInvoice],
    documents: &Documents,
    became: &Became,
) -> HashMap<&'a str, Held> {
    let posted: HashMap<&str, &str> = invoices
        .iter()
        .filter_map(|invoice| Some((invoice.posted_lot.as_deref()?, invoice.guid.as_str())))
        .collect();
    lots.iter()
        .map(|lot| {
            let document = posted
                .get(lot.guid.as_str())
                .copied()
                .or(lot.invoice.as_deref())
                .and_then(|guid| documents.by_guid.get(guid));
            let held = Held {
                contact: document
                    .map(|document| document.contact)
                    .or_else(|| Some(became.whose(lot.owner.as_ref()?)?.contact)),
                document: document.and_then(|document| document.posted),
            };
            (lot.guid.as_str(), held)
        })
        .collect()
}
