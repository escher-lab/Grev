//! The schema, its migrations, and the triggers that record every change.

use rusqlite::{Connection, TransactionBehavior};

use crate::error::StoreError;

/// Written into the database header so a book can be told from any other SQLite file.
/// The bytes spell "BOOK".
pub(crate) const APPLICATION_ID: i32 = 0x424F_4F4B;

/// Forward-only migrations. Each entry takes the schema from the version before it to its
/// own version. Released entries are never edited; a change is always a new entry.
const MIGRATIONS: &[(i32, &str)] = &[
    (1, include_str!("migrations/0001_init.sql")),
    (2, include_str!("migrations/0002_ledger.sql")),
    (3, include_str!("migrations/0003_balances.sql")),
    (4, include_str!("migrations/0004_lean_history.sql")),
    (5, include_str!("migrations/0005_statements.sql")),
    (6, include_str!("migrations/0006_reconciliation.sql")),
    (7, include_str!("migrations/0007_schedules.sql")),
    (8, include_str!("migrations/0008_budgets.sql")),
    (9, include_str!("migrations/0009_documents.sql")),
    (10, include_str!("migrations/0010_keeping.sql")),
    (11, include_str!("migrations/0011_reports.sql")),
    (12, include_str!("migrations/0012_saved_reports.sql")),
    (13, include_str!("migrations/0013_securities.sql")),
    (14, include_str!("migrations/0014_trades.sql")),
    (15, include_str!("migrations/0015_contacts.sql")),
    (16, include_str!("migrations/0016_documents.sql")),
    (17, include_str!("migrations/0017_templates.sql")),
    (18, include_str!("migrations/0018_jobs.sql")),
    (19, include_str!("migrations/0019_reminders.sql")),
    (20, include_str!("migrations/0020_open_items.sql")),
];

/// The schema version this build reads and writes.
pub const SCHEMA_VERSION: i32 = MIGRATIONS[MIGRATIONS.len() - 1].0;

/// The tables whose rows make up the book, parents before children. Every write to one of
/// them is recorded in the change history. A transaction names the contact it is with, so the
/// contacts, and what they name, come before the ledger; a job belongs to its contact, and
/// documents name jobs, so jobs sit between the two.
pub const TRACKED_TABLES: &[&str] = &[
    "commodity",
    "book",
    "tax_code",
    "account",
    "tax_rate",
    "tax_rate_value",
    "tax_code_part",
    "terms",
    "series",
    "party",
    "job",
    "txn",
    "split",
    "csv_layout",
    "statement",
    "statement_line",
    "rule",
    "reconciliation",
    "reconciled_split",
    "schedule",
    "schedule_split",
    "budget",
    "budget_line",
    "budget_amount",
    "document",
    "txn_document",
    "retention_rule",
    "removed_original",
    "report",
    "price",
    "trade",
    "lot_choice",
    "business",
    "invoice",
    "invoice_line",
    "invoice_tax",
    "invoice_snapshot",
    "invoice_sent",
    "allocation",
    "template",
    "reminder",
];

/// The message a change trigger raises when a write arrives with no change set open.
pub(crate) const NO_CHANGE_SET: &str = "books: refused a write made outside a change set";

/// Brings a database up to [`SCHEMA_VERSION`], or refuses one that is newer.
pub(crate) fn migrate(conn: &mut Connection) -> Result<(), StoreError> {
    let current: i32 = conn.pragma_query_value(None, "user_version", |row| row.get(0))?;
    if current > SCHEMA_VERSION {
        return Err(StoreError::NewerSchema {
            found: current,
            supported: SCHEMA_VERSION,
        });
    }
    if current == SCHEMA_VERSION {
        return Ok(());
    }

    // A migration may rebuild a table, which SQLite does cleanly only with foreign keys
    // off. It also keeps a book that was damaged before its upgrade upgradable, so that
    // verify can still report the damage. The setting cannot change inside a transaction.
    let enforced: bool = conn.pragma_query_value(None, "foreign_keys", |row| row.get(0))?;
    conn.pragma_update(None, "foreign_keys", false)?;
    let migrated = run_migrations(conn, current);
    let restored = conn.pragma_update(None, "foreign_keys", enforced);
    migrated?;
    restored?;

    // A new database has nothing to give back. For an upgraded book, compacting only
    // returns space to the disk: the upgrade is already committed, so if compacting fails
    // (another program has the book open, say) the book is left as it is, and reuses the
    // free space as it grows.
    if current > 0 {
        let _ = compact(conn);
    }
    Ok(())
}

