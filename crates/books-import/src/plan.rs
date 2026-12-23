//! Turning what a GnuCash file holds into this app's own records.
//!
//! The rules follow what GnuCash itself does when it loads a book, so that balances come
//! out as GnuCash shows them:
//!
//! - A transaction that does not balance gets a balancing split in an `Imbalance-<currency>`
//!   account, as GnuCash's scrub adds one.
//! - In an account that holds the transaction's currency, a split's quantity is set to its
//!   value, as GnuCash's scrub does.
//! - Amounts stay exact. A commodity is given as many decimal places as its amounts need,
//!   which is usually the number GnuCash uses for it.
//!
//! Anything that cannot be brought across is counted in the report, never dropped quietly.

mod business;

use std::collections::{BTreeMap, HashMap, HashSet};

use books_domain::commodity::known_currency;
use books_domain::recurrence::End;
use books_domain::{
    Account, AccountId, AccountKind, Amount, BudgetAmountId, BudgetId, BudgetLineId, BudgetPeriod,
    Commodity, CommodityId, CommodityKind, Date, Listing, LotChoiceId, MonthDay, Periods, Price,
    PriceId, PriceSource, ReconcileState, Recurrence, Repeat, Scale, ScheduleId, ScheduleSplitId,
    Split, SplitId, Transaction, TransactionId, Weekend,
};
use jiff::{Timestamp, ToSpan, ZonedDateTime};
use uuid::Uuid;

pub use self::business::{
    ContactRole, ExpectedOpen, PlannedAllocation, PlannedBusiness, PlannedContact, PlannedDetails,
    PlannedDocument, PlannedJob, PlannedLine, PlannedNumbering, PlannedPosting, PlannedSeries,
    PlannedTax, PlannedTaxCode, PlannedTaxRate, PlannedTerms,
};
use crate::error::ImportError;
use crate::gnucash::{
    CommodityRef, Format, GcAccount, GcBudget, GcLot, GcPrice, GcSchedule, GcTemplate,
    GcTemplateSplit, GcTransaction, GnuCashBook, NATURAL_BUDGET_SIGNS, Rational, decimal_places,
};

/// The most decimal places an amount can have.
const MAX_PLACES: u8 = Scale::MAX_PLACES;

/// Everything to write to make the new book, and what had to change on the way.
#[derive(Debug)]
pub struct ImportPlan {
    pub book_name: String,
    pub base_currency: CommodityId,
    pub commodities: Vec<Commodity>,
    /// Parents before children, each with its position among its siblings.
    pub accounts: Vec<(Account, i64)>,
    /// Each with when it was entered.
    pub transactions: Vec<(Transaction, Timestamp)>,
    /// The transactions GnuCash marked as closing entries.
    pub closing: Vec<TransactionId>,
    /// What each account's own balance must be once everything is written, debits
    /// positive. Checked after writing.
    pub expected_balances: HashMap<AccountId, i64>,
    /// GnuCash's scheduled transactions that Books can repeat.
    pub schedules: Vec<PlannedSchedule>,
    /// GnuCash's budgets that Books can plan by.
    pub budgets: Vec<PlannedBudget>,
    /// The price database: one price a day from each source for each commodity and currency.
    pub prices: Vec<PlannedPrice>,
    /// What some transactions are, as a trade's mark: each gain GnuCash posted on its own,
    /// joined to its sale.
    pub marks: Vec<PlannedMark>,
    /// The lots each sale took, from GnuCash's lots.
    pub lot_choices: Vec<PlannedLotChoice>,
    /// How accounts work out cost, and which receive gains.
    pub investing: Vec<PlannedInvesting>,
    /// Its customers, invoices and the rest of its business records.
    pub business: PlannedBusiness,
    pub report: ImportReport,
}

/// What a transaction is, as a trade's mark: its kind, and its details as JSON.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct PlannedMark {
    pub txn: TransactionId,
    pub kind: &'static str,
    pub details: String,
}

/// Shares a sale took from one lot, by the split that bought it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct PlannedLotChoice {
    pub id: LotChoiceId,
    pub txn: TransactionId,
    /// The sale's split of shares.
    pub split: SplitId,
    pub lot_split: SplitId,
    pub quantity: i64,
}

/// How an account works out cost, where it chooses its lots, and whether it receives gains.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct PlannedInvesting {
    pub account: AccountId,
    /// `chosen`, or `None` to take the book's.
    pub cost_basis: Option<&'static str>,
    /// `gains`, or nothing.
    pub role: &'static str,
}

/// A price from GnuCash's price database, as one of this book's.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct PlannedPrice {
    pub id: PriceId,
    pub commodity: CommodityId,
    pub currency: CommodityId,
    pub date: Date,
    pub price: Price,
    pub source: PriceSource,
}

/// A GnuCash budget as one of this app's budgets.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct PlannedBudget {
    pub id: BudgetId,
    pub name: String,
    pub notes: String,
    pub periods: Periods,
    pub lines: Vec<PlannedBudgetLine>,
}

/// What a budget plans for one account.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct PlannedBudgetLine {
    pub id: BudgetLineId,
    pub account: AccountId,
    /// By period. A period with nothing planned is left out.
    pub amounts: Vec<PlannedBudgetAmount>,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct PlannedBudgetAmount {
    pub id: BudgetAmountId,
    /// Counting from 0.
    pub period: u16,
    /// In the account's commodity, debits positive.
    pub amount: Amount,
}

/// A GnuCash scheduled transaction as one of this app's schedules.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct PlannedSchedule {
    pub id: ScheduleId,
    pub description: String,
    pub number: Option<String>,
    pub notes: String,
    pub currency: CommodityId,
    pub recurrence: Recurrence,
    /// How many of its dates GnuCash had already made.
    pub done: u32,
    /// Entered without asking.
    pub automatic: bool,
    pub days_ahead: u16,
    pub enabled: bool,
    pub splits: Vec<PlannedScheduleSplit>,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct PlannedScheduleSplit {
    pub id: ScheduleSplitId,
    pub account: AccountId,
    /// In the schedule's currency, debits positive.
    pub amount: Amount,
    pub memo: String,
}

/// What was brought across, and everything that was adjusted or left behind.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ImportReport {
    pub format: Format,
    pub commodities: u64,
    pub accounts: u64,
    pub transactions: u64,
    pub splits: u64,
    pub schedules: u64,
    pub budgets: u64,
    pub prices: u64,
    /// GnuCash's lots, brought across as the lots each sale chose.
    pub lots: u64,
    /// Customers, suppliers and employees.
    pub contacts: u64,
    /// Invoices, bills, vouchers and their credit notes, drafts included.
    pub invoices: u64,
    pub notes: Vec<ImportNote>,
}

/// One kind of adjustment or omission, with how often it happened.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ImportNote {
    /// A stable code such as `import.prices`, for the interface to put into words.
    pub code: &'static str,
    pub count: u64,
    /// Particulars in English: a few examples, or what was done.
    pub detail: String,
}

