//! The investment reports: the portfolio, the lots, the gains taken in a tax year, a price
//! history, a holding's cost basis trade by trade, and its performance.
//!
//! Each is worked out from what the Investments screen is: the same lots, prices and history of
//! money in and out, so their figures agree with it. Money is in the book's currency, converted
//! as the screen converts it, except where a report is about one security: a lot's cost and a
//! price stay in their own currency.

use std::collections::{HashMap, HashSet};

use books_domain::{
    AccountId, AccountKind, Amount, Commodity, CommodityId, CommodityKind, Date, DateRange, Preset,
    Price, Scale, SplitId, TransactionId, YearStart,
};
use books_invest::{Lot, WashSale, term, trace, wash_sales};
use books_store::{PriceRow, Queries};
use jiff::ToSpan;

use super::statement::preset_of;
use crate::accounts::AccountIndex;
use crate::actions::parse_date;
use crate::api::{
    AccountRef, CommodityView, CostBasisReport, CostOpening, CostStep, GainsPart, GainsReport,
    GainsRow, InvestmentReportBody, InvestmentReportKind, InvestmentReportQuery,
    InvestmentReportView, InvestmentsQuery, LotEntry, LotSale, LotsHolding, LotsReport,
    PerformanceLine, PerformanceReport, PortfolioFigures, PortfolioGroup, PortfolioReport,
    PortfolioRow, PriceDay, PriceHistoryReport, PricedTrade, ReturnPeriod, ScheduleDay, TradeKind,
    WashReplacementView, WashView,
};
use crate::app::App;
use crate::convert::lots_opened;
use crate::error::AppError;
use crate::invest::holdings::shares_text;
use crate::invest::lots::{WorkedOut, problem_views};
use crate::invest::performance::{History, PeriodFigures, PriceBook};
use crate::invest::{commodities_by_id, price_text, price_view};

fn money(amount: i64, scale: Scale) -> String {
    Amount::from_minor(amount).to_decimal(scale)
}

/// `part` over `whole` as a percentage to one place, where `whole` is above nought.
fn percent(part: i128, whole: i128) -> Option<String> {
    (whole > 0)
        .then(|| books_invest::Fixed::ratio(part, whole))
        .flatten()
        .map(|ratio| ratio.percent(1))
}

/// What one share cost, to four places, as a person reads a cost a share.
fn per_share(cost: i64, cost_scale: Scale, shares: i64, share_scale: Scale) -> Option<String> {
    Price::implied(
        Amount::from_minor(cost),
        cost_scale,
        Amount::from_minor(shares),
        share_scale,
    )
    .ok()
    .map(|price| price.to_decimal(2, 4))
}

/// What the report covers, everything it needs to know of the book.
struct Book {
    index: AccountIndex,
    base: Commodity,
    year_start: YearStart,
    today: Date,
    us: bool,
}

/// The dates a query asks for: by name, given outright, or else `default`.
fn dates(
    query: &InvestmentReportQuery,
    year: YearStart,
    today: Date,
    default: Preset,
) -> Result<DateRange, AppError> {
    let read = |text: &Option<String>| -> Result<Option<Date>, AppError> {
        match text.as_deref().map(str::trim) {
            Some(text) if !text.is_empty() => parse_date(text).map(Some),
            _ => Ok(None),
        }
    };
    Ok(match (read(&query.from)?, read(&query.to)?) {
        (Some(from), Some(to)) => DateRange::new(from, to)?,
        (None, Some(to)) => DateRange {
            from: year.year_of(to).from.min(to),
            to,
        },
        (Some(from), None) => DateRange::new(from, today.max(from))?,
        (None, None) => {
            // Nothing is held, priced or traded after today: a period by name ends today at
            // the latest, so this year is the year so far.
            let range = query
                .preset
                .map(preset_of)
                .unwrap_or(default)
                .range(year, today);
            DateRange {
                from: range.from,
                to: range.to.min(today).max(range.from),
            }
        }
    })
}

/// Whether a query names any dates.
fn asks_dates(query: &InvestmentReportQuery) -> bool {
    let given = |text: &Option<String>| text.as_deref().is_some_and(|text| !text.trim().is_empty());
    query.preset.is_some() || given(&query.from) || given(&query.to)
}

/// The accounts holding a security that a report covers: those below `account`, or holding
/// `security`, or every one.
fn scope_of(
    worked: &WorkedOut,
    index: &AccountIndex,
    account: Option<AccountId>,
    security: Option<CommodityId>,
) -> HashSet<AccountId> {
    let below: Option<HashSet<AccountId>> =
        account.map(|account| index.subtree(account).into_iter().collect());
    worked
        .inputs
        .holdings
        .values()
        .filter(|holding| {
            below
                .as_ref()
                .is_none_or(|below| below.contains(&holding.account))
        })
        .filter(|holding| security.is_none_or(|security| security == holding.commodity))
        .map(|holding| holding.account)
        .collect()
}

/// The account a leg-carrying transaction is about among `accounts`: the one whose shares it
/// moved most.
fn main_account(event: &books_invest::Event, accounts: &HashSet<AccountId>) -> Option<AccountId> {
    event
        .legs
        .iter()
        .filter(|leg| accounts.contains(&leg.account))
        .max_by_key(|leg| leg.quantity.unsigned_abs())
        .map(|leg| leg.account)
}

