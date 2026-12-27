//! Opening a book, and the one way to use it: commands and queries.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;

use grev_docs::cache::{Cache, CachePlace};
use grev_domain::commodity::{KnownCurrency, known_currency};
use grev_domain::{AccountId, Amount, BookId, ChangeSetId, Commodity, CommodityId, CommodityKind};
use grev_store::{
    BookRow, ChangeSetRecord, Found, KeptCopy, NewChangeSet, Originals, Problem, SCHEMA_VERSION,
    Stamp, Store, StoreError,
};

use crate::accounts::AccountIndex;
use crate::api::{
    AccountsView, Answer, BookPlaceView, BookView, ChangeSetView, Command, CommandResult,
    CommodityView, HistoryEntryView, HistoryView, MissingDocument, Outcome, ProblemView, Query,
    Reversible, UndoState, VerifyView,
};
use crate::backups::is_second_place;
use crate::chart;
use crate::document_proposals::ReviewCache;
use crate::environment::{Environment, Identity, SystemEnvironment};
use crate::error::AppError;
use crate::inbox::{InboxCache, LearnerCache};
use crate::keeping::kilobytes;
use crate::reading::ReadingQueue;
use crate::register::RegisterCache;

/// The stable codes recorded against each change set. The interface turns them into
/// words; they are never shown as they are.
pub mod commands {
    pub const BOOK_CREATE: &str = "book.create";
    pub const BOOK_IMPORT: &str = "book.import";
    /// Made-up transactions, added to a sample book for measuring and showing the app.
    pub const BOOK_SAMPLE: &str = "book.sample";
    /// The detail of each is the account's path, as it is once the action is done.
    pub const ACCOUNT_CREATE: &str = "account.create";
    pub const ACCOUNT_EDIT: &str = "account.edit";
    pub const ACCOUNT_MOVE: &str = "account.move";
    pub const ACCOUNT_CLOSE: &str = "account.close";
    pub const ACCOUNT_REOPEN: &str = "account.reopen";
    /// The detail is the path the account had.
    pub const ACCOUNT_DELETE: &str = "account.delete";
    pub const TRANSACTION_POST: &str = "transaction.post";
    pub const TRANSACTION_EDIT: &str = "transaction.edit";
    pub const TRANSACTION_DELETE: &str = "transaction.delete";
    pub const TRANSACTION_CLEAR: &str = "transaction.clear";
    pub const TRANSACTION_UNCLEAR: &str = "transaction.unclear";
    pub const STATEMENT_IMPORT: &str = "statement.import";
    pub const LAYOUT_SAVE: &str = "layout.save";
    pub const LAYOUT_DELETE: &str = "layout.delete";
    pub const INBOX_CHOOSE: &str = "inbox.choose";
    /// One line entered; the detail is what it was called.
    pub const INBOX_ENTER: &str = "inbox.enter";
    /// Several lines entered at once; the detail is how many.
    pub const INBOX_ENTER_MANY: &str = "inbox.enter_many";
    pub const INBOX_MATCH: &str = "inbox.match";
    pub const INBOX_DISMISS: &str = "inbox.dismiss";
    pub const INBOX_DISMISS_MANY: &str = "inbox.dismiss_many";
    pub const INBOX_RESTORE: &str = "inbox.restore";
    pub const INBOX_RESTORE_MANY: &str = "inbox.restore_many";
    pub const RULE_CREATE: &str = "rule.create";
    pub const RULE_EDIT: &str = "rule.edit";
    pub const RULE_MOVE: &str = "rule.move";
    pub const RULE_DELETE: &str = "rule.delete";
    /// The detail of each is the account's path.
    pub const RECONCILE_FINISH: &str = "reconcile.finish";
    pub const RECONCILE_SAVE: &str = "reconcile.save";
    pub const RECONCILE_REOPEN: &str = "reconcile.reopen";
    /// The detail of each is the schedule's description, or for several dates, how many.
    pub const SCHEDULE_CREATE: &str = "schedule.create";
    pub const SCHEDULE_EDIT: &str = "schedule.edit";
    pub const SCHEDULE_DELETE: &str = "schedule.delete";
    pub const SCHEDULE_ENTER: &str = "schedule.enter";
    pub const SCHEDULE_ENTER_MANY: &str = "schedule.enter_many";
    pub const SCHEDULE_SKIP: &str = "schedule.skip";
    pub const SCHEDULE_SKIP_MANY: &str = "schedule.skip_many";
    /// Dates entered without asking because they fell due; the detail is how many.
    pub const SCHEDULE_ENTER_DUE: &str = "schedule.enter_due";
    /// The detail of each is the budget's name.
    pub const BUDGET_CREATE: &str = "budget.create";
    pub const BUDGET_EDIT: &str = "budget.edit";
    pub const BUDGET_DELETE: &str = "budget.delete";
    /// What a budget plans for one account set; the detail is the account's path.
    pub const BUDGET_SET: &str = "budget.set";
    /// The day the financial year starts on; the detail is it, as MM-DD.
    pub const BOOK_YEAR_START: &str = "book.year_start";
    /// The detail of each is the saved report's name.
    pub const REPORT_SAVE: &str = "report.save";
    pub const REPORT_EDIT: &str = "report.edit";
    pub const REPORT_DELETE: &str = "report.delete";
    /// The detail of each is the document's title, or for several, how many.
    pub const DOCUMENT_ADD: &str = "document.add";
    pub const DOCUMENT_ADD_MANY: &str = "document.add_many";
    pub const DOCUMENT_EDIT: &str = "document.edit";
    pub const DOCUMENT_LINK: &str = "document.link";
    pub const DOCUMENT_UNLINK: &str = "document.unlink";
    pub const DOCUMENT_FILE: &str = "document.file";
    pub const DOCUMENT_FILE_MANY: &str = "document.file_many";
    pub const DOCUMENT_RETURN: &str = "document.return";
    pub const DOCUMENT_RETURN_MANY: &str = "document.return_many";
    pub const DOCUMENT_DELETE: &str = "document.delete";
    pub const DOCUMENT_DELETE_MANY: &str = "document.delete_many";
    /// A document's details confirmed and the document dealt with: linked, entered or filed.
    pub const DOCUMENT_CONFIRM: &str = "document.confirm";
    /// Every sure match linked at once; the detail is how many.
    pub const DOCUMENT_LINK_SURE: &str = "document.link_sure";
    /// A document replaced by a newer version; the detail is the older one's title.
    pub const DOCUMENT_SUPERSEDE: &str = "document.supersede";
    /// One original removed for good; the detail is its file's name.
    pub const DOCUMENT_REMOVE_ORIGINAL: &str = "document.remove_original";
    /// Several originals removed for good; the detail is how many.
    pub const DOCUMENT_REMOVE_ORIGINALS: &str = "document.remove_originals";
    /// How long one kind of document is kept; the detail is the kind, as its code.
    pub const RETENTION_SET: &str = "retention.set";
    /// A statement imported before documents arrived, now with its file kept; the detail is
    /// the file's name.
    pub const STATEMENT_KEEP: &str = "statement.keep";
    /// The detail of each is the security's code.
    pub const SECURITY_CREATE: &str = "security.create";
    pub const SECURITY_EDIT: &str = "security.edit";
    pub const SECURITY_DELETE: &str = "security.delete";
    /// A price typed; the detail is the commodity's code and the date.
    pub const PRICE_SET: &str = "price.set";
    /// Prices deleted; the detail is the commodity's code and date for one, or how many.
    pub const PRICE_DELETE: &str = "price.delete";
    /// Prices brought in from a file; the detail is the file's name.
    pub const PRICE_IMPORT: &str = "price.import";
    /// Prices and rates fetched from the internet; the detail is how many.
    pub const PRICE_FETCH: &str = "price.fetch";
    /// A trade entered or changed; the detail is its transaction's description.
    pub const TRADE_ENTER: &str = "trade.enter";
    pub const TRADE_EDIT: &str = "trade.edit";
    /// A transaction typed or brought in marked as a kind of trade; the detail is its
    /// description.
    pub const TRADE_MARK: &str = "trade.mark";
    /// How the book works out cost, and its tax rules; the detail is the method's code.
    pub const INVESTMENTS_SETTINGS: &str = "investments.settings";
    /// How one account works out cost, whether it is taxed, and what it is for; the detail
    /// is the account's path.
    pub const INVESTMENTS_ACCOUNT: &str = "investments.account";
    /// The business's details set; the detail is its name.
    pub const BUSINESS_EDIT: &str = "business.edit";
    /// The detail of each is the contact's name.
    pub const CONTACT_CREATE: &str = "contact.create";
    pub const CONTACT_EDIT: &str = "contact.edit";
    pub const CONTACT_DELETE: &str = "contact.delete";
    /// The detail of each is the terms' name.
    pub const TERMS_SAVE: &str = "terms.save";
    pub const TERMS_DELETE: &str = "terms.delete";
    /// The detail of each is the rate's or the code's own code.
    pub const TAX_RATE_SAVE: &str = "tax.rate_save";
    pub const TAX_RATE_DELETE: &str = "tax.rate_delete";
    pub const TAX_CODE_SAVE: &str = "tax.code_save";
    pub const TAX_CODE_DELETE: &str = "tax.code_delete";
    /// Tax codes and rates installed from a pack; the detail is the pack's name.
    pub const TAX_INSTALL_PACK: &str = "tax.install_pack";
    /// Tax rates brought in from a file; the detail is the file's name.
    pub const TAX_IMPORT_RATES: &str = "tax.import_rates";
    /// The detail is the series' name.
    pub const SERIES_SAVE: &str = "series.save";
    /// A draft document made or changed, or deleted; the detail is its contact's name.
    pub const INVOICE_SAVE: &str = "invoice.save";
    pub const INVOICE_DELETE: &str = "invoice.delete";
    /// The detail of each is the document's number and its contact's name.
    pub const INVOICE_ISSUE: &str = "invoice.issue";
    pub const INVOICE_CANCEL: &str = "invoice.cancel";
    pub const BILL_POST: &str = "bill.post";
    pub const BILL_REOPEN: &str = "bill.reopen";
    pub const INVOICE_MARK_SENT: &str = "invoice.mark_sent";
    /// An issued document's file saved, and a copy kept; the detail is the document's number
    /// and its contact's name.
    pub const INVOICE_SAVE_FILE: &str = "invoice.save_file";
    /// A book's own template used; the detail is its file's name.
    pub const TEMPLATE_SET: &str = "template.set";
    /// The template Grev comes with used again; the detail is what it sets, as its code.
    pub const TEMPLATE_BUILT_IN: &str = "template.built_in";
    /// The detail of each is the contact's name.
    pub const PAYMENT_RECORD: &str = "payment.record";
    pub const PAYMENT_EDIT: &str = "payment.edit";
    pub const ALLOCATION_SET: &str = "allocation.set";
    pub const ALLOCATION_RELEASE: &str = "allocation.release";
    /// The detail of each is the job's name.
    pub const JOB_SAVE: &str = "job.save";
    pub const JOB_DELETE: &str = "job.delete";
    /// The detail of each is the quote's number and its contact's name.
    pub const QUOTE_ISSUE: &str = "quote.issue";
    pub const QUOTE_ACCEPT: &str = "quote.accept";
    pub const QUOTE_DECLINE: &str = "quote.decline";
    /// A draft invoice made from an accepted quote; the detail is the quote's number and its
    /// contact's name.
    pub const QUOTE_CONVERT: &str = "quote.convert";
    /// An invoice made to repeat, or how it repeats changed; the detail is its contact's name.
    pub const INVOICE_REPEAT: &str = "invoice.repeat";
    /// A reminder of what is overdue sent, and its letter kept; the detail is the customer's
    /// name.
    pub const REMINDER_SEND: &str = "reminder.send";

