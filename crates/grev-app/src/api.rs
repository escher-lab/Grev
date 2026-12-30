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
use std::path::Path;

use serde::{Deserialize, Serialize};
use strum::{IntoStaticStr, VariantNames};
use ts_rs::TS;

// ---------------------------------------------------------------------------------------
// Commands
// ---------------------------------------------------------------------------------------

/// Something to do to a book.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS, IntoStaticStr, VariantNames)]
#[serde(tag = "type", rename_all = "camelCase")]
#[strum(serialize_all = "camelCase")]
pub enum Command {
    CreateAccount(CreateAccount),
    /// Change what an account is called and says of itself. Its type and its currency change only
    /// while nothing uses it.
    EditAccount(EditAccount),
    /// Put an account into another, or give it another place among those beside it.
    MoveAccount(MoveAccount),
    /// Close an account: it leaves the lists and the pickers and nothing new goes into it, while
    /// its history stays.
    CloseAccount(AccountNamed),
    /// Open a closed account again, with each closed account it is in.
    ReopenAccount(AccountNamed),
    /// Delete an account that nothing uses.
    DeleteAccount(AccountNamed),
    PostTransaction(PostTransaction),
    EditTransaction(EditTransaction),
    DeleteTransaction(DeleteTransaction),
    /// Mark a transaction's splits in one account as cleared, or not.
    SetCleared(SetCleared),
    /// Bring a bank statement's new lines into the inbox.
    ImportStatement(ImportStatement),
    /// Save a way of reading one bank's CSV files, new or changed.
    SaveCsvLayout(SaveCsvLayout),
    DeleteCsvLayout(LayoutRef),
    /// Choose the account, and wording, a waiting line will be entered with.
    ChooseForLine(ChooseForLine),
    /// Enter waiting lines as their proposals say: as new transactions, as matches to
    /// transactions already in the book, or as transfers.
    EnterLines(EnterLines),
    /// Match a waiting line to a transaction already in the book.
    MatchLine(MatchLine),
    /// Put waiting lines aside.
    DismissLines(LineIds),
    /// Bring lines put aside back to the inbox.
    RestoreLines(LineIds),
    CreateRule(RuleInput),
    EditRule(EditRule),
    /// Give a rule another place in the order rules are tried in.
    MoveRule(MoveRule),
    DeleteRule(RuleRef),
    /// Reconcile an account against a statement: the splits it shows become reconciled.
    FinishReconciliation(FinishReconciliation),
    /// Keep a reconciliation's ticks for later: those ticked cleared, the rest not.
    SaveReconciliation(SaveReconciliation),
    /// Take back an account's latest reconciliation.
    ReopenReconciliation(ReconciliationRef),
    /// Make a transaction repeat.
    CreateSchedule(ScheduleInput),
    EditSchedule(EditSchedule),
    DeleteSchedule(ScheduleRef),
    /// Enter schedules' next dates as transactions, with amounts changed where wanted.
    EnterScheduled(ScheduledDates),
    /// Move schedules on past their next dates without entering them.
    SkipScheduled(ScheduledDates),
    /// Enter every date that is due of every schedule entered automatically.
    EnterDueSchedules(ScheduleDay),
    CreateBudget(BudgetInput),
    EditBudget(EditBudget),
    DeleteBudget(BudgetRef),
    /// Set what a budget plans for one account, or take the account out of it.
    SetBudgetAmounts(SetBudgetAmounts),
    /// Sets the month and day the financial year starts on.
    SetYearStart(SetYearStart),
    /// Keep a statement with its options, or an exploration, by name.
    SaveReport(SaveReport),
    /// Rename a saved report, change its notes, or keep what it now shows.
    EditReport(EditReport),
    DeleteReport(SavedReportRef),
    /// Keep files with the book as documents.
    AddDocuments(AddDocuments),
    /// Change what a document's record says. Its original never changes.
    EditDocument(EditDocument),
    /// Link a document to a transaction, or keep it as a reconciliation's statement.
    LinkDocument(DocumentLink),
    /// Take a document off a transaction or a reconciliation.
    UnlinkDocument(DocumentLink),
    /// Mark documents dealt with, whether they are linked to anything or not.
    FileDocuments(DocumentIds),
    /// Send filed documents back to be reviewed.
    ReturnDocuments(DocumentIds),
    /// Take documents out of the book. Their originals stay, so this can be undone.
    DeleteDocuments(DocumentIds),
    /// Read documents again, in the background. Nothing in the book changes, so this records
    /// nothing and has nothing to undo.
    ReadAgain(DocumentIds),
    /// Confirm what a document says and deal with it, in one step: link it to a transaction
    /// already in the book, enter a transaction for it and link that, or file it alone.
    ConfirmDocument(ConfirmDocument),
    /// Link every document waiting whose match is sure, in one step.
    LinkSureMatches(LinkSureMatches),
    /// Replace a document with a newer version of it, which takes over its links. The older
    /// one is kept, marked as replaced.
    SupersedeDocument(SupersedeDocument),
    /// Set how long one kind of document is kept, or that it has no set time.
    SetRetention(SetRetention),
    /// Remove originals that no document in the book holds, for good. This cannot be undone,
    /// and Undo does not go back past it.
    RemoveOriginals(RemoveOriginals),
    /// Add a security: a share, a fund or anything else held in units.
    CreateSecurity(SecurityInput),
    /// Change a security's details.
    EditSecurity(EditSecurity),
    /// Remove a security that no account holds and no price names.
    DeleteSecurity(SecurityRef),
    /// Record what a security or currency was worth on a date, as typed. A price typed for a
    /// day that already has one typed takes its place.
    SetPrice(SetPrice),
    DeletePrices(PriceIds),
    /// Bring in the prices a file gives.
    ImportPrices(Box<PriceFileInput>),
    /// Store prices and rates fetched from the internet, all together.
    AddFetchedPrices(AddFetchedPrices),
    /// Enter a trade: a purchase, a sale, a dividend and the like, as one balanced transaction
    /// marked with its kind.
    EnterTrade(Box<TradeInput>),
    /// Says what a transaction typed or brought in is: a split, a merger, a spin-off or a move
    /// of shares, or nothing in particular.
    MarkTrade(MarkTrade),
    /// Change a trade entered as one, as it would be entered now.
    EditTrade(Box<EditTrade>),
    /// Set how the book works out cost, and the tax rules it follows.
    SetInvestmentSettings(InvestmentSettingsInput),
    /// Set how one account works out cost, whether it is taxed, and what it is for.
    SetAccountInvesting(AccountInvestingInput),
    /// Set the business's own details, and the accounts that hold what is owed to it and by it.
    /// The first time, its numbering series are made too.
    SetBusinessDetails(BusinessDetailsInput),
    /// Add a contact: a customer, a supplier, an employee, or more than one of them.
    CreateContact(ContactInput),
    /// Change a contact's details.
    EditContact(EditContact),
    /// Remove a contact nothing names.
    DeleteContact(ContactRef),
    /// Add or change a way of saying when payment is due.
    SaveTerms(SaveTerms),
    /// Remove terms nothing names.
    DeleteTerms(TermsRef),
    /// Add or change a tax rate and its values.
    SaveTaxRate(SaveTaxRate),
    /// Remove a tax rate no code adds up.
    DeleteTaxRate(TaxRef),
    /// Add or change a tax code and the rates it adds up.
    SaveTaxCode(SaveTaxCode),
    /// Remove a tax code nothing names.
    DeleteTaxCode(TaxRef),
    /// Install tax codes and rates from a pack Grev comes with.
    InstallTaxPack(InstallTaxPack),
    /// Bring in tax rates from a file, such as a state's published rates.
    ImportTaxRates(TaxRateFileInput),
    /// Add or change a series numbers are given from.
    SaveSeries(SaveSeries),
    /// Make a draft document, or change one.
    SaveInvoice(Box<SaveInvoice>),
    /// Remove a draft. A document once issued is never deleted.
    DeleteInvoice(InvoiceRef),
    /// Issue an invoice or credit note: give it its number and post it.
    IssueInvoice(IssueInvoice),
    /// Cancel an issued invoice, by issuing a credit note for all of it.
    CancelInvoice(CancelInvoice),
    /// Enter a bill, a supplier's credit or an expense voucher: number it and post it.
    PostBill(IssueInvoice),
    /// Take an entered bill back to a draft, while nothing is allocated to it.
    ReopenBill(InvoiceRef),
    /// Record that an issued document went out some other way.
    MarkSent(MarkSent),
    /// Make an issued invoice or credit note into a file to send, keep a copy with the book,
    /// and record that it went out.
    SaveInvoiceFile(SaveInvoiceFile),
    /// Use a template of the book's own for a kind of printed document, or go back to the one
    /// Grev comes with.
    SetTemplate(SetTemplate),
    /// Records money received or paid, and what it settles.
    RecordPayment(Box<RecordPayment>),
    /// Changes a recorded payment and what it settles.
    EditPayment(Box<EditPayment>),
    /// Sets one of a contact's items against others, with no money moving.
    Allocate(Allocate),
    /// Takes allocations apart, so what they paired is open again.
    Unallocate(Unallocate),
    /// Make a job, or change one.
    SaveJob(SaveJob),
    /// Remove a job that nothing names.
    DeleteJob(JobRef),
    /// Give a draft quote its number, as it is sent. A quote posts nothing.
    IssueQuote(InvoiceRef),
    /// Record that the customer accepted a quote sent.
    AcceptQuote(InvoiceRef),
    /// Record that the customer declined a quote sent.
    DeclineQuote(InvoiceRef),
    /// Make a draft invoice from an accepted quote, naming it.
    QuoteToInvoice(InvoiceRef),
    /// Make an invoice repeat, from a template of it and a schedule; or change how a
    /// template's invoices repeat.
    RepeatInvoice(RepeatInvoice),
    /// Send a customer a reminder of what is overdue: its letter is made and kept with the
    /// book, and the reminder recorded, so that undoing it asks first.
    SendReminder(SendReminder),
    /// Reverse the latest action still in effect.
    Undo,
    /// Reverse the latest action even where it recorded something going out, which plain
    /// [`Command::Undo`] refuses with `undo.sent` so that the person can be asked first.
    UndoConfirmed,
    /// Reverse the latest undo.
    Redo,
}

impl Command {
    /// What this command is called in its JSON, such as `createAccount`.
    pub fn name(&self) -> &'static str {
        self.into()
    }
}

#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize, TS)]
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
    /// The commodity the account holds: a currency's code such as `EUR`, or a security's
    /// id, code or `EXCHANGE:CODE`. Leave out to take the parent's commodity or, at the top
    /// level, the book's base currency.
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
    /// A line about what it is for.
    #[serde(default)]
    #[ts(optional)]
    pub description: Option<String>,
    #[serde(default)]
    #[ts(optional)]
    pub notes: Option<String>,
    /// Its place among the accounts beside it, closed ones counted too, from 0. Leave out for
    /// the last.
    #[serde(default)]
    #[ts(optional)]
    pub position: Option<u32>,
    /// What it holds or owes already on the day it is opened.
    #[serde(default)]
    #[ts(optional)]
    pub opening: Option<OpeningBalance>,
}

/// What an account holds or owes when it is opened. It is entered against the account opening
/// balances come from, which is made where the book has none.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct OpeningBalance {
    /// In the account's own currency, signed the way a person reads it: positive for money held,
    /// or owed. Nothing is entered for an empty amount, or for nought.
    pub amount: String,
    /// The day it stood at that, as `YYYY-MM-DD`.
    pub date: String,
    /// What one unit of the account's currency was worth that day in the book's, where they
    /// differ. Leave out for the book's own rate.
    #[serde(default)]
    #[ts(optional)]
    pub rate: Option<String>,
}

/// Changes to an account. What is left out stays as it is.
#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct EditAccount {
    /// The account, by id or path.
    pub account: String,
    #[serde(default)]
    #[ts(optional)]
    pub name: Option<String>,
    /// Its reference number. Empty takes it off.
    #[serde(default)]
    #[ts(optional)]
    pub code: Option<String>,
    #[serde(default)]
    #[ts(optional)]
    pub description: Option<String>,
    #[serde(default)]
    #[ts(optional)]
    pub notes: Option<String>,
    /// Whether it only groups others. One that is posted to cannot.
    #[serde(default)]
    #[ts(optional)]
    pub placeholder: Option<bool>,
    #[serde(default)]
    #[ts(optional)]
    pub kind: Option<AccountKind>,
    /// What it holds, as in [`CreateAccount`].
    #[serde(default)]
    #[ts(optional)]
    pub commodity: Option<String>,
    /// The account it is to be in, by id or path. Empty for the top level.
    #[serde(default)]
    #[ts(optional)]
    pub parent: Option<String>,
    /// Its place among the accounts beside it, closed ones counted too, from 0.
    #[serde(default)]
    #[ts(optional)]
    pub position: Option<u32>,
}

/// Another place for an account.
#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct MoveAccount {
    /// The account, by id or path.
    pub account: String,
    /// The account it is to be in, by id or path. Empty for the top level. Leave out to stay
    /// in the one it is in.
    #[serde(default)]
    #[ts(optional)]
    pub parent: Option<String>,
    /// Its place among the accounts beside it, closed ones counted too, from 0. Leave out to
    /// stay where it is, or to go last in another account.
    #[serde(default)]
    #[ts(optional)]
    pub position: Option<u32>,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct AccountNamed {
    /// The account, by id or path.
    pub account: String,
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
    /// Who it is with: a contact by id, number or name. Leave out, or empty, for no one.
    #[serde(default)]
    #[ts(optional)]
    pub contact: Option<String>,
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
    /// Who it is with: a contact by id, number or name, or empty for no one. Leave out to keep
    /// whoever it is with now.
    #[serde(default)]
    #[ts(optional)]
    pub contact: Option<String>,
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
    AccountEdited(Created),
    AccountMoved(Created),
    AccountClosed(Created),
    AccountReopened(Created),
    AccountDeleted(Created),
    TransactionPosted(Created),
    TransactionEdited(Created),
    TransactionDeleted(Created),
    ClearedChanged(Created),
    StatementImported(ImportedStatement),
    LayoutSaved(Created),
    LayoutDeleted(Created),
    LineChosen(Created),
    LinesEntered(Counted),
    LineMatched(Created),
    LinesDismissed(Counted),
    LinesRestored(Counted),
    RuleCreated(Created),
    RuleEdited(Created),
    RuleMoved(Created),
    RuleDeleted(Created),
    ReconciliationFinished(Created),
    ReconciliationSaved(Counted),
    ReconciliationReopened(Created),
    ScheduleCreated(Created),
    ScheduleEdited(Created),
    ScheduleDeleted(Created),
    ScheduledEntered(EnteredSchedules),
    ScheduledSkipped(Counted),
    DueSchedulesEntered(EnteredSchedules),
    BudgetCreated(Created),
    BudgetEdited(Created),
    BudgetDeleted(Created),
    BudgetAmountsSet(Created),
    YearStartSet(SetYearStart),
    ReportSaved(Created),
    ReportEdited(Created),
    ReportDeleted(Created),
    DocumentsAdded(AddedDocuments),
    DocumentEdited(Created),
    DocumentLinked(Created),
    DocumentUnlinked(Created),
    DocumentsFiled(Counted),
    DocumentsReturned(Counted),
    DocumentsDeleted(Counted),
    /// Documents put back in the queue to be read.
    ReadingAgain(Counted),
    DocumentConfirmed(ConfirmedDocument),
    SureMatchesLinked(Counted),
    /// The newer version, now in the older one's place.
    DocumentSuperseded(Created),
    /// The period now set.
    RetentionSet(SetRetention),
    OriginalsRemoved(RemovedOriginals),
    SecurityCreated(Created),
    SecurityEdited(Created),
    SecurityDeleted(Created),
    /// The price as kept.
    PriceSet(Created),
    PricesDeleted(Counted),
    /// How many prices the file brought in.
    PricesImported(Counted),
    /// How many prices and rates fetched were stored.
    PricesFetched(Counted),
    /// The trade's transaction.
    TradeEntered(Created),
    TradeMarked(Created),
    TradeEdited(Created),
    InvestmentSettingsSet(InvestmentSettingsInput),
    AccountInvestingSet(AccountInvestingInput),
    BusinessSet,
    ContactCreated(Created),
    ContactEdited(Created),
    ContactDeleted(Created),
    TermsSaved(Created),
    TermsDeleted(Created),
    TaxRateSaved(Created),
    TaxRateDeleted(Created),
    TaxCodeSaved(Created),
    TaxCodeDeleted(Created),
    TaxPackInstalled(TaxPackInstalled),
    /// How many rates and values the file brought in.
    TaxRatesImported(Counted),
    SeriesSaved(Created),
    InvoiceSaved(Created),
    InvoiceDeleted(Created),
    InvoiceIssued(IssuedInvoice),
    /// The credit note that cancelled the invoice.
    InvoiceCancelled(IssuedInvoice),
    BillPosted(IssuedInvoice),
    BillReopened(Created),
    InvoiceMarkedSent(Created),
    InvoiceFileSaved(SavedInvoiceFile),
    TemplateSet(TemplateSet),
    PaymentRecorded(Created),
    PaymentEdited(Created),
    Allocated(Counted),
    Unallocated(Counted),
    JobSaved(Created),
    JobDeleted(Created),
    QuoteIssued(IssuedQuote),
    QuoteAccepted(Created),
    QuoteDeclined(Created),
    /// The draft invoice made from the quote.
    QuoteConverted(Created),
    InvoiceRepeated(RepeatedInvoice),
    ReminderSent(SentReminder),
    Undone(Reversible),
    Redone(Reversible),
    NothingToUndo,
    NothingToRedo,
}

/// How many records a command acted on.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Counted {
    pub count: u32,
}

/// Schedules' dates entered: how many in all, and of those that make invoices, how many were
/// issued and how many were left as drafts.
#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct EnteredSchedules {
    pub count: u32,
    pub invoices: u32,
    pub drafts: u32,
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
    /// Whether undoing it would take back something that has gone out, such as a document
    /// marked as sent, so that the person is asked first.
    pub asks: bool,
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
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS, IntoStaticStr, VariantNames)]
#[serde(tag = "type", rename_all = "camelCase")]
#[strum(serialize_all = "camelCase")]
pub enum Query {
    Book,
    Accounts,
    /// What uses one account, and so whether it can be closed or deleted.
    AccountUses(AccountNamed),
    /// What a currency was worth in the book's own on a day, by the price list: the rate an
    /// opening balance takes where none is given.
    DayRate(DayRateQuery),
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
    /// What a statement file holds, and what importing it would bring in.
    PreviewStatement(Box<PreviewStatement>),
    /// Every imported statement, and the saved CSV layouts.
    Statements,
    /// One window of the inbox.
    Inbox(InboxQuery),
    /// One waiting line in full, with why it is proposed as it is.
    InboxLine(LineQuery),
    Rules,
    /// How many lines and earlier transactions a rule's condition would match.
    TestRule(TestRule),
    /// What reconciling an account needs: where it stands, what can be ticked, the
    /// statement to work against, and the reconciliations before.
    Reconcile(ReconcileQuery),
    /// Every schedule, with what is due and what comes soon.
    Schedules(ScheduleDay),
    /// The first dates a way of repeating gives, for trying one out.
    ScheduleDates(ScheduleDatesQuery),
    /// Every budget.
    Budgets,
    /// A budget set against what actually happened.
    Budget(BudgetQuery),
    /// Every report there is to open.
    Reports,
    /// A statement worked out over some dates.
    Report(Box<ReportQuery>),
    /// A report made into a CSV file, a spreadsheet workbook or a PDF.
    ReportFile(Box<ReportFileQuery>),
    /// The book at a glance.
    Overview(OverviewQuery),
    /// Entries grouped by what the query asks: accounts, dates, descriptions and more.
    Explore(Box<ExploreQuery>),
    /// A saved report: its name and what it shows.
    SavedReport(SavedReportRef),
    /// One reconciliation of an account, set out: what it covered, what was not yet on the
    /// statement, and how the statement's balance comes to the book's.
    ReconciliationReport(ReconciliationReportQuery),
    /// One window of the book's documents.
    Documents(DocumentsQuery),
    /// One document in full, with what it is linked to.
    Document(DocumentQuery),
    /// A document's original file.
    DocumentOriginal(DocumentQuery),
    /// Everything ever done to one document.
    DocumentHistory(DocumentQuery),
    /// One page of a document as reading drew it, with its lines of text.
    DocumentPage(DocumentPageQuery),
    /// A document's thumbnail, once it has been read.
    DocumentThumbnail(DocumentQuery),
    /// What a document waiting to be reviewed says, and what to do with it.
    DocumentReview(DocumentReviewQuery),
    /// How long documents are kept, and those past their period.
    Keeping,
    /// The room documents take: their originals, those no document holds, and the cache. It
    /// looks at every file, so it is asked for apart from the rest.
    DocumentSpace,
    /// The originals in the documents folder that no document in the book holds.
    LooseOriginals,
    /// Every security in the book, with what holds it and its latest price.
    Securities,
    /// Every security and currency besides the book's own, each with its latest price.
    PriceList,
    /// One security's or currency's prices, newest first.
    PriceHistory(PriceHistoryQuery),
    /// What a file of prices holds, and what importing it would bring in.
    PreviewPrices(Box<PriceFileInput>),
    /// What fetching prices from the internet would ask for, and from when.
    PriceFetchPlan(PriceFetchQuery),
    /// The transaction a trade would be, and for a sale or a move, what it would take from
    /// which lots.
    TradePreview(Box<TradePreviewQuery>),
    /// A trade as it was entered, to change it.
    TradeDraft(TradeDraftQuery),
    /// What each account holding a security holds, what it cost, and what it is worth.
    Holdings,
    /// Every lot and every sale, of one account or all.
    Lots(LotsQuery),
    /// How the book and each account work out cost, and the tax rules.
    InvestmentSettings,
    /// The Investments screen: every holding on a day, with what it cost and is worth, the
    /// year's gains, income and returns, and what needs looking at.
    Investments(InvestmentsQuery),
    /// One security's page: what is held of it, its prices, lots, sales, trades and returns.
    SecurityPage(SecurityPageQuery),
    /// The returns of one account, one security, or every holding, over each period.
    Performance(PerformanceQuery),
    /// One of the investment reports.
    InvestmentReport(InvestmentReportQuery),
    /// The business's details, and what it has set up.
    Business,
    /// Contacts, by name.
    Contacts(ContactsQuery),
    /// One contact.
    Contact(ContactRef),
    /// Every way of saying when payment is due.
    Terms,
    /// Every tax code and rate, with what each is on a day.
    TaxCodes(TaxCodesQuery),
    /// The tax packs Grev comes with, and what each can install.
    TaxPacks,
    /// What a file of tax rates holds, and what importing it would bring in.
    PreviewTaxRates(TaxRateFileInput),
    /// Every series numbers are given from.
    Series,
    Invoices(InvoicesQuery),
    Invoice(InvoiceRef),
    /// What issuing or entering a draft would do.
    InvoicePreview(IssueInvoice),
    /// A document made into a file, without recording that it went out.
    InvoiceFile(InvoiceFileQuery),
    /// The template a kind of printed document is set with: the book's own, if it keeps one,
    /// and the one Grev comes with.
    Template(TemplateQuery),
    OpenItems(OpenItemsQuery),
    PaymentDraft(Box<PaymentDraftQuery>),
    Ageing(AgeingQuery),
    ContactPage(ContactRef),
    Payments(PaymentsQuery),
    /// Jobs, with what each has earned and cost.
    Jobs(JobsQuery),
    /// One job: its documents, the costs waiting to be charged on, and what it has earned less
    /// what it has cost.
    Job(JobRef),
    /// The costs of bills and vouchers waiting to be charged on to customers.
    CostsToCharge(CostsQuery),
    /// One of the business reports.
    BusinessReport(Box<BusinessReportQuery>),
    /// Who is owed a reminder of what is overdue, and the reminders sent.
    Reminders(RemindersQuery),
    /// A contact's statement of account as a letter to send them, made into a PDF, with nothing
    /// recorded.
    StatementLetter(Box<StatementLetterQuery>),
    /// The reminder a customer would be sent, made into a PDF, with nothing recorded.
    ReminderLetter(SendReminder),
}

impl Query {
    /// What this query is called in its JSON, such as `register`.
    pub fn name(&self) -> &'static str {
        self.into()
    }
}

#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct RegisterQuery {
    /// The account, by id or by path.
    pub account: String,
    /// Which transactions to list, in the filter language: words to look for, and
    /// `account:`, `amount>`, `amount<`, `amount:`, `from:`, `to:`, `state:`, `money:` and
    /// `document:` terms.
    #[serde(default)]
    pub filter: String,
    /// The first row to return, counting from 0 among the transactions the filter keeps.
    pub offset: u32,
    /// How many rows to return. At most 1,000.
    pub limit: u32,
    /// Whether the accounts below it are shown with it: a row for each of them in each
    /// transaction, as its own register shows it.
    #[serde(default)]
    pub subaccounts: bool,
    /// Only transactions that also touch one of these accounts, by id or by path.
    #[serde(default)]
    pub with: Vec<String>,
    /// A currency, by code, to show each row in besides its own, converted on its own date as
    /// a report converts it. Leave out for none.
    #[serde(default)]
    #[ts(optional)]
    pub currency: Option<String>,
    /// With `currency`: the day the balance is converted on, at the price and rate that day, as
    /// a report's balance on that day is. Leave out for today.
    #[serde(default)]
    #[ts(optional)]
    pub on: Option<String>,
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
    AccountUses(Box<AccountUsesView>),
    DayRate(DayRateView),
    History(HistoryView),
    Verify(VerifyView),
    Register(RegisterView),
    Transaction(TransactionView),
    Suggest(SuggestionsView),
    TransactionHistory(TransactionHistoryView),
    PreviewStatement(StatementPreview),
    Statements(StatementsView),
    Inbox(InboxView),
    InboxLine(InboxLineView),
    Rules(RulesView),
    TestRule(RuleTestView),
    Reconcile(ReconcileView),
    Schedules(SchedulesView),
    ScheduleDates(ScheduleDatesView),
    Budgets(BudgetsView),
    Budget(Box<BudgetView>),
    Reports(ReportsView),
    Report(Box<ReportView>),
    ReportFile(ReportFileView),
    Overview(Box<OverviewView>),
    Explore(Box<ExploreView>),
    SavedReport(Box<SavedReportView>),
    ReconciliationReport(Box<ReconciliationReportView>),
    Documents(DocumentsView),
    Document(Box<DocumentView>),
    DocumentOriginal(DocumentOriginalView),
    DocumentHistory(DocumentHistoryView),
    DocumentPage(DocumentPageView),
    DocumentThumbnail(DocumentThumbnailView),
    DocumentReview(Box<DocumentReviewView>),
    Keeping(KeepingView),
    DocumentSpace(DocumentSpaceView),
    LooseOriginals(LooseOriginalsView),
    Securities(SecuritiesView),
    PriceList(PriceListView),
    PriceHistory(PriceHistoryView),
    PreviewPrices(Box<PricePreview>),
    PriceFetchPlan(PriceFetchPlan),
    TradePreview(Box<TradePreviewView>),
    TradeDraft(Box<TradeDraftView>),
    Holdings(HoldingsView),
    Lots(LotsView),
    InvestmentSettings(InvestmentSettingsView),
    Investments(Box<InvestmentsView>),
    SecurityPage(Box<SecurityPageView>),
    Performance(PerformanceView),
    InvestmentReport(Box<InvestmentReportView>),
    Business(Box<BusinessView>),
    Contacts(ContactsView),
    Contact(Box<ContactView>),
    Terms(TermsListView),
    TaxCodes(TaxCodesView),
    TaxPacks(TaxPacksView),
    PreviewTaxRates(Box<TaxRatePreview>),
    Series(SeriesListView),
    Invoices(InvoicesView),
    Invoice(Box<InvoicePage>),
    InvoicePreview(Box<IssuePreview>),
    InvoiceFile(InvoiceFileView),
    Template(Box<TemplateView>),
    OpenItems(OpenItemsView),
    PaymentDraft(Box<PaymentDraftView>),
    Ageing(AgeingView),
    ContactPage(Box<ContactPageView>),
    Payments(PaymentsView),
    Jobs(JobsView),
    Job(Box<JobPage>),
    CostsToCharge(CostsView),
    BusinessReport(Box<BusinessReportView>),
    Reminders(RemindersView),
    StatementLetter(InvoiceFileView),
    ReminderLetter(InvoiceFileView),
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
    /// How many lines from this account's bank statements wait in the inbox.
    pub waiting: u32,
    /// Whether the accounts below it are shown with it.
    pub subaccounts: bool,
    /// The accounts its transactions must also touch, when asked for.
    pub with: Vec<AccountRef>,
    /// Where another currency was asked for and the account, or one below it shown with it,
    /// holds another commodity: what the rows come to in it.
    pub converted: Option<RegisterConverted>,
    /// Whether the account is receivable or payable, so that its rows say who each is with
    /// and what is still open on it.
    pub business: bool,
}

/// What a register's rows come to in another currency, as a report converts them.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct RegisterConverted {
    pub currency: CommodityView,
    /// The rows the filter keeps, each converted on its own date, added up and signed the way
    /// a person reads the account: what a report's figure over their dates shows. `None` where
    /// a row had no rate.
    pub sum: Option<String>,
    /// The account's balance at the end of `on`, with the accounts below it where they are
    /// shown, at the price and rate that day, signed the way a person reads it: what a report's
    /// balance on that day shows. `None` where there is no price or rate so early.
    pub balance: Option<String>,
    pub on: String,
    /// The first date that had no rate or price, where any did not.
    pub missing: Option<String>,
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
    /// How many documents are linked to it.
    pub documents: u32,
    /// With the accounts below shown too, the account the row belongs to.
    pub account: Option<OtherAccount>,
    /// The commodity its amount is in, where that is not the register's.
    pub commodity: Option<CommodityView>,
    /// For an account holding a security: what the shares were worth, in the transaction's
    /// currency, debits positive.
    pub value: Option<String>,
    pub value_currency: Option<CommodityView>,
    /// For an account holding a security: the price of one share, as the trade gave it, or
    /// else the value over the shares.
    pub price: Option<String>,
    /// For an account holding a security: what kind of trade the transaction was entered or
    /// marked as.
    pub trade: Option<TradeKind>,
    /// Whether it was marked as that trade after being typed or brought in, rather than entered
    /// as one: it opens as a transaction, not as a trade.
    pub marked: bool,
    /// Where another currency was asked for: what the transaction did to the account in it,
    /// converted on its own date, debits positive. `None` where there was no rate, or nothing
    /// was asked.
    pub converted: Option<String>,
    /// The posted document that holds the transaction, which then changes only through it.
    pub held: Option<HeldBy>,
    /// Who the transaction is with, by id, where it is with a contact.
    pub contact: Option<String>,
    pub contact_name: String,
    /// In a receivable or payable account: what is still open on the row, the way the
    /// account is owed, as decimal text.
    pub open: Option<String>,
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
    /// The documents linked to it, in the order they were linked.
    pub documents: Vec<DocumentSummary>,
    /// What kind of trade it was entered or marked as.
    pub trade: Option<TradeKind>,
    /// Whether it was marked as that trade after being typed or brought in: only then can
    /// marking change what it was.
    pub marked: bool,
    /// The posted document that holds it, which it then changes only through.
    pub held: Option<HeldBy>,
    /// Who it is with.
    pub contact: Option<ContactSummary>,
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
    /// A document was linked to it.
    DocumentLinked(DocumentChangeRef),
    /// A document was taken off it.
    DocumentUnlinked(DocumentChangeRef),
}

/// A document a change was about.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct DocumentChangeRef {
    pub id: String,
    /// Its title, or its file's name; empty if it is no longer in the book.
    pub title: String,
}

/// Everything ever done to one document's record, oldest first.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct DocumentHistoryView {
    pub entries: Vec<DocumentHistoryEntry>,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct DocumentHistoryEntry {
    pub change_set: ChangeSetView,
    pub actor: String,
    pub changes: Vec<DocumentChange>,
}

/// One thing a change set did to a document's record.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum DocumentChange {
    Added,
    Deleted,
    /// One of its details changed.
    Field(FieldChange),
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct FieldChange {
    /// For a transaction: `date`, `number`, `description`, `notes` or `currency`. For a
    /// document: `kind`, `state`, `title`, `issuedOn`, `dueOn`, `supplier`, `number`,
    /// `currency`, `total`, `tax`, `notes` or `supersededBy`.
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
    /// How many lines from bank statements wait in the inbox.
    pub waiting_lines: u32,
    /// How many dates of schedules that ask first are due, today by the computer's clock.
    pub due_schedules: u32,
    /// How many dates of schedules entered without asking are due, and so would be entered
    /// when the book opens.
    pub due_automatic: u32,
    /// How many documents wait to be reviewed.
    pub documents_to_review: u32,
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
    /// Whether it is closed.
    pub hidden: bool,
    /// Whether a list of accounts shows it: an open one, or a closed one that still holds
    /// something or has such a one inside it, since the figures would not add up without it.
    pub listed: bool,
    /// 0 for a top-level account.
    pub depth: u32,
    pub has_children: bool,
    /// What has been posted to this account itself, in its own commodity, signed the way
    /// a person reads it: positive for money held, owed, earned or spent.
    pub balance: String,
    /// The balance including every sub-account, or `null` when some sub-account holds a
    /// different commodity and the figures cannot simply be added.
    pub total: Option<String>,
    /// Where it, or an account below it, holds another commodity than the book's: its balance
    /// with every sub-account in the book's currency, at today's prices and rates, signed as
    /// `balance` is. `null` where nothing needs converting, or a price or rate is missing.
    pub worth: Option<String>,
}

/// What can use an account.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum AccountUse {
    Transactions,
    /// Accounts inside it.
    Accounts,
    /// Bank statements brought in for it.
    Statements,
    /// Statement lines given it as their other side; in what keeps it open, lines waiting in the
    /// inbox.
    Lines,
    Reconciliations,
    Rules,
    Schedules,
    Budgets,
    /// Invoices, bills and the like; in what keeps it open, drafts of them.
    Documents,
    Contacts,
    TaxRates,
    /// The business's own details, or the business itself where its invoices or bills have no
    /// other account to go to.
    Business,
    /// Saved reports that name it.
    Reports,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct AccountUseCount {
    pub kind: AccountUse,
    pub count: u32,
}

