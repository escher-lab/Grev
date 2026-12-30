use std::collections::BTreeMap;

use grev_business::{ExactError, FiguresError, PatternError, TermsError};
use grev_domain::{
    AccountError, AmountError, BudgetError, CommodityError, ErrorCode, IdParseError, PeriodError,
    PriceError, RateError, RecurrenceError, TransactionError,
};
use grev_store::StoreError;

use crate::api::{AccountUse, ErrorReport, OpenItemKind};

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
    #[error(transparent)]
    Recurrence(#[from] RecurrenceError),
    #[error(transparent)]
    Budget(#[from] BudgetError),
    #[error(transparent)]
    Period(#[from] PeriodError),
    #[error(transparent)]
    Price(#[from] PriceError),
    #[error(transparent)]
    Rate(#[from] RateError),
    #[error(transparent)]
    Terms(#[from] TermsError),
    #[error(transparent)]
    Pattern(#[from] PatternError),
    #[error(transparent)]
    Exact(#[from] ExactError),
    #[error(transparent)]
    Figures(#[from] FiguresError),

    #[error("a book needs a name")]
    BookNameRequired,
    #[error("`{code}` is not a currency this version knows")]
    UnknownCurrency { code: String },
    #[error("this folder holds a database with no book in it")]
    MissingBook,
    #[error("no book is open")]
    NoBookOpen,
    /// `reason` is as [`StoreError::hindrance`] has it, or `inside` for a folder that is the
    /// book's own.
    #[error("copies of the book cannot be kept in `{folder}`: {reason}")]
    BackupPlace {
        folder: String,
        reason: &'static str,
    },
    /// `reason` is as [`StoreError::hindrance`] has it, or `inside` for a folder that is the
    /// book's own, or `here` for the one that the book is in already.
    #[error("the book could not be moved to `{folder}`: {reason}")]
    MoveFailed {
        folder: String,
        reason: &'static str,
    },
    /// `reason` is as [`StoreError::hindrance`] has it, or `inside` for a folder that is the
    /// book's own.
    #[error("the book could not be taken out into `{folder}`: {reason}")]
    ExportFailed {
        folder: String,
        reason: &'static str,
    },
    #[error("there is no copy called `{name}`")]
    BackupNotFound { name: String },
    #[error("`{folder}` holds copies of a book, and is no book itself")]
    OnlyCopies { folder: String },
    #[error("`{folder}` is on a network, where a book cannot be kept")]
    PlaceNetwork { folder: String },
    #[error("`{folder}` is cleared when the app is removed, so no book can be kept in it")]
    PlaceReserved { folder: String },
    #[error("nobody chose `{folder}` since the app was started")]
    PlaceNotChosen { folder: String },
    #[error("the settings kept on this computer could not be written: {why}")]
    SettingsNotKept { why: String },
    #[error("the book's check was stopped before it was done")]
    Stopped,
    /// `reason` is [`AppError::OFFLINE`] or [`AppError::NO_FILE`], and `number` what the system gave
    /// for it.
    #[error("the new versions of Grev could not be reached: {reason}")]
    UpdateUnreachable {
        reason: &'static str,
        number: Option<i64>,
    },
    #[error("the new version is not signed with the key that Grev checks new versions against")]
    UpdateRefused,
    /// `with` is what goes on: `making`, `moving`, `taking_out` or `checking`.
    #[error("Grev cannot be replaced while something goes on: {with}")]
    UpdateBusy { with: &'static str },
    #[error("the installer of the new version could not be started: {why}")]
    UpdateNotStarted { why: String },
    #[error("`{chart}` is not a chart of accounts this version has")]
    UnknownChart { chart: String },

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
    #[error("`{account}` is closed, so nothing new can go into it until it is reopened")]
    AccountClosed { account: String },
    #[error("`{account}` cannot go into itself, nor into an account inside it")]
    AccountLoop { account: String },
    #[error("accounts can be at most {most} deep")]
    AccountTooDeep { most: usize },
    #[error("`{account}` is in use, so its type and its currency stay as they are")]
    AccountFixed { account: String },
    #[error("{}", account_in_use_words(account, uses, why))]
    AccountInUse {
        account: String,
        /// Each kind of use with how many.
        uses: Vec<(AccountUse, u64)>,
        /// What they are in the way of: `delete`, `close`, or `group`, to only group others.
        why: &'static str,
    },
    #[error("`{account}` still holds {balance} {commodity}, so it cannot be closed yet")]
    AccountNotEmpty {
        account: String,
        /// As a person reads it: what is held, or what is owed.
        balance: String,
        commodity: String,
    },
    #[error("{}", account_opening_words(account, why))]
    AccountOpening {
        account: String,
        /// `group`, `kind` or `security`: what about the account keeps it from opening with a
        /// balance.
        why: &'static str,
    },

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
    Import(#[from] grev_import::ImportError),
    #[error(
        "after importing, `{account}` did not hold the balance the file gives it, so the import was abandoned"
    )]
    ImportMismatch { account: String },

    #[error(transparent)]
    Statement(#[from] grev_import::statement::StatementError),
    #[error("the file is {size} bytes, more than the {limit} a statement may be")]
    StatementTooLarge { size: usize, limit: usize },
    #[error("the file's content did not arrive as base64")]
    StatementEncoding,
    #[error("the CSV layout does not yet say where the dates and amounts are")]
    LayoutIncomplete,
    #[error("the file is in {file}, but `{account}` holds {commodity}")]
    CurrencyMismatch {
        file: String,
        account: String,
        commodity: String,
    },
    #[error("`{account}` only groups other accounts, so nothing can be imported into it")]
    ImportIntoPlaceholder { account: String },
    #[error("there is no statement line {id}")]
    LineNotFound { id: String },
    #[error("the line from `{payee}` is no longer waiting in the inbox")]
    LineNotWaiting { payee: String },
    #[error("the line from `{payee}` is not one that was put aside")]
    LineNotDismissed { payee: String },
    #[error("the line from `{payee}` needs an account before it can be entered")]
    NeedsAccount { payee: String },
    #[error("`{account}` holds another commodity than the line's account")]
    OtherCommodity { account: String },
    #[error("a line cannot be entered against the account it came from")]
    SameAccount,
    #[error("that transaction does not move {amount} in `{account}`, as the line does")]
    MatchAmount { account: String, amount: String },
    #[error("that transaction is already matched to another line")]
    MatchTaken,
    #[error("there is no rule {id}")]
    RuleNotFound { id: String },
    #[error("a rule needs a condition")]
    RuleConditionRequired,
    #[error("these terms of the condition could not be understood: {}", terms.join(", "))]
    RuleConditionUnclear { terms: Vec<String> },
    #[error("there is no CSV layout {id}")]
    LayoutNotFound { id: String },
    #[error("a CSV layout needs a name")]
    LayoutNameRequired,
    #[error("the statement and what is ticked differ by {difference} {commodity}")]
    NotBalanced {
        /// Signed the way a person reads the account's balance: positive when the statement
        /// shows more than what is ticked comes to.
        difference: String,
        commodity: String,
    },
    #[error("the statement date is before the latest reconciliation, on {latest}")]
    ReconcileBeforeLatest { latest: String },
    #[error("there is no split {id}")]
    SplitNotFound { id: String },
    #[error("a split ticked is not in `{account}`")]
    SplitElsewhere { account: String },
    #[error("a split ticked was reconciled already")]
    SplitReconciledAlready,
    #[error("there is no reconciliation {id}")]
    ReconciliationNotFound { id: String },
    #[error("only an account's latest reconciliation can be reopened; that is the one on {latest}")]
    NotLatestReconciliation { latest: String },
    #[error("the difference cannot be posted to the account being reconciled")]
    AdjustmentSameAccount,
    #[error("`{account}` holds another commodity than the account being reconciled")]
    AdjustmentOtherCommodity { account: String },
    #[error("there is no schedule {id}")]
    ScheduleNotFound { id: String },
    #[error("a schedule needs a description")]
    ScheduleDescriptionRequired,
    #[error("a schedule needs at least two splits")]
    ScheduleSplitsRequired,
    #[error("`{account}` holds another commodity than the schedule's currency")]
    ScheduleOtherCommodity { account: String },
    #[error("the next date of `{description}` is {next}, not {date}")]
    ScheduleNotNext {
        description: String,
        date: String,
        next: String,
    },
    #[error("`{description}` has ended; it has no more dates")]
    ScheduleEnded { description: String },
    #[error("`{description}` has {expected} splits, so it takes {expected} amounts")]
    ScheduleAmounts {
        description: String,
        expected: usize,
    },
    #[error("there is no budget {id}")]
    BudgetNotFound { id: String },
    #[error("`{report}` is not a report this version knows")]
    ReportNotFound { report: String },
    #[error("a saved report needs a name")]
    ReportNameRequired,
    #[error("a report is already saved as `{name}`")]
    ReportNameTaken { name: String },
    #[error("`{name}` was saved by a later version of Grev, which this one cannot read")]
    NewerDefinition { name: String },
    #[error("`{text}` is not something entries can be grouped by")]
    ExploreDimension { text: String },
    #[error("`{name}` stays the kind of report it was saved as")]
    ReportKindFixed { name: String },
    #[error("a tax line needs a name")]
    TaxLineNameRequired,
    #[error("reports cannot be made into files here")]
    PrinterMissing,
    #[error("the file could not be made: {detail}")]
    PrintFailed { detail: String },
    #[error("a PDF takes at most {most} rows, and this report has {rows}")]
    TooLongToPrint { rows: usize, most: usize },
    #[error("a budget needs a name")]
    BudgetNameRequired,
    #[error("`{text}` is not a month; write it as YYYY-MM")]
    BudgetMonth { text: String },
    #[error("the budget has {expected} periods, so it takes {expected} amounts or none")]
    BudgetAmounts { expected: u16 },
    #[error("there is no document {id}")]
    DocumentNotFound { id: String },
    #[error("a reconciliation keeps one statement, so give it one file")]
    OneStatementPerReconciliation,
    #[error("the original of `{title}` is not in the book's documents folder")]
    OriginalMissing { title: String },
    #[error("the document has no such page read")]
    PageNotFound,
    #[error("the cache of what documents say could not be opened: {detail}")]
    Cache { detail: String },
    #[error("no document can be read, as the reading helper cannot be locked in: {why}")]
    ReaderNotLocked { why: String },
    #[error("`{account}` holds another commodity than the document's currency")]
    DocumentOtherCommodity { account: String },
    #[error("a transaction for a document needs two different accounts")]
    DocumentSameAccount,
    #[error("a transaction for a document needs an amount above nothing")]
    DocumentAmountRequired,
    #[error("`{file_name}` was not kept: {code}")]
    FileRefused {
        /// Why: `document.unsupported`, `document.too_large`, `document.empty` or
        /// `document.not_base64`.
        code: &'static str,
        file_name: String,
    },
    #[error("the book already holds this file, as `{title}`")]
    DocumentDuplicate { title: String },
    #[error("`{title}` has already been replaced by a newer version")]
    DocumentSuperseded { title: String },
    #[error("`{title}` is kept until {date}, one of {count} documents asked for that are kept")]
    DocumentRetained {
        /// The first document held, and the first day it may go.
        title: String,
        date: String,
        /// How many of those asked for are held.
        count: u32,
        /// Whether it was to be sent back to review, rather than deleted.
        returning: bool,
    },
    #[error("a keeping period is from 1 to 100 years, not {years}")]
    RetentionYears { years: u32 },
    #[error("`{title}` still holds this original")]
    OriginalInUse { title: String },

    #[error("the book already has a security `{code}` on `{exchange}`")]
    SecurityCodeTaken { code: String, exchange: String },
    #[error("`{code}` cannot be deleted: {accounts} accounts hold it and {prices} prices name it")]
    SecurityInUse {
        code: String,
        accounts: u64,
        prices: u64,
    },
    #[error("`{code}` is held already, so its decimal places cannot change")]
    SecurityPlacesFixed { code: String },
    #[error("`{reference}` is not a security in this book")]
    SecurityNotFound { reference: String },
    #[error("a security or currency cannot be priced in itself")]
    PriceSameCommodity,
    #[error("`{code}` is not a currency, so nothing can be priced in it")]
    PriceNotInCurrency { code: String },
    #[error("there is no such price")]
    PriceNotFound,
    #[error("the file does not say what its prices are of, so a security needs choosing")]
    PricesNoCommodity,
    #[error("the file gives no prices that can be brought in")]
    PricesEmpty,
    #[error("only prices fetched from EODHD or the European Central Bank are stored this way")]
    PricesNotFetched,

    #[error("`{account}` does not hold a security")]
    TradeNotSecurity { account: String },
    #[error("`{account}` holds a security, so money cannot come from it or go to it")]
    TradeCashAccount { account: String },
    #[error("`{account}` does not hold {currency}, the currency of the trade's money")]
    TradeCurrency { account: String, currency: String },
    #[error("the trade needs {}", needed_words(field))]
    TradeNeeds {
        /// `shares`, `price`, `total`, `cash`, `equity`, `income`, `withheld_account` or
        /// `to_account`.
        field: &'static str,
    },
    #[error("{}", amount_words(field))]
    TradeAmount {
        /// `shares`, `price`, `total`, `fees` or `withheld`.
        field: &'static str,
    },
    #[error("the fees are more than the sale brings")]
    TradeFees,
    #[error("the shares cannot have been bought after the trade's date")]
    TradeAcquired,
    #[error("the account holds {held} shares then, fewer than the {selling} it would give up")]
    TradeShares { held: String, selling: String },
    #[error("the lots chosen come to {chosen} shares, more than the {selling} being sold")]
    TradeLots { chosen: String, selling: String },
    #[error("a lot chosen is not held then, or holds fewer shares than were chosen from it")]
    TradeLotsUnmet,
    #[error("`{account}` does not choose its lots, so none can be chosen for it")]
    TradeLotsNotChosen { account: String },
    #[error(
        "shares can only move to another account holding the same security, and `{account}` does not"
    )]
    TradeMoveAccount { account: String },
    #[error("the transaction {id} was not entered as a trade")]
    TradeNotATrade { id: String },
    #[error("a ratio is two whole numbers above nought: new shares for old, such as 2 for 1")]
    TradeRatio,
    #[error("`{account}` holds no shares then")]
    TradeNothingHeld { account: String },
    #[error(
        "the new shares must go to an account holding another security, and `{account}` does not"
    )]
    TradeOtherSecurity { account: String },
    #[error("the part of the cost that passes is a percentage above nought and at most 100")]
    TradeCostShare,
    #[error("the transaction is marked as a {kind}, which only entering it again can change")]
    TradeMarkKept { kind: String },
    #[error("the transaction does not have the shape of a {kind}")]
    TradeMarkShape {
        /// `split`, `merger`, `spin_off` or `move`.
        kind: &'static str,
    },
    #[error("`{account}` holds no security, so it has no way of working out cost")]
    InvestmentsMethod { account: String },
    #[error("only an income account can receive realized gains, and `{account}` is not one")]
    InvestmentsGainsAccount { account: String },

    #[error("what {role} accounts hold must be kept in {kind} account, and `{account}` is not one")]
    BusinessAccountKind {
        /// `receivable`, `payable`, `discount_allowed`, `discount_received` or `write_off`.
        role: &'static str,
        /// `an asset`, `a liability`, `an expense`, `an income` or `an income or expense`, for
        /// the English message.
        kind: &'static str,
        account: String,
    },
    #[error("the business needs a name")]
    BusinessNameRequired,
    #[error(
        "what {role} accounts hold must be kept in the book's own currency, and `{account}` is not"
    )]
    BusinessAccountCurrency {
        /// `receivable` or `payable`.
        role: &'static str,
        account: String,
    },
    #[error("`{account}` already holds what is owed, so no other account can take its place")]
    BusinessAccountInUse {
        /// `receivable` or `payable`.
        role: &'static str,
        account: String,
    },
    #[error("installing a tax pack needs an account for the tax charged on sales")]
    TaxPackSalesAccount,
    #[error("documents can be written in English (en) or German (de), not `{language}`")]
    BusinessLanguage { language: String },
    #[error("`{iban}` is not a valid IBAN: its check digits do not fit the rest of it")]
    IbanInvalid { iban: String },
    #[error("a contact needs a name")]
    ContactNameRequired,
    #[error("a contact must be a customer, a supplier or an employee")]
    ContactRoleRequired,
    #[error("another contact already has {role} number `{number}`")]
    ContactNumberTaken {
        /// `customer`, `supplier` or `employee`.
        role: &'static str,
        number: String,
    },
    #[error("`{name}` is named by {uses} records, so it can only be made inactive")]
    ContactInUse { name: String, uses: u64 },
    #[error("`{reference}` is not a contact in this book")]
    ContactNotFound { reference: String },
    #[error("terms need a name")]
    TermsNameRequired,
    #[error(
        "`{name}` are named by {uses} contacts or the business, so they can only be made inactive"
    )]
    TermsInUse { name: String, uses: u64 },
    #[error("`{reference}` are not terms in this book")]
    TermsNotFound { reference: String },
    #[error("a tax code or rate needs a code")]
    TaxCodeRequired,
    #[error("the book already has a tax code `{code}`")]
    TaxCodeTaken { code: String },
    #[error("the book already has a tax rate `{code}`")]
    TaxRateCodeTaken { code: String },
    #[error("tax rate `{code}` has two values from {date}")]
    TaxValueDateTaken { code: String, date: String },
    #[error("tax rate `{code}` needs a value from some date")]
    TaxValueRequired { code: String },
    #[error("`{category}` is not an e-invoice tax category (S, Z, E, AE, K, G, O, L or M)")]
    TaxCategory { category: String },
    #[error("`{code}` is named by {uses} records, so it can only be made inactive")]
    TaxInUse { code: String, uses: u64 },
    #[error("`{reference}` is not a tax code or rate in this book")]
    TaxNotFound { reference: String },
    #[error("Grev has no tax pack `{pack}`")]
    TaxPackUnknown { pack: String },
    #[error("the {pack} tax pack has nothing called `{choice}`")]
    TaxPackChoice { pack: String, choice: String },
    #[error("a pack whose tax is reclaimed needs an account for the tax paid on purchases")]
    TaxPackPurchasesAccount,
    #[error(
        "the file of tax rates cannot be read: the columns for codes and rates must be chosen, and a date for when they take effect"
    )]
    TaxRatesUnreadable,
    #[error("a series that starts again each year must write the year, as {{year}} or {{yy}}")]
    SeriesYearMissing,
    #[error("a series needs a name")]
    SeriesNameRequired,
    #[error("`{reference}` is not a series in this book")]
    SeriesNotFound { reference: String },

    #[error("the business must be set up before it can issue or enter documents")]
    BusinessNotSetUp,
    #[error("`{reference}` is not a document in this book")]
    InvoiceNotFound { reference: String },
    #[error(
        "more than one document is numbered {reference}: {documents}. Say which, such as `{example}`"
    )]
    InvoiceAmbiguous {
        reference: String,
        /// Each as its kind, its number and its contact.
        documents: String,
        /// How to ask for the first of them, such as `bill 000001`.
        example: String,
    },
    #[error("{number} has been issued or entered, so it can no longer be changed")]
    InvoiceNotDraft { number: String },
    #[error("{number} keeps its number, so it cannot be deleted; enter it again")]
    InvoiceNumbered { number: String },
    #[error("this document is still a draft")]
    InvoiceNotIssued,
    #[error("a document needs a line before it can be issued or entered")]
    InvoiceNoLines,
    #[error("`{name}` is not a {role}, so this document cannot be with them")]
    InvoiceContact {
        name: String,
        /// `customer`, `supplier` or `employee`.
        role: &'static str,
    },
    #[error("the business has no {role} account in {currency} yet: name one in its details")]
    InvoiceAccount {
        /// `receivable` or `payable`.
        role: &'static str,
        currency: String,
    },
    #[error("line {line} cannot be: {}", line_words(why))]
    InvoiceLine {
        line: u32,
        /// What is wrong with it, as a code: price, quantity, discount, account, account_kind,
        /// tax_side, period, card or figure.
        why: &'static str,
    },
    #[error("only {wanted} can be dealt with that way")]
    InvoiceKindWrong {
        /// `an invoice`, `a draft credit note`, `a bill, credit or voucher`, for the message;
        /// the code is in `kind`.
        wanted: &'static str,
        kind: &'static str,
    },
    #[error("a credit must be of an issued document of the same kind and contact")]
    InvoiceCredits,
    #[error("{number} is in {wanted}, so a credit of it must be too, not in {currency}")]
    InvoiceCreditCurrency {
        number: String,
        /// The credit's own currency.
        currency: String,
        /// The currency of what it credits.
        wanted: String,
    },
    #[error("{}", credit_words(number, credit, open, why))]
    InvoiceCreditExceeds {
        number: String,
        credit: String,
        open: String,
        /// `more` than is open, or `way`: it would add to what is open, not take from it.
        why: &'static str,
    },
    #[error("there is no rate from {from} to {to} on {date}, so one must be typed")]
    InvoiceRate {
        from: String,
        to: String,
        date: String,
    },
    #[error("tax code `{code}` has no rate on {date}")]
    TaxNoRate { code: String, date: String },
    #[error(
        "tax code `{code}` charges a fixed amount or takes a percentage off, as GnuCash's tax \
         tables can. Grev keeps it for what it was charged on, and cannot work it out for \
         anything new"
    )]
    TaxFixedAmount { code: String },
    #[error("tax rate `{code}` has no account for the tax on {side}")]
    TaxAccountRequired {
        code: String,
        /// `sales` or `purchases`.
        side: &'static str,
    },
    #[error("something is allocated to {number}, so it can no longer be reopened")]
    BillAllocated { number: String },
    #[error(
        "{} charges costs from this document on, so it can no longer be reopened",
        charged_words(number, *draft)
    )]
    BillCharged {
        /// The invoice that charges them: its number, or for a draft none.
        number: String,
        draft: bool,
    },
    #[error("{number} holds this transaction, so it can only change through the document")]
    TransactionLocked { kind: String, number: String },
    #[error("{number} was entered from this document, or sent as it, so it stays with it")]
    InvoiceDocumentKept { number: String },
    #[error("undoing this takes back {detail}, which has gone out; it must be confirmed")]
    UndoSent { detail: String },

    #[error("{}", payment_words(why))]
    PaymentAmount {
        /// What is wrong, as a code: positive, share, discount or write_off.
        why: &'static str,
    },
    #[error("more would be set against {} than the {open} still open on it", kind.named(number, date))]
    PaymentExceeds {
        /// The item: what it is, its number, which a payment may have none of, and its day.
        kind: OpenItemKind,
        number: String,
        date: String,
        open: String,
    },
    #[error("the shares come to {shared}, more than the {paid} the payment settles")]
    PaymentShares { shared: String, paid: String },
    #[error("{}", payment_account_words(why))]
    PaymentAccount {
        /// What is wrong, as a code: money, owed, discount, write_off or ambiguous.
        why: &'static str,
        account: String,
    },
    #[error("`{name}` is not a {role}, so this payment cannot be with them")]
    PaymentContact {
        name: String,
        /// `customer` or `supplier`.
        role: &'static str,
    },
    #[error("`{item}` is not open with this contact in this account")]
    PaymentItem { item: String },
    #[error("the statement line is {amount} in {account}, so the payment must be too")]
    PaymentLine { account: String, amount: String },
    #[error("`{reference}` is not a payment in this book")]
    PaymentNotFound { reference: String },
    #[error("`{id}` is not an allocation in this book")]
    AllocationNotFound { id: String },
    #[error("{number} credits that document, so the two stay set against each other")]
    AllocationKept { number: String },
    #[error("something is set against this transaction: free it from {numbers} first")]
    TransactionAllocated { numbers: String },
    #[error("the line from {payee} goes to an account for what is owed, so it needs a contact")]
    InboxNeedsContact { payee: String },
    #[error("the template could not set the document: {detail}")]
    PrintTemplate { detail: String },
    #[error(
        "the logo, {title}, is not a picture a document can show: use a PNG, JPEG, GIF or WebP"
    )]
    BusinessLogo { title: String },
    #[error("{}", einvoice_missing_words(format, kind, fields, kept))]
    EinvoiceMissing {
        /// `factur_x` or `xrechnung`.
        format: &'static str,
        /// `invoice` or `credit_note`.
        kind: &'static str,
        /// What is missing and can still be given, each as a code such as `seller_phone` or
        /// `tax_reason:DE-RC`.
        fields: Vec<String>,
        /// What an issued document went out without. It keeps the details it was issued with,
        /// so giving them now changes only the documents issued after.
        kept: Vec<String>,
    },
    #[error(
        "tax code {code} cannot go on an e-invoice: {}",
        einvoice_tax_words(why)
    )]
    EinvoiceTaxCode { code: String, why: &'static str },
    #[error(
        "the {} Grev wrote did not read back as the document says ({field}), so it was not kept",
        einvoice_name(format)
    )]
    EinvoiceReadBackDiffers { format: &'static str, field: String },

    #[error("`{reference}` is not a job in this book")]
    JobNotFound { reference: String },
    #[error("a job needs a name")]
    JobNameRequired,
    #[error("another job already has the number {number}")]
    JobNumberTaken { number: String },
    #[error("the job {job} is closed, so nothing new can name it")]
    JobClosed { job: String },
    #[error("{contact} has nothing overdue on {on}")]
    NothingOverdue {
        contact: String,
        /// The currency asked for, by code, or empty for any.
        currency: String,
        on: String,
    },
    #[error("the job {job} is for another contact than {name}")]
    JobContact { job: String, name: String },
    #[error("{uses} documents and lines name the job {job}, so it can only be closed")]
    JobInUse { job: String, uses: u64 },
    #[error("{}", quote_words(number, state))]
    QuoteNotOpen {
        number: String,
        /// Why not, as a code: draft, accepted, declined, sent or invoiced.
        state: &'static str,
    },
    #[error("this cost is charged on by {}, so it stays as it is", charged_words(number, *draft))]
    CostCharged {
        /// The invoice that charges it: its number, or for a draft none.
        number: String,
        draft: bool,
    },
}

