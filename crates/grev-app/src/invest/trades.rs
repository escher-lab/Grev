//! Guided entry of trades: each kind of investment event made into one ordinary, balanced
//! transaction, marked with what it was, with the lots a sale chose.
//!
//! A trade is first planned from what was typed. The lots are then worked out with it in place,
//! to show what a sale would take and gain, and to stop one that would give up more shares than
//! are held. Saving writes the transaction, its mark and its choices as one change set, which
//! one undo reverses.

use std::collections::HashSet;

use grev_domain::{
    AccountId, Amount, Commodity, CommodityKind, Date, LotChoiceId, Price, ReconcileState,
    Rounding, Scale, Split, SplitId, Transaction, TransactionError, TransactionId,
};
use grev_invest::{
    Disposal, Event, EventKind, Inputs, Leg, Lot, Lots, Method, Problem, term, wash_sales, work_out,
};
use grev_store::{AccountRow, LotChoiceRow, RegisterEntry, StoreError, TradeRow};
use serde::{Deserialize, Serialize};

use crate::accounts::AccountIndex;
use crate::actions::{accounts_of, guard_reconciled, parse_date, tidy, validate};
use crate::api::{
    CommandResult, CommodityView, Created, EditTrade, LotChoiceInput, MarkKind, MarkTrade,
    OpenLotView, TradeDraftQuery, TradeDraftView, TradeInput, TradeKind, TradePartView,
    TradePreviewQuery, TradePreviewView, TradeSplitView,
};
use crate::app::{App, Done, commands};
use crate::error::AppError;

impl TradeKind {
    const ALL: [TradeKind; 10] = [
        TradeKind::Buy,
        TradeKind::Sell,
        TradeKind::Dividend,
        TradeKind::Reinvest,
        TradeKind::ReturnOfCapital,
        TradeKind::Opening,
        TradeKind::Move,
        TradeKind::Split,
        TradeKind::Merger,
        TradeKind::SpinOff,
    ];

    /// The code kept in the book.
    pub(crate) const fn code(self) -> &'static str {
        match self {
            TradeKind::Buy => "buy",
            TradeKind::Sell => "sell",
            TradeKind::Dividend => "dividend",
            TradeKind::Reinvest => "reinvest",
            TradeKind::ReturnOfCapital => "return_of_capital",
            TradeKind::Opening => "opening",
            TradeKind::Move => "move",
            TradeKind::Split => "split",
            TradeKind::Merger => "merger",
            TradeKind::SpinOff => "spin_off",
        }
    }

    pub(crate) fn from_code(code: &str) -> Option<TradeKind> {
        Self::ALL.into_iter().find(|kind| kind.code() == code)
    }

    /// Whether it gives up shares, and so takes them from lots.
    const fn takes_lots(self) -> bool {
        matches!(self, TradeKind::Sell | TradeKind::Move | TradeKind::Merger)
    }

    /// Whether its shares go to another account, keeping their lots' dates.
    const fn carries_lots(self) -> bool {
        matches!(
            self,
            TradeKind::Move | TradeKind::Merger | TradeKind::SpinOff
        )
    }
}

/// What a trade was entered with, kept as JSON beside its transaction so that it opens again as
/// it was typed. Accounts are kept by id, so renaming one changes nothing.
#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Details {
    #[serde(skip_serializing_if = "Option::is_none")]
    account: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    shares: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    price: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    total: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    fees: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    cash: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    income: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    withheld: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    withheld_account: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    to_account: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    acquired: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    ratio_new: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    ratio_old: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    cost_share: Option<String>,
    /// For a gain GnuCash posted on its own: the sale's transaction.
    #[serde(skip_serializing_if = "Option::is_none")]
    sale: Option<String>,
    /// Set when a transaction typed or brought in was marked as the trade, rather than entered
    /// as one.
    #[serde(skip_serializing_if = "Option::is_none")]
    marked: Option<bool>,
}

/// Whether a mark was set on a transaction typed or brought in, rather than by entering a trade.
pub(crate) fn is_marked(mark: &TradeRow) -> bool {
    serde_json::from_str::<Details>(&mark.details)
        .ok()
        .and_then(|details| details.marked)
        .unwrap_or(false)
}

/// A transaction entered as a trade: its mark, for a kind of trade the drawer enters.
fn entered_mark(mark: Option<TradeRow>, id: TransactionId) -> Result<TradeRow, AppError> {
    match mark {
        Some(mark) if TradeKind::from_code(&mark.kind).is_some() && !is_marked(&mark) => Ok(mark),
        _ => Err(AppError::TradeNotATrade { id: id.to_string() }),
    }
}

/// One split of the trade, before it has an id.
struct Line {
    account: AccountId,
    quantity: i64,
    value: i64,
}

impl Line {
    fn new(account: AccountId, quantity: Amount, value: Amount) -> Self {
        Line {
            account,
            quantity: quantity.minor(),
            value: value.minor(),
        }
    }
}

/// A trade made into a transaction.
struct Planned {
    kind: TradeKind,
    transaction: Transaction,
    /// The account holding the security, and the security.
    account: AccountId,
    security: Commodity,
    currency: Commodity,
    /// How the account works out cost.
    method: Method,
    /// The lots chosen, by the split that bought each, with how many shares.
    choices: Vec<(SplitId, i64)>,
    /// For a position bought before the trade's date: when.
    acquired: Option<Date>,
    details: Details,
    /// What the lots make of it.
    event_kind: EventKind,
    /// For a move, a merger or a spin-off: the account the shares go to.
    to_account: Option<AccountId>,
}

impl Planned {
    /// The split that moves the shares in the security account: always the first.
    fn share_split(&self) -> &Split {
        &self.transaction.splits[0]
    }

    /// How many shares the trade gives up from the security account.
    fn giving_up(&self) -> i64 {
        -self.share_split().quantity.minor().min(0)
    }
}

/// A planned trade with the lots worked out around it.
struct Worked {
    planned: Planned,
    /// Whether the book follows the United States' rules.
    us: bool,
    /// The lots of the security's accounts on the trade's date, without it.
    before: Lots,
    /// The lots of the security's accounts with the trade in place.
    after: Lots,
    warnings: Vec<&'static str>,
}

impl App {
    pub(crate) fn enter_trade(&mut self, input: TradeInput) -> Result<Done, AppError> {
        let index = AccountIndex::load(self.store.read())?;
        let worked = self.work_trade(&index, &input, None)?;
        refuse(&worked, &index)?;
        let planned = &worked.planned;
        let choices = self.choice_rows(planned);
        let mark = mark_of(planned);

        let new = self.change(commands::TRADE_ENTER, &planned.transaction.description);
        let entered_at = new.stamp.at;
        let committed = self.store.write(&new, |writer| {
            writer.insert_transaction(&planned.transaction, entered_at)?;
            writer.put_trade(&mark)?;
            for choice in &choices {
                writer.insert_lot_choice(choice)?;
            }
            Ok::<_, StoreError>(())
        })?;
        Ok((
            CommandResult::TradeEntered(Created {
                id: planned.transaction.id.to_string(),
            }),
            committed.change_set,
            committed.tables,
        ))
    }

