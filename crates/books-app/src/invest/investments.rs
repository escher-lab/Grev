//! The Investments screen and a security's page: what is held, what it cost and is worth, what
//! it has made, and what needs looking at.
//!
//! Figures are in the book's currency. A holding priced in another is converted into it, its
//! value at the rate on the day and its cost at the rate on the day each lot came into its
//! account, as the statements convert them; one with no rate is shown in its own currency, and
//! left out of the totals and the returns.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use books_domain::{
    AccountId, AccountKind, Amount, Commodity, CommodityId, CommodityKind, Date, Price, Rounding,
    Scale, TransactionId,
};
use books_invest::{EventKind, Fixed, Lot, Problem, term, wash_sales, work_out};
use books_store::PriceRow;
use jiff::ToSpan;
use jiff::civil::Weekday;

use crate::accounts::AccountIndex;
use crate::actions::parse_date;
use crate::api::{
    AccountInvestingView, CommodityView, InvestmentAttention, InvestmentGroup, InvestmentRow,
    InvestmentTiles, InvestmentTotal, InvestmentsQuery, InvestmentsView, LeftOut, LotsQuery,
    PerformanceQuery, PerformanceView, PricePoint, PriceStatus, ScheduleDay, SecurityLot,
    SecurityPageQuery, SecurityPageView, SecurityTrade, TradeKind,
};
use crate::app::App;
use crate::convert::lots_opened;
use crate::error::AppError;
use crate::invest::lots::WorkedOut;
use crate::invest::performance::{History, PriceBook};
use crate::invest::{commodities_by_id, price_text, price_view};

/// How many of a security's trades its page shows, newest first.
const TRADES_SHOWN: usize = 100;

/// How many working days a price may be before it is called old.
const OLD_AFTER: i64 = 5;

/// A sale whose gain GnuCash posted differs from the gain its lots give.
pub(crate) struct GainDiffers {
    pub(crate) sale: TransactionId,
    pub(crate) date: Date,
    pub(crate) description: String,
    pub(crate) currency: CommodityId,
    pub(crate) posted: i64,
    pub(crate) worked: i64,
}

/// The holdings' figures, as they are worked out before they are put into words.
struct Holding {
    account: AccountId,
    group: Option<AccountId>,
    security: CommodityId,
    shares: i64,
    price: Option<PriceRow>,
    status: Option<PriceStatus>,
    value: Option<i64>,
    /// The value's currency: the price's.
    currency: Option<CommodityId>,
    cost: Option<(i64, CommodityId)>,
    /// Its value and cost in the book's currency, where they convert.
    worth: Option<i64>,
    cost_worth: Option<i64>,
}

fn money(amount: i64, scale: Scale) -> String {
    Amount::from_minor(amount).to_decimal(scale)
}

/// `part` over `whole` as a percentage to one place, where `whole` is above nought.
fn percent(part: i64, whole: i64) -> Option<String> {
    (whole > 0)
        .then(|| Fixed::ratio(i128::from(part), i128::from(whole)))
        .flatten()
        .map(|ratio| ratio.percent(1))
}

/// How many working days, Monday to Friday, come after `from` up to and including `to`.
fn working_days(from: Date, to: Date) -> i64 {
    let mut count = 0;
    let mut day = from;
    while day < to {
        match day.checked_add(1.day()) {
            Ok(next) => day = next,
            Err(_) => break,
        }
        if !matches!(day.weekday(), Weekday::Saturday | Weekday::Sunday) {
            count += 1;
        }
        if count > OLD_AFTER {
            break;
        }
    }
    count
}

impl App {
    /// The day a query asks about, or today.
    fn day_asked(&self, text: Option<&str>) -> Result<Date, AppError> {
        match text.map(str::trim) {
            Some(text) if !text.is_empty() => parse_date(text),
            _ => self.today(&ScheduleDay { today: None }),
        }
    }

    /// The lots as they stood at the end of a day: those worked out for the whole book where
    /// nothing in it comes later, else worked out again from what came before.
    pub(crate) fn worked_as_of(&self, day: Date) -> Result<Arc<WorkedOut>, AppError> {
        let worked = self.worked_out()?;
        if worked
            .inputs
            .events
            .last()
            .is_none_or(|event| event.date <= day)
        {
            return Ok(worked);
        }
        let mut inputs = worked.inputs.clone();
        inputs.events.retain(|event| event.date <= day);
        let lots = work_out(&inputs);
        Ok(Arc::new(WorkedOut { inputs, lots }))
    }

