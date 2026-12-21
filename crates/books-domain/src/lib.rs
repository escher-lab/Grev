//! Pure accounting rules.
//!
//! Nothing in this crate reads a file, opens a database or asks what time it is. Every
//! function is a calculation on values it is given, which is what lets the rules be tested
//! exhaustively and reused unchanged by the desktop app, the command line and anything
//! that comes later.

pub mod account;
pub mod amount;
pub mod budget;
pub mod commodity;
pub mod error;
pub mod id;
pub mod period;
pub mod price;
pub mod rate;
pub mod recurrence;
pub mod transaction;

pub use account::{Account, AccountError, AccountKind};
pub use amount::{Amount, AmountError, Rounding, Scale};
pub use budget::{BudgetError, BudgetPeriod, Periods};
pub use commodity::{Commodity, CommodityError, CommodityKind, Listing};
pub use error::ErrorCode;
pub use id::{
    AccountId, AllocationId, BookId, BudgetAmountId, BudgetId, BudgetLineId, ChangeSetId,
    CommodityId, CsvLayoutId, DocumentId, DocumentLinkId, IdParseError, InvoiceId, InvoiceLineId,
    InvoiceSentId, InvoiceSnapshotId, InvoiceTaxId, JobId, LotChoiceId, PartyId, PriceId,
    ReconciliationId, ReminderId, RemovedOriginalId, RetentionRuleId, RuleId, SavedReportId,
    ScheduleId, ScheduleSplitId, SeriesId, SplitId, StatementId, StatementLineId, TaxCodeId,
    TaxCodePartId, TaxRateId, TaxRateValueId, TemplateId, TermsId, TransactionId,
};
pub use period::{Compare, DateRange, PeriodError, Preset, Step, YearStart};
pub use price::{Price, PriceError, PriceSource};
pub use rate::{Rate, RateError};
pub use recurrence::{MonthDay, Recurrence, RecurrenceError, Repeat, Weekend};
pub use transaction::{
    AccountFacts, AccountLookup, ReconcileState, Split, Transaction, TransactionError,
};

/// A calendar date with no time of day and no time zone.
///
/// A transaction is posted on a date, not at an instant. Storing an instant instead is how
/// a ledger ends up showing an entry on the wrong day after its owner changes time zone.
pub type Date = jiff::civil::Date;