/// One account in full, with what uses it, and so what can be done with it.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct AccountUsesView {
    pub id: String,
    pub path: String,
    /// A line about what it is for.
    pub description: String,
    pub notes: String,
    /// Everything that uses it. While there is anything, it cannot be deleted.
    pub uses: Vec<AccountUseCount>,
    /// What it still holds or owes and must first be rid of to be closed, as a person reads it,
    /// or `null` where that is nothing. What an income or expense account comes to does not
    /// keep it open.
    pub holds: Option<String>,
    /// What else keeps it from being closed: whatever may still post to it by itself, or waits to.
    pub blocks: Vec<AccountUseCount>,
    /// Whether its type and its currency must stay as they are.
    pub fixed: bool,
    /// Whether it can be made to only group others, or does already.
    pub can_group: bool,
    /// The saved reports that find it by its name, which another name may keep from them.
    pub reports: Vec<ReportNaming>,
}

/// A saved report that looks for an account by its name.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ReportNaming {
    pub id: String,
    pub name: String,
    pub terms: Vec<NameTerm>,
}

/// What a saved report looks for in accounts' paths, in lower case.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct NameTerm {
    pub text: String,
    /// Whether it must be the whole path, or the whole of its last names, rather than found
    /// anywhere in it.
    pub whole: bool,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct DayRateQuery {
    /// The currency's code.
    pub currency: String,
    /// The day, as `YYYY-MM-DD`.
    pub date: String,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct DayRateView {
    /// What one unit of the currency was worth in the book's own, as decimal text, or `null`
    /// where the price list has nothing to go by.
    pub rate: Option<String>,
}

/// The book's headline figures, in its base currency, accounts in other commodities converted
/// at today's prices and rates.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Totals {
    pub assets: String,
    /// What is owed, as a positive figure.
    pub liabilities: String,
    /// Assets less liabilities.
    pub net_worth: String,
    /// How many asset and liability accounts with a balance hold some other commodity with no
    /// price or rate to convert by, and so are left out of these figures.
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
    /// What it is about, by name, as far as the book can still say: a transaction's `date` and
    /// `description`, the `account`, the amounts `kept` and `actual`, a document's `title`.
    pub details: BTreeMap<String, String>,
}

/// What checking the open book found: the whole of it, and every document's file.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct BookCheckView {
    pub healthy: bool,
    /// How many transactions and documents there were to check.
    pub transactions: u32,
    pub documents: u32,
    /// What is wrong, each kind of problem once.
    pub problems: Vec<ProblemGroup>,
}

/// One kind of problem, and where it was found.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ProblemGroup {
    pub code: String,
    pub count: u32,
    /// The first of them. There may be many more.
    pub examples: Vec<ProblemExample>,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ProblemExample {
    /// An English description, for logs and as a fallback.
    pub message: String,
    /// As [`ProblemView::details`].
    pub details: BTreeMap<String, String>,
}

/// How far something long has got.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    pub done: u32,
    pub all: u32,
}

/// Where the open book is, and how much room it takes.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct BookPlaceView {
    pub folder: String,
    /// The book itself, without its documents or its copies.
    pub kilobytes: u32,
    pub documents: u32,
    pub documents_kilobytes: u32,
}

/// What a folder is like as a place for a book.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum PlaceKind {
    Fine,
    /// A service keeps it in the cloud, and a book in use can come apart there.
    Synced,
    /// It is on a network, where a book does not work.
    Network,
    /// It is the app's own, and is cleared when the app is removed.
    Reserved,
}

/// A folder as a place for a book.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PlaceView {
    pub folder: String,
    pub kind: PlaceKind,
    /// The service that keeps it in the cloud, by the name people know it by. `null` if it is not
    /// synced, or if that is not known.
    pub service: Option<String>,
}

/// Whether the open book is in a good place.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct BookWhereaboutsView {
    pub place: PlaceView,
    /// Whether somebody said that it is to stay there all the same.
    pub stays: bool,
}

/// A book that somebody opened on this computer lately.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct RecentBookView {
    /// What it is asked for by.
    pub key: String,
    pub name: String,
    pub folder: String,
    /// Whether the disk it was on is not there now.
    pub away: bool,
}

/// The open book after it was moved to another folder.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct MovedBookView {
    pub session: Session,
    /// Where it is now.
    pub folder: String,
    /// How many of its documents came with it. Each was checked by its hash.
    pub documents: u32,
    /// How many could not, as their files were missing before.
    pub missing: u32,
    /// How many of those that came were damaged before. They are as they were.
    pub damaged: u32,
    pub old: OldFolderView,
}

/// What became of the folder that a book was moved from. Nothing in it was deleted.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct OldFolderView {
    pub kind: OldFolderKind,
    /// The folder, or the book's file in it, by the name it has now.
    pub path: String,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum OldFolderKind {
    /// The folder has a new name, which says where the book went.
    Renamed,
    /// There is more in the folder than the book, so it kept its name. The book's file has a new
    /// one.
    Shared,
    /// Something had the folder open, so it kept its name. The book's file has a new one.
    Held,
    /// Something had the book's file open too. Both get their new name later.
    AsItWas,
}

/// Everything in the open book, taken out of it into a new folder.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ExportedView {
    /// The new folder.
    pub folder: String,
    /// When the book was as it is there.
    pub at: String,
    pub transactions: u32,
    /// How many documents' files are in it.
    pub documents: u32,
    /// How many are not, as they were missing from the book's own folder. The note in the new one
    /// names them.
    pub missing: u32,
    /// How many of those in it were damaged before. They are as they were.
    pub damaged: u32,
}

// ---------------------------------------------------------------------------------------
// Copies of a book
// ---------------------------------------------------------------------------------------

/// Why a copy was made.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum BackupReason {
    /// By itself, once a day.
    Daily,
    /// Before a newer version of the app brought the book up to date.
    Upgrade,
    /// Somebody asked for it.
    Asked,
    /// Before the book was taken back to an earlier copy.
    GoingBack,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct BackupView {
    /// What it is asked for by.
    pub name: String,
    pub made_at: String,
    pub reason: BackupReason,
    pub kilobytes: u32,
    /// Whether it can be read. One that cannot is not gone back to.
    pub readable: bool,
    pub transactions: Option<u32>,
    /// When the last change in it was made.
    pub last_change_at: Option<String>,
    /// Whether nothing was changed in the book since.
    pub unchanged_since: bool,
    /// Whether it holds just what the book holds now. One from before an update does not, even if
    /// nothing was changed since: the book has been brought up to date.
    pub as_now: bool,
    /// Whether an earlier version of the app wrote it, so that it is upgraded once gone back to.
    pub older_version: bool,
}

/// The open book's copies, and the second place they go to.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct BackupsView {
    /// The folder they are in, inside the book's own.
    pub folder: String,
    /// Latest first.
    pub copies: Vec<BackupView>,
    /// The room they take together.
    pub kilobytes: u32,
    /// Why the last try to make a copy failed: `full`, `denied`, `damaged`, `in_use`, `missing`
    /// or `other`. `null` if it did not.
    pub failing: Option<String>,
    pub second_place: Option<SecondPlaceView>,
    /// What the Overview should say about all this, if anything.
    pub attention: Option<BackupAttention>,
}

/// The second place a book's copies and documents go to: another disk, or a folder that is kept
/// in the cloud.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SecondPlaceView {
    /// The folder the person chose, and the book's own in it.
    pub folder: String,
    pub book_folder: String,
    /// When it last had everything. `null` if it never did yet.
    pub reached_at: Option<String>,
    /// Why the last try did not get so far, as [`BackupsView::failing`] has it.
    pub trouble: Option<String>,
    /// Whether something is being brought there now.
    pub busy: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum BackupAttentionKind {
    /// No copy could be made for a week.
    NotCopied,
    /// The second place could not be reached for a week.
    PlaceNotReached,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct BackupAttention {
    pub kind: BackupAttentionKind,
    pub folder: String,
    /// When it last went well. `null` if it never did.
    pub since: Option<String>,
    /// Why it does not, as [`BackupsView::failing`] has it.
    pub reason: String,
}

/// The book after it was taken back to a copy.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct GoneBackView {
    pub session: Session,
    /// The copy that the book as it was until now has become.
    pub kept: Option<BackupView>,
    /// Where the files of the book are that was there until now, if it was damaged.
    pub aside: Option<String>,
    /// The documents it names again whose files were removed for good since.
    pub missing: Vec<MissingDocument>,
    /// How many documents were added since. The book no longer knows them, and their files are
    /// still in its folder.
    pub loose: u32,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct MissingDocument {
    /// Empty where it was never given one.
    pub title: String,
    pub file_name: String,
}

/// The books whose copies were found in a folder.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct FoundBackups {
    /// The folder that was looked in.
    pub folder: String,
    pub books: Vec<FoundBook>,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct FoundBook {
    /// The folder with its copies, by which they are asked for.
    pub folder: String,
    pub name: String,
    /// How many documents' files are there too.
    pub documents: u32,
    /// Latest first.
    pub copies: Vec<BackupView>,
}

/// Which copy to bring a book back from.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct BringBackRequest {
    /// As [`FoundBook::folder`].
    pub folder: String,
    /// As [`BackupView::name`].
    pub name: String,
}

/// A book made from a copy, now open.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct BroughtBackView {
    pub session: Session,
    /// The folder the book is in now, and how many documents came with it.
    pub folder: String,
    pub documents: u32,
    /// The documents it names whose files were not there.
    pub missing: Vec<MissingDocument>,
}

/// A book that did not open.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct BookTrouble {
    pub folder: String,
    /// The book's name as its copies have it, or its folder's.
    pub name: String,
    /// Whether there is no book at that place at all. It may be on a disk that is not there now.
    pub gone: bool,
    pub error: ErrorReport,
    /// The copies in its own folder, latest first.
    pub copies: Vec<BackupView>,
    /// The folder in its second place, where that can be reached and has copies.
    pub second_place: Option<String>,
}

/// How the interface looks on this computer.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct InterfaceSettings {
    /// How large words are, in per cent: 100, 110, 125, 150 or 175.
    pub text_size: u32,
}

/// What this computer knows of new versions of Grev.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct UpdatesView {
    /// The version that is running.
    pub version: String,
    /// Whether Grev may look for new versions by itself, or `null` until somebody has said.
    pub allowed: Option<bool>,
    /// When the list of versions was last read, or `null` if it never was.
    pub looked_at: Option<String>,
    /// A version that came out after the one that is running, if one was found.
    pub offer: Option<UpdateOffer>,
}

/// A new version of Grev.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct UpdateOffer {
    pub version: String,
    /// The day it came out, where the person is.
    pub date: Option<String>,
    /// What changed in it, in the words of whoever released it: lines of plain text, some of them
    /// points of a list.
    pub notes: String,
    /// Somebody said "Not today" to it today.
    pub put_off: bool,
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
    /// The book that should have opened and did not, if there is one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub trouble: Option<BookTrouble>,
}

impl Session {
    /// The session with this book open, or with none.
    pub fn with(book: Option<BookView>) -> Self {
        Self {
            book,
            trouble: None,
        }
    }
}

/// What a person chose for a new book.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct NewBookRequest {
    pub name: String,
    /// The ISO code of the currency the book is kept in.
    pub currency: String,
    /// The accounts it begins with, by the id of a [`ChartChoice`]. Leave out for none.
    #[serde(default)]
    #[ts(optional)]
    pub chart: Option<String>,
}

/// Accounts a new book can begin with.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ChartChoice {
    /// Such as `household` or `business`. The interface has the words for each.
    pub id: String,
    /// Its accounts, each before those inside it.
    pub accounts: Vec<ChartAccountView>,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ChartAccountView {
    pub name: String,
    pub kind: AccountKind,
    /// 0 at the top level.
    pub depth: u32,
    /// Whether it only groups others.
    pub placeholder: bool,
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
    /// Scheduled transactions brought across, to repeat as they did.
    pub schedules: u32,
    /// Budgets brought across.
    pub budgets: u32,
    /// Prices and exchange rates brought across from the price database.
    pub prices: u32,
    /// GnuCash's lots, brought across as the lots each sale took.
    pub lots: u32,
    /// Customers, vendors and employees brought across as contacts.
    pub contacts: u32,
    /// Invoices, bills, vouchers and credit notes brought across, posted or not.
    pub invoices: u32,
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

/// A file that somebody chose to make a book from.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ImportFileView {
    /// What it is asked for by.
    pub path: String,
    pub name: String,
}

impl ImportFileView {
    pub fn of(file: &Path) -> Self {
        let name = file.file_name().unwrap_or_default();
        Self {
            path: file.display().to_string(),
            name: name.to_string_lossy().into_owned(),
        }
    }
}

/// The book an import made, now open, and the import's report.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ImportOutcome {
    pub session: Session,
    pub report: ImportReport,
}

// ---------------------------------------------------------------------------------------
// Bank statements
// ---------------------------------------------------------------------------------------

/// A statement file, as the interface read it from the person's disk.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct StatementFile {
    /// The file's name: kept with the statement, and a hint to its form.
    pub file_name: String,
    /// The file's bytes, in base64.
    pub content: String,
}

/// How to read a statement file, where the file itself cannot say.
#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct StatementReading {
    /// For a CSV file, a saved layout to read it with.
    #[serde(default)]
    #[ts(optional)]
    pub layout_id: Option<String>,
    /// For a CSV file, a layout as the person set it out. Given with `layoutId`, it is
    /// that saved layout as changed. With neither, a saved layout that recognises the file
    /// is used, or one is proposed.
    #[serde(default)]
    #[ts(optional)]
    pub layout: Option<CsvLayoutView>,
    /// For a QIF file whose dates could be read day first or month first, which.
    #[serde(default)]
    #[ts(optional)]
    pub date_order: Option<DateOrder>,
    /// The order the person writes dates in, for a file that leaves it open.
    #[serde(default)]
    #[ts(optional)]
    pub usual_date_order: Option<DateOrder>,
    /// For a file holding several accounts' statements, which one, counting from 0.
    #[serde(default)]
    pub part: u32,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PreviewStatement {
    pub file: StatementFile,
    #[serde(default)]
    pub reading: StatementReading,
    /// The account to bring the lines into, by id or path. Leave out to have one proposed.
    #[serde(default)]
    #[ts(optional)]
    pub account: Option<String>,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ImportStatement {
    pub file: StatementFile,
    #[serde(default)]
    pub reading: StatementReading,
    /// The account to bring the lines into, by id or path.
    pub account: String,
}

/// What importing a statement brought in.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ImportedStatement {
    /// The statement, or `null` when this very file was imported before and nothing new
    /// came of it.
    pub id: Option<String>,
    /// New lines, now waiting in the inbox.
    pub added: u32,
    /// Lines the book already had.
    pub already_imported: u32,
    /// Lines that could not be read, or that have more decimal places than the account.
    pub unreadable: u32,
    /// Whether the file was kept now with a statement imported before documents arrived.
    pub kept: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum StatementFormat {
    Ofx,
    Qif,
    Csv,
    Camt,
    Mt940,
}

/// The order of a date's parts.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum DateOrder {
    Ymd,
    Dmy,
    Mdy,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum DecimalMark {
    Point,
    Comma,
}

/// How to read one bank's CSV files. Columns count from 0.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct CsvLayoutView {
    pub version: u32,
    /// A text encoding's label, such as `windows-1252`, or empty to work it out.
    pub encoding: String,
    /// What separates the columns: `,`, `;`, a tab or `|`.
    pub delimiter: String,
    /// Lines before the first row.
    pub skip: u32,
    /// Whether the first row names the columns.
    pub header: bool,
    pub date: Option<u32>,
    pub date_order: DateOrder,
    pub amount: AmountColumns,
    pub decimal: DecimalMark,
    /// Whether charges are written as positive figures.
    pub negate: bool,
    pub payee: Vec<u32>,
    pub memo: Vec<u32>,
    pub number: Option<u32>,
    pub reference: Option<u32>,
    pub balance: Option<u32>,
}

