//! Lots, worked out from the book and kept until it changes.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use books_domain::{
    AccountId, Commodity, CommodityId, CommodityKind, Date, SplitId, TransactionId,
};
use books_invest::{Event, Holding, Inputs, Leg, Lots, Method, Problem, work_out};

use crate::accounts::AccountIndex;
use crate::api::{CostBasis, LotProblemView, TradeKind};
use crate::app::App;
use crate::error::AppError;
use crate::invest::trades::opening_acquired;

/// Every lot and sale, with what they were worked out from.
pub(crate) struct WorkedOut {
    pub(crate) inputs: Inputs,
    pub(crate) lots: Lots,
}

/// The lots as last worked out, and the change they were worked out after.
pub(crate) struct LotsCache {
    change: i64,
    worked: Arc<WorkedOut>,
}

impl App {
    /// Every lot and sale in the book, worked out from its transactions, and kept until the
    /// book changes.
    pub(crate) fn worked_out(&self) -> Result<Arc<WorkedOut>, AppError> {
        let change = self.store.read().latest_change()?;
        if let Some(cache) = self.lots.borrow().as_ref()
            && cache.change == change
        {
            return Ok(Arc::clone(&cache.worked));
        }
        let inputs = self.lot_inputs(None)?;
        let lots = work_out(&inputs);
        let worked = Arc::new(WorkedOut { inputs, lots });
        *self.lots.borrow_mut() = Some(LotsCache {
            change,
            worked: Arc::clone(&worked),
        });
        Ok(worked)
    }

    /// What the lots are worked out from: the accounts holding securities and how each works
    /// out cost, the gains accounts, the transactions that touch them, and the lots chosen. With
    /// a security named, only what its own lots need: the accounts holding it, and the
    /// transactions that touch them.
    pub(crate) fn lot_inputs(&self, only: Option<CommodityId>) -> Result<Inputs, AppError> {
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
                && only.is_none_or(|only| only == row.account.commodity);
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
        let events: Vec<Event> = read
            .investment_history(only)?
            .into_iter()
            .map(|transaction| Event {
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
            })
            .collect();
        let mut choices: HashMap<SplitId, Vec<(SplitId, i64)>> = HashMap::new();
        for choice in read.lot_choices()? {
            choices
                .entry(choice.split)
                .or_default()
                .push((choice.lot_split, choice.quantity));
        }
        // Positions held from before the book began keep the date their shares were bought.
        let mut acquired = HashMap::new();
        let openings: HashMap<TransactionId, (AccountId, Date)> = read
            .trades_of_kind(TradeKind::Opening.code())?
            .iter()
            .filter_map(|mark| opening_acquired(mark).map(|found| (mark.id, found)))
            .collect();
        if !openings.is_empty() {
            for event in &events {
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
        Ok(Inputs {
            holdings,
            gains_accounts,
            events,
            choices,
            acquired,
        })
    }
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
