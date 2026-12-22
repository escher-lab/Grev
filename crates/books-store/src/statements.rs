//! Imported statements, their lines in the inbox, the rules that file them, and the
//! layouts that read banks' CSV files: writing and reading them.

use std::collections::{HashMap, HashSet};

use books_domain::{
    AccountId, Amount, CsvLayoutId, Date, DocumentId, ReconcileState, RuleId, StatementId,
    StatementLineId, TransactionId,
};
use jiff::Timestamp;
use rusqlite::{OptionalExtension, Row, params};

use crate::error::StoreError;
use crate::queries::{Queries, parse};
use crate::store::Writer;

/// What has become of a statement line.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum LineState {
    /// In the inbox, waiting for the person.
    Waiting,
    /// Made into a new transaction.
    Entered,
    /// Linked to a transaction that was already in the book.
    Matched,
    /// Put aside.
    Dismissed,
}

impl LineState {
    pub const fn as_str(self) -> &'static str {
        match self {
            LineState::Waiting => "waiting",
            LineState::Entered => "entered",
            LineState::Matched => "matched",
            LineState::Dismissed => "dismissed",
        }
    }

    pub fn from_stored(text: &str) -> Option<Self> {
        match text {
            "waiting" => Some(LineState::Waiting),
            "entered" => Some(LineState::Entered),
            "matched" => Some(LineState::Matched),
            "dismissed" => Some(LineState::Dismissed),
            _ => None,
        }
    }
}

/// A saved way of reading one bank's CSV files.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct CsvLayoutRow {
    pub id: CsvLayoutId,
    pub name: String,
    /// The header row it recognises, as the statement reader writes it.
    pub header: String,
    /// The layout itself, as JSON.
    pub layout: String,
}

/// An imported statement.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct StatementRow {
    pub id: StatementId,
    pub account: AccountId,
    /// `ofx`, `qif`, `csv`, `camt` or `mt940`.
    pub format: String,
    pub file_name: String,
    pub file_hash: String,
    pub bank_account: Option<String>,
    pub layout: Option<CsvLayoutId>,
    pub starts_on: Option<Date>,
    pub ends_on: Option<Date>,
    /// In the account's commodity, debits positive.
    pub opening_balance: Option<Amount>,
    pub closing_balance: Option<Amount>,
    pub closing_date: Option<Date>,
    pub imported_at: Timestamp,
    /// The file as it was imported, kept as a document.
    pub document_id: Option<DocumentId>,
}

/// One line of an imported statement.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct StatementLineRow {
    pub id: StatementLineId,
    pub statement: StatementId,
    pub account: AccountId,
    pub position: i64,
    pub bank_id: Option<String>,
    pub fingerprint: String,
    pub post_date: Date,
    pub value_date: Option<Date>,
    /// In the account's commodity, debits positive.
    pub amount: Amount,
    pub payee: String,
    pub memo: String,
    pub number: Option<String>,
    pub kind: Option<String>,
    pub hint: Option<String>,
    pub chosen_account: Option<AccountId>,
    pub description: Option<String>,
    pub state: LineState,
    pub transaction: Option<TransactionId>,
}

/// A rule that files statement lines under an account.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct RuleRow {
    pub id: RuleId,
    pub position: i64,
    pub name: String,
    /// In the filter language.
    pub condition: String,
    pub from_account: Option<AccountId>,
    pub account: AccountId,
    pub description: Option<String>,
    pub enabled: bool,
}

/// How many of a statement's lines are in each state.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct LineCounts {
    pub waiting: i64,
    pub entered: i64,
    pub matched: i64,
    pub dismissed: i64,
}

/// A transaction in an account that is not yet reconciled there: what a statement line
/// may turn out to be.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct OpenEntry {
    pub transaction: TransactionId,
    pub post_date: Date,
    pub description: String,
    pub number: Option<String>,
    /// The memos of its splits in the account.
    pub memo: String,
    /// What it did to the account, in the account's commodity, debits positive.
    pub quantity: Amount,
    /// The least reconciled of its splits in the account.
    pub state: ReconcileState,
}

