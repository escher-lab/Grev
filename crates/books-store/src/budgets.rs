//! Budgets: writing and reading them, and adding up what accounts actually did over a run of
//! dates.

use std::collections::{HashMap, HashSet};

use books_domain::{
    AccountId, Amount, BudgetAmountId, BudgetId, BudgetLineId, BudgetPeriod, Date, Periods,
};
use rusqlite::{OptionalExtension, Row, params};

use crate::error::StoreError;
use crate::queries::{Queries, parse};
use crate::store::Writer;

/// A budget, with every account it plans for.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct BudgetRow {
    pub id: BudgetId,
    pub name: String,
    pub notes: String,
    pub periods: Periods,
    pub lines: Vec<BudgetLineRow>,
}

impl BudgetRow {
    /// What it plans for an account, if it plans for it at all.
    pub fn line_for(&self, account: AccountId) -> Option<&BudgetLineRow> {
        self.lines.iter().find(|line| line.account == account)
    }
}

/// What a budget plans for one account.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct BudgetLineRow {
    pub id: BudgetLineId,
    pub account: AccountId,
    /// By period. A period with nothing planned is left out.
    pub amounts: Vec<BudgetAmountRow>,
}

impl BudgetLineRow {
    /// What it plans for a period, debits positive, or nothing.
    pub fn amount_for(&self, period: u16) -> i64 {
        self.amounts
            .iter()
            .find(|amount| amount.period == period)
            .map_or(0, |amount| amount.amount.minor())
    }
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct BudgetAmountRow {
    pub id: BudgetAmountId,
    /// Counting from 0.
    pub period: u16,
    /// In the account's own commodity, debits positive.
    pub amount: Amount,
}

// ---------------------------------------------------------------------------------------
// Writing
// ---------------------------------------------------------------------------------------

impl Writer<'_> {
    /// Writes a new budget with everything it plans.
    pub fn insert_budget(&self, row: &BudgetRow) -> Result<(), StoreError> {
        self.conn.execute(
            "INSERT INTO budget (id, name, notes, period, starts_on, periods)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                row.id.to_string(),
                row.name,
                row.notes,
                row.periods.period().as_str(),
                row.periods.start().to_string(),
                row.periods.count(),
            ],
        )?;
        for line in &row.lines {
            self.save_budget_line(row.id, line)?;
        }
        Ok(())
    }

    /// Changes a budget's name, notes and periods. What it planned for periods it no longer
    /// has goes with them.
    pub fn update_budget(&self, row: &BudgetRow) -> Result<(), StoreError> {
        let updated = self.conn.execute(
            "UPDATE budget SET name = ?2, notes = ?3, period = ?4, starts_on = ?5, periods = ?6
              WHERE id = ?1",
            params![
                row.id.to_string(),
                row.name,
                row.notes,
                row.periods.period().as_str(),
                row.periods.start().to_string(),
                row.periods.count(),
            ],
        )?;
        if updated != 1 {
            return Err(StoreError::NotFound {
                what: "budget",
                id: row.id.to_string(),
            });
        }
        self.conn
            .prepare_cached("DELETE FROM budget_amount WHERE budget_id = ?1 AND period >= ?2")?
            .execute(params![row.id.to_string(), row.periods.count()])?;
        Ok(())
    }

    /// Writes what a budget plans for one account: the line, where it is new, and its
    /// amounts. An amount that keeps its id is updated where it changed; the rest go or come.
    pub fn save_budget_line(
        &self,
        budget: BudgetId,
        line: &BudgetLineRow,
    ) -> Result<(), StoreError> {
        let id = line.id.to_string();
        let exists = self
            .conn
            .prepare_cached("SELECT 1 FROM budget_line WHERE id = ?1")?
            .exists([&id])?;
        if !exists {
            self.conn
                .prepare_cached(
                    "INSERT INTO budget_line (id, budget_id, account_id) VALUES (?1, ?2, ?3)",
                )?
                .execute(params![id, budget.to_string(), line.account.to_string()])?;
        }

        let existing: HashMap<String, i64> = self
            .conn
            .prepare_cached("SELECT id, amount FROM budget_amount WHERE line_id = ?1")?
            .query_map([&id], |found| Ok((found.get(0)?, found.get(1)?)))?
            .collect::<Result<_, _>>()?;
        let kept: HashSet<String> = line
            .amounts
            .iter()
            .map(|amount| amount.id.to_string())
            .collect();
        for gone in existing.keys().filter(|id| !kept.contains(*id)) {
            self.conn
                .prepare_cached("DELETE FROM budget_amount WHERE id = ?1")?
                .execute([gone])?;
        }
        for amount in &line.amounts {
            let amount_id = amount.id.to_string();
            match existing.get(&amount_id) {
                Some(stored) if *stored == amount.amount.minor() => {}
                Some(_) => {
                    self.conn
                        .prepare_cached("UPDATE budget_amount SET amount = ?2 WHERE id = ?1")?
                        .execute(params![amount_id, amount.amount.minor()])?;
                }
                None => {
                    self.conn
                        .prepare_cached(
                            "INSERT INTO budget_amount (id, budget_id, line_id, period, amount)
                             VALUES (?1, ?2, ?3, ?4, ?5)",
                        )?
                        .execute(params![
                            amount_id,
                            budget.to_string(),
                            id,
                            amount.period,
                            amount.amount.minor(),
                        ])?;
                }
            }
        }
        Ok(())
    }

    /// Takes an account out of a budget, with everything planned for it.
    pub fn delete_budget_line(&self, line: BudgetLineId) -> Result<(), StoreError> {
        let id = line.to_string();
        self.conn
            .prepare_cached("DELETE FROM budget_amount WHERE line_id = ?1")?
            .execute([&id])?;
        let deleted = self
            .conn
            .prepare_cached("DELETE FROM budget_line WHERE id = ?1")?
            .execute([&id])?;
        if deleted != 1 {
            return Err(StoreError::NotFound {
                what: "budget line",
                id,
            });
        }
        Ok(())
    }

    pub fn delete_budget(&self, id: BudgetId) -> Result<(), StoreError> {
        let id = id.to_string();
        self.conn
            .prepare_cached("DELETE FROM budget_amount WHERE budget_id = ?1")?
            .execute([&id])?;
        self.conn
            .prepare_cached("DELETE FROM budget_line WHERE budget_id = ?1")?
            .execute([&id])?;
        let deleted = self
            .conn
            .prepare_cached("DELETE FROM budget WHERE id = ?1")?
            .execute([&id])?;
        if deleted != 1 {
            return Err(StoreError::NotFound { what: "budget", id });
        }
        Ok(())
    }
}

