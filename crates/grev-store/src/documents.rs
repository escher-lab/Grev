//! Documents kept with the book, and what they are linked to: writing and reading them.
//!
//! A document links to transactions through `txn_document`, a row per link. A statement's own
//! file and a reconciliation's statement are each one document, kept in a column of the
//! statement or the reconciliation.

use std::collections::HashMap;

use grev_domain::{
    AccountId, Amount, CommodityId, Date, DocumentId, DocumentLinkId, ReconciliationId,
    StatementId, TransactionId,
};
use jiff::Timestamp;
use rusqlite::{OptionalExtension, Row, params};

use crate::error::StoreError;
use crate::queries::{Queries, parse};
use crate::store::Writer;

/// A document that belongs to a transaction.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DocumentLink {
    pub transaction: TransactionId,
    /// The transaction's date and description.
    pub date: Date,
    pub description: String,
    pub document: DocumentId,
}

/// A transaction dated within a document's window, as the document is matched against it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WindowEntry {
    pub transaction: TransactionId,
    pub post_date: Date,
    pub description: String,
    pub number: Option<String>,
    /// Its splits' memos, joined.
    pub memo: String,
    /// Each split's account and value, in the transaction's currency, debits positive.
    pub splits: Vec<(AccountId, i64)>,
    /// The kinds of document already linked to it.
    pub documents: Vec<DocumentKind>,
}

/// What kind of paper a document is.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum DocumentKind {
    Receipt,
    Invoice,
    CreditNote,
    /// A bank statement: the bank's own file, or its PDF.
    Statement,
    Contract,
    Other,
}

impl DocumentKind {
    pub const ALL: [DocumentKind; 6] = [
        DocumentKind::Receipt,
        DocumentKind::Invoice,
        DocumentKind::CreditNote,
        DocumentKind::Statement,
        DocumentKind::Contract,
        DocumentKind::Other,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            DocumentKind::Receipt => "receipt",
            DocumentKind::Invoice => "invoice",
            DocumentKind::CreditNote => "credit_note",
            DocumentKind::Statement => "statement",
            DocumentKind::Contract => "contract",
            DocumentKind::Other => "other",
        }
    }

    pub fn from_stored(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.as_str() == text)
    }
}

/// Where a document stands.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum DocumentState {
    /// Waiting to be reviewed.
    Waiting,
    /// Dealt with, whether linked to anything or not.
    Filed,
    /// Replaced by a newer version, and kept.
    Superseded,
}

impl DocumentState {
    pub const fn as_str(self) -> &'static str {
        match self {
            DocumentState::Waiting => "waiting",
            DocumentState::Filed => "filed",
            DocumentState::Superseded => "superseded",
        }
    }

    pub fn from_stored(text: &str) -> Option<Self> {
        match text {
            "waiting" => Some(DocumentState::Waiting),
            "filed" => Some(DocumentState::Filed),
            "superseded" => Some(DocumentState::Superseded),
            _ => None,
        }
    }
}

/// How a document came into the book.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum DocumentOrigin {
    /// Chosen in a file chooser, or given on the command line.
    Added,
    Dropped,
    Pasted,
    /// Picked up from a watched folder.
    Folder,
    /// Kept with a bank statement as it was imported.
    Statement,
}

impl DocumentOrigin {
    pub const fn as_str(self) -> &'static str {
        match self {
            DocumentOrigin::Added => "added",
            DocumentOrigin::Dropped => "dropped",
            DocumentOrigin::Pasted => "pasted",
            DocumentOrigin::Folder => "folder",
            DocumentOrigin::Statement => "statement",
        }
    }

    pub fn from_stored(text: &str) -> Option<Self> {
        match text {
            "added" => Some(DocumentOrigin::Added),
            "dropped" => Some(DocumentOrigin::Dropped),
            "pasted" => Some(DocumentOrigin::Pasted),
            "folder" => Some(DocumentOrigin::Folder),
            "statement" => Some(DocumentOrigin::Statement),
            _ => None,
        }
    }
}

