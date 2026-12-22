//! Jobs: pieces of work for a customer, or with a supplier, that documents and their lines are
//! for; and the costs of bills and vouchers waiting to be charged on to customers.
//!
//! A job's figures are worked out from the lines for it, never kept: what invoices issued
//! earned, less credit notes, and what bills and vouchers entered cost, less suppliers'
//! credits, each line at its net. A line is for its own job, or else for its document's.

use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet};

use books_business::Exact;
use books_domain::{InvoiceId, JobId, PartyId};
use books_store::{CostRow, JobLineRow, JobRow};

use super::invoices::{corrupt, exact_text, link_of, money, summary_of};
use super::tidy;
use crate::accounts::AccountIndex;
use crate::api::{
    CommandResult, CommodityView, ContactLink, CostView, CostsQuery, CostsView, Created,
    InvoiceKind, InvoiceSide, InvoiceState, InvoicesQuery, JobFigures, JobLink, JobPage, JobRef,
    JobSummary, JobTiles, JobsQuery, JobsView, SaveJob,
};
use crate::app::{App, Done, commands};
use crate::error::AppError;

/// A job as other pages name it.
pub(crate) fn job_link(job: &JobRow) -> JobLink {
    JobLink {
        id: job.id.to_string(),
        number: job.number.clone().unwrap_or_default(),
        name: job.name.clone(),
    }
}

/// A job in a message: its number, or where it has none, its name.
pub(crate) fn job_label(job: &JobRow) -> String {
    job.number.clone().unwrap_or_else(|| job.name.clone())
}

/// A job's figures as they are added up, in the book's currency's smallest units.
#[derive(Default)]
pub(super) struct Sums {
    pub(super) income: i128,
    pub(super) costs: i128,
    pub(super) other_currencies: HashSet<InvoiceId>,
}

impl App {
    /// A job by id, by number, or by its name where only one job has it.
    pub(crate) fn find_job(&self, reference: &str) -> Result<JobRow, AppError> {
        let reference = reference.trim();
        let not_found = || AppError::JobNotFound {
            reference: reference.to_owned(),
        };
        let read = self.store.read();
        if let Ok(id) = reference.parse::<JobId>()
            && let Some(found) = read.job(id)?
        {
            return Ok(found);
        }
        let jobs = read.jobs()?;
        if let Some(found) = jobs.iter().find(|job| {
            job.number
                .as_deref()
                .is_some_and(|number| number.eq_ignore_ascii_case(reference))
        }) {
            return Ok(found.clone());
        }
        let named: Vec<&JobRow> = jobs
            .iter()
            .filter(|job| job.name.eq_ignore_ascii_case(reference))
            .collect();
        match named.as_slice() {
            [one] => Ok((*one).clone()),
            _ => Err(not_found()),
        }
    }

    /// Makes a job, or changes one. A job is for one contact for life; its number is the next
    /// the job series gives, where none is typed.
    pub(crate) fn save_job(&mut self, request: SaveJob) -> Result<Done, AppError> {
        let name = tidy(&request.name);
        if name.is_empty() {
            return Err(AppError::JobNameRequired);
        }
        let existing = match request.id.as_deref().map(str::trim) {
            Some(id) if !id.is_empty() => Some(self.find_job(id)?),
            _ => None,
        };
        let party = match &existing {
            Some(job) => {
                let party = self
                    .store
                    .read()
                    .party(job.party)?
                    .ok_or_else(|| corrupt(format!("contact {} is missing", job.party)))?;
                if !request.contact.trim().is_empty() {
                    let named = self.find_party(&request.contact)?;
                    if named.id != party.id {
                        return Err(AppError::JobContact {
                            job: job_label(job),
                            name: named.name,
                        });
                    }
                }
                party
            }
            None => self.find_party(&request.contact)?,
        };
        let rate = match request.rate.trim() {
            "" => None,
            text => {
                let rate = Exact::parse(text)?;
                if rate.is_negative() {
                    return Err(books_business::ExactError::Invalid {
                        text: text.to_owned(),
                    }
                    .into());
                }
                Some((rate.numerator(), rate.denominator()))
            }
        };
        let jobs = self.store.read().jobs()?;
        let number = match request.number.trim() {
            "" => match existing.as_ref().and_then(|job| job.number.clone()) {
                Some(kept) => Some(kept),
                None => self.next_party_number("job", self.local_today().year(), &[])?,
            },
            typed => {
                let taken = jobs.iter().any(|job| {
                    Some(job.id) != existing.as_ref().map(|job| job.id)
                        && job
                            .number
                            .as_deref()
                            .is_some_and(|number| number.eq_ignore_ascii_case(typed))
                });
                if taken {
                    return Err(AppError::JobNumberTaken {
                        number: typed.to_owned(),
                    });
                }
                Some(typed.to_owned())
            }
        };
        let row = JobRow {
            id: existing.as_ref().map_or_else(
                || JobId::from_uuid(self.environment.new_uuid()),
                |job| job.id,
            ),
            party: party.id,
            number,
            name: name.clone(),
            reference: tidy(&request.reference),
            rate,
            notes: request.notes.trim().to_owned(),
            open: request.open,
        };
        let result = CommandResult::JobSaved(Created {
            id: row.id.to_string(),
        });
        if existing.as_ref() == Some(&row) {
            return Ok((result, None, Vec::new()));
        }
        let new = self.change(commands::JOB_SAVE, &name);
        let fresh = existing.is_none();
        let committed = self.store.write(&new, |writer| {
            if fresh {
                writer.insert_job(&row)
            } else {
                writer.update_job(&row)
            }
        })?;
        Ok((result, committed.change_set, committed.tables))
    }

