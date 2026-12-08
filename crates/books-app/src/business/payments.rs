//! Payments received and made, refunds, and allocations: what settles what.
//!
//! A payment is one transaction between a money account and the contact's receivable or
//! payable account, with an allocation for each item it settles. What it does not settle stays
//! on account, as a credit, until it is allocated. An early-payment discount taken, or a small
//! difference written off, settles more than the money that moved. A discount taken lowers the
//! tax where the document's tax code says so, in the document's own proportions; each item's
//! discount is posted apart, with the item's number as its memo, so that changing the payment
//! later finds it again.

use std::collections::HashMap;

use books_business::{EarlyDiscount, early_discount, share_out};
use books_domain::{
    AccountId, AccountKind, AllocationId, Amount, Commodity, CommodityKind, Date, Price,
    ReconcileState, Rounding, Split, SplitId, StatementLineId, Transaction, TransactionId,
};
use books_store::{AllocationRow, LineState, PartyRow, RolePart, StoreError, TaxCodeRow, Writer};
use jiff::Timestamp;

use super::invoices::{money, summary_of};
use super::open_items::{OpenBook, Viewing, item_view, payment_kind};
use super::terms::terms_of;
use crate::accounts::AccountIndex;
use crate::actions::{guard_reconciled, parse_date, validate};
use crate::api::{
    AccountRef, Allocate, CommandResult, CommodityView, Counted, Created, EditPayment, InvoiceSide,
    PaymentDraftItem, PaymentDraftQuery, PaymentDraftView, PaymentKind, RecordPayment, Unallocate,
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
        && index
            .commodity(row.account.commodity)
            .is_ok_and(|commodity| commodity.kind == CommodityKind::Currency)
}

/// A figure as typed, in a currency's smallest units; nothing typed is nought.
fn figure_or_nought(text: &str, scale: books_domain::Scale) -> Result<i64, AppError> {
    let text = text.trim();
    if text.is_empty() {
        Ok(0)
    } else {
        Ok(Amount::parse_decimal(text, scale)?.minor())
    }
}

