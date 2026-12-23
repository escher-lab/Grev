//! Open items: every transaction's part in a receivable or payable account, and what is still
//! open on it once its allocations are counted. They are worked out from the book and kept
//! until it changes; after a change to some transactions, contacts' allocations or documents,
//! only those are read again, as the lots are.
//!
//! From them come a contact's page, the Payments tab, ageing, and what a register of a
//! receivable or payable account shows as still open.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use books_business::{AGE_BUCKETS, Aged, Item, ItemKey, Owed, Pairing, days_from, open_amounts};
use books_domain::{
    AccountId, Commodity, CommodityId, Date, InvoiceId, PartyId, Scale, TransactionId,
};
use books_store::{AllocationRow, PostedRow, Queries, RolePart};

use super::invoices::{Tally, kind_of, money, state_of, summary_of, window};
use crate::accounts::AccountIndex;
use crate::actions::parse_date;
use crate::api::{
    AgeBasis, AgeingGroup, AgeingQuery, AgeingRow, AgeingView, BusinessSort, CommodityView,
    ContactPageView, ContactRef, ContactTiles, InvoiceKind, InvoiceSide, InvoiceState,
    InvoiceSummary, OpenItemKind, OpenItemView, OpenItemsQuery, OpenItemsView, OverviewBusiness,
    PaymentKind, PaymentSummary, PaymentTiles, PaymentsQuery, PaymentsView, SettledView,
};
use crate::app::App;
use crate::error::AppError;

impl OpenItemKind {
    pub(crate) const fn code(self) -> &'static str {
        match self {
            OpenItemKind::Invoice => "invoice",
            OpenItemKind::CreditNote => "credit_note",
            OpenItemKind::Bill => "bill",
            OpenItemKind::SupplierCredit => "supplier_credit",
            OpenItemKind::Voucher => "voucher",
            OpenItemKind::Payment => "payment",
            OpenItemKind::Refund => "refund",
            OpenItemKind::Other => "other",
        }
    }

    /// What an item of this kind goes by in an English sentence, where nothing beside it tells
    /// it apart: a document by its number, and anything else by what it is, with its number or,
    /// where it has none, its day. `INV-2027-0012`, `payment 1042`, `the payment of 2027-01-10`.
    pub fn named(self, number: &str, date: &str) -> String {
        let what = match self {
            OpenItemKind::Invoice => "invoice",
            OpenItemKind::CreditNote => "credit note",
            OpenItemKind::Bill => "bill",
            OpenItemKind::SupplierCredit => "supplier's credit",
            OpenItemKind::Voucher => "expense voucher",
            OpenItemKind::Payment => "payment",
            OpenItemKind::Refund => "refund",
            OpenItemKind::Other => "entry",
        };
        match self {
            _ if number.is_empty() => format!("the {what} of {date}"),
            OpenItemKind::Payment | OpenItemKind::Refund | OpenItemKind::Other => {
                format!("{what} {number}")
            }
            _ => number.to_owned(),
        }
    }
}

/// How many things may have changed before open items are better worked out afresh than kept
/// up.
const MOST_CHANGED: u32 = 500;

/// Everything open items are worked out from, and what is open on each item now: every
/// contact's, or for one question about one contact, theirs alone (`App::open_book_of`).
pub(crate) struct OpenBook {
    /// Each receivable or payable account, with the sign that makes what it holds read the way
    /// it is owed: 1 for receivable, -1 for payable.
    signs: HashMap<AccountId, i64>,
    /// Every part, in the order the register lists them.
    pub(crate) parts: Vec<RolePart>,
    /// Where each item is among `parts`.
    places: HashMap<ItemKey, usize>,
    pub(crate) allocations: Vec<AllocationRow>,
    /// The documents that hold transactions, by transaction.
    pub(crate) posted: HashMap<TransactionId, PostedRow>,
    /// What is open on each item now, with the sign of what it put in its account.
    pub(crate) open: HashMap<ItemKey, i64>,
    /// The latest day any item is dated, after which nothing more becomes open or settled.
    latest: Option<Date>,
}

/// What the Overview says of the business.
pub(crate) struct AtAGlance {
    pub(crate) figures: OverviewBusiness,
    pub(crate) overdue_invoices: u32,
    pub(crate) bills_due: u32,
    pub(crate) sales_drafts: u32,
    pub(crate) purchase_drafts: u32,
    pub(crate) unallocated_payments: u32,
}

/// The open items as last worked out, and the change they were worked out after.
pub(crate) struct OpenItemsCache {
    change: i64,
    book: Arc<OpenBook>,
}

impl OpenBook {
    fn load(read: &Queries<'_>) -> Result<Self, AppError> {
        let posted = read
            .posted_documents()?
            .into_iter()
            .map(|row| (row.txn, row))
            .collect();
        Ok(Self::with(
            Self::signs_in(read)?,
            read.role_parts(None)?,
            read.allocations()?,
            posted,
        ))
    }

