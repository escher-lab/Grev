//! Adding, editing, moving, closing, reopening and deleting accounts, and what uses one.
//!
//! An account that nothing uses can be deleted. One with a history is closed instead: it leaves
//! the lists and the pickers and nothing new goes into it, while what it holds stays as it was.
//! Closing one waits until it is empty, unless it is an income or expense account, and until
//! nothing may still post to it by itself.

use grev_domain::commodity::known_currency;
use grev_domain::{
    Account, AccountId, AccountKind, Amount, AmountError, Commodity, CommodityId, CommodityKind,
    Price, ReconcileState, Rounding, Split, SplitId, Transaction, TransactionId,
};
use grev_store::{AccountRow, StoreError, Writer};
use jiff::Timestamp;

use crate::accounts::{AccountIndex, MAX_DEPTH, holds_something};
use crate::actions::{parse_date, tidy, validate};
use crate::api::{
    AccountNamed, AccountUse, AccountUseCount, AccountUsesView, CommandResult, CreateAccount,
    Created, DayRateQuery, DayRateView, EditAccount, MoveAccount, NameTerm, OpeningBalance,
    ReportNaming, SavedDefinition,
};
use crate::app::{App, Done, commands};
use crate::error::AppError;
use crate::filter::{Filter, Language};

/// What the account opening balances come from is called where the book has none yet. One already
/// called this is taken for it.
const OPENING_ACCOUNT: &str = "Opening balances";

/// The mark on the account opening balances come from, kept so that renaming it does no harm.
pub(crate) const OPENING_ROLE: &str = "opening";

/// How an opening balance's entry is described.
const OPENING_ENTRY: &str = "Opening balance";

impl AccountUse {
    /// The kind of use as it is written among an error's particulars.
    pub(crate) const fn code(self) -> &'static str {
        match self {
            AccountUse::Transactions => "transactions",
            AccountUse::Accounts => "accounts",
            AccountUse::Statements => "statements",
            AccountUse::Lines => "lines",
            AccountUse::Reconciliations => "reconciliations",
            AccountUse::Rules => "rules",
            AccountUse::Schedules => "schedules",
            AccountUse::Budgets => "budgets",
            AccountUse::Documents => "documents",
            AccountUse::Contacts => "contacts",
            AccountUse::TaxRates => "tax_rates",
            AccountUse::Business => "business",
            AccountUse::Reports => "reports",
        }
    }
}

impl From<grev_store::AccountUse> for AccountUse {
    fn from(used: grev_store::AccountUse) -> Self {
        use grev_store::AccountUse as Stored;
        match used {
            Stored::Transactions => AccountUse::Transactions,
            Stored::Accounts => AccountUse::Accounts,
            Stored::Statements => AccountUse::Statements,
            Stored::Lines => AccountUse::Lines,
            Stored::Reconciliations => AccountUse::Reconciliations,
            Stored::Rules => AccountUse::Rules,
            Stored::Schedules => AccountUse::Schedules,
            Stored::Budgets => AccountUse::Budgets,
            Stored::Documents => AccountUse::Documents,
            Stored::Contacts => AccountUse::Contacts,
            Stored::TaxRates => AccountUse::TaxRates,
            Stored::Business => AccountUse::Business,
        }
    }
}

/// What an account opened with something in it writes beside the account itself.
struct Opening {
    transaction: Transaction,
    from: OpeningAccount,
}

/// The account opening balances come from.
struct OpeningAccount {
    id: AccountId,
    /// The account itself, where the book has none yet.
    made: Option<Account>,
    /// Whether it is still to be marked as the one.
    unmarked: bool,
}

impl Opening {
    fn write(&self, writer: &Writer<'_>, entered_at: Timestamp) -> Result<(), StoreError> {
        if let Some(account) = &self.from.made {
            let position = writer.read().next_account_position(account.parent)?;
            writer.insert_account(account, position)?;
        }
        if self.from.unmarked {
            writer.set_account_role(self.from.id, OPENING_ROLE)?;
        }
        writer.insert_transaction(&self.transaction, entered_at)
    }
}

