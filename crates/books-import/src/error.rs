use std::path::PathBuf;

use books_domain::ErrorCode;

#[derive(Debug, thiserror::Error)]
pub enum ImportError {
    #[error("could not read `{}`: {source}", path.display())]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("`{}` is not a GnuCash book", path.display())]
    NotGnuCash { path: PathBuf },
    #[error(
        "this book uses GnuCash's first file format, from before GnuCash 1.6; open it in GnuCash and save it again first"
    )]
    FirstFormat,
    #[error("the file is damaged: {detail}")]
    Damaged { detail: String },
    #[error("the GnuCash database could not be read: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("the book holds no currency to keep the books in")]
    NoCurrency,
}

impl ImportError {
    pub(crate) fn damaged(detail: impl Into<String>) -> Self {
        ImportError::Damaged {
            detail: detail.into(),
        }
    }
}

impl ErrorCode for ImportError {
    fn code(&self) -> &'static str {
        match self {
            ImportError::Io { .. } => "import.io",
            ImportError::NotGnuCash { .. } => "import.not_gnucash",
            ImportError::FirstFormat => "import.first_format",
            ImportError::Damaged { .. } => "import.damaged",
            ImportError::Sqlite(_) => "import.database",
            ImportError::NoCurrency => "import.no_currency",
        }
    }
}
