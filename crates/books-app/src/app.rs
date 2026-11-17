//! Running commands and answering queries.

use std::fs;
use std::path::Path;

use books_domain::commodity::{KnownCurrency, known_currency};
use books_domain::{
    Account, AccountId, Amount, BookId, ChangeSetId, Commodity, CommodityId, CommodityKind, Date,
    ReconcileState, Split, SplitId, Transaction, TransactionError, TransactionId,
};
use books_store::{
    BookRow, ChangeSetRecord, NewChangeSet, SCHEMA_VERSION, Stamp, Store, StoreError, Touched,
};

use crate::accounts::AccountIndex;
use crate::api::{
    AccountsView, Answer, BookView, ChangeSetView, Command, CommandResult, CommodityView,
    CreateAccount, Created, HistoryEntryView, HistoryView, Outcome, PostTransaction, ProblemView,
    Query, Reversible, UndoState, VerifyView,
};
use crate::chart;
use crate::environment::{Environment, Identity, SystemEnvironment};
use crate::error::AppError;

/// The stable codes recorded against each change set. The interface turns them into
/// words; they are never shown as they are.
pub mod commands {
    pub const BOOK_CREATE: &str = "book.create";
    pub const ACCOUNT_CREATE: &str = "account.create";
    pub const TRANSACTION_POST: &str = "transaction.post";
}

/// What a new book starts with.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct NewBook {
    pub name: String,
    /// The ISO 4217 code of the currency the book is kept in, such as `USD`.
    pub currency: String,
    /// Whether to begin with a small household chart of accounts, or with none.
    pub starter_accounts: bool,
}

impl From<&crate::api::NewBookRequest> for NewBook {
    fn from(request: &crate::api::NewBookRequest) -> Self {
        NewBook {
            name: request.name.clone(),
            currency: request.currency.clone(),
            starter_accounts: request.starter_accounts,
        }
    }
}

/// The currencies a new book can be kept in, in code order.
pub fn known_currencies() -> Vec<crate::api::CurrencyChoice> {
    books_domain::commodity::KNOWN_CURRENCIES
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
    starter_accounts: bool,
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
        Ok(Self {
            name: name.to_owned(),
            currency,
            starter_accounts: book.starter_accounts,
        })
    }
}

/// What a command produced: its result, the change set that recorded it, and the rows
/// it altered.
type Done = (CommandResult, Option<ChangeSetRecord>, Vec<Touched>);

/// An open book, and the one way to use it.
pub struct App {
    store: Store,
    identity: Identity,
    environment: Box<dyn Environment>,
}

impl App {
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
        let mut app = Self {
            store: Store::create(dir)?,
            identity,
            environment,
        };
        if let Err(error) = app.initialise(&plan) {
            // Do not leave behind a database with no book in it.
            drop(app);
            for suffix in ["", "-wal", "-shm"] {
                let _ = fs::remove_file(dir.join(format!("{}{suffix}", Store::DATABASE_FILE)));
            }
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
        let app = Self {
            store: Store::open(dir)?,
            identity,
            environment,
        };
        app.book()?;
        Ok(app)
    }

    /// Creates a book that lives only in memory. For tests and demonstrations.
    pub fn in_memory(
        book: &NewBook,
        identity: Identity,
        environment: Box<dyn Environment>,
    ) -> Result<Self, AppError> {
        let plan = BookPlan::new(book)?;
        let mut app = Self {
            store: Store::in_memory()?,
            identity,
            environment,
        };
        app.initialise(&plan)?;
        Ok(app)
    }

    /// Changes the book.
    pub fn dispatch(&mut self, command: Command) -> Result<Outcome, AppError> {
        let (result, change_set, touched) = match command {
            Command::CreateAccount(request) => self.create_account(request)?,
            Command::PostTransaction(request) => self.post_transaction(request)?,
            Command::Undo => self.undo()?,
            Command::Redo => self.redo()?,
        };

        let mut tables: Vec<String> = Vec::new();
        for row in touched {
            if !tables.contains(&row.table) {
                tables.push(row.table);
            }
        }
        Ok(Outcome {
            result,
            change_set: change_set.as_ref().map(ChangeSetView::from),
            touched: tables,
            undo: self.undo_state()?,
        })
    }

    /// Reads the book. The answer is always of the kind the query asked for.
    ///
    /// Callers written in Rust can use the typed methods below instead and skip the
    /// matching: [`App::book_view`], [`App::accounts_view`] and the rest.
    pub fn query(&self, query: Query) -> Result<Answer, AppError> {
        Ok(match query {
            Query::Book => Answer::Book(self.book_view()?),
            Query::Accounts => Answer::Accounts(self.accounts_view()?),
            Query::History(request) => Answer::History(self.history_view(request.limit)?),
            Query::Verify => Answer::Verify(self.verify_view()?),
        })
    }

