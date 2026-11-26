//! Figures in one currency: what an account in another currency, or one holding a security,
//! comes to in a report's currency.
//!
//! A balance is converted at the price and rate on its date: the latest on or before it. What
//! moved is converted on each transaction's own date, the transaction as a whole. A split of an
//! account kept in the report's currency is its own amount. Where the transaction is in the
//! report's currency, each split's value is already what it was worth. Otherwise each value is
//! converted at the rate the transaction itself gives, from its splits in the report's currency,
//! or else at the price list's rate on its date. Each part is rounded half away from nought, and
//! the largest takes whatever keeps the transaction balanced, so a transaction's parts always
//! add up to nought and every converted figure is the sum of its rows.
//!
//! Rates come from the price list: given directly, the other way round, or through a third
//! currency, as two rates against the euro give the rate between the dollar and the pound.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use books_domain::{
    AccountId, Amount, Commodity, CommodityId, CommodityKind, Date, Price, Rounding, Scale,
};
use books_store::{PriceRow, Queries};

use crate::accounts::AccountIndex;
use crate::app::App;
use crate::error::AppError;

/// What one whole unit of a commodity was worth in the report's currency, and the date of the
/// oldest price that went into it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Rate {
    pub(crate) price: Price,
    pub(crate) date: Date,
}

/// Shares valued in the report's currency.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct Valued {
    /// What they were worth, in the report's currency's smallest units.
    pub(crate) value: i64,
    /// The security's price that valued them, in whatever currency it was given.
    pub(crate) price: PriceRow,
}

/// The rates between a book's currencies, for converting figures into one of them.
pub(crate) struct Rates {
    /// The currency figures are converted into.
    pub(crate) into: Commodity,
    /// The book's currencies, `into` first, for crossing through a third.
    currencies: Vec<CommodityId>,
    scales: HashMap<CommodityId, Scale>,
    /// Each currency's price in another, oldest first, one a day.
    series: HashMap<(CommodityId, CommodityId), Vec<(Date, Price)>>,
    /// The currencies each security has prices in, as they are found.
    priced_in: Mutex<HashMap<CommodityId, Vec<CommodityId>>>,
}

impl Rates {
    /// The rates up to `to`, for converting into `into`.
    pub(crate) fn load(
        read: &Queries<'_>,
        index: &AccountIndex,
        into: &Commodity,
        to: Date,
    ) -> Result<Rates, AppError> {
        let currencies: Vec<CommodityId> = index
            .currencies(into.id)
            .iter()
            .map(|currency| currency.id)
            .collect();
        // A book kept in one currency has nothing to convert.
        let series = if index
            .in_order()
            .iter()
            .all(|(row, _)| row.account.commodity == into.id)
        {
            HashMap::new()
        } else {
            read.prices_among(&currencies, to)?.into_iter().collect()
        };
        Ok(Rates {
            into: into.clone(),
            currencies,
            scales: index
                .commodities()
                .map(|commodity| (commodity.id, commodity.scale))
                .collect(),
            series,
            priced_in: Mutex::new(HashMap::new()),
        })
    }

