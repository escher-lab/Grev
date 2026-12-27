//! What each account holds, its lots and sales, and how the book works out cost.

use std::collections::{HashMap, HashSet};

use grev_domain::{AccountId, AccountKind, Amount, CommodityId, CommodityKind, Rounding, SplitId};
use grev_invest::{Lot, Lots, Method, term, wash_sales};
use grev_store::{AccountInvesting, BookInvesting, PriceRow};

use crate::account_changes::OPENING_ROLE;
use crate::accounts::AccountIndex;
use crate::api::{
    AccountInvestingInput, AccountInvestingView, AccountRole, AccountTax, CommandResult,
    CommodityView, CostBasis, HoldingView, HoldingsView, InvestmentSettingsInput,
    InvestmentSettingsView, LotView, LotsQuery, LotsView, ProblemView, SaleView, TaxRules,
    WashReplacementView, WashView,
};
use crate::app::{App, Done, commands};
use crate::error::AppError;
use crate::invest::lots::problem_views;
use crate::invest::{commodities_by_id, price_view};

impl TaxRules {
    const fn code(self) -> &'static str {
        match self {
            TaxRules::None => "",
            TaxRules::Us => "us",
        }
    }

    fn from_code(code: &str) -> TaxRules {
        match code {
            "us" => TaxRules::Us,
            _ => TaxRules::None,
        }
    }
}

impl AccountTax {
    const fn code(self) -> &'static str {
        match self {
            AccountTax::Taxable => "taxable",
            AccountTax::Deferred => "deferred",
            AccountTax::Exempt => "exempt",
        }
    }

    fn from_code(code: &str) -> AccountTax {
        match code {
            "deferred" => AccountTax::Deferred,
            "exempt" => AccountTax::Exempt,
            _ => AccountTax::Taxable,
        }
    }
}

impl AccountRole {
    const fn code(self) -> &'static str {
        match self {
            AccountRole::None => "",
            AccountRole::Gains => "gains",
        }
    }

    fn from_code(code: &str) -> AccountRole {
        match code {
            "gains" => AccountRole::Gains,
            _ => AccountRole::None,
        }
    }
}

impl App {
    /// What every account holding a security holds: its shares, what they cost, and what they
    /// are worth at the latest price. Kept until the book changes.
    pub fn holdings_view(&self) -> Result<HoldingsView, AppError> {
        let change = self.store.read().latest_change()?;
        if let Some((at, view)) = self.holdings.borrow().as_ref()
            && *at == change
        {
            return Ok(view.clone());
        }
        let view = self.work_out_holdings()?;
        *self.holdings.borrow_mut() = Some((change, view.clone()));
        Ok(view)
    }

    fn work_out_holdings(&self) -> Result<HoldingsView, AppError> {
        let index = AccountIndex::load(self.store.read())?;
        let worked = self.worked_out()?;
        let lots = &worked.lots;
        let commodities = commodities_by_id(self)?;
        let base = self.book()?.base_currency;
        let currencies: Vec<CommodityId> = index
            .currencies(base)
            .iter()
            .map(|currency| currency.id)
            .collect();
        let read = self.store.read();
        // The price in what the shares cost, else in the book's currency, else the latest in
        // any: each a single step down the price index.
        let price_of = |security: CommodityId,
                        cost_currency: Option<CommodityId>|
         -> Result<Option<PriceRow>, AppError> {
            for currency in cost_currency.into_iter().chain([base]) {
                if let Some(found) = read.latest_price(security, currency)? {
                    return Ok(Some(found));
                }
            }
            let mut latest: Option<PriceRow> = None;
            for currency in &currencies {
                if let Some(found) = read.latest_price(security, *currency)?
                    && latest.as_ref().is_none_or(|kept| found.date > kept.date)
                {
                    latest = Some(found);
                }
            }
            Ok(latest)
        };

        let mut holdings = Vec::new();
        for (row, _) in index.in_order() {
            let account = row.account.id;
            let Some(holding) = worked.inputs.holdings.get(&account) else {
                continue;
            };
            let security = index.commodity(holding.commodity)?;
            let open: Vec<_> = lots.open_in(account).collect();
            let shares = row.balance;
            if shares.is_zero() && open.is_empty() {
                continue;
            }
            let currencies: HashSet<CommodityId> = open.iter().map(|lot| lot.currency).collect();
            // What the shares cost, where it is all in one currency.
            let cost_currency = match currencies.into_iter().collect::<Vec<_>>()[..] {
                [only] => Some(only),
                _ => None,
            };
            let cost = cost_currency.map(|_| open.iter().map(|lot| lot.left_cost).sum::<i64>());
            let found = price_of(holding.commodity, cost_currency)?;
            let price = found.as_ref();
            let value = match price {
                Some(price) => {
                    let currency = index.commodity(price.currency)?;
                    Some(price.price.value_of(
                        shares,
                        security.scale,
                        currency.scale,
                        Rounding::HalfAwayFromZero,
                    )?)
                }
                None => None,
            };
            let money = |amount: i64, currency: CommodityId| -> Result<String, AppError> {
                Ok(Amount::from_minor(amount).to_decimal(index.commodity(currency)?.scale))
            };
            let gain = match (price, value, cost, cost_currency) {
                (Some(price), Some(value), Some(cost), Some(currency))
                    if price.currency == currency =>
                {
                    Some(money(value.minor() - cost, currency)?)
                }
                _ => None,
            };
            holdings.push(HoldingView {
                account: index.account_ref(account)?,
                security: CommodityView::from(security),
                shares: shares.to_decimal(security.scale),
                cost: match (cost, cost_currency) {
                    (Some(cost), Some(currency)) => Some(money(cost, currency)?),
                    _ => None,
                },
                currency: cost_currency
                    .map(|currency| index.commodity(currency).map(CommodityView::from))
                    .transpose()?,
                price: price.map(|row| price_view(row, &commodities)),
                value: match (price, value) {
                    (Some(price), Some(value)) => {
                        Some(value.to_decimal(index.commodity(price.currency)?.scale))
                    }
                    _ => None,
                },
                gain,
                method: holding.method.into(),
                lots: u32::try_from(open.len()).unwrap_or(u32::MAX),
            });
        }
        Ok(HoldingsView {
            holdings,
            problems: problem_views(&lots.problems, &index, shares_text(&index)),
        })
    }

