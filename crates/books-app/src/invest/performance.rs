//! Returns, and what they are worked out from: what some holdings were worth on any day, and
//! the money that crossed into them.
//!
//! The holdings are some accounts holding securities, valued in one currency. The money that
//! crossed into them is read from the other side of each transaction that touched them:
//! whatever came from, or went to, an account that holds or owes money, or equity, came in or
//! went out. Income and spending accounts are inside the return, not outside it: a dividend paid
//! into cash went out to the person, but one reinvested never left; fees and tax withheld were
//! spent from it.
//!
//! Shares can also cross in kind, as a move, a merger or a spin-off brings them from or sends
//! them to an account outside the holdings. Shares that come in count at what they are worth
//! that day; for shares or value that go out, what came back for them counts, the other
//! security's shares at their worth that day and any money as it is. So a merger's premium is
//! the old company's return, not the new one's.
//!
//! A holding is worth its shares at the latest price on or before the day, from the price list,
//! or, where the list has none as late, at the price its own latest trade paid.
//!
//! Everything is in one currency. A transaction in another is converted on its own date, as the
//! statements convert it, and a security priced only in another currency is valued at each of
//! its prices converted at that day's rate.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::ops::Bound;

use books_domain::{
    AccountId, AccountKind, Amount, CommodityId, CommodityKind, Date, Price, Rounding, Scale,
};
use books_invest::{Point, Rate, compound, days_between, money_weighted, rate, time_weighted};
use books_store::Queries;
use jiff::ToSpan;

use crate::accounts::AccountIndex;
use crate::api::{PeriodReturn, ReturnPeriod};
use crate::convert::Rates;
use crate::error::AppError;
use crate::invest::lots::WorkedOut;

/// A security's prices in one currency, one a day, oldest first.
#[derive(Default)]
pub(crate) struct PriceBook {
    series: HashMap<CommodityId, Vec<(Date, Price)>>,
}

impl PriceBook {
    /// The prices of `securities` in the currency `rates` convert into, up to `to`: from `from`
    /// on, with the latest before it, or all of them. Where a day has several, the strongest
    /// source's. A security priced only in another currency has its prices there, each converted
    /// at that day's rate.
    pub(crate) fn load(
        read: &Queries<'_>,
        securities: impl IntoIterator<Item = CommodityId>,
        rates: &Rates,
        from: Option<Date>,
        to: Date,
    ) -> Result<PriceBook, AppError> {
        let currency = rates.into.id;
        let securities: Vec<CommodityId> = securities.into_iter().collect();
        let mut series: HashMap<CommodityId, Vec<(Date, Price)>> = read
            .price_series(&securities, currency, from, to)?
            .into_iter()
            .collect();
        // The latest before `from`, for what the holdings were worth on the day before it.
        let before = from.and_then(|from| from.checked_sub(1.day()).ok());
        if let Some(before) = before {
            for security in &securities {
                if let Some(row) = read.price_on(*security, currency, before)? {
                    series
                        .entry(*security)
                        .or_default()
                        .insert(0, (row.date, row.price));
                }
            }
        }
        for security in &securities {
            if series
                .get(security)
                .is_some_and(|points| !points.is_empty())
            {
                continue;
            }
            let Some(latest) = rates.price_of_security(read, *security, to)? else {
                continue;
            };
            if latest.currency == currency {
                continue;
            }
            let mut points: Vec<(Date, Price)> = read
                .price_series(&[*security], latest.currency, from, to)?
                .into_iter()
                .next()
                .map(|(_, points)| points)
                .unwrap_or_default();
            if let Some(before) = before
                && let Some(row) = read.price_on(*security, latest.currency, before)?
            {
                points.insert(0, (row.date, row.price));
            }
            let converted: Vec<(Date, Price)> = points
                .into_iter()
                .filter_map(|(date, price)| {
                    let rate = rates.rate(latest.currency, date)?;
                    price.times(rate.price).ok().map(|price| (date, price))
                })
                .collect();
            series.insert(*security, converted);
        }
        Ok(PriceBook { series })
    }