    /// The actions that record something going out of the building. Undoing one asks first,
    /// since the number has been seen.
    pub(crate) const ASK_BEFORE_UNDO: &[&str] =
        &[INVOICE_MARK_SENT, INVOICE_SAVE_FILE, REMINDER_SEND];

    /// The actions never offered for undo, so that Undo cannot go back past them. Undoing
    /// the founding of a book would leave a database with no book in it; undoing what came
    /// before originals were removed for good could bring back a document whose file has
    /// gone.
    pub(crate) const NEVER_UNDONE: &[&str] = &[
        BOOK_CREATE,
        BOOK_IMPORT,
        DOCUMENT_REMOVE_ORIGINAL,
        DOCUMENT_REMOVE_ORIGINALS,
    ];
}

/// What a recorded change was about, as far as anything worked out from the ledger is
/// concerned.
pub(crate) enum Subject<'a> {
    /// A transaction and its splits, by the transaction's id.
    Transaction(&'a str),
    /// Something kept beside the ledger, such as a statement or a rule. It changes no
    /// transaction and no account.
    Aside,
    /// The book's shape: an account, a commodity, the book itself. Anything worked out
    /// from the ledger may now read differently.
    Structure,
}

impl Subject<'_> {
    pub(crate) fn of(subject: &str) -> Subject<'_> {
        const ASIDE: &[&str] = &[
            "statement:",
            "rule:",
            "layout:",
            "reconciliation:",
            "schedule:",
            "budget:",
            "document:",
            "retention:",
            "original:",
            "report:",
            "price:",
            "business",
            "party:",
            "terms:",
            "tax:",
            "series:",
            "invoice:",
            "template:",
        ];
        if let Some(id) = subject.strip_prefix("txn:") {
            Subject::Transaction(id)
        } else if ASIDE.iter().any(|prefix| subject.starts_with(prefix)) {
            Subject::Aside
        } else {
            Subject::Structure
        }
    }
}