/// A document's record.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct DocumentRow {
    pub id: DocumentId,
    pub kind: DocumentKind,
    pub state: DocumentState,
    pub title: String,
    /// The name the file had when it was added.
    pub file_name: String,
    /// What its content was found to be, such as `application/pdf`.
    pub media_type: String,
    pub size: u64,
    /// The BLAKE3 hash its original is kept under.
    pub hash: String,
    /// The date on it.
    pub issued_on: Option<Date>,
    pub due_on: Option<Date>,
    pub supplier: String,
    pub number: Option<String>,
    /// The currency its total and tax are in.
    pub currency: Option<CommodityId>,
    pub total: Option<Amount>,
    pub tax: Option<Amount>,
    pub notes: String,
    pub origin: DocumentOrigin,
    pub added_at: Timestamp,
    pub added_by: String,
    pub superseded_by: Option<DocumentId>,
}

/// Something a document is linked to.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum DocumentTarget {
    Transaction(TransactionId),
    Reconciliation(ReconciliationId),
    /// The imported statement whose own file it is.
    Statement(StatementId),
}

/// How many documents stand where.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct DocumentCounts {
    pub waiting: i64,
    pub filed: i64,
    pub superseded: i64,
}

// ---------------------------------------------------------------------------------------
// Writing
// ---------------------------------------------------------------------------------------

