//! Typing prices, bringing them in from files, and reading them back.

use std::collections::{BTreeSet, HashMap};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use books_domain::{Commodity, CommodityId, CommodityKind, Date, Price, PriceId, PriceSource};
use books_import::prices::{self as price_file, PriceProblem};
use books_store::PriceRow;

use crate::api::{
    CommandResult, CommodityView, Counted, Created, PriceFileInput, PriceFileProblem,
    PriceHistoryQuery, PriceHistoryView, PriceIds, PriceLayoutView, PriceListEntry, PriceListView,
    PricePreview, PricePreviewLine, SetPrice,
};
use crate::app::{App, Done, commands};
use crate::error::AppError;
use crate::invest::securities::latest_by_commodity;
use crate::invest::{commodities_by_id, price_view};

/// How many of a file's prices the preview lists.
const PREVIEWED: usize = 100;

/// Why a line of a file would not come in, beyond what reading it found.
const LINE_COMMODITY: &str = "prices.line_commodity";
const LINE_CURRENCY: &str = "prices.line_currency";
const LINE_SAME: &str = "prices.line_same";
const NO_COMMODITY: &str = "prices.no_commodity";

impl App {
    pub(crate) fn set_price(&mut self, request: &SetPrice) -> Result<Done, AppError> {
        let commodity = self.commodity_named(&request.commodity)?;
        let book = self.book()?;
        let (currency, add_currency) = match &request.currency {
            Some(reference) if !reference.trim().is_empty() => {
                self.currency_named_or_known(reference)?
            }
            _ => (
                self.store
                    .read()
                    .commodity(book.base_currency)?
                    .ok_or(AppError::MissingBook)?,
                false,
            ),
        };
        if commodity.id == currency.id {
            return Err(AppError::PriceSameCommodity);
        }
        let date = parse_date(&request.date)?;
        let price = Price::parse_decimal(request.price.trim())?;
        let replaced = match &request.replaces {
            Some(id) => {
                let id: PriceId = id.trim().parse()?;
                Some(
                    self.store
                        .read()
                        .price(id)?
                        .ok_or(AppError::PriceNotFound)?,
                )
            }
            None => None,
        };
        let row = PriceRow {
            id: PriceId::from_uuid(self.environment.new_uuid()),
            commodity: commodity.id,
            currency: currency.id,
            date,
            price,
            source: PriceSource::Typed,
        };
        let new = self.change(commands::PRICE_SET, &format!("{} {date}", commodity.code));
        let committed = self.store.write(&new, |writer| {
            if add_currency {
                writer.insert_commodity(&currency)?;
            }
            if let Some(old) = &replaced {
                writer.delete_price(old.id)?;
            }
            writer.put_price(&row)
        })?;
        Ok((
            CommandResult::PriceSet(Created {
                id: committed.value.to_string(),
            }),
            committed.change_set,
            committed.tables,
        ))
    }

    pub(crate) fn delete_prices(&mut self, request: &PriceIds) -> Result<Done, AppError> {
        let mut rows = Vec::with_capacity(request.ids.len());
        for id in &request.ids {
            let id: PriceId = id.trim().parse()?;
            rows.push(
                self.store
                    .read()
                    .price(id)?
                    .ok_or(AppError::PriceNotFound)?,
            );
        }
        let detail = match rows.as_slice() {
            [only] => {
                let code = self
                    .store
                    .read()
                    .commodity(only.commodity)?
                    .map(|commodity| commodity.code)
                    .unwrap_or_default();
                format!("{code} {}", only.date)
            }
            _ => rows.len().to_string(),
        };
        let new = self.change(commands::PRICE_DELETE, &detail);
        let committed = self.store.write(&new, |writer| {
            for row in &rows {
                writer.delete_price(row.id)?;
            }
            Ok::<_, AppError>(())
        })?;
        Ok((
            CommandResult::PricesDeleted(Counted {
                count: u32::try_from(rows.len()).unwrap_or(u32::MAX),
            }),
            committed.change_set,
            committed.tables,
        ))
    }

