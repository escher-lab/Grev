//! Payments received and made, refunds, and allocations: what settles what.
//!
//! A payment is one transaction between a money account and the contact's receivable or
//! payable account, with an allocation for each item it settles. What it does not settle stays
//! on account until it is allocated: as a credit, or of a refund as money owed. An early-payment
//! discount taken, or a small difference written off, settles more than the money that moved. A
//! discount taken lowers the tax where the document's tax code says so, in the document's own
//! proportions; each item's discount is posted apart, with the item's number as its memo, so
//! that changing the payment later finds it again.
//!
//! Money in another currency than the owed account's settles what it is worth there, at a rate
//! typed or the price list's on the day. The transaction keeps the money and its worth, not the
//! rate, so for a payment being changed the rate is worked out from them again. What is not
//! said of such a payment stays as it was recorded; the splits that took a discount, or wrote
//! something off, stay where they were while they take off as much; and what was written on its
//! splits stays written on them.

use std::collections::HashMap;

use grev_business::{EarlyDiscount, early_discount, share_out};
use grev_domain::{
    AccountId, AccountKind, AllocationId, Amount, AmountError, Commodity, CommodityKind, Date,
    Price, ReconcileState, Rounding, Scale, Split, SplitId, StatementLineId, Transaction,
    TransactionId,
};
use grev_store::{
    AllocationRow, BusinessRow, LineState, PartyRow, RolePart, StoreError, TaxCodeRow, Writer,
};
use jiff::Timestamp;

use super::details::NewOwed;
use super::invoices::{money, summary_of};
use super::open_items::{OpenBook, Viewing, item_view, payment_kind};
use super::terms::terms_of;
use crate::accounts::AccountIndex;
use crate::actions::{accounts_of, guard_reconciled, parse_date, validate};
use crate::api::{
    AccountRef, Allocate, CommandResult, CommodityView, Counted, Created, EditPayment, InvoiceSide,
    PaymentDraftItem, PaymentDraftQuery, PaymentDraftView, PaymentKind, PaymentOwed, RecordPayment,
    Unallocate,
};
use crate::app::{App, Done, commands};
use crate::error::AppError;
use crate::inbox::bank_wording;

impl PaymentKind {
    /// The side it is on: sales for customers, purchases for suppliers and employees.
    pub(crate) const fn side(self) -> InvoiceSide {
        match self {
            PaymentKind::Received | PaymentKind::RefundToThem => InvoiceSide::Sales,
            PaymentKind::Paid | PaymentKind::RefundFromThem => InvoiceSide::Purchases,
        }
    }

    /// The role of the account it goes through.
    pub(crate) const fn account_role(self) -> &'static str {
        match self.side() {
            InvoiceSide::Sales => "receivable",
            InvoiceSide::Purchases => "payable",
        }
    }

    /// The sign of what it puts in that account: a credit for money received, or refunded by a
    /// supplier; a debit for money paid, or refunded to a customer.
    pub(crate) const fn owed_sign(self) -> i64 {
        match self {
            PaymentKind::Received | PaymentKind::RefundFromThem => -1,
            PaymentKind::Paid | PaymentKind::RefundToThem => 1,
        }
    }

    /// Whether it settles what is owed, rather than a credit, and so may earn a discount.
    pub(crate) const fn settles_owed(self) -> bool {
        matches!(self, PaymentKind::Received | PaymentKind::Paid)
    }

    /// The role its contact must have, as an error names it.
    pub(crate) const fn role(self) -> &'static str {
        match self.side() {
            InvoiceSide::Sales => "customer",
            InvoiceSide::Purchases => "supplier",
        }
    }

    /// Whether a contact can be its contact: a customer on the sales side, a supplier or an
    /// employee on the purchases side.
    pub(crate) const fn allows(self, party: &PartyRow) -> bool {
        match self.side() {
            InvoiceSide::Sales => party.customer,
            InvoiceSide::Purchases => party.supplier || party.employee,
        }
    }
}

/// Everything recording a payment will write, worked out before anything is.
pub(crate) struct PaymentPlan {
    pub(crate) party: PartyRow,
    /// The account for what is owed that it makes, where the book has none in the contact's
    /// currency yet.
    pub(crate) new_account: Option<NewOwed>,
    pub(crate) transaction: Transaction,
    pub(crate) allocations: Vec<AllocationRow>,
    /// The statement line the payment is, where it came from the inbox.
    pub(crate) line: Option<StatementLineId>,
}

/// Writes a new payment: its transaction first, then the line it settles and its
/// allocations, so that undo, which replays backwards, frees the transaction before deleting
/// it.
pub(crate) fn write_payment(
    writer: &Writer<'_>,
    plan: &PaymentPlan,
    entered_at: Timestamp,
) -> Result<(), StoreError> {
    if let Some(account) = &plan.new_account {
        account.write(writer)?;
    }
    writer.insert_transaction_with(&plan.transaction, entered_at, plan.party.id)?;
    if let Some(line) = plan.line {
        writer.settle_line(line, LineState::Entered, Some(plan.transaction.id))?;
    }
    for allocation in &plan.allocations {
        writer.insert_allocation(allocation)?;
    }
    Ok(())
}

/// One item a payment settles, and how much of that is a discount.
struct Share {
    txn: TransactionId,
    amount: i64,
    discount: i64,
}

/// What a payment puts in an account, in its transaction's currency.
struct Posting<'a> {
    account: AccountId,
    value: i64,
    memo: String,
    /// The split of the payment being changed that it is, where that stays as it was.
    was: Option<&'a Split>,
}

impl Posting<'_> {
    fn new(account: AccountId, value: i64, memo: String) -> Self {
        Posting {
            account,
            value,
            memo,
            was: None,
        }
    }
}

/// `minor` of a currency of `from` places, at `rate`, in the smallest units of one of `to`.
fn converted(rate: Price, minor: i64, from: Scale, to: Scale) -> Result<i64, AppError> {
    Ok(rate
        .value_of(
            Amount::from_minor(minor),
            from,
            to,
            Rounding::HalfAwayFromZero,
        )?
        .minor())
}

/// How a payment's money is counted in the owed account's currency.
struct Exchange {
    money: Scale,
    owed: Scale,
    /// What one unit of the money is worth there, where the two currencies differ.
    rate: Option<Price>,
}

impl Exchange {
    /// What so much of the money is worth.
    fn worth(&self, money: i64) -> Result<i64, AppError> {
        match self.rate {
            Some(rate) => converted(rate, money, self.money, self.owed),
            None => Ok(money),
        }
    }

    /// The money nearest in worth to `owed`.
    fn money_near(&self, owed: i64) -> Result<i64, AppError> {
        match self.rate {
            Some(rate) => converted(rate.inverse(), owed, self.owed, self.money),
            None => Ok(owed),
        }
    }

    /// The money that settles `owed`: the nearest to it that is worth no less.
    fn money_for(&self, owed: i64) -> Result<i64, AppError> {
        let near = self.money_near(owed)?;
        let short = self.worth(near)? < owed;
        Ok(if short { near + 1 } else { near })
    }
}

/// A payment as it was recorded, which is what changing it starts from.
struct Recorded<'a> {
    kind: PaymentKind,
    date: Date,
    /// What it put in the receivable or payable account it went through.
    part: &'a RolePart,
    /// The currencies of its money and of that account.
    money: &'a Commodity,
    owed: &'a Commodity,
    /// The money that moved, and what it was worth in that account's currency.
    paid: i64,
    worth: i64,
    /// What it settled, and the discount taken on each item.
    shares: Vec<Share>,
    /// What it did beside those, split by split.
    beside: Vec<Beside<'a>>,
    /// What was written on its money, and on what was owed.
    money_memo: String,
    owed_memo: String,
}