    /// The Investments screen: kept until the book changes, for the day and choice asked.
    pub fn investments_view(&self, query: &InvestmentsQuery) -> Result<InvestmentsView, AppError> {
        let change = self.store.read().latest_change()?;
        let day = self.day_asked(query.as_of.as_deref())?;
        let key = (change, day, query.show_sold);
        if let Some((kept, view)) = self.investments.borrow().as_ref()
            && *kept == key
        {
            return Ok(view.clone());
        }
        let view = self.work_out_investments(day, query.show_sold)?;
        *self.investments.borrow_mut() = Some((key, view.clone()));
        Ok(view)
    }

    fn work_out_investments(
        &self,
        day: Date,
        show_sold: bool,
    ) -> Result<InvestmentsView, AppError> {
        let book = self.book()?;
        let index = AccountIndex::load(self.store.read())?;
        let base = index.commodity(book.base_currency)?.clone();
        let year = book.year_start.year_of(day);
        let before_year = year.from.checked_sub(1.day()).unwrap_or(year.from);
        let worked = self.worked_as_of(day)?;
        let lots = &worked.lots;
        let read = self.store.read();
        let us = read.book_investing()?.tax_rules == "us";
        let commodities = commodities_by_id(self)?;
        let currencies: Vec<CommodityId> = index
            .currencies(base.id)
            .iter()
            .map(|currency| currency.id)
            .collect();
        let rates = self.rates(&index, &base)?;

        // Each holding on the day, in the chart's order.
        let mut holdings: Vec<Holding> = Vec::new();
        for (row, _) in index.in_order() {
            let account = row.account.id;
            let Some(holding) = worked.inputs.holdings.get(&account) else {
                continue;
            };
            let open: Vec<&Lot> = lots.open_in(account).collect();
            let shares = lots.held(account);
            let ever = lots.lots.iter().any(|lot| lot.account == account);
            if shares == 0 && open.is_empty() && !(show_sold && ever) {
                continue;
            }
            let lot_currencies: HashSet<CommodityId> =
                open.iter().map(|lot| lot.currency).collect();
            let cost_currency = match lot_currencies.into_iter().collect::<Vec<_>>()[..] {
                [only] => Some(only),
                _ => None,
            };
            let cost = cost_currency
                .map(|currency| (open.iter().map(|lot| lot.left_cost).sum::<i64>(), currency));
            // The price in what the shares cost, else in the book's currency, else the latest in
            // any currency.
            let mut price = None;
            for currency in cost_currency.into_iter().chain([base.id]) {
                if let Some(found) = read.price_on(holding.commodity, currency, day)? {
                    price = Some(found);
                    break;
                }
            }
            if price.is_none() {
                for currency in &currencies {
                    if let Some(found) = read.price_on(holding.commodity, *currency, day)?
                        && price
                            .as_ref()
                            .is_none_or(|kept: &PriceRow| found.date > kept.date)
                    {
                        price = Some(found);
                    }
                }
            }
            let security = index.commodity(holding.commodity)?;
            let value = match &price {
                Some(found) => Some(
                    found
                        .price
                        .value_of(
                            Amount::from_minor(shares),
                            security.scale,
                            index.commodity(found.currency)?.scale,
                            Rounding::HalfAwayFromZero,
                        )?
                        .minor(),
                ),
                None => None,
            };
            let status = match &price {
                None if shares != 0 => Some(PriceStatus::Missing),
                Some(found) if shares != 0 && working_days(found.date, day) > OLD_AFTER => {
                    Some(PriceStatus::Old)
                }
                _ => None,
            };
            // In the book's currency: the value at the day's rate, each lot's cost at the rate on
            // the day it came into the account.
            let worth = match &price {
                Some(found) => {
                    rates.value_at(found.price, found.currency, shares, security.scale, day)
                }
                None => (shares == 0).then_some(0),
            };
            let cost_worth = open.iter().try_fold(0_i64, |sum, lot| {
                rates
                    .convert(lot.left_cost, lot.currency, lot.opened_on)
                    .and_then(|cost| sum.checked_add(cost))
            });
            holdings.push(Holding {
                account,
                group: row.account.parent,
                security: holding.commodity,
                shares,
                currency: price.as_ref().map(|found| found.currency),
                price,
                status,
                value,
                cost,
                worth: worth.filter(|_| cost_worth.is_some()),
                cost_worth: cost_worth.filter(|_| worth.is_some()),
            });
        }

        // The cash the accounts above them hold themselves, on the day and before the year.
        let parents: HashSet<AccountId> = holdings.iter().filter_map(|held| held.group).collect();
        let balances = self.balances(&index, &[before_year, day], "")?;
        let cash_of = |parent: AccountId, column: usize| -> Option<i64> {
            let row = index.get(parent)?;
            let holds_base = row.account.commodity == base.id && !row.account.placeholder;
            let balance = balances
                .get(&parent)
                .and_then(|columns| columns.get(column))?;
            (holds_base && *balance != 0)
                .then(|| i64::try_from(*balance).ok())
                .flatten()
        };

        // The totals, in the book's currency; holdings with no rate to convert by are left out.
        let in_base = |held: &Holding| held.worth.is_some();
        let mut total_value: i64 = parents
            .iter()
            .filter_map(|parent| cash_of(*parent, 1))
            .sum();
        let mut total_cost: i64 = 0;
        let mut total_gain: i64 = 0;
        let mut left_out: BTreeMap<String, (CommodityView, u32)> = BTreeMap::new();
        for held in &holdings {
            if let (Some(worth), Some(cost)) = (held.worth, held.cost_worth) {
                total_value += worth;
                total_cost += cost;
                total_gain += worth - cost;
            } else if let Some(currency) = held.currency {
                let view = CommodityView::from(index.commodity(currency)?);
                left_out.entry(view.code.clone()).or_insert((view, 0)).1 += 1;
            }
        }

        let row_view = |held: &Holding| -> Result<InvestmentRow, AppError> {
            let security = index.commodity(held.security)?;
            let (value, cost, currency) = match (held.worth, held.cost_worth) {
                (Some(worth), Some(cost)) => (Some(worth), Some(cost), Some(&base)),
                _ => {
                    // Left out: in its own currency, as far as it goes.
                    let currency = held.currency.map(|id| index.commodity(id)).transpose()?;
                    let cost = held
                        .cost
                        .filter(|(_, currency)| Some(*currency) == held.currency)
                        .map(|(cost, _)| cost);
                    (held.value, cost, currency)
                }
            };
            let scale = currency.map_or(base.scale, |currency| currency.scale);
            Ok(InvestmentRow {
                account: index.account_ref(held.account)?,
                security: CommodityView::from(security),
                shares: Amount::from_minor(held.shares).to_decimal(security.scale),
                price: held.price.as_ref().map(|row| price_view(row, &commodities)),
                price_status: held.status,
                currency: currency.map(CommodityView::from),
                value: value.map(|value| money(value, scale)),
                cost: cost.map(|cost| money(cost, scale)),
                gain: cost
                    .zip(value)
                    .map(|(cost, value)| money(value - cost, scale)),
                gain_percent: cost
                    .zip(value)
                    .and_then(|(cost, value)| percent(value - cost, cost)),
                share: held
                    .worth
                    .filter(|_| in_base(held))
                    .and_then(|worth| percent(worth, total_value)),
            })
        };

        // The groups, in the order their first holding comes.
        let mut groups: Vec<InvestmentGroup> = Vec::new();
        let mut placed: HashMap<Option<AccountId>, usize> = HashMap::new();
        // Each group's value, cost and gain, and whether anything in it is in the book's currency.
        let mut sums: Vec<(i64, i64, i64, bool)> = Vec::new();
        for held in &holdings {
            let at = *placed.entry(held.group).or_insert_with(|| {
                groups.push(InvestmentGroup {
                    account: held.group.and_then(|parent| index.account_ref(parent).ok()),
                    cash: held
                        .group
                        .and_then(|parent| cash_of(parent, 1))
                        .map(|cash| money(cash, base.scale)),
                    rows: Vec::new(),
                    value: None,
                    cost: None,
                    gain: None,
                });
                let cash = held.group.and_then(|parent| cash_of(parent, 1));
                sums.push((cash.unwrap_or(0), 0, 0, cash.is_some()));
                groups.len() - 1
            });
            groups[at].rows.push(row_view(held)?);
            if let (Some(worth), Some(cost)) = (held.worth, held.cost_worth) {
                sums[at].3 = true;
                sums[at].0 += worth;
                sums[at].1 += cost;
                sums[at].2 += worth - cost;
            }
        }
        for (group, (value, cost, gain, counted)) in groups.iter_mut().zip(sums) {
            if counted {
                group.value = Some(money(value, base.scale));
                group.cost = Some(money(cost, base.scale));
                group.gain = Some(money(gain, base.scale));
            }
        }

        // This year's figures, from the holdings counted in the book's currency.
        let counted: HashSet<AccountId> = worked
            .inputs
            .holdings
            .keys()
            .copied()
            .filter(|account| {
                holdings
                    .iter()
                    .find(|held| held.account == *account)
                    .is_none_or(in_base)
            })
            .collect();
        let history = History::of(&worked, &index, &read, &counted, &rates, day)?;
        let prices = PriceBook::load(&read, history.securities(), &rates, Some(before_year), day)?;
        let year_figures = history.period(year.from, day, &prices);
        let cash_before: i64 = parents
            .iter()
            .filter_map(|parent| cash_of(*parent, 0))
            .sum();
        let opened = lots_opened(lots);
        let realized: i64 = lots
            .disposals
            .iter()
            .filter(|disposal| {
                counted.contains(&disposal.account)
                    && disposal.date >= year.from
                    && disposal.date <= day
            })
            .filter_map(|disposal| {
                let came_in = disposal
                    .lot
                    .and_then(|lot| opened.get(&(disposal.account, lot)).copied())
                    .unwrap_or(disposal.date);
                rates.gain_of(disposal, came_in)
            })
            .sum();
        let tiles = InvestmentTiles {
            value: money(total_value, base.scale),
            value_before: money(year_figures.start_value + cash_before, base.scale),
            cost: money(total_cost, base.scale),
            unrealized: money(total_gain, base.scale),
            realized: money(realized, base.scale),
            income: money(history.income_between(year.from, day), base.scale),
            time_weighted: year_figures.time_weighted.map(|rate| rate.whole.percent(1)),
            money_weighted: year_figures
                .money_weighted
                .map(|rate| rate.whole.percent(1)),
        };

        let attention = self.attention(&worked, &index, &holdings, day, year.from, us)?;
        Ok(InvestmentsView {
            as_of: day.to_string(),
            currency: CommodityView::from(&base),
            year_began: year.from.to_string(),
            tiles,
            groups,
            total: InvestmentTotal {
                value: money(total_value, base.scale),
                cost: money(total_cost, base.scale),
                gain: money(total_gain, base.scale),
                gain_percent: percent(total_gain, total_cost),
            },
            attention,
            left_out: left_out
                .into_values()
                .map(|(commodity, accounts)| LeftOut {
                    commodity,
                    accounts,
                    on: None,
                })
                .collect(),
        })
    }