/// The account another is to go into, by id or path. Nothing written stands for the top level.
fn parent_named(
    index: &AccountIndex,
    reference: Option<&str>,
) -> Result<Option<Account>, AppError> {
    match reference.map(str::trim) {
        None | Some("") => Ok(None),
        Some(reference) => Ok(Some(index.resolve(reference)?.account.clone())),
    }
}

/// Where an account and those beside it go when it takes a place among them, counted from 0:
/// each one whose place changes, with its new one. A place past the last is the last. Neighbours
/// may share a place in what an import brought, so they are numbered afresh, but only where the
/// order changes.
fn places(
    index: &AccountIndex,
    parent: Option<AccountId>,
    account: AccountId,
    place: u32,
) -> Vec<(AccountId, i64)> {
    let before = index.children(parent);
    let mut after: Vec<AccountId> = before
        .iter()
        .copied()
        .filter(|beside| *beside != account)
        .collect();
    let at = usize::try_from(place)
        .unwrap_or(usize::MAX)
        .min(after.len());
    after.insert(at, account);
    if after == before {
        return Vec::new();
    }
    after
        .into_iter()
        .zip(0_i64..)
        .filter(|(id, position)| index.get(*id).is_none_or(|row| row.position != *position))
        .collect()
}

/// An account's balance as a person reads it, positive for money held or owed.
fn shown_balance(index: &AccountIndex, row: &AccountRow) -> Result<String, AppError> {
    let shown = row
        .balance
        .minor()
        .checked_mul(row.account.kind.natural_sign())
        .ok_or(AmountError::Overflow)?;
    Ok(Amount::from_minor(shown).to_decimal(index.commodity(row.account.commodity)?.scale))
}

/// What keeps an account from only grouping others. What is inside it, a budget and a saved
/// report go with a group as well as with any other.
fn keeps_from_grouping(uses: &[(AccountUse, u64)]) -> Vec<(AccountUse, u64)> {
    uses.iter()
        .copied()
        .filter(|(used, _)| {
            !matches!(
                used,
                AccountUse::Accounts | AccountUse::Budgets | AccountUse::Reports
            )
        })
        .collect()
}

fn counted(uses: Vec<(AccountUse, u64)>) -> Vec<AccountUseCount> {
    uses.into_iter()
        .map(|(kind, count)| AccountUseCount {
            kind,
            count: u32::try_from(count).unwrap_or(u32::MAX),
        })
        .collect()
}

/// The accounts a saved report names, by id or path, and its filter, which may look for names.
fn named_in(definition: &SavedDefinition) -> (Vec<&str>, &str) {
    match definition {
        SavedDefinition::Statement(query) => (
            query
                .cash
                .iter()
                .chain(&query.sales)
                .chain(&query.purchases)
                .chain(&query.tax)
                .chain(query.lines.iter().flat_map(|line| &line.accounts))
                .map(String::as_str)
                .collect(),
            &query.filter,
        ),
        SavedDefinition::Exploration(query) => (
            query.accounts.iter().map(String::as_str).collect(),
            &query.filter,
        ),
        SavedDefinition::Investment(query) => (query.account.as_deref().into_iter().collect(), ""),
        SavedDefinition::Business(_) => (Vec::new(), ""),
    }
}