/// A split of a recorded payment that is neither its money nor what was owed: a discount taken,
/// or something written off.
struct Beside<'a> {
    split: &'a Split,
    /// What it settled, in the owed account's currency.
    settled: i64,
    /// The item it was a discount on; none where it was written off.
    item: Option<TransactionId>,
}

/// What is written on some splits, for the one that takes their place: each wording once.
fn written_on<'a>(splits: impl Iterator<Item = &'a Split>) -> String {
    let mut words: Vec<&str> = Vec::new();
    for split in splits {
        if !split.memo.is_empty() && !words.contains(&split.memo.as_str()) {
            words.push(&split.memo);
        }
    }
    words.join("; ")
}

impl<'a> Recorded<'a> {
    /// Reads a payment back from its transaction and its allocations; nothing where the
    /// transaction is no payment. The discount on an item is the splits that carry its number as
    /// their memo, and any other beside the money and the owed account was written off.
    fn read(
        index: &'a AccountIndex,
        book: &'a OpenBook,
        existing: &'a Transaction,
    ) -> Result<Option<Self>, AppError> {
        let Some((part, money_account, side)) = book
            .parts_of(existing.id)
            .filter(|part| book.is_payment(part))
            .find_map(|part| Some((part, part.money?, book.side_of(part.account)?)))
        else {
            return Ok(None);
        };
        let kind = payment_kind(side, book.sign(part.account) * part.quantity);
        let owed = index.commodity_of(part.account)?;

        let mut shares: Vec<Share> = Vec::new();
        for allocation in &book.allocations {
            if allocation.account != part.account {
                continue;
            }
            let txn = if allocation.debit == existing.id {
                allocation.credit
            } else if allocation.credit == existing.id {
                allocation.debit
            } else {
                continue;
            };
            match shares.iter_mut().find(|share| share.txn == txn) {
                Some(share) => share.amount += allocation.amount,
                None => shares.push(Share {
                    txn,
                    amount: allocation.amount,
                    discount: 0,
                }),
            }
        }

        // What a split put in its account, counted in the owed account's currency: as it is
        // where its account is in that too, or else what it is worth. A payment entered in the
        // register can be in another currency, and its splits are then worth as much of this
        // one as the owed account's own split is.
        let (mut paid, mut owed_worth) = (0_i64, 0_i64);
        for split in &existing.splits {
            if split.account == money_account {
                paid += split.quantity.minor();
            } else if split.account == part.account {
                owed_worth += split.value.minor();
            }
        }
        let counted = |split: &Split| -> Result<i64, AppError> {
            if index.commodity_of(split.account)?.id == owed.id {
                return Ok(split.quantity.minor());
            }
            let value = split.value.minor();
            Ok(Rounding::HalfAwayFromZero
                .divide(
                    i128::from(value) * i128::from(part.quantity),
                    i128::from(owed_worth),
                )
                .and_then(|figure| i64::try_from(figure).ok())
                .unwrap_or(value))
        };
        let item_numbered = |number: &str| {
            shares.iter().map(|share| share.txn).find(|txn| {
                book.part(&(*txn, part.account))
                    .is_some_and(|item| book.number_of(item) == number)
            })
        };
        let mut beside: Vec<Beside<'a>> = Vec::new();
        for split in &existing.splits {
            if split.account == money_account || split.account == part.account {
                continue;
            }
            beside.push(Beside {
                split,
                settled: -kind.owed_sign() * counted(split)?,
                item: if split.memo.is_empty() {
                    None
                } else {
                    item_numbered(&split.memo)
                },
            });
        }
        // A discount takes something off what was settled, and no more than all of it.
        for share in &mut shares {
            let off: i64 = beside
                .iter()
                .filter(|split| split.item == Some(share.txn))
                .map(|split| split.settled)
                .sum();
            if kind.settles_owed() && (1..=share.amount).contains(&off) {
                share.discount = off;
            } else {
                for split in &mut beside {
                    split.item = split.item.filter(|item| *item != share.txn);
                }
            }
        }

        let settled_beside: i64 = beside.iter().map(|split| split.settled).sum();
        let written_in = |account: AccountId| {
            let splits = existing.splits.iter();
            written_on(splits.filter(|split| split.account == account))
        };
        Ok(Some(Recorded {
            kind,
            date: existing.post_date,
            part,
            money: index.commodity_of(money_account)?,
            owed,
            paid: paid.abs(),
            worth: part.quantity.abs() - settled_beside,
            shares,
            beside,
            money_memo: written_in(money_account),
            owed_memo: written_in(part.account),
        }))
    }

    /// What it settled of an item, where it settled any.
    fn share_of(&self, txn: TransactionId) -> Option<&Share> {
        self.shares.iter().find(|share| share.txn == txn)
    }

    /// The splits that took a discount on an item or, for no item, wrote something off.
    fn taking_off(&self, item: Option<TransactionId>) -> impl Iterator<Item = &Beside<'a>> {
        self.beside.iter().filter(move |split| split.item == item)
    }

    /// What it wrote off.
    fn write_off(&self) -> i64 {
        self.taking_off(None).map(|split| split.settled).sum()
    }

    /// The account it wrote something off to, where that was one.
    fn written_off_to(&self) -> Option<AccountId> {
        let mut accounts = self.taking_off(None).map(|split| split.split.account);
        let first = accounts.next()?;
        accounts.all(|account| account == first).then_some(first)
    }

    /// Its splits that took a discount on an item or, for no item, wrote something off, to be
    /// posted as they were: where they took off just `amount`.
    fn kept(&self, item: Option<TransactionId>, amount: i64) -> Option<Vec<Posting<'a>>> {
        let took: i64 = self.taking_off(item).map(|split| split.settled).sum();
        (took == amount).then(|| {
            self.taking_off(item)
                .map(|split| Posting {
                    account: split.split.account,
                    value: -self.kind.owed_sign() * split.settled,
                    memo: split.split.memo.clone(),
                    was: Some(split.split),
                })
                .collect()
        })
    }
}

/// Where a payment writes a difference off: where it did as it was recorded, for one being
/// changed, or else where the business keeps them.
fn write_off_account(
    recorded: Option<&Recorded<'_>>,
    business: Option<&BusinessRow>,
) -> Option<AccountId> {
    recorded
        .and_then(Recorded::written_off_to)
        .or_else(|| business.and_then(|business| business.write_off_account))
}

/// An item the drawer offers to settle.
struct Offered<'a> {
    part: &'a RolePart,
    /// What is open on it, with the sign of what it put in its account.
    left: i64,
    /// What can be settled on it, as a positive figure.
    settleable: i64,
    /// The discount paying it on the day earns.
    early: Option<EarlyDiscount>,
    due: Date,
}

impl Offered<'_> {
    /// The money that settles all of it once the discount it earns is taken, where it earns one.
    fn discounted(&self) -> Option<i64> {
        self.early.map(|early| self.settleable - early.amount)
    }
}