    /// One contact's open items alone: their parts, the documents that hold them and their
    /// allocations. It answers only what is asked of that contact's items.
    fn load_party(read: &Queries<'_>, party: PartyId) -> Result<Self, AppError> {
        let parts = read.role_parts_of_party(party)?;
        // A transaction's parts lie together, in the register's order.
        let mut txns: Vec<TransactionId> = parts.iter().map(|part| part.txn).collect();
        txns.dedup();
        let posted = read
            .posted_documents_of(&txns)?
            .into_iter()
            .map(|row| (row.txn, row))
            .collect();
        Ok(Self::with(
            Self::signs_in(read)?,
            parts,
            read.allocations_of_party(party)?,
            posted,
        ))
    }

    /// Each receivable or payable account, with the sign that makes what it holds read the way
    /// it is owed.
    fn signs_in(read: &Queries<'_>) -> Result<HashMap<AccountId, i64>, AppError> {
        let mut signs = HashMap::new();
        for id in read.accounts_with_role("receivable")? {
            signs.insert(id, 1);
        }
        for id in read.accounts_with_role("payable")? {
            signs.insert(id, -1);
        }
        Ok(signs)
    }

    fn with(
        signs: HashMap<AccountId, i64>,
        parts: Vec<RolePart>,
        allocations: Vec<AllocationRow>,
        posted: HashMap<TransactionId, PostedRow>,
    ) -> Self {
        let places = parts
            .iter()
            .enumerate()
            .map(|(place, part)| ((part.txn, part.account), place))
            .collect();
        let latest = parts.iter().map(|part| part.date).max();
        let mut book = OpenBook {
            signs,
            parts,
            places,
            allocations,
            posted,
            open: HashMap::new(),
            latest,
        };
        book.open = open_amounts(&book.items(), &book.pairings(), None);
        book
    }

    fn items(&self) -> Vec<Item> {
        self.parts
            .iter()
            .map(|part| Item {
                txn: part.txn,
                account: part.account,
                date: part.date,
                amount: part.quantity,
            })
            .collect()
    }

    fn pairings(&self) -> Vec<Pairing> {
        self.allocations
            .iter()
            .map(|allocation| Pairing {
                account: allocation.account,
                debit: allocation.debit,
                credit: allocation.credit,
                amount: allocation.amount,
            })
            .collect()
    }

    /// What is open on each item at the end of `on`, or now.
    pub(crate) fn open_at(&self, on: Option<Date>) -> Cow<'_, HashMap<ItemKey, i64>> {
        match on {
            Some(on) if self.latest.is_some_and(|latest| on < latest) => {
                Cow::Owned(open_amounts(&self.items(), &self.pairings(), Some(on)))
            }
            _ => Cow::Borrowed(&self.open),
        }
    }

    /// What is open now as a payment being changed sees it: as though its own allocations were
    /// not there.
    pub(crate) fn open_for(&self, freed: Option<TransactionId>) -> OpenFor<'_> {
        let mut deltas: HashMap<ItemKey, i64> = HashMap::new();
        if let Some(freed) = freed {
            for allocation in &self.allocations {
                if allocation.debit == freed || allocation.credit == freed {
                    *deltas
                        .entry((allocation.debit, allocation.account))
                        .or_insert(0) += allocation.amount;
                    *deltas
                        .entry((allocation.credit, allocation.account))
                        .or_insert(0) -= allocation.amount;
                }
            }
        }
        OpenFor { book: self, deltas }
    }

    /// Every receivable and payable account.
    pub(crate) fn owed_accounts(&self) -> impl Iterator<Item = AccountId> + '_ {
        self.signs.keys().copied()
    }

    /// Whether an account is receivable or payable.
    pub(crate) fn is_owed(&self, account: AccountId) -> bool {
        self.signs.contains_key(&account)
    }

    /// The sign that makes what an account holds read the way it is owed.
    pub(crate) fn sign(&self, account: AccountId) -> i64 {
        self.signs.get(&account).copied().unwrap_or(1)
    }

    /// The side an account is on, where it is receivable or payable.
    pub(crate) fn side_of(&self, account: AccountId) -> Option<InvoiceSide> {
        self.signs.get(&account).map(|sign| {
            if *sign > 0 {
                InvoiceSide::Sales
            } else {
                InvoiceSide::Purchases
            }
        })
    }

    /// An item's part.
    pub(crate) fn part(&self, key: &ItemKey) -> Option<&RolePart> {
        self.places.get(key).map(|place| &self.parts[*place])
    }

    /// A transaction's parts.
    pub(crate) fn parts_of(&self, txn: TransactionId) -> impl Iterator<Item = &RolePart> {
        self.parts.iter().filter(move |part| part.txn == txn)
    }

    /// The document that holds an item's transaction, with its kind.
    pub(crate) fn document_of(&self, txn: TransactionId) -> Option<(&PostedRow, InvoiceKind)> {
        let posted = self.posted.get(&txn)?;
        InvoiceKind::from_code(&posted.kind).map(|kind| (posted, kind))
    }

    pub(crate) fn kind_of(&self, part: &RolePart) -> OpenItemKind {
        if let Some((_, kind)) = self.document_of(part.txn) {
            return match kind {
                // A quote and a template post nothing, so never hold an item; were one to,
                // it would read as the invoice it stands for.
                InvoiceKind::Invoice | InvoiceKind::Quote | InvoiceKind::Template => {
                    OpenItemKind::Invoice
                }
                InvoiceKind::CreditNote => OpenItemKind::CreditNote,
                InvoiceKind::Bill => OpenItemKind::Bill,
                InvoiceKind::SupplierCredit => OpenItemKind::SupplierCredit,
                InvoiceKind::Voucher => OpenItemKind::Voucher,
            };
        }
        match part.money {
            Some(_) if self.sign(part.account) * part.quantity < 0 => OpenItemKind::Payment,
            Some(_) => OpenItemKind::Refund,
            None => OpenItemKind::Other,
        }
    }

    /// When an item falls due: a document that asks for money's due date, or its own date.
    pub(crate) fn due_of(&self, part: &RolePart) -> Option<Date> {
        let (posted, kind) = self.document_of(part.txn)?;
        kind.credits()
            .is_none()
            .then(|| posted.due.unwrap_or(part.date))
    }

    /// The document's number, or the transaction's own.
    pub(crate) fn number_of(&self, part: &RolePart) -> String {
        match self.posted.get(&part.txn) {
            Some(posted) => posted.number.clone(),
            None => part.number.clone().unwrap_or_default(),
        }
    }

    /// Whether an item is a payment or a refund: money moved through it, and no document holds
    /// it.
    pub(crate) fn is_payment(&self, part: &RolePart) -> bool {
        part.money.is_some() && !self.posted.contains_key(&part.txn)
    }

    /// What has been set against an item, through `allocations`: the other item of each, by
    /// its allocation, in `scale`.
    pub(crate) fn settled_views<'a>(
        &self,
        txn: TransactionId,
        allocations: impl IntoIterator<Item = &'a AllocationRow>,
        scale: Scale,
    ) -> Vec<SettledView> {
        let mut settled = Vec::new();
        for allocation in allocations {
            let other = if allocation.debit == txn {
                allocation.credit
            } else {
                allocation.debit
            };
            let Some(other_part) = self.part(&(other, allocation.account)) else {
                continue;
            };
            settled.push(SettledView {
                allocation: allocation.id.to_string(),
                transaction: other.to_string(),
                invoice: self
                    .posted
                    .get(&other)
                    .map(|posted| posted.invoice.to_string()),
                kind: self.kind_of(other_part),
                number: self.number_of(other_part),
                date: other_part.date.to_string(),
                amount: money(allocation.amount, scale),
            });
        }
        settled
    }
}

