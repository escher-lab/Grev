//! Reconciling an account against a bank statement: what the screen needs, finishing,
//! keeping the ticks for later, and reopening the latest.

use std::collections::HashSet;

use grev_domain::{
    AccountId, Amount, ReconcileState, ReconciliationId, Split, SplitId, StatementId, Transaction,
    TransactionId,
};
use grev_store::{ReconciliationRow, SplitState, StatementRow};

use crate::accounts::AccountIndex;
use crate::actions::{parse_date, validate};
use crate::api::{
    CommandResult, Counted, Created, FinishReconciliation, ReconcileEntry, ReconcileQuery,
    ReconcileView, ReconciliationRef, ReconciliationView, SaveReconciliation, StatementToReconcile,
};
use crate::app::{App, Done, commands};
use crate::error::AppError;

/// What an adjustment is called when the person gives it no name.
const ADJUSTMENT: &str = "Balance adjustment";

impl App {
    /// What reconciling an account needs.
    pub fn reconcile_view(&self, query: &ReconcileQuery) -> Result<ReconcileView, AppError> {
        let book = self.book()?;
        let index = AccountIndex::load(self.store.read())?;
        let row = index.resolve(&query.account)?;
        let account_id = row.account.id;
        let scale = index.commodity(row.account.commodity)?.scale;
        let sign = row.account.kind.natural_sign();
        let read = self.store.read();

        let opening = natural(read.reconciled_balance(account_id)?, sign).to_decimal(scale);
        let entries = read
            .unreconciled_splits(account_id)?
            .into_iter()
            .map(|split| ReconcileEntry {
                split_id: split.split.to_string(),
                transaction_id: split.transaction.to_string(),
                date: split.post_date.to_string(),
                number: split.number,
                description: split.description,
                memo: split.memo,
                amount: split.quantity.to_decimal(scale),
                cleared: split.state == ReconcileState::Cleared,
            })
            .collect();

        let statement = match query.statement.as_deref().map(str::trim) {
            Some(id) if !id.is_empty() => {
                let id: StatementId = id.parse()?;
                read.statement(id)?
                    .filter(|statement| statement.account == account_id)
                    .map(|statement| to_reconcile(&index, &statement))
                    .transpose()?
                    .flatten()
            }
            _ => match read
                .statements_to_reconcile(Some(account_id), false)?
                .first()
            {
                Some(statement) => to_reconcile(&index, statement)?,
                None => None,
            },
        };

        let summaries = read.reconciliations(account_id)?;
        let reconciliations = summaries
            .iter()
            .enumerate()
            .map(|(position, summary)| {
                let row = &summary.row;
                let document = match row.document_id {
                    Some(id) => read.document(id)?,
                    None => None,
                };
                Ok(ReconciliationView {
                    id: row.id.to_string(),
                    statement_date: row.statement_date.to_string(),
                    opening: natural(row.opening_balance, sign).to_decimal(scale),
                    closing: natural(row.closing_balance, sign).to_decimal(scale),
                    splits: u32::try_from(row.splits).unwrap_or(u32::MAX),
                    finished_at: row.finished_at.to_string(),
                    finished_by: row.finished_by.clone(),
                    statement_file: summary.statement_file.clone(),
                    changed: summary.changed(),
                    // Newest first, so the first is the latest.
                    latest: position == 0,
                    document: document.as_ref().map(crate::documents::summary),
                })
            })
            .collect::<Result<Vec<_>, AppError>>()?;

        let account = index
            .view(index.commodity(book.base_currency)?)?
            .accounts
            .into_iter()
            .find(|view| view.id == account_id.to_string())
            .ok_or_else(|| AppError::AccountNotFound {
                reference: query.account.clone(),
            })?;

        Ok(ReconcileView {
            account,
            opening,
            entries,
            statement,
            latest_date: summaries
                .first()
                .map(|summary| summary.row.statement_date.to_string()),
            reconciliations,
        })
    }

