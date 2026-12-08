//! Lots, worked out from the book and kept until it changes.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use books_domain::{
    AccountId, AccountKind, Commodity, CommodityId, CommodityKind, Date, SplitId, TransactionId,
};
use books_invest::{Event, EventKind, Holding, Inputs, Leg, Lots, Method, Problem, work_out};
use books_store::{Queries, TradeRow};

use crate::accounts::AccountIndex;
use crate::api::{CostBasis, LotProblemView};
use crate::app::App;
use crate::error::AppError;
use crate::invest::trades::{event_kind, opening_acquired};

/// Every lot and sale, with what they were worked out from.
pub(crate) struct WorkedOut {
    pub(crate) inputs: Inputs,
    pub(crate) lots: Lots,
}

/// Where an event falls in the order the lots read them: the day, when it was entered, and its
/// transaction.
type Placed = (Date, String, TransactionId);

/// The lots as last worked out, the change they were worked out after, and where each of their
/// events falls in the order.
pub(crate) struct LotsCache {
    change: i64,
    worked: Arc<WorkedOut>,
    order: Vec<Placed>,
    /// How the book worked out cost then: of the book's own settings, the one lots follow.
    method: String,
}

/// What changes to these can never touch a lot: prices, documents, statements and the rest.
/// A change to anything else but a transaction, such as an account, a security or the book's
/// settings, means working the lots out afresh.
const NOT_LOTS: &[&str] = &[
    "price:",
    "document:",
    "statement:",
    "rule:",
    "reconciliation:",
    "schedule:",
    "budget:",
    "report:",
    "layout:",
    "retention:",
    "original:",
    "business",
    "party:",
    "terms:",
    "tax:",
    "series:",
    "invoice:",
    "template:",
];

/// How many things may have changed before the lots are better worked out afresh than kept up.
const MOST_CHANGED: u32 = 500;

impl App {
    /// Every lot and sale in the book, worked out from its transactions, and kept until the
    /// book changes. After a change to some transactions, only they are read again.
    pub(crate) fn worked_out(&self) -> Result<Arc<WorkedOut>, AppError> {
        let change = self.store.read().latest_change()?;
        let refreshed = match self.lots.borrow().as_ref() {
            Some(cache) if cache.change == change => return Ok(Arc::clone(&cache.worked)),
            Some(cache) => self.lots_kept_up(cache, change)?,
            None => None,
        };
        let cache = match refreshed {
            Some(cache) => cache,
            None => {
                let (inputs, order) = self.lot_inputs_placed(&[])?;
                let lots = work_out(&inputs);
                LotsCache {
                    change,
                    worked: Arc::new(WorkedOut { inputs, lots }),
                    order,
                    method: self.store.read().book_investing()?.cost_basis,
                }
            }
        };
        let worked = Arc::clone(&cache.worked);
        *self.lots.borrow_mut() = Some(cache);
        Ok(worked)
    }