impl App {
    /// Makes an account, and where it opens with something in it, the entry that says so: one
    /// change set, so that one undo takes back both.
    pub(crate) fn create_account(&mut self, request: CreateAccount) -> Result<Done, AppError> {
        Account::validate_name(&request.name)?;
        let base = self.book()?.base_currency;
        let mut index = AccountIndex::load(self.store.read())?;

        let parent = parent_named(&index, request.parent.as_deref())?;
        let parent_id = parent.as_ref().map(|parent| parent.id);
        let kind = match (request.kind, &parent) {
            (Some(kind), _) => kind.into(),
            (None, Some(parent)) => parent.kind,
            (None, None) => return Err(AppError::AccountKindRequired),
        };
        if let Some(parent) = &parent {
            Account::validate_nesting(kind, parent.kind)?;
            index.refuse_closed(parent.id)?;
            if index.depth_of(parent.id) >= MAX_DEPTH {
                return Err(AppError::AccountTooDeep { most: MAX_DEPTH });
            }
        }
        if index.has_child_named(parent_id, &request.name) {
            return Err(AppError::AccountNameTaken { name: request.name });
        }

        // An account may be opened in a currency the book has not used before. The
        // currency is then added in the same change set, so one undo removes both.
        let (commodity, new_currency) = match request.commodity.as_deref().map(str::trim) {
            None | Some("") => (
                parent.as_ref().map_or(base, |parent| parent.commodity),
                None,
            ),
            Some(code) => self.commodity_or_new(code)?,
        };

        let account = Account {
            id: AccountId::from_uuid(self.environment.new_uuid()),
            parent: parent_id,
            name: request.name,
            code: tidy(request.code),
            kind,
            commodity,
            placeholder: request.placeholder,
            hidden: false,
            description: tidy(request.description).unwrap_or_default(),
            notes: tidy(request.notes).unwrap_or_default(),
        };
        let path = index.path_under(parent_id, &account.name);
        let places = match request.position {
            Some(place) => places(&index, parent_id, account.id, place),
            None => vec![(
                account.id,
                self.store.read().next_account_position(parent_id)?,
            )],
        };
        let opening = match &request.opening {
            Some(opening) => {
                if let Some(currency) = &new_currency {
                    index.plan_commodity(currency.clone());
                }
                index.plan(account.clone())?;
                self.opening_entry(&mut index, &account, opening)?
            }
            None => None,
        };

        let new = self.change(commands::ACCOUNT_CREATE, &path);
        let entered_at = new.stamp.at;
        let committed = self.store.write(&new, |writer| {
            if let Some(currency) = &new_currency {
                writer.insert_commodity(currency)?;
            }
            for (id, position) in &places {
                if *id == account.id {
                    writer.insert_account(&account, *position)?;
                } else {
                    writer.set_account_position(*id, *position)?;
                }
            }
            if let Some(opening) = &opening {
                opening.write(writer, entered_at)?;
            }
            Ok::<_, StoreError>(())
        })?;

        Ok((
            CommandResult::AccountCreated(Created {
                id: account.id.to_string(),
            }),
            committed.change_set,
            committed.tables,
        ))
    }

    /// A commodity by its code: one the book has, or else a currency this version knows, made
    /// ready to add.
    fn commodity_or_new(&self, code: &str) -> Result<(CommodityId, Option<Commodity>), AppError> {
        let missing = match self.commodity_named(code) {
            Ok(found) => return Ok((found.id, None)),
            Err(
                missing
                @ (AppError::CommodityNotFound { .. } | AppError::CommodityAmbiguous { .. }),
            ) => missing,
            Err(error) => return Err(error),
        };
        let Some(known) = known_currency(code) else {
            return Err(missing);
        };
        let currency = Commodity::new(
            CommodityId::from_uuid(self.environment.new_uuid()),
            CommodityKind::Currency,
            known.code,
            known.name,
            known.scale(),
        )?;
        Ok((currency.id, Some(currency)))
    }

