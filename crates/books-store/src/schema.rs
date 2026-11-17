//! The schema, its migrations, and the triggers that record every change.

use rusqlite::{Connection, TransactionBehavior};

use crate::error::StoreError;

/// Written into the database header so a book can be told from any other SQLite file.
/// The bytes spell "BOOK".
pub(crate) const APPLICATION_ID: i32 = 0x424F_4F4B;

/// Forward-only migrations. Each entry takes the schema from the version before it to its
/// own version. Released entries are never edited; a change is always a new entry.
const MIGRATIONS: &[(i32, &str)] = &[(1, include_str!("migrations/0001_init.sql"))];

/// The schema version this build reads and writes.
pub const SCHEMA_VERSION: i32 = MIGRATIONS[MIGRATIONS.len() - 1].0;

/// The tables whose rows make up the book, parents before children. Every write to one of
/// them is recorded in the change history.
pub const TRACKED_TABLES: &[&str] = &["commodity", "book", "account", "txn", "split"];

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

    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    for (version, sql) in MIGRATIONS {
        if *version > current {
            tx.execute_batch(sql)?;
        }
    }
    rebuild_change_triggers(&tx)?;
    tx.pragma_update(None, "user_version", SCHEMA_VERSION)?;
    tx.commit()?;
    Ok(())
}

/// Drops and recreates the change triggers from the tables as they now stand.
///
/// Running this after every migration is what keeps the triggers in step with the
/// tables: a migration that adds a column cannot forget to record it.
fn rebuild_change_triggers(conn: &Connection) -> Result<(), StoreError> {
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

fn change_triggers_sql(table: &str, columns: &[String]) -> String {
    const CONTEXT: &str = "(SELECT change_set_id FROM change_context WHERE id = 1)";
    let new_row = row_json("NEW.", columns);
    let old_row = row_json("OLD.", columns);
    format!(
        r#"
DROP TRIGGER IF EXISTS {table}_change_insert;
DROP TRIGGER IF EXISTS {table}_change_update;
DROP TRIGGER IF EXISTS {table}_change_delete;

CREATE TRIGGER {table}_change_insert AFTER INSERT ON "{table}"
BEGIN
    SELECT RAISE(ABORT, '{NO_CHANGE_SET}') WHERE {CONTEXT} IS NULL;
    INSERT INTO change (change_set_id, tbl, row_id, op, before, after)
    VALUES ({CONTEXT}, '{table}', CAST(NEW.id AS TEXT), 'insert', NULL, {new_row});
END;

CREATE TRIGGER {table}_change_update AFTER UPDATE ON "{table}"
BEGIN
    SELECT RAISE(ABORT, '{NO_CHANGE_SET}') WHERE {CONTEXT} IS NULL;
    SELECT RAISE(ABORT, 'books: the id of a row cannot change') WHERE OLD.id IS NOT NEW.id;
    INSERT INTO change (change_set_id, tbl, row_id, op, before, after)
    SELECT {CONTEXT}, '{table}', CAST(NEW.id AS TEXT), 'update', {old_row}, {new_row}
     WHERE {old_row} IS NOT {new_row};
END;

CREATE TRIGGER {table}_change_delete AFTER DELETE ON "{table}"
BEGIN
    SELECT RAISE(ABORT, '{NO_CHANGE_SET}') WHERE {CONTEXT} IS NULL;
    INSERT INTO change (change_set_id, tbl, row_id, op, before, after)
    VALUES ({CONTEXT}, '{table}', CAST(OLD.id AS TEXT), 'delete', {old_row}, NULL);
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
}
