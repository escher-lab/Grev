//! Schedules: transactions that repeat, and invoices. Making and changing them, entering or
//! skipping their dates, and what is due.
//!
//! A schedule that makes invoices has no splits of its own: a template names it, and each of
//! its dates makes an invoice from the template, issued or left as a draft, in the change set
//! that moves the schedule on.

use std::collections::HashMap;
use std::collections::hash_map::Entry;

use grev_domain::recurrence::End;
use grev_domain::{
    AccountId, Amount, CommodityId, Date, MonthDay, ReconcileState, Recurrence, Repeat, ScheduleId,
    ScheduleSplitId, Split, SplitId, Transaction, TransactionId, Weekend,
};
use grev_store::{InvoiceLineRow, InvoiceRow, ScheduleEntry, ScheduleRow, ScheduleSplitRow};
use jiff::ToSpan;
use uuid::Uuid;

use crate::accounts::AccountIndex;
use crate::actions::{parse_date, tidy, validate};
use crate::api::{
    CommandResult, CommodityView, Counted, Created, DueDate, EditSchedule, EnteredSchedules,
    Frequency, InvoiceKind, RepeatView, ScheduleDatesQuery, ScheduleDatesView, ScheduleDay,
    ScheduleEntryKind, ScheduleInput, ScheduleInvoice, ScheduleRef, ScheduleSplitView,
    ScheduleView, ScheduledDate, ScheduledDates, SchedulesView, WeekendRule,
};
use crate::app::{App, Done, commands};
use crate::business::{IssuePlan, NewOwed, Taken, Told, write_issue};
use crate::error::AppError;

/// The most dates of one schedule entered or listed at once. A daily schedule left for
/// years stops here, and the rest wait for the next time.
const MOST_AT_ONCE: u32 = 400;

/// How far ahead the screen looks for what comes soon.
const SOON_DAYS: i64 = 30;

impl App {
    /// Every schedule, with what is due and what comes soon.
    pub fn schedules_view(&self, day: &ScheduleDay) -> Result<SchedulesView, AppError> {
        let today = self.today(day)?;
        let soon = today.checked_add(SOON_DAYS.days()).unwrap_or(today);
        let index = AccountIndex::load(self.store.read())?;
        let rows = self.store.read().schedules()?;

        let mut schedules = Vec::with_capacity(rows.len());
        let mut due = Vec::new();
        let mut upcoming = 0_u32;
        let mut active = 0_u32;
        for row in &rows {
            schedules.push(self.schedule_view(&index, row)?);
            if !row.enabled || row.next().is_none() {
                continue;
            }
            active += 1;
            let horizon = due_by(today, row.days_ahead);
            for date in dates_from(row).take_while(|date| *date <= horizon.max(soon)) {
                if date <= horizon {
                    due.push(DueDate {
                        schedule_id: row.id.to_string(),
                        date: date.to_string(),
                        automatic: row.entry == ScheduleEntry::Automatic,
                    });
                } else if date <= soon {
                    upcoming += 1;
                }
            }
        }
        due.sort_by(|a, b| a.date.cmp(&b.date));

        Ok(SchedulesView {
            today: today.to_string(),
            schedules,
            due,
            upcoming,
            active,
        })
    }

    /// How many dates are due today, by the computer's clock, of schedules that ask first
    /// and of those entered without asking.
    pub(crate) fn due_counts(&self) -> Result<DueCounts, AppError> {
        let today = self.today(&ScheduleDay::default())?;
        let mut counts = DueCounts::default();
        for row in self.store.read().schedules()? {
            if !row.enabled {
                continue;
            }
            let horizon = due_by(today, row.days_ahead);
            let due = dates_from(&row).take_while(|date| *date <= horizon).count() as u32;
            match row.entry {
                ScheduleEntry::Ask => counts.ask += due,
                ScheduleEntry::Automatic => counts.automatic += due,
            }
        }
        Ok(counts)
    }

    /// The next dates a way of repeating gives: from its first date for a new schedule, and
    /// for one being changed, from after the last date it has entered or skipped.
    pub fn schedule_dates(
        &self,
        query: &ScheduleDatesQuery,
    ) -> Result<ScheduleDatesView, AppError> {
        let recurrence = recurrence_of(&query.starts_on, &query.repeat)?;
        let done = match &query.schedule {
            Some(id) => carried(&self.stored_schedule(id.trim().parse()?)?, &recurrence),
            None => 0,
        };
        Ok(ScheduleDatesView {
            dates: (done..done.saturating_add(u32::from(query.count.min(24))))
                .map_while(|index| recurrence.occurrence(index))
                .map(|date| date.to_string())
                .collect(),
        })
    }