    /// The kept lots brought up to `change` by reading again only the transactions changed
    /// since. `None` where something else changed, or so much that working them out afresh is
    /// better.
    fn lots_kept_up(&self, cache: &LotsCache, change: i64) -> Result<Option<LotsCache>, AppError> {
        let read = self.store.read();
        let Some(subjects) = read.subjects_since(cache.change, MOST_CHANGED)? else {
            return Ok(None);
        };
        let mut touched: HashSet<TransactionId> = HashSet::new();
        for subject in &subjects {
            // Of the book's own settings, only how it works out cost touches a lot.
            if subject == "book" {
                if read.book_investing()?.cost_basis != cache.method {
                    return Ok(None);
                }
                continue;
            }
            if let Some(id) = subject.strip_prefix("txn:") {
                match id.parse() {
                    Ok(id) => {
                        touched.insert(id);
                    }
                    Err(_) => return Ok(None),
                }
            } else if !NOT_LOTS.iter().any(|prefix| subject.starts_with(prefix)) {
                return Ok(None);
            }
        }
        if touched.is_empty() {
            return Ok(Some(LotsCache {
                change,
                worked: Arc::clone(&cache.worked),
                order: cache.order.clone(),
                method: cache.method.clone(),
            }));
        }
        let ids: Vec<TransactionId> = touched.iter().copied().collect();
        let fresh = read.investment_history_of(&ids)?;
        let marks = read.marks_for_lots()?;
        let kinds = kinds_of(&marks);
        let kept = &cache.worked.inputs;
        let mut placed: Vec<(Placed, Event)> = cache
            .order
            .iter()
            .cloned()
            .zip(kept.events.iter().cloned())
            .filter(|(_, event)| !touched.contains(&event.id))
            .collect();
        for transaction in fresh {
            let place = (
                transaction.date,
                transaction.entered_at.clone(),
                transaction.id,
            );
            placed.push((place, event_of(transaction, &kinds)));
        }
        placed.sort_by(|a, b| a.0.cmp(&b.0));
        let (order, events): (Vec<Placed>, Vec<Event>) = placed.into_iter().unzip();
        let acquired = acquired_of(&marks, &events);
        let inputs = Inputs {
            holdings: kept.holdings.clone(),
            gains_accounts: kept.gains_accounts.clone(),
            events,
            choices: choices_of(&read)?,
            acquired,
        };
        let lots = work_out(&inputs);
        Ok(Some(LotsCache {
            change,
            worked: Arc::new(WorkedOut { inputs, lots }),
            order,
            method: cache.method.clone(),
        }))
    }

    /// What the lots are worked out from: the accounts holding securities and how each works
    /// out cost, the gains accounts, the transactions that touch them, what the marks say of
    /// them, and the lots chosen. With securities named, only what their own lots need: the
    /// accounts holding them, and the transactions that touch those.
    ///
    /// A holding is an asset's or a liability's. GnuCash's trading accounts, which come across
    /// as equity, hold securities too, but only to balance a trade's currencies.
    pub(crate) fn lot_inputs(&self, only: &[CommodityId]) -> Result<Inputs, AppError> {
        Ok(self.lot_inputs_placed(only)?.0)
    }

    /// The lots' inputs, with where each event falls in the order.
    fn lot_inputs_placed(&self, only: &[CommodityId]) -> Result<(Inputs, Vec<Placed>), AppError> {
        let read = self.store.read();
        let book = read.book_investing()?;
        let default = Method::from_stored(&book.cost_basis).unwrap_or_default();
        let settings = read.accounts_investing()?;
        let commodities: HashMap<CommodityId, Commodity> = read
            .commodities()?
            .into_iter()
            .map(|commodity| (commodity.id, commodity))
            .collect();
        let mut holdings = HashMap::new();
        let mut gains_accounts = HashSet::new();
        for row in read.accounts()? {
            let account = row.account.id;
            let setting = settings.get(&account);
            let holds_security = commodities
                .get(&row.account.commodity)
                .is_some_and(|commodity| commodity.kind != CommodityKind::Currency)
                && matches!(
                    row.account.kind,
                    AccountKind::Asset | AccountKind::Liability
                )
                && (only.is_empty() || only.contains(&row.account.commodity));
            if holds_security {
                let method = setting
                    .and_then(|setting| setting.cost_basis.as_deref())
                    .and_then(Method::from_stored)
                    .unwrap_or(default);
                holdings.insert(
                    account,
                    Holding {
                        account,
                        commodity: row.account.commodity,
                        method,
                    },
                );
            }
            if setting.is_some_and(|setting| setting.role == "gains") {
                gains_accounts.insert(account);
            }
        }
        let marks = read.marks_for_lots()?;
        let kinds = kinds_of(&marks);
        let mut order = Vec::new();
        let mut events = Vec::new();
        for transaction in read.investment_history(only)? {
            order.push((
                transaction.date,
                transaction.entered_at.clone(),
                transaction.id,
            ));
            events.push(event_of(transaction, &kinds));
        }
        let acquired = acquired_of(&marks, &events);
        Ok((
            Inputs {
                holdings,
                gains_accounts,
                events,
                choices: choices_of(&read)?,
                acquired,
            },
            order,
        ))
    }
}