    /// Every security and currency besides the book's own, each with its latest price.
    pub fn price_list_view(&self) -> Result<PriceListView, AppError> {
        let book = self.book()?;
        let commodities = commodities_by_id(self)?;
        let latest = latest_by_commodity(self.store.read().latest_prices()?, book.base_currency);
        let mut listed: Vec<&Commodity> = commodities
            .values()
            .filter(|commodity| commodity.id != book.base_currency)
            .collect();
        listed.sort_by(|a, b| {
            (
                a.kind == CommodityKind::Currency,
                a.code.to_lowercase(),
                &a.exchange,
            )
                .cmp(&(
                    b.kind == CommodityKind::Currency,
                    b.code.to_lowercase(),
                    &b.exchange,
                ))
        });
        let base = commodities
            .get(&book.base_currency)
            .ok_or(AppError::MissingBook)?;
        Ok(PriceListView {
            base_currency: CommodityView::from(base),
            entries: listed
                .into_iter()
                .map(|commodity| {
                    let found = latest.get(&commodity.id);
                    PriceListEntry {
                        commodity: CommodityView::from(commodity),
                        exchange: commodity.exchange.clone(),
                        latest: found.map(|(row, _)| price_view(row, &commodities)),
                        count: found
                            .map_or(0, |(_, count)| u32::try_from(*count).unwrap_or(u32::MAX)),
                    }
                })
                .collect(),
        })
    }

    /// One commodity's prices, newest first.
    pub fn price_history_view(
        &self,
        query: &PriceHistoryQuery,
    ) -> Result<PriceHistoryView, AppError> {
        let commodity = self.commodity_named(&query.commodity)?;
        let currency = match &query.currency {
            Some(reference) if !reference.trim().is_empty() => {
                Some(self.commodity_named(reference)?.id)
            }
            _ => None,
        };
        let date = |text: &Option<String>| {
            text.as_deref()
                .filter(|text| !text.trim().is_empty())
                .map(parse_date)
                .transpose()
        };
        let commodities = commodities_by_id(self)?;
        let read = self.store.read();
        let rows = read.prices_of(commodity.id, currency, date(&query.from)?, date(&query.to)?)?;
        let currencies: BTreeSet<CommodityId> = read
            .prices_of(commodity.id, None, None, None)?
            .iter()
            .map(|row| row.currency)
            .collect();
        Ok(PriceHistoryView {
            commodity: CommodityView::from(&commodity),
            exchange: commodity.exchange.clone(),
            prices: rows
                .iter()
                .map(|row| price_view(row, &commodities))
                .collect(),
            currencies: currencies
                .into_iter()
                .filter_map(|id| commodities.get(&id))
                .map(CommodityView::from)
                .collect(),
        })
    }

    /// What a file of prices holds, and what importing it would bring in.
    pub fn preview_prices(&self, input: &PriceFileInput) -> Result<PricePreview, AppError> {
        let read = self.read_price_file(input)?;
        let lines = read
            .prices
            .iter()
            .take(PREVIEWED)
            .map(|found| PricePreviewLine {
                line: line_number(found.line),
                date: found.row.date.to_string(),
                commodity: CommodityView::from(&found.commodity),
                currency: CommodityView::from(&found.currency),
                price: crate::invest::price_text(found.row.price).0,
            })
            .collect();
        Ok(PricePreview {
            layout: PriceLayoutView::from(&read.file.layout),
            complete: read.file.complete,
            date_order_certain: read.file.date_choice.is_none_or(|choice| choice.certain),
            header: read.file.header.clone(),
            rows: read.file.rows.clone(),
            columns: read.file.columns,
            prices: lines,
            count: u32::try_from(read.prices.len()).unwrap_or(u32::MAX),
            problems: read.problems,
        })
    }

