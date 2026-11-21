//! The cache of what reading found, beside the book in `cache/`: the reading of each original by
//! its hash, a full-text index of the words found, and the pictures made, as files.
//!
//! It is never part of the book's history. Deleting it costs only the time to read every
//! document again, and a cache of another layout is deleted and made afresh.
//!
//! The book's engine and its reading queue each open their own connection, so the screens can
//! ask about one document while the queue writes another; the database runs in write-ahead mode
//! so neither waits long for the other.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use rusqlite::{Connection, OpenFlags, OptionalExtension, params};

use crate::reading::{PictureFormat, READER_VERSION, Reading};

/// The cache's folder within a book's folder.
pub const CACHE_DIR: &str = "cache";
const DATABASE: &str = "documents.db";
/// The version of the cache's own layout.
const LAYOUT: i64 = 1;

const SCHEMA: &str = "
CREATE TABLE reading (
    hash TEXT PRIMARY KEY,
    state TEXT NOT NULL CHECK (state IN ('read', 'failed')),
    code TEXT,
    detail TEXT,
    reader INTEGER NOT NULL,
    engine TEXT,
    page_count INTEGER NOT NULL DEFAULT 0,
    reading TEXT,
    read_at TEXT NOT NULL,
    took_ms INTEGER NOT NULL DEFAULT 0
) STRICT;
CREATE VIRTUAL TABLE reading_text USING fts5(
    hash UNINDEXED,
    text,
    tokenize = 'unicode61 remove_diacritics 2'
);
";

/// Where a cache is kept: a folder, or for a book that lives only in memory, memory shared by
/// every connection to it.
#[derive(Clone, Debug)]
pub enum CachePlace {
    Folder(PathBuf),
    Memory {
        name: String,
        pictures: Arc<Mutex<HashMap<String, Vec<u8>>>>,
    },
}

impl CachePlace {
    /// The cache of the book in `book_dir`.
    pub fn of_book(book_dir: &Path) -> Self {
        CachePlace::Folder(book_dir.join(CACHE_DIR))
    }

    /// A cache in memory, with a name no other has.
    pub fn in_memory() -> Self {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let number = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        CachePlace::Memory {
            name: format!("books-cache-{}-{number}", std::process::id()),
            pictures: Arc::default(),
        }
    }
}

/// How far reading one original has got, as the cache knows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Known {
    /// Read by this version of the reader.
    Read { pages: u32 },
    /// Could not be read, and why.
    Failed { code: String },
}

/// One original's reading, as the cache keeps it.
#[derive(Clone, Debug, PartialEq)]
pub struct Stored {
    pub reading: Option<Reading>,
    pub code: Option<String>,
    pub detail: Option<String>,
    pub engine: Option<String>,
    pub read_at: String,
    pub took_ms: u64,
}

/// A connection to a cache.
pub struct Cache {
    connection: Connection,
    place: CachePlace,
}

impl Cache {
    /// Opens the cache, making it if there is none, and making it afresh if it was laid out by
    /// another version.
    pub fn open(place: &CachePlace) -> rusqlite::Result<Self> {
        let connection = match place {
            CachePlace::Folder(folder) => {
                std::fs::create_dir_all(folder)
                    .map_err(|error| rusqlite::Error::ToSqlConversionFailure(Box::new(error)))?;
                let path = folder.join(DATABASE);
                let connection = Connection::open(&path)?;
                let layout: i64 =
                    connection.query_row("PRAGMA user_version", [], |row| row.get(0))?;
                if layout != LAYOUT && layout != 0 {
                    drop(connection);
                    // Another layout: start again. The pictures go too, since nothing points at
                    // them any more.
                    let _ = std::fs::remove_file(&path);
                    let _ = std::fs::remove_file(folder.join(format!("{DATABASE}-wal")));
                    let _ = std::fs::remove_file(folder.join(format!("{DATABASE}-shm")));
                    let _ = std::fs::remove_dir_all(folder.join("pages"));
                    let _ = std::fs::remove_dir_all(folder.join("thumbs"));
                    Connection::open(&path)?
                } else {
                    connection
                }
            }
            CachePlace::Memory { name, .. } => Connection::open_with_flags(
                format!("file:{name}?mode=memory&cache=shared"),
                OpenFlags::SQLITE_OPEN_READ_WRITE
                    | OpenFlags::SQLITE_OPEN_CREATE
                    | OpenFlags::SQLITE_OPEN_URI,
            )?,
        };
        connection.busy_timeout(Duration::from_secs(5))?;
        if matches!(place, CachePlace::Folder(_)) {
            connection.pragma_update(None, "journal_mode", "WAL")?;
            connection.pragma_update(None, "synchronous", "NORMAL")?;
        }
        let layout: i64 = connection.query_row("PRAGMA user_version", [], |row| row.get(0))?;
        if layout == 0 {
            let made = connection.execute_batch(&format!(
                "BEGIN IMMEDIATE; {SCHEMA} PRAGMA user_version = {LAYOUT}; COMMIT;"
            ));
            if made.is_err() {
                // Another connection made it first.
                let _ = connection.execute_batch("ROLLBACK");
                let again: i64 =
                    connection.query_row("PRAGMA user_version", [], |row| row.get(0))?;
                if again != LAYOUT {
                    made?;
                }
            }
        }
        Ok(Self {
            connection,
            place: place.clone(),
        })
    }