    /// What needs looking at: prices missing or old, sales of more than was held, possible wash
    /// sales this financial year, and gains GnuCash posted that differ from the lots'.
    fn attention(
        &self,
        worked: &WorkedOut,
        index: &AccountIndex,
        holdings: &[Holding],
        day: Date,
        year_began: Date,
        us: bool,
    ) -> Result<Vec<InvestmentAttention>, AppError> {
        let empty = |code: &str| InvestmentAttention {
            code: code.to_owned(),
            security: None,
            account: None,
            date: None,
            count: 0,
            posted: None,
            worked: None,
            currency: None,
            transaction: None,
        };
        let mut attention = Vec::new();
        for held in holdings {
            let Some(status) = held.status else {
                continue;
            };
            attention.push(InvestmentAttention {
                security: Some(CommodityView::from(index.commodity(held.security)?)),
                account: Some(index.account_ref(held.account)?),
                date: held.price.as_ref().map(|found| found.date.to_string()),
                ..empty(match status {
                    PriceStatus::Missing => "price.missing",
                    PriceStatus::Old => "price.old",
                })
            });
        }
        let dates: HashMap<TransactionId, Date> = worked
            .inputs
            .events
            .iter()
            .map(|event| (event.id, event.date))
            .collect();
        for problem in &worked.lots.problems {
            if let Problem::Short { txn, account, .. } = problem {
                attention.push(InvestmentAttention {
                    account: Some(index.account_ref(*account)?),
                    security: Some(CommodityView::from(index.commodity_of(*account)?)),
                    date: dates.get(txn).map(Date::to_string),
                    transaction: Some(txn.to_string()),
                    ..empty("lots.short")
                });
            }
        }
        if us {
            let mut washed: BTreeMap<String, (CommodityId, u32)> = BTreeMap::new();
            for wash in wash_sales(&worked.lots) {
                let disposal = &worked.lots.disposals[wash.disposal];
                if disposal.date < year_began || disposal.date > day {
                    continue;
                }
                let security = index.commodity(disposal.commodity)?;
                washed
                    .entry(security.code.clone())
                    .or_insert((security.id, 0))
                    .1 += 1;
            }
            for (security, count) in washed.into_values() {
                attention.push(InvestmentAttention {
                    security: Some(CommodityView::from(index.commodity(security)?)),
                    count,
                    ..empty("tax.wash_sale")
                });
            }
        }
        let accounts: HashMap<TransactionId, AccountId> = worked
            .lots
            .disposals
            .iter()
            .map(|disposal| (disposal.sale, disposal.account))
            .collect();
        for differs in self.gains_differing(worked)? {
            let currency = index.commodity(differs.currency)?;
            let account = accounts.get(&differs.sale).copied();
            attention.push(InvestmentAttention {
                account: account
                    .map(|account| index.account_ref(account))
                    .transpose()?,
                security: account
                    .map(|account| index.commodity_of(account).map(CommodityView::from))
                    .transpose()?,
                date: Some(differs.date.to_string()),
                posted: Some(money(differs.posted, currency.scale)),
                worked: Some(money(differs.worked, currency.scale)),
                currency: Some(CommodityView::from(currency)),
                transaction: Some(differs.sale.to_string()),
                ..empty("gains.differ")
            });
        }
        Ok(attention)
    }

