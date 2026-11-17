//! Change sets: what they are, how they are ordered and sealed, and how they are replayed.

use blake3::Hasher;
use books_domain::ChangeSetId;
use jiff::Timestamp;
use rusqlite::Connection;
use rusqlite::types::Value as SqlValue;
use serde_json::Value as JsonValue;

use crate::error::StoreError;
use crate::schema::{TRACKED_TABLES, column_names};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ChangeKind {
    /// An action taken by a person or an import.
    Do,
    /// The reversal of an earlier change set.
    Undo,
    /// The reversal of an undo.
    Redo,
}

impl ChangeKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            ChangeKind::Do => "do",
            ChangeKind::Undo => "undo",
            ChangeKind::Redo => "redo",
        }
    }

    pub(crate) fn from_stored(text: &str) -> Result<Self, StoreError> {
        match text {
            "do" => Ok(ChangeKind::Do),
            "undo" => Ok(ChangeKind::Undo),
            "redo" => Ok(ChangeKind::Redo),
            other => Err(StoreError::corrupt(format!(
                "unknown change set kind `{other}`"
            ))),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ChangeOp {
    Insert,
    Update,
    Delete,
}

impl ChangeOp {
    pub const fn as_str(self) -> &'static str {
        match self {
            ChangeOp::Insert => "insert",
            ChangeOp::Update => "update",
            ChangeOp::Delete => "delete",
        }
    }

    pub(crate) fn from_stored(text: &str) -> Result<Self, StoreError> {
        match text {
            "insert" => Ok(ChangeOp::Insert),
            "update" => Ok(ChangeOp::Update),
            "delete" => Ok(ChangeOp::Delete),
            other => Err(StoreError::corrupt(format!(
                "unknown change operation `{other}`"
            ))),
        }
    }
}

/// One row altered: which row, how, and the whole row before and after as JSON.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ChangeRecord {
    pub seq: i64,
    pub table: String,
    pub row_id: String,
    pub op: ChangeOp,
    pub before: Option<String>,
    pub after: Option<String>,
}

/// A row that a change set altered, without its contents. Enough for a screen to know
/// what to ask for again.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Touched {
    pub table: String,
    pub row_id: String,
    pub op: ChangeOp,
}

impl From<&ChangeRecord> for Touched {
    fn from(change: &ChangeRecord) -> Self {
        Touched {
            table: change.table.clone(),
            row_id: change.row_id.clone(),
            op: change.op,
        }
    }
}

/// A committed change set.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ChangeSetRecord {
    /// Its position in this copy of the book's history.
    pub seq: i64,
    pub id: ChangeSetId,
    pub kind: ChangeKind,
    pub reverts: Option<ChangeSetId>,
    pub command: String,
    pub detail: String,
    pub actor: String,
    pub device_id: String,
    pub hlc: String,
    pub created_at: Timestamp,
    pub prev_hash: Option<String>,
    pub hash: String,
}

/// Who is making a change, on which device, and when.
///
/// The store never reads the clock or mints an id itself. The application layer supplies
/// both, which keeps every write reproducible in a test.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Stamp {
    pub id: ChangeSetId,
    pub at: Timestamp,
    pub actor: String,
    pub device_id: String,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct NewChangeSet {
    pub stamp: Stamp,
    /// A stable code for the action, such as `transaction.post`.
    pub command: String,
    /// What the action was about, in the user's own words.
    pub detail: String,
}

/// Which way to apply a recorded change.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Direction {
    /// Do what the change did. Used to replay history onto another copy of the book.
    Forward,
    /// Put back what the change replaced. Used by undo and redo.
    Inverse,
}

// ---------------------------------------------------------------------------------------
// The hybrid logical clock
// ---------------------------------------------------------------------------------------

const MAX_COUNTER: u32 = 99_999;

/// The next clock value: thirteen digits of milliseconds, five of counter, then the device.
///
/// It never runs backwards. If the wall clock has not moved past the latest value already
/// in the book (two changes in one millisecond, or a clock set back), the counter ticks
/// instead. Because the fields are fixed-width, sorting the text sorts the changes.
pub(crate) fn next_hlc(latest: Option<&str>, now_ms: i64, device_id: &str) -> String {
    let now = now_ms.max(0).unsigned_abs();
    let (ms, counter) = match latest.and_then(parse_hlc) {
        Some((last_ms, last_counter)) if last_ms >= now => {
            if last_counter >= MAX_COUNTER {
                (last_ms + 1, 0)
            } else {
                (last_ms, last_counter + 1)
            }
        }
        _ => (now, 0),
    };
    format!("{ms:013}-{counter:05}-{device_id}")
}