/// What is open on each item, as a payment being changed sees it.
pub(crate) struct OpenFor<'a> {
    book: &'a OpenBook,
    deltas: HashMap<ItemKey, i64>,
}

impl OpenFor<'_> {
    pub(crate) fn get(&self, key: &ItemKey) -> Option<i64> {
        self.book
            .open
            .get(key)
            .map(|open| open + self.deltas.get(key).copied().unwrap_or(0))
    }
}

/// A payment's kind, from the account it is in and what it put there.
pub(crate) fn payment_kind(side: InvoiceSide, owed: i64) -> PaymentKind {
    match (side, owed < 0) {
        (InvoiceSide::Sales, true) => PaymentKind::Received,
        (InvoiceSide::Sales, false) => PaymentKind::RefundToThem,
        (InvoiceSide::Purchases, true) => PaymentKind::Paid,
        (InvoiceSide::Purchases, false) => PaymentKind::RefundFromThem,
    }
}

/// What turning items into views needs.
pub(crate) struct Viewing<'a> {
    pub(crate) index: &'a AccountIndex,
    pub(crate) names: HashMap<PartyId, String>,
}

impl Viewing<'_> {
    pub(crate) fn name_of(&self, party: Option<PartyId>) -> String {
        party
            .and_then(|party| self.names.get(&party).cloned())
            .unwrap_or_default()
    }
}

/// Every contact's name, by id.
pub(crate) fn names_of(read: &Queries<'_>) -> Result<HashMap<PartyId, String>, AppError> {
    Ok(read
        .parties()?
        .into_iter()
        .map(|party| (party.id, party.name))
        .collect())
}

/// One item as a list shows it, with `open` still open on it, looked at on `on`.
pub(crate) fn item_view(
    book: &OpenBook,
    part: &RolePart,
    open: i64,
    viewing: &Viewing<'_>,
    on: Date,
) -> Result<OpenItemView, AppError> {
    let sign = book.sign(part.account);
    let currency = viewing.index.commodity_of(part.account)?;
    let due = book.due_of(part);
    let owed = sign * open;
    let late = due.map_or(0, |due| days_from(due, on));
    let overdue = owed > 0 && late > 0;
    Ok(OpenItemView {
        transaction: part.txn.to_string(),
        account: viewing.index.account_ref(part.account)?,
        contact: part.party.map(|party| party.to_string()),
        contact_name: viewing.name_of(part.party),
        kind: book.kind_of(part),
        invoice: book
            .posted
            .get(&part.txn)
            .map(|posted| posted.invoice.to_string()),
        number: book.number_of(part),
        description: part.description.clone(),
        date: part.date.to_string(),
        due_date: due.map(|due| due.to_string()),
        currency: CommodityView::from(currency),
        amount: money(sign * part.quantity, currency.scale),
        open: money(owed, currency.scale),
        overdue,
        days_overdue: if overdue {
            u32::try_from(late).unwrap_or(u32::MAX)
        } else {
            0
        },
        money: part
            .money
            .and_then(|account| viewing.index.account_ref(account).ok()),
    })
}