    /// How far reading has got for each of these originals, for those this version of the
    /// reader has read or failed to read. Readings by an earlier version count as not read.
    pub fn known(&self, hashes: &[&str]) -> rusqlite::Result<HashMap<String, Known>> {
        let mut known = HashMap::with_capacity(hashes.len());
        let mut statement = self.connection.prepare_cached(
            "SELECT state, code, page_count FROM reading WHERE hash = ?1 AND reader = ?2",
        )?;
        for hash in hashes {
            let found = statement
                .query_row(params![hash, READER_VERSION], |row| {
                    let state: String = row.get(0)?;
                    Ok(if state == "read" {
                        Known::Read { pages: row.get(2)? }
                    } else {
                        Known::Failed {
                            code: row.get::<_, Option<String>>(1)?.unwrap_or_default(),
                        }
                    })
                })
                .optional()?;
            if let Some(found) = found {
                known.insert((*hash).to_owned(), found);
            }
        }
        Ok(known)
    }

    /// When this version of the reader read an original, if it has read it.
    pub fn read_at(&self, hash: &str) -> rusqlite::Result<Option<String>> {
        self.connection
            .prepare_cached(
                "SELECT read_at FROM reading WHERE hash = ?1 AND reader = ?2 AND state = 'read'",
            )?
            .query_row(params![hash, READER_VERSION], |row| row.get(0))
            .optional()
    }

    /// Everything kept about one original's reading, if this version of the reader made it.
    pub fn stored(&self, hash: &str) -> rusqlite::Result<Option<Stored>> {
        self.connection
            .query_row(
                "SELECT reading, code, detail, engine, read_at, took_ms FROM reading \
                 WHERE hash = ?1 AND reader = ?2",
                params![hash, READER_VERSION],
                |row| {
                    let reading: Option<String> = row.get(0)?;
                    Ok(Stored {
                        reading: reading.and_then(|json| serde_json::from_str(&json).ok()),
                        code: row.get(1)?,
                        detail: row.get(2)?,
                        engine: row.get(3)?,
                        read_at: row.get(4)?,
                        took_ms: row.get::<_, i64>(5)?.max(0) as u64,
                    })
                },
            )
            .optional()
    }

