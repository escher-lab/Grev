//! The `books` command: the engine's commands and queries, from a terminal.
//!
//! It holds no accounting rules of its own. Every subcommand builds a command or a query,
//! hands it to the application service, and prints what comes back, as text for a person
//! or, with `--json`, exactly as the engine returned it.

use std::fmt::Write as _;
use std::io;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use books_app::api::{
    AccountKind, AccountsView, AddDocuments, AddedDocuments, AgeBasis, BookView, BudgetInput,
    BudgetPeriodKind, BudgetQuery, BudgetSpan, BudgetView, BudgetsView, BusinessReportKind,
    BusinessReportQuery, BusinessSort, ChangeKind, ColumnKind, Command, CommandResult,
    CreateAccount, DatePreset, DocumentFile, DocumentIds, DocumentKind, DocumentOrigin,
    DocumentState, DocumentTargetRef, DocumentsQuery, DocumentsView, EnterLines, ErrorReport,
    ExploreMeasure, ExploreQuery, ExploreView, FileFormat, FinishReconciliation, HistoryView,
    ImportReport, ImportStatement, InboxQuery, InboxShow, InboxView, InvestmentReportKind,
    InvestmentReportQuery, InvoiceSide, NewSplit, OtherSide, Outcome, Paper, PaymentKind,
    PostTransaction, Proposal, ProposalLevel, ReadingStatus, ReconcileQuery, ReconcileState,
    ReconcileView, ReconciliationRef, ReconciliationReportQuery, ReconciliationReportView,
    RegisterQuery, RegisterView, RepeatView, ReportBy, ReportCompare, ReportFileQuery,
    ReportLayout, ReportMeasure, ReportQuery, ReportRowKind, ReportView, ReviewStatus,
    SavedDefinition, SavedKind, SavedReportRef, SavedReportView, ScheduleDay, SchedulesView,
    SendReminder, SetYearStart, StatementFile, StatementLetterQuery, StatementReading, TargetId,
    TaxLineInput, VerifyView,
};
use books_app::{
    App, AppError, DocumentsSpec, Identity, NewBook, SampleFormat, SampleSpec, SpreadSpec,
    StatementSpec, typescript_bindings,
};
use books_domain::ErrorCode;
use clap::{Parser, Subcommand, ValueEnum};
use jiff::Timestamp;
use jiff::tz::TimeZone;
use serde::Serialize;

mod business;
mod business_reports;
mod fetch;
mod invest;
mod invest_reports;
mod investments;
mod invoices;
mod jobs;
mod output;
mod payments;
mod printed;
#[cfg(feature = "dev-server")]
mod serve;
mod trades;

