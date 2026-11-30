//! Trades, the lots chosen for sales, and how each account's cost is worked out.
//!
//! The store keeps what a person said: what kind of event a transaction was, which lots a sale
//! took from, how an account's cost is worked out. The lots themselves, and the gains, are
//! worked out by the engine from these and the transactions.

use std::collections::HashMap;

use books_domain::{AccountId, CommodityId, Date, LotChoiceId, SplitId, TransactionId};
use rusqlite::{OptionalExtension, Row, params};

use crate::error::StoreError;
use crate::queries::{Queries, parse};
use crate::store::Writer;

/// What kind of event a transaction was, as the engine named it, with what it was entered
/// with, as JSON.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct TradeRow {
    /// The transaction's own id.
    pub id: TransactionId,
    pub kind: String,
    pub details: String,
}

/// How much of one lot a sale takes, where the lots were chosen.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct LotChoiceRow {
    pub id: LotChoiceId,
    /// The sale's transaction.
    pub txn: TransactionId,
    /// The sale's split of shares.
    pub split: SplitId,
    /// The split that bought the lot.
    pub lot_split: SplitId,
    /// In the security's smallest units.
    pub quantity: i64,
}

/// How an account's cost is worked out, whether it is taxed, and what it is for.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct AccountInvesting {
    /// `fifo`, `lifo`, `average` or `chosen`; `None` takes the book's.
    pub cost_basis: Option<String>,
    /// `taxable`, `deferred` or `exempt`.
    pub tax: String,
    /// `''`, or `gains` for an income account realized gains are posted to.
    pub role: String,
}

/// The book's own way of working out cost, and the tax rules it follows.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct BookInvesting {
    pub cost_basis: String,
    /// `''` for none, or `us`.
    pub tax_rules: String,
}

/// A transaction that moves a security, or touches an account holding one, with every split it
/// has: the lots need to see the money and income on the other side.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct HistoryTransaction {
    pub id: TransactionId,
    pub date: Date,
    /// When it was entered, as an RFC 3339 moment: the order of a day's transactions.
    pub entered_at: String,
    pub currency: CommodityId,
    pub splits: Vec<HistorySplit>,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct HistorySplit {
    pub id: SplitId,
    pub account: AccountId,
    pub value: i64,
    pub quantity: i64,
}

fn read_lot_choice(row: &Row<'_>) -> Result<LotChoiceRow, StoreError> {
    let id: String = row.get(0)?;
    let txn: String = row.get(1)?;
    let split: String = row.get(2)?;
    let lot_split: String = row.get(3)?;
    Ok(LotChoiceRow {
        id: parse(&id, "lot choice id")?,
        txn: parse(&txn, "transaction id")?,
        split: parse(&split, "split id")?,
        lot_split: parse(&lot_split, "split id")?,
        quantity: row.get(4)?,
    })
}

const LOT_CHOICE_COLUMNS: &str = "id, txn_id, split_id, lot_split_id, quantity";

