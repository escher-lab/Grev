//! Reading a book.

use std::str::FromStr;

use books_domain::{
    Account, AccountFacts, AccountId, Amount, BookId, ChangeSetId, Commodity, CommodityId, Scale,
};
use jiff::Timestamp;
use rusqlite::{Connection, OptionalExtension, Row};

use crate::changes::{ChangeOp, ChangeRecord, ChangeSetRecord, StoredChangeSet};
use crate::error::StoreError;

/// The book's own record.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct BookRow {
    pub id: BookId,
    pub name: String,
    pub base_currency: CommodityId,
    pub created_at: Timestamp,
}

/// An account with its place among its siblings and its own balance.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct AccountRow {
    pub account: Account,
    pub position: i64,
    /// The sum of the quantities posted to this account alone, in its own commodity, with
    /// debits positive. Sub-accounts are not included.
    pub balance: Amount,
}

/// A change set as the history shows it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct HistoryEntry {
    pub set: ChangeSetRecord,
    /// How many rows it altered.
    pub changes: i64,
    /// Whether a later change set has reversed it.
    pub reverted: bool,
}

/// Read-only questions about a book. Available on the store itself and, inside a write, on
/// the writer, where it sees the write's own uncommitted rows.
#[derive(Clone, Copy)]
pub struct Queries<'conn> {
    conn: &'conn Connection,
}

impl<'conn> Queries<'conn> {
    pub(crate) fn new(conn: &'conn Connection) -> Self {
        Self { conn }
    }

    pub fn book(&self) -> Result<Option<BookRow>, StoreError> {
        let stored = self
            .conn
            .query_row(
                "SELECT book_id, name, base_currency, created_at FROM book WHERE id = 1",
                [],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, String>(3)?,
                    ))
                },
            )
            .optional()?;
        let Some((id, name, base_currency, created_at)) = stored else {
            return Ok(None);
        };
        Ok(Some(BookRow {
            id: parse(&id, "book id")?,
            name,
            base_currency: parse(&base_currency, "base currency id")?,
            created_at: parse(&created_at, "book creation time")?,
        }))
    }

    pub fn commodities(&self) -> Result<Vec<Commodity>, StoreError> {
        self.commodities_where("1 = 1", [])
    }

    pub fn commodity(&self, id: CommodityId) -> Result<Option<Commodity>, StoreError> {
        Ok(self.commodities_where("id = ?1", [id.to_string()])?.pop())
    }

    /// Every commodity with this code, ignoring case. Usually one, but a currency and a
    /// security may share a code.
    pub fn commodities_by_code(&self, code: &str) -> Result<Vec<Commodity>, StoreError> {
        self.commodities_where("code = ?1 COLLATE NOCASE", [code])
    }

    fn commodities_where<P: rusqlite::Params>(
        &self,
        condition: &str,
        params: P,
    ) -> Result<Vec<Commodity>, StoreError> {
        let sql = format!(
            "SELECT id, kind, code, name, scale FROM commodity WHERE {condition} ORDER BY kind, code"
        );
        let mut statement = self.conn.prepare(&sql)?;
        let mut rows = statement.query(params)?;
        let mut commodities = Vec::new();
        while let Some(row) = rows.next()? {
            commodities.push(read_commodity(row)?);
        }
        Ok(commodities)
    }

    /// Every account with its own balance, ordered so that siblings come out in the
    /// order they should be shown.
    pub fn accounts(&self) -> Result<Vec<AccountRow>, StoreError> {
        let mut statement = self.conn.prepare(
            "SELECT a.id, a.parent_id, a.name, a.code, a.kind, a.commodity_id, a.placeholder,
                    a.hidden, a.position,
                    COALESCE((SELECT SUM(s.quantity) FROM split s WHERE s.account_id = a.id), 0)
               FROM account a
              ORDER BY a.position, a.name COLLATE NOCASE, a.id",
        )?;
        let mut rows = statement.query([])?;
        let mut accounts = Vec::new();
        while let Some(row) = rows.next()? {
            accounts.push(read_account(row)?);
        }
        Ok(accounts)
    }

    pub fn account_facts(&self, id: AccountId) -> Result<Option<AccountFacts>, StoreError> {
        let stored = self
            .conn
            .query_row(
                "SELECT commodity_id, placeholder FROM account WHERE id = ?1",
                [id.to_string()],
                |row| Ok((row.get::<_, String>(0)?, row.get::<_, bool>(1)?)),
            )
            .optional()?;
        match stored {
            None => Ok(None),
            Some((commodity, placeholder)) => Ok(Some(AccountFacts {
                commodity: parse(&commodity, "commodity id")?,
                placeholder,
            })),
        }
    }

    /// The position a new account should take to come last among its siblings.
    pub fn next_account_position(&self, parent: Option<AccountId>) -> Result<i64, StoreError> {
        let parent = parent.map(|id| id.to_string());
        let position = self.conn.query_row(
            "SELECT COALESCE(MAX(position), -1) + 1 FROM account WHERE parent_id IS ?1",
            [parent],
            |row| row.get(0),
        )?;
        Ok(position)
    }

    pub fn transaction_count(&self) -> Result<i64, StoreError> {
        Ok(self
            .conn
            .query_row("SELECT COUNT(*) FROM txn", [], |row| row.get(0))?)
    }

    // -----------------------------------------------------------------------------------
    // History
    // -----------------------------------------------------------------------------------

    pub fn change_set(&self, id: ChangeSetId) -> Result<Option<ChangeSetRecord>, StoreError> {
        let sql = format!(
            "SELECT {} FROM change_set WHERE id = ?1",
            StoredChangeSet::COLUMNS
        );
        self.conn
            .query_row(&sql, [id.to_string()], StoredChangeSet::from_row)
            .optional()?
            .map(StoredChangeSet::into_record)
            .transpose()
    }

    /// The rows a change set altered, in the order it altered them.
    pub fn changes_of(&self, id: ChangeSetId) -> Result<Vec<ChangeRecord>, StoreError> {
        self.changes_where("change_set_id = ?1", [id.to_string()])
    }

    /// Every recorded change after position `seq`, oldest first.
    pub fn changes_since(&self, seq: i64) -> Result<Vec<ChangeRecord>, StoreError> {
        self.changes_where("seq > ?1", [seq])
    }

    fn changes_where<P: rusqlite::Params>(
        &self,
        condition: &str,
        params: P,
    ) -> Result<Vec<ChangeRecord>, StoreError> {
        let sql = format!(
            "SELECT seq, tbl, row_id, op, before, after FROM change WHERE {condition} ORDER BY seq"
        );
        let mut statement = self.conn.prepare(&sql)?;
        let mut rows = statement.query(params)?;
        let mut changes = Vec::new();
        while let Some(row) = rows.next()? {
            changes.push(ChangeRecord {
                seq: row.get(0)?,
                table: row.get(1)?,
                row_id: row.get(2)?,
                op: ChangeOp::from_stored(&row.get::<_, String>(3)?)?,
                before: row.get(4)?,
                after: row.get(5)?,
            });
        }
        Ok(changes)
    }

    /// The most recent change sets, newest first.
    pub fn history(&self, limit: i64) -> Result<Vec<HistoryEntry>, StoreError> {
        let sql = format!(
            "SELECT {},
                    (SELECT COUNT(*) FROM change c WHERE c.change_set_id = s.id),
                    EXISTS (SELECT 1 FROM change_set r WHERE r.reverts = s.id)
               FROM change_set s
              ORDER BY s.seq DESC
              LIMIT ?1",
            StoredChangeSet::COLUMNS
        );
        let mut statement = self.conn.prepare(&sql)?;
        let mut rows = statement.query([limit])?;
        let mut entries = Vec::new();
        while let Some(row) = rows.next()? {
            let stored = StoredChangeSet::from_row(row)?;
            entries.push(HistoryEntry {
                set: stored.into_record()?,
                changes: row.get(12)?,
                reverted: row.get(13)?,
            });
        }
        Ok(entries)
    }

    /// The change set that Undo would reverse: the latest action, or redone action, that
    /// is still in effect.
    pub fn undo_target(&self) -> Result<Option<ChangeSetRecord>, StoreError> {
        self.one_change_set(
            "s.kind IN ('do', 'redo')
             AND NOT EXISTS (SELECT 1 FROM change_set r WHERE r.reverts = s.id)",
        )
    }

    /// The undo that Redo would reverse: the latest undo still in effect, provided no new
    /// action has been taken since. A new action is what empties the redo stack.
    pub fn redo_target(&self) -> Result<Option<ChangeSetRecord>, StoreError> {
        self.one_change_set(
            "s.kind = 'undo'
             AND NOT EXISTS (SELECT 1 FROM change_set r WHERE r.reverts = s.id)
             AND NOT EXISTS (SELECT 1 FROM change_set d WHERE d.kind = 'do' AND d.seq > s.seq)",
        )
    }

    fn one_change_set(&self, condition: &str) -> Result<Option<ChangeSetRecord>, StoreError> {
        let sql = format!(
            "SELECT {} FROM change_set s WHERE {condition} ORDER BY s.seq DESC LIMIT 1",
            StoredChangeSet::COLUMNS
        );
        self.conn
            .query_row(&sql, [], StoredChangeSet::from_row)
            .optional()?
            .map(StoredChangeSet::into_record)
            .transpose()
    }
}