/// What a new book starts with.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct NewBook {
    pub name: String,
    /// The ISO 4217 code of the currency the book is kept in, such as `USD`.
    pub currency: String,
    /// The accounts it begins with, by the id of one of [`crate::known_charts`], or none.
    pub chart: Option<String>,
}

impl From<&crate::api::NewBookRequest> for NewBook {
    fn from(request: &crate::api::NewBookRequest) -> Self {
        NewBook {
            name: request.name.clone(),
            currency: request.currency.clone(),
            chart: request.chart.clone(),
        }
    }
}

/// The currencies a new book can be kept in, in code order.
pub fn known_currencies() -> Vec<crate::api::CurrencyChoice> {
    grev_domain::commodity::KNOWN_CURRENCIES
        .iter()
        .map(|currency| crate::api::CurrencyChoice {
            code: currency.code.to_owned(),
            name: currency.name.to_owned(),
            scale: currency.places,
        })
        .collect()
}

/// A new book's details, checked before any file is created.
struct BookPlan {
    name: String,
    currency: &'static KnownCurrency,
    chart: Option<&'static chart::Chart>,
}

impl BookPlan {
    fn new(book: &NewBook) -> Result<Self, AppError> {
        let name = book.name.trim();
        if name.is_empty() {
            return Err(AppError::BookNameRequired);
        }
        let currency =
            known_currency(book.currency.trim()).ok_or_else(|| AppError::UnknownCurrency {
                code: book.currency.trim().to_owned(),
            })?;
        let chart = match book.chart.as_deref().map(str::trim) {
            None | Some("") => None,
            Some(id) => Some(chart::chart(id).ok_or_else(|| AppError::UnknownChart {
                chart: id.to_owned(),
            })?),
        };
        Ok(Self {
            name: name.to_owned(),
            currency,
            chart,
        })
    }
}

/// What a command produced: its result, the change set that recorded it, and the tables
/// it altered.
pub(crate) type Done = (CommandResult, Option<ChangeSetRecord>, Vec<String>);

/// What the Investments screen was worked out for: after which change, for which day, and with
/// holdings sold or not.
pub(crate) type InvestmentsKey = (i64, grev_domain::Date, bool);

/// An open book, and the one way to use it.
pub struct App {
    pub(crate) store: Store,
    pub(crate) identity: Identity,
    pub(crate) environment: Box<dyn Environment>,
    /// The register last asked for, kept until the book changes.
    pub(crate) register: RefCell<Option<RegisterCache>>,
    /// The inbox's lines and proposals, kept until the book changes.
    pub(crate) inbox: RefCell<Option<InboxCache>>,
    /// What the book's transactions have taught, caught up as the book changes.
    pub(crate) learner: RefCell<Option<LearnerCache>>,
    /// Where the cache of what documents say is kept, beside the book.
    pub(crate) cache_place: CachePlace,
    /// A connection to that cache, opened the first time it is needed.
    pub(crate) cache: RefCell<Option<Cache>>,
    /// The queue reading documents in the background, once reading has started.
    pub(crate) reading: Option<ReadingQueue>,
    /// Counts the readings made or forgotten here rather than in the background.
    pub(crate) read_here: Cell<u64>,
    /// The proposals for the documents waiting to be reviewed, kept until the book, a reading,
    /// or the reader's locale or day changes.
    pub(crate) review: RefCell<ReviewCache>,
    /// What makes reports into files, once whoever opened the book has handed one over.
    pub(crate) printer: Option<std::sync::Arc<dyn crate::print::PrintReports>>,
    /// The lots and sales as last worked out, kept until the book changes.
    pub(crate) lots: RefCell<Option<crate::invest::LotsCache>>,
    /// The holdings as last worked out, and the change they were worked out after.
    pub(crate) holdings: RefCell<Option<(i64, crate::api::HoldingsView)>>,
    /// The Investments screen as last worked out: after which change, for which day, and with
    /// holdings sold or not.
    pub(crate) investments: RefCell<Option<(InvestmentsKey, crate::api::InvestmentsView)>>,
    /// The rates last read for converting into a currency, and the change they were read after.
    pub(crate) rates: RefCell<Option<(i64, CommodityId, std::sync::Arc<crate::convert::Rates>)>>,
    /// The open items as last worked out, kept until the book changes.
    pub(crate) open_items: RefCell<Option<crate::business::OpenItemsCache>>,
    /// The lists of documents last asked for, the latest last, each kept until the book or the
    /// day changes: so each window of a list after the first is quick, and so is going back to
    /// Sales from Purchases.
    pub(crate) invoice_lists: RefCell<Vec<crate::business::InvoiceList>>,
}