    pub(crate) fn edit_trade(&mut self, request: EditTrade) -> Result<Done, AppError> {
        let id: TransactionId = request.id.trim().parse()?;
        self.refuse_held(id)?;
        let existing = self.stored_transaction(id)?;
        // Only a trade entered as one is entered again; one marked keeps the splits typed.
        entered_mark(self.store.read().trade(id)?, id)?;
        let index = AccountIndex::load(self.store.read())?;
        let worked = self.work_trade(&index, &request.trade, Some(&existing))?;
        refuse(&worked, &index)?;
        let planned = &worked.planned;
        guard_reconciled(&existing, Some(&planned.transaction), &index)?;
        let choices = self.choice_rows(planned);
        let mark = mark_of(planned);

        let new = self.change(commands::TRADE_EDIT, &planned.transaction.description);
        let committed = self.store.write(&new, |writer| {
            writer.delete_lot_choices_of(id)?;
            writer.update_transaction(&planned.transaction)?;
            writer.put_trade(&mark)?;
            for choice in &choices {
                writer.insert_lot_choice(choice)?;
            }
            Ok::<_, StoreError>(())
        })?;
        Ok((
            CommandResult::TradeEdited(Created { id: id.to_string() }),
            committed.change_set,
            committed.tables,
        ))
    }

    /// What a trade would be as a transaction, and what it would take from which lots.
    pub fn trade_preview(&self, request: &TradePreviewQuery) -> Result<TradePreviewView, AppError> {
        let editing = match request.editing.as_deref() {
            Some(id) => Some(self.stored_transaction(id.trim().parse()?)?),
            None => None,
        };
        let index = AccountIndex::load(self.store.read())?;
        let worked = self.work_trade(&index, &request.trade, editing.as_ref())?;
        preview_view(&worked, &index)
    }

    /// A trade as it was entered, to be changed.
    pub fn trade_draft(&self, request: &TradeDraftQuery) -> Result<TradeDraftView, AppError> {
        let id: TransactionId = request.id.trim().parse()?;
        let stored = self.stored_transaction(id)?;
        let mark = entered_mark(self.store.read().trade(id)?, id)?;
        let kind = TradeKind::from_code(&mark.kind)
            .ok_or_else(|| AppError::TradeNotATrade { id: id.to_string() })?;
        let details: Details = serde_json::from_str(&mark.details).unwrap_or_default();
        let index = AccountIndex::load(self.store.read())?;

        let account = details.account.clone().unwrap_or_default();
        let held = account
            .parse::<AccountId>()
            .ok()
            .and_then(|account| index.get(account))
            .and_then(|row| index.commodity(row.account.commodity).ok());
        let memo = stored
            .splits
            .first()
            .map(|split| split.memo.clone())
            .unwrap_or_default();
        let lots = self
            .store
            .read()
            .lot_choices_of(id)?
            .into_iter()
            .map(|choice| LotChoiceInput {
                lot: choice.lot_split.to_string(),
                shares: held.map_or_else(
                    || choice.quantity.to_string(),
                    |security| Amount::from_minor(choice.quantity).to_decimal(security.scale),
                ),
            })
            .collect();
        let trade = TradeInput {
            kind,
            date: stored.post_date.to_string(),
            account,
            shares: details.shares,
            price: details.price,
            total: details.total,
            fees: details.fees,
            cash: details.cash,
            income: details.income,
            withheld: details.withheld,
            withheld_account: details.withheld_account,
            to_account: details.to_account,
            acquired: details.acquired,
            ratio_new: details.ratio_new,
            ratio_old: details.ratio_old,
            cost_share: details.cost_share,
            lots,
            description: Some(stored.description.clone()),
            memo: Some(memo),
        };
        // Entered again as it was, the trade should make the transaction there is now. Where it
        // would not, the transaction was changed in the register.
        let edited = match self.work_trade(&index, &trade, Some(&stored)) {
            Ok(worked) => !same_splits(&worked.planned.transaction, &stored),
            Err(_) => true,
        };
        Ok(TradeDraftView {
            id: id.to_string(),
            trade,
            edited,
        })
    }

    /// Plans a trade and works out the lots around it.
    fn work_trade(
        &self,
        index: &AccountIndex,
        input: &TradeInput,
        editing: Option<&Transaction>,
    ) -> Result<Worked, AppError> {
        // Only the accounts holding this security matter to its lots, and for a merger or a
        // spin-off those holding the new one: their own history is read, not every security's.
        let holding = index.resolve(&input.account)?;
        let mut scope = vec![holding.account.commodity];
        if let Some(to) = input.to_account.as_deref().map(str::trim)
            && !to.is_empty()
            && let Ok(to) = index.resolve(to)
            && !scope.contains(&to.account.commodity)
        {
            scope.push(to.account.commodity);
        }
        let own = self.lot_inputs(&scope)?;
        let leaving = editing.map(|transaction| transaction.id);
        let leaving_splits: HashSet<SplitId> = editing
            .map(|transaction| transaction.splits.iter().map(|split| split.id).collect())
            .unwrap_or_default();
        let inputs = |until: Option<Date>| Inputs {
            holdings: own.holdings.clone(),
            gains_accounts: own.gains_accounts.clone(),
            events: own
                .events
                .iter()
                .filter(|event| {
                    Some(event.id) != leaving && until.is_none_or(|until| event.date <= until)
                })
                .cloned()
                .collect(),
            choices: own
                .choices
                .iter()
                .filter(|(split, _)| !leaving_splits.contains(split))
                .map(|(split, chosen)| (*split, chosen.clone()))
                .collect(),
            acquired: own
                .acquired
                .iter()
                .filter(|(split, _)| !leaving_splits.contains(split))
                .map(|(split, date)| (*split, *date))
                .collect(),
        };

        let before = work_out(&inputs(Some(parse_date(&input.date)?)));
        let mut planned = self.plan_trade(index, input, editing, &before)?;
        let already = work_out(&inputs(None));
        let mut with = inputs(None);
        with.events
            .push(event_of(&planned.transaction, planned.event_kind));
        if !planned.choices.is_empty() {
            with.choices
                .insert(planned.share_split().id, planned.choices.clone());
        }
        if let Some(acquired) = planned.acquired {
            with.acquired.insert(planned.share_split().id, acquired);
        }
        let after = work_out(&with);
        let id = planned.transaction.id;

        // Moved shares carry what they cost, so the move's value is what its lots cost.
        if planned.kind == TradeKind::Move
            && let Some(into) = planned.to_account
        {
            let moved: Vec<&Lot> = after
                .lots
                .iter()
                .filter(|lot| lot.opened == id && lot.account == into)
                .collect();
            let currencies: HashSet<_> = moved.iter().map(|lot| lot.currency).collect();
            if let [currency] = currencies.into_iter().collect::<Vec<_>>()[..] {
                let cost = moved.iter().map(|lot| lot.cost).sum::<i64>();
                planned.currency = index.commodity(currency)?.clone();
                planned.transaction.currency = currency;
                planned.transaction.splits[0].value = Amount::from_minor(-cost);
                planned.transaction.splits[1].value = Amount::from_minor(cost);
                let kept = editing.map(accounts_of).unwrap_or_default();
                validate(&planned.transaction, index, &planned.currency, &kept)?;
            }
        }

        let mut warnings = Vec::new();
        let chosen: i64 = planned.choices.iter().map(|(_, shares)| shares).sum();
        if chosen > planned.giving_up() {
            warnings.push("trade.lots_too_many");
        }
        for problem in &after.problems {
            let warning = match problem {
                Problem::Short { txn, .. } if *txn == id => "trade.more_than_held",
                Problem::ChoiceUnmet { txn, .. } if *txn == id => "trade.choices_unmet",
                Problem::Currencies { txn, .. } if *txn == id => "trade.currencies",
                _ => continue,
            };
            if !warnings.contains(&warning) {
                warnings.push(warning);
            }
        }
        let short_already: HashSet<TransactionId> = shorts(&already, id);
        if shorts(&after, id)
            .difference(&short_already)
            .next()
            .is_some()
        {
            warnings.push("trade.later_short");
        }
        // A loss this trade takes, or one its purchase may make a wash sale of.
        let us = self.store.read().book_investing()?.tax_rules == "us";
        if us {
            let opened_here = |account: AccountId, lot: SplitId| {
                after
                    .lots
                    .iter()
                    .any(|found| found.opened == id && found.account == account && found.id == lot)
            };
            let washing = wash_sales(&after).iter().any(|wash| {
                after.disposals[wash.disposal].sale == id
                    || wash
                        .replacements
                        .iter()
                        .any(|(account, lot, _)| opened_here(*account, *lot))
            });
            if washing {
                warnings.push("trade.wash_sale");
            }
        }

        Ok(Worked {
            planned,
            us,
            before,
            after,
            warnings,
        })
    }