fn parse_hlc(text: &str) -> Option<(u64, u32)> {
    let mut parts = text.splitn(3, '-');
    let ms = parts.next()?.parse().ok()?;
    let counter = parts.next()?.parse().ok()?;
    Some((ms, counter))
}

// ---------------------------------------------------------------------------------------
// The hash chain
// ---------------------------------------------------------------------------------------

/// A change set exactly as stored, text for text. Hashes are computed over this form so
/// that reading a value and writing it back can never change a hash.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct StoredChangeSet {
    pub seq: i64,
    pub id: String,
    pub kind: String,
    pub reverts: Option<String>,
    pub command: String,
    pub detail: String,
    pub actor: String,
    pub device_id: String,
    pub hlc: String,
    pub created_at: String,
    pub prev_hash: Option<String>,
    pub hash: Option<String>,
}

impl StoredChangeSet {
    pub(crate) const COLUMNS: &'static str = "seq, id, kind, reverts, command, detail, actor, device_id, hlc, created_at, prev_hash, hash";

    pub(crate) fn from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Self> {
        Ok(StoredChangeSet {
            seq: row.get(0)?,
            id: row.get(1)?,
            kind: row.get(2)?,
            reverts: row.get(3)?,
            command: row.get(4)?,
            detail: row.get(5)?,
            actor: row.get(6)?,
            device_id: row.get(7)?,
            hlc: row.get(8)?,
            created_at: row.get(9)?,
            prev_hash: row.get(10)?,
            hash: row.get(11)?,
        })
    }

    pub(crate) fn into_record(self) -> Result<ChangeSetRecord, StoreError> {
        let seq = self.seq;
        let unreadable =
            |what: &str| StoreError::corrupt(format!("change set {seq} has an unreadable {what}"));
        Ok(ChangeSetRecord {
            seq,
            id: self.id.parse().map_err(|_| unreadable("id"))?,
            kind: ChangeKind::from_stored(&self.kind)?,
            reverts: match &self.reverts {
                Some(text) => Some(text.parse().map_err(|_| unreadable("reference"))?),
                None => None,
            },
            created_at: self
                .created_at
                .parse()
                .map_err(|_| unreadable("timestamp"))?,
            hash: self.hash.ok_or_else(|| unreadable("hash"))?,
            command: self.command,
            detail: self.detail,
            actor: self.actor,
            device_id: self.device_id,
            hlc: self.hlc,
            prev_hash: self.prev_hash,
        })
    }
}

/// The hash that seals a change set: everything about it and every row it altered, bound
/// to the hash of the change set before it.
pub(crate) fn seal(set: &StoredChangeSet, changes: &[ChangeRecord]) -> String {
    let mut hasher = Hasher::new();
    put(&mut hasher, "books.change_set.v1");
    put_optional(&mut hasher, set.prev_hash.as_deref());
    put(&mut hasher, &set.id);
    put(&mut hasher, &set.kind);
    put_optional(&mut hasher, set.reverts.as_deref());
    put(&mut hasher, &set.command);
    put(&mut hasher, &set.detail);
    put(&mut hasher, &set.actor);
    put(&mut hasher, &set.device_id);
    put(&mut hasher, &set.hlc);
    put(&mut hasher, &set.created_at);
    hasher.update(&(changes.len() as u64).to_le_bytes());
    for change in changes {
        put(&mut hasher, &change.table);
        put(&mut hasher, &change.row_id);
        put(&mut hasher, change.op.as_str());
        put_optional(&mut hasher, change.before.as_deref());
        put_optional(&mut hasher, change.after.as_deref());
    }
    hasher.finalize().to_hex().to_string()
}

/// Every field is written with its length first, so no two different sets of fields can
/// run together into the same bytes.
fn put(hasher: &mut Hasher, field: &str) {
    hasher.update(&(field.len() as u64).to_le_bytes());
    hasher.update(field.as_bytes());
}

fn put_optional(hasher: &mut Hasher, field: Option<&str>) {
    match field {
        None => {
            hasher.update(&[0]);
        }
        Some(field) => {
            hasher.update(&[1]);
            put(hasher, field);
        }
    }
}

