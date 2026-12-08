//! Reading a book.

use std::collections::HashMap;
use std::str::FromStr;

use books_domain::{
    Account, AccountFacts, AccountId, Amount, BookId, ChangeSetId, Commodity, CommodityId, Date,
    Listing, PartyId, ReconcileState, Scale, Split, Transaction, TransactionId, YearStart,
};
use jiff::Timestamp;
use rusqlite::{Connection, OptionalExtension, Row, params};

use crate::changes::{ChangeOp, ChangeRecord, ChangeSetRecord, StoredChangeSet};
use crate::error::StoreError;

/// The book's own record.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct BookRow {
    pub id: BookId,
    pub name: String,
    /// The month and day its financial year starts on.
    pub year_start: YearStart,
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

/// A transaction as stored, with when it was first entered.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct StoredTransaction {
    pub transaction: Transaction,
    pub entered_at: Timestamp,
    /// Whether it is a closing entry: a year-end transaction that moves income and expense
    /// balances into equity.
    pub closing: bool,
}

/// One transaction as an account's register shows it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct RegisterEntry {
    pub transaction: TransactionId,
    pub post_date: Date,
    /// When the transaction was first entered, exactly as stored. Among transactions
    /// posted on the same day, the register lists them in this order.
    pub entered_at: String,
    pub number: Option<String>,
    pub description: String,
    pub notes: String,
    pub currency: CommodityId,
    /// What the transaction did to this account, in the account's own commodity, debits
    /// positive. The sum of the account's splits, in the rare case it has more than one.
    pub quantity: Amount,
    /// The same, in the transaction's currency.
    pub value: Amount,
    /// The least reconciled of this account's splits.
    pub state: ReconcileState,
    /// The memos of this account's splits.
    pub memo: String,
    /// The transaction's splits in other accounts, in their order.
    pub others: Vec<OtherSplit>,
    /// How many documents are linked to the transaction.
    pub documents: u32,
    /// Whether the transaction is a closing entry.
    pub closing: bool,
    /// Who the transaction is with, where it is with a contact.
    pub party: Option<PartyId>,
}

/// A split of a register entry's transaction that posts to some other account.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct OtherSplit {
    pub account: AccountId,
    pub memo: String,
    pub value: Amount,
    pub quantity: Amount,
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

/// A change set, and the changes it made that concern one subject.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct SubjectChanges {
    pub set: ChangeSetRecord,
    pub changes: Vec<ChangeRecord>,
}

/// Read-only questions about a book. Available on the store itself and, inside a write, on
/// the writer, where it sees the write's own uncommitted rows.
#[derive(Clone, Copy)]
pub struct Queries<'conn> {
    pub(crate) conn: &'conn Connection,
}

impl<'conn> Queries<'conn> {
    pub(crate) fn new(conn: &'conn Connection) -> Self {
        Self { conn }
    }