impl App {
    /// One of the investment reports.
    pub fn investment_report_view(
        &self,
        query: &InvestmentReportQuery,
    ) -> Result<InvestmentReportView, AppError> {
        let stored = self.book()?;
        let today = self.today(&ScheduleDay {
            today: query.today.clone(),
        })?;
        let index = AccountIndex::load(self.store.read())?;
        let base = index.commodity(stored.base_currency)?.clone();
        let us = self.store.read().book_investing()?.tax_rules == "us";
        let worked = self.worked_out()?;
        let book = Book {
            index,
            base,
            year_start: stored.year_start,
            today,
            us,
        };
        let index = &book.index;

        // What can be chosen: the accounts holding a security and those above them, and every
        // security, then the currencies besides the book's.
        let mut wanted: HashSet<AccountId> = HashSet::new();
        for holding in worked.inputs.holdings.values() {
            let mut at = Some(holding.account);
            while let Some(account) = at {
                if !wanted.insert(account) {
                    break;
                }
                at = index.get(account).and_then(|row| row.account.parent);
            }
        }
        let mut accounts = Vec::new();
        for (row, _) in index.in_order() {
            if wanted.contains(&row.account.id) {
                accounts.push(index.account_ref(row.account.id)?);
            }
        }
        let mut commodities: Vec<Commodity> = self
            .store
            .read()
            .commodities()?
            .into_iter()
            .filter(|commodity| commodity.kind != CommodityKind::Currency)
            .collect();
        commodities.sort_by(|a, b| a.code.cmp(&b.code).then(a.exchange.cmp(&b.exchange)));
        let mut securities: Vec<CommodityView> =
            commodities.iter().map(CommodityView::from).collect();
        securities.extend(
            index
                .currencies(book.base.id)
                .into_iter()
                .filter(|currency| currency.id != book.base.id)
                .map(CommodityView::from),
        );

        let account = query
            .account
            .as_deref()
            .filter(|reference| !reference.trim().is_empty())
            .map(|reference| index.resolve(reference).map(|row| row.account.id))
            .transpose()?;
        let security = query
            .security
            .as_deref()
            .filter(|reference| !reference.trim().is_empty())
            .map(|reference| self.commodity_named(reference))
            .transpose()?;

        let mut view = InvestmentReportView {
            report: query.report,
            from: None,
            to: today.to_string(),
            today: today.to_string(),
            year_start: book.year_start.to_string(),
            currency: CommodityView::from(&book.base),
            accounts,
            securities,
            account: account.map(|id| index.account_ref(id)).transpose()?,
            security: security.as_ref().map(CommodityView::from),
            year: None,
            sold: query.sold,
            untaxed: query.untaxed,
            us,
            body: InvestmentReportBody::Empty,
            left_out: Vec::new(),
            problems: Vec::new(),
        };
        let security_id = security.as_ref().map(|security| security.id);
        view.body = match query.report {
            InvestmentReportKind::Portfolio => {
                self.portfolio_report(query, &book, account, security_id, &mut view)?
            }
            InvestmentReportKind::Lots => {
                self.lots_report(query, &book, account, security_id, &mut view)?
            }
            InvestmentReportKind::RealizedGains => {
                self.gains_report(query, &book, account, security_id, &mut view)?
            }
            InvestmentReportKind::PriceHistory => {
                self.price_history_report(query, &book, security, &mut view)?
            }
            InvestmentReportKind::CostBasis => {
                self.cost_basis_report(query, &book, account, security_id, &mut view)?
            }
            InvestmentReportKind::Performance => {
                self.performance_report(query, &book, &mut view)?
            }
        };
        Ok(view)
    }

    /// The fees each transaction paid, in its currency: those a trade entered here gave, and on
    /// a purchase or a sale brought in, what it put into spending accounts.
    fn fees_paid(
        &self,
        worked: &WorkedOut,
        index: &AccountIndex,
    ) -> Result<HashMap<TransactionId, i64>, AppError> {
        let marked: HashMap<TransactionId, String> =
            self.store.read().trade_fees()?.into_iter().collect();
        let mut fees = HashMap::new();
        for event in &worked.inputs.events {
            if let Some(text) = marked.get(&event.id) {
                let scale = index.commodity(event.currency)?.scale;
                if let Ok(amount) = Amount::parse_decimal(text, scale) {
                    fees.insert(event.id, amount.minor());
                }
                continue;
            }
            let traded = event.legs.iter().any(|leg| {
                worked.inputs.holdings.contains_key(&leg.account)
                    && leg.quantity != 0
                    && leg.value != 0
            });
            if !traded {
                continue;
            }
            let spent: i64 = event
                .legs
                .iter()
                .filter(|leg| {
                    index
                        .get(leg.account)
                        .is_some_and(|row| row.account.kind == AccountKind::Expense)
                })
                .map(|leg| leg.value)
                .sum();
            if spent > 0 {
                fees.insert(event.id, spent);
            }
        }
        Ok(fees)
    }

    // -------------------------------------------------------------------------------------
    // The portfolio
    // -------------------------------------------------------------------------------------