    /// Makes a trade into a transaction. `before` is the lots on the trade's date without it.
    fn plan_trade(
        &self,
        index: &AccountIndex,
        input: &TradeInput,
        editing: Option<&Transaction>,
        before: &Lots,
    ) -> Result<Planned, AppError> {
        let book = self.book()?;
        let date = parse_date(&input.date)?;
        let holding = index.resolve(&input.account)?;
        let account = holding.account.id;
        let security = index.commodity(holding.account.commodity)?.clone();
        if security.kind == CommodityKind::Currency {
            return Err(AppError::TradeNotSecurity {
                account: path(index, account),
            });
        }
        let method = self.method_of(account)?;
        let mut details = Details {
            account: Some(account.to_string()),
            ..Details::default()
        };

        let mut shares = None;
        let mut made = None;
        let mut event_kind = EventKind::Plain;
        let mut to_account = None;
        let (currency, lines) = match input.kind {
            TradeKind::Buy | TradeKind::Sell | TradeKind::Opening => {
                let bought = need_shares(input, &security)?;
                shares = Some(bought);
                let field = if input.kind == TradeKind::Opening {
                    "equity"
                } else {
                    "cash"
                };
                let other = money_account(index, input.cash.as_deref(), field)?;
                let currency = index.commodity(other.account.commodity)?.clone();
                let gross = gross(input, bought, &security, &currency, &mut details)?;
                let fees = fees(input, &currency, &mut details)?;
                details.cash = Some(other.account.id.to_string());
                let lines = if input.kind == TradeKind::Sell {
                    if fees > gross {
                        return Err(AppError::TradeFees);
                    }
                    let proceeds = Amount::from_minor(gross.minor() - fees.minor());
                    vec![
                        Line::new(account, negate(bought)?, negate(proceeds)?),
                        Line::new(other.account.id, proceeds, proceeds),
                    ]
                } else {
                    let cost = add(gross, fees)?;
                    vec![
                        Line::new(account, bought, cost),
                        Line::new(other.account.id, negate(cost)?, negate(cost)?),
                    ]
                };
                (currency, lines)
            }
            TradeKind::Dividend => {
                let cash = money_account(index, input.cash.as_deref(), "cash")?;
                let currency = index.commodity(cash.account.commodity)?.clone();
                let total = need_total(input, &currency, &mut details)?;
                let income = money_account(index, input.income.as_deref(), "income")?;
                same_currency(index, income, &currency)?;
                let withheld = withheld(index, input, &currency, &mut details)?;
                let kept = match withheld {
                    Some((amount, _)) if amount > total => {
                        return Err(AppError::TradeAmount { field: "withheld" });
                    }
                    Some((amount, _)) => Amount::from_minor(total.minor() - amount.minor()),
                    None => total,
                };
                details.cash = Some(cash.account.id.to_string());
                details.income = Some(income.account.id.to_string());
                let mut lines = vec![
                    Line::new(account, Amount::ZERO, Amount::ZERO),
                    Line::new(cash.account.id, kept, kept),
                ];
                if let Some((amount, to)) = withheld {
                    lines.push(Line::new(to, amount, amount));
                }
                lines.push(Line::new(income.account.id, negate(total)?, negate(total)?));
                (currency, lines)
            }
            TradeKind::Reinvest => {
                let bought = need_shares(input, &security)?;
                shares = Some(bought);
                let income = money_account(index, input.income.as_deref(), "income")?;
                let currency = index.commodity(income.account.commodity)?.clone();
                let gross = gross(input, bought, &security, &currency, &mut details)?;
                let fees = fees(input, &currency, &mut details)?;
                let cost = add(gross, fees)?;
                let withheld = withheld(index, input, &currency, &mut details)?;
                let earned = match withheld {
                    Some((amount, _)) => add(cost, amount)?,
                    None => cost,
                };
                details.income = Some(income.account.id.to_string());
                let mut lines = vec![Line::new(account, bought, cost)];
                if let Some((amount, to)) = withheld {
                    lines.push(Line::new(to, amount, amount));
                }
                lines.push(Line::new(
                    income.account.id,
                    negate(earned)?,
                    negate(earned)?,
                ));
                (currency, lines)
            }
            TradeKind::ReturnOfCapital => {
                let cash = money_account(index, input.cash.as_deref(), "cash")?;
                let currency = index.commodity(cash.account.commodity)?.clone();
                let total = need_total(input, &currency, &mut details)?;
                details.cash = Some(cash.account.id.to_string());
                let lines = vec![
                    Line::new(account, Amount::ZERO, negate(total)?),
                    Line::new(cash.account.id, total, total),
                ];
                (currency, lines)
            }
            TradeKind::Move => {
                let moving = need_shares(input, &security)?;
                shares = Some(moving);
                let to = match input.to_account.as_deref().map(str::trim) {
                    None | Some("") => {
                        return Err(AppError::TradeNeeds {
                            field: "to_account",
                        });
                    }
                    Some(reference) => index.resolve(reference)?,
                };
                if to.account.id == account || to.account.commodity != security.id {
                    return Err(AppError::TradeMoveAccount {
                        account: path(index, to.account.id),
                    });
                }
                details.to_account = Some(to.account.id.to_string());
                to_account = Some(to.account.id);
                // The value is what the moved lots cost, set once they are worked out.
                let currency = index.commodity(book.base_currency)?.clone();
                let lines = vec![
                    Line::new(account, negate(moving)?, Amount::ZERO),
                    Line::new(to.account.id, moving, Amount::ZERO),
                ];
                (currency, lines)
            }
            TradeKind::Split => {
                let (new, old) = ratio(input.ratio_new.as_deref(), input.ratio_old.as_deref())?
                    .ok_or(AppError::TradeNeeds { field: "ratio" })?;
                let held = before.held(account);
                if held <= 0 {
                    return Err(AppError::TradeNothingHeld {
                        account: path(index, account),
                    });
                }
                let paid = input
                    .total
                    .as_deref()
                    .is_some_and(|total| !total.trim().is_empty());
                // The shares round down. Cash in lieu pays for whatever falls short of a whole
                // share; without it, they keep the places the security has.
                let exact = i128::from(held) * i128::from(new) / i128::from(old);
                let whole = i128::from(security.scale.units_per_whole());
                let after = i64::try_from(if paid { exact - exact % whole } else { exact })
                    .map_err(|_| AppError::Transaction(TransactionError::Overflow))?;
                let change = Amount::from_minor(after - held);
                details.ratio_new = Some(new.to_string());
                details.ratio_old = Some(old.to_string());
                made = Some(format!("Split {new} for {old} {}", security.code));
                event_kind = EventKind::Split {
                    ratio: Some((new, old)),
                };
                if paid {
                    // Cash in lieu of the fraction, apart from the shares, which have no value.
                    let cash = money_account(index, input.cash.as_deref(), "cash")?;
                    let currency = index.commodity(cash.account.commodity)?.clone();
                    let total = need_total(input, &currency, &mut details)?;
                    details.cash = Some(cash.account.id.to_string());
                    let lines = vec![
                        Line::new(account, change, Amount::ZERO),
                        Line::new(account, Amount::ZERO, negate(total)?),
                        Line::new(cash.account.id, total, total),
                    ];
                    (currency, lines)
                } else {
                    if change.is_zero() {
                        return Err(AppError::TradeRatio);
                    }
                    let currency = index.commodity(book.base_currency)?.clone();
                    (currency, vec![Line::new(account, change, Amount::ZERO)])
                }
            }
            TradeKind::Merger | TradeKind::SpinOff => {
                let to = other_security(index, input, account, &security)?;
                let new_security = index.commodity(to.account.commodity)?.clone();
                let received = need_shares(input, &new_security)?;
                details.shares = Some(received.to_decimal(new_security.scale));
                details.to_account = Some(to.account.id.to_string());
                to_account = Some(to.account.id);
                let held = before.held(account);
                if held <= 0 {
                    return Err(AppError::TradeNothingHeld {
                        account: path(index, account),
                    });
                }
                let open: Vec<&Lot> = before.open_in(account).collect();
                let lots_currency = match open
                    .iter()
                    .map(|lot| lot.currency)
                    .collect::<HashSet<_>>()
                    .into_iter()
                    .collect::<Vec<_>>()[..]
                {
                    [only] => Some(only),
                    _ => None,
                };
                let carried: i64 = open.iter().map(|lot| lot.left_cost).sum();
                if input.kind == TradeKind::Merger {
                    made = Some(format!(
                        "Merger of {} into {}",
                        security.code, new_security.code
                    ));
                    event_kind = EventKind::Merger;
                    let paid = input
                        .total
                        .as_deref()
                        .is_some_and(|total| !total.trim().is_empty());
                    let (currency, cash) = if paid {
                        let cash = money_account(index, input.cash.as_deref(), "cash")?;
                        let currency = index.commodity(cash.account.commodity)?.clone();
                        let total = need_total(input, &currency, &mut details)?;
                        details.cash = Some(cash.account.id.to_string());
                        (currency, Some((cash.account.id, total)))
                    } else {
                        let currency = lots_currency.unwrap_or(book.base_currency);
                        (index.commodity(currency)?.clone(), None)
                    };
                    // What the new shares are worth sets the part of the cost the money takes.
                    let new_value = match input.price.as_deref().map(str::trim) {
                        Some(text) if !text.is_empty() => {
                            let price = Price::parse_decimal(text)?;
                            details.price = Some(text.to_owned());
                            price.value_of(
                                received,
                                new_security.scale,
                                currency.scale,
                                Rounding::HalfAwayFromZero,
                            )?
                        }
                        _ if cash.is_some() => {
                            return Err(AppError::TradeNeeds { field: "price" });
                        }
                        _ if lots_currency == Some(currency.id) => Amount::from_minor(carried),
                        _ => Amount::ZERO,
                    };
                    let paid_out = cash.map_or(Amount::ZERO, |(_, total)| total);
                    let mut lines = vec![
                        Line::new(
                            account,
                            Amount::from_minor(-held),
                            negate(add(new_value, paid_out)?)?,
                        ),
                        Line::new(to.account.id, received, new_value),
                    ];
                    if let Some((cash, total)) = cash {
                        lines.push(Line::new(cash, total, total));
                    }
                    (currency, lines)
                } else {
                    made = Some(format!(
                        "Spin-off of {} from {}",
                        new_security.code, security.code
                    ));
                    let text = input
                        .cost_share
                        .as_deref()
                        .map(str::trim)
                        .filter(|text| !text.is_empty())
                        .ok_or(AppError::TradeNeeds {
                            field: "cost_share",
                        })?;
                    let (part, whole) = portion(text)?;
                    details.cost_share = Some(text.to_owned());
                    event_kind = EventKind::SpinOff {
                        portion: Some((part, whole)),
                    };
                    let currency = lots_currency.unwrap_or(book.base_currency);
                    let passing = Amount::from_minor(carried)
                        .share(part, whole, Rounding::HalfAwayFromZero)
                        .unwrap_or(Amount::ZERO);
                    let lines = vec![
                        Line::new(account, Amount::ZERO, negate(passing)?),
                        Line::new(to.account.id, received, passing),
                    ];
                    (index.commodity(currency)?.clone(), lines)
                }
            }
        };
        if let Some(shares) = shares {
            details.shares = Some(shares.to_decimal(security.scale));
        }

        let acquired = match (input.kind, input.acquired.as_deref().map(str::trim)) {
            (TradeKind::Opening, Some(text)) if !text.is_empty() => {
                let acquired = parse_date(text)?;
                if acquired > date {
                    return Err(AppError::TradeAcquired);
                }
                details.acquired = Some(acquired.to_string());
                (acquired < date).then_some(acquired)
            }
            _ => None,
        };

        let mut choices = Vec::new();
        if input.kind.takes_lots() {
            for choice in &input.lots {
                let lot: SplitId = choice.lot.trim().parse()?;
                let shares = Amount::parse_decimal(choice.shares.trim(), security.scale)?;
                match shares.minor() {
                    0 => {}
                    taken if taken < 0 => return Err(AppError::TradeAmount { field: "shares" }),
                    taken => choices.push((lot, taken)),
                }
            }
        }

        let memo = input.memo.as_deref().map(str::trim);
        let splits = splits_of(&lines, editing, memo, || {
            SplitId::from_uuid(self.environment.new_uuid())
        });
        let description = tidy(input.description.clone())
            .or(made)
            .unwrap_or_else(|| made_description(input.kind, shares, &security));
        let transaction = Transaction {
            id: editing.map_or_else(
                || TransactionId::from_uuid(self.environment.new_uuid()),
                |existing| existing.id,
            ),
            post_date: date,
            currency: currency.id,
            description,
            number: editing.and_then(|existing| existing.number.clone()),
            notes: editing
                .map(|existing| existing.notes.clone())
                .unwrap_or_default(),
            splits,
        };
        let kept = editing.map(accounts_of).unwrap_or_default();
        validate(&transaction, index, &currency, &kept)?;

        Ok(Planned {
            kind: input.kind,
            transaction,
            account,
            security,
            currency,
            method,
            choices,
            acquired,
            details,
            event_kind,
            to_account,
        })
    }