#[derive(Parser)]
#[command(
    name = "books",
    version,
    about = "Keep and inspect a book from the command line."
)]
struct Cli {
    /// Print results as JSON, exactly as the engine returns them.
    #[arg(long, global = true)]
    json: bool,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Create a new book in a folder.
    New {
        /// The folder to create the book in. It is made if it does not exist.
        dir: PathBuf,
        /// The book's name. Defaults to the folder's name.
        #[arg(long)]
        name: Option<String>,
        /// The ISO code of the currency the book is kept in.
        #[arg(long, default_value = "USD")]
        currency: String,
        /// Start with no accounts instead of the starter chart.
        #[arg(long)]
        empty: bool,
    },
    /// Show the book's name, currency and size.
    Info { dir: PathBuf },
    /// Show the chart of accounts with balances.
    Accounts { dir: PathBuf },
    /// Add an account.
    AddAccount {
        dir: PathBuf,
        name: String,
        /// The parent account, as a path such as `Assets` or `Expenses:Home`.
        #[arg(long)]
        parent: Option<String>,
        /// Required at the top level. Otherwise taken from the parent.
        #[arg(long, value_enum)]
        kind: Option<KindArgument>,
        /// The code of the commodity the account holds, such as EUR.
        #[arg(long)]
        commodity: Option<String>,
        /// A reference number, as in a numbered chart of accounts.
        #[arg(long)]
        code: Option<String>,
        /// Make it a group that cannot be posted to.
        #[arg(long)]
        placeholder: bool,
    },
    /// Post a transaction.
    Post {
        dir: PathBuf,
        /// The posting date, as YYYY-MM-DD. Defaults to today.
        #[arg(long)]
        date: Option<String>,
        #[arg(long, short)]
        description: String,
        /// A cheque number or other short reference.
        #[arg(long)]
        number: Option<String>,
        /// The currency the transaction balances in. Defaults to the book's.
        #[arg(long)]
        currency: Option<String>,
        /// One side of the transaction. Positive is a debit, negative a credit. Give the
        /// value after `@` when the account holds another commodity:
        /// `--split "Brokerage=10@1500.00"`.
        #[arg(long = "split", short = 's', required = true, value_name = "ACCOUNT=QUANTITY[@VALUE]", value_parser = parse_split)]
        splits: Vec<NewSplit>,
    },
    /// Reverse the latest action.
    Undo {
        dir: PathBuf,
        /// Go ahead even where it takes back something that went out, such as a document
        /// marked as sent, which is otherwise refused so that you are asked first.
        #[arg(long)]
        confirm: bool,
    },
    /// Reverse the latest undo.
    Redo { dir: PathBuf },
    /// List what has been done to the book, newest first.
    History {
        dir: PathBuf,
        #[arg(long, default_value_t = 20)]
        limit: u32,
    },
    /// Check the book for damage. Exits with status 2 if any is found.
    Verify {
        dir: PathBuf,
        /// Also read every document's original whole, to check it still has its hash.
        #[arg(long)]
        originals: bool,
    },
    /// Keep files with the book as documents: receipts, invoices, statements. Each is kept
    /// unchanged; a file the book already has is not added again.
    AddDocument {
        dir: PathBuf,
        /// The files to keep.
        #[arg(required = true)]
        files: Vec<PathBuf>,
        /// What kind of document they are.
        #[arg(long, value_enum)]
        kind: Option<DocumentKindArgument>,
        /// A transaction to link them to, by id. They are then filed.
        #[arg(long)]
        transaction: Option<String>,
        /// Read them before returning: their text, pages and any e-invoice's data.
        #[arg(long)]
        wait: bool,
    },
    /// Read documents again: their text, pages and any e-invoice's data.
    ReadDocumentsAgain {
        dir: PathBuf,
        /// The documents, by id. All of them if none are given.
        ids: Vec<String>,
    },
    /// List the book's documents, newest first.
    Documents {
        dir: PathBuf,
        /// Which documents to list: words, looked for in the text read from them too, and
        /// `amount>`, `from:`, `to:`, `kind:`, `supplier:`, `state:` and `linked:` terms.
        #[arg(long, default_value = "")]
        filter: String,
        /// Only those waiting to be reviewed.
        #[arg(long)]
        waiting: bool,
        /// The most to list.
        #[arg(long, default_value_t = 50)]
        limit: u32,
    },
    /// Write made-up receipts and invoices, for trying the documents screens and for the
    /// text recognition trial: each as a PDF, a picture in one look (clean, scanned,
    /// photographed or thermal paper) and a JSON file of what it says. The same seed makes
    /// the same files.
    SampleDocuments {
        /// The folder to write them in.
        dir: PathBuf,
        /// The text recognition trial's set: 120 documents, thirty in each of four locales.
        #[arg(long)]
        trial: bool,
        /// Receipts for a book's account instead: half for transactions already in it, some
        /// from shops it knows, and some from places it has never seen. Written as PDFs, with
        /// a picture of each only with --pictures.
        #[arg(long, conflicts_with = "trial")]
        book: Option<PathBuf>,
        /// The account the book's receipts were paid from.
        #[arg(long, default_value = "Assets:Checking", requires = "book")]
        account: String,
        /// With --book, a picture of each receipt too, in turn in each look.
        #[arg(long, requires = "book")]
        pictures: bool,
        /// How many to make, when not the trial's set.
        #[arg(long, default_value_t = 12)]
        count: u32,
        #[arg(long, default_value_t = 1)]
        seed: u64,
    },
    /// Make a new book from a GnuCash file. The GnuCash file is only read.
    Import {
        /// The GnuCash file: XML, compressed XML or SQLite.
        file: PathBuf,
        /// The folder to create the new book in.
        dir: PathBuf,
    },
    /// Make a book of made-up household transactions, every one through Assets:Checking,
    /// for measuring speed and for showing the app. The same seed makes the same book.
    /// With --spread, a household with a small business, over many accounts and years; with
    /// --business too, a real business beside the household, with its documents.
    Sample {
        /// The folder to create the new book in.
        dir: PathBuf,
        /// How many transactions to make.
        #[arg(long, default_value_t = 100_000)]
        transactions: u32,
        #[arg(long, default_value_t = 1)]
        seed: u64,
        /// Spread over some ninety accounts and several years, for reports.
        #[arg(long)]
        spread: bool,
        /// With --spread, over how many years, ending today.
        #[arg(long, default_value_t = 8, requires = "spread")]
        years: u16,
        /// With --spread, invest too: a brokerage, an IRA and a share listed in euros, with
        /// their trades and a price for every working day.
        #[arg(long, requires = "spread")]
        investments: bool,
        /// With --investments, how many securities, from 4.
        #[arg(long, default_value_t = 8, requires = "investments")]
        securities: u16,
        /// With --spread, a made-up business beside the household: a small studio with its
        /// customers, suppliers and two employees, its invoices, bills, vouchers, quotes, jobs
        /// and payments, and its latest bank statement waiting in the inbox. Nearly three
        /// fifths of the transactions are the business's.
        #[arg(long, requires = "spread")]
        business: bool,
        /// With --business, where the business is: us, charging sales tax in dollars, or de,
        /// charging VAT in euros.
        #[arg(long, value_enum, default_value_t = CountryArgument::Us, requires = "business")]
        country: CountryArgument,
    },
    /// List an account's transactions with the balance after each.
    Register {
        dir: PathBuf,
        /// The account, as a path such as `Assets:Checking`, or the end of one.
        account: String,
        /// Which transactions to list: words, and `account:`, `amount>`, `from:`, `to:`
        /// and `state:` terms.
        #[arg(long, default_value = "")]
        filter: String,
        /// The most rows to show, the latest last.
        #[arg(long, default_value_t = 50)]
        limit: u32,
    },
    /// Bring a bank statement's new lines into the inbox: OFX, QFX, QIF, CSV, CAMT.053 or
    /// MT940. Lines the book already has are left out.
    ImportStatement {
        dir: PathBuf,
        /// The statement file.
        file: PathBuf,
        /// The account it belongs to, as a path such as `Assets:Checking`.
        #[arg(long)]
        account: String,
        /// For a CSV file, a saved layout to read it with, by name.
        #[arg(long)]
        layout: Option<String>,
    },
    /// List the lines waiting in the inbox, with what is proposed for each.
    Inbox {
        dir: PathBuf,
        /// Only lines in this account.
        #[arg(long)]
        account: Option<String>,
        /// Then enter every line whose proposal is ready.
        #[arg(long)]
        enter_ready: bool,
        /// The most lines to list.
        #[arg(long, default_value_t = 50)]
        limit: u32,
    },
    /// Write a made-up statement for an account of a sample book, for trying the inbox:
    /// some lines the book already has, some from shops it knows, some it has never seen.
    SampleStatement {
        /// The sample book.
        dir: PathBuf,
        /// Where to write the statement.
        file: PathBuf,
        #[arg(long, value_enum, default_value = "ofx")]
        format: FormatArgument,
        #[arg(long, default_value_t = 200)]
        lines: u32,
        #[arg(long, default_value_t = 1)]
        seed: u64,
        #[arg(long, default_value = "Assets:Checking")]
        account: String,
    },
    /// Show where an account stands against its statements: what is reconciled, what is
    /// cleared, the statement to reconcile against, and the reconciliations before. With
    /// --finish, reconcile every cleared split dated up to the statement date.
    Reconcile {
        dir: PathBuf,
        /// The account to reconcile, as a path such as `Assets:Checking`.
        #[arg(long)]
        account: String,
        /// The date on the statement, as YYYY-MM-DD. Defaults to the imported statement's.
        #[arg(long)]
        statement_date: Option<String>,
        /// The statement's closing balance. Defaults to the imported statement's.
        #[arg(long, allow_hyphen_values = true)]
        closing: Option<String>,
        /// Reconcile the cleared splits dated up to the statement date.
        #[arg(long, conflicts_with = "reopen")]
        finish: bool,
        /// Take back the account's latest reconciliation.
        #[arg(long)]
        reopen: bool,
    },
    /// List the schedules and the dates that are due. With --enter-due, first enter the due
    /// dates of every schedule entered without asking, as the app does when a book opens.
    Schedules {
        dir: PathBuf,
        /// First enter the due dates of every schedule entered without asking.
        #[arg(long)]
        enter_due: bool,
        /// Count from this day, as YYYY-MM-DD, instead of today.
        #[arg(long)]
        today: Option<String>,
    },
    /// List the budgets, or show one set against what actually happened. With --create,
    /// first make a new one, starting from last year's figures with --from-last-year.
    Budgets {
        dir: PathBuf,
        /// The budget to show, by name or id.
        #[arg(long, conflicts_with = "create")]
        budget: Option<String>,
        /// The period to show, counting from 1. Defaults to the one today falls in.
        #[arg(long)]
        period: Option<u16>,
        /// Show every period of the year the period falls in.
        #[arg(long)]
        year: bool,
        /// Count from this day, as YYYY-MM-DD, instead of today.
        #[arg(long)]
        today: Option<String>,
        /// Make a new budget with this name, then show it.
        #[arg(long)]
        create: Option<String>,
        /// The new budget's first month, as YYYY-MM.
        #[arg(long, requires = "create")]
        start: Option<String>,
        /// How long each of the new budget's periods is.
        #[arg(long, value_enum, default_value = "month")]
        every: PeriodArgument,
        /// How many periods the new budget has.
        #[arg(long, default_value_t = 12)]
        periods: u16,
        /// Begin the new budget with each income and expense account's average over the
        /// twelve months before its first period.
        #[arg(long, requires = "create")]
        from_last_year: bool,
    },
    /// Work out a statement: balance-sheet, income-statement, cash-flow, trial-balance, budget,
    /// sales-tax or tax-lines; an investment report; or a business report. Without dates, a
    /// balance is today's and a flow is this financial year's. `books reports` lists them.
    Report {
        dir: PathBuf,
        /// Which statement; which investment report: portfolio, lots, realized-gains,
        /// price-history, cost-basis or performance; or which business report:
        /// receivables-ageing, payables-ageing, contact-statement, sales-by-customer,
        /// purchases-by-supplier, sales-tax-by-jurisdiction, tax-by-code, job-profit or
        /// invoice-journal.
        #[arg(required_unless_present = "saved")]
        report: Option<String>,
        /// Open a report saved by name, or by id, with the options it was saved with.
        #[arg(long, conflicts_with = "report")]
        saved: Option<String>,
        /// Dates by name: today, this-month, last-month, this-quarter, last-quarter,
        /// this-year, last-year, year-to-date or last-12-months.
        #[arg(long, value_enum, conflicts_with_all = ["from", "to", "on"])]
        period: Option<PresetArgument>,
        /// The first date, as YYYY-MM-DD.
        #[arg(long)]
        from: Option<String>,
        /// The last date, as YYYY-MM-DD.
        #[arg(long)]
        to: Option<String>,
        /// For a balance, the one date, as YYYY-MM-DD.
        #[arg(long, conflicts_with_all = ["from", "to"])]
        on: Option<String>,
        /// A column for each month, quarter or year of the dates.
        #[arg(long, value_enum)]
        by: Option<PeriodArgument>,
        /// Set one column against the period before, or the same dates a year before.
        #[arg(long, value_enum)]
        compare: Option<CompareArgument>,
        /// Show this many levels of accounts.
        #[arg(long)]
        depth: Option<u32>,
        /// Show accounts with nothing too.
        #[arg(long)]
        zero: bool,
        /// Only what the register's filter keeps, such as "amount>50".
        #[arg(long, default_value = "")]
        filter: String,
        /// For the cash flow, an account that counts as cash. Give it once for each.
        #[arg(long)]
        cash: Vec<String>,
        /// For the budget report, the budget, by name or id.
        #[arg(long)]
        budget: Option<String>,
        /// For sales tax, an account sales are kept in. Give it once for each; left out, those
        /// the tax accounts' transactions touch are found.
        #[arg(long)]
        sales: Vec<String>,
        /// For sales tax, an account purchases are kept in. Give it once for each.
        #[arg(long)]
        purchases: Vec<String>,
        /// For sales tax, an account the tax is kept in. Give it once for each; left out, those
        /// named for sales tax, VAT or GST are found.
        #[arg(long)]
        tax: Vec<String>,
        /// For tax lines, a line and the accounts it adds up, as "Name=Account,Account". Give
        /// it once for each line.
        #[arg(long)]
        line: Vec<String>,
        /// The currency the figures are in, by code: accounts in others are converted into
        /// it. The book's if left out. For a price history, the currency its prices are in.
        #[arg(long)]
        currency: Option<String>,
        /// For an investment report: one account holding a security, or an account above some,
        /// such as a brokerage, by path.
        #[arg(long)]
        account: Option<String>,
        /// For an investment report: one security, by symbol or EXCHANGE:SYMBOL, in every account
        /// that holds it. For a price history, a currency too.
        #[arg(long)]
        security: Option<String>,
        /// For the realized gains: the tax year, by the year it begins in.
        #[arg(long)]
        year: Option<i32>,
        /// For the realized gains: count accounts outside tax too, such as an IRA.
        #[arg(long)]
        untaxed: bool,
        /// For the portfolio and the lots: show holdings sold in full and lots used up too.
        #[arg(long)]
        sold: bool,
        /// For a contact's statement, whose it is; for the invoice journal, only their
        /// documents. By name, number or id.
        #[arg(long)]
        contact: Option<String>,
        /// For a contact's statement: what they owe the business, or what it owes them. For the
        /// invoice journal: one side only.
        #[arg(long, value_enum)]
        side: Option<SideArgument>,
        /// For ageing: count each document's days from its date, not from when it fell due.
        #[arg(long)]
        by_date: bool,
        /// For ageing, and sales and purchases by contact: the order of the rows.
        #[arg(long, value_enum, default_value = "name")]
        sort: SortArgument,
        /// For the invoice journal: only documents taxed under this tax code, with their part
        /// under it.
        #[arg(long)]
        tax_code: Option<String>,
        /// For the invoice journal: only documents taxed by this jurisdiction, a rate's code,
        /// with their part taxed by it.
        #[arg(long, conflicts_with = "tax_code")]
        jurisdiction: Option<String>,
        /// For the invoice journal: only documents for this job, by name, number or id.
        #[arg(long)]
        job: Option<String>,
        /// Count from this day, as YYYY-MM-DD, instead of today.
        #[arg(long)]
        today: Option<String>,
        /// Say how long the engine took.
        #[arg(long)]
        time: bool,
        /// Write the statement to a file of this kind, rather than showing it.
        #[arg(long, value_enum, requires = "out")]
        format: Option<FileArgument>,
        /// The file to write it to.
        #[arg(long, requires = "format")]
        out: Option<PathBuf>,
        /// The paper a PDF is set on.
        #[arg(long, value_enum, default_value = "a4")]
        paper: PaperArgument,
    },
    /// List the statements, and the reports saved by name.
    Reports { dir: PathBuf },
    /// Set out a reconciliation: what it covered, what was not yet on the statement, and how
    /// its balance comes to the book's. Without one named, the account's latest.
    Reconciliation {
        dir: PathBuf,
        /// The account, by name or path. Left out, the first that has been reconciled.
        #[arg(long)]
        account: Option<String>,
        /// Which reconciliation, by its statement date (YYYY-MM-DD) or id.
        #[arg(long)]
        on: Option<String>,
        /// Say how long the engine took.
        #[arg(long)]
        time: bool,
        /// Write it to a file of this kind, rather than showing it.
        #[arg(long, value_enum, requires = "out")]
        format: Option<FileArgument>,
        /// The file to write it to.
        #[arg(long, requires = "format")]
        out: Option<PathBuf>,
        /// The paper a PDF is set on.
        #[arg(long, value_enum, default_value = "a4")]
        paper: PaperArgument,
    },
    /// Group the transactions' entries and add them up. Rows by one or two of account,
    /// account:1, account:2, account:3, other, description, year, quarter, month, state,
    /// document and contact; columns by one more. Without dates, this financial year.
    Explore {
        dir: PathBuf,
        /// What each row is. Give it twice for rows within rows.
        #[arg(long = "rows", default_value = "account:1")]
        rows: Vec<String>,
        /// What each column is.
        #[arg(long)]
        columns: Option<String>,
        /// What is added up.
        #[arg(long, value_enum, default_value = "total")]
        measure: MeasureArgument,
        /// An account to explore, with the accounts below it. Give it once for each; every
        /// account if none.
        #[arg(long = "account")]
        accounts: Vec<String>,
        /// Dates by name, as for `report`.
        #[arg(long, value_enum, conflicts_with_all = ["from", "to"])]
        period: Option<PresetArgument>,
        /// The first date, as YYYY-MM-DD, or a month (YYYY-MM) or year (YYYY) from its start.
        #[arg(long)]
        from: Option<String>,
        /// The last date, as YYYY-MM-DD, or a month or year to its end.
        #[arg(long)]
        to: Option<String>,
        /// Only what the register's filter keeps, such as "amount>50".
        #[arg(long, default_value = "")]
        filter: String,
        /// The currency the figures are in, by code. The book's if left out. Entries in others
        /// are converted into it on their own dates.
        #[arg(long)]
        currency: Option<String>,
        /// Keep each entry in its own currency: count only those in the currency, and leave
        /// out the rest.
        #[arg(long)]
        own: bool,
        /// Count from this day, as YYYY-MM-DD, instead of today.
        #[arg(long)]
        today: Option<String>,
        /// Say how long the engine took.
        #[arg(long)]
        time: bool,
        /// Write it to a file of this kind, rather than showing it.
        #[arg(long, value_enum, requires = "out")]
        format: Option<FileArgument>,
        /// The file to write it to.
        #[arg(long, requires = "format")]
        out: Option<PathBuf>,
        /// The paper a PDF is set on.
        #[arg(long, value_enum, default_value = "a4")]
        paper: PaperArgument,
    },
    /// Show the day the financial year starts on, or set it, as MM-DD.
    YearStart {
        dir: PathBuf,
        /// The month and day, such as 04-06.
        start: Option<String>,
    },
    /// Write the TypeScript definitions of the engine's commands and queries.
    Bindings {
        /// The file to write. Prints to the terminal if left out.
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// List the book's securities, with the accounts that hold each and its latest price.
    Securities { dir: PathBuf },
    /// Add a security, change one, or show one's page.
    #[command(group(clap::ArgGroup::new("which").required(true).args(["add", "edit", "show"])))]
    Security {
        dir: PathBuf,
        /// Add a security with this symbol, such as NWT.
        #[arg(long)]
        add: Option<String>,
        /// Change the security with this symbol, or EXCHANGE:SYMBOL.
        #[arg(long)]
        edit: Option<String>,
        #[arg(long)]
        name: Option<String>,
        /// Where it is listed, such as NYSE.
        #[arg(long)]
        exchange: Option<String>,
        /// How many decimal places a holding of it has: 0 for whole shares. A new one has 4.
        #[arg(long)]
        places: Option<u8>,
        /// An ISIN, a CUSIP or another code it is known by.
        #[arg(long)]
        identifier: Option<String>,
        /// Its symbol at the price service, such as NWT.US.
        #[arg(long)]
        quote_symbol: Option<String>,
        /// The currency the price service quotes it in, such as GBX for pence.
        #[arg(long)]
        quote_currency: Option<String>,
        /// Whether its prices are fetched once fetching is turned on: yes or no.
        #[arg(long, value_parser = invest::yes)]
        fetch: Option<bool>,
        /// Show the page of the security with this symbol, or EXCHANGE:SYMBOL: what is held of
        /// it, its returns, lots and trades.
        #[arg(long)]
        show: Option<String>,
        /// With --show, the day, as YYYY-MM-DD. Defaults to today.
        #[arg(long, requires = "show")]
        as_of: Option<String>,
    },
    /// List each security's and currency's latest price, or every price of one.
    Prices {
        dir: PathBuf,
        /// A security or currency, by symbol, EXCHANGE:SYMBOL or id, to list its prices.
        commodity: Option<String>,
        /// Only its prices in this currency.
        #[arg(long, requires = "commodity")]
        currency: Option<String>,
        /// From this day, as YYYY-MM-DD.
        #[arg(long, requires = "commodity")]
        from: Option<String>,
        /// To this day, as YYYY-MM-DD.
        #[arg(long, requires = "commodity")]
        to: Option<String>,
    },
    /// Record what a security or currency was worth on a day, as typed.
    Price {
        dir: PathBuf,
        /// The security or currency, by symbol, EXCHANGE:SYMBOL or id.
        commodity: String,
        /// The day, as YYYY-MM-DD.
        date: String,
        /// What one unit was worth, such as 187.45.
        price: String,
        /// The currency it is in. The book's own if left out.
        #[arg(long)]
        currency: Option<String>,
    },
    /// Bring in the prices a CSV file gives.
    ImportPrices {
        dir: PathBuf,
        file: PathBuf,
        /// What every line prices, where the file does not say.
        #[arg(long)]
        security: Option<String>,
        /// What every price is in, where the file does not say. The book's currency if left
        /// out.
        #[arg(long)]
        currency: Option<String>,
        /// Only show what the file would bring in.
        #[arg(long)]
        preview: bool,
    },
    /// Fetch prices from EODHD and exchange rates from the European Central Bank: for each
    /// security set to be fetched, the days since its latest price. Off for every book until
    /// turned on with --on. --what says what would be sent, and to whom, and sends nothing.
    FetchPrices {
        dir: PathBuf,
        /// Turn fetching on for this book, on this computer.
        #[arg(long, conflicts_with = "off")]
        on: bool,
        /// Turn fetching off for this book, on this computer.
        #[arg(long)]
        off: bool,
        /// Whether exchange rates are fetched from the European Central Bank: yes or no.
        #[arg(long, value_parser = invest::yes)]
        rates: Option<bool>,
        /// Whether the desktop app fetches when the book opens, at most once a day: yes or no.
        #[arg(long, value_parser = invest::yes)]
        on_open: Option<bool>,
        /// Say what a fetch would send, and to whom, without sending anything.
        #[arg(long, conflicts_with_all = ["on", "off", "rates", "on_open", "search"])]
        what: bool,
        /// Ask EODHD for the symbols of securities with this name or ISIN. One call.
        #[arg(long, conflicts_with_all = ["on", "off", "rates", "on_open"])]
        search: Option<String>,
        /// Answer from the recorded responses in this folder, never the services themselves,
        /// with a made-up key: for trying it out, and for tests.
        #[arg(long)]
        fixtures: Option<PathBuf>,
        /// The last day to fetch, as YYYY-MM-DD. Defaults to today.
        #[arg(long)]
        today: Option<String>,
    },
    /// Save the EODHD key in this computer's keychain, read from standard input, or forget it.
    /// Either way, says whether a key is saved. The key itself is never shown.
    PriceKey {
        /// Read the key from standard input and save it, in place of any saved before.
        #[arg(long, conflicts_with = "forget")]
        set: bool,
        /// Forget the saved key.
        #[arg(long)]
        forget: bool,
    },
    /// Enter a trade: buy, sell, dividend, reinvest, return-of-capital, opening, move, split,
    /// merger or spin-off.
    Trade {
        dir: PathBuf,
        #[arg(value_enum)]
        kind: TradeKindArgument,
        /// The account holding the security.
        #[arg(long)]
        account: String,
        /// The day, as YYYY-MM-DD. Defaults to today.
        #[arg(long)]
        date: Option<String>,
        /// How many shares; for a merger or spin-off, how many new shares came.
        #[arg(long)]
        shares: Option<String>,
        /// The price of one share. Give this or --total. For a merger that pays cash too, the
        /// price of one new share, which sets the part of the cost the cash takes.
        #[arg(long)]
        price: Option<String>,
        /// The money before fees: what shares cost or brought, a dividend before tax, the
        /// capital returned, what a position held from before the book began cost, the cash a
        /// merger paid, or the cash paid for a split's fraction of a share.
        #[arg(long)]
        total: Option<String>,
        /// Fees and commission: added to a purchase's cost, taken from a sale's proceeds.
        #[arg(long)]
        fees: Option<String>,
        /// The account the money comes from or goes to; for an opening position, the equity
        /// account it is set against.
        #[arg(long)]
        cash: Option<String>,
        /// For a dividend, paid or reinvested: the income account.
        #[arg(long)]
        income: Option<String>,
        /// For a dividend: tax withheld from it.
        #[arg(long)]
        withheld: Option<String>,
        /// For a dividend: the account the tax withheld goes to.
        #[arg(long)]
        withheld_account: Option<String>,
        /// For a move, a merger or a spin-off: the account the shares go to.
        #[arg(long = "to")]
        to_account: Option<String>,
        /// For an opening position: when the shares were bought, as YYYY-MM-DD.
        #[arg(long)]
        acquired: Option<String>,
        /// For a split: new shares for old, such as 2:1, or 1:5 for a reverse split.
        #[arg(long, value_name = "NEW:OLD")]
        ratio: Option<String>,
        /// For a spin-off: the percentage of the shares' cost that passes to the new shares.
        #[arg(long)]
        cost_share: Option<String>,
        /// For a sale from an account that chooses its lots: a lot, by the id `books lots`
        /// shows, and how many of its shares. Give it once for each lot.
        #[arg(long = "lot", value_name = "LOT=SHARES")]
        lots: Vec<String>,
        /// The transaction's description. One is made from the trade if left out.
        #[arg(long, short)]
        description: Option<String>,
        #[arg(long)]
        memo: Option<String>,
        /// Only show what the trade would be.
        #[arg(long)]
        preview: bool,
    },
    /// Say what a transaction typed or brought in is: split, merger, spin-off, move or none.
    Mark {
        dir: PathBuf,
        /// The transaction's id.
        transaction: String,
        #[arg(value_enum)]
        kind: MarkArgument,
        /// For a split: new shares for old, such as 2:1. Left out, the shares before and after
        /// give it.
        #[arg(long, value_name = "NEW:OLD")]
        ratio: Option<String>,
        /// For a spin-off: the percentage of the cost that passes. Left out, the value that
        /// left the old shares' account is what passes.
        #[arg(long)]
        cost_share: Option<String>,
    },
    /// List the lots each account holding a security has, and what each sale took.
    Lots {
        dir: PathBuf,
        /// One account only.
        #[arg(long)]
        account: Option<String>,
    },
    /// List what each account holding a security holds, with its cost and value.
    Holdings { dir: PathBuf },
    /// Show the Investments screen: every holding with its price, value, cost and gain, this
    /// financial year's gains, income and returns, and what needs looking at.
    Investments {
        dir: PathBuf,
        /// The day, as YYYY-MM-DD. Defaults to today.
        #[arg(long)]
        as_of: Option<String>,
        /// List holdings sold in full too.
        #[arg(long)]
        sold: bool,
    },
    /// Show the returns, time-weighted and money-weighted, over this year, one, three, five
    /// and ten years, and since the first purchase: of every holding, or of one.
    Performance {
        dir: PathBuf,
        /// One account holding a security, by path.
        #[arg(long, conflicts_with = "security")]
        account: Option<String>,
        /// One security, in every account that holds it.
        #[arg(long)]
        security: Option<String>,
        /// The day, as YYYY-MM-DD. Defaults to today.
        #[arg(long)]
        as_of: Option<String>,
    },
    /// Show the business's details, or set them: its name, address, contact details and tax
    /// ids, and the accounts that hold what customers and suppliers owe. The first time, its
    /// numbering series are made too.
    Business {
        dir: PathBuf,
        #[arg(long)]
        name: Option<String>,
        /// The person to ask about invoices, whom XRechnung names.
        #[arg(long)]
        contact: Option<String>,
        /// The street lines; a new line between them as \n.
        #[arg(long)]
        address: Option<String>,
        #[arg(long)]
        postcode: Option<String>,
        #[arg(long)]
        city: Option<String>,
        #[arg(long)]
        region: Option<String>,
        /// An ISO 3166 country code, such as US or DE.
        #[arg(long)]
        country: Option<String>,
        #[arg(long)]
        email: Option<String>,
        #[arg(long)]
        phone: Option<String>,
        #[arg(long)]
        vat_id: Option<String>,
        #[arg(long)]
        tax_number: Option<String>,
        #[arg(long)]
        iban: Option<String>,
        /// The language invoices are written in: en or de.
        #[arg(long)]
        language: Option<String>,
        /// The account what customers owe is kept in, by path; made where it is not there yet.
        #[arg(long)]
        receivable: Option<String>,
        /// The account what is owed to suppliers is kept in, by path; made where it is not
        /// there yet.
        #[arg(long)]
        payable: Option<String>,
        /// A picture to set at the head of invoices: a PNG, JPEG, GIF or WebP file.
        #[arg(long)]
        logo: Option<PathBuf>,
    },
    /// List contacts: customers, suppliers and employees.
    Contacts {
        dir: PathBuf,
        /// Only customers, suppliers or employees.
        #[arg(long)]
        role: Option<String>,
        /// Words a contact's name, number, email or city holds.
        #[arg(long)]
        search: Option<String>,
        /// Contacts no longer active too.
        #[arg(long)]
        inactive: bool,
    },
    /// Add a contact, change one, show one, or delete one nothing names.
    #[command(group(clap::ArgGroup::new("which").required(true).args(["add", "edit", "show", "delete"])))]
    Contact {
        dir: PathBuf,
        /// Add a contact with this name.
        #[arg(long)]
        add: Option<String>,
        /// Change the contact with this name or number.
        #[arg(long)]
        edit: Option<String>,
        /// Show the contact with this name or number.
        #[arg(long)]
        show: Option<String>,
        /// Delete the contact with this name or number.
        #[arg(long)]
        delete: Option<String>,
        #[arg(long)]
        name: Option<String>,
        /// What the contact is, separated by commas: customer, supplier, employee. A new
        /// contact is a customer unless this says otherwise.
        #[arg(long)]
        roles: Option<String>,
        /// Their number in their first role. Left out, a new contact takes the next in the
        /// role's series.
        #[arg(long)]
        number: Option<String>,
        #[arg(long)]
        email: Option<String>,
        #[arg(long)]
        phone: Option<String>,
        #[arg(long)]
        address: Option<String>,
        #[arg(long)]
        postcode: Option<String>,
        #[arg(long)]
        city: Option<String>,
        #[arg(long)]
        region: Option<String>,
        #[arg(long)]
        country: Option<String>,
        #[arg(long)]
        vat_id: Option<String>,
        /// The currency their documents are in, such as EUR.
        #[arg(long)]
        currency: Option<String>,
        /// Their terms, by name.
        #[arg(long)]
        terms: Option<String>,
        /// The tax code their lines take, such as EXEMPT.
        #[arg(long)]
        tax_code: Option<String>,
        /// Why a customer is exempt from sales tax, such as resale.
        #[arg(long)]
        exempt: Option<String>,
        /// The exemption certificate's number.
        #[arg(long)]
        certificate: Option<String>,
        /// The language their documents are written in: en or de.
        #[arg(long)]
        language: Option<String>,
        /// What their documents are sent as: pdf, factur-x or xrechnung.
        #[arg(long)]
        format: Option<String>,
        /// The reference they ask for on every invoice, such as a German public body's
        /// Leitweg-ID.
        #[arg(long)]
        reference: Option<String>,
        /// Where their e-invoices go, as a scheme and an id: 0204:991-12345-67 for a
        /// Leitweg-ID, EM:invoices@example.com for an email address. Empty clears it.
        #[arg(long)]
        endpoint: Option<String>,
        /// For an employee: the company card account their card payments are charged to.
        #[arg(long)]
        card_account: Option<String>,
        /// Whether they are still active: yes or no.
        #[arg(long, value_parser = invest::yes)]
        active: Option<bool>,
    },
    /// List terms of payment, or add, change or delete some.
    Terms {
        dir: PathBuf,
        /// Add terms with this name, such as "Net 30".
        #[arg(long)]
        add: Option<String>,
        /// Change the terms with this name.
        #[arg(long)]
        edit: Option<String>,
        /// Delete the terms with this name.
        #[arg(long)]
        delete: Option<String>,
        /// Due so many days after the document's date.
        #[arg(long)]
        days: Option<i32>,
        /// Due on this day of the next month.
        #[arg(long)]
        day_of_next_month: Option<i32>,
        /// With --day-of-next-month: documents dated after this day of their month are due a
        /// month later. Nought or less counts back from the month's end.
        #[arg(long, allow_hyphen_values = true)]
        cutoff: Option<i32>,
        /// An early-payment discount, as a percentage such as 2.
        #[arg(long)]
        discount: Option<String>,
        /// How many days the discount holds.
        #[arg(long)]
        discount_days: Option<i32>,
    },
    /// List the tax codes and rates, with what each charges on a day.
    TaxCodes {
        dir: PathBuf,
        /// The day, as YYYY-MM-DD. Today if left out.
        #[arg(long)]
        on: Option<String>,
    },
    /// Add or change a tax code: the rates it adds up, and how its tax behaves.
    TaxCode {
        dir: PathBuf,
        /// The code, such as SEA.
        code: String,
        #[arg(long)]
        name: Option<String>,
        /// The rates it adds up, by their codes, separated by commas, such as WA,WA-SEA.
        #[arg(long)]
        rates: Option<String>,
        /// Its e-invoice category: S, Z, E, AE, K, G or O.
        #[arg(long)]
        category: Option<String>,
        /// Why no tax is charged, in words.
        #[arg(long)]
        reason: Option<String>,
        /// Whether tax paid on purchases under it is reclaimed: yes or no.
        #[arg(long, value_parser = invest::yes)]
        recoverable: Option<bool>,
        /// Delete it instead.
        #[arg(long)]
        delete: bool,
    },
    /// Add or change a tax rate, or give it a value from a day.
    TaxRate {
        dir: PathBuf,
        /// The rate's code, such as WA-SEA.
        code: String,
        #[arg(long)]
        name: Option<String>,
        /// Its value, as a percentage such as 3.85, from the day --from gives.
        #[arg(long)]
        rate: Option<String>,
        /// The day the value takes effect, as YYYY-MM-DD.
        #[arg(long)]
        from: Option<String>,
        /// Where tax charged at this rate is kept, by path; made where it is not there yet.
        #[arg(long)]
        sales_account: Option<String>,
        /// Delete it instead.
        #[arg(long)]
        delete: bool,
    },
    /// List the tax packs Books comes with, or install tax codes and rates from one.
    TaxPack {
        dir: PathBuf,
        /// The pack: us or de. Left out, the packs are listed.
        pack: Option<String>,
        /// What to install, separated by commas: states such as WA,OR for us, codes for de.
        /// Left out, everything in the pack.
        #[arg(long, value_delimiter = ',')]
        states: Vec<String>,
        /// Where tax charged on sales is kept, by path; made where it is not there yet.
        #[arg(long)]
        sales_account: Option<String>,
        /// Where tax paid on purchases that is reclaimed is kept, by path.
        #[arg(long)]
        purchases_account: Option<String>,
        /// Keep each rate's tax in an account of its own, under the one given.
        #[arg(long)]
        per_rate: bool,
    },
    /// Bring in tax rates from a file, such as a state's published table of local rates.
    ImportTaxRates {
        dir: PathBuf,
        file: PathBuf,
        /// The day the rates take effect, where the file does not say, as YYYY-MM-DD.
        #[arg(long)]
        from: Option<String>,
        /// Only these codes from the file, separated by commas.
        #[arg(long, value_delimiter = ',')]
        only: Vec<String>,
        /// Where tax charged at new rates is kept, by path.
        #[arg(long)]
        sales_account: Option<String>,
        /// Only show what the file would bring in.
        #[arg(long)]
        preview: bool,
    },
    /// List the series numbers come from, or add or change one.
    Series {
        dir: PathBuf,
        /// Add a series of this kind: invoice, credit-note, quote, voucher, bill, customer,
        /// supplier, employee or job.
        #[arg(long)]
        add: Option<String>,
        /// Change the series with this name.
        #[arg(long)]
        edit: Option<String>,
        #[arg(long)]
        name: Option<String>,
        /// How a number is written, such as INV-{year}-{number:4}.
        #[arg(long)]
        pattern: Option<String>,
        /// Whether numbering starts again each year: yes or no.
        #[arg(long, value_parser = invest::yes)]
        yearly: Option<bool>,
        /// The number to start from.
        #[arg(long)]
        first: Option<u32>,
        /// Whether new numbers of its kind come from it: yes or no.
        #[arg(long, value_parser = invest::yes)]
        active: Option<bool>,
    },
    /// Write an invoice or credit note, issue one, show one, mark one sent, delete a draft, or
    /// make an invoice repeat.
    Invoice {
        dir: PathBuf,
        /// Write a new draft, from --to, --line and the rest.
        #[arg(long)]
        new: bool,
        /// A credit note rather than an invoice.
        #[arg(long)]
        credit_note: bool,
        /// The customer: a name or a number.
        #[arg(long)]
        to: Option<String>,
        #[arg(long)]
        date: Option<String>,
        /// When payment is due, where it is not what the terms say.
        #[arg(long)]
        due: Option<String>,
        /// Terms of payment, by name.
        #[arg(long)]
        terms: Option<String>,
        /// The currency's code, where it is not the contact's or the book's.
        #[arg(long)]
        currency: Option<String>,
        /// A line: description;quantity;price;account;tax code. Give one for each line. The
        /// days it was for may follow the tax code: ;for 2027-01-04, ;for 2027-01-04 to
        /// 2027-01-08, ;from 2027-01-04 or ;until 2027-01-08.
        #[arg(long = "line")]
        lines: Vec<String>,
        /// Words printed on it.
        #[arg(long)]
        notes: Option<String>,
        /// Show the document with this number or id.
        #[arg(long)]
        show: Option<String>,
        /// Say what posting the draft with this id would do.
        #[arg(long)]
        preview: Option<String>,
        /// Delete the draft with this id.
        #[arg(long)]
        delete: Option<String>,
        /// For a document in another currency than its accounts: so much of theirs for one of
        /// its own.
        #[arg(long)]
        rate: Option<String>,
        /// Prices include tax.
        #[arg(long)]
        prices_include_tax: bool,
        /// Issue it: with --new, the new draft at once; or else the draft with this id.
        #[arg(long, num_args = 0..=1, default_missing_value = "")]
        issue: Option<String>,
        /// Record that the document with this number went out some other way.
        #[arg(long)]
        mark_sent: Option<String>,
        /// How it went out, for --mark-sent.
        #[arg(long)]
        note: Option<String>,
        /// The job it is for: its number or name.
        #[arg(long)]
        job: Option<String>,
        /// With --new, add every cost waiting to be charged on to the customer.
        #[arg(long)]
        charge_costs: bool,
        /// The markup on costs charged on, as a percentage, such as 15.
        #[arg(long)]
        markup: Option<String>,
        /// Make an invoice repeat: with --new, the new one; or else the invoice, or repeating
        /// invoice, with this number or id.
        #[arg(long, num_args = 0..=1, default_missing_value = "")]
        repeat: Option<String>,
        /// How often it repeats: daily, weekly, monthly or yearly. Monthly when left out.
        #[arg(long)]
        every: Option<String>,
        /// Every how many days, weeks, months or years.
        #[arg(long)]
        interval: Option<u16>,
        /// The first date one is made on, as YYYY-MM-DD; one period after the invoice's own
        /// date when left out.
        #[arg(long)]
        starts: Option<String>,
        /// It ends after this many in all.
        #[arg(long)]
        times: Option<u32>,
        /// It ends with the last date on or before this one.
        #[arg(long)]
        until: Option<String>,
        /// Leave each repeat as a draft to look over, rather than issuing it.
        #[arg(long)]
        draft_each: bool,
        /// Make each repeat only when entered from the schedules, rather than when the book
        /// opens.
        #[arg(long)]
        ask: bool,
    },
    /// Write a quote, issue one, show one, mark one sent, delete a draft, accept or decline
    /// one, or make an invoice of an accepted one.
    Quote {
        dir: PathBuf,
        /// Write a new draft, from --to, --line and the rest.
        #[arg(long)]
        new: bool,
        /// The customer: a name or a number.
        #[arg(long)]
        to: Option<String>,
        #[arg(long)]
        date: Option<String>,
        /// The last day the quote holds.
        #[arg(long)]
        valid_until: Option<String>,
        /// The currency's code, where it is not the contact's or the book's.
        #[arg(long)]
        currency: Option<String>,
        /// A line: description;quantity;price;account;tax code. Give one for each line. The
        /// days it was for may follow the tax code: ;for 2027-01-04, ;for 2027-01-04 to
        /// 2027-01-08, ;from 2027-01-04 or ;until 2027-01-08.
        #[arg(long = "line")]
        lines: Vec<String>,
        /// Words printed on it.
        #[arg(long)]
        notes: Option<String>,
        /// The job it is for: its number or name.
        #[arg(long)]
        job: Option<String>,
        /// Prices include tax.
        #[arg(long)]
        prices_include_tax: bool,
        /// Show the quote with this number or id.
        #[arg(long)]
        show: Option<String>,
        /// Delete the draft with this id.
        #[arg(long)]
        delete: Option<String>,
        /// Issue it, giving it its number: with --new, the new draft at once; or else the
        /// draft with this id.
        #[arg(long, num_args = 0..=1, default_missing_value = "")]
        issue: Option<String>,
        /// Record that the quote with this number went out some other way.
        #[arg(long)]
        mark_sent: Option<String>,
        /// How it went out, for --mark-sent.
        #[arg(long)]
        note: Option<String>,
        /// Record that the customer accepted the quote with this number.
        #[arg(long)]
        accept: Option<String>,
        /// Record that the customer declined the quote with this number.
        #[arg(long)]
        decline: Option<String>,
        /// Make a draft invoice of the accepted quote with this number.
        #[arg(long)]
        invoice: Option<String>,
    },
    /// Add, change, close, reopen, show or delete a job: a piece of work for a customer, or
    /// with a supplier, that documents and their lines name.
    Job {
        dir: PathBuf,
        /// Add a job with this name, for the contact given by --for.
        #[arg(long)]
        add: Option<String>,
        /// Change the job with this number or name.
        #[arg(long)]
        edit: Option<String>,
        /// Close the job with this number or name, so nothing new names it.
        #[arg(long)]
        close: Option<String>,
        /// Open the closed job with this number or name again.
        #[arg(long)]
        reopen: Option<String>,
        /// Show the job with this number or name: its documents, its costs waiting to be
        /// charged on, and what it has earned less what it has cost.
        #[arg(long)]
        show: Option<String>,
        /// Delete the job with this number or name, if nothing names it.
        #[arg(long)]
        delete: Option<String>,
        /// The customer or supplier a new job is for: a name or a number.
        #[arg(long = "for")]
        contact: Option<String>,
        /// Its new name, for --edit.
        #[arg(long)]
        name: Option<String>,
        /// Its number; left out, the next the job series gives.
        #[arg(long)]
        number: Option<String>,
        /// The customer's own reference for it.
        #[arg(long)]
        reference: Option<String>,
        /// What it is charged at: a line for it typed with no price takes it.
        #[arg(long)]
        rate: Option<String>,
        #[arg(long)]
        notes: Option<String>,
    },
    /// List the jobs, with what each has earned less what it has cost.
    Jobs {
        dir: PathBuf,
        /// Only one contact's: a name, a number or an id.
        #[arg(long = "for")]
        contact: Option<String>,
        /// Closed jobs too.
        #[arg(long)]
        closed: bool,
        /// Words to find in the number, the name, the reference or the contact's name.
        #[arg(long)]
        search: Option<String>,
    },
    /// List the costs on bills and vouchers that wait to be charged on to customers.
    Costs {
        dir: PathBuf,
        /// Only one customer's: a name, a number or an id.
        #[arg(long = "for")]
        contact: Option<String>,
        /// Only one job's: its number or name.
        #[arg(long)]
        job: Option<String>,
    },
    /// List invoices, credit notes and quotes; with --purchases, bills, supplier credits and
    /// vouchers.
    Invoices {
        dir: PathBuf,
        #[arg(long)]
        purchases: bool,
        /// Only one kind: invoice, credit-note, quote, bill, supplier-credit or voucher.
        #[arg(long)]
        kind: Option<String>,
        /// Only draft, issued (or entered), cancelled, accepted or declined documents.
        #[arg(long)]
        state: Option<String>,
        /// Only what is past due with something still to pay.
        #[arg(long)]
        overdue: bool,
        /// Only what falls due within seven days, or is overdue, with something still to pay.
        #[arg(long)]
        due: bool,
        /// Only those with one contact: a name, a number or an id.
        #[arg(long)]
        contact: Option<String>,
        /// Only those for one job: its number or name.
        #[arg(long)]
        job: Option<String>,
        /// Words to find in the number, the contact's name or the notes.
        #[arg(long)]
        search: Option<String>,
    },
    /// Write a supplier's bill or credit, enter one, show one, reopen one, or delete a draft.
    Bill {
        dir: PathBuf,
        /// Write a new draft, from --from, --line and the rest.
        #[arg(long)]
        new: bool,
        /// A supplier's credit rather than a bill.
        #[arg(long)]
        credit: bool,
        /// The supplier: a name or a number.
        #[arg(long)]
        from: Option<String>,
        /// The supplier's own number for it.
        #[arg(long)]
        number: Option<String>,
        #[arg(long)]
        date: Option<String>,
        /// When payment is due, where it is not what the terms say.
        #[arg(long)]
        due: Option<String>,
        /// Terms of payment, by name.
        #[arg(long)]
        terms: Option<String>,
        /// The currency's code, where it is not the contact's or the book's.
        #[arg(long)]
        currency: Option<String>,
        /// A line: description;quantity;price;account;tax code. Give one for each line. The
        /// days it was for may follow the tax code: ;for 2027-01-04, ;for 2027-01-04 to
        /// 2027-01-08, ;from 2027-01-04 or ;until 2027-01-08.
        #[arg(long = "line")]
        lines: Vec<String>,
        /// Words printed on it.
        #[arg(long)]
        notes: Option<String>,
        /// Show the document with this number or id.
        #[arg(long)]
        show: Option<String>,
        /// Say what posting the draft with this id would do.
        #[arg(long)]
        preview: Option<String>,
        /// Delete the draft with this id.
        #[arg(long)]
        delete: Option<String>,
        /// For a document in another currency than its accounts: so much of theirs for one of
        /// its own.
        #[arg(long)]
        rate: Option<String>,
        /// Enter it: with --new, the new draft at once; or else the draft with this id.
        #[arg(long, num_args = 0..=1, default_missing_value = "")]
        enter: Option<String>,
        /// Take the bill with this number back to a draft, while nothing is allocated to it.
        #[arg(long)]
        reopen: Option<String>,
        /// The job each line is for, its number or name: the supplier's, or a customer's whose
        /// cost it is.
        #[arg(long)]
        job: Option<String>,
        /// The customer each line's cost is to be charged on to: a name or a number.
        #[arg(long)]
        charge_to: Option<String>,
    },
    /// Write an expense voucher, enter one, show one, reopen one, or delete a draft. A line
    /// ending `;card` was paid with the company card.
    Voucher {
        dir: PathBuf,
        /// Write a new draft, from --for, --line and the rest.
        #[arg(long)]
        new: bool,
        /// The employee: a name or a number.
        #[arg(long = "for")]
        employee: Option<String>,
        #[arg(long)]
        date: Option<String>,
        /// When payment is due, where it is not what the terms say.
        #[arg(long)]
        due: Option<String>,
        /// Terms of payment, by name.
        #[arg(long)]
        terms: Option<String>,
        /// The currency's code, where it is not the contact's or the book's.
        #[arg(long)]
        currency: Option<String>,
        /// A line: description;quantity;price;account;tax code. Give one for each line. The
        /// days it was for may follow the tax code: ;for 2027-01-04, ;for 2027-01-04 to
        /// 2027-01-08, ;from 2027-01-04 or ;until 2027-01-08.
        #[arg(long = "line")]
        lines: Vec<String>,
        /// Words printed on it.
        #[arg(long)]
        notes: Option<String>,
        /// Show the document with this number or id.
        #[arg(long)]
        show: Option<String>,
        /// Say what posting the draft with this id would do.
        #[arg(long)]
        preview: Option<String>,
        /// Delete the draft with this id.
        #[arg(long)]
        delete: Option<String>,
        /// For a document in another currency than its accounts: so much of theirs for one of
        /// its own.
        #[arg(long)]
        rate: Option<String>,
        /// Enter it: with --new, the new draft at once; or else the draft with this id.
        #[arg(long, num_args = 0..=1, default_missing_value = "")]
        enter: Option<String>,
        /// Take the voucher with this number back to a draft.
        #[arg(long)]
        reopen: Option<String>,
        /// The job each line is for, its number or name: a customer's whose cost it is.
        #[arg(long)]
        job: Option<String>,
        /// The customer each line's cost is to be charged on to: a name or a number.
        #[arg(long)]
        charge_to: Option<String>,
    },
    /// Write a credit note of an issued invoice, or a credit of an entered bill, with its lines.
    Credit {
        dir: PathBuf,
        /// The invoice's or bill's number, or its id.
        invoice: String,
        #[arg(long)]
        date: Option<String>,
        /// Issue or enter it at once.
        #[arg(long)]
        issue: bool,
    },
    /// Cancel an issued invoice with a credit note for all of it.
    Cancel {
        dir: PathBuf,
        /// The invoice's number, or its id.
        invoice: String,
        /// The credit note's date, which its tax counts on; today when left out.
        #[arg(long)]
        date: Option<String>,
    },
    /// Make an invoice, credit note or expense claim into a PDF, or an issued invoice or credit
    /// note into an e-invoice. An issued invoice's or credit note's file is kept with the book
    /// as the copy sent, and the send recorded, so that undoing it asks first; a draft's or an
    /// expense claim's is only written.
    InvoiceFile {
        dir: PathBuf,
        /// The document's number, or its id.
        invoice: String,
        /// Where to write the file.
        #[arg(long)]
        out: PathBuf,
        /// What to write: a PDF; Factur-X, a PDF with the invoice's data inside it; or
        /// XRechnung, the data alone, for German public bodies.
        #[arg(long, value_enum, default_value = "pdf")]
        format: InvoiceFormatArgument,
        /// Only write the file: keep no copy and record no send.
        #[arg(long)]
        preview: bool,
    },
    /// Say which template business documents are set with; save it or the built-in one to a
    /// file to start from; use one from a file; or go back to the built-in one.
    Template {
        dir: PathBuf,
        /// Write the template documents are set with to this file.
        #[arg(long)]
        save: Option<PathBuf>,
        /// Write the template Books comes with to this file.
        #[arg(long)]
        save_built_in: Option<PathBuf>,
        /// Set documents with the template in this file, once it has set a sample.
        #[arg(long = "use")]
        use_file: Option<PathBuf>,
        /// Go back to the template Books comes with.
        #[arg(long)]
        built_in: bool,
    },
    /// Record money received or paid, or paid back, settling what it is for.
    Pay {
        dir: PathBuf,
        /// Who the money came from: a customer, or with --refund a supplier paying back.
        #[arg(long)]
        from: Option<String>,
        /// Who the money went to: a supplier or an employee, or with --refund a customer paid
        /// back.
        #[arg(long)]
        to: Option<String>,
        /// Money paid back, rather than paid.
        #[arg(long)]
        refund: bool,
        /// How much moved, in the money account's currency.
        #[arg(long)]
        amount: String,
        /// The bank, cash or card account it went through; the last one used when left out.
        #[arg(long)]
        account: Option<String>,
        /// The day it moved; today when left out.
        #[arg(long)]
        date: Option<String>,
        /// What it settles: a document's number or a transaction's id, then :amount and
        /// :discount where not as the app proposes. Give one for each, all in one currency.
        /// Leave out to settle as the app proposes, in the contact's own currency where
        /// anything is open in it: an exact match first, then the oldest due.
        #[arg(long = "for")]
        settles: Vec<String>,
        /// Settle nothing yet: all of it waits on account.
        #[arg(long)]
        on_account: bool,
        /// A small difference written off.
        #[arg(long)]
        write_off: Option<String>,
        /// For money in another currency than what is owed: so much of what is owed for one
        /// of the money's.
        #[arg(long)]
        rate: Option<String>,
        /// A cheque number or other reference.
        #[arg(long)]
        number: Option<String>,
        /// What the transaction is called; the contact's name when left out.
        #[arg(long)]
        description: Option<String>,
    },
    /// Set a credit, money on account or a refund against what it settles, or take such
    /// settings apart.
    Allocate {
        dir: PathBuf,
        /// The credit or payment: its number, or its transaction's id.
        from: Option<String>,
        /// What it settles: a number or a transaction's id, then :amount where not as much as
        /// it can. Give one for each.
        #[arg(long)]
        to: Vec<String>,
        /// Take an allocation apart, by the id `books invoice --show` gives. Give one for each.
        #[arg(long)]
        release: Vec<String>,
    },
    /// List what is still open: everyone's, or one contact's.
    OpenItems {
        dir: PathBuf,
        /// One contact's: a name, a number or an id.
        #[arg(long)]
        contact: Option<String>,
        /// Only what customers owe, or are owed.
        #[arg(long, conflicts_with = "purchases")]
        sales: bool,
        /// Only what suppliers and employees are owed, or owe.
        #[arg(long)]
        purchases: bool,
        /// As things stood at the end of this day.
        #[arg(long)]
        on: Option<String>,
        /// Settled items too.
        #[arg(long)]
        settled: bool,
    },
    /// What is open on a day, by contact, in buckets of days past due, credits apart.
    Ageing {
        dir: PathBuf,
        /// What the business owes, rather than what it is owed.
        #[arg(long)]
        purchases: bool,
        /// At the end of this day; today when left out.
        #[arg(long)]
        on: Option<String>,
        /// Count the days from each document's date, not from when it fell due.
        #[arg(long)]
        by_date: bool,
    },
    /// List each customer with something overdue and the reminder due next, and the reminders
    /// sent.
    Reminders {
        dir: PathBuf,
        /// What is overdue at the end of this day, as YYYY-MM-DD; today when left out.
        #[arg(long)]
        on: Option<String>,
    },
    /// Write a customer's reminder of what is overdue, as a PDF letter in their language, and
    /// record it as sent, with the letter kept with the book: a first reminder, then a second,
    /// then a final notice.
    Remind {
        dir: PathBuf,
        /// The customer: a name, a number or an id.
        #[arg(long)]
        contact: String,
        /// The currency of what is overdue, by code, where they owe in more than one.
        #[arg(long)]
        currency: Option<String>,
        /// The letter's date, as YYYY-MM-DD: what is overdue at the end of it. Today when left
        /// out.
        #[arg(long)]
        on: Option<String>,
        /// Where to write the letter.
        #[arg(long)]
        out: PathBuf,
        /// Only write the letter: record no reminder and keep no copy.
        #[arg(long)]
        preview: bool,
    },
    /// Write a contact's statement of account over dates, as a PDF letter in their language to
    /// send them. Nothing is recorded. Without dates, this financial year.
    StatementLetter {
        dir: PathBuf,
        /// The contact: a name, a number or an id.
        #[arg(long)]
        contact: String,
        /// What they owe the business (sales), or what it owes them (purchases). Left out, what
        /// they owe where they are a customer.
        #[arg(long, value_enum)]
        side: Option<SideArgument>,
        /// Which of their accounts, by its currency's code, where they have more than one.
        #[arg(long)]
        currency: Option<String>,
        /// Dates by name, as for `report`.
        #[arg(long, value_enum, conflicts_with_all = ["from", "to"])]
        period: Option<PresetArgument>,
        /// The first date, as YYYY-MM-DD.
        #[arg(long)]
        from: Option<String>,
        /// The last date, as YYYY-MM-DD.
        #[arg(long)]
        to: Option<String>,
        /// The letter's date, and the day the dates count from, as YYYY-MM-DD, instead of
        /// today.
        #[arg(long)]
        today: Option<String>,
        /// Where to write the letter.
        #[arg(long)]
        out: PathBuf,
    },
    /// Show or change how cost is worked out, the tax rules, and what accounts are for.
    Investing {
        dir: PathBuf,
        /// The account to change. Leave out to change the book's own settings.
        #[arg(long)]
        account: Option<String>,
        /// fifo, lifo, average or chosen; for an account, also book, to take the book's.
        #[arg(long)]
        cost_basis: Option<String>,
        /// For the book: none, or us for the United States'.
        #[arg(long)]
        tax_rules: Option<String>,
        /// For an account: taxable, deferred (as an IRA) or exempt (as a Roth IRA).
        #[arg(long)]
        tax: Option<String>,
        /// For an income account: gains, when realized gains are posted to it, or none.
        #[arg(long)]
        role: Option<String>,
    },
    /// Serve a book to the interface over a local port. For development and tests only.
    #[cfg(feature = "dev-server")]
    Serve {
        dir: PathBuf,
        #[arg(long, default_value_t = 4319)]
        port: u16,
        /// A folder to watch: new files in it are added to the book as documents once they
        /// stop growing. They are left where they are.
        #[arg(long)]
        watch: Option<PathBuf>,
        /// Fetch prices from the recorded responses in this folder. Without it, the server
        /// offers no fetching: it never reaches the services themselves.
        #[arg(long)]
        fetch_fixtures: Option<PathBuf>,
    },
    /// The reading helper: reads the files given on standard input and answers on standard
    /// output. The program starts it itself; a person has no need to.
    #[command(hide = true)]
    ReadDocuments,
}

/// Where `books sample --business` puts its business.
#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
enum CountryArgument {
    Us,
    De,
}

impl From<CountryArgument> for books_app::Country {
    fn from(country: CountryArgument) -> Self {
        match country {
            CountryArgument::Us => books_app::Country::Us,
            CountryArgument::De => books_app::Country::De,
        }
    }
}

/// What `books invoice-file` writes, spelled as `books contact --format` takes it.
#[derive(Clone, Copy, ValueEnum)]
enum InvoiceFormatArgument {
    Pdf,
    #[value(name = "factur-x", aliases = ["facturx", "factur_x", "zugferd"])]
    Facturx,
    Xrechnung,
}

impl From<InvoiceFormatArgument> for books_app::api::InvoiceFormat {
    fn from(format: InvoiceFormatArgument) -> Self {
        use books_app::api::InvoiceFormat;
        match format {
            InvoiceFormatArgument::Pdf => InvoiceFormat::Pdf,
            InvoiceFormatArgument::Facturx => InvoiceFormat::FacturX,
            InvoiceFormatArgument::Xrechnung => InvoiceFormat::Xrechnung,
        }
    }
}

/// The kinds of trade `books trade` enters.
#[derive(Clone, Copy, ValueEnum)]
enum TradeKindArgument {
    Buy,
    Sell,
    Dividend,
    Reinvest,
    ReturnOfCapital,
    Opening,
    Move,
    Split,
    Merger,
    SpinOff,
}

/// What `books mark` says a transaction is.
#[derive(Clone, Copy, ValueEnum)]
enum MarkArgument {
    Split,
    Merger,
    SpinOff,
    Move,
    None,
}

impl From<MarkArgument> for books_app::api::MarkKind {
    fn from(kind: MarkArgument) -> Self {
        use books_app::api::MarkKind;
        match kind {
            MarkArgument::Split => MarkKind::Split,
            MarkArgument::Merger => MarkKind::Merger,
            MarkArgument::SpinOff => MarkKind::SpinOff,
            MarkArgument::Move => MarkKind::Move,
            MarkArgument::None => MarkKind::None,
        }
    }
}

impl From<TradeKindArgument> for books_app::api::TradeKind {
    fn from(kind: TradeKindArgument) -> Self {
        use books_app::api::TradeKind;
        match kind {
            TradeKindArgument::Buy => TradeKind::Buy,
            TradeKindArgument::Sell => TradeKind::Sell,
            TradeKindArgument::Dividend => TradeKind::Dividend,
            TradeKindArgument::Reinvest => TradeKind::Reinvest,
            TradeKindArgument::ReturnOfCapital => TradeKind::ReturnOfCapital,
            TradeKindArgument::Opening => TradeKind::Opening,
            TradeKindArgument::Move => TradeKind::Move,
            TradeKindArgument::Split => TradeKind::Split,
            TradeKindArgument::Merger => TradeKind::Merger,
            TradeKindArgument::SpinOff => TradeKind::SpinOff,
        }
    }
}

#[derive(Clone, Copy, ValueEnum)]
enum FormatArgument {
    Ofx,
    Qif,
    Csv,
    Camt,
    Mt940,
}

impl From<FormatArgument> for SampleFormat {
    fn from(format: FormatArgument) -> Self {
        match format {
            FormatArgument::Ofx => SampleFormat::Ofx,
            FormatArgument::Qif => SampleFormat::Qif,
            FormatArgument::Csv => SampleFormat::Csv,
            FormatArgument::Camt => SampleFormat::Camt,
            FormatArgument::Mt940 => SampleFormat::Mt940,
        }
    }
}

#[derive(Clone, Copy, ValueEnum)]
enum DocumentKindArgument {
    Receipt,
    Invoice,
    CreditNote,
    Statement,
    Contract,
    Other,
}

impl From<DocumentKindArgument> for DocumentKind {
    fn from(kind: DocumentKindArgument) -> Self {
        match kind {
            DocumentKindArgument::Receipt => DocumentKind::Receipt,
            DocumentKindArgument::Invoice => DocumentKind::Invoice,
            DocumentKindArgument::CreditNote => DocumentKind::CreditNote,
            DocumentKindArgument::Statement => DocumentKind::Statement,
            DocumentKindArgument::Contract => DocumentKind::Contract,
            DocumentKindArgument::Other => DocumentKind::Other,
        }
    }
}

#[derive(Clone, Copy, ValueEnum)]
enum PresetArgument {
    Today,
    ThisMonth,
    LastMonth,
    ThisQuarter,
    LastQuarter,
    ThisYear,
    LastYear,
    YearToDate,
    #[value(name = "last-12-months")]
    Last12Months,
}

impl From<PresetArgument> for DatePreset {
    fn from(preset: PresetArgument) -> Self {
        match preset {
            PresetArgument::Today => DatePreset::Today,
            PresetArgument::ThisMonth => DatePreset::ThisMonth,
            PresetArgument::LastMonth => DatePreset::LastMonth,
            PresetArgument::ThisQuarter => DatePreset::ThisQuarter,
            PresetArgument::LastQuarter => DatePreset::LastQuarter,
            PresetArgument::ThisYear => DatePreset::ThisYear,
            PresetArgument::LastYear => DatePreset::LastYear,
            PresetArgument::YearToDate => DatePreset::YearToDate,
            PresetArgument::Last12Months => DatePreset::Last12Months,
        }
    }
}

#[derive(Clone, Copy, ValueEnum)]
enum SideArgument {
    Sales,
    Purchases,
}

impl From<SideArgument> for InvoiceSide {
    fn from(side: SideArgument) -> Self {
        match side {
            SideArgument::Sales => InvoiceSide::Sales,
            SideArgument::Purchases => InvoiceSide::Purchases,
        }
    }
}

#[derive(Clone, Copy, ValueEnum)]
enum SortArgument {
    Name,
    Total,
    Oldest,
}

impl From<SortArgument> for BusinessSort {
    fn from(sort: SortArgument) -> Self {
        match sort {
            SortArgument::Name => BusinessSort::Name,
            SortArgument::Total => BusinessSort::Total,
            SortArgument::Oldest => BusinessSort::Oldest,
        }
    }
}

#[derive(Clone, Copy, ValueEnum)]
enum CompareArgument {
    Previous,
    Year,
}

#[derive(Clone, Copy, ValueEnum)]
enum MeasureArgument {
    Total,
    MoneyIn,
    MoneyOut,
    Transactions,
    Average,
}

impl From<MeasureArgument> for ExploreMeasure {
    fn from(measure: MeasureArgument) -> Self {
        match measure {
            MeasureArgument::Total => ExploreMeasure::Total,
            MeasureArgument::MoneyIn => ExploreMeasure::MoneyIn,
            MeasureArgument::MoneyOut => ExploreMeasure::MoneyOut,
            MeasureArgument::Transactions => ExploreMeasure::Transactions,
            MeasureArgument::Average => ExploreMeasure::Average,
        }
    }
}

#[derive(Clone, Copy, ValueEnum)]
enum PeriodArgument {
    Month,
    Quarter,
    Year,
}

#[derive(Clone, Copy, ValueEnum)]
enum FileArgument {
    Csv,
    Xlsx,
    Pdf,
}

impl From<FileArgument> for FileFormat {
    fn from(format: FileArgument) -> Self {
        match format {
            FileArgument::Csv => FileFormat::Csv,
            FileArgument::Xlsx => FileFormat::Xlsx,
            FileArgument::Pdf => FileFormat::Pdf,
        }
    }
}

#[derive(Clone, Copy, ValueEnum)]
enum PaperArgument {
    A4,
    Letter,
}

impl From<PaperArgument> for Paper {
    fn from(paper: PaperArgument) -> Self {
        match paper {
            PaperArgument::A4 => Paper::A4,
            PaperArgument::Letter => Paper::UsLetter,
        }
    }
}

impl From<PeriodArgument> for BudgetPeriodKind {
    fn from(period: PeriodArgument) -> Self {
        match period {
            PeriodArgument::Month => BudgetPeriodKind::Month,
            PeriodArgument::Quarter => BudgetPeriodKind::Quarter,
            PeriodArgument::Year => BudgetPeriodKind::Year,
        }
    }
}

#[derive(Clone, Copy, ValueEnum)]
enum KindArgument {
    Asset,
    Liability,
    Equity,
    Income,
    Expense,
}

impl From<KindArgument> for AccountKind {
    fn from(kind: KindArgument) -> Self {
        match kind {
            KindArgument::Asset => AccountKind::Asset,
            KindArgument::Liability => AccountKind::Liability,
            KindArgument::Equity => AccountKind::Equity,
            KindArgument::Income => AccountKind::Income,
            KindArgument::Expense => AccountKind::Expense,
        }
    }
}

/// Reads `ACCOUNT=QUANTITY` or `ACCOUNT=QUANTITY@VALUE`.
fn parse_split(text: &str) -> Result<NewSplit, String> {
    let (account, amounts) = text
        .rsplit_once('=')
        .ok_or("write a split as ACCOUNT=QUANTITY, such as Groceries=54.20")?;
    let (quantity, value) = match amounts.split_once('@') {
        Some((quantity, value)) => (quantity, Some(value)),
        None => (amounts, None),
    };
    let (account, quantity) = (account.trim(), quantity.trim());
    if account.is_empty() || quantity.is_empty() {
        return Err("a split needs both an account and a quantity".into());
    }
    Ok(NewSplit {
        id: None,
        account: account.to_owned(),
        quantity: quantity.to_owned(),
        value: value.map(|value| value.trim().to_owned()),
        memo: None,
        action: None,
    })
}

/// Why a command did not succeed.
enum Failure {
    /// The engine refused the request.
    Engine(AppError),
    /// A document could not be read or made.
    Reader(books_reader::Failure),
    /// A file or folder could not be used.
    Io { what: String, source: io::Error },
    /// The command line left out something the command needs.
    Usage(String),
    /// Fetching prices was refused before anything was asked, or the keychain failed.
    Fetch(ErrorReport),
}

impl From<AppError> for Failure {
    fn from(error: AppError) -> Self {
        Failure::Engine(error)
    }
}

impl From<books_reader::Failure> for Failure {
    fn from(error: books_reader::Failure) -> Self {
        Failure::Reader(error)
    }
}

impl Failure {
    fn io(what: impl Into<String>) -> impl FnOnce(io::Error) -> Failure {
        let what = what.into();
        move |source| Failure::Io { what, source }
    }