/// What uses an account, in words, for the English message: "38 transactions and 2 rules".
/// What keeps one from being closed is what is still to come, such as a line that waits.
fn use_words(uses: &[(AccountUse, u64)], closing: bool) -> String {
    let mut told: Vec<String> = uses
        .iter()
        .map(|(used, count)| {
            let (one, many) = match used {
                AccountUse::Transactions => ("transaction", "transactions"),
                AccountUse::Accounts if closing => {
                    ("open account inside it", "open accounts inside it")
                }
                AccountUse::Accounts => ("account inside it", "accounts inside it"),
                AccountUse::Statements => ("bank statement", "bank statements"),
                AccountUse::Lines if closing => {
                    ("line waiting in the inbox", "lines waiting in the inbox")
                }
                AccountUse::Lines => ("statement line", "statement lines"),
                AccountUse::Reconciliations => ("reconciliation", "reconciliations"),
                AccountUse::Rules => ("rule", "rules"),
                AccountUse::Schedules => ("schedule", "schedules"),
                AccountUse::Budgets => ("budget", "budgets"),
                AccountUse::Documents if closing => ("draft", "drafts"),
                AccountUse::Documents => ("invoice or bill", "invoices or bills"),
                AccountUse::Contacts => ("contact", "contacts"),
                AccountUse::TaxRates => ("tax rate", "tax rates"),
                AccountUse::Business => return "the business".to_owned(),
                AccountUse::Reports => ("saved report", "saved reports"),
            };
            format!("{count} {}", if *count == 1 { one } else { many })
        })
        .collect();
    let last = told.pop().unwrap_or_default();
    if told.is_empty() {
        last
    } else {
        format!("{} and {last}", told.join(", "))
    }
}

