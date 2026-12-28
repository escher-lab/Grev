//! What accounts add up to over a run of dates, for reports.
//!
//! Whole months come from the kept monthly totals (schema 11), a few rows per account
//! however long the book's history is. The days of a part month come from the splits,
//! walked through the transactions' date index. Reports with a filter read the transactions
//! themselves, over the dates they cover, and test each one as a register does.

use std::collections::HashMap;

use grev_domain::{
    AccountId, CommodityId, Date, PartyId, ReconcileState, SavedReportId, TransactionId,
};
use rusqlite::{OptionalExtension, Row, params};

use crate::error::StoreError;
use crate::queries::{Queries, parse, read_state};
use crate::store::Writer;

/// What an account's splits add up to in one month, in its own commodity, debits positive.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct MonthTotal {
    pub account: AccountId,
    /// The month's first day.
    pub month: Date,
    pub quantity: i64,
    /// The part of `quantity` from closing entries.
    pub closing: i64,
}

/// What an account's splits add up to over some days, with the closing entries' part.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Total {
    pub quantity: i64,
    pub closing: i64,
}

/// A transaction with everything a report's filter can look at.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct LedgerTransaction {
    pub id: TransactionId,
    pub post_date: Date,
    /// The currency its splits' values are counted in.
    pub currency: CommodityId,
    pub number: Option<String>,
    pub description: String,
    pub notes: String,
    pub closing: bool,
    /// How many documents are linked to it.
    pub documents: u32,
    /// Who it is with, where it is with a contact.
    pub party: Option<PartyId>,
    pub splits: Vec<LedgerSplit>,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct LedgerSplit {
    pub account: AccountId,
    /// In the account's commodity, debits positive.
    pub quantity: i64,
    /// In the transaction's currency.
    pub value: i64,
    pub memo: String,
    pub reconcile: ReconcileState,
}