    fn usage(what: &str) -> Failure {
        Failure::Usage(what.to_owned())
    }

    fn report(&self, json: bool) {
        let (code, message) = match self {
            Failure::Engine(error) => (error.code(), error.to_string()),
            Failure::Reader(error) => (error.code, error.to_string()),
            Failure::Io { what, source } => ("cli.io", format!("{what}: {source}")),
            Failure::Usage(message) => ("cli.usage", message.clone()),
            Failure::Fetch(report) => (report.code.as_str(), report.message.clone()),
        };
        if json {
            let body = serde_json::json!({ "error": { "code": code, "message": message } });
            output::complain(&format!("{body:#}\n"));
        } else {
            output::complain(&format!("error[{code}]: {message}\n"));
        }
    }
}

/// The stack the program runs on. Unoptimised, the parser clap writes for this many commands,
/// and `run` with every command's locals, need more than Windows gives a program's first thread
/// (1 MB), so everything runs on a thread with the room Linux gives one.
const STACK: usize = 8 * 1024 * 1024;

fn main() -> ExitCode {
    match std::thread::Builder::new().stack_size(STACK).spawn(start) {
        // A panic has already said what went wrong.
        Ok(thread) => thread.join().unwrap_or(ExitCode::FAILURE),
        Err(_) => start(),
    }
}

fn start() -> ExitCode {
    let cli = Cli::parse();
    let done = run(&cli).and_then(|code| {
        output::finished().map_err(Failure::io("could not write the output"))?;
        Ok(code)
    });
    match done {
        Ok(code) => code,
        Err(failure) => {
            failure.report(cli.json);
            ExitCode::FAILURE
        }
    }
}

fn run(cli: &Cli) -> Result<ExitCode, Failure> {
    let json = cli.json;
    match &cli.command {
        Commands::New {
            dir,
            name,
            currency,
            empty,
        } => {
            let name = name.clone().unwrap_or_else(|| folder_name(dir));
            let book = NewBook {
                name,
                currency: currency.clone(),
                starter_accounts: !*empty,
            };
            let app = App::create(dir, &book, identity()?)?;
            let info = app.book_view()?;
            print(json, &info, || {
                format!(
                    "Created the book `{}` in {} ({}, {} accounts).\n",
                    info.name,
                    dir.display(),
                    info.base_currency.code,
                    info.account_count
                )
            });
        }
        Commands::Info { dir } => {
            let info = open(dir)?.book_view()?;
            print(json, &info, || render_info(&info));
        }
        Commands::Accounts { dir } => {
            let view = open(dir)?.accounts_view()?;
            print(json, &view, || render_accounts(&view));
        }
        Commands::AddAccount {
            dir,
            name,
            parent,
            kind,
            commodity,
            code,
            placeholder,
        } => {
            let command = Command::CreateAccount(CreateAccount {
                name: name.clone(),
                parent: parent.clone(),
                kind: kind.map(AccountKind::from),
                commodity: commodity.clone(),
                code: code.clone(),
                placeholder: *placeholder,
            });
            let outcome = open(dir)?.dispatch(command)?;
            print(json, &outcome, || render_outcome(&outcome));
        }
        Commands::Post {
            dir,
            date,
            description,
            number,
            currency,
            splits,
        } => {
            // Today, by this machine's own calendar and time zone.
            let date = date
                .clone()
                .unwrap_or_else(|| jiff::ZonedDateTime::now().date().to_string());
            let command = Command::PostTransaction(PostTransaction {
                contact: None,
                date,
                description: description.clone(),
                number: number.clone(),
                currency: currency.clone(),
                notes: None,
                splits: splits.clone(),
            });
            let outcome = open(dir)?.dispatch(command)?;
            print(json, &outcome, || render_outcome(&outcome));
        }
        Commands::Undo { dir, confirm } => {
            let outcome = open(dir)?.dispatch(if *confirm {
                Command::UndoConfirmed
            } else {
                Command::Undo
            })?;
            print(json, &outcome, || render_outcome(&outcome));
        }
        Commands::Redo { dir } => {
            let outcome = open(dir)?.dispatch(Command::Redo)?;
            print(json, &outcome, || render_outcome(&outcome));
        }
        Commands::History { dir, limit } => {
            let history = open(dir)?.history_view(*limit)?;
            print(json, &history, || render_history(&history));
        }
        Commands::Verify { dir, originals } => {
            let app = open(dir)?;
            let mut report = app.verify_view()?;
            if *originals {
                let fully = app.verify_originals_view()?;
                // A missing original is reported by both; once is enough.
                for problem in fully.problems {
                    if !report.problems.contains(&problem) {
                        report.problems.push(problem);
                    }
                }
                report.healthy = report.problems.is_empty();
            }
            print(json, &report, || render_verify(&report));
            if !report.healthy {
                return Ok(ExitCode::from(2));
            }
        }
        Commands::AddDocument {
            dir,
            files,
            kind,
            transaction,
            wait,
        } => {
            let mut app = open(dir)?;
            let mut offered = Vec::with_capacity(files.len());
            for file in files {
                let bytes = std::fs::read(file)
                    .map_err(Failure::io(format!("could not read {}", file.display())))?;
                offered.push(DocumentFile {
                    file_name: file
                        .file_name()
                        .map(|name| name.to_string_lossy().into_owned())
                        .unwrap_or_default(),
                    content: STANDARD.encode(bytes),
                });
            }
            let outcome = app.dispatch(Command::AddDocuments(AddDocuments {
                files: offered,
                origin: DocumentOrigin::Added,
                kind: kind.map(DocumentKind::from),
                link: transaction
                    .as_ref()
                    .map(|id| DocumentTargetRef::Transaction(TargetId { id: id.clone() })),
            }))?;
            print(json, &outcome, || render_outcome(&outcome));
            if *wait && let CommandResult::DocumentsAdded(added) = &outcome.result {
                read_now(&app, &added.added)?;
            }
        }
        Commands::ReadDocumentsAgain { dir, ids } => {
            let mut app = open(dir)?;
            let ids = if ids.is_empty() {
                app.documents_view(&DocumentsQuery {
                    filter: String::new(),
                    state: None,
                    kind: None,
                    offset: 0,
                    limit: u32::MAX,
                    locale: None,
                    review: None,
                })?
                .rows
                .into_iter()
                .map(|row| row.id)
                .collect()
            } else {
                ids.clone()
            };
            let outcome = app.dispatch(Command::ReadAgain(DocumentIds { ids: ids.clone() }))?;
            print(json, &outcome, || render_outcome(&outcome));
            read_now(&app, &ids)?;
        }
        Commands::Documents {
            dir,
            filter,
            waiting,
            limit,
        } => {
            let view = open(dir)?.documents_view(&DocumentsQuery {
                filter: filter.clone(),
                state: waiting.then_some(DocumentState::Waiting),
                kind: None,
                offset: 0,
                limit: *limit,
                locale: None,
                review: None,
            })?;
            print(json, &view, || render_documents(&view));
        }
        Commands::SampleDocuments {
            dir,
            book: Some(book),
            account,
            pictures,
            count,
            seed,
            ..
        } => {
            use books_reader::samples::{self, Locale, Look, Wanted};

            let started = std::time::Instant::now();
            let pdfium = books_reader::pdf::pdfium(&books_reader::native_folders())?;
            let planned = open(book)?.plan_sample_documents(&DocumentsSpec {
                count: *count,
                seed: *seed,
                account: account.clone(),
            })?;
            let locale = match planned.currency.as_str() {
                "GBP" => Locale::EnGb,
                "EUR" => Locale::DeDe,
                _ => Locale::EnUs,
            };
            std::fs::create_dir_all(dir)
                .map_err(Failure::io(format!("could not create {}", dir.display())))?;
            for (at, plan) in planned.plans.iter().enumerate() {
                let look = if *pictures {
                    Look::ALL[at % Look::ALL.len()]
                } else {
                    Look::Clean
                };
                let wanted = Wanted {
                    supplier: plan.supplier.clone(),
                    date: plan.date,
                    total: plan.total,
                };
                let sample =
                    samples::receipt_for(pdfium, locale, look, seed * 10_000 + at as u64, &wanted)?;
                let truth = serde_json::to_string_pretty(&BookSampleTruth {
                    truth: &sample.truth,
                    transaction: plan.transaction.as_deref(),
                })
                .expect("what a sample says can always be written as JSON");
                let name = format!("{}-{}-{at:03}", plan.date, slug(&plan.supplier));
                let files = sample
                    .files
                    .iter()
                    .filter(|(extension, _)| *extension == "pdf" || *pictures)
                    .map(|(extension, bytes)| (*extension, bytes.as_slice()))
                    .chain([("json", truth.as_bytes())]);
                for (extension, bytes) in files {
                    let path = dir.join(format!("{name}.{extension}"));
                    std::fs::write(&path, bytes)
                        .map_err(Failure::io(format!("could not write {}", path.display())))?;
                }
            }
            let report = BookSamplesReport {
                documents: planned.plans.len(),
                matching: planned.matching,
                known: planned.known,
                unknown: planned.unknown,
                seconds: started.elapsed().as_secs_f64(),
            };
            print(json, &report, || {
                format!(
                    "Wrote {} made-up receipts to {}: {} for transactions in the book, {} from \
                     shops it knows and {} from places it has never seen, in {:.1} s.\n",
                    report.documents,
                    dir.display(),
                    report.matching,
                    report.known,
                    report.unknown,
                    report.seconds
                )
            });
        }
        Commands::SampleDocuments {
            dir,
            trial,
            count,
            seed,
            ..
        } => {
            use books_reader::samples;

            let started = std::time::Instant::now();
            let pdfium = books_reader::pdf::pdfium(&books_reader::native_folders())?;
            let set = if *trial {
                samples::trial_set(*seed)
            } else {
                samples::mixed_set(*count, *seed)
            };
            std::fs::create_dir_all(dir)
                .map_err(Failure::io(format!("could not create {}", dir.display())))?;
            for (locale, kind, look, seed) in &set {
                let sample = samples::sample(pdfium, *locale, *kind, *look, *seed)?;
                let truth = serde_json::to_string_pretty(&sample.truth)
                    .expect("what a sample says can always be written as JSON");
                let files = sample
                    .files
                    .iter()
                    .map(|(extension, bytes)| (*extension, bytes.as_slice()))
                    .chain([("json", truth.as_bytes())]);
                for (extension, bytes) in files {
                    let path = dir.join(format!("{}.{extension}", sample.name));
                    std::fs::write(&path, bytes)
                        .map_err(Failure::io(format!("could not write {}", path.display())))?;
                }
            }
            let report = SampleDocumentsReport {
                documents: set.len(),
                seconds: started.elapsed().as_secs_f64(),
            };
            print(json, &report, || {
                format!(
                    "Wrote {} made-up documents to {}, each as a PDF and a picture of it, or \
                     an e-invoice, with a file of what it says, in {:.1} s.\n",
                    report.documents,
                    dir.display(),
                    report.seconds
                )
            });
        }
        Commands::Import { file, dir } => {
            let (_app, report) = App::import_gnucash(dir, file, identity()?)?;
            print(json, &report, || render_import(&report, dir));
        }
        Commands::Sample {
            dir,
            transactions,
            seed,
            spread: true,
            years,
            investments,
            securities,
            business,
            country,
        } => {
            if *business && *country == CountryArgument::De && *investments {
                return Err(Failure::usage(
                    "the German business book has no investments: leave out --investments",
                ));
            }
            let spec = SpreadSpec {
                transactions: *transactions,
                years: *years,
                seed: *seed,
                until: jiff::ZonedDateTime::now().date(),
                securities: if *investments {
                    (*securities).max(4)
                } else {
                    0
                },
            };
            let started = std::time::Instant::now();
            if *business {
                App::create_business_sample(dir, &spec, (*country).into(), identity()?)?;
            } else {
                App::create_spread_sample(dir, &spec, identity()?)?;
            }
            let seconds = started.elapsed().as_secs_f64();
            print(json, &seconds, || {
                if *business {
                    return format!(
                        "Made a sample book in {} with about {} transactions over {} years: a household, and beside it a business with its invoices, bills and payments, in {seconds:.1} s.\n",
                        dir.display(),
                        transactions,
                        years
                    );
                }
                format!(
                    "Made a sample book in {} with about {} transactions over {} years and some ninety accounts, in {seconds:.1} s.
",
                    dir.display(),
                    transactions,
                    years
                )
            });
        }
        Commands::Sample {
            dir,
            transactions,
            seed,
            ..
        } => {
            let spec = SampleSpec {
                transactions: *transactions,
                seed: *seed,
                until: jiff::ZonedDateTime::now().date(),
            };
            let started = std::time::Instant::now();
            App::create_sample(dir, &spec, identity()?)?;
            let report = SampleReport {
                transactions: *transactions,
                account: "Assets:Checking",
                seconds: started.elapsed().as_secs_f64(),
            };
            print(json, &report, || {
                format!(
                    "Made a sample book in {} with {} transactions, every one through {}, in {:.1} s.\n",
                    dir.display(),
                    report.transactions,
                    report.account,
                    report.seconds
                )
            });
        }
        Commands::Register {
            dir,
            account,
            filter,
            limit,
        } => {
            let app = open(dir)?;
            let query = |offset| RegisterQuery {
                account: account.clone(),
                filter: filter.clone(),
                offset,
                limit: *limit,
                ..Default::default()
            };
            // The latest rows: find how many there are, then read the last of them.
            let count = app.register_view(&query(0))?.match_count;
            let view = app.register_view(&query(count.saturating_sub(*limit)))?;
            print(json, &view, || render_register(&view));
        }
        Commands::ImportStatement {
            dir,
            file,
            account,
            layout,
        } => {
            let mut app = open(dir)?;
            let bytes = std::fs::read(file)
                .map_err(Failure::io(format!("could not read {}", file.display())))?;
            let layout_id = match layout {
                Some(name) => {
                    let layouts = app.statements_view()?.layouts;
                    let found = layouts
                        .iter()
                        .find(|saved| saved.name.eq_ignore_ascii_case(name))
                        .ok_or_else(|| {
                            Failure::Engine(AppError::LayoutNotFound { id: name.clone() })
                        })?;
                    Some(found.id.clone())
                }
                None => None,
            };
            let file_name = file
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default();
            let started = std::time::Instant::now();
            let outcome = app.dispatch(Command::ImportStatement(ImportStatement {
                file: StatementFile {
                    file_name,
                    content: base64::engine::general_purpose::STANDARD.encode(&bytes),
                },
                reading: StatementReading {
                    layout_id,
                    ..StatementReading::default()
                },
                account: account.clone(),
            }))?;
            let seconds = started.elapsed().as_secs_f64();
            print(json, &outcome, || {
                format!("{}Took {seconds:.2} s.\n", render_outcome(&outcome))
            });
        }
        Commands::Inbox {
            dir,
            account,
            enter_ready,
            limit,
        } => {
            let mut app = open(dir)?;
            let started = std::time::Instant::now();
            let view = app.inbox_view(&InboxQuery {
                account: account.clone(),
                show: InboxShow::All,
                filter: String::new(),
                offset: 0,
                limit: *limit,
            })?;
            let seconds = started.elapsed().as_secs_f64();
            print(json, &view, || {
                format!("{}Worked out in {seconds:.2} s.\n", render_inbox(&view))
            });
            if *enter_ready {
                let outcome = app.dispatch(Command::EnterLines(EnterLines {
                    lines: Vec::new(),
                    ready: true,
                    account: account.clone(),
                }))?;
                print(json, &outcome, || render_outcome(&outcome));
            }
        }
        Commands::Reconcile {
            dir,
            account,
            statement_date,
            closing,
            finish,
            reopen,
        } => {
            let mut app = open(dir)?;
            let started = std::time::Instant::now();
            let view = app.reconcile_view(&ReconcileQuery {
                account: account.clone(),
                statement: None,
            })?;
            let seconds = started.elapsed().as_secs_f64();
            if *reopen {
                let latest = view
                    .reconciliations
                    .first()
                    .ok_or_else(|| Failure::usage("the account has no reconciliation to reopen"))?;
                let outcome = app.dispatch(Command::ReopenReconciliation(ReconciliationRef {
                    id: latest.id.clone(),
                }))?;
                print(json, &outcome, || render_outcome(&outcome));
            } else if *finish {
                let offered = view.statement.as_ref();
                let date = statement_date
                    .clone()
                    .or_else(|| offered.map(|statement| statement.date.clone()))
                    .ok_or_else(|| {
                        Failure::usage("give the statement date with --statement-date")
                    })?;
                let closing = closing
                    .clone()
                    .or_else(|| offered.map(|statement| statement.closing.clone()))
                    .ok_or_else(|| Failure::usage("give the closing balance with --closing"))?;
                let splits = view
                    .entries
                    .iter()
                    .filter(|entry| entry.cleared && entry.date <= date)
                    .map(|entry| entry.split_id.clone())
                    .collect();
                let outcome =
                    app.dispatch(Command::FinishReconciliation(FinishReconciliation {
                        account: account.clone(),
                        statement_date: date,
                        closing,
                        splits,
                        statement: offered.map(|statement| statement.id.clone()),
                        adjustment: None,
                    }))?;
                print(json, &outcome, || render_outcome(&outcome));
            } else {
                print(json, &view, || {
                    format!(
                        "{}Worked out in {seconds:.3} s.
",
                        render_reconcile(&view)
                    )
                });
            }
        }
        Commands::Schedules {
            dir,
            enter_due,
            today,
        } => {
            let mut app = open(dir)?;
            let day = ScheduleDay {
                today: today.clone(),
            };
            if *enter_due {
                let outcome = app.dispatch(Command::EnterDueSchedules(day.clone()))?;
                print(json, &outcome, || render_outcome(&outcome));
            }
            let view = app.schedules_view(&day)?;
            print(json, &view, || render_schedules(&view));
        }
        Commands::Budgets {
            dir,
            budget,
            period,
            year,
            today,
            create,
            start,
            every,
            periods,
            from_last_year,
        } => {
            let mut app = open(dir)?;
            let chosen = match (create, budget) {
                (Some(name), _) => {
                    let start = start
                        .clone()
                        .ok_or_else(|| Failure::usage("give the first month with --start"))?;
                    let outcome = app.dispatch(Command::CreateBudget(BudgetInput {
                        name: name.clone(),
                        notes: None,
                        period: (*every).into(),
                        starts_on: start,
                        periods: *periods,
                        from_last_year: *from_last_year,
                    }))?;
                    if !json {
                        output::say(&render_outcome(&outcome));
                    }
                    match &outcome.result {
                        CommandResult::BudgetCreated(created) => Some(created.id.clone()),
                        _ => None,
                    }
                }
                (None, Some(wanted)) => {
                    let wanted = wanted.trim().to_lowercase();
                    let found = app
                        .budgets_view()?
                        .budgets
                        .into_iter()
                        .find(|budget| budget.id == wanted || budget.name.to_lowercase() == wanted)
                        .ok_or_else(|| Failure::usage("no budget has that name or id"))?;
                    Some(found.id)
                }
                (None, None) => None,
            };
            match chosen {
                Some(id) => {
                    let started = std::time::Instant::now();
                    let view = app.budget_view(&BudgetQuery {
                        id,
                        period: period.map(|period| period.saturating_sub(1)),
                        span: if *year {
                            BudgetSpan::Year
                        } else {
                            BudgetSpan::Period
                        },
                        today: today.clone(),
                    })?;
                    let seconds = started.elapsed().as_secs_f64();
                    print(json, &view, || {
                        format!("{}\nWorked out in {seconds:.3} s.\n", render_budget(&view))
                    });
                }
                None => {
                    let view = app.budgets_view()?;
                    print(json, &view, || render_budgets(&view));
                }
            }
        }
        Commands::Report {
            dir,
            report,
            saved,
            period,
            from,
            to,
            on,
            by,
            compare,
            depth,
            zero,
            filter,
            cash,
            budget,
            sales,
            purchases,
            tax,
            line,
            currency,
            account,
            security,
            year,
            untaxed,
            sold,
            contact,
            side,
            by_date,
            sort,
            tax_code,
            jurisdiction,
            job,
            today,
            time,
            format,
            out,
            paper,
        } => {
            let mut app = open(dir)?;
            if let Some(kind) = report.as_deref().and_then(BusinessReportKind::from_code) {
                let query = BusinessReportQuery {
                    report: kind,
                    preset: period.map(Into::into),
                    from: from.clone(),
                    to: on.clone().or_else(|| to.clone()),
                    basis: if *by_date {
                        AgeBasis::Issued
                    } else {
                        AgeBasis::Due
                    },
                    sort: (*sort).into(),
                    contact: contact.clone(),
                    side: side.map(Into::into),
                    tax_code: tax_code.clone(),
                    jurisdiction: jurisdiction.clone(),
                    job: job.clone(),
                    today: today.clone(),
                };
                return business_reports::run(&mut app, &query, json, *time, *format, out, *paper);
            }
            if let Some(kind) = report.as_deref().and_then(InvestmentReportKind::from_code) {
                let query = InvestmentReportQuery {
                    report: kind,
                    preset: period.map(Into::into),
                    from: from.clone(),
                    to: on.clone().or_else(|| to.clone()),
                    year: *year,
                    account: account.clone(),
                    security: security.clone(),
                    currency: currency.clone(),
                    sold: *sold,
                    untaxed: *untaxed,
                    today: today.clone(),
                };
                return invest_reports::run(&mut app, &query, json, *time, *format, out, *paper);
            }
            let lines = line
                .iter()
                .map(|text| {
                    let (name, accounts) = text.split_once('=').ok_or_else(|| {
                        Failure::usage("write a tax line as \"Name=Account,Account\"")
                    })?;
                    Ok(TaxLineInput {
                        name: name.trim().to_owned(),
                        accounts: accounts
                            .split(',')
                            .map(|account| account.trim().to_owned())
                            .filter(|account| !account.is_empty())
                            .collect(),
                    })
                })
                .collect::<Result<Vec<_>, Failure>>()?;
            let saved_query = match saved {
                Some(wanted) => match saved_report(&app, wanted)?.definition {
                    SavedDefinition::Statement(query) => Some(query),
                    SavedDefinition::Exploration(mut query) => {
                        query.today = today.clone();
                        return explore(&mut app, &query, json, *time, *format, out, *paper);
                    }
                    SavedDefinition::Investment(mut query) => {
                        query.today = today.clone();
                        return invest_reports::run(
                            &mut app, &query, json, *time, *format, out, *paper,
                        );
                    }
                    SavedDefinition::Business(mut query) => {
                        query.today = today.clone();
                        return business_reports::run(
                            &mut app, &query, json, *time, *format, out, *paper,
                        );
                    }
                },
                None => None,
            };
            let budget = match budget {
                Some(wanted) => {
                    let wanted = wanted.trim().to_lowercase();
                    Some(
                        app.budgets_view()?
                            .budgets
                            .into_iter()
                            .find(|found| found.id == wanted || found.name.to_lowercase() == wanted)
                            .ok_or_else(|| Failure::usage("no budget has that name or id"))?
                            .id,
                    )
                }
                None => None,
            };
            let query = if let Some(mut query) = saved_query {
                query.today = today.clone();
                if currency.is_some() {
                    query.currency = currency.clone();
                }
                query
            } else {
                ReportQuery {
                    report: report.clone().unwrap_or_default(),
                    preset: period.map(Into::into),
                    from: from.clone(),
                    to: on.clone().or_else(|| to.clone()),
                    by: match by {
                        None => ReportBy::One,
                        Some(PeriodArgument::Month) => ReportBy::Month,
                        Some(PeriodArgument::Quarter) => ReportBy::Quarter,
                        Some(PeriodArgument::Year) => ReportBy::Year,
                    },
                    compare: match compare {
                        None => ReportCompare::Nothing,
                        Some(CompareArgument::Previous) => ReportCompare::Previous,
                        Some(CompareArgument::Year) => ReportCompare::Year,
                    },
                    depth: *depth,
                    zero: *zero,
                    filter: filter.clone(),
                    cash: cash.clone(),
                    budget,
                    sales: sales.clone(),
                    purchases: purchases.clone(),
                    tax: tax.clone(),
                    lines,
                    currency: currency.clone(),
                    today: today.clone(),
                }
            };
            let started = std::time::Instant::now();
            let view = app.statement_view(&query)?;
            let seconds = started.elapsed().as_secs_f64();
            if let (Some(format), Some(out)) = (format, out) {
                let made_on = jiff::ZonedDateTime::now().date().to_string();
                let report = printed::statement(&view, (*paper).into(), &made_on);
                app.set_printer(std::sync::Arc::new(books_print::Printer::new()));
                let started = std::time::Instant::now();
                let bytes = app.report_file(&ReportFileQuery {
                    format: (*format).into(),
                    report,
                })?;
                let made = started.elapsed().as_secs_f64();
                std::fs::write(out, &bytes).map_err(|error| {
                    Failure::usage(&format!("could not write {}: {error}", out.display()))
                })?;
                let written = WrittenFile {
                    path: out.display().to_string(),
                    bytes: bytes.len(),
                };
                print(json, &written, || {
                    let mut text = format!("Wrote {} ({} bytes).\n", written.path, written.bytes);
                    if *time {
                        let _ = writeln!(
                            text,
                            "Worked out in {:.1} ms, and made into the file in {:.1} ms.",
                            seconds * 1000.0,
                            made * 1000.0
                        );
                    }
                    text
                });
                return Ok(ExitCode::SUCCESS);
            }
            print(json, &view, || {
                let mut text = render_report(&view);
                if *time {
                    let _ = writeln!(text, "\nWorked out in {:.1} ms.", seconds * 1000.0);
                }
                text
            });
        }
        Commands::Securities { dir } => invest::securities(dir, json)?,
        Commands::Security {
            dir,
            show: Some(security),
            as_of,
            ..
        } => investments::security_page(dir, json, security, as_of.as_deref())?,
        Commands::Security {
            dir,
            add,
            edit,
            name,
            exchange,
            places,
            identifier,
            quote_symbol,
            quote_currency,
            fetch,
            ..
        } => invest::security(
            dir,
            json,
            &invest::SecurityArguments {
                add: add.as_deref(),
                edit: edit.as_deref(),
                name: name.as_deref(),
                exchange: exchange.as_deref(),
                places: *places,
                identifier: identifier.as_deref(),
                quote_symbol: quote_symbol.as_deref(),
                quote_currency: quote_currency.as_deref(),
                fetch: *fetch,
            },
        )?,
        Commands::Prices {
            dir,
            commodity,
            currency,
            from,
            to,
        } => invest::prices(
            dir,
            json,
            commodity.as_deref(),
            currency.as_deref(),
            from.as_deref(),
            to.as_deref(),
        )?,
        Commands::Price {
            dir,
            commodity,
            date,
            price,
            currency,
        } => invest::price(dir, json, commodity, date, price, currency.as_deref())?,
        Commands::ImportPrices {
            dir,
            file,
            security,
            currency,
            preview,
        } => invest::import_prices(
            dir,
            json,
            file,
            security.as_deref(),
            currency.as_deref(),
            *preview,
        )?,
        Commands::FetchPrices {
            dir,
            on,
            off,
            rates,
            on_open,
            what,
            search,
            fixtures,
            today,
        } => fetch::fetch_prices(
            dir,
            json,
            &fetch::FetchArguments {
                on: *on,
                off: *off,
                rates: *rates,
                on_open: *on_open,
                what: *what,
                search: search.as_deref(),
                fixtures: fixtures.as_deref(),
                today: today.as_deref(),
            },
        )?,
        Commands::PriceKey { set, forget } => fetch::price_key(json, *set, *forget)?,
        Commands::Trade {
            dir,
            kind,
            account,
            date,
            shares,
            price,
            total,
            fees,
            cash,
            income,
            withheld,
            withheld_account,
            to_account,
            acquired,
            ratio,
            cost_share,
            lots,
            description,
            memo,
            preview,
        } => trades::trade(
            dir,
            json,
            &trades::TradeArguments {
                kind: (*kind).into(),
                account,
                date: date.as_deref(),
                shares: shares.as_deref(),
                price: price.as_deref(),
                total: total.as_deref(),
                fees: fees.as_deref(),
                cash: cash.as_deref(),
                income: income.as_deref(),
                withheld: withheld.as_deref(),
                withheld_account: withheld_account.as_deref(),
                to_account: to_account.as_deref(),
                acquired: acquired.as_deref(),
                ratio: ratio.as_deref(),
                cost_share: cost_share.as_deref(),
                lots,
                description: description.as_deref(),
                memo: memo.as_deref(),
                preview: *preview,
            },
        )?,
        Commands::Mark {
            dir,
            transaction,
            kind,
            ratio,
            cost_share,
        } => trades::mark(
            dir,
            json,
            transaction,
            (*kind).into(),
            ratio.as_deref(),
            cost_share.as_deref(),
        )?,
        Commands::Lots { dir, account } => trades::lots(dir, json, account.as_deref())?,
        Commands::Holdings { dir } => trades::holdings(dir, json)?,
        Commands::Investments { dir, as_of, sold } => {
            investments::investments(dir, json, as_of.as_deref(), *sold)?;
        }
        Commands::Performance {
            dir,
            account,
            security,
            as_of,
        } => investments::performance(
            dir,
            json,
            account.as_deref(),
            security.as_deref(),
            as_of.as_deref(),
        )?,
        Commands::Investing {
            dir,
            account,
            cost_basis,
            tax_rules,
            tax,
            role,
        } => trades::investing(
            dir,
            json,
            &trades::InvestingArguments {
                account: account.as_deref(),
                cost_basis: cost_basis.as_deref(),
                tax_rules: tax_rules.as_deref(),
                tax: tax.as_deref(),
                role: role.as_deref(),
            },
        )?,
        Commands::Business {
            dir,
            name,
            contact,
            address,
            postcode,
            city,
            region,
            country,
            email,
            phone,
            vat_id,
            tax_number,
            iban,
            language,
            receivable,
            payable,
            logo,
        } => business::business(
            dir,
            json,
            &business::BusinessArguments {
                name: name.as_deref(),
                contact: contact.as_deref(),
                address: address.as_deref(),
                postcode: postcode.as_deref(),
                city: city.as_deref(),
                region: region.as_deref(),
                country: country.as_deref(),
                email: email.as_deref(),
                phone: phone.as_deref(),
                vat_id: vat_id.as_deref(),
                tax_number: tax_number.as_deref(),
                iban: iban.as_deref(),
                language: language.as_deref(),
                receivable: receivable.as_deref(),
                payable: payable.as_deref(),
                logo: logo.as_deref(),
            },
        )?,
        Commands::Contacts {
            dir,
            role,
            search,
            inactive,
        } => business::contacts(dir, json, role.as_deref(), search.as_deref(), *inactive)?,
        Commands::Contact {
            dir,
            add,
            edit,
            show,
            delete,
            name,
            roles,
            number,
            email,
            phone,
            address,
            postcode,
            city,
            region,
            country,
            vat_id,
            currency,
            terms,
            tax_code,
            exempt,
            certificate,
            language,
            format,
            reference,
            endpoint,
            card_account,
            active,
        } => business::contact(
            dir,
            json,
            &business::ContactArguments {
                add: add.as_deref(),
                edit: edit.as_deref(),
                show: show.as_deref(),
                delete: delete.as_deref(),
                name: name.as_deref(),
                roles: roles.as_deref(),
                number: number.as_deref(),
                email: email.as_deref(),
                phone: phone.as_deref(),
                address: address.as_deref(),
                postcode: postcode.as_deref(),
                city: city.as_deref(),
                region: region.as_deref(),
                country: country.as_deref(),
                vat_id: vat_id.as_deref(),
                currency: currency.as_deref(),
                terms: terms.as_deref(),
                tax_code: tax_code.as_deref(),
                exempt: exempt.as_deref(),
                certificate: certificate.as_deref(),
                language: language.as_deref(),
                format: format.as_deref(),
                reference: reference.as_deref(),
                endpoint: endpoint.as_deref(),
                card_account: card_account.as_deref(),
                active: *active,
            },
        )?,
        Commands::Terms {
            dir,
            add,
            edit,
            delete,
            days,
            day_of_next_month,
            cutoff,
            discount,
            discount_days,
        } => business::terms(
            dir,
            json,
            &business::TermsArguments {
                add: add.as_deref(),
                edit: edit.as_deref(),
                delete: delete.as_deref(),
                days: *days,
                day_of_next_month: *day_of_next_month,
                cutoff: *cutoff,
                discount: discount.as_deref(),
                discount_days: *discount_days,
            },
        )?,
        Commands::TaxCodes { dir, on } => business::tax_codes(dir, json, on.as_deref())?,
        Commands::TaxCode {
            dir,
            code,
            name,
            rates,
            category,
            reason,
            recoverable,
            delete,
        } => business::tax_code(
            dir,
            json,
            &business::TaxCodeArguments {
                code,
                name: name.as_deref(),
                rates: rates.as_deref(),
                category: category.as_deref(),
                reason: reason.as_deref(),
                recoverable: *recoverable,
                delete: *delete,
            },
        )?,
        Commands::TaxRate {
            dir,
            code,
            name,
            rate,
            from,
            sales_account,
            delete,
        } => business::tax_rate(
            dir,
            json,
            &business::TaxRateArguments {
                code,
                name: name.as_deref(),
                rate: rate.as_deref(),
                from: from.as_deref(),
                sales_account: sales_account.as_deref(),
                delete: *delete,
            },
        )?,
        Commands::TaxPack {
            dir,
            pack,
            states,
            sales_account,
            purchases_account,
            per_rate,
        } => business::tax_pack(
            dir,
            json,
            pack.as_deref(),
            states,
            sales_account.as_deref(),
            purchases_account.as_deref(),
            *per_rate,
        )?,
        Commands::ImportTaxRates {
            dir,
            file,
            from,
            only,
            sales_account,
            preview,
        } => business::import_tax_rates(
            dir,
            json,
            file,
            from.as_deref(),
            only,
            sales_account.as_deref(),
            *preview,
        )?,
        Commands::Series {
            dir,
            add,
            edit,
            name,
            pattern,
            yearly,
            first,
            active,
        } => business::series(
            dir,
            json,
            &business::SeriesArguments {
                add: add.as_deref(),
                edit: edit.as_deref(),
                name: name.as_deref(),
                pattern: pattern.as_deref(),
                yearly: *yearly,
                first: *first,
                active: *active,
            },
        )?,
        Commands::Invoice {
            dir,
            new,
            credit_note,
            to,
            date,
            due,
            terms,
            currency,
            lines,
            notes,
            show,
            preview,
            delete,
            rate,
            prices_include_tax,
            issue,
            mark_sent,
            note,
            job,
            charge_costs,
            markup,
            repeat,
            every,
            interval,
            starts,
            times,
            until,
            draft_each,
            ask,
        } => invoices::document(
            dir,
            json,
            books_app::api::InvoiceKind::Invoice,
            &invoices::DocumentArguments {
                new: *new,
                credit: *credit_note,
                contact: to.as_deref(),
                date: date.as_deref(),
                due: due.as_deref(),
                terms: terms.as_deref(),
                currency: currency.as_deref(),
                prices_include_tax: *prices_include_tax,
                their_number: None,
                notes: notes.as_deref(),
                lines,
                post: issue.as_deref(),
                show: show.as_deref(),
                preview: preview.as_deref(),
                delete: delete.as_deref(),
                mark_sent: mark_sent.as_deref(),
                reopen: None,
                note: note.as_deref(),
                rate: rate.as_deref(),
                job: job.as_deref(),
                charge_to: None,
                charge_costs: *charge_costs,
                markup: markup.as_deref(),
                repeat: repeat.as_deref().map(|invoice| invoices::RepeatArguments {
                    invoice,
                    every: every.as_deref(),
                    interval: *interval,
                    starts: starts.as_deref(),
                    times: *times,
                    until: until.as_deref(),
                    draft_each: *draft_each,
                    ask: *ask,
                }),
            },
        )?,
        Commands::Quote {
            dir,
            new,
            to,
            date,
            valid_until,
            currency,
            lines,
            notes,
            job,
            prices_include_tax,
            show,
            delete,
            issue,
            mark_sent,
            note,
            accept,
            decline,
            invoice,
        } => {
            let answer = [
                (accept, jobs::QuoteAnswer::Accept),
                (decline, jobs::QuoteAnswer::Decline),
                (invoice, jobs::QuoteAnswer::Invoice),
            ]
            .into_iter()
            .find_map(|(given, answer)| given.as_deref().map(|quote| (quote, answer)));
            match answer {
                Some((quote, answer)) => jobs::answer_quote(dir, json, quote, answer)?,
                None => invoices::document(
                    dir,
                    json,
                    books_app::api::InvoiceKind::Quote,
                    &invoices::DocumentArguments {
                        new: *new,
                        contact: to.as_deref(),
                        date: date.as_deref(),
                        due: valid_until.as_deref(),
                        currency: currency.as_deref(),
                        prices_include_tax: *prices_include_tax,
                        notes: notes.as_deref(),
                        lines,
                        post: issue.as_deref(),
                        show: show.as_deref(),
                        delete: delete.as_deref(),
                        mark_sent: mark_sent.as_deref(),
                        note: note.as_deref(),
                        job: job.as_deref(),
                        ..invoices::DocumentArguments::default()
                    },
                )?,
            }
        }
        Commands::Job {
            dir,
            add,
            edit,
            close,
            reopen,
            show,
            delete,
            contact,
            name,
            number,
            reference,
            rate,
            notes,
        } => jobs::job(
            dir,
            json,
            &jobs::JobArguments {
                add: add.as_deref(),
                edit: edit.as_deref(),
                close: close.as_deref(),
                reopen: reopen.as_deref(),
                show: show.as_deref(),
                delete: delete.as_deref(),
                contact: contact.as_deref(),
                name: name.as_deref(),
                number: number.as_deref(),
                reference: reference.as_deref(),
                rate: rate.as_deref(),
                notes: notes.as_deref(),
            },
        )?,
        Commands::Jobs {
            dir,
            contact,
            closed,
            search,
        } => jobs::jobs(dir, json, contact.as_deref(), *closed, search.as_deref())?,
        Commands::Costs { dir, contact, job } => {
            jobs::costs(dir, json, contact.as_deref(), job.as_deref())?;
        }
        Commands::Invoices {
            dir,
            purchases,
            kind,
            state,
            overdue,
            due,
            contact,
            job,
            search,
        } => invoices::invoices(
            dir,
            json,
            &invoices::ListArguments {
                purchases: *purchases,
                kind: kind.as_deref(),
                state: state.as_deref(),
                overdue: *overdue,
                due: *due,
                contact: contact.as_deref(),
                job: job.as_deref(),
                search: search.as_deref(),
            },
        )?,
        Commands::Bill {
            dir,
            new,
            credit,
            from,
            number,
            date,
            due,
            terms,
            currency,
            lines,
            notes,
            show,
            preview,
            delete,
            rate,
            enter,
            reopen,
            job,
            charge_to,
        } => invoices::document(
            dir,
            json,
            books_app::api::InvoiceKind::Bill,
            &invoices::DocumentArguments {
                new: *new,
                credit: *credit,
                contact: from.as_deref(),
                date: date.as_deref(),
                due: due.as_deref(),
                terms: terms.as_deref(),
                currency: currency.as_deref(),
                prices_include_tax: false,
                their_number: number.as_deref(),
                notes: notes.as_deref(),
                lines,
                post: enter.as_deref(),
                show: show.as_deref(),
                preview: preview.as_deref(),
                delete: delete.as_deref(),
                mark_sent: None,
                reopen: reopen.as_deref(),
                note: None,
                rate: rate.as_deref(),
                job: job.as_deref(),
                charge_to: charge_to.as_deref(),
                ..invoices::DocumentArguments::default()
            },
        )?,
        Commands::Voucher {
            dir,
            new,
            employee,
            date,
            due,
            terms,
            currency,
            lines,
            notes,
            show,
            preview,
            delete,
            rate,
            enter,
            reopen,
            job,
            charge_to,
        } => invoices::document(
            dir,
            json,
            books_app::api::InvoiceKind::Voucher,
            &invoices::DocumentArguments {
                new: *new,
                credit: false,
                contact: employee.as_deref(),
                date: date.as_deref(),
                due: due.as_deref(),
                terms: terms.as_deref(),
                currency: currency.as_deref(),
                prices_include_tax: false,
                their_number: None,
                notes: notes.as_deref(),
                lines,
                post: enter.as_deref(),
                show: show.as_deref(),
                preview: preview.as_deref(),
                delete: delete.as_deref(),
                mark_sent: None,
                reopen: reopen.as_deref(),
                note: None,
                rate: rate.as_deref(),
                job: job.as_deref(),
                charge_to: charge_to.as_deref(),
                ..invoices::DocumentArguments::default()
            },
        )?,
        Commands::Credit {
            dir,
            invoice,
            date,
            issue,
        } => invoices::credit(dir, json, invoice, date.as_deref(), *issue)?,
        Commands::Cancel { dir, invoice, date } => {
            invoices::cancel(dir, json, invoice, date.as_deref())?;
        }
        Commands::InvoiceFile {
            dir,
            invoice,
            out,
            format,
            preview,
        } => invoices::invoice_file(dir, json, invoice, out, (*format).into(), *preview)?,
        Commands::Template {
            dir,
            save,
            save_built_in,
            use_file,
            built_in,
        } => invoices::template(
            dir,
            json,
            &invoices::TemplateArguments {
                save: save.as_deref(),
                save_built_in: save_built_in.as_deref(),
                use_file: use_file.as_deref(),
                built_in: *built_in,
            },
        )?,
        Commands::Pay {
            dir,
            from,
            to,
            refund,
            amount,
            account,
            date,
            settles,
            on_account,
            write_off,
            rate,
            number,
            description,
        } => payments::pay(
            dir,
            json,
            &payments::PayArguments {
                from: from.as_deref(),
                to: to.as_deref(),
                refund: *refund,
                amount,
                account: account.as_deref(),
                date: date.as_deref(),
                settles,
                on_account: *on_account,
                write_off: write_off.as_deref(),
                rate: rate.as_deref(),
                number: number.as_deref(),
                description: description.as_deref(),
            },
        )?,
        Commands::Allocate {
            dir,
            from,
            to,
            release,
        } => payments::allocate(dir, json, from.as_deref(), to, release)?,
        Commands::OpenItems {
            dir,
            contact,
            sales,
            purchases,
            on,
            settled,
        } => payments::open_items(
            dir,
            json,
            contact.as_deref(),
            match (*sales, *purchases) {
                (true, _) => Some(books_app::api::InvoiceSide::Sales),
                (_, true) => Some(books_app::api::InvoiceSide::Purchases),
                _ => None,
            },
            on.as_deref(),
            *settled,
        )?,
        Commands::Ageing {
            dir,
            purchases,
            on,
            by_date,
        } => payments::ageing(dir, json, *purchases, on.as_deref(), *by_date)?,
        Commands::Reminders { dir, on } => business_reports::reminders(dir, json, on.as_deref())?,
        Commands::Remind {
            dir,
            contact,
            currency,
            on,
            out,
            preview,
        } => business_reports::remind(
            dir,
            json,
            &SendReminder {
                contact: contact.clone(),
                currency: currency.clone(),
                on: on.clone(),
            },
            out,
            *preview,
        )?,
        Commands::StatementLetter {
            dir,
            contact,
            side,
            currency,
            period,
            from,
            to,
            today,
            out,
        } => business_reports::statement_letter(
            dir,
            json,
            &StatementLetterQuery {
                contact: contact.clone(),
                side: side.map(Into::into),
                currency: currency.clone(),
                preset: period.map(Into::into),
                from: from.clone(),
                to: to.clone(),
                today: today.clone(),
            },
            out,
        )?,
        Commands::Reports { dir } => {
            let app = open(dir)?;
            let view = app.reports_view()?;
            print(json, &view, || {
                let mut text = String::from("Statements:\n");
                for statement in &view.statements {
                    let _ = writeln!(
                        text,
                        "  {:<18} {}",
                        statement.id,
                        printed::title(&statement.id)
                    );
                }
                text.push_str("\nInvestments:\n");
                for kind in InvestmentReportKind::ALL {
                    let _ = writeln!(
                        text,
                        "  {:<18} {}",
                        kind.code(),
                        invest_reports::title(kind)
                    );
                }
                text.push_str("\nBusiness:\n");
                for kind in BusinessReportKind::ALL {
                    let _ = writeln!(
                        text,
                        "  {:<26} {}",
                        kind.code(),
                        business_reports::title(kind)
                    );
                }
                if view.saved.is_empty() {
                    text.push_str("\nNo reports are saved by name.\n");
                } else {
                    text.push_str("\nSaved reports:\n");
                    for saved in &view.saved {
                        let what = match (saved.kind, &saved.report) {
                            (SavedKind::Statement, Some(report)) => printed::title(report),
                            (SavedKind::Investment, Some(report)) => {
                                InvestmentReportKind::from_code(report)
                                    .map_or("Investment report", invest_reports::title)
                            }
                            (SavedKind::Business, Some(report)) => {
                                BusinessReportKind::from_code(report)
                                    .map_or("Business report", business_reports::title)
                            }
                            _ => "Exploration",
                        };
                        let _ = writeln!(text, "  {}  ({what})", saved.name);
                        if !saved.notes.is_empty() {
                            let _ = writeln!(text, "      {}", saved.notes);
                        }
                    }
                }
                text
            });
        }
        Commands::Reconciliation {
            dir,
            account,
            on,
            time,
            format,
            out,
            paper,
        } => {
            let mut app = open(dir)?;
            let mut query = ReconciliationReportQuery {
                account: account.clone(),
                reconciliation: None,
            };
            if let Some(on) = on {
                let listed = app.reconciliation_report(&query)?;
                let wanted = on.trim();
                query.reconciliation = Some(
                    listed
                        .reconciliations
                        .iter()
                        .find(|choice| choice.statement_date == wanted || choice.id == wanted)
                        .ok_or_else(|| {
                            Failure::usage("no reconciliation has that statement date or id")
                        })?
                        .id
                        .clone(),
                );
            }
            let started = std::time::Instant::now();
            let view = app.reconciliation_report(&query)?;
            let seconds = started.elapsed().as_secs_f64();
            if let (Some(format), Some(out)) = (format, out) {
                let Some(printed) =
                    printed::reconciliation(&view, (*paper).into(), &jiff::ZonedDateTime::now())
                else {
                    return Err(Failure::usage("that account has not been reconciled"));
                };
                app.set_printer(std::sync::Arc::new(books_print::Printer::new()));
                let bytes = app.report_file(&ReportFileQuery {
                    format: (*format).into(),
                    report: printed,
                })?;
                std::fs::write(out, &bytes).map_err(|error| {
                    Failure::usage(&format!("could not write {}: {error}", out.display()))
                })?;
                let written = WrittenFile {
                    path: out.display().to_string(),
                    bytes: bytes.len(),
                };
                print(json, &written, || {
                    format!("Wrote {} ({} bytes).\n", written.path, written.bytes)
                });
                return Ok(ExitCode::SUCCESS);
            }
            print(json, &view, || {
                let mut text = render_reconciliation(&view);
                if *time {
                    let _ = writeln!(
                        text,
                        "
Worked out in {:.1} ms.",
                        seconds * 1000.0
                    );
                }
                text
            });
        }
        Commands::Explore {
            dir,
            rows,
            columns,
            measure,
            accounts,
            period,
            from,
            to,
            filter,
            currency,
            own,
            today,
            time,
            format,
            out,
            paper,
        } => {
            let mut app = open(dir)?;
            let query = ExploreQuery {
                rows: rows.clone(),
                columns: columns.clone(),
                measure: (*measure).into(),
                accounts: accounts.clone(),
                preset: period.map(Into::into),
                from: from.as_deref().map(|text| whole_day(text, false)),
                to: to.as_deref().map(|text| whole_day(text, true)),
                filter: filter.clone(),
                currency: currency.clone(),
                own: *own,
                today: today.clone(),
            };
            return explore(&mut app, &query, json, *time, *format, out, *paper);
        }
        Commands::YearStart { dir, start } => {
            let mut app = open(dir)?;
            if let Some(start) = start {
                let outcome = app.dispatch(Command::SetYearStart(SetYearStart {
                    year_start: start.clone(),
                }))?;
                print(json, &outcome, || render_outcome(&outcome));
            } else {
                let view = app.reports_view()?;
                print(json, &view, || {
                    format!(
                        "The financial year starts on {} (month-day).\n",
                        view.year_start
                    )
                });
            }
        }
        Commands::SampleStatement {
            dir,
            file,
            format,
            lines,
            seed,
            account,
        } => {
            let app = open(dir)?;
            let made = app.sample_statement(&StatementSpec {
                format: (*format).into(),
                lines: *lines,
                seed: *seed,
                account: account.clone(),
                until: jiff::ZonedDateTime::now().date(),
            })?;
            std::fs::write(file, &made.bytes)
                .map_err(Failure::io(format!("could not write {}", file.display())))?;
            let report = SampleStatementReport {
                lines: *lines,
                matching: made.matching,
                known: made.known,
                unknown: made.unknown,
                transfers: made.transfers,
            };
            print(json, &report, || {
                format!(
                    "Wrote {} with {} lines: {} for transactions already in the book, {} from \
                     shops it knows, {} from places it has never seen, and {} transfers.\n",
                    file.display(),
                    report.lines,
                    report.matching,
                    report.known,
                    report.unknown,
                    report.transfers
                )
            });
        }
        Commands::Bindings { out } => match out {
            Some(file) => {
                if let Some(parent) = file
                    .parent()
                    .filter(|parent| !parent.as_os_str().is_empty())
                {
                    std::fs::create_dir_all(parent).map_err(Failure::io(format!(
                        "could not create {}",
                        parent.display()
                    )))?;
                }
                std::fs::write(file, typescript_bindings())
                    .map_err(Failure::io(format!("could not write {}", file.display())))?;
                output::say(&format!("Wrote {}.\n", file.display()));
            }
            None => output::say(&typescript_bindings()),
        },
        #[cfg(feature = "dev-server")]
        Commands::Serve {
            dir,
            port,
            watch,
            fetch_fixtures,
        } => {
            serve::serve(
                open(dir)?,
                *port,
                Box::new(reading_helper()?),
                watch.as_deref(),
                fetch_fixtures.as_deref(),
            )
            .map_err(Failure::io(format!("could not serve on port {port}")))?;
        }
        Commands::ReadDocuments => return Ok(books_reader::helper::run()),
    }
    Ok(ExitCode::SUCCESS)
}

/// The reading helper: this program, started again with the hidden command.
pub(crate) fn reading_helper() -> Result<books_reader::HelperReader, Failure> {
    let program = std::env::current_exe().map_err(Failure::io("could not find this program"))?;
    Ok(books_reader::HelperReader::new(
        program,
        vec!["read-documents".to_owned()],
    ))
}

/// Reads documents before returning, and says how each went.
fn read_now(app: &App, ids: &[String]) -> Result<(), Failure> {
    let mut helper = reading_helper()?;
    app.read_now(&mut helper, ids)?;
    for id in ids {
        let view = app.document_view(id)?;
        let title = if view.title.is_empty() {
            &view.file_name
        } else {
            &view.title
        };
        let reading = &view.reading;
        let said = match reading.status {
            ReadingStatus::Read if reading.page_count == 0 => {
                format!("Read {title}: an e-invoice.")
            }
            ReadingStatus::Read => format!(
                "Read {title}: {} of {} page(s){}.",
                reading.pages.len(),
                reading.page_count,
                if reading.invoice.is_some() {
                    ", and the e-invoice it carries"
                } else {
                    ""
                }
            ),
            ReadingStatus::NothingToRead => format!("{title} has no text to read."),
            _ => format!(
                "Could not read {title}: {}.",
                reading.code.as_deref().unwrap_or("no reason given")
            ),
        };
        output::say(&format!("{said}\n"));
    }
    Ok(())
}

fn identity() -> Result<Identity, Failure> {
    Identity::for_this_device().map_err(Failure::io("could not read this installation's settings"))
}

/// A report saved by name, case aside, or by id.
fn saved_report(app: &App, wanted: &str) -> Result<SavedReportView, Failure> {
    let wanted = wanted.trim();
    let found = app
        .reports_view()?
        .saved
        .into_iter()
        .find(|saved| saved.id == wanted || saved.name.eq_ignore_ascii_case(wanted))
        .ok_or_else(|| Failure::usage("no report is saved with that name or id"))?;
    Ok(app.saved_report_view(&SavedReportRef { id: found.id })?)
}

/// A day from a date, a month or a year: its first day, or with `end`, its last.
fn whole_day(text: &str, end: bool) -> String {
    let text = text.trim();
    let parts: Vec<&str> = text.split('-').collect();
    let number = |part: &str| part.parse::<i16>().ok();
    match parts.as_slice() {
        [year] if year.len() == 4 => {
            if end {
                format!("{year}-12-31")
            } else {
                format!("{year}-01-01")
            }
        }
        [year, month] if year.len() == 4 && month.len() == 2 => {
            if !end {
                return format!("{year}-{month}-01");
            }
            match (number(year), number(month)) {
                (Some(y), Some(m)) => jiff::civil::Date::new(y, m as i8, 1)
                    .map(|first| first.last_of_month().to_string())
                    .unwrap_or_else(|_| text.to_owned()),
                _ => text.to_owned(),
            }
        }
        _ => text.to_owned(),
    }
}

/// An exploration, shown or written to a file.
fn explore(
    app: &mut App,
    query: &ExploreQuery,
    json: bool,
    time: bool,
    format: Option<FileArgument>,
    out: &Option<PathBuf>,
    paper: PaperArgument,
) -> Result<ExitCode, Failure> {
    let started = std::time::Instant::now();
    let view = app.explore_view(query)?;
    let seconds = started.elapsed().as_secs_f64();
    if let (Some(format), Some(out)) = (format, out) {
        let made_on = jiff::ZonedDateTime::now().date().to_string();
        let report = printed::exploration(&view, paper.into(), &made_on);
        app.set_printer(std::sync::Arc::new(books_print::Printer::new()));
        let bytes = app.report_file(&ReportFileQuery {
            format: format.into(),
            report,
        })?;
        std::fs::write(out, &bytes).map_err(|error| {
            Failure::usage(&format!("could not write {}: {error}", out.display()))
        })?;
        let written = WrittenFile {
            path: out.display().to_string(),
            bytes: bytes.len(),
        };
        print(json, &written, || {
            format!("Wrote {} ({} bytes).\n", written.path, written.bytes)
        });
        return Ok(ExitCode::SUCCESS);
    }
    print(json, &view, || {
        let mut text = render_explore(&view);
        if time {
            let _ = writeln!(text, "\nWorked out in {:.1} ms.", seconds * 1000.0);
        }
        text
    });
    Ok(ExitCode::SUCCESS)
}

/// A reconciliation set out as text.
fn render_reconciliation(view: &ReconciliationReportView) -> String {
    let mut out = String::new();
    let (Some(account), Some(report)) = (&view.account, &view.report) else {
        return "No account has been reconciled yet.\n".to_owned();
    };
    let _ = writeln!(
        out,
        "{}, reconciled to the statement of {}.",
        account.path, report.statement_date
    );
    if report.changed {
        out.push_str(
            "A transaction it covered has been changed or deleted since, so it no longer adds up.\n",
        );
    }
    out.push('\n');
    for (words, figure) in printed::reconciliation_summary(report, account.kind) {
        let _ = writeln!(out, "{words:<52} {:>14}", printed::shown(&figure));
    }
    for (title, lines) in [
        ("On the statement", &report.covered),
        ("Not yet on the statement", &report.outstanding),
    ] {
        let _ = writeln!(out, "\n{title}:");
        if lines.is_empty() {
            out.push_str("  None.\n");
        }
        for line in lines {
            let later = line
                .reconciled_on
                .as_ref()
                .map(|date| format!("  (on the statement of {date})"))
                .unwrap_or_default();
            let _ = writeln!(
                out,
                "  {}  {:<36} {:>14}{later}",
                line.date,
                line.description,
                printed::shown(&line.amount)
            );
        }
    }
    out
}

/// An exploration as a table of text: the rows' groups at the left, figures at the right.
fn render_explore(view: &ExploreView) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "Exploration, {} to {}", view.from, view.to);
    let _ = writeln!(out, "{}", printed::explored(view));
    if !view.filter.is_empty() {
        let _ = writeln!(out, "Only what the filter keeps: {}", view.filter);
    }
    out.push('\n');
    if view.lines.is_empty() {
        out.push_str("Nothing in these dates.\n");
        return out;
    }
    let count = view.measure == ExploreMeasure::Transactions;
    let figure = |value: &Option<String>| match value {
        None => String::new(),
        Some(value) if count => value.clone(),
        Some(value) => printed::shown(value),
    };
    let mut head: Vec<String> = view
        .rows
        .iter()
        .map(|row| printed::dimension_words(row).to_owned())
        .collect();
    head.extend(view.heads.iter().map(printed::key_words));
    head.push(if view.heads.is_empty() {
        printed::measure_words(view.measure).to_owned()
    } else {
        "Total".to_owned()
    });
    let mut table: Vec<Vec<String>> = vec![head];
    for line in &view.lines {
        let mut cells: Vec<String> = line.keys.iter().map(printed::key_words).collect();
        cells.extend(line.figures.iter().map(figure));
        table.push(cells);
    }
    let mut totals = vec!["Total".to_owned()];
    totals.extend(view.rows.iter().skip(1).map(|_| String::new()));
    totals.extend(view.totals.iter().map(figure));
    table.push(totals);
    let keys = view.rows.len();
    let widths: Vec<usize> = (0..table[0].len())
        .map(|column| {
            table
                .iter()
                .map(|row| row.get(column).map_or(0, |cell| cell.chars().count()))
                .max()
                .unwrap_or(0)
        })
        .collect();
    for row in &table {
        let cells: Vec<String> = row
            .iter()
            .enumerate()
            .map(|(column, cell)| {
                if column < keys {
                    format!("{cell:<width$}", width = widths[column])
                } else {
                    format!("{cell:>width$}", width = widths[column])
                }
            })
            .collect();
        let _ = writeln!(out, "{}", cells.join("  ").trim_end());
    }
    let notes = printed::explore_notes(view);
    if !notes.is_empty() {
        out.push('\n');
        for note in notes {
            let _ = writeln!(out, "{note}");
        }
    }
    out
}