    /// Every lot and sale, of one account or of all.
    pub fn lots_view(&self, request: &LotsQuery) -> Result<LotsView, AppError> {
        let index = AccountIndex::load(self.store.read())?;
        let only = request
            .account
            .as_deref()
            .map(|reference| index.resolve(reference).map(|row| row.account.id))
            .transpose()?;
        let worked = self.worked_out()?;
        let lots: &Lots = &worked.lots;
        let wanted = |account: AccountId| only.is_none_or(|only| only == account);
        let money = |amount: i64, currency: CommodityId| -> Result<String, AppError> {
            Ok(Amount::from_minor(amount).to_decimal(index.commodity(currency)?.scale))
        };

        let mut lot_views = Vec::new();
        for lot in lots.lots.iter().filter(|lot| wanted(lot.account)) {
            let security = index.commodity(lot.commodity)?;
            lot_views.push(LotView {
                id: lot.id.to_string(),
                account: index.account_ref(lot.account)?,
                security: CommodityView::from(security),
                acquired: lot.acquired.to_string(),
                opened: lot.opened.to_string(),
                opened_on: lot.opened_on.to_string(),
                shares: Amount::from_minor(lot.quantity).to_decimal(security.scale),
                cost: money(lot.cost, lot.currency)?,
                left: Amount::from_minor(lot.left).to_decimal(security.scale),
                left_cost: money(lot.left_cost, lot.currency)?,
                currency: CommodityView::from(index.commodity(lot.currency)?),
                closed: lot.closed.map(|date| date.to_string()),
            });
        }
        // Under the United States' rules, each sale's term, and the losses a purchase within
        // thirty days may make wash sales.
        let us = self.store.read().book_investing()?.tax_rules == "us";
        let washes = if us { wash_sales(lots) } else { Vec::new() };
        let washed: HashMap<usize, &grev_invest::WashSale> =
            washes.iter().map(|wash| (wash.disposal, wash)).collect();
        let bought: HashMap<(AccountId, SplitId), &Lot> = lots
            .lots
            .iter()
            .filter(|lot| lot.opened_on == lot.acquired)
            .map(|lot| ((lot.account, lot.id), lot))
            .collect();
        let mut sales = Vec::new();
        for (at, disposal) in lots
            .disposals
            .iter()
            .enumerate()
            .filter(|(_, disposal)| wanted(disposal.account))
        {
            let security = index.commodity(disposal.commodity)?;
            let shares = |quantity: i64| Amount::from_minor(quantity).to_decimal(security.scale);
            let wash = match washed.get(&at) {
                Some(wash) => {
                    let mut replacements = Vec::with_capacity(wash.replacements.len());
                    for (account, lot, taken) in &wash.replacements {
                        replacements.push(WashReplacementView {
                            account: index.account_ref(*account)?,
                            lot: lot.to_string(),
                            acquired: bought
                                .get(&(*account, *lot))
                                .map(|found| found.acquired.to_string())
                                .unwrap_or_default(),
                            shares: shares(*taken),
                        });
                    }
                    Some(WashView {
                        replaced: shares(wash.replaced),
                        disallowed: money(wash.disallowed, disposal.currency)?,
                        replacements,
                    })
                }
                None => None,
            };
            sales.push(SaleView {
                transaction: disposal.sale.to_string(),
                date: disposal.date.to_string(),
                account: index.account_ref(disposal.account)?,
                security: CommodityView::from(security),
                lot: disposal.lot.map(|lot| lot.to_string()),
                acquired: disposal.acquired.map(|date| date.to_string()),
                shares: Amount::from_minor(disposal.quantity).to_decimal(security.scale),
                proceeds: money(disposal.proceeds, disposal.currency)?,
                currency: CommodityView::from(index.commodity(disposal.currency)?),
                cost: money(disposal.cost, disposal.cost_currency)?,
                cost_currency: CommodityView::from(index.commodity(disposal.cost_currency)?),
                gain: disposal
                    .gain()
                    .map(|gain| money(gain, disposal.currency))
                    .transpose()?,
                term: disposal
                    .acquired
                    .filter(|_| us)
                    .map(|acquired| term(acquired, disposal.date).into()),
                wash,
            });
        }
        let problems: Vec<_> = problem_views(&lots.problems, &index, shares_text(&index))
            .into_iter()
            .filter(|problem| match (&only, &problem.account) {
                (None, _) => true,
                (Some(only), Some(account)) => account.id == only.to_string(),
                (Some(_), None) => false,
            })
            .collect();
        Ok(LotsView {
            lots: lot_views,
            sales,
            problems,
        })
    }