    /// Marks the splits a statement shows reconciled, and keeps the record of it. With an
    /// adjustment, whatever still differs is posted first, dated the statement's date and
    /// reconciled with the rest.
    pub(crate) fn finish_reconciliation(
        &mut self,
        request: &FinishReconciliation,
    ) -> Result<Done, AppError> {
        let index = AccountIndex::load(self.store.read())?;
        let row = index.resolve(&request.account)?;
        let account = row.account.id;
        let commodity = index.commodity(row.account.commodity)?.clone();
        let sign = row.account.kind.natural_sign();
        let path = index.path_of(account).unwrap_or_default().to_owned();
        let statement_date = parse_date(&request.statement_date)?;
        let closing = natural(
            Amount::parse_decimal(request.closing.trim(), commodity.scale)?,
            sign,
        );

        let read = self.store.read();
        if let Some(latest) = read.latest_reconciliation(account)?
            && statement_date < latest.statement_date
        {
            return Err(AppError::ReconcileBeforeLatest {
                latest: latest.statement_date.to_string(),
            });
        }
        let ticked = self.ticked_splits(account, &path, &request.splits)?;
        let statement = match request.statement.as_deref().map(str::trim) {
            Some(id) if !id.is_empty() => {
                let id: StatementId = id.parse()?;
                read.statement(id)?
                    .filter(|statement| statement.account == account)
                    .map(|statement| statement.id)
            }
            _ => None,
        };

        let opening = read.reconciled_balance(account)?;
        let total = ticked.iter().fold(opening.minor(), |sum, split| {
            sum.saturating_add(split.quantity.minor())
        });
        let difference = closing.minor().saturating_sub(total);
        let adjustment = if difference == 0 {
            None
        } else {
            let Some(adjustment) = &request.adjustment else {
                return Err(AppError::NotBalanced {
                    difference: natural(Amount::from_minor(difference), sign)
                        .to_decimal(commodity.scale),
                    commodity: commodity.code.clone(),
                });
            };
            let other = index.resolve(&adjustment.account)?;
            if other.account.id == account {
                return Err(AppError::AdjustmentSameAccount);
            }
            if other.account.commodity != commodity.id {
                return Err(AppError::AdjustmentOtherCommodity {
                    account: index
                        .path_of(other.account.id)
                        .unwrap_or_default()
                        .to_owned(),
                });
            }
            let description = adjustment
                .description
                .as_deref()
                .map(str::trim)
                .filter(|text| !text.is_empty())
                .unwrap_or(ADJUSTMENT)
                .to_owned();
            let amount = Amount::from_minor(difference);
            let transaction = Transaction {
                id: TransactionId::from_uuid(self.environment.new_uuid()),
                post_date: statement_date,
                currency: commodity.id,
                description,
                number: None,
                notes: String::new(),
                splits: vec![
                    split(
                        self.environment.new_uuid(),
                        account,
                        amount,
                        ReconcileState::Reconciled,
                    ),
                    split(
                        self.environment.new_uuid(),
                        other.account.id,
                        Amount::from_minor(difference.saturating_neg()),
                        ReconcileState::Unreconciled,
                    ),
                ],
            };
            validate(&transaction, &index, &commodity, &[])?;
            Some(transaction)
        };

        let id = ReconciliationId::from_uuid(self.environment.new_uuid());
        let new = self.change(commands::RECONCILE_FINISH, &path);
        let record = ReconciliationRow {
            id,
            account,
            statement_date,
            opening_balance: opening,
            closing_balance: closing,
            splits: i64::try_from(ticked.len() + usize::from(adjustment.is_some()))
                .unwrap_or(i64::MAX),
            statement,
            document_id: None,
            finished_by: new.stamp.actor.clone(),
            finished_at: new.stamp.at,
        };
        let entered_at = new.stamp.at;
        let committed = self.store.write(&new, |writer| {
            writer.insert_reconciliation(&record)?;
            if let Some(transaction) = &adjustment {
                writer.insert_transaction(transaction, entered_at)?;
                writer.reconcile_split(transaction.splits[0].id, id)?;
            }
            for split in &ticked {
                writer.reconcile_split(split.split, id)?;
            }
            Ok::<_, AppError>(())
        })?;

        Ok((
            CommandResult::ReconciliationFinished(Created { id: id.to_string() }),
            committed.change_set,
            committed.tables,
        ))
    }

    /// Keeps the ticks for later: the splits ticked become cleared, and those shown but
    /// not ticked, not cleared.
    pub(crate) fn save_reconciliation(
        &mut self,
        request: &SaveReconciliation,
    ) -> Result<Done, AppError> {
        let index = AccountIndex::load(self.store.read())?;
        let row = index.resolve(&request.account)?;
        let account = row.account.id;
        let path = index.path_of(account).unwrap_or_default().to_owned();
        let cleared = self.ticked_splits(account, &path, &request.cleared)?;
        let ticked: HashSet<SplitId> = cleared.iter().map(|split| split.split).collect();
        let uncleared: Vec<SplitState> = self
            .ticked_splits(account, &path, &request.uncleared)?
            .into_iter()
            .filter(|split| !ticked.contains(&split.split))
            .collect();

        let new = self.change(commands::RECONCILE_SAVE, &path);
        let committed = self.store.write(&new, |writer| {
            let mut changed = 0_u32;
            for split in &cleared {
                if writer.set_split_state(split.split, ReconcileState::Cleared)? {
                    changed += 1;
                }
            }
            for split in &uncleared {
                if writer.set_split_state(split.split, ReconcileState::Unreconciled)? {
                    changed += 1;
                }
            }
            Ok::<_, AppError>(changed)
        })?;

        Ok((
            CommandResult::ReconciliationSaved(Counted {
                count: committed.value,
            }),
            committed.change_set,
            committed.tables,
        ))
    }