    /// A security's price on a day: the latest on or before it, in any currency it has prices
    /// in; of two on one day, the one in the currency listed first, the report's.
    pub(crate) fn price_of_security(
        &self,
        read: &Queries<'_>,
        security: CommodityId,
        on: Date,
    ) -> Result<Option<PriceRow>, AppError> {
        let known = self
            .priced_in
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&security)
            .cloned();
        let currencies = match known {
            Some(currencies) => currencies,
            None => {
                let mut found = Vec::new();
                for currency in &self.currencies {
                    if *currency != security && read.latest_price(security, *currency)?.is_some() {
                        found.push(*currency);
                    }
                }
                self.priced_in
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .insert(security, found.clone());
                found
            }
        };
        let mut best: Option<PriceRow> = None;
        for currency in &currencies {
            if let Some(found) = read.price_on(security, *currency, on)?
                && best.as_ref().is_none_or(|kept| found.date > kept.date)
            {
                best = Some(found);
            }
        }
        Ok(best)
    }

    fn scale(&self, commodity: CommodityId) -> Option<Scale> {
        self.scales.get(&commodity).copied()
    }

    /// The latest price of `commodity` in `currency` on or before `on`.
    fn latest(&self, commodity: CommodityId, currency: CommodityId, on: Date) -> Option<Rate> {
        let points = self.series.get(&(commodity, currency))?;
        let after = points.partition_point(|(date, _)| *date <= on);
        after.checked_sub(1).map(|at| Rate {
            price: points[at].1,
            date: points[at].0,
        })
    }

    /// What one unit of `from` was worth in `to` on `on`, given directly or the other way round:
    /// whichever is later, the direct one where they fall on one day.
    fn leg(&self, from: CommodityId, to: CommodityId, on: Date) -> Option<Rate> {
        let direct = self.latest(from, to, on);
        let inverse = self.latest(to, from, on).map(|rate| Rate {
            price: rate.price.inverse(),
            date: rate.date,
        });
        match (direct, inverse) {
            (Some(direct), Some(inverse)) if inverse.date > direct.date => Some(inverse),
            (Some(direct), _) => Some(direct),
            (None, inverse) => inverse,
        }
    }

    /// What one unit of the currency `from` was worth in the report's currency on `on`: the
    /// latest rate on or before it, given directly or the other way round, or else through a
    /// third currency. Of several, the latest; on one day, the direct one.
    pub(crate) fn rate(&self, from: CommodityId, on: Date) -> Option<Rate> {
        let into = self.into.id;
        if from == into {
            return Some(Rate {
                price: Price::ONE,
                date: on,
            });
        }
        let mut best = self.leg(from, into, on);
        for third in &self.currencies {
            if *third == from || *third == into {
                continue;
            }
            let (Some(first), Some(second)) =
                (self.leg(from, *third, on), self.leg(*third, into, on))
            else {
                continue;
            };
            let Ok(price) = first.price.times(second.price) else {
                continue;
            };
            let crossed = Rate {
                price,
                date: first.date.min(second.date),
            };
            if best.is_none_or(|kept| crossed.date > kept.date) {
                best = Some(crossed);
            }
        }
        best
    }

    /// `amount` of `from`, in its smallest units, in the report's currency on `on`, rounded half
    /// away from nought. `None` where there is no rate so early, or the answer would not fit.
    pub(crate) fn convert(&self, amount: i64, from: CommodityId, on: Date) -> Option<i64> {
        if from == self.into.id || amount == 0 {
            return Some(amount);
        }
        let rate = self.rate(from, on)?;
        rate.price
            .value_of(
                Amount::from_minor(amount),
                self.scale(from)?,
                self.into.scale,
                Rounding::HalfAwayFromZero,
            )
            .ok()
            .map(Amount::minor)
    }

    /// What `shares` of a security were worth in the report's currency at the end of `on`: at
    /// its latest price on or before it, in whatever currency that is given, converted at that
    /// currency's rate on the day. `None` where it has no price or rate so early.
    pub(crate) fn value_of_security(
        &self,
        read: &Queries<'_>,
        security: &Commodity,
        shares: i64,
        on: Date,
    ) -> Result<Option<Valued>, AppError> {
        let Some(price) = self.price_of_security(read, security.id, on)? else {
            return Ok(None);
        };
        if shares == 0 {
            return Ok(Some(Valued { value: 0, price }));
        }
        let value = self.value_at(price.price, price.currency, shares, security.scale, on);
        Ok(value.map(|value| Valued { value, price }))
    }

    /// What `shares`, `scale` places to a whole one, are worth in the report's currency at
    /// `price` in `currency`, converted at that currency's rate on `on`. `None` where there is
    /// no rate so early.
    pub(crate) fn value_at(
        &self,
        price: Price,
        currency: CommodityId,
        shares: i64,
        scale: Scale,
        on: Date,
    ) -> Option<i64> {
        let rate = self.rate(currency, on)?;
        // One price, the security's times the rate, rounded once; where that is too fine to
        // keep, its value in the price's currency, converted.
        match price.times(rate.price) {
            Ok(combined) => combined
                .value_of(
                    Amount::from_minor(shares),
                    scale,
                    self.into.scale,
                    Rounding::HalfAwayFromZero,
                )
                .ok()
                .map(Amount::minor),
            Err(_) => self
                .scale(currency)
                .and_then(|to| {
                    price
                        .value_of(
                            Amount::from_minor(shares),
                            scale,
                            to,
                            Rounding::HalfAwayFromZero,
                        )
                        .ok()
                })
                .and_then(|value| self.convert(value.minor(), currency, on)),
        }
    }

    /// What a part of a sale made in the report's currency: what it brought on the day it was
    /// sold, less what its shares cost on the day they came into the account they were sold
    /// from, `opened`. `None` where either has no rate.
    pub(crate) fn gain_of(&self, disposal: &books_invest::Disposal, opened: Date) -> Option<i64> {
        let proceeds = self.convert(disposal.proceeds, disposal.currency, disposal.date)?;
        let cost = self.convert(disposal.cost, disposal.cost_currency, opened)?;
        proceeds.checked_sub(cost)
    }

    /// What each account's splits in a transaction come to in the report's currency, each
    /// account once, in the order its first split comes, from each split's account, its amount
    /// in that account's commodity and its value in the transaction's `currency`. `None` where
    /// the transaction gives no rate and the price list has none on or before its date.
    pub(crate) fn parts(
        &self,
        index: &AccountIndex,
        currency: CommodityId,
        date: Date,
        splits: &[(AccountId, i64, i64)],
    ) -> Option<Vec<(AccountId, i64)>> {
        // Each account's splits together, so that a transaction converts the same however its
        // splits are read.
        let mut merged: Vec<(AccountId, i64, i64)> = Vec::with_capacity(splits.len());
        for (account, quantity, value) in splits {
            match merged.iter_mut().find(|(known, _, _)| known == account) {
                Some(found) => {
                    found.1 = found.1.checked_add(*quantity)?;
                    found.2 = found.2.checked_add(*value)?;
                }
                None => merged.push((*account, *quantity, *value)),
            }
        }
        let into = self.into.id;
        let kept_in = |account: AccountId| index.holds(account, into);
        if currency == into {
            return Some(
                merged
                    .iter()
                    .map(|(account, quantity, value)| {
                        (*account, if kept_in(*account) { *quantity } else { *value })
                    })
                    .collect(),
            );
        }
        // The rate the transaction gives: what its accounts in the report's currency hold, over
        // their value.
        let (mut held, mut worth) = (0_i128, 0_i128);
        for (account, quantity, value) in &merged {
            if kept_in(*account) {
                held += i128::from(*quantity);
                worth += i128::from(*value);
            }
        }
        let own = held != 0 && worth != 0 && held.signum() == worth.signum();
        let listed = if own {
            None
        } else {
            Some(self.rate(currency, date)?)
        };
        let from_scale = self.scale(currency)?;
        let mut parts: Vec<(AccountId, i64)> = Vec::with_capacity(merged.len());
        for (account, quantity, value) in &merged {
            if kept_in(*account) {
                parts.push((*account, *quantity));
                continue;
            }
            let part = match listed {
                None => Rounding::HalfAwayFromZero
                    .divide(i128::from(*value) * held, worth)
                    .and_then(|part| i64::try_from(part).ok())?,
                Some(rate) => rate
                    .price
                    .value_of(
                        Amount::from_minor(*value),
                        from_scale,
                        self.into.scale,
                        Rounding::HalfAwayFromZero,
                    )
                    .ok()?
                    .minor(),
            };
            parts.push((*account, part));
        }
        // What rounding left over goes to the largest part converted; of two as large, the
        // account that sorts first, so the same transaction always comes out the same.
        let rest: i128 = parts.iter().map(|(_, part)| i128::from(*part)).sum();
        if rest != 0
            && let Some(at) = (0..parts.len())
                .filter(|at| !kept_in(parts[*at].0))
                .max_by(|a, b| {
                    parts[*a]
                        .1
                        .unsigned_abs()
                        .cmp(&parts[*b].1.unsigned_abs())
                        .then_with(|| parts[*b].0.cmp(&parts[*a].0))
                })
        {
            parts[at].1 = i64::try_from(i128::from(parts[at].1) - rest).ok()?;
        }
        Some(parts)
    }

    /// What each account's splits in a transaction come to in the report's currency, by
    /// account.
    pub(crate) fn by_account(
        &self,
        index: &AccountIndex,
        currency: CommodityId,
        date: Date,
        splits: &[(AccountId, i64, i64)],
    ) -> Option<HashMap<AccountId, i128>> {
        Some(
            self.parts(index, currency, date, splits)?
                .into_iter()
                .map(|(account, part)| (account, i128::from(part)))
                .collect(),
        )
    }
}