    pub(crate) fn create_schedule(&mut self, input: &ScheduleInput) -> Result<Done, AppError> {
        let id = ScheduleId::from_uuid(self.environment.new_uuid());
        let row = self.schedule_row(id, input, None)?;
        let new = self.change(commands::SCHEDULE_CREATE, &row.description);
        let committed = self
            .store
            .write(&new, |writer| writer.insert_schedule(&row))?;
        Ok((
            CommandResult::ScheduleCreated(Created { id: id.to_string() }),
            committed.change_set,
            committed.tables,
        ))
    }

    pub(crate) fn edit_schedule(&mut self, request: &EditSchedule) -> Result<Done, AppError> {
        let id: ScheduleId = request.id.trim().parse()?;
        let existing = self.stored_schedule(id)?;
        // A schedule that makes invoices has no splits: only when, and how, it makes them
        // changes here.
        let row = if self.store.read().template_of_schedule(id)?.is_some() {
            let input = &request.schedule;
            let recurrence = recurrence_of(&input.starts_on, &input.repeat)?;
            let description = input.description.trim();
            ScheduleRow {
                description: if description.is_empty() {
                    existing.description.clone()
                } else {
                    description.to_owned()
                },
                done: carried(&existing, &recurrence),
                recurrence,
                entry: match input.entry {
                    ScheduleEntryKind::Automatic => ScheduleEntry::Automatic,
                    ScheduleEntryKind::Ask => ScheduleEntry::Ask,
                },
                days_ahead: input.days_ahead.min(366),
                enabled: input.enabled,
                ..existing.clone()
            }
        } else {
            self.schedule_row(id, &request.schedule, Some(&existing))?
        };
        let new = self.change(commands::SCHEDULE_EDIT, &row.description);
        let committed = self
            .store
            .write(&new, |writer| writer.update_schedule(&row))?;
        Ok((
            CommandResult::ScheduleEdited(Created { id: id.to_string() }),
            committed.change_set,
            committed.tables,
        ))
    }

    pub(crate) fn delete_schedule(&mut self, request: &ScheduleRef) -> Result<Done, AppError> {
        let id: ScheduleId = request.id.trim().parse()?;
        let existing = self.stored_schedule(id)?;
        // A template goes with its schedule; the invoices it made stay.
        let template = self.store.read().template_of_schedule(id)?;
        let new = self.change(commands::SCHEDULE_DELETE, &existing.description);
        let committed = self.store.write(&new, |writer| {
            if let Some(template) = &template {
                writer.delete_invoice(template.id)?;
            }
            writer.delete_schedule(id)
        })?;
        Ok((
            CommandResult::ScheduleDeleted(Created { id: id.to_string() }),
            committed.change_set,
            committed.tables,
        ))
    }

    pub(crate) fn enter_scheduled(&mut self, request: &ScheduledDates) -> Result<Done, AppError> {
        let (entered, change_set, tables) = self.settle(&request.items, Settle::Enter)?;
        Ok((CommandResult::ScheduledEntered(entered), change_set, tables))
    }

    pub(crate) fn skip_scheduled(&mut self, request: &ScheduledDates) -> Result<Done, AppError> {
        let (entered, change_set, tables) = self.settle(&request.items, Settle::Skip)?;
        Ok((
            CommandResult::ScheduledSkipped(Counted {
                count: entered.count,
            }),
            change_set,
            tables,
        ))
    }

    /// Enters every due date of every schedule entered without asking, in one change set.
    pub(crate) fn enter_due_schedules(&mut self, day: &ScheduleDay) -> Result<Done, AppError> {
        let today = self.today(day)?;
        let mut items = Vec::new();
        for row in self.store.read().schedules()? {
            if !row.enabled || row.entry != ScheduleEntry::Automatic {
                continue;
            }
            let horizon = due_by(today, row.days_ahead);
            for date in dates_from(&row).take_while(|date| *date <= horizon) {
                items.push(ScheduledDate {
                    schedule: row.id.to_string(),
                    date: date.to_string(),
                    amounts: None,
                });
            }
        }
        if items.is_empty() {
            return Ok((
                CommandResult::DueSchedulesEntered(EnteredSchedules::default()),
                None,
                Vec::new(),
            ));
        }
        let (entered, change_set, tables) = self.settle(&items, Settle::EnterDue)?;
        Ok((
            CommandResult::DueSchedulesEntered(entered),
            change_set,
            tables,
        ))
    }

