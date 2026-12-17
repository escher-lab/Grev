//! Payments the inbox proposes for statement lines.
//!
//! A waiting line is looked up among the open items of every contact: by a document's number
//! it gives; by its amount, as what is open on one item, the same less the discount for paying
//! early, or what is open on a run of one contact's oldest items; and by a contact's name in
//! its words. A proposal is ready to enter only when the amount and a number the line gives
//! agree. Anything less waits to be checked.

use std::collections::HashMap;

use books_business::{ItemKey, Terms, early_discount};
use books_domain::{AccountId, CommodityId, Date, InvoiceId, PartyId, TermsId, TransactionId};
use books_store::{PartyRow, Queries, StatementLineRow};

use super::open_items::OpenBook;
use super::terms::terms_of;
use crate::accounts::AccountIndex;
use crate::api::{InvoiceSide, OpenItemKind, PaymentKind};
use crate::error::AppError;
use crate::learn;

/// How sure a proposal is when the amount and a number the line gives agree: ready to enter.
pub(crate) const BOTH: u32 = 90;
/// A number the line gives, for another amount.
const NUMBER: u32 = 70;
/// The amount, from a contact the line names.
const AMOUNT_AND_NAME: u32 = 70;
/// The amount alone.
const AMOUNT: u32 = 65;
/// A contact the line names, for another amount.
const NAME: u32 = 55;

/// The most of one contact's oldest items whose sum a line's amount is compared with.
const LONGEST_RUN: usize = 12;

/// A payment the inbox proposes for a line.
#[derive(Clone, PartialEq, Debug)]
pub(crate) struct ProposedPayment {
    pub(crate) party: PartyId,
    pub(crate) name: String,
    pub(crate) kind: PaymentKind,
    /// The receivable or payable account it goes through.
    pub(crate) account: AccountId,
    /// What it settles, in order.
    pub(crate) shares: Vec<ProposedShare>,
    /// What waits on account, in that account's currency.
    pub(crate) on_account: i64,
    pub(crate) confidence: u32,
}

/// An item a proposed payment settles.
#[derive(Clone, PartialEq, Debug)]
pub(crate) struct ProposedShare {
    pub(crate) txn: TransactionId,
    pub(crate) invoice: Option<InvoiceId>,
    pub(crate) kind: OpenItemKind,
    pub(crate) number: String,
    pub(crate) date: Date,
    /// How much of it is settled, as a positive figure.
    pub(crate) amount: i64,
    /// Of that, the early-payment discount taken.
    pub(crate) discount: i64,
}

/// An open item a line may pay.
struct Candidate {
    key: ItemKey,
    party: PartyId,
    commodity: CommodityId,
    side: InvoiceSide,
    /// What is open on it, with the sign of what it put in its account: what a line paying it
    /// all moves through the money account.
    left: i64,
    date: Date,
    due: Date,
    /// The discount for paying it early, as a positive figure, and its last day.
    early: Option<(i64, Date)>,
    invoice: Option<InvoiceId>,
    kind: OpenItemKind,
    number: String,
}

/// Every open item with a contact, indexed the ways a line is looked up.
pub(crate) struct PaymentFinder {
    candidates: Vec<Candidate>,
    by_number: HashMap<String, Vec<usize>>,
    by_amount: HashMap<(CommodityId, i64), Vec<usize>>,
    /// By what paying early leaves to pay.
    by_discounted: HashMap<(CommodityId, i64), Vec<usize>>,
    /// Runs of two or more of one contact's oldest items in one account, by their sum.
    runs: HashMap<(CommodityId, i64), Vec<Vec<usize>>>,
    /// Each contact's items in each account that lean one way, oldest due first.
    oldest: HashMap<(PartyId, AccountId, bool), Vec<usize>>,
    parties: HashMap<PartyId, PartyRow>,
    /// Each active contact's words, and the contacts each word is in.
    names: HashMap<PartyId, Vec<String>>,
    by_word: HashMap<String, Vec<PartyId>>,
    /// The receivable or payable account on each side in each currency, for a payment that
    /// settles nothing yet.
    owed: HashMap<(InvoiceSide, CommodityId), (String, AccountId)>,
    /// Whether the business says where discounts go, for sales and for purchases.
    discounts: (bool, bool),
}