impl Writer<'_> {
    /// Records a document whose original is already kept.
    pub fn insert_document(&self, row: &DocumentRow) -> Result<(), StoreError> {
        self.conn
            .prepare_cached(
                "INSERT INTO document
                     (id, kind, state, title, file_name, media_type, size, hash, issued_on, due_on,
                      supplier, number, currency_id, total, tax, notes, origin, added_at, added_by,
                      superseded_by)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16,
                         ?17, ?18, ?19, ?20)",
            )?
            .execute(params![
                row.id.to_string(),
                row.kind.as_str(),
                row.state.as_str(),
                row.title,
                row.file_name,
                row.media_type,
                i64::try_from(row.size).unwrap_or(i64::MAX),
                row.hash,
                row.issued_on.map(|date| date.to_string()),
                row.due_on.map(|date| date.to_string()),
                row.supplier,
                row.number,
                row.currency.map(|id| id.to_string()),
                row.total.map(Amount::minor),
                row.tax.map(Amount::minor),
                row.notes,
                row.origin.as_str(),
                row.added_at.to_string(),
                row.added_by,
                row.superseded_by.map(|id| id.to_string()),
            ])?;
        Ok(())
    }

    /// Changes what a document's record says: its kind, where it stands, and the details on
    /// it. What the record says about the file never changes.
    pub fn update_document(&self, row: &DocumentRow) -> Result<(), StoreError> {
        let updated = self
            .conn
            .prepare_cached(
                "UPDATE document
                    SET kind = ?2, state = ?3, title = ?4, issued_on = ?5, due_on = ?6,
                        supplier = ?7, number = ?8, currency_id = ?9, total = ?10, tax = ?11,
                        notes = ?12, superseded_by = ?13
                  WHERE id = ?1",
            )?
            .execute(params![
                row.id.to_string(),
                row.kind.as_str(),
                row.state.as_str(),
                row.title,
                row.issued_on.map(|date| date.to_string()),
                row.due_on.map(|date| date.to_string()),
                row.supplier,
                row.number,
                row.currency.map(|id| id.to_string()),
                row.total.map(Amount::minor),
                row.tax.map(Amount::minor),
                row.notes,
                row.superseded_by.map(|id| id.to_string()),
            ])?;
        expect_document(updated, row.id)
    }

    /// Moves a document to waiting or filed.
    pub fn set_document_state(
        &self,
        id: DocumentId,
        state: DocumentState,
    ) -> Result<(), StoreError> {
        let updated = self
            .conn
            .prepare_cached("UPDATE document SET state = ?2 WHERE id = ?1")?
            .execute(params![id.to_string(), state.as_str()])?;
        expect_document(updated, id)
    }

    /// Links a document to a transaction. False if they were linked already.
    pub fn link_document(
        &self,
        link: DocumentLinkId,
        document: DocumentId,
        transaction: TransactionId,
    ) -> Result<bool, StoreError> {
        let added = self
            .conn
            .prepare_cached(
                "INSERT INTO txn_document (id, txn_id, document_id) VALUES (?1, ?2, ?3)
                     ON CONFLICT (txn_id, document_id) DO NOTHING",
            )?
            .execute(params![
                link.to_string(),
                transaction.to_string(),
                document.to_string()
            ])?;
        Ok(added == 1)
    }

    /// Takes a document off a transaction. False if they were not linked.
    pub fn unlink_document(
        &self,
        document: DocumentId,
        transaction: TransactionId,
    ) -> Result<bool, StoreError> {
        let removed = self
            .conn
            .prepare_cached("DELETE FROM txn_document WHERE txn_id = ?1 AND document_id = ?2")?
            .execute(params![transaction.to_string(), document.to_string()])?;
        Ok(removed == 1)
    }

    /// Keeps a document as a statement's own file, or none.
    pub fn set_statement_document(
        &self,
        statement: StatementId,
        document: Option<DocumentId>,
    ) -> Result<(), StoreError> {
        let updated = self.conn.execute(
            "UPDATE statement SET document_id = ?2 WHERE id = ?1",
            params![statement.to_string(), document.map(|id| id.to_string())],
        )?;
        if updated == 1 {
            Ok(())
        } else {
            Err(StoreError::NotFound {
                what: "statement",
                id: statement.to_string(),
            })
        }
    }

    /// Keeps a document as the statement a reconciliation was done against, or none.
    pub fn set_reconciliation_document(
        &self,
        reconciliation: ReconciliationId,
        document: Option<DocumentId>,
    ) -> Result<(), StoreError> {
        let updated = self.conn.execute(
            "UPDATE reconciliation SET document_id = ?2 WHERE id = ?1",
            params![
                reconciliation.to_string(),
                document.map(|id| id.to_string())
            ],
        )?;
        if updated == 1 {
            Ok(())
        } else {
            Err(StoreError::NotFound {
                what: "reconciliation",
                id: reconciliation.to_string(),
            })
        }
    }

    /// Removes a document's record and everything that points at it. Its original stays in
    /// the documents folder, so that undoing this, or redoing it, always finds the file.
    pub fn delete_document(&self, id: DocumentId) -> Result<(), StoreError> {
        let text = id.to_string();
        // Everything pointing at it lets go first, so that undo, which replays in reverse,
        // brings the record back before anything points at it again. A version it replaced
        // stands again.
        self.conn
            .prepare_cached(
                "UPDATE document SET state = 'filed', superseded_by = NULL WHERE superseded_by = ?1",
            )?
            .execute([&text])?;
        self.conn
            .prepare_cached("DELETE FROM txn_document WHERE document_id = ?1")?
            .execute([&text])?;
        self.conn
            .prepare_cached("UPDATE statement SET document_id = NULL WHERE document_id = ?1")?
            .execute([&text])?;
        self.conn
            .prepare_cached("UPDATE reconciliation SET document_id = NULL WHERE document_id = ?1")?
            .execute([&text])?;
        let deleted = self
            .conn
            .prepare_cached("DELETE FROM document WHERE id = ?1")?
            .execute([&text])?;
        expect_document(deleted, id)
    }

    /// Takes every document off a transaction that is about to be deleted. A filed document
    /// that is left linked to nothing goes back to be reviewed, as a statement line goes back
    /// to the inbox.
    pub(crate) fn unlink_documents_of(&self, transaction: &str) -> Result<usize, StoreError> {
        let documents: Vec<String> = self
            .conn
            .prepare_cached("SELECT document_id FROM txn_document WHERE txn_id = ?1")?
            .query_map([transaction], |row| row.get(0))?
            .collect::<Result<_, _>>()?;
        if documents.is_empty() {
            return Ok(0);
        }
        self.conn
            .prepare_cached("DELETE FROM txn_document WHERE txn_id = ?1")?
            .execute([transaction])?;
        let mut back = self.conn.prepare_cached(&format!(
            "UPDATE document SET state = 'waiting'
              WHERE id = ?1 AND state = 'filed' AND NOT ({LINKED})"
        ))?;
        for document in &documents {
            back.execute([document])?;
        }
        Ok(documents.len())
    }
}

/// Whether the document `?1` is linked to anything, or kept by a bill entered from it: a bill
/// taken back to a draft lets go of its transaction, but not of its document.
const LINKED: &str = "EXISTS (SELECT 1 FROM txn_document l WHERE l.document_id = ?1)
         OR EXISTS (SELECT 1 FROM statement s WHERE s.document_id = ?1)
         OR EXISTS (SELECT 1 FROM reconciliation r WHERE r.document_id = ?1)
         OR EXISTS (SELECT 1 FROM invoice i WHERE i.document_id = ?1)";

fn expect_document(changed: usize, id: DocumentId) -> Result<(), StoreError> {
    if changed == 1 {
        Ok(())
    } else {
        Err(StoreError::NotFound {
            what: "document",
            id: id.to_string(),
        })
    }
}

// ---------------------------------------------------------------------------------------
// Reading
// ---------------------------------------------------------------------------------------