    /// The entry that gives a new account what it opens with, against the account opening
    /// balances come from. The index has been told of the new account. An amount left empty, or
    /// of nought, needs no entry.
    fn opening_entry(
        &self,
        index: &mut AccountIndex,
        account: &Account,
        opening: &OpeningBalance,
    ) -> Result<Option<Opening>, AppError> {
        let text = opening.amount.trim();
        if text.is_empty() {
            return Ok(None);
        }
        let held = index.commodity(account.commodity)?.clone();
        let amount = Amount::parse_decimal(text, held.scale)?;
        if amount.is_zero() {
            return Ok(None);
        }
        let refused = if account.placeholder {
            Some("group")
        } else if matches!(account.kind, AccountKind::Income | AccountKind::Expense) {
            Some("kind")
        } else if held.kind != CommodityKind::Currency {
            Some("security")
        } else {
            None
        };
        if let Some(why) = refused {
            return Err(AppError::AccountOpening {
                account: index.path_of(account.id).unwrap_or_default().to_owned(),
                why,
            });
        }

        let date = parse_date(&opening.date)?;
        let base = index.commodity(self.book()?.base_currency)?.clone();
        let quantity = amount
            .minor()
            .checked_mul(account.kind.natural_sign())
            .map(Amount::from_minor)
            .ok_or(AmountError::Overflow)?;
        let value = if held.id == base.id {
            quantity
        } else {
            let rate = match opening.rate.as_deref().map(str::trim) {
                Some(text) if !text.is_empty() => Price::parse_decimal(text)?,
                _ => self.listed_rate(index, &held, &base, date)?,
            };
            rate.value_of(quantity, held.scale, base.scale, Rounding::HalfAwayFromZero)?
        };
        let opposite = value
            .minor()
            .checked_neg()
            .map(Amount::from_minor)
            .ok_or(AmountError::Overflow)?;

        let from = self.opening_account(index, base.id, account.id)?;
        let split = |account: AccountId, value: Amount, quantity: Amount| Split {
            id: SplitId::from_uuid(self.environment.new_uuid()),
            account,
            value,
            quantity,
            memo: String::new(),
            action: String::new(),
            reconcile: ReconcileState::Unreconciled,
        };
        let transaction = Transaction {
            id: TransactionId::from_uuid(self.environment.new_uuid()),
            post_date: date,
            currency: base.id,
            description: OPENING_ENTRY.to_owned(),
            number: None,
            notes: String::new(),
            splits: vec![
                split(account.id, value, quantity),
                split(from.id, opposite, opposite),
            ],
        };
        validate(&transaction, index, &base, &[])?;
        Ok(Some(Opening { transaction, from }))
    }

    /// What one unit of a currency was worth in the book's own on a day, by the price list. The
    /// book may not have the currency yet, and then has no rate for it either.
    pub fn day_rate_view(&self, request: &DayRateQuery) -> Result<DayRateView, AppError> {
        let date = parse_date(&request.date)?;
        let index = AccountIndex::load(self.store.read())?;
        let base = index.commodity(self.book()?.base_currency)?;
        let rate = match self.find_commodity(request.currency.trim())? {
            Some(held) if held.id != base.id => self
                .rates(&index, base)?
                .rate(held.id, date)
                .map(|rate| rate.price.to_decimal(0, 10)),
            _ => None,
        };
        Ok(DayRateView { rate })
    }

    /// The account opening balances come from: the equity account marked as the one, or one
    /// named so, or else a new one, which the index is told of. `except` is the account being
    /// opened, which cannot open itself.
    fn opening_account(
        &self,
        index: &mut AccountIndex,
        base: CommodityId,
        except: AccountId,
    ) -> Result<OpeningAccount, AppError> {
        let marked = self.store.read().accounts_with_role(OPENING_ROLE)?;
        let wanted = OPENING_ACCOUNT.to_lowercase();
        // Each with whether it is marked, and whether it is closed.
        let mut found: Vec<(AccountId, bool, bool)> = Vec::new();
        let mut top = None;
        for (row, _) in index.in_order() {
            let account = &row.account;
            if account.kind != AccountKind::Equity || account.id == except {
                continue;
            }
            if top.is_none() && account.parent.is_none() && !account.hidden {
                top = Some(account.id);
            }
            let is_marked = marked.contains(&account.id);
            if !account.placeholder
                && account.commodity == base
                && (is_marked || account.name.trim().to_lowercase() == wanted)
            {
                found.push((account.id, is_marked, account.hidden));
            }
        }
        let open = |wanted: bool| {
            found
                .iter()
                .find(|(_, marked, closed)| *marked == wanted && !closed)
        };
        if let Some((id, marked, _)) = open(true).or_else(|| open(false)) {
            return Ok(OpeningAccount {
                id: *id,
                made: None,
                unmarked: !marked,
            });
        }
        // One that is closed is reopened by the person, rather than passed over for a second.
        if let Some((closed, _, _)) = found.first() {
            index.refuse_closed(*closed)?;
        }

        let mut name = OPENING_ACCOUNT.to_owned();
        let mut number = 1;
        while index.has_child_named(top, &name) {
            number += 1;
            name = format!("{OPENING_ACCOUNT} {number}");
        }
        let account = Account {
            id: AccountId::from_uuid(self.environment.new_uuid()),
            parent: top,
            name,
            code: None,
            kind: AccountKind::Equity,
            commodity: base,
            placeholder: false,
            hidden: false,
            description: String::new(),
            notes: String::new(),
        };
        index.plan(account.clone())?;
        Ok(OpeningAccount {
            id: account.id,
            made: Some(account),
            unmarked: true,
        })
    }