fn open(dir: &Path) -> Result<App, Failure> {
    Ok(App::open(dir, identity()?)?)
}

fn folder_name(dir: &Path) -> String {
    dir.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "Books".to_owned())
}

/// Prints a result as JSON, or as the text `render` produces.
fn print<T: Serialize>(json: bool, value: &T, render: impl FnOnce() -> String) {
    if json {
        match serde_json::to_string_pretty(value) {
            Ok(mut text) => {
                text.push('\n');
                output::say(&text);
            }
            Err(error) => output::complain(&format!("error[cli.json]: {error}\n")),
        }
    } else {
        output::say(&render());
    }
}

// ---------------------------------------------------------------------------------------
// Text for people
// ---------------------------------------------------------------------------------------

/// What `books sample` made, for `--json`.
/// A file the command line wrote.
#[derive(Serialize)]
struct WrittenFile {
    path: String,
    bytes: usize,
}

#[derive(Serialize)]
struct SampleReport {
    transactions: u32,
    account: &'static str,
    seconds: f64,
}

/// What `books sample-documents` made, for `--json`.
#[derive(Serialize)]
struct SampleDocumentsReport {
    documents: usize,
    seconds: f64,
}

/// What `books sample-documents --book` made, for `--json`.
#[derive(Serialize)]
struct BookSamplesReport {
    documents: usize,
    matching: u32,
    known: u32,
    unknown: u32,
    seconds: f64,
}