/// Where a CSV file keeps its amounts.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum AmountColumns {
    /// Not yet said.
    Missing,
    /// One column, negative for money out.
    Signed(SignedAmount),
    /// Money in and money out in columns of their own.
    InOut(InOutAmounts),
    /// One column of sizes, and another saying which way each went.
    Marked(MarkedAmounts),
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SignedAmount {
    pub column: u32,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct InOutAmounts {
    pub money_in: u32,
    pub money_out: u32,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct MarkedAmounts {
    pub column: u32,
    pub marker: u32,
    /// The marker values, such as `D` or `Debit`, that mean money out.
    pub out: Vec<String>,
}

/// What a statement file holds, and what importing it would bring in.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct StatementPreview {
    pub format: StatementFormat,
    /// How the bank names the account.
    pub bank_account: Option<String>,
    pub currency: Option<String>,
    pub starts_on: Option<String>,
    pub ends_on: Option<String>,
    /// Balances the file states, as the account holder sees them, in the account's
    /// commodity when there is one.
    pub opening: Option<StatedBalance>,
    pub closing: Option<StatedBalance>,
    /// The account the lines would come into: the one asked for, or else the one this bank
    /// account, or this CSV layout, went to last time.
    pub account: Option<AccountRef>,
    /// The first lines, as they would come in.
    pub lines: Vec<PreviewLine>,
    pub new_lines: u32,
    pub already_imported: u32,
    pub unreadable: u32,
    pub problems: Vec<LineProblemView>,
    /// Lines left out on purpose, counted.
    pub notes: Vec<StatementNote>,
    /// When the file holds several accounts' statements, each of them.
    pub parts: Vec<StatementPart>,
    /// For a file whose dates could be read day first or month first, how they were read.
    pub date_order: Option<DateChoice>,
    pub csv: Option<CsvPreview>,
    /// When this very file was imported before.
    pub imported_before: Option<ImportedBefore>,
    /// Set when the file is in another currency than the account.
    pub currency_mismatch: Option<CurrencyMismatch>,
}

/// An account, with what is needed to show it.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct AccountRef {
    /// Its id. One a command is still to make has none yet: its path stands here, which names it
    /// to the engine as an id does.
    pub id: String,
    pub path: String,
    pub kind: AccountKind,
    pub commodity: CommodityView,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct StatedBalance {
    pub amount: String,
    pub date: Option<String>,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PreviewLine {
    /// Which entry of the file it is, counting from 1.
    pub entry: u32,
    pub date: String,
    pub payee: String,
    pub memo: String,
    /// Money in positive.
    pub amount: String,
    pub status: PreviewStatus,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum PreviewStatus {
    New,
    AlreadyImported,
    /// It has more decimal places than the account allows.
    TooPrecise,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct LineProblemView {
    pub entry: u32,
    /// `statement.line_date` or `statement.line_amount`.
    pub code: String,
    /// What was written where the date or amount should be.
    pub text: String,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct StatementNote {
    /// Such as `statement.pending_left_out`.
    pub code: String,
    pub count: u32,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct StatementPart {
    pub bank_account: Option<String>,
    pub currency: Option<String>,
    pub lines: u32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct DateChoice {
    pub order: DateOrder,
    /// False when the dates could be read either way and this order was a guess.
    pub certain: bool,
}

/// A CSV file as read through a layout.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct CsvPreview {
    pub layout: CsvLayoutView,
    /// Whether the layout says where the dates and amounts are.
    pub complete: bool,
    /// The column names, or nothing when the file has no header row.
    pub header: Vec<String>,
    /// The first rows as written.
    pub rows: Vec<Vec<String>>,
    pub columns: u32,
    pub total: u32,
    /// The header row as a saved layout recognises it. Saved with a new layout.
    pub signature: String,
    /// The saved layout it was read with, if any.
    pub saved: Option<SavedLayoutRef>,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SavedLayoutRef {
    pub id: String,
    pub name: String,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ImportedBefore {
    pub at: String,
    pub account: AccountRef,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct CurrencyMismatch {
    /// The file's currency code.
    pub file: String,
    /// The account's commodity code.
    pub account: String,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SaveCsvLayout {
    /// The layout to change. Leave out for a new one.
    #[serde(default)]
    #[ts(optional)]
    pub id: Option<String>,
    pub name: String,
    /// The header row it recognises, as a preview gives it in `signature`.
    pub signature: String,
    pub layout: CsvLayoutView,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct LayoutRef {
    pub id: String,
}

/// Every imported statement, newest first, and the saved CSV layouts.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct StatementsView {
    pub statements: Vec<StatementView>,
    pub layouts: Vec<SavedLayoutView>,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct StatementView {
    pub id: String,
    pub account: AccountRef,
    pub format: StatementFormat,
    pub file_name: String,
    pub starts_on: Option<String>,
    pub ends_on: Option<String>,
    /// As the account holder sees them, in the account's commodity.
    pub opening: Option<String>,
    pub closing: Option<String>,
    pub closing_date: Option<String>,
    pub imported_at: String,
    pub waiting: u32,
    pub entered: u32,
    pub matched: u32,
    pub dismissed: u32,
    /// Where the statement gives a closing balance: the book's own balance at that date,
    /// and whether the two agree.
    pub balance_check: Option<BalanceCheck>,
    /// Whether the account has been reconciled against it.
    pub reconciled: bool,
    /// Whether it can be reconciled against now: it gives a closing balance, has not been
    /// reconciled against, and closes after the account's latest reconciliation.
    pub reconcilable: bool,
    /// The file as it was imported, kept as a document.
    pub document: Option<DocumentSummary>,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct BalanceCheck {
    pub book: String,
    pub agrees: bool,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SavedLayoutView {
    pub id: String,
    pub name: String,
    /// The column names it recognises a file by.
    pub columns: Vec<String>,
    pub layout: CsvLayoutView,
    /// How many statements have been read with it.
    pub used: u32,
}

// ---------------------------------------------------------------------------------------
// The inbox
// ---------------------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum InboxShow {
    /// Every waiting line.
    #[default]
    All,
    /// Lines whose proposal is sure enough to enter without a look.
    Ready,
    /// Lines whose proposal is worth a look first.
    Check,
    /// Lines with nothing to go on, waiting for an account.
    Choose,
    /// Lines that look like ones already imported.
    Duplicates,
    /// Lines put aside.
    Dismissed,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct InboxQuery {
    /// Only lines in this account, by id or path. Leave out for every account.
    #[serde(default)]
    #[ts(optional)]
    pub account: Option<String>,
    #[serde(default)]
    pub show: InboxShow,
    /// Which lines to list, in the filter language. `account:` looks at the proposed
    /// account.
    #[serde(default)]
    pub filter: String,
    pub offset: u32,
    /// At most 1,000.
    pub limit: u32,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct InboxView {
    /// How many lines wait in the accounts asked about.
    pub total_count: u32,
    /// How many of those the choice of lines and the filter keep.
    pub match_count: u32,
    pub offset: u32,
    pub rows: Vec<InboxRow>,
    /// How many waiting lines there are of each kind, in the accounts asked about.
    pub ready: u32,
    pub check: u32,
    pub choose: u32,
    pub duplicates: u32,
    pub dismissed: u32,
    /// Every account with lines waiting, and how many.
    pub accounts: Vec<InboxAccount>,
    /// Filter terms that could not be understood, and so were left out.
    pub ignored: Vec<String>,
    /// Statements whose lines have all been dealt with, ready to reconcile against: the
    /// latest for each account, in the accounts asked about.
    pub reconcile: Vec<StatementToReconcile>,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct InboxAccount {
    pub account: AccountRef,
    pub waiting: u32,
}

/// One statement line as the inbox shows it.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct InboxRow {
    pub line_id: String,
    /// Its position among those the filter keeps, counting from 0.
    pub index: u32,
    /// The account whose statement it is on.
    pub account: AccountRef,
    pub date: String,
    pub payee: String,
    pub memo: String,
    pub number: Option<String>,
    /// In the account's commodity: money into the account positive.
    pub amount: String,
    /// What the transaction will be called.
    pub description: String,
    pub state: LineState,
    pub level: ProposalLevel,
    pub proposal: Proposal,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum LineState {
    Waiting,
    Entered,
    Matched,
    Dismissed,
}

/// How sure the inbox is of a line's proposal.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum ProposalLevel {
    /// Sure enough to enter without a look: confidence 75 or more, a rule, or the
    /// person's own choice.
    Ready,
    /// Worth a look first.
    Check,
    /// Nothing to go on: an account has to be chosen.
    Choose,
    /// It looks like a line already imported.
    Duplicate,
}

/// What the inbox proposes doing with a line.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Proposal {
    /// Enter it as a new transaction with this account on the other side.
    Account(AccountProposal),
    /// It is a transaction already in the book: link it, and mark it cleared.
    Match(MatchProposal),
    /// It is one side of a transfer whose other side waits in another account: enter one
    /// transaction for both.
    Transfer(TransferProposal),
    /// It looks like a line already imported: put it aside.
    Duplicate(DuplicateProposal),
    /// It is a payment of what a contact owes, or is owed: enter it with what it settles.
    Payment(PaymentProposal),
    /// Nothing to go on.
    Nothing,
}

/// A payment the inbox proposes a line is.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PaymentProposal {
    /// The contact, by id.
    pub contact: String,
    pub contact_name: String,
    pub kind: PaymentKind,
    /// The receivable or payable account it would go through.
    pub account: AccountRef,
    /// What it would settle, in order.
    pub items: Vec<PaymentProposalItem>,
    /// What would wait on account, as decimal text in that account's currency.
    pub on_account: String,
    /// From 0 to 100: 75 or more only when the amount and a number the line gives agree.
    pub confidence: u32,
}

/// An item a proposed payment would settle.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PaymentProposalItem {
    pub transaction: String,
    /// The document holding it, by id, where one does.
    pub invoice: Option<String>,
    pub kind: OpenItemKind,
    /// Its number, which a payment it pays back may have none of; its day then tells it apart.
    pub number: String,
    pub date: String,
    /// How much of it would be settled, as decimal text.
    pub amount: String,
    /// Of that, the early-payment discount taken, as decimal text; empty for none.
    pub discount: String,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct AccountProposal {
    pub account: AccountRef,
    pub source: ProposalSource,
    /// From 0 to 100.
    pub confidence: u32,
    /// The rule's name, when a rule proposed it.
    pub rule: Option<String>,
    /// How many earlier transactions it was learned from.
    pub examples: u32,
}

/// Where an account proposal came from.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum ProposalSource {
    /// The person chose it.
    Chosen,
    /// A rule.
    Rule,
    /// Earlier transactions like it.
    Learned,
    /// The statement file named a category.
    Statement,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct MatchProposal {
    pub transaction_id: String,
    pub date: String,
    pub description: String,
    pub confidence: u32,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct TransferProposal {
    /// The line on the other account's statement.
    pub line_id: String,
    pub account: AccountRef,
    pub date: String,
    pub confidence: u32,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct DuplicateProposal {
    /// The line it looks like.
    pub line_id: String,
    pub file_name: String,
    pub state: LineState,
    pub confidence: u32,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct LineQuery {
    pub id: String,
}

/// One line in full, with why the inbox proposes what it does.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct InboxLineView {
    pub row: InboxRow,
    pub bank_id: Option<String>,
    /// The bank's code for the kind of entry.
    pub kind: Option<String>,
    pub value_date: Option<String>,
    /// A category the statement file named.
    pub hint: Option<String>,
    pub statement_id: String,
    pub file_name: String,
    pub imported_at: String,
    /// The account it would be entered with, were it not a match, transfer or duplicate.
    pub account: Option<AccountProposal>,
    /// Transactions already in the book that it could be.
    pub candidates: Vec<MatchProposal>,
    /// The earlier transactions most like it, which the account was learned from.
    pub examples: Vec<LearnedExample>,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct LearnedExample {
    pub description: String,
    pub account: AccountRef,
    pub count: u32,
    /// The latest of them.
    pub date: String,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ChooseForLine {
    pub line: String,
    /// The account to enter it with, by id or path. Leave out to go back to what the inbox
    /// proposes.
    #[serde(default)]
    #[ts(optional)]
    pub account: Option<String>,
    /// What to call the transaction. Leave out to keep the proposed wording.
    #[serde(default)]
    #[ts(optional)]
    pub description: Option<String>,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct EnterLines {
    /// The lines to enter.
    #[serde(default)]
    pub lines: Vec<String>,
    /// Enter every ready line as well, in `account` or in every account.
    #[serde(default)]
    pub ready: bool,
    #[serde(default)]
    #[ts(optional)]
    pub account: Option<String>,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct MatchLine {
    pub line: String,
    pub transaction: String,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct LineIds {
    pub lines: Vec<String>,
}

// ---------------------------------------------------------------------------------------
// Rules
// ---------------------------------------------------------------------------------------

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct RuleInput {
    /// A name to know it by. Leave empty to be known by its condition.
    #[serde(default)]
    pub name: String,
    /// Which lines it applies to, in the filter language: words and "phrases" to find in
    /// the payee, memo and number; `amount>`, `amount<` and `amount:`; `money:in` and
    /// `money:out`.
    pub condition: String,
    /// Only lines in this account, by id or path. Leave out for lines in any account.
    #[serde(default)]
    #[ts(optional)]
    pub from_account: Option<String>,
    /// The account to file a matching line under.
    pub account: String,
    /// What to call the transaction instead of the bank's wording.
    #[serde(default)]
    #[ts(optional)]
    pub description: Option<String>,
    pub enabled: bool,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct EditRule {
    pub id: String,
    pub rule: RuleInput,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct MoveRule {
    pub id: String,
    /// Its new place in the order, counting from 0.
    pub position: u32,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct RuleRef {
    pub id: String,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct RulesView {
    /// In the order they are tried.
    pub rules: Vec<RuleView>,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct RuleView {
    pub id: String,
    pub position: u32,
    pub name: String,
    pub condition: String,
    pub from_account: Option<AccountRef>,
    pub account: AccountRef,
    pub description: Option<String>,
    pub enabled: bool,
    /// How many waiting lines its condition matches.
    pub waiting: u32,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct TestRule {
    pub condition: String,
    #[serde(default)]
    #[ts(optional)]
    pub from_account: Option<String>,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct RuleTestView {
    /// Waiting lines the condition matches.
    pub waiting: u32,
    /// Earlier transactions it matches.
    pub earlier: u32,
    /// A few of the waiting lines it matches, by payee.
    pub examples: Vec<String>,
    /// Terms that could not be understood.
    pub ignored: Vec<String>,
}

// ---------------------------------------------------------------------------------------
// Reconciliation
// ---------------------------------------------------------------------------------------

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct FinishReconciliation {
    /// The account, by id or path.
    pub account: String,
    /// The date on the statement, as YYYY-MM-DD.
    pub statement_date: String,
    /// The statement's closing balance, signed the way a person reads it.
    pub closing: String,
    /// The splits the statement shows, by id.
    pub splits: Vec<String>,
    /// The imported statement it is done against.
    #[serde(default)]
    #[ts(optional)]
    pub statement: Option<String>,
    /// Where to post what still differs. Leave out to finish only when nothing does.
    #[serde(default)]
    #[ts(optional)]
    pub adjustment: Option<ReconcileAdjustment>,
}

/// A transaction that makes up the difference between the book and the statement.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ReconcileAdjustment {
    /// The account the difference goes to, by id or path.
    pub account: String,
    /// What to call it. Leave out for the usual wording.
    #[serde(default)]
    #[ts(optional)]
    pub description: Option<String>,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SaveReconciliation {
    /// The account, by id or path.
    pub account: String,
    /// Splits to mark cleared, by id.
    pub cleared: Vec<String>,
    /// Splits to mark not cleared, by id.
    pub uncleared: Vec<String>,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ReconciliationRef {
    pub id: String,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ReconcileQuery {
    /// The account, by id or path.
    pub account: String,
    /// An imported statement to reconcile against. Leave out for the latest one that can
    /// be.
    #[serde(default)]
    #[ts(optional)]
    pub statement: Option<String>,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ReconcileView {
    pub account: AccountView,
    /// What the splits reconciled so far add up to, signed the way a person reads it.
    pub opening: String,
    /// Every split in the account not yet reconciled, oldest first.
    pub entries: Vec<ReconcileEntry>,
    /// The statement to reconcile against: the one asked for, or else the latest imported
    /// one that can be.
    pub statement: Option<StatementToReconcile>,
    /// The latest reconciliation's statement date. The next cannot be dated before it.
    pub latest_date: Option<String>,
    /// The account's reconciliations, latest first.
    pub reconciliations: Vec<ReconciliationView>,
}

/// A split that can be ticked.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ReconcileEntry {
    pub split_id: String,
    pub transaction_id: String,
    pub date: String,
    pub number: Option<String>,
    pub description: String,
    pub memo: String,
    /// What it did to the account, in the account's commodity, debits positive.
    pub amount: String,
    pub cleared: bool,
}

/// An imported statement that an account can be reconciled against.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct StatementToReconcile {
    pub id: String,
    pub account: AccountRef,
    pub file_name: String,
    /// Its closing balance, signed the way a person reads it.
    pub closing: String,
    /// The date of the closing balance.
    pub date: String,
}

/// A reconciliation done.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ReconciliationView {
    pub id: String,
    pub statement_date: String,
    /// The balances it went from and to, signed the way a person reads them.
    pub opening: String,
    pub closing: String,
    /// How many splits it covered.
    pub splits: u32,
    pub finished_at: String,
    pub finished_by: String,
    /// The file of the statement it was done against.
    pub statement_file: Option<String>,
    /// A split it covered has since been changed, deleted or taken out of reconciled, so it
    /// no longer adds up.
    pub changed: bool,
    /// Whether it is the account's latest: the one that can be reopened.
    pub latest: bool,
    /// The bank's statement, kept as a document.
    pub document: Option<DocumentSummary>,
}

// ---------------------------------------------------------------------------------------
// Schedules
// ---------------------------------------------------------------------------------------

/// How often something repeats.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum Frequency {
    Once,
    Daily,
    Weekly,
    Monthly,
    Yearly,
}

/// What happens to a date that falls on a weekend.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum WeekendRule {
    /// It stays where it falls.
    Keep,
    /// It moves to the Friday before.
    Before,
    /// It moves to the Monday after.
    After,
}

/// How a schedule's dates are entered.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum ScheduleEntryKind {
    /// When due, without asking.
    Automatic,
    /// Only when the person enters or skips each date.
    Ask,
}

/// How something repeats, from its first date.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct RepeatView {
    pub every: Frequency,
    /// Every how many days, weeks, months or years. 1 for once.
    pub interval: u16,
    /// For something monthly, the day of the month, or `null` for the month's last day.
    pub month_day: Option<u8>,
    pub weekend: WeekendRule,
    /// It ends after this many dates in all.
    pub times: Option<u32>,
    /// It ends with the last date on or before this one.
    pub ends_on: Option<String>,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ScheduleInput {
    pub description: String,
    #[serde(default)]
    #[ts(optional)]
    pub number: Option<String>,
    #[serde(default)]
    #[ts(optional)]
    pub notes: Option<String>,
    /// The currency, by code. Leave out for the book's. Every account it posts to must
    /// hold it.
    #[serde(default)]
    #[ts(optional)]
    pub currency: Option<String>,
    /// Two or more, adding up to nothing.
    pub splits: Vec<ScheduleSplitInput>,
    /// The first date, as YYYY-MM-DD.
    pub starts_on: String,
    pub repeat: RepeatView,
    pub entry: ScheduleEntryKind,
    /// How many days before its date each falls due.
    pub days_ahead: u16,
    pub enabled: bool,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ScheduleSplitInput {
    /// The split being kept, when a schedule is changed.
    #[serde(default)]
    #[ts(optional)]
    pub id: Option<String>,
    /// By id or path.
    pub account: String,
    /// In the currency, debits positive.
    pub amount: String,
    #[serde(default)]
    #[ts(optional)]
    pub memo: Option<String>,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct EditSchedule {
    pub id: String,
    pub schedule: ScheduleInput,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ScheduleRef {
    pub id: String,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ScheduledDates {
    pub items: Vec<ScheduledDate>,
}

/// One date of a schedule: its next, or the one after another item for it.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ScheduledDate {
    pub schedule: String,
    pub date: String,
    /// To enter it with other amounts than the schedule's: one for each of its splits, in
    /// their order, adding up to nothing.
    #[serde(default)]
    #[ts(optional)]
    pub amounts: Option<Vec<String>>,
}

/// The day to count from.
#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ScheduleDay {
    /// Today, as YYYY-MM-DD. Leave out for today by the computer's clock.
    #[serde(default)]
    #[ts(optional)]
    pub today: Option<String>,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ScheduleDatesQuery {
    pub starts_on: String,
    pub repeat: RepeatView,
    /// How many dates, at most 24.
    pub count: u8,
    /// The schedule being changed, if any. The dates it has already entered or skipped are
    /// left out, as saving the change would leave them out.
    #[serde(default)]
    #[ts(optional)]
    pub schedule: Option<String>,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ScheduleDatesView {
    pub dates: Vec<String>,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SchedulesView {
    /// The day it was worked out for.
    pub today: String,
    /// Every schedule, by description.
    pub schedules: Vec<ScheduleView>,
    /// Every date due now, earliest first: on or before today, and its days ahead.
    pub due: Vec<DueDate>,
    /// How many dates fall in the 30 days after today that are not yet due.
    pub upcoming: u32,
    /// How many schedules are on and not yet ended.
    pub active: u32,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ScheduleView {
    pub id: String,
    pub description: String,
    pub number: Option<String>,
    pub notes: String,
    pub currency: CommodityView,
    pub splits: Vec<ScheduleSplitView>,
    pub starts_on: String,
    pub repeat: RepeatView,
    /// The date it next falls on, or `null` once it has ended.
    pub next: Option<String>,
    /// How many of its dates have been entered or skipped.
    pub done: u32,
    /// How many dates it has left, where it ends after a count.
    pub times_left: Option<u32>,
    pub entry: ScheduleEntryKind,
    pub days_ahead: u16,
    pub enabled: bool,
    /// What it moves: its debits added up, in the currency. For one that makes invoices, the
    /// template's total.
    pub amount: String,
    /// For a schedule that makes invoices rather than transactions: from which template, for
    /// whom, and whether each is issued.
    pub invoice: Option<ScheduleInvoice>,
}

/// What a schedule that makes invoices makes them from.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ScheduleInvoice {
    /// The template, by id.
    pub template: String,
    pub contact: String,
    pub contact_name: String,
    /// Whether each invoice is issued at once, rather than left as a draft.
    pub issues: bool,
    /// The account for what is owed that the first of them to be issued would make, where the
    /// book has none in their currency yet. It has no id, and is named by its path.
    pub makes: Option<AccountRef>,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ScheduleSplitView {
    pub id: String,
    pub account: AccountRef,
    /// In the currency, debits positive.
    pub amount: String,
    pub memo: String,
}

/// A date of a schedule that is due.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct DueDate {
    pub schedule_id: String,
    pub date: String,
    /// Whether it is entered without asking.
    pub automatic: bool,
}

// ---------------------------------------------------------------------------------------
// Budgets
// ---------------------------------------------------------------------------------------

/// How long each period of a budget is.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum BudgetPeriodKind {
    Month,
    Quarter,
    Year,
}

/// How much of a budget to show at once.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum BudgetSpan {
    /// One period.
    #[default]
    Period,
    /// Every period of the year it falls in.
    Year,
}

/// Which way an account's money is planned to move.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum BudgetFlow {
    /// Money earned: more than planned is good.
    Income,
    /// Money spent, or moved to any other kind of account: more than planned is over.
    Spending,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct BudgetInput {
    pub name: String,
    #[serde(default)]
    #[ts(optional)]
    pub notes: Option<String>,
    pub period: BudgetPeriodKind,
    /// The first month, as YYYY-MM, or its first day, as YYYY-MM-01.
    pub starts_on: String,
    /// How many periods, from 1 to 240.
    pub periods: u16,
    /// Begin with each income and expense account's average over the twelve months before
    /// the first period, rounded to whole units. Only for a new budget.
    #[serde(default)]
    pub from_last_year: bool,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct EditBudget {
    pub id: String,
    /// What it plans for periods it no longer has goes.
    pub budget: BudgetInput,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct BudgetRef {
    pub id: String,
}

/// What a budget plans for one account, period by period.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SetBudgetAmounts {
    pub budget: String,
    /// By id or path.
    pub account: String,
    /// One for each of the budget's periods, in order, in the account's commodity and
    /// signed as a person reads them: positive for income expected or spending planned.
    /// Leave empty to take the account out of the budget.
    pub amounts: Vec<String>,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct BudgetsView {
    /// By name.
    pub budgets: Vec<BudgetSummary>,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct BudgetSummary {
    pub id: String,
    pub name: String,
    pub notes: String,
    pub period: BudgetPeriodKind,
    /// The first day of its first period.
    pub starts_on: String,
    pub periods: u16,
    /// The last day of its last period.
    pub ends_on: String,
    /// How many accounts it plans for.
    pub lines: u32,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct BudgetQuery {
    pub id: String,
    /// The period to show, counting from 0. Leave out for the one today falls in, or the
    /// nearest to it.
    #[serde(default)]
    #[ts(optional)]
    pub period: Option<u16>,
    #[serde(default)]
    pub span: BudgetSpan,
    /// Today, as YYYY-MM-DD. Leave out for today by the computer's clock.
    #[serde(default)]
    #[ts(optional)]
    pub today: Option<String>,
}

/// A budget set against what actually happened, for one period or one year of them.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct BudgetView {
    pub budget: BudgetSummary,
    /// The day it was worked out for.
    pub today: String,
    /// The period today falls in, where the budget covers today.
    pub current: Option<u16>,
    pub span: BudgetSpan,
    /// The periods shown, counting from 0: one, or every period of a year.
    pub first: u16,
    pub last: u16,
    /// The first and last day they cover.
    pub from: String,
    pub to: String,
    pub base_currency: CommodityView,
    /// Income and spending planned and actual, in the base currency, signed as a person
    /// reads them.
    pub income: BudgetFigures,
    pub spending: BudgetFigures,
    /// How many income and expense accounts hold another commodity, and so are left out of
    /// those figures.
    pub left_out: u32,
    /// Every account the budget plans for, and every income and expense account with
    /// something in the dates shown, with the accounts above them. Parents before children.
    pub rows: Vec<BudgetRowView>,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct BudgetFigures {
    pub budget: String,
    pub actual: String,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct BudgetRowView {
    pub account: AccountRef,
    /// 0 for a top-level account.
    pub depth: u32,
    /// Whether rows for accounts below it follow.
    pub has_children: bool,
    /// Whether the budget plans for this account itself.
    pub planned: bool,
    pub flow: BudgetFlow,
    /// Planned and actual over the periods shown, with the rows below it, signed as a
    /// person reads them. `null` where a row below holds another commodity, so that the
    /// figures cannot simply be added.
    pub budget: Option<String>,
    pub actual: Option<String>,
    /// Planned less actual.
    pub left: Option<String>,
    /// What the budget plans for this account itself, for each of its periods, signed as
    /// a person reads them. Empty where it plans nothing for it.
    pub amounts: Vec<String>,
}

// ---------------------------------------------------------------------------------------
// Reports
// ---------------------------------------------------------------------------------------

/// Sets the month and day the book's financial year starts on.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SetYearStart {
    /// As MM-DD, the day at most the 28th.
    pub year_start: String,
}

/// Every report there is to open.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ReportsView {
    /// The month and day the financial year starts on, as MM-DD.
    pub year_start: String,
    /// The statements, in the order they are listed.
    pub statements: Vec<ReportEntry>,
    /// The reports kept by name, by name.
    pub saved: Vec<SavedReportEntry>,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ReportEntry {
    /// The statement's code, such as `balance-sheet`, which the interface puts into words.
    pub id: String,
    pub measure: ReportMeasure,
    pub group: ReportGroup,
}

/// Where the Reports screen lists a statement.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum ReportGroup {
    Statements,
    /// With the reconciliation report: what is filed with a bank or a tax office.
    Tax,
}

/// What a statement's figures are.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum ReportMeasure {
    /// Each account's balance at the end of each column's dates.
    Balance,
    /// What moved through each account over each column's dates.
    Flow,
}

/// How a statement is laid out.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum ReportLayout {
    /// The account tree, a figure for each column.
    Tree,
    /// Every account's balance as a debit or a credit.
    DebitCredit,
    /// For each of a budget's periods: what was planned, what happened, and the difference.
    Budget,
    /// Lines a person names, each adding up the accounts chosen for it, as a tax return asks.
    Lines,
}

/// A run of dates a report can ask for by name, worked out from today and the financial
/// year.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum DatePreset {
    Today,
    ThisMonth,
    LastMonth,
    ThisQuarter,
    LastQuarter,
    ThisYear,
    LastYear,
    YearToDate,
    #[serde(rename = "last_12_months")]
    #[ts(rename = "last_12_months")]
    Last12Months,
}

/// How a statement's dates are divided into columns.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum ReportBy {
    /// One column for all of them.
    #[default]
    One,
    Month,
    Quarter,
    Year,
}

/// What a one-column statement is set against.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum ReportCompare {
    #[default]
    Nothing,
    /// The year, quarter or month before, or as many days before.
    Previous,
    /// The same dates a year before.
    Year,
}

#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ReportQuery {
    /// The statement's code, such as `balance-sheet`.
    pub report: String,
    /// Dates by name. Leave out, with `from` and `to`, for this year's flows or today's
    /// balances.
    #[serde(default)]
    #[ts(optional)]
    pub preset: Option<DatePreset>,
    /// Dates given outright, as YYYY-MM-DD, in place of a preset. A balance needs only `to`.
    #[serde(default)]
    #[ts(optional)]
    pub from: Option<String>,
    #[serde(default)]
    #[ts(optional)]
    pub to: Option<String>,
    #[serde(default)]
    pub by: ReportBy,
    /// Only with one column.
    #[serde(default)]
    pub compare: ReportCompare,
    /// How many levels of accounts to show; deeper ones are counted in the one above. Leave
    /// out for every level.
    #[serde(default)]
    #[ts(optional)]
    pub depth: Option<u32>,
    /// Whether accounts with nothing in any column are shown.
    #[serde(default)]
    pub zero: bool,
    /// In the register's filter language, applied to each account's transactions as its own
    /// register would.
    #[serde(default)]
    pub filter: String,
    /// For the cash flow: the accounts that count as cash, as references. Leave empty for
    /// every asset account a statement was imported into or that was reconciled, or else
    /// every asset account.
    #[serde(default)]
    pub cash: Vec<String>,
    /// For the budget report: which budget. Leave out for the one that covers today, or the
    /// first.
    #[serde(default)]
    #[ts(optional)]
    pub budget: Option<String>,
    /// For the sales tax summary: where sales are kept, each account with the accounts below
    /// it, as references. Leave empty for the income accounts that the tax accounts'
    /// transactions touch over the dates.
    #[serde(default)]
    pub sales: Vec<String>,
    /// Where purchases are kept, likewise. Leave empty for the expense accounts that the tax
    /// accounts' transactions touch over the dates.
    #[serde(default)]
    pub purchases: Vec<String>,
    /// Where sales tax, VAT or GST is kept. Leave empty for the asset and liability accounts
    /// named for it.
    #[serde(default)]
    pub tax: Vec<String>,
    /// For tax lines: each line by name, with the accounts it adds up.
    #[serde(default)]
    pub lines: Vec<TaxLineInput>,
    /// The currency figures are in, by code. Leave out for the book's. An account in another
    /// commodity is converted into it: a balance at the price and rate on its date, what moved
    /// on each transaction's own date.
    #[serde(default)]
    #[ts(optional)]
    pub currency: Option<String>,
    /// Today, as YYYY-MM-DD. Leave out for today by the computer's clock.
    #[serde(default)]
    #[ts(optional)]
    pub today: Option<String>,
}

/// A statement, worked out.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ReportView {
    pub report: String,
    pub measure: ReportMeasure,
    pub layout: ReportLayout,
    /// The dates it covers: from (left out for a balance) and to.
    pub from: Option<String>,
    pub to: String,
    pub today: String,
    /// The month and day the financial year starts on, as MM-DD.
    pub year_start: String,
    /// Every figure is in this currency, accounts in others converted into it, except an
    /// account left out for want of a rate, which is shown in its own.
    pub currency: CommodityView,
    /// Every currency the book keeps, which the report can be shown in: the report's first.
    pub currencies: Vec<CommodityView>,
    pub columns: Vec<ReportColumn>,
    /// Sections, accounts, lines and totals, in order.
    pub rows: Vec<ReportRow>,
    /// The headline figures.
    pub tiles: Vec<ReportTile>,
    pub notes: ReportNotes,
    /// The filter as applied.
    pub filter: String,
    /// For the cash flow: the accounts counted as cash.
    pub cash: Vec<AccountRef>,
    /// For the budget report: the budget shown, and every budget to choose from.
    pub budget: Option<BudgetSummary>,
    pub budgets: Vec<BudgetSummary>,
    /// For the sales tax summary: the accounts each role counted.
    pub tax_accounts: Option<TaxAccounts>,
    /// For tax lines: each line, with the accounts it adds up.
    pub tax_lines: Vec<TaxLineView>,
}

/// A line of a tax return: its name, and the accounts it adds up, each with the accounts below
/// it, by id or by path.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct TaxLineInput {
    pub name: String,
    pub accounts: Vec<String>,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct TaxLineView {
    pub name: String,
    pub accounts: Vec<AccountRef>,
}

/// The accounts a sales tax summary counted, each with the accounts below it.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct TaxAccounts {
    pub sales: Vec<AccountRef>,
    pub purchases: Vec<AccountRef>,
    pub tax: Vec<AccountRef>,
    /// Whether they were found from the book rather than chosen.
    pub found: bool,
}

/// What one column of figures is.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum ColumnKind {
    /// The dates asked for, or one period of them.
    Period,
    /// All the periods added up.
    Total,
    /// The dates it is set against.
    Compare,
    /// The first column less the one it is set against.
    Change,
    Debit,
    Credit,
    Planned,
    Actual,
    /// Planned less actual.
    Difference,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ReportColumn {
    pub kind: ColumnKind,
    /// The dates its figures cover. A balance is at the end of them.
    pub from: String,
    pub to: String,
    /// The register's filter terms that keep the rows behind its figures, such as
    /// `from:2026-01-01 to:2026-01-31`. Empty where its figures have no rows of their own.
    pub terms: String,
    /// For a budget report, the period of the budget it belongs to, counting from 0.
    pub period: Option<u16>,
}

/// What a row of a statement is.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum ReportRowKind {
    /// A section's name, such as Assets.
    Section,
    Account,
    /// A figure worked out rather than an account, such as earnings not yet closed.
    Line,
    /// A section's total, or one made from sections.
    Total,
    /// A figure that must be nought, such as assets less liabilities and equity.
    Check,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ReportRow {
    pub kind: ReportRowKind,
    /// The section's, line's or total's code, as the statement names it, which the interface
    /// puts into words. For an account, its section's code.
    pub key: String,
    pub account: Option<AccountRef>,
    /// 0 for the top level of a section.
    pub depth: u32,
    /// Whether rows for accounts below it follow.
    pub has_children: bool,
    /// One for each column, signed as the statement reads; `null` where there is nothing.
    pub figures: Vec<Option<String>>,
    /// Where the rows behind its figures are.
    pub drill: Option<Drill>,
    /// How many accounts below it are left out of its figures, for want of a rate, or for
    /// being in another commodity where nothing is converted.
    pub left_out: u32,
    /// Whether the account holds another commodity and its figures were converted into the
    /// report's currency. An account in another commodity that was not shows its own.
    pub converted: bool,
}

/// Where the rows behind a figure are.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Drill {
    /// An account's register, with the column's terms and the statement's filter.
    Register(RegisterDrill),
    /// Another report, up to the column's last date.
    Report(ReportDrill),
    /// The Investments screen, on the column's last date: the holdings, their lots and the
    /// gains behind a figure worked out from them.
    Investments,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct RegisterDrill {
    pub account: String,
    /// Whether the accounts below it come too.
    pub subaccounts: bool,
    /// Only transactions that also touch one of these accounts, by id.
    pub with: Vec<String>,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ReportDrill {
    pub report: String,
    /// The first date it covers; the last is the column's.
    pub from: String,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ReportTile {
    /// The code of the section or total it shows.
    pub key: String,
    pub figure: String,
}

#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ReportNotes {
    /// Accounts left out of every total: for want of a rate or price, or for holding another
    /// commodity where nothing is converted.
    pub left_out: Vec<LeftOut>,
    /// The commodities converted into the report's currency, besides it.
    pub converted: Vec<CommodityView>,
    /// Whether closing entries fell in the dates and were left out.
    pub closing_left_out: bool,
    /// Filter terms that could not be understood, and were left out.
    pub ignored: Vec<String>,
    /// Whether opening and closing cash are left out, as they are under a filter.
    pub cash_lines_left_out: bool,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct LeftOut {
    pub commodity: CommodityView,
    pub accounts: u32,
    /// The first date that had no rate or price to convert by, where converting was tried.
    pub on: Option<String>,
}

// ---------------------------------------------------------------------------------------
// The Explorer
// ---------------------------------------------------------------------------------------

/// What the Explorer adds up for each group of entries.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum ExploreMeasure {
    /// What the entries add up to, each read as its account reads: income, debts and equity
    /// positive as they grow, like assets and spending.
    #[default]
    Total,
    /// What went into the accounts: their debits.
    MoneyIn,
    /// What went out of them: their credits.
    MoneyOut,
    /// How many transactions there are.
    Transactions,
    /// The total over the number of transactions.
    Average,
}

/// Entries grouped and added up. Each entry is one account's part of a transaction, as that
/// account's register shows it.
#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ExploreQuery {
    /// What each row is, outermost first: one or two of `account` (each account itself),
    /// `account:1`, `account:2` and `account:3` (accounts counted at that level of the
    /// tree), `other` (the other account), `description`, `year`, `quarter`, `month`, `state`,
    /// `document` (whether one is linked) and `contact` (whom the transaction is with).
    pub rows: Vec<String>,
    /// What each column is, one of the same. Leave out for a single column.
    #[serde(default)]
    #[ts(optional)]
    pub columns: Option<String>,
    #[serde(default)]
    pub measure: ExploreMeasure,
    /// The accounts explored, each with every account below it, by id or by path. Leave empty
    /// for every account.
    #[serde(default)]
    pub accounts: Vec<String>,
    /// Dates by name. Leave out, with `from` and `to`, for this financial year.
    #[serde(default)]
    #[ts(optional)]
    pub preset: Option<DatePreset>,
    /// Dates given outright, as YYYY-MM-DD, in place of a preset.
    #[serde(default)]
    #[ts(optional)]
    pub from: Option<String>,
    #[serde(default)]
    #[ts(optional)]
    pub to: Option<String>,
    /// In the register's filter language, applied to each entry as its account's register
    /// would apply it.
    #[serde(default)]
    pub filter: String,
    /// The currency the figures are in, by code. Leave out for the book's. An entry in another
    /// commodity is converted into it on its own date, as a report converts it.
    #[serde(default)]
    #[ts(optional)]
    pub currency: Option<String>,
    /// Whether each entry stays in its own currency: then only those in `currency` are counted,
    /// and the rest left out. A security's shares are always counted this way.
    #[serde(default)]
    pub own: bool,
    /// Today, as YYYY-MM-DD. Leave out for today by the computer's clock.
    #[serde(default)]
    #[ts(optional)]
    pub today: Option<String>,
}

/// Entries grouped and added up.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ExploreView {
    pub from: String,
    pub to: String,
    pub today: String,
    /// The month and day the financial year starts on, as MM-DD.
    pub year_start: String,
    /// What each row is, as understood.
    pub rows: Vec<String>,
    pub columns: Option<String>,
    pub measure: ExploreMeasure,
    /// The accounts explored, each with the accounts below it; empty for every account.
    pub accounts: Vec<AccountRef>,
    pub currency: CommodityView,
    /// Whether each entry stayed in its own currency, only those in `currency` counted;
    /// otherwise every entry was converted into it.
    pub own: bool,
    /// Every currency the explored accounts hold, the book's first.
    pub currencies: Vec<CommodityView>,
    /// The filter as applied.
    pub filter: String,
    /// The register's filter terms every figure's rows share: the dates, and `closing:no` where
    /// closing entries were left out.
    pub terms: String,
    /// The measure's own term, such as `money:in`; empty for none.
    pub measure_terms: String,
    /// Where a figure's rows are when its row and column name no account: the account
    /// explored, with the accounts below it, if just one was.
    pub register: Option<RegisterDrill>,
    /// The columns, left to right. Where there are any, a total follows them.
    pub heads: Vec<ExploreKey>,
    pub lines: Vec<ExploreLine>,
    /// For each column, then for all of them.
    pub totals: Vec<Option<String>>,
    pub notes: ExploreNotes,
}

/// One row of an exploration.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ExploreLine {
    /// One for each of the rows' dimensions.
    pub keys: Vec<ExploreKey>,
    /// One for each column, then the row's total where there are columns; `null` where it has
    /// nothing.
    pub figures: Vec<Option<String>>,
}

/// What a row or a column groups: an account, a month, a description.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ExploreKey {
    pub value: ExploreValue,
    /// The register's filter terms that keep its entries, such as `state:cleared`; empty for
    /// none.
    pub terms: String,
    /// Accounts its entries' transactions must also touch, by id.
    pub with: Vec<String>,
    /// The register its entries are in, where it names one.
    pub register: Option<RegisterDrill>,
    /// Whether its entries can be opened. The rest put together, and entries that touch no
    /// other account, cannot.
    pub opens: bool,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum ExploreValue {
    /// An account, with the accounts below it where it stands for them too.
    Account(ExploreAccount),
    /// The one account other than its own that a transaction touches.
    Other(AccountRef),
    /// Transactions split among two or more other accounts.
    Several,
    /// Transactions that touch no account but the entry's own.
    NoOther,
    Description(ExploreDescription),
    /// A month, quarter or year, cut to the dates explored.
    Period(ExplorePeriod),
    State(ExploreState),
    Document(ExploreDocument),
    /// The customer, supplier or employee transactions are with.
    Contact(ContactLink),
    /// Transactions with no contact.
    NoContact,
    /// The groups past the most shown, put together.
    Rest(Counted),
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ExploreAccount {
    pub account: AccountRef,
    pub subaccounts: bool,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ExploreDescription {
    /// As the first of its transactions has it.
    pub text: String,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ExplorePeriod {
    pub from: String,
    pub to: String,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ExploreState {
    pub state: ReconcileState,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ExploreDocument {
    pub linked: bool,
}

#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ExploreNotes {
    /// How many entries the figures count.
    pub entries: u32,
    /// Entries in other currencies than the figures', which none includes: where each stays in
    /// its own, or for want of a rate to convert by.
    pub left_out: Vec<EntriesLeftOut>,
    /// The commodities converted into the figures' currency, besides it.
    pub converted: Vec<CommodityView>,
    /// How many closing entries fell in the dates and were left out.
    pub closing_left_out: u32,
    /// Filter terms that could not be understood, and were left out.
    pub ignored: Vec<String>,
    /// How many groups of rows, and of columns, were put together as the rest.
    pub rows_together: u32,
    pub columns_together: u32,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct EntriesLeftOut {
    pub commodity: CommodityView,
    pub entries: u32,
    /// The first date that had no rate to convert by, where converting was tried.
    pub on: Option<String>,
}

// ---------------------------------------------------------------------------------------
// Saved reports
// ---------------------------------------------------------------------------------------

/// What a saved report shows.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SavedDefinition {
    /// A statement with its dates, columns, levels and filter.
    Statement(ReportQuery),
    /// An exploration.
    Exploration(ExploreQuery),
    /// An investment report, with its dates, holdings and choices.
    Investment(InvestmentReportQuery),
    /// A business report, with its dates, contact and choices.
    Business(BusinessReportQuery),
}

/// The kind of report saved.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum SavedKind {
    Statement,
    Exploration,
    Investment,
    Business,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SaveReport {
    pub name: String,
    #[serde(default)]
    pub notes: String,
    pub definition: SavedDefinition,
}

/// Changes a saved report. Anything left out stays as it is.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct EditReport {
    pub id: String,
    #[serde(default)]
    #[ts(optional)]
    pub name: Option<String>,
    #[serde(default)]
    #[ts(optional)]
    pub notes: Option<String>,
    /// What it shows now. It must be of the kind it was saved as.
    #[serde(default)]
    #[ts(optional)]
    pub definition: Option<SavedDefinition>,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SavedReportRef {
    pub id: String,
}

/// A saved report, as the list of reports shows it.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SavedReportEntry {
    pub id: String,
    pub name: String,
    pub notes: String,
    pub kind: SavedKind,
    /// For a statement or an investment report, which, such as `balance-sheet` or `portfolio`.
    pub report: Option<String>,
}

/// A saved report and what it shows. A report saved by a later version of Grev, which this
/// one cannot read, is refused with `report.newer_definition`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SavedReportView {
    pub id: String,
    pub name: String,
    pub notes: String,
    pub definition: SavedDefinition,
}

// ---------------------------------------------------------------------------------------
// The reconciliation report
// ---------------------------------------------------------------------------------------

#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ReconciliationReportQuery {
    /// The account, by id or by path. Leave out for the first account in the chart that has
    /// been reconciled.
    #[serde(default)]
    #[ts(optional)]
    pub account: Option<String>,
    /// Which of its reconciliations, by id. Leave out for the latest.
    #[serde(default)]
    #[ts(optional)]
    pub reconciliation: Option<String>,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ReconciliationReportView {
    /// Every account that has been reconciled, in the chart's order.
    pub accounts: Vec<AccountRef>,
    /// The account shown; `null` where none has been reconciled.
    pub account: Option<AccountRef>,
    /// Its reconciliations, latest first.
    pub reconciliations: Vec<ReconciliationChoice>,
    /// The reconciliation shown.
    pub report: Option<ReconciliationReport>,
}

/// A reconciliation to choose.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ReconciliationChoice {
    pub id: String,
    pub statement_date: String,
    /// The statement's closing balance, signed as the account reads.
    pub closing: String,
    /// Whether it no longer adds up.
    pub changed: bool,
}

/// One reconciliation, set out. Every balance and amount is signed as the account reads, as its
/// statement reads it: for a bank account, money in positive and money out negative; for a
/// card, charges positive and payments negative.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ReconciliationReport {
    pub id: String,
    pub statement_date: String,
    /// The reconciled balance before it, and the statement's closing balance.
    pub opening: String,
    pub closing: String,
    /// What the lines it covered added to the balance, and took off it.
    pub added: String,
    pub taken_off: String,
    /// The lines it covered, in the register's order.
    pub covered: Vec<ReconciledLine>,
    /// What was not yet on the statement on its date: lines dated then or before that neither it
    /// nor a reconciliation before it covered.
    pub outstanding: Vec<ReconciledLine>,
    /// From the statement's balance to the book's: what was not yet on the statement, adding to
    /// the balance and taking off it, and what the statement had that the book dates later,
    /// each as it moves the balance.
    pub outstanding_added: String,
    pub outstanding_taken_off: String,
    pub booked_later: String,
    /// The account's balance in the book at the end of the statement's date.
    pub book_balance: String,
    /// The statement's balance and what was outstanding, less the book's balance: nought when
    /// they agree.
    pub difference: String,
    /// A line it covered has since been changed, deleted or taken out of reconciled.
    pub changed: bool,
    pub finished_at: String,
    pub finished_by: String,
    /// The file of the statement it was done against.
    pub statement_file: Option<String>,
    /// The bank's statement, kept as a document.
    pub document: Option<DocumentSummary>,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ReconciledLine {
    pub transaction_id: String,
    pub date: String,
    pub number: Option<String>,
    pub description: String,
    pub memo: String,
    /// As the account reads it.
    pub amount: String,
    /// For a line not yet on the statement: the date of the later statement that covered it,
    /// if one has.
    pub reconciled_on: Option<String>,
}

// ---------------------------------------------------------------------------------------
// Reports as files
// ---------------------------------------------------------------------------------------

/// A report as a file shows it: its words as the reader reads them, put together by whoever
/// asks from what they show, and its figures as the book keeps them, for spreadsheets.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PrintedReport {
    /// What it is, such as "Balance sheet".
    pub title: String,
    /// Lines under the title: the dates, the currency, the filter.
    pub lines: Vec<String>,
    pub columns: Vec<PrintedColumn>,
    pub rows: Vec<PrintedRow>,
    /// What the reader should know about the figures, a sentence each.
    pub notes: Vec<String>,
    /// Said at the foot of each page of a PDF, where `{page}` and `{pages}` become the page's
    /// number and how many there are.
    pub footer: String,
    pub paper: Paper,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PrintedColumn {
    pub head: String,
    /// A head over this column and those after it that share it, such as a budget's period
    /// over what was planned, what happened and what is left.
    pub group: Option<String>,
    pub kind: PrintedColumnKind,
}

/// Text reads from the left; figures line up on the right, and a spreadsheet keeps them as
/// numbers.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum PrintedColumnKind {
    Text,
    Figure,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PrintedRow {
    pub style: PrintedRowStyle,
    /// How far down the tree of accounts it is, 0 at the top.
    pub depth: u32,
    /// For a row that is one account, its full path.
    pub account: Option<String>,
    /// One for each column.
    pub cells: Vec<PrintedCell>,
}

/// How a row stands out, as the screen shows it: a section's name, an account with others
/// below it, a line of its own such as opening cash, a total, or a check that must be nought.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum PrintedRowStyle {
    Plain,
    Section,
    Group,
    Line,
    Total,
    Check,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PrintedCell {
    /// As the reader reads it, such as "(1,234.56)", "14 Nov 2026" or "Balances".
    pub text: String,
    /// Shown in the negative colour, as the screen shows it.
    #[serde(default)]
    pub negative: bool,
    /// A figure as the book keeps it, for a spreadsheet to hold as a number.
    pub amount: Option<PrintedAmount>,
    /// A day as YYYY-MM-DD, for a spreadsheet to hold as a date.
    pub date: Option<String>,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PrintedAmount {
    /// Decimal text, such as "-1234.56".
    pub value: String,
    /// How many decimal places its commodity has.
    pub places: u8,
    /// The commodity's code, where it is not the report's own.
    pub unit: Option<String>,
}

/// The paper a PDF is set on: A4, or US Letter where the reader's country uses it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum Paper {
    A4,
    UsLetter,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum FileFormat {
    Csv,
    Xlsx,
    Pdf,
}

impl FileFormat {
    pub fn media_type(self) -> &'static str {
        match self {
            FileFormat::Csv => "text/csv",
            FileFormat::Xlsx => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
            FileFormat::Pdf => "application/pdf",
        }
    }

    /// The end of a file's name, without the dot.
    pub fn extension(self) -> &'static str {
        match self {
            FileFormat::Csv => "csv",
            FileFormat::Xlsx => "xlsx",
            FileFormat::Pdf => "pdf",
        }
    }
}

/// A report made into a file.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ReportFileQuery {
    pub format: FileFormat,
    pub report: PrintedReport,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ReportFileView {
    pub media_type: String,
    /// The file's bytes, as base64.
    pub content: String,
}

// ---------------------------------------------------------------------------------------
// The Overview
// ---------------------------------------------------------------------------------------

#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct OverviewQuery {
    /// Today, as YYYY-MM-DD. Leave out for today by the computer's clock.
    #[serde(default)]
    #[ts(optional)]
    pub today: Option<String>,
}

/// The book at a glance, in its own currency: where it stands, how it got there over the
/// last year, this month's spending by category, and what needs attention. Months are
/// calendar months, this one so far; closing entries are left out of income and spending,
/// as the statements leave them out.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct OverviewView {
    pub today: String,
    pub currency: CommodityView,
    /// Net worth today: what the accounts that hold money own, less what they owe.
    pub net_worth: String,
    /// Net worth on the day before the financial year began.
    pub net_worth_before: String,
    /// The day the financial year began.
    pub year_began: String,
    /// This month so far, and last month whole.
    pub this_month: OverviewMonth,
    pub last_month: OverviewMonth,
    /// What a budget covering today plans for this period's spending, and what is left.
    pub budget: Option<OverviewBudget>,
    /// Net worth at the end of each of the last twelve months, the last on today.
    pub net_worth_by_month: Vec<OverviewPoint>,
    /// Income and spending in each of those months, oldest first, this one so far.
    pub months: Vec<OverviewMonth>,
    /// What was spent in each category this month so far, largest first. A category is an
    /// account one level below the top of the spending accounts, with every account below
    /// it. Only categories with spending are listed.
    pub categories: Vec<OverviewCategory>,
    pub attention: OverviewAttention,
    /// What the holdings are worth, where the book holds securities.
    pub investments: Option<OverviewInvestments>,
    /// What the business is owed and owes, where the book has business.
    pub business: Option<OverviewBusiness>,
    /// Accounts in other currencies, left out of every figure here until prices come.
    pub left_out: Vec<LeftOut>,
}

/// What the holdings are worth today, and were the day before the financial year began, in the
/// book's currency.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct OverviewInvestments {
    pub value: String,
    pub value_before: String,
}

/// What the business is owed and owes today, as the Sales and Purchases tabs count it: what is
/// still open on documents issued or entered, credits counted against it, in the book's
/// currency. Documents in another currency are left out here.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct OverviewBusiness {
    /// Owed to the business, and of that what is past due.
    pub owed_to_you: String,
    /// How many more documents are owed to the business in other currencies, which the amounts
    /// leave out.
    pub owed_to_you_other_currencies: u32,
    pub overdue: String,
    /// Owed by the business; of that what is past due, and what falls due within seven days,
    /// not yet overdue.
    pub you_owe: String,
    /// How many more documents the business owes for in other currencies.
    pub you_owe_other_currencies: u32,
    pub you_owe_overdue: String,
    pub due_soon: String,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct OverviewPoint {
    /// The day, as YYYY-MM-DD.
    pub on: String,
    pub figure: String,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct OverviewMonth {
    /// The first day counted, and the last.
    pub from: String,
    pub to: String,
    /// What was earned, and what was spent, each as a person reads it.
    pub income: String,
    pub spending: String,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct OverviewCategory {
    pub account: AccountRef,
    pub figure: String,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct OverviewBudget {
    pub id: String,
    pub name: String,
    /// The budget's period that today falls in.
    pub from: String,
    pub to: String,
    /// What it plans to spend over that period, what has been spent, and what is left.
    pub planned: String,
    pub spent: String,
    pub left: String,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct OverviewAttention {
    /// Lines from bank statements waiting in the inbox.
    pub waiting_lines: u32,
    /// Documents waiting to be reviewed.
    pub documents_to_review: u32,
    /// Dates of schedules that are due and wait to be entered.
    pub due_schedules: u32,
    /// The accounts the budget plans for whose spending this period is over its plan.
    pub over_budget: Vec<OverBudget>,
    /// Things on the Investments screen that need looking at: prices missing or old, and the
    /// like.
    pub investments: u32,
    /// Invoices past due with something still to be paid, in any currency.
    pub overdue_invoices: u32,
    /// Bills with something still to pay that fall due within seven days, or are overdue.
    pub bills_due: u32,
    /// Documents waiting as drafts, as the Sales tab and the Purchases tab each count theirs.
    pub sales_drafts: u32,
    pub purchase_drafts: u32,
    /// Payments and refunds with something not yet set against anything.
    pub unallocated_payments: u32,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct OverBudget {
    pub account: AccountRef,
    pub planned: String,
    pub spent: String,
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

impl From<grev_domain::AccountKind> for AccountKind {
    fn from(kind: grev_domain::AccountKind) -> Self {
        match kind {
            grev_domain::AccountKind::Asset => AccountKind::Asset,
            grev_domain::AccountKind::Liability => AccountKind::Liability,
            grev_domain::AccountKind::Equity => AccountKind::Equity,
            grev_domain::AccountKind::Income => AccountKind::Income,
            grev_domain::AccountKind::Expense => AccountKind::Expense,
        }
    }
}

impl From<AccountKind> for grev_domain::AccountKind {
    fn from(kind: AccountKind) -> Self {
        match kind {
            AccountKind::Asset => grev_domain::AccountKind::Asset,
            AccountKind::Liability => grev_domain::AccountKind::Liability,
            AccountKind::Equity => grev_domain::AccountKind::Equity,
            AccountKind::Income => grev_domain::AccountKind::Income,
            AccountKind::Expense => grev_domain::AccountKind::Expense,
        }
    }
}

impl From<grev_domain::CommodityKind> for CommodityKind {
    fn from(kind: grev_domain::CommodityKind) -> Self {
        match kind {
            grev_domain::CommodityKind::Currency => CommodityKind::Currency,
            grev_domain::CommodityKind::Security => CommodityKind::Security,
            grev_domain::CommodityKind::Other => CommodityKind::Other,
        }
    }
}

impl From<grev_store::ChangeKind> for ChangeKind {
    fn from(kind: grev_store::ChangeKind) -> Self {
        match kind {
            grev_store::ChangeKind::Do => ChangeKind::Do,
            grev_store::ChangeKind::Undo => ChangeKind::Undo,
            grev_store::ChangeKind::Redo => ChangeKind::Redo,
        }
    }
}

impl From<&grev_domain::Commodity> for CommodityView {
    fn from(commodity: &grev_domain::Commodity) -> Self {
        CommodityView {
            id: commodity.id.to_string(),
            kind: commodity.kind.into(),
            code: commodity.code.clone(),
            name: commodity.name.clone(),
            scale: commodity.scale.places(),
        }
    }
}

impl From<&grev_store::ChangeSetRecord> for ChangeSetView {
    fn from(set: &grev_store::ChangeSetRecord) -> Self {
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

impl From<&grev_store::ChangeSetRecord> for Reversible {
    fn from(set: &grev_store::ChangeSetRecord) -> Self {
        Reversible {
            command: set.command.clone(),
            detail: set.detail.clone(),
            asks: crate::app::commands::ASK_BEFORE_UNDO.contains(&set.command.as_str()),
        }
    }
}

impl From<grev_domain::ReconcileState> for ReconcileState {
    fn from(state: grev_domain::ReconcileState) -> Self {
        match state {
            grev_domain::ReconcileState::Unreconciled => ReconcileState::Unreconciled,
            grev_domain::ReconcileState::Cleared => ReconcileState::Cleared,
            grev_domain::ReconcileState::Reconciled => ReconcileState::Reconciled,
        }
    }
}

impl From<grev_store::LineState> for LineState {
    fn from(state: grev_store::LineState) -> Self {
        match state {
            grev_store::LineState::Waiting => LineState::Waiting,
            grev_store::LineState::Entered => LineState::Entered,
            grev_store::LineState::Matched => LineState::Matched,
            grev_store::LineState::Dismissed => LineState::Dismissed,
        }
    }
}

impl From<grev_import::statement::Format> for StatementFormat {
    fn from(format: grev_import::statement::Format) -> Self {
        use grev_import::statement::Format;
        match format {
            Format::Ofx => StatementFormat::Ofx,
            Format::Qif => StatementFormat::Qif,
            Format::Csv => StatementFormat::Csv,
            Format::Camt => StatementFormat::Camt,
            Format::Mt940 => StatementFormat::Mt940,
        }
    }
}

// ---------------------------------------------------------------------------------------
// Securities and prices
// ---------------------------------------------------------------------------------------

/// A security as typed: its symbol, name, where it is listed and how its prices are found.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SecurityInput {
    /// The symbol it is known by, such as `NWT`.
    pub code: String,
    pub name: String,
    /// Where it is listed, such as `NYSE`. Empty for nowhere in particular.
    #[serde(default)]
    pub exchange: String,
    /// How many decimal places a holding of it has: 0 for whole shares, 3 or 4 for a fund's
    /// units. It cannot change once anything is held in it.
    pub places: u8,
    /// An ISIN, a CUSIP or another code it is known by.
    #[serde(default)]
    pub identifier: String,
    /// Its symbol at the price service, such as `NWT.US`. Empty to work it out.
    #[serde(default)]
    pub quote_symbol: String,
    /// The currency the price service quotes it in, as the service's search said, such as
    /// `GBX` for pence. Leave out to keep what it was.
    #[serde(default)]
    #[ts(optional)]
    pub quote_currency: Option<String>,
    /// Whether its prices are fetched, once fetching is turned on.
    #[serde(default)]
    pub fetch: bool,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct EditSecurity {
    pub id: String,
    /// Every detail as it is to be.
    pub security: SecurityInput,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SecurityRef {
    pub id: String,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SetPrice {
    /// What is priced: a security or a currency, by id, by code, or as `EXCHANGE:CODE`.
    pub commodity: String,
    /// The currency it is priced in, by id or code. Leave out for the book's currency.
    #[serde(default)]
    #[ts(optional)]
    pub currency: Option<String>,
    pub date: String,
    /// The price as canonical decimal text, such as `187.45`: what one whole unit is worth.
    pub price: String,
    /// When changing a price: the one it takes the place of, which goes.
    #[serde(default)]
    #[ts(optional)]
    pub replaces: Option<String>,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PriceIds {
    pub ids: Vec<String>,
}

/// A file of prices, as the interface read it from the person's disk, and how to read it.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PriceFileInput {
    pub file_name: String,
    /// The file's bytes, in base64.
    pub content: String,
    /// How to read it. Leave out to have a layout proposed.
    #[serde(default)]
    #[ts(optional)]
    pub layout: Option<PriceLayoutView>,
    /// What every line prices, where the file does not say: a security or currency, by id or
    /// code.
    #[serde(default)]
    #[ts(optional)]
    pub commodity: Option<String>,
    /// What every price is in, where the file does not say: a currency, by id or code. The
    /// book's currency if left out.
    #[serde(default)]
    #[ts(optional)]
    pub currency: Option<String>,
    /// The order the person writes dates in, for a file that leaves it open.
    #[serde(default)]
    #[ts(optional)]
    pub usual_date_order: Option<DateOrder>,
}

/// How to read a file of prices. Columns count from 0.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PriceLayoutView {
    /// A text encoding's label, such as `windows-1252`, or empty to work it out.
    pub encoding: String,
    /// What separates the columns: `,`, `;`, a tab or `|`.
    pub delimiter: String,
    /// Lines before the first row.
    pub skip: u32,
    /// Whether the first row names the columns.
    pub header: bool,
    pub date: Option<u32>,
    pub date_order: DateOrder,
    pub price: Option<u32>,
    pub decimal: DecimalMark,
    /// What each line prices, by symbol or identifier, where the file says.
    pub symbol: Option<u32>,
    /// What each price is in, by currency code, where the file says.
    pub currency: Option<u32>,
}

/// What a file of prices holds, and what importing it would bring in.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PricePreview {
    /// The layout given, or the one proposed.
    pub layout: PriceLayoutView,
    /// Whether the layout says where the dates and prices are. Until it does, nothing is read.
    pub complete: bool,
    /// False when the dates could be read day first or month first, and the order was a guess.
    pub date_order_certain: bool,
    /// The column names from the header row, or nothing when the file has none.
    pub header: Vec<String>,
    /// The first rows, as written.
    pub rows: Vec<Vec<String>>,
    /// How many columns the widest row has.
    pub columns: u32,
    /// The first of the prices it would bring in.
    pub prices: Vec<PricePreviewLine>,
    /// How many prices it would bring in.
    pub count: u32,
    /// Lines that would not come in, and why.
    pub problems: Vec<PriceFileProblem>,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PricePreviewLine {
    /// The line of the file it is on, counting from 1.
    pub line: u32,
    pub date: String,
    pub commodity: CommodityView,
    pub currency: CommodityView,
    pub price: String,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PriceFileProblem {
    /// The line of the file it is on, counting from 1.
    pub line: u32,
    /// Why it would not come in: `prices.line_date`, `prices.line_price`,
    /// `prices.line_commodity`, `prices.line_currency`, `prices.line_same` or
    /// `prices.no_commodity`.
    pub code: String,
    /// What the line has where the trouble is.
    pub text: String,
}

/// Where a price came from.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum PriceSourceView {
    Typed,
    File,
    Ecb,
    Eodhd,
    #[serde(rename = "gnucash")]
    GnuCash,
}

/// What one unit of a commodity was worth in a currency on a date.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PriceView {
    pub id: String,
    pub commodity: CommodityView,
    pub currency: CommodityView,
    pub date: String,
    /// The price as decimal text: exact where it ends within twelve places, rounded to them
    /// otherwise.
    pub price: String,
    /// Whether `price` is exact.
    pub exact: bool,
    pub source: PriceSourceView,
}

/// A security, with what holds it and its latest price.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SecurityView {
    pub commodity: CommodityView,
    pub exchange: String,
    pub identifier: String,
    pub quote_symbol: String,
    pub quote_currency: String,
    pub fetch: bool,
    /// The accounts that hold it.
    pub accounts: Vec<AccountRef>,
    pub latest: Option<PriceView>,
    /// How many prices it has.
    pub prices: u32,
    /// Whether it can be deleted: no account holds it and no price names it.
    pub deletable: bool,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SecuritiesView {
    pub securities: Vec<SecurityView>,
}

/// Every security and currency besides the book's own, each with its latest price.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PriceListView {
    pub base_currency: CommodityView,
    /// Securities first, by code, then currencies.
    pub entries: Vec<PriceListEntry>,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PriceListEntry {
    pub commodity: CommodityView,
    pub exchange: String,
    /// Its latest price, in the book's currency where it has one there, else in any.
    pub latest: Option<PriceView>,
    /// How many prices it has, in every currency.
    pub count: u32,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PriceHistoryQuery {
    /// The security or currency, by id, by code, or as `EXCHANGE:CODE`.
    pub commodity: String,
    /// Only its prices in this currency, by id or code.
    #[serde(default)]
    #[ts(optional)]
    pub currency: Option<String>,
    #[serde(default)]
    #[ts(optional)]
    pub from: Option<String>,
    #[serde(default)]
    #[ts(optional)]
    pub to: Option<String>,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PriceHistoryView {
    pub commodity: CommodityView,
    pub exchange: String,
    /// Newest first. On a day with prices from several sources, the one taken comes first.
    pub prices: Vec<PriceView>,
    /// The currencies it has prices in.
    pub currencies: Vec<CommodityView>,
}

// ---------------------------------------------------------------------------------------
// Trades, lots and holdings
// ---------------------------------------------------------------------------------------

/// What kind of event a trade is.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum TradeKind {
    /// Shares bought for money.
    Buy,
    /// Shares sold for money.
    Sell,
    /// A dividend paid in money.
    Dividend,
    /// A dividend paid in new shares.
    Reinvest,
    /// Money paid back out of what the shares cost.
    ReturnOfCapital,
    /// Shares held before the book began, with what they cost and when they were bought.
    Opening,
    /// Shares moved from one account to another, with their lots.
    Move,
    /// A split or a reverse split, by a ratio of new shares for old.
    Split,
    /// Old shares exchanged for new shares of another security, and perhaps money.
    Merger,
    /// New shares of another security received while the old are kept.
    SpinOff,
}

/// A trade as typed. Amounts are canonical decimal text: shares in the security's places,
/// money in the currency's.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct TradeInput {
    pub kind: TradeKind,
    pub date: String,
    /// The account holding the security, by id or path.
    pub account: String,
    /// How many shares, for every kind but a dividend and a return of capital.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub shares: Option<String>,
    /// The price of one share. Give this or `total`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub price: Option<String>,
    /// The money the shares cost or brought before fees; a dividend's amount before tax; the
    /// capital returned; what shares held before the book began cost.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub total: Option<String>,
    /// Fees and commission: added to a purchase's cost, taken from a sale's proceeds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub fees: Option<String>,
    /// The account the money comes from or goes to, by id or path; for an opening position, the
    /// equity account it is set against.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub cash: Option<String>,
    /// For a dividend, paid out or reinvested: the income account.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub income: Option<String>,
    /// For a dividend: tax withheld from it, and the account it goes to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub withheld: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub withheld_account: Option<String>,
    /// For a move: the account the shares go to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub to_account: Option<String>,
    /// For an opening position: when the shares were bought, where that was before the trade's
    /// date. Their lot keeps it, for how long they have been held.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub acquired: Option<String>,
    /// For a split: how many new shares for how many old, as whole numbers: 2 for 1, or 1 for 5
    /// in a reverse split.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub ratio_new: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub ratio_old: Option<String>,
    /// For a spin-off: the percentage of what the shares cost that passes to the new shares.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub cost_share: Option<String>,
    /// For a sale from an account that chooses its lots: how many shares from which lots.
    #[serde(default)]
    pub lots: Vec<LotChoiceInput>,
    /// The transaction's description. Left out, one is made from the trade.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub memo: Option<String>,
}

/// Says what a transaction typed or brought in is.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct MarkTrade {
    /// The transaction.
    pub id: String,
    pub kind: MarkKind,
    /// For a split: new shares for old. Left out, the shares before and after give it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub ratio_new: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub ratio_old: Option<String>,
    /// For a spin-off: the percentage of the cost that passes. Left out, the value that left
    /// the old shares' account is what passes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub cost_share: Option<String>,
}

/// What a transaction can be marked as.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum MarkKind {
    Split,
    Merger,
    SpinOff,
    Move,
    /// Nothing in particular: read by its shape.
    None,
}

/// How long shares were held when they were sold, under the United States' rules.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum Term {
    /// A year or less.
    Short,
    /// More than a year.
    Long,
}

/// A sale at a loss with the same security bought within thirty days before or after it: a
/// possible wash sale, listed but not adjusted.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct WashView {
    /// How many of the shares sold the purchases replace.
    pub replaced: String,
    /// The part of the loss that may not be allowed.
    pub disallowed: String,
    pub replacements: Vec<WashReplacementView>,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct WashReplacementView {
    pub account: AccountRef,
    /// The lot, by the split that bought it.
    pub lot: String,
    pub acquired: String,
    pub shares: String,
}

// ---------------------------------------------------------------------------------------
// The Investments screen and a security's page
// ---------------------------------------------------------------------------------------

/// The holdings on a day.
#[derive(Clone, PartialEq, Eq, Hash, Debug, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct InvestmentsQuery {
    /// The day, as YYYY-MM-DD. Left out, today.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub as_of: Option<String>,
    /// Whether holdings sold in full are listed too.
    #[serde(default)]
    pub show_sold: bool,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct InvestmentsView {
    pub as_of: String,
    /// The currency the totals and tiles are in: the book's.
    pub currency: CommodityView,
    /// The first day of the financial year the day falls in.
    pub year_began: String,
    pub tiles: InvestmentTiles,
    /// The holdings, by the account they are under, such as a brokerage, in the chart's order.
    pub groups: Vec<InvestmentGroup>,
    pub total: InvestmentTotal,
    /// What needs looking at.
    pub attention: Vec<InvestmentAttention>,
    /// Holdings valued in another currency than the book's, left out of the totals until
    /// totals in one currency arrive.
    pub left_out: Vec<LeftOut>,
}

/// The Investments screen's headline figures, in the book's currency.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct InvestmentTiles {
    /// What the holdings and the cash beside them are worth on the day, and were worth at the
    /// end of the day before the financial year began.
    pub value: String,
    pub value_before: String,
    /// What the shares held cost.
    pub cost: String,
    /// Value less cost, of the shares held.
    pub unrealized: String,
    /// Gains taken this financial year, as the lots work them out.
    pub realized: String,
    /// Dividends and other income the holdings paid this financial year, reinvested or not.
    pub income: String,
    /// This financial year's return, time-weighted and money-weighted (the person's own), as
    /// decimal percentages to one place; `null` where it cannot be worked out.
    pub time_weighted: Option<String>,
    pub money_weighted: Option<String>,
}

/// The holdings under one account, such as a brokerage.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct InvestmentGroup {
    /// The account they are under; `null` for holdings at the top of the chart.
    pub account: Option<AccountRef>,
    /// What that account holds itself, in the book's currency: a brokerage's cash. `null` where
    /// it holds none.
    pub cash: Option<String>,
    pub rows: Vec<InvestmentRow>,
    /// The group's value, its cash included, cost and gain, in the book's currency; `null`
    /// where nothing in it is valued in that currency.
    pub value: Option<String>,
    pub cost: Option<String>,
    pub gain: Option<String>,
}

/// One account's holding of a security.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct InvestmentRow {
    pub account: AccountRef,
    pub security: CommodityView,
    pub shares: String,
    /// The latest price on or before the day.
    pub price: Option<PriceView>,
    /// Said beside the price: there is none, or none for more than five working days.
    pub price_status: Option<PriceStatus>,
    /// The currency its value is in: its price's.
    pub currency: Option<CommodityView>,
    pub value: Option<String>,
    /// What the shares held cost, where that is in the value's currency.
    pub cost: Option<String>,
    pub gain: Option<String>,
    /// Gain over cost, as a decimal percentage to one place.
    pub gain_percent: Option<String>,
    /// Its value's part of the whole, as a decimal percentage to one place; `null` where it is
    /// left out of the totals.
    pub share: Option<String>,
}

/// What is wrong with a holding's price.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum PriceStatus {
    /// There is no price on or before the day.
    Missing,
    /// The latest is more than five working days before the day.
    Old,
}

/// What every holding comes to, in the book's currency.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct InvestmentTotal {
    pub value: String,
    pub cost: String,
    pub gain: String,
    /// Gain over cost, as a decimal percentage to one place.
    pub gain_percent: Option<String>,
}

/// Something on the Investments screen that needs looking at.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct InvestmentAttention {
    /// `price.missing`, `price.old`, `lots.short`, `tax.wash_sale` or `gains.differ`.
    pub code: String,
    pub security: Option<CommodityView>,
    pub account: Option<AccountRef>,
    /// The day it concerns: the latest price's, or the sale's.
    pub date: Option<String>,
    /// For `tax.wash_sale`: how many sales this financial year may be wash sales.
    pub count: u32,
    /// For `gains.differ`: the gain GnuCash posted, and the one the lots give, in `currency`.
    pub posted: Option<String>,
    pub worked: Option<String>,
    pub currency: Option<CommodityView>,
    /// The transaction it concerns: the sale.
    pub transaction: Option<String>,
}

/// One security's page, by the security.
#[derive(Clone, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SecurityPageQuery {
    /// The security, by id, symbol, or EXCHANGE:SYMBOL.
    pub security: String,
    /// The day, as YYYY-MM-DD. Left out, today.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub as_of: Option<String>,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SecurityPageView {
    pub security: SecurityView,
    pub as_of: String,
    /// The currency its figures are in: its prices', else what it cost, else the book's.
    pub currency: CommodityView,
    /// Its shares held in every account, and what they are worth and cost.
    pub shares: String,
    pub price: Option<PriceView>,
    pub value: Option<String>,
    pub cost: Option<String>,
    pub unrealized: Option<String>,
    /// Every gain taken, as the lots work them out.
    pub realized: String,
    /// Every dividend and other income it paid.
    pub income: String,
    /// Its returns over each period its holdings span.
    pub returns: Vec<PeriodReturn>,
    /// Its prices in `currency`, oldest first: one a day, the strongest source's.
    pub prices: Vec<PricePoint>,
    /// The lots held, oldest first.
    pub lots: Vec<SecurityLot>,
    /// Every part of every sale, as the lots give them.
    pub sales: Vec<SaleView>,
    /// Its newest trades and income, newest first.
    pub trades: Vec<SecurityTrade>,
    /// How many there are in all.
    pub trade_count: u32,
    /// The accounts that hold it, each with how it works out cost.
    pub accounts: Vec<AccountInvestingView>,
}

/// A price on a day.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PricePoint {
    pub date: String,
    /// As decimal text, rounded to twelve places where it does not end within them.
    pub price: String,
}

/// A lot still held, at the day's price.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SecurityLot {
    /// The lot, by the split that bought it.
    pub lot: String,
    pub account: AccountRef,
    pub acquired: String,
    /// What is left of it, and what that cost.
    pub shares: String,
    pub cost: String,
    pub currency: CommodityView,
    /// What one share of it cost, as decimal text rounded to four places.
    pub cost_per_share: Option<String>,
    /// Its shares at the day's price, where that is in its cost's currency, and the gain.
    pub value: Option<String>,
    pub gain: Option<String>,
    /// Under the United States' rules: how long it has been held.
    pub term: Option<Term>,
}

/// A transaction that moved a security's shares or paid its income.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SecurityTrade {
    pub transaction: String,
    pub date: String,
    pub account: AccountRef,
    /// What it was entered or marked as.
    pub kind: Option<TradeKind>,
    pub description: String,
    /// The shares it moved in or out.
    pub shares: String,
    /// What those shares were worth, debits positive, in `currency`: the transaction's.
    pub value: String,
    /// Income it brought, such as a dividend's.
    pub income: Option<String>,
    pub currency: CommodityView,
}

/// A span of time a return is given for.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum ReturnPeriod {
    /// This financial year so far.
    Year,
    OneYear,
    ThreeYears,
    FiveYears,
    TenYears,
    /// Since the holdings began.
    All,
}

/// The returns over one period.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PeriodReturn {
    pub period: ReturnPeriod,
    /// The first day counted, and the last.
    pub from: String,
    pub to: String,
    /// Time-weighted and money-weighted, over the whole period and, for one longer than a
    /// year, per year, as decimal percentages to one place.
    pub time_weighted: Option<String>,
    pub time_weighted_per_year: Option<String>,
    pub money_weighted: Option<String>,
    pub money_weighted_per_year: Option<String>,
    /// What the holdings were worth at the end of the day before and of the last day, and the
    /// money that came in and went out between.
    pub start_value: String,
    pub end_value: String,
    pub money_in: String,
    pub money_out: String,
}

/// Whose returns: one account, one security, or every holding in the book's currency.
#[derive(Clone, PartialEq, Eq, Hash, Debug, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PerformanceQuery {
    /// One account, by id or path.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub account: Option<String>,
    /// One security, by id or symbol, in every account that holds it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub security: Option<String>,
    /// The day, as YYYY-MM-DD. Left out, today.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub as_of: Option<String>,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PerformanceView {
    pub as_of: String,
    pub currency: CommodityView,
    pub periods: Vec<PeriodReturn>,
    /// Holdings in another currency, left out of every holding's returns.
    pub left_out: Vec<LeftOut>,
}

// ---------------------------------------------------------------------------------------
// Investment reports
// ---------------------------------------------------------------------------------------

/// Which investment report.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
pub enum InvestmentReportKind {
    /// What is held on a day, by account and security, and what it made over the dates.
    #[default]
    Portfolio,
    /// Each lot: what it cost, what of it was sold and for how much, and what is left.
    Lots,
    /// The gains taken in a tax year, short and long term, in the columns of the United States'
    /// Form 8949.
    RealizedGains,
    /// A security's or a currency's prices over the dates, with the trades made at them.
    PriceHistory,
    /// One holding's shares and what they cost, trade by trade.
    CostBasis,
    /// Returns over every period and every year.
    Performance,
}

impl InvestmentReportKind {
    pub const ALL: [InvestmentReportKind; 6] = [
        InvestmentReportKind::Portfolio,
        InvestmentReportKind::Lots,
        InvestmentReportKind::RealizedGains,
        InvestmentReportKind::PriceHistory,
        InvestmentReportKind::CostBasis,
        InvestmentReportKind::Performance,
    ];

    /// Its code, as an address and the command line write it.
    pub const fn code(self) -> &'static str {
        match self {
            InvestmentReportKind::Portfolio => "portfolio",
            InvestmentReportKind::Lots => "lots",
            InvestmentReportKind::RealizedGains => "realized-gains",
            InvestmentReportKind::PriceHistory => "price-history",
            InvestmentReportKind::CostBasis => "cost-basis",
            InvestmentReportKind::Performance => "performance",
        }
    }

    pub fn from_code(code: &str) -> Option<InvestmentReportKind> {
        Self::ALL
            .into_iter()
            .find(|kind| kind.code() == code.trim())
    }
}

/// An investment report, as asked for. What a report does not use is left aside.
#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct InvestmentReportQuery {
    pub report: InvestmentReportKind,
    /// Dates by name, as a statement's. The portfolio's dates are those its gains, income and
    /// returns cover, and what is held is as of the last; the lots and the performance are as
    /// of the last day; the price history and the cost basis history cover the dates. Left out
    /// with `from` and `to`: this financial year, today, or for the cost basis history,
    /// everything up to today.
    #[serde(default)]
    #[ts(optional)]
    pub preset: Option<DatePreset>,
    /// Dates given outright, as YYYY-MM-DD, in place of a preset.
    #[serde(default)]
    #[ts(optional)]
    pub from: Option<String>,
    #[serde(default)]
    #[ts(optional)]
    pub to: Option<String>,
    /// For the realized gains: the tax year, by the year it begins in, as the book's financial
    /// year starts. Left out, the year today falls in.
    #[serde(default)]
    #[ts(optional)]
    pub year: Option<i32>,
    /// One account, by id or path: one holding, or an account above some, such as a brokerage,
    /// for the holdings below it. For the cost basis history, the holding.
    #[serde(default)]
    #[ts(optional)]
    pub account: Option<String>,
    /// One security, by id, symbol or EXCHANGE:SYMBOL, in every account that holds it. For the
    /// price history, a security or a currency.
    #[serde(default)]
    #[ts(optional)]
    pub security: Option<String>,
    /// For the price history: the currency its prices are in, by code. Left out, the book's
    /// where it has prices in it.
    #[serde(default)]
    #[ts(optional)]
    pub currency: Option<String>,
    /// Whether holdings sold in full, and lots used up, are shown too.
    #[serde(default)]
    pub sold: bool,
    /// For the realized gains: whether accounts outside tax, such as an IRA, are counted too.
    #[serde(default)]
    pub untaxed: bool,
    /// Today, as YYYY-MM-DD. Leave out for today by the computer's clock.
    #[serde(default)]
    #[ts(optional)]
    pub today: Option<String>,
}

/// An investment report, worked out.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct InvestmentReportView {
    pub report: InvestmentReportKind,
    /// The dates it covers: from, left out where it is as of one day, and to.
    pub from: Option<String>,
    pub to: String,
    pub today: String,
    /// The month and day the financial year starts on, as MM-DD.
    pub year_start: String,
    /// The currency its money is in: the book's, or a security's own where it is about one.
    pub currency: CommodityView,
    /// What can be chosen: every account holding a security, in the chart's order, the
    /// accounts above them, and every security and currency with prices, by code.
    pub accounts: Vec<AccountRef>,
    pub securities: Vec<CommodityView>,
    /// The account and the security it is about, where one was asked for or is needed.
    pub account: Option<AccountRef>,
    pub security: Option<CommodityView>,
    /// For the realized gains: the tax year, by the year it begins in.
    pub year: Option<i32>,
    pub sold: bool,
    pub untaxed: bool,
    /// Whether the book follows the United States' rules, which give each sale a term and list
    /// possible wash sales.
    pub us: bool,
    pub body: InvestmentReportBody,
    /// Holdings left out of its totals, for want of a rate into its currency.
    pub left_out: Vec<LeftOut>,
    /// What the lots could not follow exactly, among what it shows.
    pub problems: Vec<LotProblemView>,
}

/// What an investment report shows.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum InvestmentReportBody {
    Portfolio(PortfolioReport),
    Lots(LotsReport),
    RealizedGains(GainsReport),
    PriceHistory(PriceHistoryReport),
    CostBasis(CostBasisReport),
    Performance(PerformanceReport),
    /// Nothing to show: the book holds no security, or the report needs one it has not.
    Empty,
}

/// Every holding on the last day, by the account it is under, with what it made over the dates.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PortfolioReport {
    pub groups: Vec<PortfolioGroup>,
    pub total: PortfolioFigures,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PortfolioGroup {
    /// The account they are under, such as a brokerage; `null` for those at the top of the chart.
    pub account: Option<AccountRef>,
    /// What that account holds itself on the last day, in the report's currency: a brokerage's
    /// cash. Its value counts in the group's.
    pub cash: Option<String>,
    pub rows: Vec<PortfolioRow>,
    pub total: PortfolioFigures,
}

/// One account's holding of a security.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PortfolioRow {
    pub account: AccountRef,
    pub security: CommodityView,
    pub exchange: String,
    /// Held on the last day.
    pub shares: String,
    /// The latest price on or before it, and what is wrong with it, if anything.
    pub price: Option<PriceView>,
    pub price_status: Option<PriceStatus>,
    /// The currency its figures are in: the report's, or, where it has no rate into that, its
    /// price's.
    pub currency: Option<CommodityView>,
    /// Whether it is left out of the totals, for want of a rate.
    pub left_out: bool,
    pub figures: PortfolioFigures,
}

/// Money in the currency given beside it, and returns as decimal percentages to one place;
/// `null` where there is nothing to say.
#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PortfolioFigures {
    /// On the last day: what the shares are worth and cost, and the difference.
    pub value: Option<String>,
    pub cost: Option<String>,
    pub unrealized: Option<String>,
    /// Over the dates: the gains taken, the income paid, the fees on trades, and the money that
    /// came in and went out.
    pub realized: Option<String>,
    pub income: Option<String>,
    pub fees: Option<String>,
    pub money_in: Option<String>,
    pub money_out: Option<String>,
    /// What they made over the dates: worth at the end, less worth at the start, less the money
    /// that came in, plus the money that went out.
    pub total_return: Option<String>,
    pub time_weighted: Option<String>,
    pub money_weighted: Option<String>,
}

/// Every lot of the holdings asked for, on the last day, with its sales beneath it.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct LotsReport {
    pub holdings: Vec<LotsHolding>,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct LotsHolding {
    pub account: AccountRef,
    pub security: CommodityView,
    pub method: CostBasis,
    /// The price on the last day that its lots' shares left are worth.
    pub price: Option<PriceView>,
    pub lots: Vec<LotEntry>,
    /// Parts of sales that came from no lot: shares sold beyond what was held, and capital
    /// returned beyond what the shares had cost.
    pub unlotted: Vec<LotSale>,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct LotEntry {
    /// The lot, by the split that bought it.
    pub lot: String,
    pub acquired: String,
    /// The day it came into this account, where that was after it was acquired: a move, or a
    /// position held from before the book began.
    pub came_in: Option<String>,
    pub currency: CommodityView,
    /// Acquired: the shares, what they cost, and what one cost, to four places.
    pub shares: String,
    pub cost: String,
    pub cost_per_share: Option<String>,
    /// Its sales, oldest first, and what they come to: the shares, what they brought, where it
    /// is all in one currency, what they had cost, and the gain.
    pub sales: Vec<LotSale>,
    pub sold: String,
    pub proceeds: Option<String>,
    pub sold_cost: String,
    pub gain: Option<String>,
    /// Left on the last day: the shares, what they cost, what they are worth at the day's
    /// price, where that is in the lot's currency, the gain not yet taken, and, under the
    /// United States' rules, the term they have been held for.
    pub left: String,
    pub left_cost: String,
    pub value: Option<String>,
    pub unrealized: Option<String>,
    pub term: Option<Term>,
    /// The day its last share went.
    pub closed: Option<String>,
}

/// What one sale took from one lot.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct LotSale {
    pub transaction: String,
    pub date: String,
    pub shares: String,
    pub proceeds: String,
    pub currency: CommodityView,
    pub cost: String,
    pub cost_currency: CommodityView,
    pub gain: Option<String>,
    pub term: Option<Term>,
    pub wash: Option<WashView>,
    /// What the lots say of the sale, as codes: `lots.choice_unmet`, `lots.currencies` or
    /// `lots.gains_unshared`.
    pub warnings: Vec<String>,
}

/// The gains taken in a tax year, in the book's currency, as Form 8949 sets them out.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct GainsReport {
    /// Part I: held a year or less.
    pub short: GainsPart,
    /// Part II: held more than a year.
    pub long: GainsPart,
    /// Parts of sales not listed: shares sold beyond what was held, which have no date acquired,
    /// and sales with no rate into the book's currency.
    pub unlisted: u32,
    /// The accounts left out as outside tax, where they were.
    pub untaxed_accounts: Vec<AccountRef>,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct GainsPart {
    pub rows: Vec<GainsRow>,
    pub proceeds: String,
    pub cost: String,
    pub gain: String,
    /// What possible wash sales may disallow, listed and not taken from the gain.
    pub disallowed: String,
}

/// One part of one sale: a line of Form 8949.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct GainsRow {
    pub transaction: String,
    pub account: AccountRef,
    pub security: CommodityView,
    pub shares: String,
    pub acquired: String,
    pub sold: String,
    pub proceeds: String,
    pub cost: String,
    /// `W` where a purchase within thirty days may make the loss a wash sale, with the part of
    /// the loss that may be disallowed. The gain is not adjusted.
    pub code: Option<String>,
    pub disallowed: Option<String>,
    pub gain: String,
}

/// A security's or a currency's prices over the dates.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PriceHistoryReport {
    pub commodity: CommodityView,
    pub exchange: String,
    /// The currency the prices are in, and every currency it has prices in.
    pub currency: CommodityView,
    pub currencies: Vec<CommodityView>,
    /// One a day, the strongest source's, oldest first.
    pub prices: Vec<PriceDay>,
    /// The first and the last, the lowest and the highest, and the change from the first to the
    /// last as a decimal percentage to one place.
    pub first: Option<PriceDay>,
    pub last: Option<PriceDay>,
    pub low: Option<PriceDay>,
    pub high: Option<PriceDay>,
    pub change: Option<String>,
    /// The trades made in it over the dates, oldest first, each with what a share cost or
    /// brought.
    pub trades: Vec<PricedTrade>,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PriceDay {
    pub date: String,
    /// As decimal text, rounded to twelve places where it does not end within them.
    pub price: String,
    pub exact: bool,
    pub source: PriceSourceView,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PricedTrade {
    pub transaction: String,
    pub date: String,
    pub account: AccountRef,
    pub kind: Option<TradeKind>,
    pub description: String,
    /// The shares it moved: in positive, out negative.
    pub shares: String,
    /// What one share cost or brought, in `currency`: the trade's.
    pub price: Option<String>,
    pub currency: CommodityView,
}

/// One holding's shares and what they cost, trade by trade, as a weighted-average ledger sets
/// them out.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct CostBasisReport {
    /// The currency its cost is counted in.
    pub currency: CommodityView,
    /// What was held at the end of the day before the first date, where the dates begin after
    /// the holding did.
    pub opening: Option<CostOpening>,
    pub steps: Vec<CostStep>,
    /// Over the dates: the shares in and out, the cost added and removed, and what sales brought
    /// and gained.
    pub shares_in: String,
    pub shares_out: String,
    pub cost_added: String,
    pub cost_removed: String,
    pub proceeds: String,
    pub gain: String,
    /// Whether some of its lots cost another currency, left out of these figures.
    pub other_currencies: bool,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct CostOpening {
    pub date: String,
    pub held: String,
    pub cost: String,
    pub cost_per_share: Option<String>,
}

/// What one transaction did to the holding.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct CostStep {
    pub transaction: String,
    pub date: String,
    pub account: AccountRef,
    pub kind: Option<TradeKind>,
    pub description: String,
    pub shares_in: Option<String>,
    pub shares_out: Option<String>,
    /// Held after it.
    pub held: String,
    pub cost_added: Option<String>,
    pub cost_removed: Option<String>,
    /// What the shares held after it cost, and what one cost, to four places.
    pub cost: String,
    pub cost_per_share: Option<String>,
    /// For a sale: what it brought, and the gain.
    pub proceeds: Option<String>,
    pub gain: Option<String>,
}

/// Returns over every period, and year by year.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PerformanceReport {
    pub periods: Vec<PerformanceLine>,
    /// Each financial year the holdings span, newest first, the first and the last cut to the
    /// days held and to the last day.
    pub years: Vec<PerformanceLine>,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PerformanceLine {
    /// For a period, which; `null` for a year.
    pub period: Option<ReturnPeriod>,
    pub from: String,
    pub to: String,
    /// What the holdings were worth at the end of the day before and of the last day, the
    /// money that came in and went out between, the income they paid, the gains taken, and
    /// what they made: the end less the start, less money in, plus money out.
    pub start_value: String,
    pub end_value: String,
    pub money_in: String,
    pub money_out: String,
    pub income: String,
    pub realized: String,
    pub total_return: String,
    pub time_weighted: Option<String>,
    pub time_weighted_per_year: Option<String>,
    pub money_weighted: Option<String>,
    pub money_weighted_per_year: Option<String>,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct LotChoiceInput {
    /// The lot, by the split that bought it.
    pub lot: String,
    pub shares: String,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct EditTrade {
    /// The trade's transaction.
    pub id: String,
    pub trade: TradeInput,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct TradePreviewQuery {
    pub trade: TradeInput,
    /// When changing a trade, its transaction: it is left out of the lots the preview works
    /// from.
    #[serde(default)]
    #[ts(optional)]
    pub editing: Option<String>,
}

/// What a trade would be, as a transaction, and what it would take from which lots.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct TradePreviewView {
    pub description: String,
    pub currency: CommodityView,
    pub security: CommodityView,
    /// The transaction's splits.
    pub splits: Vec<TradeSplitView>,
    /// For a sale, or a split or merger paying cash: each lot it takes shares from, with what
    /// they cost and brought.
    pub parts: Vec<TradePartView>,
    /// For a move, a merger or a spin-off: each lot as it arrives in the other account, keeping
    /// the date it was bought and carrying its cost.
    pub carried: Vec<TradePartView>,
    /// The security those lots are of: the same for a move, the new one for a merger or a
    /// spin-off.
    pub into: Option<CommodityView>,
    /// For a sale: what it brings after fees, what the shares cost, and the difference.
    pub proceeds: Option<String>,
    pub cost: Option<String>,
    pub gain: Option<String>,
    /// The account's shares before and after.
    pub held_before: String,
    pub held_after: String,
    /// How the account works out cost.
    pub method: CostBasis,
    /// The account's open lots before the trade, for choosing which a sale takes from.
    pub open_lots: Vec<OpenLotView>,
    /// What stands in the trade's way, or would follow from it: `trade.more_than_held` and
    /// `trade.choices_unmet` stop it being entered; `trade.later_short` says a later sale would
    /// then sell more than is held, and `trade.wash_sale` that, under the United States' rules,
    /// a loss and a purchase within thirty days of it may make a wash sale.
    pub warnings: Vec<String>,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct TradeSplitView {
    pub account: AccountRef,
    /// The shares it moves, for an account holding the security.
    pub shares: Option<String>,
    /// In the trade's currency, debits positive.
    pub amount: String,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct TradePartView {
    /// The lot, by the split that bought it; `null` for shares beyond what is held.
    pub lot: Option<String>,
    pub acquired: Option<String>,
    pub shares: String,
    pub cost: String,
    /// For a sale: what these shares bring, and the gain.
    pub proceeds: Option<String>,
    pub gain: Option<String>,
    /// Under the United States' rules, for a sale: how long they were held.
    pub term: Option<Term>,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct OpenLotView {
    pub lot: String,
    pub acquired: String,
    pub shares: String,
    pub cost: String,
    pub currency: CommodityView,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct TradeDraftQuery {
    pub id: String,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct TradeDraftView {
    pub id: String,
    pub trade: TradeInput,
    /// Whether the transaction was changed in the register after it was entered as a trade, so
    /// that saving the trade again would undo those changes.
    pub edited: bool,
}

/// How an account works out the cost of what it sells.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum CostBasis {
    /// First in, first out.
    Fifo,
    /// Last in, first out.
    Lifo,
    /// Average cost.
    Average,
    /// The lots chosen for each sale.
    Chosen,
}

/// The tax rules gains are set out by.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum TaxRules {
    None,
    /// The United States': short and long term at a year.
    Us,
}

/// Whether gains in an account are taxed.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum AccountTax {
    Taxable,
    /// Taxed when money comes out, as in an IRA.
    Deferred,
    /// Never taxed, as in a Roth IRA.
    Exempt,
}

/// What an account is for, where the engine needs to know.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum AccountRole {
    None,
    /// An income account realized gains are posted to.
    Gains,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct InvestmentSettingsInput {
    /// How accounts work out cost unless they say otherwise.
    pub cost_basis: CostBasis,
    pub tax_rules: TaxRules,
    /// Accounts to change at the same time, so that one undo takes back the lot.
    #[serde(default)]
    pub accounts: Vec<AccountInvestingInput>,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct AccountInvestingInput {
    /// The account, by id or path.
    pub account: String,
    /// Its own way of working out cost; leave out to take the book's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub cost_basis: Option<CostBasis>,
    pub tax: AccountTax,
    pub role: AccountRole,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct InvestmentSettingsView {
    pub cost_basis: CostBasis,
    pub tax_rules: TaxRules,
    /// Every account holding a security, and every income account marked as a gains account.
    pub accounts: Vec<AccountInvestingView>,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct AccountInvestingView {
    pub account: AccountRef,
    /// Its own way of working out cost, or `null` to take the book's.
    pub cost_basis: Option<CostBasis>,
    pub tax: AccountTax,
    pub role: AccountRole,
}

/// What every account holding a security holds.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct HoldingsView {
    pub holdings: Vec<HoldingView>,
    /// What the lots could not follow exactly.
    pub problems: Vec<LotProblemView>,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct HoldingView {
    pub account: AccountRef,
    pub security: CommodityView,
    pub shares: String,
    /// What the shares held cost, where it is all in one currency.
    pub cost: Option<String>,
    pub currency: Option<CommodityView>,
    /// The latest price, in the cost's currency where there is one.
    pub price: Option<PriceView>,
    /// The shares at that price, in its currency.
    pub value: Option<String>,
    /// Value less cost, where both are in one currency.
    pub gain: Option<String>,
    pub method: CostBasis,
    /// How many lots it holds.
    pub lots: u32,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct LotsQuery {
    /// One account, by id or path; leave out for every account.
    #[serde(default)]
    #[ts(optional)]
    pub account: Option<String>,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct LotsView {
    pub lots: Vec<LotView>,
    pub sales: Vec<SaleView>,
    pub problems: Vec<LotProblemView>,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct LotView {
    /// The split that bought it.
    pub id: String,
    pub account: AccountRef,
    pub security: CommodityView,
    pub acquired: String,
    /// The transaction that brought it into this account, and its date.
    pub opened: String,
    pub opened_on: String,
    pub shares: String,
    pub cost: String,
    pub left: String,
    pub left_cost: String,
    pub currency: CommodityView,
    pub closed: Option<String>,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SaleView {
    /// The sale's transaction.
    pub transaction: String,
    pub date: String,
    pub account: AccountRef,
    pub security: CommodityView,
    /// The lot, by the split that bought it; `null` for shares beyond what was held, or capital
    /// returned beyond cost.
    pub lot: Option<String>,
    pub acquired: Option<String>,
    pub shares: String,
    pub proceeds: String,
    pub currency: CommodityView,
    pub cost: String,
    pub cost_currency: CommodityView,
    /// Proceeds less cost, where both are in one currency.
    pub gain: Option<String>,
    /// Under the United States' rules: how long the shares were held, and whether a purchase
    /// within thirty days may make the loss a wash sale.
    pub term: Option<Term>,
    pub wash: Option<WashView>,
}

/// Something the lots could not follow exactly.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct LotProblemView {
    /// `lots.short`, `lots.choice_unmet`, `lots.currencies`, `lots.gains_unshared`,
    /// `lots.negative_cost` or `lots.cost_without_shares`.
    pub code: String,
    pub transaction: String,
    pub account: Option<AccountRef>,
    /// For shares sold beyond what was held: how many.
    pub shares: Option<String>,
}

impl From<grev_domain::PriceSource> for PriceSourceView {
    fn from(source: grev_domain::PriceSource) -> Self {
        use grev_domain::PriceSource as Source;
        match source {
            Source::Typed => PriceSourceView::Typed,
            Source::File => PriceSourceView::File,
            Source::Ecb => PriceSourceView::Ecb,
            Source::Eodhd => PriceSourceView::Eodhd,
            Source::GnuCash => PriceSourceView::GnuCash,
        }
    }
}

impl From<&grev_import::prices::PriceLayout> for PriceLayoutView {
    fn from(layout: &grev_import::prices::PriceLayout) -> Self {
        PriceLayoutView {
            encoding: layout.encoding.clone(),
            delimiter: layout.delimiter.to_string(),
            skip: layout.skip,
            header: layout.header,
            date: layout.date,
            date_order: layout.date_order.into(),
            price: layout.price,
            decimal: layout.decimal.into(),
            symbol: layout.symbol,
            currency: layout.currency,
        }
    }
}

impl From<&PriceLayoutView> for grev_import::prices::PriceLayout {
    fn from(view: &PriceLayoutView) -> Self {
        grev_import::prices::PriceLayout {
            encoding: view.encoding.clone(),
            // Anything but one character falls back to a comma.
            delimiter: {
                let mut chars = view.delimiter.chars();
                match (chars.next(), chars.next()) {
                    (Some(only), None) => only,
                    _ => ',',
                }
            },
            skip: view.skip,
            header: view.header,
            date: view.date,
            date_order: view.date_order.into(),
            price: view.price,
            decimal: view.decimal.into(),
            symbol: view.symbol,
            currency: view.currency,
        }
    }
}

impl From<grev_import::statement::DateOrder> for DateOrder {
    fn from(order: grev_import::statement::DateOrder) -> Self {
        use grev_import::statement::DateOrder as Read;
        match order {
            Read::Ymd => DateOrder::Ymd,
            Read::Dmy => DateOrder::Dmy,
            Read::Mdy => DateOrder::Mdy,
        }
    }
}

impl From<DateOrder> for grev_import::statement::DateOrder {
    fn from(order: DateOrder) -> Self {
        use grev_import::statement::DateOrder as Read;
        match order {
            DateOrder::Ymd => Read::Ymd,
            DateOrder::Dmy => Read::Dmy,
            DateOrder::Mdy => Read::Mdy,
        }
    }
}

impl From<grev_import::statement::DecimalMark> for DecimalMark {
    fn from(mark: grev_import::statement::DecimalMark) -> Self {
        match mark {
            grev_import::statement::DecimalMark::Point => DecimalMark::Point,
            grev_import::statement::DecimalMark::Comma => DecimalMark::Comma,
        }
    }
}

impl From<DecimalMark> for grev_import::statement::DecimalMark {
    fn from(mark: DecimalMark) -> Self {
        match mark {
            DecimalMark::Point => grev_import::statement::DecimalMark::Point,
            DecimalMark::Comma => grev_import::statement::DecimalMark::Comma,
        }
    }
}

impl From<&grev_import::statement::CsvLayout> for CsvLayoutView {
    fn from(layout: &grev_import::statement::CsvLayout) -> Self {
        use grev_import::statement::AmountColumns as Read;
        CsvLayoutView {
            version: layout.version,
            encoding: layout.encoding.clone(),
            delimiter: layout.delimiter.to_string(),
            skip: layout.skip,
            header: layout.header,
            date: layout.date,
            date_order: layout.date_order.into(),
            amount: match &layout.amount {
                Read::Missing => AmountColumns::Missing,
                Read::Signed { column } => AmountColumns::Signed(SignedAmount { column: *column }),
                Read::InOut {
                    money_in,
                    money_out,
                } => AmountColumns::InOut(InOutAmounts {
                    money_in: *money_in,
                    money_out: *money_out,
                }),
                Read::Marked {
                    column,
                    marker,
                    out,
                } => AmountColumns::Marked(MarkedAmounts {
                    column: *column,
                    marker: *marker,
                    out: out.clone(),
                }),
            },
            decimal: layout.decimal.into(),
            negate: layout.negate,
            payee: layout.payee.clone(),
            memo: layout.memo.clone(),
            number: layout.number,
            reference: layout.reference,
            balance: layout.balance,
        }
    }
}

impl From<&CsvLayoutView> for grev_import::statement::CsvLayout {
    fn from(view: &CsvLayoutView) -> Self {
        use grev_import::statement::AmountColumns as Read;
        grev_import::statement::CsvLayout {
            version: view.version,
            encoding: view.encoding.clone(),
            // Anything but one character falls back to a comma.
            delimiter: {
                let mut chars = view.delimiter.chars();
                match (chars.next(), chars.next()) {
                    (Some(only), None) => only,
                    _ => ',',
                }
            },
            skip: view.skip,
            header: view.header,
            date: view.date,
            date_order: view.date_order.into(),
            amount: match &view.amount {
                AmountColumns::Missing => Read::Missing,
                AmountColumns::Signed(signed) => Read::Signed {
                    column: signed.column,
                },
                AmountColumns::InOut(columns) => Read::InOut {
                    money_in: columns.money_in,
                    money_out: columns.money_out,
                },
                AmountColumns::Marked(marked) => Read::Marked {
                    column: marked.column,
                    marker: marked.marker,
                    out: marked.out.clone(),
                },
            },
            decimal: view.decimal.into(),
            negate: view.negate,
            payee: view.payee.clone(),
            memo: view.memo.clone(),
            number: view.number,
            reference: view.reference,
            balance: view.balance,
        }
    }
}

// ---------------------------------------------------------------------------------------
// Documents
// ---------------------------------------------------------------------------------------

/// What kind of paper a document is.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum DocumentKind {
    Receipt,
    Invoice,
    CreditNote,
    /// A bank statement: the bank's own file, or its PDF.
    Statement,
    Contract,
    Other,
}

/// Where a document stands.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum DocumentState {
    /// Waiting to be reviewed.
    Waiting,
    /// Dealt with, whether linked to anything or not.
    Filed,
    /// Replaced by a newer version, and kept.
    Superseded,
}

/// How a document came into the book.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum DocumentOrigin {
    /// Chosen in a file chooser, or given on the command line.
    Added,
    Dropped,
    Pasted,
    /// Picked up from a watched folder.
    Folder,
    /// Kept with a bank statement as it was imported.
    Statement,
}

/// A file to keep, as the interface read it.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct DocumentFile {
    pub file_name: String,
    /// The file's bytes, as base64.
    pub content: String,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct AddDocuments {
    pub files: Vec<DocumentFile>,
    pub origin: DocumentOrigin,
    /// What kind they are, where the person said.
    #[serde(default)]
    #[ts(optional)]
    pub kind: Option<DocumentKind>,
    /// Something to link each of them to as it comes in. They are then filed at once.
    #[serde(default)]
    #[ts(optional)]
    pub link: Option<DocumentTargetRef>,
}

/// Something a document can be linked to.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum DocumentTargetRef {
    Transaction(TargetId),
    /// A reconciliation, whose statement the document is.
    Reconciliation(TargetId),
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct TargetId {
    pub id: String,
}

/// What adding documents did with each file.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct AddedDocuments {
    /// The documents added, in the order their files came.
    pub added: Vec<String>,
    /// Files whose content the book already has: they are not added again.
    pub duplicates: Vec<DuplicateDocument>,
    /// Files that could not be kept, each with why.
    pub refused: Vec<RefusedFile>,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct DuplicateDocument {
    pub file_name: String,
    /// The document that already holds it.
    pub id: String,
    pub title: String,
    pub added_at: String,
    /// Whether that document's own file was missing or altered, and this one has taken its place.
    pub put_back: bool,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct RefusedFile {
    pub file_name: String,
    /// Why: `document.unsupported`, `document.too_large`, `document.empty` or
    /// `document.not_base64`.
    pub code: String,
}

/// What a document's record should now say.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct EditDocument {
    pub id: String,
    pub kind: DocumentKind,
    pub title: String,
    /// The date on it, as YYYY-MM-DD.
    pub issued_on: Option<String>,
    pub due_on: Option<String>,
    pub supplier: String,
    pub number: Option<String>,
    /// The code of the currency its total and tax are in. The book's own when left out.
    pub currency: Option<String>,
    pub total: Option<String>,
    pub tax: Option<String>,
    pub notes: String,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct DocumentLink {
    pub document: String,
    pub target: DocumentTargetRef,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct DocumentIds {
    pub ids: Vec<String>,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct DocumentsQuery {
    /// In the filter language: words, looked for in the record and in the text read; and
    /// `amount>50`, `from:2026-01`, `to:`, `kind:receipt`, `supplier:grocer`,
    /// `state:waiting` and `linked:no` terms.
    #[serde(default)]
    pub filter: String,
    /// Only documents that stand here.
    #[serde(default)]
    #[ts(optional)]
    pub state: Option<DocumentState>,
    /// Only documents of this kind.
    #[serde(default)]
    #[ts(optional)]
    pub kind: Option<DocumentKind>,
    pub offset: u32,
    pub limit: u32,
    /// The reader's locale, such as en-US, for a date a document prints that could be read
    /// either way.
    #[serde(default)]
    #[ts(optional)]
    pub locale: Option<String>,
    /// Only documents waiting to be reviewed that stand here in review.
    #[serde(default)]
    #[ts(optional)]
    pub review: Option<ReviewStatus>,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct DocumentQuery {
    pub id: String,
}

/// A window of the book's documents, newest first.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct DocumentsView {
    /// How many documents the book holds.
    pub total_count: u32,
    /// How many of them the filter, state and kind keep.
    pub match_count: u32,
    pub offset: u32,
    pub rows: Vec<DocumentRowView>,
    /// How many documents stand where, in the whole book.
    pub waiting: u32,
    pub filed: u32,
    pub superseded: u32,
    /// Filter terms that could not be understood and were left out.
    pub ignored: Vec<String>,
    /// Whether documents are being read here, and how many wait.
    pub reading: ReadingProgress,
    /// How the documents waiting to be reviewed stand.
    pub review: ReviewCounts,
}

/// How many documents waiting to be reviewed stand where.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ReviewCounts {
    pub matches: u32,
    pub check: u32,
    pub ready: u32,
    pub needs_details: u32,
}

/// Where a document waiting to be reviewed stands.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum ReviewStatus {
    /// It is a transaction already in the book, surely.
    Matches,
    /// It may be one of some transactions already in the book: check which.
    Check,
    /// No transaction is it, and one is ready to enter, its accounts learned.
    Ready,
    /// Its date or total is not known, or the accounts to enter it with.
    NeedsDetails,
    /// It is waiting to be read, or being read.
    Reading,
    /// It could not be read.
    Unreadable,
}

/// Whether documents are being read here, and how many wait to be, the one being read
/// included. The command line reads none unless asked to.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ReadingProgress {
    pub on: bool,
    pub waiting: u32,
    /// What stands in the way, in English, where none can be read because the reading helper
    /// cannot be locked in. This is known a moment after it is first asked for.
    pub why_not: Option<String>,
}

/// How far reading a document has got.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum ReadingStatus {
    /// Waiting its turn.
    Waiting,
    /// Being read now.
    Reading,
    /// Read: its text, pages and any e-invoice's data are known.
    Read,
    /// It could not be read; the reading's `code` says why.
    Failed,
    /// A kind of file with no text to read, such as a bank's statement file.
    NothingToRead,
    /// Not read yet, and nothing here is reading documents.
    NotRead,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct DocumentRowView {
    pub id: String,
    /// The row's position among those kept, counting from 0.
    pub index: u32,
    pub kind: DocumentKind,
    pub state: DocumentState,
    /// The title, or the file's name where it has none.
    pub title: String,
    pub file_name: String,
    pub media_type: String,
    /// In bytes.
    pub size: u32,
    pub issued_on: Option<String>,
    pub supplier: String,
    pub total: Option<String>,
    /// The code of the currency its total is in.
    pub currency: Option<String>,
    /// How many things it is linked to.
    pub links: u32,
    pub added_at: String,
    pub reading: ReadingStatus,
    /// Where it stands in review, while it waits to be reviewed.
    pub review: Option<ReviewStatus>,
}

/// A document in a few words, where something else shows it.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct DocumentSummary {
    pub id: String,
    /// The title, or the file's name where it has none.
    pub title: String,
    pub kind: DocumentKind,
    pub state: DocumentState,
    pub media_type: String,
}

/// One document in full.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct DocumentView {
    pub id: String,
    pub kind: DocumentKind,
    pub state: DocumentState,
    /// The title as the person gave it: empty where they gave none.
    pub title: String,
    pub file_name: String,
    pub media_type: String,
    pub size: u32,
    /// The BLAKE3 hash its original is kept under.
    pub hash: String,
    pub issued_on: Option<String>,
    pub due_on: Option<String>,
    pub supplier: String,
    pub number: Option<String>,
    pub currency: Option<CommodityView>,
    pub total: Option<String>,
    pub tax: Option<String>,
    pub notes: String,
    pub origin: DocumentOrigin,
    pub added_at: String,
    pub added_by: String,
    pub superseded_by: Option<DocumentSummary>,
    /// Older versions it replaced.
    pub supersedes: Vec<DocumentSummary>,
    /// What it is linked to: transactions, then a statement, then reconciliations.
    pub links: Vec<DocumentLinkView>,
    /// Whether its original is in the documents folder at the size recorded.
    pub original_present: bool,
    /// The first day it may be deleted, while a keeping period holds it.
    pub kept_until: Option<String>,
    /// The bill entered from it. The document then stays with the bill: it cannot be sent back
    /// to review, replaced or deleted.
    pub bill: Option<InvoiceLink>,
    /// What reading it found.
    pub reading: DocumentReadingView,
}

/// What reading a document found.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct DocumentReadingView {
    pub status: ReadingStatus,
    /// Why it could not be read, as a code; or `reader.not_locked`, where it has not been read
    /// because nothing can be.
    pub code: Option<String>,
    /// How many pages the document has. A long one has only its first pages read.
    pub page_count: u32,
    /// The pages read, in order.
    pub pages: Vec<ReadPageView>,
    /// The text recognition engine that read any of its pages.
    pub engine: Option<String>,
    /// All the text found, a line at a time, page after page.
    pub text: String,
    /// An e-invoice's own data, from the XML file itself or the one a PDF carries.
    pub invoice: Option<InvoiceView>,
    pub read_at: Option<String>,
    /// Whether it has a thumbnail to show.
    pub thumbnail: bool,
}

/// A page read, without its picture or lines: enough to lay out a viewer.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ReadPageView {
    /// Counting from 1.
    pub number: u32,
    /// The page's width and height in its own units: only the proportion matters.
    pub width: u32,
    pub height: u32,
    pub source: PageSource,
    /// Whether a picture of the page was kept.
    pub picture: bool,
}

/// Where a page's text came from.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum PageSource {
    /// The text a PDF carries.
    Text,
    /// Text recognition, from a picture of the page.
    Recognised,
    /// No text was found.
    None,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct DocumentReviewQuery {
    pub id: String,
    /// The reader's locale, as for the list of documents.
    #[serde(default)]
    #[ts(optional)]
    pub locale: Option<String>,
}

/// What a document waiting to be reviewed says, and what to do with it.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct DocumentReviewView {
    pub id: String,
    pub status: ReviewStatus,
    /// What kind of paper it is: as the person gave it, or else as it says it is.
    pub kind: DocumentKind,
    /// Each field: as the person gave it, as an e-invoice gives it, or as reading found it.
    pub fields: Vec<ReviewField>,
    /// The currency of its amounts.
    pub currency: CommodityView,
    /// The transactions it may be, the likeliest first.
    pub candidates: Vec<ReviewCandidate>,
    /// A transaction to enter for it, where none is it.
    pub draft: Option<DraftView>,
    /// The lines its e-invoice gives a bill entered from it, each with the tax code of its
    /// category and rate; empty where a bill would be one line of its total.
    pub bill_lines: Vec<BillLineView>,
    /// What is still to be given before it can be dealt with: field names, and `accounts`.
    pub missing: Vec<String>,
}

/// A line of a bill as a supplier's e-invoice gives it. Figures are decimal text with a point.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct BillLineView {
    pub description: String,
    pub quantity: String,
    /// What is counted, in Grev's words, such as `hour`; empty for pieces of nothing in
    /// particular.
    pub unit: String,
    pub price: String,
    pub amount: String,
    /// The tax code it is under, by its code; none where it is taxed under none.
    pub tax_code: Option<String>,
}

/// The fields a document's review shows.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum FieldName {
    IssuedOn,
    DueOn,
    Supplier,
    Number,
    Total,
    Tax,
}

/// Where a field's value comes from.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum FieldSource {
    /// The person typed or confirmed it.
    Given,
    /// The e-invoice's own data says it.
    Invoice,
    /// Reading found it on the page.
    Read,
    /// Nothing gives it.
    Missing,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ReviewField {
    pub name: FieldName,
    /// Dates as YYYY-MM-DD and amounts as decimal text with a point.
    pub value: Option<String>,
    pub source: FieldSource,
    /// How sure reading is of it, from 0 to 100.
    pub confidence: u32,
    /// Where on which page it was found: the page counting from 1, and the box in
    /// ten-thousandths of the page from its top left corner.
    pub place: Option<FieldPlace>,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct FieldPlace {
    pub page: u32,
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

/// A transaction a document may be, and why.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ReviewCandidate {
    pub transaction: LinkedTransaction,
    /// From 0 to 100.
    pub score: u32,
    /// How many days after the document's date it was entered; before it, negative.
    pub days: i32,
    /// Whether its words share the supplier's.
    pub words: bool,
    /// Whether it gives the document's number.
    pub number: bool,
    /// Whether it already has a document of this kind.
    pub has_document: bool,
}

/// A transaction to enter for a document.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct DraftView {
    pub date: String,
    pub description: String,
    /// The total, always positive.
    pub amount: String,
    /// The account the money left, or for a refund came into.
    pub paid_from: Option<AccountRef>,
    /// The income or expense account on the other side.
    pub other: Option<AccountRef>,
    /// Whether money comes in rather than going out: a credit note or a refund.
    pub incoming: bool,
    /// How sure the accounts are, from 0 to 99, and how many earlier transactions agree.
    pub confidence: u32,
    pub examples: u32,
}

/// What a document says, as the person confirms it.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ConfirmedFields {
    pub kind: DocumentKind,
    pub issued_on: Option<String>,
    pub due_on: Option<String>,
    pub supplier: String,
    pub number: Option<String>,
    /// The ISO code of its currency, or the book's own where none is given.
    #[serde(default)]
    #[ts(optional)]
    pub currency: Option<String>,
    pub total: Option<String>,
    pub tax: Option<String>,
}