    pub fn book(&self) -> Result<Option<BookRow>, StoreError> {
        let stored = self
            .conn
            .query_row(
                "SELECT book_id, name, base_currency, created_at, year_start FROM book WHERE id = 1",
                [],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, String>(3)?,
                        row.get::<_, String>(4)?,
                    ))
                },
            )
            .optional()?;
        let Some((id, name, base_currency, created_at, year_start)) = stored else {
            return Ok(None);
        };
        Ok(Some(BookRow {
            id: parse(&id, "book id")?,
            name,
            year_start: YearStart::parse(&year_start).map_err(|_| StoreError::Corrupt {
                what: format!("`{year_start}` is not the start of a financial year"),
            })?,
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
            "SELECT id, kind, code, name, scale, exchange, identifier, quote_symbol, quote_currency, fetch
               FROM commodity WHERE {condition} ORDER BY kind, code, exchange"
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
    /// order they should be shown. The balances are the ones the store keeps up to date,
    /// so this costs the same however many splits the book holds.
    pub fn accounts(&self) -> Result<Vec<AccountRow>, StoreError> {
        let mut statement = self.conn.prepare_cached(
            "SELECT a.id, a.parent_id, a.name, a.code, a.kind, a.commodity_id, a.placeholder,
                    a.hidden, a.position, COALESCE(b.quantity, 0), a.description, a.notes
               FROM account a
               LEFT JOIN account_balance b ON b.account_id = a.id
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
    // Transactions
    // -----------------------------------------------------------------------------------

    /// One transaction with all its splits, in their order.
    pub fn transaction(&self, id: TransactionId) -> Result<Option<StoredTransaction>, StoreError> {
        let id_text = id.to_string();
        let header = self
            .conn
            .prepare_cached(
                "SELECT post_date, currency_id, description, number, notes, entered_at, closing
                   FROM txn WHERE id = ?1",
            )?
            .query_row([&id_text], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, Option<String>>(3)?,
                    row.get::<_, String>(4)?,
                    row.get::<_, String>(5)?,
                    row.get::<_, i64>(6)?,
                ))
            })
            .optional()?;
        let Some((post_date, currency, description, number, notes, entered_at, closing)) = header
        else {
            return Ok(None);
        };

        let mut statement = self.conn.prepare_cached(
            "SELECT id, account_id, value, quantity, memo, action, reconcile
               FROM split WHERE txn_id = ?1 ORDER BY position",
        )?;
        let mut rows = statement.query([&id_text])?;
        let mut splits = Vec::new();
        while let Some(row) = rows.next()? {
            let split_id: String = row.get(0)?;
            let account: String = row.get(1)?;
            let reconcile: String = row.get(6)?;
            splits.push(Split {
                id: parse(&split_id, "split id")?,
                account: parse(&account, "account id")?,
                value: Amount::from_minor(row.get(2)?),
                quantity: Amount::from_minor(row.get(3)?),
                memo: row.get(4)?,
                action: row.get(5)?,
                reconcile: read_state(&reconcile)?,
            });
        }

        Ok(Some(StoredTransaction {
            transaction: Transaction {
                id,
                post_date: parse(&post_date, "posting date")?,
                currency: parse(&currency, "currency id")?,
                description,
                number,
                notes,
                splits,
            },
            entered_at: parse(&entered_at, "entry time")?,
            closing: closing == 1,
        }))
    }

    /// Every transaction that touches an account, as its register lists them: by posting
    /// date, then by when they were entered.
    pub fn register(&self, account: AccountId) -> Result<Vec<RegisterEntry>, StoreError> {
        self.register_entries(account, None)
    }

    /// One transaction as `account`'s register shows it, or `None` if it does not touch
    /// the account, or no longer exists.
    pub fn register_entry(
        &self,
        account: AccountId,
        transaction: TransactionId,
    ) -> Result<Option<RegisterEntry>, StoreError> {
        Ok(self.register_entries(account, Some(transaction))?.pop())
    }

    fn register_entries(
        &self,
        account: AccountId,
        only: Option<TransactionId>,
    ) -> Result<Vec<RegisterEntry>, StoreError> {
        let account_text = account.to_string();
        let only_text = only.map(|id| id.to_string());

        let mut others: HashMap<String, Vec<OtherSplit>> = HashMap::new();
        let mut statement = self.conn.prepare_cached(if only.is_some() {
            "SELECT txn_id, account_id, memo, value, quantity
               FROM split
              WHERE txn_id = ?2 AND +account_id <> ?1
              ORDER BY txn_id, position"
        } else {
            "SELECT txn_id, account_id, memo, value, quantity
               FROM split
              WHERE txn_id IN (SELECT txn_id FROM split WHERE account_id = ?1)
                AND account_id <> ?1
              ORDER BY txn_id, position"
        })?;
        let mut rows = match &only_text {
            Some(id) => statement.query(params![account_text, id])?,
            None => statement.query([&account_text])?,
        };
        while let Some(row) = rows.next()? {
            let txn: String = row.get(0)?;
            let other: String = row.get(1)?;
            others.entry(txn).or_default().push(OtherSplit {
                account: parse(&other, "account id")?,
                memo: row.get(2)?,
                value: Amount::from_minor(row.get(3)?),
                quantity: Amount::from_minor(row.get(4)?),
            });
        }

        // Links to documents are few beside transactions: they are all read, and counted.
        let mut documents = self.transaction_document_counts(only)?;

        // For one transaction, start from it and read only its own splits. Left to itself,
        // SQLite may instead walk every split in the account looking for it, which in a
        // busy account is a hundred thousand rows: `+` keeps it off that index.
        let mut statement = self.conn.prepare_cached(if only.is_some() {
            "SELECT t.id, t.post_date, t.number, t.description, t.notes, t.currency_id,
                    SUM(s.quantity), SUM(s.value),
                    MIN(CASE s.reconcile WHEN 'n' THEN 0 WHEN 'c' THEN 1 ELSE 2 END),
                    COALESCE(GROUP_CONCAT(NULLIF(s.memo, ''), ' · '), ''),
                    t.entered_at, t.closing, t.party_id
               FROM txn t
              CROSS JOIN split s
              WHERE t.id = ?2 AND s.txn_id = t.id AND +s.account_id = ?1
              GROUP BY t.id"
        } else {
            "SELECT t.id, t.post_date, t.number, t.description, t.notes, t.currency_id,
                    SUM(s.quantity), SUM(s.value),
                    MIN(CASE s.reconcile WHEN 'n' THEN 0 WHEN 'c' THEN 1 ELSE 2 END),
                    COALESCE(GROUP_CONCAT(NULLIF(s.memo, ''), ' · '), ''),
                    t.entered_at, t.closing, t.party_id
               FROM split s
               JOIN txn t ON t.id = s.txn_id
              WHERE s.account_id = ?1
              GROUP BY t.id
              ORDER BY t.post_date, t.entered_at, t.id"
        })?;
        let mut rows = match &only_text {
            Some(id) => statement.query(params![account_text, id])?,
            None => statement.query([&account_text])?,
        };
        let mut entries = Vec::new();
        while let Some(row) = rows.next()? {
            let txn: String = row.get(0)?;
            let post_date: String = row.get(1)?;
            let currency: String = row.get(5)?;
            let state = match row.get::<_, i64>(8)? {
                0 => ReconcileState::Unreconciled,
                1 => ReconcileState::Cleared,
                _ => ReconcileState::Reconciled,
            };
            entries.push(RegisterEntry {
                transaction: parse(&txn, "transaction id")?,
                post_date: parse(&post_date, "posting date")?,
                entered_at: row.get(10)?,
                number: row.get(2)?,
                description: row.get(3)?,
                notes: row.get(4)?,
                currency: parse(&currency, "currency id")?,
                quantity: Amount::from_minor(row.get(6)?),
                value: Amount::from_minor(row.get(7)?),
                state,
                memo: row.get(9)?,
                others: others.remove(&txn).unwrap_or_default(),
                documents: documents.remove(&txn).unwrap_or_default(),
                closing: row.get::<_, i64>(11)? == 1,
                party: row
                    .get::<_, Option<String>>(12)?
                    .map(|id| parse(&id, "contact id"))
                    .transpose()?,
            });
        }
        Ok(entries)
    }

    /// Every transaction that touches any of `accounts`, once for each of them it touches, as
    /// that account's own register shows it: by posting date, then by when they were entered.
    /// With `only`, just that transaction's entries.
    pub fn register_set(
        &self,
        accounts: &[AccountId],
        only: Option<TransactionId>,
    ) -> Result<Vec<(AccountId, RegisterEntry)>, StoreError> {
        let set =
            serde_json::to_string(&accounts.iter().map(ToString::to_string).collect::<Vec<_>>())
                .map_err(|error| StoreError::Corrupt {
                    what: format!("accounts could not be listed: {error}"),
                })?;
        let only_text = only.map(|id| id.to_string());

        // Every split of the transactions involved: each entry's other splits are those in
        // any other account, as its own register would have them.
        let mut splits: HashMap<String, Vec<(AccountId, OtherSplit)>> = HashMap::new();
        let mut statement = self.conn.prepare_cached(if only.is_some() {
            "SELECT txn_id, account_id, memo, value, quantity
               FROM split
              WHERE txn_id = ?2
              ORDER BY txn_id, position"
        } else {
            "SELECT txn_id, account_id, memo, value, quantity
               FROM split
              WHERE txn_id IN (SELECT txn_id FROM split
                                WHERE account_id IN (SELECT value FROM json_each(?1)))
              ORDER BY txn_id, position"
        })?;
        let mut rows = match &only_text {
            Some(id) => statement.query(params![set, id])?,
            None => statement.query([&set])?,
        };
        while let Some(row) = rows.next()? {
            let txn: String = row.get(0)?;
            let account: AccountId = parse(&row.get::<_, String>(1)?, "account id")?;
            splits.entry(txn).or_default().push((
                account,
                OtherSplit {
                    account,
                    memo: row.get(2)?,
                    value: Amount::from_minor(row.get(3)?),
                    quantity: Amount::from_minor(row.get(4)?),
                },
            ));
        }

        let documents = self.transaction_document_counts(only)?;
        let mut statement = self.conn.prepare_cached(if only.is_some() {
            "SELECT t.id, t.post_date, t.number, t.description, t.notes, t.currency_id,
                    SUM(s.quantity), SUM(s.value),
                    MIN(CASE s.reconcile WHEN 'n' THEN 0 WHEN 'c' THEN 1 ELSE 2 END),
                    COALESCE(GROUP_CONCAT(NULLIF(s.memo, ''), ' · '), ''),
                    t.entered_at, s.account_id, t.closing, t.party_id
               FROM txn t
              CROSS JOIN split s
              WHERE t.id = ?2 AND s.txn_id = t.id
                AND +s.account_id IN (SELECT value FROM json_each(?1))
              GROUP BY t.id, s.account_id"
        } else {
            "SELECT t.id, t.post_date, t.number, t.description, t.notes, t.currency_id,
                    SUM(s.quantity), SUM(s.value),
                    MIN(CASE s.reconcile WHEN 'n' THEN 0 WHEN 'c' THEN 1 ELSE 2 END),
                    COALESCE(GROUP_CONCAT(NULLIF(s.memo, ''), ' · '), ''),
                    t.entered_at, s.account_id, t.closing, t.party_id
               FROM split s
               JOIN txn t ON t.id = s.txn_id
              WHERE s.account_id IN (SELECT value FROM json_each(?1))
              GROUP BY t.id, s.account_id
              ORDER BY t.post_date, t.entered_at, t.id"
        })?;
        let mut rows = match &only_text {
            Some(id) => statement.query(params![set, id])?,
            None => statement.query([&set])?,
        };
        let mut entries = Vec::new();
        while let Some(row) = rows.next()? {
            let txn: String = row.get(0)?;
            let post_date: String = row.get(1)?;
            let currency: String = row.get(5)?;
            let account: AccountId = parse(&row.get::<_, String>(11)?, "account id")?;
            let state = match row.get::<_, i64>(8)? {
                0 => ReconcileState::Unreconciled,
                1 => ReconcileState::Cleared,
                _ => ReconcileState::Reconciled,
            };
            let others = splits
                .get(&txn)
                .map(|all| {
                    all.iter()
                        .filter(|(holder, _)| *holder != account)
                        .map(|(_, split)| split.clone())
                        .collect()
                })
                .unwrap_or_default();
            entries.push((
                account,
                RegisterEntry {
                    transaction: parse(&txn, "transaction id")?,
                    post_date: parse(&post_date, "posting date")?,
                    entered_at: row.get(10)?,
                    number: row.get(2)?,
                    description: row.get(3)?,
                    notes: row.get(4)?,
                    currency: parse(&currency, "currency id")?,
                    quantity: Amount::from_minor(row.get(6)?),
                    value: Amount::from_minor(row.get(7)?),
                    state,
                    memo: row.get(9)?,
                    others,
                    documents: documents.get(&txn).copied().unwrap_or_default(),
                    closing: row.get::<_, i64>(12)? == 1,
                    party: row
                        .get::<_, Option<String>>(13)?
                        .map(|id| parse(&id, "contact id"))
                        .transpose()?,
                },
            ));
        }
        Ok(entries)
    }

    /// Transactions whose description starts with `prefix`, ignoring case: for each
    /// distinct description, the most recently posted. In order of description.
    ///
    /// With `account`, only transactions that touch that account count.
    pub fn latest_by_description(
        &self,
        prefix: &str,
        account: Option<AccountId>,
        limit: u32,
    ) -> Result<Vec<TransactionId>, StoreError> {
        if prefix.is_empty() {
            return Ok(Vec::new());
        }
        let pattern = format!("{}%", escape_like(prefix));
        // Every description that starts with the prefix sorts between the prefix and the
        // prefix followed by the last character there is. Saying so lets SQLite read just
        // that stretch of the description index, not every transaction in the book.
        let upper = format!("{prefix}\u{10FFFF}");
        // A transaction is checked against its own splits only. Left to itself, SQLite may
        // instead walk every split in the account for each one: `+` keeps it off that
        // index.
        let touches = if account.is_some() {
            "AND EXISTS (SELECT 1 FROM split s WHERE s.txn_id = x.id AND +s.account_id = ?5)"
        } else {
            ""
        };
        // First the distinct descriptions, from the index alone; then, for each, the
        // latest transaction, which the index holds last among those with that
        // description. A description none of whose transactions touch the account gives
        // nothing, so a few more are read than asked for.
        let sql = format!(
            "SELECT (SELECT x.id FROM txn x
                      WHERE x.description = d.description COLLATE NOCASE {touches}
                      ORDER BY x.post_date DESC, x.entered_at DESC, x.id DESC
                      LIMIT 1)
               FROM (SELECT DISTINCT t.description COLLATE NOCASE AS description
                       FROM txn t
                      WHERE t.description >= ?1 COLLATE NOCASE
                        AND t.description < ?2 COLLATE NOCASE
                        AND t.description LIKE ?3 ESCAPE '\\'
                        AND t.description <> ''
                      ORDER BY 1
                      LIMIT ?4) d
              ORDER BY d.description COLLATE NOCASE"
        );
        let read = i64::from(limit).saturating_mul(3);
        let mut statement = self.conn.prepare_cached(&sql)?;
        let ids: Vec<Option<String>> = match account {
            Some(account) => statement
                .query_map(
                    params![prefix, upper, pattern, read, account.to_string()],
                    |row| row.get(0),
                )?
                .collect::<Result<_, _>>()?,
            None => statement
                .query_map(params![prefix, upper, pattern, read], |row| row.get(0))?
                .collect::<Result<_, _>>()?,
        };
        ids.iter()
            .flatten()
            .take(limit as usize)
            .map(|id| parse(id, "transaction id"))
            .collect()
    }

    // -----------------------------------------------------------------------------------
    // History
    // -----------------------------------------------------------------------------------

    /// The position of the latest change set, or 0 for a book with none. It changes
    /// whenever the book does, so it tells a cache whether it is still current.
    pub fn latest_change(&self) -> Result<i64, StoreError> {
        Ok(self
            .conn
            .query_row("SELECT COALESCE(MAX(seq), 0) FROM change_set", [], |row| {
                row.get(0)
            })?)
    }

    /// What the change sets after position `seq` were about, each once: `txn:<id>` for a
    /// transaction, `account:<id>` for an account, and so on. `None` when there are more
    /// than `limit`: so much has changed that anything worked out before is better begun
    /// again.
    pub fn subjects_since(&self, seq: i64, limit: u32) -> Result<Option<Vec<String>>, StoreError> {
        // The recent change sets are few and their changes are found through them. CROSS
        // JOIN keeps that order: SQLite would otherwise read every change ever recorded.
        let mut statement = self.conn.prepare_cached(
            "SELECT DISTINCT c.subject
               FROM change_set s
              CROSS JOIN change c
              WHERE s.seq > ?1 AND c.change_set_seq = s.seq
              LIMIT ?2",
        )?;
        let subjects = statement
            .query_map(params![seq, i64::from(limit) + 1], |row| {
                row.get::<_, String>(0)
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok((subjects.len() <= limit as usize).then_some(subjects))
    }

    pub fn change_set(&self, id: ChangeSetId) -> Result<Option<ChangeSetRecord>, StoreError> {
        self.change_set_where("id = ?1", [id.to_string()])
    }

    /// The change set at a position in the history.
    fn change_set_at(&self, seq: i64) -> Result<Option<ChangeSetRecord>, StoreError> {
        self.change_set_where("seq = ?1", [seq])
    }

    fn change_set_where<P: rusqlite::Params>(
        &self,
        condition: &str,
        params: P,
    ) -> Result<Option<ChangeSetRecord>, StoreError> {
        let sql = format!(
            "SELECT {} FROM change_set WHERE {condition}",
            StoredChangeSet::COLUMNS
        );
        self.conn
            .query_row(&sql, params, StoredChangeSet::from_row)
            .optional()?
            .map(StoredChangeSet::into_record)
            .transpose()
    }

    /// The rows a change set altered, in the order it altered them.
    pub fn changes_of(&self, id: ChangeSetId) -> Result<Vec<ChangeRecord>, StoreError> {
        self.changes_where(
            "change_set_seq = (SELECT seq FROM change_set WHERE id = ?1)",
            [id.to_string()],
        )
    }

    /// The rows altered by the change set at position `seq`, in the order it altered them.
    pub(crate) fn changes_in_set(&self, seq: i64) -> Result<Vec<ChangeRecord>, StoreError> {
        self.changes_where("change_set_seq = ?1", [seq])
    }

    /// Every recorded change after position `seq`, oldest first.
    pub fn changes_since(&self, seq: i64) -> Result<Vec<ChangeRecord>, StoreError> {
        self.changes_where("seq > ?1", [seq])
    }

    /// Everything ever recorded about a transaction, its splits and its links to documents,
    /// oldest first, grouped by the change set that did it.
    pub fn transaction_history(
        &self,
        id: TransactionId,
    ) -> Result<Vec<SubjectChanges>, StoreError> {
        self.subject_history(&format!("txn:{id}"))
    }

    /// Everything ever recorded about one subject, such as `document:<id>`, oldest first,
    /// grouped by the change set that did it.
    pub fn subject_history(&self, subject: &str) -> Result<Vec<SubjectChanges>, StoreError> {
        let mut statement = self.conn.prepare(
            "SELECT change_set_seq, seq, tbl, row_id, op, before, after
               FROM change WHERE subject = ?1 ORDER BY seq",
        )?;
        let mut rows = statement.query([subject])?;
        let mut grouped: Vec<(i64, Vec<ChangeRecord>)> = Vec::new();
        while let Some(row) = rows.next()? {
            let set: i64 = row.get(0)?;
            let change = ChangeRecord {
                seq: row.get(1)?,
                table: row.get(2)?,
                row_id: row.get(3)?,
                op: ChangeOp::from_stored(&row.get::<_, String>(4)?)?,
                before: row.get(5)?,
                after: row.get(6)?,
            };
            match grouped.last_mut() {
                Some((last, changes)) if *last == set => changes.push(change),
                _ => grouped.push((set, vec![change])),
            }
        }
        grouped
            .into_iter()
            .map(|(seq, changes)| {
                let set = self.change_set_at(seq)?.ok_or_else(|| {
                    StoreError::corrupt(format!("change set {seq} is missing from the history"))
                })?;
                Ok(SubjectChanges { set, changes })
            })
            .collect()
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
                    (SELECT COUNT(*) FROM change c WHERE c.change_set_seq = s.seq),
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
        exchange: row.get(5)?,
        listing: Listing {
            identifier: row.get(6)?,
            quote_symbol: row.get(7)?,
            quote_currency: row.get(8)?,
            fetch: row.get(9)?,
        },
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
            description: row.get(10)?,
            notes: row.get(11)?,
        },
        position: row.get(8)?,
        balance: Amount::from_minor(row.get(9)?),
    })
}

pub(crate) fn read_state(text: &str) -> Result<ReconcileState, StoreError> {
    ReconcileState::from_stored(text)
        .ok_or_else(|| StoreError::corrupt(format!("`{text}` is not a reconcile state")))
}

/// Makes text safe to use as the literal start of a LIKE pattern.
fn escape_like(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for c in text.chars() {
        if matches!(c, '%' | '_' | '\\') {
            escaped.push('\\');
        }
        escaped.push(c);
    }
    escaped
}

pub(crate) fn parse<T: FromStr>(text: &str, what: &str) -> Result<T, StoreError> {
    text.parse()
        .map_err(|_| StoreError::corrupt(format!("`{text}` is not a valid {what}")))
}

#[cfg(test)]
mod tests {
    use super::escape_like;

    #[test]
    fn like_wildcards_in_typed_text_are_taken_literally() {
        assert_eq!(escape_like("50% off_now"), "50\\% off\\_now");
        assert_eq!(escape_like("a\\b"), "a\\\\b");
        assert_eq!(escape_like("Groceries"), "Groceries");
    }
}