    fn portfolio_report(
        &self,
        query: &InvestmentReportQuery,
        book: &Book,
        account: Option<AccountId>,
        security: Option<CommodityId>,
        view: &mut InvestmentReportView,
    ) -> Result<InvestmentReportBody, AppError> {
        let index = &book.index;
        let range = dates(query, book.year_start, book.today, Preset::ThisYear)?;
        view.from = Some(range.from.to_string());
        view.to = range.to.to_string();
        let screen = self.investments_view(&InvestmentsQuery {
            as_of: Some(range.to.to_string()),
            show_sold: query.sold,
        })?;
        let worked = self.worked_as_of(range.to)?;
        if worked.inputs.holdings.is_empty() {
            return Ok(InvestmentReportBody::Empty);
        }
        let scope = scope_of(&worked, index, account, security);
        let read = self.store.read();
        let rates = self.rates(index, &book.base)?;
        let scale = book.base.scale;
        let parse = |text: Option<&String>| -> Option<i64> {
            text.and_then(|text| Amount::parse_decimal(text, scale).ok())
                .map(Amount::minor)
        };
        let base_id = book.base.id.to_string();

        // The rows the screen shows that the report covers, and which of them count in its totals.
        let mut counted: HashSet<AccountId> = HashSet::new();
        let mut shown: Vec<(
            Option<AccountRef>,
            Option<i64>,
            Vec<&crate::api::InvestmentRow>,
        )> = Vec::new();
        for group in &screen.groups {
            let rows: Vec<&crate::api::InvestmentRow> = group
                .rows
                .iter()
                .filter(|row| {
                    row.account
                        .id
                        .parse::<AccountId>()
                        .is_ok_and(|id| scope.contains(&id))
                })
                .collect();
            if rows.is_empty() {
                continue;
            }
            for row in &rows {
                if row
                    .currency
                    .as_ref()
                    .is_some_and(|currency| currency.id == base_id)
                    && let Ok(id) = row.account.id.parse::<AccountId>()
                {
                    counted.insert(id);
                }
            }
            // A brokerage's cash counts where the report covers the brokerage itself.
            let cash_counts = security.is_none()
                && group.account.as_ref().is_some_and(|parent| {
                    account.is_none_or(|asked| {
                        parent
                            .id
                            .parse::<AccountId>()
                            .is_ok_and(|parent| index.subtree(asked).contains(&parent))
                    })
                });
            let cash = if cash_counts {
                parse(group.cash.as_ref())
            } else {
                None
            };
            shown.push((group.account.clone(), cash, rows));
        }

        // Over the dates: the gains taken, by account, and the fees, by the account they bought
        // or sold in.
        let opened = lots_opened(&worked.lots);
        let mut realized: HashMap<AccountId, i64> = HashMap::new();
        for disposal in &worked.lots.disposals {
            if disposal.date < range.from
                || disposal.date > range.to
                || !counted.contains(&disposal.account)
            {
                continue;
            }
            let came_in = disposal
                .lot
                .and_then(|lot| opened.get(&(disposal.account, lot)).copied())
                .unwrap_or(disposal.date);
            if let Some(gain) = rates.gain_of(disposal, came_in) {
                *realized.entry(disposal.account).or_default() += gain;
            }
        }
        let fees_paid = self.fees_paid(&worked, index)?;
        let mut fees: HashMap<AccountId, i64> = HashMap::new();
        for event in &worked.inputs.events {
            if event.date < range.from || event.date > range.to {
                continue;
            }
            let Some(paid) = fees_paid.get(&event.id) else {
                continue;
            };
            if let Some(account) = main_account(event, &counted)
                && let Some(paid) = rates.convert(*paid, event.currency, event.date)
            {
                *fees.entry(account).or_default() += paid;
            }
        }
        let securities: HashSet<CommodityId> = counted
            .iter()
            .filter_map(|account| worked.inputs.holdings.get(account))
            .map(|holding| holding.commodity)
            .collect();
        let prices = PriceBook::load(&read, securities, &rates, Some(range.from), range.to)?;
        // Each holding's own transactions, so that each holding's history reads only those.
        let mut own: HashMap<AccountId, Vec<&books_invest::Event>> = HashMap::new();
        for event in &worked.inputs.events {
            let mut seen: Vec<AccountId> = Vec::new();
            for leg in &event.legs {
                if counted.contains(&leg.account) && !seen.contains(&leg.account) {
                    seen.push(leg.account);
                    own.entry(leg.account).or_default().push(event);
                }
            }
        }
        // What some accounts made over the dates.
        let made = |accounts: &HashSet<AccountId>| -> Result<(PeriodFigures, i64), AppError> {
            let history = match accounts.iter().next() {
                Some(only) if accounts.len() == 1 => History::of_events(
                    own.get(only).into_iter().flatten().copied(),
                    &worked.inputs.gains_accounts,
                    index,
                    &read,
                    accounts,
                    &rates,
                    range.to,
                )?,
                _ => History::of(&worked, index, &read, accounts, &rates, range.to)?,
            };
            Ok((
                history.period(range.from, range.to, &prices),
                history.income_between(range.from, range.to),
            ))
        };
        let over = |figures: &mut PortfolioFigures,
                    accounts: &HashSet<AccountId>|
         -> Result<(), AppError> {
            if accounts.is_empty() {
                return Ok(());
            }
            let (period, income) = made(accounts)?;
            let sum = |of: &HashMap<AccountId, i64>| -> i64 {
                accounts.iter().filter_map(|account| of.get(account)).sum()
            };
            figures.realized = Some(money(sum(&realized), scale));
            figures.income = Some(money(income, scale));
            figures.fees = Some(money(sum(&fees), scale));
            figures.money_in = Some(money(period.money_in, scale));
            figures.money_out = Some(money(period.money_out, scale));
            figures.total_return = Some(money(
                period.end_value - period.start_value - period.money_in + period.money_out,
                scale,
            ));
            figures.time_weighted = period.time_weighted.map(|rate| rate.whole.percent(1));
            figures.money_weighted = period.money_weighted.map(|rate| rate.whole.percent(1));
            Ok(())
        };

        let mut groups = Vec::with_capacity(shown.len());
        let mut whole = (0_i64, 0_i64, 0_i64);
        let mut everything: HashSet<AccountId> = HashSet::new();
        for (parent, cash, rows) in shown {
            let mut sums = (cash.unwrap_or(0), 0_i64, 0_i64);
            let mut members: HashSet<AccountId> = HashSet::new();
            let mut portfolio_rows = Vec::with_capacity(rows.len());
            for row in rows {
                let id: AccountId =
                    row.account
                        .id
                        .parse()
                        .map_err(|_| AppError::AccountNotFound {
                            reference: row.account.id.clone(),
                        })?;
                let left_out = !counted.contains(&id);
                let mut figures = PortfolioFigures {
                    value: row.value.clone(),
                    cost: row.cost.clone(),
                    unrealized: row.gain.clone(),
                    ..PortfolioFigures::default()
                };
                if !left_out {
                    members.insert(id);
                    sums.0 += parse(row.value.as_ref()).unwrap_or(0);
                    sums.1 += parse(row.cost.as_ref()).unwrap_or(0);
                    sums.2 += parse(row.gain.as_ref()).unwrap_or(0);
                    over(&mut figures, &HashSet::from([id]))?;
                }
                let security = index.commodity(
                    worked
                        .inputs
                        .holdings
                        .get(&id)
                        .map(|holding| holding.commodity)
                        .ok_or_else(|| AppError::AccountNotFound {
                            reference: row.account.id.clone(),
                        })?,
                )?;
                portfolio_rows.push(PortfolioRow {
                    account: row.account.clone(),
                    security: row.security.clone(),
                    exchange: security.exchange.clone(),
                    shares: row.shares.clone(),
                    price: row.price.clone(),
                    price_status: row.price_status,
                    currency: row.currency.clone(),
                    left_out,
                    figures,
                });
            }
            let mut total = PortfolioFigures {
                value: Some(money(sums.0, scale)),
                cost: Some(money(sums.1, scale)),
                unrealized: Some(money(sums.2, scale)),
                ..PortfolioFigures::default()
            };
            over(&mut total, &members)?;
            whole.0 += sums.0;
            whole.1 += sums.1;
            whole.2 += sums.2;
            everything.extend(members);
            groups.push(PortfolioGroup {
                account: parent,
                cash: cash.map(|cash| money(cash, scale)),
                rows: portfolio_rows,
                total,
            });
        }
        if groups.is_empty() {
            return Ok(InvestmentReportBody::Empty);
        }
        let mut total = PortfolioFigures {
            value: Some(money(whole.0, scale)),
            cost: Some(money(whole.1, scale)),
            unrealized: Some(money(whole.2, scale)),
            ..PortfolioFigures::default()
        };
        over(&mut total, &everything)?;
        view.left_out = screen.left_out;
        view.problems = problems_in(&worked, index, &scope);
        Ok(InvestmentReportBody::Portfolio(PortfolioReport {
            groups,
            total,
        }))
    }

    // -------------------------------------------------------------------------------------
    // The lots
    // -------------------------------------------------------------------------------------