const DOCUMENT_COLUMNS: &str = "id, kind, state, title, file_name, media_type, size, hash, \
     issued_on, due_on, supplier, number, currency_id, total, tax, notes, origin, added_at, \
     added_by, superseded_by";

impl Queries<'_> {
    pub fn document(&self, id: DocumentId) -> Result<Option<DocumentRow>, StoreError> {
        self.conn
            .prepare_cached(&format!(
                "SELECT {DOCUMENT_COLUMNS} FROM document WHERE id = ?1"
            ))?
            .query_row([id.to_string()], |row| Ok(read_document(row)))
            .optional()?
            .transpose()
    }

    /// The document whose original has this hash, if the book has one.
    pub fn document_with_hash(&self, hash: &str) -> Result<Option<DocumentRow>, StoreError> {
        self.conn
            .prepare_cached(&format!(
                "SELECT {DOCUMENT_COLUMNS} FROM document WHERE hash = ?1"
            ))?
            .query_row([hash], |row| Ok(read_document(row)))
            .optional()?
            .transpose()
    }

    /// Every document, the last one added first. Which day one was added on depends on where
    /// the person is, so putting them in order by day is left to the engine.
    pub fn documents(&self) -> Result<Vec<DocumentRow>, StoreError> {
        let mut statement = self.conn.prepare_cached(&format!(
            "SELECT {DOCUMENT_COLUMNS} FROM document ORDER BY added_at DESC, id DESC"
        ))?;
        let mut rows = statement.query([])?;
        let mut documents = Vec::new();
        while let Some(row) = rows.next()? {
            documents.push(read_document(row)?);
        }
        Ok(documents)
    }

    pub fn document_counts(&self) -> Result<DocumentCounts, StoreError> {
        let mut counts = DocumentCounts::default();
        let mut statement = self
            .conn
            .prepare_cached("SELECT state, COUNT(*) FROM document GROUP BY state")?;
        let mut rows = statement.query([])?;
        while let Some(row) = rows.next()? {
            let state: String = row.get(0)?;
            let count: i64 = row.get(1)?;
            match DocumentState::from_stored(&state) {
                Some(DocumentState::Waiting) => counts.waiting = count,
                Some(DocumentState::Filed) => counts.filed = count,
                Some(DocumentState::Superseded) => counts.superseded = count,
                None => {
                    return Err(StoreError::corrupt(format!(
                        "`{state}` is not a document state"
                    )));
                }
            }
        }
        Ok(counts)
    }

    /// Everything a document is linked to: transactions oldest first, then the statement it
    /// is the file of, then reconciliations.
    pub fn document_targets(&self, id: DocumentId) -> Result<Vec<DocumentTarget>, StoreError> {
        let text = id.to_string();
        let mut targets = Vec::new();
        let mut statement = self.conn.prepare_cached(
            "SELECT l.txn_id FROM txn_document l JOIN txn t ON t.id = l.txn_id
              WHERE l.document_id = ?1
              ORDER BY t.post_date, t.entered_at, t.id",
        )?;
        let mut rows = statement.query([&text])?;
        while let Some(row) = rows.next()? {
            let txn: String = row.get(0)?;
            targets.push(DocumentTarget::Transaction(parse(&txn, "transaction id")?));
        }
        let mut statement = self.conn.prepare_cached(
            "SELECT id FROM statement WHERE document_id = ?1 ORDER BY imported_at",
        )?;
        let mut rows = statement.query([&text])?;
        while let Some(row) = rows.next()? {
            let statement: String = row.get(0)?;
            targets.push(DocumentTarget::Statement(parse(
                &statement,
                "statement id",
            )?));
        }
        let mut statement = self.conn.prepare_cached(
            "SELECT id FROM reconciliation WHERE document_id = ?1 ORDER BY statement_date",
        )?;
        let mut rows = statement.query([&text])?;
        while let Some(row) = rows.next()? {
            let reconciliation: String = row.get(0)?;
            targets.push(DocumentTarget::Reconciliation(parse(
                &reconciliation,
                "reconciliation id",
            )?));
        }
        Ok(targets)
    }

    /// How many things each linked document is linked to. Documents linked to nothing are
    /// left out.
    pub fn document_link_counts(&self) -> Result<HashMap<DocumentId, u32>, StoreError> {
        let mut counts: HashMap<DocumentId, u32> = HashMap::new();
        let mut statement = self.conn.prepare_cached(
            "SELECT document_id FROM txn_document
             UNION ALL SELECT document_id FROM statement WHERE document_id IS NOT NULL
             UNION ALL SELECT document_id FROM reconciliation WHERE document_id IS NOT NULL",
        )?;
        let mut rows = statement.query([])?;
        while let Some(row) = rows.next()? {
            let id: String = row.get(0)?;
            *counts.entry(parse(&id, "document id")?).or_default() += 1;
        }
        Ok(counts)
    }

    /// The documents linked to a transaction, in the order they were linked.
    pub fn transaction_documents(
        &self,
        transaction: TransactionId,
    ) -> Result<Vec<DocumentRow>, StoreError> {
        let columns: String = DOCUMENT_COLUMNS
            .split(", ")
            .map(|column| format!("d.{}", column.trim()))
            .collect::<Vec<_>>()
            .join(", ");
        let mut statement = self.conn.prepare_cached(&format!(
            "SELECT {columns} FROM txn_document l JOIN document d ON d.id = l.document_id
              WHERE l.txn_id = ?1
              ORDER BY d.added_at, d.id"
        ))?;
        let mut rows = statement.query([transaction.to_string()])?;
        let mut documents = Vec::new();
        while let Some(row) = rows.next()? {
            documents.push(read_document(row)?);
        }
        Ok(documents)
    }

    /// The transactions in `currency` dated from `from` to `to`, each with its splits and the
    /// kinds of document already linked to it: what a receipt or invoice dated then could be.
    /// They are found through the date index, so the cost follows the window, not the book.
    pub fn transactions_between(
        &self,
        currency: CommodityId,
        from: Date,
        to: Date,
    ) -> Result<Vec<WindowEntry>, StoreError> {
        let mut entries: Vec<WindowEntry> = Vec::new();
        let mut statement = self.conn.prepare_cached(
            "SELECT t.id, t.post_date, t.description, t.number, s.account_id, s.value, s.memo
               FROM txn t INDEXED BY txn_order
               JOIN split s ON s.txn_id = t.id
              WHERE t.post_date BETWEEN ?1 AND ?2 AND t.currency_id = ?3
              ORDER BY t.post_date, t.id, s.position",
        )?;
        let mut rows = statement.query(params![
            from.to_string(),
            to.to_string(),
            currency.to_string()
        ])?;
        while let Some(row) = rows.next()? {
            let id: String = row.get(0)?;
            let account: String = row.get(4)?;
            let value: i64 = row.get(5)?;
            let memo: String = row.get(6)?;
            let account = parse(&account, "account id")?;
            match entries.last_mut() {
                Some(entry) if entry.transaction.to_string() == id => {
                    entry.splits.push((account, value));
                    if !memo.is_empty() {
                        entry.memo.push(' ');
                        entry.memo.push_str(&memo);
                    }
                }
                _ => {
                    let date: String = row.get(1)?;
                    entries.push(WindowEntry {
                        transaction: parse(&id, "transaction id")?,
                        post_date: parse(&date, "transaction date")?,
                        description: row.get(2)?,
                        number: row.get(3)?,
                        memo,
                        splits: vec![(account, value)],
                        documents: Vec::new(),
                    });
                }
            }
        }
        if entries.is_empty() {
            return Ok(entries);
        }
        let mut kinds = self.conn.prepare_cached(
            "SELECT td.txn_id, d.kind
               FROM txn t INDEXED BY txn_order
               JOIN txn_document td ON td.txn_id = t.id
               JOIN document d ON d.id = td.document_id
              WHERE t.post_date BETWEEN ?1 AND ?2 AND t.currency_id = ?3",
        )?;
        let mut linked: HashMap<String, Vec<DocumentKind>> = HashMap::new();
        let mut rows = kinds.query(params![
            from.to_string(),
            to.to_string(),
            currency.to_string()
        ])?;
        while let Some(row) = rows.next()? {
            let kind: String = row.get(1)?;
            if let Some(kind) = DocumentKind::from_stored(&kind) {
                linked.entry(row.get(0)?).or_default().push(kind);
            }
        }
        for entry in &mut entries {
            if let Some(kinds) = linked.remove(&entry.transaction.to_string()) {
                entry.documents = kinds;
            }
        }
        Ok(entries)
    }

    /// The accounts of the transactions most lately linked to documents, the newest first:
    /// where a draft for a supplier the book does not know is likeliest paid from.
    pub fn recent_document_accounts(&self) -> Result<Vec<AccountId>, StoreError> {
        let mut statement = self.conn.prepare_cached(
            "SELECT s.account_id
               FROM txn_document td
               JOIN txn t ON t.id = td.txn_id
               JOIN split s ON s.txn_id = t.id
              ORDER BY t.entered_at DESC, s.position
              LIMIT 40",
        )?;
        let mut rows = statement.query([])?;
        let mut accounts = Vec::new();
        while let Some(row) = rows.next()? {
            let account: String = row.get(0)?;
            let account = parse(&account, "account id")?;
            if !accounts.contains(&account) {
                accounts.push(account);
            }
        }
        Ok(accounts)
    }

    /// Every document that belongs to a transaction: the transactions in the register's order, and
    /// each one's documents in the order they were added.
    pub fn document_links(&self) -> Result<Vec<DocumentLink>, StoreError> {
        let mut statement = self.conn.prepare(
            "SELECT t.id, t.post_date, t.description, d.id
               FROM txn_document l
               JOIN txn t ON t.id = l.txn_id
               JOIN document d ON d.id = l.document_id
              ORDER BY t.post_date, t.entered_at, t.id, d.added_at, d.id",
        )?;
        let mut rows = statement.query([])?;
        let mut links = Vec::new();
        while let Some(row) = rows.next()? {
            let (transaction, date): (String, String) = (row.get(0)?, row.get(1)?);
            let document: String = row.get(3)?;
            links.push(DocumentLink {
                transaction: parse(&transaction, "transaction id")?,
                date: parse(&date, "posting date")?,
                description: row.get(2)?,
                document: parse(&document, "document id")?,
            });
        }
        Ok(links)
    }

    /// How many documents each transaction that has any is linked to.
    pub fn transaction_document_counts(
        &self,
        only: Option<TransactionId>,
    ) -> Result<HashMap<String, u32>, StoreError> {
        let mut counts = HashMap::new();
        let mut statement = self.conn.prepare_cached(
            "SELECT txn_id, COUNT(*) FROM txn_document
              WHERE ?1 IS NULL OR txn_id = ?1
              GROUP BY txn_id",
        )?;
        let mut rows = statement.query([only.map(|id| id.to_string())])?;
        while let Some(row) = rows.next()? {
            let count: i64 = row.get(1)?;
            counts.insert(row.get(0)?, u32::try_from(count).unwrap_or(u32::MAX));
        }
        Ok(counts)
    }
}