impl Writer<'_> {
    /// Marks a transaction as a trade of a kind, or changes the mark it has.
    pub fn put_trade(&self, row: &TradeRow) -> Result<(), StoreError> {
        self.conn
            .prepare_cached(
                "INSERT INTO trade (id, kind, details) VALUES (?1, ?2, ?3)
                     ON CONFLICT (id) DO UPDATE SET kind = excluded.kind, details = excluded.details",
            )?
            .execute(params![row.id.to_string(), row.kind, row.details])?;
        Ok(())
    }

    /// Takes a transaction's mark off it, if it has one.
    pub fn delete_trade(&self, id: TransactionId) -> Result<(), StoreError> {
        self.conn
            .prepare_cached("DELETE FROM trade WHERE id = ?1")?
            .execute([id.to_string()])?;
        Ok(())
    }

    pub fn insert_lot_choice(&self, row: &LotChoiceRow) -> Result<(), StoreError> {
        self.conn
            .prepare_cached(
                "INSERT INTO lot_choice (id, txn_id, split_id, lot_split_id, quantity)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
            )?
            .execute(params![
                row.id.to_string(),
                row.txn.to_string(),
                row.split.to_string(),
                row.lot_split.to_string(),
                row.quantity,
            ])?;
        Ok(())
    }

    /// Forgets the lots a sale chose.
    pub fn delete_lot_choices_of(&self, txn: TransactionId) -> Result<(), StoreError> {
        self.conn
            .prepare_cached("DELETE FROM lot_choice WHERE txn_id = ?1")?
            .execute([txn.to_string()])?;
        Ok(())
    }

    /// Forgets every choice that names a split, as the sale or as the lot. Done before the split
    /// goes, so that undo puts the split back before naming it again.
    pub(crate) fn unlink_lot_choices_of_split(&self, split: &str) -> Result<(), StoreError> {
        self.conn
            .prepare_cached("DELETE FROM lot_choice WHERE split_id = ?1 OR lot_split_id = ?1")?
            .execute([split])?;
        Ok(())
    }

    /// Forgets a transaction's mark, the lots it chose, and every choice that names one of its
    /// splits as a lot. Done before the transaction goes.
    pub(crate) fn unlink_trade_of(&self, txn: &str) -> Result<(), StoreError> {
        self.conn
            .prepare_cached(
                "DELETE FROM lot_choice
                  WHERE txn_id = ?1
                     OR lot_split_id IN (SELECT id FROM split WHERE txn_id = ?1)",
            )?
            .execute([txn])?;
        self.conn
            .prepare_cached("DELETE FROM trade WHERE id = ?1")?
            .execute([txn])?;
        Ok(())
    }

    /// Sets how an account's cost is worked out, whether it is taxed, and what it is for.
    pub fn set_account_investing(
        &self,
        account: AccountId,
        investing: &AccountInvesting,
    ) -> Result<(), StoreError> {
        let updated = self
            .conn
            .prepare_cached(
                "UPDATE account SET cost_basis = ?2, tax = ?3, role = ?4 WHERE id = ?1",
            )?
            .execute(params![
                account.to_string(),
                investing.cost_basis,
                investing.tax,
                investing.role,
            ])?;
        if updated != 1 {
            return Err(StoreError::NotFound {
                what: "account",
                id: account.to_string(),
            });
        }
        Ok(())
    }

    pub fn set_book_investing(&self, investing: &BookInvesting) -> Result<(), StoreError> {
        self.conn.execute(
            "UPDATE book SET cost_basis = ?1, tax_rules = ?2 WHERE id = 1",
            params![investing.cost_basis, investing.tax_rules],
        )?;
        Ok(())
    }
}