    fn lots_report(
        &self,
        query: &InvestmentReportQuery,
        book: &Book,
        account: Option<AccountId>,
        security: Option<CommodityId>,
        view: &mut InvestmentReportView,
    ) -> Result<InvestmentReportBody, AppError> {
        let index = &book.index;
        let day = dates(query, book.year_start, book.today, Preset::Today)?.to;
        view.to = day.to_string();
        let worked = self.worked_as_of(day)?;
        let lots = &worked.lots;
        let scope = scope_of(&worked, index, account, security);
        let read = self.store.read();
        let commodities = commodities_by_id(self)?;
        let washes = if book.us {
            wash_sales(lots)
        } else {
            Vec::new()
        };
        let washed: HashMap<usize, &WashSale> =
            washes.iter().map(|wash| (wash.disposal, wash)).collect();
        let warnings = warnings_of(&worked);

        let mut holdings = Vec::new();
        for (row, _) in index.in_order() {
            let account = row.account.id;
            if !scope.contains(&account) {
                continue;
            }
            let Some(holding) = worked.inputs.holdings.get(&account) else {
                continue;
            };
            let security = index.commodity(holding.commodity)?;
            let shown: Vec<&Lot> = lots
                .lots
                .iter()
                .filter(|lot| lot.account == account && (query.sold || lot.left > 0))
                .collect();
            let sales: Vec<(usize, &books_invest::Disposal)> = lots
                .disposals
                .iter()
                .enumerate()
                .filter(|(_, disposal)| disposal.account == account)
                .collect();
            let unlotted: Vec<(usize, &books_invest::Disposal)> = sales
                .iter()
                .copied()
                .filter(|(_, disposal)| disposal.lot.is_none())
                .collect();
            if shown.is_empty() && unlotted.is_empty() {
                continue;
            }
            // The day's price in each currency the lots cost.
            let mut prices: HashMap<CommodityId, Option<PriceRow>> = HashMap::new();
            for lot in &shown {
                if let std::collections::hash_map::Entry::Vacant(entry) = prices.entry(lot.currency)
                {
                    entry.insert(read.price_on(security.id, lot.currency, day)?);
                }
            }
            let sale =
                |(at, disposal): (usize, &books_invest::Disposal)| -> Result<LotSale, AppError> {
                    lot_sale(
                        index,
                        security,
                        disposal,
                        washed.get(&at).copied(),
                        &warnings,
                        lots,
                    )
                };
            let mut entries = Vec::with_capacity(shown.len());
            for lot in &shown {
                let currency = index.commodity(lot.currency)?;
                let own: Vec<(usize, &books_invest::Disposal)> = sales
                    .iter()
                    .copied()
                    .filter(|(_, disposal)| disposal.lot == Some(lot.id))
                    .collect();
                let own_empty = own.is_empty();
                let sold: i64 = own.iter().map(|(_, disposal)| disposal.quantity).sum();
                let sold_cost: i64 = own.iter().map(|(_, disposal)| disposal.cost).sum();
                let one_currency = own
                    .iter()
                    .all(|(_, disposal)| disposal.currency == lot.currency);
                let proceeds: i64 = own.iter().map(|(_, disposal)| disposal.proceeds).sum();
                let price = prices.get(&lot.currency).cloned().flatten();
                let value = price
                    .as_ref()
                    .filter(|_| lot.left > 0)
                    .and_then(|found| {
                        found
                            .price
                            .value_of(
                                Amount::from_minor(lot.left),
                                security.scale,
                                currency.scale,
                                books_domain::Rounding::HalfAwayFromZero,
                            )
                            .ok()
                    })
                    .map(Amount::minor);
                let mut sale_views = Vec::with_capacity(own.len());
                for found in own {
                    sale_views.push(sale(found)?);
                }
                entries.push(LotEntry {
                    lot: lot.id.to_string(),
                    acquired: lot.acquired.to_string(),
                    came_in: (lot.opened_on != lot.acquired).then(|| lot.opened_on.to_string()),
                    currency: CommodityView::from(currency),
                    shares: Amount::from_minor(lot.quantity).to_decimal(security.scale),
                    cost: money(lot.cost, currency.scale),
                    cost_per_share: per_share(
                        lot.cost,
                        currency.scale,
                        lot.quantity,
                        security.scale,
                    ),
                    sales: sale_views,
                    sold: Amount::from_minor(sold).to_decimal(security.scale),
                    // Nothing where nothing of it was sold.
                    proceeds: (one_currency && !own_empty).then(|| money(proceeds, currency.scale)),
                    sold_cost: money(sold_cost, currency.scale),
                    gain: (one_currency && !own_empty)
                        .then(|| money(proceeds - sold_cost, currency.scale)),
                    left: Amount::from_minor(lot.left).to_decimal(security.scale),
                    left_cost: money(lot.left_cost, currency.scale),
                    value: value.map(|value| money(value, currency.scale)),
                    unrealized: value.map(|value| money(value - lot.left_cost, currency.scale)),
                    term: (book.us && lot.left > 0).then(|| term(lot.acquired, day).into()),
                    closed: lot.closed.map(|date| date.to_string()),
                });
            }
            let mut unlotted_views = Vec::with_capacity(unlotted.len());
            for found in unlotted {
                unlotted_views.push(sale(found)?);
            }
            let price = shown
                .first()
                .and_then(|lot| prices.get(&lot.currency).cloned().flatten());
            holdings.push(LotsHolding {
                account: index.account_ref(account)?,
                security: CommodityView::from(security),
                method: holding.method.into(),
                price: price.as_ref().map(|row| price_view(row, &commodities)),
                lots: entries,
                unlotted: unlotted_views,
            });
        }
        if holdings.is_empty() && worked.inputs.holdings.is_empty() {
            return Ok(InvestmentReportBody::Empty);
        }
        view.problems = problems_in(&worked, index, &scope);
        Ok(InvestmentReportBody::Lots(LotsReport { holdings }))
    }

    // -------------------------------------------------------------------------------------
    // Gains taken in a tax year
    // -------------------------------------------------------------------------------------