/// What to do with a document once its fields are confirmed.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum ConfirmAction {
    /// Link it to a transaction already in the book.
    Link { transaction: String },
    /// Enter a transaction for it between two accounts, by id or by path, then link it.
    Enter(EnterDraft),
    /// File it with no transaction.
    File,
    /// Enter it as a supplier's bill, or a supplier's credit for a credit note, posted at
    /// once, with the document linked to it and to the supplier.
    Bill(BillDraft),
}

/// A document entered as a bill: one line of its total less its tax, taxed under the code
/// chosen, to the account chosen.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct BillDraft {
    /// The supplier: a contact's id, one of its numbers, or its name. Leave empty to take the
    /// contact the document names, or to make one by that name.
    #[serde(default)]
    pub supplier: String,
    /// The expense account, by id or path.
    pub account: String,
    /// The tax code its tax is under, by id or code. Leave empty where its whole total is the
    /// cost, as US sales tax paid on a purchase is.
    #[serde(default)]
    pub tax_code: String,
    /// Where the document is in another currency than the expense account: what one unit of the
    /// document's currency is worth in the account's, as decimal text. Leave out or empty for the
    /// rate the price list gives on the day.
    #[serde(default)]
    #[ts(optional)]
    pub rate: Option<String>,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct EnterDraft {
    pub date: String,
    pub description: String,
    /// The total, positive.
    pub amount: String,
    pub paid_from: String,
    pub other: String,
    /// Whether money comes in rather than going out.
    pub incoming: bool,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ConfirmDocument {
    pub id: String,
    pub fields: ConfirmedFields,
    pub action: ConfirmAction,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ConfirmedDocument {
    pub id: String,
    /// The transaction it was linked to, entered or already there.
    pub transaction: Option<String>,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct LinkSureMatches {
    /// The reader's locale, as for the list of documents.
    #[serde(default)]
    #[ts(optional)]
    pub locale: Option<String>,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SupersedeDocument {
    /// The document the file is a newer version of.
    pub id: String,
    pub file: DocumentFile,
    pub origin: DocumentOrigin,
}

// ---------------------------------------------------------------------------------------
// Keeping documents
// ---------------------------------------------------------------------------------------

/// Where a keeping period is counted from.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum CountedFrom {
    /// The date on the document.
    Date,
    /// The end of the year it is dated in.
    YearEnd,
}

/// How long one kind of document is kept.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SetRetention {
    pub kind: DocumentKind,
    /// From 1 to 100 years, or none for no set time.
    pub years: Option<u32>,
    pub counted_from: CountedFrom,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct RemoveOriginals {
    /// The originals, by hash.
    pub hashes: Vec<String>,
}

/// What removing originals did.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct RemovedOriginals {
    pub count: u32,
    /// The room given back.
    pub kilobytes: u32,
    /// Originals that could not be taken out of the folder, by hash. They are still listed.
    pub failed: Vec<String>,
}

/// How long documents are kept, and those that may now go.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct KeepingView {
    /// Every kind of document, with its period.
    pub kinds: Vec<KindKeepingView>,
    /// Documents past their period, the longest past first. At most 500.
    pub past: Vec<PastDocumentView>,
    /// How many documents are past their period in all.
    pub past_count: u32,
    /// The day the periods were reckoned on.
    pub today: String,
}

/// The room documents take.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct DocumentSpaceView {
    /// Every original in the documents folder.
    pub originals: SpaceView,
    /// Those no document in the book holds.
    pub loose: SpaceView,
    /// What the cache of what reading found takes.
    pub cache_kilobytes: u32,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct KindKeepingView {
    pub kind: DocumentKind,
    /// How many years they are kept, or none for no set time.
    pub years: Option<u32>,
    pub counted_from: CountedFrom,
    /// How many documents of this kind their period still holds.
    pub kept: u32,
    /// How many are past it, and may go.
    pub past: u32,
}

/// A document past its keeping period.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PastDocumentView {
    pub id: String,
    /// The title, or the file's name where it has none.
    pub title: String,
    pub kind: DocumentKind,
    pub state: DocumentState,
    /// The day its period counts from: the date on it, or the day it was added.
    pub dated: String,
    /// The first day it could go.
    pub may_go_on: String,
}