fn read_document(row: &Row<'_>) -> Result<DocumentRow, StoreError> {
    let id: String = row.get(0)?;
    let kind: String = row.get(1)?;
    let state: String = row.get(2)?;
    let size: i64 = row.get(6)?;
    let issued_on: Option<String> = row.get(8)?;
    let due_on: Option<String> = row.get(9)?;
    let currency: Option<String> = row.get(12)?;
    let origin: String = row.get(16)?;
    let added_at: String = row.get(17)?;
    let superseded_by: Option<String> = row.get(19)?;
    let unknown = |what: &str, text: &str| StoreError::corrupt(format!("`{text}` is not a {what}"));
    Ok(DocumentRow {
        id: parse(&id, "document id")?,
        kind: DocumentKind::from_stored(&kind).ok_or_else(|| unknown("document kind", &kind))?,
        state: DocumentState::from_stored(&state)
            .ok_or_else(|| unknown("document state", &state))?,
        title: row.get(3)?,
        file_name: row.get(4)?,
        media_type: row.get(5)?,
        size: u64::try_from(size).unwrap_or_default(),
        hash: row.get(7)?,
        issued_on: issued_on
            .map(|date| parse(&date, "document date"))
            .transpose()?,
        due_on: due_on.map(|date| parse(&date, "due date")).transpose()?,
        supplier: row.get(10)?,
        number: row.get(11)?,
        currency: currency.map(|id| parse(&id, "currency id")).transpose()?,
        total: row.get::<_, Option<i64>>(13)?.map(Amount::from_minor),
        tax: row.get::<_, Option<i64>>(14)?.map(Amount::from_minor),
        notes: row.get(15)?,
        origin: DocumentOrigin::from_stored(&origin)
            .ok_or_else(|| unknown("document origin", &origin))?,
        added_at: parse(&added_at, "moment a document was added")?,
        added_by: row.get(18)?,
        superseded_by: superseded_by
            .map(|id| parse(&id, "document id"))
            .transpose()?,
    })
}