impl App {
    pub(crate) fn assemble(
        store: Store,
        identity: Identity,
        environment: Box<dyn Environment>,
    ) -> Self {
        let cache_place = match store.originals() {
            Originals::Folder(documents) => {
                CachePlace::of_book(documents.parent().unwrap_or(documents))
            }
            Originals::Memory(_) => CachePlace::in_memory(),
        };
        Self {
            store,
            identity,
            environment,
            register: RefCell::new(None),
            inbox: RefCell::new(None),
            learner: RefCell::new(None),
            cache_place,
            cache: RefCell::new(None),
            reading: None,
            read_here: Cell::new(0),
            review: RefCell::new(ReviewCache::default()),
            printer: None,
            lots: RefCell::new(None),
            holdings: RefCell::new(None),
            investments: RefCell::new(None),
            rates: RefCell::new(None),
            open_items: RefCell::new(None),
            invoice_lists: RefCell::new(Vec::new()),
        }
    }

    /// Works with the cache of what documents say, opening it the first time.
    pub(crate) fn with_cache<T>(
        &self,
        work: impl FnOnce(&mut Cache) -> rusqlite::Result<T>,
    ) -> Result<T, AppError> {
        let mut cache = self.cache.borrow_mut();
        if cache.is_none() {
            *cache = Some(Cache::open(&self.cache_place).map_err(AppError::cache)?);
        }
        work(cache.as_mut().expect("opened just now")).map_err(AppError::cache)
    }

    /// Creates a book in `dir` and opens it.
    pub fn create(dir: &Path, book: &NewBook, identity: Identity) -> Result<Self, AppError> {
        Self::create_with(dir, book, identity, Box::new(SystemEnvironment))
    }

    pub fn create_with(
        dir: &Path,
        book: &NewBook,
        identity: Identity,
        environment: Box<dyn Environment>,
    ) -> Result<Self, AppError> {
        let plan = BookPlan::new(book)?;
        let mut app = Self::assemble(Store::create(dir)?, identity, environment);
        if let Err(error) = app.initialise(&plan) {
            drop(app);
            remove_half_made_book(dir);
            return Err(error);
        }
        Ok(app)
    }

    /// Opens the book in `dir`.
    pub fn open(dir: &Path, identity: Identity) -> Result<Self, AppError> {
        Self::open_with(dir, identity, Box::new(SystemEnvironment))
    }

    pub fn open_with(
        dir: &Path,
        identity: Identity,
        environment: Box<dyn Environment>,
    ) -> Result<Self, AppError> {
        let store = Store::open(dir, environment.now()).map_err(|error| match error {
            StoreError::NotABook { .. } if is_second_place(dir) => AppError::OnlyCopies {
                folder: dir.display().to_string(),
            },
            error => error.into(),
        })?;
        let app = Self::assemble(store, identity, environment);
        app.book()?;
        Ok(app)
    }

    /// Opens the book in `dir` a second time, beside whoever has it open, only to read it as it
    /// stands now.
    pub(crate) fn beside(dir: &Path, identity: Identity) -> Result<Self, AppError> {
        let store = Store::open_to_read(dir)?;
        Ok(Self::assemble(store, identity, Box::new(SystemEnvironment)))
    }

    /// Creates a book that lives only in memory. For tests and demonstrations.
    pub fn in_memory(
        book: &NewBook,
        identity: Identity,
        environment: Box<dyn Environment>,
    ) -> Result<Self, AppError> {
        let plan = BookPlan::new(book)?;
        let mut app = Self::assemble(Store::in_memory()?, identity, environment);
        app.initialise(&plan)?;
        Ok(app)
    }

