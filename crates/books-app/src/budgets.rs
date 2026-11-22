//! Budgets: making and changing them, what each plans for an account, and how that sets
//! against what the accounts actually did.
//!
//! What actually happened is added up from the ledger whenever a budget is shown, over the
//! dates shown, so it always follows the book. Figures cross to the interface signed as a
//! person reads them: income expected and spending planned are both positive.

use std::collections::{HashMap, HashSet};

use books_domain::{
    AccountId, AccountKind, Amount, AmountError, BudgetAmountId, BudgetId, BudgetLineId,
    BudgetPeriod, Date, Periods,
};
use books_store::{AccountRow, BudgetAmountRow, BudgetLineRow, BudgetRow};
use jiff::ToSpan;

use crate::accounts::AccountIndex;
use crate::actions::parse_date;
use crate::api::{
    BudgetFigures, BudgetFlow, BudgetInput, BudgetPeriodKind, BudgetQuery, BudgetRef,
    BudgetRowView, BudgetSpan, BudgetSummary, BudgetView, BudgetsView, CommandResult,
    CommodityView, Created, EditBudget, ScheduleDay, SetBudgetAmounts,
};
use crate::app::{App, Done, commands};
use crate::error::AppError;
use crate::reports::Rules;

impl App {
    /// Every budget, by name.
    pub fn budgets_view(&self) -> Result<BudgetsView, AppError> {
        let budgets = self.store.read().budgets()?;
        Ok(BudgetsView {
            budgets: budgets.iter().map(summary).collect(),
        })
    }