/// A number as a line and a document are compared by: its letters and digits, in lower case.
fn normalised(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// The kind of payment that moves `paid` through the money account on `side`.
const fn kind_for(side: InvoiceSide, paid: i64) -> PaymentKind {
    match (side, paid > 0) {
        (InvoiceSide::Sales, true) => PaymentKind::Received,
        (InvoiceSide::Sales, false) => PaymentKind::RefundToThem,
        (InvoiceSide::Purchases, false) => PaymentKind::Paid,
        (InvoiceSide::Purchases, true) => PaymentKind::RefundFromThem,
    }
}

impl PaymentFinder {
    pub(crate) fn new(
        read: &Queries<'_>,
        index: &AccountIndex,
        book: &OpenBook,
    ) -> Result<Self, AppError> {
        let parties: HashMap<PartyId, PartyRow> = read
            .parties()?
            .into_iter()
            .map(|party| (party.id, party))
            .collect();
        let terms: HashMap<TermsId, Terms> = read
            .terms_list()?
            .iter()
            .map(|row| (row.id, terms_of(row)))
            .collect();
        let business = read.business()?;
        let discounts = (
            business
                .as_ref()
                .is_some_and(|business| business.discount_allowed_account.is_some()),
            business
                .as_ref()
                .is_some_and(|business| business.discount_received_account.is_some()),
        );

        let mut candidates: Vec<Candidate> = Vec::new();
        let mut by_number: HashMap<String, Vec<usize>> = HashMap::new();
        let mut by_amount: HashMap<(CommodityId, i64), Vec<usize>> = HashMap::new();
        let mut by_discounted: HashMap<(CommodityId, i64), Vec<usize>> = HashMap::new();
        let mut oldest: HashMap<(PartyId, AccountId, bool), Vec<usize>> = HashMap::new();
        for part in &book.parts {
            let Some(party) = part.party else {
                continue;
            };
            let key = (part.txn, part.account);
            let left = book.open.get(&key).copied().unwrap_or(0);
            let Some(side) = book.side_of(part.account) else {
                continue;
            };
            if left == 0 {
                continue;
            }
            let commodity = index.commodity_of(part.account)?.id;
            let posted = book.document_of(part.txn);
            let owed = book.sign(part.account) * left > 0;
            let early = match posted {
                Some((posted, kind)) if owed && kind.credits().is_none() => posted
                    .terms
                    .and_then(|id| terms.get(&id))
                    .and_then(|terms| early_discount(terms, part.date, left.abs(), part.date))
                    .map(|early| (early.amount, early.until)),
                _ => None,
            };
            let at = candidates.len();
            if let Some((posted, _)) = posted {
                for number in [&posted.number, &posted.their_number] {
                    let number = normalised(number);
                    if number.chars().count() >= 4 && number.chars().any(|c| c.is_ascii_digit()) {
                        let found = by_number.entry(number).or_default();
                        if !found.contains(&at) {
                            found.push(at);
                        }
                    }
                }
            }
            by_amount.entry((commodity, left)).or_default().push(at);
            if let Some((discount, _)) = early {
                by_discounted
                    .entry((commodity, left - left.signum() * discount))
                    .or_default()
                    .push(at);
            }
            oldest
                .entry((party, part.account, left > 0))
                .or_default()
                .push(at);
            candidates.push(Candidate {
                key,
                party,
                commodity,
                side,
                left,
                date: part.date,
                due: book.due_of(part).unwrap_or(part.date),
                early,
                invoice: posted.map(|(posted, _)| posted.invoice),
                kind: book.kind_of(part),
                number: book.number_of(part),
            });
        }
        let mut runs: HashMap<(CommodityId, i64), Vec<Vec<usize>>> = HashMap::new();
        for members in oldest.values_mut() {
            members.sort_by(|a, b| {
                let (a, b) = (&candidates[*a], &candidates[*b]);
                a.due
                    .cmp(&b.due)
                    .then(a.date.cmp(&b.date))
                    .then(a.key.0.cmp(&b.key.0))
            });
            let mut sum = 0_i64;
            for (place, at) in members.iter().take(LONGEST_RUN).enumerate() {
                sum += candidates[*at].left;
                if place > 0 {
                    runs.entry((candidates[*at].commodity, sum))
                        .or_default()
                        .push(members[..=place].to_vec());
                }
            }
        }

        let mut names = HashMap::new();
        let mut by_word: HashMap<String, Vec<PartyId>> = HashMap::new();
        for party in parties.values().filter(|party| party.active) {
            let words = learn::words(&party.name);
            for word in &words {
                by_word.entry(word.clone()).or_default().push(party.id);
            }
            names.insert(party.id, words);
        }

        let mut owed: HashMap<(InvoiceSide, CommodityId), (String, AccountId)> = HashMap::new();
        for account in book.owed_accounts() {
            let Some(side) = book.side_of(account) else {
                continue;
            };
            let commodity = index.commodity_of(account)?.id;
            let path = index.path_of(account).unwrap_or_default().to_owned();
            let kept = owed
                .entry((side, commodity))
                .or_insert((path.clone(), account));
            if path < kept.0 {
                *kept = (path, account);
            }
        }

        Ok(PaymentFinder {
            candidates,
            by_number,
            by_amount,
            by_discounted,
            runs,
            oldest,
            parties,
            names,
            by_word,
            owed,
            discounts,
        })
    }

    /// Whether nothing could ever be proposed: no contact has anything open, and the book has
    /// no receivable or payable account.
    pub(crate) fn is_empty(&self) -> bool {
        self.candidates.is_empty() && self.owed.is_empty()
    }

    /// The payment a line seems to be, if any: `commodity` is its account's, and `words` its
    /// payee's and memo's words.
    pub(crate) fn find(
        &self,
        line: &StatementLineRow,
        commodity: CommodityId,
        words: &[String],
    ) -> Option<ProposedPayment> {
        let paid = line.amount.minor();
        if paid == 0 {
            return None;
        }
        let on = line.post_date;
        let fits = |at: &usize| {
            let item = &self.candidates[*at];
            item.commodity == commodity
                && item.left.signum() == paid.signum()
                && self
                    .parties
                    .get(&item.party)
                    .is_some_and(|party| kind_for(item.side, paid).allows(party))
        };
        let named_party = self.contact_named(words);

        // Numbers the line gives: all of them for the amount, or one of them, exactly or less
        // its discount; otherwise as far as the money goes, the rest on account.
        let named: Vec<usize> = self.numbers_in(line).into_iter().filter(fits).collect();
        if let Some(&first) = named.first() {
            let lead = &self.candidates[first];
            let named: Vec<usize> = named
                .into_iter()
                .filter(|at| {
                    let item = &self.candidates[*at];
                    item.party == lead.party && item.key.1 == lead.key.1
                })
                .collect();
            let total: i64 = named.iter().map(|at| self.candidates[*at].left).sum();
            if total == paid {
                return self.payment(&named, None, paid, BOTH);
            }
            if let Some(at) = named.iter().find(|at| self.candidates[**at].left == paid) {
                return self.payment(&[*at], None, paid, BOTH);
            }
            if let Some(at) = named
                .iter()
                .find(|at| self.discounted(**at, on) == Some(paid))
            {
                return self.payment(&[*at], Some(*at), paid, BOTH);
            }
            return self.payment(&named, None, paid, NUMBER);
        }

        // The amount: what is open on one item, the same less its discount, or a run of one
        // contact's oldest. Several contacts' that fit, with none named, say nothing.
        let mut options: Vec<(Vec<usize>, Option<usize>)> = Vec::new();
        let mut seen: Vec<PartyId> = Vec::new();
        let mut offer = |items: Vec<usize>, discount: Option<usize>| {
            let party = self.candidates[items[0]].party;
            if named_party.is_some_and(|named| named != party) || seen.contains(&party) {
                return;
            }
            seen.push(party);
            options.push((items, discount));
        };
        let mut singles: Vec<usize> = self
            .by_amount
            .get(&(commodity, paid))
            .map(|found| found.iter().copied().filter(|at| fits(at)).collect())
            .unwrap_or_default();
        singles.sort_by(|a, b| {
            let (a, b) = (&self.candidates[*a], &self.candidates[*b]);
            a.due.cmp(&b.due).then(a.key.0.cmp(&b.key.0))
        });
        for at in singles {
            offer(vec![at], None);
        }
        for at in self
            .by_discounted
            .get(&(commodity, paid))
            .map(Vec::as_slice)
            .unwrap_or_default()
        {
            if fits(at) && self.discounted(*at, on) == Some(paid) {
                offer(vec![*at], Some(*at));
            }
        }
        for run in self
            .runs
            .get(&(commodity, paid))
            .map(Vec::as_slice)
            .unwrap_or_default()
        {
            if run.iter().all(&fits) {
                offer(run.clone(), None);
            }
        }
        match options.as_slice() {
            [(items, discount)] => {
                let confidence = if named_party.is_some() {
                    AMOUNT_AND_NAME
                } else {
                    AMOUNT
                };
                return self.payment(items, *discount, paid, confidence);
            }
            [] => {}
            _ => return None,
        }

        // A contact the line names: a customer paying, or a supplier or employee paid, what
        // is open with them as far as the money goes, the rest on account.
        let party = named_party?;
        let side = if paid > 0 {
            InvoiceSide::Sales
        } else {
            InvoiceSide::Purchases
        };
        let kind = kind_for(side, paid);
        if !kind.settles_owed() || !kind.allows(self.parties.get(&party)?) {
            return None;
        }
        let mut theirs: Vec<&Vec<usize>> = self
            .oldest
            .iter()
            .filter(|((owner, _, leans), members)| {
                *owner == party && *leans == (paid > 0) && members.first().is_some_and(&fits)
            })
            .map(|(_, members)| members)
            .collect();
        theirs.sort_by_key(|members| {
            let first = &self.candidates[members[0]];
            (first.due, first.key.1)
        });
        match theirs.first() {
            Some(members) => self.payment(members, None, paid, NAME),
            None => {
                let (_, account) = self.owed.get(&(side, commodity))?;
                Some(ProposedPayment {
                    party,
                    name: self.parties.get(&party)?.name.clone(),
                    kind,
                    account: *account,
                    shares: Vec::new(),
                    on_account: paid.abs(),
                    confidence: NAME,
                })
            }
        }
    }

    /// What paying an item on `on` leaves to pay, less its discount, where the discount holds
    /// that day and the business says where discounts go.
    fn discounted(&self, at: usize, on: Date) -> Option<i64> {
        let item = &self.candidates[at];
        let (discount, until) = item.early?;
        let allowed = match item.side {
            InvoiceSide::Sales => self.discounts.0,
            InvoiceSide::Purchases => self.discounts.1,
        };
        (allowed && on <= until).then(|| item.left - item.left.signum() * discount)
    }

    /// The payment of `items`, in order, with `paid`: each settled as far as the money goes,
    /// the one at `discount` in full less its discount, and the rest on account.
    fn payment(
        &self,
        items: &[usize],
        discount: Option<usize>,
        paid: i64,
        confidence: u32,
    ) -> Option<ProposedPayment> {
        let first = &self.candidates[*items.first()?];
        let party = self.parties.get(&first.party)?;
        let mut money = paid.abs();
        let mut shares = Vec::with_capacity(items.len());
        for at in items {
            if money <= 0 {
                break;
            }
            let item = &self.candidates[*at];
            let open = item.left.abs();
            let (amount, taken) = match (discount, item.early) {
                (Some(with), Some((early, _))) if with == *at && money >= open - early => {
                    (open, early)
                }
                _ => (open.min(money), 0),
            };
            money -= amount - taken;
            shares.push(ProposedShare {
                txn: item.key.0,
                invoice: item.invoice,
                kind: item.kind,
                number: item.number.clone(),
                date: item.date,
                amount,
                discount: taken,
            });
        }
        Some(ProposedPayment {
            party: party.id,
            name: party.name.clone(),
            kind: kind_for(first.side, paid),
            account: first.key.1,
            shares,
            on_account: money,
            confidence,
        })
    }

    /// The open items whose numbers a line gives, in the order it gives them: in its payee,
    /// memo, number or description, alone or as two or three words run together.
    fn numbers_in(&self, line: &StatementLineRow) -> Vec<usize> {
        if self.by_number.is_empty() {
            return Vec::new();
        }
        let text = format!(
            "{} {} {} {}",
            line.payee,
            line.memo,
            line.number.as_deref().unwrap_or_default(),
            line.description.as_deref().unwrap_or_default()
        );
        let tokens: Vec<String> = text
            .split(|c: char| !(c.is_alphanumeric() || "-/._".contains(c)))
            .map(normalised)
            .filter(|token| !token.is_empty())
            .collect();
        let mut found = Vec::new();
        for start in 0..tokens.len() {
            let mut joined = String::new();
            for token in tokens.iter().skip(start).take(3) {
                joined.push_str(token);
                for at in self
                    .by_number
                    .get(&joined)
                    .map(Vec::as_slice)
                    .unwrap_or_default()
                {
                    if !found.contains(at) {
                        found.push(*at);
                    }
                }
            }
        }
        found
    }

    /// The one active contact a line's words name: the one sharing the most words with it, at
    /// least two and at least half its own, or the whole of a one-word name of four letters or
    /// more.
    fn contact_named(&self, words: &[String]) -> Option<PartyId> {
        let mut shared: HashMap<PartyId, usize> = HashMap::new();
        for word in words {
            for party in self
                .by_word
                .get(word)
                .map(Vec::as_slice)
                .unwrap_or_default()
            {
                *shared.entry(*party).or_insert(0) += 1;
            }
        }
        let mut best: Option<(usize, PartyId)> = None;
        let mut tied = false;
        for (party, count) in shared {
            let Some(own) = self.names.get(&party) else {
                continue;
            };
            let named = (count >= 2 && count * 2 >= own.len())
                || (own.len() == 1 && own[0].chars().count() >= 4);
            if !named {
                continue;
            }
            match best {
                Some((most, _)) if count < most => {}
                Some((most, _)) if count == most => tied = true,
                _ => {
                    best = Some((count, party));
                    tied = false;
                }
            }
        }
        best.filter(|_| !tied).map(|(_, party)| party)
    }
}
