use std::fmt::Display;
use std::path::PathBuf;

use books_domain::ErrorCode;

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("the database reported an error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("could not use `{}`: {source}", path.display())]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("`{}` already holds a book", path.display())]
    AlreadyExists { path: PathBuf },
    #[error("`{}` is not a book", path.display())]
    NotABook { path: PathBuf },
    #[error(
        "this book was written by a newer version of the app (schema {found}; this version reads up to {supported})"
    )]
    NewerSchema { found: i32, supported: i32 },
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
}

impl ErrorCode for StoreError {
    fn code(&self) -> &'static str {
        match self {
            StoreError::Sqlite(_) => "store.database",
            StoreError::Io { .. } => "store.io",
            StoreError::AlreadyExists { .. } => "store.already_exists",
            StoreError::NotABook { .. } => "store.not_a_book",
            StoreError::NewerSchema { .. } => "store.newer_schema",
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