    /// How an account works out cost: its own way, or else the book's.
    fn method_of(&self, account: AccountId) -> Result<Method, AppError> {
        let read = self.store.read();
        let book = Method::from_stored(&read.book_investing()?.cost_basis).unwrap_or_default();
        Ok(read
            .accounts_investing()?
            .get(&account)
            .and_then(|setting| setting.cost_basis.as_deref())
            .and_then(Method::from_stored)
            .unwrap_or(book))
    }

    /// The rows that keep a trade's chosen lots.
    fn choice_rows(&self, planned: &Planned) -> Vec<LotChoiceRow> {
        let split = planned.share_split().id;
        planned
            .choices
            .iter()
            .map(|(lot, quantity)| LotChoiceRow {
                id: LotChoiceId::from_uuid(self.environment.new_uuid()),
                txn: planned.transaction.id,
                split,
                lot_split: *lot,
                quantity: *quantity,
            })
            .collect()
    }
}

/// What the register of an account holding a security shows beside the shares.
pub(crate) struct Traded {
    pub(crate) value: String,
    pub(crate) currency: CommodityView,
    pub(crate) price: Option<String>,
    pub(crate) kind: Option<TradeKind>,
    /// Marked as the trade after it was typed or brought in.
    pub(crate) marked: bool,
}