/// A payment, before it is written as text: what the Payments tab's figures are added from, and
/// its part, which its row is written from.
struct PaymentFigures<'a> {
    part: &'a RolePart,
    kind: PaymentKind,
    commodity: CommodityId,
    /// What it put through its account, as a positive figure.
    amount: i64,
    /// What of that is not yet set against anything, as a positive figure.
    unallocated: i64,
}

impl App {
    /// Every open item, worked out from the book and kept until it changes. After a change to
    /// some transactions, contacts or documents, only they are read again.
    pub(crate) fn open_book(&self) -> Result<Arc<OpenBook>, AppError> {
        let change = self.store.read().latest_change()?;
        let refreshed = match self.open_items.borrow().as_ref() {
            Some(cache) if cache.change == change => return Ok(Arc::clone(&cache.book)),
            Some(cache) => self.open_kept_up(cache)?,
            None => None,
        };
        let book = match refreshed {
            Some(book) => book,
            None => Arc::new(OpenBook::load(&self.store.read())?),
        };
        *self.open_items.borrow_mut() = Some(OpenItemsCache {
            change,
            book: Arc::clone(&book),
        });
        Ok(book)
    }

    /// The open items a question about one contact needs. Where everyone's are kept, those,
    /// brought up to date; otherwise that contact's alone, read for the question and not kept.
    /// A statement asked for as a large book opens, as the command line asks for one, then reads
    /// a few of its items rather than working out every one.
    pub(crate) fn open_book_of(&self, party: PartyId) -> Result<Arc<OpenBook>, AppError> {
        if self.open_items.borrow().is_some() {
            return self.open_book();
        }
        Ok(Arc::new(OpenBook::load_party(&self.store.read(), party)?))
    }

    /// The kept open items brought up to date by reading again only what changed since. `None`
    /// where an account or a commodity changed, or so much that working them out afresh is
    /// better.
    fn open_kept_up(&self, cache: &OpenItemsCache) -> Result<Option<Arc<OpenBook>>, AppError> {
        let read = self.store.read();
        let Some(subjects) = read.subjects_since(cache.change, MOST_CHANGED)? else {
            return Ok(None);
        };
        let mut txns: HashSet<TransactionId> = HashSet::new();
        let mut parties: HashSet<PartyId> = HashSet::new();
        let mut invoices: HashSet<InvoiceId> = HashSet::new();
        for subject in &subjects {
            let parsed = if let Some(id) = subject.strip_prefix("txn:") {
                id.parse().map(|id| {
                    txns.insert(id);
                })
            } else if let Some(id) = subject.strip_prefix("party:") {
                id.parse().map(|id| {
                    parties.insert(id);
                })
            } else if let Some(id) = subject.strip_prefix("invoice:") {
                id.parse().map(|id| {
                    invoices.insert(id);
                })
            } else if subject.starts_with("account:") || subject.starts_with("commodity:") {
                // A role, or what an account holds, may have changed.
                return Ok(None);
            } else {
                Ok(())
            };
            if parsed.is_err() {
                return Ok(None);
            }
        }
        let kept = &cache.book;
        if txns.is_empty() && parties.is_empty() && invoices.is_empty() {
            return Ok(Some(Arc::clone(kept)));
        }
        let parts = if txns.is_empty() {
            kept.parts.clone()
        } else {
            let ids: Vec<TransactionId> = txns.iter().copied().collect();
            let mut parts: Vec<RolePart> = kept
                .parts
                .iter()
                .filter(|part| !txns.contains(&part.txn))
                .cloned()
                .collect();
            parts.extend(read.role_parts(Some(&ids))?);
            parts.sort_by(|a, b| {
                a.date
                    .cmp(&b.date)
                    .then_with(|| a.entered_at.cmp(&b.entered_at))
                    .then_with(|| a.txn.cmp(&b.txn))
            });
            parts
        };
        let allocations = if parties.is_empty() {
            kept.allocations.clone()
        } else {
            let mut allocations: Vec<AllocationRow> = kept
                .allocations
                .iter()
                .filter(|allocation| !parties.contains(&allocation.party))
                .cloned()
                .collect();
            for party in &parties {
                allocations.extend(read.allocations_of_party(*party)?);
            }
            allocations
        };
        let mut posted = kept.posted.clone();
        if !invoices.is_empty() {
            posted.retain(|_, row| !invoices.contains(&row.invoice));
            for id in &invoices {
                if let Some(row) = read.invoice(*id)?
                    && row.state != InvoiceState::Draft.code()
                    && let Some(txn) = row.txn
                {
                    posted.insert(
                        txn,
                        PostedRow {
                            invoice: row.id,
                            txn,
                            kind: row.kind,
                            number: row.number,
                            due: row.due_date,
                            their_number: row.their_number,
                            terms: row.terms,
                        },
                    );
                }
            }
        }
        Ok(Some(Arc::new(OpenBook::with(
            kept.signs.clone(),
            parts,
            allocations,
            posted,
        ))))
    }

