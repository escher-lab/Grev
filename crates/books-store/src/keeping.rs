//! Keeping documents: how long each kind is kept, and the originals removed for good.

use std::collections::{HashMap, HashSet};

use books_domain::{RemovedOriginalId, RetentionRuleId};
use jiff::Timestamp;
use rusqlite::params;

use crate::documents::DocumentKind;
use crate::error::StoreError;
use crate::queries::{Queries, parse};
use crate::store::Writer;

/// Where a keeping period is counted from.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum CountedFrom {
    /// The date on the document.
    Date,
    /// The end of the year the document is dated in.
    YearEnd,
}

impl CountedFrom {
    pub const fn as_str(self) -> &'static str {
        match self {
            CountedFrom::Date => "date",
            CountedFrom::YearEnd => "year_end",
        }
    }

    pub fn from_stored(text: &str) -> Option<Self> {
        match text {
            "date" => Some(CountedFrom::Date),
            "year_end" => Some(CountedFrom::YearEnd),
            _ => None,
        }
    }
}

/// How long documents of one kind are kept.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct RetentionRule {
    pub id: RetentionRuleId,
    pub kind: DocumentKind,
    pub years: u32,
    pub counted_from: CountedFrom,
}

/// An original taken out of the documents folder for good.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct RemovedOriginalRow {
    pub id: RemovedOriginalId,
    pub hash: String,
    pub media_type: String,
    pub size: u64,
    /// What the book last called its file.
    pub file_name: String,
    pub removed_at: Timestamp,
    pub removed_by: String,
}

/// What the history last knew of the document record that held an original.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct LastKnown {
    /// The record as it last stood, as JSON: as it was when it went, or as it is now.
    pub image: String,
    /// When that last change was made.
    pub at: String,
    /// Whether the record is gone: deleted, or its adding undone.
    pub gone: bool,
}

/// The history of document records, as SQL over `change c` joined to `change_set s`: every
/// change to one, through the subject index.
const DOCUMENT_CHANGES: &str = "change c JOIN change_set s ON s.seq = c.change_set_seq
     WHERE c.subject >= 'document:' AND c.subject < 'document;' AND c.tbl = 'document'";

// ---------------------------------------------------------------------------------------
// Writing
// ---------------------------------------------------------------------------------------

impl Writer<'_> {
    /// Sets how long documents of a kind are kept, in place of any period set before. A
    /// period already set keeps its id.
    pub fn set_retention_rule(&self, rule: &RetentionRule) -> Result<(), StoreError> {
        self.conn
            .prepare_cached(
                "INSERT INTO retention_rule (id, kind, years, counted_from) VALUES (?1, ?2, ?3, ?4)
                     ON CONFLICT (kind)
                     DO UPDATE SET years = excluded.years, counted_from = excluded.counted_from",
            )?
            .execute(params![
                rule.id.to_string(),
                rule.kind.as_str(),
                i64::from(rule.years),
                rule.counted_from.as_str(),
            ])?;
        Ok(())
    }

    /// Takes away a kind's keeping period. False if it had none.
    pub fn delete_retention_rule(&self, kind: DocumentKind) -> Result<bool, StoreError> {
        let deleted = self
            .conn
            .prepare_cached("DELETE FROM retention_rule WHERE kind = ?1")?
            .execute([kind.as_str()])?;
        Ok(deleted == 1)
    }

    /// Records that an original was removed for good.
    pub fn insert_removed_original(&self, row: &RemovedOriginalRow) -> Result<(), StoreError> {
        self.conn
            .prepare_cached(
                "INSERT INTO removed_original
                     (id, hash, media_type, size, file_name, removed_at, removed_by)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            )?
            .execute(params![
                row.id.to_string(),
                row.hash,
                row.media_type,
                i64::try_from(row.size).unwrap_or(i64::MAX),
                row.file_name,
                row.removed_at.to_string(),
                row.removed_by,
            ])?;
        Ok(())
    }
}

// ---------------------------------------------------------------------------------------
// Reading
// ---------------------------------------------------------------------------------------