#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SpaceView {
    pub count: u32,
    pub kilobytes: u32,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct LooseOriginalsView {
    /// Those whose document left the book last come first.
    pub originals: Vec<LooseOriginalView>,
}

/// An original no document in the book holds, with what the history last knew of it.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct LooseOriginalView {
    pub hash: String,
    /// In bytes.
    pub size: u32,
    /// The name its file had, or empty where the history knows nothing of it.
    pub file_name: String,
    pub title: String,
    pub kind: Option<DocumentKind>,
    pub supplier: String,
    pub issued_on: Option<String>,
    /// When its document left the book: deleted, or its adding undone.
    pub left_at: Option<String>,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct DocumentPageQuery {
    pub id: String,
    /// Counting from 1.
    pub page: u32,
}

/// One page as reading drew it, with its lines of text and where each is.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct DocumentPageView {
    pub number: u32,
    /// The picture as a `data:` address the screen can show, or none if none was kept.
    pub picture: Option<String>,
    /// The picture's size, in pixels.
    pub width: u32,
    pub height: u32,
    pub lines: Vec<PageLineView>,
}

/// A line of text on a page, and where it is: in ten-thousandths of the page's width and
/// height, measured from its top left corner.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PageLineView {
    pub text: String,
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct DocumentThumbnailView {
    /// The thumbnail as a `data:` address, or none until the document has been read.
    pub picture: Option<String>,
}