    pub(crate) fn edit_account(&mut self, request: EditAccount) -> Result<Done, AppError> {
        let index = AccountIndex::load(self.store.read())?;
        let mut after = index.resolve(&request.account)?.account.clone();
        if let Some(name) = request.name {
            after.name = name;
        }
        if request.code.is_some() {
            after.code = tidy(request.code);
        }
        if request.description.is_some() {
            after.description = tidy(request.description).unwrap_or_default();
        }
        if request.notes.is_some() {
            after.notes = tidy(request.notes).unwrap_or_default();
        }
        if let Some(placeholder) = request.placeholder {
            after.placeholder = placeholder;
        }
        if let Some(kind) = request.kind {
            after.kind = kind.into();
        }
        let mut new_currency = None;
        if let Some(code) = tidy(request.commodity) {
            (after.commodity, new_currency) = self.commodity_or_new(&code)?;
        }
        if request.parent.is_some() {
            after.parent = parent_named(&index, request.parent.as_deref())?.map(|parent| parent.id);
        }
        self.change_account(
            &index,
            &after,
            request.position,
            new_currency.as_ref(),
            commands::ACCOUNT_EDIT,
            CommandResult::AccountEdited,
        )
    }

    pub(crate) fn move_account(&mut self, request: &MoveAccount) -> Result<Done, AppError> {
        let index = AccountIndex::load(self.store.read())?;
        let mut after = index.resolve(&request.account)?.account.clone();
        if request.parent.is_some() {
            after.parent = parent_named(&index, request.parent.as_deref())?.map(|parent| parent.id);
        }
        self.change_account(
            &index,
            &after,
            request.position,
            None,
            commands::ACCOUNT_MOVE,
            CommandResult::AccountMoved,
        )
    }