    /// The sales whose gain GnuCash posted differs from the gain the lots give, oldest first. A
    /// gain posted on its own counts for the sale it was joined to, and one posted inside a
    /// sale for that sale.
    pub(crate) fn gains_differing(&self, worked: &WorkedOut) -> Result<Vec<GainDiffers>, AppError> {
        let read = self.store.read();
        let sales: HashMap<TransactionId, TransactionId> = read
            .marks_for_lots()?
            .into_iter()
            .filter(|mark| mark.kind == "gain")
            .filter_map(|mark| {
                let details: serde_json::Value = serde_json::from_str(&mark.details).ok()?;
                let sale = details.get("sale")?.as_str()?.parse().ok()?;
                Some((mark.id, sale))
            })
            .collect();
        let mut posted: HashMap<TransactionId, (i64, CommodityId)> = HashMap::new();
        for event in &worked.inputs.events {
            let gained: i64 = -event
                .legs
                .iter()
                .filter(|leg| worked.inputs.gains_accounts.contains(&leg.account))
                .map(|leg| leg.value)
                .sum::<i64>();
            if gained == 0 {
                continue;
            }
            let sale = match event.kind {
                EventKind::PostedGain => match sales.get(&event.id) {
                    Some(sale) => *sale,
                    None => continue,
                },
                _ => event.id,
            };
            posted.entry(sale).or_insert((0, event.currency)).0 += gained;
        }
        let mut worked_out: HashMap<TransactionId, i64> = HashMap::new();
        for disposal in &worked.lots.disposals {
            if let Some(gain) = disposal.gain() {
                *worked_out.entry(disposal.sale).or_default() += gain;
            }
        }
        let mut differ = Vec::new();
        for (sale, (gain, currency)) in posted {
            let out = worked_out.get(&sale).copied().unwrap_or(0);
            if out == gain {
                continue;
            }
            let Some(stored) = read.transaction(sale)? else {
                continue;
            };
            differ.push(GainDiffers {
                sale,
                date: stored.transaction.post_date,
                description: stored.transaction.description,
                currency,
                posted: gain,
                worked: out,
            });
        }
        differ.sort_by_key(|differs| (differs.date, differs.sale));
        Ok(differ)
    }