/// What an e-invoice says, exactly as it says it. Amounts are decimal text with a point.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct InvoiceView {
    /// CII or UBL.
    pub syntax: String,
    pub profile: Option<String>,
    pub credit_note: bool,
    pub number: Option<String>,
    pub issued_on: Option<String>,
    pub due_on: Option<String>,
    pub currency: Option<String>,
    pub seller: InvoicePartyView,
    pub buyer: InvoicePartyView,
    pub net: Option<String>,
    pub tax: Option<String>,
    pub gross: Option<String>,
    pub due: Option<String>,
    pub taxes: Vec<InvoiceTaxView>,
    pub iban: Option<String>,
    pub bic: Option<String>,
    pub reference: Option<String>,
    pub lines: Vec<InvoiceLineView>,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct InvoicePartyView {
    pub name: Option<String>,
    pub vat_id: Option<String>,
    pub country: Option<String>,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct InvoiceTaxView {
    pub category: Option<String>,
    pub rate: Option<String>,
    pub base: Option<String>,
    pub amount: Option<String>,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct InvoiceLineView {
    pub name: Option<String>,
    pub quantity: Option<String>,
    pub unit_price: Option<String>,
    pub net: Option<String>,
}

impl From<grev_docs::invoice::Party> for InvoicePartyView {
    fn from(party: grev_docs::invoice::Party) -> Self {
        Self {
            name: party.name,
            vat_id: party.vat_id,
            country: party.country,
        }
    }
}

impl From<grev_docs::invoice::Invoice> for InvoiceView {
    fn from(invoice: grev_docs::invoice::Invoice) -> Self {
        Self {
            syntax: match invoice.syntax {
                grev_docs::invoice::InvoiceSyntax::Cii => "CII",
                grev_docs::invoice::InvoiceSyntax::Ubl => "UBL",
            }
            .to_owned(),
            profile: invoice.profile,
            credit_note: invoice.credit_note,
            number: invoice.number,
            issued_on: invoice.issued_on,
            due_on: invoice.due_on,
            currency: invoice.currency,
            seller: invoice.seller.into(),
            buyer: invoice.buyer.into(),
            net: invoice.net,
            tax: invoice.tax,
            gross: invoice.gross,
            due: invoice.due,
            taxes: invoice
                .taxes
                .into_iter()
                .map(|tax| InvoiceTaxView {
                    category: tax.category,
                    rate: tax.rate,
                    base: tax.base,
                    amount: tax.amount,
                })
                .collect(),
            iban: invoice.payment.iban,
            bic: invoice.payment.bic,
            reference: invoice.payment.reference,
            lines: invoice
                .lines
                .into_iter()
                .map(|line| InvoiceLineView {
                    name: line.name,
                    quantity: line.quantity,
                    unit_price: line.unit_price,
                    net: line.net,
                })
                .collect(),
        }
    }
}

/// Something a document is linked to, as a screen shows it.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum DocumentLinkView {
    Transaction(LinkedTransaction),
    /// The imported statement whose own file it is.
    Statement(LinkedStatement),
    /// A reconciliation whose statement it is.
    Reconciliation(LinkedReconciliation),
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct LinkedTransaction {
    pub id: String,
    pub date: String,
    pub description: String,
    /// What it moved: the sum of its debits, in its currency.
    pub amount: String,
    pub currency: CommodityView,
    /// The accounts it touches, by path.
    pub accounts: Vec<String>,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct LinkedStatement {
    pub id: String,
    pub account: AccountRef,
    pub file_name: String,
    pub starts_on: Option<String>,
    pub ends_on: Option<String>,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct LinkedReconciliation {
    pub id: String,
    pub account: AccountRef,
    pub statement_date: String,
}

/// A document's original, to open or save.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct DocumentOriginalView {
    pub file_name: String,
    pub media_type: String,
    /// The file's bytes, as base64.
    pub content: String,
}

impl From<grev_store::DocumentKind> for DocumentKind {
    fn from(kind: grev_store::DocumentKind) -> Self {
        use grev_store::DocumentKind as Stored;
        match kind {
            Stored::Receipt => DocumentKind::Receipt,
            Stored::Invoice => DocumentKind::Invoice,
            Stored::CreditNote => DocumentKind::CreditNote,
            Stored::Statement => DocumentKind::Statement,
            Stored::Contract => DocumentKind::Contract,
            Stored::Other => DocumentKind::Other,
        }
    }
}

impl From<DocumentKind> for grev_store::DocumentKind {
    fn from(kind: DocumentKind) -> Self {
        use grev_store::DocumentKind as Stored;
        match kind {
            DocumentKind::Receipt => Stored::Receipt,
            DocumentKind::Invoice => Stored::Invoice,
            DocumentKind::CreditNote => Stored::CreditNote,
            DocumentKind::Statement => Stored::Statement,
            DocumentKind::Contract => Stored::Contract,
            DocumentKind::Other => Stored::Other,
        }
    }
}

impl From<grev_store::DocumentState> for DocumentState {
    fn from(state: grev_store::DocumentState) -> Self {
        use grev_store::DocumentState as Stored;
        match state {
            Stored::Waiting => DocumentState::Waiting,
            Stored::Filed => DocumentState::Filed,
            Stored::Superseded => DocumentState::Superseded,
        }
    }
}

impl From<DocumentState> for grev_store::DocumentState {
    fn from(state: DocumentState) -> Self {
        use grev_store::DocumentState as Stored;
        match state {
            DocumentState::Waiting => Stored::Waiting,
            DocumentState::Filed => Stored::Filed,
            DocumentState::Superseded => Stored::Superseded,
        }
    }
}

impl From<grev_store::DocumentOrigin> for DocumentOrigin {
    fn from(origin: grev_store::DocumentOrigin) -> Self {
        use grev_store::DocumentOrigin as Stored;
        match origin {
            Stored::Added => DocumentOrigin::Added,
            Stored::Dropped => DocumentOrigin::Dropped,
            Stored::Pasted => DocumentOrigin::Pasted,
            Stored::Folder => DocumentOrigin::Folder,
            Stored::Statement => DocumentOrigin::Statement,
        }
    }
}

impl From<DocumentOrigin> for grev_store::DocumentOrigin {
    fn from(origin: DocumentOrigin) -> Self {
        use grev_store::DocumentOrigin as Stored;
        match origin {
            DocumentOrigin::Added => Stored::Added,
            DocumentOrigin::Dropped => Stored::Dropped,
            DocumentOrigin::Pasted => Stored::Pasted,
            DocumentOrigin::Folder => Stored::Folder,
            DocumentOrigin::Statement => Stored::Statement,
        }
    }
}

impl From<grev_store::CountedFrom> for CountedFrom {
    fn from(from: grev_store::CountedFrom) -> Self {
        match from {
            grev_store::CountedFrom::Date => CountedFrom::Date,
            grev_store::CountedFrom::YearEnd => CountedFrom::YearEnd,
        }
    }
}

impl From<CountedFrom> for grev_store::CountedFrom {
    fn from(from: CountedFrom) -> Self {
        match from {
            CountedFrom::Date => grev_store::CountedFrom::Date,
            CountedFrom::YearEnd => grev_store::CountedFrom::YearEnd,
        }
    }
}

// ---------------------------------------------------------------------------------------
// Prices from the internet
// ---------------------------------------------------------------------------------------

#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PriceFetchQuery {
    /// Today, as YYYY-MM-DD. Leave out for today by the computer's clock.
    #[serde(default)]
    #[ts(optional)]
    pub today: Option<String>,
}

/// What fetching prices would ask for: the prices of the securities set to be fetched, from
/// EODHD, and the rates of the book's currencies against the euro, from the European Central
/// Bank. Nothing else in the book is sent.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PriceFetchPlan {
    /// The last day asked for, as YYYY-MM-DD.
    pub today: String,
    /// The securities whose prices are wanted, each from the day after its latest.
    pub securities: Vec<FetchSecurity>,
    /// The currencies whose rates against the euro are wanted, each from the day after its
    /// latest. Empty where the book keeps one currency.
    pub rates: Vec<FetchRate>,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct FetchSecurity {
    pub security: CommodityView,
    /// Its symbol at EODHD, such as `NWT.US`: the one it was given, or its code with its
    /// exchange's.
    pub symbol: String,
    /// What EODHD gives its prices in, by code: such as `GBX`, for pence, which are kept as
    /// pounds.
    pub quoted_in: String,
    /// The currency its prices are kept in, by code.
    pub currency: String,
    /// The first day asked for, as YYYY-MM-DD.
    pub from: String,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct FetchRate {
    /// A currency whose rate against the euro is wanted.
    pub currency: CommodityView,
    /// The first day asked for, as YYYY-MM-DD.
    pub from: String,
}

/// Prices and rates fetched from the internet, stored in one change, undone as one.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct AddFetchedPrices {
    pub prices: Vec<FetchedPrice>,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct FetchedPrice {
    /// What is priced, by id or code. A currency the book lacks is added, such as the euro
    /// that exchange rates are given against.
    pub commodity: String,
    /// What it is priced in, by id or code. A currency the book lacks is added.
    pub currency: String,
    pub date: String,
    /// As canonical decimal text, such as `187.45`.
    pub price: String,
    /// Where it came from: `ecb` or `eodhd`.
    pub source: PriceSourceView,
}

/// How prices are fetched for the open book on this computer. Off until the person turns it
/// on.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct FetchSettings {
    /// Whether prices are fetched at all.
    pub on: bool,
    /// Whether the European Central Bank's exchange rates are fetched too.
    pub rates: bool,
    /// Whether prices are fetched when the book opens, at most once a day.
    pub on_open: bool,
    /// The last day prices were fetched, as YYYY-MM-DD.
    pub last: Option<String>,
}

impl Default for FetchSettings {
    fn default() -> Self {
        Self {
            on: false,
            rates: true,
            on_open: false,
            last: None,
        }
    }
}

/// Fetching as the open book's screens see it: its settings, and where the EODHD key is
/// kept. The key itself never leaves the keychain but to be sent to EODHD.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct FetchSettingsView {
    pub settings: FetchSettings,
    /// The keychain the key is kept in, as people know it, such as Windows Credential
    /// Manager.
    pub key_store: String,
    /// Whether a key is saved there.
    pub key_saved: bool,
    /// Whether the keychain could not be reached, and why, in words.
    pub key_problem: Option<String>,
    /// What the last fetch since the program started did, whether asked for or made when the
    /// book opened.
    pub last_report: Option<FetchReport>,
}

/// What a fetch did.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct FetchReport {
    /// The last day asked for, as YYYY-MM-DD.
    pub day: String,
    /// How many securities' prices were asked for, and how many currencies' rates.
    pub securities: u32,
    pub currencies: u32,
    /// How many prices and how many rates were stored.
    pub prices: u32,
    pub rates: u32,
    /// What went wrong, by what it was about.
    pub problems: Vec<FetchProblem>,
}

/// Something a fetch could not do.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct FetchProblem {
    /// What it was about: a security's symbol, a currency's code, or a service, such as
    /// `EODHD`.
    pub about: String,
    /// The problem, as a code the interface puts into words, such as `fetch.limit`.
    pub code: String,
    /// More about it, by name, such as `seconds` to wait.
    pub details: BTreeMap<String, String>,
}

/// A security EODHD lists, found by its name, symbol or ISIN.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SymbolFound {
    /// Its symbol at EODHD, such as `NWT.US`.
    pub symbol: String,
    pub name: String,
    /// Where EODHD says it is listed, such as `US` or `LSE`.
    pub exchange: String,
    /// What it is, as EODHD says: Common Stock, ETF, Fund.
    pub kind: String,
    /// The currency EODHD gives its prices in, such as `USD` or `GBX`.
    pub currency: String,
    pub isin: String,
}

// ---------------------------------------------------------------------------------------
// Business: the business's details, contacts, terms, tax codes and rates, and series
// ---------------------------------------------------------------------------------------

/// A postal address, as typed. Every part may be empty.
#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct AddressInput {
    /// The street lines, one to a line.
    #[serde(default)]
    pub lines: String,
    #[serde(default)]
    pub postcode: String,
    #[serde(default)]
    pub city: String,
    /// A state, county or province, such as `WA`.
    #[serde(default)]
    pub region: String,
    /// An ISO 3166 country code, such as `US` or `DE`.
    #[serde(default)]
    pub country: String,
}

/// The business's own details, as typed.
#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct BusinessDetailsInput {
    pub name: String,
    #[serde(default)]
    pub address: AddressInput,
    /// The person to ask, as e-invoices name one.
    #[serde(default)]
    pub contact: String,
    #[serde(default)]
    pub email: String,
    #[serde(default)]
    pub phone: String,
    #[serde(default)]
    pub website: String,
    #[serde(default)]
    pub vat_id: String,
    #[serde(default)]
    pub tax_number: String,
    /// A company registration, such as a commercial register's entry.
    #[serde(default)]
    pub registration: String,
    #[serde(default)]
    pub sales_tax_permit: String,
    /// Whether the business charges no VAT under Germany's small-business exemption.
    #[serde(default)]
    pub small_business: bool,
    #[serde(default)]
    pub iban: String,
    #[serde(default)]
    pub bic: String,
    /// How to pay, in words, for whoever does not pay by IBAN.
    #[serde(default)]
    pub payment_words: String,
    /// The picture set at the head of each invoice: a document's id, or empty for none.
    #[serde(default)]
    pub logo: String,
    /// A picture to make the logo instead of `logo`, as the interface read it. It is kept with
    /// the book as a filed document in the same step, unless the very same file is kept
    /// already, which is then the logo.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub logo_file: Option<DocumentFile>,
    /// The language invoices are written in unless a contact says otherwise: `en` or `de`.
    #[serde(default)]
    pub language: String,
    /// The terms contacts have unless they say otherwise: by id, or empty for none.
    #[serde(default)]
    pub terms: String,
    /// The account what customers owe is kept in, in the book's currency: by id or path. A
    /// path no account has yet is made, as an asset under the account above it. Empty leaves
    /// the account that has the role as it is.
    #[serde(default)]
    pub receivable: String,
    /// The account what is owed to suppliers is kept in, in the book's currency, as above but
    /// a liability.
    #[serde(default)]
    pub payable: String,
    /// Where discounts customers take for paying early are kept: an expense account, by id or
    /// path, or empty for none.
    #[serde(default)]
    pub discount_allowed: String,
    /// Where discounts the business takes from suppliers are kept: an income account, as above.
    #[serde(default)]
    pub discount_received: String,
    /// Where small differences written off are kept: an expense or income account, as above.
    #[serde(default)]
    pub write_off: String,
}

/// The business's details, and what it has set up.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct BusinessView {
    /// Whether the business's details have been given.
    pub set_up: bool,
    /// The details as given. `receivable` and `payable` are the accounts in the book's currency
    /// that new documents go to, by path, or empty where there is none.
    pub details: BusinessDetailsInput,
    /// The accounts that hold what customers owe: one for each currency, or more in a book from
    /// GnuCash.
    pub receivable: Vec<AccountRef>,
    /// The accounts that hold what is owed to suppliers, likewise.
    pub payable: Vec<AccountRef>,
    pub customers: u32,
    pub suppliers: u32,
    pub employees: u32,
    pub tax_codes: u32,
    /// The languages invoices can be written in, by code.
    pub languages: Vec<String>,
}

/// What a contact is to the business.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum ContactRole {
    Customer,
    Supplier,
    Employee,
}

/// What a contact's documents are sent as.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum DocumentFormat {
    /// An ordinary PDF.
    #[default]
    Pdf,
    /// A PDF with the invoice's data inside it: Factur-X, also called ZUGFeRD.
    FacturX,
    /// The invoice's data alone, as XRechnung, for German public bodies.
    Xrechnung,
}

fn yes() -> bool {
    true
}

/// A contact as typed: anyone the business deals with.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ContactInput {
    pub name: String,
    #[serde(default)]
    pub customer: bool,
    #[serde(default)]
    pub supplier: bool,
    #[serde(default)]
    pub employee: bool,
    /// Their number as a customer. Empty gives them the next in the customers' series.
    #[serde(default)]
    pub customer_number: String,
    #[serde(default)]
    pub supplier_number: String,
    #[serde(default)]
    pub employee_number: String,
    /// The person to ask.
    #[serde(default)]
    pub contact: String,
    #[serde(default)]
    pub email: String,
    #[serde(default)]
    pub phone: String,
    #[serde(default)]
    pub address: AddressInput,
    /// Where goods go, where that differs.
    #[serde(default)]
    pub delivery: AddressInput,
    #[serde(default)]
    pub vat_id: String,
    #[serde(default)]
    pub tax_number: String,
    #[serde(default)]
    pub registration: String,
    /// Where e-invoices reach them: a scheme, such as `EM` for an email address or `0204` for
    /// a German public body's Leitweg-ID.
    #[serde(default)]
    pub endpoint_scheme: String,
    #[serde(default)]
    pub endpoint_id: String,
    /// The reference they ask for on every invoice, such as a Leitweg-ID.
    #[serde(default)]
    pub buyer_reference: String,
    #[serde(default)]
    pub iban: String,
    #[serde(default)]
    pub bic: String,
    /// The currency their documents are in, by code. Empty for the book's.
    #[serde(default)]
    pub currency: String,
    /// Their terms, by id. Empty for the business's.
    #[serde(default)]
    pub terms: String,
    /// The tax code their lines take unless a line says otherwise, by id or code. Empty for
    /// none.
    #[serde(default)]
    pub tax_code: String,
    /// Why a customer is exempt from US sales tax: a reason's code, such as `resale`.
    #[serde(default)]
    pub exempt_reason: String,
    #[serde(default)]
    pub exempt_certificate: String,
    /// When the exemption certificate runs out, as `YYYY-MM-DD`, or empty.
    #[serde(default)]
    pub exempt_until: String,
    /// Where their lines are posted unless a line says otherwise: by id or path, or empty.
    #[serde(default)]
    pub income_account: String,
    #[serde(default)]
    pub expense_account: String,
    /// For an employee: the company card account their card payments are charged to.
    #[serde(default)]
    pub card_account: String,
    #[serde(default)]
    pub prices_include_tax: bool,
    /// A discount on every line, as a percentage such as `2.5`. Empty for none.
    #[serde(default)]
    pub discount: String,
    /// The most they may owe, as an amount in their currency. Empty for no limit.
    #[serde(default)]
    pub credit_limit: String,
    /// The language their documents are written in, `en` or `de`, or empty for the
    /// business's.
    #[serde(default)]
    pub language: String,
    #[serde(default)]
    pub document_format: DocumentFormat,
    #[serde(default)]
    pub notes: String,
    #[serde(default = "yes")]
    pub active: bool,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct EditContact {
    pub id: String,
    /// Every detail as it is to be.
    pub contact: ContactInput,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ContactRef {
    pub id: String,
}

/// Which contacts to list.
#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ContactsQuery {
    /// Only those with this role. Leave out for all.
    #[serde(default)]
    #[ts(optional)]
    pub role: Option<ContactRole>,
    /// Words each listed contact's name, number, email or city holds.
    #[serde(default)]
    pub search: String,
    /// Whether to list contacts no longer active too.
    #[serde(default)]
    pub inactive: bool,
}

/// One contact in a list.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ContactSummary {
    pub id: String,
    pub name: String,
    pub customer: bool,
    pub supplier: bool,
    pub employee: bool,
    pub customer_number: String,
    pub supplier_number: String,
    pub employee_number: String,
    pub email: String,
    pub phone: String,
    pub city: String,
    pub country: String,
    pub active: bool,
}

/// The numbers the next new contact of each role would be given, where a series gives them.
#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct NextNumbers {
    pub customer: String,
    pub supplier: String,
    pub employee: String,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ContactsView {
    pub contacts: Vec<ContactSummary>,
    /// How many contacts there are of each role, active or not, and how many are inactive.
    pub customers: u32,
    pub suppliers: u32,
    pub employees: u32,
    pub inactive: u32,
    pub next: NextNumbers,
}

/// One contact, with everything it names spelled out.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ContactView {
    pub id: String,
    /// The contact as stored: numbers given, references by id.
    pub contact: ContactInput,
    pub currency: Option<CommodityView>,
    pub terms: Option<TermsRefView>,
    pub tax_code: Option<TaxCodeRefView>,
    pub income_account: Option<AccountRef>,
    pub expense_account: Option<AccountRef>,
    pub card_account: Option<AccountRef>,
    /// Whether nothing names it, so it can be deleted rather than made inactive.
    pub deletable: bool,
}

/// The two ways of saying when payment is due.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum TermsKindView {
    /// So many days after the document's date.
    Days,
    /// A day of the next month, or of the month after for a date past the cutoff.
    NextMonth,
}

/// When payment is due, as typed.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct TermsInput {
    pub name: String,
    pub kind: TermsKindView,
    /// How many days after the date, or which day of the month.
    pub due: i32,
    /// For `next_month`: the last day of a month whose documents fall due the next month.
    /// Nought or less counts back from the month's end.
    #[serde(default)]
    pub cutoff: i32,
    /// How long an early-payment discount holds: days, or the day of the month. Nought for
    /// no discount.
    #[serde(default)]
    pub discount_days: i32,
    /// The early-payment discount, as a percentage such as `2`. Empty for none.
    #[serde(default)]
    pub discount: String,
    #[serde(default = "yes")]
    pub active: bool,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SaveTerms {
    /// The terms to change; leave out for new ones.
    #[serde(default)]
    #[ts(optional)]
    pub id: Option<String>,
    pub terms: TermsInput,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct TermsRef {
    pub id: String,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct TermsRefView {
    pub id: String,
    pub name: String,
}

/// A set of terms, with an example of what it means.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct TermsView {
    pub id: String,
    pub terms: TermsInput,
    /// When a document dated `example_date` would fall due.
    pub example_date: String,
    pub example_due: String,
    /// Until when paying it early would earn the discount, where there is one.
    pub example_discount: Option<String>,
    /// Whether the business or any contact has these terms.
    pub in_use: bool,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct TermsListView {
    pub terms: Vec<TermsView>,
    /// The business's own terms, by id, where it has some.
    pub default_terms: Option<String>,
}

/// What a rate was from one date on, as typed.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct TaxRateValueInput {
    /// The value being kept or changed; leave out for a new one.
    #[serde(default)]
    #[ts(optional)]
    pub id: Option<String>,
    /// The day it takes effect, as `YYYY-MM-DD`.
    pub from: String,
    /// A percentage, such as `6.5`.
    pub rate: String,
    /// Where it came from. Empty for typed.
    #[serde(default)]
    pub source: String,
}

/// One rate an authority charges, as typed: a state's, a city's, a VAT rate.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct TaxRateInput {
    /// A short code, such as `WA` or `DE-S`.
    pub code: String,
    pub name: String,
    /// Where tax charged on sales at this rate is kept: an account by id or path. A path no
    /// account has yet is made, as a liability. Empty to choose later.
    #[serde(default)]
    pub sales_account: String,
    /// Where tax paid on purchases that is reclaimed is kept, made as an asset where new.
    #[serde(default)]
    pub purchases_account: String,
    #[serde(default = "yes")]
    pub active: bool,
    /// Its values, each from a date. At least one.
    pub values: Vec<TaxRateValueInput>,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SaveTaxRate {
    /// The rate to change; leave out for a new one.
    #[serde(default)]
    #[ts(optional)]
    pub id: Option<String>,
    pub rate: TaxRateInput,
}

/// A tax code or a tax rate, by id.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct TaxRef {
    pub id: String,
}

/// What a document's line is taxed under, as typed.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct TaxCodeInput {
    /// A short code, such as `SEA` or `DE19`.
    pub code: String,
    pub name: String,
    /// Whether it is offered on sales, and on purchases.
    #[serde(default = "yes")]
    pub sales: bool,
    #[serde(default = "yes")]
    pub purchases: bool,
    /// Whether tax paid on purchases is reclaimed, as VAT is, rather than part of their cost,
    /// as US sales tax is.
    #[serde(default)]
    pub recoverable: bool,
    /// Whether the buyer works the tax out and owes it: reverse charge, use tax.
    #[serde(default)]
    pub self_assessed: bool,
    /// Its category in an e-invoice: `S`, `Z`, `E`, `AE`, `K`, `G` or `O`. Empty where it
    /// is not VAT.
    #[serde(default)]
    pub category: String,
    /// Why no tax is charged, where none is: a VATEX code, and in words.
    #[serde(default)]
    pub exemption_code: String,
    #[serde(default)]
    pub exemption_reason: String,
    /// Whether a discount taken for paying early lowers the tax, as it does under VAT.
    #[serde(default)]
    pub discount_lowers: bool,
    /// What an invoice taxed under it must say, by language code.
    #[serde(default)]
    pub notes: BTreeMap<String, String>,
    #[serde(default = "yes")]
    pub active: bool,
    /// The rates it adds up, in order, each by id or code. None charges no tax.
    #[serde(default)]
    pub rates: Vec<String>,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SaveTaxCode {
    /// The code to change; leave out for a new one.
    #[serde(default)]
    #[ts(optional)]
    pub id: Option<String>,
    pub code: TaxCodeInput,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct TaxCodeRefView {
    pub id: String,
    pub code: String,
    pub name: String,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct TaxRateRefView {
    pub id: String,
    pub code: String,
    pub name: String,
}

/// A tax code, with what it adds up to on the day asked about.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct TaxCodeView {
    pub id: String,
    /// The code as stored, its rates by id.
    pub code: TaxCodeInput,
    pub rates: Vec<TaxRateRefView>,
    /// The pack it came from, such as `us`, or empty for one typed.
    pub pack: String,
    /// What it charges on the day, as a percentage: its rates added up. `None` where one of
    /// them has no value yet on that day.
    pub rate: Option<String>,
    /// Whether it has a fixed rate, so that nothing new can be taxed under it.
    pub fixed: bool,
    /// Whether a contact or an account names it.
    pub in_use: bool,
}

/// A tax rate, with its values and what it is on the day asked about.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct TaxRateView {
    pub id: String,
    /// The rate as stored, its values oldest first, its accounts by id.
    pub rate: TaxRateInput,
    pub pack: String,
    pub sales_account: Option<AccountRef>,
    pub purchases_account: Option<AccountRef>,
    /// What it is on the day, as a percentage; `None` before its first value.
    pub today: Option<String>,
    /// Whether it is a fixed amount, or a percentage taken off, from one of GnuCash's tax
    /// tables: kept for the documents that charged it, and never charged again.
    pub fixed: bool,
    /// The codes that add it up, by code.
    pub used_by: Vec<String>,
}

#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct TaxCodesQuery {
    /// The day rates are given for. Leave out for today.
    #[serde(default)]
    #[ts(optional)]
    pub on: Option<String>,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct TaxCodesView {
    /// The day rates are given for.
    pub on: String,
    pub codes: Vec<TaxCodeView>,
    pub rates: Vec<TaxRateView>,
}

/// Tax codes and rates to install from a pack.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct InstallTaxPack {
    /// The pack, such as `us` or `de`.
    pub pack: String,
    /// What to install from it: for `us`, states by code, such as `WA`; for `de`, its codes.
    /// Leave empty for everything it holds.
    #[serde(default)]
    pub choices: Vec<String>,
    /// Where tax charged on sales is kept: an account by id or path, made as a liability where
    /// new.
    pub sales_account: String,
    /// Where tax paid on purchases that is reclaimed is kept, made as an asset where new. Only
    /// a pack whose tax is reclaimed needs one.
    #[serde(default)]
    pub purchases_account: String,
    /// Whether each rate keeps its tax in an account of its own, under the one given.
    #[serde(default)]
    pub account_per_rate: bool,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct TaxPackInstalled {
    pub codes: u32,
    pub rates: u32,
}

/// Something a pack can install.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct TaxPackChoice {
    /// A state's code, such as `WA`, or a code such as `DE19`.
    pub code: String,
    pub name: String,
    /// Its rate today, as a percentage, where it has one.
    pub rate: Option<String>,
    /// Whether the book already has it.
    pub installed: bool,
    /// Where there is no such tax, as in a state without sales tax.
    pub none: bool,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct TaxPackView {
    pub id: String,
    pub name: String,
    /// When its rates were last checked against their sources, as `YYYY-MM-DD`.
    pub checked: String,
    /// Whether tax paid on purchases is reclaimed, so the pack needs an account for it.
    pub reclaimed: bool,
    pub choices: Vec<TaxPackChoice>,
    /// Reasons a customer can be exempt, by code, where the pack has them.
    pub exemptions: Vec<TaxExemptionView>,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct TaxExemptionView {
    pub code: String,
    pub name: String,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct TaxPacksView {
    pub packs: Vec<TaxPackView>,
}

/// How a file of tax rates gives each rate.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum RateWritten {
    /// As a percentage: `10.35` is 10.35%.
    Percent,
    /// As a fraction of one: `0.1035` is 10.35%.
    Fraction,
}

/// How to read a file of tax rates. Columns count from 0.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct TaxRateLayoutView {
    /// A text encoding's label, such as `windows-1252`, or empty to work it out.
    pub encoding: String,
    /// What separates the columns: `,`, `;`, a tab or `|`.
    pub delimiter: String,
    /// Lines before the first row.
    pub skip: u32,
    /// Whether the first row names the columns.
    pub header: bool,
    /// Where each rate's code is.
    pub code: Option<u32>,
    /// Where its name is, where the file gives one.
    pub name: Option<u32>,
    pub rate: Option<u32>,
    pub written: RateWritten,
    pub decimal: DecimalMark,
    /// Where the date each rate takes effect is, where the file gives one.
    pub from: Option<u32>,
    pub date_order: DateOrder,
}

/// A file of tax rates, as the interface read it from the person's disk, and how to read it.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct TaxRateFileInput {
    pub file_name: String,
    /// The file's bytes, in base64.
    pub content: String,
    /// How to read it. Leave out to have a layout proposed.
    #[serde(default)]
    #[ts(optional)]
    pub layout: Option<TaxRateLayoutView>,
    /// The day the rates take effect, for a file that does not say: `YYYY-MM-DD`.
    #[serde(default)]
    #[ts(optional)]
    pub from: Option<String>,
    /// The order the person writes dates in, for a file that leaves it open.
    #[serde(default)]
    #[ts(optional)]
    pub usual_date_order: Option<DateOrder>,
    /// Only these codes from the file, where some are chosen. Leave empty for every line.
    #[serde(default)]
    pub only: Vec<String>,
    /// Where the tax of new rates is kept: an account by id or path. Empty to choose later.
    #[serde(default)]
    pub sales_account: String,
}

/// What a line of a file of tax rates would do.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum TaxRateChange {
    /// A rate the book does not have yet.
    New,
    /// A new value for a rate the book has.
    Value,
    /// The same value the book already has from that day.
    Same,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct TaxRatePreviewLine {
    /// The line of the file it is on, counting from 1.
    pub line: u32,
    pub code: String,
    pub name: String,
    /// The rate as a percentage.
    pub rate: String,
    pub from: String,
    pub change: TaxRateChange,
}

/// What a file of tax rates holds, and what importing it would bring in.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct TaxRatePreview {
    /// The layout given, or the one proposed.
    pub layout: TaxRateLayoutView,
    /// Whether the layout says where the codes and rates are, and when they take effect.
    pub complete: bool,
    /// The column names from the header row, or nothing when the file has none.
    pub header: Vec<String>,
    /// The first rows, as written.
    pub rows: Vec<Vec<String>>,
    /// How many columns the widest row has.
    pub columns: u32,
    /// The first of the lines it would bring in.
    pub lines: Vec<TaxRatePreviewLine>,
    /// How many lines it would bring in.
    pub count: u32,
    /// Lines that would not come in, and why.
    pub problems: Vec<PriceFileProblem>,
}

/// What a series numbers.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum SeriesKind {
    Invoice,
    CreditNote,
    Quote,
    Voucher,
    Bill,
    Customer,
    Supplier,
    Employee,
    Job,
}