    /// The book's name, currency and size.
    pub fn book_view(&self) -> Result<BookView, AppError> {
        let book = self.book()?;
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
        })
    }

    /// The chart of accounts with balances, subtotals and headline figures.
    pub fn accounts_view(&self) -> Result<AccountsView, AppError> {
        let book = self.book()?;
        let index = AccountIndex::load(self.store.read())?;
        index.view(index.commodity(book.base_currency)?)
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

    /// Checks the whole book for damage.
    pub fn verify_view(&self) -> Result<VerifyView, AppError> {
        let problems: Vec<ProblemView> = self
            .store
            .verify()?
            .iter()
            .map(|problem| ProblemView {
                code: problem.code().to_owned(),
                message: problem.to_string(),
            })
            .collect();
        Ok(VerifyView {
            healthy: problems.is_empty(),
            problems,
        })
    }

    // -----------------------------------------------------------------------------------
    // Commands
    // -----------------------------------------------------------------------------------

    fn initialise(&mut self, plan: &BookPlan) -> Result<(), AppError> {
        let currency = Commodity::new(
            CommodityId::from_uuid(self.environment.new_uuid()),
            CommodityKind::Currency,
            plan.currency.code,
            plan.currency.name,
            plan.currency.scale(),
        )?;
        let accounts = if plan.starter_accounts {
            chart::starter_accounts(currency.id, || {
                AccountId::from_uuid(self.environment.new_uuid())
            })
        } else {
            Vec::new()
        };
        let book_id = BookId::from_uuid(self.environment.new_uuid());

        let new = self.change(commands::BOOK_CREATE, &plan.name);
        let created_at = new.stamp.at;
        self.store.write(&new, |writer| {
            writer.insert_commodity(&currency)?;
            writer.insert_book(book_id, &plan.name, currency.id, created_at)?;
            for (account, position) in &accounts {
                writer.insert_account(account, *position)?;
            }
            Ok::<_, StoreError>(())
        })?;
        Ok(())
    }

    fn create_account(&mut self, request: CreateAccount) -> Result<Done, AppError> {
        Account::validate_name(&request.name)?;
        let book = self.book()?;
        let index = AccountIndex::load(self.store.read())?;

        let parent = request
            .parent
            .as_deref()
            .map(|reference| index.resolve(reference))
            .transpose()?;
        let parent_id = parent.map(|row| row.account.id);
        let kind = match (request.kind, parent) {
            (Some(kind), _) => kind.into(),
            (None, Some(parent)) => parent.account.kind,
            (None, None) => return Err(AppError::AccountKindRequired),
        };
        if let Some(parent) = parent {
            Account::validate_nesting(kind, parent.account.kind)?;
        }
        if index.has_child_named(parent_id, &request.name) {
            return Err(AppError::AccountNameTaken { name: request.name });
        }

        // An account may be opened in a currency the book has not used before. The
        // currency is then added in the same change set, so one undo removes both.
        let mut new_commodity = None;
        let commodity = match request.commodity.as_deref().map(str::trim) {
            None | Some("") => parent.map_or(book.base_currency, |row| row.account.commodity),
            Some(code) => match self.find_commodity(code)? {
                Some(existing) => existing.id,
                None => {
                    let known =
                        known_currency(code).ok_or_else(|| AppError::CommodityNotFound {
                            code: code.to_owned(),
                        })?;
                    let currency = Commodity::new(
                        CommodityId::from_uuid(self.environment.new_uuid()),
                        CommodityKind::Currency,
                        known.code,
                        known.name,
                        known.scale(),
                    )?;
                    let id = currency.id;
                    new_commodity = Some(currency);
                    id
                }
            },
        };

        let account = Account {
            id: AccountId::from_uuid(self.environment.new_uuid()),
            parent: parent_id,
            name: request.name,
            code: request
                .code
                .map(|code| code.trim().to_owned())
                .filter(|code| !code.is_empty()),
            kind,
            commodity,
            placeholder: request.placeholder,
            hidden: false,
        };

        let new = self.change(
            commands::ACCOUNT_CREATE,
            &index.path_under(parent_id, &account.name),
        );
        let committed = self.store.write(&new, |writer| {
            if let Some(currency) = &new_commodity {
                writer.insert_commodity(currency)?;
            }
            let position = writer.read().next_account_position(account.parent)?;
            writer.insert_account(&account, position)
        })?;

        let created = Created {
            id: account.id.to_string(),
        };
        Ok((
            CommandResult::AccountCreated(created),
            committed.change_set,
            committed.touched,
        ))
    }

    fn post_transaction(&mut self, request: PostTransaction) -> Result<Done, AppError> {
        let post_date: Date = request
            .date
            .trim()
            .parse()
            .map_err(|_| AppError::InvalidDate {
                text: request.date.clone(),
            })?;
        let book = self.book()?;
        let index = AccountIndex::load(self.store.read())?;

        let currency = match request.currency.as_deref().map(str::trim) {
            None | Some("") => index.commodity(book.base_currency)?.clone(),
            Some(code) => {
                self.find_commodity(code)?
                    .ok_or_else(|| AppError::CommodityNotFound {
                        code: code.to_owned(),
                    })?
            }
        };

        let mut splits = Vec::with_capacity(request.splits.len());
        for (position, split) in request.splits.iter().enumerate() {
            let row = index.resolve(&split.account)?;
            let commodity = index.commodity(row.account.commodity)?;
            let quantity = Amount::parse_decimal(split.quantity.trim(), commodity.scale)?;
            let value = match split.value.as_deref() {
                Some(text) => Amount::parse_decimal(text.trim(), currency.scale)?,
                None if commodity.id == currency.id => quantity,
                None => {
                    return Err(AppError::ValueRequired {
                        number: position + 1,
                    });
                }
            };
            splits.push(Split {
                id: SplitId::from_uuid(self.environment.new_uuid()),
                account: row.account.id,
                value,
                quantity,
                memo: split.memo.clone().unwrap_or_default(),
                reconcile: ReconcileState::Unreconciled,
            });
        }

        let transaction = Transaction {
            id: TransactionId::from_uuid(self.environment.new_uuid()),
            post_date,
            currency: currency.id,
            description: request.description.trim().to_owned(),
            number: request
                .number
                .map(|number| number.trim().to_owned())
                .filter(|number| !number.is_empty()),
            splits,
        };
        // The domain's rules give a precise reason when something is wrong. The store
        // checks the same rules again as the write commits.
        transaction
            .validate(&|account| index.facts(account))
            .map_err(|error| match error {
                // Said in the currency's own units, which the domain does not know.
                TransactionError::Unbalanced { imbalance } => AppError::Unbalanced {
                    side: if imbalance.is_negative() {
                        "credits exceed debits"
                    } else {
                        "debits exceed credits"
                    },
                    difference: Amount::from_minor(imbalance.minor().saturating_abs())
                        .to_decimal(currency.scale),
                    currency: currency.code.clone(),
                },
                other => other.into(),
            })?;

        let new = self.change(commands::TRANSACTION_POST, &transaction.description);
        let entered_at = new.stamp.at;
        let committed = self.store.write(&new, |writer| {
            writer.insert_transaction(&transaction, entered_at)
        })?;

        let created = Created {
            id: transaction.id.to_string(),
        };
        Ok((
            CommandResult::TransactionPosted(created),
            committed.change_set,
            committed.touched,
        ))
    }

    fn undo(&mut self) -> Result<Done, AppError> {
        if self.undoable()?.is_none() {
            return Ok((CommandResult::NothingToUndo, None, Vec::new()));
        }
        let stamp = self.stamp();
        Ok(match self.store.undo(&stamp)? {
            Some(reverted) => (
                CommandResult::Undone(Reversible::from(&reverted.target)),
                Some(reverted.change_set),
                reverted.touched,
            ),
            None => (CommandResult::NothingToUndo, None, Vec::new()),
        })
    }

    fn redo(&mut self) -> Result<Done, AppError> {
        let stamp = self.stamp();
        Ok(match self.store.redo(&stamp)? {
            Some(reverted) => (
                CommandResult::Redone(Reversible::from(&reverted.target)),
                Some(reverted.change_set),
                reverted.touched,
            ),
            None => (CommandResult::NothingToRedo, None, Vec::new()),
        })
    }

    // -----------------------------------------------------------------------------------
    // Helpers
    // -----------------------------------------------------------------------------------

    fn book(&self) -> Result<BookRow, AppError> {
        self.store.read().book()?.ok_or(AppError::MissingBook)
    }

    /// The change set Undo would reverse. The book's own creation is never offered:
    /// undoing it would leave a database with no book in it.
    fn undoable(&self) -> Result<Option<ChangeSetRecord>, AppError> {
        let target = self.store.read().undo_target()?;
        Ok(target.filter(|set| set.command != commands::BOOK_CREATE))
    }

    fn undo_state(&self) -> Result<UndoState, AppError> {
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
    fn find_commodity(&self, code: &str) -> Result<Option<Commodity>, AppError> {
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

    fn stamp(&self) -> Stamp {
        Stamp {
            id: ChangeSetId::from_uuid(self.environment.new_uuid()),
            at: self.environment.now(),
            actor: self.identity.actor.clone(),
            device_id: self.identity.device_id.clone(),
        }
    }

    fn change(&self, command: &str, detail: &str) -> NewChangeSet {
        NewChangeSet {
            stamp: self.stamp(),
            command: command.to_owned(),
            detail: detail.to_owned(),
        }
    }
}

/// Counts cross to the interface as 32-bit numbers, which JavaScript holds exactly.
fn count(value: i64) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}