// ---------------------------------------------------------------------------------------
// Applying a recorded change
// ---------------------------------------------------------------------------------------

/// Applies one recorded change to the database, forwards or in reverse.
///
/// The table must be one that records changes and the row image must name exactly that
/// table's columns: the history is data, and data is not trusted to choose which SQL runs.
pub(crate) fn apply(
    conn: &Connection,
    change: &ChangeRecord,
    direction: Direction,
) -> Result<(), StoreError> {
    let table = change.table.as_str();
    if !TRACKED_TABLES.contains(&table) {
        return Err(StoreError::UnknownTable {
            table: table.to_owned(),
        });
    }
    let columns = column_names(conn, table)?;

    match (direction, change.op) {
        (Direction::Forward, ChangeOp::Insert) => insert_row(conn, change, &columns, &change.after),
        (Direction::Inverse, ChangeOp::Delete) => {
            insert_row(conn, change, &columns, &change.before)
        }
        (Direction::Forward, ChangeOp::Update) => update_row(conn, change, &columns, &change.after),
        (Direction::Inverse, ChangeOp::Update) => {
            update_row(conn, change, &columns, &change.before)
        }
        (Direction::Forward, ChangeOp::Delete) | (Direction::Inverse, ChangeOp::Insert) => {
            delete_row(conn, change)
        }
    }
}

fn insert_row(
    conn: &Connection,
    change: &ChangeRecord,
    columns: &[String],
    image: &Option<String>,
) -> Result<(), StoreError> {
    let values = row_values(change, columns, image)?;
    let names: Vec<String> = columns
        .iter()
        .map(|column| format!("\"{column}\""))
        .collect();
    let slots: Vec<String> = (1..=columns.len()).map(|n| format!("?{n}")).collect();
    let sql = format!(
        "INSERT INTO \"{}\" ({}) VALUES ({})",
        change.table,
        names.join(", "),
        slots.join(", ")
    );
    conn.execute(&sql, rusqlite::params_from_iter(values))?;
    Ok(())
}

fn update_row(
    conn: &Connection,
    change: &ChangeRecord,
    columns: &[String],
    image: &Option<String>,
) -> Result<(), StoreError> {
    let mut values = row_values(change, columns, image)?;
    let assignments: Vec<String> = columns
        .iter()
        .enumerate()
        .map(|(index, column)| format!("\"{column}\" = ?{}", index + 1))
        .collect();
    // `id = ?` rather than a cast, so the primary key index is used. Where the id column
    // is an integer (the one-row book table), SQLite converts the text for the comparison.
    let sql = format!(
        "UPDATE \"{}\" SET {} WHERE id = ?{}",
        change.table,
        assignments.join(", "),
        columns.len() + 1
    );
    values.push(SqlValue::Text(change.row_id.clone()));
    let updated = conn.execute(&sql, rusqlite::params_from_iter(values))?;
    expect_one_row(updated, change)
}

fn delete_row(conn: &Connection, change: &ChangeRecord) -> Result<(), StoreError> {
    let sql = format!("DELETE FROM \"{}\" WHERE id = ?1", change.table);
    let deleted = conn.execute(&sql, [&change.row_id])?;
    expect_one_row(deleted, change)
}

fn expect_one_row(affected: usize, change: &ChangeRecord) -> Result<(), StoreError> {
    if affected == 1 {
        Ok(())
    } else {
        Err(StoreError::corrupt(format!(
            "change {} expected row {} of `{}` to exist, but it does not",
            change.seq, change.row_id, change.table
        )))
    }
}