/// The day each lot came into its account, by the account and the split that names the lot:
/// the day its cost entered the book there.
pub(crate) fn lots_opened(
    lots: &books_invest::Lots,
) -> HashMap<(AccountId, books_domain::SplitId), Date> {
    lots.lots
        .iter()
        .map(|lot| ((lot.account, lot.id), lot.opened_on))
        .collect()
}

/// The currency a query asks for figures in, by its code, or else the book's.
pub(crate) fn currency_asked(
    index: &AccountIndex,
    book_currency: CommodityId,
    code: Option<&str>,
) -> Result<Commodity, AppError> {
    match code.map(str::trim) {
        Some(code) if !code.is_empty() => index
            .commodities()
            .find(|commodity| {
                commodity.kind == CommodityKind::Currency
                    && commodity.code.eq_ignore_ascii_case(code)
            })
            .cloned()
            .ok_or_else(|| AppError::CommodityNotFound {
                code: code.to_owned(),
            }),
        _ => Ok(index.commodity(book_currency)?.clone()),
    }
}

/// The last day rates are read up to, when a report could ask for any.
pub(crate) fn far_ahead() -> Date {
    Date::constant(9999, 12, 31)
}

/// How many things may have changed before the rates are read again rather than kept.
const MOST_CHANGED: u32 = 1_000;

