//! The Overview: the book at a glance, from the same figures the statements use.
//!
//! Net worth comes from the balances of the accounts that hold or owe money, income and
//! spending from the flows of the income and expense accounts, in the book's own currency:
//! accounts in another converted as the statements convert them, balances at the price and rate
//! on their date, what moved on each transaction's own. An account with no rate is left out and
//! said to be. Months are calendar months, the last of them this one so far, whatever day the
//! financial year starts on.

use std::collections::{BTreeMap, HashMap, HashSet};

use books_domain::{AccountId, AccountKind, Amount, AmountError, Commodity, Date, DateRange};
use jiff::ToSpan;

use crate::accounts::AccountIndex;
use crate::api::{
    BudgetFlow, BudgetQuery, BudgetSpan, CommodityView, InvestmentsQuery, LeftOut, OverBudget,
    OverviewAttention, OverviewBudget, OverviewCategory, OverviewInvestments, OverviewMonth,
    OverviewPoint, OverviewQuery, OverviewView, ScheduleDay,
};
use crate::app::App;
use crate::error::AppError;
use crate::reports::Rules;

/// How many months the Overview looks back over, this one included.
const MONTHS: usize = 12;

fn amount_text(raw: i128, currency: &Commodity) -> Result<String, AppError> {
    i64::try_from(raw)
        .map(|minor| Amount::from_minor(minor).to_decimal(currency.scale))
        .map_err(|_| AmountError::Overflow.into())
}

fn minor(text: &str, currency: &Commodity) -> Result<i128, AppError> {
    Ok(i128::from(
        Amount::parse_decimal(text, currency.scale)?.minor(),
    ))
}

/// The category each spending account counts towards: the account one level below the top
/// of the spending accounts, or the top itself where the spending accounts have more than one
/// top, or the top has nothing below it.
fn categories(index: &AccountIndex) -> HashMap<AccountId, AccountId> {
    let spending = |id: AccountId| {
        index
            .get(id)
            .is_some_and(|row| row.account.kind == AccountKind::Expense)
    };
    let order = index.in_order();
    let tops = order
        .iter()
        .filter(|(row, _)| {
            row.account.kind == AccountKind::Expense && !row.account.parent.is_some_and(spending)
        })
        .count();
    let mut category = HashMap::new();
    for (row, _) in &order {
        if row.account.kind != AccountKind::Expense {
            continue;
        }
        // The account and those above it, up to the top of the spending accounts.
        let mut chain = vec![row.account.id];
        let mut parent = row.account.parent;
        while let Some(id) = parent.filter(|id| spending(*id)) {
            chain.push(id);
            parent = index.get(id).and_then(|above| above.account.parent);
        }
        let chosen = if tops == 1 && chain.len() >= 2 {
            chain[chain.len() - 2]
        } else {
            chain[chain.len() - 1]
        };
        category.insert(row.account.id, chosen);
    }
    category
}