/// What a receipt made for a book says, and the transaction in the book it is for.
#[derive(Serialize)]
struct BookSampleTruth<'a> {
    #[serde(flatten)]
    truth: &'a books_reader::samples::Truth,
    transaction: Option<&'a str>,
}

/// A name as part of a file's name: its letters and digits in lower case, joined by dashes.
fn slug(name: &str) -> String {
    name.split(|ch: char| !ch.is_alphanumeric())
        .filter(|part| !part.is_empty())
        .map(str::to_lowercase)
        .collect::<Vec<_>>()
        .join("-")
}

/// What `books sample-statement` made, for `--json`.
#[derive(Serialize)]
struct SampleStatementReport {
    lines: u32,
    matching: u32,
    known: u32,
    unknown: u32,
    transfers: u32,
}

fn render_schedules(view: &SchedulesView) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "{} schedule(s), {} going; {} date(s) due, and {} more in the 30 days after {}.\n",
        view.schedules.len(),
        view.active,
        view.due.len(),
        view.upcoming,
        view.today
    );
    for schedule in &view.schedules {
        let _ = writeln!(
            out,
            "  {:<28}  {:<10}  {:>12} {}  {}{}",
            schedule.description,
            schedule.next.as_deref().unwrap_or("ended"),
            schedule.amount,
            schedule.currency.code,
            describe_repeat(&schedule.repeat),
            if schedule.enabled { "" } else { "  (off)" }
        );
    }
    if !view.due.is_empty() {
        let _ = writeln!(out, "\nDue:");
        for due in &view.due {
            let name = view
                .schedules
                .iter()
                .find(|schedule| schedule.id == due.schedule_id)
                .map_or("", |schedule| schedule.description.as_str());
            let _ = writeln!(
                out,
                "  {}  {name}{}",
                due.date,
                if due.automatic {
                    "  (entered without asking)"
                } else {
                    ""
                }
            );
        }
    }
    out
}