impl App {
    /// The rates for converting into `into`, kept until a price, an account or a commodity
    /// changes.
    pub(crate) fn rates(
        &self,
        index: &AccountIndex,
        into: &Commodity,
    ) -> Result<Arc<Rates>, AppError> {
        let change = self.store.read().latest_change()?;
        if let Some((kept, currency, rates)) = self.rates.borrow_mut().as_mut()
            && *currency == into.id
            && (*kept == change || self.rates_still_hold(*kept)?)
        {
            *kept = change;
            return Ok(Arc::clone(rates));
        }
        let rates = Arc::new(Rates::load(&self.store.read(), index, into, far_ahead())?);
        *self.rates.borrow_mut() = Some((change, into.id, Arc::clone(&rates)));
        Ok(rates)
    }

    /// Whether nothing changed since `change` that rates are read from: transactions, the
    /// book's settings and what is kept beside the ledger change none, a price or the book's
    /// shape may.
    fn rates_still_hold(&self, change: i64) -> Result<bool, AppError> {
        let Some(subjects) = self.store.read().subjects_since(change, MOST_CHANGED)? else {
            return Ok(false);
        };
        Ok(subjects.iter().all(|subject| {
            subject == "book"
                || (!subject.starts_with("price:")
                    && !matches!(
                        crate::app::Subject::of(subject),
                        crate::app::Subject::Structure
                    ))
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use books_domain::Listing;

    fn currency(code: &str, scale: u8) -> Commodity {
        let number = code
            .bytes()
            .fold(0_u128, |number, byte| number * 256 + u128::from(byte));
        Commodity {
            id: CommodityId::from_uuid(uuid::Uuid::from_u128(number)),
            kind: CommodityKind::Currency,
            code: code.to_owned(),
            name: code.to_owned(),
            scale: Scale::new(scale).expect("a scale"),
            exchange: String::new(),
            listing: Listing::default(),
        }
    }

    fn day(month: i8, day: i8) -> Date {
        Date::constant(2026, month, day)
    }

    fn price(text: &str) -> Price {
        Price::parse_decimal(text).expect("a price")
    }

    /// Dollars, euros and pounds, with the euro's rate in dollars and the pound's in euros.
    fn rates() -> (Rates, [Commodity; 3]) {
        let (usd, eur, gbp) = (currency("USD", 2), currency("EUR", 2), currency("GBP", 2));
        let series = HashMap::from([
            (
                (eur.id, usd.id),
                vec![(day(1, 2), price("1.08")), (day(3, 2), price("1.10"))],
            ),
            ((gbp.id, eur.id), vec![(day(2, 2), price("1.2"))]),
        ]);
        let rates = Rates {
            into: usd.clone(),
            currencies: vec![usd.id, eur.id, gbp.id],
            scales: [&usd, &eur, &gbp]
                .iter()
                .map(|commodity| (commodity.id, commodity.scale))
                .collect(),
            series,
            priced_in: Mutex::new(HashMap::new()),
        };
        (rates, [usd, eur, gbp])
    }

    #[test]
    fn a_rate_is_the_latest_on_or_before_the_day_given_any_way_round() {
        let (rates, [usd, eur, gbp]) = rates();
        assert_eq!(rates.rate(eur.id, day(1, 1)), None);
        assert_eq!(
            rates.rate(eur.id, day(2, 15)).map(|r| r.price),
            Some(price("1.08"))
        );
        assert_eq!(
            rates.rate(eur.id, day(3, 2)).map(|r| r.price),
            Some(price("1.10"))
        );
        // The pound goes through the euro: 1.2 euros at 1.08 dollars.
        let pound = rates.rate(gbp.id, day(2, 15)).expect("crossed");
        assert_eq!(pound.price, price("1.296"));
        assert_eq!(pound.date, day(1, 2));
        assert_eq!(
            rates.rate(usd.id, day(1, 1)).map(|r| r.price),
            Some(Price::ONE)
        );
        // Euros into dollars: 100.00 euros at 1.08.
        assert_eq!(rates.convert(10_000, eur.id, day(2, 1)), Some(10_800));
        assert_eq!(rates.convert(-333, eur.id, day(2, 1)), Some(-360));
    }

    #[test]
    fn a_transaction_converts_whole_and_still_balances() {
        let (rates, [usd, eur, _]) = rates();
        let index = AccountIndex::for_tests(&[
            ("Checking", usd.clone()),
            ("Euro account", eur.clone()),
            ("Hotels", usd.clone()),
            ("Meals", eur.clone()),
            ("Taxis", eur.clone()),
        ]);
        let id = |name: &str| index.resolve(name).expect("an account").account.id;
        let (checking, euro, hotels, meals, taxis) = (
            id("Checking"),
            id("Euro account"),
            id("Hotels"),
            id("Meals"),
            id("Taxis"),
        );

        // In dollars: each value is already what it was worth.
        let parts = rates
            .parts(
                &index,
                usd.id,
                day(2, 1),
                &[(checking, -10_830, -10_830), (euro, 10_000, 10_830)],
            )
            .expect("in dollars");
        assert_eq!(parts, [(checking, -10_830), (euro, 10_830)]);

        // In euros, with a split kept in dollars: the transaction's own rate, 1.0830.
        let parts = rates
            .parts(
                &index,
                eur.id,
                day(2, 1),
                &[(hotels, 5_415, 5_000), (euro, -5_000, -5_000)],
            )
            .expect("its own rate");
        assert_eq!(parts, [(hotels, 5_415), (euro, -5_415)]);

        // In euros alone: the listed rate on the day, the largest part taking what rounding left.
        let parts = rates
            .parts(
                &index,
                eur.id,
                day(2, 1),
                &[(meals, 333, 333), (taxis, 334, 334), (euro, -667, -667)],
            )
            .expect("the listed rate");
        assert_eq!(parts.iter().map(|(_, part)| part).sum::<i64>(), 0);
        assert_eq!(parts, [(meals, 360), (taxis, 361), (euro, -721)]);

        // An account's splits count together.
        let parts = rates
            .parts(
                &index,
                eur.id,
                day(2, 1),
                &[(meals, 333, 333), (euro, -667, -667), (meals, 334, 334)],
            )
            .expect("the listed rate");
        assert_eq!(parts, [(meals, 720), (euro, -720)]);

        // No rate so early: nothing to convert by.
        assert_eq!(
            rates.parts(
                &index,
                eur.id,
                day(1, 1),
                &[(meals, 100, 100), (euro, -100, -100)]
            ),
            None
        );
    }
}
