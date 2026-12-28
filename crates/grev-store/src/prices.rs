//! Prices and exchange rates: what a commodity was worth in a currency on a date.
//!
//! A commodity has at most one price a day from each source. Where several sources give one
//! for the same day, the strongest is taken: what a person typed, then a file they chose,
//! then what was fetched, then what came from GnuCash ([`PriceSource::rank`]).

use grev_domain::{CommodityId, Date, Price, PriceId, PriceSource};
use rusqlite::{OptionalExtension, Row, params};

use crate::error::StoreError;
use crate::queries::{Queries, parse};
use crate::store::Writer;

/// One price, as the book keeps it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct PriceRow {
    pub id: PriceId,
    /// What is priced: a security, or a currency for an exchange rate.
    pub commodity: CommodityId,
    /// What it is priced in.
    pub currency: CommodityId,
    pub date: Date,
    pub price: Price,
    pub source: PriceSource,
}

/// The latest price of one commodity in one currency, with how many the book holds.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct LatestPrice {
    pub row: PriceRow,
    /// How many prices the book holds for the commodity in that currency.
    pub count: u64,
}

/// A commodity's prices in one currency, one a day, oldest first.
pub type PriceSeries = Vec<(Date, Price)>;

/// Prices by what is priced and what it is priced in, each pair's oldest first.
pub type PricePairs = Vec<((CommodityId, CommodityId), PriceSeries)>;

const PRICE_COLUMNS: &str = "id, commodity_id, currency_id, date, num, den, source";

/// SQL that ranks a price's source, the strongest first, as [`PriceSource::rank`] does.
const SOURCE_RANK: &str = "CASE source WHEN 'typed' THEN 0 WHEN 'file' THEN 1
                                       WHEN 'gnucash' THEN 3 ELSE 2 END";

fn read_price(row: &Row<'_>) -> Result<PriceRow, StoreError> {
    let id: String = row.get(0)?;
    let commodity: String = row.get(1)?;
    let currency: String = row.get(2)?;
    let date: String = row.get(3)?;
    let source: String = row.get(6)?;
    Ok(PriceRow {
        id: parse(&id, "price id")?,
        commodity: parse(&commodity, "commodity id")?,
        currency: parse(&currency, "commodity id")?,
        date: parse(&date, "price date")?,
        price: Price::new(row.get(4)?, row.get(5)?).map_err(StoreError::corrupt)?,
        source: PriceSource::from_stored(&source)
            .ok_or_else(|| StoreError::corrupt(format!("`{source}` is not a price's source")))?,
    })
}

impl Writer<'_> {
    pub fn insert_price(&self, row: &PriceRow) -> Result<(), StoreError> {
        self.conn
            .prepare_cached(
                "INSERT INTO price (id, commodity_id, currency_id, date, num, den, source)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            )?
            .execute(params![
                row.id.to_string(),
                row.commodity.to_string(),
                row.currency.to_string(),
                row.date.to_string(),
                row.price.numerator(),
                row.price.denominator(),
                row.source.as_str(),
            ])?;
        Ok(())
    }

    /// Changes a price's date, figure and source. What it is a price of, and in, stays.
    pub fn update_price(&self, row: &PriceRow) -> Result<(), StoreError> {
        let updated = self
            .conn
            .prepare_cached(
                "UPDATE price SET date = ?2, num = ?3, den = ?4, source = ?5 WHERE id = ?1",
            )?
            .execute(params![
                row.id.to_string(),
                row.date.to_string(),
                row.price.numerator(),
                row.price.denominator(),
                row.source.as_str(),
            ])?;
        if updated != 1 {
            return Err(StoreError::NotFound {
                what: "price",
                id: row.id.to_string(),
            });
        }
        Ok(())
    }

    /// Records a price, taking the place of the one the same source gave for the same day, if
    /// there is one. Returns the id the price is kept under.
    pub fn put_price(&self, row: &PriceRow) -> Result<PriceId, StoreError> {
        let existing: Option<String> = self
            .conn
            .prepare_cached(
                "SELECT id FROM price
                  WHERE commodity_id = ?1 AND currency_id = ?2 AND date = ?3 AND source = ?4",
            )?
            .query_row(
                params![
                    row.commodity.to_string(),
                    row.currency.to_string(),
                    row.date.to_string(),
                    row.source.as_str(),
                ],
                |found| found.get(0),
            )
            .optional()?;
        match existing {
            Some(id) => {
                let id: PriceId = parse(&id, "price id")?;
                self.update_price(&PriceRow { id, ..row.clone() })?;
                Ok(id)
            }
            None => {
                self.insert_price(row)?;
                Ok(row.id)
            }
        }
    }

    pub fn delete_price(&self, id: PriceId) -> Result<(), StoreError> {
        let id = id.to_string();
        let deleted = self
            .conn
            .prepare_cached("DELETE FROM price WHERE id = ?1")?
            .execute([&id])?;
        if deleted != 1 {
            return Err(StoreError::NotFound { what: "price", id });
        }
        Ok(())
    }
}