/// Plans an import. `new_id` mints ids for the records GnuCash gives none, and replaces
/// any GnuCash id that cannot be used; `now`, where the person is, stands in for an entry time
/// or a date the file lacks.
pub fn plan(
    book: &GnuCashBook,
    book_name: &str,
    now: &ZonedDateTime,
    new_id: &mut dyn FnMut() -> Uuid,
) -> Result<ImportPlan, ImportError> {
    let mut planner = Planner {
        notes: Notes::default(),
        ids: Ids {
            used: HashSet::new(),
            new_id,
            reissued: 0,
        },
        commodities: Vec::new(),
        commodity_index: HashMap::new(),
        drafts: Vec::new(),
        account_ids: HashMap::new(),
        imbalance_accounts: HashMap::new(),
        closing: Vec::new(),
        split_info: HashMap::new(),
        placed: HashMap::new(),
    };

    planner.plan_commodities(book);
    let prices = planner.plan_prices(book);
    let base = planner.base_currency(book)?;
    planner.plan_accounts(book, base);
    let (transactions, balances, splits) = planner.plan_transactions(book, now.timestamp())?;
    let schedules = planner.plan_schedules(book);
    let budgets = planner.plan_budgets(book);
    let investing = planner.plan_investing(book);
    planner.clear_busy_placeholders(&balances);
    let business = planner.plan_business(book, book_name, base, &transactions, now);
    planner.note_left_behind(book);

    let commodities = planner.finish_commodities()?;
    let base_currency = commodities[base].id;
    let accounts = planner.ordered_accounts();

    let report = ImportReport {
        format: book.format,
        commodities: commodities.len() as u64,
        accounts: accounts.len() as u64,
        transactions: transactions.len() as u64,
        splits,
        schedules: schedules.len() as u64,
        budgets: budgets.len() as u64,
        prices: prices.len() as u64,
        lots: investing.lots,
        contacts: business.contacts.len() as u64,
        invoices: business.documents.len() as u64,
        notes: planner.notes.finish(),
    };
    Ok(ImportPlan {
        book_name: book_name.to_owned(),
        base_currency,
        commodities,
        accounts,
        transactions,
        closing: std::mem::take(&mut planner.closing),
        expected_balances: balances,
        schedules,
        budgets,
        prices,
        marks: investing.marks,
        lot_choices: investing.choices,
        investing: investing.settings,
        business,
        report,
    })
}

/// Where one of GnuCash's splits went: its split and transaction here, its account, its shares
/// or amount, and when it happened, to put a lot's splits in order.
#[derive(Clone, Copy, Debug)]
struct SplitInfo {
    split: SplitId,
    txn: TransactionId,
    account: AccountId,
    quantity: i64,
    order: (Date, Timestamp, usize, usize),
}

/// What the investing part of a book plans.
struct Investing {
    marks: Vec<PlannedMark>,
    choices: Vec<PlannedLotChoice>,
    settings: Vec<PlannedInvesting>,
    /// The lots that held any split; an empty one brings nothing across.
    lots: u64,
}

struct CommodityDraft {
    reference: CommodityRef,
    kind: CommodityKind,
    name: String,
    /// The places GnuCash's fraction for it implies, where that is a power of ten or
    /// otherwise exact in decimals.
    fraction_places: Option<u8>,
    /// The places its amounts need.
    needed: u8,
    id: CommodityId,
    /// Another code it is known by, such as an ISIN.
    identifier: String,
    /// Whether GnuCash fetched its prices.
    fetch: bool,
}

impl CommodityDraft {
    fn places(&self) -> u8 {
        self.fraction_places.unwrap_or(0).max(self.needed)
    }
}

struct AccountDraft {
    account: Account,
    /// Siblings are listed by code where they have one, then by name.
    sort_key: (bool, String, String),
}

struct Planner<'a> {
    notes: Notes,
    ids: Ids<'a>,
    commodities: Vec<CommodityDraft>,
    commodity_index: HashMap<CommodityRef, usize>,
    drafts: Vec<AccountDraft>,
    /// GnuCash's account guids, to this book's ids, and the commodity each holds.
    account_ids: HashMap<String, (AccountId, usize)>,
    /// One `Imbalance-<currency>` account per currency, once one is needed.
    imbalance_accounts: HashMap<usize, AccountId>,
    /// The transactions GnuCash marked as closing entries.
    closing: Vec<TransactionId>,
    /// Where each of GnuCash's splits went, by its guid.
    split_info: HashMap<String, SplitInfo>,
    /// Which of the planned transactions each of GnuCash's became, by its guid.
    placed: HashMap<String, usize>,
}