/// The shares proposed for `paid`, in the order the items are offered: one item it settles
/// exactly, with its discount or without, or else each in turn as far as the money goes, taking
/// a discount where the money settles the rest of an item.
fn propose(offered: &[Offered<'_>], paid: i64) -> Vec<(i64, bool)> {
    let mut shares = vec![(0, false); offered.len()];
    let exact = offered
        .iter()
        .position(|item| {
            item.early
                .is_some_and(|early| item.settleable - early.amount == paid)
        })
        .map(|place| (place, true))
        .or_else(|| {
            offered
                .iter()
                .position(|item| item.settleable == paid)
                .map(|place| (place, false))
        });
    if let Some((place, discount)) = exact {
        shares[place] = (offered[place].settleable, discount);
        return shares;
    }
    let mut left = paid;
    for (place, item) in offered.iter().enumerate() {
        if left <= 0 {
            break;
        }
        match item.early {
            Some(early) if left >= item.settleable - early.amount => {
                shares[place] = (item.settleable, true);
                left -= item.settleable - early.amount;
            }
            _ => {
                let share = item.settleable.min(left);
                shares[place] = (share, false);
                left -= share;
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
    /// is open, and its splits keep their ids, and their reconcile states, account by account.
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
        let index = AccountIndex::load(read)?;
        let book = self.open_book()?;
        let freed = existing.map(|transaction| transaction.id);
        let open = book.open_for(freed);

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

        // The receivable or payable account, whose currency is the transaction's.
        let first_item = request
            .shares
            .first()
            .map(|share| share.item.trim().parse::<TransactionId>())
            .transpose()?;
        let owed_account = self.owed_account_for(
            &index,
            &book,
            &party,
            kind,
            request.owed_account.as_deref(),
            freed,
            first_item,
        )?;
        let owed_currency = index.commodity_of(owed_account)?.clone();
        let scale = owed_currency.scale;

        // The money in that currency, at the rate typed or the price list's on the day.
        let paid_owed = if money_currency.id == owed_currency.id {
            paid
        } else {
            let price = self.payment_rate(
                &index,
                &money_currency,
                &owed_currency,
                date,
                request.rate.as_deref(),
            )?;
            price
                .value_of(
                    Amount::from_minor(paid),
                    money_currency.scale,
                    scale,
                    Rounding::HalfAwayFromZero,
                )?
                .minor()
        };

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
                    share.amount += amount;
                    share.discount += discount;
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
                return Err(AppError::PaymentExceeds {
                    number: book.number_of(part),
                    open: money(settleable, scale),
                });
            }
        }
        let discounts: i64 = shares.iter().map(|share| share.discount).sum();
        let write_off = figure_or_nought(&request.write_off, scale)?;
        if write_off < 0 {
            return Err(AppError::PaymentAmount { why: "write_off" });
        }
        let total = paid_owed + discounts + write_off;
        let settled: i64 = shares.iter().map(|share| share.amount).sum();
        if settled > total {
            return Err(AppError::PaymentShares {
                shared: money(settled, scale),
                paid: money(total, scale),
            });
        }

        // Where discounts and write-offs go.
        let business = read.business()?;
        let discount_account = if discounts > 0 {
            let account = business.as_ref().and_then(|business| match kind.side() {
                InvoiceSide::Sales => business.discount_allowed_account,
                InvoiceSide::Purchases => business.discount_received_account,
            });
            Some(account.ok_or(AppError::PaymentAccount {
                why: "discount",
                account: String::new(),
            })?)
        } else {
            None
        };
        let write_off_account = if write_off > 0 {
            Some(
                business
                    .as_ref()
                    .and_then(|business| business.write_off_account)
                    .ok_or(AppError::PaymentAccount {
                        why: "write_off",
                        account: String::new(),
                    })?,
            )
        } else {
            None
        };

        // The postings, in the transaction's currency: the money, what is owed, each item's
        // discount with the tax it lowers, and what is written off.
        let mut postings: Vec<(AccountId, i64, String)> = vec![
            (money_account, -sign * paid_owed, String::new()),
            (owed_account, sign * total, String::new()),
        ];
        if let Some(discount_account) = discount_account {
            let codes = read.tax_codes()?;
            for share in shares.iter().filter(|share| share.discount > 0) {
                let number = book
                    .part(&(share.txn, owed_account))
                    .map(|part| book.number_of(part))
                    .unwrap_or_default();
                for (account, amount) in
                    self.discount_parts(&book, share.txn, share.discount, discount_account, &codes)?
                {
                    postings.push((account, -sign * amount, number.clone()));
                }
            }
        }
        if let Some(account) = write_off_account {
            postings.push((account, -sign * write_off, String::new()));
        }

        // Each split in its account's own commodity; the money's as it moved.
        let line =
            self.payment_line(&index, request.line.as_deref(), money_account, -sign * paid)?;
        let mut unused: Vec<&Split> = existing
            .map(|transaction| transaction.splits.iter().collect())
            .unwrap_or_default();
        let mut splits = Vec::with_capacity(postings.len());
        for (place, (account, value, memo)) in postings.iter().enumerate() {
            if *value == 0 && place > 1 {
                continue;
            }
            let commodity = index.commodity_of(*account)?;
            let quantity = if place == 0 {
                -sign * paid
            } else if commodity.id == owed_currency.id {
                *value
            } else {
                self.convert_on(&index, *value, &owed_currency, commodity, date)?
            };
            let reused: Option<&Split> = unused
                .iter()
                .position(|split| split.account == *account)
                .map(|at| unused.remove(at));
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
                account: *account,
                value: Amount::from_minor(*value),
                quantity: Amount::from_minor(quantity),
                memo: memo.clone(),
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
        validate(&transaction, &index, &owed_currency)?;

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
            transaction,
            allocations,
            line,
        })
    }

    /// The receivable or payable account a payment goes through: the one given; the one the
    /// payment being changed, or the first item it settles, is in; or else the one in the
    /// contact's currency.
    #[allow(clippy::too_many_arguments)]
    fn owed_account_for(
        &self,
        index: &AccountIndex,
        book: &OpenBook,
        party: &PartyRow,
        kind: PaymentKind,
        given: Option<&str>,
        payment: Option<TransactionId>,
        item: Option<TransactionId>,
    ) -> Result<AccountId, AppError> {
        let side = kind.side();
        let fits = |account: AccountId| book.side_of(account) == Some(side);
        if let Some(text) = given.map(str::trim).filter(|text| !text.is_empty()) {
            let account = index.resolve(text)?.account.id;
            if !fits(account) {
                return Err(AppError::PaymentAccount {
                    why: "owed",
                    account: index.path_of(account).unwrap_or_default().to_owned(),
                });
            }
            return Ok(account);
        }
        for txn in [payment, item].into_iter().flatten() {
            if let Some(part) = book.parts_of(txn).find(|part| fits(part.account)) {
                return Ok(part.account);
            }
        }
        let currency = index.commodity(party.currency.unwrap_or(self.book()?.base_currency))?;
        let mut candidates: Vec<AccountId> = self
            .store
            .read()
            .accounts_with_role(kind.account_role())?
            .into_iter()
            .filter(|id| {
                index
                    .get(*id)
                    .is_some_and(|row| row.account.commodity == currency.id)
            })
            .collect();
        candidates.sort_by_cached_key(|id| index.path_of(*id).unwrap_or_default().to_owned());
        candidates
            .first()
            .copied()
            .ok_or_else(|| AppError::InvoiceAccount {
                role: kind.account_role(),
                currency: currency.code.clone(),
            })
    }

    /// What one unit of the money's currency is worth in the owed account's: typed, or the
    /// price list's on the day.
    fn payment_rate(
        &self,
        index: &AccountIndex,
        money: &Commodity,
        owed: &Commodity,
        date: Date,
        typed: Option<&str>,
    ) -> Result<Price, AppError> {
        match typed.map(str::trim) {
            Some(text) if !text.is_empty() => Ok(Price::parse_decimal(text)?),
            _ => self
                .rates(index, owed)?
                .rate(money.id, date)
                .map(|rate| rate.price)
                .ok_or_else(|| AppError::InvoiceRate {
                    from: money.code.clone(),
                    to: owed.code.clone(),
                    date: date.to_string(),
                }),
        }
    }

    /// `value` of `from`, in `to`'s smallest units, at the price list's rate on `date`.
    fn convert_on(
        &self,
        index: &AccountIndex,
        value: i64,
        from: &Commodity,
        to: &Commodity,
        date: Date,
    ) -> Result<i64, AppError> {
        let rate =
            self.rates(index, to)?
                .rate(from.id, date)
                .ok_or_else(|| AppError::InvoiceRate {
                    from: from.code.clone(),
                    to: to.code.clone(),
                    date: date.to_string(),
                })?;
        Ok(rate
            .price
            .value_of(
                Amount::from_minor(value),
                from.scale,
                to.scale,
                Rounding::HalfAwayFromZero,
            )?
            .minor())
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
        let shares = share_out(discount, &weights).ok_or(books_business::FiguresError::TooLarge)?;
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
                return Err(AppError::PaymentExceeds {
                    number: book.number_of(part),
                    open: money(settleable, scale),
                });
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
            return Err(AppError::PaymentExceeds {
                number: book.number_of(from_part),
                open: money(from_open.abs(), scale),
            });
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
    /// being changed, as it was recorded.
    pub fn payment_draft(&self, query: &PaymentDraftQuery) -> Result<PaymentDraftView, AppError> {
        let party = self.find_party(&query.contact)?;
        let read = self.store.read();
        let index = AccountIndex::load(read)?;
        let book = self.open_book()?;
        let today = self.local_today();
        let existing = match query.transaction.as_deref().map(str::trim) {
            Some(text) if !text.is_empty() => Some(self.stored_transaction(text.parse()?)?),
            _ => None,
        };
        let freed = existing.as_ref().map(|transaction| transaction.id);
        // A payment being changed keeps its kind.
        let recorded_part =
            freed.and_then(|id| book.parts_of(id).find(|part| book.is_payment(part)));
        let kind = match recorded_part.and_then(|part| {
            book.side_of(part.account)
                .map(|side| payment_kind(side, book.sign(part.account) * part.quantity))
        }) {
            Some(kind) => kind,
            None => query.kind,
        };
        let sign = kind.owed_sign();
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
        let last_used = |with: Option<books_domain::PartyId>| {
            book.parts
                .iter()
                .rev()
                .find(|part| {
                    book.is_payment(part)
                        && book.side_of(part.account) == Some(kind.side())
                        && with.is_none_or(|with| part.party == Some(with))
                })
                .and_then(|part| part.money)
        };
        let proposed_money = match query.account.as_deref().map(str::trim) {
            Some(text) if !text.is_empty() => Some(index.resolve(text)?.account.id),
            _ => line
                .as_ref()
                .map(|line| line.account)
                .or(recorded_part.and_then(|part| part.money))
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
            owed_account: None,
            currency: None,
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
                business
                    .as_ref()
                    .and_then(|business| business.write_off_account),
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
        let owed_account = match self.owed_account_for(
            &index,
            &book,
            &party,
            kind,
            None,
            freed,
            requested.first().copied(),
        ) {
            Ok(account) => account,
            Err(error) => {
                view.problem = Some(error.report());
                return Ok(view);
            }
        };
        let owed_currency = index.commodity_of(owed_account)?.clone();
        let scale = owed_currency.scale;
        view.owed_account = Some(index.account_ref(owed_account)?);
        view.currency = Some(CommodityView::from(&owed_currency));
        let money_currency = match proposed_money {
            Some(account) => index.commodity_of(account)?.clone(),
            None => owed_currency.clone(),
        };
        let rate = if money_currency.id == owed_currency.id {
            None
        } else {
            match self.payment_rate(&index, &money_currency, &owed_currency, date, None) {
                Ok(price) => Some(price),
                Err(error) => {
                    view.problem = Some(error.report());
                    None
                }
            }
        };
        view.rate = rate.map(|price| price.to_decimal(0, 10));
        // Between the money's currency and the owed account's.
        let to_owed = |minor: i64| -> Result<i64, AppError> {
            Ok(match rate {
                Some(price) => price
                    .value_of(
                        Amount::from_minor(minor),
                        money_currency.scale,
                        scale,
                        Rounding::HalfAwayFromZero,
                    )?
                    .minor(),
                None => minor,
            })
        };
        let to_money = |minor: i64| -> Result<i64, AppError> {
            Ok(match rate {
                Some(price) => price
                    .inverse()
                    .value_of(
                        Amount::from_minor(minor),
                        scale,
                        money_currency.scale,
                        Rounding::HalfAwayFromZero,
                    )?
                    .minor(),
                None => minor,
            })
        };

        // The items it can settle: those of this contact in the account that lean the other
        // way from the payment, asked-for first, then the earliest due.
        let open = book.open_for(freed);
        let mut offered: Vec<Offered<'_>> = Vec::new();
        for part in book.parts.iter().filter(|part| {
            part.party == Some(party.id) && part.account == owed_account && Some(part.txn) != freed
        }) {
            let left = open.get(&(part.txn, part.account)).unwrap_or(0);
            if left * sign >= 0 {
                continue;
            }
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

        // The shares: as recorded, for the money given, or for everything asked for.
        let given = match query.amount.as_deref().map(str::trim) {
            Some(text) if !text.is_empty() => {
                Some(Amount::parse_decimal(text, money_currency.scale)?.minor())
            }
            _ => line
                .as_ref()
                .map(|line| line.amount.minor() * -sign)
                .filter(|paid| *paid > 0),
        };
        let mut discounts: Vec<Option<i64>> = offered
            .iter()
            .map(|item| item.early.map(|early| early.amount))
            .collect();
        let (paid, paid_owed, shares, write_off) = match (&existing, recorded_part, given) {
            (Some(existing), Some(part), None) => {
                let recorded = self.recorded(&book, existing, part, &offered);
                for (place, (_, taken)) in recorded.shares.iter().enumerate() {
                    if *taken > 0 {
                        discounts[place] = Some(*taken);
                    }
                }
                let shares = recorded
                    .shares
                    .iter()
                    .map(|(share, taken)| (*share, *taken > 0))
                    .collect();
                (
                    recorded.paid,
                    recorded.paid_owed,
                    shares,
                    recorded.write_off,
                )
            }
            (_, _, Some(paid)) => {
                let paid_owed = to_owed(paid)?;
                (paid, paid_owed, propose(&offered, paid_owed), 0)
            }
            _ => {
                let shares: Vec<(i64, bool)> = offered
                    .iter()
                    .map(|item| {
                        if requested.is_empty() || requested.contains(&item.part.txn) {
                            (item.settleable, item.early.is_some())
                        } else {
                            (0, false)
                        }
                    })
                    .collect();
                let owed: i64 = offered
                    .iter()
                    .zip(&shares)
                    .map(|(item, (share, take))| {
                        share
                            - if *take {
                                item.early.map_or(0, |early| early.amount)
                            } else {
                                0
                            }
                    })
                    .sum();
                (to_money(owed)?, owed, shares, 0)
            }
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
        view.amount = money(paid, money_currency.scale);
        view.on_account = money(paid_owed + taken + write_off - shared, scale);
        view.write_off = if write_off == 0 {
            String::new()
        } else {
            money(write_off, scale)
        };
        if view.problem.is_none()
            && let Some(line) = &line
            && line.amount.minor() * -sign <= 0
        {
            view.problem = Some(
                AppError::PaymentLine {
                    account: index.path_of(line.account).unwrap_or_default().to_owned(),
                    amount: money(line.amount.minor(), money_currency.scale),
                }
                .report(),
            );
        }
        Ok(view)
    }

    /// A recorded payment as the drawer offers it again: the money that moved, each offered
    /// item's share and the discount taken on it, and what was written off. Each item's
    /// discount is the splits beside the money and the owed account that carry its number as
    /// their memo; anything else beside them was written off.
    fn recorded(
        &self,
        book: &OpenBook,
        existing: &Transaction,
        part: &RolePart,
        offered: &[Offered<'_>],
    ) -> Recorded {
        // The sign of what the payment put in the owed account.
        let payment_sign = if part.quantity < 0 { -1 } else { 1 };
        let money_account = part.money;
        let (paid, paid_owed) = existing
            .splits
            .iter()
            .filter(|split| Some(split.account) == money_account)
            .fold((0_i64, 0_i64), |(quantity, value), split| {
                (
                    quantity + split.quantity.minor(),
                    value + split.value.minor(),
                )
            });
        let mut shares: Vec<(i64, i64)> = vec![(0, 0); offered.len()];
        for allocation in &book.allocations {
            if allocation.account != part.account
                || (allocation.debit != existing.id && allocation.credit != existing.id)
            {
                continue;
            }
            let other = if allocation.debit == existing.id {
                allocation.credit
            } else {
                allocation.debit
            };
            if let Some(place) = offered.iter().position(|item| item.part.txn == other) {
                shares[place].0 += allocation.amount;
            }
        }
        let mut write_off = 0_i64;
        for split in &existing.splits {
            if Some(split.account) == money_account || split.account == part.account {
                continue;
            }
            // Beside the money, a split settles as much as it takes the other way.
            let settles = -payment_sign * split.value.minor();
            let discounted = offered
                .iter()
                .position(|item| !split.memo.is_empty() && book.number_of(item.part) == split.memo);
            match discounted {
                Some(place) if shares[place].0 > 0 => shares[place].1 += settles,
                _ => write_off += settles,
            }
        }
        Recorded {
            paid: paid.abs(),
            paid_owed: paid_owed.abs(),
            shares,
            write_off,
        }
    }
}

/// A recorded payment, as [`App::recorded`] finds it.
struct Recorded {
    /// The money that moved, in the money account's currency, and in the owed account's.
    paid: i64,
    paid_owed: i64,
    /// Each offered item's share, and the discount taken on it.
    shares: Vec<(i64, i64)>,
    write_off: i64,
}
