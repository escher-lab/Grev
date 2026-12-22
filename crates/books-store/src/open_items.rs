//! What open items are worked out from: every transaction's part in a receivable or payable
//! account, with who it is with and the money account it moved money through; every
//! allocation; and who a transaction is with.

use books_domain::{AccountId, Date, InvoiceId, PartyId, TermsId, TransactionId};
use rusqlite::{OptionalExtension, params};

use crate::error::StoreError;
use crate::invoices::{ALLOCATION_COLUMNS, AllocationRow, read_allocation};
use crate::queries::{Queries, parse};
use crate::store::Writer;

/// One transaction's part in a receivable or payable account.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct RolePart {
    pub txn: TransactionId,
    pub account: AccountId,
    /// Who the transaction is with, where it is with a contact.
    pub party: Option<PartyId>,
    pub date: Date,
    /// When it was entered, exactly as stored, which orders a day's transactions.
    pub entered_at: String,
    /// What it put in the account, in the account's own commodity, debits positive.
    pub quantity: i64,
    pub number: Option<String>,
    pub description: String,
    /// The account money moved through, where it did: the first of the transaction's splits
    /// in an asset or liability account that is not itself receivable or payable.
    pub money: Option<AccountId>,
}

/// A posted document, as open items read it: what holds a transaction, and when it falls due.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct PostedRow {
    pub invoice: InvoiceId,
    pub txn: TransactionId,
    /// invoice, credit_note, bill, supplier_credit or voucher.
    pub kind: String,
    pub number: String,
    pub due: Option<Date>,
    /// For a bill: the supplier's own number for it.
    pub their_number: String,
    /// The terms it was issued or entered under, which may give an early-payment discount.
    pub terms: Option<TermsId>,
}

/// What every part reads, given its splits as `s` and their transaction as `t`.
const PART_COLUMNS: &str = "s.txn_id, s.account_id, t.party_id, t.post_date, t.entered_at,
        SUM(s.quantity), t.number, t.description,
        (SELECT m.account_id
           FROM split m
           JOIN account ma ON ma.id = m.account_id
          WHERE m.txn_id = s.txn_id
            AND ma.kind IN ('asset', 'liability')
            AND ma.role NOT IN ('receivable', 'payable')
          ORDER BY m.position
          LIMIT 1)";

fn read_part(row: &rusqlite::Row<'_>) -> Result<RolePart, StoreError> {
    let txn: String = row.get(0)?;
    let account: String = row.get(1)?;
    let party: Option<String> = row.get(2)?;
    let date: String = row.get(3)?;
    let money: Option<String> = row.get(8)?;
    Ok(RolePart {
        txn: parse(&txn, "transaction id")?,
        account: parse(&account, "account id")?,
        party: party.map(|id| parse(&id, "contact id")).transpose()?,
        date: parse(&date, "posting date")?,
        entered_at: row.get(4)?,
        quantity: row.get(5)?,
        number: row.get(6)?,
        description: row.get(7)?,
        money: money.map(|id| parse(&id, "account id")).transpose()?,
    })
}

/// Every part, in the order the register lists them. It starts from the few receivable and
/// payable accounts and finds their splits by account; `CROSS JOIN` keeps SQLite to that order.
/// Left to choose, it read every split in the book to keep these: on a book of 300,000 splits it
/// took two fifths longer, and on a big book with a small business far longer.
fn every_part() -> String {
    format!(
        "SELECT {PART_COLUMNS}
           FROM account a
          CROSS JOIN split s ON s.account_id = a.id
           JOIN txn t ON t.id = s.txn_id
          WHERE a.role IN ('receivable', 'payable')
          GROUP BY s.txn_id, s.account_id
          ORDER BY t.post_date, t.entered_at, t.id"
    )
}

