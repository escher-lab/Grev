//! Adding, changing and removing securities, and listing them.

use std::collections::HashMap;

use books_domain::{Commodity, CommodityId, CommodityKind, Listing, Scale};
use books_store::LatestPrice;

use crate::accounts::AccountIndex;
use crate::api::{
    CommandResult, CommodityView, Created, EditSecurity, SecuritiesView, SecurityInput,
    SecurityRef, SecurityView,
};
use crate::app::{App, Done, commands};
use crate::error::AppError;
use crate::invest::{commodities_by_id, price_view};

impl App {
    pub(crate) fn create_security(&mut self, input: SecurityInput) -> Result<Done, AppError> {
        let id = CommodityId::from_uuid(self.environment.new_uuid());
        let security = security_from(id, CommodityKind::Security, &input)?;
        self.check_code_free(&security)?;
        let new = self.change(commands::SECURITY_CREATE, &security.code);
        let committed = self
            .store
            .write(&new, |writer| writer.insert_commodity(&security))?;
        Ok((
            CommandResult::SecurityCreated(Created { id: id.to_string() }),
            committed.change_set,
            committed.tables,
        ))
    }

    pub(crate) fn edit_security(&mut self, request: EditSecurity) -> Result<Done, AppError> {
        let existing = self.security(&request.id)?;
        let mut security = security_from(existing.id, existing.kind, &request.security)?;
        // What the price service says it quotes in comes from the service's search; without
        // it, what it was stays.
        if request.security.quote_currency.is_none() {
            security.listing.quote_currency = existing.listing.quote_currency.clone();
        }
        if security == existing {
            return Ok((
                CommandResult::SecurityEdited(Created {
                    id: existing.id.to_string(),
                }),
                None,
                Vec::new(),
            ));
        }
        if security.scale != existing.scale && self.store.read().commodity_uses(existing.id)?.0 > 0
        {
            return Err(AppError::SecurityPlacesFixed {
                code: existing.code,
            });
        }
        self.check_code_free(&security)?;
        let new = self.change(commands::SECURITY_EDIT, &security.code);
        let committed = self
            .store
            .write(&new, |writer| writer.update_commodity(&security))?;
        Ok((
            CommandResult::SecurityEdited(Created {
                id: security.id.to_string(),
            }),
            committed.change_set,
            committed.tables,
        ))
    }

    pub(crate) fn delete_security(&mut self, request: &SecurityRef) -> Result<Done, AppError> {
        let security = self.security(&request.id)?;
        let read = self.store.read();
        let (accounts, transactions) = read.commodity_uses(security.id)?;
        let prices = read.prices_naming(security.id)?;
        if accounts + transactions + prices > 0 {
            return Err(AppError::SecurityInUse {
                code: security.code,
                accounts,
                prices,
            });
        }
        let new = self.change(commands::SECURITY_DELETE, &security.code);
        let committed = self
            .store
            .write(&new, |writer| writer.delete_commodity(security.id))?;
        Ok((
            CommandResult::SecurityDeleted(Created {
                id: security.id.to_string(),
            }),
            committed.change_set,
            committed.tables,
        ))
    }