    /// Writes an account as it is to be, refusing whatever would not go with what is in it or
    /// around it. `place` is where it is to stand among those beside it, counted from 0: left
    /// out, it stays where it is, or goes last where it moves into another account.
    fn change_account(
        &mut self,
        index: &AccountIndex,
        after: &Account,
        place: Option<u32>,
        new_currency: Option<&Commodity>,
        command: &'static str,
        result: fn(Created) -> CommandResult,
    ) -> Result<Done, AppError> {
        let id = after.id;
        let before =
            index
                .get(id)
                .map(|row| &row.account)
                .ok_or_else(|| AppError::AccountNotFound {
                    reference: id.to_string(),
                })?;
        let path = || index.path_of(id).unwrap_or_default().to_owned();
        let renamed = after.name != before.name;
        let moved = after.parent != before.parent;
        let retyped = after.kind != before.kind;
        let holds_another = after.commodity != before.commodity;

        // What an import brought in may break these rules, and stays until it is changed.
        if renamed {
            Account::validate_name(&after.name)?;
        }
        let becomes_group = after.placeholder && !before.placeholder;
        if retyped || holds_another || becomes_group {
            let uses = self.uses_of(index, id)?;
            if (retyped || holds_another) && !uses.is_empty() {
                return Err(AppError::AccountFixed { account: path() });
            }
            let uses = keeps_from_grouping(&uses);
            if becomes_group && !uses.is_empty() {
                return Err(AppError::AccountInUse {
                    account: path(),
                    uses,
                    why: "group",
                });
            }
        }
        if moved && let Some(parent) = after.parent {
            if index.subtree(id).contains(&parent) {
                return Err(AppError::AccountLoop { account: path() });
            }
            if !before.hidden {
                index.refuse_closed(parent)?;
            }
            if index.depth_of(parent) + index.height_of(id) > MAX_DEPTH {
                return Err(AppError::AccountTooDeep { most: MAX_DEPTH });
            }
        }
        if (moved || retyped)
            && let Some(parent) = after.parent.and_then(|id| index.get(id))
        {
            Account::validate_nesting(after.kind, parent.account.kind)?;
        }
        if (moved || renamed) && index.has_other_child_named(after.parent, &after.name, id) {
            return Err(AppError::AccountNameTaken {
                name: after.name.clone(),
            });
        }

        let places = match place {
            Some(place) => places(index, after.parent, id, place),
            None if moved => vec![(id, self.store.read().next_account_position(after.parent)?)],
            None => Vec::new(),
        };
        if after == before && places.is_empty() {
            return Ok((result(Created { id: id.to_string() }), None, Vec::new()));
        }

        // What it was for goes with the type it had, and its own way of working out cost with
        // the security it held.
        let investing = match self.store.read().accounts_investing()?.remove(&id) {
            Some(mut setting) if retyped || holds_another => {
                if retyped {
                    setting.role.clear();
                }
                if holds_another {
                    setting.cost_basis = None;
                }
                Some(setting)
            }
            _ => None,
        };

        let new = self.change(command, &index.path_under(after.parent, &after.name));
        let committed = self.store.write(&new, |writer| {
            if let Some(currency) = new_currency {
                writer.insert_commodity(currency)?;
            }
            if after != before {
                writer.update_account(after)?;
            }
            if let Some(investing) = &investing {
                writer.set_account_investing(id, investing)?;
            }
            for (id, position) in &places {
                writer.set_account_position(*id, *position)?;
            }
            Ok::<_, StoreError>(())
        })?;
        Ok((
            result(Created { id: id.to_string() }),
            committed.change_set,
            committed.tables,
        ))
    }

    /// Closes an account: it leaves the lists and the pickers, and nothing new goes into it.
    pub(crate) fn close_account(&mut self, request: &AccountNamed) -> Result<Done, AppError> {
        let index = AccountIndex::load(self.store.read())?;
        let row = index.resolve(&request.account)?;
        let id = row.account.id;
        let path = index.path_of(id).unwrap_or_default().to_owned();
        if !row.account.hidden {
            if holds_something(row) {
                return Err(AppError::AccountNotEmpty {
                    account: path,
                    balance: shown_balance(&index, row)?,
                    commodity: index.commodity(row.account.commodity)?.code.clone(),
                });
            }
            let uses = self.keeps_from_closing(&index, id)?;
            if !uses.is_empty() {
                return Err(AppError::AccountInUse {
                    account: path,
                    uses,
                    why: "close",
                });
            }
        }
        let closed: Vec<Account> = (!row.account.hidden)
            .then(|| Account {
                hidden: true,
                ..row.account.clone()
            })
            .into_iter()
            .collect();
        self.write_accounts(
            commands::ACCOUNT_CLOSE,
            &path,
            &closed,
            CommandResult::AccountClosed(Created { id: id.to_string() }),
        )
    }

    /// Opens a closed account again, and with it each closed account it is in: an open account
    /// inside a closed one could not be found.
    pub(crate) fn reopen_account(&mut self, request: &AccountNamed) -> Result<Done, AppError> {
        let index = AccountIndex::load(self.store.read())?;
        let row = index.resolve(&request.account)?;
        let id = row.account.id;
        let path = index.path_of(id).unwrap_or_default().to_owned();
        let mut opened = Vec::new();
        if row.account.hidden {
            let mut at = Some(row);
            while let Some(row) = at {
                if row.account.hidden {
                    opened.push(Account {
                        hidden: false,
                        ..row.account.clone()
                    });
                }
                at = row.account.parent.and_then(|parent| index.get(parent));
            }
        }
        self.write_accounts(
            commands::ACCOUNT_REOPEN,
            &path,
            &opened,
            CommandResult::AccountReopened(Created { id: id.to_string() }),
        )
    }