    /// Enters or skips dates, each the next of its schedule, in one change set. A date of a
    /// schedule that makes invoices makes one from its template: issued where the template
    /// says so and it can be, and otherwise left as a draft.
    fn settle(
        &mut self,
        items: &[ScheduledDate],
        how: Settle,
    ) -> Result<
        (
            EnteredSchedules,
            Option<grev_store::ChangeSetRecord>,
            Vec<String>,
        ),
        AppError,
    > {
        let index = AccountIndex::load(self.store.read())?;
        let now = self.environment.now();
        let mut schedules: HashMap<ScheduleId, ScheduleRow> = HashMap::new();
        let mut templates: HashMap<ScheduleId, Option<InvoiceRow>> = HashMap::new();
        let mut order: Vec<ScheduleId> = Vec::new();
        let mut transactions = Vec::new();
        let mut invoices: Vec<(InvoiceRow, Vec<InvoiceLineRow>, Option<IssuePlan>)> = Vec::new();
        let mut taken: Vec<Taken> = Vec::new();
        let mut planned: Vec<NewOwed> = Vec::new();
        for item in items {
            let id: ScheduleId = item.schedule.trim().parse()?;
            if let Entry::Vacant(vacant) = schedules.entry(id) {
                vacant.insert(self.stored_schedule(id)?);
                templates.insert(id, self.store.read().template_of_schedule(id)?);
                order.push(id);
            }
            let Some(schedule) = schedules.get_mut(&id) else {
                unreachable!("the schedule was just read");
            };
            let date = parse_date(&item.date)?;
            let Some(next) = schedule.next() else {
                return Err(AppError::ScheduleEnded {
                    description: schedule.description.clone(),
                });
            };
            if next != date {
                return Err(AppError::ScheduleNotNext {
                    description: schedule.description.clone(),
                    date: date.to_string(),
                    next: next.to_string(),
                });
            }
            if how != Settle::Skip {
                match templates.get(&id).and_then(Option::as_ref) {
                    Some(template) => {
                        // An invoice's amounts come from its template's lines, never typed here.
                        if item.amounts.is_some() {
                            return Err(AppError::ScheduleAmounts {
                                description: schedule.description.clone(),
                                expected: 0,
                            });
                        }
                        let (draft, lines) = self.invoice_from_template(template, date)?;
                        let plan = if template.repeat_issues {
                            let told = Told {
                                taken: &taken,
                                planned: &planned,
                                ..Told::default()
                            };
                            match self.plan_issue_told(&draft, &lines, now, &told) {
                                Ok(plan) => {
                                    taken.extend(Taken::of(&plan.invoice));
                                    planned.extend(plan.new_account.clone());
                                    Some(plan)
                                }
                                // What the store cannot read stops everything; what the invoice
                                // lacks leaves it as a draft, to be put right and issued.
                                Err(AppError::Store(error)) => return Err(AppError::Store(error)),
                                Err(_) => None,
                            }
                        } else {
                            None
                        };
                        invoices.push((draft, lines, plan));
                    }
                    None => {
                        let amounts =
                            self.amounts_for(&index, schedule, item.amounts.as_deref())?;
                        transactions
                            .push(self.scheduled_transaction(&index, schedule, date, &amounts)?);
                    }
                }
            }
            schedule.done += 1;
        }

        let count = u32::try_from(items.len()).unwrap_or(u32::MAX);
        let issued = invoices
            .iter()
            .filter(|(_, _, plan)| plan.is_some())
            .count();
        let entered = EnteredSchedules {
            count,
            invoices: u32::try_from(issued).unwrap_or(u32::MAX),
            drafts: u32::try_from(invoices.len() - issued).unwrap_or(u32::MAX),
        };
        let detail = match (how, items.len(), order.as_slice()) {
            // Dates entered because they fell due are counted, however few they are.
            (Settle::EnterDue, _, _) => count.to_string(),
            (_, 1, [only]) => schedules[only].description.clone(),
            _ => count.to_string(),
        };
        let command = match (how, items.len()) {
            (Settle::Enter, 1) => commands::SCHEDULE_ENTER,
            (Settle::Enter, _) => commands::SCHEDULE_ENTER_MANY,
            (Settle::Skip, 1) => commands::SCHEDULE_SKIP,
            (Settle::Skip, _) => commands::SCHEDULE_SKIP_MANY,
            (Settle::EnterDue, _) => commands::SCHEDULE_ENTER_DUE,
        };
        let new = self.change(command, &detail);
        let entered_at = new.stamp.at;
        let committed = self.store.write(&new, |writer| {
            for transaction in &transactions {
                writer.insert_transaction(transaction, entered_at)?;
            }
            // Each invoice is written as a draft with its lines, then issued, so that undo
            // takes the issue back before the draft.
            for (draft, lines, plan) in &invoices {
                writer.insert_invoice(draft)?;
                writer.put_invoice_lines(draft.id, lines)?;
                if let Some(plan) = plan {
                    write_issue(writer, plan, entered_at)?;
                }
            }
            for id in &order {
                writer.advance_schedule(*id, &schedules[id])?;
            }
            Ok::<_, AppError>(())
        })?;
        Ok((entered, committed.change_set, committed.tables))
    }