    /// The currency a security's figures are in: its prices' (the book's where it has prices in
    /// that), else what its lots cost, else the book's.
    fn currency_of_security(
        &self,
        index: &AccountIndex,
        security: &Commodity,
        lots: &[&Lot],
        day: Date,
    ) -> Result<CommodityId, AppError> {
        let base = self.book()?.base_currency;
        let read = self.store.read();
        if read.price_on(security.id, base, day)?.is_some() {
            return Ok(base);
        }
        for currency in index.currencies(base) {
            if read.price_on(security.id, currency.id, day)?.is_some() {
                return Ok(currency.id);
            }
        }
        let costs: HashSet<CommodityId> = lots.iter().map(|lot| lot.currency).collect();
        Ok(match costs.into_iter().collect::<Vec<_>>()[..] {
            [only] => only,
            _ => base,
        })
    }

    /// One security's page: what every account holds of it, its prices, lots, sales, trades and
    /// returns.
    pub fn security_page_view(
        &self,
        query: &SecurityPageQuery,
    ) -> Result<SecurityPageView, AppError> {
        let security = self.commodity_named(&query.security)?;
        if security.kind == CommodityKind::Currency {
            return Err(AppError::SecurityNotFound {
                reference: query.security.clone(),
            });
        }
        let day = self.day_asked(query.as_of.as_deref())?;
        let book = self.book()?;
        let index = AccountIndex::load(self.store.read())?;
        let worked = self.worked_as_of(day)?;
        let read = self.store.read();
        let us = read.book_investing()?.tax_rules == "us";
        let accounts: HashSet<AccountId> = worked
            .inputs
            .holdings
            .values()
            .filter(|holding| holding.commodity == security.id)
            .map(|holding| holding.account)
            .collect();
        let open: Vec<&Lot> = worked
            .lots
            .lots
            .iter()
            .filter(|lot| accounts.contains(&lot.account) && lot.left > 0)
            .collect();
        let currency_id = self.currency_of_security(&index, &security, &open, day)?;
        let currency = index.commodity(currency_id)?.clone();
        let rates = self.rates(&index, &currency)?;
        let history = History::of(&worked, &index, &read, &accounts, &rates, day)?;
        let mut wanted = history.securities();
        wanted.insert(security.id);
        let prices = PriceBook::load(&read, wanted, &rates, None, day)?;
        let year = book.year_start.year_of(day);
        let returns = history
            .periods(day, year.from)
            .into_iter()
            .map(|(period, from)| {
                history
                    .period(from, day, &prices)
                    .view(period, currency.scale)
            })
            .collect();

        let shares: i64 = accounts
            .iter()
            .map(|account| worked.lots.held(*account))
            .sum();
        let price = read.price_on(security.id, currency_id, day)?;
        let commodities = commodities_by_id(self)?;
        let worth = |count: i64, price: Price| {
            price
                .value_of(
                    Amount::from_minor(count),
                    security.scale,
                    currency.scale,
                    Rounding::HalfAwayFromZero,
                )
                .ok()
                .map(Amount::minor)
        };
        let value = price.as_ref().and_then(|found| worth(shares, found.price));
        let costed: Vec<&&Lot> = open
            .iter()
            .filter(|lot| lot.currency == currency_id)
            .collect();
        let cost = (costed.len() == open.len())
            .then(|| costed.iter().map(|lot| lot.left_cost).sum::<i64>());
        let realized: i64 = worked
            .lots
            .disposals
            .iter()
            .filter(|disposal| {
                accounts.contains(&disposal.account) && disposal.currency == currency_id
            })
            .filter_map(|disposal| disposal.gain())
            .sum();
        let since = history.first.unwrap_or(day);

        let mut lots = Vec::with_capacity(open.len());
        for lot in &open {
            let lot_currency = index.commodity(lot.currency)?;
            let lot_value = price
                .as_ref()
                .filter(|found| found.currency == lot.currency)
                .and_then(|found| worth(lot.left, found.price));
            lots.push(SecurityLot {
                lot: lot.id.to_string(),
                account: index.account_ref(lot.account)?,
                acquired: lot.acquired.to_string(),
                shares: Amount::from_minor(lot.left).to_decimal(security.scale),
                cost: money(lot.left_cost, lot_currency.scale),
                currency: CommodityView::from(lot_currency),
                cost_per_share: Price::implied(
                    Amount::from_minor(lot.left_cost),
                    lot_currency.scale,
                    Amount::from_minor(lot.left),
                    security.scale,
                )
                .ok()
                // To four places, as a person reads a cost a share.
                .map(|per| per.to_decimal(2, 4)),
                value: lot_value.map(|value| money(value, lot_currency.scale)),
                gain: lot_value.map(|value| money(value - lot.left_cost, lot_currency.scale)),
                term: us.then(|| term(lot.acquired, day).into()),
            });
        }

        let mut sales = Vec::new();
        for account in index.in_order().iter().map(|(row, _)| row.account.id) {
            if accounts.contains(&account) {
                sales.extend(
                    self.lots_view(&LotsQuery {
                        account: Some(account.to_string()),
                    })?
                    .sales,
                );
            }
        }
        sales.sort_by(|a, b| a.date.cmp(&b.date));

        // Its trades and income, newest first.
        let touching: Vec<&books_invest::Event> = worked
            .inputs
            .events
            .iter()
            .filter(|event| event.legs.iter().any(|leg| accounts.contains(&leg.account)))
            .collect();
        let gains = &worked.inputs.gains_accounts;
        let mut trades = Vec::new();
        for event in touching.iter().rev().take(TRADES_SHOWN) {
            let Some(leg) = event
                .legs
                .iter()
                .find(|leg| accounts.contains(&leg.account))
            else {
                continue;
            };
            let event_currency = index.commodity(event.currency)?;
            let in_scope = |account: AccountId| accounts.contains(&account);
            let moved: i64 = event
                .legs
                .iter()
                .filter(|leg| in_scope(leg.account))
                .map(|leg| leg.quantity)
                .sum();
            let valued: i64 = event
                .legs
                .iter()
                .filter(|leg| in_scope(leg.account))
                .map(|leg| leg.value)
                .sum();
            let paid: i64 = -event
                .legs
                .iter()
                .filter(|leg| {
                    index.get(leg.account).is_some_and(|row| {
                        row.account.kind == AccountKind::Income && !gains.contains(&leg.account)
                    })
                })
                .map(|leg| leg.value)
                .sum::<i64>();
            let mark = read.trade(event.id)?;
            let stored = read.transaction(event.id)?;
            trades.push(SecurityTrade {
                transaction: event.id.to_string(),
                date: event.date.to_string(),
                account: index.account_ref(leg.account)?,
                kind: mark.and_then(|mark| TradeKind::from_code(&mark.kind)),
                description: stored
                    .map(|stored| stored.transaction.description)
                    .unwrap_or_default(),
                shares: Amount::from_minor(moved).to_decimal(security.scale),
                value: money(valued, event_currency.scale),
                income: (paid != 0).then(|| money(paid, event_currency.scale)),
                currency: CommodityView::from(event_currency),
            });
        }

        let settings = self.investment_settings_view()?;
        let account_settings: Vec<AccountInvestingView> = settings
            .accounts
            .into_iter()
            .filter(|setting| {
                setting
                    .account
                    .id
                    .parse::<AccountId>()
                    .is_ok_and(|id| accounts.contains(&id))
            })
            .collect();
        let listed = self
            .securities_view()?
            .securities
            .into_iter()
            .find(|found| found.commodity.id == security.id.to_string())
            .ok_or_else(|| AppError::SecurityNotFound {
                reference: query.security.clone(),
            })?;

        Ok(SecurityPageView {
            security: listed,
            as_of: day.to_string(),
            currency: CommodityView::from(&currency),
            shares: Amount::from_minor(shares).to_decimal(security.scale),
            price: price.as_ref().map(|row| price_view(row, &commodities)),
            value: value.map(|value| money(value, currency.scale)),
            cost: cost.map(|cost| money(cost, currency.scale)),
            unrealized: value
                .zip(cost)
                .map(|(value, cost)| money(value - cost, currency.scale)),
            realized: money(realized, currency.scale),
            income: money(history.income_between(since, day), currency.scale),
            returns,
            prices: prices
                .of(security.id)
                .iter()
                .map(|(date, price)| PricePoint {
                    date: date.to_string(),
                    price: price_text(*price).0,
                })
                .collect(),
            lots,
            sales,
            trade_count: u32::try_from(touching.len()).unwrap_or(u32::MAX),
            trades,
            accounts: account_settings,
        })
    }