    pub(crate) fn import_prices(&mut self, input: &PriceFileInput) -> Result<Done, AppError> {
        let read = self.read_price_file(input)?;
        if read.prices.is_empty() {
            if read
                .problems
                .iter()
                .any(|problem| problem.code == NO_COMMODITY)
            {
                return Err(AppError::PricesNoCommodity);
            }
            return Err(AppError::PricesEmpty);
        }
        let new = self.change(commands::PRICE_IMPORT, input.file_name.trim());
        let committed = self.store.write(&new, |writer| {
            for currency in &read.new_currencies {
                writer.insert_commodity(currency)?;
            }
            for found in &read.prices {
                writer.put_price(&found.row)?;
            }
            Ok::<_, AppError>(())
        })?;
        Ok((
            CommandResult::PricesImported(Counted {
                count: u32::try_from(read.prices.len()).unwrap_or(u32::MAX),
            }),
            committed.change_set,
            committed.tables,
        ))
    }

    /// Reads a file of prices and works out what each line is of and in.
    fn read_price_file(&self, input: &PriceFileInput) -> Result<ReadPrices, AppError> {
        let bytes = STANDARD
            .decode(input.content.trim())
            .map_err(|_| AppError::FileRefused {
                code: "document.not_base64",
                file_name: input.file_name.clone(),
            })?;
        let layout = input.layout.as_ref().map(price_file::PriceLayout::from);
        let file = price_file::read(
            &bytes,
            layout.as_ref(),
            input.usual_date_order.map(Into::into),
        );
        let book = self.book()?;
        let chosen = match &input.commodity {
            Some(reference) if !reference.trim().is_empty() => {
                Some(self.commodity_named(reference)?)
            }
            _ => None,
        };
        let default_currency = match &input.currency {
            Some(reference) if !reference.trim().is_empty() => {
                self.currency_named_or_known(reference)?
            }
            _ => (
                self.store
                    .read()
                    .commodity(book.base_currency)?
                    .ok_or(AppError::MissingBook)?,
                false,
            ),
        };

        let mut names = Names::new(self.store.read().commodities()?);
        if default_currency.1 {
            names.add(default_currency.0.clone());
        }
        let mut read = ReadPrices {
            prices: Vec::new(),
            problems: file
                .problems
                .iter()
                .map(|problem: &PriceProblem| PriceFileProblem {
                    line: line_number(problem.line),
                    code: problem.code.to_owned(),
                    text: problem.text.clone(),
                })
                .collect(),
            new_currencies: if default_currency.1 {
                vec![default_currency.0.clone()]
            } else {
                Vec::new()
            },
            file,
        };
        // A day's price for a commodity in a currency, by where it is in the list: a later
        // line for the same day takes the earlier one's place.
        let mut at: HashMap<(CommodityId, CommodityId, Date), usize> = HashMap::new();
        for line in read.file.lines.clone() {
            let problem = |code: &str, text: &str| PriceFileProblem {
                line: line_number(line.line),
                code: code.to_owned(),
                text: text.to_owned(),
            };
            let commodity = if read.file.layout.symbol.is_some() {
                match names.commodity(&line.symbol) {
                    Some(found) => found,
                    None => {
                        read.problems.push(problem(LINE_COMMODITY, &line.symbol));
                        continue;
                    }
                }
            } else {
                match &chosen {
                    Some(found) => found.clone(),
                    None => {
                        read.problems.push(problem(NO_COMMODITY, ""));
                        continue;
                    }
                }
            };
            let currency = if read.file.layout.currency.is_some() && !line.currency.is_empty() {
                match names.currency(&line.currency, &mut read.new_currencies, || {
                    CommodityId::from_uuid(self.environment.new_uuid())
                }) {
                    Some(found) => found,
                    None => {
                        read.problems.push(problem(LINE_CURRENCY, &line.currency));
                        continue;
                    }
                }
            } else {
                default_currency.0.clone()
            };
            if commodity.id == currency.id {
                read.problems.push(problem(LINE_SAME, &commodity.code));
                continue;
            }
            let Ok(price) = Price::parse_decimal(&line.price) else {
                read.problems
                    .push(problem(PriceProblem::PRICE, &line.price));
                continue;
            };
            let found = FoundPrice {
                line: line.line,
                row: PriceRow {
                    id: PriceId::from_uuid(self.environment.new_uuid()),
                    commodity: commodity.id,
                    currency: currency.id,
                    date: line.date,
                    price,
                    source: PriceSource::File,
                },
                commodity,
                currency,
            };
            let key = (found.row.commodity, found.row.currency, found.row.date);
            match at.get(&key) {
                Some(&index) => read.prices[index] = found,
                None => {
                    at.insert(key, read.prices.len());
                    read.prices.push(found);
                }
            }
        }
        read.problems.sort_by_key(|problem| problem.line);
        Ok(read)
    }
}

