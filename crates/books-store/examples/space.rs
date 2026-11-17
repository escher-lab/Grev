//! Where a book's bytes go: every table and index, by the pages it fills.
//!
//! ```text
//! cargo run --release -p books-store --example space -- <book folder>
//! ```
//!
//! It reads SQLite's `dbstat` table, which counts every page of the file against the table
//! or index that owns it, then the average size of each column of the largest tables.

use std::env;
use std::path::PathBuf;

use rusqlite::{Connection, OpenFlags};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let dir: PathBuf = env::args_os()
        .nth(1)
        .ok_or("usage: space <book folder>")?
        .into();
    let conn = Connection::open_with_flags(
        dir.join("book.db"),
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;

    let page_size: i64 = conn.pragma_query_value(None, "page_size", |row| row.get(0))?;
    let page_count: i64 = conn.pragma_query_value(None, "page_count", |row| row.get(0))?;
    let free: i64 = conn.pragma_query_value(None, "freelist_count", |row| row.get(0))?;
    let total = page_size * page_count;
    println!(
        "{:.1} MB: {page_count} pages of {page_size} bytes, {free} free\n",
        mb(total)
    );

    println!(
        "{:<24} {:<14} {:>10} {:>7} {:>10} {:>9} {:>8}",
        "table or index", "of table", "rows", "pages", "MB", "share", "unused"
    );
    // A table keeps its rows in its leaf pages; an index keeps entries in every page.
    let mut statement = conn.prepare(
        "SELECT d.name, COALESCE(s.tbl_name, d.name),
                CASE WHEN s.type = 'index' THEN SUM(d.ncell)
                     ELSE SUM(d.ncell) FILTER (WHERE d.pagetype = 'leaf') END,
                COUNT(*), SUM(d.pgsize), SUM(d.unused)
           FROM dbstat d
           LEFT JOIN sqlite_schema s ON s.name = d.name
          GROUP BY d.name
          ORDER BY SUM(d.pgsize) DESC",
    )?;
    let mut rows = statement.query([])?;
    while let Some(row) = rows.next()? {
        let name: String = row.get(0)?;
        let table: String = row.get(1)?;
        let cells: Option<i64> = row.get(2)?;
        let pages: i64 = row.get(3)?;
        let bytes: i64 = row.get(4)?;
        let unused: i64 = row.get(5)?;
        println!(
            "{:<24} {:<14} {:>10} {:>7} {:>10.1} {:>8.1}% {:>7.0}%",
            name,
            if table == name { "" } else { &table },
            cells.unwrap_or(0),
            pages,
            mb(bytes),
            100.0 * bytes as f64 / total as f64,
            100.0 * unused as f64 / bytes.max(1) as f64,
        );
    }

    println!("\nAverage bytes per row, by column:");
    let tables: Vec<String> = conn
        .prepare(
            "SELECT name FROM sqlite_schema
              WHERE type = 'table' AND name NOT LIKE 'sqlite_%'
              ORDER BY name",
        )?
        .query_map([], |row| row.get(0))?
        .collect::<Result<_, _>>()?;
    for table in tables {
        let columns: Vec<String> = conn
            .prepare("SELECT name FROM pragma_table_info(?1) ORDER BY cid")?
            .query_map([&table], |row| row.get(0))?
            .collect::<Result<_, _>>()?;
        let sizes: Vec<String> = columns
            .iter()
            .map(|column| format!("AVG(COALESCE(length(CAST(\"{column}\" AS BLOB)), 0))"))
            .collect();
        let sql = format!("SELECT COUNT(*), {} FROM \"{table}\"", sizes.join(", "));
        conn.query_row(&sql, [], |row| {
            let count: i64 = row.get(0)?;
            let mut parts = Vec::new();
            for (index, column) in columns.iter().enumerate() {
                let average: Option<f64> = row.get(index + 1)?;
                parts.push(format!("{column} {:.1}", average.unwrap_or(0.0)));
            }
            println!("  {table} ({count} rows): {}", parts.join(", "));
            Ok(())
        })?;
    }
    Ok(())
}

fn mb(bytes: i64) -> f64 {
    bytes as f64 / 1_000_000.0
}