fn describe_repeat(repeat: &RepeatView) -> String {
    use books_app::api::Frequency;
    let unit = match repeat.every {
        Frequency::Once => return "once".to_owned(),
        Frequency::Daily => "day",
        Frequency::Weekly => "week",
        Frequency::Monthly => "month",
        Frequency::Yearly => "year",
    };
    let every = if repeat.interval == 1 {
        format!("every {unit}")
    } else {
        format!("every {} {unit}s", repeat.interval)
    };
    match (repeat.every, repeat.month_day) {
        (Frequency::Monthly, Some(day)) => format!("{every} on day {day}"),
        (Frequency::Monthly, None) => format!("{every} on its last day"),
        _ => every,
    }
}

fn render_reconcile(view: &ReconcileView) -> String {
    let mut out = String::new();
    let cleared = view.entries.iter().filter(|entry| entry.cleared).count();
    let _ = writeln!(
        out,
        "{}: reconciled balance {}; {} split(s) not reconciled, {} of them cleared.",
        view.account.path,
        view.opening,
        view.entries.len(),
        cleared
    );
    match &view.statement {
        Some(statement) => {
            let _ = writeln!(
                out,
                "To reconcile against: {}, closing at {} on {}.",
                statement.file_name, statement.closing, statement.date
            );
        }
        None => {
            let _ = writeln!(
                out,
                "No imported statement is waiting to be reconciled against."
            );
        }
    }
    for reconciliation in &view.reconciliations {
        let _ = writeln!(
            out,
            "  {}  {} to {}  {} split(s){}",
            reconciliation.statement_date,
            reconciliation.opening,
            reconciliation.closing,
            reconciliation.splits,
            if reconciliation.changed {
                "  changed since"
            } else {
                ""
            }
        );
    }
    out
}

