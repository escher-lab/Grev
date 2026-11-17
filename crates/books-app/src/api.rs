//! The engine's public vocabulary: every command, query and result, as plain data.
//!
//! Conventions that hold for every type here:
//!
//! - **Ids** are UUID text.
//! - **Amounts** are canonical decimal text such as `-54.20`: an optional sign, digits and
//!   at most one full stop. They are text, not numbers, because a JSON number cannot
//!   hold every amount exactly. The interface formats them for the reader's locale.
//! - **Dates** are `YYYY-MM-DD`. **Moments** are RFC 3339 timestamps in UTC.
//! - **Errors and actions are codes**, not sentences. The interface turns a code such as
//!   `transaction.unbalanced` into words in the reader's language.
//!
//! The TypeScript definitions of these types are generated; edit them here.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

// ---------------------------------------------------------------------------------------
// Commands
// ---------------------------------------------------------------------------------------

/// Something to do to a book.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Command {
    CreateAccount(CreateAccount),
    PostTransaction(PostTransaction),
    EditTransaction(EditTransaction),
    DeleteTransaction(DeleteTransaction),
    /// Mark a transaction's splits in one account as cleared, or not.
    SetCleared(SetCleared),
    /// Reverse the latest action still in effect.
    Undo,
    /// Reverse the latest undo.
    Redo,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct CreateAccount {
    pub name: String,
    /// The parent account, by id or by path. Leave out for an account at the top level.
    #[serde(default)]
    #[ts(optional)]
    pub parent: Option<String>,
    /// Leave out to take the parent's kind. A top-level account must say.
    #[serde(default)]
    #[ts(optional)]
    pub kind: Option<AccountKind>,
    /// The code of the commodity the account holds, such as `EUR`. Leave out to take the
    /// parent's commodity or, at the top level, the book's base currency.
    #[serde(default)]
    #[ts(optional)]
    pub commodity: Option<String>,
    /// A reference number, as in a numbered chart of accounts.
    #[serde(default)]
    #[ts(optional)]
    pub code: Option<String>,
    /// A placeholder groups other accounts and cannot be posted to.
    #[serde(default)]
    pub placeholder: bool,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PostTransaction {
    /// The posting date, as `YYYY-MM-DD`.
    pub date: String,
    pub description: String,
    /// A cheque number or other short reference.
    #[serde(default)]
    #[ts(optional)]
    pub number: Option<String>,
    /// The code of the currency the transaction balances in. Leave out for the book's
    /// base currency.
    #[serde(default)]
    #[ts(optional)]
    pub currency: Option<String>,
    #[serde(default)]
    #[ts(optional)]
    pub notes: Option<String>,
    pub splits: Vec<NewSplit>,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct NewSplit {
    /// In an edit, the id of the split this replaces. Leave out for a new split.
    #[serde(default)]
    #[ts(optional)]
    pub id: Option<String>,
    /// The account, by id or by path. A path may be shortened to its last part or parts
    /// when that still names exactly one account: `Groceries` for `Expenses:Groceries`.
    pub account: String,
    /// How much of the account's own commodity. Positive is a debit, negative a credit.
    pub quantity: String,
    /// What that quantity is worth in the transaction's currency. Leave out when the
    /// account holds that currency, where the two are the same figure.
    #[serde(default)]
    #[ts(optional)]
    pub value: Option<String>,
    #[serde(default)]
    #[ts(optional)]
    pub memo: Option<String>,
    /// A short label such as Buy, Sell or Interest.
    #[serde(default)]
    #[ts(optional)]
    pub action: Option<String>,
}

/// Replaces a transaction's details and splits.
///
/// Splits are matched by id. A split that is left out is removed; one without an id is
/// added. Details that are left out keep their current values.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct EditTransaction {
    pub id: String,
    /// The posting date, as `YYYY-MM-DD`.
    pub date: String,
    pub description: String,
    #[serde(default)]
    #[ts(optional)]
    pub number: Option<String>,
    #[serde(default)]
    #[ts(optional)]
    pub notes: Option<String>,
    #[serde(default)]
    #[ts(optional)]
    pub currency: Option<String>,
    pub splits: Vec<NewSplit>,
    /// A split that has been reconciled may only be changed or removed when this is set.
    /// Without it, the edit is refused with `transaction.reconciled`, so that the person
    /// can be asked first.
    #[serde(default)]
    pub confirm_reconciled: bool,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct DeleteTransaction {
    pub id: String,
    /// As for an edit: needed to delete a transaction with a reconciled split.
    #[serde(default)]
    pub confirm_reconciled: bool,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SetCleared {
    pub transaction: String,
    /// The account whose splits change, by id or by path.
    pub account: String,
    pub cleared: bool,
}

/// What a command did.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Outcome {
    pub result: CommandResult,
    /// The change set that recorded the command, or `null` if it altered nothing.
    pub change_set: Option<ChangeSetView>,
    /// The tables the command altered. A screen showing any of them should ask again.
    pub touched: Vec<String>,
    /// What Undo and Redo would do now.
    pub undo: UndoState,
}

impl Outcome {
    /// The notice to send to every open screen, or `None` if the command altered nothing.
    pub fn changed(&self) -> Option<BookChanged> {
        self.change_set.as_ref().map(|change_set| BookChanged {
            change_set: change_set.clone(),
            touched: self.touched.clone(),
            undo: self.undo.clone(),
        })
    }
}

/// Sent to every open screen after a command alters the book, including the screen that
/// sent the command. Each screen then asks again for whatever it shows.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct BookChanged {
    pub change_set: ChangeSetView,
    /// The tables that were altered.
    pub touched: Vec<String>,
    pub undo: UndoState,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum CommandResult {
    AccountCreated(Created),
    TransactionPosted(Created),
    TransactionEdited(Created),
    TransactionDeleted(Created),
    ClearedChanged(Created),
    Undone(Reversible),
    Redone(Reversible),
    NothingToUndo,
    NothingToRedo,
}

/// The record a command created or changed.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Created {
    pub id: String,
}

/// An action that can be reversed, or just was: its command code and what it was about.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Reversible {
    /// A stable code such as `transaction.post`.
    pub command: String,
    /// What the action was about, in the user's own words: a description, an account name.
    pub detail: String,
}