    /// Removes a job that nothing names. One that something names can only be closed.
    pub(crate) fn delete_job(&mut self, request: &JobRef) -> Result<Done, AppError> {
        let job = self.find_job(&request.id)?;
        let uses = self.store.read().job_uses(job.id)?;
        if uses > 0 {
            return Err(AppError::JobInUse {
                job: job_label(&job),
                uses,
            });
        }
        let new = self.change(commands::JOB_DELETE, &job.name);
        let committed = self.store.write(&new, |writer| writer.delete_job(job.id))?;
        Ok((
            CommandResult::JobDeleted(Created {
                id: job.id.to_string(),
            }),
            committed.change_set,
            committed.tables,
        ))
    }

    /// Jobs, by number and name, each with its figures.
    pub fn jobs_view(&self, query: &JobsQuery) -> Result<JobsView, AppError> {
        let read = self.store.read();
        let index = AccountIndex::load(read)?;
        let base = index.commodity(self.book()?.base_currency)?.clone();
        let names: HashMap<PartyId, String> = read
            .parties()?
            .into_iter()
            .map(|party| (party.id, party.name))
            .collect();
        let contact: Option<PartyId> = match query.contact.as_deref().map(str::trim) {
            Some(text) if !text.is_empty() => Some(self.find_party(text)?.id),
            _ => None,
        };
        let words: Vec<String> = query
            .search
            .split_whitespace()
            .map(str::to_lowercase)
            .collect();
        let sums = self.job_sums(&read.job_lines(None)?, base.id)?;
        let mut tiles = JobTiles::default();
        let mut waiting: HashMap<JobId, u32> = HashMap::new();
        for cost in read.costs_to_charge(None)? {
            if contact.is_none_or(|customer| cost.line.charge_to == Some(customer)) {
                tiles.costs_waiting += 1;
                tiles.costs_without_job += u32::from(cost.line.job.is_none());
            }
            if let Some(job) = cost.line.job {
                *waiting.entry(job).or_default() += 1;
            }
        }
        let mut jobs = Vec::new();
        for job in read.jobs()? {
            if contact.is_some_and(|wanted| wanted != job.party) {
                continue;
            }
            if job.open {
                tiles.open += 1;
            } else {
                tiles.closed += 1;
            }
            // Counted; now, whether it is one of those asked for.
            if !query.closed && !job.open {
                continue;
            }
            let contact_name = names.get(&job.party).cloned().unwrap_or_default();
            if !words.is_empty() {
                let haystack = format!(
                    "{} {} {} {}",
                    job.number.as_deref().unwrap_or_default(),
                    job.name,
                    job.reference,
                    contact_name
                )
                .to_lowercase();
                if !words.iter().all(|word| haystack.contains(word.as_str())) {
                    continue;
                }
            }
            jobs.push(JobSummary {
                id: job.id.to_string(),
                number: job.number.clone().unwrap_or_default(),
                name: job.name.clone(),
                contact: job.party.to_string(),
                contact_name,
                reference: job.reference.clone(),
                rate: job.rate.map(exact_text).transpose()?.unwrap_or_default(),
                open: job.open,
                figures: figures_of(sums.get(&job.id), base.scale),
                costs_waiting: waiting.get(&job.id).copied().unwrap_or(0),
            });
        }
        Ok(JobsView {
            currency: CommodityView::from(&base),
            tiles,
            jobs,
        })
    }