    /// Every security, by code, with the accounts that hold it and its latest price.
    pub fn securities_view(&self) -> Result<SecuritiesView, AppError> {
        let book = self.book()?;
        let index = AccountIndex::load(self.store.read())?;
        let commodities = commodities_by_id(self)?;
        let latest_rows = self.store.read().latest_prices()?;
        // How many prices name each commodity, as what is priced or what it is priced in, from
        // the counts already found: no second pass over the prices.
        let mut named: HashMap<CommodityId, u64> = HashMap::new();
        for found in &latest_rows {
            *named.entry(found.row.commodity).or_default() += found.count;
            *named.entry(found.row.currency).or_default() += found.count;
        }
        let latest = latest_by_commodity(latest_rows, book.base_currency);

        let mut holders: HashMap<CommodityId, Vec<crate::api::AccountRef>> = HashMap::new();
        for (row, _) in index.in_order() {
            holders
                .entry(row.account.commodity)
                .or_default()
                .push(index.account_ref(row.account.id)?);
        }

        let mut securities: Vec<&Commodity> = commodities
            .values()
            .filter(|commodity| commodity.kind != CommodityKind::Currency)
            .collect();
        securities.sort_by(|a, b| {
            (a.code.to_lowercase(), &a.exchange).cmp(&(b.code.to_lowercase(), &b.exchange))
        });
        let mut views = Vec::with_capacity(securities.len());
        for security in securities {
            let accounts = holders.remove(&security.id).unwrap_or_default();
            let (latest_row, count) = match latest.get(&security.id) {
                Some((row, count)) => (Some(row), *count),
                None => (None, 0),
            };
            let named = named.get(&security.id).copied().unwrap_or(0);
            views.push(SecurityView {
                commodity: CommodityView::from(security),
                exchange: security.exchange.clone(),
                identifier: security.listing.identifier.clone(),
                quote_symbol: security.listing.quote_symbol.clone(),
                quote_currency: security.listing.quote_currency.clone(),
                fetch: security.listing.fetch,
                deletable: accounts.is_empty() && named == 0,
                accounts,
                latest: latest_row.map(|row| price_view(row, &commodities)),
                prices: u32::try_from(count).unwrap_or(u32::MAX),
            });
        }
        Ok(SecuritiesView { securities: views })
    }

    /// A security by id. A currency is not one.
    fn security(&self, id: &str) -> Result<Commodity, AppError> {
        let not_found = || AppError::SecurityNotFound {
            reference: id.to_owned(),
        };
        let id: CommodityId = id.trim().parse().map_err(|_| not_found())?;
        self.store
            .read()
            .commodity(id)?
            .filter(|found| found.kind != CommodityKind::Currency)
            .ok_or_else(not_found)
    }

    /// Refuses a code another security already has on the same exchange, whatever its case.
    fn check_code_free(&self, security: &Commodity) -> Result<(), AppError> {
        let taken = self
            .store
            .read()
            .commodities_by_code(&security.code)?
            .into_iter()
            .any(|other| {
                other.id != security.id
                    && other.kind != CommodityKind::Currency
                    && other.exchange.eq_ignore_ascii_case(&security.exchange)
            });
        if taken {
            return Err(AppError::SecurityCodeTaken {
                code: security.code.clone(),
                exchange: security.exchange.clone(),
            });
        }
        Ok(())
    }
}

/// A security as typed, its words tidied.
fn security_from(
    id: CommodityId,
    kind: CommodityKind,
    input: &SecurityInput,
) -> Result<Commodity, AppError> {
    let scale = Scale::new(input.places)?;
    let mut security = Commodity::new(id, kind, input.code.trim(), input.name.trim(), scale)?
        .listed_on(input.exchange.trim())?;
    security.listing = Listing {
        identifier: input.identifier.trim().to_owned(),
        quote_symbol: input.quote_symbol.trim().to_owned(),
        quote_currency: input
            .quote_currency
            .as_deref()
            .map(|code| code.trim().to_owned())
            .unwrap_or_default(),
        fetch: input.fetch,
    };
    Ok(security)
}

/// For each commodity, its latest price, in the book's currency where it has one there and
/// else in whichever currency has the latest, with how many prices it has in all.
pub(super) fn latest_by_commodity(
    latest: Vec<LatestPrice>,
    base: CommodityId,
) -> HashMap<CommodityId, (books_store::PriceRow, u64)> {
    let mut chosen: HashMap<CommodityId, (books_store::PriceRow, u64)> = HashMap::new();
    for found in latest {
        let commodity = found.row.commodity;
        match chosen.get_mut(&commodity) {
            None => {
                chosen.insert(commodity, (found.row, found.count));
            }
            Some((kept, count)) => {
                *count += found.count;
                let better = (found.row.currency == base, found.row.date)
                    > (kept.currency == base, kept.date);
                if better {
                    *kept = found.row;
                }
            }
        }
    }
    chosen
}