impl App {
    /// For one register row of an account holding a security: what the shares were worth, at
    /// what price, and what kind of trade it was.
    pub(crate) fn traded(
        &self,
        entry: &RegisterEntry,
        account: AccountId,
        security: &Commodity,
        currency: &Commodity,
    ) -> Result<Traded, AppError> {
        let mark = self.store.read().trade(entry.transaction)?;
        let kind = mark
            .as_ref()
            .and_then(|mark| TradeKind::from_code(&mark.kind));
        let marked = mark.as_ref().is_some_and(is_marked);
        let details = mark.and_then(|mark| serde_json::from_str::<Details>(&mark.details).ok());
        // The price as typed, where the trade had one; else the value over the shares, which
        // counts any fees. A split, a spin-off, a dividend or capital returned has no price of
        // its shares, and a merger's typed price is the new shares', for their account alone.
        let implied = || {
            Price::implied(entry.value, currency.scale, entry.quantity, security.scale)
                .ok()
                .map(|price| price.to_decimal(2, 6))
        };
        let typed = details.as_ref().and_then(|details| details.price.clone());
        let price = match kind {
            Some(
                TradeKind::Split
                | TradeKind::SpinOff
                | TradeKind::Dividend
                | TradeKind::ReturnOfCapital,
            ) => None,
            Some(TradeKind::Merger) => {
                let into = details
                    .as_ref()
                    .and_then(|details| details.to_account.as_deref())
                    == Some(account.to_string().as_str());
                if into { typed.or_else(implied) } else { None }
            }
            _ => typed.or_else(implied),
        };
        Ok(Traded {
            value: entry.value.to_decimal(currency.scale),
            currency: CommodityView::from(currency),
            price,
            kind,
            marked,
        })
    }
}

/// Refuses a trade that gives up more shares than are held, or chooses lots it cannot have.
fn refuse(worked: &Worked, index: &AccountIndex) -> Result<(), AppError> {
    let planned = &worked.planned;
    let scale = planned.security.scale;
    if !planned.choices.is_empty() && planned.method != Method::Chosen {
        return Err(AppError::TradeLotsNotChosen {
            account: path(index, planned.account),
        });
    }
    if worked.warnings.contains(&"trade.lots_too_many") {
        let chosen: i64 = planned.choices.iter().map(|(_, shares)| shares).sum();
        return Err(AppError::TradeLots {
            chosen: Amount::from_minor(chosen).to_decimal(scale),
            selling: Amount::from_minor(planned.giving_up()).to_decimal(scale),
        });
    }
    if worked.warnings.contains(&"trade.more_than_held") {
        return Err(AppError::TradeShares {
            held: Amount::from_minor(worked.before.held(planned.account)).to_decimal(scale),
            selling: Amount::from_minor(planned.giving_up()).to_decimal(scale),
        });
    }
    if worked.warnings.contains(&"trade.choices_unmet") {
        return Err(AppError::TradeLotsUnmet);
    }
    Ok(())
}

/// The transactions whose sales gave up more shares than were held, but one.
fn shorts(lots: &Lots, but: TransactionId) -> HashSet<TransactionId> {
    lots.problems
        .iter()
        .filter_map(|problem| match problem {
            Problem::Short { txn, .. } if *txn != but => Some(*txn),
            _ => None,
        })
        .collect()
}