    /// The amounts to enter a date with: those given, or the schedule's own.
    fn amounts_for(
        &self,
        index: &AccountIndex,
        schedule: &ScheduleRow,
        given: Option<&[String]>,
    ) -> Result<Vec<Amount>, AppError> {
        let Some(given) = given else {
            return Ok(schedule.splits.iter().map(|split| split.amount).collect());
        };
        if given.len() != schedule.splits.len() {
            return Err(AppError::ScheduleAmounts {
                description: schedule.description.clone(),
                expected: schedule.splits.len(),
            });
        }
        let scale = index.commodity(schedule.currency)?.scale;
        given
            .iter()
            .map(|text| Ok(Amount::parse_decimal(text.trim(), scale)?))
            .collect()
    }

    /// The transaction one date of a schedule makes.
    fn scheduled_transaction(
        &self,
        index: &AccountIndex,
        schedule: &ScheduleRow,
        date: Date,
        amounts: &[Amount],
    ) -> Result<Transaction, AppError> {
        let currency = index.commodity(schedule.currency)?.clone();
        let transaction = Transaction {
            id: TransactionId::from_uuid(self.environment.new_uuid()),
            post_date: date,
            currency: schedule.currency,
            description: schedule.description.clone(),
            number: schedule.number.clone(),
            notes: schedule.notes.clone(),
            splits: schedule
                .splits
                .iter()
                .zip(amounts)
                .map(|(split, amount)| Split {
                    id: SplitId::from_uuid(self.environment.new_uuid()),
                    account: split.account,
                    value: *amount,
                    quantity: *amount,
                    memo: split.memo.clone(),
                    action: String::new(),
                    reconcile: ReconcileState::Unreconciled,
                })
                .collect(),
        };
        // One brought in from GnuCash may name a hidden account, and goes on as it was.
        let kept: Vec<AccountId> = schedule.splits.iter().map(|split| split.account).collect();
        validate(&transaction, index, &currency, &kept)?;
        Ok(transaction)
    }