impl Queries<'_> {
    /// The kept totals of every month from `first` to `last`, both given by any day in them.
    /// Months with nothing are left out.
    pub fn month_totals(&self, first: Date, last: Date) -> Result<Vec<MonthTotal>, StoreError> {
        let month = |date: Date| format!("{:04}-{:02}", date.year(), date.month());
        let mut statement = self.conn.prepare_cached(
            "SELECT account_id, month, quantity, closing FROM account_month
              WHERE month BETWEEN ?1 AND ?2 AND (quantity <> 0 OR closing <> 0)",
        )?;
        let mut rows = statement.query([month(first), month(last)])?;
        let mut found = Vec::new();
        while let Some(row) = rows.next()? {
            let account: String = row.get(0)?;
            let month: String = row.get(1)?;
            found.push(MonthTotal {
                account: parse(&account, "account id")?,
                month: parse(&format!("{month}-01"), "month")?,
                quantity: row.get(2)?,
                closing: row.get(3)?,
            });
        }
        Ok(found)
    }

    /// What each account's splits add up to over the transactions dated from `from` to `to`,
    /// both included. Accounts with nothing are left out.
    ///
    /// The transactions are found by their date, so the cost follows how many fall between
    /// the two dates, not how long the book's history is.
    pub fn day_totals(
        &self,
        from: Date,
        to: Date,
    ) -> Result<HashMap<AccountId, Total>, StoreError> {
        // CROSS JOIN keeps SQLite walking the dates first, through the transactions' date
        // index, rather than every split of every account.
        let mut statement = self.conn.prepare_cached(
            "SELECT s.account_id, SUM(s.quantity),
                    SUM(CASE WHEN t.closing = 1 THEN s.quantity ELSE 0 END)
               FROM txn t CROSS JOIN split s ON s.txn_id = t.id
              WHERE t.post_date BETWEEN ?1 AND ?2
              GROUP BY s.account_id",
        )?;
        let mut rows = statement.query([from.to_string(), to.to_string()])?;
        let mut found = HashMap::new();
        while let Some(row) = rows.next()? {
            let account: String = row.get(0)?;
            let total = Total {
                quantity: row.get(1)?,
                closing: row.get(2)?,
            };
            if total != Total::default() {
                found.insert(parse(&account, "account id")?, total);
            }
        }
        Ok(found)
    }

    /// For the transactions dated from `from` to `to` that move money into or out of any of
    /// `through`, and are not closing entries: what their splits in every other account add
    /// up to, by account. Moves among `through` themselves count for nothing.
    pub fn flows_through(
        &self,
        through: &[AccountId],
        from: Date,
        to: Date,
    ) -> Result<HashMap<AccountId, i64>, StoreError> {
        let through = json_ids(through)?;
        let mut statement = self.conn.prepare_cached(
            "SELECT s.account_id, SUM(s.quantity)
               FROM txn t CROSS JOIN split s ON s.txn_id = t.id
              WHERE t.post_date BETWEEN ?1 AND ?2 AND t.closing = 0
                AND s.account_id NOT IN (SELECT value FROM json_each(?3))
                AND EXISTS (SELECT 1 FROM split c
                             WHERE c.txn_id = t.id
                               AND c.account_id IN (SELECT value FROM json_each(?3)))
              GROUP BY s.account_id",
        )?;
        let mut rows = statement.query([from.to_string(), to.to_string(), through])?;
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

    /// Whether any closing entry is dated from `from` to `to`, both included.
    pub fn closing_between(&self, from: Date, to: Date) -> Result<bool, StoreError> {
        Ok(self
            .conn
            .prepare_cached(
                "SELECT 1 FROM txn WHERE closing = 1 AND post_date BETWEEN ?1 AND ?2 LIMIT 1",
            )?
            .exists([from.to_string(), to.to_string()])?)
    }

    /// The accounts a bank statement was imported into or that were reconciled: the book's
    /// bank accounts, as far as it knows them.
    pub fn banked_accounts(&self) -> Result<Vec<AccountId>, StoreError> {
        let mut statement = self.conn.prepare_cached(
            "SELECT account_id FROM statement UNION SELECT account_id FROM reconciliation",
        )?;
        let mut rows = statement.query([])?;
        let mut found = Vec::new();
        while let Some(row) = rows.next()? {
            let account: String = row.get(0)?;
            found.push(parse(&account, "account id")?);
        }
        Ok(found)
    }

    /// The date of the earliest transaction, if there is one.
    pub fn first_post_date(&self) -> Result<Option<Date>, StoreError> {
        let first: Option<String> =
            self.conn
                .query_row("SELECT MIN(post_date) FROM txn", [], |row| row.get(0))?;
        first.map(|text| parse(&text, "posting date")).transpose()
    }

    /// The date of the last transaction, if there is any.
    pub fn last_post_date(&self) -> Result<Option<Date>, StoreError> {
        let last: Option<String> =
            self.conn
                .query_row("SELECT MAX(post_date) FROM txn", [], |row| row.get(0))?;
        last.map(|text| parse(&text, "posting date")).transpose()
    }

    /// Whether any split carries a value and nothing of what its account holds, as a gain does that
    /// is kept in an account of shares.
    pub fn has_gains_without_shares(&self) -> Result<bool, StoreError> {
        Ok(self.conn.query_row(
            "SELECT EXISTS (SELECT 1 FROM split s
                              JOIN txn t ON t.id = s.txn_id
                              JOIN account a ON a.id = s.account_id
                             WHERE s.quantity = 0 AND s.value <> 0
                               AND a.commodity_id <> t.currency_id)",
            [],
            |row| row.get(0),
        )?)
    }

    /// Every transaction dated up to `to`, and from `from` if given, with its splits, in the
    /// order registers list them. Without `words`, the words of each are left empty: a
    /// report whose filter has no words to look for does not need them, and reads half as much.
    pub fn ledger(
        &self,
        from: Option<Date>,
        to: Date,
        words: bool,
    ) -> Result<Vec<LedgerTransaction>, StoreError> {
        let documents = self.transaction_document_counts(None)?;
        let from = from.map_or_else(|| "0000-01-01".to_owned(), |from| from.to_string());
        let mut statement = self.conn.prepare_cached(if words {
            "SELECT t.id, t.post_date, t.closing, s.account_id, s.quantity, s.value, s.reconcile,
                    t.currency_id, t.party_id, t.number, t.description, t.notes, s.memo
               FROM txn t CROSS JOIN split s ON s.txn_id = t.id
              WHERE t.post_date BETWEEN ?1 AND ?2
              ORDER BY t.post_date, t.entered_at, t.id"
        } else {
            "SELECT t.id, t.post_date, t.closing, s.account_id, s.quantity, s.value, s.reconcile,
                    t.currency_id, t.party_id
               FROM txn t CROSS JOIN split s ON s.txn_id = t.id
              WHERE t.post_date BETWEEN ?1 AND ?2
              ORDER BY t.post_date, t.entered_at, t.id"
        })?;
        // Walking the transactions by date keeps each one's splits together, in the register's
        // order of transactions, and the splits' own index gives them in their order, so
        // SQLite is not asked to sort them again.
        let rows = statement.query([from, to.to_string()])?;
        read_ledger(rows, words, &documents)
    }

    /// Every transaction dated up to `to`, and from `from` if given, that touches any of
    /// `accounts`, with all its splits, in the order registers list them. Their words are left
    /// empty. For working out what accounts in another commodity come to in a report's currency,
    /// each transaction as a whole.
    pub fn ledger_touching(
        &self,
        accounts: &[AccountId],
        from: Option<Date>,
        to: Date,
    ) -> Result<Vec<LedgerTransaction>, StoreError> {
        if accounts.is_empty() {
            return Ok(Vec::new());
        }
        let ids = json_ids(accounts)?;
        let from = from.map_or_else(|| "0000-01-01".to_owned(), |from| from.to_string());
        let mut statement = self.conn.prepare_cached(
            "SELECT t.id, t.post_date, t.closing, s.account_id, s.quantity, s.value, s.reconcile,
                    t.currency_id, t.party_id
               FROM txn t CROSS JOIN split s ON s.txn_id = t.id
              WHERE t.id IN (SELECT a.txn_id FROM split a
                              WHERE a.account_id IN (SELECT value FROM json_each(?3)))
                AND t.post_date BETWEEN ?1 AND ?2
              ORDER BY t.post_date, t.entered_at, t.id, s.position",
        )?;
        let rows = statement.query([from, to.to_string(), ids])?;
        read_ledger(rows, false, &HashMap::new())
    }
}

