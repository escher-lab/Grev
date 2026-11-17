use std::collections::BTreeMap;

use books_domain::{
    AccountError, AmountError, CommodityError, ErrorCode, IdParseError, TransactionError,
};
use books_store::StoreError;

use crate::api::ErrorReport;

#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error(transparent)]
    Store(#[from] StoreError),
    #[error(transparent)]
    Amount(#[from] AmountError),
    #[error(transparent)]
    Account(#[from] AccountError),
    #[error(transparent)]
    Commodity(#[from] CommodityError),
    #[error(transparent)]
    Transaction(#[from] TransactionError),
    #[error(transparent)]
    Id(#[from] IdParseError),

    #[error("a book needs a name")]
    BookNameRequired,
    #[error("`{code}` is not a currency this version knows")]
    UnknownCurrency { code: String },
    #[error("this folder holds a database with no book in it")]
    MissingBook,

    #[error("`{reference}` does not name an account")]
    AccountNotFound { reference: String },
    #[error("`{reference}` could be any of: {}", candidates.join(", "))]
    AccountAmbiguous {
        reference: String,
        candidates: Vec<String>,
    },
    #[error("there is already an account named `{name}` here")]
    AccountNameTaken { name: String },
    #[error("a top-level account must say what kind it is")]
    AccountKindRequired,

    #[error("`{code}` is not a commodity in this book")]
    CommodityNotFound { code: String },
    #[error("`{code}` names more than one commodity in this book")]
    CommodityAmbiguous { code: String },

    #[error("`{text}` is not a date; write it as YYYY-MM-DD")]
    InvalidDate { text: String },
    #[error("the transaction does not balance: {side} by {difference} {currency}")]
    Unbalanced {
        /// Which way it leans: `debits exceed credits` or `credits exceed debits`.
        side: &'static str,
        /// By how much, as a positive decimal figure.
        difference: String,
        currency: String,
    },
    #[error(
        "split {number} needs a value: its account does not hold the transaction's currency, so the value cannot be worked out from the quantity"
    )]
    ValueRequired { number: usize },

    #[error("there is no transaction {id}")]
    TransactionNotFound { id: String },
    #[error("split {id} is not part of this transaction")]
    UnknownSplit { id: String },
    #[error(
        "the split in `{account}` has been reconciled; changing or removing it needs confirmation"
    )]
    ReconciledSplit { account: String },
    #[error("the transaction has no split in `{account}`")]
    AccountNotInTransaction { account: String },

    #[error(transparent)]
    Import(#[from] books_import::ImportError),
    #[error(
        "after importing, `{account}` did not hold the balance the file gives it, so the import was abandoned"
    )]
    ImportMismatch { account: String },
}

impl ErrorCode for AppError {
    fn code(&self) -> &'static str {
        match self {
            AppError::Store(error) => error.code(),
            AppError::Amount(error) => error.code(),
            AppError::Account(error) => error.code(),
            AppError::Commodity(error) => error.code(),
            AppError::Transaction(error) => error.code(),
            AppError::Id(error) => error.code(),
            AppError::BookNameRequired => "book.name_required",
            AppError::UnknownCurrency { .. } => "book.unknown_currency",
            AppError::MissingBook => "book.missing",
            AppError::AccountNotFound { .. } => "account.not_found",
            AppError::AccountAmbiguous { .. } => "account.ambiguous",
            AppError::AccountNameTaken { .. } => "account.name_taken",
            AppError::AccountKindRequired => "account.kind_required",
            AppError::CommodityNotFound { .. } => "commodity.not_found",
            AppError::CommodityAmbiguous { .. } => "commodity.ambiguous",
            AppError::InvalidDate { .. } => "transaction.invalid_date",
            AppError::Unbalanced { .. } => "transaction.unbalanced",
            AppError::ValueRequired { .. } => "transaction.value_required",
            AppError::TransactionNotFound { .. } => "transaction.not_found",
            AppError::UnknownSplit { .. } => "transaction.unknown_split",
            AppError::ReconciledSplit { .. } => "transaction.reconciled",
            AppError::AccountNotInTransaction { .. } => "transaction.account_not_involved",
            AppError::Import(error) => error.code(),
            AppError::ImportMismatch { .. } => "import.balance_mismatch",
        }
    }
}

impl AppError {
    /// The error as it crosses to the interface: a code to translate, the particulars to
    /// put into the translated sentence, and English to fall back on.
    pub fn report(&self) -> ErrorReport {
        ErrorReport {
            code: self.code().to_owned(),
            message: self.to_string(),
            details: self.details(),
        }
    }

    /// The particulars of this error, by name, for the interface to place in its own
    /// wording. Values that came from the user are passed through as they were typed.
    fn details(&self) -> BTreeMap<String, String> {
        let pairs: Vec<(&str, String)> = match self {
            AppError::UnknownCurrency { code }
            | AppError::CommodityNotFound { code }
            | AppError::CommodityAmbiguous { code } => vec![("code", code.clone())],
            AppError::AccountNotFound { reference } => vec![("reference", reference.clone())],
            AppError::AccountAmbiguous {
                reference,
                candidates,
            } => {
                vec![
                    ("reference", reference.clone()),
                    ("candidates", candidates.join(", ")),
                ]
            }
            AppError::AccountNameTaken { name } => vec![("name", name.clone())],
            AppError::InvalidDate { text } => vec![("text", text.clone())],
            AppError::Unbalanced {
                side,
                difference,
                currency,
            } => vec![
                ("side", (*side).to_owned()),
                ("difference", difference.clone()),
                ("currency", currency.clone()),
            ],
            AppError::ValueRequired { number } => vec![("split", number.to_string())],
            AppError::ReconciledSplit { account }
            | AppError::AccountNotInTransaction { account } => {
                vec![("account", account.clone())]
            }
            AppError::Amount(AmountError::Invalid { text }) => vec![("text", text.clone())],
            AppError::Amount(AmountError::TooPrecise { text, allowed, .. }) => {
                vec![("text", text.clone()), ("allowed", allowed.to_string())]
            }
            _ => Vec::new(),
        };
        pairs
            .into_iter()
            .map(|(name, value)| (name.to_owned(), value))
            .collect()
    }
}