    /// The returns of one account, one security, or every holding in the book's currency, over
    /// each period they span.
    pub fn performance_view(&self, query: &PerformanceQuery) -> Result<PerformanceView, AppError> {
        let day = self.day_asked(query.as_of.as_deref())?;
        let book = self.book()?;
        let index = AccountIndex::load(self.store.read())?;
        let worked = self.worked_as_of(day)?;
        let read = self.store.read();
        let (accounts, currency_id, left_out) = self.performance_scope(
            query.account.as_deref(),
            query.security.as_deref(),
            day,
            &index,
            &worked,
        )?;
        let currency = index.commodity(currency_id)?.clone();
        let rates = self.rates(&index, &currency)?;
        let history = History::of(&worked, &index, &read, &accounts, &rates, day)?;
        let prices = PriceBook::load(&read, history.securities(), &rates, None, day)?;
        let year = book.year_start.year_of(day);
        let periods = history
            .periods(day, year.from)
            .into_iter()
            .map(|(period, from)| {
                history
                    .period(from, day, &prices)
                    .view(period, currency.scale)
            })
            .collect();
        Ok(PerformanceView {
            as_of: day.to_string(),
            currency: CommodityView::from(&currency),
            periods,
            left_out,
        })
    }

    /// Whose returns are asked for: one account's, one security's in every account that holds
    /// it, or every holding's that converts into the book's currency. Gives the accounts, the
    /// currency their figures are in, and the holdings left out for want of a rate.
    pub(crate) fn performance_scope(
        &self,
        account: Option<&str>,
        security: Option<&str>,
        day: Date,
        index: &AccountIndex,
        worked: &WorkedOut,
    ) -> Result<(HashSet<AccountId>, CommodityId, Vec<LeftOut>), AppError> {
        let book = self.book()?;
        Ok(match (account, security) {
            (Some(reference), _) => {
                let row = index.resolve(reference)?;
                let account = row.account.id;
                let Some(holding) = worked.inputs.holdings.get(&account) else {
                    return Err(AppError::InvestmentsMethod {
                        account: index.path_of(account).unwrap_or_default().to_owned(),
                    });
                };
                let security = index.commodity(holding.commodity)?.clone();
                let open: Vec<&Lot> = worked.lots.open_in(account).collect();
                let currency = self.currency_of_security(index, &security, &open, day)?;
                (HashSet::from([account]), currency, Vec::new())
            }
            (None, Some(reference)) => {
                let security = self.commodity_named(reference)?;
                let accounts: HashSet<AccountId> = worked
                    .inputs
                    .holdings
                    .values()
                    .filter(|holding| holding.commodity == security.id)
                    .map(|holding| holding.account)
                    .collect();
                let open: Vec<&Lot> = worked
                    .lots
                    .lots
                    .iter()
                    .filter(|lot| accounts.contains(&lot.account) && lot.left > 0)
                    .collect();
                let currency = self.currency_of_security(index, &security, &open, day)?;
                (accounts, currency, Vec::new())
            }
            (None, None) => {
                // Every holding that converts into the book's currency; the rest are said to be
                // left out.
                let investments = self.investments_view(&InvestmentsQuery {
                    as_of: Some(day.to_string()),
                    show_sold: true,
                })?;
                let elsewhere: HashSet<String> = investments
                    .groups
                    .iter()
                    .flat_map(|group| &group.rows)
                    .filter(|row| {
                        row.currency
                            .as_ref()
                            .is_some_and(|currency| currency.id != book.base_currency.to_string())
                    })
                    .map(|row| row.account.id.clone())
                    .collect();
                let accounts = worked
                    .inputs
                    .holdings
                    .keys()
                    .copied()
                    .filter(|account| !elsewhere.contains(&account.to_string()))
                    .collect();
                (accounts, book.base_currency, investments.left_out)
            }
        })
    }
}