#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct UndoState {
    /// What Undo would reverse, or `null` if there is nothing to undo.
    pub undo: Option<Reversible>,
    /// What Redo would bring back, or `null` if there is nothing to redo.
    pub redo: Option<Reversible>,
}

// ---------------------------------------------------------------------------------------
// Queries
// ---------------------------------------------------------------------------------------

/// A question about a book.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Query {
    Book,
    Accounts,
    History(HistoryQuery),
    Verify,
    /// One window of an account's register.
    Register(RegisterQuery),
    /// One transaction with all its splits.
    Transaction(TransactionQuery),
    /// Earlier transactions whose description starts with some text, for autocomplete.
    Suggest(SuggestQuery),
    /// Everything ever done to one transaction.
    TransactionHistory(TransactionQuery),
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct RegisterQuery {
    /// The account, by id or by path.
    pub account: String,
    /// Which transactions to list, in the filter language: words to look for, and
    /// `account:`, `amount>`, `amount<`, `amount:`, `from:`, `to:` and `state:` terms.
    #[serde(default)]
    pub filter: String,
    /// The first row to return, counting from 0 among the transactions the filter keeps.
    pub offset: u32,
    /// How many rows to return. At most 1,000.
    pub limit: u32,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct TransactionQuery {
    pub id: String,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SuggestQuery {
    /// What has been typed so far.
    pub text: String,
    /// Only transactions that touch this account, by id or by path.
    #[serde(default)]
    #[ts(optional)]
    pub account: Option<String>,
    pub limit: u32,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct HistoryQuery {
    /// How many change sets to return, newest first.
    pub limit: u32,
}

/// The answer to a [`Query`]. Its `type` matches the query's.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Answer {
    Book(BookView),
    Accounts(AccountsView),
    History(HistoryView),
    Verify(VerifyView),
    Register(RegisterView),
    Transaction(TransactionView),
    Suggest(SuggestionsView),
    TransactionHistory(TransactionHistoryView),
}

// ---------------------------------------------------------------------------------------
// The register
// ---------------------------------------------------------------------------------------

/// A window of an account's register, with the account's figures.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct RegisterView {
    pub account: AccountView,
    /// How many transactions the account has.
    pub total_count: u32,
    /// How many of them the filter keeps.
    pub match_count: u32,
    /// The position of the first row returned, among those the filter keeps.
    pub offset: u32,
    pub rows: Vec<RegisterRow>,
    /// The account's balance, and the parts of it that are cleared and reconciled, signed
    /// the way a person reads them.
    pub balance: String,
    pub cleared: String,
    pub reconciled: String,
    /// Filter terms that could not be understood, and so were left out.
    pub ignored: Vec<String>,
}

/// One transaction as an account's register shows it.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct RegisterRow {
    pub transaction_id: String,
    /// The row's position among those the filter keeps, counting from 0.
    pub index: u32,
    pub date: String,
    pub number: Option<String>,
    pub description: String,
    /// The memo on this account's split.
    pub memo: String,
    /// What the transaction did to this account, in its own commodity, debits positive.
    pub amount: String,
    /// The account's balance once this transaction is counted, signed the way a person
    /// reads it. It counts every transaction, including those the filter hides.
    pub balance: String,
    pub state: ReconcileState,
    pub other: OtherSide,
    /// Whether the register can edit it in place: every split is in the transaction's
    /// currency. Others open in full.
    pub simple: bool,
}