fn preview_view(worked: &Worked, index: &AccountIndex) -> Result<TradePreviewView, AppError> {
    let planned = &worked.planned;
    let security = &planned.security;
    let currency = &planned.currency;
    let id = planned.transaction.id;
    let money = |amount: i64, commodity: grev_domain::CommodityId| -> Result<String, AppError> {
        Ok(Amount::from_minor(amount).to_decimal(index.commodity(commodity)?.scale))
    };
    let shares = |amount: i64| Amount::from_minor(amount).to_decimal(security.scale);

    let splits = planned
        .transaction
        .splits
        .iter()
        .map(|split| {
            let holds = index.commodity_of(split.account)?;
            Ok(TradeSplitView {
                account: index.account_ref(split.account)?,
                shares: (holds.kind != CommodityKind::Currency)
                    .then(|| split.quantity.to_decimal(holds.scale)),
                amount: split.value.to_decimal(currency.scale),
            })
        })
        .collect::<Result<Vec<_>, AppError>>()?;

    let disposals: Vec<&Disposal> = worked
        .after
        .disposals
        .iter()
        .filter(|disposal| disposal.sale == id && disposal.account == planned.account)
        .collect();
    let mut parts = Vec::new();
    for disposal in &disposals {
        parts.push(TradePartView {
            lot: disposal.lot.map(|lot| lot.to_string()),
            acquired: disposal.acquired.map(|date| date.to_string()),
            shares: shares(disposal.quantity),
            cost: money(disposal.cost, disposal.cost_currency)?,
            proceeds: Some(money(disposal.proceeds, disposal.currency)?),
            gain: disposal
                .gain()
                .map(|gain| money(gain, disposal.currency))
                .transpose()?,
            term: disposal
                .acquired
                .filter(|_| worked.us)
                .map(|acquired| term(acquired, disposal.date).into()),
        });
    }
    // The lots a move, merger or spin-off brings into the other account, in its security.
    let mut carried = Vec::new();
    let mut into = None;
    if planned.kind.carries_lots()
        && let Some(to) = planned.to_account
    {
        let holds = index.commodity_of(to)?;
        for lot in worked
            .after
            .lots
            .iter()
            .filter(|lot| lot.opened == id && lot.account == to)
        {
            carried.push(TradePartView {
                lot: Some(lot.id.to_string()),
                acquired: Some(lot.acquired.to_string()),
                shares: Amount::from_minor(lot.quantity).to_decimal(holds.scale),
                cost: money(lot.cost, lot.currency)?,
                proceeds: None,
                gain: None,
                term: None,
            });
        }
        into = Some(CommodityView::from(holds));
    }
    let (proceeds, cost, gain) = if disposals.is_empty() {
        (None, None, None)
    } else {
        let proceeds: i64 = disposals.iter().map(|disposal| disposal.proceeds).sum();
        let one_currency = disposals
            .iter()
            .all(|disposal| disposal.cost_currency == disposal.currency);
        let cost =
            one_currency.then(|| disposals.iter().map(|disposal| disposal.cost).sum::<i64>());
        (
            Some(money(proceeds, currency.id)?),
            cost.map(|cost| money(cost, currency.id)).transpose()?,
            cost.map(|cost| money(proceeds - cost, currency.id))
                .transpose()?,
        )
    };

    let held_before = worked.before.held(planned.account);
    let change: i64 = planned
        .transaction
        .splits
        .iter()
        .filter(|split| split.account == planned.account)
        .map(|split| split.quantity.minor())
        .sum();
    let open_lots = worked
        .before
        .open_in(planned.account)
        .map(|lot| {
            Ok(OpenLotView {
                lot: lot.id.to_string(),
                acquired: lot.acquired.to_string(),
                shares: shares(lot.left),
                cost: money(lot.left_cost, lot.currency)?,
                currency: CommodityView::from(index.commodity(lot.currency)?),
            })
        })
        .collect::<Result<Vec<_>, AppError>>()?;

    Ok(TradePreviewView {
        description: planned.transaction.description.clone(),
        currency: CommodityView::from(currency),
        security: CommodityView::from(security),
        splits,
        parts,
        carried,
        into,
        proceeds,
        cost,
        gain,
        held_before: shares(held_before),
        held_after: shares(held_before + change),
        method: planned.method.into(),
        open_lots,
        warnings: worked
            .warnings
            .iter()
            .map(|warning| (*warning).to_owned())
            .collect(),
    })
}

/// For a trade marked as an opening position bought before its date: the account holding the
/// shares, and when they were bought.
pub(crate) fn opening_acquired(mark: &TradeRow) -> Option<(AccountId, Date)> {
    if mark.kind != TradeKind::Opening.code() {
        return None;
    }
    let details: Details = serde_json::from_str(&mark.details).ok()?;
    let account = details.account?.parse().ok()?;
    let acquired = details.acquired?.parse().ok()?;
    Some((account, acquired))
}

/// What the lots make of a transaction marked as a split, a merger, a spin-off or a gain posted
/// on its own; `None` for any other mark.
pub(crate) fn event_kind(mark: &TradeRow) -> Option<EventKind> {
    let details: Details = serde_json::from_str(&mark.details).unwrap_or_default();
    match mark.kind.as_str() {
        "split" => Some(EventKind::Split {
            ratio: ratio(details.ratio_new.as_deref(), details.ratio_old.as_deref())
                .ok()
                .flatten(),
        }),
        "merger" => Some(EventKind::Merger),
        "spin_off" => Some(EventKind::SpinOff {
            portion: details
                .cost_share
                .as_deref()
                .and_then(|text| portion(text).ok()),
        }),
        "gain" => Some(EventKind::PostedGain),
        _ => None,
    }
}

/// A ratio of new shares for old, as two whole numbers above nought; `None` where neither is
/// given.
fn ratio(new: Option<&str>, old: Option<&str>) -> Result<Option<(i64, i64)>, AppError> {
    fn given(text: Option<&str>) -> Option<&str> {
        text.map(str::trim).filter(|text| !text.is_empty())
    }
    match (given(new), given(old)) {
        (None, None) => Ok(None),
        (Some(new), Some(old)) => match (new.parse::<i64>(), old.parse::<i64>()) {
            (Ok(new), Ok(old)) if new > 0 && old > 0 => Ok(Some((new, old))),
            _ => Err(AppError::TradeRatio),
        },
        _ => Err(AppError::TradeRatio),
    }
}

/// A percentage of a cost, above nought and at most 100, as a fraction of it.
fn portion(text: &str) -> Result<(i64, i64), AppError> {
    let percent = Price::parse_decimal(text.trim()).map_err(|_| AppError::TradeCostShare)?;
    let (part, whole) = (
        i128::from(percent.numerator()),
        i128::from(percent.denominator()) * 100,
    );
    if part <= 0 || part > whole {
        return Err(AppError::TradeCostShare);
    }
    Ok((
        i64::try_from(part).map_err(|_| AppError::TradeCostShare)?,
        i64::try_from(whole).map_err(|_| AppError::TradeCostShare)?,
    ))
}

