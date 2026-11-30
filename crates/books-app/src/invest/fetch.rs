//! Prices from the internet, as the engine sees them: what to ask for, and storing what comes
//! back.
//!
//! The engine never opens a connection. The command line, the desktop shell or the
//! development server asks it for the plan, makes the calls outside the book's lock, and hands
//! back what came, which is stored in one change set and undone as one.
//!
//! The plan names only what is sent: each security set to be fetched, by its symbol at EODHD
//! and the first day wanted, and each currency whose rate against the euro the European
//! Central Bank is asked for. Nothing else in the book leaves it.

use std::collections::HashMap;

use books_domain::{Commodity, CommodityId, CommodityKind, Date, Price, PriceId, PriceSource};
use books_store::PriceRow;
use jiff::ToSpan;

use crate::actions::parse_date;
use crate::api::{
    AddFetchedPrices, CommandResult, CommodityView, Counted, FetchRate, FetchSecurity,
    PriceFetchPlan, PriceFetchQuery, PriceSourceView, ScheduleDay,
};
use crate::app::{App, Done, commands};
use crate::error::AppError;

/// The euro, which the European Central Bank gives its rates against.
const EURO: &str = "EUR";

/// The first day the European Central Bank published its reference rates.
fn first_reference_day() -> Date {
    Date::constant(1999, 1, 4)
}

/// Currencies quoted in hundredths, and the whole currency their prices are kept in.
pub const HUNDREDTHS: &[(&str, &str)] = &[
    ("GBX", "GBP"),
    ("GBp", "GBP"),
    ("ZAc", "ZAR"),
    ("ZAC", "ZAR"),
    ("ILA", "ILS"),
];

/// EODHD's code for where a security is listed, from the names GnuCash and people use.
fn exchange_suffix(exchange: &str) -> String {
    match exchange.trim().to_uppercase().as_str() {
        "" | "US" | "NYSE" | "NASDAQ" | "AMEX" | "NYSEARCA" | "ARCA" | "BATS" | "NYSEMKT"
        | "FUND" | "MUTUAL" => "US".to_owned(),
        "LSE" | "LON" | "LONDON" => "LSE".to_owned(),
        "XETRA" | "XETR" | "ETR" => "XETRA".to_owned(),
        "FRA" | "FRANKFURT" => "F".to_owned(),
        "PA" | "EPA" | "PARIS" => "PA".to_owned(),
        "AS" | "AMS" | "AMSTERDAM" => "AS".to_owned(),
        "TSX" | "TO" | "TORONTO" => "TO".to_owned(),
        "TSXV" | "V" => "V".to_owned(),
        other => other.to_owned(),
    }
}

/// A security's symbol at EODHD: the one it was given, or its code with its exchange's.
pub fn symbol_of(security: &Commodity) -> String {
    let given = security.listing.quote_symbol.trim();
    if given.is_empty() {
        format!("{}.{}", security.code, exchange_suffix(&security.exchange))
    } else {
        given.to_owned()
    }
}

impl App {
    /// What fetching prices would ask for, up to today: each security set to be fetched from
    /// the day after its latest price, or the first day it was held; and, where the book keeps
    /// more than one currency, each currency's rate against the euro from the day after its
    /// latest, or the book's first day.
    pub fn price_fetch_plan(&self, query: &PriceFetchQuery) -> Result<PriceFetchPlan, AppError> {
        let today = self.today(&ScheduleDay {
            today: query.today.clone(),
        })?;
        let book = self.book()?;
        let read = self.store.read();
        let commodities = read.commodities()?;
        let currencies: Vec<&Commodity> = commodities
            .iter()
            .filter(|commodity| commodity.kind == CommodityKind::Currency)
            .collect();
        let by_code = |code: &str| currencies.iter().copied().find(|found| found.code == code);
        let next = |date: Date| date.checked_add(1.day()).unwrap_or(date);
        let first_day = read.first_post_date()?.unwrap_or(today);

        // When each security was first held, from the transactions its lots are worked out
        // from.
        let worked = self.worked_out()?;
        let mut first_held: HashMap<CommodityId, Date> = HashMap::new();
        for event in &worked.inputs.events {
            for leg in &event.legs {
                if let Some(holding) = worked.inputs.holdings.get(&leg.account) {
                    first_held.entry(holding.commodity).or_insert(event.date);
                }
            }
        }

        let mut securities = Vec::new();
        for security in commodities
            .iter()
            .filter(|commodity| commodity.kind != CommodityKind::Currency)
            .filter(|commodity| commodity.listing.fetch)
        {
            let quoted = security.listing.quote_currency.trim();
            let whole = HUNDREDTHS
                .iter()
                .find(|(part, _)| *part == quoted)
                .map(|(_, whole)| *whole);
            // The currency its prices are kept in: the one EODHD quotes, in whole units; else
            // that of its latest price; else the book's.
            let mut latest: Option<PriceRow> = None;
            for currency in &currencies {
                if let Some(found) = read.latest_price(security.id, currency.id)?
                    && latest.as_ref().is_none_or(|kept| found.date > kept.date)
                {
                    latest = Some(found);
                }
            }
            let currency = match whole.or((!quoted.is_empty()).then_some(quoted)) {
                Some(code) => code.to_owned(),
                None => match &latest {
                    Some(row) => currencies
                        .iter()
                        .find(|found| found.id == row.currency)
                        .map(|found| found.code.clone())
                        .unwrap_or_default(),
                    None => currencies
                        .iter()
                        .find(|found| found.id == book.base_currency)
                        .map(|found| found.code.clone())
                        .unwrap_or_default(),
                },
            };
            let kept = match by_code(&currency) {
                Some(found) => read.latest_price(security.id, found.id)?,
                None => None,
            };
            let from = match kept {
                Some(row) => next(row.date),
                None => first_held.get(&security.id).copied().unwrap_or(first_day),
            };
            if from > today {
                continue;
            }
            securities.push(FetchSecurity {
                security: CommodityView::from(security),
                symbol: symbol_of(security),
                quoted_in: if quoted.is_empty() {
                    currency.clone()
                } else {
                    quoted.to_owned()
                },
                currency,
                from: from.to_string(),
            });
        }

        // The rates, where there is more than one currency to convert between.
        let mut rates = Vec::new();
        if currencies.len() > 1 {
            let euro = by_code(EURO);
            for currency in currencies.iter().filter(|found| found.code != EURO) {
                let latest = match euro {
                    Some(euro) => read.latest_price(euro.id, currency.id)?.map(|row| row.date),
                    None => None,
                };
                let from = latest.map_or(first_day.max(first_reference_day()), next);
                if from > today {
                    continue;
                }
                rates.push(FetchRate {
                    currency: CommodityView::from(*currency),
                    from: from.to_string(),
                });
            }
        }
        Ok(PriceFetchPlan {
            today: today.to_string(),
            securities,
            rates,
        })
    }