    /// Every price of a security, oldest first.
    pub(crate) fn of(&self, security: CommodityId) -> &[(Date, Price)] {
        self.series.get(&security).map_or(&[], Vec::as_slice)
    }

    /// The latest price of a security on or before a day.
    fn at(&self, security: CommodityId, day: Date) -> Option<(Date, Price)> {
        let points = self.of(security);
        let after = points.partition_point(|(date, _)| *date <= day);
        after.checked_sub(1).map(|at| points[at])
    }
}

/// One account's shares of a security, day by day.
struct Position {
    security: CommodityId,
    scale: Scale,
    /// How its shares changed, by day, in order.
    changes: Vec<(Date, i64)>,
    /// What its trades paid for a share, by day, in order.
    traded: Vec<(Date, Price)>,
}

/// Some holdings' history: their positions, the money that crossed into them, and the income
/// they paid, by day.
pub(crate) struct History {
    currency_scale: Scale,
    positions: Vec<Position>,
    /// Money in, and below nought money out, by day.
    flows: BTreeMap<Date, i64>,
    /// Income the holdings paid, by day.
    income: BTreeMap<Date, i64>,
    /// The first day anything happened to them.
    pub(crate) first: Option<Date>,
}

/// What a set of holdings did over one period.
pub(crate) struct PeriodFigures {
    pub(crate) from: Date,
    pub(crate) to: Date,
    pub(crate) start_value: i64,
    pub(crate) end_value: i64,
    pub(crate) money_in: i64,
    pub(crate) money_out: i64,
    pub(crate) time_weighted: Option<Rate>,
    pub(crate) money_weighted: Option<Rate>,
}

impl History {
    /// The history of the holdings in `accounts` up to `until`, valued in the currency `rates`
    /// convert into. A transaction in another is converted on its own date; one with no rate to
    /// convert by moves shares but no money.
    pub(crate) fn of(
        worked: &WorkedOut,
        index: &AccountIndex,
        read: &Queries<'_>,
        accounts: &HashSet<AccountId>,
        rates: &Rates,
        until: Date,
    ) -> Result<History, AppError> {
        Self::of_events(
            &worked.inputs.events,
            &worked.inputs.gains_accounts,
            index,
            read,
            accounts,
            rates,
            until,
        )
    }