/// The account a merger's or spin-off's new shares go to: one holding another security.
fn other_security<'a>(
    index: &'a AccountIndex,
    input: &TradeInput,
    account: AccountId,
    security: &Commodity,
) -> Result<&'a AccountRow, AppError> {
    let to = match input.to_account.as_deref().map(str::trim) {
        None | Some("") => {
            return Err(AppError::TradeNeeds {
                field: "to_account",
            });
        }
        Some(reference) => index.resolve(reference)?,
    };
    let holds_security = index.commodity(to.account.commodity)?.kind != CommodityKind::Currency;
    if to.account.id == account || to.account.commodity == security.id || !holds_security {
        return Err(AppError::TradeOtherSecurity {
            account: path(index, to.account.id),
        });
    }
    Ok(to)
}

impl App {
    /// Says what a transaction typed or brought in is, so its lots follow: a split, a merger, a
    /// spin-off or a move. Its splits are left as they are.
    pub(crate) fn mark_trade(&mut self, request: MarkTrade) -> Result<Done, AppError> {
        let id: TransactionId = request.id.trim().parse()?;
        self.refuse_held(id)?;
        let existing = self.stored_transaction(id)?;
        // A trade entered as one, or a gain joined to its sale, keeps its mark.
        if let Some(mark) = self.store.read().trade(id)?
            && !is_marked(&mark)
        {
            return Err(AppError::TradeMarkKept { kind: mark.kind });
        }
        let index = AccountIndex::load(self.store.read())?;
        // What it does to each account holding a security: its shares and value, added up.
        let mut nets: Vec<(AccountId, grev_domain::CommodityId, i64, i64)> = Vec::new();
        for split in &existing.splits {
            let Some(row) = index.get(split.account) else {
                continue;
            };
            if index.commodity(row.account.commodity)?.kind == CommodityKind::Currency {
                continue;
            }
            match nets.iter_mut().find(|net| net.0 == split.account) {
                Some(net) => {
                    net.2 += split.quantity.minor();
                    net.3 += split.value.minor();
                }
                None => nets.push((
                    split.account,
                    row.account.commodity,
                    split.quantity.minor(),
                    split.value.minor(),
                )),
            }
        }
        let giving = nets.iter().find(|net| net.2 < 0);
        let receiving = nets.iter().find(|net| net.2 > 0);
        let mut details = Details {
            marked: Some(true),
            ..Details::default()
        };
        let (kind, shaped, main) = match request.kind {
            MarkKind::Split => {
                let changing: Vec<_> = nets.iter().filter(|net| net.2 != 0).collect();
                if let Some((new, old)) =
                    ratio(request.ratio_new.as_deref(), request.ratio_old.as_deref())?
                {
                    details.ratio_new = Some(new.to_string());
                    details.ratio_old = Some(old.to_string());
                }
                (
                    "split",
                    changing.len() == 1,
                    changing.first().map(|net| net.0),
                )
            }
            MarkKind::Merger => (
                "merger",
                matches!((giving, receiving), (Some(from), Some(into)) if from.1 != into.1),
                giving.map(|net| net.0),
            ),
            MarkKind::SpinOff => {
                let from = nets.iter().find(|net| net.2 == 0 && net.3 < 0);
                if let Some(text) = request.cost_share.as_deref().map(str::trim)
                    && !text.is_empty()
                {
                    portion(text)?;
                    details.cost_share = Some(text.to_owned());
                }
                (
                    "spin_off",
                    matches!((from, receiving), (Some(from), Some(into)) if from.1 != into.1),
                    from.map(|net| net.0),
                )
            }
            MarkKind::Move => (
                "move",
                matches!((giving, receiving), (Some(from), Some(into)) if from.1 == into.1),
                giving.map(|net| net.0),
            ),
            MarkKind::None => ("", true, None),
        };
        if !shaped {
            return Err(AppError::TradeMarkShape { kind });
        }
        details.account = main.map(|account| account.to_string());
        if kind == "move" {
            details.to_account = receiving.map(|net| net.0.to_string());
        }
        let new = self.change(commands::TRADE_MARK, &existing.description);
        let committed = self.store.write(&new, |writer| {
            if kind.is_empty() {
                writer.delete_trade(id)
            } else {
                writer.put_trade(&TradeRow {
                    id,
                    kind: kind.to_owned(),
                    details: serde_json::to_string(&details).unwrap_or_else(|_| "{}".to_owned()),
                })
            }
        })?;
        Ok((
            CommandResult::TradeMarked(Created { id: id.to_string() }),
            committed.change_set,
            committed.tables,
        ))
    }
}

impl From<grev_invest::Term> for crate::api::Term {
    fn from(term: grev_invest::Term) -> Self {
        match term {
            grev_invest::Term::Short => crate::api::Term::Short,
            grev_invest::Term::Long => crate::api::Term::Long,
        }
    }
}

/// The mark that says what a transaction was entered as.
fn mark_of(planned: &Planned) -> TradeRow {
    TradeRow {
        id: planned.transaction.id,
        kind: planned.kind.code().to_owned(),
        details: serde_json::to_string(&planned.details).unwrap_or_else(|_| "{}".to_owned()),
    }
}

/// A transaction as the lots see it.
fn event_of(transaction: &Transaction, kind: EventKind) -> Event {
    Event {
        kind,
        id: transaction.id,
        date: transaction.post_date,
        currency: transaction.currency,
        legs: transaction
            .splits
            .iter()
            .map(|split| Leg {
                id: split.id,
                account: split.account,
                quantity: split.quantity.minor(),
                value: split.value.minor(),
            })
            .collect(),
    }
}

/// Whether two transactions move the same amounts through the same accounts, in the same
/// currency, on the same day.
fn same_splits(a: &Transaction, b: &Transaction) -> bool {
    let moves = |transaction: &Transaction| {
        let mut moves: Vec<(AccountId, i64, i64)> = transaction
            .splits
            .iter()
            .map(|split| (split.account, split.quantity.minor(), split.value.minor()))
            .collect();
        moves.sort();
        moves
    };
    a.post_date == b.post_date && a.currency == b.currency && moves(a) == moves(b)
}

/// The trade's lines as splits. In an edit, each takes the id, action and reconcile state of
/// the old split in the same account moving the same way, so that the lots and choices naming
/// it still do. The memo given goes on the split that moves the shares.
fn splits_of(
    lines: &[Line],
    editing: Option<&Transaction>,
    memo: Option<&str>,
    mut new_id: impl FnMut() -> SplitId,
) -> Vec<Split> {
    let mut unused: Vec<&Split> = editing
        .map(|transaction| transaction.splits.iter().collect())
        .unwrap_or_default();
    lines
        .iter()
        .enumerate()
        .map(|(at, line)| {
            let found = unused
                .iter()
                .position(|old| {
                    old.account == line.account && old.quantity.signum() == line.quantity.signum()
                })
                .or_else(|| unused.iter().position(|old| old.account == line.account));
            let old = found.map(|found| unused.remove(found));
            let memo = match (at, memo) {
                (0, Some(memo)) => memo.to_owned(),
                _ => old.map(|old| old.memo.clone()).unwrap_or_default(),
            };
            Split {
                id: old.map_or_else(&mut new_id, |old| old.id),
                account: line.account,
                value: Amount::from_minor(line.value),
                quantity: Amount::from_minor(line.quantity),
                memo,
                action: old.map(|old| old.action.clone()).unwrap_or_default(),
                reconcile: old.map_or(ReconcileState::Unreconciled, |old| old.reconcile),
            }
        })
        .collect()
}