impl App {
    /// The book at a glance, on the day the query gives or today.
    pub fn overview_view(&self, query: &OverviewQuery) -> Result<OverviewView, AppError> {
        let book = self.book()?;
        let index = AccountIndex::load(self.store.read())?;
        let base = index.commodity(book.base_currency)?.clone();
        let today = self.today(&ScheduleDay {
            today: query.today.clone(),
        })?;
        let text = |raw: i128| amount_text(raw, &base);

        // The last twelve calendar months, this one so far.
        let this_month = today.first_of_month();
        let ranges: Vec<DateRange> = (0..MONTHS)
            .rev()
            .map(|back| {
                let from = this_month
                    .checked_sub((back as i64).months())
                    .unwrap_or(this_month);
                let to = if back == 0 {
                    today
                } else {
                    from.last_of_month()
                };
                DateRange { from, to }
            })
            .collect();
        let year = book.year_start.year_of(today);
        let before_year = year.from.checked_sub(1.day()).unwrap_or(year.from);
        let mut ends: Vec<Date> = ranges.iter().map(|range| range.to).collect();
        ends.push(before_year);

        let rates = self.rates(&index, &base)?;
        let balances = self.converted_balances(&index, &ends, "", &rates, false)?;
        let flows = self.converted_flows(
            &index,
            &ranges,
            &Rules {
                skip_closing: true,
                filter: "",
                through: None,
            },
            &rates,
        )?;

        let mut worth = vec![0_i128; ends.len()];
        let mut income = [0_i128; MONTHS];
        let mut spending = [0_i128; MONTHS];
        let mut spent_this_month: Vec<(AccountId, i128)> = Vec::new();
        let mut left_out: BTreeMap<String, (CommodityView, HashSet<AccountId>, Option<Date>)> =
            BTreeMap::new();
        for (row, _) in index.in_order() {
            let account = &row.account;
            let missing = [&balances.missing, &flows.missing]
                .iter()
                .filter_map(|found| found.get(&account.id))
                .min()
                .copied();
            if let Some(date) = missing {
                let own = || {
                    balances
                        .apart
                        .get(&account.id)
                        .into_iter()
                        .chain(flows.apart.get(&account.id))
                        .flatten()
                };
                if account.kind != AccountKind::Equity && own().any(|figure| *figure != 0) {
                    let commodity = index.commodity(account.commodity)?;
                    let entry = left_out
                        .entry(commodity.code.clone())
                        .or_insert_with(|| (CommodityView::from(commodity), HashSet::new(), None));
                    entry.1.insert(account.id);
                    entry.2 = Some(entry.2.map_or(date, |kept: Date| kept.min(date)));
                }
                continue;
            }
            let held = balances.figures.get(&account.id);
            let moved = flows.figures.get(&account.id);
            match account.kind {
                AccountKind::Asset | AccountKind::Liability => {
                    for (total, figure) in worth.iter_mut().zip(held.into_iter().flatten()) {
                        *total += figure;
                    }
                }
                AccountKind::Income => {
                    for (total, figure) in income.iter_mut().zip(moved.into_iter().flatten()) {
                        *total -= figure;
                    }
                }
                AccountKind::Expense => {
                    if let Some(figures) = moved {
                        for (total, figure) in spending.iter_mut().zip(figures) {
                            *total += figure;
                        }
                        if figures[MONTHS - 1] != 0 {
                            spent_this_month.push((account.id, figures[MONTHS - 1]));
                        }
                    }
                }
                AccountKind::Equity => {}
            }
        }

        // This month's spending by category, the largest first.
        let category_of = categories(&index);
        let mut by_category: HashMap<AccountId, i128> = HashMap::new();
        for (account, amount) in spent_this_month {
            if let Some(category) = category_of.get(&account) {
                *by_category.entry(*category).or_default() += amount;
            }
        }
        let mut ranked: Vec<(AccountId, i128)> = by_category
            .into_iter()
            .filter(|(_, amount)| *amount > 0)
            .collect();
        ranked.sort_by(|a, b| {
            b.1.cmp(&a.1)
                .then_with(|| index.path_of(a.0).cmp(&index.path_of(b.0)))
        });
        let categories = ranked
            .into_iter()
            .map(|(account, amount)| {
                Ok(OverviewCategory {
                    account: index.account_ref(account)?,
                    figure: text(amount)?,
                })
            })
            .collect::<Result<Vec<_>, AppError>>()?;

        let months = ranges
            .iter()
            .enumerate()
            .map(|(column, range)| {
                Ok(OverviewMonth {
                    from: range.from.to_string(),
                    to: range.to.to_string(),
                    income: text(income[column])?,
                    spending: text(spending[column])?,
                })
            })
            .collect::<Result<Vec<_>, AppError>>()?;
        let net_worth_by_month = ranges
            .iter()
            .zip(&worth)
            .map(|(range, figure)| {
                Ok(OverviewPoint {
                    on: range.to.to_string(),
                    figure: text(*figure)?,
                })
            })
            .collect::<Result<Vec<_>, AppError>>()?;

        let (budget, over_budget) = self.covering_budget(&today.to_string(), &base)?;
        // The holdings, where the book has any: from the Investments screen, kept as it is.
        let holds_securities = index.in_order().iter().any(|(row, _)| {
            matches!(
                row.account.kind,
                AccountKind::Asset | AccountKind::Liability
            ) && index
                .commodity(row.account.commodity)
                .is_ok_and(|commodity| commodity.kind != books_domain::CommodityKind::Currency)
        });
        let investments = if holds_securities {
            Some(self.investments_view(&InvestmentsQuery {
                as_of: Some(today.to_string()),
                show_sold: false,
            })?)
        } else {
            None
        };
        let business = self.business_at_a_glance(&index, &base, today)?;
        let count = |of: fn(&crate::business::AtAGlance) -> u32| business.as_ref().map_or(0, of);
        let book_view = self.book_view()?;
        Ok(OverviewView {
            today: today.to_string(),
            currency: CommodityView::from(&base),
            net_worth: text(worth[MONTHS - 1])?,
            net_worth_before: text(worth[MONTHS])?,
            year_began: year.from.to_string(),
            this_month: months[MONTHS - 1].clone(),
            last_month: months[MONTHS - 2].clone(),
            budget,
            net_worth_by_month,
            months,
            categories,
            attention: OverviewAttention {
                waiting_lines: book_view.waiting_lines,
                documents_to_review: book_view.documents_to_review,
                due_schedules: book_view.due_schedules,
                over_budget,
                investments: investments.as_ref().map_or(0, |view| {
                    u32::try_from(view.attention.len()).unwrap_or(u32::MAX)
                }),
                overdue_invoices: count(|found| found.overdue_invoices),
                bills_due: count(|found| found.bills_due),
                sales_drafts: count(|found| found.sales_drafts),
                purchase_drafts: count(|found| found.purchase_drafts),
                unallocated_payments: count(|found| found.unallocated_payments),
            },
            investments: investments.map(|view| OverviewInvestments {
                value: view.tiles.value,
                value_before: view.tiles.value_before,
            }),
            business: business.map(|found| found.figures),
            left_out: left_out
                .into_values()
                .map(|(commodity, accounts, on)| LeftOut {
                    commodity,
                    accounts: u32::try_from(accounts.len()).unwrap_or(u32::MAX),
                    on: on.map(|date| date.to_string()),
                })
                .collect(),
        })
    }