/// What is in the way of deleting an account, closing it or having it only group others, for the
/// English message.
fn account_in_use_words(account: &str, uses: &[(AccountUse, u64)], why: &str) -> String {
    let told = use_words(uses, why == "close");
    match why {
        "close" => format!("`{account}` cannot be closed yet, as it is still used by {told}"),
        "group" => format!("`{account}` cannot only group others, as it is used by {told}"),
        _ => format!(
            "`{account}` cannot be deleted, as it is used by {told}; it can be closed instead"
        ),
    }
}

/// Why an account has no opening balance, for the English message.
fn account_opening_words(account: &str, why: &str) -> String {
    match why {
        "group" => format!("`{account}` only groups others, so it cannot open with a balance"),
        "security" => format!(
            "`{account}` holds a security, so what it opens with is entered as a trade, with what \
             the shares cost"
        ),
        _ => {
            format!("`{account}` keeps what is earned or spent, so it does not open with a balance")
        }
    }
}

/// The invoice that charges a cost on, for the English message.
fn charged_words(number: &str, draft: bool) -> String {
    if draft {
        "a draft invoice".to_owned()
    } else {
        number.to_owned()
    }
}

/// Why a quote cannot be dealt with that way, for the English message.
fn quote_words(number: &str, state: &str) -> String {
    match state {
        "draft" => "the quote has not been sent yet".to_owned(),
        "accepted" => format!("{number} has already been accepted"),
        "declined" => format!("{number} has been declined"),
        "sent" => format!("{number} has not been accepted"),
        _ => format!("an invoice has already been made from {number}"),
    }
}

