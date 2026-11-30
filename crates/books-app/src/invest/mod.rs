//! Investments: securities, their prices, trades, lots and holdings.
//!
//! A security is a commodity like a currency, held in units in an account of its own. What
//! sets it apart is that it is listed somewhere, known by other codes, and has a price that
//! moves: a history of what one unit was worth, kept as exact fractions with where each figure
//! came from.
//!
//! Trades are ordinary transactions, entered through a guide that knows each kind of event and
//! marks the transaction with it. The lots and gains are worked out from the transactions
//! whenever they are wanted, and kept until the book changes.

pub mod fetch;
pub(crate) mod holdings;
mod investments;
pub(crate) mod lots;
pub(crate) mod performance;
mod prices;
mod securities;
mod trades;

pub(crate) use lots::LotsCache;
pub(crate) use trades::is_marked;

use std::collections::HashMap;

use books_domain::{Commodity, CommodityId, CommodityKind, Price};
use books_store::PriceRow;

use crate::api::{CommodityView, PriceView};
use crate::app::App;
use crate::error::AppError;

/// The most decimal places a price is shown to. A price that ends within them is shown
/// exactly; any other is rounded to them, and said to be.
const PRICE_PLACES: u8 = 12;

/// A price as decimal text, and whether that text is exact.
pub(crate) fn price_text(price: Price) -> (String, bool) {
    (
        price.to_decimal(0, PRICE_PLACES),
        price.is_exact_in(PRICE_PLACES),
    )
}

/// Every commodity in the book, by id.
pub(crate) fn commodities_by_id(app: &App) -> Result<HashMap<CommodityId, Commodity>, AppError> {
    Ok(app
        .store
        .read()
        .commodities()?
        .into_iter()
        .map(|commodity| (commodity.id, commodity))
        .collect())
}

pub(crate) fn price_view(
    row: &PriceRow,
    commodities: &HashMap<CommodityId, Commodity>,
) -> PriceView {
    let view = |id: CommodityId| {
        commodities
            .get(&id)
            .map(CommodityView::from)
            .unwrap_or_else(|| CommodityView {
                id: id.to_string(),
                kind: crate::api::CommodityKind::Other,
                code: String::new(),
                name: String::new(),
                scale: 0,
            })
    };
    let (price, exact) = price_text(row.price);
    PriceView {
        id: row.id.to_string(),
        commodity: view(row.commodity),
        currency: view(row.currency),
        date: row.date.to_string(),
        price,
        exact,
        source: row.source.into(),
    }
}

impl App {
    /// A commodity by what a person or another program calls it: its id, its code, or
    /// `EXCHANGE:CODE` for a security two exchanges list. Where a currency and something else
    /// share a code, the currency is meant.
    pub(crate) fn commodity_named(&self, reference: &str) -> Result<Commodity, AppError> {
        let reference = reference.trim();
        if let Ok(id) = reference.parse::<CommodityId>()
            && let Some(found) = self.store.read().commodity(id)?
        {
            return Ok(found);
        }
        if let Some(found) = self.find_commodity(reference)? {
            return Ok(found);
        }
        if let Some((exchange, code)) = reference.split_once(':') {
            let listed: Vec<Commodity> = self
                .store
                .read()
                .commodities_by_code(code.trim())?
                .into_iter()
                .filter(|found| found.exchange.eq_ignore_ascii_case(exchange.trim()))
                .collect();
            if let [only] = listed.as_slice() {
                return Ok(only.clone());
            }
        }
        Err(AppError::CommodityNotFound {
            code: reference.to_owned(),
        })
    }

    /// A currency by its id or code: one the book has, or else one this version knows, made
    /// ready to add. The second figure says whether it still needs adding.
    pub(crate) fn currency_named_or_known(
        &self,
        reference: &str,
    ) -> Result<(Commodity, bool), AppError> {
        match self.commodity_named(reference) {
            Ok(found) if found.kind == CommodityKind::Currency => Ok((found, false)),
            Ok(found) => Err(AppError::PriceNotInCurrency { code: found.code }),
            Err(AppError::CommodityNotFound { code }) => {
                let known = books_domain::commodity::known_currency(&code)
                    .ok_or(AppError::CommodityNotFound { code: code.clone() })?;
                let currency = Commodity::new(
                    CommodityId::from_uuid(self.environment.new_uuid()),
                    CommodityKind::Currency,
                    known.code,
                    known.name,
                    known.scale(),
                )?;
                Ok((currency, true))
            }
            Err(error) => Err(error),
        }
    }
}
