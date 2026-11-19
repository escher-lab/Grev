//! Schedules: transactions that repeat, writing and reading them.

use books_domain::recurrence::End;
use books_domain::{
    AccountId, Amount, CommodityId, Date, MonthDay, Recurrence, Repeat, ScheduleId,
    ScheduleSplitId, Weekend,
};
use rusqlite::{OptionalExtension, Row, params};

use crate::error::StoreError;
use crate::queries::{Queries, parse};
use crate::store::Writer;

/// How a schedule's dates are entered.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ScheduleEntry {
    /// When due, without asking.
    Automatic,
    /// Only when the person enters or skips each date.
    Ask,
}

impl ScheduleEntry {
    pub const fn as_str(self) -> &'static str {
        match self {
            ScheduleEntry::Automatic => "automatic",
            ScheduleEntry::Ask => "ask",
        }
    }

    pub fn from_stored(text: &str) -> Option<Self> {
        match text {
            "automatic" => Some(ScheduleEntry::Automatic),
            "ask" => Some(ScheduleEntry::Ask),
            _ => None,
        }
    }
}

/// A transaction that repeats.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ScheduleRow {
    pub id: ScheduleId,
    pub description: String,
    pub number: Option<String>,
    pub notes: String,
    pub currency: CommodityId,
    pub recurrence: Recurrence,
    /// How many of its dates have been entered or skipped.
    pub done: u32,
    pub entry: ScheduleEntry,
    /// How many days before its date it falls due.
    pub days_ahead: u16,
    pub enabled: bool,
    /// In the order they are entered.
    pub splits: Vec<ScheduleSplitRow>,
}