/// Accounts as the JSON list `json_each` reads.
fn json_ids(accounts: &[AccountId]) -> Result<String, StoreError> {
    serde_json::to_string(&accounts.iter().map(ToString::to_string).collect::<Vec<_>>()).map_err(
        |error| StoreError::Corrupt {
            what: format!("accounts could not be listed: {error}"),
        },
    )
}

/// Transactions from rows of a transaction's id, date, closing mark, then a split's account,
/// quantity, value and state, then the transaction's currency and contact and, with `words`, its
/// number, description and notes and the split's memo. Each transaction's rows come together.
fn read_ledger(
    mut rows: rusqlite::Rows<'_>,
    words: bool,
    documents: &HashMap<String, u32>,
) -> Result<Vec<LedgerTransaction>, StoreError> {
    // Account ids are read as text on every row; each is parsed once.
    let mut accounts: HashMap<String, AccountId> = HashMap::new();
    let mut currencies: HashMap<String, CommodityId> = HashMap::new();
    let mut last_id = String::new();
    // Many transactions share a day: each day's date is read once.
    let mut last_date: Option<(String, Date)> = None;
    let mut found: Vec<LedgerTransaction> = Vec::new();
    while let Some(row) = rows.next()? {
        let id = row.get_ref(0)?.as_str().map_err(rusqlite::Error::from)?;
        if found.is_empty() || id != last_id {
            last_id.clear();
            last_id.push_str(id);
            let date_text = row.get_ref(1)?.as_str().map_err(rusqlite::Error::from)?;
            let post_date = match &last_date {
                Some((text, date)) if text == date_text => *date,
                _ => {
                    let date: Date = parse(date_text, "posting date")?;
                    last_date = Some((date_text.to_owned(), date));
                    date
                }
            };
            let currency_text = row.get_ref(7)?.as_str().map_err(rusqlite::Error::from)?;
            let currency = match currencies.get(currency_text) {
                Some(currency) => *currency,
                None => {
                    let parsed: CommodityId = parse(currency_text, "commodity id")?;
                    currencies.insert(currency_text.to_owned(), parsed);
                    parsed
                }
            };
            let text = |at: usize| -> Result<String, StoreError> {
                Ok(if words { row.get(at)? } else { String::new() })
            };
            let party: Option<String> = row.get(8)?;
            found.push(LedgerTransaction {
                id: parse(&last_id, "transaction id")?,
                post_date,
                currency,
                number: if words { row.get(9)? } else { None },
                description: text(10)?,
                notes: text(11)?,
                closing: row.get::<_, i64>(2)? == 1,
                documents: if documents.is_empty() {
                    0
                } else {
                    documents.get(&last_id).copied().unwrap_or_default()
                },
                party: party.map(|id| parse(&id, "contact id")).transpose()?,
                splits: Vec::new(),
            });
        }
        let account_text = row.get_ref(3)?.as_str().map_err(rusqlite::Error::from)?;
        let account = match accounts.get(account_text) {
            Some(account) => *account,
            None => {
                let parsed: AccountId = parse(account_text, "account id")?;
                accounts.insert(account_text.to_owned(), parsed);
                parsed
            }
        };
        let reconcile = row.get_ref(6)?.as_str().map_err(rusqlite::Error::from)?;
        let memo = if words { row.get(12)? } else { String::new() };
        let reconcile = read_state(reconcile)?;
        found
            .last_mut()
            .expect("a transaction was just pushed")
            .splits
            .push(LedgerSplit {
                account,
                quantity: row.get(4)?,
                value: row.get(5)?,
                memo,
                reconcile,
            });
    }
    Ok(found)
}