    /// Changes the book.
    pub fn dispatch(&mut self, command: Command) -> Result<Outcome, AppError> {
        let (result, change_set, tables) = match command {
            Command::CreateAccount(request) => self.create_account(request)?,
            Command::EditAccount(request) => self.edit_account(request)?,
            Command::MoveAccount(request) => self.move_account(&request)?,
            Command::CloseAccount(request) => self.close_account(&request)?,
            Command::ReopenAccount(request) => self.reopen_account(&request)?,
            Command::DeleteAccount(request) => self.delete_account(&request)?,
            Command::PostTransaction(request) => self.post_transaction(request)?,
            Command::EditTransaction(request) => self.edit_transaction(request)?,
            Command::DeleteTransaction(request) => self.delete_transaction(request)?,
            Command::SetCleared(request) => self.set_cleared(request)?,
            Command::ImportStatement(request) => self.import_statement(request)?,
            Command::SaveCsvLayout(request) => self.save_csv_layout(request)?,
            Command::DeleteCsvLayout(request) => self.delete_csv_layout(&request)?,
            Command::ChooseForLine(request) => self.choose_for_line(request)?,
            Command::EnterLines(request) => self.enter_lines(&request)?,
            Command::MatchLine(request) => self.match_line(&request)?,
            Command::DismissLines(request) => self.dismiss_lines(&request)?,
            Command::RestoreLines(request) => self.restore_lines(&request)?,
            Command::CreateRule(request) => self.create_rule(request)?,
            Command::EditRule(request) => self.edit_rule(request)?,
            Command::MoveRule(request) => self.move_rule(&request)?,
            Command::DeleteRule(request) => self.delete_rule(&request)?,
            Command::FinishReconciliation(request) => self.finish_reconciliation(&request)?,
            Command::SaveReconciliation(request) => self.save_reconciliation(&request)?,
            Command::ReopenReconciliation(request) => self.reopen_reconciliation(&request)?,
            Command::CreateSchedule(request) => self.create_schedule(&request)?,
            Command::EditSchedule(request) => self.edit_schedule(&request)?,
            Command::DeleteSchedule(request) => self.delete_schedule(&request)?,
            Command::EnterScheduled(request) => self.enter_scheduled(&request)?,
            Command::SkipScheduled(request) => self.skip_scheduled(&request)?,
            Command::EnterDueSchedules(request) => self.enter_due_schedules(&request)?,
            Command::CreateBudget(request) => self.create_budget(&request)?,
            Command::EditBudget(request) => self.edit_budget(&request)?,
            Command::DeleteBudget(request) => self.delete_budget(&request)?,
            Command::SetBudgetAmounts(request) => self.set_budget_amounts(&request)?,
            Command::SetYearStart(request) => self.set_year_start(&request)?,
            Command::SaveReport(request) => self.save_report(&request)?,
            Command::EditReport(request) => self.edit_report(&request)?,
            Command::DeleteReport(request) => self.delete_report(&request)?,
            Command::AddDocuments(request) => self.add_documents(request)?,
            Command::EditDocument(request) => self.edit_document(request)?,
            Command::LinkDocument(request) => self.link_document(&request)?,
            Command::UnlinkDocument(request) => self.unlink_document(&request)?,
            Command::FileDocuments(request) => self.file_documents(&request)?,
            Command::ReturnDocuments(request) => self.return_documents(&request)?,
            Command::DeleteDocuments(request) => self.delete_documents(&request)?,
            Command::ReadAgain(request) => self.read_again(&request)?,
            Command::ConfirmDocument(request) => self.confirm_document(request)?,
            Command::LinkSureMatches(request) => self.link_sure_matches(&request)?,
            Command::SupersedeDocument(request) => self.supersede_document(&request)?,
            Command::SetRetention(request) => self.set_retention(&request)?,
            Command::RemoveOriginals(request) => self.remove_originals(&request)?,
            Command::CreateSecurity(request) => self.create_security(request)?,
            Command::EditSecurity(request) => self.edit_security(request)?,
            Command::DeleteSecurity(request) => self.delete_security(&request)?,
            Command::SetPrice(request) => self.set_price(&request)?,
            Command::DeletePrices(request) => self.delete_prices(&request)?,
            Command::ImportPrices(request) => self.import_prices(&request)?,
            Command::AddFetchedPrices(request) => self.add_fetched_prices(&request)?,
            Command::EnterTrade(request) => self.enter_trade(*request)?,
            Command::EditTrade(request) => self.edit_trade(*request)?,
            Command::MarkTrade(request) => self.mark_trade(request)?,
            Command::SetInvestmentSettings(request) => self.set_investment_settings(request)?,
            Command::SetAccountInvesting(request) => self.set_account_investing(request)?,
            Command::SetBusinessDetails(request) => self.set_business_details(request)?,
            Command::CreateContact(request) => self.create_contact(request)?,
            Command::EditContact(request) => self.edit_contact(request)?,
            Command::DeleteContact(request) => self.delete_contact(&request)?,
            Command::SaveTerms(request) => self.save_terms(request)?,
            Command::DeleteTerms(request) => self.delete_terms(&request)?,
            Command::SaveTaxRate(request) => self.save_tax_rate(request)?,
            Command::DeleteTaxRate(request) => self.delete_tax_rate(&request)?,
            Command::SaveTaxCode(request) => self.save_tax_code(request)?,
            Command::DeleteTaxCode(request) => self.delete_tax_code(&request)?,
            Command::InstallTaxPack(request) => self.install_tax_pack(request)?,
            Command::ImportTaxRates(request) => self.import_tax_rates(&request)?,
            Command::SaveSeries(request) => self.save_series(request)?,
            Command::SaveInvoice(request) => self.save_invoice(*request)?,
            Command::DeleteInvoice(request) => self.delete_invoice(&request)?,
            Command::IssueInvoice(request) => self.issue_invoice(request)?,
            Command::CancelInvoice(request) => self.cancel_invoice(request)?,
            Command::PostBill(request) => self.post_bill(request)?,
            Command::ReopenBill(request) => self.reopen_bill(&request)?,
            Command::MarkSent(request) => self.mark_sent(&request)?,
            Command::SaveInvoiceFile(request) => self.save_invoice_file(&request)?,
            Command::SetTemplate(request) => self.set_template(&request)?,
            Command::RecordPayment(request) => self.record_payment(*request)?,
            Command::EditPayment(request) => self.edit_payment(*request)?,
            Command::Allocate(request) => self.allocate(request)?,
            Command::Unallocate(request) => self.unallocate(&request)?,
            Command::SaveJob(request) => self.save_job(request)?,
            Command::DeleteJob(request) => self.delete_job(&request)?,
            Command::IssueQuote(request) => self.issue_quote(&request)?,
            Command::AcceptQuote(request) => self.answer_quote(&request, true)?,
            Command::DeclineQuote(request) => self.answer_quote(&request, false)?,
            Command::QuoteToInvoice(request) => self.quote_to_invoice(&request)?,
            Command::RepeatInvoice(request) => self.repeat_invoice(&request)?,
            Command::SendReminder(request) => self.send_reminder(&request)?,
            Command::Undo => self.undo()?,
            Command::UndoConfirmed => self.undo_confirmed()?,
            Command::Redo => self.redo()?,
        };
        Ok(Outcome {
            result,
            change_set: change_set.as_ref().map(ChangeSetView::from),
            touched: tables,
            undo: self.undo_state()?,
        })
    }

