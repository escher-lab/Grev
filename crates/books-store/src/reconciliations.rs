//! Reconciliations: an account checked against a statement, the splits each one covered,
//! and what reconciling reads.

use std::collections::HashSet;

use books_domain::{
    AccountId, Amount, Date, DocumentId, ReconcileState, ReconciliationId, SplitId, StatementId,
    TransactionId,
};
use jiff::Timestamp;
use rusqlite::{OptionalExtension, Row, params};

use crate::error::StoreError;
use crate::queries::{Queries, parse};
use crate::statements::StatementRow;
use crate::store::Writer;

/// One account reconciled against one statement.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ReconciliationRow {
    pub id: ReconciliationId,
    pub account: AccountId,
    pub statement_date: Date,
    /// The account's reconciled balance before it, in its commodity, debits positive.
    pub opening_balance: Amount,
    /// The statement's closing balance, in the same terms.
    pub closing_balance: Amount,
    /// How many splits it covered.
    pub splits: i64,
    /// The imported statement it was done against.
    pub statement: Option<StatementId>,
    /// The statement itself, kept as a document.
    pub document_id: Option<DocumentId>,
    pub finished_by: String,
    pub finished_at: Timestamp,
}

/// A reconciliation with what still stands of it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ReconciliationSummary {
    pub row: ReconciliationRow,
    /// How many of the splits it covered are still in the account and reconciled.
    pub covered: i64,
    /// What those splits add up to now.
    pub covered_total: Amount,
    /// The file of the statement it was done against.
    pub statement_file: Option<String>,
}

impl ReconciliationSummary {
    /// Whether it no longer adds up: a split it covered has since been deleted, changed,
    /// moved to another account or taken out of reconciled.
    pub fn changed(&self) -> bool {
        let expected = self
            .row
            .closing_balance
            .minor()
            .saturating_sub(self.row.opening_balance.minor());
        self.covered != self.row.splits || self.covered_total.minor() != expected
    }
}

/// A split in an account that is not yet reconciled there.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct UnreconciledSplit {
    pub split: SplitId,
    pub transaction: TransactionId,
    pub post_date: Date,
    pub number: Option<String>,
    pub description: String,
    pub memo: String,
    /// What it did to the account, in the account's commodity, debits positive.
    pub quantity: Amount,
    /// Cleared or not.
    pub state: ReconcileState,
}

/// A split as reconciling checks it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct SplitState {
    pub split: SplitId,
    pub transaction: TransactionId,
    pub account: AccountId,
    pub quantity: Amount,
    pub state: ReconcileState,
}

// ---------------------------------------------------------------------------------------
// Writing
// ---------------------------------------------------------------------------------------