    /// The same, from only `events`: those that touch the accounts, in the order they happened.
    /// Where many holdings each want their own history, each is read from its own transactions
    /// rather than from every one in the book.
    pub(crate) fn of_events<'a>(
        events: impl IntoIterator<Item = &'a books_invest::Event>,
        gains: &HashSet<AccountId>,
        index: &AccountIndex,
        read: &Queries<'_>,
        accounts: &HashSet<AccountId>,
        rates: &Rates,
        until: Date,
    ) -> Result<History, AppError> {
        let currency = rates.into.id;
        let currency_scale = rates.into.scale;
        let mut positions: HashMap<AccountId, Position> = HashMap::new();
        let mut flows: BTreeMap<Date, i64> = BTreeMap::new();
        let mut income: BTreeMap<Date, i64> = BTreeMap::new();
        let mut first = None;
        let mut splits: Vec<(AccountId, i64, i64)> = Vec::new();
        for event in events {
            if event.date > until {
                break;
            }
            if !event.legs.iter().any(|leg| accounts.contains(&leg.account)) {
                continue;
            }
            first.get_or_insert(event.date);
            splits.clear();
            splits.extend(
                event
                    .legs
                    .iter()
                    .map(|leg| (leg.account, leg.quantity, leg.value)),
            );
            let parts = rates.parts(index, event.currency, event.date, &splits);
            let counted = parts.is_some();
            // Each account once: its shares, and what its part came to.
            let mut merged: Vec<(AccountId, i64, i64)> = Vec::with_capacity(splits.len());
            for (account, quantity, _) in &splits {
                match merged.iter_mut().find(|(known, _, _)| known == account) {
                    Some(found) => found.1 = found.1.saturating_add(*quantity),
                    None => merged.push((*account, *quantity, 0)),
                }
            }
            for (account, part) in parts.into_iter().flatten() {
                if let Some(found) = merged.iter_mut().find(|(known, _, _)| *known == account) {
                    found.2 = part;
                }
            }
            // Money from outside, the worth of shares outside that came or went, and the worth
            // of the holdings' own shares that came or went.
            let mut money: i64 = 0;
            // Of that money, what came from equity, and what from accounts that hold money.
            let mut from_equity: i64 = 0;
            let mut from_elsewhere: i64 = 0;
            let mut outside: i64 = 0;
            let mut in_kind = false;
            let mut own: Vec<(AccountId, &books_domain::Commodity, i64, i64)> = Vec::new();
            let mut paid: i64 = 0;
            for (account, quantity, value) in &merged {
                let (account, quantity, value) = (*account, *quantity, *value);
                let Some(row) = index.get(account) else {
                    continue;
                };
                if accounts.contains(&account) {
                    let security = index.commodity(row.account.commodity)?;
                    let position = positions.entry(account).or_insert_with(|| Position {
                        security: security.id,
                        scale: security.scale,
                        changes: Vec::new(),
                        traded: Vec::new(),
                    });
                    if quantity != 0 {
                        position.changes.push((event.date, quantity));
                        own.push((account, security, quantity, value));
                    }
                    if counted
                        && quantity != 0
                        && value != 0
                        && let Ok(price) = Price::implied(
                            Amount::from_minor(value),
                            currency_scale,
                            Amount::from_minor(quantity),
                            security.scale,
                        )
                    {
                        position.traded.push((event.date, price));
                    }
                    continue;
                }
                if !counted {
                    continue;
                }
                match row.account.kind {
                    AccountKind::Income if !gains.contains(&account) => {
                        paid = paid.saturating_sub(value);
                    }
                    AccountKind::Asset | AccountKind::Liability | AccountKind::Equity => {
                        let holds = index.commodity(row.account.commodity)?;
                        if holds.kind == CommodityKind::Currency {
                            money = money.saturating_add(value);
                            if row.account.kind == AccountKind::Equity {
                                from_equity = from_equity.saturating_add(value);
                            } else {
                                from_elsewhere = from_elsewhere.saturating_add(value);
                            }
                        } else {
                            in_kind = true;
                            outside = outside.saturating_add(worth(
                                read,
                                holds,
                                currency,
                                currency_scale,
                                event.date,
                                quantity,
                                value,
                            )?);
                        }
                    }
                    _ => {}
                }
            }
            // Shares held from before the book began come in set against equity alone. They
            // count at their worth that day, as shares in kind do, and are worth that until the
            // price list says otherwise: not what they cost long before, which would count all
            // they made before the book as made in its first days.
            let opening = !in_kind
                && from_equity != 0
                && from_elsewhere == 0
                && !own.is_empty()
                && own.iter().all(|(_, _, quantity, _)| *quantity > 0);
            // Bought or sold for money: what came from outside. In kind: shares that came in at
            // their worth, or for what went out, what came back for it.
            let came_in = if opening {
                let mut inside: i64 = 0;
                for (account, security, quantity, value) in &own {
                    let Some(price) = entry_price(read, security, currency, event.date)? else {
                        inside = inside.saturating_add(*value);
                        continue;
                    };
                    let worth = price
                        .value_of(
                            Amount::from_minor(*quantity),
                            security.scale,
                            currency_scale,
                            Rounding::HalfAwayFromZero,
                        )
                        .map_or(*value, Amount::minor);
                    inside = inside.saturating_add(worth);
                    if let Some(position) = positions.get_mut(account) {
                        match position.traded.last_mut() {
                            Some(last) if last.0 == event.date => last.1 = price,
                            _ => position.traded.push((event.date, price)),
                        }
                    }
                }
                inside
            } else if in_kind {
                let mut inside: i64 = 0;
                for (_, security, quantity, value) in own {
                    inside = inside.saturating_add(worth(
                        read,
                        security,
                        currency,
                        currency_scale,
                        event.date,
                        quantity,
                        value,
                    )?);
                }
                if inside > 0 {
                    inside
                } else {
                    outside.saturating_add(money).saturating_neg()
                }
            } else {
                money.saturating_neg()
            };
            if came_in != 0 {
                *flows.entry(event.date).or_default() += came_in;
            }
            if paid != 0 {
                *income.entry(event.date).or_default() += paid;
            }
        }
        Ok(History {
            currency_scale,
            positions: positions.into_values().collect(),
            flows,
            income,
            first,
        })
    }

    /// The securities the holdings held at any time.
    pub(crate) fn securities(&self) -> HashSet<CommodityId> {
        self.positions
            .iter()
            .map(|position| position.security)
            .collect()
    }

    /// The income the holdings paid from one day to another, both counted.
    pub(crate) fn income_between(&self, from: Date, to: Date) -> i64 {
        self.income.range(from..=to).map(|(_, amount)| amount).sum()
    }

    /// What the holdings were worth at the end of each of `days`, which come in order.
    pub(crate) fn values(&self, days: &[Date], prices: &PriceBook) -> Vec<i64> {
        let mut values = vec![0_i64; days.len()];
        for position in &self.positions {
            let mut held = 0_i64;
            let mut change = 0;
            let mut trade = 0;
            for (at, day) in days.iter().enumerate() {
                while change < position.changes.len() && position.changes[change].0 <= *day {
                    held += position.changes[change].1;
                    change += 1;
                }
                while trade < position.traded.len() && position.traded[trade].0 <= *day {
                    trade += 1;
                }
                if held == 0 {
                    continue;
                }
                let listed = prices.at(position.security, *day);
                let paid = trade.checked_sub(1).map(|at| position.traded[at]);
                // The later of the two; the price list's where they fall on one day.
                let price = match (listed, paid) {
                    (Some(listed), Some(paid)) if paid.0 > listed.0 => Some(paid.1),
                    (Some(listed), _) => Some(listed.1),
                    (None, paid) => paid.map(|(_, price)| price),
                };
                if let Some(price) = price
                    && let Ok(value) = price.value_of(
                        Amount::from_minor(held),
                        position.scale,
                        self.currency_scale,
                        Rounding::HalfAwayFromZero,
                    )
                {
                    values[at] = values[at].saturating_add(value.minor());
                }
            }
        }
        values
    }

    /// What the holdings did from `from` to `to`, both counted: worth at the end of the day
    /// before and of the last, the money in and out between, and both returns.
    pub(crate) fn period(&self, from: Date, to: Date, prices: &PriceBook) -> PeriodFigures {
        let start = from.checked_sub(1.day()).unwrap_or(from);
        let moved: Vec<(Date, i64)> = self
            .flows
            .range((Bound::Excluded(start), Bound::Included(to)))
            .map(|(day, flow)| (*day, *flow))
            .collect();
        let mut days: Vec<Date> = Vec::with_capacity(moved.len() + 2);
        days.push(start);
        days.extend(moved.iter().map(|(day, _)| *day));
        if days.last() != Some(&to) {
            days.push(to);
        }
        let values = self.values(&days, prices);
        let start_value = values[0];
        let end_value = values.last().copied().unwrap_or(0);
        let points: Vec<Point> = days[1..]
            .iter()
            .zip(&values[1..])
            .map(|(day, value)| Point {
                date: *day,
                value: *value,
                flow: self.flows.get(day).copied().unwrap_or(0),
            })
            .collect();
        // The days the money was at work: from the start, or the first money in, to the end, or
        // the last money out where nothing is left.
        let working_from = if start_value > 0 {
            start
        } else {
            moved.first().map_or(start, |(day, _)| *day)
        };
        let working_to = if end_value != 0 {
            to
        } else {
            moved.last().map_or(to, |(day, _)| *day)
        };
        let length = days_between(working_from, working_to).unwrap_or(0);
        PeriodFigures {
            from,
            to,
            start_value,
            end_value,
            money_in: moved.iter().map(|(_, flow)| (*flow).max(0)).sum(),
            money_out: moved.iter().map(|(_, flow)| (-*flow).max(0)).sum(),
            time_weighted: time_weighted(start_value, &points).map(|whole| rate(whole, length)),
            money_weighted: money_weighted(start, start_value, &moved, to, end_value)
                .map(|daily| rate(compound(daily, length), length)),
        }
    }

    /// The periods worth a return on `as_of`: this financial year, the last one, three, five
    /// and ten years that the holdings span whole, and the time since they began.
    pub(crate) fn periods(&self, as_of: Date, year_began: Date) -> Vec<(ReturnPeriod, Date)> {
        let Some(first) = self.first.filter(|first| *first <= as_of) else {
            return Vec::new();
        };
        let mut periods = vec![(ReturnPeriod::Year, year_began.max(first))];
        for (period, years) in [
            (ReturnPeriod::OneYear, 1),
            (ReturnPeriod::ThreeYears, 3),
            (ReturnPeriod::FiveYears, 5),
            (ReturnPeriod::TenYears, 10),
        ] {
            if let Ok(back) = as_of.checked_sub(i64::from(years).years())
                && let Ok(from) = back.checked_add(1.day())
                && first < from
            {
                periods.push((period, from));
            }
        }
        periods.push((ReturnPeriod::All, first));
        periods
    }
}