    /// A schedule as given, checked: its description, its splits in one currency adding up
    /// to nothing, and how it repeats. Changing one keeps the dates it has done done.
    fn schedule_row(
        &self,
        id: ScheduleId,
        input: &ScheduleInput,
        existing: Option<&ScheduleRow>,
    ) -> Result<ScheduleRow, AppError> {
        let description = input.description.trim().to_owned();
        if description.is_empty() {
            return Err(AppError::ScheduleDescriptionRequired);
        }
        if input.splits.len() < 2 {
            return Err(AppError::ScheduleSplitsRequired);
        }
        let book = self.book()?;
        let index = AccountIndex::load(self.store.read())?;
        let currency: CommodityId = match input.currency.as_deref().map(str::trim) {
            None | Some("") => existing.map_or(book.base_currency, |old| old.currency),
            Some(code) => {
                self.find_commodity(code)?
                    .ok_or_else(|| AppError::CommodityNotFound {
                        code: code.to_owned(),
                    })?
                    .id
            }
        };
        let commodity = index.commodity(currency)?.clone();

        let mut splits = Vec::with_capacity(input.splits.len());
        for split in &input.splits {
            let row = index.resolve(&split.account)?;
            if row.account.commodity != currency {
                return Err(AppError::ScheduleOtherCommodity {
                    account: index.path_of(row.account.id).unwrap_or_default().to_owned(),
                });
            }
            let kept = split
                .id
                .as_deref()
                .map(|text| text.trim().parse::<ScheduleSplitId>())
                .transpose()?
                .filter(|id| {
                    existing.is_some_and(|old| old.splits.iter().any(|split| split.id == *id))
                });
            splits.push(ScheduleSplitRow {
                id: kept.unwrap_or_else(|| ScheduleSplitId::from_uuid(self.environment.new_uuid())),
                account: row.account.id,
                amount: Amount::parse_decimal(split.amount.trim(), commodity.scale)?,
                memo: split.memo.clone().unwrap_or_default().trim().to_owned(),
            });
        }

        let recurrence = recurrence_of(&input.starts_on, &input.repeat)?;
        let row = ScheduleRow {
            id,
            description,
            number: tidy(input.number.clone()),
            notes: input.notes.clone().unwrap_or_default(),
            currency,
            done: existing.map_or(0, |old| carried(old, &recurrence)),
            recurrence,
            entry: match input.entry {
                ScheduleEntryKind::Automatic => ScheduleEntry::Automatic,
                ScheduleEntryKind::Ask => ScheduleEntry::Ask,
            },
            days_ahead: input.days_ahead.min(366),
            enabled: input.enabled,
            splits,
        };
        // Its transactions must keep the ledger's rules: checked once here, on a sample.
        let sample = Transaction {
            id: TransactionId::from_uuid(Uuid::nil()),
            post_date: row.recurrence.start(),
            currency,
            description: row.description.clone(),
            number: None,
            notes: String::new(),
            splits: row
                .splits
                .iter()
                .zip(1_u128..)
                .map(|(split, number)| Split {
                    id: SplitId::from_uuid(Uuid::from_u128(number)),
                    account: split.account,
                    value: split.amount,
                    quantity: split.amount,
                    memo: String::new(),
                    action: String::new(),
                    reconcile: ReconcileState::Unreconciled,
                })
                .collect(),
        };
        // A closed account it has already may stay, unless the schedule is being switched on.
        let kept: Vec<AccountId> = existing
            .filter(|old| old.enabled || !row.enabled)
            .map(|old| old.splits.iter().map(|split| split.account).collect())
            .unwrap_or_default();
        validate(&sample, &index, &commodity, &kept)?;
        Ok(row)
    }

    pub(crate) fn stored_schedule(&self, id: ScheduleId) -> Result<ScheduleRow, AppError> {
        self.store
            .read()
            .schedule(id)?
            .ok_or_else(|| AppError::ScheduleNotFound { id: id.to_string() })
    }

    /// The day schedules are counted from: the one given, or today by the computer's clock.
    pub(crate) fn today(&self, day: &ScheduleDay) -> Result<Date, AppError> {
        match day.today.as_deref().map(str::trim) {
            Some(text) if !text.is_empty() => parse_date(text),
            _ => Ok(self.local_today()),
        }
    }
}

/// How many dates are due, by how they are entered.
#[derive(Clone, Copy, Default)]
pub(crate) struct DueCounts {
    pub(crate) ask: u32,
    pub(crate) automatic: u32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Settle {
    Enter,
    Skip,
    /// Entered because they fell due, without asking.
    EnterDue,
}

/// The date a schedule's next date falls due by: today and the days ahead it asks for.
fn due_by(today: Date, days_ahead: u16) -> Date {
    today
        .checked_add(i64::from(days_ahead).days())
        .unwrap_or(today)
}

/// A schedule's dates from its next on, a limited number of them.
fn dates_from(row: &ScheduleRow) -> impl Iterator<Item = Date> + '_ {
    (row.done..row.done.saturating_add(MOST_AT_ONCE))
        .map_while(|index| row.recurrence.occurrence(index))
}

/// How many of a changed schedule's dates count as done: every one up to the last date the
/// old one had entered or skipped.
pub(crate) fn carried(old: &ScheduleRow, new: &Recurrence) -> u32 {
    if old.done == 0 {
        return 0;
    }
    match old.recurrence.occurrence(old.done - 1) {
        Some(last_done) => new.count_through(last_done),
        None => old.done,
    }
}