fn render_inbox(view: &InboxView) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "{} line(s) waiting: {} ready, {} to check, {} needing an account, {} possible duplicates.\n",
        view.total_count, view.ready, view.check, view.choose, view.duplicates
    );
    for row in &view.rows {
        let proposal = match &row.proposal {
            Proposal::Account(proposed) => {
                format!("{} ({}%)", proposed.account.path, proposed.confidence)
            }
            Proposal::Match(found) => format!("is `{}` of {}", found.description, found.date),
            Proposal::Transfer(transfer) => format!("transfer with {}", transfer.account.path),
            Proposal::Duplicate(duplicate) => format!("repeats a line of {}", duplicate.file_name),
            Proposal::Payment(payment) => {
                let items: Vec<String> = payment
                    .items
                    .iter()
                    .map(|item| item.kind.named(&item.number, &item.date))
                    .collect();
                let what = match payment.kind {
                    PaymentKind::Received => "payment from",
                    PaymentKind::Paid => "payment to",
                    PaymentKind::RefundToThem => "refund to",
                    PaymentKind::RefundFromThem => "refund from",
                };
                if items.is_empty() {
                    format!("{what} {}, on account", payment.contact_name)
                } else {
                    format!("{what} {} for {}", payment.contact_name, items.join(", "))
                }
            }
            Proposal::Nothing => "choose an account".to_owned(),
        };
        let level = match row.level {
            ProposalLevel::Ready => "ready",
            ProposalLevel::Check => "check",
            ProposalLevel::Choose => "choose",
            ProposalLevel::Duplicate => "duplicate?",
        };
        let _ = writeln!(
            out,
            "{}  {:>12}  {:<32}  {:<10}  {}",
            row.date, row.amount, row.payee, level, proposal
        );
    }
    out
}

/// A statement as a plain table: each row's name, indented by its level, and its figures
/// under each column's dates.
fn render_report(view: &ReportView) -> String {
    let mut out = String::new();
    let dates = match &view.from {
        Some(from) => format!("{from} to {}", view.to),
        None => format!("on {}", view.to),
    };
    let _ = writeln!(
        out,
        "{}, {dates}, in {}.\n",
        view.report, view.currency.code
    );
    if view.layout == ReportLayout::Budget && view.budget.is_none() {
        out.push_str("No budgets yet.\n");
        return out;
    }
    let heads: Vec<String> = view
        .columns
        .iter()
        .map(|column| match column.kind {
            ColumnKind::Period if view.measure == ReportMeasure::Balance => column.to.clone(),
            ColumnKind::Period => format!("{}..{}", column.from, column.to),
            ColumnKind::Total => "Total".to_owned(),
            ColumnKind::Compare if view.measure == ReportMeasure::Balance => column.to.clone(),
            ColumnKind::Compare => format!("{}..{}", column.from, column.to),
            ColumnKind::Change => "Change".to_owned(),
            ColumnKind::Debit => "Debit".to_owned(),
            ColumnKind::Credit => "Credit".to_owned(),
            ColumnKind::Planned => format!("Planned {}", column.period.map_or(0, |p| p + 1)),
            ColumnKind::Actual => format!("Actual {}", column.period.map_or(0, |p| p + 1)),
            ColumnKind::Difference => format!("Left {}", column.period.map_or(0, |p| p + 1)),
        })
        .collect();
    let rows: Vec<(String, Vec<String>)> = view
        .rows
        .iter()
        .map(|row| {
            let name = match (&row.account, row.kind) {
                (Some(account), _) if view.layout == ReportLayout::Lines => {
                    format!("  {}", account.path)
                }
                (None, ReportRowKind::Line) if view.layout == ReportLayout::Lines => {
                    row.key.clone()
                }
                (Some(account), _) => format!(
                    "{}{}",
                    "  ".repeat(row.depth as usize + 1),
                    account.path.rsplit(':').next().unwrap_or_default()
                ),
                (None, ReportRowKind::Section) => row.key.clone(),
                (None, ReportRowKind::Total) => format!("Total {}", row.key),
                (None, ReportRowKind::Check) => format!("Check: {}", row.key),
                (None, _) => format!("  {}", row.key),
            };
            let figures = row
                .figures
                .iter()
                .map(|figure| figure.clone().unwrap_or_default())
                .collect();
            (name, figures)
        })
        .collect();
    let name_width = widest(rows.iter().map(|row| row.0.as_str()).chain([""]));
    let figure_width = widest(
        rows.iter()
            .flat_map(|row| row.1.iter().map(String::as_str))
            .chain(heads.iter().map(String::as_str)),
    );
    let _ = write!(out, "{:<name_width$}", "");
    for head in &heads {
        let _ = write!(out, "  {head:>figure_width$}");
    }
    out.push('\n');
    for (name, figures) in &rows {
        let _ = write!(out, "{name:<name_width$}");
        for figure in figures {
            let _ = write!(out, "  {figure:>figure_width$}");
        }
        out.push('\n');
    }
    for left_out in &view.notes.left_out {
        let _ = writeln!(
            out,
            "\n{} account(s) in {} are not added into the totals.",
            left_out.accounts, left_out.commodity.code
        );
    }
    if view.notes.closing_left_out {
        out.push_str("\nClosing entries in these dates are left out.\n");
    }
    if view.notes.cash_lines_left_out {
        out.push_str("\nOpening and closing cash are not shown under a filter.\n");
    }
    if !view.notes.ignored.is_empty() {
        let _ = writeln!(
            out,
            "\nNot understood, and left out of the filter: {}",
            view.notes.ignored.join(" ")
        );
    }
    out
}

fn render_budgets(view: &BudgetsView) -> String {
    if view.budgets.is_empty() {
        return "No budgets yet.\n".to_owned();
    }
    let mut out = String::new();
    for budget in &view.budgets {
        let _ = writeln!(
            out,
            "  {:<24}  {} {}(s) from {} to {}, planning for {} account(s)",
            budget.name,
            budget.periods,
            period_word(budget.period),
            budget.starts_on,
            budget.ends_on,
            budget.lines
        );
    }
    out
}

fn period_word(period: BudgetPeriodKind) -> &'static str {
    match period {
        BudgetPeriodKind::Month => "month",
        BudgetPeriodKind::Quarter => "quarter",
        BudgetPeriodKind::Year => "year",
    }
}

fn render_budget(view: &BudgetView) -> String {
    let mut out = String::new();
    let code = &view.base_currency.code;
    let shown = if view.first == view.last {
        format!("{} {}", period_word(view.budget.period), view.first + 1)
    } else {
        format!(
            "{}s {} to {}",
            period_word(view.budget.period),
            view.first + 1,
            view.last + 1
        )
    };
    let _ = writeln!(
        out,
        "{}: {shown}, {} to {}.\n",
        view.budget.name, view.from, view.to
    );
    let _ = writeln!(
        out,
        "Income    {} of {} {code} planned",
        view.income.actual, view.income.budget
    );
    let _ = writeln!(
        out,
        "Spending  {} of {} {code} planned\n",
        view.spending.actual, view.spending.budget
    );
    let rows: Vec<(String, String, String, String)> = view
        .rows
        .iter()
        .map(|row| {
            let name = format!(
                "{}{}",
                "  ".repeat(row.depth as usize),
                row.account.path.rsplit(':').next().unwrap_or_default()
            );
            let figure = |value: &Option<String>| value.clone().unwrap_or_else(|| "mixed".into());
            (
                name,
                figure(&row.budget),
                figure(&row.actual),
                figure(&row.left),
            )
        })
        .collect();
    let name_width = widest(rows.iter().map(|row| row.0.as_str()).chain(["Account"]));
    let figure_width = widest(
        rows.iter()
            .flat_map(|row| [row.1.as_str(), row.2.as_str(), row.3.as_str()])
            .chain(["Budget", "Actual", "Left"]),
    );
    let _ = writeln!(
        out,
        "{:<name_width$}  {:>figure_width$}  {:>figure_width$}  {:>figure_width$}",
        "Account", "Budget", "Actual", "Left"
    );
    for (name, budget, actual, left) in &rows {
        let _ = writeln!(
            out,
            "{name:<name_width$}  {budget:>figure_width$}  {actual:>figure_width$}  {left:>figure_width$}"
        );
    }
    if view.left_out > 0 {
        let _ = writeln!(
            out,
            "\n{} account(s) in other currencies are left out of the income and spending figures.",
            view.left_out
        );
    }
    out
}

/// The engine names actions by code. These are the words for them at a terminal.
fn describe(command: &str) -> &str {
    match command {
        "book.create" => "Create book",
        "book.import" => "Import",
        "book.sample" => "Add made-up transactions",
        "account.create" => "Add account",
        "transaction.post" => "Post transaction",
        "transaction.edit" => "Change transaction",
        "transaction.delete" => "Delete transaction",
        "transaction.clear" => "Mark cleared",
        "transaction.unclear" => "Mark not cleared",
        "statement.import" => "Import statement",
        "layout.save" => "Save CSV layout",
        "layout.delete" => "Delete CSV layout",
        "inbox.choose" => "Choose an account for",
        "inbox.enter" => "Enter",
        "inbox.enter_many" => "Enter lines from the inbox:",
        "inbox.match" => "Match a line to",
        "inbox.dismiss" => "Put aside",
        "inbox.dismiss_many" => "Put aside lines from the inbox:",
        "inbox.restore" => "Put back",
        "inbox.restore_many" => "Put back lines in the inbox:",
        "rule.create" => "Add rule",
        "rule.edit" => "Change rule",
        "rule.move" => "Move rule",
        "rule.delete" => "Delete rule",
        "reconcile.finish" => "Reconcile",
        "reconcile.save" => "Keep reconciliation ticks for",
        "reconcile.reopen" => "Reopen the latest reconciliation of",
        "schedule.create" => "Add schedule",
        "schedule.edit" => "Change schedule",
        "schedule.delete" => "Delete schedule",
        "schedule.enter" => "Enter scheduled",
        "schedule.enter_many" => "Enter scheduled dates:",
        "schedule.skip" => "Skip scheduled",
        "schedule.skip_many" => "Skip scheduled dates:",
        "schedule.enter_due" => "Enter scheduled dates that were due:",
        "budget.create" => "Add budget",
        "budget.edit" => "Change budget",
        "budget.delete" => "Delete budget",
        "budget.set" => "Change the budget for",
        "statement.keep" => "Keep the file of the statement",
        "document.add" => "Add document",
        "document.add_many" => "Add documents:",
        "document.edit" => "Change document",
        "document.link" => "Link document",
        "document.unlink" => "Unlink document",
        "document.file" => "File document",
        "document.file_many" => "File documents:",
        "document.return" => "Send back to review",
        "document.return_many" => "Send documents back to review:",
        "document.delete" => "Delete document",
        "document.delete_many" => "Delete documents:",
        "security.create" => "Add security",
        "security.edit" => "Change security",
        "security.delete" => "Delete security",
        "price.set" => "Record the price of",
        "price.delete" => "Delete prices:",
        "price.import" => "Bring in prices from",
        "price.fetch" => "Fetch prices and rates from the internet, stored:",
        "trade.enter" => "Enter trade",
        "trade.edit" => "Change trade",
        "trade.mark" => "Mark the kind of trade of",
        "investments.settings" => "Work out cost by",
        "investments.account" => "Change how cost is worked out in",
        "business.edit" => "Set the business's details:",
        "contact.create" => "Add contact",
        "contact.edit" => "Change contact",
        "contact.delete" => "Delete contact",
        "terms.save" => "Save terms",
        "terms.delete" => "Delete terms",
        "tax.rate_save" => "Save tax rate",
        "tax.rate_delete" => "Delete tax rate",
        "tax.code_save" => "Save tax code",
        "tax.code_delete" => "Delete tax code",
        "tax.install_pack" => "Install the tax pack",
        "tax.import_rates" => "Bring in tax rates from",
        "series.save" => "Save series",
        "invoice.save" => "Save draft",
        "invoice.delete" => "Delete draft",
        "invoice.issue" => "Issue",
        "invoice.cancel" => "Cancel invoice",
        "bill.post" => "Enter bill",
        "bill.reopen" => "Reopen bill",
        "invoice.mark_sent" => "Mark sent",
        "invoice.save_file" => "Save the file of",
        "template.set" => "Use the template",
        "template.built_in" => "Use the built-in template for",
        "job.save" => "Save job",
        "job.delete" => "Delete job",
        "quote.issue" => "Issue quote",
        "quote.accept" => "Accept quote",
        "quote.decline" => "Decline quote",
        "quote.convert" => "Make an invoice of quote",
        "invoice.repeat" => "Repeat the invoice to",
        other => other,
    }
}

fn render_info(info: &BookView) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "Name          {}", info.name);
    let _ = writeln!(
        out,
        "Currency      {} ({})",
        info.base_currency.code, info.base_currency.name
    );
    let _ = writeln!(out, "Accounts      {}", info.account_count);
    let _ = writeln!(out, "Transactions  {}", info.transaction_count);
    if let Some(path) = &info.path {
        let _ = writeln!(out, "Folder        {path}");
    }
    let _ = writeln!(out, "Created       {}", moment(&info.created_at));
    out
}

fn render_accounts(view: &AccountsView) -> String {
    let rows: Vec<(String, String)> = view
        .accounts
        .iter()
        .filter(|account| !account.hidden)
        .map(|account| {
            let name = format!("{}{}", "  ".repeat(account.depth as usize), account.name);
            // A group shows its total; an account with nothing under it shows its balance.
            let figure = match (&account.total, account.has_children) {
                (Some(total), true) => format!("{total} {}", account.commodity.code),
                (None, true) => "mixed currencies".to_owned(),
                (_, false) => format!("{} {}", account.balance, account.commodity.code),
            };
            (name, figure)
        })
        .collect();

    let code = &view.base_currency.code;
    let totals = [
        ("Assets", format!("{} {code}", view.totals.assets)),
        ("Liabilities", format!("{} {code}", view.totals.liabilities)),
        ("Net worth", format!("{} {code}", view.totals.net_worth)),
    ];

    let name_width = widest(
        rows.iter()
            .map(|row| row.0.as_str())
            .chain(["Account", "Liabilities"]),
    );
    let figure_width = widest(
        rows.iter()
            .map(|row| row.1.as_str())
            .chain(totals.iter().map(|total| total.1.as_str()))
            .chain(["Balance"]),
    );

    let mut out = String::new();
    let _ = writeln!(
        out,
        "{:<name_width$}  {:>figure_width$}",
        "Account", "Balance"
    );
    for (name, figure) in &rows {
        let _ = writeln!(out, "{name:<name_width$}  {figure:>figure_width$}");
    }
    let _ = writeln!(out);
    for (label, figure) in &totals {
        let _ = writeln!(out, "{label:<name_width$}  {figure:>figure_width$}");
    }
    if view.totals.accounts_left_out > 0 {
        let _ = writeln!(
            out,
            "\n{} account(s) in other currencies are left out of these totals.",
            view.totals.accounts_left_out
        );
    }
    out
}

fn render_added(added: &AddedDocuments) -> String {
    let mut out = format!("Added {} document(s).\n", added.added.len());
    for duplicate in &added.duplicates {
        let _ = writeln!(
            out,
            "{} is already in the book, as `{}`.",
            duplicate.file_name, duplicate.title
        );
    }
    for refused in &added.refused {
        let why = match refused.code.as_str() {
            "document.unsupported" => "it is not a kind of file a book keeps",
            "document.too_large" => "it is larger than 32 MB",
            "document.empty" => "it is empty",
            _ => "it could not be read",
        };
        let _ = writeln!(out, "{} was not added: {why}.", refused.file_name);
    }
    out
}

fn render_documents(view: &DocumentsView) -> String {
    let mut out = format!(
        "{} document(s): {} waiting to be reviewed, {} filed, {} superseded.\n",
        view.total_count, view.waiting, view.filed, view.superseded
    );
    if view.waiting > 0 {
        let _ = writeln!(
            out,
            "To review: {} match, {} to check, {} ready to enter, {} need details.",
            view.review.matches, view.review.check, view.review.ready, view.review.needs_details
        );
    }
    let zone = TimeZone::system();
    for row in &view.rows {
        let date = row
            .issued_on
            .clone()
            .unwrap_or_else(|| day_in(&row.added_at, &zone));
        let total = match (&row.total, &row.currency) {
            (Some(total), Some(currency)) => format!("{total} {currency}"),
            _ => String::new(),
        };
        let state = match row.state {
            DocumentState::Waiting => "waiting",
            DocumentState::Filed => "filed",
            DocumentState::Superseded => "superseded",
        };
        let reading = match row.reading {
            ReadingStatus::Waiting => "to read",
            ReadingStatus::Reading => "reading",
            ReadingStatus::Read => "read",
            ReadingStatus::Failed => "unreadable",
            ReadingStatus::NothingToRead => "",
            ReadingStatus::NotRead => "not read",
        };
        let review = match row.review {
            Some(ReviewStatus::Matches) => "  matches",
            Some(ReviewStatus::Check) => "  check",
            Some(ReviewStatus::Ready) => "  ready to enter",
            Some(ReviewStatus::NeedsDetails) => "  needs details",
            Some(ReviewStatus::Reading | ReviewStatus::Unreadable) | None => "",
        };
        let _ = writeln!(
            out,
            "  {date}  {:<10}  {:<10}  {:<40}  {:>14}  {} link(s)  {reading}{review}",
            kind_name(row.kind),
            state,
            row.title,
            total,
            row.links
        );
    }
    for term in &view.ignored {
        let _ = writeln!(out, "Left out of the filter: {term}");
    }
    out
}

fn kind_name(kind: DocumentKind) -> &'static str {
    match kind {
        DocumentKind::Receipt => "receipt",
        DocumentKind::Invoice => "invoice",
        DocumentKind::CreditNote => "credit note",
        DocumentKind::Statement => "statement",
        DocumentKind::Contract => "contract",
        DocumentKind::Other => "other",
    }
}