/// An e-invoice format's name, for the English message.
fn einvoice_name(format: &str) -> &'static str {
    match format {
        "xrechnung" => "XRechnung",
        _ => "Factur-X",
    }
}

/// What an e-invoice still needs, for the English message: what can be given, and what an issued
/// document went out without, which only a new document can carry.
fn einvoice_missing_words(format: &str, kind: &str, fields: &[String], kept: &[String]) -> String {
    let name = einvoice_name(format);
    let needs = (!fields.is_empty()).then(|| fields.join(", "));
    if kept.is_empty() {
        return format!(
            "to be written as {name}, the document still needs: {}",
            needs.unwrap_or_default()
        );
    }
    let kept = kept.join(", ");
    let mut words = if kind == "credit_note" {
        format!(
            "the credit note was issued without {kept}, which {name} needs, and keeps the details \
             it was issued with: add them, and credit notes issued after can be written as {name}"
        )
    } else {
        format!(
            "the invoice was issued without {kept}, which {name} needs, and keeps the details it \
             was issued with: add them, then cancel it and issue a new one"
        )
    };
    if let Some(needs) = needs {
        words.push_str(&format!("; it also needs: {needs}"));
    }
    words
}

/// Why a tax code cannot go on an e-invoice, in words, for the English message.
fn einvoice_tax_words(why: &str) -> &'static str {
    match why {
        "category" => "it has no e-invoice category, as a sales tax has none",
        "rate" => "its rate does not suit its category",
        "alone" => "a supply outside VAT cannot share an invoice with anything else",
        _ => "it does not suit an e-invoice",
    }
}

/// What is wrong with a payment's figures, in words, for the English message.
fn payment_words(why: &str) -> &'static str {
    match why {
        "positive" => "a payment must be of more than nought",
        "share" => "each share must be more than nought",
        "discount" => {
            "a discount must be nought or more, no more than its share, and only on a payment"
        }
        "write_off" => "a write-off cannot be below nought",
        _ => "a figure is out of range",
    }
}

/// What is wrong with a payment's account, in words, for the English message.
fn payment_account_words(why: &str) -> &'static str {
    match why {
        "money" => "a payment needs a bank, cash or card account for the money",
        "owed" => "that is not an account for what this payment settles",
        "discount" => "the business needs an account for discounts before one can be taken",
        "write_off" => "the business needs an account for write-offs before one can be made",
        _ => "the item is in more than one account, so say which",
    }
}

/// What is wrong with a credit of a document, in words, for the English message. What is open on
/// one that came to less than nothing is below nothing, so a credit can go beyond it either way.
fn credit_words(number: &str, credit: &str, open: &str, why: &str) -> String {
    match why {
        "way" => format!(
            "a credit of {credit} would add to the {open} still open on {number}, not take from it"
        ),
        _ => format!("the credit of {credit} goes beyond the {open} still open on {number}"),
    }
}