/// Reads a row image into one SQL value per column, in column order.
fn row_values(
    change: &ChangeRecord,
    columns: &[String],
    image: &Option<String>,
) -> Result<Vec<SqlValue>, StoreError> {
    let seq = change.seq;
    let text = image.as_deref().ok_or_else(|| {
        StoreError::corrupt(format!("change {seq} is missing the row it should restore"))
    })?;
    let parsed: JsonValue = serde_json::from_str(text).map_err(|error| {
        StoreError::corrupt(format!("change {seq} holds unreadable JSON: {error}"))
    })?;
    let JsonValue::Object(fields) = parsed else {
        return Err(StoreError::corrupt(format!(
            "change {seq} does not hold a row"
        )));
    };
    if fields.len() != columns.len() {
        return Err(StoreError::corrupt(format!(
            "change {seq} holds {} columns, but `{}` has {}",
            fields.len(),
            change.table,
            columns.len()
        )));
    }

    columns
        .iter()
        .map(|column| match fields.get(column) {
            None => Err(StoreError::corrupt(format!(
                "change {seq} has no value for `{column}`"
            ))),
            Some(JsonValue::Null) => Ok(SqlValue::Null),
            Some(JsonValue::String(text)) => Ok(SqlValue::Text(text.clone())),
            Some(JsonValue::Number(number)) => match (number.as_i64(), number.as_f64()) {
                (Some(integer), _) => Ok(SqlValue::Integer(integer)),
                (None, Some(real)) => Ok(SqlValue::Real(real)),
                (None, None) => Err(StoreError::corrupt(format!(
                    "change {seq} has an unreadable number in `{column}`"
                ))),
            },
            Some(_) => Err(StoreError::corrupt(format!(
                "change {seq} has a nested value in `{column}`"
            ))),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_clock_follows_the_wall_clock_when_it_moves_forward() {
        let first = next_hlc(None, 1_000, "dev");
        assert_eq!(first, "0000000001000-00000-dev");
        assert_eq!(
            next_hlc(Some(&first), 2_000, "dev"),
            "0000000002000-00000-dev"
        );
    }

    #[test]
    fn the_clock_ticks_its_counter_when_the_wall_clock_stands_still_or_runs_back() {
        let first = next_hlc(None, 5_000, "dev");
        let second = next_hlc(Some(&first), 5_000, "dev");
        let third = next_hlc(Some(&second), 4_000, "dev");
        assert_eq!(second, "0000000005000-00001-dev");
        assert_eq!(third, "0000000005000-00002-dev");
        assert!(first < second && second < third);
    }

    #[test]
    fn a_full_counter_rolls_into_the_next_millisecond() {
        let full = format!("{:013}-{:05}-dev", 5_000, MAX_COUNTER);
        let next = next_hlc(Some(&full), 5_000, "dev");
        assert_eq!(next, "0000000005001-00000-dev");
        assert!(full < next);
    }

    #[test]
    fn a_clock_before_1970_is_treated_as_zero_rather_than_wrapping() {
        assert_eq!(next_hlc(None, -5, "dev"), "0000000000000-00000-dev");
    }

    fn stored(detail: &str, prev_hash: Option<&str>) -> StoredChangeSet {
        StoredChangeSet {
            seq: 1,
            id: "0193a5b2-7c4e-7d3a-9f10-2b6c8e4d1a57".into(),
            kind: "do".into(),
            reverts: None,
            command: "transaction.post".into(),
            detail: detail.into(),
            actor: "owner".into(),
            device_id: "dev".into(),
            hlc: "0000000001000-00000-dev".into(),
            created_at: "2026-11-16T10:00:00Z".into(),
            prev_hash: prev_hash.map(str::to_owned),
            hash: None,
        }
    }

    fn change(after: &str) -> ChangeRecord {
        ChangeRecord {
            seq: 1,
            table: "txn".into(),
            row_id: "t1".into(),
            op: ChangeOp::Insert,
            before: None,
            after: Some(after.into()),
        }
    }

    #[test]
    fn a_seal_changes_when_anything_it_covers_changes() {
        let base = seal(&stored("Groceries", None), &[change("{\"id\":\"t1\"}")]);
        assert_eq!(
            base,
            seal(&stored("Groceries", None), &[change("{\"id\":\"t1\"}")])
        );
        assert_ne!(
            base,
            seal(&stored("Groceries!", None), &[change("{\"id\":\"t1\"}")])
        );
        assert_ne!(
            base,
            seal(
                &stored("Groceries", Some("abc")),
                &[change("{\"id\":\"t1\"}")]
            )
        );
        assert_ne!(
            base,
            seal(&stored("Groceries", None), &[change("{\"id\":\"t2\"}")])
        );
        assert_ne!(base, seal(&stored("Groceries", None), &[]));
    }

    #[test]
    fn fields_cannot_run_together_into_the_same_seal() {
        let mut left = stored("ab", None);
        left.actor = "c".into();
        let mut right = stored("a", None);
        right.actor = "bc".into();
        assert_ne!(seal(&left, &[]), seal(&right, &[]));
    }

    #[test]
    fn an_absent_field_differs_from_an_empty_one() {
        let absent = stored("x", None);
        let empty = stored("x", Some(""));
        assert_ne!(seal(&absent, &[]), seal(&empty, &[]));
    }
}
