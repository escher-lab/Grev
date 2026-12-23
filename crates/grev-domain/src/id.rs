//! Typed identifiers.
//!
//! Every record has a UUID, and each kind of record has its own Rust type for it, so an
//! account id cannot be passed where a transaction id is expected. This crate only
//! defines the types; ids are minted by the application layer, which owns the clock.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::error::ErrorCode;

/// The text was not a UUID.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("`{text}` is not a valid id")]
pub struct IdParseError {
    pub text: String,
}

impl ErrorCode for IdParseError {
    fn code(&self) -> &'static str {
        "id.invalid"
    }
}

macro_rules! typed_id {
    ($(#[$meta:meta])* $name:ident) => {
        $(#[$meta])*
        #[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
        #[serde(transparent)]
        pub struct $name(Uuid);

        impl $name {
            pub const fn from_uuid(uuid: Uuid) -> Self {
                Self(uuid)
            }

            pub const fn as_uuid(&self) -> Uuid {
                self.0
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, "{}", self.0.as_hyphenated())
            }
        }

        impl fmt::Debug for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, "{}({})", stringify!($name), self.0.as_hyphenated())
            }
        }

        impl FromStr for $name {
            type Err = IdParseError;

            fn from_str(text: &str) -> Result<Self, Self::Err> {
                Uuid::parse_str(text)
                    .map(Self)
                    .map_err(|_| IdParseError { text: text.to_owned() })
            }
        }
    };
}

typed_id!(
    /// Identifies an account.
    AccountId
);
typed_id!(
    /// Identifies a commodity: a currency, a security, or anything else that is counted.
    CommodityId
);
typed_id!(
    /// Identifies a transaction.
    TransactionId
);
typed_id!(
    /// Identifies one split of a transaction.
    SplitId
);
typed_id!(
    /// Identifies a book. It stays the same on every device that holds a copy.
    BookId
);
typed_id!(
    /// Identifies one recorded change set: a single action and everything it altered.
    ChangeSetId
);
typed_id!(
    /// Identifies one imported bank statement.
    StatementId
);
typed_id!(
    /// Identifies one line of an imported statement.
    StatementLineId
);
typed_id!(
    /// Identifies a rule that files statement lines under an account.
    RuleId
);
typed_id!(
    /// Identifies a saved way of reading one bank's CSV files.
    CsvLayoutId
);
typed_id!(
    /// Identifies one reconciliation of an account against a statement.
    ReconciliationId
);
typed_id!(
    /// Identifies a transaction that repeats.
    ScheduleId
);
typed_id!(
    /// Identifies one split of a schedule's transaction.
    ScheduleSplitId
);
typed_id!(
    /// Identifies a budget.
    BudgetId
);
typed_id!(
    /// Identifies an account a budget plans for.
    BudgetLineId
);
typed_id!(
    /// Identifies what a budget plans for one account in one period.
    BudgetAmountId
);
typed_id!(
    /// Identifies a document kept with the book: a receipt, an invoice, a statement.
    DocumentId
);
typed_id!(
    /// Identifies the link between a document and a transaction it belongs to.
    DocumentLinkId
);
typed_id!(
    /// Identifies how long one kind of document is kept.
    RetentionRuleId
);
typed_id!(
    /// Identifies the record of an original removed from the documents folder for good.
    RemovedOriginalId
);
typed_id!(
    /// Identifies a report kept by name: a statement with its options, or an exploration.
    SavedReportId
);
typed_id!(
    /// Identifies one price: what a commodity was worth in a currency on a date, by one source.
    PriceId
);
typed_id!(
    /// Identifies how much of one lot a sale takes, where the lots were chosen.
    LotChoiceId
);
typed_id!(
    /// Identifies a contact: a customer, a supplier, an employee, or more than one of them.
    PartyId
);
typed_id!(
    /// Identifies a way of saying when payment is due: so many days, or a day of next month.
    TermsId
);
typed_id!(
    /// Identifies a tax code: what a document's line is taxed under.
    TaxCodeId
);
typed_id!(
    /// Identifies one rate a tax code adds up: a state's, a city's, a VAT rate.
    TaxRateId
);
typed_id!(
    /// Identifies what a tax rate is from one date on.
    TaxRateValueId
);
typed_id!(
    /// Identifies the link between a tax code and one rate it adds up.
    TaxCodePartId
);
typed_id!(
    /// Identifies a series numbers are given from: invoices, credit notes, customers.
    SeriesId
);
typed_id!(
    /// Identifies a business document: an invoice, a credit note, a bill, a supplier's credit
    /// or an expense voucher.
    InvoiceId
);
typed_id!(
    /// Identifies one line of a business document.
    InvoiceLineId
);
typed_id!(
    /// Identifies the tax one part of a code charged on an issued document.
    InvoiceTaxId
);
typed_id!(
    /// Identifies the record of who the two sides of a document were when it was issued.
    InvoiceSnapshotId
);
typed_id!(
    /// Identifies one time a document went out.
    InvoiceSentId
);
typed_id!(
    /// Identifies two of a contact's items paired for an amount: a credit note and its
    /// invoice, a payment and what it pays.
    AllocationId
);
typed_id!(
    /// Identifies a book's own template for one kind of printed document.
    TemplateId
);
typed_id!(
    /// Identifies a job: a piece of work for a customer, or with a supplier.
    JobId
);
typed_id!(
    /// Identifies a reminder sent to a customer about what is overdue.
    ReminderId
);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn displays_and_parses_as_a_lowercase_hyphenated_uuid() {
        let text = "0193a5b2-7c4e-7d3a-9f10-2b6c8e4d1a57";
        let id: AccountId = text.parse().unwrap();
        assert_eq!(id.to_string(), text);
    }

    #[test]
    fn rejects_text_that_is_not_a_uuid() {
        let error = "checking".parse::<AccountId>().unwrap_err();
        assert_eq!(error.text, "checking");
        assert_eq!(error.code(), "id.invalid");
    }
}