/// What is wrong with a document's line, in words, for the English message.
fn line_words(why: &str) -> &'static str {
    match why {
        "price" => "it needs a price, nought or more",
        "quantity" => "its quantity cannot be read",
        "discount" => "its discount must be between nought and a hundred percent",
        "account" => "it needs an account to post to",
        "account_kind" => "its account must be an income or expense account",
        "tax_side" => "its tax code is not offered on this side",
        "period" => "its period of service must end after it starts",
        "card" => "it was paid by company card, and the employee has no card account",
        "charge" => "only a line of a bill or voucher can be charged on, to a customer",
        "cost" => "the cost it charges on is not waiting to be charged on to this customer",
        _ => "it has a figure out of range",
    }
}

/// What a trade lacks, in words, for the English message.
fn needed_words(field: &str) -> &'static str {
    match field {
        "shares" => "a number of shares",
        "price" => "a price or a total",
        "total" => "an amount",
        "cash" => "an account for the money",
        "equity" => "an account to set the shares against",
        "income" => "an income account",
        "withheld_account" => "an account for the tax withheld",
        "to_account" => "an account to move the shares to",
        "ratio" => "a ratio of new shares for old",
        "cost_share" => "the part of the cost that passes to the new shares",
        _ => "more details",
    }
}

/// Why a trade's figure cannot be, in words, for the English message.
fn amount_words(field: &str) -> &'static str {
    match field {
        "shares" => "the number of shares must be more than nought",
        "price" => "the price must be more than nought",
        "total" => "the total must be more than nought",
        "fees" => "the fees cannot be below nought",
        "withheld" => "the tax withheld cannot be below nought, nor more than the dividend",
        _ => "a figure is out of range",
    }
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
            AppError::Recurrence(error) => error.code(),
            AppError::Budget(error) => error.code(),
            AppError::Period(error) => error.code(),
            AppError::Price(error) => error.code(),
            AppError::BookNameRequired => "book.name_required",
            AppError::UnknownCurrency { .. } => "book.unknown_currency",
            AppError::MissingBook => "book.missing",
            AppError::NoBookOpen => "shell.no_book",
            AppError::BackupPlace { .. } => "backup.place",
            AppError::MoveFailed { .. } => "move.failed",
            AppError::ExportFailed { .. } => "export.failed",
            AppError::BackupNotFound { .. } => "backup.not_found",
            AppError::OnlyCopies { .. } => "backup.only_copies",
            AppError::PlaceNetwork { .. } => "place.network",
            AppError::PlaceReserved { .. } => "place.reserved",
            AppError::PlaceNotChosen { .. } => "place.not_chosen",
            AppError::SettingsNotKept { .. } => "settings.not_kept",
            AppError::Stopped => "check.stopped",
            AppError::UpdateUnreachable { .. } => "update.unreachable",
            AppError::UpdateRefused => "update.refused",
            AppError::UpdateBusy { .. } => "update.busy",
            AppError::UpdateNotStarted { .. } => "update.not_started",
            AppError::UnknownChart { .. } => "book.unknown_chart",
            AppError::AccountNotFound { .. } => "account.not_found",
            AppError::AccountAmbiguous { .. } => "account.ambiguous",
            AppError::AccountNameTaken { .. } => "account.name_taken",
            AppError::AccountKindRequired => "account.kind_required",
            AppError::AccountClosed { .. } => "account.closed",
            AppError::AccountLoop { .. } => "account.loop",
            AppError::AccountTooDeep { .. } => "account.too_deep",
            AppError::AccountFixed { .. } => "account.fixed",
            AppError::AccountInUse { why, .. } => match *why {
                "close" => "account.in_use_closing",
                "group" => "account.in_use_group",
                _ => "account.in_use",
            },
            AppError::AccountNotEmpty { .. } => "account.not_empty",
            AppError::AccountOpening { .. } => "account.opening",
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
            AppError::Statement(error) => error.code(),
            AppError::StatementTooLarge { .. } => "statement.too_large",
            AppError::StatementEncoding => "statement.not_base64",
            AppError::LayoutIncomplete => "statement.layout_incomplete",
            AppError::CurrencyMismatch { .. } => "statement.currency_mismatch",
            AppError::ImportIntoPlaceholder { .. } => "statement.placeholder_account",
            AppError::LineNotFound { .. } => "inbox.line_not_found",
            AppError::LineNotWaiting { .. } => "inbox.not_waiting",
            AppError::LineNotDismissed { .. } => "inbox.not_dismissed",
            AppError::NeedsAccount { .. } => "inbox.needs_account",
            AppError::OtherCommodity { .. } => "inbox.other_commodity",
            AppError::SameAccount => "inbox.same_account",
            AppError::MatchAmount { .. } => "inbox.match_amount",
            AppError::MatchTaken => "inbox.match_taken",
            AppError::RuleNotFound { .. } => "rule.not_found",
            AppError::RuleConditionRequired => "rule.condition_required",
            AppError::RuleConditionUnclear { .. } => "rule.condition_unclear",
            AppError::LayoutNotFound { .. } => "layout.not_found",
            AppError::LayoutNameRequired => "layout.name_required",
            AppError::NotBalanced { .. } => "reconcile.not_balanced",
            AppError::ReconcileBeforeLatest { .. } => "reconcile.before_latest",
            AppError::SplitNotFound { .. } => "reconcile.split_not_found",
            AppError::SplitElsewhere { .. } => "reconcile.split_elsewhere",
            AppError::SplitReconciledAlready => "reconcile.reconciled_already",
            AppError::ReconciliationNotFound { .. } => "reconcile.not_found",
            AppError::NotLatestReconciliation { .. } => "reconcile.not_latest",
            AppError::AdjustmentSameAccount => "reconcile.same_account",
            AppError::AdjustmentOtherCommodity { .. } => "reconcile.other_commodity",
            AppError::ScheduleNotFound { .. } => "schedule.not_found",
            AppError::ScheduleDescriptionRequired => "schedule.description_required",
            AppError::ScheduleSplitsRequired => "schedule.splits_required",
            AppError::ScheduleOtherCommodity { .. } => "schedule.other_commodity",
            AppError::ScheduleNotNext { .. } => "schedule.not_next",
            AppError::ScheduleEnded { .. } => "schedule.ended",
            AppError::ScheduleAmounts { .. } => "schedule.amounts",
            AppError::BudgetNotFound { .. } => "budget.not_found",
            AppError::ReportNotFound { .. } => "report.not_found",
            AppError::ReportNameRequired => "report.name_required",
            AppError::ReportNameTaken { .. } => "report.name_taken",
            AppError::NewerDefinition { .. } => "report.newer_definition",
            AppError::ExploreDimension { .. } => "explore.dimension",
            AppError::ReportKindFixed { .. } => "report.kind_fixed",
            AppError::TaxLineNameRequired => "report.line_name_required",
            AppError::PrinterMissing => "report.printer_missing",
            AppError::PrintFailed { .. } => "report.print_failed",
            AppError::TooLongToPrint { .. } => "report.too_long_to_print",
            AppError::BudgetNameRequired => "budget.name_required",
            AppError::BudgetMonth { .. } => "budget.month",
            AppError::BudgetAmounts { .. } => "budget.amounts",
            AppError::DocumentNotFound { .. } => "document.not_found",
            AppError::OneStatementPerReconciliation => "document.one_for_reconciliation",
            AppError::OriginalMissing { .. } => "document.original_missing",
            AppError::PageNotFound => "document.page_not_found",
            AppError::Cache { .. } => "document.cache",
            AppError::ReaderNotLocked { .. } => grev_docs::reading::codes::NOT_LOCKED,
            AppError::DocumentOtherCommodity { .. } => "document.other_commodity",
            AppError::DocumentSameAccount => "document.same_account",
            AppError::DocumentAmountRequired => "document.amount_required",
            AppError::FileRefused { code, .. } => code,
            AppError::DocumentDuplicate { .. } => "document.duplicate",
            AppError::DocumentSuperseded { .. } => "document.superseded",
            AppError::DocumentRetained {
                count, returning, ..
            } => match (*returning, *count > 1) {
                (false, false) => "document.retained",
                (false, true) => "document.retained_many",
                (true, false) => "document.retained_return",
                (true, true) => "document.retained_return_many",
            },
            AppError::RetentionYears { .. } => "retention.years",
            AppError::OriginalInUse { .. } => "document.original_in_use",
            AppError::SecurityCodeTaken { .. } => "security.code_taken",
            AppError::SecurityInUse { .. } => "security.in_use",
            AppError::SecurityPlacesFixed { .. } => "security.places_fixed",
            AppError::SecurityNotFound { .. } => "security.not_found",
            AppError::PriceSameCommodity => "price.same_commodity",
            AppError::PriceNotInCurrency { .. } => "price.not_in_currency",
            AppError::PriceNotFound => "price.not_found",
            AppError::PricesNoCommodity => "prices.no_commodity",
            AppError::PricesEmpty => "prices.empty",
            AppError::PricesNotFetched => "prices.not_fetched",
            AppError::TradeNotSecurity { .. } => "trade.not_security",
            AppError::TradeCashAccount { .. } => "trade.cash_account",
            AppError::TradeCurrency { .. } => "trade.currency",
            AppError::TradeNeeds { .. } => "trade.needs",
            AppError::TradeAmount { .. } => "trade.amount",
            AppError::TradeFees => "trade.fees",
            AppError::TradeAcquired => "trade.acquired",
            AppError::TradeShares { .. } => "trade.shares",
            AppError::TradeLots { .. } => "trade.lots",
            AppError::TradeLotsUnmet => "trade.lots_unmet",
            AppError::TradeLotsNotChosen { .. } => "trade.lots_not_chosen",
            AppError::TradeMoveAccount { .. } => "trade.move_account",
            AppError::TradeNotATrade { .. } => "trade.not_a_trade",
            AppError::TradeRatio => "trade.ratio",
            AppError::TradeNothingHeld { .. } => "trade.nothing_held",
            AppError::TradeOtherSecurity { .. } => "trade.other_security",
            AppError::TradeCostShare => "trade.cost_share",
            AppError::TradeMarkShape { .. } => "trade.mark_shape",
            AppError::TradeMarkKept { .. } => "trade.mark_kept",
            AppError::InvestmentsMethod { .. } => "investments.method",
            AppError::InvestmentsGainsAccount { .. } => "investments.gains_account",
            AppError::Rate(error) => error.code(),
            AppError::Terms(error) => error.code(),
            AppError::Pattern(error) => error.code(),
            AppError::Exact(error) => error.code(),
            AppError::Figures(_) => "invoice.too_large",
            AppError::BusinessNotSetUp => "business.not_set_up",
            AppError::InvoiceNotFound { .. } => "invoice.not_found",
            AppError::InvoiceAmbiguous { .. } => "invoice.ambiguous",
            AppError::InvoiceNotDraft { .. } => "invoice.not_draft",
            AppError::InvoiceNumbered { .. } => "invoice.numbered",
            AppError::InvoiceNotIssued => "invoice.not_issued",
            AppError::InvoiceNoLines => "invoice.no_lines",
            AppError::InvoiceContact { .. } => "invoice.contact",
            AppError::InvoiceAccount { .. } => "invoice.account",
            AppError::InvoiceLine { .. } => "invoice.line",
            AppError::InvoiceKindWrong { .. } => "invoice.kind",
            AppError::InvoiceCredits => "invoice.credits",
            AppError::InvoiceCreditCurrency { .. } => "invoice.credit_currency",
            AppError::InvoiceCreditExceeds { .. } => "invoice.credit_exceeds",
            AppError::InvoiceRate { .. } => "invoice.rate",
            AppError::TaxNoRate { .. } => "tax.no_rate",
            AppError::TaxFixedAmount { .. } => "tax.fixed_amount",
            AppError::TaxAccountRequired { .. } => "tax.account_required",
            AppError::BillAllocated { .. } => "bill.allocated",
            AppError::BillCharged { .. } => "bill.charged",
            AppError::TransactionLocked { .. } => "transaction.locked",
            AppError::InvoiceDocumentKept { .. } => "invoice.document_kept",
            AppError::UndoSent { .. } => "undo.sent",
            AppError::PaymentAmount { .. } => "payment.amount",
            AppError::PaymentExceeds { .. } => "payment.exceeds",
            AppError::PaymentShares { .. } => "payment.shares",
            AppError::PaymentAccount { .. } => "payment.account",
            AppError::PaymentContact { .. } => "payment.contact",
            AppError::PaymentItem { .. } => "payment.item",
            AppError::PaymentLine { .. } => "payment.line",
            AppError::PaymentNotFound { .. } => "payment.not_found",
            AppError::AllocationNotFound { .. } => "allocation.not_found",
            AppError::AllocationKept { .. } => "allocation.kept",
            AppError::TransactionAllocated { .. } => "transaction.allocated",
            AppError::InboxNeedsContact { .. } => "inbox.needs_contact",
            AppError::PrintTemplate { .. } => "print.template",
            AppError::EinvoiceMissing { .. } => "einvoice.missing",
            AppError::EinvoiceTaxCode { .. } => "einvoice.tax_code",
            AppError::EinvoiceReadBackDiffers { .. } => "einvoice.read_back_differs",
            AppError::JobNotFound { .. } => "job.not_found",
            AppError::JobNameRequired => "job.name_required",
            AppError::JobNumberTaken { .. } => "job.number_taken",
            AppError::JobClosed { .. } => "job.closed",
            AppError::NothingOverdue { .. } => "reminder.nothing_overdue",
            AppError::JobContact { .. } => "job.contact",
            AppError::JobInUse { .. } => "job.in_use",
            AppError::QuoteNotOpen { .. } => "quote.not_open",
            AppError::CostCharged { .. } => "cost.charged",
            AppError::BusinessLogo { .. } => "business.logo_unreadable",
            AppError::BusinessAccountKind { .. } => "business.account_kind",
            AppError::BusinessLanguage { .. } => "business.language",
            AppError::BusinessNameRequired => "business.name_required",
            AppError::BusinessAccountCurrency { .. } => "business.account_currency",
            AppError::BusinessAccountInUse { .. } => "business.account_in_use",
            AppError::TaxPackSalesAccount => "tax.pack_sales_account",
            AppError::IbanInvalid { .. } => "iban.invalid",
            AppError::ContactNameRequired => "contact.name_required",
            AppError::ContactRoleRequired => "contact.role_required",
            AppError::ContactNumberTaken { .. } => "contact.number_taken",
            AppError::ContactInUse { .. } => "contact.in_use",
            AppError::ContactNotFound { .. } => "contact.not_found",
            AppError::TermsNameRequired => "terms.name_required",
            AppError::TermsInUse { .. } => "terms.in_use",
            AppError::TermsNotFound { .. } => "terms.not_found",
            AppError::TaxCodeRequired => "tax.code_required",
            AppError::TaxCodeTaken { .. } => "tax.code_taken",
            AppError::TaxRateCodeTaken { .. } => "tax.rate_code_taken",
            AppError::TaxValueDateTaken { .. } => "tax.value_date_taken",
            AppError::TaxValueRequired { .. } => "tax.value_required",
            AppError::TaxCategory { .. } => "tax.category",
            AppError::TaxInUse { .. } => "tax.in_use",
            AppError::TaxNotFound { .. } => "tax.not_found",
            AppError::TaxPackUnknown { .. } => "tax.pack_unknown",
            AppError::TaxPackChoice { .. } => "tax.pack_choice",
            AppError::TaxPackPurchasesAccount => "tax.pack_purchases_account",
            AppError::TaxRatesUnreadable => "tax.rates_unreadable",
            AppError::SeriesYearMissing => "series.year_missing",
            AppError::SeriesNameRequired => "series.name_required",
            AppError::SeriesNotFound { .. } => "series.not_found",
        }
    }
}