    /// Keeps a reading, its pictures (in the order its `pictures` list them) and its words for
    /// searching, in place of any earlier reading of the same original. `text` is what is
    /// searched: the pages' text and an e-invoice's own words.
    pub fn save_read(
        &mut self,
        hash: &str,
        reading: &Reading,
        pictures: &[Vec<u8>],
        text: &str,
        read_at: &str,
        took_ms: u64,
    ) -> rusqlite::Result<()> {
        for (picture, bytes) in reading.pictures.iter().zip(pictures) {
            self.put_picture(&picture_key(hash, picture.page, picture.format), bytes)?;
        }
        let json = serde_json::to_string(reading)
            .map_err(|error| rusqlite::Error::ToSqlConversionFailure(Box::new(error)))?;
        let transaction = self.connection.transaction()?;
        transaction.execute(
            "INSERT OR REPLACE INTO reading \
             (hash, state, code, detail, reader, engine, page_count, reading, read_at, took_ms) \
             VALUES (?1, 'read', NULL, NULL, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                hash,
                READER_VERSION,
                reading.engine,
                reading.page_count,
                json,
                read_at,
                took_ms as i64
            ],
        )?;
        transaction.execute("DELETE FROM reading_text WHERE hash = ?1", [hash])?;
        transaction.execute(
            "INSERT INTO reading_text (hash, text) VALUES (?1, ?2)",
            params![hash, text],
        )?;
        transaction.commit()
    }

    /// Keeps that an original could not be read, and why.
    pub fn save_failed(
        &mut self,
        hash: &str,
        code: &str,
        detail: Option<&str>,
        read_at: &str,
        took_ms: u64,
    ) -> rusqlite::Result<()> {
        let transaction = self.connection.transaction()?;
        transaction.execute(
            "INSERT OR REPLACE INTO reading \
             (hash, state, code, detail, reader, engine, page_count, reading, read_at, took_ms) \
             VALUES (?1, 'failed', ?2, ?3, ?4, NULL, 0, NULL, ?5, ?6)",
            params![hash, code, detail, READER_VERSION, read_at, took_ms as i64],
        )?;
        transaction.execute("DELETE FROM reading_text WHERE hash = ?1", [hash])?;
        transaction.commit()
    }

    /// Forgets an original's reading, so that it is read again.
    pub fn forget(&mut self, hash: &str) -> rusqlite::Result<()> {
        let transaction = self.connection.transaction()?;
        transaction.execute("DELETE FROM reading WHERE hash = ?1", [hash])?;
        transaction.execute("DELETE FROM reading_text WHERE hash = ?1", [hash])?;
        transaction.commit()
    }

    /// Forgets an original's reading and removes the pictures made from it, once the original
    /// itself has been removed for good.
    pub fn remove(&mut self, hash: &str) -> rusqlite::Result<()> {
        if !is_hash(hash) {
            return Ok(());
        }
        self.forget(hash)?;
        match &self.place {
            CachePlace::Folder(folder) => {
                let _ = std::fs::remove_dir_all(folder.join("pages").join(hash));
                for format in [PictureFormat::Png, PictureFormat::Jpeg] {
                    let _ = std::fs::remove_file(folder.join(picture_key(hash, None, format)));
                }
            }
            CachePlace::Memory { pictures, .. } => {
                let page = format!("pages/{hash}/");
                let thumbnail = format!("thumbs/{hash}.");
                pictures
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .retain(|key, _| !key.starts_with(&page) && !key.starts_with(&thumbnail));
            }
        }
        Ok(())
    }

    /// How many bytes the cache takes: its database and the pictures made.
    pub fn size(place: &CachePlace) -> u64 {
        match place {
            CachePlace::Folder(folder) => folder_size(folder),
            CachePlace::Memory { pictures, .. } => pictures
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .values()
                .map(|bytes| bytes.len() as u64)
                .sum(),
        }
    }

    /// A picture made while reading: a page, or with no page the thumbnail.
    pub fn picture(
        &self,
        hash: &str,
        page: Option<u32>,
        format: PictureFormat,
    ) -> std::io::Result<Option<Vec<u8>>> {
        let key = picture_key(hash, page, format);
        match &self.place {
            CachePlace::Folder(folder) => match std::fs::read(folder.join(&key)) {
                Ok(bytes) => Ok(Some(bytes)),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
                Err(error) => Err(error),
            },
            CachePlace::Memory { pictures, .. } => Ok(pictures
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .get(&key)
                .cloned()),
        }
    }

    fn put_picture(&self, key: &str, bytes: &[u8]) -> rusqlite::Result<()> {
        match &self.place {
            CachePlace::Folder(folder) => {
                let path = folder.join(key);
                let written = path
                    .parent()
                    .map_or(Ok(()), std::fs::create_dir_all)
                    .and_then(|()| std::fs::write(&path, bytes));
                written.map_err(|error| rusqlite::Error::ToSqlConversionFailure(Box::new(error)))
            }
            CachePlace::Memory { pictures, .. } => {
                pictures
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .insert(key.to_owned(), bytes.to_vec());
                Ok(())
            }
        }
    }

    /// The originals whose words match a full-text query in FTS5's own syntax.
    pub fn matching(&self, query: &str) -> rusqlite::Result<Vec<String>> {
        let mut statement = self
            .connection
            .prepare_cached("SELECT hash FROM reading_text WHERE reading_text MATCH ?1")?;
        statement
            .query_map([query], |row| row.get(0))?
            .collect::<rusqlite::Result<Vec<String>>>()
    }
}

/// Whether text is a hash as the book writes one: 64 lower-case hex digits. Anything else
/// never names a path here.
fn is_hash(text: &str) -> bool {
    text.len() == 64
        && text
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// The bytes the files in a folder take, and those in the folders within it.
fn folder_size(folder: &Path) -> u64 {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return 0;
    };
    entries
        .flatten()
        .map(|entry| match entry.file_type() {
            Ok(kind) if kind.is_dir() => folder_size(&entry.path()),
            Ok(kind) if kind.is_file() => entry.metadata().map_or(0, |metadata| metadata.len()),
            _ => 0,
        })
        .sum()
}