/// A transaction's words and the accounts it moved money between, which is what the inbox
/// learns from.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct TransactionWords {
    pub transaction: TransactionId,
    pub post_date: Date,
    pub description: String,
    /// Its splits' memos, joined.
    pub memo: String,
    /// Each account it posts to, in the order of its splits, with what it did there in the
    /// account's commodity, debits positive.
    pub postings: Vec<(AccountId, Amount)>,
}

// ---------------------------------------------------------------------------------------
// Writing
// ---------------------------------------------------------------------------------------

impl Writer<'_> {
    pub fn insert_csv_layout(&self, row: &CsvLayoutRow) -> Result<(), StoreError> {
        self.conn.execute(
            "INSERT INTO csv_layout (id, name, header, layout) VALUES (?1, ?2, ?3, ?4)",
            params![row.id.to_string(), row.name, row.header, row.layout],
        )?;
        Ok(())
    }

    pub fn update_csv_layout(&self, row: &CsvLayoutRow) -> Result<(), StoreError> {
        let updated = self.conn.execute(
            "UPDATE csv_layout SET name = ?2, header = ?3, layout = ?4 WHERE id = ?1",
            params![row.id.to_string(), row.name, row.header, row.layout],
        )?;
        expect_one(updated, "CSV layout", row.id)
    }

    pub fn delete_csv_layout(&self, id: CsvLayoutId) -> Result<(), StoreError> {
        let deleted = self
            .conn
            .execute("DELETE FROM csv_layout WHERE id = ?1", [id.to_string()])?;
        expect_one(deleted, "CSV layout", id)
    }

    pub fn insert_statement(&self, row: &StatementRow) -> Result<(), StoreError> {
        self.conn.execute(
            "INSERT INTO statement
                 (id, account_id, format, file_name, file_hash, bank_account, layout_id,
                  starts_on, ends_on, opening_balance, closing_balance, closing_date,
                  imported_at, document_id)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
            params![
                row.id.to_string(),
                row.account.to_string(),
                row.format,
                row.file_name,
                row.file_hash,
                row.bank_account,
                row.layout.map(|id| id.to_string()),
                row.starts_on.map(|date| date.to_string()),
                row.ends_on.map(|date| date.to_string()),
                row.opening_balance.map(Amount::minor),
                row.closing_balance.map(Amount::minor),
                row.closing_date.map(|date| date.to_string()),
                row.imported_at.to_string(),
                row.document_id.map(|id| id.to_string()),
            ],
        )?;
        Ok(())
    }

    pub fn insert_statement_line(&self, row: &StatementLineRow) -> Result<(), StoreError> {
        self.conn
            .prepare_cached(
                "INSERT INTO statement_line
                     (id, statement_id, account_id, position, bank_id, fingerprint, post_date,
                      value_date, amount, payee, memo, number, kind, hint, chosen_account_id,
                      description, state, txn_id)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16,
                         ?17, ?18)",
            )?
            .execute(params![
                row.id.to_string(),
                row.statement.to_string(),
                row.account.to_string(),
                row.position,
                row.bank_id,
                row.fingerprint,
                row.post_date.to_string(),
                row.value_date.map(|date| date.to_string()),
                row.amount.minor(),
                row.payee,
                row.memo,
                row.number,
                row.kind,
                row.hint,
                row.chosen_account.map(|id| id.to_string()),
                row.description,
                row.state.as_str(),
                row.transaction.map(|id| id.to_string()),
            ])?;
        Ok(())
    }

    /// Records what became of a line: entered or matched to a transaction, dismissed, or
    /// back in the inbox.
    pub fn settle_line(
        &self,
        id: StatementLineId,
        state: LineState,
        transaction: Option<TransactionId>,
    ) -> Result<(), StoreError> {
        let updated = self
            .conn
            .prepare_cached("UPDATE statement_line SET state = ?2, txn_id = ?3 WHERE id = ?1")?
            .execute(params![
                id.to_string(),
                state.as_str(),
                transaction.map(|id| id.to_string())
            ])?;
        expect_one(updated, "statement line", id)
    }

    /// Records the account and wording the person chose for a line before entering it.
    pub fn choose_for_line(
        &self,
        id: StatementLineId,
        account: Option<AccountId>,
        description: Option<&str>,
    ) -> Result<(), StoreError> {
        let updated = self
            .conn
            .prepare_cached(
                "UPDATE statement_line SET chosen_account_id = ?2, description = ?3 WHERE id = ?1",
            )?
            .execute(params![
                id.to_string(),
                account.map(|id| id.to_string()),
                description
            ])?;
        expect_one(updated, "statement line", id)
    }

    /// Marks a transaction's splits in an account cleared, where they are not yet: a
    /// statement has shown it. Splits already cleared or reconciled stay as they are.
    pub fn mark_cleared(
        &self,
        transaction: TransactionId,
        account: AccountId,
    ) -> Result<usize, StoreError> {
        // The transaction's own few splits are read, not every split in the account, which
        // in a busy account is a hundred thousand: `+` keeps SQLite off the account's
        // indexes.
        Ok(self
            .conn
            .prepare_cached(
                "UPDATE split SET reconcile = 'c'
                  WHERE txn_id = ?1 AND +account_id = ?2 AND +reconcile = 'n'",
            )?
            .execute(params![transaction.to_string(), account.to_string()])?)
    }

    /// Puts every line entered as, or matched to, a transaction back in the inbox. A
    /// transaction is about to be deleted, and no line may be left pointing at it.
    pub(crate) fn release_lines(&self, transaction: &str) -> Result<usize, StoreError> {
        Ok(self
            .conn
            .prepare_cached(
                "UPDATE statement_line SET state = 'waiting', txn_id = NULL WHERE txn_id = ?1",
            )?
            .execute([transaction])?)
    }

    pub fn insert_rule(&self, row: &RuleRow) -> Result<(), StoreError> {
        self.conn.execute(
            "INSERT INTO rule
                 (id, position, name, condition, from_account_id, account_id, description, enabled)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                row.id.to_string(),
                row.position,
                row.name,
                row.condition,
                row.from_account.map(|id| id.to_string()),
                row.account.to_string(),
                row.description,
                row.enabled,
            ],
        )?;
        Ok(())
    }

    pub fn update_rule(&self, row: &RuleRow) -> Result<(), StoreError> {
        let updated = self.conn.execute(
            "UPDATE rule SET position = ?2, name = ?3, condition = ?4, from_account_id = ?5,
                             account_id = ?6, description = ?7, enabled = ?8
              WHERE id = ?1",
            params![
                row.id.to_string(),
                row.position,
                row.name,
                row.condition,
                row.from_account.map(|id| id.to_string()),
                row.account.to_string(),
                row.description,
                row.enabled,
            ],
        )?;
        expect_one(updated, "rule", row.id)
    }

    pub fn delete_rule(&self, id: RuleId) -> Result<(), StoreError> {
        let deleted = self
            .conn
            .execute("DELETE FROM rule WHERE id = ?1", [id.to_string()])?;
        expect_one(deleted, "rule", id)
    }
}