fn one() -> u32 {
    1
}

/// A series numbers are given from, as typed.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SeriesInput {
    pub kind: SeriesKind,
    pub name: String,
    /// How a number is written, such as `INV-{year}-{number:4}`: `{number}` or `{number:4}`
    /// for the number, padded with noughts to so many digits, and `{year}` or `{yy}` for the
    /// year.
    pub pattern: String,
    /// Whether numbering starts again each year.
    #[serde(default)]
    pub yearly: bool,
    /// The number to start from.
    #[serde(default = "one")]
    pub first: u32,
    /// Whether new numbers of its kind come from it. One series of each kind is.
    #[serde(default = "yes")]
    pub active: bool,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SaveSeries {
    /// The series to change; leave out for a new one.
    #[serde(default)]
    #[ts(optional)]
    pub id: Option<String>,
    pub series: SeriesInput,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SeriesView {
    pub id: String,
    pub series: SeriesInput,
    /// The next number it would give, as written; empty for one that gives no more.
    pub next: String,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SeriesListView {
    pub series: Vec<SeriesView>,
}

// ---------------------------------------------------------------------------------------
// Business documents: invoices and credit notes issued, and bills, supplier credits and
// expense vouchers entered
// ---------------------------------------------------------------------------------------

/// What a business document is. The business issues invoices, credit notes and quotes, and
/// enters the bills and credits its suppliers send and the expense vouchers its employees hand
/// in. A template is the invoice a schedule repeats: never issued itself.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum InvoiceKind {
    Invoice,
    CreditNote,
    Quote,
    Template,
    Bill,
    SupplierCredit,
    Voucher,
}

/// Where a document is in its life.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum InvoiceState {
    /// Being written: changed freely, numbered and posted only when issued.
    Draft,
    /// Issued, or for a bill entered: numbered, posted, and its figures fixed. A quote issued
    /// has been sent, and posts nothing.
    Issued,
    /// An invoice credited in full by a credit note.
    Cancelled,
    /// A quote the customer accepted.
    Accepted,
    /// A quote the customer declined.
    Declined,
}

/// Which documents: those the business issues, or those it enters.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum InvoiceSide {
    Sales,
    Purchases,
}

/// One line of a document, as typed.
#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct InvoiceLineInput {
    /// In a change, the line this one is. Leave out for a new line.
    #[serde(default)]
    #[ts(optional)]
    pub id: Option<String>,
    #[serde(default)]
    pub description: String,
    /// How many, as decimal text such as `10` or `0.25`; empty for one.
    #[serde(default)]
    pub quantity: String,
    /// The price of one in the document's currency, as decimal text such as `85.50`.
    #[serde(default)]
    pub price: String,
    /// What is counted, such as hour or day; empty for nothing in particular.
    #[serde(default)]
    pub unit: String,
    /// A percentage off before tax, such as `10`; empty for none.
    #[serde(default)]
    pub discount: String,
    /// The income or expense account, by id or path; empty for the contact's own, or the one
    /// the business's documents usually post to.
    #[serde(default)]
    pub account: String,
    /// The tax code, by id or code; empty for none.
    #[serde(default)]
    pub tax_code: String,
    /// The period of service, as `YYYY-MM-DD`, where the line is for one.
    #[serde(default)]
    #[ts(optional)]
    pub period_from: Option<String>,
    #[serde(default)]
    #[ts(optional)]
    pub period_to: Option<String>,
    /// A voucher's line paid with the employee's company card.
    #[serde(default)]
    pub card: bool,
    /// The job it is for, by id or number; empty for none, or the document's own.
    #[serde(default)]
    pub job: String,
    /// For a bill's or voucher's line: the customer to charge it on to, by id, number or name;
    /// empty for none.
    #[serde(default)]
    pub charge_to: String,
    /// For an invoice's line: the line of a bill or voucher whose cost it charges on, by id.
    #[serde(default)]
    #[ts(optional)]
    pub charges: Option<String>,
}

/// A cost waiting to be charged on, added to a draft invoice as a line of its own.
#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct CostToCharge {
    /// The bill's or voucher's line, by id.
    pub line: String,
    /// A percentage added to the cost, such as `15`; empty to charge it at cost.
    #[serde(default)]
    pub markup: String,
}

/// A draft, new or changed. A change replaces the draft's details and lines; lines are matched
/// by id, so one left out is removed.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SaveInvoice {
    /// The draft to change; leave out for a new one.
    #[serde(default)]
    #[ts(optional)]
    pub id: Option<String>,
    pub kind: InvoiceKind,
    /// Who it is with: a contact's id, one of its numbers, or its name.
    pub contact: String,
    /// The document's date, as `YYYY-MM-DD`; leave out for today.
    #[serde(default)]
    #[ts(optional)]
    pub date: Option<String>,
    /// The date of supply, the tax point, where it is not the document's date. On a credit it
    /// is the day its tax counts on; its rates are always those of what it credits.
    #[serde(default)]
    #[ts(optional)]
    pub supply_date: Option<String>,
    /// When payment is due, where it is not what the terms say. For a quote, the date it is
    /// good until; left out, it does not expire.
    #[serde(default)]
    #[ts(optional)]
    pub due_date: Option<String>,
    /// The currency's code. Left out, a credit is in the currency of what it credits, and a
    /// draft saved again for the same contact keeps its own; anything else is in the contact's,
    /// or the book's.
    #[serde(default)]
    #[ts(optional)]
    pub currency: Option<String>,
    /// Whether prices include tax. Left out, a draft saved again for the same contact stays as
    /// it is, and a new credit is as what it credits; anything else is as the contact says.
    #[serde(default)]
    #[ts(optional)]
    pub prices_include_tax: Option<bool>,
    /// Terms of payment by id or name; leave out for the contact's, or the business's.
    #[serde(default)]
    #[ts(optional)]
    pub terms: Option<String>,
    /// A bill's number as the supplier wrote it.
    #[serde(default)]
    pub their_number: String,
    /// The buyer's order.
    #[serde(default)]
    pub order_ref: String,
    /// The reference the buyer asks for; leave empty for the contact's.
    #[serde(default)]
    pub buyer_ref: String,
    /// Words printed on the document.
    #[serde(default)]
    pub notes: String,
    /// Words kept beside it, never printed.
    #[serde(default)]
    pub memo: String,
    /// For a credit note, the invoice it credits; for a supplier credit, the bill. By id or
    /// number. A new one given no lines takes that document's lines. Left out when a draft is
    /// saved again, it keeps what it credited; empty, it lets go of it.
    #[serde(default)]
    #[ts(optional)]
    pub credits: Option<String>,
    /// The job it is for, by id or number; empty for none. It must be the contact's.
    #[serde(default)]
    pub job: String,
    #[serde(default)]
    pub lines: Vec<InvoiceLineInput>,
    /// For an invoice: costs waiting to be charged on to its customer, each added after the
    /// lines as a line of its own.
    #[serde(default)]
    pub costs: Vec<CostToCharge>,
}

/// A document, by id or by its number.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct InvoiceRef {
    pub id: String,
}

/// Issues an invoice or credit note, or enters a bill, supplier credit or voucher.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct IssueInvoice {
    pub id: String,
    /// For a document in another currency than an account it posts to: so much of the
    /// account's currency for one of the document's, as decimal text. Leave out for the price
    /// list's rate on its date.
    #[serde(default)]
    #[ts(optional)]
    pub rate: Option<String>,
}

/// Cancels an issued invoice by issuing a credit note for all of it.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct CancelInvoice {
    pub id: String,
    /// The credit note's date, as `YYYY-MM-DD`, which its tax counts on; leave out for today.
    #[serde(default)]
    #[ts(optional)]
    pub date: Option<String>,
}

/// Records that an issued document went out some other way.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct MarkSent {
    pub id: String,
    /// How it went, in the person's own words, such as by post.
    #[serde(default)]
    pub note: String,
}

/// A document issued or entered: its number and the transaction it posted.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct IssuedInvoice {
    pub id: String,
    pub number: String,
    pub transaction: String,
}

/// Which documents to list, and which of them to send. A kind, a state, being overdue or due, or
/// words narrow the list alone, and not the figures it leads with; a contact or a job narrows
/// both.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct InvoicesQuery {
    pub side: InvoiceSide,
    /// One kind only; leave out for every kind on the side.
    #[serde(default)]
    #[ts(optional)]
    pub kind: Option<InvoiceKind>,
    /// One state only; leave out for every state.
    #[serde(default)]
    #[ts(optional)]
    pub state: Option<InvoiceState>,
    /// Only what is past due with something still to pay: never a credit, which is not owed,
    /// nor a quote, which expires rather than falls due.
    #[serde(default)]
    pub overdue: bool,
    /// Only what is owed and falls due within seven days, or is overdue: the bills the Overview
    /// counts as due, where bills are asked for. Never a bill that comes to less than nothing,
    /// which the supplier owes instead.
    #[serde(default)]
    pub due: bool,
    /// Only those with one contact: an id, one of its numbers, or its name.
    #[serde(default)]
    #[ts(optional)]
    pub contact: Option<String>,
    /// Only those for one job, by id or number: named on the document or on any of its lines.
    #[serde(default)]
    #[ts(optional)]
    pub job: Option<String>,
    /// Words to find in the number, the contact's name or the notes.
    #[serde(default)]
    pub search: String,
    /// The first document to send, counting from 0 among those listed.
    #[serde(default)]
    pub offset: u32,
    /// How many to send from there; leave out for every one.
    #[serde(default)]
    #[ts(optional)]
    pub limit: Option<u32>,
}

/// A document in a list.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct InvoiceSummary {
    pub id: String,
    pub kind: InvoiceKind,
    pub state: InvoiceState,
    /// Its number; empty for a draft, which has none yet.
    pub number: String,
    pub their_number: String,
    pub date: String,
    /// When payment is due, once issued; never for a credit, which is not owed. For a quote,
    /// the date it is good until, where it has one.
    pub due_date: Option<String>,
    pub contact: String,
    pub contact_name: String,
    pub currency: CommodityView,
    /// What it comes to, as decimal text.
    pub total: String,
    /// What is still to be paid or credited on it, as decimal text: below nought where it is
    /// owed the other way round, as on a document that came to less than nothing.
    pub open: String,
    /// Due before today, and something still open. For a quote: sent, and past the date it
    /// is good until, so expired.
    pub overdue: bool,
    /// Whether it has gone out.
    pub sent: bool,
}

/// The figures a list of documents leads with. Amounts, and the counts that go with them, are of
/// documents in the book's currency. Of those in another, drafts and expired quotes are counted
/// with the rest; beside every amount, how many documents in other currencies it leaves out.
#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct InvoiceTiles {
    /// Still open on everything issued or entered: owed to the business, or owed by it.
    pub open: String,
    /// How many more documents have something open in other currencies.
    pub open_other_currencies: u32,
    /// Of that, what is past due, and on how many documents.
    pub overdue: String,
    pub overdue_count: u32,
    /// How many more are past due in other currencies, which no amount here covers.
    pub overdue_other_currencies: u32,
    /// What was issued or entered this month.
    pub this_month: String,
    /// How many more were issued or entered this month in other currencies.
    pub this_month_other_currencies: u32,
    /// Drafts waiting, quotes among them, in any currency.
    pub drafts: u32,
    /// For purchases: what falls due within seven days.
    pub due_soon: String,
    /// How many more fall due within seven days in other currencies.
    pub due_soon_other_currencies: u32,
    /// For purchases: what is owed to employees for their vouchers.
    pub to_reimburse: String,
    /// How many more vouchers are owed for in other currencies.
    pub to_reimburse_other_currencies: u32,
    /// For quotes: what is issued and still good, waiting for the customer's answer, and on how
    /// many quotes.
    pub waiting: String,
    pub waiting_count: u32,
    /// How many more wait for an answer in other currencies.
    pub waiting_other_currencies: u32,
    /// For quotes: what has been accepted and not yet made into an invoice, and on how many.
    pub to_invoice: String,
    pub to_invoice_count: u32,
    /// How many more are accepted and not yet invoiced in other currencies.
    pub to_invoice_other_currencies: u32,
    /// For quotes: how many passed the day they hold until with no answer, in any currency.
    pub expired_count: u32,
}

/// A window of a list of documents, with the figures the list leads with.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct InvoicesView {
    pub side: InvoiceSide,
    /// The book's own currency.
    pub currency: CommodityView,
    /// Of every document on the side, not only of those listed. Where quotes alone are listed,
    /// of every quote.
    pub tiles: InvoiceTiles,
    /// How many documents the list holds: those the kind, the state and the words keep.
    pub match_count: u32,
    /// The position of the first document sent, among those listed.
    pub offset: u32,
    /// The documents from there, newest first, as many as were asked for.
    pub invoices: Vec<InvoiceSummary>,
}

/// One line of a document, with its amount.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct InvoicePageLine {
    pub id: String,
    pub description: String,
    pub quantity: String,
    pub price: String,
    pub unit: String,
    /// The percentage off, as decimal text; empty for none.
    pub discount: String,
    pub account: Option<AccountRef>,
    pub tax_code: Option<InvoiceTaxCodeView>,
    pub period_from: Option<String>,
    pub period_to: Option<String>,
    /// Its amount as typed: with tax where the document's prices include it.
    pub amount: String,
    /// Its amount without tax.
    pub net: String,
    pub card: bool,
    /// The job it names itself.
    pub job: Option<JobLink>,
    /// For a bill's or voucher's line: the customer it is charged on to.
    pub charge_to: Option<ContactLink>,
    /// For such a line: the invoice that charges it on, once one does.
    pub charged_by: Option<InvoiceLink>,
    /// For an invoice's line: the cost it charges on.
    pub charges: Option<CostLink>,
}

/// A contact named on another page.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ContactLink {
    pub id: String,
    pub name: String,
}

/// The line of a bill or voucher an invoice's line charges on.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct CostLink {
    /// The line, by id.
    pub line: String,
    pub bill: InvoiceLink,
    pub supplier_name: String,
    /// What it cost, before tax.
    pub net: String,
}

/// A tax code as a document's line names it.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct InvoiceTaxCodeView {
    pub id: String,
    pub code: String,
    pub name: String,
}

/// The tax one part of a code charges on a document.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct InvoicePageTax {
    pub code: String,
    pub code_name: String,
    pub rate_code: String,
    pub rate_name: String,
    /// The rate, as a percentage in decimal text. Empty for a fixed amount, which has none.
    pub rate: String,
    pub base: String,
    pub amount: String,
}

/// An invoice's VAT in the currency of the country it is due in, where the invoice is in another.
/// The EU and the United Kingdom ask an invoice to give it. It is what the document posts to the
/// accounts its VAT is kept in, so the paper, the e-invoice and the book say the same.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum CountryVat {
    /// The document gives it.
    Stated(StatedVat),
    /// The book has no figure for it, so the document leaves it out.
    LeftOut(VatLeftOut),
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct StatedVat {
    pub currency: CommodityView,
    /// All the document's VAT, as decimal text, with the sign its other figures have.
    pub amount: String,
    /// The rate it was posted at. A document from GnuCash says none.
    pub rate: Option<StatedRate>,
}

/// A rate as a document gives it: one of one currency is worth so much of another, whichever way
/// round loses the fewest places.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct StatedRate {
    /// The code of the currency one of which it is for.
    pub from: String,
    /// The code of the currency it is in.
    pub to: String,
    /// As decimal text.
    pub rate: String,
}

/// Why a document leaves out its VAT in the currency of the country it is due in.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct VatLeftOut {
    /// The code of that currency; empty where Grev cannot tell the country.
    pub currency: String,
    /// The code of the currency the book keeps the VAT in.
    pub kept_in: String,
    pub why: VatLeftOutWhy,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum VatLeftOutWhy {
    /// The book keeps it in another currency.
    KeptInAnother,
    /// It is posted together with something else, so the book has no figure for it alone.
    PostedTogether,
    /// Grev cannot tell the one country it is due in.
    CountryUnknown,
}

/// Another document this one is tied to: the invoice a credit note credits, or a credit note
/// of an invoice.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct InvoiceLink {
    pub id: String,
    pub kind: InvoiceKind,
    pub state: InvoiceState,
    pub number: String,
    pub date: String,
    pub total: String,
}

/// One time a document went out.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct InvoiceSentView {
    pub at: String,
    /// marked or saved.
    pub how: String,
    pub format: String,
    pub note: String,
    /// The copy kept of the file that went out, a filed document.
    pub copy: Option<DocumentSummary>,
}

/// A document, whole.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct InvoicePage {
    pub id: String,
    pub kind: InvoiceKind,
    pub state: InvoiceState,
    /// Its number; empty for a draft not yet given one.
    pub number: String,
    pub their_number: String,
    pub contact: ContactSummary,
    pub date: String,
    pub supply_date: Option<String>,
    /// When payment is due: as kept once issued, or as the terms would make it today. A credit
    /// has none, since it is not owed.
    pub due_date: Option<String>,
    /// The due date typed on the document itself, or `None` where its terms say when. A draft's
    /// editor shows this, so that saving it never fixes the date its terms worked out.
    pub due_typed: Option<String>,
    pub currency: CommodityView,
    pub prices_include_tax: bool,
    /// The terms, by id, and their name.
    pub terms: Option<String>,
    pub terms_name: String,
    pub order_ref: String,
    pub buyer_ref: String,
    pub notes: String,
    pub memo: String,
    pub lines: Vec<InvoicePageLine>,
    /// For a draft, the tax as it would be worked out now; once issued, as it was then.
    pub taxes: Vec<InvoicePageTax>,
    /// Its VAT in the currency of the country it is due in, where the document is in another and
    /// must give it: as it was posted, or for a draft as it would be now. Of a template only what
    /// leaves it out, since each invoice made from it takes a rate of its own. Nothing where a
    /// draft cannot be issued yet.
    pub country_vat: Option<CountryVat>,
    pub net: String,
    pub tax: String,
    pub rounding: String,
    pub total: String,
    /// What is still open on it, once issued: below nought where it is owed the other way
    /// round, as on a document that came to less than nothing.
    pub open: String,
    /// The invoice or bill this credits.
    pub credits: Option<InvoiceLink>,
    /// The credit notes or supplier credits of this one.
    pub credited_by: Vec<InvoiceLink>,
    /// What has been set against it once issued: payments, credits and anything else, each
    /// by its allocation.
    pub settled_by: Vec<SettledView>,
    /// The transaction it posted, once issued.
    pub transaction: Option<String>,
    /// The receivable or payable account it posted to.
    pub account: Option<AccountRef>,
    /// The document a bill was entered from.
    pub document: Option<DocumentSummary>,
    pub sends: Vec<InvoiceSentView>,
    /// What the contact takes their documents as: the format to offer first.
    pub document_format: DocumentFormat,
    pub created_at: String,
    pub issued_at: Option<String>,
    /// For a draft: the account for what is owed that issuing it would make, where the book has
    /// none in its currency yet; for a template, that the first of its invoices would. It has no
    /// id, and is named by its path.
    pub makes: Option<AccountRef>,
    /// For a draft: whatever would stop it being issued now, such as a line with no price or
    /// a rate with no value on its tax point. Empty when it can be.
    pub problems: Vec<ErrorReport>,
    /// The job it is for.
    pub job: Option<JobLink>,
    /// For an invoice: the quote it was made from.
    pub quote: Option<InvoiceLink>,
    /// For a quote: the invoices made from it.
    pub invoiced_by: Vec<InvoiceLink>,
    /// For a quote: sent, and past the date it is good until.
    pub expired: bool,
    /// For a template: the schedule that makes invoices from it.
    pub schedule: Option<ScheduleView>,
    /// For a template: whether the invoices it makes are issued at once, rather than left as
    /// drafts.
    pub repeat_issues: bool,
    /// For a draft invoice: how many costs wait to be charged on to its customer, in its
    /// currency.
    pub costs_waiting: u32,
    /// And how many more wait in other currencies: a cost can go only on an invoice in its own.
    pub costs_elsewhere: u32,
}

/// One part of the transaction issuing a document would post.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PostingLine {
    pub account: AccountRef,
    /// In the document's currency, as decimal text; positive is a debit.
    pub value: String,
    /// In the account's own currency, where that differs.
    pub quantity: Option<String>,
    pub memo: String,
}

/// What issuing a draft would do, before it is done.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct IssuePreview {
    pub id: String,
    pub kind: InvoiceKind,
    /// The number it would take.
    pub number: String,
    pub date: String,
    /// When payment will be due; none for a credit.
    pub due_date: Option<String>,
    pub total: String,
    pub currency: CommodityView,
    /// The account it would make for what is owed in its currency, where the book has none yet.
    pub makes: Option<AccountRef>,
    /// The transaction it would post.
    pub posting: Vec<PostingLine>,
    /// The latest document of its series and year, where that one is dated after this one:
    /// numbers then run out of date order, which is said, not refused.
    pub dated_before: Option<InvoiceLink>,
    /// The rate it would be posted at, for a document in another currency than an account it
    /// posts to, as decimal text.
    pub rate: Option<String>,
    /// Its VAT at that rate in the currency of the country it is due in, where the document is in
    /// another and must give it.
    pub country_vat: Option<CountryVat>,
    /// What stops it being issued, if anything.
    pub problem: Option<ErrorReport>,
}

/// The posted document that holds a transaction: an invoice or credit note issued, or a bill,
/// supplier's credit or voucher entered. The transaction then changes only through it.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct HeldBy {
    /// The document, by id.
    pub invoice: String,
    pub kind: InvoiceKind,
    pub number: String,
}

// ---------------------------------------------------------------------------------------
// Jobs, costs charged on, quotes and repeating invoices
// ---------------------------------------------------------------------------------------

/// A job named on another page.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct JobLink {
    pub id: String,
    pub number: String,
    pub name: String,
}

/// A job, new or changed.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SaveJob {
    /// The job to change; leave out for a new one.
    #[serde(default)]
    #[ts(optional)]
    pub id: Option<String>,
    /// The customer or supplier it is for: an id, one of its numbers, or its name. A job is
    /// for one contact for life.
    pub contact: String,
    /// Its number; empty for the next the job series gives.
    #[serde(default)]
    pub number: String,
    pub name: String,
    /// The customer's own reference for it, such as their project number.
    #[serde(default)]
    pub reference: String,
    /// What an hour, or whatever its lines count, is charged at, as decimal text; empty for
    /// none. A line for the job typed with no price takes it.
    #[serde(default)]
    pub rate: String,
    #[serde(default)]
    pub notes: String,
    /// Whether new documents and costs may name it.
    pub open: bool,
}

/// A job, by id or by its number.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct JobRef {
    pub id: String,
}

/// Which jobs to list. Leaving out closed ones, or words, narrows the list alone, and not the
/// figures it leads with; a contact narrows both.
#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct JobsQuery {
    /// Only one contact's: an id, one of its numbers, or its name.
    #[serde(default)]
    #[ts(optional)]
    pub contact: Option<String>,
    /// Closed jobs too.
    #[serde(default)]
    pub closed: bool,
    /// Words to find in the number, the name, the reference or the contact's name.
    #[serde(default)]
    pub search: String,
}

/// What a job has earned and cost, in the book's currency: the nets of the lines for it on
/// invoices issued, less credit notes, and on bills and vouchers entered, less suppliers'
/// credits. Documents in other currencies are counted apart.
#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct JobFigures {
    pub income: String,
    pub costs: String,
    /// Income less costs.
    pub margin: String,
    /// How many of its documents are in another currency, and so not in these figures.
    pub other_currencies: u32,
}

/// A job in a list.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct JobSummary {
    pub id: String,
    pub number: String,
    pub name: String,
    pub contact: String,
    pub contact_name: String,
    pub reference: String,
    /// As decimal text, in the contact's currency; empty for none.
    pub rate: String,
    pub open: bool,
    pub figures: JobFigures,
    /// How many of its costs wait to be charged on.
    pub costs_waiting: u32,
}

/// The figures the Jobs tab leads with: of every job, not only of those listed.
#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct JobTiles {
    /// How many jobs are open.
    pub open: u32,
    /// How many are closed, which are listed only when asked for.
    pub closed: u32,
    /// How many costs wait to be charged on, in any currency.
    pub costs_waiting: u32,
    /// How many of those are for no job, and so are counted with none of the jobs.
    pub costs_without_job: u32,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct JobsView {
    /// The book's currency, which each job's figures are in.
    pub currency: CommodityView,
    pub tiles: JobTiles,
    pub jobs: Vec<JobSummary>,
}

/// One job, whole.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct JobPage {
    pub id: String,
    pub number: String,
    pub name: String,
    pub contact: ContactSummary,
    pub reference: String,
    pub rate: String,
    pub notes: String,
    pub open: bool,
    /// The book's currency, which the figures are in.
    pub currency: CommodityView,
    pub figures: JobFigures,
    /// Its documents, newest first: those it is named on, and those with a line for it.
    pub documents: Vec<InvoiceSummary>,
    /// Its costs waiting to be charged on.
    pub costs_waiting: Vec<CostView>,
    /// How many documents and lines name it: one that something names cannot be deleted.
    pub uses: u32,
}

/// Which costs waiting to be charged on to list.
#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct CostsQuery {
    /// Only those to charge on to one customer, by id.
    #[serde(default)]
    #[ts(optional)]
    pub contact: Option<String>,
    /// Only those for one job, by id.
    #[serde(default)]
    #[ts(optional)]
    pub job: Option<String>,
    /// Only those in one currency, by code.
    #[serde(default)]
    #[ts(optional)]
    pub currency: Option<String>,
}

/// A line of an entered bill or voucher waiting to be charged on.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct CostView {
    /// The line, by id.
    pub line: String,
    pub bill: InvoiceLink,
    pub supplier_name: String,
    /// The customer it is to be charged on to.
    pub contact: ContactLink,
    pub job: Option<JobLink>,
    pub description: String,
    pub quantity: String,
    pub unit: String,
    /// What it cost, before tax, as decimal text in its currency.
    pub net: String,
    pub currency: CommodityView,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct CostsView {
    pub costs: Vec<CostView>,
}

/// A quote given its number.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct IssuedQuote {
    pub id: String,
    pub number: String,
}

/// Makes an invoice repeat: a template of it, which a schedule makes an invoice from on each
/// of its dates. Given a template instead, it changes how that template's invoices repeat.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct RepeatInvoice {
    /// The invoice to repeat, a draft or an issued one, or a template, by id or number.
    pub id: String,
    /// The first date an invoice is made on, as YYYY-MM-DD. Empty for one period after the
    /// invoice's own date, or for a template, where its schedule starts.
    #[serde(default)]
    pub starts_on: String,
    pub repeat: RepeatView,
    /// Whether each invoice is issued at once, or left as a draft to look over first.
    pub issue: bool,
    /// Whether each is made when it falls due without asking, when the book opens, or only
    /// when entered from the Schedules screen.
    pub entry: ScheduleEntryKind,
    /// How many days before its date each falls due.
    #[serde(default)]
    pub days_ahead: u16,
    /// Whether it is on.
    pub enabled: bool,
}

/// An invoice made to repeat: its schedule and its template.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct RepeatedInvoice {
    pub schedule: String,
    pub template: String,
}

// ---------------------------------------------------------------------------------------
// Printed documents: invoices, credit notes and expense claims as files, and a book's own
// template
// ---------------------------------------------------------------------------------------

/// What a business document is written out as.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum InvoiceFormat {
    /// A PDF to print or send; once the document is issued, PDF/A-3b, made to be kept.
    Pdf,
    /// Factur-X, which Germany calls ZUGFeRD, at its EN 16931 level: the PDF/A-3b with the
    /// invoice attached as data. An issued invoice or credit note only.
    FacturX,
    /// XRechnung 3.0 in CII: the invoice as data alone, as German public bodies take it. An
    /// issued invoice or credit note only.
    Xrechnung,
}

impl InvoiceFormat {
    /// The code a send records it under.
    pub const fn code(self) -> &'static str {
        match self {
            InvoiceFormat::Pdf => "pdf",
            InvoiceFormat::FacturX => "factur_x",
            InvoiceFormat::Xrechnung => "xrechnung",
        }
    }

    pub const fn media_type(self) -> &'static str {
        match self {
            InvoiceFormat::Pdf | InvoiceFormat::FacturX => "application/pdf",
            InvoiceFormat::Xrechnung => "application/xml",
        }
    }

    pub const fn extension(self) -> &'static str {
        match self {
            InvoiceFormat::Pdf | InvoiceFormat::FacturX => "pdf",
            InvoiceFormat::Xrechnung => "xml",
        }
    }
}

/// A document made into a file without recording that it went out: a draft to look over, an
/// expense claim to print, or another copy of an issued document.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct InvoiceFileQuery {
    /// The document, by id or number.
    pub id: String,
    pub format: InvoiceFormat,
}

/// A document's file.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct InvoiceFileView {
    /// The name to offer it under, such as `INV-2027-0012.pdf`.
    pub file_name: String,
    pub media_type: String,
    /// The file, in base64.
    pub content: String,
}

/// Makes an issued invoice or credit note into a file to send. The file is kept with the
/// book as a filed document, tied to the document's transaction, and the send is recorded,
/// so that undoing it asks first. Saving the same document again, unchanged, gives the same
/// file and keeps no second copy.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SaveInvoiceFile {
    /// The document, by id or number.
    pub id: String,
    pub format: InvoiceFormat,
}

/// A document's file saved: the copy kept, which is the file to hand on.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SavedInvoiceFile {
    /// The business document.
    pub id: String,
    /// The copy kept, a filed document whose original is the file.
    pub copy: String,
    pub file_name: String,
    pub media_type: String,
}

/// What a book's own template sets.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum TemplateKind {
    /// Every document the business prints: invoices, credit notes and expense claims.
    Invoice,
}

impl TemplateKind {
    pub fn code(self) -> &'static str {
        match self {
            TemplateKind::Invoice => "invoice",
        }
    }
}

/// A template brought in from a file: Typst's own text.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct TemplateFile {
    pub file_name: String,
    pub content: String,
}

/// Uses a template of the book's own for a kind of printed document, or, given none, goes
/// back to the one Grev comes with. A template that cannot set a sample document is refused
/// with `print.template`, saying why.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SetTemplate {
    pub kind: TemplateKind,
    #[serde(default)]
    #[ts(optional)]
    pub template: Option<TemplateFile>,
}

/// The template now in use for a kind.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct TemplateSet {
    pub kind: TemplateKind,
    /// The file the book's own template came from; none for the one Grev comes with.
    pub file_name: Option<String>,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct TemplateQuery {
    pub kind: TemplateKind,
}

/// The book's own template for a kind, as it keeps it.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct OwnTemplate {
    pub file_name: String,
    pub added_at: String,
    pub content: String,
}

/// The templates a kind of printed document can be set with.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct TemplateView {
    pub kind: TemplateKind,
    /// The book's own, where it keeps one; documents are then set with it.
    pub own: Option<OwnTemplate>,
    /// The template Grev comes with, to save and start one from; empty where this engine
    /// has no printer.
    pub built_in: String,
}

/// What a printed document says, every word and figure written out in its language: what a
/// template is given, as JSON, to set. A book's own template is given the same, so this is
/// the shape such a template reads.
#[derive(Clone, PartialEq, Eq, Debug, Serialize)]
pub struct InvoicePrint {
    /// The document's id, which the PDF keeps as its own, so the same document always makes
    /// the same file.
    pub id: String,
    /// The document's date as `YYYY-MM-DD`, the PDF's date.
    pub date: String,
    /// The language it is written in: `en` or `de`.
    pub language: String,
    pub kind: InvoiceKind,
    pub draft: bool,
    /// `a4`, or `us-letter` for a business in a country that uses it.
    pub paper: String,
    /// What it is called: Invoice, Draft invoice, Rechnung.
    pub title: String,
    /// Its number; empty for a draft, which has none yet.
    pub number: String,
    /// Where the template finds the business's logo, such as `/logo.png`; none without one.
    pub logo: Option<String>,
    /// The business: its name, address and how to reach it.
    pub seller: PrintedParty,
    /// Whom it is for: the customer, or for an expense claim the employee.
    pub buyer: PrintedParty,
    /// A word over the address, such as From for an expense claim; empty for none.
    pub buyer_label: String,
    /// The line over the address in a window envelope: where it comes back to.
    pub return_address: String,
    /// Its numbers, dates and references, each with its label.
    pub facts: Vec<PrintedFact>,
    /// The heads of the lines' columns.
    pub heads: PrintedHeads,
    /// Whether any line has a discount, and whether any is taxed: columns with nothing in
    /// them are left out.
    pub discounts: bool,
    pub taxes: bool,
    pub lines: Vec<PrintedLine>,
    /// The figures under the lines: the net, tax by rate, rounding, the total, and once
    /// issued what has been paid and what is still due.
    pub totals: Vec<PrintedTotal>,
    /// How and when to pay, as sentences.
    pub payment: Vec<String>,
    /// The account to pay into: IBAN and BIC, each with its label.
    pub bank: Vec<PrintedFact>,
    /// What the tax codes ask the document to say, and its own notes.
    pub notes: Vec<String>,
    /// The business's registration, tax ids and how to reach it, for the foot of each page.
    pub footer: Vec<PrintedFact>,
    /// How each page is numbered, with `{page}` and `{pages}` to fill.
    pub page: String,
    /// The word set across a draft's pages.
    pub draft_mark: String,
}

/// One side of a printed document.
#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize)]
pub struct PrintedParty {
    pub name: String,
    /// The contact person, where one is named.
    pub contact: String,
    /// The address, line by line, its country last where that is not the business's own.
    pub address: Vec<String>,
}

/// A label and what it says.
#[derive(Clone, PartialEq, Eq, Debug, Serialize)]
pub struct PrintedFact {
    pub label: String,
    pub value: String,
}

/// The heads of a printed document's columns.
#[derive(Clone, PartialEq, Eq, Debug, Serialize)]
pub struct PrintedHeads {
    pub description: String,
    pub quantity: String,
    pub price: String,
    pub discount: String,
    pub tax: String,
    pub amount: String,
}

/// One line of a printed document.
#[derive(Clone, PartialEq, Eq, Debug, Serialize)]
pub struct PrintedLine {
    pub description: String,
    /// More about it, under its description: its period of service, a card that paid it.
    pub detail: Vec<String>,
    /// How many, with what is counted, such as `10 hours`.
    pub quantity: String,
    pub price: String,
    pub discount: String,
    /// The rate it is taxed at, such as `19%`.
    pub tax: String,
    pub amount: String,
}