/// Where a picture is kept within the cache's folder: each page under `pages/<hash>/`, and the
/// thumbnail as `thumbs/<hash>`. Hashes are checked before they get here, so none leaves the
/// folder.
fn picture_key(hash: &str, page: Option<u32>, format: PictureFormat) -> String {
    let extension = format.extension();
    match page {
        Some(page) => format!("pages/{hash}/{page}.{extension}"),
        None => format!("thumbs/{hash}.{extension}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reading::{Area, Line, PageText, Picture, TextSource, Word};

    fn reading() -> Reading {
        Reading {
            pages: vec![PageText {
                width: 595.0,
                height: 842.0,
                source: TextSource::Embedded,
                lines: vec![Line {
                    text: "Café Weißbrot".to_owned(),
                    area: Area::default(),
                    words: vec![Word {
                        text: "Café".to_owned(),
                        area: Area::default(),
                        confidence: None,
                    }],
                }],
            }],
            page_count: 1,
            engine: None,
            invoice: None,
            pictures: vec![
                Picture {
                    page: Some(0),
                    format: PictureFormat::Png,
                    width: 10,
                    height: 14,
                },
                Picture {
                    page: None,
                    format: PictureFormat::Jpeg,
                    width: 5,
                    height: 7,
                },
            ],
        }
    }

    fn check(place: &CachePlace) {
        let mut cache = Cache::open(place).unwrap();
        let other = Cache::open(place).unwrap();
        let hash = "a".repeat(64);
        assert!(cache.known(&[&hash]).unwrap().is_empty());

        cache
            .save_read(
                &hash,
                &reading(),
                &[b"page".to_vec(), b"thumb".to_vec()],
                "Café Weißbrot\nSumme 12,40",
                "2026-11-20T09:00:00Z",
                120,
            )
            .unwrap();
        // The other connection sees it at once.
        assert_eq!(
            other.known(&[&hash]).unwrap()[&hash],
            Known::Read { pages: 1 }
        );
        assert_eq!(
            other.stored(&hash).unwrap().unwrap().reading,
            Some(reading())
        );
        assert_eq!(
            other.picture(&hash, Some(0), PictureFormat::Png).unwrap(),
            Some(b"page".to_vec())
        );
        assert_eq!(
            other.picture(&hash, None, PictureFormat::Jpeg).unwrap(),
            Some(b"thumb".to_vec())
        );
        // Words are found from their start, and accents need not be typed.
        assert_eq!(other.matching("cafe").unwrap(), std::slice::from_ref(&hash));
        assert_eq!(
            other.matching("summ*").unwrap(),
            std::slice::from_ref(&hash)
        );

        cache
            .save_failed(
                &hash,
                "document.unreadable",
                Some("damaged"),
                "2026-11-20T09:01:00Z",
                5,
            )
            .unwrap();
        assert_eq!(
            other.known(&[&hash]).unwrap()[&hash],
            Known::Failed {
                code: "document.unreadable".to_owned()
            }
        );
        assert!(other.matching("cafe").unwrap().is_empty());

        cache.forget(&hash).unwrap();
        assert!(other.known(&[&hash]).unwrap().is_empty());

        // An original removed for good takes its reading and its pictures with it.
        let before = Cache::size(place);
        assert!(before > 0);
        cache
            .save_read(
                &hash,
                &reading(),
                &[b"page".to_vec(), b"thumb".to_vec()],
                "Café",
                "2026-11-20T09:02:00Z",
                1,
            )
            .unwrap();
        cache.remove(&hash).unwrap();
        assert!(other.known(&[&hash]).unwrap().is_empty());
        assert!(other.matching("cafe").unwrap().is_empty());
        assert_eq!(
            other.picture(&hash, Some(0), PictureFormat::Png).unwrap(),
            None
        );
        assert_eq!(
            other.picture(&hash, None, PictureFormat::Jpeg).unwrap(),
            None
        );
        cache.remove("../../escape").unwrap();
    }

    #[test]
    fn a_cache_in_a_folder_keeps_readings_pictures_and_words() {
        let folder = std::env::temp_dir().join(format!(
            "books-cache-test-{}-{}",
            std::process::id(),
            line!()
        ));
        let _ = std::fs::remove_dir_all(&folder);
        check(&CachePlace::Folder(folder.clone()));
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_cache_in_memory_is_shared_by_its_connections() {
        check(&CachePlace::in_memory());
    }

    #[test]
    fn a_cache_of_another_layout_is_made_afresh() {
        let folder = std::env::temp_dir().join(format!(
            "books-cache-test-{}-{}",
            std::process::id(),
            line!()
        ));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(folder.join("thumbs")).unwrap();
        std::fs::write(folder.join("thumbs").join("old.jpg"), b"old").unwrap();
        {
            let old = Connection::open(folder.join(DATABASE)).unwrap();
            old.execute_batch("CREATE TABLE something (x); PRAGMA user_version = 99;")
                .unwrap();
        }
        let cache = Cache::open(&CachePlace::Folder(folder.clone())).unwrap();
        assert!(cache.known(&["x"]).unwrap().is_empty());
        assert!(!folder.join("thumbs").join("old.jpg").exists());
        drop(cache);
        let _ = std::fs::remove_dir_all(&folder);
    }
}