impl Planner<'_> {
    // -----------------------------------------------------------------------------------
    // Commodities
    // -----------------------------------------------------------------------------------

    fn plan_commodities(&mut self, book: &GnuCashBook) {
        for commodity in &book.commodities {
            if commodity.reference.is_template() {
                continue;
            }
            let index = self.commodity(&commodity.reference);
            let draft = &mut self.commodities[index];
            if !commodity.name.trim().is_empty() {
                draft.name = commodity.name.trim().to_owned();
            }
            if draft.kind != CommodityKind::Currency {
                draft.identifier = tidy_text(&commodity.identifier, 64);
                draft.fetch = commodity.get_quotes;
            }
            if let Some(places) = commodity
                .fraction
                .and_then(|fraction| u64::try_from(fraction).ok())
                .and_then(decimal_places)
                .filter(|places| *places <= MAX_PLACES)
            {
                draft.fraction_places = Some(places);
            }
        }

        // The places each commodity's amounts need, so that none has to be rounded.
        let account_commodities: HashMap<&str, &CommodityRef> = book
            .accounts
            .iter()
            .filter_map(|account| Some((account.guid.as_str(), account.commodity.as_ref()?)))
            .collect();
        for transaction in &book.transactions {
            let Some(currency) = &transaction.currency else {
                continue;
            };
            let currency = self.commodity(currency);
            for split in &transaction.splits {
                if let Some(places) = split.value.and_then(|value| value.places()) {
                    self.need(currency, places);
                }
                if let (Some(reference), Some(places)) = (
                    account_commodities.get(split.account.as_str()),
                    split.quantity.and_then(|quantity| quantity.places()),
                ) {
                    let commodity = self.commodity(reference);
                    self.need(commodity, places);
                }
            }
        }
        self.need_for_templates(book);
    }

    /// The places template amounts need, in currencies the book already has.
    fn need_for_templates(&mut self, book: &GnuCashBook) {
        for template in &book.templates {
            let Some(currency) = template
                .currency
                .as_ref()
                .and_then(|currency| self.commodity_index.get(&currency.normalized()).copied())
            else {
                continue;
            };
            for split in &template.splits {
                for amount in [split.debit, split.credit].into_iter().flatten() {
                    if let Some(places) = amount.places() {
                        self.need(currency, places);
                    }
                }
            }
        }
    }

    fn need(&mut self, commodity: usize, places: u8) {
        if places <= MAX_PLACES {
            let draft = &mut self.commodities[commodity];
            draft.needed = draft.needed.max(places);
        }
    }

    /// The draft for a commodity, made when first seen. A currency the file only refers
    /// to takes its name and places from this app's own table.
    fn commodity(&mut self, reference: &CommodityRef) -> usize {
        let reference = &reference.normalized();
        if let Some(index) = self.commodity_index.get(reference) {
            return *index;
        }
        let known = reference
            .is_currency()
            .then(|| known_currency(&reference.code))
            .flatten();
        let draft = CommodityDraft {
            reference: reference.clone(),
            kind: if reference.is_currency() {
                CommodityKind::Currency
            } else {
                CommodityKind::Security
            },
            name: known.map_or_else(|| reference.code.clone(), |known| known.name.to_owned()),
            fraction_places: known.map(|known| known.places),
            needed: 0,
            id: CommodityId::from_uuid(self.ids.fresh()),
            identifier: String::new(),
            fetch: false,
        };
        self.commodities.push(draft);
        let index = self.commodities.len() - 1;
        self.commodity_index.insert(reference.clone(), index);
        index
    }

    /// The currency the new book is kept in: the one on GnuCash's root account, or else
    /// the currency most transactions use.
    ///
    /// Books converted from GnuCash's first versions can have transactions denominated in
    /// a stock, so only currencies count here.
    fn base_currency(&mut self, book: &GnuCashBook) -> Result<usize, ImportError> {
        let on_root = book
            .accounts
            .iter()
            .find(|account| account.account_type == "ROOT")
            .and_then(|root| root.commodity.clone())
            .filter(CommodityRef::is_currency);
        let mut uses: BTreeMap<CommodityRef, u64> = BTreeMap::new();
        for currency in book
            .transactions
            .iter()
            .filter_map(|transaction| transaction.currency.as_ref())
            .filter(|currency| currency.is_currency())
        {
            *uses.entry(currency.normalized()).or_default() += 1;
        }
        let most_used = uses
            .iter()
            .max_by_key(|(_, count)| **count)
            .map(|(currency, _)| currency.clone());
        let first_currency = self
            .commodities
            .iter()
            .find(|draft| draft.kind == CommodityKind::Currency)
            .map(|draft| draft.reference.clone());

        let chosen = on_root
            .or(most_used)
            .or(first_currency)
            .unwrap_or(CommodityRef {
                space: "CURRENCY".to_owned(),
                code: "USD".to_owned(),
            });
        if !chosen.is_currency() {
            return Err(ImportError::NoCurrency);
        }
        Ok(self.commodity(&chosen))
    }

    /// The finished commodities, with codes that are unique and usable.
    fn finish_commodities(&mut self) -> Result<Vec<Commodity>, ImportError> {
        // A code is unique among its kind on one exchange. A currency is listed on none.
        let mut taken: HashSet<(CommodityKind, String, String)> = HashSet::new();
        let mut finished = Vec::with_capacity(self.commodities.len());
        for draft in &self.commodities {
            let exchange = if draft.kind == CommodityKind::Currency {
                String::new()
            } else {
                tidy_text(&draft.reference.space, Commodity::MAX_EXCHANGE_LENGTH)
            };
            let mut code = tidy_code(&draft.reference.code);
            if code != draft.reference.code {
                self.notes
                    .add("import.commodity_renamed", &draft.reference.code);
            }
            if !taken.insert((draft.kind, exchange.clone(), code.clone())) {
                let mut candidate = tidy_code(&format!("{code}.{}", draft.reference.space));
                let mut counter = 2;
                while taken.contains(&(draft.kind, exchange.clone(), candidate.clone())) {
                    candidate = tidy_code(&format!("{code}.{counter}"));
                    counter += 1;
                }
                self.notes.add("import.commodity_renamed", &candidate);
                taken.insert((draft.kind, exchange.clone(), candidate.clone()));
                code = candidate;
            }
            let places = draft.places();
            if draft
                .fraction_places
                .is_some_and(|fraction| draft.needed > fraction)
            {
                self.notes.add(
                    "import.extra_precision",
                    &format!("{code}: {places} decimal places"),
                );
            }
            let scale =
                Scale::new(places).map_err(|error| ImportError::damaged(error.to_string()))?;
            let mut commodity =
                Commodity::new(draft.id, draft.kind, code, draft.name.clone(), scale)
                    .and_then(|commodity| commodity.listed_on(exchange))
                    .map_err(|error| ImportError::damaged(error.to_string()))?;
            commodity.listing = Listing {
                identifier: draft.identifier.clone(),
                fetch: draft.fetch,
                ..Listing::default()
            };
            finished.push(commodity);
        }
        Ok(finished)
    }

    // -----------------------------------------------------------------------------------
    // Prices
    // -----------------------------------------------------------------------------------

    /// The price database, one price a day from each source for each commodity and currency:
    /// where GnuCash kept several, the one it gives the latest moment. What a person typed
    /// in GnuCash's price editor stays typed; everything else GnuCash had, fetched or taken
    /// from a transaction, is kept as GnuCash's.
    fn plan_prices(&mut self, book: &GnuCashBook) -> Vec<PlannedPrice> {
        type Key = (usize, usize, Date, PriceSource);
        let mut kept: HashMap<Key, (Option<Timestamp>, usize)> = HashMap::new();
        let mut planned: Vec<PlannedPrice> = Vec::new();
        for gc in &book.prices {
            let Some((commodity, currency, date, price)) = self.price_parts(gc) else {
                let label = gc
                    .commodity
                    .as_ref()
                    .map_or("?", |found| found.code.as_str());
                self.notes.add("import.price_skipped", label);
                continue;
            };
            let source = match gc.source.as_str() {
                "user:price-editor" | "user:price" => PriceSource::Typed,
                _ => PriceSource::GnuCash,
            };
            let key = (commodity, currency, date, source);
            match kept.get(&key) {
                // An earlier moment of the same day gives way to a later one; for the same
                // moment, the one written later wins.
                Some((time, _)) if gc.time < *time => {}
                Some((_, at)) => {
                    let at = *at;
                    planned[at].price = price;
                    kept.insert(key, (gc.time, at));
                }
                None => {
                    planned.push(PlannedPrice {
                        id: PriceId::from_uuid(self.ids.for_guid(&gc.guid)),
                        commodity: self.commodities[commodity].id,
                        currency: self.commodities[currency].id,
                        date,
                        price,
                        source,
                    });
                    kept.insert(key, (gc.time, planned.len() - 1));
                }
            }
        }
        planned
    }

    /// What a GnuCash price is of and in, its day and its figure, or `None` if it cannot be
    /// one of this book's: a price of a commodity in itself or in something not a currency,
    /// with no day that can be read, or not above nought.
    fn price_parts(&mut self, gc: &GcPrice) -> Option<(usize, usize, Date, Price)> {
        let (commodity, currency) = (gc.commodity.as_ref()?, gc.currency.as_ref()?);
        if commodity.is_template() || !currency.is_currency() {
            return None;
        }
        let (commodity, currency) = (self.commodity(commodity), self.commodity(currency));
        let value = gc.value?;
        let price = Price::new(value.num, value.den).ok()?;
        (commodity != currency).then_some((commodity, currency, gc.date?, price))
    }

    // -----------------------------------------------------------------------------------
    // Accounts
    // -----------------------------------------------------------------------------------

    fn plan_accounts(&mut self, book: &GnuCashBook, base: usize) {
        let roots: HashSet<&str> = book
            .accounts
            .iter()
            .filter(|account| account.account_type == "ROOT")
            .map(|account| account.guid.as_str())
            .collect();
        let real: Vec<&GcAccount> = book
            .accounts
            .iter()
            .filter(|account| account.account_type != "ROOT")
            .collect();

        // Ids first, so that parents can be found in any order.
        for account in &real {
            let commodity = match &account.commodity {
                Some(reference) if !reference.is_template() => self.commodity(reference),
                _ => {
                    self.notes
                        .add("import.account_without_commodity", &account.name);
                    base
                }
            };
            let id = AccountId::from_uuid(self.ids.for_guid(&account.guid));
            self.account_ids
                .entry(account.guid.clone())
                .or_insert((id, commodity));
        }

        let kinds: HashMap<&str, AccountKind> = real
            .iter()
            .map(|account| (account.guid.as_str(), self.kind_of(account)))
            .collect();
        let mut names_taken: HashSet<(Option<AccountId>, String)> = HashSet::new();

        for account in &real {
            let Some((id, commodity)) = self.account_ids.get(&account.guid).copied() else {
                continue;
            };
            let parent = match account.parent.as_deref() {
                None => None,
                Some(parent) if roots.contains(parent) => None,
                Some(parent) => match self.account_ids.get(parent) {
                    Some((parent_id, _)) => Some(*parent_id),
                    None => {
                        self.notes.add("import.orphan_account", &account.name);
                        None
                    }
                },
            };
            let kind = kinds[account.guid.as_str()];
            if let Some(parent_kind) = account
                .parent
                .as_deref()
                .and_then(|parent| kinds.get(parent))
                && !kind.can_nest_under(*parent_kind)
            {
                self.notes.add("import.unusual_nesting", &account.name);
            }

            let name = self.unique_name(parent, &account.name, &mut names_taken);
            let code = account.code.trim().to_owned();
            self.drafts.push(AccountDraft {
                sort_key: (code.is_empty(), code.clone(), name.to_lowercase()),
                account: Account {
                    id,
                    parent,
                    name,
                    code: Some(code).filter(|code| !code.is_empty()),
                    kind,
                    commodity: self.commodities[commodity].id,
                    placeholder: account.placeholder,
                    hidden: account.hidden,
                    description: account.description.clone(),
                    notes: account.notes.clone(),
                },
            });
        }
    }

    fn kind_of(&mut self, account: &GcAccount) -> AccountKind {
        match account.account_type.as_str() {
            "BANK" | "CASH" | "ASSET" | "STOCK" | "MUTUAL" | "CURRENCY" | "RECEIVABLE"
            | "CHECKING" | "SAVINGS" | "MONEYMRKT" => AccountKind::Asset,
            "CREDIT" | "LIABILITY" | "PAYABLE" | "CREDITLINE" => AccountKind::Liability,
            "INCOME" => AccountKind::Income,
            "EXPENSE" => AccountKind::Expense,
            // Trading accounts hold the other side of currency and security trades, which
            // GnuCash reports with equity.
            "EQUITY" | "TRADING" => AccountKind::Equity,
            other => {
                self.notes.add("import.unknown_account_type", other);
                AccountKind::Asset
            }
        }
    }

    /// A name that the book will accept: no `:`, which separates names in a path, not
    /// empty, and not already used by a sibling.
    fn unique_name(
        &mut self,
        parent: Option<AccountId>,
        name: &str,
        taken: &mut HashSet<(Option<AccountId>, String)>,
    ) -> String {
        let mut tidy = name.replace(':', "-");
        if tidy.trim().is_empty() {
            tidy = "Unnamed".to_owned();
        }
        if tidy != name {
            self.notes.add("import.renamed_account", name);
        }
        let mut candidate = tidy.clone();
        let mut counter = 2;
        while !taken.insert((parent, candidate.clone())) {
            candidate = format!("{tidy} ({counter})");
            counter += 1;
        }
        if candidate != tidy {
            self.notes.add("import.renamed_account", &candidate);
        }
        candidate
    }

    /// An account to hold the difference in a transaction that does not balance: the
    /// file's own `Imbalance-<currency>` if it has one, or a new one.
    fn imbalance_account(&mut self, currency: usize) -> AccountId {
        if let Some(id) = self.imbalance_accounts.get(&currency) {
            return *id;
        }
        let commodity = self.commodities[currency].id;
        let name = format!("Imbalance-{}", self.commodities[currency].reference.code);
        let existing = self
            .drafts
            .iter()
            .find(|draft| {
                draft.account.parent.is_none()
                    && draft.account.name == name
                    && draft.account.commodity == commodity
            })
            .map(|draft| draft.account.id);
        let id = existing.unwrap_or_else(|| {
            let mut unique = name.clone();
            let mut counter = 2;
            while self
                .drafts
                .iter()
                .any(|draft| draft.account.parent.is_none() && draft.account.name == unique)
            {
                unique = format!("{name} ({counter})");
                counter += 1;
            }
            let id = AccountId::from_uuid(self.ids.fresh());
            self.drafts.push(AccountDraft {
                sort_key: (true, String::new(), unique.to_lowercase()),
                account: Account {
                    id,
                    parent: None,
                    name: unique,
                    code: None,
                    kind: AccountKind::Asset,
                    commodity,
                    placeholder: false,
                    hidden: false,
                    description:
                        "Holds the difference in imported transactions that did not balance"
                            .to_owned(),
                    notes: String::new(),
                },
            });
            id
        });
        self.imbalance_accounts.insert(currency, id);
        id
    }

    /// A placeholder cannot be posted to, but GnuCash lets a placeholder keep postings it
    /// had before it became one. Such an account is imported as an ordinary account.
    fn clear_busy_placeholders(&mut self, balances: &HashMap<AccountId, i64>) {
        let busy: HashSet<AccountId> = balances.keys().copied().collect();
        for draft in &mut self.drafts {
            if draft.account.placeholder && busy.contains(&draft.account.id) {
                draft.account.placeholder = false;
                self.notes
                    .add("import.placeholder_cleared", &draft.account.name);
            }
        }
    }

    /// The accounts, parents before children, siblings in order, each with its position.
    fn ordered_accounts(&mut self) -> Vec<(Account, i64)> {
        let mut children: HashMap<Option<AccountId>, Vec<usize>> = HashMap::new();
        for (index, draft) in self.drafts.iter().enumerate() {
            children
                .entry(draft.account.parent)
                .or_default()
                .push(index);
        }
        for siblings in children.values_mut() {
            siblings.sort_by(|a, b| self.drafts[*a].sort_key.cmp(&self.drafts[*b].sort_key));
        }

        let mut ordered = Vec::with_capacity(self.drafts.len());
        let mut pending: Vec<(usize, i64)> = children
            .get(&None)
            .map(|top| {
                top.iter()
                    .enumerate()
                    .rev()
                    .map(|(position, index)| (*index, position as i64))
                    .collect()
            })
            .unwrap_or_default();
        let mut placed: HashSet<usize> = HashSet::new();
        while let Some((index, position)) = pending.pop() {
            if !placed.insert(index) {
                continue;
            }
            let id = self.drafts[index].account.id;
            ordered.push((self.drafts[index].account.clone(), position));
            if let Some(kids) = children.get(&Some(id)) {
                pending.extend(
                    kids.iter()
                        .enumerate()
                        .rev()
                        .map(|(position, index)| (*index, position as i64)),
                );
            }
        }
        // An account caught in a loop of parents is never reached from the top. It is
        // brought in at the top level rather than lost.
        for (index, draft) in self.drafts.iter().enumerate() {
            if !placed.contains(&index) {
                let mut account = draft.account.clone();
                account.parent = None;
                self.notes.add("import.orphan_account", &account.name);
                ordered.push((account, 0));
            }
        }
        ordered
    }

    // -----------------------------------------------------------------------------------
    // Transactions
    // -----------------------------------------------------------------------------------

    #[allow(clippy::type_complexity)]
    fn plan_transactions(
        &mut self,
        book: &GnuCashBook,
        now: Timestamp,
    ) -> Result<(Vec<(Transaction, Timestamp)>, HashMap<AccountId, i64>, u64), ImportError> {
        let mut transactions = Vec::with_capacity(book.transactions.len());
        let mut balances: HashMap<AccountId, i64> = HashMap::new();
        let mut split_count = 0_u64;

        for (at, source) in book.transactions.iter().enumerate() {
            let Some(transaction) = self.plan_transaction(source, now)? else {
                continue;
            };
            let entered = source.entered.unwrap_or(now);
            for (position, (from, split)) in
                source.splits.iter().zip(&transaction.splits).enumerate()
            {
                self.split_info.insert(
                    from.guid.clone(),
                    SplitInfo {
                        split: split.id,
                        txn: transaction.id,
                        account: split.account,
                        quantity: split.quantity.minor(),
                        order: (transaction.post_date, entered, at, position),
                    },
                );
            }
            for split in &transaction.splits {
                let balance = balances.entry(split.account).or_default();
                *balance = balance.checked_add(split.quantity.minor()).ok_or_else(|| {
                    ImportError::damaged("an account's balance is too large to hold")
                })?;
            }
            split_count += transaction.splits.len() as u64;
            if source.voided {
                self.notes.add("import.voided", &source.description);
            }
            if source.closing {
                self.notes.add("import.closing", &source.description);
                self.closing.push(transaction.id);
            }
            self.placed.insert(source.guid.clone(), transactions.len());
            transactions.push((transaction, entered));
        }
        Ok((transactions, balances, split_count))
    }

    /// One transaction, or `None` if it cannot be brought across, in which case the
    /// reason is noted.
    fn plan_transaction(
        &mut self,
        source: &GcTransaction,
        now: Timestamp,
    ) -> Result<Option<Transaction>, ImportError> {
        let _ = now;
        let label = if source.description.trim().is_empty() {
            source.guid.clone()
        } else {
            source.description.clone()
        };
        let Some(currency_ref) = &source.currency else {
            self.notes.add("import.missing_currency", &label);
            return Ok(None);
        };
        let currency = self.commodity(currency_ref);
        let currency_places = self.commodities[currency].places();
        let Some(post_date) = source.posted else {
            self.notes.add("import.bad_date", &label);
            return Ok(None);
        };

        let mut splits = Vec::with_capacity(source.splits.len() + 1);
        let mut total = 0_i128;
        for split in &source.splits {
            let Some((account, commodity)) = self.account_ids.get(&split.account).copied() else {
                self.notes.add("import.unknown_account", &label);
                return Ok(None);
            };
            let places = self.commodities[commodity].places();
            let (Some(value), Some(mut quantity)) = (
                split
                    .value
                    .and_then(|value| value.to_minor(currency_places)),
                split
                    .quantity
                    .and_then(|quantity| quantity.to_minor(places)),
            ) else {
                self.notes.add("import.inexact_amount", &label);
                return Ok(None);
            };
            if commodity == currency && quantity != value {
                self.notes.add("import.quantity_aligned", &label);
                quantity = value;
            }
            if commodity != currency && value.signum() * quantity.signum() < 0 {
                self.notes.add("import.opposite_signs", &label);
                return Ok(None);
            }
            total += i128::from(value);
            splits.push(Split {
                id: SplitId::from_uuid(self.ids.for_guid(&split.guid)),
                account,
                value: Amount::from_minor(value),
                quantity: Amount::from_minor(quantity),
                memo: split.memo.clone(),
                action: split.action.clone(),
                reconcile: match split.state {
                    'c' => ReconcileState::Cleared,
                    'y' | 'f' => ReconcileState::Reconciled,
                    _ => ReconcileState::Unreconciled,
                },
            });
        }
        if splits.is_empty() {
            self.notes.add("import.no_splits", &label);
            return Ok(None);
        }
        if total != 0 {
            let Ok(difference) = i64::try_from(-total) else {
                self.notes.add("import.inexact_amount", &label);
                return Ok(None);
            };
            let account = self.imbalance_account(currency);
            self.notes.add("import.imbalance", &label);
            splits.push(Split {
                id: SplitId::from_uuid(self.ids.fresh()),
                account,
                value: Amount::from_minor(difference),
                quantity: Amount::from_minor(difference),
                memo: String::new(),
                action: String::new(),
                reconcile: ReconcileState::Unreconciled,
            });
        }

        Ok(Some(Transaction {
            id: TransactionId::from_uuid(self.ids.for_guid(&source.guid)),
            post_date,
            currency: self.commodities[currency].id,
            description: source.description.clone(),
            number: Some(source.number.trim().to_owned()).filter(|number| !number.is_empty()),
            notes: source.notes.clone(),
            splits,
        }))
    }

    // -----------------------------------------------------------------------------------
    // Scheduled transactions
    // -----------------------------------------------------------------------------------

    /// Every scheduled transaction Books can repeat. Each it cannot is noted with why.
    fn plan_schedules(&mut self, book: &GnuCashBook) -> Vec<PlannedSchedule> {
        let mut planned = Vec::new();
        let mut left: Vec<String> = Vec::new();
        for schedule in &book.schedules {
            match self.plan_schedule(book, schedule) {
                Ok(found) => planned.push(found),
                Err(reason) => {
                    let name = Some(schedule.name.trim())
                        .filter(|name| !name.is_empty())
                        .unwrap_or(schedule.guid.as_str());
                    left.push(format!("{name}: {reason}"));
                }
            }
        }
        if !left.is_empty() {
            self.notes
                .count_with("import.scheduled", left.len() as u64, left.join("; "));
        }
        // Templates that belong to no scheduled transaction at all.
        let orphans = book
            .templates
            .iter()
            .filter(|template| {
                !book
                    .schedules
                    .iter()
                    .any(|schedule| owns(schedule, template))
            })
            .count();
        self.notes.count("import.templates", orphans as u64);
        planned
    }

    fn plan_schedule(
        &mut self,
        book: &GnuCashBook,
        source: &GcSchedule,
    ) -> Result<PlannedSchedule, &'static str> {
        const PATTERN: &str =
            "it repeats in a way Books cannot yet, such as on the second Tuesday of each month";
        let [recurrence] = source.recurrences.as_slice() else {
            return Err(if source.recurrences.is_empty() {
                "it has no pattern to repeat"
            } else {
                "it repeats in several ways at once, as twice a month does"
            });
        };
        let interval = u16::try_from(recurrence.multiplier)
            .ok()
            .filter(|interval| *interval >= 1)
            .ok_or(PATTERN)?;
        let start = recurrence
            .start
            .or(source.start)
            .ok_or("it has no first date")?;
        let repeat = match recurrence.period.as_str() {
            "once" => Repeat::Once,
            "day" => Repeat::Days { interval },
            "week" => Repeat::Weeks { interval },
            "month" => Repeat::Months {
                interval,
                day: MonthDay::Day(start.day().unsigned_abs()),
            },
            "end of month" => Repeat::Months {
                interval,
                day: MonthDay::Last,
            },
            "year" => Repeat::Years { interval },
            _ => return Err(PATTERN),
        };
        let weekend = match recurrence.weekend.as_str() {
            "back" => Weekend::Before,
            "forward" => Weekend::After,
            _ => Weekend::Keep,
        };
        let end = match (source.occurrences, source.end) {
            (Some(count), _) => End::After(u32::try_from(count).map_err(|_| PATTERN)?),
            (None, Some(date)) => End::On(date),
            (None, None) => End::Never,
        };
        let pattern = Recurrence::new(start, repeat, weekend, end).map_err(|_| PATTERN)?;

        // How far GnuCash had got: every date up to the last it made is done, and so is any
        // before the scheduled transaction's own first date.
        let mut done = source.last.map_or(0, |last| pattern.count_through(last));
        if let Some(before) = source
            .start
            .filter(|begin| *begin > start)
            .and_then(|begin| begin.checked_sub(1.day()).ok())
        {
            done = done.max(pattern.count_through(before));
        }
        if let (Some(count), Some(remaining)) = (source.occurrences, source.remaining)
            && let Ok(made) = u32::try_from(count - remaining)
        {
            done = done.max(made);
        }

        let templates: Vec<&GcTemplate> = book
            .templates
            .iter()
            .filter(|template| owns(source, template))
            .collect();
        let [template] = templates.as_slice() else {
            return Err(if templates.is_empty() {
                "it has no transaction to repeat"
            } else {
                "it makes several transactions at once"
            });
        };
        let currency = template
            .currency
            .as_ref()
            .and_then(|currency| self.commodity_index.get(&currency.normalized()).copied())
            .ok_or("its currency is not one the book has")?;
        let places = self.commodities[currency].places();

        let mut splits = Vec::with_capacity(template.splits.len());
        let mut total = 0_i128;
        for split in &template.splits {
            let guid = split.account.as_deref().ok_or("a split names no account")?;
            let (account, commodity) = self
                .account_ids
                .get(guid)
                .copied()
                .ok_or("a split's account is not in the book")?;
            if commodity != currency {
                return Err("a split's account holds another currency");
            }
            let minor = template_amount(split)?
                .to_minor(places)
                .ok_or("an amount is finer than its currency allows")?;
            total += i128::from(minor);
            splits.push(PlannedScheduleSplit {
                id: ScheduleSplitId::from_uuid(self.ids.for_guid(&split.guid)),
                account,
                amount: Amount::from_minor(minor),
                memo: split.memo.trim().to_owned(),
            });
        }
        if splits.len() < 2 {
            return Err("it has fewer than two splits");
        }
        if total != 0 {
            return Err("its splits do not balance");
        }

        // The transaction's own wording is what each date is entered as.
        let description = Some(template.description.trim())
            .filter(|description| !description.is_empty())
            .unwrap_or(source.name.trim())
            .to_owned();
        Ok(PlannedSchedule {
            id: ScheduleId::from_uuid(self.ids.for_guid(&source.guid)),
            description,
            number: Some(template.number.trim().to_owned()).filter(|number| !number.is_empty()),
            notes: template.notes.clone(),
            currency: self.commodities[currency].id,
            recurrence: pattern,
            done,
            automatic: source.auto_create,
            days_ahead: u16::try_from(source.advance_days.clamp(0, 366)).unwrap_or(0),
            enabled: source.enabled,
            splits,
        })
    }

    // -----------------------------------------------------------------------------------
    // Budgets
    // -----------------------------------------------------------------------------------

    /// Every budget Books can plan by. Each it cannot is noted with why.
    fn plan_budgets(&mut self, book: &GnuCashBook) -> Vec<PlannedBudget> {
        let natural = book
            .features
            .iter()
            .any(|feature| feature == NATURAL_BUDGET_SIGNS);
        let kinds: HashMap<AccountId, AccountKind> = self
            .drafts
            .iter()
            .map(|draft| (draft.account.id, draft.account.kind))
            .collect();
        let mut planned = Vec::new();
        let mut left: Vec<String> = Vec::new();
        let mut turned = 0_u64;
        for budget in &book.budgets {
            match self.plan_budget(budget, natural, &kinds) {
                Ok((found, reversed)) => {
                    if reversed {
                        turned += 1;
                    }
                    planned.push(found);
                }
                Err(reason) => {
                    let name = Some(budget.name.trim())
                        .filter(|name| !name.is_empty())
                        .unwrap_or(budget.guid.as_str());
                    left.push(format!("{name}: {reason}"));
                }
            }
        }
        if !left.is_empty() {
            self.notes
                .count_with("import.budgets", left.len() as u64, left.join("; "));
        }
        self.notes.count("import.budget_signs", turned);
        planned
    }

    /// One budget, and whether any of its amounts had their sign turned, as one saved before
    /// GnuCash kept the ledger's signs.
    fn plan_budget(
        &mut self,
        source: &GcBudget,
        natural: bool,
        kinds: &HashMap<AccountId, AccountKind>,
    ) -> Result<(PlannedBudget, bool), &'static str> {
        const PERIODS: &str = "its periods are not months, quarters or years from the first of a month, which Books cannot plan by yet";
        let recurrence = source
            .recurrence
            .as_ref()
            .ok_or("it does not say how long its periods are")?;
        let start = recurrence.start.ok_or("its periods have no first date")?;
        let period = match (recurrence.period.as_str(), recurrence.multiplier) {
            ("month", 1) => BudgetPeriod::Month,
            ("month", 3) => BudgetPeriod::Quarter,
            ("month", 12) | ("year", 1) => BudgetPeriod::Year,
            _ => return Err(PERIODS),
        };
        if start.day() != 1 {
            return Err(PERIODS);
        }
        let count = u32::try_from(source.periods)
            .ok()
            .filter(|count| *count > 0)
            .ok_or("it has no periods")?;
        let periods = Periods::new(start, period, count)
            .map_err(|_| "it has more periods than the 240 Books can plan for")?;

        // What it plans, by account in the order the file lists them, debits positive.
        let mut lines: Vec<(AccountId, Vec<(u16, i64)>)> = Vec::new();
        let mut reversed = false;
        for amount in &source.amounts {
            let (Some(&(account, commodity)), Ok(number)) = (
                self.account_ids.get(&amount.account),
                u16::try_from(amount.period),
            ) else {
                self.notes.add("import.budget_amounts", &source.name);
                continue;
            };
            // Amounts for periods past the last are kept by GnuCash after a budget is
            // shortened, but are no longer part of it.
            if number >= periods.count() {
                continue;
            }
            let places = self.commodities[commodity].places();
            let Some(minor) = amount.amount.to_minor_rounded(places) else {
                self.notes.add("import.budget_amounts", &source.name);
                continue;
            };
            if amount.amount.to_minor(places).is_none() {
                self.notes.add("import.budget_rounded", &source.name);
            }
            let sign = kinds.get(&account).map_or(1, |kind| kind.natural_sign());
            let minor = if natural || sign > 0 {
                minor
            } else {
                // Saved before GnuCash kept the ledger's signs: income and debts were kept as
                // GnuCash showed them, positive.
                if minor != 0 {
                    reversed = true;
                }
                -minor
            };
            if minor == 0 {
                continue;
            }
            match lines.iter_mut().find(|(found, _)| *found == account) {
                Some((_, amounts)) => {
                    if let Some(existing) = amounts.iter_mut().find(|(at, _)| *at == number) {
                        existing.1 = minor;
                    } else {
                        amounts.push((number, minor));
                    }
                }
                None => lines.push((account, vec![(number, minor)])),
            }
        }

        let id = BudgetId::from_uuid(self.ids.for_guid(&source.guid));
        let lines = lines
            .into_iter()
            .map(|(account, mut amounts)| {
                amounts.sort_by_key(|(period, _)| *period);
                PlannedBudgetLine {
                    id: BudgetLineId::from_uuid(self.ids.fresh()),
                    account,
                    amounts: amounts
                        .into_iter()
                        .map(|(period, minor)| PlannedBudgetAmount {
                            id: BudgetAmountId::from_uuid(self.ids.fresh()),
                            period,
                            amount: Amount::from_minor(minor),
                        })
                        .collect(),
                }
            })
            .collect();
        Ok((
            PlannedBudget {
                id,
                name: Some(source.name.trim())
                    .filter(|name| !name.is_empty())
                    .unwrap_or("Budget")
                    .to_owned(),
                notes: source.description.trim().to_owned(),
                periods,
                lines,
            },
            reversed,
        ))
    }

    // -----------------------------------------------------------------------------------
    // Lots and gains
    // -----------------------------------------------------------------------------------

    /// What the book's lots and posted gains become: each gain GnuCash posted on its own,
    /// marked and joined to its sale; each lot's sales choosing its purchases, the oldest
    /// first within the lot; the accounts with lots choosing them; and the income accounts
    /// gains were posted to marked as receiving gains. The lots of receivable and payable
    /// accounts hold invoices and their payments, and are planned with them.
    fn plan_investing(&mut self, book: &GnuCashBook) -> Investing {
        let kinds: HashMap<AccountId, AccountKind> = self
            .drafts
            .iter()
            .map(|draft| (draft.account.id, draft.account.kind))
            .collect();
        let holds: HashMap<AccountId, usize> = self.account_ids.values().copied().collect();
        // Trading accounts hold the securities too, only to balance a trade's commodities.
        let trading: HashSet<AccountId> = book
            .accounts
            .iter()
            .filter(|account| account.account_type == "TRADING")
            .filter_map(|account| self.account_ids.get(&account.guid).map(|(id, _)| *id))
            .collect();

        let mut marks = Vec::new();
        let mut joined: HashSet<TransactionId> = HashSet::new();
        let mut gains_accounts: Vec<AccountId> = Vec::new();
        for source in &book.transactions {
            for split in &source.splits {
                let Some(sale) = split.gains_source.as_deref() else {
                    continue;
                };
                let (Some(here), Some(sale)) =
                    (self.split_info.get(&split.guid), self.split_info.get(sale))
                else {
                    continue;
                };
                // The gain is posted against an income account beside it.
                for other in &source.splits {
                    if let Some(info) = self.split_info.get(&other.guid)
                        && info.split != here.split
                        && kinds.get(&info.account) == Some(&AccountKind::Income)
                        && !gains_accounts.contains(&info.account)
                    {
                        gains_accounts.push(info.account);
                    }
                }
                if here.txn != sale.txn && joined.insert(here.txn) {
                    marks.push(PlannedMark {
                        txn: here.txn,
                        kind: "gain",
                        details: format!("{{\"sale\":\"{}\"}}", sale.txn),
                    });
                }
            }
        }

        // Each transaction's splits, to tell shares moved from shares bought.
        let mut by_txn: HashMap<TransactionId, Vec<SplitInfo>> = HashMap::new();
        for info in self.split_info.values() {
            by_txn.entry(info.txn).or_default().push(*info);
        }
        let moved_in = |info: &SplitInfo| {
            let commodity = holds.get(&info.account);
            by_txn.get(&info.txn).is_some_and(|splits| {
                splits.iter().any(|other| {
                    other.quantity < 0
                        && other.account != info.account
                        && !trading.contains(&other.account)
                        && holds.get(&other.account) == commodity
                })
            })
        };

        let mut by_lot: HashMap<&str, Vec<SplitInfo>> = HashMap::new();
        for source in &book.transactions {
            for split in &source.splits {
                if let (Some(lot), Some(info)) =
                    (split.lot.as_deref(), self.split_info.get(&split.guid))
                {
                    by_lot.entry(lot).or_default().push(*info);
                }
            }
        }
        let owed: HashSet<&str> = book
            .accounts
            .iter()
            .filter(|account| account.holds_what_is_owed())
            .map(|account| account.guid.as_str())
            .collect();
        let held: Vec<&GcLot> = book
            .lots
            .iter()
            .filter(|lot| !owed.contains(lot.account.as_str()))
            .collect();
        let mut choices = Vec::new();
        let mut choosing: Vec<AccountId> = Vec::new();
        let mut lots = 0;
        for lot in &held {
            let Some(splits) = by_lot.get_mut(lot.guid.as_str()) else {
                continue;
            };
            lots += 1;
            splits.sort_by_key(|info| info.order);
            let mut purchases: Vec<(SplitId, i64)> = splits
                .iter()
                .filter(|info| info.quantity > 0 && !moved_in(info))
                .map(|info| (info.split, info.quantity))
                .collect();
            for sale in splits.iter().filter(|info| info.quantity < 0) {
                let mut wanted = -sale.quantity;
                for (purchase, left) in &mut purchases {
                    if wanted == 0 {
                        break;
                    }
                    let taking = (*left).min(wanted);
                    if taking <= 0 {
                        continue;
                    }
                    *left -= taking;
                    wanted -= taking;
                    choices.push(PlannedLotChoice {
                        id: LotChoiceId::from_uuid(self.ids.fresh()),
                        txn: sale.txn,
                        split: sale.split,
                        lot_split: *purchase,
                        quantity: taking,
                    });
                    if !choosing.contains(&sale.account) {
                        choosing.push(sale.account);
                    }
                }
            }
        }

        let mut settings: Vec<PlannedInvesting> = choosing
            .into_iter()
            .map(|account| PlannedInvesting {
                account,
                cost_basis: Some("chosen"),
                role: "",
            })
            .collect();
        settings.extend(gains_accounts.into_iter().map(|account| PlannedInvesting {
            account,
            cost_basis: None,
            role: "gains",
        }));

        let titled = held.iter().filter(|lot| lot.titled).count() as u64;
        self.notes.count("import.lot_titles", titled);
        self.notes.count("import.gains_joined", joined.len() as u64);
        Investing {
            marks,
            choices,
            settings,
            lots,
        }
    }

    fn note_left_behind(&mut self, book: &GnuCashBook) {
        let left = &book.left_behind;
        let business: u64 = left.business.values().sum();
        if business > 0 {
            let detail = left
                .business
                .iter()
                .map(|(kind, count)| format!("{kind} {count}"))
                .collect::<Vec<_>>()
                .join(", ");
            self.notes.count_with("import.business", business, detail);
        }
        let other: u64 = left.other.values().sum();
        if other > 0 {
            let detail = left.other.keys().cloned().collect::<Vec<_>>().join(", ");
            self.notes.count_with("import.other", other, detail);
        }
        if self.ids.reissued > 0 {
            self.notes.count("import.new_ids", self.ids.reissued);
        }
    }
}

