//! Opening a book and writing to it.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use blake3::Hasher;
use books_domain::{Account, BookId, ChangeSetId, Commodity, CommodityId, Transaction};
use jiff::Timestamp;
use rusqlite::{Connection, OpenFlags, OptionalExtension, TransactionBehavior, params};

use crate::changes::{
    self, ChangeKind, ChangeRecord, ChangeSetRecord, Direction, NewChangeSet, Stamp,
    StoredChangeSet, Touched,
};
use crate::error::StoreError;
use crate::queries::Queries;
use crate::schema::{self, APPLICATION_ID, TRACKED_TABLES};

/// An open book.
pub struct Store {
    conn: Connection,
    dir: Option<PathBuf>,
}

/// The result of a write that went through.
#[derive(Debug)]
pub struct Committed<T> {
    /// Whatever the write's own code returned.
    pub value: T,
    /// The change set that recorded it, or `None` if the write altered nothing, in which
    /// case nothing was recorded either.
    pub change_set: Option<ChangeSetRecord>,
    pub touched: Vec<Touched>,
}

/// The result of an undo or a redo.
#[derive(Debug)]
pub struct Reverted {
    /// The change set that was reversed.
    pub target: ChangeSetRecord,
    /// The new change set that records the reversal.
    pub change_set: ChangeSetRecord,
    pub touched: Vec<Touched>,
}

impl Store {
    /// The database's file name inside a book folder.
    pub const DATABASE_FILE: &'static str = "book.db";

    /// Creates a new, empty book in `dir`, making the folder if need be.
    pub fn create(dir: &Path) -> Result<Self, StoreError> {
        let file = dir.join(Self::DATABASE_FILE);
        if file.exists() {
            return Err(StoreError::AlreadyExists {
                path: dir.to_owned(),
            });
        }
        fs::create_dir_all(dir).map_err(|source| StoreError::Io {
            path: dir.to_owned(),
            source,
        })?;
        let mut conn = Connection::open(&file)?;
        conn.pragma_update(None, "application_id", APPLICATION_ID)?;
        configure(&conn, true)?;
        schema::migrate(&mut conn)?;
        Ok(Self {
            conn,
            dir: Some(dir.to_owned()),
        })
    }

    /// Opens the book in `dir`, bringing its schema up to date first.
    pub fn open(dir: &Path) -> Result<Self, StoreError> {
        let not_a_book = || StoreError::NotABook {
            path: dir.to_owned(),
        };
        let file = dir.join(Self::DATABASE_FILE);
        if !file.is_file() {
            return Err(not_a_book());
        }
        let flags = OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX;
        let mut conn = Connection::open_with_flags(&file, flags)?;
        let application_id: i32 = conn
            .pragma_query_value(None, "application_id", |row| row.get(0))
            .map_err(|_| not_a_book())?;
        if application_id != APPLICATION_ID {
            return Err(not_a_book());
        }
        configure(&conn, true)?;
        schema::migrate(&mut conn)?;
        Ok(Self {
            conn,
            dir: Some(dir.to_owned()),
        })
    }

    /// A book that lives only in memory. For tests and for trying things out.
    pub fn in_memory() -> Result<Self, StoreError> {
        let mut conn = Connection::open_in_memory()?;
        conn.pragma_update(None, "application_id", APPLICATION_ID)?;
        configure(&conn, false)?;
        schema::migrate(&mut conn)?;
        Ok(Self { conn, dir: None })
    }

    /// The book's folder, or `None` for a book held in memory.
    pub fn dir(&self) -> Option<&Path> {
        self.dir.as_deref()
    }

