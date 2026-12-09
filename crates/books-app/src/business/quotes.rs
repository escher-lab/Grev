//! Quotes: sent with a number of their own, accepted or declined by the customer, and made into
//! a draft invoice once accepted. A quote posts nothing.
//!
//! A quote sent is issued, as an invoice is, so its lines and figures are fixed and its number
//! is given without gaps; undoing the send gives the number back. It is good until the date it
//! names, and reads as expired after it, without anything being written.

use books_domain::{InvoiceId, InvoiceLineId};
use books_store::{InvoiceLineRow, InvoiceRow};

use super::invoices::{corrupt, kind_of, state_of};
use crate::api::{CommandResult, Created, InvoiceKind, InvoiceRef, InvoiceState, IssuedQuote};
use crate::app::{App, Done, commands};
use crate::error::AppError;

impl App {
    /// Gives a draft quote its number, keeping its figures and both sides as they are today.
    pub(crate) fn issue_quote(&mut self, request: &InvoiceRef) -> Result<Done, AppError> {
        let quote = self.stored_quote(&request.id)?;
        if state_of(&quote)? != InvoiceState::Draft {
            return Err(AppError::InvoiceNotDraft {
                number: quote.number.clone(),
            });
        }
        let lines = self.store.read().invoice_lines(quote.id)?;
        let plan = self.plan_quote(&quote, &lines, self.environment.now())?;
        let detail = self.document_detail(&plan.invoice)?;
        let new = self.change(commands::QUOTE_ISSUE, &detail);
        let committed = self.store.write(&new, |writer| {
            for tax in &plan.taxes {
                writer.insert_invoice_tax(plan.invoice.id, tax)?;
            }
            writer.insert_invoice_snapshot(&plan.snapshot)?;
            writer.update_invoice(&plan.invoice)
        })?;
        Ok((
            CommandResult::QuoteIssued(IssuedQuote {
                id: plan.invoice.id.to_string(),
                number: plan.invoice.number.clone(),
            }),
            committed.change_set,
            committed.tables,
        ))
    }

    /// Records the customer's answer to a quote sent.
    pub(crate) fn answer_quote(
        &mut self,
        request: &InvoiceRef,
        accepted: bool,
    ) -> Result<Done, AppError> {
        let quote = self.stored_quote(&request.id)?;
        match state_of(&quote)? {
            InvoiceState::Issued => {}
            state => {
                return Err(AppError::QuoteNotOpen {
                    number: quote.number.clone(),
                    state: not_open(state),
                });
            }
        }
        let (state, command) = if accepted {
            (InvoiceState::Accepted, commands::QUOTE_ACCEPT)
        } else {
            (InvoiceState::Declined, commands::QUOTE_DECLINE)
        };
        let answered = InvoiceRow {
            state: state.code().to_owned(),
            ..quote.clone()
        };
        let detail = self.document_detail(&quote)?;
        let new = self.change(command, &detail);
        let committed = self
            .store
            .write(&new, |writer| writer.update_invoice(&answered))?;
        let id = Created {
            id: quote.id.to_string(),
        };
        Ok((
            if accepted {
                CommandResult::QuoteAccepted(id)
            } else {
                CommandResult::QuoteDeclined(id)
            },
            committed.change_set,
            committed.tables,
        ))
    }

    /// Makes a draft invoice from an accepted quote: its contact, currency, terms, references,
    /// notes, job and lines, dated today, naming the quote. A quote becomes one invoice at a
    /// time: another can be made once that one is deleted or cancelled.
    pub(crate) fn quote_to_invoice(&mut self, request: &InvoiceRef) -> Result<Done, AppError> {
        let quote = self.stored_quote(&request.id)?;
        match state_of(&quote)? {
            InvoiceState::Accepted => {}
            state => {
                return Err(AppError::QuoteNotOpen {
                    number: quote.number.clone(),
                    state: not_open(state),
                });
            }
        }
        let read = self.store.read();
        for made in read.invoices_from_quote(quote.id)? {
            if matches!(state_of(&made)?, InvoiceState::Draft | InvoiceState::Issued) {
                return Err(AppError::QuoteNotOpen {
                    number: quote.number.clone(),
                    state: "invoiced",
                });
            }
        }
        let party = read
            .party(quote.party)?
            .ok_or_else(|| corrupt(format!("contact {} is missing", quote.party)))?;
        let lines: Vec<InvoiceLineRow> = read
            .invoice_lines(quote.id)?
            .into_iter()
            .map(|line| InvoiceLineRow {
                id: InvoiceLineId::from_uuid(self.environment.new_uuid()),
                account: line.account.or(party.income_account),
                charges: None,
                charge_to: None,
                ..line
            })
            .collect();
        let mut invoice = InvoiceRow {
            id: InvoiceId::from_uuid(self.environment.new_uuid()),
            kind: InvoiceKind::Invoice.code().to_owned(),
            state: InvoiceState::Draft.code().to_owned(),
            date: self.local_today(),
            supply_date: None,
            due_date: None,
            account: None,
            txn: None,
            series: None,
            year: None,
            seq: None,
            number: String::new(),
            their_number: String::new(),
            credits: None,
            document: None,
            rate: None,
            created_at: self.environment.now(),
            issued_at: None,
            quote: Some(quote.id),
            schedule: None,
            repeat_issues: false,
            ..quote.clone()
        };
        let figures = self.work_out_document(&invoice, &lines)?.figures;
        invoice.net = figures.net;
        invoice.tax = figures.tax;
        invoice.rounding = figures.rounding;
        invoice.total = figures.total;
        let detail = self.document_detail(&quote)?;
        let new = self.change(commands::QUOTE_CONVERT, &detail);
        let committed = self.store.write(&new, |writer| {
            writer.insert_invoice(&invoice)?;
            writer.put_invoice_lines(invoice.id, &lines)
        })?;
        Ok((
            CommandResult::QuoteConverted(Created {
                id: invoice.id.to_string(),
            }),
            committed.change_set,
            committed.tables,
        ))
    }

    /// A quote by id or number.
    fn stored_quote(&self, reference: &str) -> Result<InvoiceRow, AppError> {
        let quote = self.find_invoice(reference)?;
        if kind_of(&quote)? != InvoiceKind::Quote {
            return Err(AppError::InvoiceKindWrong {
                wanted: "a quote",
                kind: "quote",
            });
        }
        Ok(quote)
    }
}

/// Why a quote in a state cannot be answered or invoiced, as a code.
const fn not_open(state: InvoiceState) -> &'static str {
    match state {
        InvoiceState::Draft => "draft",
        InvoiceState::Accepted => "accepted",
        InvoiceState::Declined | InvoiceState::Cancelled => "declined",
        InvoiceState::Issued => "sent",
    }
}