    fn gains_report(
        &self,
        query: &InvestmentReportQuery,
        book: &Book,
        account: Option<AccountId>,
        security: Option<CommodityId>,
        view: &mut InvestmentReportView,
    ) -> Result<InvestmentReportBody, AppError> {
        let index = &book.index;
        let start = book.year_start;
        let first = book.year_start.year_of(book.today).from;
        let year = query.year.unwrap_or_else(|| i32::from(first.year()));
        let begins = i16::try_from(year)
            .ok()
            .and_then(|year| Date::new(year, start.month(), start.day()).ok())
            .ok_or_else(|| AppError::InvalidDate {
                text: year.to_string(),
            })?;
        let range = start.year_of(begins);
        view.from = Some(range.from.to_string());
        view.to = range.to.to_string();
        view.year = Some(year);
        // Every sale is as it was whatever came after it, and purchases up to thirty days after
        // the year still make its last sales possible wash sales.
        let worked = self.worked_out()?;
        if worked.inputs.holdings.is_empty() {
            return Ok(InvestmentReportBody::Empty);
        }
        let lots = &worked.lots;
        let scope = scope_of(&worked, index, account, security);
        let read = self.store.read();
        let outside: HashSet<AccountId> = read
            .accounts_investing()?
            .into_iter()
            .filter(|(_, setting)| matches!(setting.tax.as_str(), "deferred" | "exempt"))
            .map(|(account, _)| account)
            .collect();
        let rates = self.rates(index, &book.base)?;
        let opened = lots_opened(lots);
        let washes = wash_sales(lots);
        let washed: HashMap<usize, &WashSale> =
            washes.iter().map(|wash| (wash.disposal, wash)).collect();
        let scale = book.base.scale;

        let mut short = Vec::new();
        let mut long = Vec::new();
        let mut unlisted = 0_u32;
        let mut untaxed: HashSet<AccountId> = HashSet::new();
        for (at, disposal) in lots.disposals.iter().enumerate() {
            if disposal.date < range.from
                || disposal.date > range.to
                || !scope.contains(&disposal.account)
            {
                continue;
            }
            if !query.untaxed && outside.contains(&disposal.account) {
                untaxed.insert(disposal.account);
                continue;
            }
            let Some(acquired) = disposal.acquired else {
                unlisted += 1;
                continue;
            };
            let came_in = disposal
                .lot
                .and_then(|lot| opened.get(&(disposal.account, lot)).copied())
                .unwrap_or(disposal.date);
            let (Some(proceeds), Some(cost)) = (
                rates.convert(disposal.proceeds, disposal.currency, disposal.date),
                rates.convert(disposal.cost, disposal.cost_currency, came_in),
            ) else {
                unlisted += 1;
                continue;
            };
            let disallowed = washed
                .get(&at)
                .and_then(|wash| rates.convert(wash.disallowed, disposal.currency, disposal.date));
            let security = index.commodity(disposal.commodity)?;
            let row = GainsRow {
                transaction: disposal.sale.to_string(),
                account: index.account_ref(disposal.account)?,
                security: CommodityView::from(security),
                shares: Amount::from_minor(disposal.quantity).to_decimal(security.scale),
                acquired: acquired.to_string(),
                sold: disposal.date.to_string(),
                proceeds: money(proceeds, scale),
                cost: money(cost, scale),
                code: disallowed.map(|_| "W".to_owned()),
                disallowed: disallowed.map(|amount| money(amount, scale)),
                gain: money(proceeds - cost, scale),
            };
            let held_long = term(acquired, disposal.date) == books_invest::Term::Long;
            let part = if held_long { &mut long } else { &mut short };
            part.push(Listed {
                sold: disposal.date,
                acquired,
                code: security.code.clone(),
                row,
                proceeds,
                cost,
                disallowed,
            });
        }
        let part_of = |mut rows: Vec<Listed>| {
            rows.sort_by(|a, b| (a.sold, a.acquired, &a.code).cmp(&(b.sold, b.acquired, &b.code)));
            let proceeds: i64 = rows.iter().map(|row| row.proceeds).sum();
            let cost: i64 = rows.iter().map(|row| row.cost).sum();
            let disallowed: i64 = rows.iter().filter_map(|row| row.disallowed).sum();
            GainsPart {
                rows: rows.into_iter().map(|row| row.row).collect(),
                proceeds: money(proceeds, scale),
                cost: money(cost, scale),
                gain: money(proceeds - cost, scale),
                disallowed: money(disallowed, scale),
            }
        };
        let mut untaxed_accounts = Vec::new();
        for (row, _) in index.in_order() {
            if untaxed.contains(&row.account.id) {
                untaxed_accounts.push(index.account_ref(row.account.id)?);
            }
        }
        view.problems = problems_in(&worked, index, &scope);
        Ok(InvestmentReportBody::RealizedGains(GainsReport {
            short: part_of(short),
            long: part_of(long),
            unlisted,
            untaxed_accounts,
        }))
    }

    // -------------------------------------------------------------------------------------
    // A price history
    // -------------------------------------------------------------------------------------