    pub fn read(&self) -> Queries<'_> {
        Queries::new(&self.conn)
    }

    /// Makes one recorded change to the book.
    ///
    /// Everything `work` writes happens in a single database transaction together with the
    /// record of it. If `work` fails, or leaves a transaction out of balance, nothing is
    /// written at all. If `work` alters nothing, no change set is recorded.
    pub fn write<T, E>(
        &mut self,
        new: &NewChangeSet,
        work: impl FnOnce(&Writer<'_>) -> Result<T, E>,
    ) -> Result<Committed<T>, E>
    where
        E: From<StoreError>,
    {
        self.write_as(new, ChangeKind::Do, None, work)
    }

    /// Reverses the latest action still in effect. `None` if there is nothing to undo.
    pub fn undo(&mut self, stamp: &Stamp) -> Result<Option<Reverted>, StoreError> {
        let target = self.read().undo_target()?;
        self.revert(stamp, target, ChangeKind::Undo)
    }

    /// Reverses the latest undo. `None` if there is nothing to redo.
    pub fn redo(&mut self, stamp: &Stamp) -> Result<Option<Reverted>, StoreError> {
        let target = self.read().redo_target()?;
        self.revert(stamp, target, ChangeKind::Redo)
    }

    fn revert(
        &mut self,
        stamp: &Stamp,
        target: Option<ChangeSetRecord>,
        kind: ChangeKind,
    ) -> Result<Option<Reverted>, StoreError> {
        let Some(target) = target else {
            return Ok(None);
        };
        let changes = self.read().changes_of(target.id)?;
        // The reversal carries the command and detail of what it reverses, so the history
        // can say "Undo: Groceries" without looking anything up.
        let new = NewChangeSet {
            stamp: stamp.clone(),
            command: target.command.clone(),
            detail: target.detail.clone(),
        };
        let committed = self.write_as(&new, kind, Some(target.id), |writer| {
            // Last change first: splits come off before the transaction they hang from.
            for change in changes.iter().rev() {
                writer.apply(change, Direction::Inverse)?;
            }
            Ok::<_, StoreError>(())
        })?;
        let change_set = committed.change_set.ok_or_else(|| {
            StoreError::corrupt(format!("change set {} altered nothing", target.id))
        })?;
        Ok(Some(Reverted {
            target,
            change_set,
            touched: committed.touched,
        }))
    }

    fn write_as<T, E>(
        &mut self,
        new: &NewChangeSet,
        kind: ChangeKind,
        reverts: Option<ChangeSetId>,
        work: impl FnOnce(&Writer<'_>) -> Result<T, E>,
    ) -> Result<Committed<T>, E>
    where
        E: From<StoreError>,
    {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(StoreError::from)?;
        begin_change_set(&tx, new, kind, reverts)?;

        // If anything below fails, `tx` is dropped and the database rolls back, taking
        // the half-made change set with it.
        let value = work(&Writer { conn: &tx })?;

        match finish_change_set(&tx, new.stamp.id)? {
            None => {
                drop(tx);
                Ok(Committed {
                    value,
                    change_set: None,
                    touched: Vec::new(),
                })
            }
            Some((change_set, touched)) => {
                tx.commit().map_err(StoreError::from)?;
                Ok(Committed {
                    value,
                    change_set: Some(change_set),
                    touched,
                })
            }
        }
    }

    /// A fingerprint of the book's contents: every row of every table that makes up the
    /// book, but none of its history.
    ///
    /// Two copies of a book hold the same data exactly when their digests match. Tests use
    /// it to prove that undo restores a book exactly; sync will use it to prove that two
    /// devices have converged.
    pub fn content_digest(&self) -> Result<String, StoreError> {
        let mut hasher = Hasher::new();
        for table in TRACKED_TABLES {
            let columns = schema::column_names(&self.conn, table)?;
            let sql = format!(
                "SELECT {} FROM \"{table}\" ORDER BY id",
                schema::row_json("", &columns)
            );
            let mut statement = self.conn.prepare(&sql)?;
            let mut rows = statement.query([])?;
            hasher.update(table.as_bytes());
            hasher.update(&[0]);
            while let Some(row) = rows.next()? {
                let json: String = row.get(0)?;
                hasher.update(&(json.len() as u64).to_le_bytes());
                hasher.update(json.as_bytes());
            }
        }
        Ok(hasher.finalize().to_hex().to_string())
    }

    pub(crate) fn conn(&self) -> &Connection {
        &self.conn
    }
}

fn configure(conn: &Connection, on_disk: bool) -> Result<(), StoreError> {
    conn.busy_timeout(Duration::from_secs(5))?;
    conn.pragma_update(None, "foreign_keys", true)?;
    conn.pragma_update(None, "trusted_schema", false)?;
    if on_disk {
        // Write-ahead logging lets screens read while a write is in progress.
        let _mode: String =
            conn.pragma_update_and_check(None, "journal_mode", "WAL", |row| row.get(0))?;
        // A committed change survives a power cut. A ledger should not trade that for speed.
        conn.pragma_update(None, "synchronous", "FULL")?;
    }
    Ok(())
}

fn begin_change_set(
    conn: &Connection,
    new: &NewChangeSet,
    kind: ChangeKind,
    reverts: Option<ChangeSetId>,
) -> Result<(), StoreError> {
    let stamp = &new.stamp;
    let latest_hlc: Option<String> =
        conn.query_row("SELECT MAX(hlc) FROM change_set", [], |row| row.get(0))?;
    let hlc = changes::next_hlc(
        latest_hlc.as_deref(),
        stamp.at.as_millisecond(),
        &stamp.device_id,
    );
    let prev_hash: Option<String> = conn
        .query_row(
            "SELECT hash FROM change_set WHERE device_id = ?1 ORDER BY seq DESC LIMIT 1",
            [&stamp.device_id],
            |row| row.get::<_, Option<String>>(0),
        )
        .optional()?
        .flatten();

    let id = stamp.id.to_string();
    conn.execute(
        "INSERT INTO change_set
             (id, kind, reverts, command, detail, actor, device_id, hlc, created_at, prev_hash)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        params![
            id,
            kind.as_str(),
            reverts.map(|id| id.to_string()),
            new.command,
            new.detail,
            stamp.actor,
            stamp.device_id,
            hlc,
            stamp.at.to_string(),
            prev_hash,
        ],
    )?;
    conn.execute(
        "UPDATE change_context SET change_set_id = ?1 WHERE id = 1",
        [&id],
    )?;
    Ok(())
}

/// Checks, seals and closes the open change set. `None` if it altered nothing.
fn finish_change_set(
    conn: &Connection,
    id: ChangeSetId,
) -> Result<Option<(ChangeSetRecord, Vec<Touched>)>, StoreError> {
    let queries = Queries::new(conn);
    let changes = queries.changes_of(id)?;
    if changes.is_empty() {
        return Ok(None);
    }

    check_touched_transactions(conn, id)?;

    let id_text = id.to_string();
    let sql = format!(
        "SELECT {} FROM change_set WHERE id = ?1",
        StoredChangeSet::COLUMNS
    );
    let stored = conn.query_row(&sql, [&id_text], StoredChangeSet::from_row)?;
    let hash = changes::seal(&stored, &changes);
    conn.execute(
        "UPDATE change_set SET hash = ?1 WHERE id = ?2",
        params![hash, id_text],
    )?;
    conn.execute(
        "UPDATE change_context SET change_set_id = NULL WHERE id = 1",
        [],
    )?;

    let record = StoredChangeSet {
        hash: Some(hash),
        ..stored
    }
    .into_record()?;
    let touched = changes.iter().map(Touched::from).collect();
    Ok(Some((record, touched)))
}

/// The transactions a change set touched: any it inserted, altered or deleted, and any
/// whose splits it inserted, altered, deleted or moved away.
const TOUCHED_TRANSACTIONS: &str = "
    WITH touched (txn_id) AS (
        SELECT row_id FROM change WHERE change_set_id = ?1 AND tbl = 'txn'
        UNION
        SELECT json_extract(after, '$.txn_id') FROM change
         WHERE change_set_id = ?1 AND tbl = 'split' AND after IS NOT NULL
        UNION
        SELECT json_extract(before, '$.txn_id') FROM change
         WHERE change_set_id = ?1 AND tbl = 'split' AND before IS NOT NULL
    )";

/// The last line of defence for the ledger's rules. It runs inside the write, sees the
/// rows as they are about to be committed, and stops the commit if any transaction the
/// change set touched breaks a rule. Nothing that writes through the store can skip it.
fn check_touched_transactions(conn: &Connection, id: ChangeSetId) -> Result<(), StoreError> {
    let id = id.to_string();

    let totals = format!(
        "{TOUCHED_TRANSACTIONS}
         SELECT t.txn_id,
                (SELECT COUNT(*) FROM split s WHERE s.txn_id = t.txn_id),
                (SELECT COALESCE(SUM(s.value), 0) FROM split s WHERE s.txn_id = t.txn_id)
           FROM touched t
          WHERE EXISTS (SELECT 1 FROM txn x WHERE x.id = t.txn_id)
          ORDER BY t.txn_id"
    );
    let mut statement = conn.prepare(&totals)?;
    let mut rows = statement.query([&id])?;
    while let Some(row) = rows.next()? {
        let txn: String = row.get(0)?;
        let splits: i64 = row.get(1)?;
        let imbalance: i64 = row.get(2)?;
        if splits == 0 {
            return Err(StoreError::NoSplits { txn });
        }
        if imbalance != 0 {
            return Err(StoreError::Unbalanced { txn, imbalance });
        }
    }

    let rules = format!(
        "{TOUCHED_TRANSACTIONS}
         SELECT s.id,
                CASE
                    WHEN a.placeholder = 1 THEN 'placeholder'
                    WHEN a.commodity_id = x.currency_id THEN 'quantity'
                    ELSE 'sign'
                END
           FROM split s
           JOIN txn x ON x.id = s.txn_id
           JOIN account a ON a.id = s.account_id
          WHERE s.txn_id IN (SELECT txn_id FROM touched)
            AND (a.placeholder = 1
                 OR (a.commodity_id = x.currency_id AND s.quantity <> s.value)
                 OR (a.commodity_id <> x.currency_id
                     AND ((s.value > 0 AND s.quantity < 0) OR (s.value < 0 AND s.quantity > 0))))
          ORDER BY s.id
          LIMIT 1"
    );
    let broken = conn
        .query_row(&rules, [&id], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })
        .optional()?;
    if let Some((split, rule)) = broken {
        let rule = match rule.as_str() {
            "placeholder" => "it posts to a placeholder account",
            "quantity" => {
                "its quantity must equal its value, because its account holds the transaction's currency"
            }
            _ => "its value and quantity have opposite signs",
        };
        return Err(StoreError::BadSplit { split, rule });
    }
    Ok(())
}