/// Gives free space inside the file back to the disk, if it is a tenth or more of the file.
///
/// An upgrade that rebuilds a table leaves the old table's pages free, and SQLite never
/// shrinks a file by itself. The book would reuse them as it grows, so rewriting the whole
/// file is only worth its cost when there is a fair amount to give back.
fn compact(conn: &Connection) -> Result<(), StoreError> {
    let pages: i64 = conn.pragma_query_value(None, "page_count", |row| row.get(0))?;
    let free: i64 = conn.pragma_query_value(None, "freelist_count", |row| row.get(0))?;
    if free * 10 < pages {
        return Ok(());
    }
    conn.execute_batch("VACUUM")?;
    // With write-ahead logging, the rewritten file passes through the log on its way back.
    // Empty the log, rather than leave one as large as the book beside it.
    conn.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))?;
    Ok(())
}

fn run_migrations(conn: &mut Connection, current: i32) -> Result<(), StoreError> {
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    // The change triggers name the tables they write to, so they come off while the
    // migrations run, and are made again from the tables as they then stand.
    drop_change_triggers(&tx)?;
    for (version, sql) in MIGRATIONS {
        if *version > current {
            tx.execute_batch(sql)?;
        }
    }
    create_change_triggers(&tx)?;
    tx.pragma_update(None, "user_version", SCHEMA_VERSION)?;
    tx.commit()?;
    Ok(())
}

fn drop_change_triggers(conn: &Connection) -> Result<(), StoreError> {
    for table in TRACKED_TABLES {
        for op in ["insert", "update", "delete"] {
            conn.execute_batch(&format!("DROP TRIGGER IF EXISTS {table}_change_{op};"))?;
        }
    }
    Ok(())
}

/// Makes the change triggers from the tables as they now stand.
///
/// Doing this after every migration is what keeps the triggers in step with the tables:
/// a migration that adds a column cannot forget to record it.
fn create_change_triggers(conn: &Connection) -> Result<(), StoreError> {
    for table in TRACKED_TABLES {
        let columns = column_names(conn, table)?;
        conn.execute_batch(&change_triggers_sql(table, &columns))?;
    }
    Ok(())
}

/// A table's column names, in the order it declares them.
pub(crate) fn column_names(conn: &Connection, table: &str) -> Result<Vec<String>, StoreError> {
    let mut statement = conn.prepare("SELECT name FROM pragma_table_info(?1) ORDER BY cid")?;
    let names = statement
        .query_map([table], |row| row.get::<_, String>(0))?
        .collect::<Result<Vec<_>, _>>()?;
    if names.is_empty() {
        return Err(StoreError::UnknownTable {
            table: table.to_owned(),
        });
    }
    Ok(names)
}

/// SQL for a JSON object holding one row: `json_object('id', NEW."id", ...)`.
///
/// `prefix` is `NEW.` or `OLD.` inside a trigger, or empty in an ordinary query. Keys are
/// always in column order, so two equal rows give byte-for-byte equal text.
pub(crate) fn row_json(prefix: &str, columns: &[String]) -> String {
    let pairs: Vec<String> = columns
        .iter()
        .map(|column| format!("'{column}', {prefix}\"{column}\""))
        .collect();
    format!("json_object({})", pairs.join(", "))
}