    /// How the book works out cost and which tax rules it follows, with every account holding a
    /// security and every account that says something of its own.
    pub fn investment_settings_view(&self) -> Result<InvestmentSettingsView, AppError> {
        let index = AccountIndex::load(self.store.read())?;
        let read = self.store.read();
        let book = read.book_investing()?;
        let settings = read.accounts_investing()?;
        let mut accounts = Vec::new();
        for (row, _) in index.in_order() {
            let account = row.account.id;
            // A trading account, in equity, holds a security only to balance a trade.
            let holds_security = index.commodity(row.account.commodity)?.kind
                != CommodityKind::Currency
                && matches!(
                    row.account.kind,
                    AccountKind::Asset | AccountKind::Liability
                );
            // An account may have a role that says nothing of investments, such as what
            // customers owe.
            let setting = settings.get(&account).filter(|setting| {
                setting.cost_basis.is_some()
                    || setting.tax != AccountTax::Taxable.code()
                    || setting.role == AccountRole::Gains.code()
            });
            if !holds_security && setting.is_none() {
                continue;
            }
            let setting = setting.cloned().unwrap_or_else(|| AccountInvesting {
                cost_basis: None,
                tax: AccountTax::Taxable.code().to_owned(),
                role: String::new(),
            });
            accounts.push(AccountInvestingView {
                account: index.account_ref(account)?,
                cost_basis: setting
                    .cost_basis
                    .as_deref()
                    .and_then(Method::from_stored)
                    .map(CostBasis::from),
                tax: AccountTax::from_code(&setting.tax),
                role: AccountRole::from_code(&setting.role),
            });
        }
        Ok(InvestmentSettingsView {
            cost_basis: Method::from_stored(&book.cost_basis)
                .unwrap_or_default()
                .into(),
            tax_rules: TaxRules::from_code(&book.tax_rules),
            accounts,
        })
    }

    pub(crate) fn set_investment_settings(
        &mut self,
        request: InvestmentSettingsInput,
    ) -> Result<Done, AppError> {
        let wanted = BookInvesting {
            cost_basis: Method::from(request.cost_basis).as_str().to_owned(),
            tax_rules: request.tax_rules.code().to_owned(),
        };
        let book_changes = self.store.read().book_investing()? != wanted;
        let index = AccountIndex::load(self.store.read())?;
        let mut accounts = Vec::new();
        for account in &request.accounts {
            if let Some(changed) = self.account_change(&index, account)? {
                accounts.push(changed);
            }
        }
        if !book_changes && accounts.is_empty() {
            return Ok((
                CommandResult::InvestmentSettingsSet(request),
                None,
                Vec::new(),
            ));
        }
        let new = self.change(commands::INVESTMENTS_SETTINGS, &wanted.cost_basis);
        let committed = self.store.write(&new, |writer| {
            if book_changes {
                writer.set_book_investing(&wanted)?;
            }
            for (account, _, setting) in &accounts {
                writer.set_account_investing(*account, setting)?;
            }
            Ok::<_, grev_store::StoreError>(())
        })?;
        Ok((
            CommandResult::InvestmentSettingsSet(request),
            committed.change_set,
            committed.tables,
        ))
    }