    fn price_history_report(
        &self,
        query: &InvestmentReportQuery,
        book: &Book,
        security: Option<Commodity>,
        view: &mut InvestmentReportView,
    ) -> Result<InvestmentReportBody, AppError> {
        let index = &book.index;
        let range = dates(query, book.year_start, book.today, Preset::ThisYear)?;
        view.from = Some(range.from.to_string());
        view.to = range.to.to_string();
        // The security asked for, or the first one, or else the first currency with prices.
        let commodity = match security {
            Some(found) => found,
            None => {
                let Some(first) = view.securities.first() else {
                    return Ok(InvestmentReportBody::Empty);
                };
                self.commodity_named(&first.id)?
            }
        };
        view.security = Some(CommodityView::from(&commodity));
        let read = self.store.read();
        let mut held_in: Vec<CommodityId> = Vec::new();
        for row in read.prices_of(commodity.id, None, None, None)? {
            if !held_in.contains(&row.currency) {
                held_in.push(row.currency);
            }
        }
        let wanted = query
            .currency
            .as_deref()
            .map(str::trim)
            .filter(|code| !code.is_empty());
        let currency_id = match wanted {
            Some(code) => held_in
                .iter()
                .copied()
                .find(|id| {
                    index
                        .commodity(*id)
                        .is_ok_and(|currency| currency.code.eq_ignore_ascii_case(code))
                })
                .ok_or_else(|| AppError::CommodityNotFound {
                    code: code.to_owned(),
                })?,
            None if held_in.contains(&book.base.id) => book.base.id,
            None => held_in.first().copied().unwrap_or(book.base.id),
        };
        let currency = index.commodity(currency_id)?.clone();
        view.currency = CommodityView::from(&currency);
        let mut currencies: Vec<CommodityView> = Vec::new();
        for id in &held_in {
            currencies.push(CommodityView::from(index.commodity(*id)?));
        }
        currencies.sort_by(|a, b| a.code.cmp(&b.code));

        // One a day, the strongest source's, oldest first.
        let mut prices: Vec<PriceDay> = Vec::new();
        let mut kept: Vec<Price> = Vec::new();
        let mut last_day = None;
        for row in read
            .prices_of(
                commodity.id,
                Some(currency_id),
                Some(range.from),
                Some(range.to),
            )?
            .into_iter()
            .rev()
        {
            // Newest first, strongest first within a day; read backwards, the strongest of a day
            // comes last.
            if last_day == Some(row.date) {
                prices.pop();
                kept.pop();
            }
            last_day = Some(row.date);
            let (price, exact) = price_text(row.price);
            prices.push(PriceDay {
                date: row.date.to_string(),
                price,
                exact,
                source: row.source.into(),
            });
            kept.push(row.price);
        }
        let compare = |a: &Price, b: &Price| {
            (i128::from(a.numerator()) * i128::from(b.denominator()))
                .cmp(&(i128::from(b.numerator()) * i128::from(a.denominator())))
        };
        let low = (0..kept.len()).min_by(|a, b| compare(&kept[*a], &kept[*b]));
        let high = (0..kept.len()).max_by(|a, b| compare(&kept[*a], &kept[*b]));
        let change = match (kept.first(), kept.last()) {
            (Some(first), Some(last)) if prices.len() > 1 => {
                let then = i128::from(first.numerator()) * i128::from(last.denominator());
                let now = i128::from(last.numerator()) * i128::from(first.denominator());
                percent(now - then, then)
            }
            _ => None,
        };

        // The trades made in it over the dates, at what a share cost or brought.
        let mut trades = Vec::new();
        if commodity.kind != CommodityKind::Currency {
            let worked = self.worked_as_of(range.to)?;
            let accounts = scope_of(&worked, index, None, Some(commodity.id));
            for event in &worked.inputs.events {
                if event.date < range.from || event.date > range.to {
                    continue;
                }
                for leg in &event.legs {
                    if !accounts.contains(&leg.account) || leg.quantity == 0 {
                        continue;
                    }
                    let event_currency = index.commodity(event.currency)?;
                    let paid = Price::implied(
                        Amount::from_minor(leg.value.abs()),
                        event_currency.scale,
                        Amount::from_minor(leg.quantity.abs()),
                        commodity.scale,
                    )
                    .ok()
                    .filter(|_| leg.value != 0)
                    .map(|price| price_text(price).0);
                    trades.push(PricedTrade {
                        transaction: event.id.to_string(),
                        date: event.date.to_string(),
                        account: index.account_ref(leg.account)?,
                        kind: read
                            .trade(event.id)?
                            .and_then(|mark| TradeKind::from_code(&mark.kind)),
                        description: description_of(&read, event.id)?,
                        shares: Amount::from_minor(leg.quantity).to_decimal(commodity.scale),
                        price: paid,
                        currency: CommodityView::from(event_currency),
                    });
                }
            }
        }
        Ok(InvestmentReportBody::PriceHistory(PriceHistoryReport {
            exchange: commodity.exchange.clone(),
            commodity: CommodityView::from(&commodity),
            currency: CommodityView::from(&currency),
            currencies,
            first: prices.first().cloned(),
            last: prices.last().cloned(),
            low: low.map(|at| prices[at].clone()),
            high: high.map(|at| prices[at].clone()),
            change,
            prices,
            trades,
        }))
    }

    // -------------------------------------------------------------------------------------
    // A holding's cost basis, trade by trade
    // -------------------------------------------------------------------------------------