    /// The open items asked for: everyone's, one side's or one contact's, now or on a day.
    pub fn open_items_view(&self, query: &OpenItemsQuery) -> Result<OpenItemsView, AppError> {
        let read = self.store.read();
        let index = AccountIndex::load(read)?;
        let book = self.open_book()?;
        let on = match query.on.as_deref().map(str::trim) {
            Some(text) if !text.is_empty() => Some(parse_date(text)?),
            _ => None,
        };
        let contact = match query.contact.as_deref().map(str::trim) {
            Some(text) if !text.is_empty() => Some(self.find_party(text)?.id),
            _ => None,
        };
        let day = on.unwrap_or_else(|| self.local_today());
        let open = book.open_at(on);
        let viewing = Viewing {
            index: &index,
            names: names_of(&read)?,
        };
        let mut items = Vec::new();
        for part in &book.parts {
            if contact.is_some_and(|contact| part.party != Some(contact))
                || query
                    .side
                    .is_some_and(|side| book.side_of(part.account) != Some(side))
            {
                continue;
            }
            // Not yet posted on the day asked.
            let Some(left) = open.get(&(part.txn, part.account)).copied() else {
                continue;
            };
            if left == 0 && !query.settled {
                continue;
            }
            items.push(item_view(&book, part, left, &viewing, day)?);
        }
        if contact.is_none() {
            // By contact, each one's in the register's order; those with no contact last.
            items.sort_by_cached_key(|item| {
                (item.contact.is_none(), item.contact_name.to_lowercase())
            });
        }
        Ok(OpenItemsView {
            on: day.to_string(),
            items,
        })
    }

    /// What is open on one side on a day, by contact, in buckets of how long it has waited,
    /// with credits apart: one group for each currency, the book's own first.
    pub fn ageing_view(&self, query: &AgeingQuery) -> Result<AgeingView, AppError> {
        let read = self.store.read();
        let index = AccountIndex::load(read)?;
        let book = self.open_book()?;
        let base = self.book()?.base_currency;
        let on = match query.on.as_deref().map(str::trim) {
            Some(text) if !text.is_empty() => parse_date(text)?,
            _ => self.local_today(),
        };
        let basis = match query.basis {
            AgeBasis::Due => books_business::AgeBasis::Due,
            AgeBasis::Issued => books_business::AgeBasis::Issued,
        };
        let open = book.open_at(Some(on));
        let mut aged: HashMap<(CommodityId, Option<PartyId>), Aged> = HashMap::new();
        for part in &book.parts {
            if book.side_of(part.account) != Some(query.side) {
                continue;
            }
            let Some(left) = open.get(&(part.txn, part.account)).copied() else {
                continue;
            };
            if left == 0 {
                continue;
            }
            let commodity = index.commodity_of(part.account)?.id;
            aged.entry((commodity, part.party)).or_default().add(
                on,
                basis,
                &Owed {
                    date: part.date,
                    due: book.due_of(part),
                    amount: book.sign(part.account) * left,
                },
            );
        }
        let names = names_of(&read)?;
        let mut commodities: Vec<CommodityId> =
            aged.keys().map(|(commodity, _)| *commodity).collect();
        commodities.sort();
        commodities.dedup();
        let mut groups = Vec::with_capacity(commodities.len());
        for commodity in commodities {
            let currency = index.commodity(commodity)?.clone();
            let scale = currency.scale;
            let row = |contact: Option<PartyId>, name: String, figures: &Aged| AgeingRow {
                contact: contact.map(|contact| contact.to_string()),
                contact_name: name,
                buckets: figures
                    .buckets
                    .iter()
                    .map(|bucket| money(*bucket, scale))
                    .collect(),
                credit: money(figures.credit, scale),
                total: money(figures.total(), scale),
                oldest: figures.oldest.map(|oldest| oldest.to_string()),
            };
            let mut total = Aged::default();
            let mut rows: Vec<(bool, String, Aged, AgeingRow)> = Vec::new();
            for ((held, contact), figures) in &aged {
                if *held != commodity {
                    continue;
                }
                total.absorb(figures);
                let name = contact
                    .and_then(|contact| names.get(&contact).cloned())
                    .unwrap_or_default();
                rows.push((
                    contact.is_none(),
                    name.to_lowercase(),
                    *figures,
                    row(*contact, name, figures),
                ));
            }
            // Items with no contact last, whatever the order; then by name, by the largest
            // total, or by the longest waiting, each with the name after.
            rows.sort_by(|a, b| {
                let order = match query.sort {
                    BusinessSort::Name => std::cmp::Ordering::Equal,
                    BusinessSort::Total => b.2.total().cmp(&a.2.total()),
                    BusinessSort::Oldest => match (a.2.oldest, b.2.oldest) {
                        (Some(a), Some(b)) => a.cmp(&b),
                        (Some(_), None) => std::cmp::Ordering::Less,
                        (None, Some(_)) => std::cmp::Ordering::Greater,
                        (None, None) => std::cmp::Ordering::Equal,
                    },
                };
                a.0.cmp(&b.0).then(order).then_with(|| a.1.cmp(&b.1))
            });
            groups.push(AgeingGroup {
                currency: CommodityView::from(&currency),
                rows: rows.into_iter().map(|(_, _, _, row)| row).collect(),
                total: row(None, String::new(), &total),
            });
        }
        // The book's own currency first, the rest by code.
        groups.sort_by_cached_key(|group| {
            (
                group.currency.id != base.to_string(),
                group.currency.code.clone(),
            )
        });
        debug_assert!(
            groups
                .iter()
                .all(|group| group.total.buckets.len() == AGE_BUCKETS)
        );
        Ok(AgeingView {
            side: query.side,
            on: on.to_string(),
            basis: query.basis,
            sort: query.sort,
            groups,
        })
    }