    /// A budget set against what actually happened, for one period or a year of them.
    pub fn budget_view(&self, query: &BudgetQuery) -> Result<BudgetView, AppError> {
        let budget = self.stored_budget(query.id.trim().parse()?)?;
        let today = self.today(&ScheduleDay {
            today: query.today.clone(),
        })?;
        let periods = budget.periods;
        let asked = query.period.map_or_else(
            || periods.nearest(today),
            |period| period.min(periods.count() - 1),
        );
        let (first, last) = match query.span {
            BudgetSpan::Period => (asked, asked),
            BudgetSpan::Year => {
                let year = periods.year_of(asked);
                (year.start, year.end - 1)
            }
        };
        let from = periods.first_day(first).ok_or_else(|| corrupt(&budget))?;
        let to = periods.last_day(last).ok_or_else(|| corrupt(&budget))?;

        let book = self.book()?;
        let index = AccountIndex::load(self.store.read())?;
        let base = index.commodity(book.base_currency)?;
        let flows = self.flows_between(&index, from, to)?;
        // What is planned for each account over the periods shown, debits positive.
        let planned: HashMap<AccountId, i128> = budget
            .lines
            .iter()
            .map(|line| {
                let total = (first..=last)
                    .map(|period| i128::from(line.amount_for(period)))
                    .sum();
                (line.account, total)
            })
            .collect();
        let actual = |id: AccountId| flows.get(&id).copied().unwrap_or(0);

        let order = index.in_order();
        // An account is shown for itself when the budget plans for it, or when it is one
        // money is earned or spent on and something happened in it. The accounts above
        // those are shown to hold them.
        let qualifies = |row: &AccountRow| {
            planned.contains_key(&row.account.id)
                || (is_category(row.account.kind) && actual(row.account.id) != 0)
        };
        let mut shown: HashSet<AccountId> = HashSet::new();
        for (row, _) in &order {
            if qualifies(row) {
                let mut next = Some(row.account.id);
                while let Some(id) = next {
                    if !shown.insert(id) {
                        break;
                    }
                    next = index.get(id).and_then(|row| row.account.parent);
                }
            }
        }

        // Each shown account's figures with the shown accounts below it, or None where one
        // below holds another commodity. Walking the order backwards reaches every child
        // before its parent.
        let mut figures: HashMap<AccountId, (Option<i128>, Option<i128>)> = HashMap::new();
        for (row, _) in &order {
            let id = row.account.id;
            if shown.contains(&id) {
                let own = if qualifies(row) {
                    (planned.get(&id).copied().unwrap_or(0), actual(id))
                } else {
                    (0, 0)
                };
                figures.insert(id, (Some(own.0), Some(own.1)));
            }
        }
        let mut parents: HashSet<AccountId> = HashSet::new();
        for (row, _) in order.iter().rev() {
            let id = row.account.id;
            let Some(parent) = row.account.parent.filter(|parent| shown.contains(parent)) else {
                continue;
            };
            if !shown.contains(&id) {
                continue;
            }
            parents.insert(parent);
            let child = figures[&id];
            let same = index
                .get(parent)
                .is_some_and(|above| above.account.commodity == row.account.commodity);
            let entry = figures
                .get_mut(&parent)
                .expect("every shown account has figures");
            let add = |sum: Option<i128>, part: Option<i128>| match (sum, part) {
                (Some(sum), Some(part)) if same => Some(sum + part),
                _ => None,
            };
            *entry = (add(entry.0, child.0), add(entry.1, child.1));
        }

        let mut rows = Vec::with_capacity(shown.len());
        for (row, depth) in &order {
            let account = &row.account;
            if !shown.contains(&account.id) {
                continue;
            }
            let commodity = index.commodity(account.commodity)?;
            let sign = i128::from(account.kind.natural_sign());
            let text = |raw: i128| -> Result<String, AppError> {
                Ok(amount(raw * sign)?.to_decimal(commodity.scale))
            };
            let (budgeted, done) = figures[&account.id];
            let left = match (budgeted, done) {
                (Some(budgeted), Some(done)) => Some(text(budgeted - done)?),
                _ => None,
            };
            let amounts = match budget.line_for(account.id) {
                Some(line) => (0..periods.count())
                    .map(|period| text(i128::from(line.amount_for(period))))
                    .collect::<Result<_, _>>()?,
                None => Vec::new(),
            };
            rows.push(BudgetRowView {
                account: index.account_ref(account.id)?,
                depth: *depth,
                has_children: parents.contains(&account.id),
                planned: budget.line_for(account.id).is_some(),
                flow: if account.kind == AccountKind::Income {
                    BudgetFlow::Income
                } else {
                    BudgetFlow::Spending
                },
                budget: budgeted.map(text).transpose()?,
                actual: done.map(text).transpose()?,
                left,
                amounts,
            });
        }

        // The headline figures count every income and expense account in the base
        // currency, planned for or not.
        let mut income = (0_i128, 0_i128);
        let mut spending = (0_i128, 0_i128);
        let mut left_out = 0_u32;
        for (row, _) in &order {
            let account = &row.account;
            if !is_category(account.kind) {
                continue;
            }
            let own = (
                planned.get(&account.id).copied().unwrap_or(0),
                actual(account.id),
            );
            if account.commodity != base.id {
                if own != (0, 0) {
                    left_out += 1;
                }
                continue;
            }
            match account.kind {
                AccountKind::Income => {
                    income.0 -= own.0;
                    income.1 -= own.1;
                }
                _ => {
                    spending.0 += own.0;
                    spending.1 += own.1;
                }
            }
        }
        let base_text =
            |raw: i128| -> Result<String, AppError> { Ok(amount(raw)?.to_decimal(base.scale)) };

        Ok(BudgetView {
            budget: summary(&budget),
            today: today.to_string(),
            current: periods.index_of(today),
            span: query.span,
            first,
            last,
            from: from.to_string(),
            to: to.to_string(),
            base_currency: CommodityView::from(base),
            income: BudgetFigures {
                budget: base_text(income.0)?,
                actual: base_text(income.1)?,
            },
            spending: BudgetFigures {
                budget: base_text(spending.0)?,
                actual: base_text(spending.1)?,
            },
            left_out,
            rows,
        })
    }

    pub(crate) fn create_budget(&mut self, input: &BudgetInput) -> Result<Done, AppError> {
        let (name, notes, periods) = details(input)?;
        let id = BudgetId::from_uuid(self.environment.new_uuid());
        let lines = if input.from_last_year {
            self.last_year_lines(periods)?
        } else {
            Vec::new()
        };
        let row = BudgetRow {
            id,
            name,
            notes,
            periods,
            lines,
        };
        let new = self.change(commands::BUDGET_CREATE, &row.name);
        let committed = self
            .store
            .write(&new, |writer| writer.insert_budget(&row))?;
        Ok((
            CommandResult::BudgetCreated(Created { id: id.to_string() }),
            committed.change_set,
            committed.tables,
        ))
    }

    /// Changes a budget's name, notes and periods. What it plans stays with each period by
    /// its place in the run; what it planned for periods it no longer has goes.
    pub(crate) fn edit_budget(&mut self, request: &EditBudget) -> Result<Done, AppError> {
        let id: BudgetId = request.id.trim().parse()?;
        let existing = self.stored_budget(id)?;
        let (name, notes, periods) = details(&request.budget)?;
        let row = BudgetRow {
            name,
            notes,
            periods,
            ..existing
        };
        let new = self.change(commands::BUDGET_EDIT, &row.name);
        let committed = self
            .store
            .write(&new, |writer| writer.update_budget(&row))?;
        Ok((
            CommandResult::BudgetEdited(Created { id: id.to_string() }),
            committed.change_set,
            committed.tables,
        ))
    }