    /// Writes accounts as they are to be, in one change set, or nothing where there are none.
    fn write_accounts(
        &mut self,
        command: &'static str,
        path: &str,
        accounts: &[Account],
        result: CommandResult,
    ) -> Result<Done, AppError> {
        if accounts.is_empty() {
            return Ok((result, None, Vec::new()));
        }
        let new = self.change(command, path);
        let committed = self.store.write(&new, |writer| {
            for account in accounts {
                writer.update_account(account)?;
            }
            Ok::<_, StoreError>(())
        })?;
        Ok((result, committed.change_set, committed.tables))
    }

    /// Deletes an account that nothing uses.
    pub(crate) fn delete_account(&mut self, request: &AccountNamed) -> Result<Done, AppError> {
        let index = AccountIndex::load(self.store.read())?;
        let id = index.resolve(&request.account)?.account.id;
        let path = index.path_of(id).unwrap_or_default().to_owned();
        let uses = self.uses_of(&index, id)?;
        if !uses.is_empty() {
            return Err(AppError::AccountInUse {
                account: path,
                uses,
                why: "delete",
            });
        }
        let new = self.change(commands::ACCOUNT_DELETE, &path);
        let committed = self.store.write(&new, |writer| writer.delete_account(id))?;
        Ok((
            CommandResult::AccountDeleted(Created { id: id.to_string() }),
            committed.change_set,
            committed.tables,
        ))
    }

    /// What uses an account, and so what can still be done with it.
    pub fn account_uses_view(&self, request: &AccountNamed) -> Result<AccountUsesView, AppError> {
        let index = AccountIndex::load(self.store.read())?;
        let row = index.resolve(&request.account)?;
        let account = &row.account;
        let uses = self.uses_of(&index, account.id)?;
        let blocks = if account.hidden {
            Vec::new()
        } else {
            self.keeps_from_closing(&index, account.id)?
        };
        Ok(AccountUsesView {
            id: account.id.to_string(),
            path: index.path_of(account.id).unwrap_or_default().to_owned(),
            description: account.description.clone(),
            notes: account.notes.clone(),
            holds: holds_something(row)
                .then(|| shown_balance(&index, row))
                .transpose()?,
            fixed: !uses.is_empty(),
            can_group: account.placeholder || keeps_from_grouping(&uses).is_empty(),
            reports: self.reports_naming(&index, account.id)?,
            uses: counted(uses),
            blocks: counted(blocks),
        })
    }

    /// Everything that uses an account, each kind with how many. While there is anything, it
    /// cannot be deleted.
    fn uses_of(
        &self,
        index: &AccountIndex,
        id: AccountId,
    ) -> Result<Vec<(AccountUse, u64)>, AppError> {
        let mut uses = self.with_business(index, id, self.store.read().account_uses(id)?)?;
        let reports = self
            .saved_definitions()?
            .iter()
            .filter(|(_, _, definition)| {
                named_in(definition).0.iter().any(|reference| {
                    index
                        .resolve(reference)
                        .is_ok_and(|row| row.account.id == id)
                })
            })
            .count();
        if reports > 0 {
            uses.push((AccountUse::Reports, reports as u64));
        }
        Ok(uses)
    }

    /// What keeps an account from being closed: whatever may still post to it by itself, or
    /// waits to. A budget and a saved report may go on naming a closed account.
    fn keeps_from_closing(
        &self,
        index: &AccountIndex,
        id: AccountId,
    ) -> Result<Vec<(AccountUse, u64)>, AppError> {
        self.with_business(index, id, self.store.read().account_pending(id)?)
    }