/// One figure under the lines.
#[derive(Clone, PartialEq, Eq, Debug, Serialize)]
pub struct PrintedTotal {
    pub label: String,
    pub value: String,
    /// The total, and what is still due: set strong, over a rule.
    pub strong: bool,
}

// ---------------------------------------------------------------------------------------
// Payments and open items
// ---------------------------------------------------------------------------------------

/// What a payment is, as the person recording it says.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum PaymentKind {
    /// Money a customer paid the business.
    Received,
    /// Money the business paid a supplier, or paid back to an employee.
    Paid,
    /// Money the business paid back to a customer.
    RefundToThem,
    /// Money a supplier paid back to the business.
    RefundFromThem,
}

/// What an open item is.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum OpenItemKind {
    Invoice,
    CreditNote,
    Bill,
    SupplierCredit,
    Voucher,
    /// Money that settles what is owed.
    Payment,
    /// Money paid back the other way.
    Refund,
    /// Anything else in the account, such as an opening balance.
    Other,
}

/// One transaction's part in a receivable or payable account.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct OpenItemView {
    pub transaction: String,
    pub account: AccountRef,
    /// Who it is with, by id; `None` where no contact was given.
    pub contact: Option<String>,
    pub contact_name: String,
    pub kind: OpenItemKind,
    /// The document holding it, by id, where one does.
    pub invoice: Option<String>,
    /// The document's number, or the transaction's own.
    pub number: String,
    pub description: String,
    pub date: String,
    /// When it falls due, for something owed.
    pub due_date: Option<String>,
    /// The account's currency.
    pub currency: CommodityView,
    /// What it put in the account, the way the account is owed, as decimal text: positive for
    /// what is owed, negative for a credit.
    pub amount: String,
    /// What is still open on it, the same way.
    pub open: String,
    /// Past due with something still owed.
    pub overdue: bool,
    /// How many days past due it is, where it is.
    pub days_overdue: u32,
    /// The money account a payment or refund moved money through.
    pub money: Option<AccountRef>,
}

/// Which open items to list.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct OpenItemsQuery {
    /// One contact's, by id; leave out for everyone's.
    #[serde(default)]
    #[ts(optional)]
    pub contact: Option<String>,
    /// One side: sales for receivable accounts, purchases for payable ones.
    #[serde(default)]
    #[ts(optional)]
    pub side: Option<InvoiceSide>,
    /// As they stood at the end of this day; leave out for now.
    #[serde(default)]
    #[ts(optional)]
    pub on: Option<String>,
    /// Settled items too.
    #[serde(default)]
    pub settled: bool,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct OpenItemsView {
    pub on: String,
    pub items: Vec<OpenItemView>,
}

/// An item a payment or a credit settles, and how much of it.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PaymentShare {
    /// The item, by its transaction.
    pub item: String,
    /// How much of it is settled, in its account's currency, as decimal text.
    pub amount: String,
    /// Of that, the early-payment discount taken, as decimal text; empty for none.
    #[serde(default)]
    pub discount: String,
}

/// A payment, as the "Record a payment" drawer gives it.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct RecordPayment {
    /// The contact, by id, number or name.
    pub contact: String,
    pub kind: PaymentKind,
    pub date: String,
    /// The money account: a bank, cash or card account, by id or path.
    pub account: String,
    /// What moved through it, as positive decimal text in its currency.
    pub amount: String,
    /// The receivable or payable account; leave out for the one the payment being changed, or the
    /// first item it settles, is in, or else the one in the contact's currency.
    #[serde(default)]
    #[ts(optional)]
    pub owed_account: Option<String>,
    /// What it settles. What is not shared out stays on account: as a credit, or of a refund as
    /// money owed.
    #[serde(default)]
    pub shares: Vec<PaymentShare>,
    /// A small difference written off, as decimal text in the owed account's currency: what is
    /// settled beyond the money that moved and the discounts taken. Where a payment being
    /// changed was recorded with the same, it stays in the accounts it was put in.
    #[serde(default)]
    pub write_off: String,
    /// Where the money account's currency is not the owed account's: what one unit of the
    /// money account's currency is worth in the owed account's, as decimal text; empty for the
    /// rate the price list gives on the day. Leave out for the rate a payment being changed was
    /// recorded at, where that is its own, or else for the price list's.
    #[serde(default)]
    #[ts(optional)]
    pub rate: Option<String>,
    /// A cheque number or other reference.
    #[serde(default)]
    pub number: String,
    /// What the transaction is called; empty for the contact's name.
    #[serde(default)]
    pub description: String,
    /// The statement line waiting in the inbox that this payment is, by id.
    #[serde(default)]
    #[ts(optional)]
    pub line: Option<String>,
}

/// A recorded payment, changed.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct EditPayment {
    /// The payment's transaction.
    pub transaction: String,
    pub payment: RecordPayment,
}

/// Sets one item against others of the same contact in the same account: a credit note or a
/// credit on account against invoices, or a payment against bills.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Allocate {
    /// The item set against the others, by its transaction.
    pub from: String,
    /// The account, where the item is in more than one; leave out otherwise.
    #[serde(default)]
    #[ts(optional)]
    pub account: Option<String>,
    /// The items, and how much of each. Discounts are not taken here.
    pub to: Vec<PaymentShare>,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Unallocate {
    /// The allocations to take apart, by id.
    pub ids: Vec<String>,
}

/// What the "Record a payment" drawer starts from.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PaymentDraftQuery {
    pub contact: String,
    /// What it is: for an edit, what the payment was recorded as, or what it is to be instead.
    pub kind: PaymentKind,
    #[serde(default)]
    #[ts(optional)]
    pub date: Option<String>,
    /// The money that moved, as decimal text; leave out to settle everything open.
    #[serde(default)]
    #[ts(optional)]
    pub amount: Option<String>,
    #[serde(default)]
    #[ts(optional)]
    pub account: Option<String>,
    /// The receivable or payable account whose items it is to settle, by id or path. Leave out
    /// for the one the payment being changed, or the first item asked for, is in; or else the
    /// one in the contact's currency or, while nothing is open there, another where something is.
    #[serde(default)]
    #[ts(optional)]
    pub owed_account: Option<String>,
    /// For an edit: the payment's transaction, whose own shares are open to it again.
    #[serde(default)]
    #[ts(optional)]
    pub transaction: Option<String>,
    /// A statement line it is to be, whose date, amount and account it takes.
    #[serde(default)]
    #[ts(optional)]
    pub line: Option<String>,
    /// Items to settle first, by transaction, such as the invoice the drawer was opened from.
    /// Leave empty for what a payment being changed settled.
    #[serde(default)]
    pub items: Vec<String>,
    /// For money in another currency than the owed account's: what one unit of it is worth
    /// there, as decimal text; empty for the rate the price list gives on the day. Leave out
    /// for the rate a payment being changed was recorded at, where that is its own, or else for
    /// the price list's.
    #[serde(default)]
    #[ts(optional)]
    pub rate: Option<String>,
    /// A small difference to write off, as decimal text in the owed account's currency, which
    /// settles as the money does; empty for none. Leave out for what a payment being changed
    /// was recorded with, while the same money moves, or else for none.
    #[serde(default)]
    #[ts(optional)]
    pub write_off: Option<String>,
}

/// An item the drawer offers to settle.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PaymentDraftItem {
    pub item: OpenItemView,
    /// What can be settled on it, as positive decimal text.
    pub settleable: String,
    /// The share proposed, as decimal text; empty for none.
    pub share: String,
    /// The early-payment discount paying it on the date earns, as decimal text; empty for none.
    pub discount: String,
    /// The last day that discount holds.
    pub discount_until: Option<String>,
    /// Whether the share proposed takes that discount: the money then settles the rest of the
    /// item.
    pub take_discount: bool,
}

/// A receivable or payable account a payment could go through, and so the currency of what it
/// settles.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PaymentOwed {
    pub account: AccountRef,
    /// How many of the contact's items are open there that the payment could settle.
    pub items: u32,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PaymentDraftView {
    pub contact: ContactSummary,
    pub kind: PaymentKind,
    pub date: String,
    /// The money account proposed: the line's, the edited payment's, or the last one used.
    pub account: Option<AccountRef>,
    /// The money accounts to choose from.
    pub accounts: Vec<AccountRef>,
    /// The money that moved, as decimal text: the amount asked for, or what would settle
    /// everything asked for. Empty where that takes a rate and there is none, and where the
    /// amount asked for cannot be taken.
    pub amount: String,
    /// What that money is worth in the owed account's currency, as decimal text, where there is
    /// a rate to say.
    pub worth: Option<String>,
    /// The receivable or payable account it would go through.
    pub owed_account: Option<AccountRef>,
    /// That account, where the book has none in the contact's currency yet and the payment would
    /// make it.
    pub makes: Option<AccountRef>,
    /// That account's currency.
    pub currency: Option<CommodityView>,
    /// The accounts it could go through, that one among them: the one in the contact's currency
    /// first, then any other where something is open that it could settle. One payment settles
    /// items in one of them.
    pub owed_accounts: Vec<PaymentOwed>,
    pub items: Vec<PaymentDraftItem>,
    /// What the shares leave over, which stays on account, as decimal text. Empty where there
    /// is no rate to say what the money is worth.
    pub on_account: String,
    pub number: String,
    pub description: String,
    /// What is written off, as decimal text; empty for nothing.
    pub write_off: String,
    /// For money in another currency than the owed account's: what one unit of it is worth
    /// there, as decimal text, to ten places. It is the rate asked for, the one a payment being
    /// changed was recorded at, or the price list's on the date, where it has one.
    pub rate: Option<String>,
    /// Where the business keeps discounts, where it has said.
    pub discount_account: Option<AccountRef>,
    /// Where a difference typed would be written off: the account a payment being changed wrote
    /// one off to, or else where the business keeps them, where it has said.
    pub write_off_account: Option<AccountRef>,
    /// What stops a payment being recorded, such as a business that has not said where what it
    /// is owed is kept, or an amount too large to keep.
    pub problem: Option<ErrorReport>,
}

/// What ageing counts an item's days from.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum AgeBasis {
    /// The day it fell due.
    #[default]
    Due,
    /// The day it was issued or entered.
    Issued,
}

/// Which ageing to work out.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct AgeingQuery {
    pub side: InvoiceSide,
    /// At the end of this day; leave out for today.
    #[serde(default)]
    #[ts(optional)]
    pub on: Option<String>,
    #[serde(default)]
    pub basis: AgeBasis,
    /// The order of the contacts.
    #[serde(default)]
    pub sort: BusinessSort,
}

/// One contact's ageing, or a currency's totals.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct AgeingRow {
    /// The contact, by id; `None` for the totals, and for items with no contact.
    pub contact: Option<String>,
    pub contact_name: String,
    /// Five figures, as decimal text: not yet due (or issued today), 1 to 30 days, 31 to 60,
    /// 61 to 90, and over 90.
    pub buckets: Vec<String>,
    /// Credits waiting to be set against something, as decimal text, never more than nought.
    pub credit: String,
    pub total: String,
    /// The day the longest waiting of what is owed is counted from, by the basis: when it fell
    /// due, or was issued. `None` where nothing is owed.
    pub oldest: Option<String>,
}

/// The ageing of one currency's accounts.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct AgeingGroup {
    pub currency: CommodityView,
    pub rows: Vec<AgeingRow>,
    pub total: AgeingRow,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct AgeingView {
    pub side: InvoiceSide,
    pub on: String,
    pub basis: AgeBasis,
    pub sort: BusinessSort,
    /// The book's own currency first.
    pub groups: Vec<AgeingGroup>,
}

/// The figures a contact's page leads with, in the contact's own currency, or else the
/// book's. Beside every amount, how many in any other it leaves out.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ContactTiles {
    /// What they owe the business.
    pub owes_you: String,
    /// How many more of their items are open in other currencies.
    pub owes_you_other_currencies: u32,
    /// What the business owes them.
    pub you_owe: String,
    /// How many more items the business owes them for in other currencies.
    pub you_owe_other_currencies: u32,
    /// Of either, what is past due, and on how many items.
    pub overdue: String,
    pub overdue_count: u32,
    /// How many more items are past due in other currencies.
    pub overdue_other_currencies: u32,
    /// Credits of theirs waiting to be set against something, as a positive figure.
    pub credit: String,
    /// How many more credits wait in other currencies.
    pub credit_other_currencies: u32,
    pub sales_this_year: String,
    /// How many more documents sold to them this year are in other currencies.
    pub sales_other_currencies: u32,
    pub purchases_this_year: String,
    /// How many more documents bought from them this year are in other currencies.
    pub purchases_other_currencies: u32,
}

/// A contact, with what is open with them, their documents and their payments.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ContactPageView {
    pub contact: ContactSummary,
    pub currency: CommodityView,
    pub tiles: ContactTiles,
    pub open_items: Vec<OpenItemView>,
    pub documents: Vec<InvoiceSummary>,
    pub payments: Vec<PaymentSummary>,
}

/// Which payments to list, and which of them to send. A side, words or what is left over narrow
/// the list alone, and not the figures it leads with; a contact narrows both.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PaymentsQuery {
    /// Received or refunded to customers, or paid to or refunded by suppliers and employees.
    #[serde(default)]
    #[ts(optional)]
    pub side: Option<InvoiceSide>,
    /// One contact's, by id.
    #[serde(default)]
    #[ts(optional)]
    pub contact: Option<String>,
    /// Words to find in the contact's name, the number or the description.
    #[serde(default)]
    pub search: String,
    /// Only those with money not yet set against anything.
    #[serde(default)]
    pub unallocated: bool,
    /// The first payment to send, counting from 0 among those listed.
    #[serde(default)]
    pub offset: u32,
    /// How many to send from there; leave out for every one.
    #[serde(default)]
    #[ts(optional)]
    pub limit: Option<u32>,
}

/// Something a payment settles.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SettledView {
    pub allocation: String,
    pub transaction: String,
    pub invoice: Option<String>,
    pub kind: OpenItemKind,
    pub number: String,
    pub date: String,
    pub amount: String,
}

/// A payment in a list.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PaymentSummary {
    pub transaction: String,
    pub kind: PaymentKind,
    pub date: String,
    pub contact: Option<String>,
    pub contact_name: String,
    pub number: String,
    pub description: String,
    /// The money account it went through.
    pub account: Option<AccountRef>,
    /// The receivable or payable account's currency.
    pub currency: CommodityView,
    /// What it put through that account, as positive decimal text.
    pub amount: String,
    pub settled: Vec<SettledView>,
    /// What is not yet set against anything, as positive decimal text.
    pub unallocated: String,
}

/// The figures the Payments tab leads with: of every payment, not only of those listed. Amounts,
/// and the count that goes with one, are in the book's currency; beside each, how many payments
/// in other currencies it leaves out.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PaymentTiles {
    pub received_this_month: String,
    pub received_other_currencies: u32,
    pub paid_this_month: String,
    pub paid_other_currencies: u32,
    /// Payments with something not yet set against anything, and how much.
    pub unallocated_count: u32,
    pub unallocated: String,
    /// How many more there are in other currencies.
    pub unallocated_other_currencies: u32,
}

/// A window of the list of payments, with the figures the tab leads with.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PaymentsView {
    pub currency: CommodityView,
    pub tiles: PaymentTiles,
    /// How many payments the list holds: those the side and the words keep.
    pub match_count: u32,
    /// The position of the first payment sent, among those listed.
    pub offset: u32,
    /// The payments from there, newest first, as many as were asked for.
    pub payments: Vec<PaymentSummary>,
}

// ---------------------------------------------------------------------------------------
// Business reports, statements and reminders
// ---------------------------------------------------------------------------------------

/// Which business report.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
pub enum BusinessReportKind {
    /// What customers owe on a day, by contact, in buckets of how long it has waited.
    #[default]
    ReceivablesAgeing,
    /// What the business owes suppliers and employees on a day, the same way.
    PayablesAgeing,
    /// One contact's account over the dates: what was owed before, each document and payment
    /// with what was owed after it, what was owed at the end, and how long that has waited.
    ContactStatement,
    /// What each customer was invoiced over the dates, less credit notes: net, tax and total,
    /// with the costs charged on to them and what is left after those.
    SalesByCustomer,
    /// What each supplier and employee billed over the dates, less their credits.
    PurchasesBySupplier,
    /// The tax charged on sales over the dates in each jurisdiction, by tax point, with what was
    /// sold with no tax charged, by why.
    SalesTaxByJurisdiction,
    /// Sales and purchases over the dates under each tax code, by tax point: what any return
    /// is filled from, VAT included.
    TaxByCode,
    /// What each job earned and cost over the dates, and what is left.
    JobProfit,
    /// Every document issued or entered over the dates, with what of each is settled and open.
    InvoiceJournal,
}

impl BusinessReportKind {
    pub const ALL: [BusinessReportKind; 9] = [
        BusinessReportKind::ReceivablesAgeing,
        BusinessReportKind::PayablesAgeing,
        BusinessReportKind::ContactStatement,
        BusinessReportKind::SalesByCustomer,
        BusinessReportKind::PurchasesBySupplier,
        BusinessReportKind::SalesTaxByJurisdiction,
        BusinessReportKind::TaxByCode,
        BusinessReportKind::JobProfit,
        BusinessReportKind::InvoiceJournal,
    ];

    /// Its code, as an address and the command line write it.
    pub const fn code(self) -> &'static str {
        match self {
            BusinessReportKind::ReceivablesAgeing => "receivables-ageing",
            BusinessReportKind::PayablesAgeing => "payables-ageing",
            BusinessReportKind::ContactStatement => "contact-statement",
            BusinessReportKind::SalesByCustomer => "sales-by-customer",
            BusinessReportKind::PurchasesBySupplier => "purchases-by-supplier",
            BusinessReportKind::SalesTaxByJurisdiction => "sales-tax-by-jurisdiction",
            BusinessReportKind::TaxByCode => "tax-by-code",
            BusinessReportKind::JobProfit => "job-profit",
            BusinessReportKind::InvoiceJournal => "invoice-journal",
        }
    }

    pub fn from_code(code: &str) -> Option<BusinessReportKind> {
        Self::ALL
            .into_iter()
            .find(|kind| kind.code() == code.trim())
    }

    /// Whether it shows one day, rather than a span of dates.
    pub const fn is_as_of(self) -> bool {
        matches!(
            self,
            BusinessReportKind::ReceivablesAgeing | BusinessReportKind::PayablesAgeing
        )
    }
}

/// The order of rows by contact.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum BusinessSort {
    /// By name, A to Z.
    #[default]
    Name,
    /// The largest total first.
    Total,
    /// For ageing: the one whose oldest item has waited longest first.
    Oldest,
}

/// A business report, as asked for. What a report does not use is left aside.
#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct BusinessReportQuery {
    pub report: BusinessReportKind,
    /// Dates by name, as a statement's. Ageing is as of the last day. Left out with `from` and
    /// `to`: today for ageing; this financial year for the rest, but for job profit everything
    /// up to today.
    #[serde(default)]
    #[ts(optional)]
    pub preset: Option<DatePreset>,
    /// Dates given outright, as YYYY-MM-DD, in place of a preset.
    #[serde(default)]
    #[ts(optional)]
    pub from: Option<String>,
    #[serde(default)]
    #[ts(optional)]
    pub to: Option<String>,
    /// For ageing: what an item's days are counted from.
    #[serde(default)]
    pub basis: AgeBasis,
    /// For ageing and the reports by contact: the order of the rows.
    #[serde(default)]
    pub sort: BusinessSort,
    /// For the statement, whose it is; for the journal, only their documents. By id, number or
    /// name.
    #[serde(default)]
    #[ts(optional)]
    pub contact: Option<String>,
    /// For the statement: which of the contact's accounts, what they owe or what they are owed.
    /// Left out, what they owe where they are a customer. For the journal: one side only.
    #[serde(default)]
    #[ts(optional)]
    pub side: Option<InvoiceSide>,
    /// For the journal: only documents taxed under this code, by id or code. Each document's
    /// figures are then what was taxed under it and its tax, by tax point.
    #[serde(default)]
    #[ts(optional)]
    pub tax_code: Option<String>,
    /// For the journal: only documents taxed at this rate, a jurisdiction, by id or code. Each
    /// document's figures are then what was taxed at it and its tax, by tax point.
    #[serde(default)]
    #[ts(optional)]
    pub jurisdiction: Option<String>,
    /// For the journal: only sales no tax was charged on, for this reason, rather than those
    /// taxed under a code or at a rate. Each document's net is then what of it was not taxed for
    /// that reason, by tax point.
    #[serde(default)]
    #[ts(optional)]
    pub untaxed: Option<UntaxedRef>,
    /// For the journal: only documents with something under no tax code, sales and purchases
    /// alike, and whoever they are with. Each document's net is then what of it is under none,
    /// by tax point.
    #[serde(default)]
    pub no_tax_code: bool,
    /// For the journal: only documents for this job, by id, number or name.
    #[serde(default)]
    #[ts(optional)]
    pub job: Option<String>,
    /// Today, as YYYY-MM-DD. Leave out for today by the computer's clock.
    #[serde(default)]
    #[ts(optional)]
    pub today: Option<String>,
}

/// A tax code, or one of the rates codes add up, a jurisdiction, as a report names it.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct TaxLink {
    pub id: String,
    pub code: String,
    pub name: String,
}

/// A business report, worked out.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct BusinessReportView {
    pub report: BusinessReportKind,
    /// The dates it covers: from, left out where it is as of one day, or covers everything up
    /// to the last; and to.
    pub from: Option<String>,
    pub to: String,
    pub today: String,
    /// The month and day the financial year starts on, as MM-DD.
    pub year_start: String,
    /// The book's own currency.
    pub currency: CommodityView,
    pub basis: AgeBasis,
    pub sort: BusinessSort,
    /// The contact asked for, as understood.
    pub contact: Option<ContactSummary>,
    pub side: Option<InvoiceSide>,
    pub tax_code: Option<TaxLink>,
    /// The rate asked for, a jurisdiction, as understood.
    pub jurisdiction: Option<TaxLink>,
    /// Why no tax was charged on the sales asked for, as understood.
    pub untaxed: Option<UntaxedReason>,
    /// Whether it lists only what is under no tax code.
    pub no_tax_code: bool,
    pub job: Option<JobLink>,
    pub body: BusinessReportBody,
}

/// What a business report shows.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum BusinessReportBody {
    Ageing(AgeingView),
    Statement(StatementReport),
    ByContact(ByContactReport),
    SalesTax(SalesTaxReport),
    TaxByCode(TaxByCodeReport),
    JobProfit(JobProfitReport),
    Journal(JournalReport),
    /// A statement waiting for its contact to be chosen.
    ChooseContact,
}

/// One contact's account over the dates.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct StatementReport {
    pub contact: ContactSummary,
    pub side: InvoiceSide,
    /// One for each of their accounts on that side with anything in it by the last day: the one
    /// in their own currency first.
    pub accounts: Vec<StatementAccount>,
}

/// One account of a contact's statement. Figures read as the side owes them: on sales, what
/// the contact owes the business; on purchases, what the business owes them.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct StatementAccount {
    pub account: AccountRef,
    pub currency: CommodityView,
    /// What was owed at the end of the day before the first.
    pub before: String,
    pub lines: Vec<StatementLine>,
    /// What was owed at the end of the last day.
    pub after: String,
    /// What was open at the end of the last day, in ageing's five buckets by due date, and
    /// credits waiting to be set against something, never more than nought.
    pub buckets: Vec<String>,
    pub credit: String,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct StatementLine {
    pub transaction: String,
    pub date: String,
    pub kind: OpenItemKind,
    /// The document that holds it, by id, where one does.
    pub invoice: Option<String>,
    /// The document's number, or the transaction's own.
    pub number: String,
    /// What the transaction says, where it says more than whom it is with.
    pub description: String,
    /// When a document asking for money fell due.
    pub due: Option<String>,
    /// What it added to what was owed, or took off it.
    pub amount: String,
    /// What was owed after it.
    pub balance: String,
    /// What of it was still open at the end of the last day.
    pub open: String,
}

/// Documents over the dates, added up by contact: sales by customer, or purchases by supplier.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ByContactReport {
    pub side: InvoiceSide,
    /// One for each currency, the book's own first.
    pub groups: Vec<ByContactGroup>,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ByContactGroup {
    pub currency: CommodityView,
    pub rows: Vec<ByContactRow>,
    pub total: ByContactRow,
}

/// One contact's documents, or the totals. Credits count against what was invoiced or billed.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ByContactRow {
    /// `None` for the totals.
    pub contact: Option<ContactLink>,
    pub documents: u32,
    pub net: String,
    pub tax: String,
    pub total: String,
    /// For sales: the costs on bills and vouchers dated in the dates that are marked to charge
    /// on to the customer, before tax, and the net less them. `None` on purchases.
    pub costs: Option<String>,
    pub margin: Option<String>,
}

/// Tax charged on sales, by jurisdiction.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SalesTaxReport {
    /// One for each currency, the book's own first.
    pub groups: Vec<SalesTaxGroup>,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SalesTaxGroup {
    pub currency: CommodityView,
    /// Each rate tax was charged at, in the order of the codes it is part of.
    pub jurisdictions: Vec<JurisdictionRow>,
    /// What was sold with no tax charged, by why.
    pub untaxed: Vec<UntaxedRow>,
    /// What tax was charged on, each line once however many jurisdictions taxed it.
    pub taxable: String,
    /// What was sold with no tax charged.
    pub untaxed_total: String,
    /// Everything sold: the two together.
    pub sales: String,
    /// All the tax charged.
    pub tax: String,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct JurisdictionRow {
    pub rate: TaxLink,
    /// The rates it charged over the dates, in percent as decimal text, each once.
    pub percents: Vec<String>,
    /// What it taxed, and the tax.
    pub taxable: String,
    pub tax: String,
    pub documents: u32,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct UntaxedRow {
    pub reason: UntaxedReason,
    pub amount: String,
    pub documents: u32,
}

/// Why no tax was charged on a sale.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum UntaxedReason {
    /// The customer is exempt, for the reason their contact gives: a pack's code such as
    /// `resale`, or words typed.
    Exemption { reason: String },
    /// The line's tax code charges nothing.
    Code { code: TaxLink },
    /// The line has no tax code.
    NoCode,
}

/// Why no tax was charged on the sales to list.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum UntaxedRef {
    /// The customer is exempt, for this reason as their contact gives it.
    Exemption { reason: String },
    /// The line's tax code, by id or code, charges nothing.
    Code { code: String },
    /// The line has no tax code.
    NoCode,
}

/// Sales and purchases under each tax code.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct TaxByCodeReport {
    /// One for each currency, the book's own first.
    pub groups: Vec<TaxByCodeGroup>,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct TaxByCodeGroup {
    pub currency: CommodityView,
    pub rows: Vec<TaxByCodeRow>,
    pub total: TaxByCodeRow,
}

/// One code's figures, lines under no code, or the totals.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct TaxByCodeRow {
    /// `None` for lines under no code, and for the totals.
    pub code: Option<TaxLink>,
    /// Whether it is the totals.
    pub total: bool,
    pub sales_net: String,
    pub sales_tax: String,
    pub purchases_net: String,
    pub purchases_tax: String,
    /// Of the tax on purchases, what is reclaimed: kept in an account of its own rather than
    /// counted as part of what they cost.
    pub reclaimed: String,
}

/// What each job earned and cost, in the book's currency.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct JobProfitReport {
    pub rows: Vec<JobProfitRow>,
    pub total: JobProfitRow,
    /// Documents in other currencies, left out of the figures.
    pub other_currencies: u32,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct JobProfitRow {
    /// `None` for the totals.
    pub job: Option<JobLink>,
    pub contact: Option<ContactLink>,
    /// Whether new documents and costs may still name it.
    pub open: bool,
    /// Invoices less credit notes, before tax.
    pub income: String,
    /// Bills and vouchers less suppliers' credits, before tax.
    pub costs: String,
    pub margin: String,
}

/// Every document over the dates.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct JournalReport {
    /// Whether each document's net and tax are its part under the tax code or jurisdiction
    /// asked for, or what of it was not taxed, by tax point, rather than its own. Its total, and
    /// what of it was settled and open, are always its own.
    pub by_tax: bool,
    /// One for each currency, the book's own first.
    pub groups: Vec<JournalGroup>,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct JournalGroup {
    pub currency: CommodityView,
    pub rows: Vec<JournalRow>,
    pub total: JournalTotals,
}

/// One document. Credit notes and suppliers' credits count against the rest, so their figures
/// are below nought.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct JournalRow {
    pub invoice: InvoiceLink,
    pub contact: ContactLink,
    /// The day tax fell due on it: its date of supply, or its own date.
    pub tax_point: String,
    pub net: String,
    pub tax: String,
    pub total: String,
    /// What of it was set against payments and credits by the end of the last day, and what
    /// was still open then.
    pub settled: String,
    pub open: String,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct JournalTotals {
    pub documents: u32,
    pub net: String,
    pub tax: String,
    pub total: String,
    pub settled: String,
    pub open: String,
}

/// Who is owed reminding on a day.
#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct RemindersQuery {
    /// The day the letters would be dated, as YYYY-MM-DD: what is overdue at its end. Leave out
    /// for today.
    #[serde(default)]
    #[ts(optional)]
    pub on: Option<String>,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct RemindersView {
    pub on: String,
    /// Each customer with something overdue, in each currency they owe it in, the longest
    /// overdue first.
    pub due: Vec<ReminderDue>,
    /// Every reminder sent, the latest first.
    pub sent: Vec<ReminderSent>,
}

/// A customer's overdue documents in one currency, and the reminder due next.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ReminderDue {
    pub contact: ContactLink,
    pub currency: CommodityView,
    /// The overdue documents, the longest overdue first.
    pub items: Vec<OverdueItem>,
    pub total: String,
    /// Credits of theirs in the currency waiting to be set against something, never more
    /// than nought: worth setting against what is overdue before reminding them.
    pub credit: String,
    /// 1 for a first reminder, 2 for a second, 3 for a final notice.
    pub level: u8,
    /// The latest reminder that listed any of these documents.
    pub last: Option<ReminderSent>,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct OverdueItem {
    pub invoice: InvoiceLink,
    pub due: String,
    /// How many days past due it is on the day.
    pub days: u32,
    /// What is still open on it.
    pub open: String,
}

/// A reminder sent.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ReminderSent {
    pub id: String,
    pub contact: ContactLink,
    pub date: String,
    pub level: u8,
    pub currency: CommodityView,
    pub total: String,
    /// How many documents it listed.
    pub items: u32,
    /// The letter as it was sent, a filed document.
    pub letter: Option<String>,
}

/// Sends a customer a reminder of what is overdue: the letter is made, kept with the book as a
/// filed document, and recorded, so that undoing it asks first.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SendReminder {
    /// The customer, by id, number or name.
    pub contact: String,
    /// The currency of what is overdue, by code; leave out for the only one, or the
    /// customer's own.
    #[serde(default)]
    #[ts(optional)]
    pub currency: Option<String>,
    /// The day the letter is dated, as YYYY-MM-DD; leave out for today.
    #[serde(default)]
    #[ts(optional)]
    pub on: Option<String>,
}

/// A reminder sent, with its letter.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SentReminder {
    pub id: String,
    /// The letter kept, a filed document whose original is the file.
    pub copy: String,
    pub file_name: String,
    pub media_type: String,
    pub level: u8,
}

/// A statement of account as a letter to send the contact, set as a PDF in their language.
#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct StatementLetterQuery {
    /// The contact, by id, number or name.
    pub contact: String,
    #[serde(default)]
    #[ts(optional)]
    pub side: Option<InvoiceSide>,
    /// Which of their accounts, by its currency's code; leave out for the one in their own
    /// currency, or the first.
    #[serde(default)]
    #[ts(optional)]
    pub currency: Option<String>,
    #[serde(default)]
    #[ts(optional)]
    pub preset: Option<DatePreset>,
    #[serde(default)]
    #[ts(optional)]
    pub from: Option<String>,
    #[serde(default)]
    #[ts(optional)]
    pub to: Option<String>,
    #[serde(default)]
    #[ts(optional)]
    pub today: Option<String>,
}

/// What a letter says, every word and figure written out in its language: a statement of
/// account or a reminder. The template is given it as JSON, to set.
#[derive(Clone, PartialEq, Eq, Debug, Serialize)]
pub struct LetterPrint {
    /// What the PDF keeps as its own id, so the same letter always makes the same file.
    pub id: String,
    /// The letter's date as `YYYY-MM-DD`, the PDF's date.
    pub date: String,
    /// `en` or `de`.
    pub language: String,
    /// `statement`, `reminder`, `second_reminder` or `final_notice`.
    pub kind: String,
    /// `a4`, or `us-letter` for a business in a country that uses it.
    pub paper: String,
    pub title: String,
    /// Where the template finds the business's logo; none without one.
    pub logo: Option<String>,
    pub seller: PrintedParty,
    pub buyer: PrintedParty,
    /// The line over the address in a window envelope.
    pub return_address: String,
    /// Its date and the customer's number, each with its label.
    pub facts: Vec<PrintedFact>,
    /// What comes before the table, a paragraph each.
    pub opening: Vec<String>,
    /// The table's heads, for each whether it holds figures, and which one takes the room
    /// the rest leave, counted from nought.
    pub heads: Vec<String>,
    pub figures: Vec<bool>,
    pub wide: u32,
    pub rows: Vec<LetterRow>,
    /// The figures under the table, such as what is owed.
    pub totals: Vec<PrintedTotal>,
    /// How long what is owed has waited, in ageing's buckets, each with its label, under a
    /// heading; empty for none.
    pub ageing_title: String,
    pub ageing: Vec<PrintedFact>,
    /// What comes after the table, a paragraph each.
    pub closing: Vec<String>,
    /// The account to pay into, each with its label.
    pub bank: Vec<PrintedFact>,
    /// How it ends, and who it is from.
    pub sign_off: String,
    pub signer: String,
    pub footer: Vec<PrintedFact>,
    /// How each page is numbered, with `{page}` and `{pages}` to fill.
    pub page: String,
}

/// One row of a letter's table.
#[derive(Clone, PartialEq, Eq, Debug, Serialize)]
pub struct LetterRow {
    pub cells: Vec<String>,
    /// A row that stands out, such as the balance brought forward.
    pub strong: bool,
}