impl AppError {
    /// Why new versions are not reached: nobody answered.
    pub const OFFLINE: &'static str = "offline";
    /// Somebody answered, but did not have the file.
    pub const NO_FILE: &'static str = "missing";

    /// What stood in the way, as [`StoreError::hindrance`] has it.
    pub(crate) fn hindrance(&self) -> &'static str {
        match self {
            AppError::Store(error) => error.hindrance(),
            _ => "other",
        }
    }

    /// The cache beside the book could not be used.
    pub(crate) fn cache(error: rusqlite::Error) -> Self {
        AppError::Cache {
            detail: error.to_string(),
        }
    }

    /// That no document can be read at all, from what [`grev_docs::helper::ReadFiles::check`]
    /// answers then.
    pub fn not_locked(refusal: grev_docs::helper::Refusal) -> Self {
        AppError::ReaderNotLocked {
            why: refusal.detail.unwrap_or_default(),
        }
    }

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
            AppError::Store(error) => store_details(error),
            AppError::BackupPlace { folder, reason }
            | AppError::MoveFailed { folder, reason }
            | AppError::ExportFailed { folder, reason } => {
                vec![("folder", folder.clone()), ("reason", (*reason).to_owned())]
            }
            AppError::BackupNotFound { name } => vec![("name", name.clone())],
            AppError::OnlyCopies { folder }
            | AppError::PlaceNetwork { folder }
            | AppError::PlaceReserved { folder }
            | AppError::PlaceNotChosen { folder } => vec![("folder", folder.clone())],
            AppError::SettingsNotKept { why }
            | AppError::ReaderNotLocked { why }
            | AppError::UpdateNotStarted { why } => vec![("why", why.clone())],
            AppError::UpdateUnreachable { reason, .. } => vec![("reason", (*reason).to_owned())],
            AppError::UpdateBusy { with } => vec![("with", (*with).to_owned())],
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
            AppError::UnknownChart { chart } => vec![("chart", chart.clone())],
            AppError::AccountClosed { account }
            | AppError::AccountLoop { account }
            | AppError::AccountFixed { account } => vec![("account", account.clone())],
            AppError::AccountTooDeep { most } => vec![("most", most.to_string())],
            // Each kind of use by its code, with how many, for the interface to count in words.
            AppError::AccountInUse { account, uses, .. } => {
                std::iter::once(("account", account.clone()))
                    .chain(
                        uses.iter()
                            .map(|(used, count)| (used.code(), count.to_string())),
                    )
                    .collect()
            }
            AppError::AccountNotEmpty {
                account,
                balance,
                commodity,
            } => vec![
                ("account", account.clone()),
                ("balance", balance.clone()),
                ("commodity", commodity.clone()),
            ],
            AppError::AccountOpening { account, why } => {
                vec![("account", account.clone()), ("why", (*why).to_owned())]
            }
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
            AppError::StatementTooLarge { size, limit } => {
                vec![("size", size.to_string()), ("limit", limit.to_string())]
            }
            AppError::CurrencyMismatch {
                file,
                account,
                commodity,
            } => vec![
                ("file", file.clone()),
                ("account", account.clone()),
                ("commodity", commodity.clone()),
            ],
            AppError::ImportIntoPlaceholder { account } | AppError::OtherCommodity { account } => {
                vec![("account", account.clone())]
            }
            AppError::LineNotWaiting { payee }
            | AppError::LineNotDismissed { payee }
            | AppError::NeedsAccount { payee } => vec![("payee", payee.clone())],
            AppError::MatchAmount { account, amount } => {
                vec![("account", account.clone()), ("amount", amount.clone())]
            }
            AppError::RuleConditionUnclear { terms } => vec![("terms", terms.join(", "))],
            AppError::NotBalanced {
                difference,
                commodity,
            } => vec![
                ("difference", difference.clone()),
                ("commodity", commodity.clone()),
            ],
            AppError::ReconcileBeforeLatest { latest }
            | AppError::NotLatestReconciliation { latest } => vec![("latest", latest.clone())],
            AppError::SplitElsewhere { account }
            | AppError::AdjustmentOtherCommodity { account }
            | AppError::ScheduleOtherCommodity { account }
            | AppError::DocumentOtherCommodity { account } => {
                vec![("account", account.clone())]
            }
            AppError::ScheduleNotNext {
                description,
                date,
                next,
            } => vec![
                ("description", description.clone()),
                ("date", date.clone()),
                ("next", next.clone()),
            ],
            AppError::ScheduleEnded { description } => vec![("description", description.clone())],
            AppError::ScheduleAmounts {
                description,
                expected,
            } => vec![
                ("description", description.clone()),
                ("expected", expected.to_string()),
            ],
            AppError::BudgetMonth { text } => vec![("text", text.clone())],
            AppError::OriginalMissing { title }
            | AppError::DocumentDuplicate { title }
            | AppError::DocumentSuperseded { title }
            | AppError::OriginalInUse { title } => vec![("title", title.clone())],
            AppError::FileRefused { file_name, .. } => vec![("file", file_name.clone())],
            AppError::DocumentRetained {
                title, date, count, ..
            } => vec![
                ("title", title.clone()),
                ("date", date.clone()),
                ("count", count.to_string()),
            ],
            AppError::RetentionYears { years } => vec![("years", years.to_string())],
            AppError::BudgetAmounts { expected } => vec![("expected", expected.to_string())],
            AppError::Budget(BudgetError::Start { start }) => vec![("start", start.to_string())],
            AppError::Budget(BudgetError::Periods { count }) => vec![("count", count.to_string())],
            AppError::Period(PeriodError::YearStart { text }) => vec![("text", text.clone())],
            AppError::Period(PeriodError::Backwards { from, to }) => {
                vec![("from", from.to_string()), ("to", to.to_string())]
            }
            AppError::Period(PeriodError::TooManyColumns { most }) => {
                vec![("most", most.to_string())]
            }
            AppError::ReportNotFound { report } => vec![("report", report.clone())],
            AppError::ReportNameTaken { name }
            | AppError::NewerDefinition { name }
            | AppError::ReportKindFixed { name } => {
                vec![("name", name.clone())]
            }
            AppError::ExploreDimension { text } => vec![("text", text.clone())],
            AppError::SecurityCodeTaken { code, exchange } => {
                vec![("code", code.clone()), ("exchange", exchange.clone())]
            }
            AppError::SecurityInUse {
                code,
                accounts,
                prices,
            } => vec![
                ("code", code.clone()),
                ("accounts", accounts.to_string()),
                ("prices", prices.to_string()),
            ],
            AppError::SecurityPlacesFixed { code } | AppError::PriceNotInCurrency { code } => {
                vec![("code", code.clone())]
            }
            AppError::SecurityNotFound { reference } => vec![("reference", reference.clone())],
            AppError::TradeNotSecurity { account }
            | AppError::TradeCashAccount { account }
            | AppError::TradeLotsNotChosen { account }
            | AppError::TradeMoveAccount { account }
            | AppError::TradeNothingHeld { account }
            | AppError::TradeOtherSecurity { account }
            | AppError::InvestmentsMethod { account }
            | AppError::InvestmentsGainsAccount { account } => {
                vec![("account", account.clone())]
            }
            AppError::TradeCurrency { account, currency } => {
                vec![("account", account.clone()), ("currency", currency.clone())]
            }
            AppError::TradeNeeds { field } | AppError::TradeAmount { field } => {
                vec![("field", (*field).to_owned())]
            }
            AppError::TradeShares { held, selling } => {
                vec![("held", held.clone()), ("selling", selling.clone())]
            }
            AppError::TradeLots { chosen, selling } => {
                vec![("chosen", chosen.clone()), ("selling", selling.clone())]
            }
            AppError::TradeNotATrade { id } => vec![("id", id.clone())],
            AppError::TradeMarkKept { kind } => vec![("kind", kind.clone())],
            AppError::TradeMarkShape { kind } => vec![("kind", (*kind).to_owned())],
            AppError::Commodity(CommodityError::InvalidCode { code }) => {
                vec![("code", code.clone())]
            }
            AppError::Commodity(CommodityError::InvalidExchange { exchange }) => {
                vec![("exchange", exchange.clone())]
            }
            AppError::PrintFailed { detail } | AppError::PrintTemplate { detail } => {
                vec![("detail", detail.clone())]
            }
            AppError::BusinessLogo { title } => vec![("title", title.clone())],
            AppError::EinvoiceMissing {
                format,
                kind,
                fields,
                kept,
            } => vec![
                ("format", (*format).to_owned()),
                ("kind", (*kind).to_owned()),
                ("fields", fields.join(",")),
                ("kept", kept.join(",")),
            ],
            AppError::EinvoiceTaxCode { code, why } => {
                vec![("code", code.clone()), ("why", (*why).to_owned())]
            }
            AppError::EinvoiceReadBackDiffers { format, field } => {
                vec![("format", (*format).to_owned()), ("field", field.clone())]
            }
            AppError::BusinessAccountKind { role, account, .. } => {
                vec![("role", (*role).to_owned()), ("account", account.clone())]
            }
            AppError::BusinessLanguage { language } => vec![("language", language.clone())],
            AppError::BusinessAccountCurrency { role, account }
            | AppError::BusinessAccountInUse { role, account } => {
                vec![("role", (*role).to_owned()), ("account", account.clone())]
            }
            AppError::ContactNumberTaken { role, number } => {
                vec![("role", (*role).to_owned()), ("number", number.clone())]
            }
            AppError::IbanInvalid { iban } => vec![("iban", iban.clone())],
            AppError::ContactInUse { name, uses } | AppError::TermsInUse { name, uses } => {
                vec![("name", name.clone()), ("uses", uses.to_string())]
            }
            AppError::ContactNotFound { reference }
            | AppError::TermsNotFound { reference }
            | AppError::TaxNotFound { reference }
            | AppError::SeriesNotFound { reference } => vec![("reference", reference.clone())],
            AppError::TaxCodeTaken { code }
            | AppError::TaxRateCodeTaken { code }
            | AppError::TaxValueRequired { code } => vec![("code", code.clone())],
            AppError::TaxValueDateTaken { code, date } => {
                vec![("code", code.clone()), ("date", date.clone())]
            }
            AppError::TaxCategory { category } => vec![("category", category.clone())],
            AppError::TaxInUse { code, uses } => {
                vec![("code", code.clone()), ("uses", uses.to_string())]
            }
            AppError::TaxPackUnknown { pack } => vec![("pack", pack.clone())],
            AppError::InvoiceNotFound { reference } => vec![("reference", reference.clone())],
            AppError::InvoiceAmbiguous {
                reference,
                documents,
                example,
            } => vec![
                ("reference", reference.clone()),
                ("documents", documents.clone()),
                ("example", example.clone()),
            ],
            AppError::TaxFixedAmount { code } => vec![("code", code.clone())],
            AppError::InvoiceNotDraft { number }
            | AppError::InvoiceNumbered { number }
            | AppError::BillAllocated { number }
            | AppError::InvoiceDocumentKept { number } => {
                vec![("number", number.clone())]
            }
            AppError::InvoiceContact { name, role } => {
                vec![("name", name.clone()), ("role", (*role).to_owned())]
            }
            AppError::InvoiceAccount { role, currency } => {
                vec![("role", (*role).to_owned()), ("currency", currency.clone())]
            }
            AppError::InvoiceLine { line, why } => {
                vec![("line", line.to_string()), ("why", (*why).to_owned())]
            }
            AppError::InvoiceKindWrong { kind, .. } => vec![("kind", (*kind).to_owned())],
            AppError::InvoiceCreditCurrency {
                number,
                currency,
                wanted,
            } => vec![
                ("number", number.clone()),
                ("currency", currency.clone()),
                ("wanted", wanted.clone()),
            ],
            AppError::InvoiceCreditExceeds {
                number,
                credit,
                open,
                why,
            } => vec![
                ("number", number.clone()),
                ("credit", credit.clone()),
                ("open", open.clone()),
                ("why", (*why).to_owned()),
            ],
            AppError::InvoiceRate { from, to, date } => vec![
                ("from", from.clone()),
                ("to", to.clone()),
                ("date", date.clone()),
            ],
            AppError::TaxNoRate { code, date } => {
                vec![("code", code.clone()), ("date", date.clone())]
            }
            AppError::TaxAccountRequired { code, side } => {
                vec![("code", code.clone()), ("side", (*side).to_owned())]
            }
            AppError::TransactionLocked { kind, number } => {
                vec![("kind", kind.clone()), ("number", number.clone())]
            }
            AppError::UndoSent { detail } => vec![("detail", detail.clone())],
            AppError::PaymentAmount { why } => vec![("why", (*why).to_owned())],
            AppError::PaymentExceeds {
                kind,
                number,
                date,
                open,
            } => vec![
                ("kind", kind.code().to_owned()),
                ("number", number.clone()),
                ("date", date.clone()),
                ("open", open.clone()),
            ],
            AppError::PaymentShares { shared, paid } => {
                vec![("shared", shared.clone()), ("paid", paid.clone())]
            }
            AppError::PaymentAccount { why, account } => {
                vec![("why", (*why).to_owned()), ("account", account.clone())]
            }
            AppError::PaymentContact { name, role } => {
                vec![("name", name.clone()), ("role", (*role).to_owned())]
            }
            AppError::PaymentItem { item } => vec![("item", item.clone())],
            AppError::PaymentLine { account, amount } => {
                vec![("account", account.clone()), ("amount", amount.clone())]
            }
            AppError::PaymentNotFound { reference } => vec![("reference", reference.clone())],
            AppError::AllocationNotFound { id } => vec![("id", id.clone())],
            AppError::AllocationKept { number } => vec![("number", number.clone())],
            AppError::TransactionAllocated { numbers } => vec![("numbers", numbers.clone())],
            AppError::InboxNeedsContact { payee } => vec![("payee", payee.clone())],
            AppError::TaxPackChoice { pack, choice } => {
                vec![("pack", pack.clone()), ("choice", choice.clone())]
            }
            AppError::Rate(RateError::Invalid { text }) => vec![("text", text.clone())],
            AppError::Pattern(PatternError::Unknown { place }) => vec![("place", place.clone())],
            AppError::TooLongToPrint { rows, most } => {
                vec![("rows", rows.to_string()), ("most", most.to_string())]
            }
            AppError::Recurrence(RecurrenceError::MonthDay { day }) => {
                vec![("day", day.to_string())]
            }
            AppError::JobNotFound { reference } => vec![("reference", reference.clone())],
            AppError::JobNumberTaken { number } => vec![("number", number.clone())],
            AppError::CostCharged { number, draft } | AppError::BillCharged { number, draft } => {
                vec![("number", number.clone()), ("draft", draft.to_string())]
            }
            AppError::JobClosed { job } => vec![("job", job.clone())],
            AppError::NothingOverdue {
                contact,
                currency,
                on,
            } => vec![
                ("contact", contact.clone()),
                ("currency", currency.clone()),
                ("on", on.clone()),
            ],
            AppError::JobContact { job, name } => {
                vec![("job", job.clone()), ("name", name.clone())]
            }
            AppError::JobInUse { job, uses } => {
                vec![("job", job.clone()), ("uses", uses.to_string())]
            }
            AppError::QuoteNotOpen { number, state } => {
                vec![("number", number.clone()), ("state", (*state).to_owned())]
            }
            AppError::Recurrence(RecurrenceError::EndsBeforeStart { start, end }) => {
                vec![("start", start.to_string()), ("end", end.to_string())]
            }
            AppError::Statement(grev_import::statement::StatementError::NoSuchPart {
                part,
                parts,
            }) => vec![
                ("part", (part + 1).to_string()),
                ("parts", parts.to_string()),
            ],
            _ => Vec::new(),
        };
        pairs
            .into_iter()
            .map(|(name, value)| (name.to_owned(), value))
            .collect()
    }
}

/// Where the store met with trouble, and what stood in its way.
fn store_details(error: &StoreError) -> Vec<(&'static str, String)> {
    let shown = |path: &std::path::Path| path.display().to_string();
    let place = match error {
        StoreError::NotABook { path } | StoreError::InUse { path } => ("folder", shown(path)),
        StoreError::CopyFailed { folder, .. } => ("folder", shown(folder)),
        StoreError::Io { path, .. } | StoreError::CopyUnreadable { path, .. } => {
            ("file", shown(path))
        }
        StoreError::Sqlite(_) => return vec![("reason", error.hindrance().to_owned())],
        _ => return Vec::new(),
    };
    vec![place, ("reason", error.hindrance().to_owned())]
}