fn expect_one(changed: usize, what: &'static str, id: impl ToString) -> Result<(), StoreError> {
    if changed == 1 {
        Ok(())
    } else {
        Err(StoreError::NotFound {
            what,
            id: id.to_string(),
        })
    }
}

// ---------------------------------------------------------------------------------------
// Reading
// ---------------------------------------------------------------------------------------

const STATEMENT_COLUMNS: &str = "id, account_id, format, file_name, file_hash, bank_account,
     layout_id, starts_on, ends_on, opening_balance, closing_balance, closing_date,
     imported_at, document_id";

const LINE_COLUMNS: &str = "id, statement_id, account_id, position, bank_id, fingerprint,
     post_date, value_date, amount, payee, memo, number, kind, hint, chosen_account_id,
     description, state, txn_id";

const RULE_COLUMNS: &str =
    "id, position, name, condition, from_account_id, account_id, description, enabled";

impl Queries<'_> {
    pub fn csv_layouts(&self) -> Result<Vec<CsvLayoutRow>, StoreError> {
        let mut statement = self.conn.prepare(
            "SELECT id, name, header, layout FROM csv_layout ORDER BY name COLLATE NOCASE, id",
        )?;
        let mut rows = statement.query([])?;
        let mut layouts = Vec::new();
        while let Some(row) = rows.next()? {
            layouts.push(read_layout(row)?);
        }
        Ok(layouts)
    }

    pub fn csv_layout(&self, id: CsvLayoutId) -> Result<Option<CsvLayoutRow>, StoreError> {
        self.conn
            .query_row(
                "SELECT id, name, header, layout FROM csv_layout WHERE id = ?1",
                [id.to_string()],
                |row| Ok(read_layout(row)),
            )
            .optional()?
            .transpose()
    }

    /// Every statement, newest first, with how many of its lines are in each state.
    pub fn statements(&self) -> Result<Vec<(StatementRow, LineCounts)>, StoreError> {
        let mut counts: HashMap<String, LineCounts> = HashMap::new();
        let mut statement = self.conn.prepare(
            "SELECT statement_id, state, COUNT(*) FROM statement_line GROUP BY statement_id, state",
        )?;
        let mut rows = statement.query([])?;
        while let Some(row) = rows.next()? {
            let id: String = row.get(0)?;
            let state: String = row.get(1)?;
            let count: i64 = row.get(2)?;
            let entry = counts.entry(id).or_default();
            match LineState::from_stored(&state) {
                Some(LineState::Waiting) => entry.waiting += count,
                Some(LineState::Entered) => entry.entered += count,
                Some(LineState::Matched) => entry.matched += count,
                Some(LineState::Dismissed) => entry.dismissed += count,
                None => return Err(unknown_state(&state)),
            }
        }
        let found = self.statements_where("1 = 1 ORDER BY imported_at DESC, id DESC", [])?;
        Ok(found
            .into_iter()
            .map(|row| {
                let counts = counts.remove(&row.id.to_string()).unwrap_or_default();
                (row, counts)
            })
            .collect())
    }

    pub fn statement(&self, id: StatementId) -> Result<Option<StatementRow>, StoreError> {
        Ok(self.statements_where("id = ?1", [id.to_string()])?.pop())
    }

    /// Statements imported from a file with this hash: the same file, brought in before.
    pub fn statements_with_hash(&self, hash: &str) -> Result<Vec<StatementRow>, StoreError> {
        self.statements_where("file_hash = ?1 ORDER BY imported_at DESC", [hash])
    }

    /// The latest statement whose file named the bank account this way.
    pub fn latest_statement_naming(
        &self,
        bank_account: &str,
    ) -> Result<Option<StatementRow>, StoreError> {
        Ok(self
            .statements_where(
                "bank_account = ?1 ORDER BY imported_at DESC LIMIT 1",
                [bank_account],
            )?
            .pop())
    }

    /// The latest statement read with this CSV layout.
    pub fn latest_statement_read_with(
        &self,
        layout: CsvLayoutId,
    ) -> Result<Option<StatementRow>, StoreError> {
        Ok(self
            .statements_where(
                "layout_id = ?1 ORDER BY imported_at DESC LIMIT 1",
                [layout.to_string()],
            )?
            .pop())
    }

    pub(crate) fn statements_where<P: rusqlite::Params>(
        &self,
        condition: &str,
        params: P,
    ) -> Result<Vec<StatementRow>, StoreError> {
        let sql = format!("SELECT {STATEMENT_COLUMNS} FROM statement WHERE {condition}");
        let mut statement = self.conn.prepare(&sql)?;
        let mut rows = statement.query(params)?;
        let mut found = Vec::new();
        while let Some(row) = rows.next()? {
            found.push(read_statement(row)?);
        }
        Ok(found)
    }

    pub fn statement_line(
        &self,
        id: StatementLineId,
    ) -> Result<Option<StatementLineRow>, StoreError> {
        Ok(self.lines_where("id = ?1", [id.to_string()])?.pop())
    }

    /// A statement's lines, in the file's order.
    pub fn statement_lines(
        &self,
        statement: StatementId,
    ) -> Result<Vec<StatementLineRow>, StoreError> {
        self.lines_where(
            "statement_id = ?1 ORDER BY position",
            [statement.to_string()],
        )
    }

    /// Every line in a state, in one account or all, by date.
    pub fn lines_in_state(
        &self,
        state: LineState,
        account: Option<AccountId>,
    ) -> Result<Vec<StatementLineRow>, StoreError> {
        match (state, account) {
            // The inbox itself, read through its own index.
            (LineState::Waiting, Some(account)) => self.lines_where(
                "account_id = ?1 AND state = 'waiting' ORDER BY post_date, statement_id, position",
                [account.to_string()],
            ),
            (state, Some(account)) => self.lines_where(
                "account_id = ?1 AND state = ?2 ORDER BY post_date, statement_id, position",
                params![account.to_string(), state.as_str()],
            ),
            (state, None) => self.lines_where(
                "state = ?1 ORDER BY post_date, statement_id, position",
                [state.as_str()],
            ),
        }
    }

    /// An account's lines with dates in a range, whatever has become of them.
    pub fn lines_between(
        &self,
        account: AccountId,
        from: Date,
        to: Date,
    ) -> Result<Vec<StatementLineRow>, StoreError> {
        self.lines_where(
            "account_id = ?1 AND post_date >= ?2 AND post_date <= ?3",
            params![account.to_string(), from.to_string(), to.to_string()],
        )
    }

    /// The bank ids and fingerprints of every line ever imported into an account.
    pub fn line_keys(
        &self,
        account: AccountId,
    ) -> Result<(HashSet<String>, HashSet<String>), StoreError> {
        let mut statement = self.conn.prepare_cached(
            "SELECT bank_id, fingerprint FROM statement_line WHERE account_id = ?1",
        )?;
        let mut rows = statement.query([account.to_string()])?;
        let mut ids = HashSet::new();
        let mut fingerprints = HashSet::new();
        while let Some(row) = rows.next()? {
            if let Some(id) = row.get::<_, Option<String>>(0)? {
                ids.insert(id);
            }
            fingerprints.insert(row.get(1)?);
        }
        Ok((ids, fingerprints))
    }

    /// The transactions that lines in an account have been entered as or matched to.
    pub fn linked_transactions(
        &self,
        account: AccountId,
    ) -> Result<HashSet<TransactionId>, StoreError> {
        let mut statement = self.conn.prepare_cached(
            "SELECT DISTINCT txn_id FROM statement_line WHERE account_id = ?1 AND txn_id IS NOT NULL",
        )?;
        let mut rows = statement.query([account.to_string()])?;
        let mut found = HashSet::new();
        while let Some(row) = rows.next()? {
            let id: String = row.get(0)?;
            found.insert(parse(&id, "transaction id")?);
        }
        Ok(found)
    }

    fn lines_where<P: rusqlite::Params>(
        &self,
        condition: &str,
        params: P,
    ) -> Result<Vec<StatementLineRow>, StoreError> {
        let sql = format!("SELECT {LINE_COLUMNS} FROM statement_line WHERE {condition}");
        let mut statement = self.conn.prepare_cached(&sql)?;
        let mut rows = statement.query(params)?;
        let mut found = Vec::new();
        while let Some(row) = rows.next()? {
            found.push(read_line(row)?);
        }
        Ok(found)
    }

    /// Every rule, in the order they are tried.
    pub fn rules(&self) -> Result<Vec<RuleRow>, StoreError> {
        self.rules_where("1 = 1 ORDER BY position, id", [])
    }

    pub fn rule(&self, id: RuleId) -> Result<Option<RuleRow>, StoreError> {
        Ok(self.rules_where("id = ?1", [id.to_string()])?.pop())
    }

    fn rules_where<P: rusqlite::Params>(
        &self,
        condition: &str,
        params: P,
    ) -> Result<Vec<RuleRow>, StoreError> {
        let sql = format!("SELECT {RULE_COLUMNS} FROM rule WHERE {condition}");
        let mut statement = self.conn.prepare(&sql)?;
        let mut rows = statement.query(params)?;
        let mut found = Vec::new();
        while let Some(row) = rows.next()? {
            let id: String = row.get(0)?;
            let from: Option<String> = row.get(4)?;
            let account: String = row.get(5)?;
            found.push(RuleRow {
                id: parse(&id, "rule id")?,
                position: row.get(1)?,
                name: row.get(2)?,
                condition: row.get(3)?,
                from_account: from
                    .as_deref()
                    .map(|id| parse(id, "account id"))
                    .transpose()?,
                account: parse(&account, "account id")?,
                description: row.get(6)?,
                enabled: row.get(7)?,
            });
        }
        Ok(found)
    }

    /// The transactions in an account, dated in a range, whose splits there are not yet
    /// reconciled.
    pub fn open_entries(
        &self,
        account: AccountId,
        from: Date,
        to: Date,
    ) -> Result<Vec<OpenEntry>, StoreError> {
        let (account, from, to) = (account.to_string(), from.to_string(), to.to_string());
        // Read one of two ways. Usually through the account's unreconciled splits, by the index
        // that holds just those, however many reconciled ones it has. But an account seldom or
        // never reconciled may have a hundred thousand, and then through the transactions in
        // the dates, each with all its splits, when there are under half as many. Both are
        // counted from their indexes alone, the splits only as far as that needs.
        let in_dates: i64 = self
            .conn
            .prepare_cached("SELECT count(*) FROM txn WHERE post_date >= ?1 AND post_date <= ?2")?
            .query_row(params![from, to], |row| row.get(0))?;
        let unreconciled: i64 = self
            .conn
            .prepare_cached(
                "SELECT count(*) FROM (SELECT 1 FROM split INDEXED BY split_unreconciled
                  WHERE account_id = ?1 AND reconcile <> 'y' LIMIT ?2)",
            )?
            .query_row(params![account, 2 * in_dates + 1], |row| row.get(0))?;
        let route = if 2 * in_dates < unreconciled {
            "FROM txn t INDEXED BY txn_order
             CROSS JOIN split s INDEXED BY split_txn ON s.txn_id = t.id"
        } else {
            "FROM split s INDEXED BY split_unreconciled
             JOIN txn t ON t.id = s.txn_id"
        };
        let mut statement = self.conn.prepare_cached(&format!(
            "SELECT s.txn_id, t.post_date, t.description, t.number, SUM(s.quantity),
                    COALESCE(GROUP_CONCAT(NULLIF(s.memo, ''), ' · '), ''),
                    MIN(CASE s.reconcile WHEN 'n' THEN 0 WHEN 'c' THEN 1 ELSE 2 END)
               {route}
              WHERE s.account_id = ?1 AND s.reconcile <> 'y'
                AND t.post_date >= ?2 AND t.post_date <= ?3
              GROUP BY s.txn_id
              ORDER BY s.txn_id"
        ))?;
        let mut rows = statement.query(params![account, from, to])?;
        let mut found = Vec::new();
        while let Some(row) = rows.next()? {
            let id: String = row.get(0)?;
            let date: String = row.get(1)?;
            found.push(OpenEntry {
                transaction: parse(&id, "transaction id")?,
                post_date: parse(&date, "posting date")?,
                description: row.get(2)?,
                number: row.get(3)?,
                quantity: Amount::from_minor(row.get(4)?),
                memo: row.get(5)?,
                state: match row.get::<_, i64>(6)? {
                    0 => ReconcileState::Unreconciled,
                    1 => ReconcileState::Cleared,
                    _ => ReconcileState::Reconciled,
                },
            });
        }
        Ok(found)
    }

    /// Every transaction's words and accounts, in no particular order.
    pub fn transaction_words(&self) -> Result<Vec<TransactionWords>, StoreError> {
        // Each table is read in its own order, which is quickest: the transactions, then each
        // split into its own. Ids are parsed from the text where SQLite holds it and kept as
        // ids, not copied and kept as text, which halves the time 300,000 splits take.
        let mut found: Vec<TransactionWords> = Vec::new();
        let mut place: HashMap<TransactionId, usize> = HashMap::new();
        let mut statement = self
            .conn
            .prepare("SELECT id, post_date, description FROM txn")?;
        let mut rows = statement.query([])?;
        while let Some(row) = rows.next()? {
            let transaction: TransactionId = parse(text(row, 0)?, "transaction id")?;
            place.insert(transaction, found.len());
            found.push(TransactionWords {
                transaction,
                post_date: parse(text(row, 1)?, "posting date")?,
                description: row.get(2)?,
                memo: String::new(),
                postings: Vec::new(),
            });
        }
        let mut statement = self
            .conn
            .prepare("SELECT txn_id, account_id, memo, quantity FROM split")?;
        let mut rows = statement.query([])?;
        while let Some(row) = rows.next()? {
            let txn: TransactionId = parse(text(row, 0)?, "transaction id")?;
            let Some(&at) = place.get(&txn) else {
                continue;
            };
            let account: AccountId = parse(text(row, 1)?, "account id")?;
            let memo = text(row, 2)?;
            let quantity: i64 = row.get(3)?;
            let words = &mut found[at];
            match words.postings.iter_mut().find(|(seen, _)| *seen == account) {
                Some((_, total)) => {
                    *total = Amount::from_minor(total.minor().saturating_add(quantity));
                }
                None => words.postings.push((account, Amount::from_minor(quantity))),
            }
            if !memo.is_empty() {
                if !words.memo.is_empty() {
                    words.memo.push(' ');
                }
                words.memo.push_str(memo);
            }
        }
        Ok(found)
    }

    /// One transaction's words and accounts, or `None` if it no longer exists.
    pub fn transaction_words_of(
        &self,
        id: TransactionId,
    ) -> Result<Option<TransactionWords>, StoreError> {
        let Some(stored) = self.transaction(id)? else {
            return Ok(None);
        };
        let transaction = stored.transaction;
        let mut postings: Vec<(AccountId, Amount)> = Vec::new();
        let mut memos: Vec<&str> = Vec::new();
        for split in &transaction.splits {
            match postings.iter_mut().find(|(seen, _)| *seen == split.account) {
                Some((_, total)) => {
                    *total =
                        Amount::from_minor(total.minor().saturating_add(split.quantity.minor()));
                }
                None => postings.push((split.account, split.quantity)),
            }
            if !split.memo.is_empty() {
                memos.push(&split.memo);
            }
        }
        Ok(Some(TransactionWords {
            transaction: id,
            post_date: transaction.post_date,
            description: transaction.description.clone(),
            memo: memos.join(" "),
            postings,
        }))
    }

    /// How many lines wait in the inbox, in one account or in all of them. Counted from the
    /// index of waiting lines, so asking costs next to nothing however much has been imported.
    pub fn waiting_lines(&self, account: Option<AccountId>) -> Result<i64, StoreError> {
        let count = match account {
            Some(account) => self.conn.query_row(
                "SELECT count(*) FROM statement_line WHERE account_id = ?1 AND state = 'waiting'",
                [account.to_string()],
                |row| row.get(0),
            )?,
            None => self.conn.query_row(
                "SELECT count(*) FROM statement_line WHERE state = 'waiting'",
                [],
                |row| row.get(0),
            )?,
        };
        Ok(count)
    }

    /// An account's balance at the end of a day: the sum of its splits dated then or
    /// before, in its own commodity, debits positive. The kept monthly totals give the months
    /// before the day's month, and the splits the days of it, so the cost does not grow with
    /// the account's history.
    pub fn balance_on(&self, account: AccountId, date: Date) -> Result<Amount, StoreError> {
        let month = format!("{:04}-{:02}", date.year(), date.month());
        // The + keeps SQLite from searching all the account's splits for each transaction of
        // the month, rather than that transaction's own few.
        let total: i64 = self.conn.query_row(
            "SELECT COALESCE((SELECT SUM(quantity) FROM account_month
                               WHERE account_id = ?1 AND month < ?3), 0)
                  + COALESCE((SELECT SUM(s.quantity)
                                FROM txn t CROSS JOIN split s ON s.txn_id = t.id
                               WHERE t.post_date BETWEEN ?4 AND ?2 AND +s.account_id = ?1), 0)",
            params![
                account.to_string(),
                date.to_string(),
                month,
                date.first_of_month().to_string(),
            ],
            |row| row.get(0),
        )?;
        Ok(Amount::from_minor(total))
    }
}