    pub(crate) fn delete_budget(&mut self, request: &BudgetRef) -> Result<Done, AppError> {
        let id: BudgetId = request.id.trim().parse()?;
        let existing = self.stored_budget(id)?;
        let new = self.change(commands::BUDGET_DELETE, &existing.name);
        let committed = self.store.write(&new, |writer| writer.delete_budget(id))?;
        Ok((
            CommandResult::BudgetDeleted(Created { id: id.to_string() }),
            committed.change_set,
            committed.tables,
        ))
    }

    /// Sets what a budget plans for one account, period by period, or takes the account out
    /// of it.
    pub(crate) fn set_budget_amounts(
        &mut self,
        request: &SetBudgetAmounts,
    ) -> Result<Done, AppError> {
        let id: BudgetId = request.budget.trim().parse()?;
        let budget = self.stored_budget(id)?;
        let index = AccountIndex::load(self.store.read())?;
        let account = index.resolve(&request.account)?.account.clone();
        let path = index.path_of(account.id).unwrap_or_default().to_owned();
        let existing = budget.line_for(account.id);
        let done = |committed: books_store::Committed<()>| -> Done {
            (
                CommandResult::BudgetAmountsSet(Created { id: id.to_string() }),
                committed.change_set,
                committed.tables,
            )
        };

        if request.amounts.is_empty() {
            let Some(line) = existing.map(|line| line.id) else {
                return Ok((
                    CommandResult::BudgetAmountsSet(Created { id: id.to_string() }),
                    None,
                    Vec::new(),
                ));
            };
            let new = self.change(commands::BUDGET_SET, &path);
            let committed = self
                .store
                .write(&new, |writer| writer.delete_budget_line(line))?;
            return Ok(done(committed));
        }

        let count = budget.periods.count();
        if request.amounts.len() != usize::from(count) {
            return Err(AppError::BudgetAmounts { expected: count });
        }
        let scale = index.commodity(account.commodity)?.scale;
        let sign = account.kind.natural_sign();
        let mut amounts = Vec::new();
        for (period, text) in (0_u16..).zip(&request.amounts) {
            let text = text.trim();
            let shown = if text.is_empty() {
                0
            } else {
                Amount::parse_decimal(text, scale)?.minor()
            };
            let natural = shown.checked_mul(sign).ok_or(AmountError::Overflow)?;
            if natural == 0 {
                continue;
            }
            let kept = existing
                .and_then(|line| line.amounts.iter().find(|stored| stored.period == period))
                .map(|stored| stored.id);
            amounts.push(BudgetAmountRow {
                id: kept.unwrap_or_else(|| BudgetAmountId::from_uuid(self.environment.new_uuid())),
                period,
                amount: Amount::from_minor(natural),
            });
        }
        let line = BudgetLineRow {
            id: existing.map_or_else(
                || BudgetLineId::from_uuid(self.environment.new_uuid()),
                |line| line.id,
            ),
            account: account.id,
            amounts,
        };
        let new = self.change(commands::BUDGET_SET, &path);
        let committed = self
            .store
            .write(&new, |writer| writer.save_budget_line(id, &line))?;
        Ok(done(committed))
    }

    /// A line for each income and expense account from what it did over the twelve months
    /// before a budget's first period: its average for a month, times the months in a
    /// period, rounded to whole units.
    fn last_year_lines(&self, periods: Periods) -> Result<Vec<BudgetLineRow>, AppError> {
        let start = periods.start();
        let (Ok(from), Ok(to)) = (start.checked_sub(12.months()), start.checked_sub(1.day()))
        else {
            return Ok(Vec::new());
        };
        let index = AccountIndex::load(self.store.read())?;
        let flows = self.flows_between(&index, from, to)?;
        let months = i128::from(periods.period().months());

        let mut lines = Vec::new();
        for (row, _) in index.in_order() {
            let account = &row.account;
            if !is_category(account.kind) {
                continue;
            }
            let Some(total) = flows.get(&account.id) else {
                continue;
            };
            let places = index.commodity(account.commodity)?.scale.places();
            let unit = 10_i128.pow(u32::from(places));
            let per_period = rounded_division(*total * months, 12 * unit) * unit;
            if per_period == 0 {
                continue;
            }
            let per_period = amount(per_period)?;
            let amounts = (0..periods.count())
                .map(|period| BudgetAmountRow {
                    id: BudgetAmountId::from_uuid(self.environment.new_uuid()),
                    period,
                    amount: per_period,
                })
                .collect();
            lines.push(BudgetLineRow {
                id: BudgetLineId::from_uuid(self.environment.new_uuid()),
                account: account.id,
                amounts,
            });
        }
        Ok(lines)
    }