    /// Reads the book. The answer is always of the kind the query asked for.
    ///
    /// Callers written in Rust can use the typed methods instead and skip the matching:
    /// [`App::book_view`], [`App::accounts_view`], [`App::register_view`] and the rest.
    pub fn query(&self, query: Query) -> Result<Answer, AppError> {
        Ok(match query {
            Query::Book => Answer::Book(self.book_view()?),
            Query::Accounts => Answer::Accounts(self.accounts_view()?),
            Query::AccountUses(request) => {
                Answer::AccountUses(Box::new(self.account_uses_view(&request)?))
            }
            Query::DayRate(request) => Answer::DayRate(self.day_rate_view(&request)?),
            Query::History(request) => Answer::History(self.history_view(request.limit)?),
            Query::Verify => Answer::Verify(self.verify_view()?),
            Query::Register(request) => Answer::Register(self.register_view(&request)?),
            Query::Transaction(request) => Answer::Transaction(self.transaction_view(&request.id)?),
            Query::Suggest(request) => Answer::Suggest(self.suggest(&request)?),
            Query::TransactionHistory(request) => {
                Answer::TransactionHistory(self.transaction_history_view(&request.id)?)
            }
            Query::PreviewStatement(request) => {
                Answer::PreviewStatement(self.preview_statement(&request)?)
            }
            Query::Statements => Answer::Statements(self.statements_view()?),
            Query::Inbox(request) => Answer::Inbox(self.inbox_view(&request)?),
            Query::InboxLine(request) => Answer::InboxLine(self.inbox_line_view(&request.id)?),
            Query::Rules => Answer::Rules(self.rules_view()?),
            Query::TestRule(request) => Answer::TestRule(self.test_rule(&request)?),
            Query::Reconcile(request) => Answer::Reconcile(self.reconcile_view(&request)?),
            Query::Schedules(request) => Answer::Schedules(self.schedules_view(&request)?),
            Query::ScheduleDates(request) => Answer::ScheduleDates(self.schedule_dates(&request)?),
            Query::Budgets => Answer::Budgets(self.budgets_view()?),
            Query::Budget(request) => Answer::Budget(Box::new(self.budget_view(&request)?)),
            Query::Reports => Answer::Reports(self.reports_view()?),
            Query::Report(request) => Answer::Report(Box::new(self.statement_view(&request)?)),
            Query::ReportFile(request) => Answer::ReportFile(self.report_file_view(&request)?),
            Query::Overview(request) => Answer::Overview(Box::new(self.overview_view(&request)?)),
            Query::Explore(request) => Answer::Explore(Box::new(self.explore_view(&request)?)),
            Query::SavedReport(request) => {
                Answer::SavedReport(Box::new(self.saved_report_view(&request)?))
            }
            Query::ReconciliationReport(request) => {
                Answer::ReconciliationReport(Box::new(self.reconciliation_report(&request)?))
            }
            Query::Documents(request) => Answer::Documents(self.documents_view(&request)?),
            Query::Document(request) => {
                Answer::Document(Box::new(self.document_view(&request.id)?))
            }
            Query::DocumentOriginal(request) => {
                Answer::DocumentOriginal(self.document_original(&request.id)?)
            }
            Query::DocumentHistory(request) => {
                Answer::DocumentHistory(self.document_history_view(&request.id)?)
            }
            Query::DocumentPage(request) => {
                Answer::DocumentPage(self.document_page(&request.id, request.page)?)
            }
            Query::DocumentThumbnail(request) => {
                Answer::DocumentThumbnail(self.document_thumbnail(&request.id)?)
            }
            Query::DocumentReview(request) => {
                Answer::DocumentReview(Box::new(self.document_review(&request)?))
            }
            Query::Keeping => Answer::Keeping(self.keeping_view()?),
            Query::DocumentSpace => Answer::DocumentSpace(self.document_space_view()?),
            Query::LooseOriginals => Answer::LooseOriginals(self.loose_originals_view()?),
            Query::Securities => Answer::Securities(self.securities_view()?),
            Query::PriceList => Answer::PriceList(self.price_list_view()?),
            Query::PriceFetchPlan(request) => {
                Answer::PriceFetchPlan(self.price_fetch_plan(&request)?)
            }
            Query::PriceHistory(request) => {
                Answer::PriceHistory(self.price_history_view(&request)?)
            }
            Query::PreviewPrices(request) => {
                Answer::PreviewPrices(Box::new(self.preview_prices(&request)?))
            }
            Query::TradePreview(request) => {
                Answer::TradePreview(Box::new(self.trade_preview(&request)?))
            }
            Query::TradeDraft(request) => Answer::TradeDraft(Box::new(self.trade_draft(&request)?)),
            Query::Holdings => Answer::Holdings(self.holdings_view()?),
            Query::Lots(request) => Answer::Lots(self.lots_view(&request)?),
            Query::InvestmentSettings => {
                Answer::InvestmentSettings(self.investment_settings_view()?)
            }
            Query::Investments(request) => {
                Answer::Investments(Box::new(self.investments_view(&request)?))
            }
            Query::SecurityPage(request) => {
                Answer::SecurityPage(Box::new(self.security_page_view(&request)?))
            }
            Query::Performance(request) => Answer::Performance(self.performance_view(&request)?),
            Query::InvestmentReport(request) => {
                Answer::InvestmentReport(Box::new(self.investment_report_view(&request)?))
            }
            Query::Business => Answer::Business(Box::new(self.business_view()?)),
            Query::Contacts(request) => Answer::Contacts(self.contacts_view(&request)?),
            Query::Contact(request) => Answer::Contact(Box::new(self.contact_view(&request.id)?)),
            Query::Terms => Answer::Terms(self.terms_view()?),
            Query::TaxCodes(request) => Answer::TaxCodes(self.tax_codes_view(&request)?),
            Query::TaxPacks => Answer::TaxPacks(self.tax_packs_view()?),
            Query::PreviewTaxRates(request) => {
                Answer::PreviewTaxRates(Box::new(self.preview_tax_rates(&request)?))
            }
            Query::Series => Answer::Series(self.series_view()?),
            Query::Invoices(request) => Answer::Invoices(self.invoices_view(&request)?),
            Query::Invoice(request) => Answer::Invoice(Box::new(self.invoice_view(&request)?)),
            Query::InvoicePreview(request) => {
                Answer::InvoicePreview(Box::new(self.invoice_preview(&request)?))
            }
            Query::InvoiceFile(request) => Answer::InvoiceFile(self.invoice_file(&request)?),
            Query::Template(request) => Answer::Template(Box::new(self.template_view(&request)?)),
            Query::OpenItems(request) => Answer::OpenItems(self.open_items_view(&request)?),
            Query::PaymentDraft(request) => {
                Answer::PaymentDraft(Box::new(self.payment_draft(&request)?))
            }
            Query::Ageing(request) => Answer::Ageing(self.ageing_view(&request)?),
            Query::ContactPage(request) => {
                Answer::ContactPage(Box::new(self.contact_page_view(&request)?))
            }
            Query::Payments(request) => Answer::Payments(self.payments_view(&request)?),
            Query::Jobs(request) => Answer::Jobs(self.jobs_view(&request)?),
            Query::Job(request) => Answer::Job(Box::new(self.job_view(&request)?)),
            Query::CostsToCharge(request) => Answer::CostsToCharge(self.costs_view(&request)?),
            Query::BusinessReport(request) => {
                Answer::BusinessReport(Box::new(self.business_report_view(&request)?))
            }
            Query::Reminders(request) => Answer::Reminders(self.reminders_view(&request)?),
            Query::StatementLetter(request) => {
                Answer::StatementLetter(self.statement_letter(&request)?)
            }
            Query::ReminderLetter(request) => {
                Answer::ReminderLetter(self.reminder_letter(&request)?)
            }
        })
    }