impl ScheduleRow {
    /// The date it next falls on, or `None` once it has ended.
    pub fn next(&self) -> Option<Date> {
        self.recurrence.occurrence(self.done)
    }
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ScheduleSplitRow {
    pub id: ScheduleSplitId,
    pub account: AccountId,
    /// In the schedule's currency, debits positive.
    pub amount: Amount,
    pub memo: String,
}

// ---------------------------------------------------------------------------------------
// Writing
// ---------------------------------------------------------------------------------------

impl Writer<'_> {
    pub fn insert_schedule(&self, row: &ScheduleRow) -> Result<(), StoreError> {
        let columns = Columns::of(row);
        self.conn.execute(
            "INSERT INTO schedule
                 (id, description, number, notes, currency_id, starts_on, frequency, interval,
                  month_day, weekend, times, ends_on, done, next_on, entry, days_ahead, enabled)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17)",
            params![
                row.id.to_string(),
                row.description,
                row.number,
                row.notes,
                row.currency.to_string(),
                columns.starts_on,
                columns.frequency,
                columns.interval,
                columns.month_day,
                columns.weekend,
                columns.times,
                columns.ends_on,
                row.done,
                columns.next_on,
                row.entry.as_str(),
                row.days_ahead,
                row.enabled,
            ],
        )?;
        self.insert_schedule_splits(row)
    }

    /// Replaces a schedule's details and splits with those given.
    pub fn update_schedule(&self, row: &ScheduleRow) -> Result<(), StoreError> {
        let columns = Columns::of(row);
        let updated = self.conn.execute(
            "UPDATE schedule
                SET description = ?2, number = ?3, notes = ?4, currency_id = ?5, starts_on = ?6,
                    frequency = ?7, interval = ?8, month_day = ?9, weekend = ?10, times = ?11,
                    ends_on = ?12, done = ?13, next_on = ?14, entry = ?15, days_ahead = ?16,
                    enabled = ?17
              WHERE id = ?1",
            params![
                row.id.to_string(),
                row.description,
                row.number,
                row.notes,
                row.currency.to_string(),
                columns.starts_on,
                columns.frequency,
                columns.interval,
                columns.month_day,
                columns.weekend,
                columns.times,
                columns.ends_on,
                row.done,
                columns.next_on,
                row.entry.as_str(),
                row.days_ahead,
                row.enabled,
            ],
        )?;
        if updated != 1 {
            return Err(StoreError::NotFound {
                what: "schedule",
                id: row.id.to_string(),
            });
        }
        // Splits that keep their id are updated where they changed; the rest go or come.
        let kept: Vec<String> = row
            .splits
            .iter()
            .map(|split| split.id.to_string())
            .collect();
        let existing: Vec<String> = self
            .conn
            .prepare_cached("SELECT id FROM schedule_split WHERE schedule_id = ?1")?
            .query_map([row.id.to_string()], |found| found.get(0))?
            .collect::<Result<_, _>>()?;
        for gone in existing.iter().filter(|id| !kept.contains(id)) {
            self.conn
                .prepare_cached("DELETE FROM schedule_split WHERE id = ?1")?
                .execute([gone])?;
        }
        for (position, split) in row.splits.iter().enumerate() {
            let id = split.id.to_string();
            if existing.contains(&id) {
                self.conn
                    .prepare_cached(
                        "UPDATE schedule_split
                            SET account_id = ?2, position = ?3, amount = ?4, memo = ?5
                          WHERE id = ?1",
                    )?
                    .execute(params![
                        id,
                        split.account.to_string(),
                        position as i64,
                        split.amount.minor(),
                        split.memo,
                    ])?;
            } else {
                self.insert_schedule_split(row.id, position, split)?;
            }
        }
        Ok(())
    }

    /// Records how far a schedule has got: how many of its dates are done, and its next.
    pub fn advance_schedule(&self, id: ScheduleId, row: &ScheduleRow) -> Result<(), StoreError> {
        let next = row.next().map(|date| date.to_string());
        let updated = self
            .conn
            .prepare_cached("UPDATE schedule SET done = ?2, next_on = ?3 WHERE id = ?1")?
            .execute(params![id.to_string(), row.done, next])?;
        if updated != 1 {
            return Err(StoreError::NotFound {
                what: "schedule",
                id: id.to_string(),
            });
        }
        Ok(())
    }

    pub fn delete_schedule(&self, id: ScheduleId) -> Result<(), StoreError> {
        let id = id.to_string();
        self.conn
            .prepare_cached("DELETE FROM schedule_split WHERE schedule_id = ?1")?
            .execute([&id])?;
        let deleted = self
            .conn
            .prepare_cached("DELETE FROM schedule WHERE id = ?1")?
            .execute([&id])?;
        if deleted != 1 {
            return Err(StoreError::NotFound {
                what: "schedule",
                id,
            });
        }
        Ok(())
    }

    fn insert_schedule_splits(&self, row: &ScheduleRow) -> Result<(), StoreError> {
        for (position, split) in row.splits.iter().enumerate() {
            self.insert_schedule_split(row.id, position, split)?;
        }
        Ok(())
    }

    fn insert_schedule_split(
        &self,
        schedule: ScheduleId,
        position: usize,
        split: &ScheduleSplitRow,
    ) -> Result<(), StoreError> {
        self.conn
            .prepare_cached(
                "INSERT INTO schedule_split (id, schedule_id, account_id, position, amount, memo)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            )?
            .execute(params![
                split.id.to_string(),
                schedule.to_string(),
                split.account.to_string(),
                position as i64,
                split.amount.minor(),
                split.memo,
            ])?;
        Ok(())
    }
}

/// A schedule's way of repeating, as its columns hold it.
struct Columns {
    starts_on: String,
    frequency: &'static str,
    interval: u16,
    month_day: Option<u8>,
    weekend: &'static str,
    times: Option<u32>,
    ends_on: Option<String>,
    next_on: Option<String>,
}

impl Columns {
    fn of(row: &ScheduleRow) -> Self {
        let recurrence = &row.recurrence;
        let (frequency, interval, month_day) = match recurrence.repeat() {
            Repeat::Once => ("once", 1, None),
            Repeat::Days { interval } => ("daily", interval, None),
            Repeat::Weeks { interval } => ("weekly", interval, None),
            Repeat::Months { interval, day } => (
                "monthly",
                interval,
                match day {
                    MonthDay::Day(day) => Some(day),
                    MonthDay::Last => None,
                },
            ),
            Repeat::Years { interval } => ("yearly", interval, None),
        };
        let (times, ends_on) = match recurrence.end() {
            End::Never => (None, None),
            End::After(times) => (Some(times), None),
            End::On(date) => (None, Some(date.to_string())),
        };
        Self {
            starts_on: recurrence.start().to_string(),
            frequency,
            interval,
            month_day,
            weekend: recurrence.weekend().as_str(),
            times,
            ends_on,
            next_on: row.next().map(|date| date.to_string()),
        }
    }
}

// ---------------------------------------------------------------------------------------
// Reading
// ---------------------------------------------------------------------------------------