impl Queries<'_> {
    /// Every price the book holds, by the days they are for. Of several for one day the strongest
    /// comes last.
    pub fn all_prices(&self) -> Result<Vec<PriceRow>, StoreError> {
        let mut statement = self.conn.prepare(&format!(
            "SELECT {PRICE_COLUMNS} FROM price
              ORDER BY date, commodity_id, currency_id, {SOURCE_RANK} DESC, source"
        ))?;
        let mut rows = statement.query([])?;
        let mut prices = Vec::new();
        while let Some(row) = rows.next()? {
            prices.push(read_price(row)?);
        }
        Ok(prices)
    }

    pub fn price(&self, id: PriceId) -> Result<Option<PriceRow>, StoreError> {
        let sql = format!("SELECT {PRICE_COLUMNS} FROM price WHERE id = ?1");
        self.conn
            .query_row(&sql, [id.to_string()], |row| Ok(read_price(row)))
            .optional()?
            .transpose()
    }

    /// A commodity's prices, in one currency or in all, newest first, between two dates where
    /// they are given. Prices from several sources on one day come strongest first.
    pub fn prices_of(
        &self,
        commodity: CommodityId,
        currency: Option<CommodityId>,
        from: Option<Date>,
        to: Option<Date>,
    ) -> Result<Vec<PriceRow>, StoreError> {
        let sql = format!(
            "SELECT {PRICE_COLUMNS} FROM price
              WHERE commodity_id = ?1
                AND (?2 IS NULL OR currency_id = ?2)
                AND (?3 IS NULL OR date >= ?3)
                AND (?4 IS NULL OR date <= ?4)
              ORDER BY date DESC, {SOURCE_RANK}, currency_id"
        );
        let mut statement = self.conn.prepare_cached(&sql)?;
        let mut rows = statement.query(params![
            commodity.to_string(),
            currency.map(|id| id.to_string()),
            from.map(|date| date.to_string()),
            to.map(|date| date.to_string()),
        ])?;
        let mut found = Vec::new();
        while let Some(row) = rows.next()? {
            found.push(read_price(row)?);
        }
        Ok(found)
    }

    /// The prices of some commodities in one currency, a day at a time: from `from` on, where
    /// it is given, up to `to`, each commodity's oldest first, one a day, the strongest
    /// source's. Only what working out values needs is read.
    pub fn price_series(
        &self,
        commodities: &[CommodityId],
        currency: CommodityId,
        from: Option<Date>,
        to: Date,
    ) -> Result<Vec<(CommodityId, PriceSeries)>, StoreError> {
        if commodities.is_empty() {
            return Ok(Vec::new());
        }
        let sql = format!(
            "SELECT commodity_id, date, num, den FROM price
              WHERE commodity_id IN (SELECT value FROM json_each(?1))
                AND currency_id = ?2
                AND (?3 IS NULL OR date >= ?3)
                AND date <= ?4
              ORDER BY commodity_id, date, {SOURCE_RANK}"
        );
        let ids: Vec<String> = commodities.iter().map(|id| format!("\"{id}\"")).collect();
        let mut statement = self.conn.prepare_cached(&sql)?;
        let mut rows = statement.query(params![
            format!("[{}]", ids.join(",")),
            currency.to_string(),
            from.map(|date| date.to_string()),
            to.to_string(),
        ])?;
        let mut series: Vec<(CommodityId, PriceSeries)> = Vec::new();
        let (mut last_commodity, mut last_date) = (String::new(), String::new());
        while let Some(row) = rows.next()? {
            let commodity: String = row.get(0)?;
            let date: String = row.get(1)?;
            // The first of a day is the strongest source's.
            if commodity == last_commodity && date == last_date {
                continue;
            }
            if commodity != last_commodity {
                series.push((parse(&commodity, "commodity id")?, Vec::new()));
                last_commodity.clone_from(&commodity);
            }
            let price = Price::new(row.get(2)?, row.get(3)?).map_err(StoreError::corrupt)?;
            if let Some((_, points)) = series.last_mut() {
                points.push((parse(&date, "price date")?, price));
            }
            last_date = date;
        }
        Ok(series)
    }

    /// Every price among `commodities`, each priced in another of them, up to `to`: for each pair
    /// its prices oldest first, one a day, the strongest source's. The rates between a book's
    /// currencies, read at once for converting a report.
    pub fn prices_among(
        &self,
        commodities: &[CommodityId],
        to: Date,
    ) -> Result<PricePairs, StoreError> {
        if commodities.len() < 2 {
            return Ok(Vec::new());
        }
        let sql = format!(
            "SELECT commodity_id, currency_id, date, num, den FROM price
              WHERE commodity_id IN (SELECT value FROM json_each(?1))
                AND currency_id IN (SELECT value FROM json_each(?1))
                AND date <= ?2
              ORDER BY commodity_id, currency_id, date, {SOURCE_RANK}"
        );
        let ids: Vec<String> = commodities.iter().map(|id| format!("\"{id}\"")).collect();
        let mut statement = self.conn.prepare_cached(&sql)?;
        let mut rows = statement.query(params![format!("[{}]", ids.join(",")), to.to_string()])?;
        let mut series: PricePairs = Vec::new();
        let (mut last_pair, mut last_date) = ((String::new(), String::new()), String::new());
        while let Some(row) = rows.next()? {
            let commodity: String = row.get(0)?;
            let currency: String = row.get(1)?;
            let date: String = row.get(2)?;
            let same_pair = last_pair.0 == commodity && last_pair.1 == currency;
            // The first of a day is the strongest source's.
            if same_pair && date == last_date {
                continue;
            }
            if !same_pair {
                series.push((
                    (
                        parse(&commodity, "commodity id")?,
                        parse(&currency, "commodity id")?,
                    ),
                    Vec::new(),
                ));
                last_pair = (commodity, currency);
            }
            let price = Price::new(row.get(3)?, row.get(4)?).map_err(StoreError::corrupt)?;
            if let Some((_, points)) = series.last_mut() {
                points.push((parse(&date, "price date")?, price));
            }
            last_date = date;
        }
        Ok(series)
    }

    /// The price of a commodity in a currency on a date: the latest on or before it, from the
    /// strongest source that gave one that day. `None` if there is none so early.
    pub fn price_on(
        &self,
        commodity: CommodityId,
        currency: CommodityId,
        on: Date,
    ) -> Result<Option<PriceRow>, StoreError> {
        let sql = format!(
            "SELECT {PRICE_COLUMNS} FROM price
              WHERE commodity_id = ?1 AND currency_id = ?2 AND date <= ?3
              ORDER BY date DESC, {SOURCE_RANK}
              LIMIT 1"
        );
        self.conn
            .prepare_cached(&sql)?
            .query_row(
                params![commodity.to_string(), currency.to_string(), on.to_string()],
                |row| Ok(read_price(row)),
            )
            .optional()?
            .transpose()
    }

    /// The first price of a commodity in a currency on or after a date, from the strongest
    /// source that gave one that day. `None` if there is none so late.
    pub fn price_from(
        &self,
        commodity: CommodityId,
        currency: CommodityId,
        on: Date,
    ) -> Result<Option<PriceRow>, StoreError> {
        let sql = format!(
            "SELECT {PRICE_COLUMNS} FROM price
              WHERE commodity_id = ?1 AND currency_id = ?2 AND date >= ?3
              ORDER BY date, {SOURCE_RANK}
              LIMIT 1"
        );
        self.conn
            .prepare_cached(&sql)?
            .query_row(
                params![commodity.to_string(), currency.to_string(), on.to_string()],
                |row| Ok(read_price(row)),
            )
            .optional()?
            .transpose()
    }

    /// The latest price of a commodity in a currency, from the strongest source that gave one
    /// that day: a single step down the index.
    pub fn latest_price(
        &self,
        commodity: CommodityId,
        currency: CommodityId,
    ) -> Result<Option<PriceRow>, StoreError> {
        let sql = format!(
            "SELECT {PRICE_COLUMNS} FROM price
              WHERE commodity_id = ?1 AND currency_id = ?2
              ORDER BY date DESC, {SOURCE_RANK}
              LIMIT 1"
        );
        self.conn
            .prepare_cached(&sql)?
            .query_row(
                params![commodity.to_string(), currency.to_string()],
                |row| Ok(read_price(row)),
            )
            .optional()?
            .transpose()
    }

    /// For each commodity and currency the book has prices for, the latest, with how many
    /// there are.
    pub fn latest_prices(&self) -> Result<Vec<LatestPrice>, StoreError> {
        // Each pair is found once, then its latest price is a single step down the index.
        let pairs: Vec<(String, String, i64)> = self
            .conn
            .prepare_cached(
                "SELECT commodity_id, currency_id, COUNT(*) FROM price
                  GROUP BY commodity_id, currency_id ORDER BY commodity_id, currency_id",
            )?
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?
            .collect::<Result<_, _>>()?;
        let sql = format!(
            "SELECT {PRICE_COLUMNS} FROM price
              WHERE commodity_id = ?1 AND currency_id = ?2
              ORDER BY date DESC, {SOURCE_RANK}
              LIMIT 1"
        );
        let mut statement = self.conn.prepare_cached(&sql)?;
        let mut latest = Vec::with_capacity(pairs.len());
        for (commodity, currency, count) in pairs {
            let row =
                statement.query_row(params![commodity, currency], |row| Ok(read_price(row)))??;
            latest.push(LatestPrice {
                row,
                count: count.unsigned_abs(),
            });
        }
        Ok(latest)
    }

    /// How many prices name a commodity, as what is priced or what it is priced in.
    pub fn prices_naming(&self, commodity: CommodityId) -> Result<u64, StoreError> {
        let count: i64 = self.conn.query_row(
            "SELECT (SELECT COUNT(*) FROM price WHERE commodity_id = ?1)
                  + (SELECT COUNT(*) FROM price WHERE currency_id = ?1)",
            [commodity.to_string()],
            |row| row.get(0),
        )?;
        Ok(count.unsigned_abs())
    }

    /// How many accounts hold a commodity, and how many transactions are in it.
    pub fn commodity_uses(&self, commodity: CommodityId) -> Result<(u64, u64), StoreError> {
        let id = commodity.to_string();
        let (accounts, transactions): (i64, i64) = self.conn.query_row(
            "SELECT (SELECT COUNT(*) FROM account WHERE commodity_id = ?1),
                    (SELECT COUNT(*) FROM txn WHERE currency_id = ?1)",
            [&id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?;
        Ok((accounts.unsigned_abs(), transactions.unsigned_abs()))
    }
}