    /// A contact, with what is open with them, their documents and their payments, and the
    /// figures the page leads with, in their own currency.
    pub fn contact_page_view(&self, reference: &ContactRef) -> Result<ContactPageView, AppError> {
        let party = self.find_party(&reference.id)?;
        let read = self.store.read();
        let index = AccountIndex::load(read)?;
        let book = self.open_book()?;
        let book_row = self.book()?;
        let currency = index
            .commodity(party.currency.unwrap_or(book_row.base_currency))?
            .clone();
        let scale = currency.scale;
        let today = self.local_today();
        let viewing = Viewing {
            index: &index,
            names: HashMap::from([(party.id, party.name.clone())]),
        };

        let (mut owes_you, mut you_owe) = (Tally::default(), Tally::default());
        let (mut overdue, mut credit) = (Tally::default(), Tally::default());
        let mut open_items = Vec::new();
        for part in book
            .parts
            .iter()
            .filter(|part| part.party == Some(party.id))
        {
            let left = book
                .open
                .get(&(part.txn, part.account))
                .copied()
                .unwrap_or(0);
            if left == 0 {
                continue;
            }
            let view = item_view(&book, part, left, &viewing, today)?;
            let owed = book.sign(part.account) * left;
            let in_theirs = index.commodity_of(part.account)?.id == currency.id;
            match book.side_of(part.account) {
                Some(InvoiceSide::Sales) => owes_you.add(owed, in_theirs),
                _ => you_owe.add(owed, in_theirs),
            }
            if owed < 0 {
                credit.add(-owed, in_theirs);
            }
            if view.overdue {
                overdue.add(owed, in_theirs);
            }
            open_items.push(view);
        }

        // Their documents, newest first, with what is open on each from the open items: below
        // nothing where that is owed the other way round.
        let year = book_row.year_start.year_of(today);
        let sent = read.sent_invoices()?;
        let (mut sales, mut purchases) = (Tally::default(), Tally::default());
        let mut documents = Vec::new();
        for invoice in read.invoices_of_party(party.id)? {
            let kind = kind_of(&invoice)?;
            // A template is listed with its schedule, not among the documents.
            if kind == InvoiceKind::Template {
                continue;
            }
            let state = state_of(&invoice)?;
            let open = match (state, invoice.txn, invoice.account) {
                (_, _, _) if !kind.posts() => 0,
                (InvoiceState::Draft, _, _) => invoice.total,
                (_, Some(txn), Some(account)) => {
                    kind.owed_sign() * book.open.get(&(txn, account)).copied().unwrap_or(0)
                }
                _ => 0,
            };
            let due = self.due_of(&invoice)?;
            // A quote is never owed, nor counted in sales: it expires after its date instead.
            let posts = kind.posts();
            let owed = kind.credits().is_none() && posts;
            let late = if posts {
                owed && state == InvoiceState::Issued && open > 0 && due < today
            } else {
                state == InvoiceState::Issued && invoice.due_date.is_some_and(|until| until < today)
            };
            let held = index.commodity(invoice.currency)?;
            if posts
                && state != InvoiceState::Draft
                && invoice.date >= year.from
                && invoice.date <= year.to
            {
                let total = kind.counts() * invoice.total;
                let in_theirs = invoice.currency == currency.id;
                match kind.side() {
                    InvoiceSide::Sales => sales.add(total, in_theirs),
                    InvoiceSide::Purchases => purchases.add(total, in_theirs),
                }
            }
            documents.push(InvoiceSummary {
                id: invoice.id.to_string(),
                kind,
                state,
                number: invoice.number.clone(),
                their_number: invoice.their_number.clone(),
                date: invoice.date.to_string(),
                due_date: if posts {
                    (owed && state != InvoiceState::Draft).then(|| due.to_string())
                } else {
                    invoice.due_date.map(|until| until.to_string())
                },
                contact: invoice.party.to_string(),
                contact_name: party.name.clone(),
                currency: CommodityView::from(held),
                total: money(invoice.total, held.scale),
                open: money(open, held.scale),
                overdue: late,
                sent: sent.contains(&invoice.id),
            });
        }

        let payments = payment_views(
            &book,
            &viewing,
            &payment_figures(&book, viewing.index, Some(party.id))?,
        )?;
        let text = |sum: i128| money(i64::try_from(sum).unwrap_or(i64::MAX), scale);
        Ok(ContactPageView {
            contact: summary_of(&party),
            currency: CommodityView::from(&currency),
            tiles: ContactTiles {
                owes_you: text(owes_you.amount),
                owes_you_other_currencies: owes_you.other_currencies,
                you_owe: text(you_owe.amount),
                you_owe_other_currencies: you_owe.other_currencies,
                overdue: text(overdue.amount),
                overdue_count: overdue.count,
                overdue_other_currencies: overdue.other_currencies,
                credit: text(credit.amount),
                credit_other_currencies: credit.other_currencies,
                sales_this_year: text(sales.amount),
                sales_other_currencies: sales.other_currencies,
                purchases_this_year: text(purchases.amount),
                purchases_other_currencies: purchases.other_currencies,
            },
            open_items,
            documents,
            payments,
        })
    }