impl Queries<'_> {
    /// Every keeping period set, in the order of [`DocumentKind::ALL`].
    pub fn retention_rules(&self) -> Result<Vec<RetentionRule>, StoreError> {
        let mut statement = self
            .conn
            .prepare_cached("SELECT id, kind, years, counted_from FROM retention_rule")?;
        let mut rows = statement.query([])?;
        let mut rules = Vec::new();
        while let Some(row) = rows.next()? {
            let id: String = row.get(0)?;
            let kind: String = row.get(1)?;
            let years: i64 = row.get(2)?;
            let counted_from: String = row.get(3)?;
            rules.push(RetentionRule {
                id: parse(&id, "keeping period id")?,
                kind: DocumentKind::from_stored(&kind).ok_or_else(|| {
                    StoreError::corrupt(format!("`{kind}` is not a kind of document"))
                })?,
                years: u32::try_from(years).map_err(StoreError::corrupt)?,
                counted_from: CountedFrom::from_stored(&counted_from).ok_or_else(|| {
                    StoreError::corrupt(format!("`{counted_from}` is not where a period starts"))
                })?,
            });
        }
        rules.sort_by_key(|rule| DocumentKind::ALL.iter().position(|kind| *kind == rule.kind));
        Ok(rules)
    }

    /// Every original removed for good, latest first.
    pub fn removed_originals(&self) -> Result<Vec<RemovedOriginalRow>, StoreError> {
        let mut statement = self.conn.prepare_cached(
            "SELECT id, hash, media_type, size, file_name, removed_at, removed_by
               FROM removed_original ORDER BY removed_at DESC, id DESC",
        )?;
        let mut rows = statement.query([])?;
        let mut removed = Vec::new();
        while let Some(row) = rows.next()? {
            let id: String = row.get(0)?;
            let size: i64 = row.get(3)?;
            let removed_at: String = row.get(5)?;
            removed.push(RemovedOriginalRow {
                id: parse(&id, "removed original id")?,
                hash: row.get(1)?,
                media_type: row.get(2)?,
                size: u64::try_from(size).map_err(StoreError::corrupt)?,
                file_name: row.get(4)?,
                removed_at: parse(&removed_at, "moment")?,
                removed_by: row.get(6)?,
            });
        }
        Ok(removed)
    }

    /// What the history last knew of the document records that held each of these originals,
    /// by hash. An original no record ever held is left out.
    pub fn last_known_documents(
        &self,
        hashes: &HashSet<String>,
    ) -> Result<HashMap<String, LastKnown>, StoreError> {
        let mut known = HashMap::new();
        if hashes.is_empty() {
            return Ok(known);
        }
        let mut statement = self.conn.prepare_cached(&format!(
            "SELECT json_extract(COALESCE(c.after, c.before), '$.hash'),
                    COALESCE(c.after, c.before), c.after IS NULL, s.created_at
               FROM {DOCUMENT_CHANGES}
              ORDER BY c.seq"
        ))?;
        let mut rows = statement.query([])?;
        while let Some(row) = rows.next()? {
            let Some(hash) = row.get::<_, Option<String>>(0)? else {
                continue;
            };
            if hashes.contains(&hash) {
                // Later changes come later, and take the place of earlier ones.
                known.insert(
                    hash,
                    LastKnown {
                        image: row.get(1)?,
                        gone: row.get(2)?,
                        at: row.get(3)?,
                    },
                );
            }
        }
        Ok(known)
    }

    /// Every original the book has ever held: those its documents hold now, those its history
    /// says a document once held, and those removed for good.
    pub fn hashes_ever_known(&self) -> Result<HashSet<String>, StoreError> {
        let mut statement = self.conn.prepare_cached(&format!(
            "SELECT hash FROM document
             UNION SELECT json_extract(COALESCE(c.after, c.before), '$.hash') FROM {DOCUMENT_CHANGES}
             UNION SELECT hash FROM removed_original"
        ))?;
        let mut rows = statement.query([])?;
        let mut hashes = HashSet::new();
        while let Some(row) = rows.next()? {
            if let Some(hash) = row.get::<_, Option<String>>(0)? {
                hashes.insert(hash);
            }
        }
        Ok(hashes)
    }
}