// ---------------------------------------------------------------------------------------
// Saved reports
// ---------------------------------------------------------------------------------------

/// A report kept by name. What it shows is the engine's to read: the store keeps its kind, the
/// edition its definition is written in, and the definition as JSON.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct SavedReportRow {
    pub id: SavedReportId,
    pub name: String,
    pub notes: String,
    pub kind: String,
    pub format: u32,
    pub definition: String,
}

const SAVED_REPORT_COLUMNS: &str = "id, name, notes, kind, format, definition";

fn read_saved_report(row: &Row<'_>) -> Result<SavedReportRow, StoreError> {
    let id: String = row.get(0)?;
    Ok(SavedReportRow {
        id: parse(&id, "report id")?,
        name: row.get(1)?,
        notes: row.get(2)?,
        kind: row.get(3)?,
        format: row.get(4)?,
        definition: row.get(5)?,
    })
}

impl Writer<'_> {
    pub fn insert_saved_report(&self, row: &SavedReportRow) -> Result<(), StoreError> {
        self.conn.execute(
            "INSERT INTO report (id, name, notes, kind, format, definition)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                row.id.to_string(),
                row.name,
                row.notes,
                row.kind,
                row.format,
                row.definition,
            ],
        )?;
        Ok(())
    }

    /// Changes a saved report's name, notes and definition. Its kind stays as it was saved.
    pub fn update_saved_report(&self, row: &SavedReportRow) -> Result<(), StoreError> {
        let updated = self.conn.execute(
            "UPDATE report SET name = ?2, notes = ?3, format = ?4, definition = ?5 WHERE id = ?1",
            params![
                row.id.to_string(),
                row.name,
                row.notes,
                row.format,
                row.definition,
            ],
        )?;
        if updated != 1 {
            return Err(StoreError::NotFound {
                what: "report",
                id: row.id.to_string(),
            });
        }
        Ok(())
    }

    pub fn delete_saved_report(&self, id: SavedReportId) -> Result<(), StoreError> {
        let id = id.to_string();
        let deleted = self
            .conn
            .execute("DELETE FROM report WHERE id = ?1", [&id])?;
        if deleted != 1 {
            return Err(StoreError::NotFound { what: "report", id });
        }
        Ok(())
    }
}

impl Queries<'_> {
    /// Every saved report, by name.
    pub fn saved_reports(&self) -> Result<Vec<SavedReportRow>, StoreError> {
        let sql =
            format!("SELECT {SAVED_REPORT_COLUMNS} FROM report ORDER BY name COLLATE NOCASE, id");
        let mut statement = self.conn.prepare(&sql)?;
        let mut rows = statement.query([])?;
        let mut found = Vec::new();
        while let Some(row) = rows.next()? {
            found.push(read_saved_report(row)?);
        }
        Ok(found)
    }

    pub fn saved_report(&self, id: SavedReportId) -> Result<Option<SavedReportRow>, StoreError> {
        let sql = format!("SELECT {SAVED_REPORT_COLUMNS} FROM report WHERE id = ?1");
        self.conn
            .query_row(&sql, [id.to_string()], |row| Ok(read_saved_report(row)))
            .optional()?
            .transpose()
    }
}