/// Whether a template is the one a scheduled transaction is made from: its splits post to
/// the scheduled transaction's template account.
fn owns(schedule: &GcSchedule, template: &GcTemplate) -> bool {
    !schedule.template_account.is_empty()
        && template
            .splits
            .iter()
            .any(|split| split.template_account == schedule.template_account)
}

/// What a template split comes to, debits positive. A side written as a formula with
/// variables, such as `bill * 1.2`, cannot be brought across.
fn template_amount(split: &GcTemplateSplit) -> Result<Rational, &'static str> {
    const ZERO: Rational = Rational { num: 0, den: 1 };
    let side = |formula: &str, saved: Option<Rational>| -> Result<Rational, &'static str> {
        let formula = formula.trim();
        if formula.is_empty() {
            return Ok(saved.unwrap_or(ZERO));
        }
        // GnuCash saves what a plain figure comes to; older files only have the figure.
        let written =
            Rational::from_figure(formula).ok_or("its amounts are worked out by a formula")?;
        Ok(saved.unwrap_or(written))
    };
    let debit = side(&split.debit_formula, split.debit)?;
    let credit = side(&split.credit_formula, split.credit)?;
    debit.minus(credit).ok_or("an amount is too large")
}

/// Text with no line breaks or other control characters, no space at either end, and at most
/// `limit` characters.
fn tidy_text(text: &str, limit: usize) -> String {
    let kept: String = text
        .chars()
        .filter(|c| !c.is_control())
        .take(limit)
        .collect();
    kept.trim().to_owned()
}