struct ReadPrices {
    file: price_file::PriceFile,
    prices: Vec<FoundPrice>,
    problems: Vec<PriceFileProblem>,
    /// Currencies the file names that the book does not have yet, to add with its prices.
    new_currencies: Vec<Commodity>,
}

struct FoundPrice {
    line: u64,
    row: PriceRow,
    commodity: Commodity,
    currency: Commodity,
}

/// The book's commodities by the names a file may give them.
struct Names {
    commodities: Vec<Commodity>,
    found: HashMap<String, Option<usize>>,
}

impl Names {
    fn new(commodities: Vec<Commodity>) -> Self {
        Names {
            commodities,
            found: HashMap::new(),
        }
    }

    fn add(&mut self, commodity: Commodity) {
        self.commodities.push(commodity);
        self.found.clear();
    }

    /// What a file's symbol names: a commodity by its code, by `EXCHANGE:CODE`, by its symbol
    /// at the price service, or by its identifier, whatever the case. A currency's code names
    /// the currency, for a file of exchange rates.
    fn commodity(&mut self, symbol: &str) -> Option<Commodity> {
        let key = symbol.trim().to_lowercase();
        if key.is_empty() {
            return None;
        }
        if let Some(found) = self.found.get(&key) {
            return found.map(|at| self.commodities[at].clone());
        }
        let matches = |test: &dyn Fn(&Commodity) -> bool| -> Vec<usize> {
            self.commodities
                .iter()
                .enumerate()
                .filter(|(_, commodity)| test(commodity))
                .map(|(at, _)| at)
                .collect()
        };
        let exact = |field: &str| field.to_lowercase() == key;
        let candidates = [
            matches(&|commodity| exact(&commodity.code)),
            matches(&|commodity| {
                !commodity.exchange.is_empty()
                    && exact(&format!("{}:{}", commodity.exchange, commodity.code))
            }),
            matches(&|commodity| {
                !commodity.listing.quote_symbol.is_empty() && exact(&commodity.listing.quote_symbol)
            }),
            matches(&|commodity| {
                !commodity.listing.identifier.is_empty() && exact(&commodity.listing.identifier)
            }),
        ];
        // The first way of naming that finds exactly one commodity, or, for a code a currency
        // shares, the currency.
        let found = candidates.iter().find_map(|found| match found.as_slice() {
            [only] => Some(*only),
            [] => None,
            several => several
                .iter()
                .copied()
                .find(|at| self.commodities[*at].kind == CommodityKind::Currency),
        });
        self.found.insert(key, found);
        found.map(|at| self.commodities[at].clone())
    }

    /// A currency by its code: one the book has, or one this version knows, added to those
    /// the import will add.
    fn currency(
        &mut self,
        code: &str,
        added: &mut Vec<Commodity>,
        new_id: impl FnOnce() -> CommodityId,
    ) -> Option<Commodity> {
        if let Some(found) = self.commodity(code) {
            return (found.kind == CommodityKind::Currency).then_some(found);
        }
        let known = books_domain::commodity::known_currency(code.trim())?;
        let currency = Commodity::new(
            new_id(),
            CommodityKind::Currency,
            known.code,
            known.name,
            known.scale(),
        )
        .ok()?;
        added.push(currency.clone());
        self.add(currency.clone());
        Some(currency)
    }
}

fn line_number(line: u64) -> u32 {
    u32::try_from(line).unwrap_or(u32::MAX)
}

fn parse_date(text: &str) -> Result<Date, AppError> {
    crate::actions::parse_date(text.trim())
}
