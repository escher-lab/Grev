//! What open items are worked out from: every transaction's part in a receivable or payable
//! account, with who it is with and the money account it moved money through; every
//! allocation; and who a transaction is with. The parts are kept in `open_item` (schema 20),
//! up to date with the splits, so they are read rather than worked out.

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

/// What every part reads, from the kept parts.
const PART_COLUMNS: &str =
    "txn_id, account_id, party_id, post_date, entered_at, quantity, number, description, money_id";

/// A column of text as SQLite holds it, read where it lies rather than copied first: reading
/// every part of a large book takes a quarter less time.
fn text_at<'r>(row: &'r rusqlite::Row<'_>, index: usize) -> Result<Option<&'r str>, StoreError> {
    Ok(row
        .get_ref(index)?
        .as_str_or_null()
        .map_err(rusqlite::Error::from)?)
}

/// A column of text that is never NULL.
fn given<'r>(row: &'r rusqlite::Row<'_>, index: usize, what: &str) -> Result<&'r str, StoreError> {
    text_at(row, index)?.ok_or_else(|| StoreError::corrupt(format!("a {what} is missing")))
}

fn read_part(row: &rusqlite::Row<'_>) -> Result<RolePart, StoreError> {
    Ok(RolePart {
        txn: parse(given(row, 0, "transaction id")?, "transaction id")?,
        account: parse(given(row, 1, "account id")?, "account id")?,
        party: text_at(row, 2)?
            .map(|id| parse(id, "contact id"))
            .transpose()?,
        date: parse(given(row, 3, "posting date")?, "posting date")?,
        entered_at: given(row, 4, "time entered")?.to_owned(),
        quantity: row.get(5)?,
        number: text_at(row, 6)?.map(str::to_owned),
        description: given(row, 7, "description")?.to_owned(),
        money: text_at(row, 8)?
            .map(|id| parse(id, "account id"))
            .transpose()?,
    })
}

/// Every part, in the order the register lists them: the kept parts' own order, so SQLite reads
/// them in one pass with nothing to sort.
fn every_part() -> String {
    format!(
        "SELECT {PART_COLUMNS} FROM open_item ORDER BY post_date, entered_at, txn_id, account_id"
    )
}

/// A transaction's parts, by account.
fn parts_of_transaction() -> String {
    format!("SELECT {PART_COLUMNS} FROM open_item WHERE txn_id = ?1 ORDER BY account_id")
}

/// A contact's parts, in the order the register lists them.
fn parts_of_party() -> String {
    format!(
        "SELECT {PART_COLUMNS} FROM open_item WHERE party_id = ?1
          ORDER BY post_date, entered_at, txn_id, account_id"
    )
}

const POSTED_COLUMNS: &str = "id, txn_id, kind, number, due_date, their_number, terms_id";

/// The document that holds a transaction, if any does.
fn posted_of_transaction() -> String {
    format!("SELECT {POSTED_COLUMNS} FROM invoice WHERE txn_id = ?1 AND state <> 'draft'")
}

fn read_posted(row: &rusqlite::Row<'_>) -> Result<PostedRow, StoreError> {
    Ok(PostedRow {
        invoice: parse(given(row, 0, "document id")?, "document id")?,
        txn: parse(given(row, 1, "transaction id")?, "transaction id")?,
        kind: given(row, 2, "kind of document")?.to_owned(),
        number: given(row, 3, "document number")?.to_owned(),
        due: text_at(row, 4)?.map(|due| parse(due, "date")).transpose()?,
        their_number: given(row, 5, "supplier's number")?.to_owned(),
        terms: text_at(row, 6)?
            .map(|id| parse(id, "terms id"))
            .transpose()?,
    })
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
                let mut statement = self.conn.prepare_cached(&parts_of_transaction())?;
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

    /// One contact's parts in receivable and payable accounts, in the order the register lists
    /// them.
    pub fn role_parts_of_party(&self, party: PartyId) -> Result<Vec<RolePart>, StoreError> {
        let mut statement = self.conn.prepare_cached(&parts_of_party())?;
        let mut rows = statement.query([party.to_string()])?;
        let mut found = Vec::new();
        while let Some(row) = rows.next()? {
            found.push(read_part(row)?);
        }
        Ok(found)
    }

    /// Every document that holds a transaction: issued, entered or cancelled, not a draft.
    pub fn posted_documents(&self) -> Result<Vec<PostedRow>, StoreError> {
        let mut statement = self.conn.prepare_cached(&format!(
            "SELECT {POSTED_COLUMNS} FROM invoice WHERE state <> 'draft' AND txn_id IS NOT NULL"
        ))?;
        let mut rows = statement.query([])?;
        let mut found = Vec::new();
        while let Some(row) = rows.next()? {
            found.push(read_posted(row)?);
        }
        Ok(found)
    }

    /// The documents that hold these transactions, where any does.
    pub fn posted_documents_of(
        &self,
        txns: &[TransactionId],
    ) -> Result<Vec<PostedRow>, StoreError> {
        let mut statement = self.conn.prepare_cached(&posted_of_transaction())?;
        let mut found = Vec::new();
        for txn in txns {
            let mut rows = statement.query([txn.to_string()])?;
            while let Some(row) = rows.next()? {
                found.push(read_posted(row)?);
            }
        }
        Ok(found)
    }

    /// Every allocation, oldest first. They are put in order here rather than by SQLite, which
    /// sorts every column of every one: on a book of 26,000, that took longer than reading them.
    /// An id's text sorts as the id does, so the order is the same.
    pub fn allocations(&self) -> Result<Vec<AllocationRow>, StoreError> {
        let sql = format!("SELECT {ALLOCATION_COLUMNS} FROM allocation");
        let mut statement = self.conn.prepare_cached(&sql)?;
        let mut rows = statement.query([])?;
        let mut found = Vec::new();
        while let Some(row) = rows.next()? {
            found.push(read_allocation(row)?);
        }
        found.sort_unstable_by(|a, b| a.date.cmp(&b.date).then(a.id.cmp(&b.id)));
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

    fn plan_of(sql: &str, arguments: &[&str]) -> String {
        let folder = tempfile::tempdir().unwrap();
        let store = crate::Store::create(&folder.path().join("book")).unwrap();
        plan(&store, sql, arguments)
    }

    #[test]
    fn every_part_is_read_in_one_pass_with_nothing_to_sort() {
        assert_eq!(plan_of(&super::every_part(), &[]), "SCAN open_item");
    }

    #[test]
    fn a_transactions_parts_and_a_contacts_are_found_by_their_indexes_in_order() {
        assert_eq!(
            plan_of(&super::parts_of_transaction(), &["t"]),
            "SEARCH open_item USING INDEX open_item_by_txn (txn_id=?)"
        );
        assert_eq!(
            plan_of(&super::parts_of_party(), &["p"]),
            "SEARCH open_item USING INDEX open_item_by_party (party_id=?)"
        );
        assert_eq!(
            plan_of(&super::posted_of_transaction(), &["t"]),
            "SEARCH invoice USING INDEX invoice_by_txn (txn_id=?)"
        );
    }
}