/// Whether an account can be a payment's money account: a bank, cash or card account in a
/// currency, not a placeholder, and not itself receivable or payable.
fn is_money_account(index: &AccountIndex, book: &OpenBook, account: AccountId) -> bool {
    let Some(row) = index.get(account) else {
        return false;
    };
    matches!(
        row.account.kind,
        AccountKind::Asset | AccountKind::Liability
    ) && !row.account.placeholder
        && !book.is_owed(account)
        && !index.is_planned(account)
        && index
            .commodity(row.account.commodity)
            .is_ok_and(|commodity| commodity.kind == CommodityKind::Currency)
}

/// The receivable or payable account that says itself which a payment goes through: the one
/// given, or the one the payment being changed, or the first item it settles, is in.
fn named_owed_account(
    index: &AccountIndex,
    book: &OpenBook,
    kind: PaymentKind,
    given: Option<&str>,
    payment: Option<TransactionId>,
    item: Option<TransactionId>,
) -> Result<Option<AccountId>, AppError> {
    let fits = |account: AccountId| {
        book.side_of(account) == Some(kind.side()) || index.is_planned(account)
    };
    if let Some(text) = given.map(str::trim).filter(|text| !text.is_empty()) {
        let account = index.resolve(text)?.account.id;
        if !fits(account) {
            return Err(AppError::PaymentAccount {
                why: "owed",
                account: index.path_of(account).unwrap_or_default().to_owned(),
            });
        }
        return Ok(Some(account));
    }
    Ok([payment, item]
        .into_iter()
        .flatten()
        .find_map(|txn| book.parts_of(txn).find(|part| fits(part.account)))
        .map(|part| part.account))
}

/// A figure as typed, in a currency's smallest units; nothing typed is nought.
fn figure_or_nought(text: &str, scale: Scale) -> Result<i64, AppError> {
    let text = text.trim();
    if text.is_empty() {
        Ok(0)
    } else {
        Ok(Amount::parse_decimal(text, scale)?.minor())
    }
}

/// Figures added up, where that comes to no more than can be kept.
fn added(figures: impl IntoIterator<Item = i64>) -> Result<i64, AppError> {
    Amount::checked_sum(figures.into_iter().map(Amount::from_minor))
        .map(Amount::minor)
        .ok_or_else(|| AmountError::Overflow.into())
}

/// That more would be set against an item than the `open` still open on it, as decimal text.
fn exceeded(book: &OpenBook, part: &RolePart, open: String) -> AppError {
    AppError::PaymentExceeds {
        kind: book.kind_of(part),
        number: book.number_of(part),
        date: part.date.to_string(),
        open,
    }
}