    /// What the Overview says of the business on `today`: what is owed each way, in the book's
    /// currency, as the Sales and Purchases tabs count it, and how many things wait to be
    /// done, in any currency. Nothing where the book has no business.
    pub(crate) fn business_at_a_glance(
        &self,
        index: &AccountIndex,
        base: &Commodity,
        today: Date,
    ) -> Result<Option<AtAGlance>, AppError> {
        let read = self.store.read();
        if read.business()?.is_none() {
            return Ok(None);
        }
        let book = self.open_book()?;
        let soon = today
            .checked_add(jiff::Span::new().days(7))
            .unwrap_or(today);
        let (mut owed_to_you, mut overdue) = (0_i128, 0_i128);
        let (mut you_owe, mut you_owe_overdue, mut due_soon) = (0_i128, 0_i128, 0_i128);
        // Documents in other currencies, which the amounts leave out.
        let (mut owed_to_you_others, mut you_owe_others) = (0_u32, 0_u32);
        let (mut overdue_invoices, mut bills_due, mut unallocated_payments) = (0_u32, 0_u32, 0_u32);
        for part in &book.parts {
            let left = book
                .open
                .get(&(part.txn, part.account))
                .copied()
                .unwrap_or(0);
            if left == 0 {
                continue;
            }
            if book.is_payment(part) {
                unallocated_payments += 1;
                continue;
            }
            let Some((_, kind)) = book.document_of(part.txn) else {
                continue;
            };
            let owed = book.sign(part.account) * left;
            // When it falls due: a document that asks for money, with some still to come.
            let due = book.due_of(part).filter(|_| owed > 0);
            match kind {
                InvoiceKind::Invoice if due.is_some_and(|due| due < today) => {
                    overdue_invoices += 1;
                }
                InvoiceKind::Bill if due.is_some_and(|due| due <= soon) => bills_due += 1,
                _ => {}
            }
            if index.commodity_of(part.account)?.id != base.id {
                match kind.side() {
                    InvoiceSide::Sales => owed_to_you_others += 1,
                    InvoiceSide::Purchases => you_owe_others += 1,
                }
                continue;
            }
            let owed = i128::from(owed);
            match kind.side() {
                InvoiceSide::Sales => {
                    owed_to_you += owed;
                    if due.is_some_and(|due| due < today) {
                        overdue += owed;
                    }
                }
                InvoiceSide::Purchases => {
                    you_owe += owed;
                    if due.is_some_and(|due| due < today) {
                        you_owe_overdue += owed;
                    } else if due.is_some_and(|due| due <= soon) {
                        due_soon += owed;
                    }
                }
            }
        }
        // Each side's drafts, as its own tab lists them: a template is in neither.
        let drafts = |side: InvoiceSide| -> Result<u32, AppError> {
            let kinds: Vec<&str> = InvoiceKind::of_side(side)
                .iter()
                .map(|kind| kind.code())
                .collect();
            Ok(u32::try_from(read.draft_count(&kinds)?).unwrap_or(u32::MAX))
        };
        let text = |sum: i128| money(i64::try_from(sum).unwrap_or(i64::MAX), base.scale);
        Ok(Some(AtAGlance {
            figures: OverviewBusiness {
                owed_to_you: text(owed_to_you),
                owed_to_you_other_currencies: owed_to_you_others,
                overdue: text(overdue),
                you_owe: text(you_owe),
                you_owe_other_currencies: you_owe_others,
                you_owe_overdue: text(you_owe_overdue),
                due_soon: text(due_soon),
            },
            overdue_invoices,
            bills_due,
            sales_drafts: drafts(InvoiceSide::Sales)?,
            purchase_drafts: drafts(InvoiceSide::Purchases)?,
            unallocated_payments,
        }))
    }