/// A column of text, read where SQLite holds it rather than copied.
fn text<'r>(row: &'r Row<'_>, index: usize) -> Result<&'r str, StoreError> {
    Ok(row
        .get_ref(index)?
        .as_str()
        .map_err(rusqlite::Error::from)?)
}

fn unknown_state(text: &str) -> StoreError {
    StoreError::corrupt(format!("`{text}` is not a statement line's state"))
}

fn read_layout(row: &Row<'_>) -> Result<CsvLayoutRow, StoreError> {
    let id: String = row.get(0)?;
    Ok(CsvLayoutRow {
        id: parse(&id, "CSV layout id")?,
        name: row.get(1)?,
        header: row.get(2)?,
        layout: row.get(3)?,
    })
}

fn optional_date(text: Option<String>, what: &str) -> Result<Option<Date>, StoreError> {
    text.as_deref().map(|text| parse(text, what)).transpose()
}

fn read_statement(row: &Row<'_>) -> Result<StatementRow, StoreError> {
    let id: String = row.get(0)?;
    let account: String = row.get(1)?;
    let layout: Option<String> = row.get(6)?;
    let imported: String = row.get(12)?;
    Ok(StatementRow {
        id: parse(&id, "statement id")?,
        account: parse(&account, "account id")?,
        format: row.get(2)?,
        file_name: row.get(3)?,
        file_hash: row.get(4)?,
        bank_account: row.get(5)?,
        layout: layout
            .as_deref()
            .map(|id| parse(id, "CSV layout id"))
            .transpose()?,
        starts_on: optional_date(row.get(7)?, "statement start")?,
        ends_on: optional_date(row.get(8)?, "statement end")?,
        opening_balance: row.get::<_, Option<i64>>(9)?.map(Amount::from_minor),
        closing_balance: row.get::<_, Option<i64>>(10)?.map(Amount::from_minor),
        closing_date: optional_date(row.get(11)?, "closing date")?,
        imported_at: parse(&imported, "import time")?,
        document_id: row
            .get::<_, Option<String>>(13)?
            .map(|id| parse(&id, "document id"))
            .transpose()?,
    })
}