impl Writer<'_> {
    pub fn insert_reconciliation(&self, row: &ReconciliationRow) -> Result<(), StoreError> {
        self.conn.execute(
            "INSERT INTO reconciliation
                 (id, account_id, statement_date, opening_balance, closing_balance, splits,
                  statement_id, document_id, finished_by, finished_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                row.id.to_string(),
                row.account.to_string(),
                row.statement_date.to_string(),
                row.opening_balance.minor(),
                row.closing_balance.minor(),
                row.splits,
                row.statement.map(|id| id.to_string()),
                row.document_id.map(|id| id.to_string()),
                row.finished_by,
                row.finished_at.to_string(),
            ],
        )?;
        Ok(())
    }

    /// Marks a split reconciled, as covered by `reconciliation`.
    pub fn reconcile_split(
        &self,
        split: SplitId,
        reconciliation: ReconciliationId,
    ) -> Result<(), StoreError> {
        let id = split.to_string();
        let updated = self
            .conn
            .prepare_cached("UPDATE split SET reconcile = 'y' WHERE id = ?1")?
            .execute([&id])?;
        if updated != 1 {
            return Err(StoreError::NotFound { what: "split", id });
        }
        self.conn
            .prepare_cached("INSERT INTO reconciled_split (id, reconciliation_id) VALUES (?1, ?2)")?
            .execute(params![id, reconciliation.to_string()])?;
        Ok(())
    }

    /// Sets one split cleared or not cleared, as a reconciliation saved for later leaves
    /// it. Returns whether it changed.
    pub fn set_split_state(
        &self,
        split: SplitId,
        state: ReconcileState,
    ) -> Result<bool, StoreError> {
        let id = split.to_string();
        if state != ReconcileState::Reconciled {
            self.unlink_split(&id)?;
        }
        Ok(self
            .conn
            .prepare_cached("UPDATE split SET reconcile = ?2 WHERE id = ?1 AND reconcile <> ?2")?
            .execute(params![id, state.as_str()])?
            == 1)
    }

    /// Takes back a reconciliation: the splits it covered go back to cleared, and its
    /// record goes. Returns how many splits it covered.
    pub fn delete_reconciliation(&self, id: ReconciliationId) -> Result<usize, StoreError> {
        let id = id.to_string();
        let reopened = self
            .conn
            .prepare_cached(
                "UPDATE split SET reconcile = 'c'
                  WHERE id IN (SELECT id FROM reconciled_split WHERE reconciliation_id = ?1)
                    AND reconcile = 'y'",
            )?
            .execute([&id])?;
        self.conn
            .prepare_cached("DELETE FROM reconciled_split WHERE reconciliation_id = ?1")?
            .execute([&id])?;
        let deleted = self
            .conn
            .prepare_cached("DELETE FROM reconciliation WHERE id = ?1")?
            .execute([&id])?;
        if deleted != 1 {
            return Err(StoreError::NotFound {
                what: "reconciliation",
                id,
            });
        }
        Ok(reopened)
    }

    /// Removes the link from a split to the reconciliation that covered it, if it has one.
    /// The split is about to be deleted, or to stop being reconciled. Done first, so that
    /// undo, which replays in reverse, puts the split back before linking it again.
    pub(crate) fn unlink_split(&self, split: &str) -> Result<usize, StoreError> {
        Ok(self
            .conn
            .prepare_cached("DELETE FROM reconciled_split WHERE id = ?1")?
            .execute([split])?)
    }

    /// Removes the links of a transaction's splits, which are about to be deleted.
    pub(crate) fn unlink_splits_of(&self, transaction: &str) -> Result<usize, StoreError> {
        Ok(self
            .conn
            .prepare_cached(
                "DELETE FROM reconciled_split WHERE id IN (SELECT id FROM split WHERE txn_id = ?1)",
            )?
            .execute([transaction])?)
    }
}

// ---------------------------------------------------------------------------------------
// Reading
// ---------------------------------------------------------------------------------------

const RECONCILIATION_COLUMNS: &str = "r.id, r.account_id, r.statement_date, r.opening_balance,
     r.closing_balance, r.splits, r.statement_id, r.document_id, r.finished_by, r.finished_at";