    fn cost_basis_report(
        &self,
        query: &InvestmentReportQuery,
        book: &Book,
        account: Option<AccountId>,
        security: Option<CommodityId>,
        view: &mut InvestmentReportView,
    ) -> Result<InvestmentReportBody, AppError> {
        let index = &book.index;
        let (from, to) = if asks_dates(query) {
            let range = dates(query, book.year_start, book.today, Preset::ThisYear)?;
            (Some(range.from), range.to)
        } else {
            (None, book.today)
        };
        view.from = from.map(|from| from.to_string());
        view.to = to.to_string();
        let worked = self.worked_as_of(to)?;
        // One holding: the account asked for, the accounts holding the security asked for, or
        // the first holding in the chart.
        let accounts: HashSet<AccountId> = match (account, security) {
            (None, None) => {
                let first = index
                    .in_order()
                    .into_iter()
                    .map(|(row, _)| row.account.id)
                    .find(|account| worked.inputs.holdings.contains_key(account));
                match first {
                    Some(first) => HashSet::from([first]),
                    None => return Ok(InvestmentReportBody::Empty),
                }
            }
            _ => scope_of(&worked, index, account, security),
        };
        let held: HashSet<CommodityId> = accounts
            .iter()
            .filter_map(|account| worked.inputs.holdings.get(account))
            .map(|holding| holding.commodity)
            .collect();
        let security_id = match held.into_iter().collect::<Vec<_>>()[..] {
            [only] => only,
            [] => match security {
                Some(security) => security,
                None => {
                    let path = account
                        .and_then(|account| index.path_of(account))
                        .unwrap_or_default()
                        .to_owned();
                    return Err(AppError::InvestmentsMethod { account: path });
                }
            },
            _ => {
                let path = account
                    .and_then(|account| index.path_of(account))
                    .unwrap_or_default()
                    .to_owned();
                return Err(AppError::InvestmentsMethod { account: path });
            }
        };
        let security = index.commodity(security_id)?.clone();
        view.security = Some(CommodityView::from(&security));
        if view.account.is_none() && accounts.len() == 1 {
            view.account = accounts
                .iter()
                .next()
                .map(|account| index.account_ref(*account))
                .transpose()?;
        }
        let (lots, steps) = trace(&worked.inputs, &accounts);
        // The currency the cost is counted in: the one most of its steps cost.
        let mut seen: HashMap<CommodityId, usize> = HashMap::new();
        for step in &steps {
            for (currency, _) in &step.costs {
                *seen.entry(*currency).or_default() += 1;
            }
        }
        let currency_id = seen
            .iter()
            .max_by_key(|(id, count)| (**count, id.to_string()))
            .map_or(book.base.id, |(id, _)| *id);
        let other_currencies = seen.len() > 1;
        let currency = index.commodity(currency_id)?.clone();
        view.currency = CommodityView::from(&currency);
        let cost_of = |step: &books_invest::Step| -> i64 {
            step.costs
                .iter()
                .find(|(id, _)| *id == currency_id)
                .map_or(0, |(_, cost)| *cost)
        };
        // What each sale brought and gained, by its transaction.
        let mut sales: HashMap<TransactionId, (i64, i64)> = HashMap::new();
        for disposal in &lots.disposals {
            if accounts.contains(&disposal.account) && disposal.currency == currency_id {
                let entry = sales.entry(disposal.sale).or_default();
                entry.0 += disposal.proceeds;
                if let Some(gain) = disposal.gain() {
                    entry.1 += gain;
                }
            }
        }
        let read = self.store.read();
        let shares = |quantity: i64| Amount::from_minor(quantity).to_decimal(security.scale);
        let cost_text = |amount: i64| money(amount, currency.scale);
        let mut previous = (0_i64, 0_i64);
        let mut opening = None;
        let mut rows = Vec::new();
        let mut totals = (0_i64, 0_i64, 0_i64, 0_i64, 0_i64, 0_i64);
        let events: HashMap<TransactionId, &books_invest::Event> = worked
            .inputs
            .events
            .iter()
            .map(|event| (event.id, event))
            .collect();
        for step in &steps {
            let cost = cost_of(step);
            let moved = step.held - previous.0;
            let changed = cost - previous.1;
            let sale = sales.get(&step.event).copied();
            let before = (previous.0, previous.1);
            previous = (step.held, cost);
            if moved == 0 && changed == 0 && sale.is_none() {
                continue;
            }
            if from.is_some_and(|from| step.date < from) {
                continue;
            }
            if let Some(from) = from
                && opening.is_none()
                && rows.is_empty()
                && (before.0 != 0 || before.1 != 0)
            {
                opening = Some(CostOpening {
                    date: from.checked_sub(1.day()).unwrap_or(from).to_string(),
                    held: shares(before.0),
                    cost: cost_text(before.1),
                    cost_per_share: per_share(before.1, currency.scale, before.0, security.scale),
                });
            }
            totals.0 += moved.max(0);
            totals.1 += (-moved).max(0);
            totals.2 += changed.max(0);
            totals.3 += (-changed).max(0);
            if let Some((proceeds, gain)) = sale {
                totals.4 += proceeds;
                totals.5 += gain;
            }
            let account = events
                .get(&step.event)
                .and_then(|event| main_account(event, &accounts))
                .or_else(|| accounts.iter().next().copied())
                .ok_or_else(|| AppError::AccountNotFound {
                    reference: String::new(),
                })?;
            rows.push(CostStep {
                transaction: step.event.to_string(),
                date: step.date.to_string(),
                account: index.account_ref(account)?,
                kind: read
                    .trade(step.event)?
                    .and_then(|mark| TradeKind::from_code(&mark.kind)),
                description: description_of(&read, step.event)?,
                shares_in: (moved > 0).then(|| shares(moved)),
                shares_out: (moved < 0).then(|| shares(-moved)),
                held: shares(step.held),
                cost_added: (changed > 0).then(|| cost_text(changed)),
                cost_removed: (changed < 0).then(|| cost_text(-changed)),
                cost: cost_text(cost),
                cost_per_share: per_share(cost, currency.scale, step.held, security.scale),
                proceeds: sale.map(|(proceeds, _)| cost_text(proceeds)),
                gain: sale.map(|(_, gain)| cost_text(gain)),
            });
        }
        // Dates after everything that happened still open on what was held.
        if let Some(from) = from
            && rows.is_empty()
            && (previous.0 != 0 || previous.1 != 0)
        {
            opening = Some(CostOpening {
                date: from.checked_sub(1.day()).unwrap_or(from).to_string(),
                held: shares(previous.0),
                cost: cost_text(previous.1),
                cost_per_share: per_share(previous.1, currency.scale, previous.0, security.scale),
            });
        }
        view.problems = problems_in(&worked, index, &accounts);
        Ok(InvestmentReportBody::CostBasis(CostBasisReport {
            currency: CommodityView::from(&currency),
            opening,
            steps: rows,
            shares_in: shares(totals.0),
            shares_out: shares(totals.1),
            cost_added: cost_text(totals.2),
            cost_removed: cost_text(totals.3),
            proceeds: cost_text(totals.4),
            gain: cost_text(totals.5),
            other_currencies,
        }))
    }

    // -------------------------------------------------------------------------------------
    // Performance
    // -------------------------------------------------------------------------------------

    fn performance_report(
        &self,
        query: &InvestmentReportQuery,
        book: &Book,
        view: &mut InvestmentReportView,
    ) -> Result<InvestmentReportBody, AppError> {
        let index = &book.index;
        let day = dates(query, book.year_start, book.today, Preset::Today)?.to;
        view.to = day.to_string();
        let worked = self.worked_as_of(day)?;
        if worked.inputs.holdings.is_empty() {
            return Ok(InvestmentReportBody::Empty);
        }
        let (accounts, currency_id, left_out) = self.performance_scope(
            query
                .account
                .as_deref()
                .filter(|text| !text.trim().is_empty()),
            query
                .security
                .as_deref()
                .filter(|text| !text.trim().is_empty()),
            day,
            index,
            &worked,
        )?;
        let currency = index.commodity(currency_id)?.clone();
        view.currency = CommodityView::from(&currency);
        view.left_out = left_out;
        let read = self.store.read();
        let rates = self.rates(index, &currency)?;
        let history = History::of(&worked, index, &read, &accounts, &rates, day)?;
        let prices = PriceBook::load(&read, history.securities(), &rates, None, day)?;
        let opened = lots_opened(&worked.lots);
        // Each gain worked out once, by the day it was taken, and added up as it goes, so that
        // any period's is the difference of two running totals.
        let mut gains: Vec<(Date, i64)> = worked
            .lots
            .disposals
            .iter()
            .filter(|disposal| accounts.contains(&disposal.account))
            .filter_map(|disposal| {
                let came_in = disposal
                    .lot
                    .and_then(|lot| opened.get(&(disposal.account, lot)).copied())
                    .unwrap_or(disposal.date);
                rates
                    .gain_of(disposal, came_in)
                    .map(|gain| (disposal.date, gain))
            })
            .collect();
        gains.sort_by_key(|(date, _)| *date);
        let mut running = Vec::with_capacity(gains.len() + 1);
        running.push(0_i64);
        for (_, gain) in &gains {
            running.push(running.last().copied().unwrap_or(0) + gain);
        }
        let realized = |from: Date, to: Date| -> i64 {
            let first = gains.partition_point(|(date, _)| *date < from);
            let last = gains.partition_point(|(date, _)| *date <= to);
            running[last] - running[first.min(last)]
        };
        let line = |period: Option<ReturnPeriod>, from: Date, to: Date| -> PerformanceLine {
            let figures = history.period(from, to, &prices);
            let shown = figures.view(period.unwrap_or(ReturnPeriod::All), currency.scale);
            PerformanceLine {
                period,
                from: shown.from,
                to: shown.to,
                start_value: shown.start_value,
                end_value: shown.end_value,
                money_in: shown.money_in,
                money_out: shown.money_out,
                income: money(history.income_between(from, to), currency.scale),
                realized: money(realized(from, to), currency.scale),
                total_return: money(
                    figures.end_value - figures.start_value - figures.money_in + figures.money_out,
                    currency.scale,
                ),
                time_weighted: shown.time_weighted,
                time_weighted_per_year: shown.time_weighted_per_year,
                money_weighted: shown.money_weighted,
                money_weighted_per_year: shown.money_weighted_per_year,
            }
        };
        let year_began = book.year_start.year_of(day).from;
        let periods = history
            .periods(day, year_began)
            .into_iter()
            .map(|(period, from)| line(Some(period), from, day))
            .collect();
        // Each financial year the holdings span, newest first.
        let mut years = Vec::new();
        if let Some(first) = history.first.filter(|first| *first <= day) {
            let mut year = book.year_start.year_of(day);
            loop {
                let from = year.from.max(first);
                let to = year.to.min(day);
                // A year's return is already a year's.
                let mut year_line = line(None, from, to);
                year_line.time_weighted_per_year = None;
                year_line.money_weighted_per_year = None;
                years.push(year_line);
                if year.from <= first {
                    break;
                }
                let Ok(before) = year.from.checked_sub(1.day()) else {
                    break;
                };
                year = book.year_start.year_of(before);
            }
        }
        view.problems = problems_in(&worked, index, &accounts);
        Ok(InvestmentReportBody::Performance(PerformanceReport {
            periods,
            years,
        }))
    }
}