/// What a share held from before the book began is taken to be worth when it comes in: the
/// latest price on or before the day, or else the first after it.
fn entry_price(
    read: &Queries<'_>,
    security: &books_domain::Commodity,
    currency: CommodityId,
    day: Date,
) -> Result<Option<Price>, AppError> {
    if let Some(found) = read.price_on(security.id, currency, day)? {
        return Ok(Some(found.price));
    }
    Ok(read
        .price_from(security.id, currency, day)?
        .map(|found| found.price))
}

/// What shares of a security were worth on a day, in a currency: at the price on or before
/// it, or, where there is none, at what the transaction gave them.
fn worth(
    read: &Queries<'_>,
    security: &books_domain::Commodity,
    currency: CommodityId,
    currency_scale: Scale,
    day: Date,
    quantity: i64,
    value: i64,
) -> Result<i64, AppError> {
    if quantity == 0 {
        return Ok(0);
    }
    Ok(match read.price_on(security.id, currency, day)? {
        Some(found) => found
            .price
            .value_of(
                Amount::from_minor(quantity),
                security.scale,
                currency_scale,
                Rounding::HalfAwayFromZero,
            )
            .map_or(value, Amount::minor),
        None => value,
    })
}

impl PeriodFigures {
    /// As the interface shows it, the money in the currency's places.
    pub(crate) fn view(&self, period: ReturnPeriod, scale: Scale) -> PeriodReturn {
        let money = |amount: i64| Amount::from_minor(amount).to_decimal(scale);
        let whole = |rate: Option<Rate>| rate.map(|rate| rate.whole.percent(1));
        let yearly = |rate: Option<Rate>| {
            rate.and_then(|rate| rate.per_year)
                .map(|per_year| per_year.percent(1))
        };
        PeriodReturn {
            period,
            from: self.from.to_string(),
            to: self.to.to_string(),
            time_weighted: whole(self.time_weighted),
            time_weighted_per_year: yearly(self.time_weighted),
            money_weighted: whole(self.money_weighted),
            money_weighted_per_year: yearly(self.money_weighted),
            start_value: money(self.start_value),
            end_value: money(self.end_value),
            money_in: money(self.money_in),
            money_out: money(self.money_out),
        }
    }
}
