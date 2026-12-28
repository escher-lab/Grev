//! A book on disk.
//!
//! A book is a folder holding a SQLite database. This crate owns that database: its
//! schema and migrations, every write to it, and the queries that read it.
//!
//! Three guarantees hold for every write, whatever asked for it:
//!
//! 1. **It is recorded.** Each write happens inside a change set, and database triggers
//!    note every row altered, with the row as it was before and after. A write outside a
//!    change set is refused by the database itself.
//! 2. **It balances.** Before a change set commits, every transaction it touched is
//!    checked: its values must sum to zero.
//! 3. **It is reversible.** Because the before and after of every row are kept, any
//!    change set can be undone, and the undo is itself a change set.

mod accounts;
mod budgets;
mod business;
mod changes;
mod copies;
mod documents;
mod error;
mod invoices;
mod jobs;
mod keeping;
mod lists;
mod moving;
mod open_items;
mod originals;
mod particulars;
mod prices;
mod queries;
#[cfg(test)]
mod query_plan;
mod reconciliations;
mod reminders;
mod reports;
mod schedules;
mod schema;
mod statements;
mod store;
mod templates;
mod trades;
mod unfinished;
mod verify;

pub use accounts::AccountUse;
pub use budgets::{BudgetAmountRow, BudgetLineRow, BudgetRow};
pub use business::{
    Address, BusinessRow, PartyRow, SeriesRow, TaxCodeRow, TaxRateRow, TaxRateValueRow, TermsRow,
};
pub use changes::{
    ChangeKind, ChangeOp, ChangeRecord, ChangeSetRecord, Direction, NewChangeSet, Stamp,
};
pub use copies::{
    BookBefore, BroughtBack, COPIES_DIR, Copies, CopyFacts, CopyName, CopyReason, KeptCopy,
    LastChange, NamedDocument, book_facts, book_from_copy, go_back, make_copy,
};
pub use documents::{
    DocumentCounts, DocumentKind, DocumentLink, DocumentOrigin, DocumentRow, DocumentState,
    DocumentTarget, WindowEntry,
};
pub use error::StoreError;
pub use invoices::{
    AllocationRow, CostRow, Holder, InvoiceLineRow, InvoiceRow, InvoiceSentRow, InvoiceSnapshotRow,
    InvoiceTaxRow, JobLineRow, ListedInvoice,
};
pub use jobs::JobRow;
pub use keeping::{CountedFrom, LastKnown, RemovedOriginalRow, RetentionRule};
pub use lists::{BookList, Cell, Column, Holds};
pub use moving::{Moving, OldFolder, finish_move, moved_from};
pub use open_items::{PostedRow, RolePart};
pub use originals::{DOCUMENTS_DIR, Found, OriginalFile, Originals, Taken, extension_for, hash_of};
pub use prices::{LatestPrice, PriceRow};
pub use queries::{
    AccountRow, BookRow, HistoryEntry, OtherSplit, Queries, RegisterEntry, StoredTransaction,
    SubjectChanges,
};
pub use reconciliations::{
    ReconciliationRow, ReconciliationSummary, ReportedSplit, SplitState, UnreconciledSplit,
};
pub use reminders::{ChargedCostRow, CodeAmount, DatedBy, ReminderRow};
pub use reports::{LedgerSplit, LedgerTransaction, MonthTotal, SavedReportRow, Total};
pub use schedules::{ScheduleEntry, ScheduleRow, ScheduleSplitRow};
pub use schema::{SCHEMA_VERSION, TRACKED_TABLES};
pub use statements::{
    CsvLayoutRow, LineCounts, LineState, OpenEntry, RuleRow, StatementLineRow, StatementRow,
    TransactionWords,
};
pub use store::{Committed, Reverted, Store, Writer};
pub use templates::TemplateRow;
pub use trades::{
    AccountInvesting, BookInvesting, HistorySplit, HistoryTransaction, LotChoiceRow, TradeRow,
};
pub use unfinished::NewFolder;
pub use verify::Problem;