    /// What each account's splits add up to from one date to another, closing entries left
    /// out, as the reports work it out. Accounts with nothing are left out.
    fn flows_between(
        &self,
        index: &AccountIndex,
        from: Date,
        to: Date,
    ) -> Result<HashMap<AccountId, i128>, AppError> {
        let figures = self.flows(
            index,
            &[books_domain::DateRange { from, to }],
            &Rules {
                skip_closing: true,
                filter: "",
                through: None,
            },
        )?;
        Ok(figures
            .into_iter()
            .map(|(account, figures)| (account, figures[0]))
            .filter(|(_, total)| *total != 0)
            .collect())
    }

    fn stored_budget(&self, id: BudgetId) -> Result<BudgetRow, AppError> {
        self.store
            .read()
            .budget(id)?
            .ok_or_else(|| AppError::BudgetNotFound { id: id.to_string() })
    }
}

/// A budget's name, notes and periods, checked.
fn details(input: &BudgetInput) -> Result<(String, String, Periods), AppError> {
    let name = input.name.trim();
    if name.is_empty() {
        return Err(AppError::BudgetNameRequired);
    }
    let periods = Periods::new(
        first_of_month(&input.starts_on)?,
        period_of(input.period),
        u32::from(input.periods),
    )?;
    Ok((
        name.to_owned(),
        input.notes.clone().unwrap_or_default().trim().to_owned(),
        periods,
    ))
}

/// A month written YYYY-MM, or a date written YYYY-MM-DD.
fn first_of_month(text: &str) -> Result<Date, AppError> {
    let text = text.trim();
    let whole = if text.len() == 7 {
        format!("{text}-01")
    } else {
        text.to_owned()
    };
    parse_date(&whole).map_err(|_| AppError::BudgetMonth {
        text: text.to_owned(),
    })
}

pub(crate) fn summary(row: &BudgetRow) -> BudgetSummary {
    BudgetSummary {
        id: row.id.to_string(),
        name: row.name.clone(),
        notes: row.notes.clone(),
        period: kind_of(row.periods.period()),
        starts_on: row.periods.start().to_string(),
        periods: row.periods.count(),
        ends_on: row.periods.end().to_string(),
        lines: u32::try_from(row.lines.len()).unwrap_or(u32::MAX),
    }
}

pub(crate) fn period_of(kind: BudgetPeriodKind) -> BudgetPeriod {
    match kind {
        BudgetPeriodKind::Month => BudgetPeriod::Month,
        BudgetPeriodKind::Quarter => BudgetPeriod::Quarter,
        BudgetPeriodKind::Year => BudgetPeriod::Year,
    }
}

fn kind_of(period: BudgetPeriod) -> BudgetPeriodKind {
    match period {
        BudgetPeriod::Month => BudgetPeriodKind::Month,
        BudgetPeriod::Quarter => BudgetPeriodKind::Quarter,
        BudgetPeriod::Year => BudgetPeriodKind::Year,
    }
}

/// Whether money is earned from or spent on an account, rather than held or owed in it.
fn is_category(kind: AccountKind) -> bool {
    matches!(kind, AccountKind::Income | AccountKind::Expense)
}

/// `numerator / denominator` rounded to the nearest whole number, halves away from nought.
/// The denominator is positive.
fn rounded_division(numerator: i128, denominator: i128) -> i128 {
    let half = denominator / 2;
    if numerator >= 0 {
        (numerator + half) / denominator
    } else {
        -((-numerator + half) / denominator)
    }
}

fn amount(raw: i128) -> Result<Amount, AppError> {
    i64::try_from(raw)
        .map(Amount::from_minor)
        .map_err(|_| AmountError::Overflow.into())
}

fn corrupt(budget: &BudgetRow) -> AppError {
    books_store::StoreError::Corrupt {
        what: format!("budget {} has periods that cannot be dated", budget.id),
    }
    .into()
}

#[cfg(test)]
mod tests {
    use super::rounded_division;

    #[test]
    fn halves_round_away_from_nought() {
        assert_eq!(rounded_division(5, 10), 1);
        assert_eq!(rounded_division(4, 10), 0);
        assert_eq!(rounded_division(-5, 10), -1);
        assert_eq!(rounded_division(-4, 10), 0);
        assert_eq!(rounded_division(1_234_567, 1_200), 1_029);
    }
}