/// The description a trade gets when none is given.
fn made_description(kind: TradeKind, shares: Option<Amount>, security: &Commodity) -> String {
    let code = &security.code;
    let shares = shares
        .map(|shares| plain(shares, security.scale))
        .unwrap_or_default();
    match kind {
        TradeKind::Buy => format!("Buy {shares} {code}"),
        TradeKind::Sell => format!("Sell {shares} {code}"),
        TradeKind::Dividend => format!("Dividend {code}"),
        TradeKind::Reinvest => format!("Dividend reinvested in {shares} {code}"),
        TradeKind::ReturnOfCapital => format!("Return of capital {code}"),
        TradeKind::Opening => format!("Opening position {shares} {code}"),
        TradeKind::Move => format!("Move {shares} {code}"),
        TradeKind::Split => format!("Split {code}"),
        TradeKind::Merger => format!("Merger of {code}"),
        TradeKind::SpinOff => format!("Spin-off from {code}"),
    }
}

/// An amount as decimal text without the zeros that end it.
fn plain(amount: Amount, scale: Scale) -> String {
    let text = amount.to_decimal(scale);
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        text
    }
}

fn path(index: &AccountIndex, account: AccountId) -> String {
    index.path_of(account).unwrap_or_default().to_owned()
}

/// An account the trade's money comes from or goes to: one that holds a currency.
fn money_account<'a>(
    index: &'a AccountIndex,
    reference: Option<&str>,
    field: &'static str,
) -> Result<&'a AccountRow, AppError> {
    let reference = reference
        .map(str::trim)
        .filter(|reference| !reference.is_empty())
        .ok_or(AppError::TradeNeeds { field })?;
    let row = index.resolve(reference)?;
    if index.commodity(row.account.commodity)?.kind != CommodityKind::Currency {
        return Err(AppError::TradeCashAccount {
            account: path(index, row.account.id),
        });
    }
    Ok(row)
}

fn same_currency(
    index: &AccountIndex,
    row: &AccountRow,
    currency: &Commodity,
) -> Result<(), AppError> {
    if row.account.commodity != currency.id {
        return Err(AppError::TradeCurrency {
            account: path(index, row.account.id),
            currency: currency.code.clone(),
        });
    }
    Ok(())
}

/// A figure typed for the trade, or nothing when it was left empty.
fn figure(text: Option<&str>, scale: Scale) -> Result<Option<Amount>, AppError> {
    match text.map(str::trim) {
        None | Some("") => Ok(None),
        Some(text) => Ok(Some(Amount::parse_decimal(text, scale)?)),
    }
}

fn need_shares(input: &TradeInput, security: &Commodity) -> Result<Amount, AppError> {
    match figure(input.shares.as_deref(), security.scale)? {
        None => Err(AppError::TradeNeeds { field: "shares" }),
        Some(shares) if shares.minor() <= 0 => Err(AppError::TradeAmount { field: "shares" }),
        Some(shares) => Ok(shares),
    }
}

fn need_total(
    input: &TradeInput,
    currency: &Commodity,
    details: &mut Details,
) -> Result<Amount, AppError> {
    match figure(input.total.as_deref(), currency.scale)? {
        None => Err(AppError::TradeNeeds { field: "total" }),
        Some(total) if total.minor() <= 0 => Err(AppError::TradeAmount { field: "total" }),
        Some(total) => {
            details.total = Some(total.to_decimal(currency.scale));
            Ok(total)
        }
    }
}

/// The money for the shares before fees: the total given, or else the shares at the price,
/// rounded half away from nought.
fn gross(
    input: &TradeInput,
    shares: Amount,
    security: &Commodity,
    currency: &Commodity,
    details: &mut Details,
) -> Result<Amount, AppError> {
    if let Some(total) = figure(input.total.as_deref(), currency.scale)? {
        if total.minor() <= 0 {
            return Err(AppError::TradeAmount { field: "total" });
        }
        details.total = Some(total.to_decimal(currency.scale));
        return Ok(total);
    }
    let price = match input.price.as_deref().map(str::trim) {
        None | Some("") => return Err(AppError::TradeNeeds { field: "price" }),
        Some(text) => {
            let price = Price::parse_decimal(text)?;
            // Kept as typed, less any zeros that end it: 187.4500 is 187.45.
            let kept = if text.contains('.') {
                text.trim_end_matches('0').trim_end_matches('.')
            } else {
                text
            };
            details.price = Some(kept.to_owned());
            price
        }
    };
    Ok(price.value_of(
        shares,
        security.scale,
        currency.scale,
        Rounding::HalfAwayFromZero,
    )?)
}

fn fees(
    input: &TradeInput,
    currency: &Commodity,
    details: &mut Details,
) -> Result<Amount, AppError> {
    match figure(input.fees.as_deref(), currency.scale)? {
        None => Ok(Amount::ZERO),
        Some(fees) if fees.is_negative() => Err(AppError::TradeAmount { field: "fees" }),
        Some(fees) => {
            if !fees.is_zero() {
                details.fees = Some(fees.to_decimal(currency.scale));
            }
            Ok(fees)
        }
    }
}

/// Tax withheld from a dividend, with the account it goes to: nothing when none was.
fn withheld(
    index: &AccountIndex,
    input: &TradeInput,
    currency: &Commodity,
    details: &mut Details,
) -> Result<Option<(Amount, AccountId)>, AppError> {
    let amount = match figure(input.withheld.as_deref(), currency.scale)? {
        None => return Ok(None),
        Some(amount) if amount.is_negative() => {
            return Err(AppError::TradeAmount { field: "withheld" });
        }
        Some(amount) if amount.is_zero() => return Ok(None),
        Some(amount) => amount,
    };
    let to = money_account(index, input.withheld_account.as_deref(), "withheld_account")?;
    same_currency(index, to, currency)?;
    details.withheld = Some(amount.to_decimal(currency.scale));
    details.withheld_account = Some(to.account.id.to_string());
    Ok(Some((amount, to.account.id)))
}

fn add(a: Amount, b: Amount) -> Result<Amount, AppError> {
    a.checked_add(b)
        .ok_or(AppError::Transaction(TransactionError::Overflow))
}

fn negate(amount: Amount) -> Result<Amount, AppError> {
    amount
        .checked_neg()
        .ok_or(AppError::Transaction(TransactionError::Overflow))
}
