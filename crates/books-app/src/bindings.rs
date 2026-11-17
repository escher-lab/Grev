//! TypeScript definitions for the engine's public vocabulary.

use ts_rs::{Config, TS};

use crate::api::{
    AccountKind, AccountView, AccountsView, Answer, BookChanged, BookView, ChangeKind,
    ChangeSetView, Command, CommandResult, CommodityKind, CommodityView, CreateAccount, Created,
    CurrencyChoice, DeleteTransaction, EditTransaction, ErrorReport, FieldChange, HistoryEntryView,
    HistoryQuery, HistoryView, ImportNote, ImportOutcome, ImportReport, NewBookRequest, NewSplit,
    OtherAccount, OtherSide, Outcome, PostTransaction, ProblemView, Query, ReconcileState,
    RegisterQuery, RegisterRow, RegisterView, Reversible, Session, SetCleared, SplitChange,
    SplitCount, SplitFieldChange, SplitView, SuggestQuery, SuggestionsView, Totals,
    TransactionChange, TransactionHistoryEntry, TransactionHistoryView, TransactionQuery,
    TransactionView, UndoState, VerifyView,
};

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
        Command,
        CreateAccount,
        PostTransaction,
        NewSplit,
        EditTransaction,
        DeleteTransaction,
        SetCleared,
        Outcome,
        BookChanged,
        CommandResult,
        Created,
        Reversible,
        UndoState,
        Query,
        HistoryQuery,
        RegisterQuery,
        TransactionQuery,
        SuggestQuery,
        Answer,
        RegisterView,
        RegisterRow,
        OtherSide,
        OtherAccount,
        SplitCount,
        ReconcileState,
        TransactionView,
        SplitView,
        SuggestionsView,
        TransactionHistoryView,
        TransactionHistoryEntry,
        TransactionChange,
        FieldChange,
        SplitChange,
        SplitFieldChange,
        BookView,
        CommodityView,
        CommodityKind,
        AccountKind,
        AccountsView,
        AccountView,
        Totals,
        HistoryView,
        HistoryEntryView,
        ChangeSetView,
        ChangeKind,
        VerifyView,
        ProblemView,
        Session,
        NewBookRequest,
        CurrencyChoice,
        ImportReport,
        ImportNote,
        ImportOutcome,
        ErrorReport,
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