const SCHEDULE_COLUMNS: &str = "id, description, number, notes, currency_id, starts_on, frequency,
     interval, month_day, weekend, times, ends_on, done, entry, days_ahead, enabled";

impl Queries<'_> {
    /// Every schedule, by description, each with its splits.
    pub fn schedules(&self) -> Result<Vec<ScheduleRow>, StoreError> {
        let sql = format!(
            "SELECT {SCHEDULE_COLUMNS} FROM schedule ORDER BY description COLLATE NOCASE, id"
        );
        let mut statement = self.conn.prepare(&sql)?;
        let mut rows = statement.query([])?;
        let mut found = Vec::new();
        while let Some(row) = rows.next()? {
            found.push(read_schedule(row)?);
        }
        for schedule in &mut found {
            schedule.splits = self.schedule_splits(schedule.id)?;
        }
        Ok(found)
    }

    pub fn schedule(&self, id: ScheduleId) -> Result<Option<ScheduleRow>, StoreError> {
        let sql = format!("SELECT {SCHEDULE_COLUMNS} FROM schedule WHERE id = ?1");
        let found = self
            .conn
            .query_row(&sql, [id.to_string()], |row| Ok(read_schedule(row)))
            .optional()?
            .transpose()?;
        match found {
            Some(mut schedule) => {
                schedule.splits = self.schedule_splits(id)?;
                Ok(Some(schedule))
            }
            None => Ok(None),
        }
    }

    fn schedule_splits(&self, id: ScheduleId) -> Result<Vec<ScheduleSplitRow>, StoreError> {
        let mut statement = self.conn.prepare_cached(
            "SELECT id, account_id, amount, memo FROM schedule_split
              WHERE schedule_id = ?1 ORDER BY position",
        )?;
        let mut rows = statement.query([id.to_string()])?;
        let mut found = Vec::new();
        while let Some(row) = rows.next()? {
            let split: String = row.get(0)?;
            let account: String = row.get(1)?;
            found.push(ScheduleSplitRow {
                id: parse(&split, "schedule split id")?,
                account: parse(&account, "account id")?,
                amount: Amount::from_minor(row.get(2)?),
                memo: row.get(3)?,
            });
        }
        Ok(found)
    }
}

fn read_schedule(row: &Row<'_>) -> Result<ScheduleRow, StoreError> {
    let id: String = row.get(0)?;
    let currency: String = row.get(4)?;
    let starts_on: String = row.get(5)?;
    let frequency: String = row.get(6)?;
    let interval: u16 = row.get(7)?;
    let month_day: Option<u8> = row.get(8)?;
    let weekend: String = row.get(9)?;
    let times: Option<u32> = row.get(10)?;
    let ends_on: Option<String> = row.get(11)?;
    let entry: String = row.get(13)?;
    let corrupt = |what: String| StoreError::Corrupt { what };

    let repeat = match frequency.as_str() {
        "once" => Repeat::Once,
        "daily" => Repeat::Days { interval },
        "weekly" => Repeat::Weeks { interval },
        "monthly" => Repeat::Months {
            interval,
            day: month_day.map_or(MonthDay::Last, MonthDay::Day),
        },
        "yearly" => Repeat::Years { interval },
        other => return Err(corrupt(format!("`{other}` is not a schedule's frequency"))),
    };
    let end = match (times, ends_on) {
        (Some(times), _) => End::After(times),
        (None, Some(date)) => End::On(parse(&date, "schedule end")?),
        (None, None) => End::Never,
    };
    let recurrence = Recurrence::new(
        parse(&starts_on, "schedule start")?,
        repeat,
        Weekend::from_stored(&weekend)
            .ok_or_else(|| corrupt(format!("`{weekend}` is not a weekend rule")))?,
        end,
    )
    .map_err(|error| corrupt(format!("schedule {id} cannot repeat as stored: {error}")))?;

    Ok(ScheduleRow {
        id: parse(&id, "schedule id")?,
        description: row.get(1)?,
        number: row.get(2)?,
        notes: row.get(3)?,
        currency: parse(&currency, "commodity id")?,
        recurrence,
        done: row.get(12)?,
        entry: ScheduleEntry::from_stored(&entry)
            .ok_or_else(|| corrupt(format!("`{entry}` is not a way of entering a schedule")))?,
        days_ahead: row.get(14)?,
        enabled: row.get(15)?,
        splits: Vec::new(),
    })
}