    /// The book's id, without counting what it holds.
    pub fn book_id(&self) -> Result<String, AppError> {
        Ok(self.book()?.id.to_string())
    }

    pub(crate) fn book_name(&self) -> Result<String, AppError> {
        Ok(self.book()?.name)
    }

    /// The book's name, currency and size.
    pub fn book_view(&self) -> Result<BookView, AppError> {
        let book = self.book()?;
        let due = self.due_counts()?;
        let index = AccountIndex::load(self.store.read())?;
        Ok(BookView {
            id: book.id.to_string(),
            name: book.name,
            base_currency: CommodityView::from(index.commodity(book.base_currency)?),
            path: self.store.dir().map(|dir| dir.display().to_string()),
            schema_version: SCHEMA_VERSION.unsigned_abs(),
            account_count: count(index.len() as i64),
            transaction_count: count(self.store.read().transaction_count()?),
            created_at: book.created_at.to_string(),
            undo: self.undo_state()?,
            waiting_lines: count(self.store.read().waiting_lines(None)?),
            due_schedules: due.ask,
            due_automatic: due.automatic,
            documents_to_review: count(self.store.read().document_counts()?.waiting),
        })
    }

    /// The chart of accounts with balances, subtotals and headline figures. Accounts in other
    /// commodities are converted into the book's currency at today's prices and rates, for the
    /// headline figures and for what each account and those below it are worth.
    pub fn accounts_view(&self) -> Result<AccountsView, AppError> {
        use grev_domain::AccountKind::{Asset, Liability};

        let book = self.book()?;
        let index = AccountIndex::load(self.store.read())?;
        let base = index.commodity(book.base_currency)?.clone();
        let mut view = index.view(&base)?;
        let order = index.in_order();
        if order
            .iter()
            .all(|(row, _)| row.account.commodity == base.id || row.balance.minor() == 0)
        {
            return Ok(view);
        }
        let today = self.today(&crate::api::ScheduleDay { today: None })?;
        let read = self.store.read();
        let rates = self.rates(&index, &base)?;
        // Each account's own balance in the book's currency, debits positive; `None` where it
        // has no price or rate.
        let mut worth: HashMap<AccountId, Option<i128>> = HashMap::new();
        let mut foreign: HashSet<AccountId> = HashSet::new();
        for (row, _) in &order {
            let balance = row.balance.minor();
            let commodity = index.commodity(row.account.commodity)?;
            let value = if commodity.id == base.id || balance == 0 {
                Some(balance)
            } else if commodity.kind == CommodityKind::Currency {
                rates.convert(balance, commodity.id, today)
            } else {
                rates
                    .value_of_security(&read, commodity, balance, today)?
                    .map(|valued| valued.value)
            };
            if commodity.id != base.id && balance != 0 {
                foreign.insert(row.account.id);
            }
            worth.insert(row.account.id, value.map(i128::from));
        }
        // With the accounts below, those that convert: walking the order backwards reaches
        // children first.
        let mut with_below: HashMap<AccountId, i128> = worth
            .iter()
            .map(|(account, value)| (*account, value.unwrap_or(0)))
            .collect();
        let mut converts: HashSet<AccountId> = foreign.clone();
        for (row, _) in order.iter().rev() {
            let Some(parent) = row.account.parent else {
                continue;
            };
            let child = with_below.get(&row.account.id).copied().unwrap_or(0);
            *with_below.entry(parent).or_insert(0) += child;
            if converts.contains(&row.account.id) {
                converts.insert(parent);
            }
        }
        let (mut assets, mut liabilities, mut left_out) = (0_i128, 0_i128, 0_u32);
        for (row, _) in &order {
            match (
                row.account.kind,
                worth.get(&row.account.id).copied().flatten(),
            ) {
                (Asset, Some(value)) => assets += value,
                (Liability, Some(value)) => liabilities -= value,
                (Asset | Liability, None) => left_out += 1,
                _ => {}
            }
        }
        let text = |raw: i128| -> Result<String, AppError> {
            i64::try_from(raw)
                .map(|minor| Amount::from_minor(minor).to_decimal(base.scale))
                .map_err(|_| grev_domain::AmountError::Overflow.into())
        };
        for (shown, (row, _)) in view.accounts.iter_mut().zip(&order) {
            if !converts.contains(&row.account.id) {
                continue;
            }
            // An account that does not convert itself shows nothing.
            if worth.get(&row.account.id).copied().flatten().is_none() {
                continue;
            }
            let sign = i128::from(row.account.kind.natural_sign());
            shown.worth = with_below
                .get(&row.account.id)
                .map(|value| text(value * sign))
                .transpose()?;
        }
        view.totals.assets = text(assets)?;
        view.totals.liabilities = text(liabilities)?;
        view.totals.net_worth = text(assets - liabilities)?;
        view.totals.accounts_left_out = left_out;
        Ok(view)
    }

    /// The most recent change sets, newest first.
    pub fn history_view(&self, limit: u32) -> Result<HistoryView, AppError> {
        let entries = self
            .store
            .read()
            .history(i64::from(limit))?
            .iter()
            .map(|entry| HistoryEntryView {
                change_set: ChangeSetView::from(&entry.set),
                actor: entry.set.actor.clone(),
                changes: count(entry.changes),
                reverted: entry.reverted,
            })
            .collect();
        Ok(HistoryView {
            entries,
            undo: self.undo_state()?,
        })
    }

    /// A fingerprint of the book's contents, without its history: two copies hold the same
    /// data exactly when their digests match.
    pub fn content_digest(&self) -> Result<String, AppError> {
        Ok(self.store.content_digest()?)
    }

