use std::fmt::Display;
use std::io;
use std::path::PathBuf;

use grev_domain::ErrorCode;

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("the database reported an error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("could not use `{}`: {source}", path.display())]
    Io {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("`{}` already holds a book", path.display())]
    AlreadyExists { path: PathBuf },
    #[error("`{}` is not a book", path.display())]
    NotABook { path: PathBuf },
    #[error(
        "this book was written by a newer version of the app (schema {found}; this version reads up to {supported})"
    )]
    NewerSchema { found: i32, supported: i32 },
    #[error("another program has the book in `{}` open", path.display())]
    InUse { path: PathBuf },
    #[error("could not make a copy of the book in `{}`: {source}", folder.display())]
    CopyFailed {
        /// Where the copy was to go.
        folder: PathBuf,
        #[source]
        source: Box<StoreError>,
    },
    #[error("the copy `{}` cannot be used: {what}", path.display())]
    CopyUnreadable { path: PathBuf, what: String },
    #[error("the book holds something unreadable: {what}")]
    Corrupt { what: String },
    #[error(
        "transaction {txn} would be left out of balance by {imbalance} of its currency's smallest unit"
    )]
    Unbalanced { txn: String, imbalance: i64 },
    #[error("transaction {txn} would be left with no splits")]
    NoSplits { txn: String },
    #[error("split {split} breaks a posting rule: {rule}")]
    BadSplit { split: String, rule: &'static str },
    #[error("the change history names `{table}`, which is not a table that records changes")]
    UnknownTable { table: String },
    #[error("there is no {what} {id}")]
    NotFound { what: &'static str, id: String },
    #[error("allocation {allocation} must pair a debit and a credit of one contact in one account")]
    AllocationMismatch { allocation: String },
    #[error("more is allocated to transaction {txn} than it holds in the account")]
    AllocationExceeds { txn: String },
}

impl StoreError {
    pub(crate) fn corrupt(what: impl Display) -> Self {
        StoreError::Corrupt {
            what: what.to_string(),
        }
    }

    /// What stood in the way, as a code, as far as the system said: for the particulars of a
    /// message.
    pub fn hindrance(&self) -> &'static str {
        use rusqlite::ErrorCode as Sqlite;
        match self {
            StoreError::Sqlite(error) => match error.sqlite_error_code() {
                Some(Sqlite::DiskFull) => "full",
                Some(Sqlite::DatabaseCorrupt | Sqlite::NotADatabase) => "damaged",
                Some(Sqlite::DatabaseBusy | Sqlite::DatabaseLocked) => "in_use",
                Some(Sqlite::PermissionDenied | Sqlite::ReadOnly | Sqlite::CannotOpen) => "denied",
                _ => "other",
            },
            StoreError::Io { source, .. } if is_in_cloud(source) => "in_cloud",
            StoreError::Io { source, .. } => match source.kind() {
                io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded => "full",
                io::ErrorKind::PermissionDenied | io::ErrorKind::ReadOnlyFilesystem => "denied",
                io::ErrorKind::NotFound | io::ErrorKind::NotADirectory => "missing",
                _ => "other",
            },
            StoreError::CopyFailed { source, .. } => source.hindrance(),
            StoreError::Corrupt { .. } | StoreError::CopyUnreadable { .. } => "damaged",
            StoreError::InUse { .. } => "in_use",
            _ => "other",
        }
    }
}

/// Whether a file is only in the cloud, and could not be fetched: these are Windows' numbers for
/// what can go wrong with that, from a service that is not running to no connection.
fn is_in_cloud(error: &io::Error) -> bool {
    cfg!(windows)
        && matches!(
            error.raw_os_error(),
            Some(358 | 362..=366 | 374..=383 | 386..=398 | 404 | 426 | 434 | 475)
        )
}

impl ErrorCode for StoreError {
    fn code(&self) -> &'static str {
        match self {
            StoreError::Sqlite(_) => match self.hindrance() {
                "damaged" => "book.damaged",
                "in_use" => "book.in_use",
                _ => "store.database",
            },
            StoreError::Io { .. } => "store.io",
            StoreError::AlreadyExists { .. } => "store.already_exists",
            StoreError::NotABook { .. } => "store.not_a_book",
            StoreError::NewerSchema { .. } => "store.newer_schema",
            StoreError::InUse { .. } => "book.in_use",
            StoreError::CopyFailed { .. } => "backup.failed",
            StoreError::CopyUnreadable { .. } => "backup.unreadable",
            StoreError::Corrupt { .. } => "store.corrupt",
            StoreError::Unbalanced { .. } => "transaction.unbalanced",
            StoreError::NoSplits { .. } => "transaction.no_splits",
            StoreError::BadSplit { .. } => "transaction.bad_split",
            StoreError::UnknownTable { .. } => "store.unknown_table",
            StoreError::NotFound { .. } => "store.not_found",
            StoreError::AllocationMismatch { .. } => "allocation.contact_mismatch",
            StoreError::AllocationExceeds { .. } => "allocation.exceeds",
        }
    }
}
