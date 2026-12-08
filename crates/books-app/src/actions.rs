//! The commands that change a book.

use books_domain::commodity::known_currency;
use std::collections::HashSet;

use books_domain::{
    Account, AccountId, Amount, Commodity, CommodityId, CommodityKind, Date, DocumentId, PartyId,
    ReconcileState, Split, SplitId, Transaction, TransactionError, TransactionId,
};
use books_store::{DocumentState, StoreError};

use crate::accounts::AccountIndex;
use crate::api::{
    CommandResult, CreateAccount, Created, DeleteTransaction, EditTransaction, NewSplit,
    PostTransaction, Reversible, SetCleared,
};
use crate::app::{App, Done, commands};
use crate::error::AppError;

impl App {
    pub(crate) fn create_account(&mut self, request: CreateAccount) -> Result<Done, AppError> {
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
            Some(code) => match self.commodity_named(code).ok() {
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
            code: tidy(request.code),
            kind,
            commodity,
            placeholder: request.placeholder,
            hidden: false,
            description: String::new(),
            notes: String::new(),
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

        Ok((
            CommandResult::AccountCreated(Created {
                id: account.id.to_string(),
            }),
            committed.change_set,
            committed.tables,
        ))
    }

    pub(crate) fn post_transaction(&mut self, request: PostTransaction) -> Result<Done, AppError> {
        let post_date = parse_date(&request.date)?;
        let book = self.book()?;
        let index = AccountIndex::load(self.store.read())?;
        let currency =
            self.currency_named(&index, request.currency.as_deref(), book.base_currency)?;
        let splits = self.build_splits(&index, &currency, &request.splits, None)?;
        let party = match request.contact.as_deref().map(str::trim) {
            Some(text) if !text.is_empty() => Some(self.find_party(text)?.id),
            _ => None,
        };

        let transaction = Transaction {
            id: TransactionId::from_uuid(self.environment.new_uuid()),
            post_date,
            currency: currency.id,
            description: request.description.trim().to_owned(),
            number: tidy(request.number),
            notes: request.notes.unwrap_or_default(),
            splits,
        };
        validate(&transaction, &index, &currency)?;

        let new = self.change(commands::TRANSACTION_POST, &transaction.description);
        let entered_at = new.stamp.at;
        let committed = self.store.write(&new, |writer| match party {
            Some(party) => writer.insert_transaction_with(&transaction, entered_at, party),
            None => writer.insert_transaction(&transaction, entered_at),
        })?;

        Ok((
            CommandResult::TransactionPosted(Created {
                id: transaction.id.to_string(),
            }),
            committed.change_set,
            committed.tables,
        ))
    }

    pub(crate) fn edit_transaction(&mut self, request: EditTransaction) -> Result<Done, AppError> {
        let id: TransactionId = request.id.trim().parse()?;
        self.refuse_held(id)?;
        let existing = self.stored_transaction(id)?;
        let index = AccountIndex::load(self.store.read())?;
        let currency =
            self.currency_named(&index, request.currency.as_deref(), existing.currency)?;
        let splits = self.build_splits(&index, &currency, &request.splits, Some(&existing))?;

        let transaction = Transaction {
            id,
            post_date: parse_date(&request.date)?,
            currency: currency.id,
            description: request.description.trim().to_owned(),
            number: match request.number {
                None => existing.number.clone(),
                given => tidy(given),
            },
            notes: request.notes.unwrap_or_else(|| existing.notes.clone()),
            splits,
        };
        // Who it is with: kept, changed, or no one.
        let party: Option<Option<PartyId>> = match request.contact.as_deref().map(str::trim) {
            None => None,
            Some("") => Some(None),
            Some(text) => Some(Some(self.find_party(text)?.id)),
        };
        if !request.confirm_reconciled {
            guard_reconciled(&existing, Some(&transaction), &index)?;
        }
        validate(&transaction, &index, &currency)?;
        self.guard_allocated(&existing, &transaction, party)?;

        let new = self.change(commands::TRANSACTION_EDIT, &transaction.description);
        let committed = self.store.write(&new, |writer| {
            writer.update_transaction(&transaction)?;
            if let Some(party) = party {
                writer.set_transaction_party(id, party)?;
            }
            Ok::<_, StoreError>(())
        })?;

        Ok((
            CommandResult::TransactionEdited(Created { id: id.to_string() }),
            committed.change_set,
            committed.tables,
        ))
    }

    pub(crate) fn delete_transaction(
        &mut self,
        request: DeleteTransaction,
    ) -> Result<Done, AppError> {
        let id: TransactionId = request.id.trim().parse()?;
        self.refuse_held(id)?;
        let existing = self.stored_transaction(id)?;
        if !request.confirm_reconciled {
            let index = AccountIndex::load(self.store.read())?;
            guard_reconciled(&existing, None, &index)?;
        }

        // Its documents are taken off it, and one left linked to nothing goes back to review;
        // but one a keeping period holds stays filed, since in review it could be deleted.
        let documents = self.store.read().transaction_documents(id)?;
        let held: Vec<DocumentId> = self
            .held(&documents)?
            .into_iter()
            .filter(|held| {
                documents
                    .iter()
                    .any(|row| row.id == *held && row.state == DocumentState::Filed)
            })
            .collect();

        let new = self.change(commands::TRANSACTION_DELETE, &existing.description);
        let committed = self.store.write(&new, |writer| {
            writer.delete_transaction(id)?;
            for document in &held {
                writer.set_document_state(*document, DocumentState::Filed)?;
            }
            Ok::<_, StoreError>(())
        })?;

        Ok((
            CommandResult::TransactionDeleted(Created { id: id.to_string() }),
            committed.change_set,
            committed.tables,
        ))
    }

    pub(crate) fn set_cleared(&mut self, request: SetCleared) -> Result<Done, AppError> {
        let id: TransactionId = request.transaction.trim().parse()?;
        let existing = self.stored_transaction(id)?;
        let index = AccountIndex::load(self.store.read())?;
        let account = index.resolve(&request.account)?;
        let path = index
            .path_of(account.account.id)
            .unwrap_or_default()
            .to_owned();

        let here: Vec<&Split> = existing
            .splits
            .iter()
            .filter(|split| split.account == account.account.id)
            .collect();
        if here.is_empty() {
            return Err(AppError::AccountNotInTransaction { account: path });
        }
        // Undoing a reconciliation is the reconcile window's job, not a click in a row.
        if here
            .iter()
            .any(|split| split.reconcile == ReconcileState::Reconciled)
        {
            return Err(AppError::ReconciledSplit { account: path });
        }

        let (state, command) = if request.cleared {
            (ReconcileState::Cleared, commands::TRANSACTION_CLEAR)
        } else {
            (ReconcileState::Unreconciled, commands::TRANSACTION_UNCLEAR)
        };
        let account_id = account.account.id;
        let new = self.change(command, &existing.description);
        let committed = self.store.write(&new, |writer| {
            writer.set_reconcile_state(id, account_id, state)
        })?;

        Ok((
            CommandResult::ClearedChanged(Created { id: id.to_string() }),
            committed.change_set,
            committed.tables,
        ))
    }

    /// Undoes the latest action, unless it recorded something going out: then it is refused
    /// with `undo.sent`, so that the person can be asked, and [`App::undo_confirmed`] goes ahead.
    pub(crate) fn undo(&mut self) -> Result<Done, AppError> {
        if let Some(target) = self.undoable()?
            && commands::ASK_BEFORE_UNDO.contains(&target.command.as_str())
        {
            return Err(AppError::UndoSent {
                detail: target.detail,
            });
        }
        self.undo_confirmed()
    }

    pub(crate) fn undo_confirmed(&mut self) -> Result<Done, AppError> {
        if self.undoable()?.is_none() {
            return Ok((CommandResult::NothingToUndo, None, Vec::new()));
        }
        let stamp = self.stamp();
        Ok(match self.store.undo(&stamp)? {
            Some(reverted) => (
                CommandResult::Undone(Reversible::from(&reverted.target)),
                Some(reverted.change_set),
                reverted.tables,
            ),
            None => (CommandResult::NothingToUndo, None, Vec::new()),
        })
    }

    pub(crate) fn redo(&mut self) -> Result<Done, AppError> {
        let stamp = self.stamp();
        Ok(match self.store.redo(&stamp)? {
            Some(reverted) => (
                CommandResult::Redone(Reversible::from(&reverted.target)),
                Some(reverted.change_set),
                reverted.tables,
            ),
            None => (CommandResult::NothingToRedo, None, Vec::new()),
        })
    }

    /// Refuses to change a transaction a posted document holds: it changes only through the
    /// document.
    pub(crate) fn refuse_held(&self, id: TransactionId) -> Result<(), AppError> {
        match self.store.read().holder_of(id)? {
            Some(holder) => Err(AppError::TransactionLocked {
                kind: holder.kind,
                number: holder.number,
            }),
            None => Ok(()),
        }
    }

    /// Refuses to change a transaction so that what is set against it no longer fits: its
    /// contact changed, or its part in an account where something is allocated gone, turned
    /// the other way, or cut below what is allocated. The error names what to free it from
    /// first. `party` is the contact it is to be with, where that changes.
    pub(crate) fn guard_allocated(
        &self,
        existing: &Transaction,
        replacement: &Transaction,
        party: Option<Option<PartyId>>,
    ) -> Result<(), AppError> {
        let read = self.store.read();
        let allocations = read.allocations_of(existing.id)?;
        if allocations.is_empty() {
            return Ok(());
        }
        let held = |transaction: &Transaction, account: AccountId| -> i64 {
            transaction
                .splits
                .iter()
                .filter(|split| split.account == account)
                .map(|split| split.quantity.minor())
                .sum()
        };
        let mut broken =
            party.is_some_and(|party| party != read.txn_party(existing.id).ok().flatten());
        let accounts: HashSet<AccountId> = allocations
            .iter()
            .map(|allocation| allocation.account)
            .collect();
        for account in accounts {
            let before = held(existing, account);
            let after = held(replacement, account);
            let allocated: i64 = allocations
                .iter()
                .filter(|allocation| allocation.account == account)
                .map(|allocation| allocation.amount)
                .sum();
            if after.signum() != before.signum() || after.abs() < allocated {
                broken = true;
            }
        }
        if !broken {
            return Ok(());
        }
        let book = self.open_book()?;
        let mut numbers: Vec<String> = Vec::new();
        for allocation in &allocations {
            let other = if allocation.debit == existing.id {
                allocation.credit
            } else {
                allocation.debit
            };
            let named = book
                .part(&(other, allocation.account))
                .map(|part| {
                    let number = book.number_of(part);
                    if number.is_empty() {
                        part.description.clone()
                    } else {
                        number
                    }
                })
                .unwrap_or_default();
            if !numbers.contains(&named) {
                numbers.push(named);
            }
        }
        Err(AppError::TransactionAllocated {
            numbers: numbers.join(", "),
        })
    }

    pub(crate) fn stored_transaction(&self, id: TransactionId) -> Result<Transaction, AppError> {
        Ok(self
            .store
            .read()
            .transaction(id)?
            .ok_or_else(|| AppError::TransactionNotFound { id: id.to_string() })?
            .transaction)
    }

    /// The currency named by `code`, or the fallback when none is named.
    fn currency_named(
        &self,
        index: &AccountIndex,
        code: Option<&str>,
        fallback: CommodityId,
    ) -> Result<Commodity, AppError> {
        match code.map(str::trim) {
            None | Some("") => Ok(index.commodity(fallback)?.clone()),
            Some(code) => self
                .find_commodity(code)?
                .ok_or_else(|| AppError::CommodityNotFound {
                    code: code.to_owned(),
                }),
        }
    }

    /// Turns the splits a person gave into the domain's splits. In an edit, a split with
    /// an id keeps what was not given, and its reconcile state; a new one starts
    /// unreconciled.
    fn build_splits(
        &self,
        index: &AccountIndex,
        currency: &Commodity,
        inputs: &[NewSplit],
        existing: Option<&Transaction>,
    ) -> Result<Vec<Split>, AppError> {
        let mut splits = Vec::with_capacity(inputs.len());
        for (position, input) in inputs.iter().enumerate() {
            let row = index.resolve(&input.account)?;
            let commodity = index.commodity(row.account.commodity)?;
            let quantity = Amount::parse_decimal(input.quantity.trim(), commodity.scale)?;
            let value = match input.value.as_deref() {
                Some(text) => Amount::parse_decimal(text.trim(), currency.scale)?,
                None if commodity.id == currency.id => quantity,
                None => {
                    return Err(AppError::ValueRequired {
                        number: position + 1,
                    });
                }
            };

            let (id, memo, action, reconcile) = match input.id.as_deref() {
                Some(text) => {
                    let id: SplitId = text.trim().parse()?;
                    let old = existing
                        .and_then(|transaction| {
                            transaction.splits.iter().find(|split| split.id == id)
                        })
                        .ok_or_else(|| AppError::UnknownSplit {
                            id: text.to_owned(),
                        })?;
                    (
                        id,
                        input.memo.clone().unwrap_or_else(|| old.memo.clone()),
                        input.action.clone().unwrap_or_else(|| old.action.clone()),
                        old.reconcile,
                    )
                }
                None => (
                    SplitId::from_uuid(self.environment.new_uuid()),
                    input.memo.clone().unwrap_or_default(),
                    input.action.clone().unwrap_or_default(),
                    ReconcileState::Unreconciled,
                ),
            };

            splits.push(Split {
                id,
                account: row.account.id,
                value,
                quantity,
                memo,
                action,
                reconcile,
            });
        }
        Ok(splits)
    }
}

/// Refuses to change or remove a reconciled split. `replacement` is the transaction as it
/// will be, or `None` when it is being deleted.
pub(crate) fn guard_reconciled(
    existing: &Transaction,
    replacement: Option<&Transaction>,
    index: &AccountIndex,
) -> Result<(), AppError> {
    for old in existing
        .splits
        .iter()
        .filter(|split| split.reconcile == ReconcileState::Reconciled)
    {
        let unchanged = replacement
            .and_then(|transaction| transaction.splits.iter().find(|split| split.id == old.id))
            .is_some_and(|new| {
                new.account == old.account && new.value == old.value && new.quantity == old.quantity
            });
        if !unchanged {
            return Err(AppError::ReconciledSplit {
                account: index.path_of(old.account).unwrap_or_default().to_owned(),
            });
        }
    }
    Ok(())
}

/// Checks the domain's rules, saying how far out an unbalanced transaction is in its own
/// currency, which the domain does not know.
pub(crate) fn validate(
    transaction: &Transaction,
    index: &AccountIndex,
    currency: &Commodity,
) -> Result<(), AppError> {
    transaction
        .validate(&|account| index.facts(account))
        .map_err(|error| match error {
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
        })
}

pub(crate) fn parse_date(text: &str) -> Result<Date, AppError> {
    text.trim().parse().map_err(|_| AppError::InvalidDate {
        text: text.to_owned(),
    })
}

/// Trims optional text, and treats what is left empty as absent.
pub(crate) fn tidy(text: Option<String>) -> Option<String> {
    text.map(|text| text.trim().to_owned())
        .filter(|text| !text.is_empty())
}
