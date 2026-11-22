//! TypeScript definitions for the engine's public vocabulary.

use ts_rs::{Config, TS};

use crate::api;

const HEADER: &str = "\
// Generated from the Rust types in crates/books-app/src/api.rs. Do not edit by hand.
// To regenerate: cargo run -p books-cli -- bindings --out apps/desktop/ui/src/engine/bindings.ts

";

/// Every type in [`crate::api`] as TypeScript, in one file.
///
/// The interface imports its types from this output, so it cannot send the engine a
/// command of the wrong shape or misread an answer. A test fails when the file checked
/// into the repository no longer matches.
pub fn typescript_bindings() -> String {
    let config = Config::new();
    let mut output = String::from(HEADER);

    macro_rules! declare {
        ($($ty:ty),* $(,)?) => {
            $(
                output.push_str("export ");
                output.push_str(&<$ty as TS>::decl(&config));
                output.push_str("\n\n");
            )*
        };
    }
    declare!(
        api::Command,
        api::CreateAccount,
        api::PostTransaction,
        api::NewSplit,
        api::EditTransaction,
        api::DeleteTransaction,
        api::SetCleared,
        api::Outcome,
        api::BookChanged,
        api::CommandResult,
        api::Created,
        api::Counted,
        api::Reversible,
        api::UndoState,
        api::Query,
        api::HistoryQuery,
        api::RegisterQuery,
        api::TransactionQuery,
        api::SuggestQuery,
        api::Answer,
        api::RegisterView,
        api::RegisterRow,
        api::OtherSide,
        api::OtherAccount,
        api::SplitCount,
        api::ReconcileState,
        api::TransactionView,
        api::SplitView,
        api::SuggestionsView,
        api::TransactionHistoryView,
        api::TransactionHistoryEntry,
        api::TransactionChange,
        api::FieldChange,
        api::SplitChange,
        api::SplitFieldChange,
        api::DocumentChangeRef,
        api::BookView,
        api::CommodityView,
        api::CommodityKind,
        api::AccountKind,
        api::AccountsView,
        api::AccountView,
        api::AccountRef,
        api::Totals,
        api::HistoryView,
        api::HistoryEntryView,
        api::ChangeSetView,
        api::ChangeKind,
        api::VerifyView,
        api::ProblemView,
        api::Session,
        api::NewBookRequest,
        api::CurrencyChoice,
        api::ImportReport,
        api::ImportNote,
        api::ImportOutcome,
        // Bank statements
        api::StatementFile,
        api::StatementReading,
        api::PreviewStatement,
        api::ImportStatement,
        api::ImportedStatement,
        api::StatementFormat,
        api::DateOrder,
        api::DecimalMark,
        api::CsvLayoutView,
        api::AmountColumns,
        api::SignedAmount,
        api::InOutAmounts,
        api::MarkedAmounts,
        api::StatementPreview,
        api::StatedBalance,
        api::PreviewLine,
        api::PreviewStatus,
        api::LineProblemView,
        api::StatementNote,
        api::StatementPart,
        api::DateChoice,
        api::CsvPreview,
        api::SavedLayoutRef,
        api::ImportedBefore,
        api::CurrencyMismatch,
        api::SaveCsvLayout,
        api::LayoutRef,
        api::StatementsView,
        api::ReportView,
        api::BalanceCheck,
        api::SavedLayoutView,
        // The inbox
        api::InboxShow,
        api::InboxQuery,
        api::InboxView,
        api::InboxAccount,
        api::InboxRow,
        api::LineState,
        api::ProposalLevel,
        api::Proposal,
        api::AccountProposal,
        api::ProposalSource,
        api::MatchProposal,
        api::TransferProposal,
        api::DuplicateProposal,
        api::LineQuery,
        api::InboxLineView,
        api::LearnedExample,
        api::ChooseForLine,
        api::EnterLines,
        api::MatchLine,
        api::LineIds,
        // Rules
        api::RuleInput,
        api::EditRule,
        api::MoveRule,
        api::RuleRef,
        api::RulesView,
        api::RuleView,
        api::TestRule,
        api::RuleTestView,
        // Reconciliation
        api::FinishReconciliation,
        api::ReconcileAdjustment,
        api::SaveReconciliation,
        api::ReconciliationRef,
        api::ReconcileQuery,
        api::ReconcileView,
        api::ReconcileEntry,
        api::StatementToReconcile,
        api::ReconciliationView,
        // Schedules
        api::Frequency,
        api::WeekendRule,
        api::ScheduleEntryKind,
        api::RepeatView,
        api::ScheduleInput,
        api::ScheduleSplitInput,
        api::EditSchedule,
        api::ScheduleRef,
        api::ScheduledDates,
        api::ScheduledDate,
        api::ScheduleDay,
        api::ScheduleDatesQuery,
        api::ScheduleDatesView,
        api::SchedulesView,
        api::ScheduleView,
        api::ScheduleSplitView,
        api::DueDate,
        // Budgets
        api::BudgetPeriodKind,
        api::BudgetSpan,
        api::BudgetFlow,
        api::BudgetInput,
        api::EditBudget,
        api::BudgetRef,
        api::SetBudgetAmounts,
        api::BudgetsView,
        api::BudgetSummary,
        api::BudgetQuery,
        api::BudgetView,
        api::BudgetFigures,
        api::BudgetRowView,
        api::SetYearStart,
        api::ReportsView,
        api::ReportEntry,
        api::ReportMeasure,
        api::ReportLayout,
        api::DatePreset,
        api::ReportBy,
        api::ReportCompare,
        api::ReportQuery,
        api::StatementView,
        api::ColumnKind,
        api::ReportColumn,
        api::ReportRowKind,
        api::ReportRow,
        api::Drill,
        api::RegisterDrill,
        api::ReportDrill,
        api::ReportTile,
        api::ReportNotes,
        api::LeftOut,
        // Documents
        api::DocumentKind,
        api::DocumentState,
        api::DocumentOrigin,
        api::DocumentFile,
        api::AddDocuments,
        api::DocumentTargetRef,
        api::TargetId,
        api::AddedDocuments,
        api::DuplicateDocument,
        api::RefusedFile,
        api::EditDocument,
        api::DocumentLink,
        api::DocumentIds,
        api::DocumentsQuery,
        api::DocumentQuery,
        api::DocumentsView,
        api::DocumentRowView,
        api::DocumentSummary,
        api::DocumentView,
        api::DocumentLinkView,
        api::LinkedTransaction,
        api::LinkedStatement,
        api::LinkedReconciliation,
        api::DocumentOriginalView,
        api::DocumentHistoryView,
        api::DocumentHistoryEntry,
        api::DocumentChange,
        api::ReadingProgress,
        api::ReadingStatus,
        api::DocumentReadingView,
        api::ReadPageView,
        api::PageSource,
        api::DocumentPageQuery,
        api::DocumentPageView,
        api::PageLineView,
        api::DocumentThumbnailView,
        api::InvoiceView,
        api::InvoicePartyView,
        api::InvoiceTaxView,
        api::InvoiceLineView,
        api::ReviewCounts,
        api::ReviewStatus,
        api::DocumentReviewQuery,
        api::DocumentReviewView,
        api::FieldName,
        api::FieldSource,
        api::ReviewField,
        api::FieldPlace,
        api::ReviewCandidate,
        api::DraftView,
        api::ConfirmedFields,
        api::ConfirmAction,
        api::EnterDraft,
        api::ConfirmDocument,
        api::ConfirmedDocument,
        api::LinkSureMatches,
        api::SupersedeDocument,
        api::CountedFrom,
        api::SetRetention,
        api::RemoveOriginals,
        api::RemovedOriginals,
        api::KeepingView,
        api::DocumentSpaceView,
        api::KindKeepingView,
        api::PastDocumentView,
        api::SpaceView,
        api::LooseOriginalsView,
        api::LooseOriginalView,
        api::ErrorReport,
    );

    let trimmed = output.trim_end().len();
    output.truncate(trimmed);
    output.push('\n');
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bindings_declare_the_vocabulary_without_wide_integers() {
        let bindings = typescript_bindings();
        for name in [
            "Command",
            "Query",
            "Answer",
            "Outcome",
            "AccountView",
            "ErrorReport",
            "InboxView",
            "StatementPreview",
            "RuleView",
            "ReconcileView",
            "SchedulesView",
            "BudgetView",
        ] {
            assert!(
                bindings.contains(&format!("export type {name} =")),
                "{name} is missing"
            );
        }
        // A bigint would not survive JSON. Amounts cross as text and counts as 32-bit numbers.
        assert!(
            !bindings.contains("bigint"),
            "a 64-bit integer has reached the interface"
        );
    }
}