impl Queries<'_> {
    pub fn trade(&self, id: TransactionId) -> Result<Option<TradeRow>, StoreError> {
        Ok(self
            .conn
            .prepare_cached("SELECT kind, details FROM trade WHERE id = ?1")?
            .query_row([id.to_string()], |row| {
                Ok(TradeRow {
                    id,
                    kind: row.get(0)?,
                    details: row.get(1)?,
                })
            })
            .optional()?)
    }

    /// Every trade's mark, by its transaction.
    pub fn trades(&self) -> Result<HashMap<TransactionId, TradeRow>, StoreError> {
        let mut statement = self
            .conn
            .prepare_cached("SELECT id, kind, details FROM trade")?;
        let mut rows = statement.query([])?;
        let mut found = HashMap::new();
        while let Some(row) = rows.next()? {
            let id: String = row.get(0)?;
            let id: TransactionId = parse(&id, "transaction id")?;
            found.insert(
                id,
                TradeRow {
                    id,
                    kind: row.get(1)?,
                    details: row.get(2)?,
                },
            );
        }
        Ok(found)
    }

    /// The marks of every trade of one kind.
    pub fn trades_of_kind(&self, kind: &str) -> Result<Vec<TradeRow>, StoreError> {
        let mut statement = self
            .conn
            .prepare_cached("SELECT id, details FROM trade WHERE kind = ?1 ORDER BY id")?;
        let mut rows = statement.query([kind])?;
        let mut found = Vec::new();
        while let Some(row) = rows.next()? {
            let id: String = row.get(0)?;
            found.push(TradeRow {
                id: parse(&id, "transaction id")?,
                kind: kind.to_owned(),
                details: row.get(1)?,
            });
        }
        Ok(found)
    }

    /// Every mark that tells the lots more than a transaction's shape: an opening position's
    /// date, a split's ratio, a merger, a spin-off, and a gain GnuCash posted on its own.
    pub fn marks_for_lots(&self) -> Result<Vec<TradeRow>, StoreError> {
        let mut statement = self.conn.prepare_cached(
            "SELECT id, kind, details FROM trade
              WHERE kind IN ('opening', 'split', 'merger', 'spin_off', 'gain') ORDER BY id",
        )?;
        let mut rows = statement.query([])?;
        let mut found = Vec::new();
        while let Some(row) = rows.next()? {
            let id: String = row.get(0)?;
            found.push(TradeRow {
                id: parse(&id, "transaction id")?,
                kind: row.get(1)?,
                details: row.get(2)?,
            });
        }
        Ok(found)
    }

    /// The fees each trade entered here gave, by its transaction, as decimal text in its
    /// currency.
    pub fn trade_fees(&self) -> Result<Vec<(TransactionId, String)>, StoreError> {
        let mut statement = self.conn.prepare_cached(
            "SELECT id, json_extract(details, '$.fees') FROM trade
              WHERE json_extract(details, '$.fees') IS NOT NULL ORDER BY id",
        )?;
        let mut rows = statement.query([])?;
        let mut found = Vec::new();
        while let Some(row) = rows.next()? {
            let id: String = row.get(0)?;
            found.push((parse(&id, "transaction id")?, row.get(1)?));
        }
        Ok(found)
    }

    /// Every lot chosen for every sale.
    pub fn lot_choices(&self) -> Result<Vec<LotChoiceRow>, StoreError> {
        let sql = format!("SELECT {LOT_CHOICE_COLUMNS} FROM lot_choice ORDER BY txn_id, id");
        let mut statement = self.conn.prepare_cached(&sql)?;
        let mut rows = statement.query([])?;
        let mut found = Vec::new();
        while let Some(row) = rows.next()? {
            found.push(read_lot_choice(row)?);
        }
        Ok(found)
    }

    /// The lots one sale chose.
    pub fn lot_choices_of(&self, txn: TransactionId) -> Result<Vec<LotChoiceRow>, StoreError> {
        let sql =
            format!("SELECT {LOT_CHOICE_COLUMNS} FROM lot_choice WHERE txn_id = ?1 ORDER BY id");
        let mut statement = self.conn.prepare_cached(&sql)?;
        let mut rows = statement.query([txn.to_string()])?;
        let mut found = Vec::new();
        while let Some(row) = rows.next()? {
            found.push(read_lot_choice(row)?);
        }
        Ok(found)
    }

    /// How each account's cost is worked out, whether it is taxed and what it is for, for every
    /// account that says anything but the defaults.
    pub fn accounts_investing(&self) -> Result<HashMap<AccountId, AccountInvesting>, StoreError> {
        let mut statement = self.conn.prepare_cached(
            "SELECT id, cost_basis, tax, role FROM account
              WHERE cost_basis IS NOT NULL OR tax <> 'taxable' OR role <> ''",
        )?;
        let mut rows = statement.query([])?;
        let mut found = HashMap::new();
        while let Some(row) = rows.next()? {
            let id: String = row.get(0)?;
            found.insert(
                parse(&id, "account id")?,
                AccountInvesting {
                    cost_basis: row.get(1)?,
                    tax: row.get(2)?,
                    role: row.get(3)?,
                },
            );
        }
        Ok(found)
    }

    pub fn book_investing(&self) -> Result<BookInvesting, StoreError> {
        Ok(self.conn.query_row(
            "SELECT cost_basis, tax_rules FROM book WHERE id = 1",
            [],
            |row| {
                Ok(BookInvesting {
                    cost_basis: row.get(0)?,
                    tax_rules: row.get(1)?,
                })
            },
        )?)
    }

    /// Every transaction with a split in an account that holds something other than a currency,
    /// or only those that touch the commodities named, with all its splits, in the order they
    /// happened: by date, then as entered. Naming none means every such commodity.
    pub fn investment_history(
        &self,
        commodities: &[CommodityId],
    ) -> Result<Vec<HistoryTransaction>, StoreError> {
        let mut statement = self.conn.prepare_cached(
            "WITH held AS (
                 SELECT a.id FROM account a JOIN commodity c ON c.id = a.commodity_id
                  WHERE c.kind <> 'currency'
                    AND (?1 IS NULL OR c.id IN (SELECT value FROM json_each(?1)))),
                  touched AS (
                 SELECT DISTINCT s.txn_id AS id FROM split s
                  WHERE s.account_id IN (SELECT id FROM held))
             SELECT t.id, t.post_date, t.entered_at, t.currency_id,
                    s.id, s.account_id, s.value, s.quantity
               FROM touched
               JOIN txn t ON t.id = touched.id
               JOIN split s ON s.txn_id = t.id
              ORDER BY t.post_date, t.entered_at, t.id, s.position",
        )?;
        let rows = statement.query([json_ids(commodities)])?;
        history_of(rows)
    }

    /// Of the transactions named, those with a split in an account that holds something other
    /// than a currency, with all their splits, in the order they happened.
    pub fn investment_history_of(
        &self,
        transactions: &[TransactionId],
    ) -> Result<Vec<HistoryTransaction>, StoreError> {
        if transactions.is_empty() {
            return Ok(Vec::new());
        }
        let mut statement = self.conn.prepare_cached(
            "WITH held AS (
                 SELECT a.id FROM account a JOIN commodity c ON c.id = a.commodity_id
                  WHERE c.kind <> 'currency'),
                  touched AS (
                 SELECT DISTINCT s.txn_id AS id FROM split s
                  WHERE s.txn_id IN (SELECT value FROM json_each(?1))
                    AND s.account_id IN (SELECT id FROM held))
             SELECT t.id, t.post_date, t.entered_at, t.currency_id,
                    s.id, s.account_id, s.value, s.quantity
               FROM touched
               JOIN txn t ON t.id = touched.id
               JOIN split s ON s.txn_id = t.id
              ORDER BY t.post_date, t.entered_at, t.id, s.position",
        )?;
        let rows = statement.query([json_ids(transactions)])?;
        history_of(rows)
    }
}