    /// One job, whole: its documents of both sides, newest first, its costs waiting, and its
    /// figures.
    pub fn job_view(&self, reference: &JobRef) -> Result<JobPage, AppError> {
        let job = self.find_job(&reference.id)?;
        let read = self.store.read();
        let index = AccountIndex::load(read)?;
        let base = index.commodity(self.book()?.base_currency)?.clone();
        let party = read
            .party(job.party)?
            .ok_or_else(|| corrupt(format!("contact {} is missing", job.party)))?;
        let sums = self.job_sums(&read.job_lines(Some(job.id))?, base.id)?;
        let mut documents = Vec::new();
        for side in [InvoiceSide::Sales, InvoiceSide::Purchases] {
            documents.extend(
                self.invoices_view(&InvoicesQuery {
                    side,
                    kind: None,
                    state: None,
                    overdue: false,
                    due: false,
                    contact: None,
                    job: Some(job.id.to_string()),
                    search: String::new(),
                    offset: 0,
                    limit: None,
                })?
                .invoices,
            );
        }
        documents.sort_by(|a, b| b.date.cmp(&a.date).then_with(|| b.number.cmp(&a.number)));
        let costs_waiting = self.costs_view(&CostsQuery {
            contact: None,
            job: Some(job.id.to_string()),
            currency: None,
        })?;
        Ok(JobPage {
            id: job.id.to_string(),
            number: job.number.clone().unwrap_or_default(),
            name: job.name.clone(),
            contact: summary_of(&party),
            reference: job.reference.clone(),
            rate: job.rate.map(exact_text).transpose()?.unwrap_or_default(),
            notes: job.notes.clone(),
            open: job.open,
            currency: CommodityView::from(&base),
            figures: figures_of(sums.get(&job.id), base.scale),
            documents,
            costs_waiting: costs_waiting.costs,
            uses: u32::try_from(read.job_uses(job.id)?).unwrap_or(u32::MAX),
        })
    }

    /// The costs waiting to be charged on, oldest first.
    pub fn costs_view(&self, query: &CostsQuery) -> Result<CostsView, AppError> {
        let read = self.store.read();
        let index = AccountIndex::load(read)?;
        let contact: Option<PartyId> = match query.contact.as_deref().map(str::trim) {
            Some(text) if !text.is_empty() => Some(self.find_party(text)?.id),
            _ => None,
        };
        let job: Option<JobId> = match query.job.as_deref().map(str::trim) {
            Some(text) if !text.is_empty() => Some(self.find_job(text)?.id),
            _ => None,
        };
        let currency = match query.currency.as_deref().map(str::trim) {
            Some(code) if !code.is_empty() => Some(
                self.find_commodity(code)?
                    .ok_or_else(|| AppError::CommodityNotFound {
                        code: code.to_owned(),
                    })?
                    .id,
            ),
            _ => None,
        };
        let parties: HashMap<PartyId, String> = read
            .parties()?
            .into_iter()
            .map(|party| (party.id, party.name))
            .collect();
        let jobs: HashMap<JobId, JobRow> =
            read.jobs()?.into_iter().map(|job| (job.id, job)).collect();
        let mut costs = Vec::new();
        for cost in read.costs_to_charge(contact)? {
            if job.is_some_and(|wanted| cost.line.job != Some(wanted))
                || currency.is_some_and(|wanted| cost.bill.currency != wanted)
            {
                continue;
            }
            costs.push(self.cost_view(&index, &cost, &parties, &jobs)?);
        }
        Ok(CostsView { costs })
    }