    /// Checks the whole book for damage, and that every account's lots add up to the shares
    /// it holds.
    pub fn verify_view(&self) -> Result<VerifyView, AppError> {
        let mut problems = self.problem_views(&self.store.verify()?);
        // Lots are worked out from a sound book only.
        if problems.is_empty() {
            problems.extend(self.lots_out_of_step()?);
        }
        Ok(VerifyView {
            healthy: problems.is_empty(),
            problems,
        })
    }

    /// Reads every document's original whole and checks that it still has its hash. Slower
    /// than [`App::verify_view`], which checks only that each is there at its size.
    pub fn verify_originals_view(&self) -> Result<VerifyView, AppError> {
        let problems = self.problem_views(&self.store.verify_originals_fully()?);
        Ok(VerifyView {
            healthy: problems.is_empty(),
            problems,
        })
    }

    fn problem_views(&self, problems: &[Problem]) -> Vec<ProblemView> {
        problems
            .iter()
            .map(|problem| ProblemView {
                code: problem.code().to_owned(),
                message: problem.to_string(),
                details: self.store.particulars(problem),
            })
            .collect()
    }

    /// The copy made of the book as it was, where opening it brought it up to this version.
    pub fn before_upgrade(&self) -> Option<&KeptCopy> {
        self.store.before_upgrade()
    }

    /// Where the book is, and how much room it takes. None for a book held in memory.
    pub fn place_view(&self) -> Result<Option<BookPlaceView>, AppError> {
        let Some(dir) = self.store.dir() else {
            return Ok(None);
        };
        // The latest changes are in a log beside the file until SQLite folds them in.
        let bytes = ["", "-wal"]
            .iter()
            .filter_map(|end| fs::metadata(dir.join(format!("{}{end}", Store::DATABASE_FILE))).ok())
            .map(|metadata| metadata.len())
            .sum();
        let documents = self.store.originals().list()?;
        Ok(Some(BookPlaceView {
            folder: dir.display().to_string(),
            kilobytes: kilobytes(bytes),
            documents: u32::try_from(documents.len()).unwrap_or(u32::MAX),
            documents_kilobytes: kilobytes(documents.iter().map(|file| file.size).sum()),
        }))
    }

    /// The documents whose files are not there. After a book is taken back to a copy, those that
    /// were removed for good since are among them.
    pub fn missing_documents(&self) -> Result<Vec<MissingDocument>, AppError> {
        let originals = self.store.originals();
        let mut missing = Vec::new();
        for row in self.store.read().documents()? {
            if originals.check(&row.hash, &row.media_type, row.size)? == Found::Missing {
                missing.push(MissingDocument {
                    title: row.title,
                    file_name: row.file_name,
                });
            }
        }
        Ok(missing)
    }

    fn initialise(&mut self, plan: &BookPlan) -> Result<(), AppError> {
        let currency = Commodity::new(
            CommodityId::from_uuid(self.environment.new_uuid()),
            CommodityKind::Currency,
            plan.currency.code,
            plan.currency.name,
            plan.currency.scale(),
        )?;
        let accounts = plan.chart.map_or_else(Vec::new, |chart| {
            chart.starting(currency.id, || {
                AccountId::from_uuid(self.environment.new_uuid())
            })
        });
        let book_id = BookId::from_uuid(self.environment.new_uuid());

        let new = self.change(commands::BOOK_CREATE, &plan.name);
        let created_at = new.stamp.at;
        self.store.write(&new, |writer| {
            writer.insert_commodity(&currency)?;
            writer.insert_book(book_id, &plan.name, currency.id, created_at)?;
            for starting in &accounts {
                writer.insert_account(&starting.account, starting.position)?;
                if let Some(role) = starting.role {
                    writer.set_account_role(starting.account.id, role)?;
                }
            }
            Ok::<_, StoreError>(())
        })?;
        Ok(())
    }

    // -----------------------------------------------------------------------------------
    // Shared by the commands and queries
    // -----------------------------------------------------------------------------------

    pub(crate) fn book(&self) -> Result<BookRow, AppError> {
        self.store.read().book()?.ok_or(AppError::MissingBook)
    }

    /// The change set Undo would reverse. The founding of the book, and the removal of
    /// originals, are never offered.
    pub(crate) fn undoable(&self) -> Result<Option<ChangeSetRecord>, AppError> {
        let target = self.store.read().undo_target()?;
        Ok(target.filter(|set| !commands::NEVER_UNDONE.contains(&set.command.as_str())))
    }

    pub(crate) fn undo_state(&self) -> Result<UndoState, AppError> {
        Ok(UndoState {
            undo: self.undoable()?.as_ref().map(Reversible::from),
            redo: self
                .store
                .read()
                .redo_target()?
                .as_ref()
                .map(Reversible::from),
        })
    }

    /// Finds a commodity in this book by its code. Where a currency and something else
    /// share a code, the currency is meant.
    pub(crate) fn find_commodity(&self, code: &str) -> Result<Option<Commodity>, AppError> {
        let mut matches = self.store.read().commodities_by_code(code)?;
        if matches.len() > 1 {
            matches.retain(|commodity| commodity.kind == CommodityKind::Currency);
            if matches.len() != 1 {
                return Err(AppError::CommodityAmbiguous {
                    code: code.to_owned(),
                });
            }
        }
        Ok(matches.pop())
    }

    pub(crate) fn stamp(&self) -> Stamp {
        Stamp {
            id: ChangeSetId::from_uuid(self.environment.new_uuid()),
            at: self.environment.now(),
            actor: self.identity.actor.clone(),
            device_id: self.identity.device_id.clone(),
        }
    }

    pub(crate) fn change(&self, command: &str, detail: &str) -> NewChangeSet {
        NewChangeSet {
            stamp: self.stamp(),
            command: command.to_owned(),
            detail: detail.to_owned(),
        }
    }
}

/// Removes the database files of a book whose creation failed part way, so that no
/// database without a book is left behind.
pub(crate) fn remove_half_made_book(dir: &Path) {
    for suffix in ["", "-wal", "-shm"] {
        let _ = fs::remove_file(dir.join(format!("{}{suffix}", Store::DATABASE_FILE)));
    }
}

/// Counts cross to the interface as 32-bit numbers, which JavaScript holds exactly.
fn count(value: i64) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}