    /// Takes back an account's latest reconciliation: its splits go back to cleared.
    pub(crate) fn reopen_reconciliation(
        &mut self,
        request: &ReconciliationRef,
    ) -> Result<Done, AppError> {
        let id: ReconciliationId = request.id.trim().parse()?;
        let read = self.store.read();
        let row = read
            .reconciliation(id)?
            .ok_or_else(|| AppError::ReconciliationNotFound {
                id: request.id.clone(),
            })?;
        if let Some(latest) = read.latest_reconciliation(row.account)?
            && latest.id != id
        {
            return Err(AppError::NotLatestReconciliation {
                latest: latest.statement_date.to_string(),
            });
        }
        let index = AccountIndex::load(read)?;
        let path = index.path_of(row.account).unwrap_or_default().to_owned();

        let new = self.change(commands::RECONCILE_REOPEN, &path);
        let committed = self
            .store
            .write(&new, |writer| writer.delete_reconciliation(id))?;

        Ok((
            CommandResult::ReconciliationReopened(Created { id: id.to_string() }),
            committed.change_set,
            committed.tables,
        ))
    }

    /// The splits named, each once, checked to be in the account and not reconciled.
    fn ticked_splits(
        &self,
        account: AccountId,
        path: &str,
        ids: &[String],
    ) -> Result<Vec<SplitState>, AppError> {
        let mut wanted = Vec::with_capacity(ids.len());
        let mut seen = HashSet::with_capacity(ids.len());
        for text in ids {
            let id: SplitId = text.trim().parse()?;
            if seen.insert(id) {
                wanted.push(id);
            }
        }
        let found = self.store.read().split_states(&wanted)?;
        if found.len() != wanted.len() {
            let present: HashSet<SplitId> = found.iter().map(|split| split.split).collect();
            let missing = wanted
                .iter()
                .find(|id| !present.contains(id))
                .map(ToString::to_string)
                .unwrap_or_default();
            return Err(AppError::SplitNotFound { id: missing });
        }
        for split in &found {
            if split.account != account {
                return Err(AppError::SplitElsewhere {
                    account: path.to_owned(),
                });
            }
            if split.state == ReconcileState::Reconciled {
                return Err(AppError::SplitReconciledAlready);
            }
        }
        Ok(found)
    }

    /// Statements whose lines have all been dealt with, ready to reconcile against: the
    /// latest for each account, in one account or all.
    pub(crate) fn statements_done(
        &self,
        index: &AccountIndex,
        account: Option<AccountId>,
    ) -> Result<Vec<StatementToReconcile>, AppError> {
        let mut seen = HashSet::new();
        let mut found = Vec::new();
        for statement in self.store.read().statements_to_reconcile(account, true)? {
            if seen.insert(statement.account)
                && let Some(offer) = to_reconcile(index, &statement)?
            {
                found.push(offer);
            }
        }
        Ok(found)
    }
}

/// A statement as one to reconcile against, if it gives a closing balance and its date.
pub(crate) fn to_reconcile(
    index: &AccountIndex,
    statement: &StatementRow,
) -> Result<Option<StatementToReconcile>, AppError> {
    let (Some(closing), Some(date)) = (
        statement.closing_balance,
        statement.closing_date.or(statement.ends_on),
    ) else {
        return Ok(None);
    };
    let Some(row) = index.get(statement.account) else {
        return Ok(None);
    };
    let scale = index.commodity(row.account.commodity)?.scale;
    Ok(Some(StatementToReconcile {
        id: statement.id.to_string(),
        account: index.account_ref(statement.account)?,
        file_name: statement.file_name.clone(),
        closing: natural(closing, row.account.kind.natural_sign()).to_decimal(scale),
        date: date.to_string(),
    }))
}

fn split(id: uuid::Uuid, account: AccountId, amount: Amount, reconcile: ReconcileState) -> Split {
    Split {
        id: SplitId::from_uuid(id),
        account,
        value: amount,
        quantity: amount,
        memo: String::new(),
        action: String::new(),
        reconcile,
    }
}

/// An amount signed the way a person reads the account's balance, or back again: the
/// sign is its own inverse.
fn natural(amount: Amount, sign: i64) -> Amount {
    Amount::from_minor(amount.minor().saturating_mul(sign))
}
