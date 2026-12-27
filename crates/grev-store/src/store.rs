//! Opening a book and writing to it.

use std::collections::{BTreeSet, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use blake3::Hasher;
use grev_domain::{
    Account, AccountId, BookId, ChangeSetId, Commodity, CommodityId, PartyId, ReconcileState,
    Transaction, TransactionId,
};
use jiff::Timestamp;
use rusqlite::config::DbConfig;
use rusqlite::{Connection, OpenFlags, OptionalExtension, TransactionBehavior, params};

use crate::changes::{
    self, ChangeKind, ChangeRecord, ChangeSetRecord, Direction, NewChangeSet, Stamp,
    StoredChangeSet,
};
use crate::copies::{self, KeptCopy};
use crate::error::StoreError;
use crate::originals::Originals;
use crate::queries::Queries;
use crate::schema::{self, APPLICATION_ID, SCHEMA_VERSION, TRACKED_TABLES};

/// An open book.
pub struct Store {
    conn: Connection,
    dir: Option<PathBuf>,
    /// Where its documents' originals are kept.
    originals: Originals,
    /// The book as it was before this opening upgraded it, if it did.
    before_upgrade: Option<KeptCopy>,
}

/// The result of a write that went through.
#[derive(Debug)]
pub struct Committed<T> {
    /// Whatever the write's own code returned.
    pub value: T,
    /// The change set that recorded it, or `None` if the write altered nothing, in which
    /// case nothing was recorded either.
    pub change_set: Option<ChangeSetRecord>,
    /// The tables the write altered, in the order it first altered them.
    pub tables: Vec<String>,
    /// How many rows it altered.
    pub changes: u64,
}

/// The result of an undo or a redo.
#[derive(Debug)]
pub struct Reverted {
    /// The change set that was reversed.
    pub target: ChangeSetRecord,
    /// The new change set that records the reversal.
    pub change_set: ChangeSetRecord,
    pub tables: Vec<String>,
    pub changes: u64,
}

/// What closing a change set found.
struct Closed {
    record: ChangeSetRecord,
    tables: Vec<String>,
    changes: u64,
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
        set_aside_in_memory(&conn)?;
        Ok(Self::on_disk(conn, dir))
    }

    /// Opens the book in `dir`, bringing its schema up to date first.
    ///
    /// A book of an older schema is copied before that, under the time `now`. If no copy can be
    /// made it is not upgraded, and does not open. A going back to a copy that was stopped part
    /// way is settled first of all.
    pub fn open(dir: &Path, now: Timestamp) -> Result<Self, StoreError> {
        copies::settle(dir)?;
        let mut conn = connect(dir)?;
        let schema: i32 = conn.pragma_query_value(None, "user_version", |row| row.get(0))?;
        let before_upgrade = if (1..SCHEMA_VERSION).contains(&schema) {
            Some(copies::before_upgrade(&conn, dir, now)?)
        } else {
            None
        };
        schema::migrate(&mut conn)?;
        set_aside_in_memory(&conn)?;
        Ok(Self {
            before_upgrade,
            ..Self::on_disk(conn, dir)
        })
    }

    /// Opens the book in `dir` a second time, beside whoever has it open, only to read it: as it
    /// stands at this moment, whatever is written to it meanwhile.
    pub fn open_to_read(dir: &Path) -> Result<Self, StoreError> {
        let conn = connect(dir)?;
        let found: i32 = conn.pragma_query_value(None, "user_version", |row| row.get(0))?;
        if found != SCHEMA_VERSION {
            return Err(StoreError::NewerSchema {
                found,
                supported: SCHEMA_VERSION,
            });
        }
        set_aside_in_memory(&conn)?;
        conn.pragma_update(None, "query_only", true)?;
        // One transaction for as long as it is open. Its first read is what fixes the moment.
        conn.execute_batch("BEGIN")?;
        conn.query_row("SELECT COUNT(*) FROM book", [], |_| Ok(()))?;
        Ok(Self::on_disk(conn, dir))
    }

    fn on_disk(conn: Connection, dir: &Path) -> Self {
        Self {
            conn,
            dir: Some(dir.to_owned()),
            originals: Originals::in_book(dir),
            before_upgrade: None,
        }
    }

    /// A book that lives only in memory. For tests and for trying things out.
    pub fn in_memory() -> Result<Self, StoreError> {
        let mut conn = Connection::open_in_memory()?;
        conn.pragma_update(None, "application_id", APPLICATION_ID)?;
        configure(&conn, false)?;
        schema::migrate(&mut conn)?;
        Ok(Self {
            conn,
            dir: None,
            originals: Originals::in_memory(),
            before_upgrade: None,
        })
    }

    /// The book's folder, or `None` for a book held in memory.
    pub fn dir(&self) -> Option<&Path> {
        self.dir.as_deref()
    }

    /// The copy made of the book as it was, where opening it upgraded it.
    pub fn before_upgrade(&self) -> Option<&KeptCopy> {
        self.before_upgrade.as_ref()
    }

    pub fn read(&self) -> Queries<'_> {
        Queries::new(&self.conn)
    }

    /// Where the book's documents' originals are kept.
    pub fn originals(&self) -> &Originals {
        &self.originals
    }

    /// What stops whatever this is reading or writing, from another thread. It then fails, as an
    /// interrupted statement does.
    pub fn interrupter(&self) -> impl Fn() + Send + Sync + 'static {
        let handle = self.conn.get_interrupt_handle();
        move || handle.interrupt()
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
        let changes = self.read().changes_in_set(target.seq)?;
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
            tables: committed.tables,
            changes: committed.changes,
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
        let set = begin_change_set(&tx, new, kind, reverts)?;

        // If anything below fails, `tx` is dropped and the database rolls back, taking
        // the half-made change set with it.
        let value = work(&Writer { conn: &tx })?;

        match finish_change_set(&tx, set)? {
            None => {
                drop(tx);
                Ok(Committed {
                    value,
                    change_set: None,
                    tables: Vec::new(),
                    changes: 0,
                })
            }
            Some(closed) => {
                tx.commit().map_err(StoreError::from)?;
                Ok(Committed {
                    value,
                    change_set: Some(closed.record),
                    tables: closed.tables,
                    changes: closed.changes,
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

/// Opens the database in `dir`, once sure that it is a book's, whatever its schema.
pub(crate) fn connect(dir: &Path) -> Result<Connection, StoreError> {
    let not_a_book = || StoreError::NotABook {
        path: dir.to_owned(),
    };
    let file = dir.join(Store::DATABASE_FILE);
    if !file.is_file() {
        return Err(not_a_book());
    }
    let conn = open_untouched(&file)?;
    conn.busy_timeout(BUSY)?;
    let application_id: i32 = conn.pragma_query_value(None, "application_id", |row| row.get(0))?;
    if application_id != APPLICATION_ID {
        return Err(not_a_book());
    }
    // Looked at only now that this has the file open: another program that takes the book back
    // to a copy leaves its note first, and then looks whether anything has the file open.
    if copies::under_way(dir) {
        return Err(StoreError::InUse {
            path: dir.to_owned(),
        });
    }
    configure(&conn, true)?;
    conn.set_db_config(DbConfig::SQLITE_DBCONFIG_NO_CKPT_ON_CLOSE, false)?;
    Ok(conn)
}

/// Opens a database so that closing it changes nothing. SQLite would otherwise empty its log into
/// it and take the log away, and that should not be done to a book that is damaged.
pub(crate) fn open_untouched(file: &Path) -> Result<Connection, StoreError> {
    let flags = OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let conn = Connection::open_with_flags(file, flags)?;
    conn.set_db_config(DbConfig::SQLITE_DBCONFIG_NO_CKPT_ON_CLOSE, true)?;
    Ok(conn)
}

/// How long to wait for another program that is writing to the book.
const BUSY: Duration = Duration::from_secs(5);

fn configure(conn: &Connection, on_disk: bool) -> Result<(), StoreError> {
    conn.busy_timeout(BUSY)?;
    conn.pragma_update(None, "foreign_keys", true)?;
    conn.pragma_update(None, "trusted_schema", false)?;
    if on_disk {
        // Write-ahead logging lets screens read while a write is in progress.
        let _mode: String =
            conn.pragma_update_and_check(None, "journal_mode", "WAL", |row| row.get(0))?;
        // A committed change survives a power cut. A ledger should not trade that for speed.
        conn.pragma_update(None, "synchronous", "FULL")?;
        // SQLite keeps 2 MB of the file in memory by default. A large write, such as
        // entering thousands of lines from the inbox, adds to indexes spread across a book
        // of hundreds of megabytes, and with so little kept it reads the same pages over
        // and over. 64 MB keeps the busy part of even a large book at hand.
        conn.pragma_update(None, "cache_size", -64 * 1024)?;
    }
    Ok(())
}

/// Has SQLite keep what it sets aside while it works in memory, not in temporary files.
///
/// Every row written first sets aside the pages it alters, so that it alone can be taken back.
/// SQLite holds those in memory until a row's come to 64 KB, and from then on writes every one
/// to a temporary file until the change is over. In an import that was more than half the
/// time. They are never more than one statement's, so there is room for them.
///
/// This waits until any upgrade is over, since compacting a book builds the whole of it again
/// as a temporary file, and a book can be too big to hold.
fn set_aside_in_memory(conn: &Connection) -> Result<(), StoreError> {
    conn.pragma_update(None, "temp_store", "MEMORY")?;
    Ok(())
}

/// Opens a change set and returns its position, by which its changes refer to it.
fn begin_change_set(
    conn: &Connection,
    new: &NewChangeSet,
    kind: ChangeKind,
    reverts: Option<ChangeSetId>,
) -> Result<i64, StoreError> {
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

    conn.execute(
        "INSERT INTO change_set
             (id, kind, reverts, command, detail, actor, device_id, hlc, created_at, prev_hash)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        params![
            stamp.id.to_string(),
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
    // The set's position is its rowid.
    let set = conn.last_insert_rowid();
    conn.execute(
        "UPDATE change_context SET change_set_seq = ?1 WHERE id = 1",
        [set],
    )?;
    Ok(set)
}

/// Checks, seals and closes the open change set, the one at position `set`. `None` if it
/// altered nothing.
fn finish_change_set(conn: &Connection, set: i64) -> Result<Option<Closed>, StoreError> {
    let changes: i64 = conn.query_row(
        "SELECT COUNT(*) FROM change WHERE change_set_seq = ?1",
        [set],
        |row| row.get(0),
    )?;
    if changes == 0 {
        return Ok(None);
    }

    check_touched_transactions(conn, set)?;
    check_allocations(conn, set)?;

    let sql = format!(
        "SELECT {} FROM change_set WHERE seq = ?1",
        StoredChangeSet::COLUMNS
    );
    let stored = conn.query_row(&sql, [set], StoredChangeSet::from_row)?;
    let hash = changes::seal_recorded(conn, &stored)?;
    conn.execute(
        "UPDATE change_set SET hash = ?1 WHERE seq = ?2",
        params![hash, set],
    )?;
    conn.execute(
        "UPDATE change_context SET change_set_seq = NULL WHERE id = 1",
        [],
    )?;

    let mut statement = conn.prepare_cached(
        "SELECT tbl FROM change WHERE change_set_seq = ?1 GROUP BY tbl ORDER BY MIN(seq)",
    )?;
    let tables = statement
        .query_map([set], |row| row.get::<_, String>(0))?
        .collect::<Result<Vec<_>, _>>()?;

    let record = StoredChangeSet {
        hash: Some(hash),
        ..stored
    }
    .into_record()?;
    Ok(Some(Closed {
        record,
        tables,
        changes: changes.unsigned_abs(),
    }))
}

/// The transactions a change set touched: any it inserted, altered or deleted, and any
/// whose splits it inserted, altered or deleted. A split's changes carry its
/// transaction's subject, and a split can never move to another transaction, so the
/// subjects alone are enough.
const TOUCHED_TRANSACTIONS: &str = "
    WITH touched (txn_id) AS (
        SELECT DISTINCT substr(subject, 5) FROM change
         WHERE change_set_seq = ?1 AND subject LIKE 'txn:%'
    )";

/// The last line of defence for the ledger's rules. It runs inside the write, sees the
/// rows as they are about to be committed, and stops the commit if any transaction the
/// change set touched breaks a rule. Nothing that writes through the store can skip it.
fn check_touched_transactions(conn: &Connection, set: i64) -> Result<(), StoreError> {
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
    let mut rows = statement.query([set])?;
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
        .query_row(&rules, [set], |row| {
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

/// Checks the allocations a change set wrote, and those of every transaction it touched: each
/// pairs a debit and a credit of one contact in one account, and no item has more allocated
/// to it in an account than it holds there. Like the ledger's rules, it runs inside the write
/// and stops the commit.
fn check_allocations(conn: &Connection, set: i64) -> Result<(), StoreError> {
    let written = format!(
        "{TOUCHED_TRANSACTIONS},
         written (id) AS (
             SELECT row_id FROM change
              WHERE change_set_seq = ?1 AND tbl = 'allocation' AND op <> 'delete'
             UNION SELECT id FROM allocation WHERE debit_txn_id IN (SELECT txn_id FROM touched)
             UNION SELECT id FROM allocation WHERE credit_txn_id IN (SELECT txn_id FROM touched)
         )
         SELECT a.id, a.party_id, a.account_id, a.debit_txn_id, a.credit_txn_id,
                (SELECT party_id FROM txn WHERE id = a.debit_txn_id),
                (SELECT party_id FROM txn WHERE id = a.credit_txn_id)
           FROM allocation a
          WHERE a.id IN (SELECT id FROM written)
          ORDER BY a.id"
    );
    let mut statement = conn.prepare(&written)?;
    let mut rows = statement.query([set])?;
    // In order, so that the first item found to have too much is always the same one.
    let mut involved: BTreeSet<(String, String)> = BTreeSet::new();
    while let Some(row) = rows.next()? {
        let allocation: String = row.get(0)?;
        let party: String = row.get(1)?;
        let account: String = row.get(2)?;
        let debit: String = row.get(3)?;
        let credit: String = row.get(4)?;
        let debit_party: Option<String> = row.get(5)?;
        let credit_party: Option<String> = row.get(6)?;
        let held = |txn: &str| -> Result<i64, StoreError> {
            Ok(conn
                .prepare_cached(
                    "SELECT COALESCE(SUM(quantity), 0) FROM split
                      WHERE txn_id = ?1 AND +account_id = ?2",
                )?
                .query_row([txn, account.as_str()], |row| row.get(0))?)
        };
        if debit_party.as_deref() != Some(party.as_str())
            || credit_party.as_deref() != Some(party.as_str())
            || held(&debit)? <= 0
            || held(&credit)? >= 0
        {
            return Err(StoreError::AllocationMismatch { allocation });
        }
        involved.insert((debit, account.clone()));
        involved.insert((credit, account));
    }
    for (txn, account) in &involved {
        let (held, allocated): (i64, i64) = conn
            .prepare_cached(
                "SELECT (SELECT COALESCE(SUM(quantity), 0) FROM split
                          WHERE txn_id = ?1 AND +account_id = ?2),
                        (SELECT COALESCE(SUM(amount), 0) FROM allocation
                          WHERE debit_txn_id = ?1 AND account_id = ?2),
                        (SELECT COALESCE(SUM(amount), 0) FROM allocation
                          WHERE credit_txn_id = ?1 AND account_id = ?2)",
            )?
            .query_row([txn.as_str(), account.as_str()], |row| {
                let held: i64 = row.get(0)?;
                let as_debit: i64 = row.get(1)?;
                let as_credit: i64 = row.get(2)?;
                Ok((held.abs(), as_debit + as_credit))
            })?;
        if allocated > held {
            return Err(StoreError::AllocationExceeds { txn: txn.clone() });
        }
    }
    Ok(())
}

/// The handle a write uses to alter the book. It exists only while a change set is open.
pub struct Writer<'tx> {
    pub(crate) conn: &'tx Connection,
}

impl Writer<'_> {
    /// Reads the book as this write currently sees it, its own uncommitted rows included.
    pub fn read(&self) -> Queries<'_> {
        Queries::new(self.conn)
    }

    pub fn insert_commodity(&self, commodity: &Commodity) -> Result<(), StoreError> {
        self.conn
            .prepare_cached(
                "INSERT INTO commodity
                     (id, kind, code, name, scale, exchange, identifier, quote_symbol,
                      quote_currency, fetch)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            )?
            .execute(params![
                commodity.id.to_string(),
                commodity.kind.as_str(),
                commodity.code,
                commodity.name,
                commodity.scale.places(),
                commodity.exchange,
                commodity.listing.identifier,
                commodity.listing.quote_symbol,
                commodity.listing.quote_currency,
                commodity.listing.fetch,
            ])?;
        Ok(())
    }

    /// Changes a commodity's code, name, scale, exchange and listing. Its id and kind stay.
    pub fn update_commodity(&self, commodity: &Commodity) -> Result<(), StoreError> {
        let updated = self
            .conn
            .prepare_cached(
                "UPDATE commodity
                    SET code = ?2, name = ?3, scale = ?4, exchange = ?5, identifier = ?6,
                        quote_symbol = ?7, quote_currency = ?8, fetch = ?9
                  WHERE id = ?1",
            )?
            .execute(params![
                commodity.id.to_string(),
                commodity.code,
                commodity.name,
                commodity.scale.places(),
                commodity.exchange,
                commodity.listing.identifier,
                commodity.listing.quote_symbol,
                commodity.listing.quote_currency,
                commodity.listing.fetch,
            ])?;
        if updated != 1 {
            return Err(StoreError::NotFound {
                what: "commodity",
                id: commodity.id.to_string(),
            });
        }
        Ok(())
    }

    /// Removes a commodity nothing names: no account holds it, no transaction is in it, and
    /// no price is of it or in it. The database refuses otherwise.
    pub fn delete_commodity(&self, id: CommodityId) -> Result<(), StoreError> {
        let id = id.to_string();
        let deleted = self
            .conn
            .execute("DELETE FROM commodity WHERE id = ?1", [&id])?;
        if deleted != 1 {
            return Err(StoreError::NotFound {
                what: "commodity",
                id,
            });
        }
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

    /// Sets the month and day the book's financial year starts on.
    pub fn set_year_start(&self, start: grev_domain::YearStart) -> Result<(), StoreError> {
        self.conn.execute(
            "UPDATE book SET year_start = ?1 WHERE id = 1",
            [start.to_string()],
        )?;
        Ok(())
    }

    /// Marks a transaction as a closing entry, or as an ordinary one.
    pub fn set_closing(&self, id: TransactionId, closing: bool) -> Result<(), StoreError> {
        let updated = self
            .conn
            .prepare_cached("UPDATE txn SET closing = ?2 WHERE id = ?1")?
            .execute(params![id.to_string(), i64::from(closing)])?;
        if updated != 1 {
            return Err(StoreError::NotFound {
                what: "transaction",
                id: id.to_string(),
            });
        }
        Ok(())
    }

    pub fn insert_account(&self, account: &Account, position: i64) -> Result<(), StoreError> {
        self.conn
            .prepare_cached(
                "INSERT INTO account
                     (id, parent_id, name, code, kind, commodity_id, placeholder, hidden, position,
                      description, notes)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            )?
            .execute(params![
                account.id.to_string(),
                account.parent.map(|parent| parent.to_string()),
                account.name,
                account.code,
                account.kind.as_str(),
                account.commodity.to_string(),
                account.placeholder,
                account.hidden,
                position,
                account.description,
                account.notes,
            ])?;
        Ok(())
    }

    /// Writes a transaction and its splits. Whether it balances is checked when the change
    /// set closes, not here.
    pub fn insert_transaction(
        &self,
        transaction: &Transaction,
        entered_at: Timestamp,
    ) -> Result<(), StoreError> {
        self.insert_transaction_marked(transaction, entered_at, false, None)
    }

    /// Writes a transaction with the contact it is with, as a business document posts one.
    pub fn insert_transaction_with(
        &self,
        transaction: &Transaction,
        entered_at: Timestamp,
        party: PartyId,
    ) -> Result<(), StoreError> {
        self.insert_transaction_marked(transaction, entered_at, false, Some(party))
    }

    /// Writes a transaction, marked as a closing entry or not, with the contact it is with, if
    /// it is with one.
    pub fn insert_transaction_marked(
        &self,
        transaction: &Transaction,
        entered_at: Timestamp,
        closing: bool,
        party: Option<PartyId>,
    ) -> Result<(), StoreError> {
        let id = transaction.id.to_string();
        self.conn
            .prepare_cached(
                "INSERT INTO txn
                     (id, post_date, currency_id, description, number, entered_at, notes, closing,
                      party_id)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            )?
            .execute(params![
                id,
                transaction.post_date.to_string(),
                transaction.currency.to_string(),
                transaction.description,
                transaction.number,
                entered_at.to_string(),
                transaction.notes,
                i64::from(closing),
                party.map(|party| party.to_string()),
            ])?;
        for (position, split) in transaction.splits.iter().enumerate() {
            self.insert_split(&id, position, split)?;
        }
        Ok(())
    }

    /// Replaces a transaction's details and splits with those given.
    ///
    /// Splits are matched by id: one that keeps its id is updated in place, one that is
    /// gone is deleted, and one with a new id is added. When it was entered does not
    /// change. Whether the result balances is checked when the change set closes.
    pub fn update_transaction(&self, transaction: &Transaction) -> Result<(), StoreError> {
        let id = transaction.id.to_string();
        let updated = self
            .conn
            .prepare_cached(
                "UPDATE txn SET post_date = ?2, currency_id = ?3, description = ?4, number = ?5,
                                notes = ?6
                  WHERE id = ?1",
            )?
            .execute(params![
                id,
                transaction.post_date.to_string(),
                transaction.currency.to_string(),
                transaction.description,
                transaction.number,
                transaction.notes,
            ])?;
        if updated != 1 {
            return Err(StoreError::NotFound {
                what: "transaction",
                id,
            });
        }
        // An allocation counts from the later of its two items' dates, which may have moved.
        self.conn
            .prepare_cached(
                "UPDATE allocation
                    SET date = MAX((SELECT post_date FROM txn WHERE id = debit_txn_id),
                                   (SELECT post_date FROM txn WHERE id = credit_txn_id))
                  WHERE (debit_txn_id = ?1 OR credit_txn_id = ?1)
                    AND date <> MAX((SELECT post_date FROM txn WHERE id = debit_txn_id),
                                    (SELECT post_date FROM txn WHERE id = credit_txn_id))",
            )?
            .execute([&id])?;

        let existing: HashSet<String> = self
            .conn
            .prepare_cached("SELECT id FROM split WHERE txn_id = ?1")?
            .query_map([&id], |row| row.get(0))?
            .collect::<Result<_, _>>()?;
        let kept: HashSet<String> = transaction
            .splits
            .iter()
            .map(|split| split.id.to_string())
            .collect();

        // A split that goes, or stops being reconciled, first leaves the reconciliation that
        // covered it, so that undo puts the split back before linking it again.
        let mut delete = self
            .conn
            .prepare_cached("DELETE FROM split WHERE id = ?1")?;
        for gone in existing.difference(&kept) {
            self.unlink_split(gone)?;
            self.unlink_lot_choices_of_split(gone)?;
            delete.execute([gone])?;
        }

        let mut update = self.conn.prepare_cached(
            "UPDATE split SET account_id = ?2, position = ?3, value = ?4, quantity = ?5,
                              memo = ?6, action = ?7, reconcile = ?8
              WHERE id = ?1",
        )?;
        for (position, split) in transaction.splits.iter().enumerate() {
            let split_id = split.id.to_string();
            if existing.contains(&split_id) {
                if split.reconcile != ReconcileState::Reconciled {
                    self.unlink_split(&split_id)?;
                }
                update.execute(params![
                    split_id,
                    split.account.to_string(),
                    position as i64,
                    split.value.minor(),
                    split.quantity.minor(),
                    split.memo,
                    split.action,
                    split.reconcile.as_str(),
                ])?;
            } else {
                self.insert_split(&id, position, split)?;
            }
        }
        Ok(())
    }

    /// Removes a transaction and all its splits. Statement lines entered as it, or matched
    /// to it, go back to the inbox, its splits leave any reconciliation that covered them, its
    /// documents are taken off it, and what was allocated to it is freed.
    pub fn delete_transaction(&self, id: TransactionId) -> Result<(), StoreError> {
        self.release_allocations_of(id)?;
        let id = id.to_string();
        // First, so that no line or link is left pointing at a transaction that is gone, and
        // so that undo, which replays in reverse, brings the transaction back before
        // relinking them.
        self.unlink_documents_of(&id)?;
        self.unlink_trade_of(&id)?;
        self.release_lines(&id)?;
        self.unlink_splits_of(&id)?;
        self.conn
            .prepare_cached("DELETE FROM split WHERE txn_id = ?1")?
            .execute([&id])?;
        let deleted = self
            .conn
            .prepare_cached("DELETE FROM txn WHERE id = ?1")?
            .execute([&id])?;
        if deleted != 1 {
            return Err(StoreError::NotFound {
                what: "transaction",
                id,
            });
        }
        Ok(())
    }

    /// Sets the reconcile state of a transaction's splits in one account. Returns how many
    /// splits there were.
    pub fn set_reconcile_state(
        &self,
        transaction: TransactionId,
        account: AccountId,
        state: ReconcileState,
    ) -> Result<usize, StoreError> {
        // A split that stops being reconciled leaves the reconciliation that covered it.
        if state != ReconcileState::Reconciled {
            self.conn
                .prepare_cached(
                    "DELETE FROM reconciled_split
                      WHERE id IN (SELECT id FROM split WHERE txn_id = ?1 AND +account_id = ?2)",
                )?
                .execute(params![transaction.to_string(), account.to_string()])?;
        }
        // The transaction's own splits are read, not every split in the account: `+` keeps
        // SQLite off the account's indexes, which in a busy account cover a hundred
        // thousand rows.
        Ok(self
            .conn
            .prepare_cached(
                "UPDATE split SET reconcile = ?3 WHERE txn_id = ?1 AND +account_id = ?2",
            )?
            .execute(params![
                transaction.to_string(),
                account.to_string(),
                state.as_str()
            ])?)
    }

    fn insert_split(
        &self,
        txn_id: &str,
        position: usize,
        split: &grev_domain::Split,
    ) -> Result<(), StoreError> {
        self.conn
            .prepare_cached(
                "INSERT INTO split
                     (id, txn_id, account_id, position, value, quantity, memo, action, reconcile)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            )?
            .execute(params![
                split.id.to_string(),
                txn_id,
                split.account.to_string(),
                position as i64,
                split.value.minor(),
                split.quantity.minor(),
                split.memo,
                split.action,
                split.reconcile.as_str(),
            ])?;
        Ok(())
    }

    /// Applies a recorded change, forwards or in reverse. This is how undo works, and how
    /// one copy of a book will be brought up to date from another's history.
    pub fn apply(&self, change: &ChangeRecord, direction: Direction) -> Result<(), StoreError> {
        changes::apply(self.conn, change, direction)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_book_sets_pages_aside_in_memory_whether_made_or_opened() {
        // Without this, nothing fails: a large write only takes more than twice as long.
        const IN_MEMORY: i64 = 2;
        let folder = tempfile::tempdir().unwrap();
        let dir = folder.path().join("book");
        for made in [true, false] {
            let store = if made {
                Store::create(&dir).unwrap()
            } else {
                Store::open(&dir, Timestamp::UNIX_EPOCH).unwrap()
            };
            let kept: i64 = store
                .conn
                .pragma_query_value(None, "temp_store", |row| row.get(0))
                .unwrap();
            assert_eq!(kept, IN_MEMORY);
        }
    }
}