impl Queries<'_> {
    /// What the account's reconciled splits add up to, debits positive.
    pub fn reconciled_balance(&self, account: AccountId) -> Result<Amount, StoreError> {
        // The kept balance less the splits not reconciled: read through the index that
        // holds only those, so the cost does not grow with the account's history.
        let total: i64 = self.conn.query_row(
            "SELECT COALESCE((SELECT quantity FROM account_balance WHERE account_id = ?1), 0)
                  - COALESCE((SELECT SUM(quantity) FROM split INDEXED BY split_unreconciled
                               WHERE account_id = ?1 AND reconcile <> 'y'), 0)",
            [account.to_string()],
            |row| row.get(0),
        )?;
        Ok(Amount::from_minor(total))
    }

    /// Every split in the account that is not reconciled, oldest first.
    pub fn unreconciled_splits(
        &self,
        account: AccountId,
    ) -> Result<Vec<UnreconciledSplit>, StoreError> {
        let mut statement = self.conn.prepare_cached(
            "SELECT s.id, s.txn_id, t.post_date, t.number, t.description, s.memo, s.quantity,
                    s.reconcile
               FROM split s INDEXED BY split_unreconciled
               JOIN txn t ON t.id = s.txn_id
              WHERE s.account_id = ?1 AND s.reconcile <> 'y'
              ORDER BY t.post_date, t.entered_at, s.txn_id, s.position",
        )?;
        let mut rows = statement.query([account.to_string()])?;
        let mut found = Vec::new();
        while let Some(row) = rows.next()? {
            let split: String = row.get(0)?;
            let transaction: String = row.get(1)?;
            let date: String = row.get(2)?;
            let state: String = row.get(7)?;
            found.push(UnreconciledSplit {
                split: parse(&split, "split id")?,
                transaction: parse(&transaction, "transaction id")?,
                post_date: parse(&date, "posting date")?,
                number: row.get(3)?,
                description: row.get(4)?,
                memo: row.get(5)?,
                quantity: Amount::from_minor(row.get(6)?),
                state: ReconcileState::from_stored(&state).ok_or_else(|| StoreError::Corrupt {
                    what: format!("`{state}` is not a reconcile state"),
                })?,
            });
        }
        Ok(found)
    }

    /// Splits by id, as reconciling checks them. Those not found are left out.
    pub fn split_states(&self, ids: &[SplitId]) -> Result<Vec<SplitState>, StoreError> {
        let mut statement = self.conn.prepare_cached(
            "SELECT id, txn_id, account_id, quantity, reconcile FROM split WHERE id = ?1",
        )?;
        let mut found = Vec::with_capacity(ids.len());
        for id in ids {
            let row = statement
                .query_row([id.to_string()], |row| {
                    Ok((
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, i64>(3)?,
                        row.get::<_, String>(4)?,
                    ))
                })
                .optional()?;
            if let Some((transaction, account, quantity, state)) = row {
                found.push(SplitState {
                    split: *id,
                    transaction: parse(&transaction, "transaction id")?,
                    account: parse(&account, "account id")?,
                    quantity: Amount::from_minor(quantity),
                    state: ReconcileState::from_stored(&state).ok_or_else(|| {
                        StoreError::Corrupt {
                            what: format!("`{state}` is not a reconcile state"),
                        }
                    })?,
                });
            }
        }
        Ok(found)
    }

    pub fn reconciliation(
        &self,
        id: ReconciliationId,
    ) -> Result<Option<ReconciliationRow>, StoreError> {
        let sql = format!("SELECT {RECONCILIATION_COLUMNS} FROM reconciliation r WHERE r.id = ?1");
        self.conn
            .query_row(&sql, [id.to_string()], |row| Ok(read_reconciliation(row)))
            .optional()?
            .transpose()
    }

    /// The account's latest reconciliation: the one with the latest statement date.
    pub fn latest_reconciliation(
        &self,
        account: AccountId,
    ) -> Result<Option<ReconciliationRow>, StoreError> {
        let sql = format!(
            "SELECT {RECONCILIATION_COLUMNS} FROM reconciliation r WHERE r.account_id = ?1
              ORDER BY r.statement_date DESC, r.finished_at DESC, r.id DESC LIMIT 1"
        );
        self.conn
            .query_row(&sql, [account.to_string()], |row| {
                Ok(read_reconciliation(row))
            })
            .optional()?
            .transpose()
    }

    /// The account's reconciliations, latest first, each with what still stands of it.
    pub fn reconciliations(
        &self,
        account: AccountId,
    ) -> Result<Vec<ReconciliationSummary>, StoreError> {
        let sql = format!(
            "SELECT {RECONCILIATION_COLUMNS},
                    (SELECT COUNT(*) FROM reconciled_split l JOIN split s ON s.id = l.id
                      WHERE l.reconciliation_id = r.id AND s.account_id = r.account_id
                        AND s.reconcile = 'y'),
                    (SELECT COALESCE(SUM(s.quantity), 0)
                       FROM reconciled_split l JOIN split s ON s.id = l.id
                      WHERE l.reconciliation_id = r.id AND s.account_id = r.account_id
                        AND s.reconcile = 'y'),
                    (SELECT file_name FROM statement WHERE id = r.statement_id)
               FROM reconciliation r
              WHERE r.account_id = ?1
              ORDER BY r.statement_date DESC, r.finished_at DESC, r.id DESC"
        );
        let mut statement = self.conn.prepare(&sql)?;
        let mut rows = statement.query([account.to_string()])?;
        let mut found = Vec::new();
        while let Some(row) = rows.next()? {
            found.push(ReconciliationSummary {
                row: read_reconciliation(row)?,
                covered: row.get(10)?,
                covered_total: Amount::from_minor(row.get(11)?),
                statement_file: row.get(12)?,
            });
        }
        Ok(found)
    }

    /// The statements reconciliations were done against.
    pub fn reconciled_statements(&self) -> Result<HashSet<StatementId>, StoreError> {
        let mut statement = self.conn.prepare(
            "SELECT DISTINCT statement_id FROM reconciliation WHERE statement_id IS NOT NULL",
        )?;
        let mut rows = statement.query([])?;
        let mut found = HashSet::new();
        while let Some(row) = rows.next()? {
            let id: String = row.get(0)?;
            found.insert(parse(&id, "statement id")?);
        }
        Ok(found)
    }

    /// Statements to reconcile to: each gives a closing balance, has not been reconciled
    /// against, and closes after the account's latest reconciliation. In one account or
    /// all, latest first. With `done`, only those with no lines left waiting in the inbox.
    pub fn statements_to_reconcile(
        &self,
        account: Option<AccountId>,
        done: bool,
    ) -> Result<Vec<StatementRow>, StoreError> {
        let mut condition = String::from(
            "closing_balance IS NOT NULL
             AND NOT EXISTS (SELECT 1 FROM reconciliation r WHERE r.statement_id = statement.id)
             AND COALESCE(closing_date, ends_on, '') > COALESCE(
                 (SELECT MAX(statement_date) FROM reconciliation r
                   WHERE r.account_id = statement.account_id), '')",
        );
        if done {
            condition.push_str(
                " AND NOT EXISTS (SELECT 1 FROM statement_line l
                                   WHERE l.statement_id = statement.id AND l.state = 'waiting')",
            );
        }
        match account {
            Some(account) => {
                condition.push_str(
                    " AND account_id = ?1
                     ORDER BY COALESCE(closing_date, ends_on) DESC, imported_at DESC",
                );
                self.statements_where(&condition, [account.to_string()])
            }
            None => {
                condition
                    .push_str(" ORDER BY COALESCE(closing_date, ends_on) DESC, imported_at DESC");
                self.statements_where(&condition, [])
            }
        }
    }
}

fn read_reconciliation(row: &Row<'_>) -> Result<ReconciliationRow, StoreError> {
    let id: String = row.get(0)?;
    let account: String = row.get(1)?;
    let date: String = row.get(2)?;
    let statement: Option<String> = row.get(6)?;
    let finished: String = row.get(9)?;
    Ok(ReconciliationRow {
        id: parse(&id, "reconciliation id")?,
        account: parse(&account, "account id")?,
        statement_date: parse(&date, "statement date")?,
        opening_balance: Amount::from_minor(row.get(3)?),
        closing_balance: Amount::from_minor(row.get(4)?),
        splits: row.get(5)?,
        statement: statement
            .as_deref()
            .map(|id| parse(id, "statement id"))
            .transpose()?,
        document_id: row
            .get::<_, Option<String>>(7)?
            .map(|id| parse(&id, "document id"))
            .transpose()?,
        finished_by: row.get(8)?,
        finished_at: parse(&finished, "finishing time")?,
    })
}
