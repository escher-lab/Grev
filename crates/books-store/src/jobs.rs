//! Jobs: pieces of work for a customer, or with a supplier, that documents and their lines name.
//!
//! A job belongs to its contact for life, and shares the contact's subject, `party:`, beside the
//! ledger.

use books_domain::{JobId, PartyId};
use rusqlite::{OptionalExtension, Row, params};

use crate::error::StoreError;
use crate::queries::{Queries, parse};
use crate::store::Writer;

/// A job, as kept.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct JobRow {
    pub id: JobId,
    /// The customer or supplier it is for.
    pub party: PartyId,
    pub number: Option<String>,
    pub name: String,
    /// The customer's own reference for it.
    pub reference: String,
    /// What an hour, or whatever its lines count, is charged at, as a fraction of the contact's
    /// currency.
    pub rate: Option<(i64, i64)>,
    pub notes: String,
    /// Whether new documents and costs may still name it.
    pub open: bool,
}

const JOB_COLUMNS: &str = "id, party_id, number, name, reference, rate_num, rate_den, notes, open";

fn read_job(row: &Row<'_>) -> Result<JobRow, StoreError> {
    let id: String = row.get(0)?;
    let party: String = row.get(1)?;
    let rate_num: Option<i64> = row.get(5)?;
    let rate_den: Option<i64> = row.get(6)?;
    Ok(JobRow {
        id: parse(&id, "job id")?,
        party: parse(&party, "contact id")?,
        number: row.get(2)?,
        name: row.get(3)?,
        reference: row.get(4)?,
        rate: rate_num.zip(rate_den),
        notes: row.get(7)?,
        open: row.get(8)?,
    })
}

impl Writer<'_> {
    pub fn insert_job(&self, row: &JobRow) -> Result<(), StoreError> {
        self.conn
            .prepare_cached(&format!(
                "INSERT INTO job ({JOB_COLUMNS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)"
            ))?
            .execute(params![
                row.id.to_string(),
                row.party.to_string(),
                row.number,
                row.name,
                row.reference,
                row.rate.map(|(num, _)| num),
                row.rate.map(|(_, den)| den),
                row.notes,
                row.open,
            ])?;
        Ok(())
    }

    /// Writes a job's details in place of what was there. Its contact never changes.
    pub fn update_job(&self, row: &JobRow) -> Result<(), StoreError> {
        let updated = self
            .conn
            .prepare_cached(
                "UPDATE job SET number = ?2, name = ?3, reference = ?4, rate_num = ?5,
                        rate_den = ?6, notes = ?7, open = ?8
                  WHERE id = ?1",
            )?
            .execute(params![
                row.id.to_string(),
                row.number,
                row.name,
                row.reference,
                row.rate.map(|(num, _)| num),
                row.rate.map(|(_, den)| den),
                row.notes,
                row.open,
            ])?;
        if updated != 1 {
            return Err(StoreError::NotFound {
                what: "job",
                id: row.id.to_string(),
            });
        }
        Ok(())
    }

    pub fn delete_job(&self, id: JobId) -> Result<(), StoreError> {
        let deleted = self
            .conn
            .prepare_cached("DELETE FROM job WHERE id = ?1")?
            .execute([id.to_string()])?;
        if deleted != 1 {
            return Err(StoreError::NotFound {
                what: "job",
                id: id.to_string(),
            });
        }
        Ok(())
    }
}

impl Queries<'_> {
    /// Every job, by number and then by name.
    pub fn jobs(&self) -> Result<Vec<JobRow>, StoreError> {
        let sql = format!(
            "SELECT {JOB_COLUMNS} FROM job
              ORDER BY number IS NULL, number COLLATE NOCASE, name COLLATE NOCASE, id"
        );
        let mut statement = self.conn.prepare_cached(&sql)?;
        let mut rows = statement.query([])?;
        let mut found = Vec::new();
        while let Some(row) = rows.next()? {
            found.push(read_job(row)?);
        }
        Ok(found)
    }

    pub fn job(&self, id: JobId) -> Result<Option<JobRow>, StoreError> {
        self.conn
            .prepare_cached(&format!("SELECT {JOB_COLUMNS} FROM job WHERE id = ?1"))?
            .query_row([id.to_string()], |row| Ok(read_job(row)))
            .optional()?
            .transpose()
    }

    /// Every job's number that has one.
    pub fn job_numbers(&self) -> Result<Vec<String>, StoreError> {
        let numbers = self
            .conn
            .prepare_cached("SELECT number FROM job WHERE number IS NOT NULL")?
            .query_map([], |row| row.get(0))?
            .collect::<Result<_, _>>()?;
        Ok(numbers)
    }

    /// How many documents and lines name a job.
    pub fn job_uses(&self, id: JobId) -> Result<u64, StoreError> {
        let count: i64 = self.conn.query_row(
            "SELECT (SELECT COUNT(*) FROM invoice WHERE job_id = ?1)
                  + (SELECT COUNT(*) FROM invoice_line WHERE job_id = ?1)",
            params![id.to_string()],
            |row| row.get(0),
        )?;
        Ok(count.unsigned_abs())
    }
}
