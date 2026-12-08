//! A book's own templates: one for each kind of printed document, kept in place of the one
//! Books comes with.

use books_domain::TemplateId;
use jiff::Timestamp;
use rusqlite::{OptionalExtension, Row, params};

use crate::error::StoreError;
use crate::queries::{Queries, parse};
use crate::store::Writer;

/// A template the book keeps for one kind of printed document.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct TemplateRow {
    pub id: TemplateId,
    /// What it sets, such as `invoice`.
    pub kind: String,
    /// The name the file had when it was brought in.
    pub file_name: String,
    /// The template itself, as Typst's text.
    pub content: String,
    pub added_at: Timestamp,
}

const TEMPLATE_COLUMNS: &str = "id, kind, file_name, content, added_at";

fn read_template(row: &Row<'_>) -> Result<TemplateRow, StoreError> {
    let id: String = row.get(0)?;
    let added_at: String = row.get(4)?;
    Ok(TemplateRow {
        id: parse(&id, "template id")?,
        kind: row.get(1)?,
        file_name: row.get(2)?,
        content: row.get(3)?,
        added_at: parse(&added_at, "time")?,
    })
}

impl Writer<'_> {
    /// Keeps a template for its kind, in place of any the book kept for it before.
    pub fn put_template(&self, row: &TemplateRow) -> Result<(), StoreError> {
        let updated = self.conn.execute(
            "UPDATE template SET file_name = ?2, content = ?3, added_at = ?4 WHERE kind = ?1",
            params![
                row.kind,
                row.file_name,
                row.content,
                row.added_at.to_string()
            ],
        )?;
        if updated == 0 {
            self.conn.execute(
                &format!("INSERT INTO template ({TEMPLATE_COLUMNS}) VALUES (?1, ?2, ?3, ?4, ?5)"),
                params![
                    row.id.to_string(),
                    row.kind,
                    row.file_name,
                    row.content,
                    row.added_at.to_string()
                ],
            )?;
        }
        Ok(())
    }

    /// Lets go of the book's own template for a kind, if it keeps one. Answers whether it did.
    pub fn delete_template(&self, kind: &str) -> Result<bool, StoreError> {
        Ok(self
            .conn
            .execute("DELETE FROM template WHERE kind = ?1", [kind])?
            > 0)
    }
}

impl Queries<'_> {
    /// The book's own template for a kind, if it keeps one.
    pub fn template(&self, kind: &str) -> Result<Option<TemplateRow>, StoreError> {
        let sql = format!("SELECT {TEMPLATE_COLUMNS} FROM template WHERE kind = ?1");
        self.conn
            .query_row(&sql, [kind], |row| Ok(read_template(row)))
            .optional()?
            .transpose()
    }
}