fn read_line(row: &Row<'_>) -> Result<StatementLineRow, StoreError> {
    let id: String = row.get(0)?;
    let statement: String = row.get(1)?;
    let account: String = row.get(2)?;
    let date: String = row.get(6)?;
    let chosen: Option<String> = row.get(14)?;
    let state: String = row.get(16)?;
    let transaction: Option<String> = row.get(17)?;
    Ok(StatementLineRow {
        id: parse(&id, "statement line id")?,
        statement: parse(&statement, "statement id")?,
        account: parse(&account, "account id")?,
        position: row.get(3)?,
        bank_id: row.get(4)?,
        fingerprint: row.get(5)?,
        post_date: parse(&date, "posting date")?,
        value_date: optional_date(row.get(7)?, "value date")?,
        amount: Amount::from_minor(row.get(8)?),
        payee: row.get(9)?,
        memo: row.get(10)?,
        number: row.get(11)?,
        kind: row.get(12)?,
        hint: row.get(13)?,
        chosen_account: chosen
            .as_deref()
            .map(|id| parse(id, "account id"))
            .transpose()?,
        description: row.get(15)?,
        state: LineState::from_stored(&state).ok_or_else(|| unknown_state(&state))?,
        transaction: transaction
            .as_deref()
            .map(|id| parse(id, "transaction id"))
            .transpose()?,
    })
}