impl Queries<'_> {
    /// Every transaction's part in a receivable or payable account, or with `only` just
    /// those transactions' parts, in the order the register lists them.
    pub fn role_parts(&self, only: Option<&[TransactionId]>) -> Result<Vec<RolePart>, StoreError> {
        let mut found = Vec::new();
        match only {
            None => {
                let mut statement = self.conn.prepare_cached(&every_part())?;
                let mut rows = statement.query([])?;
                while let Some(row) = rows.next()? {
                    found.push(read_part(row)?);
                }
            }
            Some(ids) => {
                let sql = format!(
                    "SELECT {PART_COLUMNS}
                       FROM txn t
                      CROSS JOIN split s
                       JOIN account a ON a.id = s.account_id
                      WHERE t.id = ?1 AND s.txn_id = t.id
                        AND a.role IN ('receivable', 'payable')
                      GROUP BY s.txn_id, s.account_id"
                );
                let mut statement = self.conn.prepare_cached(&sql)?;
                for id in ids {
                    let mut rows = statement.query([id.to_string()])?;
                    while let Some(row) = rows.next()? {
                        found.push(read_part(row)?);
                    }
                }
            }
        }
        Ok(found)
    }

    /// Every document that holds a transaction: issued, entered or cancelled, not a draft.
    pub fn posted_documents(&self) -> Result<Vec<PostedRow>, StoreError> {
        let mut statement = self.conn.prepare_cached(
            "SELECT id, txn_id, kind, number, due_date, their_number, terms_id FROM invoice
              WHERE state <> 'draft' AND txn_id IS NOT NULL",
        )?;
        let mut rows = statement.query([])?;
        let mut found = Vec::new();
        while let Some(row) = rows.next()? {
            let id: String = row.get(0)?;
            let txn: String = row.get(1)?;
            let due: Option<String> = row.get(4)?;
            let terms: Option<String> = row.get(6)?;
            found.push(PostedRow {
                invoice: parse(&id, "document id")?,
                txn: parse(&txn, "transaction id")?,
                kind: row.get(2)?,
                number: row.get(3)?,
                due: due.map(|due| parse(&due, "date")).transpose()?,
                their_number: row.get(5)?,
                terms: terms.map(|id| parse(&id, "terms id")).transpose()?,
            });
        }
        Ok(found)
    }

    /// Every allocation, oldest first.
    pub fn allocations(&self) -> Result<Vec<AllocationRow>, StoreError> {
        let sql = format!("SELECT {ALLOCATION_COLUMNS} FROM allocation ORDER BY date, id");
        let mut statement = self.conn.prepare_cached(&sql)?;
        let mut rows = statement.query([])?;
        let mut found = Vec::new();
        while let Some(row) = rows.next()? {
            found.push(read_allocation(row)?);
        }
        Ok(found)
    }

    /// One contact's allocations, oldest first.
    pub fn allocations_of_party(&self, party: PartyId) -> Result<Vec<AllocationRow>, StoreError> {
        let sql = format!(
            "SELECT {ALLOCATION_COLUMNS} FROM allocation WHERE party_id = ?1 ORDER BY date, id"
        );
        let mut statement = self.conn.prepare_cached(&sql)?;
        let mut rows = statement.query([party.to_string()])?;
        let mut found = Vec::new();
        while let Some(row) = rows.next()? {
            found.push(read_allocation(row)?);
        }
        Ok(found)
    }

    /// Who a transaction is with. `None` where it is with no one, or does not exist.
    pub fn txn_party(&self, txn: TransactionId) -> Result<Option<PartyId>, StoreError> {
        let found: Option<Option<String>> = self
            .conn
            .prepare_cached("SELECT party_id FROM txn WHERE id = ?1")?
            .query_row([txn.to_string()], |row| row.get(0))
            .optional()?;
        found
            .flatten()
            .map(|id| parse(&id, "contact id"))
            .transpose()
    }
}

impl Writer<'_> {
    /// Says who a transaction is with, or that it is with no one.
    pub fn set_transaction_party(
        &self,
        txn: TransactionId,
        party: Option<PartyId>,
    ) -> Result<(), StoreError> {
        let party = party.map(|id| id.to_string());
        let found: Option<Option<String>> = self
            .conn
            .prepare_cached("SELECT party_id FROM txn WHERE id = ?1")?
            .query_row([txn.to_string()], |row| row.get(0))
            .optional()?;
        let Some(current) = found else {
            return Err(StoreError::NotFound {
                what: "transaction",
                id: txn.to_string(),
            });
        };
        // Written only when it changes, so the history records only what did.
        if current != party {
            self.conn
                .prepare_cached("UPDATE txn SET party_id = ?2 WHERE id = ?1")?
                .execute(params![txn.to_string(), party])?;
        }
        Ok(())
    }

    /// Removes the allocations of a transaction, on either side.
    pub fn release_allocations_of(&self, txn: TransactionId) -> Result<usize, StoreError> {
        Ok(self
            .conn
            .prepare_cached("DELETE FROM allocation WHERE debit_txn_id = ?1 OR credit_txn_id = ?1")?
            .execute([txn.to_string()])?)
    }
}

#[cfg(test)]
mod tests {
    use crate::query_plan::plan;

    #[test]
    fn every_part_is_found_from_its_account_not_by_reading_every_split() {
        let folder = tempfile::tempdir().unwrap();
        let store = crate::Store::create(&folder.path().join("book")).unwrap();
        let plan = plan(&store, &super::every_part(), &[]);
        assert!(plan.starts_with("SCAN a"), "{plan}");
        assert!(
            plan.contains("SEARCH s USING INDEX split_account"),
            "{plan}"
        );
    }
}