/// A line of the gains taken, with what it is sorted and added up by.
struct Listed {
    sold: Date,
    acquired: Date,
    code: String,
    row: GainsRow,
    proceeds: i64,
    cost: i64,
    disallowed: Option<i64>,
}

/// A transaction's description, or nothing where it has gone.
fn description_of(read: &Queries<'_>, id: TransactionId) -> Result<String, AppError> {
    Ok(read
        .transaction(id)?
        .map(|stored| stored.transaction.description)
        .unwrap_or_default())
}

/// What the lots could not follow exactly in the accounts a report covers.
fn problems_in(
    worked: &WorkedOut,
    index: &AccountIndex,
    accounts: &HashSet<AccountId>,
) -> Vec<crate::api::LotProblemView> {
    let ids: HashSet<String> = accounts.iter().map(ToString::to_string).collect();
    problem_views(&worked.lots.problems, index, shares_text(index))
        .into_iter()
        .filter(|problem| {
            problem
                .account
                .as_ref()
                .is_some_and(|account| ids.contains(&account.id))
        })
        .collect()
}

/// What the lots say of each sale, by its transaction and account: a choice not met, proceeds
/// and cost in two currencies, or a gain posted for sales from several accounts.
fn warnings_of(worked: &WorkedOut) -> HashMap<(TransactionId, Option<AccountId>), Vec<String>> {
    use books_invest::Problem;
    let mut warnings: HashMap<(TransactionId, Option<AccountId>), Vec<String>> = HashMap::new();
    for problem in &worked.lots.problems {
        let (key, code) = match problem {
            Problem::ChoiceUnmet { txn, account, .. } => {
                ((*txn, Some(*account)), "lots.choice_unmet")
            }
            Problem::Currencies { txn, account } => ((*txn, Some(*account)), "lots.currencies"),
            Problem::GainsUnshared { txn } => ((*txn, None), "lots.gains_unshared"),
            _ => continue,
        };
        let codes = warnings.entry(key).or_default();
        if !codes.iter().any(|known| known == code) {
            codes.push(code.to_owned());
        }
    }
    warnings
}

/// One part of a sale, as the lots report sets it beneath its lot.
fn lot_sale(
    index: &AccountIndex,
    security: &Commodity,
    disposal: &books_invest::Disposal,
    wash: Option<&WashSale>,
    warnings: &HashMap<(TransactionId, Option<AccountId>), Vec<String>>,
    lots: &books_invest::Lots,
) -> Result<LotSale, AppError> {
    let currency = index.commodity(disposal.currency)?;
    let cost_currency = index.commodity(disposal.cost_currency)?;
    let shares = |quantity: i64| Amount::from_minor(quantity).to_decimal(security.scale);
    let wash = match wash {
        Some(wash) => {
            let mut replacements = Vec::with_capacity(wash.replacements.len());
            for (account, lot, taken) in &wash.replacements {
                replacements.push(WashReplacementView {
                    account: index.account_ref(*account)?,
                    lot: lot.to_string(),
                    acquired: acquired_of(lots, *account, *lot),
                    shares: shares(*taken),
                });
            }
            Some(WashView {
                replaced: shares(wash.replaced),
                disallowed: money(wash.disallowed, currency.scale),
                replacements,
            })
        }
        None => None,
    };
    let mut codes: Vec<String> = Vec::new();
    for key in [
        (disposal.sale, Some(disposal.account)),
        (disposal.sale, None),
    ] {
        if let Some(found) = warnings.get(&key) {
            codes.extend(found.iter().cloned());
        }
    }
    Ok(LotSale {
        transaction: disposal.sale.to_string(),
        date: disposal.date.to_string(),
        shares: shares(disposal.quantity),
        proceeds: money(disposal.proceeds, currency.scale),
        currency: CommodityView::from(currency),
        cost: money(disposal.cost, cost_currency.scale),
        cost_currency: CommodityView::from(cost_currency),
        gain: disposal.gain().map(|gain| money(gain, currency.scale)),
        term: disposal
            .acquired
            .map(|acquired| term(acquired, disposal.date).into()),
        wash,
        warnings: codes,
    })
}

/// When the shares of a lot bought in an account were bought.
fn acquired_of(lots: &books_invest::Lots, account: AccountId, lot: SplitId) -> String {
    lots.lots
        .iter()
        .find(|found| found.account == account && found.id == lot)
        .map(|found| found.acquired.to_string())
        .unwrap_or_default()
}