/// What a change to a row of `table` is about, as SQL over the trigger's `NEW` or `OLD`
/// row. A split's changes belong to its transaction, so a transaction's whole history
/// shares one subject; a statement's lines likewise share their statement's, and the links
/// a reconciliation keeps to its splits share the reconciliation's. A document's link to a
/// transaction belongs to the transaction.
fn subject_sql(table: &str, row: &str) -> String {
    match table {
        "txn" => format!("'txn:' || {row}.id"),
        "split" => format!("'txn:' || {row}.txn_id"),
        "account" => format!("'account:' || {row}.id"),
        "commodity" => format!("'commodity:' || {row}.id"),
        "book" => "'book'".to_owned(),
        "csv_layout" => format!("'layout:' || {row}.id"),
        "statement" => format!("'statement:' || {row}.id"),
        "statement_line" => format!("'statement:' || {row}.statement_id"),
        "rule" => format!("'rule:' || {row}.id"),
        "reconciliation" => format!("'reconciliation:' || {row}.id"),
        "reconciled_split" => format!("'reconciliation:' || {row}.reconciliation_id"),
        "schedule" => format!("'schedule:' || {row}.id"),
        "schedule_split" => format!("'schedule:' || {row}.schedule_id"),
        "budget" => format!("'budget:' || {row}.id"),
        "budget_line" | "budget_amount" => format!("'budget:' || {row}.budget_id"),
        "document" => format!("'document:' || {row}.id"),
        // Attaching a receipt is part of its transaction's history, and the register shows it.
        "txn_document" => format!("'txn:' || {row}.txn_id"),
        "retention_rule" => format!("'retention:' || {row}.id"),
        // An original is known by its hash, before and after any document holds it.
        "removed_original" => format!("'original:' || {row}.hash"),
        "report" => format!("'report:' || {row}.id"),
        // A commodity's prices share one subject, so its price history is one lookup.
        "price" => format!("'price:' || {row}.commodity_id"),
        // A trade's mark and the lots chosen for a sale are part of the transaction's history.
        "trade" => format!("'txn:' || {row}.id"),
        "lot_choice" => format!("'txn:' || {row}.txn_id"),
        // The business's details, its contacts, terms and series, and its tax: each beside the
        // ledger. A tax code's parts belong to the code, and a rate's values to the rate.
        "business" => "'business'".to_owned(),
        "party" => format!("'party:' || {row}.id"),
        "terms" => format!("'terms:' || {row}.id"),
        "series" => format!("'series:' || {row}.id"),
        "tax_code" | "tax_rate" => format!("'tax:' || {row}.id"),
        "tax_code_part" => format!("'tax:' || {row}.tax_code_id"),
        "tax_rate_value" => format!("'tax:' || {row}.tax_rate_id"),
        // A document's lines, tax, snapshot and sends are its own; the transaction it posts
        // keeps its own subject. An allocation belongs to its contact.
        "invoice" => format!("'invoice:' || {row}.id"),
        "invoice_line" | "invoice_tax" | "invoice_snapshot" | "invoice_sent" => {
            format!("'invoice:' || {row}.invoice_id")
        }
        "allocation" => format!("'party:' || {row}.party_id"),
        // A job is its contact's, as its allocations are.
        "job" => format!("'party:' || {row}.party_id"),
        // A book's own template is known by what it sets, before and after it is replaced.
        "template" => format!("'template:' || {row}.kind"),
        // A reminder belongs to the customer it went to, as their allocations and jobs do.
        "reminder" => format!("'party:' || {row}.party_id"),
        _ => "NULL".to_owned(),
    }
}

/// Columns that never change once a row exists, beyond its id. A split belongs to one
/// transaction for life: editing a transaction replaces its splits rather than moving them.
/// A statement's line belongs to that statement, and its account, for life; a
/// reconciliation to its account, and a reconciled split's link to its reconciliation. A
/// budget's line plans for one account in one budget, and each of its amounts belongs to it.
/// A document's original never changes, so neither does what the record says about the file;
/// and a link joins one document to one transaction for life. A keeping period is for one
/// kind of document, and the record of an original removed says only what was removed. A saved
/// report stays the kind of report it was saved as. A price is always of one commodity in one
/// currency. A lot chosen for a sale is for that sale's split, from that lot, for life. A tax
/// rate's value is of that rate, and a code's part joins that code to that rate, for life; a
/// series numbers one kind of thing. A document stays the kind it was made as, and its lines,
/// tax, snapshot and sends are its own for life; a snapshot never changes. An allocation pairs
/// the same two items of one contact in one account for life. A book's own template sets one
/// kind of document for life. A job is for one contact for life, and a reminder went to one
/// customer, at one level, listing what it listed.
const FIXED_COLUMNS: &[(&str, &str)] = &[
    ("split", "txn_id"),
    ("statement_line", "statement_id"),
    ("statement_line", "account_id"),
    ("reconciliation", "account_id"),
    ("reconciled_split", "reconciliation_id"),
    ("schedule_split", "schedule_id"),
    ("budget_line", "budget_id"),
    ("budget_line", "account_id"),
    ("budget_amount", "budget_id"),
    ("budget_amount", "line_id"),
    ("document", "hash"),
    ("document", "size"),
    ("document", "media_type"),
    ("document", "file_name"),
    ("txn_document", "txn_id"),
    ("txn_document", "document_id"),
    ("retention_rule", "kind"),
    ("removed_original", "hash"),
    ("removed_original", "media_type"),
    ("removed_original", "size"),
    ("removed_original", "file_name"),
    ("removed_original", "removed_at"),
    ("removed_original", "removed_by"),
    ("report", "kind"),
    ("price", "commodity_id"),
    ("price", "currency_id"),
    ("lot_choice", "txn_id"),
    ("lot_choice", "split_id"),
    ("lot_choice", "lot_split_id"),
    ("tax_rate_value", "tax_rate_id"),
    ("tax_code_part", "tax_code_id"),
    ("tax_code_part", "tax_rate_id"),
    ("series", "kind"),
    ("invoice", "kind"),
    ("invoice_line", "invoice_id"),
    ("invoice_tax", "invoice_id"),
    ("invoice_snapshot", "invoice_id"),
    ("invoice_snapshot", "seller"),
    ("invoice_snapshot", "buyer"),
    ("invoice_sent", "invoice_id"),
    ("allocation", "party_id"),
    ("allocation", "account_id"),
    ("allocation", "debit_txn_id"),
    ("allocation", "credit_txn_id"),
    ("template", "kind"),
    ("job", "party_id"),
    ("reminder", "party_id"),
    ("reminder", "level"),
    ("reminder", "items"),
];