fn render_outcome(outcome: &Outcome) -> String {
    let detail = outcome
        .change_set
        .as_ref()
        .map(|set| set.detail.as_str())
        .unwrap_or_default();
    match &outcome.result {
        CommandResult::AccountCreated(_) => format!("Added the account `{detail}`.\n"),
        CommandResult::TransactionPosted(_) => format!("Posted `{detail}`.\n"),
        CommandResult::TransactionEdited(_) => format!("Changed `{detail}`.\n"),
        CommandResult::TransactionDeleted(_) => format!("Deleted `{detail}`.\n"),
        CommandResult::ClearedChanged(_) => format!("Marked `{detail}`.\n"),
        CommandResult::StatementImported(imported) => {
            let mut text = match imported.id {
                Some(_) => format!(
                    "Imported `{detail}`: {} new line(s) now wait in the inbox.\n",
                    imported.added
                ),
                None => "This file was imported before; nothing in it is new.\n".to_owned(),
            };
            if imported.already_imported > 0 && imported.id.is_some() {
                let _ = writeln!(
                    text,
                    "{} line(s) the book already had were left out.",
                    imported.already_imported
                );
            }
            if imported.unreadable > 0 {
                let _ = writeln!(text, "{} line(s) could not be read.", imported.unreadable);
            }
            if imported.kept {
                text.push_str("Its file is now kept with it as a document.\n");
            }
            text
        }
        CommandResult::LayoutSaved(_) => format!("Saved the CSV layout `{detail}`.\n"),
        CommandResult::LayoutDeleted(_) => format!("Deleted the CSV layout `{detail}`.\n"),
        CommandResult::LineChosen(_) => format!("Chose an account for `{detail}`.\n"),
        CommandResult::LinesEntered(counted) => format!("Entered {} line(s).\n", counted.count),
        CommandResult::LineMatched(_) => format!("Matched a line to `{detail}`.\n"),
        CommandResult::LinesDismissed(counted) => {
            format!("Put aside {} line(s).\n", counted.count)
        }
        CommandResult::LinesRestored(counted) => {
            format!("Put back {} line(s).\n", counted.count)
        }
        CommandResult::RuleCreated(_) => format!("Added the rule `{detail}`.\n"),
        CommandResult::RuleEdited(_) => format!("Changed the rule `{detail}`.\n"),
        CommandResult::RuleMoved(_) => format!("Moved the rule `{detail}`.\n"),
        CommandResult::RuleDeleted(_) => format!("Deleted the rule `{detail}`.\n"),
        CommandResult::ReconciliationFinished(_) => format!("Reconciled `{detail}`.\n"),
        CommandResult::ReconciliationSaved(counted) => format!(
            "Kept the ticks for `{detail}`: {} split(s) changed.\n",
            counted.count
        ),
        CommandResult::ReconciliationReopened(_) => {
            format!("Reopened the latest reconciliation of `{detail}`.\n")
        }
        CommandResult::ScheduleCreated(_) => format!("Added the schedule `{detail}`.\n"),
        CommandResult::ScheduleEdited(_) => format!("Changed the schedule `{detail}`.\n"),
        CommandResult::ScheduleDeleted(_) => format!("Deleted the schedule `{detail}`.\n"),
        CommandResult::ScheduledEntered(entered) => {
            format!(
                "Entered {} scheduled date(s).\n{}",
                entered.count,
                invoices_made(entered)
            )
        }
        CommandResult::ScheduledSkipped(counted) => {
            format!("Skipped {} scheduled date(s).\n", counted.count)
        }
        CommandResult::DueSchedulesEntered(entered) => match entered.count {
            0 => "Nothing that is entered without asking was due.\n".to_owned(),
            count => format!(
                "Entered {count} scheduled date(s) that were due.\n{}",
                invoices_made(entered)
            ),
        },
        CommandResult::BudgetCreated(_) => format!("Added the budget `{detail}`.\n"),
        CommandResult::BudgetEdited(_) => format!("Changed the budget `{detail}`.\n"),
        CommandResult::BudgetDeleted(_) => format!("Deleted the budget `{detail}`.\n"),
        CommandResult::BudgetAmountsSet(_) => format!("Changed the budget for `{detail}`.\n"),
        CommandResult::ReportSaved(_) => format!("Saved the report `{detail}`.\n"),
        CommandResult::ReportEdited(_) => format!("Changed the saved report `{detail}`.\n"),
        CommandResult::ReportDeleted(_) => format!("Deleted the saved report `{detail}`.\n"),
        CommandResult::YearStartSet(set) => {
            format!(
                "The financial year now starts on {} (month-day).\n",
                set.year_start
            )
        }
        CommandResult::DocumentsAdded(added) => render_added(added),
        CommandResult::DocumentEdited(_) => format!("Changed the document `{detail}`.\n"),
        CommandResult::DocumentLinked(_) => format!("Linked the document `{detail}`.\n"),
        CommandResult::DocumentUnlinked(_) => format!("Unlinked the document `{detail}`.\n"),
        CommandResult::DocumentsFiled(counted) => {
            format!("Filed {} document(s).\n", counted.count)
        }
        CommandResult::DocumentsReturned(counted) => {
            format!("Sent {} document(s) back to review.\n", counted.count)
        }
        CommandResult::DocumentsDeleted(counted) => {
            format!("Deleted {} document(s).\n", counted.count)
        }
        CommandResult::ReadingAgain(counted) => {
            format!("Put {} document(s) back to be read.\n", counted.count)
        }
        CommandResult::DocumentConfirmed(confirmed) => match &confirmed.transaction {
            Some(transaction) => {
                format!("Confirmed `{detail}` and linked it to transaction {transaction}.\n")
            }
            None => format!("Confirmed and filed `{detail}`.\n"),
        },
        CommandResult::SureMatchesLinked(counted) => {
            format!(
                "Linked {} document(s) to their transactions.\n",
                counted.count
            )
        }
        CommandResult::DocumentSuperseded(newer) => {
            format!(
                "Replaced `{detail}` with a newer version, document {}.\n",
                newer.id
            )
        }
        CommandResult::RetentionSet(set) => match set.years {
            Some(years) => format!(
                "Documents of the kind `{detail}` are now kept for {years} year(s) from {}.\n",
                match set.counted_from {
                    books_app::api::CountedFrom::Date => "the date on them",
                    books_app::api::CountedFrom::YearEnd => "the end of the year they are dated in",
                }
            ),
            None => format!("Documents of the kind `{detail}` now have no keeping period.\n"),
        },
        CommandResult::OriginalsRemoved(removed) => {
            let mut text = format!(
                "Removed {} original(s) for good, giving back {} KB.\n",
                removed.count, removed.kilobytes
            );
            for hash in &removed.failed {
                text.push_str(&format!("  Could not remove {hash}; it is still there.\n"));
            }
            text
        }
        CommandResult::SecurityCreated(_) => format!("Added the security `{detail}`.\n"),
        CommandResult::SecurityEdited(_) => format!("Changed the security `{detail}`.\n"),
        CommandResult::SecurityDeleted(_) => format!("Deleted the security `{detail}`.\n"),
        CommandResult::PriceSet(_) => format!("Recorded the price of `{detail}`.\n"),
        CommandResult::PricesDeleted(counted) => {
            format!("Deleted {} price(s).\n", counted.count)
        }
        CommandResult::PricesImported(counted) => {
            format!("Brought in {} price(s) from `{detail}`.\n", counted.count)
        }
        CommandResult::PricesFetched(counted) => {
            format!("Stored {} price(s) and rate(s) fetched.\n", counted.count)
        }
        CommandResult::TradeEntered(_) => format!("Entered `{detail}`.\n"),
        CommandResult::TradeEdited(_) => format!("Changed `{detail}`.\n"),
        CommandResult::TradeMarked(_) => format!("Marked `{detail}`.\n"),
        CommandResult::InvestmentSettingsSet(settings) => match &outcome.change_set {
            Some(_) => format!(
                "Cost is now worked out {}; tax rules: {}.\n",
                invest::describe_method(settings.cost_basis),
                invest::describe_tax_rules(settings.tax_rules)
            ),
            None => "Nothing to change.\n".to_owned(),
        },
        CommandResult::AccountInvestingSet(_) => match &outcome.change_set {
            Some(_) => format!("Changed how `{detail}` works out cost and tax.\n"),
            None => "Nothing to change.\n".to_owned(),
        },
        CommandResult::Undone(action) => {
            format!(
                "Undone: {} `{}`.\n",
                describe(&action.command),
                action.detail
            )
        }
        CommandResult::Redone(action) => {
            format!(
                "Redone: {} `{}`.\n",
                describe(&action.command),
                action.detail
            )
        }
        CommandResult::BusinessSet => unchanged_or(
            outcome,
            format!("Set the business's details for `{detail}`.\n"),
        ),
        CommandResult::ContactCreated(_) => format!("Added the contact `{detail}`.\n"),
        CommandResult::ContactEdited(_) => {
            unchanged_or(outcome, format!("Changed the contact `{detail}`.\n"))
        }
        CommandResult::ContactDeleted(_) => format!("Deleted the contact `{detail}`.\n"),
        CommandResult::TermsSaved(_) => {
            unchanged_or(outcome, format!("Saved the terms `{detail}`.\n"))
        }
        CommandResult::TermsDeleted(_) => format!("Deleted the terms `{detail}`.\n"),
        CommandResult::TaxRateSaved(_) => {
            unchanged_or(outcome, format!("Saved the tax rate `{detail}`.\n"))
        }
        CommandResult::TaxRateDeleted(_) => format!("Deleted the tax rate `{detail}`.\n"),
        CommandResult::TaxCodeSaved(_) => {
            unchanged_or(outcome, format!("Saved the tax code `{detail}`.\n"))
        }
        CommandResult::TaxCodeDeleted(_) => format!("Deleted the tax code `{detail}`.\n"),
        CommandResult::TaxPackInstalled(installed) => match &outcome.change_set {
            Some(_) => format!(
                "Installed {} tax code(s) and {} rate(s) from {detail}.\n",
                installed.codes, installed.rates
            ),
            None => "The book already has everything chosen from the pack.\n".to_owned(),
        },
        CommandResult::TaxRatesImported(counted) => match &outcome.change_set {
            Some(_) => format!(
                "Brought in {} tax rate value(s) from `{detail}`.\n",
                counted.count
            ),
            None => "The book already has every rate in the file.\n".to_owned(),
        },
        CommandResult::SeriesSaved(_) => {
            unchanged_or(outcome, format!("Saved the series `{detail}`.\n"))
        }
        CommandResult::InvoiceSaved(_) => {
            unchanged_or(outcome, format!("Saved the draft for `{detail}`.\n"))
        }
        CommandResult::InvoiceDeleted(_) => format!("Deleted the draft for `{detail}`.\n"),
        CommandResult::InvoiceIssued(issued) => format!(
            "Issued `{detail}`. Its transaction is {}.\n",
            issued.transaction
        ),
        CommandResult::InvoiceCancelled(credit) => {
            format!("Cancelled `{detail}` with credit note {}.\n", credit.number)
        }
        CommandResult::BillPosted(entered) => format!(
            "Entered `{detail}`. Its transaction is {}.\n",
            entered.transaction
        ),
        CommandResult::BillReopened(_) => {
            format!("Took `{detail}` back to a draft; it keeps its number.\n")
        }
        CommandResult::InvoiceMarkedSent(_) => format!("Marked `{detail}` as sent.\n"),
        CommandResult::InvoiceFileSaved(saved) => format!(
            "Kept {} with the book as the copy of `{detail}` sent.\n",
            saved.file_name
        ),
        CommandResult::ReminderSent(sent) => format!(
            "Sent `{detail}` a {}, and kept {} with the book.\n",
            match sent.level {
                1 => "first reminder",
                2 => "second reminder",
                _ => "final notice",
            },
            sent.file_name
        ),
        CommandResult::TemplateSet(set) => match &set.file_name {
            Some(name) => format!("Documents are now set with {name}.\n"),
            None => "Documents are now set with the built-in template.\n".to_owned(),
        },
        CommandResult::PaymentRecorded(created) => {
            format!(
                "Recorded a payment with `{detail}`, transaction {}.\n",
                created.id
            )
        }
        CommandResult::PaymentEdited(_) => format!("Changed a payment with `{detail}`.\n"),
        CommandResult::Allocated(counted) => format!(
            "Set {} item(s) against each other for `{detail}`.\n",
            counted.count
        ),
        CommandResult::Unallocated(counted) => format!(
            "Took apart {} allocation(s) for `{detail}`.\n",
            counted.count
        ),
        CommandResult::JobSaved(_) => unchanged_or(outcome, format!("Saved the job `{detail}`.\n")),
        CommandResult::JobDeleted(_) => format!("Deleted the job `{detail}`.\n"),
        CommandResult::QuoteIssued(_) => format!("Issued the quote `{detail}`.\n"),
        CommandResult::QuoteAccepted(_) => format!("Recorded that `{detail}` was accepted.\n"),
        CommandResult::QuoteDeclined(_) => format!("Recorded that `{detail}` was declined.\n"),
        CommandResult::QuoteConverted(_) => {
            format!("Made a draft invoice of the quote `{detail}`.\n")
        }
        CommandResult::InvoiceRepeated(_) => format!(
            "The invoice to `{detail}` now repeats; the schedules list each date it is made on.\n"
        ),
        CommandResult::NothingToUndo => "There is nothing to undo.\n".to_owned(),
        CommandResult::NothingToRedo => "There is nothing to redo.\n".to_owned(),
    }
}

/// The invoices that entering scheduled dates made, in words.
fn invoices_made(entered: &books_app::api::EnteredSchedules) -> String {
    match (entered.invoices, entered.drafts) {
        (0, 0) => String::new(),
        (issued, 0) => format!("Issued {issued} repeating invoice(s).\n"),
        (0, drafts) => format!("Drafted {drafts} repeating invoice(s) to look over and issue.\n"),
        (issued, drafts) => format!(
            "Issued {issued} repeating invoice(s), and drafted {drafts} to look over and issue.\n"
        ),
    }
}

/// What a command that may have changed nothing did, in words.
fn unchanged_or(outcome: &Outcome, done: String) -> String {
    match &outcome.change_set {
        Some(_) => done,
        None => "Nothing to change.\n".to_owned(),
    }
}

fn render_history(history: &HistoryView) -> String {
    let mut out = String::new();
    for entry in &history.entries {
        let set = &entry.change_set;
        let prefix = match set.kind {
            ChangeKind::Do => "",
            ChangeKind::Undo => "Undo: ",
            ChangeKind::Redo => "Redo: ",
        };
        let state = match (entry.reverted, set.kind) {
            (false, _) => "",
            (true, ChangeKind::Undo) => "  (redone)",
            (true, _) => "  (undone)",
        };
        let _ = writeln!(
            out,
            "{:>4}  {}  {prefix}{} `{}`{state}",
            set.seq,
            moment(&set.at),
            describe(&set.command),
            set.detail
        );
    }
    if out.is_empty() {
        out.push_str("Nothing has been recorded yet.\n");
    }
    out
}

fn render_import(report: &ImportReport, dir: &Path) -> String {
    let mut out = format!(
        "Imported {} into {}: {} accounts, {} transactions, {} splits, {} commodities.\n",
        report.source,
        dir.display(),
        report.accounts,
        report.transactions,
        report.splits,
        report.commodities
    );
    if report.schedules > 0 {
        let _ = writeln!(
            out,
            "{} scheduled transactions came across, ready to go on.",
            report.schedules
        );
    }
    if report.budgets > 0 {
        let _ = writeln!(out, "{} budget(s) came across.", report.budgets);
    }
    if report.prices > 0 {
        let _ = writeln!(
            out,
            "{} prices and exchange rates came across.",
            report.prices
        );
    }
    if report.lots > 0 {
        let _ = writeln!(
            out,
            "{} lots came across: each sale takes the shares it took in GnuCash.",
            report.lots
        );
    }
    if report.contacts > 0 {
        let _ = writeln!(out, "{} contact(s) came across.", report.contacts);
    }
    if report.invoices > 0 {
        let _ = writeln!(
            out,
            "{} invoice(s), bills and other business documents came across, with what is still \
             open on each.",
            report.invoices
        );
    }
    let _ = writeln!(
        out,
        "All {} accounts hold exactly the balances the file gives them.",
        report.balances_checked
    );
    if !report.notes.is_empty() {
        let _ = writeln!(out, "\nAdjusted or left behind:");
        let width = widest(
            report
                .notes
                .iter()
                .map(|note| note.count.to_string())
                .collect::<Vec<_>>()
                .iter()
                .map(String::as_str),
        );
        for note in &report.notes {
            let detail = if note.detail.is_empty() {
                String::new()
            } else {
                format!(" ({})", note.detail)
            };
            let _ = writeln!(
                out,
                "  {:>width$}  {}{detail}",
                note.count,
                describe_note(&note.code)
            );
        }
    }
    out
}

/// What each import note means, at a terminal.
fn describe_note(code: &str) -> &str {
    match code {
        "import.price_skipped" => {
            "prices skipped: of a commodity in itself or in no currency, undated, or not above nought"
        }
        "import.scheduled" => "scheduled transactions Books cannot repeat yet",
        "import.templates" => "templates that belong to no scheduled transaction",
        "import.budgets" => "budgets Books cannot plan by yet",
        "import.budget_amounts" => "budget amounts for accounts or periods not in the book",
        "import.budget_rounded" => "budget amounts rounded to the commodity's smallest unit",
        "import.budget_signs" => {
            "budgets saved before GnuCash 3.8, their income and debts read as positive figures"
        }
        "import.lot_titles" => "lot titles and notes, not brought across",
        "import.gains_joined" => {
            "gains GnuCash posted on their own, kept and joined to their sales; Books works out each sale's gain from its lots"
        }
        "import.gains_differ" => {
            "sales whose gain GnuCash posted differs from the gain their lots give"
        }
        "import.business" => "business records of a kind Books does not know, not imported",
        "import.orders" => "orders, not imported: Books has no orders",
        "import.business_details" => "details of the business to look at",
        "import.terms" => "sets of payment terms changed to what Books can keep",
        "import.contacts" => "changes to contacts and jobs, to fit how Books keeps them",
        "import.tax_tables_changed" => {
            "earlier versions of tax tables that have since changed; documents keep the tax they were charged"
        }
        "import.tax_fixed_amounts" => {
            "taxes kept for past documents only: Books cannot charge a fixed amount, or take a percentage off, on new ones"
        }
        "import.invoices_left_out" => {
            "documents or lines not imported: the file does not say whose they are"
        }
        "import.invoices_unposted" => {
            "posted documents brought across as drafts; the accounts hold what was posted"
        }
        "import.invoice_totals_differ" => {
            "documents whose lines do not add up to the total posted, which is kept"
        }
        "import.invoice_tax" => {
            "documents whose tax Books would work out differently; posted ones keep GnuCash's figures"
        }
        "import.allocation_capped" => {
            "settlements that could not be made in full; what is left stays open"
        }
        "import.business_repairs" => "faults that GnuCash's own Check & Repair would mend",
        "import.lots_differ" => "items with more or less still open than in GnuCash",
        "import.other" => "other records, not imported",
        "import.voided" => "voided transactions, kept with zero amounts as GnuCash keeps them",
        "import.closing" => {
            "closing entries, kept and left out of income statements, as GnuCash does"
        }
        "import.imbalance" => "transactions that did not balance, balanced into Imbalance accounts",
        "import.quantity_aligned" => "quantities set to their value, as GnuCash does on loading",
        "import.renamed_account" => "accounts renamed, for a `:` or a name shared with a sibling",
        "import.commodity_renamed" => "commodity symbols changed to be usable",
        "import.orphan_account" => "accounts whose parent was missing, placed at the top",
        "import.placeholder_cleared" => "placeholder accounts with postings, made postable",
        "import.unusual_nesting" => "accounts nested under a different kind of account",
        "import.extra_precision" => "commodities given more decimal places, to keep amounts exact",
        "import.unknown_account" => "transactions skipped: a split's account is not in the file",
        "import.inexact_amount" => "transactions skipped: an amount cannot be written exactly",
        "import.missing_currency" => "transactions skipped: no currency",
        "import.bad_date" => "transactions skipped: no readable date",
        "import.no_splits" => "transactions skipped: no splits",
        "import.opposite_signs" => "transactions skipped: a value and quantity with opposite signs",
        "import.account_without_commodity" => {
            "accounts with no commodity, given the book's currency"
        }
        "import.unknown_account_type" => {
            "accounts of a type this version does not know, made assets"
        }
        "import.new_ids" => "records given new ids, because theirs could not be used",
        other => other,
    }
}

fn render_register(view: &RegisterView) -> String {
    if view.rows.iter().any(|row| row.value.is_some()) {
        return trades::render_security_register(view);
    }
    let code = &view.account.commodity.code;
    let mut out = format!(
        "{} ({})  {} of {} transactions\n\n",
        view.account.path, code, view.match_count, view.total_count
    );
    if !view.ignored.is_empty() {
        let _ = writeln!(
            out,
            "Not understood, so left out: {}\n",
            view.ignored.join(", ")
        );
    }
    let rows: Vec<[String; 6]> = view
        .rows
        .iter()
        .map(|row| {
            let other = match &row.other {
                OtherSide::Account(other) => other.path.clone(),
                OtherSide::Split(split) => format!("Split across {} accounts", split.count),
                OtherSide::None => String::new(),
            };
            let state = match row.state {
                ReconcileState::Unreconciled => "",
                ReconcileState::Cleared => "c",
                ReconcileState::Reconciled => "R",
            };
            [
                row.date.clone(),
                row.description.clone(),
                other,
                state.to_owned(),
                row.amount.clone(),
                row.balance.clone(),
            ]
        })
        .collect();
    let width = |column: usize, title: &str| {
        widest(rows.iter().map(|row| row[column].as_str()).chain([title]))
    };
    let widths = [
        width(0, "Date"),
        width(1, "Description"),
        width(2, "Account"),
        1,
        width(4, "Amount"),
        width(5, "Balance"),
    ];
    let _ = writeln!(
        out,
        "{:<w0$}  {:<w1$}  {:<w2$}  {:<1}  {:>w4$}  {:>w5$}",
        "Date",
        "Description",
        "Account",
        "",
        "Amount",
        "Balance",
        w0 = widths[0],
        w1 = widths[1],
        w2 = widths[2],
        w4 = widths[4],
        w5 = widths[5]
    );
    for row in &rows {
        let _ = writeln!(
            out,
            "{:<w0$}  {:<w1$}  {:<w2$}  {:<1}  {:>w4$}  {:>w5$}",
            row[0],
            row[1],
            row[2],
            row[3],
            row[4],
            row[5],
            w0 = widths[0],
            w1 = widths[1],
            w2 = widths[2],
            w4 = widths[4],
            w5 = widths[5]
        );
    }
    let _ = writeln!(
        out,
        "\nBalance {} {code}   Cleared {} {code}   Reconciled {} {code}",
        view.balance, view.cleared, view.reconciled
    );
    out
}

fn render_verify(report: &VerifyView) -> String {
    if report.healthy {
        return "The book is healthy: the file is sound, every transaction balances, the history is intact, and every document's original is in place.\n"
            .to_owned();
    }
    let mut out = format!("Found {} problem(s):\n", report.problems.len());
    for problem in &report.problems {
        let _ = writeln!(out, "  [{}] {}", problem.code, problem.message);
    }
    out
}

/// The length in characters of the longest of some texts.
fn widest<'a>(texts: impl IntoIterator<Item = &'a str>) -> usize {
    texts
        .into_iter()
        .map(|text| text.chars().count())
        .max()
        .unwrap_or(0)
}

/// The day an RFC 3339 timestamp is in `zone`. The engine writes them in UTC, where it may be
/// another day already than where the reader is.
fn day_in(timestamp: &str, zone: &TimeZone) -> String {
    timestamp.parse::<Timestamp>().map_or_else(
        |_| timestamp.to_owned(),
        |at| zone.to_datetime(at).date().to_string(),
    )
}

/// An RFC 3339 timestamp cut to the second, for a terminal.
fn moment(timestamp: &str) -> String {
    let second: String = timestamp.chars().take(19).collect();
    format!("{} UTC", second.replace('T', " "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_split_is_an_account_and_a_quantity_with_an_optional_value() {
        let plain = parse_split("Expenses:Groceries=54.20").unwrap();
        assert_eq!(
            (plain.account.as_str(), plain.quantity.as_str(), plain.value),
            ("Expenses:Groceries", "54.20", None)
        );

        let credit = parse_split(" Checking = -54.20 ").unwrap();
        assert_eq!(
            (credit.account.as_str(), credit.quantity.as_str()),
            ("Checking", "-54.20")
        );

        let priced = parse_split("Brokerage=10@1500.00").unwrap();
        assert_eq!(
            (priced.quantity.as_str(), priced.value.as_deref()),
            ("10", Some("1500.00"))
        );
    }

    #[test]
    fn a_split_without_both_parts_is_refused() {
        for text in ["Groceries", "=54.20", "Groceries=", "   =  "] {
            assert!(parse_split(text).is_err(), "{text:?}");
        }
    }

    #[test]
    fn a_timestamp_is_shown_to_the_second() {
        assert_eq!(
            moment("2026-11-16T10:01:22.123456789Z"),
            "2026-11-16 10:01:22 UTC"
        );
    }

    #[test]
    fn the_command_line_definition_is_consistent() {
        use clap::CommandFactory;
        // On the stack the program itself runs on: a test's own thread has too little room for
        // the unoptimised parser of this many commands.
        std::thread::Builder::new()
            .stack_size(STACK)
            .spawn(|| Cli::command().debug_assert())
            .expect("a thread for the check")
            .join()
            .expect("the command line definition is consistent");
    }
}