/// A way of repeating as the interface gives it.
pub(crate) fn recurrence_of(starts_on: &str, repeat: &RepeatView) -> Result<Recurrence, AppError> {
    let start = parse_date(starts_on)?;
    let interval = repeat.interval;
    let pattern = match repeat.every {
        Frequency::Once => Repeat::Once,
        Frequency::Daily => Repeat::Days { interval },
        Frequency::Weekly => Repeat::Weeks { interval },
        Frequency::Monthly => Repeat::Months {
            interval,
            day: repeat.month_day.map_or(MonthDay::Last, MonthDay::Day),
        },
        Frequency::Yearly => Repeat::Years { interval },
    };
    let end = match (repeat.times, repeat.ends_on.as_deref().map(str::trim)) {
        (Some(times), _) => End::After(times),
        (None, Some(date)) if !date.is_empty() => End::On(parse_date(date)?),
        _ => End::Never,
    };
    let weekend = match repeat.weekend {
        WeekendRule::Keep => Weekend::Keep,
        WeekendRule::Before => Weekend::Before,
        WeekendRule::After => Weekend::After,
    };
    Ok(Recurrence::new(start, pattern, weekend, end)?)
}

/// A way of repeating as the interface shows it.
pub(crate) fn repeat_view(recurrence: &Recurrence) -> RepeatView {
    let (every, interval, month_day) = match recurrence.repeat() {
        Repeat::Once => (Frequency::Once, 1, None),
        Repeat::Days { interval } => (Frequency::Daily, interval, None),
        Repeat::Weeks { interval } => (Frequency::Weekly, interval, None),
        Repeat::Months { interval, day } => (
            Frequency::Monthly,
            interval,
            match day {
                MonthDay::Day(day) => Some(day),
                MonthDay::Last => None,
            },
        ),
        Repeat::Years { interval } => (Frequency::Yearly, interval, None),
    };
    let (times, ends_on) = match recurrence.end() {
        End::Never => (None, None),
        End::After(times) => (Some(times), None),
        End::On(date) => (None, Some(date.to_string())),
    };
    RepeatView {
        every,
        interval,
        month_day,
        weekend: match recurrence.weekend() {
            Weekend::Keep => WeekendRule::Keep,
            Weekend::Before => WeekendRule::Before,
            Weekend::After => WeekendRule::After,
        },
        times,
        ends_on,
    }
}

impl App {
    /// A schedule as the screens show it. One that makes invoices shows its template's total
    /// and contact.
    pub(crate) fn schedule_view(
        &self,
        index: &AccountIndex,
        row: &ScheduleRow,
    ) -> Result<ScheduleView, AppError> {
        let commodity = index.commodity(row.currency)?;
        let scale = commodity.scale;
        let read = self.store.read();
        let template = read.template_of_schedule(row.id)?;
        let moved = match &template {
            Some(template) => template.total,
            None => row
                .splits
                .iter()
                .filter(|split| split.amount.minor() > 0)
                .fold(0_i64, |sum, split| sum.saturating_add(split.amount.minor())),
        };
        let invoice = match &template {
            Some(template) => Some(ScheduleInvoice {
                template: template.id.to_string(),
                contact: template.party.to_string(),
                contact_name: read
                    .party(template.party)?
                    .map(|party| party.name)
                    .unwrap_or_default(),
                issues: template.repeat_issues,
                makes: self.owed_account_to_make(
                    index,
                    InvoiceKind::Invoice.account_role(),
                    index.commodity(template.currency)?,
                    template.party,
                )?,
            }),
            None => None,
        };
        let mut splits = Vec::with_capacity(row.splits.len());
        for split in &row.splits {
            splits.push(ScheduleSplitView {
                id: split.id.to_string(),
                account: index.account_ref(split.account)?,
                amount: split.amount.to_decimal(scale),
                memo: split.memo.clone(),
            });
        }
        Ok(ScheduleView {
            id: row.id.to_string(),
            description: row.description.clone(),
            number: row.number.clone(),
            notes: row.notes.clone(),
            currency: CommodityView::from(commodity),
            splits,
            starts_on: row.recurrence.start().to_string(),
            repeat: repeat_view(&row.recurrence),
            next: row.next().map(|date| date.to_string()),
            done: row.done,
            times_left: match row.recurrence.end() {
                End::After(times) => Some(times.saturating_sub(row.done)),
                _ => None,
            },
            entry: match row.entry {
                ScheduleEntry::Automatic => ScheduleEntryKind::Automatic,
                ScheduleEntry::Ask => ScheduleEntryKind::Ask,
            },
            days_ahead: row.days_ahead,
            enabled: row.enabled,
            amount: Amount::from_minor(moved).to_decimal(scale),
            invoice,
        })
    }
}