    pub(crate) fn set_account_investing(
        &mut self,
        request: AccountInvestingInput,
    ) -> Result<Done, AppError> {
        let index = AccountIndex::load(self.store.read())?;
        let account = index.resolve(&request.account)?.account.id;
        let changed = self.account_change(&index, &request)?;
        let result = CommandResult::AccountInvestingSet(AccountInvestingInput {
            account: account.to_string(),
            ..request
        });
        let Some((account, path, wanted)) = changed else {
            return Ok((result, None, Vec::new()));
        };
        let new = self.change(commands::INVESTMENTS_ACCOUNT, &path);
        let committed = self.store.write(&new, |writer| {
            writer.set_account_investing(account, &wanted)
        })?;
        Ok((result, committed.change_set, committed.tables))
    }

    /// What an account's settings would become, with its path, where that differs from what it
    /// has; `None` where nothing would change. Refuses a way of working out cost for an
    /// account holding no security, and gains for an account that is not income.
    fn account_change(
        &self,
        index: &AccountIndex,
        request: &AccountInvestingInput,
    ) -> Result<Option<(AccountId, String, AccountInvesting)>, AppError> {
        let row = index.resolve(&request.account)?;
        let account = row.account.id;
        let path = index.path_of(account).unwrap_or_default().to_owned();
        let holds_security =
            index.commodity(row.account.commodity)?.kind != CommodityKind::Currency;
        if request.cost_basis.is_some() && !holds_security {
            return Err(AppError::InvestmentsMethod { account: path });
        }
        if request.role == AccountRole::Gains && row.account.kind != AccountKind::Income {
            return Err(AppError::InvestmentsGainsAccount { account: path });
        }
        let current = self
            .store
            .read()
            .accounts_investing()?
            .remove(&account)
            .unwrap_or_else(|| AccountInvesting {
                cost_basis: None,
                tax: AccountTax::Taxable.code().to_owned(),
                role: String::new(),
            });
        // What an account is for elsewhere, holding what customers or suppliers owe or being
        // where opening balances come from, is not the investment settings' to take away.
        let kept_role = matches!(
            current.role.as_str(),
            "receivable" | "payable" | OPENING_ROLE
        );
        let wanted = AccountInvesting {
            cost_basis: request
                .cost_basis
                .map(|basis| Method::from(basis).as_str().to_owned()),
            tax: request.tax.code().to_owned(),
            role: if kept_role && request.role == AccountRole::None {
                current.role.clone()
            } else {
                request.role.code().to_owned()
            },
        };
        Ok((current != wanted).then_some((account, path, wanted)))
    }

    /// The accounts whose lots do not add up to the shares they hold.
    pub(crate) fn lots_out_of_step(&self) -> Result<Vec<ProblemView>, AppError> {
        let index = AccountIndex::load(self.store.read())?;
        let worked = self.worked_out()?;
        let mut problems = Vec::new();
        for account in worked.inputs.holdings.keys() {
            let Some(row) = index.get(*account) else {
                continue;
            };
            let held = worked.lots.held(*account);
            if held != row.balance.minor() {
                let security = index.commodity(row.account.commodity)?;
                let path = index.path_of(*account).unwrap_or_default();
                let kept = Amount::from_minor(held).to_decimal(security.scale);
                let actual = row.balance.to_decimal(security.scale);
                problems.push(ProblemView {
                    code: "verify.lots_out_of_step".to_owned(),
                    message: format!(
                        "the lots of `{path}` hold {kept} shares, but its balance is {actual}"
                    ),
                    details: [
                        ("account", path.to_owned()),
                        ("kept", kept),
                        ("actual", actual),
                        ("code", security.code.clone()),
                    ]
                    .map(|(name, value)| (name.to_owned(), value))
                    .into(),
                });
            }
        }
        problems.sort_by(|a, b| a.message.cmp(&b.message));
        Ok(problems)
    }
}

/// Shares as decimal text in the account's security's places.
pub(crate) fn shares_text(index: &AccountIndex) -> impl Fn(AccountId, i64) -> String + '_ {
    move |account, quantity| match index.commodity_of(account) {
        Ok(security) => Amount::from_minor(quantity).to_decimal(security.scale),
        Err(_) => quantity.to_string(),
    }
}