    /// One window of the payments received and made, newest first, each with what it settled
    /// and what is left, and the figures the tab leads with, in the book's currency. Every
    /// payment is counted and looked through from the open items; only those in the window are
    /// written out.
    pub fn payments_view(&self, query: &PaymentsQuery) -> Result<PaymentsView, AppError> {
        let read = self.store.read();
        let index = AccountIndex::load(read)?;
        let book = self.open_book()?;
        let base = index.commodity(self.book()?.base_currency)?.clone();
        let contact = match query.contact.as_deref().map(str::trim) {
            Some(text) if !text.is_empty() => Some(self.find_party(text)?.id),
            _ => None,
        };
        let words: Vec<String> = query
            .search
            .split_whitespace()
            .map(str::to_lowercase)
            .collect();
        let viewing = Viewing {
            index: &index,
            names: names_of(&read)?,
        };
        let today = self.local_today();
        let month = (today.year(), today.month());
        let (mut received, mut paid) = (Tally::default(), Tally::default());
        let mut unallocated = Tally::default();
        let mut listed = Vec::new();
        for payment in payment_figures(&book, &index, contact)? {
            let in_base = payment.commodity == base.id;
            let part = payment.part;
            if (part.date.year(), part.date.month()) == month {
                match payment.kind {
                    PaymentKind::Received => received.add(payment.amount, in_base),
                    PaymentKind::Paid => paid.add(payment.amount, in_base),
                    PaymentKind::RefundToThem | PaymentKind::RefundFromThem => {}
                }
            }
            if payment.unallocated > 0 {
                unallocated.add(payment.unallocated, in_base);
            }
            // Counted; now, whether it is one of those asked for.
            if query.side.is_some_and(|side| side != payment.kind.side())
                || (query.unallocated && payment.unallocated == 0)
            {
                continue;
            }
            if !words.is_empty() {
                let haystack = format!(
                    "{} {} {}",
                    viewing.name_of(part.party),
                    part.number.as_deref().unwrap_or_default(),
                    part.description
                )
                .to_lowercase();
                if !words.iter().all(|word| haystack.contains(word.as_str())) {
                    continue;
                }
            }
            listed.push(payment);
        }
        let (start, end) = window(listed.len(), query.offset, query.limit);
        let text = |sum: i128| money(i64::try_from(sum).unwrap_or(i64::MAX), base.scale);
        Ok(PaymentsView {
            currency: CommodityView::from(&base),
            tiles: PaymentTiles {
                received_this_month: text(received.amount),
                received_other_currencies: received.other_currencies,
                paid_this_month: text(paid.amount),
                paid_other_currencies: paid.other_currencies,
                unallocated_count: unallocated.count,
                unallocated: text(unallocated.amount),
                unallocated_other_currencies: unallocated.other_currencies,
            },
            match_count: u32::try_from(listed.len()).unwrap_or(u32::MAX),
            offset: u32::try_from(start).unwrap_or(u32::MAX),
            payments: payment_views(&book, &viewing, &listed[start..end])?,
        })
    }
}

/// The payments of one contact or everyone's, newest first, with what each put through its
/// account and what of that is not yet set against anything.
fn payment_figures<'a>(
    book: &'a OpenBook,
    index: &AccountIndex,
    contact: Option<PartyId>,
) -> Result<Vec<PaymentFigures<'a>>, AppError> {
    let mut found = Vec::new();
    for part in book.parts.iter().rev() {
        if !book.is_payment(part) || contact.is_some_and(|contact| part.party != Some(contact)) {
            continue;
        }
        let Some(side) = book.side_of(part.account) else {
            continue;
        };
        let owed = book.sign(part.account) * part.quantity;
        found.push(PaymentFigures {
            part,
            kind: payment_kind(side, owed),
            commodity: index.commodity_of(part.account)?.id,
            amount: part.quantity.abs(),
            unallocated: book
                .open
                .get(&(part.txn, part.account))
                .copied()
                .unwrap_or(0)
                .abs(),
        });
    }
    Ok(found)
}

/// Payments as a list shows them, each with what it settled and what is left of it.
fn payment_views(
    book: &OpenBook,
    viewing: &Viewing<'_>,
    payments: &[PaymentFigures<'_>],
) -> Result<Vec<PaymentSummary>, AppError> {
    // What these payments settled, by payment, in the order the allocations were made: only
    // theirs, as a window of a long list needs no more.
    let theirs: HashSet<ItemKey> = payments
        .iter()
        .map(|payment| (payment.part.txn, payment.part.account))
        .collect();
    let mut by_item: HashMap<ItemKey, Vec<&AllocationRow>> = HashMap::new();
    for allocation in &book.allocations {
        for item in [
            (allocation.debit, allocation.account),
            (allocation.credit, allocation.account),
        ] {
            if theirs.contains(&item) {
                by_item.entry(item).or_default().push(allocation);
            }
        }
    }
    payments
        .iter()
        .map(|payment| {
            let part = payment.part;
            let currency = viewing.index.commodity_of(part.account)?;
            let scale = currency.scale;
            let settled = book.settled_views(
                part.txn,
                by_item
                    .get(&(part.txn, part.account))
                    .map(Vec::as_slice)
                    .unwrap_or_default()
                    .iter()
                    .copied(),
                scale,
            );
            Ok(PaymentSummary {
                transaction: part.txn.to_string(),
                kind: payment.kind,
                date: part.date.to_string(),
                contact: part.party.map(|party| party.to_string()),
                contact_name: viewing.name_of(part.party),
                number: part.number.clone().unwrap_or_default(),
                description: part.description.clone(),
                account: part
                    .money
                    .and_then(|account| viewing.index.account_ref(account).ok()),
                currency: CommodityView::from(currency),
                amount: money(payment.amount, scale),
                settled,
                unallocated: money(payment.unallocated, scale),
            })
        })
        .collect()
}