/// Where the money in a register row came from or went.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum OtherSide {
    /// One other account.
    Account(OtherAccount),
    /// Several other accounts.
    Split(SplitCount),
    /// No other account: every split is in this one.
    None,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct OtherAccount {
    pub id: String,
    pub path: String,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SplitCount {
    pub count: u32,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum ReconcileState {
    Unreconciled,
    Cleared,
    Reconciled,
}

/// A transaction with all its splits.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct TransactionView {
    pub id: String,
    pub date: String,
    pub number: Option<String>,
    pub description: String,
    pub notes: String,
    pub currency: CommodityView,
    pub entered_at: String,
    pub splits: Vec<SplitView>,
    /// Whether every split is in the transaction's currency.
    pub simple: bool,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SplitView {
    pub id: String,
    pub account_id: String,
    pub account_path: String,
    /// The commodity the account holds.
    pub commodity: CommodityView,
    /// In the account's commodity, debits positive.
    pub quantity: String,
    /// In the transaction's currency, debits positive.
    pub value: String,
    pub memo: String,
    pub action: String,
    pub state: ReconcileState,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SuggestionsView {
    /// For each matching description, the latest transaction that had it.
    pub transactions: Vec<TransactionView>,
}

// ---------------------------------------------------------------------------------------
// A transaction's history
// ---------------------------------------------------------------------------------------

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct TransactionHistoryView {
    /// Oldest first.
    pub entries: Vec<TransactionHistoryEntry>,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct TransactionHistoryEntry {
    pub change_set: ChangeSetView,
    pub actor: String,
    pub changes: Vec<TransactionChange>,
}

/// One thing a change set did to a transaction.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum TransactionChange {
    Created,
    Deleted,
    /// One of the transaction's own details changed.
    Field(FieldChange),
    SplitAdded(SplitChange),
    SplitRemoved(SplitChange),
    /// Something about an existing split changed.
    SplitChanged(SplitFieldChange),
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct FieldChange {
    /// `date`, `number`, `description`, `notes` or `currency`.
    pub field: String,
    pub before: String,
    pub after: String,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SplitChange {
    pub account: String,
    /// In the account's commodity, debits positive.
    pub amount: String,
    pub commodity: String,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SplitFieldChange {
    /// The account the split is in, after the change.
    pub account: String,
    /// `account`, `amount`, `value`, `memo`, `action` or `state`.
    pub field: String,
    pub before: String,
    pub after: String,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct BookView {
    pub id: String,
    pub name: String,
    pub base_currency: CommodityView,
    /// The book's folder, or `null` for a book held in memory.
    pub path: Option<String>,
    pub schema_version: u32,
    pub account_count: u32,
    pub transaction_count: u32,
    pub created_at: String,
    pub undo: UndoState,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct CommodityView {
    pub id: String,
    pub kind: CommodityKind,
    pub code: String,
    /// An English name. For currencies, the interface shows its own localised name.
    pub name: String,
    /// How many decimal places an amount of this commodity has.
    pub scale: u8,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum CommodityKind {
    Currency,
    Security,
    Other,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum AccountKind {
    Asset,
    Liability,
    Equity,
    Income,
    Expense,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct AccountsView {
    /// Every account, parents before their children, siblings in display order. Read top
    /// to bottom with `depth` as the indent, it is the chart of accounts.
    pub accounts: Vec<AccountView>,
    pub base_currency: CommodityView,
    pub totals: Totals,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct AccountView {
    pub id: String,
    pub parent_id: Option<String>,
    pub name: String,
    /// The full path, such as `Assets:Checking`.
    pub path: String,
    pub code: Option<String>,
    pub kind: AccountKind,
    pub commodity: CommodityView,
    pub placeholder: bool,
    pub hidden: bool,
    /// 0 for a top-level account.
    pub depth: u32,
    pub has_children: bool,
    /// What has been posted to this account itself, in its own commodity, signed the way
    /// a person reads it: positive for money held, owed, earned or spent.
    pub balance: String,
    /// The balance including every sub-account, or `null` when some sub-account holds a
    /// different commodity and the figures cannot simply be added.
    pub total: Option<String>,
}

/// The book's headline figures, in its base currency.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Totals {
    pub assets: String,
    /// What is owed, as a positive figure.
    pub liabilities: String,
    /// Assets less liabilities.
    pub net_worth: String,
    /// How many asset and liability accounts with a balance hold some other commodity,
    /// and so are left out of these figures until prices can convert them.
    pub accounts_left_out: u32,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct HistoryView {
    /// Newest first.
    pub entries: Vec<HistoryEntryView>,
    pub undo: UndoState,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct HistoryEntryView {
    pub change_set: ChangeSetView,
    pub actor: String,
    /// How many rows it altered.
    pub changes: u32,
    /// Whether a later change set has reversed it.
    pub reverted: bool,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ChangeSetView {
    pub id: String,
    /// Its position in this copy of the book's history, counting from 1.
    pub seq: u32,
    pub kind: ChangeKind,
    pub command: String,
    pub detail: String,
    pub at: String,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum ChangeKind {
    Do,
    Undo,
    Redo,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct VerifyView {
    pub healthy: bool,
    pub problems: Vec<ProblemView>,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ProblemView {
    pub code: String,
    /// An English description, for logs and as a fallback.
    pub message: String,
}

// ---------------------------------------------------------------------------------------
// Choosing a book
// ---------------------------------------------------------------------------------------

/// Which book the interface has open, if any.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    /// The open book, or `null` when the interface should offer to open or create one.
    pub book: Option<BookView>,
}

/// What a person chose for a new book.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct NewBookRequest {
    pub name: String,
    /// The ISO code of the currency the book is kept in.
    pub currency: String,
    /// Whether to begin with a small household chart of accounts.
    pub starter_accounts: bool,
}

/// A currency a new book can be kept in.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct CurrencyChoice {
    pub code: String,
    /// An English name. The interface shows its own localised name where it has one.
    pub name: String,
    pub scale: u8,
}

// ---------------------------------------------------------------------------------------
// Importing
// ---------------------------------------------------------------------------------------

/// What an import brought across, and everything it adjusted or left behind.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ImportReport {
    /// The name of the file it came from.
    pub source: String,
    /// How the file was saved: `xml`, `compressed_xml` or `sqlite`.
    pub format: String,
    pub commodities: u32,
    pub accounts: u32,
    pub transactions: u32,
    pub splits: u32,
    /// How many accounts' balances were checked, once written, against the file.
    pub balances_checked: u32,
    pub notes: Vec<ImportNote>,
}

/// One kind of adjustment or omission, with how often it happened.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ImportNote {
    /// A stable code such as `import.prices`, for the interface to put into words.
    pub code: String,
    pub count: u32,
    /// Particulars in English: a few examples, or what was done.
    pub detail: String,
}

/// The book an import made, now open, and the import's report.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ImportOutcome {
    pub session: Session,
    /// `null` when the person closed the file or folder picker without choosing.
    pub report: Option<ImportReport>,
}

// ---------------------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------------------

/// A failed command or query, as it crosses to the interface.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ErrorReport {
    /// A stable code such as `transaction.unbalanced`, for the interface to translate.
    pub code: String,
    /// An English description, for logs and as a fallback.
    pub message: String,
    /// The particulars, by name, to place in the translated sentence: the amount a
    /// transaction is out by, the account name that was not found.
    pub details: BTreeMap<String, String>,
}

// ---------------------------------------------------------------------------------------
// Conversions to and from the domain's own types
// ---------------------------------------------------------------------------------------

impl From<books_domain::AccountKind> for AccountKind {
    fn from(kind: books_domain::AccountKind) -> Self {
        match kind {
            books_domain::AccountKind::Asset => AccountKind::Asset,
            books_domain::AccountKind::Liability => AccountKind::Liability,
            books_domain::AccountKind::Equity => AccountKind::Equity,
            books_domain::AccountKind::Income => AccountKind::Income,
            books_domain::AccountKind::Expense => AccountKind::Expense,
        }
    }
}

impl From<AccountKind> for books_domain::AccountKind {
    fn from(kind: AccountKind) -> Self {
        match kind {
            AccountKind::Asset => books_domain::AccountKind::Asset,
            AccountKind::Liability => books_domain::AccountKind::Liability,
            AccountKind::Equity => books_domain::AccountKind::Equity,
            AccountKind::Income => books_domain::AccountKind::Income,
            AccountKind::Expense => books_domain::AccountKind::Expense,
        }
    }
}

impl From<books_domain::CommodityKind> for CommodityKind {
    fn from(kind: books_domain::CommodityKind) -> Self {
        match kind {
            books_domain::CommodityKind::Currency => CommodityKind::Currency,
            books_domain::CommodityKind::Security => CommodityKind::Security,
            books_domain::CommodityKind::Other => CommodityKind::Other,
        }
    }
}

impl From<books_store::ChangeKind> for ChangeKind {
    fn from(kind: books_store::ChangeKind) -> Self {
        match kind {
            books_store::ChangeKind::Do => ChangeKind::Do,
            books_store::ChangeKind::Undo => ChangeKind::Undo,
            books_store::ChangeKind::Redo => ChangeKind::Redo,
        }
    }
}

impl From<&books_domain::Commodity> for CommodityView {
    fn from(commodity: &books_domain::Commodity) -> Self {
        CommodityView {
            id: commodity.id.to_string(),
            kind: commodity.kind.into(),
            code: commodity.code.clone(),
            name: commodity.name.clone(),
            scale: commodity.scale.places(),
        }
    }
}

impl From<&books_store::ChangeSetRecord> for ChangeSetView {
    fn from(set: &books_store::ChangeSetRecord) -> Self {
        ChangeSetView {
            id: set.id.to_string(),
            seq: u32::try_from(set.seq).unwrap_or(u32::MAX),
            kind: set.kind.into(),
            command: set.command.clone(),
            detail: set.detail.clone(),
            at: set.created_at.to_string(),
        }
    }
}

impl From<&books_store::ChangeSetRecord> for Reversible {
    fn from(set: &books_store::ChangeSetRecord) -> Self {
        Reversible {
            command: set.command.clone(),
            detail: set.detail.clone(),
        }
    }
}

impl From<books_domain::ReconcileState> for ReconcileState {
    fn from(state: books_domain::ReconcileState) -> Self {
        match state {
            books_domain::ReconcileState::Unreconciled => ReconcileState::Unreconciled,
            books_domain::ReconcileState::Cleared => ReconcileState::Cleared,
            books_domain::ReconcileState::Reconciled => ReconcileState::Reconciled,
        }
    }
}