fn read_commodity(row: &Row<'_>) -> Result<Commodity, StoreError> {
    let id: String = row.get(0)?;
    let kind: String = row.get(1)?;
    let scale: u8 = row.get(4)?;
    Ok(Commodity {
        id: parse(&id, "commodity id")?,
        kind: kind.parse().map_err(StoreError::corrupt)?,
        code: row.get(2)?,
        name: row.get(3)?,
        scale: Scale::new(scale).map_err(StoreError::corrupt)?,
    })
}

fn read_account(row: &Row<'_>) -> Result<AccountRow, StoreError> {
    let id: String = row.get(0)?;
    let parent: Option<String> = row.get(1)?;
    let kind: String = row.get(4)?;
    let commodity: String = row.get(5)?;
    Ok(AccountRow {
        account: Account {
            id: parse(&id, "account id")?,
            parent: parent
                .as_deref()
                .map(|text| parse(text, "parent account id"))
                .transpose()?,
            name: row.get(2)?,
            code: row.get(3)?,
            kind: kind.parse().map_err(StoreError::corrupt)?,
            commodity: parse(&commodity, "commodity id")?,
            placeholder: row.get(6)?,
            hidden: row.get(7)?,
        },
        position: row.get(8)?,
        balance: Amount::from_minor(row.get(9)?),
    })
}

fn parse<T: FromStr>(text: &str, what: &str) -> Result<T, StoreError> {
    text.parse()
        .map_err(|_| StoreError::corrupt(format!("`{text}` is not a valid {what}")))
}