/// A commodity code this book accepts: no spaces, at most 32 characters.
fn tidy_code(code: &str) -> String {
    let joined: String = code
        .split_whitespace()
        .collect::<Vec<_>>()
        .join("_")
        .chars()
        .filter(|c| !c.is_control())
        .take(Commodity::MAX_CODE_LENGTH)
        .collect();
    if joined.is_empty() {
        "UNNAMED".to_owned()
    } else {
        joined
    }
}

/// Hands out ids: GnuCash's own where they can be used, which keeps a record's identity
/// across imports, and fresh ones otherwise.
struct Ids<'a> {
    used: HashSet<Uuid>,
    new_id: &'a mut dyn FnMut() -> Uuid,
    reissued: u64,
}

impl Ids<'_> {
    fn for_guid(&mut self, guid: &str) -> Uuid {
        match Uuid::parse_str(guid.trim()) {
            Ok(id) if !id.is_nil() && self.used.insert(id) => id,
            _ => {
                self.reissued += 1;
                self.fresh()
            }
        }
    }

    fn fresh(&mut self) -> Uuid {
        loop {
            let id = (self.new_id)();
            if self.used.insert(id) {
                return id;
            }
        }
    }
}

/// Notes gathered while planning, by code.
#[derive(Default)]
struct Notes {
    entries: BTreeMap<&'static str, (u64, Vec<String>, Option<String>)>,
}

impl Notes {
    /// The most examples a note lists.
    const EXAMPLES: usize = 3;

    fn add(&mut self, code: &'static str, example: &str) {
        let (count, examples, _) = self.entries.entry(code).or_default();
        *count += 1;
        let example = example.trim();
        if examples.len() < Self::EXAMPLES
            && !example.is_empty()
            && !examples.iter().any(|seen| seen == example)
        {
            examples.push(example.to_owned());
        }
    }

    fn count(&mut self, code: &'static str, count: u64) {
        if count > 0 {
            self.entries.entry(code).or_default().0 += count;
        }
    }

    fn count_with(&mut self, code: &'static str, count: u64, detail: String) {
        let entry = self.entries.entry(code).or_default();
        entry.0 += count;
        entry.2 = Some(detail);
    }

    fn finish(self) -> Vec<ImportNote> {
        self.entries
            .into_iter()
            .map(|(code, (count, examples, detail))| ImportNote {
                code,
                count,
                detail: detail.unwrap_or_else(|| examples.join("; ")),
            })
            .collect()
    }
}
