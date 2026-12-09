//! Repeating invoices: a template of an invoice, which a schedule makes an invoice from on
//! each of its dates, issued at once or left as a draft to look over first.
//!
//! The schedule is an ordinary one with no splits of its own; the template names it. Making
//! an invoice moves the schedule on in the same change set, so undoing the one undoes both.

use books_domain::{Date, InvoiceId, InvoiceLineId, Recurrence, ScheduleId};
use books_store::{InvoiceLineRow, InvoiceRow, ScheduleEntry, ScheduleRow};

use super::invoices::{corrupt, kind_of};
use crate::api::{
    CommandResult, InvoiceKind, InvoiceState, RepeatInvoice, RepeatView, RepeatedInvoice,
    ScheduleEntryKind,
};
use crate::app::{App, Done, commands};
use crate::error::AppError;
use crate::schedules::{carried, recurrence_of};

impl App {
    /// Makes an invoice repeat, from a template of it; or, given a template, changes when and
    /// how its invoices are made.
    pub(crate) fn repeat_invoice(&mut self, request: &RepeatInvoice) -> Result<Done, AppError> {
        let source = self.find_invoice(&request.id)?;
        let kind = kind_of(&source)?;
        let recurrence = self.repeat_recurrence(&source, kind, request)?;
        let entry = match request.entry {
            ScheduleEntryKind::Automatic => ScheduleEntry::Automatic,
            ScheduleEntryKind::Ask => ScheduleEntry::Ask,
        };
        let read = self.store.read();
        let party = read
            .party(source.party)?
            .ok_or_else(|| corrupt(format!("contact {} is missing", source.party)))?;
        match kind {
            InvoiceKind::Template => {
                let schedule_id = source
                    .schedule
                    .ok_or_else(|| corrupt(format!("template {} has no schedule", source.id)))?;
                let existing = self.stored_schedule(schedule_id)?;
                let schedule = ScheduleRow {
                    done: carried(&existing, &recurrence),
                    recurrence,
                    entry,
                    days_ahead: request.days_ahead.min(366),
                    enabled: request.enabled,
                    ..existing
                };
                let template = InvoiceRow {
                    date: schedule.recurrence.start(),
                    repeat_issues: request.issue,
                    ..source.clone()
                };
                let new = self.change(commands::INVOICE_REPEAT, &party.name);
                let committed = self.store.write(&new, |writer| {
                    writer.update_schedule(&schedule)?;
                    writer.update_invoice(&template)
                })?;
                Ok((
                    CommandResult::InvoiceRepeated(RepeatedInvoice {
                        schedule: schedule.id.to_string(),
                        template: template.id.to_string(),
                    }),
                    committed.change_set,
                    committed.tables,
                ))
            }
            InvoiceKind::Invoice => {
                let schedule = ScheduleRow {
                    id: ScheduleId::from_uuid(self.environment.new_uuid()),
                    description: party.name.clone(),
                    number: None,
                    notes: String::new(),
                    currency: source.currency,
                    done: 0,
                    recurrence,
                    entry,
                    days_ahead: request.days_ahead.min(366),
                    enabled: request.enabled,
                    splits: Vec::new(),
                };
                let lines = self.lines_copied(&read.invoice_lines(source.id)?);
                let mut template = InvoiceRow {
                    id: InvoiceId::from_uuid(self.environment.new_uuid()),
                    kind: InvoiceKind::Template.code().to_owned(),
                    state: InvoiceState::Draft.code().to_owned(),
                    date: schedule.recurrence.start(),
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
                    quote: None,
                    schedule: Some(schedule.id),
                    repeat_issues: request.issue,
                    ..source.clone()
                };
                let figures = self.work_out_document(&template, &lines)?.figures;
                template.net = figures.net;
                template.tax = figures.tax;
                template.rounding = figures.rounding;
                template.total = figures.total;
                let new = self.change(commands::INVOICE_REPEAT, &party.name);
                let committed = self.store.write(&new, |writer| {
                    writer.insert_schedule(&schedule)?;
                    writer.insert_invoice(&template)?;
                    writer.put_invoice_lines(template.id, &lines)
                })?;
                Ok((
                    CommandResult::InvoiceRepeated(RepeatedInvoice {
                        schedule: schedule.id.to_string(),
                        template: template.id.to_string(),
                    }),
                    committed.change_set,
                    committed.tables,
                ))
            }
            _ => Err(AppError::InvoiceKindWrong {
                wanted: "an invoice",
                kind: kind.code(),
            }),
        }
    }

    /// When a repeating invoice's dates fall: from the first date asked for; or else, for an
    /// invoice, one period after its own date, and for a template, where its schedule starts.
    fn repeat_recurrence(
        &self,
        source: &InvoiceRow,
        kind: InvoiceKind,
        request: &RepeatInvoice,
    ) -> Result<Recurrence, AppError> {
        let typed = request.starts_on.trim();
        if !typed.is_empty() {
            return recurrence_of(typed, &request.repeat);
        }
        let start = match (kind, source.schedule) {
            (InvoiceKind::Template, Some(schedule)) => {
                self.stored_schedule(schedule)?.recurrence.start()
            }
            _ => {
                let unending = RepeatView {
                    times: None,
                    ends_on: None,
                    ..request.repeat.clone()
                };
                recurrence_of(&source.date.to_string(), &unending)?
                    .occurrence(1)
                    .unwrap_or(source.date)
            }
        };
        recurrence_of(&start.to_string(), &request.repeat)
    }

    /// The invoice a template makes on a date, as a draft: its own lines, and its due date
    /// from its terms.
    pub(crate) fn invoice_from_template(
        &self,
        template: &InvoiceRow,
        date: Date,
    ) -> Result<(InvoiceRow, Vec<InvoiceLineRow>), AppError> {
        let lines = self.lines_copied(&self.store.read().invoice_lines(template.id)?);
        let mut invoice = InvoiceRow {
            id: InvoiceId::from_uuid(self.environment.new_uuid()),
            kind: InvoiceKind::Invoice.code().to_owned(),
            state: InvoiceState::Draft.code().to_owned(),
            date,
            supply_date: None,
            due_date: None,
            created_at: self.environment.now(),
            schedule: None,
            repeat_issues: false,
            ..template.clone()
        };
        let figures = self.work_out_document(&invoice, &lines)?.figures;
        invoice.net = figures.net;
        invoice.tax = figures.tax;
        invoice.rounding = figures.rounding;
        invoice.total = figures.total;
        Ok((invoice, lines))
    }

    /// Lines copied to another document: each its own, and charging no cost on.
    fn lines_copied(&self, lines: &[InvoiceLineRow]) -> Vec<InvoiceLineRow> {
        lines
            .iter()
            .map(|line| InvoiceLineRow {
                id: InvoiceLineId::from_uuid(self.environment.new_uuid()),
                charges: None,
                charge_to: None,
                ..line.clone()
            })
            .collect()
    }
}