/// The handle a write uses to alter the book. It exists only while a change set is open.
pub struct Writer<'tx> {
    conn: &'tx Connection,
}

impl Writer<'_> {
    /// Reads the book as this write currently sees it, its own uncommitted rows included.
    pub fn read(&self) -> Queries<'_> {
        Queries::new(self.conn)
    }

    pub fn insert_commodity(&self, commodity: &Commodity) -> Result<(), StoreError> {
        self.conn.execute(
            "INSERT INTO commodity (id, kind, code, name, scale) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                commodity.id.to_string(),
                commodity.kind.as_str(),
                commodity.code,
                commodity.name,
                commodity.scale.places(),
            ],
        )?;
        Ok(())
    }

    /// Writes the book's own record. A book has exactly one.
    pub fn insert_book(
        &self,
        id: BookId,
        name: &str,
        base_currency: CommodityId,
        created_at: Timestamp,
    ) -> Result<(), StoreError> {
        self.conn.execute(
            "INSERT INTO book (id, book_id, name, base_currency, created_at) VALUES (1, ?1, ?2, ?3, ?4)",
            params![id.to_string(), name, base_currency.to_string(), created_at.to_string()],
        )?;
        Ok(())
    }

    pub fn insert_account(&self, account: &Account, position: i64) -> Result<(), StoreError> {
        self.conn.execute(
            "INSERT INTO account
                 (id, parent_id, name, code, kind, commodity_id, placeholder, hidden, position)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                account.id.to_string(),
                account.parent.map(|parent| parent.to_string()),
                account.name,
                account.code,
                account.kind.as_str(),
                account.commodity.to_string(),
                account.placeholder,
                account.hidden,
                position,
            ],
        )?;
        Ok(())
    }

    /// Writes a transaction and its splits. Whether it balances is checked when the change
    /// set closes, not here.
    pub fn insert_transaction(
        &self,
        transaction: &Transaction,
        entered_at: Timestamp,
    ) -> Result<(), StoreError> {
        let id = transaction.id.to_string();
        self.conn.execute(
            "INSERT INTO txn (id, post_date, currency_id, description, number, entered_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                id,
                transaction.post_date.to_string(),
                transaction.currency.to_string(),
                transaction.description,
                transaction.number,
                entered_at.to_string(),
            ],
        )?;
        let mut insert_split = self.conn.prepare_cached(
            "INSERT INTO split (id, txn_id, account_id, position, value, quantity, memo, reconcile)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        )?;
        for (position, split) in transaction.splits.iter().enumerate() {
            insert_split.execute(params![
                split.id.to_string(),
                id,
                split.account.to_string(),
                position as i64,
                split.value.minor(),
                split.quantity.minor(),
                split.memo,
                split.reconcile.as_str(),
            ])?;
        }
        Ok(())
    }

    /// Applies a recorded change, forwards or in reverse. This is how undo works, and how
    /// one copy of a book will be brought up to date from another's history.
    pub fn apply(&self, change: &ChangeRecord, direction: Direction) -> Result<(), StoreError> {
        changes::apply(self.conn, change, direction)
    }
}
