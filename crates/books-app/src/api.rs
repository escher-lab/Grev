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
    pub splits: Vec<NewSplit>,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct NewSplit {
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
    Undone(Reversible),
    Redone(Reversible),
    NothingToUndo,
    NothingToRedo,
}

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