    /// Stores prices and rates fetched, in one change set. A currency the book lacks, such as
    /// the euro rates are given against, is added.
    pub(crate) fn add_fetched_prices(
        &mut self,
        request: &AddFetchedPrices,
    ) -> Result<Done, AppError> {
        if request.prices.is_empty() {
            return Err(AppError::PricesEmpty);
        }
        let mut found: HashMap<String, Commodity> = HashMap::new();
        let mut added: HashMap<String, Commodity> = HashMap::new();
        let mut rows = Vec::with_capacity(request.prices.len());
        for fetched in &request.prices {
            let source = match fetched.source {
                PriceSourceView::Ecb => PriceSource::Ecb,
                PriceSourceView::Eodhd => PriceSource::Eodhd,
                _ => return Err(AppError::PricesNotFetched),
            };
            let commodity = self.fetched_commodity(&fetched.commodity, &mut found, &mut added)?;
            let currency = self.fetched_commodity(&fetched.currency, &mut found, &mut added)?;
            if currency.kind != CommodityKind::Currency {
                return Err(AppError::PriceNotInCurrency {
                    code: currency.code,
                });
            }
            if commodity.id == currency.id {
                return Err(AppError::PriceSameCommodity);
            }
            rows.push(PriceRow {
                id: PriceId::from_uuid(self.environment.new_uuid()),
                commodity: commodity.id,
                currency: currency.id,
                date: parse_date(&fetched.date)?,
                price: Price::parse_decimal(fetched.price.trim())?,
                source,
            });
        }
        let new = self.change(commands::PRICE_FETCH, &rows.len().to_string());
        let committed = self.store.write(&new, |writer| {
            for currency in added.values() {
                writer.insert_commodity(currency)?;
            }
            for row in &rows {
                writer.put_price(row)?;
            }
            Ok::<_, AppError>(())
        })?;
        Ok((
            CommandResult::PricesFetched(Counted {
                count: u32::try_from(rows.len()).unwrap_or(u32::MAX),
            }),
            committed.change_set,
            committed.tables,
        ))
    }

    /// What a fetched price names: a commodity the book has, by id or code, or a currency this
    /// version knows, added once however often it is named.
    fn fetched_commodity(
        &self,
        reference: &str,
        found: &mut HashMap<String, Commodity>,
        added: &mut HashMap<String, Commodity>,
    ) -> Result<Commodity, AppError> {
        let key = reference.trim().to_owned();
        if let Some(known) = found.get(&key) {
            return Ok(known.clone());
        }
        let commodity = match self.commodity_named(&key) {
            Ok(commodity) => commodity,
            Err(AppError::CommodityNotFound { .. }) => {
                let (currency, new) = self.currency_named_or_known(&key)?;
                if new {
                    added
                        .entry(currency.code.clone())
                        .or_insert(currency)
                        .clone()
                } else {
                    currency
                }
            }
            Err(error) => return Err(error),
        };
        found.insert(key, commodity.clone());
        Ok(commodity)
    }
}