    /// A cost waiting, as the screens show it.
    fn cost_view(
        &self,
        index: &AccountIndex,
        cost: &CostRow,
        parties: &HashMap<PartyId, String>,
        jobs: &HashMap<JobId, JobRow>,
    ) -> Result<CostView, AppError> {
        let commodity = index.commodity(cost.bill.currency)?;
        let customer = cost
            .line
            .charge_to
            .ok_or_else(|| corrupt(format!("line {} has no customer", cost.line.id)))?;
        Ok(CostView {
            line: cost.line.id.to_string(),
            bill: link_of(index, &cost.bill)?,
            supplier_name: parties.get(&cost.bill.party).cloned().unwrap_or_default(),
            contact: ContactLink {
                id: customer.to_string(),
                name: parties.get(&customer).cloned().unwrap_or_default(),
            },
            job: cost.line.job.and_then(|job| jobs.get(&job)).map(job_link),
            description: cost.line.description.clone(),
            quantity: exact_text(cost.line.quantity)?,
            unit: cost.line.unit.clone(),
            net: money(self.cost_net(&cost.bill, &cost.line)?, commodity.scale),
            currency: CommodityView::from(commodity),
        })
    }

    /// Each job's figures, added up from the lines for it: invoices issued, and cancelled ones
    /// with the credit notes that cancelled them, less credit notes; bills and vouchers
    /// entered, less suppliers' credits. Drafts, quotes and templates count for nothing.
    pub(super) fn job_sums(
        &self,
        lines: &[JobLineRow],
        base: books_domain::CommodityId,
    ) -> Result<HashMap<JobId, Sums>, AppError> {
        let read = self.store.read();
        let mut sums: HashMap<JobId, Sums> = HashMap::new();
        // A document whose prices include tax has its lines' nets worked out once.
        let mut nets: HashMap<InvoiceId, Vec<i64>> = HashMap::new();
        for line in lines {
            let Some(kind) = InvoiceKind::from_code(&line.kind) else {
                continue;
            };
            let Some(state) = InvoiceState::from_code(&line.state) else {
                continue;
            };
            let counted = matches!(
                (kind, state),
                (
                    InvoiceKind::Invoice,
                    InvoiceState::Issued | InvoiceState::Cancelled
                ) | (
                    InvoiceKind::CreditNote
                        | InvoiceKind::Bill
                        | InvoiceKind::Voucher
                        | InvoiceKind::SupplierCredit,
                    InvoiceState::Issued
                )
            );
            if !counted {
                continue;
            }
            let sum = sums.entry(line.job).or_default();
            if line.currency != base {
                sum.other_currencies.insert(line.invoice);
                continue;
            }
            let net = if line.prices_include_tax {
                let of_document = match nets.entry(line.invoice) {
                    Entry::Occupied(found) => found.into_mut(),
                    Entry::Vacant(vacant) => {
                        let document = read.invoice(line.invoice)?.ok_or_else(|| {
                            corrupt(format!("document {} is missing", line.invoice))
                        })?;
                        let document_lines = read.invoice_lines(line.invoice)?;
                        vacant.insert(
                            self.work_out_document(&document, &document_lines)?
                                .figures
                                .nets,
                        )
                    }
                };
                usize::try_from(line.position)
                    .ok()
                    .and_then(|place| of_document.get(place).copied())
                    .unwrap_or(line.amount)
            } else {
                line.amount
            };
            let net = i128::from(net);
            match kind {
                InvoiceKind::Invoice => sum.income += net,
                InvoiceKind::CreditNote => sum.income -= net,
                InvoiceKind::Bill | InvoiceKind::Voucher => sum.costs += net,
                InvoiceKind::SupplierCredit => sum.costs -= net,
                InvoiceKind::Quote | InvoiceKind::Template => {}
            }
        }
        Ok(sums)
    }
}

/// A job's figures as text.
fn figures_of(sums: Option<&Sums>, scale: books_domain::Scale) -> JobFigures {
    let text = |sum: i128| money(i64::try_from(sum).unwrap_or(i64::MAX), scale);
    match sums {
        Some(sums) => JobFigures {
            income: text(sums.income),
            costs: text(sums.costs),
            margin: text(sums.income - sums.costs),
            other_currencies: u32::try_from(sums.other_currencies.len()).unwrap_or(u32::MAX),
        },
        None => JobFigures {
            income: text(0),
            costs: text(0),
            margin: text(0),
            other_currencies: 0,
        },
    }
}