    /// The first budget with a period that `today` falls in: what it plans to spend over that
    /// period and what has been spent, and the accounts it plans for that are over.
    fn covering_budget(
        &self,
        today: &str,
        base: &Commodity,
    ) -> Result<(Option<OverviewBudget>, Vec<OverBudget>), AppError> {
        for summary in self.budgets_view()?.budgets {
            if summary.starts_on.as_str() > today || summary.ends_on.as_str() < today {
                continue;
            }
            let view = self.budget_view(&BudgetQuery {
                id: summary.id.clone(),
                period: None,
                span: BudgetSpan::Period,
                today: Some(today.to_owned()),
            })?;
            if view.current.is_none() {
                continue;
            }
            let planned = minor(&view.spending.budget, base)?;
            let spent = minor(&view.spending.actual, base)?;
            let over = view
                .rows
                .iter()
                .filter(|row| {
                    row.planned
                        && row.flow == BudgetFlow::Spending
                        && row
                            .left
                            .as_deref()
                            .is_some_and(|left| left.starts_with('-'))
                })
                .filter_map(|row| {
                    Some(OverBudget {
                        account: row.account.clone(),
                        planned: row.budget.clone()?,
                        spent: row.actual.clone()?,
                    })
                })
                .collect();
            return Ok((
                Some(OverviewBudget {
                    id: summary.id,
                    name: summary.name,
                    from: view.from,
                    to: view.to,
                    planned: view.spending.budget,
                    spent: view.spending.actual,
                    left: amount_text(planned - spent, base)?,
                }),
                over,
            ));
        }
        Ok((None, Vec::new()))
    }
}