/// What each marked transaction is, as the lots read it.
fn kinds_of(marks: &[TradeRow]) -> HashMap<TransactionId, EventKind> {
    marks
        .iter()
        .filter_map(|mark| event_kind(mark).map(|kind| (mark.id, kind)))
        .collect()
}

/// A transaction as the lots read it.
fn event_of(
    transaction: books_store::HistoryTransaction,
    kinds: &HashMap<TransactionId, EventKind>,
) -> Event {
    Event {
        kind: kinds.get(&transaction.id).copied().unwrap_or_default(),
        id: transaction.id,
        date: transaction.date,
        currency: transaction.currency,
        legs: transaction
            .splits
            .into_iter()
            .map(|split| Leg {
                id: split.id,
                account: split.account,
                quantity: split.quantity,
                value: split.value,
            })
            .collect(),
    }
}

/// Every lot chosen for a sale, by the sale's split.
fn choices_of(read: &Queries<'_>) -> Result<HashMap<SplitId, Vec<(SplitId, i64)>>, AppError> {
    let mut choices: HashMap<SplitId, Vec<(SplitId, i64)>> = HashMap::new();
    for choice in read.lot_choices()? {
        choices
            .entry(choice.split)
            .or_default()
            .push((choice.lot_split, choice.quantity));
    }
    Ok(choices)
}

/// Positions held from before the book began keep the date their shares were bought.
fn acquired_of(marks: &[TradeRow], events: &[Event]) -> HashMap<SplitId, Date> {
    let mut acquired = HashMap::new();
    let openings: HashMap<TransactionId, (AccountId, Date)> = marks
        .iter()
        .filter_map(|mark| opening_acquired(mark).map(|found| (mark.id, found)))
        .collect();
    if !openings.is_empty() {
        for event in events {
            let Some((account, date)) = openings.get(&event.id) else {
                continue;
            };
            if let Some(leg) = event
                .legs
                .iter()
                .find(|leg| leg.account == *account && leg.quantity > 0)
            {
                acquired.insert(leg.id, *date);
            }
        }
    }
    acquired
}

impl From<Method> for CostBasis {
    fn from(method: Method) -> Self {
        match method {
            Method::Fifo => CostBasis::Fifo,
            Method::Lifo => CostBasis::Lifo,
            Method::Average => CostBasis::Average,
            Method::Chosen => CostBasis::Chosen,
        }
    }
}

impl From<CostBasis> for Method {
    fn from(basis: CostBasis) -> Self {
        match basis {
            CostBasis::Fifo => Method::Fifo,
            CostBasis::Lifo => Method::Lifo,
            CostBasis::Average => Method::Average,
            CostBasis::Chosen => Method::Chosen,
        }
    }
}

/// The lots' problems, as the interface hears of them.
pub(crate) fn problem_views(
    problems: &[Problem],
    index: &AccountIndex,
    shares: impl Fn(AccountId, i64) -> String,
) -> Vec<LotProblemView> {
    problems
        .iter()
        .map(|problem| {
            let (code, txn, account, quantity) = match problem {
                Problem::Short {
                    txn,
                    account,
                    quantity,
                } => ("lots.short", txn, Some(*account), Some(*quantity)),
                Problem::ChoiceUnmet { txn, account, .. } => {
                    ("lots.choice_unmet", txn, Some(*account), None)
                }
                Problem::Currencies { txn, account } => {
                    ("lots.currencies", txn, Some(*account), None)
                }
                Problem::GainsUnshared { txn } => ("lots.gains_unshared", txn, None, None),
                Problem::NegativeCost { txn, account } => {
                    ("lots.negative_cost", txn, Some(*account), None)
                }
                Problem::CostWithoutShares { txn, account } => {
                    ("lots.cost_without_shares", txn, Some(*account), None)
                }
            };
            LotProblemView {
                code: code.to_owned(),
                transaction: txn.to_string(),
                account: account.and_then(|account| index.account_ref(account).ok()),
                shares: account
                    .zip(quantity)
                    .map(|(account, quantity)| shares(account, quantity)),
            }
        })
        .collect()
}