// ---------------------------------------------------------------------------------------
// Reading
// ---------------------------------------------------------------------------------------

const BUDGET_COLUMNS: &str = "id, name, notes, period, starts_on, periods";

impl Queries<'_> {
    /// Every budget, by name, each with everything it plans.
    pub fn budgets(&self) -> Result<Vec<BudgetRow>, StoreError> {
        let sql = format!("SELECT {BUDGET_COLUMNS} FROM budget ORDER BY name COLLATE NOCASE, id");
        let mut statement = self.conn.prepare(&sql)?;
        let mut rows = statement.query([])?;
        let mut found = Vec::new();
        while let Some(row) = rows.next()? {
            found.push(read_budget(row)?);
        }
        for budget in &mut found {
            budget.lines = self.budget_lines(budget.id)?;
        }
        Ok(found)
    }

    pub fn budget(&self, id: BudgetId) -> Result<Option<BudgetRow>, StoreError> {
        let sql = format!("SELECT {BUDGET_COLUMNS} FROM budget WHERE id = ?1");
        let found = self
            .conn
            .query_row(&sql, [id.to_string()], |row| Ok(read_budget(row)))
            .optional()?
            .transpose()?;
        match found {
            Some(mut budget) => {
                budget.lines = self.budget_lines(id)?;
                Ok(Some(budget))
            }
            None => Ok(None),
        }
    }

    fn budget_lines(&self, id: BudgetId) -> Result<Vec<BudgetLineRow>, StoreError> {
        let mut statement = self.conn.prepare_cached(
            "SELECT l.id, l.account_id, a.id, a.period, a.amount
               FROM budget_line l LEFT JOIN budget_amount a ON a.line_id = l.id
              WHERE l.budget_id = ?1
              ORDER BY l.id, a.period",
        )?;
        let mut rows = statement.query([id.to_string()])?;
        let mut lines: Vec<BudgetLineRow> = Vec::new();
        while let Some(row) = rows.next()? {
            let line: BudgetLineId = parse(&row.get::<_, String>(0)?, "budget line id")?;
            if lines.last().is_none_or(|last| last.id != line) {
                lines.push(BudgetLineRow {
                    id: line,
                    account: parse(&row.get::<_, String>(1)?, "account id")?,
                    amounts: Vec::new(),
                });
            }
            if let Some(amount) = row.get::<_, Option<String>>(2)? {
                let current = lines.last_mut().expect("a line was just pushed");
                current.amounts.push(BudgetAmountRow {
                    id: parse(&amount, "budget amount id")?,
                    period: row.get(3)?,
                    amount: Amount::from_minor(row.get(4)?),
                });
            }
        }
        Ok(lines)
    }

    /// What each account's splits add up to, in its own commodity and debits positive, over
    /// the transactions dated from `from` to `to`, both included. Accounts with none are
    /// left out.
    ///
    /// The transactions are found by their date, so the cost follows how many fall between
    /// the two dates, not how long the book's history is.
    pub fn flows(&self, from: Date, to: Date) -> Result<HashMap<AccountId, i64>, StoreError> {
        // CROSS JOIN keeps SQLite walking the dates first, through the transactions' date
        // index, rather than every split of every account.
        let mut statement = self.conn.prepare_cached(
            "SELECT s.account_id, SUM(s.quantity)
               FROM txn t CROSS JOIN split s ON s.txn_id = t.id
              WHERE t.post_date BETWEEN ?1 AND ?2
              GROUP BY s.account_id",
        )?;
        let mut rows = statement.query([from.to_string(), to.to_string()])?;
        let mut found = HashMap::new();
        while let Some(row) = rows.next()? {
            let account: String = row.get(0)?;
            let total: i64 = row.get(1)?;
            if total != 0 {
                found.insert(parse(&account, "account id")?, total);
            }
        }
        Ok(found)
    }
}

fn read_budget(row: &Row<'_>) -> Result<BudgetRow, StoreError> {
    let id: String = row.get(0)?;
    let period: String = row.get(3)?;
    let starts_on: String = row.get(4)?;
    let count: u32 = row.get(5)?;
    let corrupt = |what: String| StoreError::Corrupt { what };
    let period = BudgetPeriod::from_stored(&period)
        .ok_or_else(|| corrupt(format!("`{period}` is not a budget's period")))?;
    let periods = Periods::new(parse(&starts_on, "budget start")?, period, count)
        .map_err(|error| corrupt(format!("budget {id} cannot be read as stored: {error}")))?;
    Ok(BudgetRow {
        id: parse(&id, "budget id")?,
        name: row.get(1)?,
        notes: row.get(2)?,
        periods,
        lines: Vec::new(),
    })
}
