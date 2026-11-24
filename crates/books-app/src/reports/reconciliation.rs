//! The reconciliation report: one reconciliation of an account set out. What the statement
//! covered, line by line; what was not yet on it on its date; and how its balance comes to the
//! book's balance on that date, so that a reconciliation can be checked, or shown to someone,
//! long after it was done.

use books_domain::{AccountId, Amount, ReconciliationId, Scale};
use books_store::ReportedSplit;

use crate::accounts::AccountIndex;
use crate::api::{
    AccountRef, ReconciledLine, ReconciliationChoice, ReconciliationReport,
    ReconciliationReportQuery, ReconciliationReportView,
};
use crate::app::App;
use crate::error::AppError;

/// An amount as the account reads it: its own sign turned for one read as credits.
fn natural(raw: i64, sign: i64, scale: Scale) -> String {
    Amount::from_minor(raw.saturating_mul(sign)).to_decimal(scale)
}

fn line(split: &ReportedSplit, sign: i64, scale: Scale) -> ReconciledLine {
    ReconciledLine {
        transaction_id: split.transaction.to_string(),
        date: split.post_date.to_string(),
        number: split.number.clone(),
        description: split.description.clone(),
        memo: split.memo.clone(),
        amount: natural(split.quantity.minor(), sign, scale),
        reconciled_on: split.reconciled_on.map(|date| date.to_string()),
    }
}

impl App {
    /// One reconciliation of an account, set out.
    pub fn reconciliation_report(
        &self,
        query: &ReconciliationReportQuery,
    ) -> Result<ReconciliationReportView, AppError> {
        let index = AccountIndex::load(self.store.read())?;
        let read = self.store.read();

        let reconciled = read.reconciled_accounts()?;
        let ordered: Vec<AccountId> = index
            .in_order()
            .into_iter()
            .map(|(row, _)| row.account.id)
            .filter(|id| reconciled.contains(id))
            .collect();
        let accounts: Vec<AccountRef> = ordered
            .iter()
            .map(|id| index.account_ref(*id))
            .collect::<Result<_, _>>()?;

        let account = match query.account.as_deref().map(str::trim) {
            Some(reference) if !reference.is_empty() => Some(index.resolve(reference)?.account.id),
            _ => ordered.first().copied(),
        };
        let Some(account) = account else {
            return Ok(ReconciliationReportView {
                accounts,
                account: None,
                reconciliations: Vec::new(),
                report: None,
            });
        };
        let row = index
            .get(account)
            .ok_or_else(|| AppError::AccountNotFound {
                reference: account.to_string(),
            })?;
        let sign = row.account.kind.natural_sign();
        let scale = index.commodity(row.account.commodity)?.scale;

        // Latest first, each with what still stands of it.
        let summaries = read.reconciliations(account)?;
        let reconciliations = summaries
            .iter()
            .map(|summary| ReconciliationChoice {
                id: summary.row.id.to_string(),
                statement_date: summary.row.statement_date.to_string(),
                closing: natural(summary.row.closing_balance.minor(), sign, scale),
                changed: summary.changed(),
            })
            .collect();
        let chosen = match query.reconciliation.as_deref().map(str::trim) {
            Some(id) if !id.is_empty() => {
                let not_found = || AppError::ReconciliationNotFound { id: id.to_owned() };
                let wanted: ReconciliationId = id.parse().map_err(|_| not_found())?;
                Some(
                    summaries
                        .iter()
                        .find(|summary| summary.row.id == wanted)
                        .ok_or_else(not_found)?,
                )
            }
            _ => summaries.first(),
        };
        let Some(summary) = chosen else {
            return Ok(ReconciliationReportView {
                accounts,
                account: Some(index.account_ref(account)?),
                reconciliations,
                report: None,
            });
        };

        let reconciliation = &summary.row;
        let covered = read.covered_splits(reconciliation)?;
        let outstanding = read.outstanding_splits(reconciliation)?;
        let booked_later = read.covered_after(reconciliation)?.minor();
        let book = read
            .balance_on(account, reconciliation.statement_date)?
            .minor();
        // Everything as the account reads.
        let sum = |splits: &[ReportedSplit], adds: bool| -> i64 {
            splits
                .iter()
                .map(|split| split.quantity.minor().saturating_mul(sign))
                .filter(|amount| if adds { *amount > 0 } else { *amount < 0 })
                .fold(0_i64, i64::saturating_add)
        };
        let added = sum(&covered, true);
        let taken_off = sum(&covered, false);
        let outstanding_added = sum(&outstanding, true);
        let outstanding_taken_off = sum(&outstanding, false);
        let booked_later = booked_later.saturating_mul(sign).saturating_neg();
        let book = book.saturating_mul(sign);
        let closing = reconciliation.closing_balance.minor().saturating_mul(sign);
        // The statement's balance, with what the book had that the statement did not yet, and
        // less what the statement had that the book dates later, is the book's balance.
        let difference = closing
            .saturating_add(outstanding_added)
            .saturating_add(outstanding_taken_off)
            .saturating_add(booked_later)
            .saturating_sub(book);
        let shown = |amount: i64| Amount::from_minor(amount).to_decimal(scale);
        let document = match reconciliation.document_id {
            Some(id) => read.document(id)?,
            None => None,
        };

        Ok(ReconciliationReportView {
            accounts,
            account: Some(index.account_ref(account)?),
            reconciliations,
            report: Some(ReconciliationReport {
                id: reconciliation.id.to_string(),
                statement_date: reconciliation.statement_date.to_string(),
                opening: natural(reconciliation.opening_balance.minor(), sign, scale),
                closing: shown(closing),
                added: shown(added),
                taken_off: shown(taken_off),
                covered: covered
                    .iter()
                    .map(|split| line(split, sign, scale))
                    .collect(),
                outstanding: outstanding
                    .iter()
                    .map(|split| line(split, sign, scale))
                    .collect(),
                outstanding_added: shown(outstanding_added),
                outstanding_taken_off: shown(outstanding_taken_off),
                booked_later: shown(booked_later),
                book_balance: shown(book),
                difference: shown(difference),
                changed: summary.changed(),
                finished_at: reconciliation.finished_at.to_string(),
                finished_by: reconciliation.finished_by.clone(),
                statement_file: summary.statement_file.clone(),
                document: document.as_ref().map(crate::documents::summary),
            }),
        })
    }
}