fn change_triggers_sql(table: &str, columns: &[String]) -> String {
    const CONTEXT: &str = "(SELECT change_set_seq FROM change_context WHERE id = 1)";
    let new_row = row_json("NEW.", columns);
    let old_row = row_json("OLD.", columns);
    let new_subject = subject_sql(table, "NEW");
    let old_subject = subject_sql(table, "OLD");
    let fixed: String = FIXED_COLUMNS
        .iter()
        .filter(|(fixed_table, _)| *fixed_table == table)
        .map(|(_, column)| {
            format!(
                "\n    SELECT RAISE(ABORT, 'books: the {column} of a {table} row cannot change') \
                 WHERE OLD.\"{column}\" IS NOT NEW.\"{column}\";"
            )
        })
        .collect();
    format!(
        r#"
CREATE TRIGGER {table}_change_insert AFTER INSERT ON "{table}"
BEGIN
    SELECT RAISE(ABORT, '{NO_CHANGE_SET}') WHERE {CONTEXT} IS NULL;
    INSERT INTO change (change_set_seq, tbl, row_id, op, before, after, subject)
    VALUES ({CONTEXT}, '{table}', CAST(NEW.id AS TEXT), 'insert', NULL, {new_row}, {new_subject});
END;

CREATE TRIGGER {table}_change_update AFTER UPDATE ON "{table}"
BEGIN
    SELECT RAISE(ABORT, '{NO_CHANGE_SET}') WHERE {CONTEXT} IS NULL;
    SELECT RAISE(ABORT, 'books: the id of a row cannot change') WHERE OLD.id IS NOT NEW.id;{fixed}
    INSERT INTO change (change_set_seq, tbl, row_id, op, before, after, subject)
    SELECT {CONTEXT}, '{table}', CAST(NEW.id AS TEXT), 'update', {old_row}, {new_row}, {new_subject}
     WHERE {old_row} IS NOT {new_row};
END;

CREATE TRIGGER {table}_change_delete AFTER DELETE ON "{table}"
BEGIN
    SELECT RAISE(ABORT, '{NO_CHANGE_SET}') WHERE {CONTEXT} IS NULL;
    INSERT INTO change (change_set_seq, tbl, row_id, op, before, after, subject)
    VALUES ({CONTEXT}, '{table}', CAST(OLD.id AS TEXT), 'delete', {old_row}, NULL, {old_subject});
END;
"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fresh_database_migrates_to_the_current_version_and_stays_there() {
        let mut conn = Connection::open_in_memory().unwrap();
        migrate(&mut conn).unwrap();
        migrate(&mut conn).unwrap();
        let version: i32 = conn
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap();
        assert_eq!(version, SCHEMA_VERSION);
    }

    #[test]
    fn migrating_leaves_foreign_keys_enforced_as_it_found_them() {
        for enforced in [true, false] {
            let mut conn = Connection::open_in_memory().unwrap();
            conn.pragma_update(None, "foreign_keys", enforced).unwrap();
            migrate(&mut conn).unwrap();
            let after: bool = conn
                .pragma_query_value(None, "foreign_keys", |row| row.get(0))
                .unwrap();
            assert_eq!(after, enforced);
        }
    }

    #[test]
    fn the_history_is_indexed_by_change_set_and_by_subject_alone() {
        let mut conn = Connection::open_in_memory().unwrap();
        migrate(&mut conn).unwrap();
        let indexes: Vec<String> = conn
            .prepare(
                "SELECT name FROM sqlite_schema WHERE type = 'index' AND tbl_name = 'change'
                  ORDER BY name",
            )
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(indexes, ["change_by_set", "change_by_subject"]);
    }

    #[test]
    fn a_database_from_the_future_is_refused_rather_than_guessed_at() {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.pragma_update(None, "user_version", SCHEMA_VERSION + 1)
            .unwrap();
        assert!(matches!(
            migrate(&mut conn),
            Err(StoreError::NewerSchema { found, supported })
                if found == SCHEMA_VERSION + 1 && supported == SCHEMA_VERSION
        ));
    }

    #[test]
    fn every_tracked_table_has_its_three_change_triggers() {
        let mut conn = Connection::open_in_memory().unwrap();
        migrate(&mut conn).unwrap();
        for table in TRACKED_TABLES {
            for op in ["insert", "update", "delete"] {
                let name = format!("{table}_change_{op}");
                let found: i64 = conn
                    .query_row(
                        "SELECT COUNT(*) FROM sqlite_schema WHERE type = 'trigger' AND name = ?1",
                        [&name],
                        |row| row.get(0),
                    )
                    .unwrap();
                assert_eq!(found, 1, "{name}");
            }
        }
    }

    #[test]
    fn migration_versions_count_up_from_one_without_gaps() {
        for (index, (version, _)) in MIGRATIONS.iter().enumerate() {
            assert_eq!(*version, index as i32 + 1);
        }
    }

    /// A database at schema version 1, with one transaction's history recorded by hand.
    fn version_one() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(MIGRATIONS[0].1).unwrap();
        conn.execute_batch(
            r#"
            INSERT INTO change_set (id, kind, command, detail, actor, device_id, hlc, created_at, hash)
            VALUES ('s1', 'do', 'transaction.post', 'Shop', 'owner', 'd', '0', '2026-01-01T00:00:00Z', 'h');
            INSERT INTO change (change_set_id, tbl, row_id, op, before, after)
            VALUES ('s1', 'txn', 't1', 'insert', NULL, '{"id":"t1"}'),
                   ('s1', 'split', 'p1', 'insert', NULL, '{"id":"p1","txn_id":"t1"}'),
                   ('s1', 'split', 'p2', 'delete', '{"id":"p2","txn_id":"t1"}', NULL);
            PRAGMA user_version = 1;
            "#,
        )
        .unwrap();
        conn
    }

    #[test]
    fn upgrading_from_version_one_files_every_recorded_change_under_its_transaction() {
        let mut conn = version_one();
        migrate(&mut conn).unwrap();

        let subjects: Vec<String> = conn
            .prepare("SELECT subject FROM change ORDER BY seq")
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(subjects, ["txn:t1", "txn:t1", "txn:t1"]);
        let version: i32 = conn
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap();
        assert_eq!(version, SCHEMA_VERSION);
    }

    /// A database at schema version 19, before open items were kept: a customer's invoice of
    /// two lines and its payment, a bill from no one in particular, and a cash sale.
    fn version_nineteen() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        for (_, sql) in &MIGRATIONS[..19] {
            conn.execute_batch(sql).unwrap();
        }
        create_change_triggers(&conn).unwrap();
        conn.execute_batch(
            "INSERT INTO change_set (id, kind, command, actor, device_id, hlc, created_at)
             VALUES ('s1', 'do', 'test', 'owner', 'd', '0', '2026-01-01T00:00:00Z');
             UPDATE change_context SET change_set_seq = (SELECT seq FROM change_set WHERE id = 's1');
             INSERT INTO commodity (id, kind, code, name, scale) VALUES ('c', 'currency', 'USD', 'US dollar', 2);
             INSERT INTO account (id, name, kind, commodity_id, role)
             VALUES ('bank', 'Bank', 'asset', 'c', ''), ('owed', 'Owed to us', 'asset', 'c', 'receivable'),
                    ('owing', 'We owe', 'liability', 'c', 'payable'), ('sales', 'Sales', 'income', 'c', '');
             INSERT INTO party (id, name, customer) VALUES ('p', 'Made-up Studio', 1);
             INSERT INTO txn (id, post_date, currency_id, description, number, entered_at, party_id)
             VALUES ('t1', '2026-01-05', 'c', 'Invoice', 'INV-1', 'e1', 'p'),
                    ('t2', '2026-01-20', 'c', 'Payment', NULL, 'e2', 'p'),
                    ('t3', '2026-01-02', 'c', 'Bill', NULL, 'e3', NULL),
                    ('t4', '2026-01-03', 'c', 'Cash sale', NULL, 'e4', NULL);
             INSERT INTO split (id, txn_id, account_id, position, value, quantity)
             VALUES ('s1', 't1', 'owed', 0, 500, 500), ('s2', 't1', 'owed', 1, 700, 700),
                    ('s3', 't1', 'sales', 2, -1200, -1200),
                    ('s4', 't2', 'owed', 0, -1200, -1200), ('s5', 't2', 'bank', 1, 1200, 1200),
                    ('s6', 't3', 'sales', 0, 300, 300), ('s7', 't3', 'owing', 1, -300, -300),
                    ('s8', 't4', 'bank', 0, 50, 50), ('s9', 't4', 'sales', 1, -50, -50);
             UPDATE change_context SET change_set_seq = NULL;
             PRAGMA user_version = 19;",
        )
        .unwrap();
        conn
    }

    #[test]
    fn upgrading_from_version_19_keeps_every_open_item_and_records_nothing() {
        let mut conn = version_nineteen();
        let changes = |conn: &Connection| -> i64 {
            conn.query_row("SELECT COUNT(*) FROM change", [], |row| row.get(0))
                .unwrap()
        };
        let recorded = changes(&conn);
        migrate(&mut conn).unwrap();

        // In the register's order. The cash sale is with no one and owes nothing: no part.
        let kept: Vec<String> = conn
            .prepare(
                "SELECT txn_id || ' ' || account_id || ' ' || post_date || ' ' || quantity || ' '
                        || splits || ' ' || COALESCE(party_id, '-') || ' ' || COALESCE(number, '-')
                        || ' ' || description || ' ' || COALESCE(money_id, '-')
                   FROM open_item",
            )
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(
            kept,
            [
                "t3 owing 2026-01-02 -300 1 - - Bill -",
                "t1 owed 2026-01-05 1200 2 p INV-1 Invoice -",
                "t2 owed 2026-01-20 -1200 1 p - Payment bank",
            ]
        );
        // The kept parts are worked out from the book, not part of it: making them records
        // nothing in its history.
        assert_eq!(changes(&conn), recorded);
    }

    #[test]
    fn a_split_can_never_move_to_another_transaction() {
        let mut conn = Connection::open_in_memory().unwrap();
        migrate(&mut conn).unwrap();
        conn.execute_batch(
            "INSERT INTO change_set (id, kind, command, actor, device_id, hlc, created_at)
             VALUES ('s1', 'do', 'test', 'owner', 'd', '0', '2026-01-01T00:00:00Z');
             UPDATE change_context SET change_set_seq = (SELECT seq FROM change_set WHERE id = 's1');
             INSERT INTO commodity (id, kind, code, name, scale) VALUES ('c', 'currency', 'USD', 'US dollar', 2);
             INSERT INTO account (id, name, kind, commodity_id) VALUES ('a', 'Cash', 'asset', 'c');
             INSERT INTO txn (id, post_date, currency_id, entered_at)
             VALUES ('t1', '2026-01-01', 'c', 'x'), ('t2', '2026-01-01', 'c', 'x');
             INSERT INTO split (id, txn_id, account_id, position, value, quantity)
             VALUES ('p1', 't1', 'a', 0, 0, 0);",
        )
        .unwrap();

        let moved = conn.execute("UPDATE split SET txn_id = 't2' WHERE id = 'p1'", []);

        let message = moved.unwrap_err().to_string();
        assert!(message.contains("cannot change"), "{message}");
        let subject: String = conn
            .query_row(
                "SELECT subject FROM change WHERE row_id = 'p1'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(subject, "txn:t1");
    }
}