    /// Uses of an account as the store counts them, and the business where its invoices or bills
    /// have no other account to go to.
    fn with_business(
        &self,
        index: &AccountIndex,
        id: AccountId,
        found: Vec<(grev_store::AccountUse, u64)>,
    ) -> Result<Vec<(AccountUse, u64)>, AppError> {
        let mut uses: Vec<(AccountUse, u64)> = found
            .into_iter()
            .map(|(used, count)| (used.into(), count))
            .collect();
        if !uses.iter().any(|(used, _)| *used == AccountUse::Business)
            && self.holds_what_is_owed(index, id)?
        {
            uses.push((AccountUse::Business, 1));
        }
        Ok(uses)
    }

    /// Whether an account is the only open one that what customers owe, or what suppliers are
    /// owed, goes to in the book's own currency. One in another currency is made again when it
    /// is needed.
    fn holds_what_is_owed(&self, index: &AccountIndex, id: AccountId) -> Result<bool, AppError> {
        let read = self.store.read();
        let base = self.book()?.base_currency;
        if !index.holds(id, base) || read.business()?.is_none() {
            return Ok(false);
        }
        for role in ["receivable", "payable"] {
            let marked = read.accounts_with_role(role)?;
            if marked.contains(&id) {
                return Ok(!marked.iter().any(|other| {
                    *other != id
                        && index.get(*other).is_some_and(|row| {
                            row.account.commodity == base
                                && !row.account.hidden
                                && !row.account.placeholder
                        })
                }));
            }
        }
        Ok(false)
    }

    /// The saved reports that find an account by its name, each with what it looks for: once the
    /// account is called something else, they may find it no longer. One that names it by its id
    /// goes on finding it.
    fn reports_naming(
        &self,
        index: &AccountIndex,
        id: AccountId,
    ) -> Result<Vec<ReportNaming>, AppError> {
        let reports = self.saved_definitions()?;
        if reports.is_empty() {
            return Ok(Vec::new());
        }
        let own = index.path_of(id).unwrap_or_default().to_lowercase();
        let parent = index.get(id).and_then(|row| row.account.parent);
        let above = index.path_under(parent, "").to_lowercase();
        // The path of the account and of each inside it, as it is, and without the account's own
        // name: what is found only in the first is found by that name.
        let paths: Vec<(String, String)> = index
            .subtree(id)
            .into_iter()
            .filter_map(|below| index.path_of(below))
            .map(|path| {
                let path = path.to_lowercase();
                let inside = path.strip_prefix(own.as_str()).unwrap_or_default();
                let without = format!("{above}\u{0}{inside}");
                (path, without)
            })
            .collect();
        let by_name = |finds: &dyn Fn(&str) -> bool| {
            paths
                .iter()
                .any(|(path, without)| finds(path) && !finds(without))
        };

        let scale = index.commodity(self.book()?.base_currency)?.scale;
        let mut naming = Vec::new();
        for (report, name, definition) in &reports {
            let (references, filter) = named_in(definition);
            let mut terms: Vec<NameTerm> = Vec::new();
            for reference in references {
                let text = reference.trim().to_lowercase();
                if text.is_empty() || text.parse::<AccountId>().is_ok() {
                    continue;
                }
                let tail = format!(":{text}");
                if by_name(&|path| path == text || path.ends_with(&tail)) {
                    terms.push(NameTerm { text, whole: true });
                }
            }
            for text in Filter::parse_in(Language::Reports, filter, scale).sought_in_paths() {
                if by_name(&|path| path.contains(text)) {
                    terms.push(NameTerm {
                        text: text.to_owned(),
                        whole: false,
                    });
                }
            }
            let mut told: Vec<NameTerm> = Vec::with_capacity(terms.len());
            for term in terms {
                if !told.contains(&term) {
                    told.push(term);
                }
            }
            if !told.is_empty() {
                naming.push(ReportNaming {
                    id: report.to_string(),
                    name: name.clone(),
                    terms: told,
                });
            }
        }
        Ok(naming)
    }
}