/// The shares proposed for `paid`: of the items offered at the places that come `first`, and
/// then, with what those leave, of the `rest`. In each, it goes to one it settles exactly, with
/// its discount or without, or else to each in turn as far as it goes, taking a discount where it
/// settles the rest of an item.
fn propose(
    offered: &[Offered<'_>],
    paid: i64,
    first: &[usize],
    rest: &[usize],
) -> Vec<(i64, bool)> {
    let mut shares = vec![(0, false); offered.len()];
    let mut left = paid;
    for places in [first, rest] {
        if left <= 0 {
            break;
        }
        let exact = places
            .iter()
            .find(|place| offered[**place].discounted() == Some(left))
            .map(|place| (*place, true))
            .or_else(|| {
                places
                    .iter()
                    .find(|place| offered[**place].settleable == left)
                    .map(|place| (*place, false))
            });
        if let Some((place, discount)) = exact {
            shares[place] = (offered[place].settleable, discount);
            break;
        }
        for &place in places {
            if left <= 0 {
                break;
            }
            let item = &offered[place];
            match item.discounted() {
                Some(asks) if left >= asks => {
                    shares[place] = (item.settleable, true);
                    left -= asks;
                }
                _ => {
                    let share = item.settleable.min(left);
                    shares[place] = (share, false);
                    left -= share;
                }
            }
        }
    }
    shares
}

impl App {
    /// Records a payment and what it settles.
    pub(crate) fn record_payment(&mut self, request: RecordPayment) -> Result<Done, AppError> {
        let plan = self.plan_payment(&request, None)?;
        let new = self.change(commands::PAYMENT_RECORD, &plan.party.name);
        let entered_at = new.stamp.at;
        let committed = self
            .store
            .write(&new, |writer| write_payment(writer, &plan, entered_at))?;
        Ok((
            CommandResult::PaymentRecorded(Created {
                id: plan.transaction.id.to_string(),
            }),
            committed.change_set,
            committed.tables,
        ))
    }

    /// Changes a recorded payment and what it settles, in one change set: its allocations are
    /// taken apart, the transaction changed, and the new allocations made.
    pub(crate) fn edit_payment(&mut self, request: EditPayment) -> Result<Done, AppError> {
        let id: TransactionId = request.transaction.trim().parse()?;
        self.refuse_held(id)?;
        let existing = self.stored_transaction(id)?;
        let book = self.open_book()?;
        if !book.parts_of(id).any(|part| book.is_payment(part)) {
            return Err(AppError::PaymentNotFound {
                reference: request.transaction.trim().to_owned(),
            });
        }
        let mut payment = request.payment;
        payment.line = None;
        let plan = self.plan_payment(&payment, Some(&existing))?;
        let new = self.change(commands::PAYMENT_EDIT, &plan.party.name);
        let committed = self.store.write(&new, |writer| {
            if let Some(account) = &plan.new_account {
                account.write(writer)?;
            }
            writer.release_allocations_of(id)?;
            writer.update_transaction(&plan.transaction)?;
            writer.set_transaction_party(id, Some(plan.party.id))?;
            for allocation in &plan.allocations {
                writer.insert_allocation(allocation)?;
            }
            Ok::<_, StoreError>(())
        })?;
        Ok((
            CommandResult::PaymentEdited(Created { id: id.to_string() }),
            committed.change_set,
            committed.tables,
        ))
    }

    /// Works out everything a payment will write, refusing it while anything is wrong.
    /// `existing` is the payment being changed: its own allocations do not count against what
    /// is open, it keeps a rate of its own unless another is given, and its splits keep their
    /// ids, and their reconcile states, account by account. What was written on them stays,
    /// whatever account the money or what is owed is in now.
    pub(crate) fn plan_payment(
        &self,
        request: &RecordPayment,
        existing: Option<&Transaction>,
    ) -> Result<PaymentPlan, AppError> {
        let party = self.find_party(&request.contact)?;
        let kind = request.kind;
        if !kind.allows(&party) {
            return Err(AppError::PaymentContact {
                name: party.name.clone(),
                role: kind.role(),
            });
        }
        let date = parse_date(&request.date)?;
        let read = self.store.read();
        let mut index = AccountIndex::load(read)?;
        let book = self.open_book()?;
        let freed = existing.map(|transaction| transaction.id);
        let open = book.open_for(freed);

        // The receivable or payable account, whose currency is the transaction's.
        let first_item = request
            .shares
            .first()
            .map(|share| share.item.trim().parse::<TransactionId>())
            .transpose()?;
        let (owed_account, new_account) = match named_owed_account(
            &index,
            &book,
            kind,
            request.owed_account.as_deref(),
            freed,
            first_item,
        ) {
            Ok(Some(account)) => (account, None),
            Ok(None) => self.usual_owed_account(&mut index, &party, kind)?,
            // One still to be made is named by its path, as a draft gives it.
            Err(AppError::AccountNotFound { reference }) => {
                let (usual, new) = self.usual_owed_account(&mut index, &party, kind)?;
                let meant = index
                    .resolve(&reference)
                    .is_ok_and(|row| row.account.id == usual);
                if !meant {
                    return Err(AppError::AccountNotFound { reference });
                }
                (usual, new)
            }
            Err(error) => return Err(error),
        };
        let owed_currency = index.commodity_of(owed_account)?.clone();
        let scale = owed_currency.scale;

        let recorded = match existing {
            Some(existing) => Recorded::read(&index, &book, existing)?,
            None => None,
        };

        // The money account, and what moved through it.
        let money_row = index.resolve(&request.account)?;
        let money_account = money_row.account.id;
        if !is_money_account(&index, &book, money_account) {
            return Err(AppError::PaymentAccount {
                why: "money",
                account: index.path_of(money_account).unwrap_or_default().to_owned(),
            });
        }
        let money_currency = index.commodity(money_row.account.commodity)?.clone();
        let paid = Amount::parse_decimal(request.amount.trim(), money_currency.scale)?.minor();
        if paid <= 0 {
            return Err(AppError::PaymentAmount { why: "positive" });
        }

        // What the money is worth in that currency.
        let exchange = self.exchange(
            &index,
            &money_currency,
            &owed_currency,
            date,
            request.rate.as_deref(),
            recorded.as_ref(),
        )?;
        let worth = exchange.worth(paid)?;

        // What it settles, each item once.
        let sign = kind.owed_sign();
        let mut shares: Vec<Share> = Vec::new();
        for input in &request.shares {
            let txn: TransactionId = input.item.trim().parse()?;
            let amount = Amount::parse_decimal(input.amount.trim(), scale)?.minor();
            let discount = figure_or_nought(&input.discount, scale)?;
            if amount <= 0 {
                return Err(AppError::PaymentAmount { why: "share" });
            }
            if discount < 0 || discount > amount || (discount > 0 && !kind.settles_owed()) {
                return Err(AppError::PaymentAmount { why: "discount" });
            }
            match shares.iter_mut().find(|share| share.txn == txn) {
                Some(share) => {
                    share.amount = added([share.amount, amount])?;
                    share.discount = added([share.discount, discount])?;
                }
                None => shares.push(Share {
                    txn,
                    amount,
                    discount,
                }),
            }
        }
        for share in &shares {
            let key = (share.txn, owed_account);
            let part = book
                .part(&key)
                .filter(|part| part.party == Some(party.id) && Some(part.txn) != freed)
                .ok_or_else(|| AppError::PaymentItem {
                    item: share.txn.to_string(),
                })?;
            // An item can be settled only where it leans the other way from the payment.
            let left = open.get(&key).unwrap_or(0);
            let settleable = if left * sign < 0 { left.abs() } else { 0 };
            if share.amount > settleable {
                return Err(exceeded(&book, part, money(settleable, scale)));
            }
        }
        let discounts = added(shares.iter().map(|share| share.discount))?;
        // A payment being changed, where it is still of the same kind and in the same currency:
        // what it took off stays in the splits that did, while it is as much. Only such a split
        // can settle less than nought.
        let before = recorded
            .as_ref()
            .filter(|recorded| recorded.kind == kind && recorded.owed.id == owed_currency.id);
        let write_off = figure_or_nought(&request.write_off, scale)?;
        let still_off = before.and_then(|before| before.kept(None, write_off));
        if write_off < 0 && still_off.is_none() {
            return Err(AppError::PaymentAmount { why: "write_off" });
        }
        let total = added([worth, discounts, write_off])?;
        let settled = added(shares.iter().map(|share| share.amount))?;
        if settled > total {
            return Err(AppError::PaymentShares {
                shared: money(settled, scale),
                paid: money(total, scale),
            });
        }

        // The postings, in the transaction's currency: the money, what is owed, each item's
        // discount with the tax it lowers, and what is written off.
        let business = read.business()?;
        let (money_memo, owed_memo) = recorded.as_ref().map_or_else(Default::default, |before| {
            (before.money_memo.clone(), before.owed_memo.clone())
        });
        let mut postings: Vec<Posting<'_>> = vec![
            Posting::new(money_account, -sign * worth, money_memo),
            Posting::new(owed_account, sign * total, owed_memo),
        ];
        let number_of = |txn: TransactionId| {
            book.part(&(txn, owed_account))
                .map(|part| book.number_of(part))
                .unwrap_or_default()
        };
        for share in shares.iter().filter(|share| share.discount > 0) {
            let still = before.and_then(|before| before.kept(Some(share.txn), share.discount));
            if let Some(kept) = still {
                postings.extend(kept);
                continue;
            }
            let account = business
                .as_ref()
                .and_then(|business| match kind.side() {
                    InvoiceSide::Sales => business.discount_allowed_account,
                    InvoiceSide::Purchases => business.discount_received_account,
                })
                .ok_or(AppError::PaymentAccount {
                    why: "discount",
                    account: String::new(),
                })?;
            let codes = read.tax_codes()?;
            let number = number_of(share.txn);
            for (account, amount) in
                self.discount_parts(&book, share.txn, share.discount, account, &codes)?
            {
                postings.push(Posting::new(account, -sign * amount, number.clone()));
            }
        }
        if let Some(kept) = still_off {
            postings.extend(kept);
        } else if write_off > 0 {
            let account = write_off_account(recorded.as_ref(), business.as_ref()).ok_or(
                AppError::PaymentAccount {
                    why: "write_off",
                    account: String::new(),
                },
            )?;
            // With the number of an item it settles, it would be a discount on that.
            let memo = recorded
                .as_ref()
                .map(|before| written_on(before.taking_off(None).map(|off| off.split)))
                .filter(|memo| shares.iter().all(|share| number_of(share.txn) != *memo))
                .unwrap_or_default();
            postings.push(Posting::new(account, -sign * write_off, memo));
        }

        // Each split in its account's own commodity: the money's as it moved, any other in the
        // same currency at the payment's own rate, and the rest at the price list's. One that
        // stays holds what it held, while the money is what it was.
        let line =
            self.payment_line(&index, request.line.as_deref(), money_account, -sign * paid)?;
        let same_money = before.is_some_and(|before| {
            before.money.id == money_currency.id
                && (before.date, before.paid, before.worth) == (date, paid, worth)
        });
        let mut unused: Vec<&Split> = existing
            .iter()
            .flat_map(|transaction| &transaction.splits)
            .filter(|split| {
                !postings
                    .iter()
                    .any(|posting| posting.was.is_some_and(|was| was.id == split.id))
            })
            .collect();
        let mut splits = Vec::with_capacity(postings.len());
        for (place, posting) in postings.into_iter().enumerate() {
            let Posting {
                account,
                value,
                memo,
                was,
            } = posting;
            if value == 0 && place > 1 && was.is_none() {
                continue;
            }
            let commodity = index.commodity_of(account)?;
            let quantity = if place == 0 {
                -sign * paid
            } else if commodity.id == owed_currency.id {
                value
            } else if let Some(was) = was.filter(|_| same_money) {
                was.quantity.minor()
            } else if commodity.id == money_currency.id {
                exchange.money_near(value)?
            } else {
                let rate = self.listed_rate(&index, &owed_currency, commodity, date)?;
                converted(rate, value, owed_currency.scale, commodity.scale)?
            };
            let reused: Option<&Split> = was.or_else(|| {
                unused
                    .iter()
                    .position(|split| split.account == account)
                    .map(|at| unused.remove(at))
            });
            let reconcile = match (place, line, reused) {
                (0, Some(_), _) => ReconcileState::Cleared,
                (_, _, Some(old)) => old.reconcile,
                _ => ReconcileState::Unreconciled,
            };
            splits.push(Split {
                id: reused.map_or_else(
                    || SplitId::from_uuid(self.environment.new_uuid()),
                    |old| old.id,
                ),
                account,
                value: Amount::from_minor(value),
                quantity: Amount::from_minor(quantity),
                memo,
                action: reused.map(|old| old.action.clone()).unwrap_or_default(),
                reconcile,
            });
        }
        let transaction = Transaction {
            id: freed.unwrap_or_else(|| TransactionId::from_uuid(self.environment.new_uuid())),
            post_date: date,
            currency: owed_currency.id,
            description: match request.description.trim() {
                "" => party.name.clone(),
                text => text.to_owned(),
            },
            number: Some(request.number.trim().to_owned()).filter(|number| !number.is_empty()),
            notes: existing
                .map(|transaction| transaction.notes.clone())
                .unwrap_or_default(),
            splits,
        };
        if let Some(existing) = existing {
            guard_reconciled(existing, Some(&transaction), &index)?;
        }
        let kept = existing.map(accounts_of).unwrap_or_default();
        validate(&transaction, &index, &owed_currency, &kept)?;

        let allocations = shares
            .iter()
            .map(|share| {
                let item_date = book
                    .part(&(share.txn, owed_account))
                    .map_or(date, |part| part.date);
                let (debit, credit) = if sign < 0 {
                    (share.txn, transaction.id)
                } else {
                    (transaction.id, share.txn)
                };
                AllocationRow {
                    id: AllocationId::from_uuid(self.environment.new_uuid()),
                    party: party.id,
                    account: owed_account,
                    debit,
                    credit,
                    amount: share.amount,
                    date: date.max(item_date),
                }
            })
            .collect();
        Ok(PaymentPlan {
            party,
            new_account,
            transaction,
            allocations,
            line,
        })
    }

    /// The receivable or payable account the contact's documents go to, in their currency: the
    /// one a payment goes through where nothing says which, and the account to make for that
    /// where the book has none yet.
    fn usual_owed_account(
        &self,
        index: &mut AccountIndex,
        party: &PartyRow,
        kind: PaymentKind,
    ) -> Result<(AccountId, Option<NewOwed>), AppError> {
        let currency = party.currency.unwrap_or(self.book()?.base_currency);
        let currency = index.commodity(currency)?.clone();
        self.owed_account_or_new(index, kind.account_role(), &currency, Some(party.id), &[])
    }

    /// How a payment's money is counted in the owed account's currency: at the rate typed; or,
    /// where nothing is said of it, at its own for a payment being changed that has one; or at
    /// the price list's on the day, which is also what an empty rate asks for.
    fn exchange(
        &self,
        index: &AccountIndex,
        money: &Commodity,
        owed: &Commodity,
        date: Date,
        typed: Option<&str>,
        recorded: Option<&Recorded<'_>>,
    ) -> Result<Exchange, AppError> {
        let mut exchange = Exchange {
            money: money.scale,
            owed: owed.scale,
            rate: None,
        };
        if money.id == owed.id {
            return Ok(exchange);
        }
        let own = match (typed.map(str::trim), recorded) {
            (Some(""), _) => None,
            (Some(text), _) => Some(Price::parse_decimal(text)?),
            (None, Some(recorded))
                if (recorded.money.id, recorded.owed.id) == (money.id, owed.id) =>
            {
                self.own_rate(index, recorded)?
            }
            (None, _) => None,
        };
        exchange.rate = Some(match own {
            Some(rate) => rate,
            None => self.listed_rate(index, money, owed, date)?,
        });
        Ok(exchange)
    }

    /// The rate a payment was recorded at, where it is the payment's own: where the price
    /// list's on its day does not make its money worth what it was. It is told in as few places
    /// as give that worth, so that one typed as 0.95 is 0.95 again.
    fn own_rate(
        &self,
        index: &AccountIndex,
        recorded: &Recorded<'_>,
    ) -> Result<Option<Price>, AppError> {
        let (money, owed) = (recorded.money, recorded.owed);
        let gives_it = |rate: &Price| {
            converted(*rate, recorded.paid, money.scale, owed.scale)
                .is_ok_and(|worth| worth == recorded.worth)
        };
        let listed = self.rates(index, owed)?.rate(money.id, recorded.date);
        if listed.is_some_and(|listed| gives_it(&listed.price)) {
            return Ok(None);
        }
        let Ok(exact) = Price::implied(
            Amount::from_minor(recorded.worth),
            owed.scale,
            Amount::from_minor(recorded.paid),
            money.scale,
        ) else {
            return Ok(None);
        };
        let shortest = (0..=Price::MAX_PLACES)
            .filter_map(|places| Price::parse_decimal(&exact.to_decimal(0, places)).ok())
            .find(gives_it);
        Ok(Some(shortest.unwrap_or(exact)))
    }

    /// What one unit of `from` is worth in `to`, as the price list has it on `date`.
    pub(crate) fn listed_rate(
        &self,
        index: &AccountIndex,
        from: &Commodity,
        to: &Commodity,
        date: Date,
    ) -> Result<Price, AppError> {
        self.rates(index, to)?
            .rate(from.id, date)
            .map(|rate| rate.price)
            .ok_or_else(|| AppError::InvoiceRate {
                from: from.code.clone(),
                to: to.code.clone(),
                date: date.to_string(),
            })
    }

    /// The statement line a payment is, checked: waiting, in the money account, for the money
    /// that moved.
    fn payment_line(
        &self,
        index: &AccountIndex,
        line: Option<&str>,
        account: AccountId,
        quantity: i64,
    ) -> Result<Option<StatementLineId>, AppError> {
        let Some(text) = line.map(str::trim).filter(|text| !text.is_empty()) else {
            return Ok(None);
        };
        let id: StatementLineId = text.parse()?;
        let row = self
            .store
            .read()
            .statement_line(id)?
            .ok_or_else(|| AppError::LineNotFound { id: id.to_string() })?;
        if row.state != LineState::Waiting {
            return Err(AppError::LineNotWaiting {
                payee: bank_wording(&row),
            });
        }
        if row.account != account || row.amount.minor() != quantity {
            let commodity = index.commodity_of(row.account)?;
            return Err(AppError::PaymentLine {
                account: index.path_of(row.account).unwrap_or_default().to_owned(),
                amount: money(row.amount.minor(), commodity.scale),
            });
        }
        Ok(Some(id))
    }

    /// How a discount on an item is posted: the tax it lowers, in the document's own
    /// proportions, back to each tax account, and the rest to the discount account. Where no
    /// document holds the item, or none of its tax codes is lowered by a discount, it all goes
    /// to the discount account.
    fn discount_parts(
        &self,
        book: &OpenBook,
        txn: TransactionId,
        discount: i64,
        account: AccountId,
        codes: &[TaxCodeRow],
    ) -> Result<Vec<(AccountId, i64)>, AppError> {
        let whole = vec![(account, discount)];
        let Some((posted, _)) = book.document_of(txn) else {
            return Ok(whole);
        };
        let read = self.store.read();
        let Some(invoice) = read.invoice(posted.invoice)? else {
            return Ok(whole);
        };
        let lowered: Vec<(AccountId, i64)> = read
            .invoice_taxes(invoice.id)?
            .into_iter()
            .filter_map(|tax| {
                let code = codes.iter().find(|code| code.id == tax.tax_code)?;
                if !code.discount_lowers || code.self_assessed || tax.amount == 0 {
                    return None;
                }
                tax.account.map(|account| (account, tax.amount.abs()))
            })
            .collect();
        let gross = invoice.total.abs();
        let taxed: i64 = lowered.iter().map(|(_, amount)| amount).sum();
        if lowered.is_empty() || taxed >= gross {
            return Ok(whole);
        }
        let mut weights: Vec<i64> = lowered.iter().map(|(_, amount)| *amount).collect();
        weights.push(gross - taxed);
        let shares = share_out(discount, &weights).ok_or(grev_business::FiguresError::TooLarge)?;
        let mut parts: Vec<(AccountId, i64)> = lowered
            .iter()
            .zip(&shares)
            .map(|((tax_account, _), share)| (*tax_account, *share))
            .collect();
        parts.push((account, shares[shares.len() - 1]));
        Ok(parts)
    }

    /// The early-payment discount paying what is open on an item on `paid_on` earns, where the
    /// document's terms give one.
    fn early_discount_on(
        &self,
        book: &OpenBook,
        part: &RolePart,
        open: i64,
        paid_on: Date,
    ) -> Result<Option<EarlyDiscount>, AppError> {
        let Some((posted, kind)) = book.document_of(part.txn) else {
            return Ok(None);
        };
        if kind.credits().is_some() {
            return Ok(None);
        }
        let read = self.store.read();
        let Some(invoice) = read.invoice(posted.invoice)? else {
            return Ok(None);
        };
        let Some(terms) = invoice.terms else {
            return Ok(None);
        };
        let Some(row) = read.terms(terms)? else {
            return Ok(None);
        };
        Ok(early_discount(&terms_of(&row), invoice.date, open, paid_on))
    }

    /// Sets one of a contact's items against others in the same account: a credit note or a
    /// credit on account against invoices, a payment against bills. No money moves.
    pub(crate) fn allocate(&mut self, request: Allocate) -> Result<Done, AppError> {
        let index = AccountIndex::load(self.store.read())?;
        let book = self.open_book()?;
        let from: TransactionId = request.from.trim().parse()?;
        let account = match request.account.as_deref().map(str::trim) {
            Some(reference) if !reference.is_empty() => index.resolve(reference)?.account.id,
            _ => {
                let accounts: Vec<AccountId> =
                    book.parts_of(from).map(|part| part.account).collect();
                match accounts.as_slice() {
                    [one] => *one,
                    [] => {
                        return Err(AppError::PaymentItem {
                            item: from.to_string(),
                        });
                    }
                    _ => {
                        return Err(AppError::PaymentAccount {
                            why: "ambiguous",
                            account: String::new(),
                        });
                    }
                }
            }
        };
        let from_part = book
            .part(&(from, account))
            .ok_or_else(|| AppError::PaymentItem {
                item: from.to_string(),
            })?;
        let Some(party) = from_part.party else {
            return Err(AppError::PaymentItem {
                item: book.number_of(from_part),
            });
        };
        let scale = index.commodity_of(account)?.scale;
        let from_open = book.open.get(&(from, account)).copied().unwrap_or(0);

        let mut shares: Vec<(TransactionId, i64)> = Vec::new();
        for input in &request.to {
            if figure_or_nought(&input.discount, scale)? != 0 {
                return Err(AppError::PaymentAmount { why: "discount" });
            }
            let txn: TransactionId = input.item.trim().parse()?;
            let amount = Amount::parse_decimal(input.amount.trim(), scale)?.minor();
            if amount <= 0 {
                return Err(AppError::PaymentAmount { why: "share" });
            }
            match shares.iter_mut().find(|(seen, _)| *seen == txn) {
                Some((_, total)) => *total += amount,
                None => shares.push((txn, amount)),
            }
        }
        if shares.is_empty() {
            return Ok((
                CommandResult::Allocated(Counted { count: 0 }),
                None,
                Vec::new(),
            ));
        }
        let mut total = 0_i64;
        let mut rows = Vec::with_capacity(shares.len());
        for (txn, amount) in &shares {
            let part = book
                .part(&(*txn, account))
                .filter(|part| part.party == Some(party) && *txn != from)
                .ok_or_else(|| AppError::PaymentItem {
                    item: txn.to_string(),
                })?;
            let left = book.open.get(&(*txn, account)).copied().unwrap_or(0);
            let settleable = if left * from_open < 0 { left.abs() } else { 0 };
            if *amount > settleable {
                return Err(exceeded(&book, part, money(settleable, scale)));
            }
            total += amount;
            let (debit, credit) = if from_part.quantity > 0 {
                (from, *txn)
            } else {
                (*txn, from)
            };
            rows.push(AllocationRow {
                id: AllocationId::from_uuid(self.environment.new_uuid()),
                party,
                account,
                debit,
                credit,
                amount: *amount,
                date: from_part.date.max(part.date),
            });
        }
        if total > from_open.abs() {
            return Err(exceeded(&book, from_part, money(from_open.abs(), scale)));
        }
        let name = self
            .store
            .read()
            .party(party)?
            .map(|party| party.name)
            .unwrap_or_default();
        let new = self.change(commands::ALLOCATION_SET, &name);
        let committed = self.store.write(&new, |writer| {
            for row in &rows {
                writer.insert_allocation(row)?;
            }
            Ok::<_, StoreError>(())
        })?;
        Ok((
            CommandResult::Allocated(Counted {
                count: u32::try_from(rows.len()).unwrap_or(u32::MAX),
            }),
            committed.change_set,
            committed.tables,
        ))
    }

    /// Takes allocations apart, so that what they paired is open again. A credit stays set
    /// against the document it credits.
    pub(crate) fn unallocate(&mut self, request: &Unallocate) -> Result<Done, AppError> {
        let book = self.open_book()?;
        let read = self.store.read();
        let mut rows: Vec<&AllocationRow> = Vec::new();
        for text in &request.ids {
            let id: AllocationId = text.trim().parse()?;
            let row = book
                .allocations
                .iter()
                .find(|allocation| allocation.id == id)
                .ok_or_else(|| AppError::AllocationNotFound {
                    id: text.trim().to_owned(),
                })?;
            for (credit, other) in [(row.credit, row.debit), (row.debit, row.credit)] {
                let Some((posted, kind)) = book.document_of(credit) else {
                    continue;
                };
                if kind.credits().is_none() {
                    continue;
                }
                let credits = read
                    .invoice(posted.invoice)?
                    .and_then(|invoice| invoice.credits);
                if credits.is_some()
                    && book
                        .posted
                        .get(&other)
                        .is_some_and(|other| Some(other.invoice) == credits)
                {
                    return Err(AppError::AllocationKept {
                        number: posted.number.clone(),
                    });
                }
            }
            if !rows.iter().any(|seen| seen.id == row.id) {
                rows.push(row);
            }
        }
        let Some(first) = rows.first() else {
            return Ok((
                CommandResult::Unallocated(Counted { count: 0 }),
                None,
                Vec::new(),
            ));
        };
        let name = read
            .party(first.party)?
            .map(|party| party.name)
            .unwrap_or_default();
        let ids: Vec<AllocationId> = rows.iter().map(|row| row.id).collect();
        let new = self.change(commands::ALLOCATION_RELEASE, &name);
        let committed = self.store.write(&new, |writer| {
            for id in &ids {
                writer.delete_allocation(*id)?;
            }
            Ok::<_, StoreError>(())
        })?;
        Ok((
            CommandResult::Unallocated(Counted {
                count: u32::try_from(ids.len()).unwrap_or(u32::MAX),
            }),
            committed.change_set,
            committed.tables,
        ))
    }

    /// What the "Record a payment" drawer starts from: the contact's items it can settle, with
    /// shares proposed for the money given, or for everything asked for, or, for a payment
    /// being changed, as it was recorded. A payment settles items in one receivable or payable
    /// account, so in one currency, and the others it could go through are named beside them.
    ///
    /// The money goes first to what is asked for, or else to what a payment being changed
    /// settled. One changed to another kind keeps its money, and nothing of what it settled.
    ///
    /// An amount, a rate or a write-off that cannot be taken is named as the proposal's problem,
    /// and the rest of it stands.
    pub fn payment_draft(&self, query: &PaymentDraftQuery) -> Result<PaymentDraftView, AppError> {
        let party = self.find_party(&query.contact)?;
        let kind = query.kind;
        let sign = kind.owed_sign();
        let read = self.store.read();
        let mut index = AccountIndex::load(read)?;
        // First, since the chart then holds it where it is still to be made.
        let usual = self
            .usual_owed_account(&mut index, &party, kind)
            .map(|(account, _)| account);
        let book = self.open_book()?;
        let today = self.local_today();
        let existing = match query.transaction.as_deref().map(str::trim) {
            Some(text) if !text.is_empty() => Some(self.stored_transaction(text.parse()?)?),
            _ => None,
        };
        let freed = existing.as_ref().map(|transaction| transaction.id);
        let recorded = match &existing {
            Some(existing) => Recorded::read(&index, &book, existing)?,
            None => None,
        };
        let line = match query.line.as_deref().map(str::trim) {
            Some(text) if !text.is_empty() => {
                let id: StatementLineId = text.parse()?;
                Some(
                    read.statement_line(id)?
                        .ok_or_else(|| AppError::LineNotFound { id: id.to_string() })?,
                )
            }
            _ => None,
        };
        let date = match query.date.as_deref().map(str::trim) {
            Some(text) if !text.is_empty() => parse_date(text)?,
            _ => line
                .as_ref()
                .map(|line| line.post_date)
                .or(existing.as_ref().map(|transaction| transaction.post_date))
                .unwrap_or(today),
        };
        let requested: Vec<TransactionId> = query
            .items
            .iter()
            .map(|text| text.trim().parse())
            .collect::<Result<_, _>>()?;

        // The money accounts, and the one proposed: asked for, the line's, the payment's own,
        // or the one last used, with this contact or on this side.
        let accounts: Vec<AccountRef> = index
            .in_order()
            .into_iter()
            .filter(|(row, _)| {
                !row.account.hidden && is_money_account(&index, &book, row.account.id)
            })
            .map(|(row, _)| index.account_ref(row.account.id))
            .collect::<Result<_, _>>()?;
        let still_open =
            |account: &AccountId| index.get(*account).is_some_and(|row| !row.account.hidden);
        let last_used = |with: Option<grev_domain::PartyId>| {
            book.parts
                .iter()
                .rev()
                .filter(|part| {
                    book.is_payment(part)
                        && book.side_of(part.account) == Some(kind.side())
                        && with.is_none_or(|with| part.party == Some(with))
                })
                .find_map(|part| part.money.filter(still_open))
        };
        let proposed_money = match query.account.as_deref().map(str::trim) {
            Some(text) if !text.is_empty() => Some(index.resolve(text)?.account.id),
            _ => line
                .as_ref()
                .map(|line| line.account)
                .or(recorded.as_ref().and_then(|recorded| recorded.part.money))
                .or_else(|| last_used(Some(party.id)))
                .or_else(|| last_used(None)),
        };
        let business = read.business()?;
        let discount_account = business.as_ref().and_then(|business| match kind.side() {
            InvoiceSide::Sales => business.discount_allowed_account,
            InvoiceSide::Purchases => business.discount_received_account,
        });
        let mut view = PaymentDraftView {
            contact: summary_of(&party),
            kind,
            date: date.to_string(),
            account: Self::account_ref_or_none(&index, proposed_money),
            accounts,
            amount: String::new(),
            worth: None,
            owed_account: None,
            makes: None,
            currency: None,
            owed_accounts: Vec::new(),
            items: Vec::new(),
            on_account: String::new(),
            number: line
                .as_ref()
                .and_then(|line| line.number.clone())
                .or_else(|| {
                    existing
                        .as_ref()
                        .and_then(|transaction| transaction.number.clone())
                })
                .unwrap_or_default(),
            description: existing.as_ref().map_or_else(
                || party.name.clone(),
                |transaction| transaction.description.clone(),
            ),
            write_off: String::new(),
            rate: None,
            discount_account: Self::account_ref_or_none(&index, discount_account),
            write_off_account: Self::account_ref_or_none(
                &index,
                write_off_account(recorded.as_ref(), business.as_ref()),
            ),
            problem: None,
        };
        if !kind.allows(&party) {
            view.problem = Some(
                AppError::PaymentContact {
                    name: party.name.clone(),
                    role: kind.role(),
                }
                .report(),
            );
            return Ok(view);
        }

        // The accounts it could go through, with how much of this contact's is open in each that
        // it could settle: what leans the other way from the payment. The one in the contact's
        // currency comes first, then the others in the chart's order.
        let open = book.open_for(freed);
        let settles = |part: &RolePart| {
            part.party == Some(party.id)
                && Some(part.txn) != freed
                && book.side_of(part.account) == Some(kind.side())
                && open.get(&(part.txn, part.account)).unwrap_or(0) * sign < 0
        };
        let mut items_in: HashMap<AccountId, u32> = HashMap::new();
        for part in book.parts.iter().filter(|part| settles(part)) {
            *items_in.entry(part.account).or_insert(0) += 1;
        }
        // An item asked for says which, where it is this contact's.
        let asked = requested
            .iter()
            .copied()
            .find(|txn| book.parts_of(*txn).any(|part| part.party == Some(party.id)));
        let named = named_owed_account(
            &index,
            &book,
            kind,
            query.owed_account.as_deref(),
            freed,
            asked,
        )?;
        let mut through: Vec<AccountId> = usual.iter().copied().collect();
        for (row, _) in index.in_order() {
            let account = row.account.id;
            if !through.contains(&account)
                && (items_in.contains_key(&account) || named == Some(account))
            {
                through.push(account);
            }
        }
        view.owed_accounts = through
            .iter()
            .map(|account| {
                Ok(PaymentOwed {
                    account: index.account_ref(*account)?,
                    items: items_in.get(account).copied().unwrap_or(0),
                })
            })
            .collect::<Result<_, AppError>>()?;
        // It starts with the one named, or else the first where something is open.
        let first = through
            .iter()
            .copied()
            .find(|account| items_in.contains_key(account));
        let owed_account = match named.or(first).map_or(usual, Ok) {
            Ok(account) => account,
            Err(error) => {
                view.problem = Some(error.report());
                return Ok(view);
            }
        };
        let owed_currency = index.commodity_of(owed_account)?.clone();
        let scale = owed_currency.scale;
        view.owed_account = Some(index.account_ref(owed_account)?);
        view.makes = (view.owed_account.clone()).filter(|_| index.is_planned(owed_account));
        view.currency = Some(CommodityView::from(&owed_currency));
        let money_currency = match proposed_money {
            Some(account) => index.commodity_of(account)?.clone(),
            None => owed_currency.clone(),
        };
        let exchange = self.exchange(
            &index,
            &money_currency,
            &owed_currency,
            date,
            query.rate.as_deref(),
            recorded.as_ref(),
        );
        view.rate = exchange
            .as_ref()
            .ok()
            .and_then(|exchange| exchange.rate)
            .map(|rate| rate.to_decimal(0, 10));

        // The items it can settle in that account, asked-for first, then the earliest due.
        let mut offered: Vec<Offered<'_>> = Vec::new();
        for part in book
            .parts
            .iter()
            .filter(|part| part.account == owed_account && settles(part))
        {
            let left = open.get(&(part.txn, part.account)).unwrap_or(0);
            let settleable = left.abs();
            let early = if kind.settles_owed() {
                self.early_discount_on(&book, part, settleable, date)?
            } else {
                None
            };
            offered.push(Offered {
                part,
                left,
                settleable,
                early,
                due: book.due_of(part).unwrap_or(part.date),
            });
        }
        let rank = |txn: TransactionId| {
            requested
                .iter()
                .position(|asked| *asked == txn)
                .unwrap_or(usize::MAX)
        };
        offered.sort_by(|a, b| {
            rank(a.part.txn)
                .cmp(&rank(b.part.txn))
                .then(a.due.cmp(&b.due))
                .then(a.part.date.cmp(&b.part.date))
                .then(a.part.txn.cmp(&b.part.txn))
        });

        // The money: as typed, the statement line's, or, for a payment being changed, as it
        // moved, the same figure in whichever currency its account is now.
        let mut problem: Option<AppError> = None;
        let brought = recorded
            .as_ref()
            .map(|recorded| {
                converted(
                    Price::ONE,
                    recorded.paid,
                    recorded.money.scale,
                    money_currency.scale,
                )
            })
            .transpose()?;
        let given: Result<Option<i64>, AppError> = match query.amount.as_deref().map(str::trim) {
            Some(text) if !text.is_empty() => Amount::parse_decimal(text, money_currency.scale)
                .map(|amount| Some(amount.minor()))
                .map_err(AppError::from),
            _ => Ok(line
                .as_ref()
                .map(|line| line.amount.minor() * -sign)
                .filter(|paid| *paid > 0)
                .or(brought)),
        };
        // While a payment being changed is of the same kind and the same money, through the same
        // account, it goes to what it settled, and what it wrote off stands. Moved to another
        // account, it brings its money there, and nothing of what it settled.
        let before = recorded
            .as_ref()
            .filter(|recorded| recorded.kind == kind && recorded.part.account == owed_account);
        let same = before.filter(|_| matches!(given, Ok(given) if given == brought));
        let wrote_off = same.map_or(0, Recorded::write_off);
        let write_off = match query.write_off.as_deref() {
            None => Ok(wrote_off),
            Some(text) => figure_or_nought(text, scale).and_then(|typed| {
                if typed < 0 && typed != wrote_off {
                    Err(AppError::PaymentAmount { why: "write_off" })
                } else {
                    Ok(typed)
                }
            }),
        }
        .unwrap_or_else(|error| {
            problem.get_or_insert(error);
            0
        });

        // What is asked for comes first, where any of it is in this account; or else what a
        // payment being changed settled.
        let asks = offered
            .iter()
            .any(|item| requested.contains(&item.part.txn));
        let (first, rest): (Vec<usize>, Vec<usize>) = (0..offered.len()).partition(|place| {
            let txn = offered[*place].part.txn;
            if asks {
                requested.contains(&txn)
            } else {
                before.is_some_and(|before| before.share_of(txn).is_some())
            }
        });

        // Where nothing says what money there is, it is what settles everything asked for in
        // full or, with nothing asked for, everything open.
        let in_full: Option<Vec<(i64, bool)>> = matches!(given, Ok(None)).then(|| {
            offered
                .iter()
                .map(|item| {
                    if !asks || requested.contains(&item.part.txn) {
                        (item.settleable, item.early.is_some())
                    } else {
                        (0, false)
                    }
                })
                .collect()
        });
        // The money, what it is worth, and what that settles with what is written off.
        let mut paid = None;
        let counted = given.and_then(|given| {
            paid = given;
            let exchange = exchange?;
            let money = match given {
                Some(money) => money,
                None => {
                    let owed: i64 = offered
                        .iter()
                        .zip(in_full.iter().flatten())
                        .map(|(item, (share, take))| match item.early {
                            Some(early) if *take => share - early.amount,
                            _ => *share,
                        })
                        .sum();
                    exchange.money_for((owed - write_off).max(0))?
                }
            };
            paid = Some(money);
            let worth = exchange.worth(money)?;
            Ok((worth, added([worth, write_off])?))
        });
        let counted = match counted {
            Ok(counted) => Some(counted),
            Err(error) => {
                problem.get_or_insert(error);
                None
            }
        };

        // The shares: all that was asked for; as recorded, while the money is worth as much, with
        // nothing asked for instead; or what its worth, with what is written off, then settles.
        let mut discounts: Vec<Option<i64>> = offered
            .iter()
            .map(|item| item.early.map(|early| early.amount))
            .collect();
        let shares: Vec<(i64, bool)> = match (in_full, counted, same) {
            (Some(shares), _, _) => shares,
            (None, None, _) => vec![(0, false); offered.len()],
            (None, Some((worth, settles)), Some(same)) if !asks => {
                if (worth, write_off) == (same.worth, wrote_off) {
                    let mut shares = Vec::with_capacity(offered.len());
                    for (item, discount) in offered.iter().zip(&mut discounts) {
                        let share = same.share_of(item.part.txn);
                        let taken = share.map_or(0, |share| share.discount);
                        if taken > 0 {
                            *discount = Some(taken);
                        }
                        shares.push((share.map_or(0, |share| share.amount), taken > 0));
                    }
                    shares
                } else {
                    propose(&offered, settles, &first, &[])
                }
            }
            (None, Some((_, settles)), _) => propose(&offered, settles, &first, &rest),
        };
        let mut taken = 0_i64;
        let mut shared = 0_i64;
        let viewing = Viewing {
            index: &index,
            names: HashMap::from([(party.id, party.name.clone())]),
        };
        for ((item, (share, take)), discount) in offered.iter().zip(&shares).zip(&discounts) {
            shared += share;
            if *take {
                taken += discount.unwrap_or(0);
            }
            view.items.push(PaymentDraftItem {
                item: item_view(&book, item.part, item.left, &viewing, date)?,
                settleable: money(item.settleable, scale),
                share: if *share > 0 {
                    money(*share, scale)
                } else {
                    String::new()
                },
                discount: discount
                    .map(|amount| money(amount, scale))
                    .unwrap_or_default(),
                discount_until: item.early.map(|early| early.until.to_string()),
                take_discount: *take && discount.is_some(),
            });
        }
        view.amount = paid
            .map(|paid| money(paid, money_currency.scale))
            .unwrap_or_default();
        view.worth = counted.map(|(worth, _)| money(worth, scale));
        view.on_account = counted
            .map(|(_, settles)| money(settles - (shared - taken), scale))
            .unwrap_or_default();
        view.write_off = if write_off == 0 {
            String::new()
        } else {
            money(write_off, scale)
        };
        if let Some(line) = &line
            && line.amount.minor() * -sign <= 0
        {
            problem.get_or_insert(AppError::PaymentLine {
                account: index.path_of(line.account).unwrap_or_default().to_owned(),
                amount: money(line.amount.minor(), money_currency.scale),
            });
        }
        view.problem = problem.map(|error| error.report());
        Ok(view)
    }
}