/// Ids as a JSON array, which SQLite reads as rows; `None` for none.
fn json_ids<T: std::fmt::Display>(ids: &[T]) -> Option<String> {
    (!ids.is_empty()).then(|| {
        let ids: Vec<String> = ids.iter().map(|id| format!("\"{id}\"")).collect();
        format!("[{}]", ids.join(","))
    })
}

/// Transactions with their splits, from rows in the order of the history queries.
fn history_of(mut rows: rusqlite::Rows<'_>) -> Result<Vec<HistoryTransaction>, StoreError> {
    let mut found: Vec<HistoryTransaction> = Vec::new();
    let mut last_id = String::new();
    while let Some(row) = rows.next()? {
        let id: String = row.get(0)?;
        let split: String = row.get(4)?;
        let account: String = row.get(5)?;
        let split = HistorySplit {
            id: parse(&split, "split id")?,
            account: parse(&account, "account id")?,
            value: row.get(6)?,
            quantity: row.get(7)?,
        };
        match found.last_mut() {
            Some(last) if last_id == id => last.splits.push(split),
            _ => {
                let date: String = row.get(1)?;
                let currency: String = row.get(3)?;
                found.push(HistoryTransaction {
                    id: parse(&id, "transaction id")?,
                    date: parse(&date, "posting date")?,
                    entered_at: row.get(2)?,
                    currency: parse(&currency, "commodity id")?,
                    splits: vec![split],
                });
                last_id = id;
            }
        }
    }
    Ok(found)
}
