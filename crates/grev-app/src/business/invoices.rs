//! Business documents: drafts written and changed and deleted, and what each document says,
//! alone and in lists. Issuing, entering, cancelling and the rest are in `issue`.
//!
//! A draft keeps its lines' amounts and its totals whenever it is saved, worked out from the
//! rates on its tax point as they stand then, or for a credit, from those its document was taxed
//! at. Issuing works them out once more, and keeps them.

use std::borrow::Cow;
use std::cell::OnceCell;
use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet};

use grev_business::{Exact, Figures, Line, TaxPart, line_amount, work_out};
use grev_domain::{
    Amount, CommodityId, Date, InvoiceId, InvoiceLineId, JobId, PartyId, Rate, Rounding, TaxCodeId,
    TaxRateId, TermsId,
};
use grev_store::{
    BusinessRow, InvoiceLineRow, InvoiceRow, InvoiceTaxRow, JobRow, ListedInvoice, PartyRow,
    ScheduleRow, TaxCodeRow, TaxRateRow, TaxRateValueRow,
};

use super::jobs::job_link;
use super::open_items::names_of;
use super::{percent_or_zero, percent_text, tidy};
use crate::accounts::AccountIndex;
use crate::actions::parse_date;
use crate::api::{
    CommodityView, ContactLink, ContactSummary, CostLink, CostToCharge, CountryVat, Created,
    InvoiceKind, InvoiceLineInput, InvoiceLink, InvoicePage, InvoicePageLine, InvoicePageTax,
    InvoiceRef, InvoiceSentView, InvoiceSide, InvoiceState, InvoiceSummary, InvoiceTaxCodeView,
    InvoiceTiles, InvoicesQuery, InvoicesView, SaveInvoice,
};
use crate::app::{App, Done, commands};
use crate::documents::summary as summary_of_document;
use crate::error::AppError;

impl InvoiceKind {
    pub(crate) const fn code(self) -> &'static str {
        match self {
            InvoiceKind::Invoice => "invoice",
            InvoiceKind::CreditNote => "credit_note",
            InvoiceKind::Quote => "quote",
            InvoiceKind::Template => "template",
            InvoiceKind::Bill => "bill",
            InvoiceKind::SupplierCredit => "supplier_credit",
            InvoiceKind::Voucher => "voucher",
        }
    }

    pub(crate) fn from_code(code: &str) -> Option<InvoiceKind> {
        match code {
            "invoice" => Some(InvoiceKind::Invoice),
            "credit_note" => Some(InvoiceKind::CreditNote),
            "quote" => Some(InvoiceKind::Quote),
            "template" => Some(InvoiceKind::Template),
            "bill" => Some(InvoiceKind::Bill),
            "supplier_credit" => Some(InvoiceKind::SupplierCredit),
            "voucher" => Some(InvoiceKind::Voucher),
            _ => None,
        }
    }

    /// What it is called in English, where a document is named in a sentence.
    pub(crate) const fn in_words(self) -> &'static str {
        match self {
            InvoiceKind::Invoice => "invoice",
            InvoiceKind::CreditNote => "credit note",
            InvoiceKind::Quote => "quote",
            InvoiceKind::Template => "repeating invoice",
            InvoiceKind::Bill => "bill",
            InvoiceKind::SupplierCredit => "supplier credit",
            InvoiceKind::Voucher => "voucher",
        }
    }

    /// The kind a reference begins with, and what follows it, as in `bill 000001`.
    fn said_before(reference: &str) -> Option<(InvoiceKind, &str)> {
        [
            InvoiceKind::Invoice,
            InvoiceKind::CreditNote,
            InvoiceKind::Quote,
            InvoiceKind::Bill,
            InvoiceKind::SupplierCredit,
            InvoiceKind::Voucher,
        ]
        .into_iter()
        .find_map(|kind| {
            let words = kind.in_words();
            let (said, rest) = reference.split_at_checked(words.len())?;
            (said.eq_ignore_ascii_case(words) && rest.starts_with(char::is_whitespace))
                .then(|| (kind, rest.trim()))
        })
    }

    pub const fn side(self) -> InvoiceSide {
        match self {
            InvoiceKind::Invoice
            | InvoiceKind::CreditNote
            | InvoiceKind::Quote
            | InvoiceKind::Template => InvoiceSide::Sales,
            _ => InvoiceSide::Purchases,
        }
    }

    /// Whether issuing or entering it posts a transaction: a quote never does, and a template
    /// is never issued itself.
    pub const fn posts(self) -> bool {
        !matches!(self, InvoiceKind::Quote | InvoiceKind::Template)
    }

    /// The kinds on one side, as their lists show them. A template is listed with its
    /// schedule, not among the documents.
    pub(crate) fn of_side(side: InvoiceSide) -> &'static [InvoiceKind] {
        match side {
            InvoiceSide::Sales => &[
                InvoiceKind::Invoice,
                InvoiceKind::CreditNote,
                InvoiceKind::Quote,
            ],
            InvoiceSide::Purchases => &[
                InvoiceKind::Bill,
                InvoiceKind::SupplierCredit,
                InvoiceKind::Voucher,
            ],
        }
    }

    /// The role a document's contact must have.
    pub(crate) const fn role(self) -> &'static str {
        match self {
            InvoiceKind::Invoice
            | InvoiceKind::CreditNote
            | InvoiceKind::Quote
            | InvoiceKind::Template => "customer",
            InvoiceKind::Bill | InvoiceKind::SupplierCredit => "supplier",
            InvoiceKind::Voucher => "employee",
        }
    }

    /// The series its numbers come from. A template has none of its own: the invoices it
    /// makes take theirs.
    pub(crate) const fn series(self) -> &'static str {
        match self {
            InvoiceKind::Invoice | InvoiceKind::Template => "invoice",
            InvoiceKind::CreditNote => "credit_note",
            InvoiceKind::Quote => "quote",
            InvoiceKind::Bill | InvoiceKind::SupplierCredit => "bill",
            InvoiceKind::Voucher => "voucher",
        }
    }

    /// What a credit credits: an invoice for a credit note, a bill for a supplier's credit.
    pub(crate) const fn credits(self) -> Option<InvoiceKind> {
        match self {
            InvoiceKind::CreditNote => Some(InvoiceKind::Invoice),
            InvoiceKind::SupplierCredit => Some(InvoiceKind::Bill),
            _ => None,
        }
    }

    /// What it counts as among the documents of its side: once, or against the rest where it
    /// credits another.
    pub(crate) const fn counts(self) -> i64 {
        if self.credits().is_some() { -1 } else { 1 }
    }

    /// The role of the account its total is posted to.
    pub(crate) const fn account_role(self) -> &'static str {
        match self.side() {
            InvoiceSide::Sales => "receivable",
            InvoiceSide::Purchases => "payable",
        }
    }

    /// The sign of its total in that account: a debit for an invoice and a supplier's credit,
    /// a credit for a credit note, a bill and a voucher. A total below nothing is on the other
    /// side of it. A quote and a template read as the invoices they would be.
    pub(crate) const fn owed_sign(self) -> i64 {
        match self {
            InvoiceKind::Invoice
            | InvoiceKind::SupplierCredit
            | InvoiceKind::Quote
            | InvoiceKind::Template => 1,
            _ => -1,
        }
    }
}

impl InvoiceState {
    pub(crate) const fn code(self) -> &'static str {
        match self {
            InvoiceState::Draft => "draft",
            InvoiceState::Issued => "issued",
            InvoiceState::Cancelled => "cancelled",
            InvoiceState::Accepted => "accepted",
            InvoiceState::Declined => "declined",
        }
    }

    pub(crate) fn from_code(code: &str) -> Option<InvoiceState> {
        match code {
            "draft" => Some(InvoiceState::Draft),
            "issued" => Some(InvoiceState::Issued),
            "cancelled" => Some(InvoiceState::Cancelled),
            "accepted" => Some(InvoiceState::Accepted),
            "declined" => Some(InvoiceState::Declined),
            _ => None,
        }
    }
}

/// A stored document's kind, which the engine always wrote.
pub(crate) fn kind_of(invoice: &InvoiceRow) -> Result<InvoiceKind, AppError> {
    InvoiceKind::from_code(&invoice.kind).ok_or_else(|| {
        corrupt(format!(
            "document {} has kind `{}`",
            invoice.id, invoice.kind
        ))
    })
}

/// A stored document's state.
pub(crate) fn state_of(invoice: &InvoiceRow) -> Result<InvoiceState, AppError> {
    InvoiceState::from_code(&invoice.state).ok_or_else(|| {
        corrupt(format!(
            "document {} has state `{}`",
            invoice.id, invoice.state
        ))
    })
}

pub(crate) fn corrupt(what: String) -> AppError {
    AppError::Store(grev_store::StoreError::Corrupt { what })
}

/// Whether tax kept for a document was a fixed amount, or a percentage taken off, as GnuCash's
/// can be: it came to something, at no rate.
pub(crate) fn was_fixed(tax: &InvoiceTaxRow) -> bool {
    tax.rate.0 == 0 && tax.amount != 0
}

/// Whether a contact has a role.
pub(crate) fn has_role(party: &PartyRow, role: &str) -> bool {
    match role {
        "customer" => party.customer,
        "supplier" => party.supplier,
        _ => party.employee,
    }
}

/// A contact as a list shows it.
pub(crate) fn summary_of(party: &PartyRow) -> ContactSummary {
    ContactSummary {
        id: party.id.to_string(),
        name: party.name.clone(),
        customer: party.customer,
        supplier: party.supplier,
        employee: party.employee,
        customer_number: party.customer_number.clone().unwrap_or_default(),
        supplier_number: party.supplier_number.clone().unwrap_or_default(),
        employee_number: party.employee_number.clone().unwrap_or_default(),
        email: party.email.clone(),
        phone: party.phone.clone(),
        city: party.address.city.clone(),
        country: party.address.country.clone(),
        active: party.active,
    }
}

/// A document in a few words, where another page names it.
pub(crate) fn link_of(index: &AccountIndex, invoice: &InvoiceRow) -> Result<InvoiceLink, AppError> {
    let scale = index.commodity(invoice.currency)?.scale;
    Ok(InvoiceLink {
        id: invoice.id.to_string(),
        kind: kind_of(invoice)?,
        state: state_of(invoice)?,
        number: invoice.number.clone(),
        date: invoice.date.to_string(),
        total: money(invoice.total, scale),
    })
}

/// An amount in a currency's smallest units, as decimal text.
pub(crate) fn money(minor: i64, scale: grev_domain::Scale) -> String {
    Amount::from_minor(minor).to_decimal(scale)
}

/// A stored exact figure as decimal text.
pub(crate) fn exact_text((num, den): (i64, i64)) -> Result<String, AppError> {
    Ok(Exact::new(num, den)?.to_decimal())
}

/// A fraction as an exact figure, in its lowest terms, where it can be written exactly in
/// decimal places.
fn exact_of(num: i128, den: i128) -> Option<Exact> {
    if den <= 0 {
        return None;
    }
    let divisor = i128::try_from(gcd(num.unsigned_abs(), den.unsigned_abs()))
        .ok()?
        .max(1);
    let num = i64::try_from(num / divisor).ok()?;
    let den = i64::try_from(den / divisor).ok()?;
    Exact::new(num, den).ok()
}

fn gcd(mut a: u128, mut b: u128) -> u128 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

/// What a cost is charged on at: its quantity and price, as fractions, and its unit.
struct Charged {
    quantity: (i64, i64),
    price: (i64, i64),
    unit: String,
}

/// A line's number, as error messages count them, from its place.
fn line_number(place: usize) -> u32 {
    u32::try_from(place + 1).unwrap_or(u32::MAX)
}

/// What a draft's lines are checked against.
struct DraftContext<'a> {
    id: InvoiceId,
    kind: InvoiceKind,
    party: &'a PartyRow,
    currency: CommodityId,
    /// The document's own job.
    job: Option<&'a JobRow>,
    /// The draft as it was, and its lines, when it is being changed.
    existing: Option<&'a InvoiceRow>,
    existing_lines: &'a [InvoiceLineRow],
}

impl DraftContext<'_> {
    /// Whether the draft already named a job, itself or on a line, so that saving it again
    /// keeps it even once the job is closed.
    fn named(&self, job: JobId) -> bool {
        self.existing.and_then(|found| found.job) == Some(job)
            || self.existing_lines.iter().any(|line| line.job == Some(job))
    }
}

/// The tax codes a document's lines are taxed under, in order of first use, each with the
/// rates it is taxed at.
pub(crate) struct Taxed {
    pub(crate) codes: Vec<TaxCodeRow>,
    /// Each code's parts: the rate, and what it charges, where that can be said.
    pub(crate) parts: Vec<Vec<(TaxRateRow, Option<Rate>)>>,
}

/// What an issued document charged under each tax code on its lines: each rate, with what it
/// was, or `None` for a fixed amount, which is at no rate.
type RatesCharged = HashMap<TaxCodeId, Vec<(TaxRateId, Option<Rate>)>>;

/// What a document's lines come to.
pub(crate) struct Worked {
    pub(crate) taxed: Taxed,
    /// Each line's code, by its place in `taxed.codes`.
    pub(crate) line_codes: Vec<Option<usize>>,
    /// The document's own figures. Tax the buyer works out, under a self-assessed code, is not
    /// on the document, so is not in them.
    pub(crate) figures: Figures,
    /// The tax the buyer works out: each part of each self-assessed code, on its lines' nets.
    pub(crate) assessed: Vec<TaxPart>,
    /// Why the tax cannot be worked out, where a rate has nothing to charge on the tax point.
    /// It counts as nought in the figures.
    pub(crate) missing: Option<AppError>,
}

impl App {
    /// Saves a draft, new or changed.
    pub(crate) fn save_invoice(&mut self, request: SaveInvoice) -> Result<Done, AppError> {
        let read = self.store.read();
        let business = read.business()?.ok_or(AppError::BusinessNotSetUp)?;
        let kind = request.kind;
        let party = self.find_party(&request.contact)?;
        if !has_role(&party, kind.role()) {
            return Err(AppError::InvoiceContact {
                name: party.name.clone(),
                role: kind.role(),
            });
        }
        let existing = match &request.id {
            Some(id) => {
                let found = self.find_invoice(id)?;
                if state_of(&found)? != InvoiceState::Draft {
                    return Err(AppError::InvoiceNotDraft {
                        number: found.number.clone(),
                    });
                }
                if kind_of(&found)? != kind {
                    return Err(AppError::InvoiceKindWrong {
                        wanted: "a draft of the same kind",
                        kind: kind.code(),
                    });
                }
                Some(found)
            }
            None => None,
        };
        // A template is made by making an invoice repeat, never typed as one.
        if kind == InvoiceKind::Template && existing.is_none() {
            return Err(AppError::InvoiceKindWrong {
                wanted: "an invoice made to repeat",
                kind: kind.code(),
            });
        }
        let index = AccountIndex::load(read)?;
        let book = self.book()?;
        let today = self.local_today();
        let date = match &request.date {
            Some(text) if !text.trim().is_empty() => parse_date(text)?,
            _ => today,
        };
        let optional_date = |text: &Option<String>| -> Result<Option<Date>, AppError> {
            match text {
                Some(text) if !text.trim().is_empty() => Ok(Some(parse_date(text)?)),
                _ => Ok(None),
            }
        };
        let supply_date = optional_date(&request.supply_date)?;
        let due_date = optional_date(&request.due_date)?;
        let terms = match &request.terms {
            Some(text) if !text.trim().is_empty() => Some(self.find_terms(text)?.id),
            Some(_) => None,
            None => party.terms.or(business.terms),
        };
        // A draft saved again without saying what it credits keeps what it credited; an empty
        // reference lets go of it.
        let reference = match &request.credits {
            Some(reference) => Some(reference.trim().to_owned()),
            None => existing
                .as_ref()
                .and_then(|found| found.credits)
                .map(|id| id.to_string()),
        };
        let credits = match reference {
            Some(reference) if !reference.is_empty() => {
                let credited = self.find_invoice(&reference)?;
                if kind.credits() != Some(kind_of(&credited)?)
                    || state_of(&credited)? != InvoiceState::Issued
                    || credited.party != party.id
                {
                    return Err(AppError::InvoiceCredits);
                }
                Some(credited)
            }
            _ => None,
        };
        // A draft saved again without saying keeps its currency and its way of giving prices,
        // unless it is made out to another contact. A credit is in the currency of what it
        // credits, or it could not be set against it, and a new one gives its prices as that
        // does. Anything else goes by what is usual for the contact.
        let own = existing.as_ref().filter(|found| found.party == party.id);
        let (currency, new_currency) = match request.currency.as_deref().map(str::trim) {
            Some(code) if !code.is_empty() => {
                let (found, new) = self.currency_or_new(code)?;
                (found.id, new.then_some(found))
            }
            _ => (
                (credits.as_ref().or(own))
                    .map(|found| found.currency)
                    .or(party.currency)
                    .unwrap_or(book.base_currency),
                None,
            ),
        };
        // A template's schedule is in its currency.
        let schedule = match existing.as_ref().and_then(|found| found.schedule) {
            Some(id) if kind == InvoiceKind::Template => read
                .schedule(id)?
                .filter(|schedule| schedule.currency != currency)
                .map(|schedule| ScheduleRow {
                    currency,
                    ..schedule
                }),
            _ => None,
        };
        let prices_include_tax = request
            .prices_include_tax
            .or_else(|| {
                own.or(credits.as_ref())
                    .map(|found| found.prices_include_tax)
            })
            .unwrap_or(party.prices_include_tax);
        let id = existing.as_ref().map_or_else(
            || InvoiceId::from_uuid(self.environment.new_uuid()),
            |found| found.id,
        );
        let scale = match &new_currency {
            Some(new) => new.scale,
            None => index.commodity(currency)?.scale,
        };
        let job = match (&credits, &existing, request.job.trim()) {
            // A new credit is for the job of what it credits, open or closed, so that the job's
            // income is what was invoiced less what was credited.
            (Some(credited), None, "") => match credited.job {
                Some(id) => read.job(id)?,
                None => None,
            },
            _ => self.document_job(&request.job, &party, existing.as_ref(), credits.as_ref())?,
        };
        let existing_lines = match &existing {
            Some(found) => read.invoice_lines(found.id)?,
            None => Vec::new(),
        };
        let context = DraftContext {
            id,
            kind,
            party: &party,
            currency,
            job: job.as_ref(),
            existing: existing.as_ref(),
            existing_lines: &existing_lines,
        };
        let mut lines = match (&credits, request.lines.is_empty(), &existing) {
            // A new credit given no lines takes those of what it credits. A credit note
            // charges no cost on: the invoice it credits did.
            (Some(credited), true, None) => read
                .invoice_lines(credited.id)?
                .into_iter()
                .map(|line| InvoiceLineRow {
                    id: InvoiceLineId::from_uuid(self.environment.new_uuid()),
                    charges: None,
                    charge_to: None,
                    ..line
                })
                .collect(),
            _ => self.draft_lines(&context, &request.lines, &index, scale)?,
        };
        self.add_costs(&context, &business, &request.costs, &mut lines, scale)?;
        let created_at = existing
            .as_ref()
            .map_or_else(|| self.environment.now(), |found| found.created_at);
        let mut row = InvoiceRow {
            id,
            kind: kind.code().to_owned(),
            state: InvoiceState::Draft.code().to_owned(),
            party: party.id,
            date,
            supply_date,
            due_date,
            currency,
            prices_include_tax,
            terms,
            account: None,
            txn: None,
            series: existing.as_ref().and_then(|found| found.series),
            year: existing.as_ref().and_then(|found| found.year),
            seq: existing.as_ref().and_then(|found| found.seq),
            number: existing
                .as_ref()
                .map(|found| found.number.clone())
                .unwrap_or_default(),
            their_number: tidy(&request.their_number),
            order_ref: tidy(&request.order_ref),
            buyer_ref: match tidy(&request.buyer_ref) {
                typed if typed.is_empty() => party.buyer_reference.clone(),
                typed => typed,
            },
            notes: request.notes.trim().to_owned(),
            memo: request.memo.trim().to_owned(),
            credits: credits.as_ref().map(|credited| credited.id),
            document: existing.as_ref().and_then(|found| found.document),
            net: 0,
            tax: 0,
            rounding: 0,
            total: 0,
            rate: None,
            created_at,
            issued_at: None,
            job: job.as_ref().map(|job| job.id),
            quote: existing.as_ref().and_then(|found| found.quote),
            schedule: existing.as_ref().and_then(|found| found.schedule),
            repeat_issues: existing.as_ref().is_some_and(|found| found.repeat_issues),
        };
        let worked = self.work_out_document(&row, &lines)?;
        row.net = worked.figures.net;
        row.tax = worked.figures.tax;
        row.rounding = worked.figures.rounding;
        row.total = worked.figures.total;

        let new = self.change(commands::INVOICE_SAVE, &party.name);
        let fresh = existing.is_none();
        let committed = self.store.write(&new, |writer| {
            if let Some(currency) = &new_currency {
                writer.insert_commodity(currency)?;
            }
            if let Some(schedule) = &schedule {
                writer.update_schedule(schedule)?;
            }
            if fresh {
                writer.insert_invoice(&row)?;
            } else {
                writer.update_invoice(&row)?;
            }
            writer.put_invoice_lines(row.id, &lines)
        })?;
        Ok((
            crate::api::CommandResult::InvoiceSaved(Created { id: id.to_string() }),
            committed.change_set,
            committed.tables,
        ))
    }

    /// Removes a draft. A draft that once had a number, such as a bill taken back to a draft,
    /// keeps it, and so stays.
    pub(crate) fn delete_invoice(&mut self, request: &InvoiceRef) -> Result<Done, AppError> {
        let invoice = self.find_invoice(&request.id)?;
        if state_of(&invoice)? != InvoiceState::Draft {
            return Err(AppError::InvoiceNotDraft {
                number: invoice.number.clone(),
            });
        }
        // A bill taken back to a draft keeps its number, and a number once given stays given.
        if invoice.seq.is_some() {
            return Err(AppError::InvoiceNumbered {
                number: invoice.number.clone(),
            });
        }
        let name = self
            .store
            .read()
            .party(invoice.party)?
            .map(|party| party.name)
            .unwrap_or_default();
        // A template goes with its schedule, which makes nothing without it.
        let schedule = invoice
            .schedule
            .filter(|_| kind_of(&invoice).is_ok_and(|kind| kind == InvoiceKind::Template));
        let new = self.change(commands::INVOICE_DELETE, &name);
        let committed = self.store.write(&new, |writer| {
            writer.delete_invoice(invoice.id)?;
            if let Some(schedule) = schedule {
                writer.delete_schedule(schedule)?;
            }
            Ok::<_, AppError>(())
        })?;
        Ok((
            crate::api::CommandResult::InvoiceDeleted(Created {
                id: invoice.id.to_string(),
            }),
            committed.change_set,
            committed.tables,
        ))
    }

    /// A draft's lines as typed, checked, with their amounts. An account left out is the
    /// contact's own for its side, where it has one. A line for a job with a rate, typed with
    /// no price, takes the job's rate.
    fn draft_lines(
        &self,
        context: &DraftContext<'_>,
        inputs: &[InvoiceLineInput],
        index: &AccountIndex,
        scale: grev_domain::Scale,
    ) -> Result<Vec<InvoiceLineRow>, AppError> {
        let kind = context.kind;
        let fallback = match kind.side() {
            InvoiceSide::Sales => context.party.income_account,
            InvoiceSide::Purchases => context.party.expense_account,
        };
        let mut lines: Vec<InvoiceLineRow> = Vec::with_capacity(inputs.len());
        for (place, input) in inputs.iter().enumerate() {
            let number = line_number(place);
            let wrong = |why: &'static str| AppError::InvoiceLine { line: number, why };
            let quantity = match input.quantity.trim() {
                "" => Exact::ONE,
                text => Exact::parse(text).map_err(|_| wrong("quantity"))?,
            };
            let job = match input.job.trim() {
                "" => None,
                text => {
                    let job = self.find_job(text)?;
                    if !job.open && !context.named(job.id) {
                        return Err(AppError::JobClosed {
                            job: super::jobs::job_label(&job),
                        });
                    }
                    Some(job)
                }
            };
            let price = match input.price.trim() {
                "" => match job.as_ref().or(context.job).and_then(|job| job.rate) {
                    Some((num, den)) => Exact::new(num, den).map_err(|_| wrong("price"))?,
                    None => return Err(wrong("price")),
                },
                text => Exact::parse(text).map_err(|_| wrong("price"))?,
            };
            if price.is_negative() {
                return Err(wrong("price"));
            }
            let discount = percent_or_zero(&input.discount).map_err(|_| wrong("discount"))?;
            if discount.numerator() > discount.denominator() {
                return Err(wrong("discount"));
            }
            let account = match input.account.trim() {
                "" => fallback,
                text => {
                    let row = index.resolve_open(text, &[])?;
                    if row.account.placeholder {
                        return Err(wrong("account_kind"));
                    }
                    Some(row.account.id)
                }
            };
            let tax_code = match input.tax_code.trim() {
                "" => None,
                text => Some(self.stored_tax_code(text)?.id),
            };
            let period = |text: &Option<String>| -> Result<Option<Date>, AppError> {
                match text {
                    Some(text) if !text.trim().is_empty() => {
                        Ok(Some(parse_date(text).map_err(|_| wrong("period"))?))
                    }
                    _ => Ok(None),
                }
            };
            let period_from = period(&input.period_from)?;
            let period_to = period(&input.period_to)?;
            if let (Some(from), Some(to)) = (period_from, period_to)
                && to < from
            {
                return Err(wrong("period"));
            }
            // A bill's or voucher's line may be a cost to charge on to a customer.
            let charge_to = match input.charge_to.trim() {
                "" => None,
                text => {
                    if !matches!(kind, InvoiceKind::Bill | InvoiceKind::Voucher) {
                        return Err(wrong("charge"));
                    }
                    let customer = self.find_party(text)?;
                    if !customer.customer {
                        return Err(wrong("charge"));
                    }
                    Some(customer.id)
                }
            };
            // An invoice's line may charge such a cost on, once.
            let charges = match input.charges.as_deref().map(str::trim) {
                None | Some("") => None,
                Some(text) => {
                    let (_, cost) = self.cost_for(text, context, number)?;
                    if lines.iter().any(|line| line.charges == Some(cost.id)) {
                        return Err(wrong("cost"));
                    }
                    Some(cost.id)
                }
            };
            // A line's job is its contact's. A bill's or voucher's may be a customer's too,
            // whose cost it is: charged on, it goes to that customer.
            if let Some(job) = &job {
                let theirs = job.party == context.party.id;
                let fits = match kind.side() {
                    InvoiceSide::Sales => theirs,
                    InvoiceSide::Purchases => {
                        theirs || charge_to.is_none_or(|customer| customer == job.party)
                    }
                };
                if !fits {
                    let name = match charge_to {
                        Some(customer) if !theirs => self
                            .store
                            .read()
                            .party(customer)?
                            .map_or_else(|| context.party.name.clone(), |party| party.name),
                        _ => context.party.name.clone(),
                    };
                    return Err(AppError::JobContact {
                        job: super::jobs::job_label(job),
                        name,
                    });
                }
            }
            let amount = line_amount(quantity, price, discount, scale.places())
                .ok_or_else(|| wrong("figure"))?;
            let id = match &input.id {
                Some(id) if !id.trim().is_empty() => {
                    id.trim().parse().map_err(|_| wrong("figure"))?
                }
                _ => InvoiceLineId::from_uuid(self.environment.new_uuid()),
            };
            lines.push(InvoiceLineRow {
                id,
                position: i64::try_from(place).unwrap_or(i64::MAX),
                description: input.description.trim().to_owned(),
                quantity: (quantity.numerator(), quantity.denominator()),
                price: (price.numerator(), price.denominator()),
                unit: tidy(&input.unit),
                discount: (discount.numerator(), discount.denominator()),
                account,
                tax_code,
                period_from,
                period_to,
                amount,
                card: input.card && kind == InvoiceKind::Voucher,
                receipt: None,
                job: job.map(|job| job.id),
                charge_to,
                charges,
            });
        }
        Ok(lines)
    }

    /// The job a document is for, as typed: one of its contact's, and open unless the draft, or
    /// what it credits, already named it.
    fn document_job(
        &self,
        reference: &str,
        party: &PartyRow,
        existing: Option<&InvoiceRow>,
        credits: Option<&InvoiceRow>,
    ) -> Result<Option<JobRow>, AppError> {
        let reference = reference.trim();
        if reference.is_empty() {
            return Ok(None);
        }
        let job = self.find_job(reference)?;
        if job.party != party.id {
            return Err(AppError::JobContact {
                job: super::jobs::job_label(&job),
                name: party.name.clone(),
            });
        }
        let named = [existing, credits]
            .into_iter()
            .flatten()
            .any(|found| found.job == Some(job.id));
        if !job.open && !named {
            return Err(AppError::JobClosed {
                job: super::jobs::job_label(&job),
            });
        }
        Ok(Some(job))
    }

    /// A cost an invoice's line would charge on, checked: a line of an entered bill or
    /// voucher, to be charged on to this invoice's customer, in its currency, and charged by no
    /// other invoice still standing.
    fn cost_for(
        &self,
        reference: &str,
        context: &DraftContext<'_>,
        line: u32,
    ) -> Result<(InvoiceRow, InvoiceLineRow), AppError> {
        let wrong = || AppError::InvoiceLine { line, why: "cost" };
        if context.kind != InvoiceKind::Invoice {
            return Err(wrong());
        }
        let id: InvoiceLineId = reference.parse().map_err(|_| wrong())?;
        let read = self.store.read();
        let (bill, cost) = read.invoice_line(id)?.ok_or_else(wrong)?;
        let bill = read.invoice(bill)?.ok_or_else(wrong)?;
        if !matches!(kind_of(&bill)?, InvoiceKind::Bill | InvoiceKind::Voucher)
            || state_of(&bill)? != InvoiceState::Issued
            || cost.charge_to != Some(context.party.id)
            || bill.currency != context.currency
        {
            return Err(wrong());
        }
        if let Some(charging) = read.charged_by(id)?
            && charging.id != context.id
        {
            return Err(AppError::CostCharged {
                number: charging.number.clone(),
                draft: state_of(&charging)? == InvoiceState::Draft,
            });
        }
        Ok((bill, cost))
    }

    /// Adds a line for each cost to charge on, after the lines typed: at its quantity and unit
    /// and its price less any discount where that is exact and the bill's prices are without
    /// tax, otherwise one of it at its net, or one less than none where it was given back; with
    /// the markup added. It posts to the account for costs charged on, or the customer's own,
    /// and is taxed as the customer is.
    fn add_costs(
        &self,
        context: &DraftContext<'_>,
        business: &BusinessRow,
        costs: &[CostToCharge],
        lines: &mut Vec<InvoiceLineRow>,
        scale: grev_domain::Scale,
    ) -> Result<(), AppError> {
        for cost in costs {
            let number = line_number(lines.len());
            let wrong = |why: &'static str| AppError::InvoiceLine { line: number, why };
            let (bill, line) = self.cost_for(cost.line.trim(), context, number)?;
            if lines.iter().any(|kept| kept.charges == Some(line.id)) {
                return Err(wrong("cost"));
            }
            let markup = percent_or_zero(&cost.markup).map_err(|_| wrong("price"))?;
            let Charged {
                quantity,
                price,
                unit,
            } = self.charge_price(&bill, &line, markup)?;
            let quantity = Exact::new(quantity.0, quantity.1).map_err(|_| wrong("figure"))?;
            let price = Exact::new(price.0, price.1).map_err(|_| wrong("figure"))?;
            let amount = line_amount(quantity, price, Rate::ZERO, scale.places())
                .ok_or_else(|| wrong("figure"))?;
            let description = if line.description.is_empty() {
                self.store
                    .read()
                    .party(bill.party)?
                    .map(|supplier| supplier.name)
                    .unwrap_or_default()
            } else {
                line.description.clone()
            };
            // The cost's job comes across where it is this customer's.
            let job = match line.job {
                Some(id) => self
                    .store
                    .read()
                    .job(id)?
                    .filter(|job| job.party == context.party.id)
                    .map(|job| job.id),
                None => None,
            };
            lines.push(InvoiceLineRow {
                id: InvoiceLineId::from_uuid(self.environment.new_uuid()),
                position: i64::try_from(lines.len()).unwrap_or(i64::MAX),
                description,
                quantity: (quantity.numerator(), quantity.denominator()),
                price: (price.numerator(), price.denominator()),
                unit,
                discount: (Rate::ZERO.numerator(), Rate::ZERO.denominator()),
                // The business's account for costs charged on, else the customer's income
                // account, else the cost's own, which charging it on at cost then evens out.
                account: business
                    .charge_account
                    .or(context.party.income_account)
                    .or(line.account),
                tax_code: context.party.tax_code,
                period_from: line.period_from,
                period_to: line.period_to,
                amount,
                card: false,
                receipt: None,
                job,
                charge_to: None,
                charges: Some(line.id),
            });
        }
        Ok(())
    }

    /// What a cost is charged on at, with a markup: its quantity, its price and its unit.
    fn charge_price(
        &self,
        bill: &InvoiceRow,
        line: &InvoiceLineRow,
        markup: Rate,
    ) -> Result<Charged, AppError> {
        let up_num = i128::from(markup.numerator()) + i128::from(markup.denominator());
        let up_den = i128::from(markup.denominator());
        if !bill.prices_include_tax {
            let (price_num, price_den) = line.price;
            let (off_num, off_den) = line.discount;
            let num = i128::from(price_num)
                .checked_mul(i128::from(off_den) - i128::from(off_num))
                .and_then(|num| num.checked_mul(up_num));
            let den = i128::from(price_den)
                .checked_mul(i128::from(off_den))
                .and_then(|den| den.checked_mul(up_den));
            if let (Some(num), Some(den)) = (num, den)
                && let Some(price) = exact_of(num, den)
            {
                return Ok(Charged {
                    quantity: line.quantity,
                    price: (price.numerator(), price.denominator()),
                    unit: line.unit.clone(),
                });
            }
        }
        let net = self.cost_net(bill, line)?;
        let places = AccountIndex::load(self.store.read())?
            .commodity(bill.currency)?
            .scale
            .places();
        let figure = || grev_business::FiguresError::TooLarge;
        // A price is never below nought, so it is how many that says a cost was given back.
        let num = i128::from(net)
            .abs()
            .checked_mul(up_num)
            .ok_or_else(figure)?;
        let den = 10_i128
            .checked_pow(u32::from(places))
            .and_then(|power| power.checked_mul(up_den))
            .ok_or_else(figure)?;
        let price = exact_of(num, den).ok_or_else(figure)?;
        Ok(Charged {
            quantity: (if net < 0 { -1 } else { 1 }, 1),
            price: (price.numerator(), price.denominator()),
            unit: String::new(),
        })
    }

    /// What a bill's or voucher's line cost, before tax: its amount, or where the bill's prices
    /// include tax, its net.
    pub(crate) fn cost_net(
        &self,
        bill: &InvoiceRow,
        line: &InvoiceLineRow,
    ) -> Result<i64, AppError> {
        if !bill.prices_include_tax {
            return Ok(line.amount);
        }
        let lines = self.store.read().invoice_lines(bill.id)?;
        let place = lines
            .iter()
            .position(|one| one.id == line.id)
            .ok_or_else(|| corrupt(format!("line {} is missing", line.id)))?;
        Ok(self.work_out_document(bill, &lines)?.figures.nets[place])
    }

    /// The document that says when what this one is for was supplied: itself, or for a credit
    /// given no date of supply, the one it credits.
    pub(crate) fn supplying<'a>(
        &self,
        invoice: &'a InvoiceRow,
    ) -> Result<Cow<'a, InvoiceRow>, AppError> {
        let credited = match (invoice.supply_date, invoice.credits) {
            (None, Some(credited)) => self.store.read().invoice(credited)?,
            _ => None,
        };
        Ok(credited.map_or(Cow::Borrowed(invoice), Cow::Owned))
    }

    /// The day that what a document is for was supplied: the date of supply given, or else the
    /// document's own.
    pub(crate) fn supplied_on(&self, invoice: &InvoiceRow) -> Result<Date, AppError> {
        let supplying = self.supplying(invoice)?;
        Ok(supplying.supply_date.unwrap_or(supplying.date))
    }

    /// What an issued document charged under each tax code on its lines, as it was kept: none,
    /// for a code that had no rates then. A code is left out where one of its rates was charged
    /// at two values, as two copies of a GnuCash tax table can be, since what was kept does not
    /// say which line had which.
    fn rates_charged(
        &self,
        document: InvoiceId,
        lines: &[InvoiceLineRow],
    ) -> Result<RatesCharged, AppError> {
        let mut charged: RatesCharged = (lines.iter())
            .filter_map(|line| Some((line.tax_code?, Vec::new())))
            .collect();
        for tax in self.store.read().invoice_taxes(document)? {
            let value = (!was_fixed(&tax)).then(|| Rate::new(tax.rate.0, tax.rate.1));
            let parts = charged.entry(tax.tax_code).or_default();
            parts.push((tax.tax_rate, value.transpose()?));
        }
        charged.retain(|_, parts| {
            let mut seen = HashSet::new();
            parts.iter().all(|(rate, _)| seen.insert(*rate))
        });
        Ok(charged)
    }

    /// Works out a document's figures from its lines and the rates they are taxed at.
    ///
    /// Once issued, those are the rates it was issued with, whatever a rate has become since. A
    /// draft credit gives back the tax that was charged, so its rates are those of the document
    /// it credits, whichever day its own tax counts on. Otherwise, and for a code that document
    /// did not charge, they are the rates in force on the day of the supply.
    pub(crate) fn work_out_document(
        &self,
        invoice: &InvoiceRow,
        lines: &[InvoiceLineRow],
    ) -> Result<Worked, AppError> {
        let read = self.store.read();
        let tax_point = self.supplied_on(invoice)?;
        let mut taxed = Taxed {
            codes: Vec::new(),
            parts: Vec::new(),
        };
        let mut line_codes = Vec::with_capacity(lines.len());
        let needed = lines.iter().any(|line| line.tax_code.is_some());
        let (codes, rates, values): (Vec<TaxCodeRow>, Vec<TaxRateRow>, Vec<TaxRateValueRow>) =
            if needed {
                (
                    read.tax_codes()?,
                    read.tax_rates()?,
                    read.tax_rate_values(None)?,
                )
            } else {
                (Vec::new(), Vec::new(), Vec::new())
            };
        let mut charged = match (state_of(invoice)?, invoice.credits) {
            _ if !needed => RatesCharged::new(),
            (InvoiceState::Draft, None) => RatesCharged::new(),
            (InvoiceState::Draft, Some(credited)) => match read.invoice(credited)? {
                // A bill taken back to a draft has no tax kept until it is entered again.
                Some(credited) if state_of(&credited)? != InvoiceState::Draft => {
                    self.rates_charged(credited.id, &read.invoice_lines(credited.id)?)?
                }
                _ => RatesCharged::new(),
            },
            _ => self.rates_charged(invoice.id, lines)?,
        };
        let mut missing = None;
        for line in lines {
            let Some(code_id) = line.tax_code else {
                line_codes.push(None);
                continue;
            };
            if let Some(place) = taxed.codes.iter().position(|code| code.id == code_id) {
                line_codes.push(Some(place));
                continue;
            }
            let code = codes
                .iter()
                .find(|code| code.id == code_id)
                .ok_or_else(|| corrupt(format!("tax code {code_id} is missing")))?
                .clone();
            let kept = charged.remove(&code_id);
            let as_charged = kept.is_some();
            let at = kept.unwrap_or_else(|| {
                (code.parts.iter())
                    .map(|(_, rate)| (*rate, super::tax::value_on(&values, *rate, tax_point)))
                    .collect()
            });
            let mut parts = Vec::with_capacity(at.len());
            for (rate_id, value) in at {
                let rate = rates
                    .iter()
                    .find(|rate| rate.id == rate_id)
                    .ok_or_else(|| corrupt(format!("tax rate {rate_id} is missing")))?
                    .clone();
                if value.is_none() && missing.is_none() {
                    let code = code.code.clone();
                    missing = Some(if as_charged || super::tax::is_fixed(&rate, &values) {
                        AppError::TaxFixedAmount { code }
                    } else {
                        AppError::TaxNoRate {
                            code,
                            date: tax_point.to_string(),
                        }
                    });
                }
                parts.push((rate, value));
            }
            line_codes.push(Some(taxed.codes.len()));
            taxed.codes.push(code);
            taxed.parts.push(parts);
        }
        // A self-assessed code's tax is worked out by the buyer, beside the document, so on the
        // document its rates count as nought.
        let document_rates: Vec<Vec<Rate>> = taxed
            .codes
            .iter()
            .zip(&taxed.parts)
            .map(|(code, parts)| {
                parts
                    .iter()
                    .map(|(_, value)| {
                        if code.self_assessed {
                            Rate::ZERO
                        } else {
                            value.unwrap_or(Rate::ZERO)
                        }
                    })
                    .collect()
            })
            .collect();
        let figure_lines: Vec<Line> = lines
            .iter()
            .zip(&line_codes)
            .map(|(line, code)| Line {
                amount: line.amount,
                code: *code,
            })
            .collect();
        let figures = work_out(&figure_lines, &document_rates, invoice.prices_include_tax)?;
        let mut assessed = Vec::new();
        for (place, (code, parts)) in taxed.codes.iter().zip(&taxed.parts).enumerate() {
            if !code.self_assessed {
                continue;
            }
            let base: i64 = figures
                .nets
                .iter()
                .zip(&line_codes)
                .filter(|(_, code)| **code == Some(place))
                .map(|(net, _)| *net)
                .sum();
            for (part, (_, value)) in parts.iter().enumerate() {
                let rate = value.unwrap_or(Rate::ZERO);
                assessed.push(TaxPart {
                    code: place,
                    part,
                    rate,
                    base,
                    amount: rate
                        .of(base, Rounding::HalfAwayFromZero)
                        .ok_or(grev_business::FiguresError::TooLarge)?,
                });
            }
        }
        Ok(Worked {
            taxed,
            line_codes,
            figures,
            assessed,
            missing,
        })
    }

    /// A contact by id, by one of its numbers, or by its name.
    pub(crate) fn find_party(&self, reference: &str) -> Result<PartyRow, AppError> {
        let reference = reference.trim();
        let not_found = || AppError::ContactNotFound {
            reference: reference.to_owned(),
        };
        let read = self.store.read();
        if let Ok(id) = reference.parse::<PartyId>()
            && let Some(found) = read.party(id)?
        {
            return Ok(found);
        }
        let parties = read.parties()?;
        let numbered = parties.iter().find(|party| {
            [
                &party.customer_number,
                &party.supplier_number,
                &party.employee_number,
            ]
            .iter()
            .any(|number| {
                number
                    .as_deref()
                    .is_some_and(|number| number.eq_ignore_ascii_case(reference))
            })
        });
        if let Some(found) = numbered {
            return Ok(found.clone());
        }
        let named: Vec<&PartyRow> = parties
            .iter()
            .filter(|party| party.name.eq_ignore_ascii_case(reference))
            .collect();
        match named.as_slice() {
            [one] => Ok((*one).clone()),
            _ => Err(not_found()),
        }
    }

    /// A document by id, or by its number: the business's own first, then a supplier's. In a
    /// book from GnuCash documents of different kinds can have the same number, so the kind can
    /// be said before it, as in `bill 000001`.
    pub(crate) fn find_invoice(&self, reference: &str) -> Result<InvoiceRow, AppError> {
        let reference = reference.trim();
        let read = self.store.read();
        if let Ok(id) = reference.parse::<InvoiceId>()
            && let Some(found) = read.invoice(id)?
        {
            return Ok(found);
        }
        let mut numbered = read.invoices_numbered(reference)?;
        let mut number = reference;
        if numbered.is_empty()
            && let Some((kind, rest)) = InvoiceKind::said_before(reference)
        {
            number = rest;
            numbered = read.invoices_numbered(rest)?;
            numbered.retain(|invoice| invoice.kind == kind.code());
        }
        let is_own = |invoice: &InvoiceRow| invoice.number.eq_ignore_ascii_case(number);
        if numbered.iter().any(is_own) {
            numbered.retain(is_own);
        }
        match numbered.as_slice() {
            [] => Err(AppError::InvoiceNotFound {
                reference: reference.to_owned(),
            }),
            [one] => Ok(one.clone()),
            [first, ..] => {
                let mut documents = Vec::with_capacity(numbered.len());
                for invoice in &numbered {
                    let party = read.party(invoice.party)?.map(|party| party.name);
                    documents.push(format!(
                        "{} {number}, {}",
                        kind_of(invoice)?.in_words(),
                        party.unwrap_or_default()
                    ));
                }
                Err(AppError::InvoiceAmbiguous {
                    reference: reference.to_owned(),
                    documents: documents.join("; "),
                    example: format!("{} {number}", kind_of(first)?.in_words()),
                })
            }
        }
    }

    /// Terms by id or by name.
    pub(crate) fn find_terms(&self, reference: &str) -> Result<grev_store::TermsRow, AppError> {
        let reference = reference.trim();
        let read = self.store.read();
        if let Ok(id) = reference.parse::<grev_domain::TermsId>()
            && let Some(found) = read.terms(id)?
        {
            return Ok(found);
        }
        read.terms_list()?
            .into_iter()
            .find(|terms| terms.name.eq_ignore_ascii_case(reference))
            .ok_or_else(|| AppError::TermsNotFound {
                reference: reference.to_owned(),
            })
    }

    /// When a document falls due: as kept, as typed, or as its terms make it; on its own date
    /// where it has no terms.
    pub(crate) fn due_of(&self, invoice: &InvoiceRow) -> Result<Date, AppError> {
        if let Some(due) = invoice.due_date {
            return Ok(due);
        }
        let Some(terms) = invoice.terms else {
            return Ok(invoice.date);
        };
        match self.store.read().terms(terms)? {
            Some(row) => Ok(super::terms::terms_of(&row).due_on(invoice.date)),
            None => Ok(invoice.date),
        }
    }

    /// What is still open on an issued document, in its own currency, which its account is
    /// always kept in: what it left owing, less what is allocated to it. It is below nothing
    /// where that is owed the other way round, as on a document that came to less than nothing.
    pub(crate) fn open_on(&self, invoice: &InvoiceRow) -> Result<i64, AppError> {
        let (Some(txn), Some(account)) = (invoice.txn, invoice.account) else {
            return Ok(invoice.total);
        };
        // What the transaction left owing, not the total: a voucher's lines paid by card were
        // never owed to the employee.
        let read = self.store.read();
        let held = kind_of(invoice)?.owed_sign() * read.held_in(txn, account)?;
        Ok(left_of(held, read.allocated_to(txn, account)?))
    }

    /// One window of the documents of one side, with the figures the list leads with. The list
    /// is worked out once and kept until the book or the day changes, or another is asked for:
    /// each window after the first, and each kind, state, lateness or words it is narrowed by,
    /// only looks through what is kept.
    pub fn invoices_view(&self, query: &InvoicesQuery) -> Result<InvoicesView, AppError> {
        let given = |reference: &Option<String>| {
            reference
                .as_deref()
                .map(str::trim)
                .filter(|text| !text.is_empty())
                .map(str::to_owned)
        };
        let key = InvoiceListKey {
            change: self.store.read().latest_change()?,
            today: self.local_today(),
            side: query.side,
            // Quotes ask for nothing to be paid, so a list of them has figures of its own.
            quotes: query.side == InvoiceSide::Sales && query.kind == Some(InvoiceKind::Quote),
            contact: given(&query.contact)
                .map(|text| self.find_party(&text).map(|party| party.id))
                .transpose()?,
            job: given(&query.job)
                .map(|text| self.find_job(&text).map(|job| job.id))
                .transpose()?,
        };
        let mut kept = self.invoice_lists.borrow_mut();
        // Lists from before the last change or before today are let go first: on a big book
        // each holds tens of thousands of documents.
        kept.retain(|list| list.key.change == key.change && list.key.today == key.today);
        let list = match kept.iter().position(|list| list.key == key) {
            Some(at) => kept.remove(at),
            None => {
                if kept.len() >= KEPT_LISTS {
                    kept.remove(0);
                }
                self.work_out_invoice_list(key)?
            }
        };
        kept.push(list);
        let Some(list) = kept.last() else {
            unreachable!("the list was just put there");
        };

        let words: Vec<String> = query
            .search
            .split_whitespace()
            .map(str::to_lowercase)
            .collect();
        let haystacks = (!words.is_empty()).then(|| list.words());
        let listed: Vec<&ListedEntry> = list
            .entries
            .iter()
            .enumerate()
            .filter(|(at, entry)| {
                query.kind.is_none_or(|wanted| wanted == entry.kind)
                    && query.state.is_none_or(|wanted| wanted == entry.state)
                    // A quote past its day has expired, which owes nothing.
                    && (!query.overdue || (entry.overdue && entry.kind.posts()))
                    && (!query.due || entry.due_soon)
                    && haystacks.is_none_or(|haystacks| {
                        words
                            .iter()
                            .all(|word| haystacks[*at].contains(word.as_str()))
                    })
            })
            .map(|(_, entry)| entry)
            .collect();
        let (start, end) = window(listed.len(), query.offset, query.limit);
        let index = AccountIndex::load(self.store.read())?;
        let invoices = listed[start..end]
            .iter()
            .map(|entry| entry.summary(&index, &list.names))
            .collect::<Result<_, _>>()?;
        Ok(InvoicesView {
            side: query.side,
            currency: list.currency.clone(),
            tiles: list.tiles.clone(),
            match_count: u32::try_from(listed.len()).unwrap_or(u32::MAX),
            offset: u32::try_from(start).unwrap_or(u32::MAX),
            invoices,
        })
    }

    /// Every document a list counts, newest first, each with what is open on it, and the figures
    /// the list leads with. What is open on a posted document is what the open items leave of
    /// its part in its account.
    fn work_out_invoice_list(&self, key: InvoiceListKey) -> Result<InvoiceList, AppError> {
        let read = self.store.read();
        let index = AccountIndex::load(read)?;
        let base = index.commodity(self.book()?.base_currency)?.clone();
        // The figures are of every document on the side, however the list is narrowed: a list of
        // drafts must not say that nothing is overdue.
        let counted: &[InvoiceKind] = if key.quotes {
            &[InvoiceKind::Quote]
        } else {
            InvoiceKind::of_side(key.side)
        };
        let kinds: Vec<&str> = counted.iter().map(|kind| kind.code()).collect();
        let names = names_of(&read)?;
        // Quotes post nothing, so a list of them asks nothing of the open items.
        let open_items = if key.quotes {
            None
        } else {
            Some(self.open_book()?)
        };
        let sent = read.sent_invoices()?;
        let invoiced = if counted.contains(&InvoiceKind::Quote) {
            read.invoiced_quotes()?
        } else {
            HashSet::new()
        };
        let of_job: Option<HashSet<InvoiceId>> = match key.job {
            Some(job) => Some(
                read.invoices_of_job(job)?
                    .into_iter()
                    .map(|invoice| invoice.id)
                    .collect(),
            ),
            None => None,
        };
        // Terms, read as a document with no due date of its own asks for them.
        let mut terms: HashMap<TermsId, Option<grev_store::TermsRow>> = HashMap::new();
        let today = key.today;
        let soon = today
            .checked_add(jiff::Span::new().days(7))
            .unwrap_or(today);
        let month = (today.year(), today.month());
        let mut tiles = TileSums::default();
        let rows = read.listed_invoices(&kinds)?;
        let mut entries = Vec::with_capacity(rows.len());
        for row in rows {
            let kind = InvoiceKind::from_code(&row.kind)
                .ok_or_else(|| corrupt(format!("document {} has kind `{}`", row.id, row.kind)))?;
            let state = InvoiceState::from_code(&row.state)
                .ok_or_else(|| corrupt(format!("document {} has state `{}`", row.id, row.state)))?;
            // A contact or a job says whose documents these are, so it narrows the figures too.
            if key.contact.is_some_and(|wanted| wanted != row.party)
                || of_job.as_ref().is_some_and(|ids| !ids.contains(&row.id))
            {
                continue;
            }
            // What is left on it: below nothing where that is owed the other way round, as on a
            // document that came to less than nothing.
            let sign = kind.owed_sign();
            let open = match (state, row.txn, row.account) {
                // A quote asks for nothing to be paid.
                _ if !kind.posts() => 0,
                (InvoiceState::Draft, _, _) => row.total,
                (_, Some(txn), Some(account)) => {
                    let item = (txn, account);
                    match open_items.as_deref() {
                        Some(book) if book.part(&item).is_some() => {
                            sign * book.open.get(&item).copied().unwrap_or(0)
                        }
                        // An account no longer receivable or payable holds no open items: what
                        // is left on it is read from the book.
                        _ => left_of(
                            sign * read.held_in(txn, account)?,
                            read.allocated_to(txn, account)?,
                        ),
                    }
                }
                _ => 0,
            };
            let due = match (row.due_date, row.terms) {
                (Some(due), _) => due,
                (None, Some(id)) => {
                    let kept = match terms.entry(id) {
                        Entry::Occupied(kept) => kept.into_mut(),
                        Entry::Vacant(slot) => slot.insert(read.terms(id)?),
                    };
                    kept.as_ref().map_or(row.date, |found| {
                        super::terms::terms_of(found).due_on(row.date)
                    })
                }
                (None, None) => row.date,
            };
            // A credit is never due: what is left of one waits to be set against something. Nor
            // is what a document below nothing leaves, which is owed the other way round. A quote
            // is never owed; it is good until its date, and expires after it.
            let posts = kind.posts();
            let owed = kind.credits().is_none() && posts;
            let overdue = if posts {
                owed && state == InvoiceState::Issued && open > 0 && due < today
            } else {
                state == InvoiceState::Issued && row.due_date.is_some_and(|until| until < today)
            };
            // As the Overview counts the bills that are due.
            let due_soon = owed && state == InvoiceState::Issued && open > 0 && due <= soon;
            let in_base = row.currency == base.id;
            // Drafts and expired quotes are counted with no amount, so in any currency.
            if state == InvoiceState::Draft {
                tiles.drafts += 1;
            }
            if !posts {
                // A quote counts by where it stands: expired, waiting for an answer, or accepted
                // and not yet invoiced.
                match state {
                    InvoiceState::Issued if overdue => tiles.expired_count += 1,
                    InvoiceState::Issued => tiles.waiting.add(row.total, in_base),
                    InvoiceState::Accepted if !invoiced.contains(&row.id) => {
                        tiles.to_invoice.add(row.total, in_base);
                    }
                    _ => {}
                }
            } else if overdue {
                tiles.overdue.add(open, in_base);
            }
            if posts {
                // Credits count against what is owed, and so do documents below nothing. Those in
                // another currency are counted apart, as the amounts leave them out.
                if state == InvoiceState::Issued && open != 0 {
                    tiles.open.add(kind.counts() * open, in_base);
                    if due_soon && due >= today {
                        tiles.due_soon.add(open, in_base);
                    }
                    if kind == InvoiceKind::Voucher {
                        tiles.to_reimburse.add(open, in_base);
                    }
                }
                if state != InvoiceState::Draft && (row.date.year(), row.date.month()) == month {
                    tiles.this_month.add(kind.counts() * row.total, in_base);
                }
            }
            entries.push(ListedEntry {
                kind,
                state,
                open,
                due,
                overdue,
                due_soon,
                sent: sent.contains(&row.id),
                row,
            });
        }
        let text = |sum: i128| money(i64::try_from(sum).unwrap_or(i64::MAX), base.scale);
        Ok(InvoiceList {
            key,
            currency: CommodityView::from(&base),
            tiles: InvoiceTiles {
                open: text(tiles.open.amount),
                open_other_currencies: tiles.open.other_currencies,
                overdue: text(tiles.overdue.amount),
                overdue_count: tiles.overdue.count,
                overdue_other_currencies: tiles.overdue.other_currencies,
                this_month: text(tiles.this_month.amount),
                this_month_other_currencies: tiles.this_month.other_currencies,
                drafts: tiles.drafts,
                due_soon: text(tiles.due_soon.amount),
                due_soon_other_currencies: tiles.due_soon.other_currencies,
                to_reimburse: text(tiles.to_reimburse.amount),
                to_reimburse_other_currencies: tiles.to_reimburse.other_currencies,
                waiting: text(tiles.waiting.amount),
                waiting_count: tiles.waiting.count,
                waiting_other_currencies: tiles.waiting.other_currencies,
                to_invoice: text(tiles.to_invoice.amount),
                to_invoice_count: tiles.to_invoice.count,
                to_invoice_other_currencies: tiles.to_invoice.other_currencies,
                expired_count: tiles.expired_count,
            },
            entries,
            names,
            words: OnceCell::new(),
        })
    }

    /// One document, whole.
    pub fn invoice_view(&self, reference: &InvoiceRef) -> Result<InvoicePage, AppError> {
        let invoice = self.find_invoice(&reference.id)?;
        let kind = kind_of(&invoice)?;
        let state = state_of(&invoice)?;
        let read = self.store.read();
        let index = AccountIndex::load(read)?;
        let party = read
            .party(invoice.party)?
            .ok_or_else(|| corrupt(format!("contact {} is missing", invoice.party)))?;
        let currency = index.commodity(invoice.currency)?.clone();
        let scale = currency.scale;
        let lines = read.invoice_lines(invoice.id)?;
        let worked = self.work_out_document(&invoice, &lines)?;
        let jobs: HashMap<JobId, JobRow> =
            read.jobs()?.into_iter().map(|job| (job.id, job)).collect();
        let job_of = |id: Option<JobId>| id.and_then(|id| jobs.get(&id)).map(job_link);
        let link = |linked: &InvoiceRow| link_of(&index, linked);
        let code_view = |code: &TaxCodeRow| InvoiceTaxCodeView {
            id: code.id.to_string(),
            code: code.code.clone(),
            name: code.name.clone(),
        };
        let mut line_views = Vec::with_capacity(lines.len());
        for (place, line) in lines.iter().enumerate() {
            let charge_to = match line.charge_to {
                Some(id) => read.party(id)?.map(|customer| ContactLink {
                    id: customer.id.to_string(),
                    name: customer.name,
                }),
                None => None,
            };
            let charged_by = match line.charge_to {
                Some(_) if state != InvoiceState::Draft => {
                    read.charged_by(line.id)?.as_ref().map(link).transpose()?
                }
                _ => None,
            };
            let charges = match line.charges {
                Some(id) => match read.invoice_line(id)? {
                    Some((bill, cost)) => match read.invoice(bill)? {
                        Some(bill) => {
                            let supplier_name = read
                                .party(bill.party)?
                                .map(|supplier| supplier.name)
                                .unwrap_or_default();
                            let bill_scale = index.commodity(bill.currency)?.scale;
                            Some(CostLink {
                                line: cost.id.to_string(),
                                net: money(self.cost_net(&bill, &cost)?, bill_scale),
                                bill: link(&bill)?,
                                supplier_name,
                            })
                        }
                        None => None,
                    },
                    None => None,
                },
                None => None,
            };
            line_views.push(InvoicePageLine {
                id: line.id.to_string(),
                description: line.description.clone(),
                quantity: exact_text(line.quantity)?,
                price: exact_text(line.price)?,
                unit: line.unit.clone(),
                discount: percent_text(Rate::new(line.discount.0, line.discount.1)?),
                account: line
                    .account
                    .map(|account| index.account_ref(account))
                    .transpose()?,
                tax_code: worked.line_codes[place].map(|code| code_view(&worked.taxed.codes[code])),
                period_from: line.period_from.map(|date| date.to_string()),
                period_to: line.period_to.map(|date| date.to_string()),
                amount: money(line.amount, scale),
                net: money(worked.figures.nets[place], scale),
                card: line.card,
                job: job_of(line.job),
                charge_to,
                charged_by,
                charges,
            });
        }
        let percent = |rate: Rate| rate.to_percent(Rate::MAX_PERCENT_PLACES);
        let rate_values = read.tax_rate_values(None)?;
        let taxes: Vec<InvoicePageTax> = if state == InvoiceState::Draft {
            worked
                .figures
                .taxes
                .iter()
                .filter(|part| !worked.taxed.codes[part.code].self_assessed)
                .chain(&worked.assessed)
                .map(|part| {
                    let code = &worked.taxed.codes[part.code];
                    let (rate, _) = &worked.taxed.parts[part.code][part.part];
                    InvoicePageTax {
                        code: code.code.clone(),
                        code_name: code.name.clone(),
                        rate_code: rate.code.clone(),
                        rate_name: rate.name.clone(),
                        rate: if super::tax::is_fixed(rate, &rate_values) {
                            String::new()
                        } else {
                            percent(part.rate)
                        },
                        base: money(part.base, scale),
                        amount: money(part.amount, scale),
                    }
                })
                .collect()
        } else {
            let codes = read.tax_codes()?;
            let rates = read.tax_rates()?;
            read.invoice_taxes(invoice.id)?
                .iter()
                .map(|tax| {
                    let code = codes.iter().find(|code| code.id == tax.tax_code);
                    let rate = rates.iter().find(|rate| rate.id == tax.tax_rate);
                    Ok(InvoicePageTax {
                        code: code.map(|code| code.code.clone()).unwrap_or_default(),
                        code_name: code.map(|code| code.name.clone()).unwrap_or_default(),
                        rate_code: rate.map(|rate| rate.code.clone()).unwrap_or_default(),
                        rate_name: rate.map(|rate| rate.name.clone()).unwrap_or_default(),
                        rate: if was_fixed(tax) {
                            String::new()
                        } else {
                            percent(Rate::new(tax.rate.0, tax.rate.1)?)
                        },
                        base: money(tax.base, scale),
                        amount: money(tax.amount, scale),
                    })
                })
                .collect::<Result<_, AppError>>()?
        };
        let credits = match invoice.credits {
            Some(id) => read.invoice(id)?.as_ref().map(link).transpose()?,
            None => None,
        };
        let credited_by = read
            .invoices_crediting(invoice.id)?
            .iter()
            .map(link)
            .collect::<Result<_, _>>()?;
        let terms_name = match invoice.terms {
            Some(terms) => read.terms(terms)?.map(|row| row.name).unwrap_or_default(),
            None => String::new(),
        };
        let (net, tax, rounding, total) = if state == InvoiceState::Draft {
            (
                worked.figures.net,
                worked.figures.tax,
                worked.figures.rounding,
                worked.figures.total,
            )
        } else {
            (invoice.net, invoice.tax, invoice.rounding, invoice.total)
        };
        let now = self.environment.now();
        let mut problems = Vec::new();
        let mut country_vat = None;
        if state != InvoiceState::Draft {
            country_vat = self.posted_country_vat(&index, &invoice)?;
        } else if kind == InvoiceKind::Quote {
            problems.extend(self.plan_quote(&invoice, &lines, now).err());
        } else {
            // A template's problems are those the invoices it makes would have, and it leaves out
            // what they would. What they would give is at the rate of each one's own date.
            let template = kind == InvoiceKind::Template;
            let probe = InvoiceRow {
                kind: if template {
                    InvoiceKind::Invoice.code().to_owned()
                } else {
                    invoice.kind.clone()
                },
                ..invoice.clone()
            };
            match self.plan_issue(&probe, &lines, None, now) {
                Ok(plan) => {
                    country_vat = self
                        .planned_country_vat(&index, &plan)?
                        .filter(|vat| !template || matches!(vat, CountryVat::LeftOut(_)));
                }
                Err(error) => problems.push(error),
            }
        }
        let problems = problems.iter().map(AppError::report).collect();
        let open = if state == InvoiceState::Draft || !kind.posts() {
            0
        } else {
            self.open_on(&invoice)?
        };
        let quote = match invoice.quote {
            Some(id) => read.invoice(id)?.as_ref().map(link).transpose()?,
            None => None,
        };
        let invoiced_by = if kind == InvoiceKind::Quote {
            read.invoices_from_quote(invoice.id)?
                .iter()
                .map(link)
                .collect::<Result<_, _>>()?
        } else {
            Vec::new()
        };
        let schedule = match invoice.schedule {
            Some(id) => match read.schedule(id)? {
                Some(row) => Some(self.schedule_view(&index, &row)?),
                None => None,
            },
            None => None,
        };
        let (costs_waiting, costs_elsewhere) =
            if kind == InvoiceKind::Invoice && state == InvoiceState::Draft {
                let costs = read.costs_to_charge(Some(invoice.party))?;
                let in_its_own = costs
                    .iter()
                    .filter(|cost| cost.bill.currency == invoice.currency)
                    .count();
                (in_its_own, costs.len() - in_its_own)
            } else {
                (0, 0)
            };
        let makes = if state == InvoiceState::Draft && kind != InvoiceKind::Quote {
            self.owed_account_to_make(&index, kind.account_role(), &currency, party.id)?
        } else {
            None
        };
        let settled_by = match (invoice.txn, invoice.account) {
            (Some(txn), Some(account)) if state != InvoiceState::Draft => {
                let book = self.open_book()?;
                book.settled_views(
                    txn,
                    book.allocations.iter().filter(|allocation| {
                        allocation.account == account
                            && (allocation.debit == txn || allocation.credit == txn)
                    }),
                    scale,
                )
            }
            _ => Vec::new(),
        };
        Ok(InvoicePage {
            id: invoice.id.to_string(),
            kind,
            state,
            number: invoice.number.clone(),
            their_number: invoice.their_number.clone(),
            contact: summary_of(&party),
            date: invoice.date.to_string(),
            supply_date: invoice.supply_date.map(|date| date.to_string()),
            due_date: match (kind.credits(), kind) {
                (None, InvoiceKind::Quote) => invoice.due_date.map(|until| until.to_string()),
                (None, _) => Some(self.due_of(&invoice)?.to_string()),
                (Some(_), _) => None,
            },
            due_typed: invoice.due_date.map(|date| date.to_string()),
            currency: CommodityView::from(&currency),
            prices_include_tax: invoice.prices_include_tax,
            terms: invoice.terms.map(|terms| terms.to_string()),
            terms_name,
            order_ref: invoice.order_ref.clone(),
            buyer_ref: invoice.buyer_ref.clone(),
            notes: invoice.notes.clone(),
            memo: invoice.memo.clone(),
            lines: line_views,
            taxes,
            country_vat,
            net: money(net, scale),
            tax: money(tax, scale),
            rounding: money(rounding, scale),
            total: money(total, scale),
            open: money(open, scale),
            credits,
            credited_by,
            settled_by,
            transaction: invoice.txn.map(|txn| txn.to_string()),
            account: invoice
                .account
                .map(|account| index.account_ref(account))
                .transpose()?,
            document: match invoice.document {
                Some(document) => read.document(document)?.as_ref().map(summary_of_document),
                None => None,
            },
            sends: read
                .invoice_sends(invoice.id)?
                .into_iter()
                .map(|sent| {
                    let copy = match sent.document {
                        Some(document) => {
                            read.document(document)?.as_ref().map(summary_of_document)
                        }
                        None => None,
                    };
                    Ok::<_, AppError>(InvoiceSentView {
                        at: sent.sent_at.to_string(),
                        how: sent.how,
                        format: sent.format,
                        note: sent.note,
                        copy,
                    })
                })
                .collect::<Result<_, _>>()?,
            document_format: crate::api::DocumentFormat::from_code(&party.document_format),
            created_at: invoice.created_at.to_string(),
            makes,
            issued_at: invoice.issued_at.map(|at| at.to_string()),
            problems,
            job: job_of(invoice.job),
            quote,
            invoiced_by,
            expired: kind == InvoiceKind::Quote
                && state == InvoiceState::Issued
                && invoice
                    .due_date
                    .is_some_and(|until| until < self.local_today()),
            schedule,
            repeat_issues: invoice.repeat_issues,
            costs_waiting: u32::try_from(costs_waiting).unwrap_or(u32::MAX),
            costs_elsewhere: u32::try_from(costs_elsewhere).unwrap_or(u32::MAX),
        })
    }
}

/// How many lists of documents are kept at once: enough for Sales, Purchases, quotes and a
/// contact's or a job's.
const KEPT_LISTS: usize = 4;

/// What a list of documents was worked out for: after which change, on which day, and which
/// documents it counts.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct InvoiceListKey {
    change: i64,
    today: Date,
    side: InvoiceSide,
    /// Quotes alone, which have figures of their own.
    quotes: bool,
    contact: Option<PartyId>,
    job: Option<JobId>,
}

/// A list of documents as last worked out, kept until the book or the day changes or another is
/// asked for: every document it counts, and the figures it leads with.
pub(crate) struct InvoiceList {
    key: InvoiceListKey,
    /// The book's own currency, which the figures are in.
    currency: CommodityView,
    tiles: InvoiceTiles,
    /// Newest first, as the list shows them.
    entries: Vec<ListedEntry>,
    names: HashMap<PartyId, String>,
    /// Each entry's words to search, in lower case, once a search has asked for them.
    words: OnceCell<Vec<String>>,
}

impl InvoiceList {
    /// What each entry is found by: its numbers, its contact's name, its notes and its order
    /// reference.
    fn words(&self) -> &[String] {
        self.words.get_or_init(|| {
            self.entries
                .iter()
                .map(|entry| {
                    let row = &entry.row;
                    let name = self.names.get(&row.party).map_or("", String::as_str);
                    format!(
                        "{} {} {name} {} {}",
                        row.number, row.their_number, row.notes, row.order_ref
                    )
                    .to_lowercase()
                })
                .collect()
        })
    }
}

/// A document in a list, with what the list worked out for it.
struct ListedEntry {
    row: ListedInvoice,
    kind: InvoiceKind,
    state: InvoiceState,
    /// What is still to be paid or credited on it: below nothing where it is owed the other way
    /// round.
    open: i64,
    /// When it falls due, as kept or as its terms make it.
    due: Date,
    overdue: bool,
    /// Owed, and due within seven days or overdue.
    due_soon: bool,
    sent: bool,
}

impl ListedEntry {
    fn summary(
        &self,
        index: &AccountIndex,
        names: &HashMap<PartyId, String>,
    ) -> Result<InvoiceSummary, AppError> {
        let row = &self.row;
        let currency = index.commodity(row.currency)?;
        let posts = self.kind.posts();
        let owed = self.kind.credits().is_none() && posts;
        Ok(InvoiceSummary {
            id: row.id.to_string(),
            kind: self.kind,
            state: self.state,
            number: row.number.clone(),
            their_number: row.their_number.clone(),
            date: row.date.to_string(),
            due_date: if posts {
                (owed && self.state != InvoiceState::Draft).then(|| self.due.to_string())
            } else {
                row.due_date.map(|until| until.to_string())
            },
            contact: row.party.to_string(),
            contact_name: names.get(&row.party).cloned().unwrap_or_default(),
            currency: CommodityView::from(currency),
            total: money(row.total, currency.scale),
            open: money(self.open, currency.scale),
            overdue: self.overdue,
            sent: self.sent,
        })
    }
}

/// Where a window of `limit` from `offset` starts and ends among `count` listed: every one from
/// `offset` on, where no limit is given.
pub(super) fn window(count: usize, offset: u32, limit: Option<u32>) -> (usize, usize) {
    let start = (offset as usize).min(count);
    let end = limit.map_or(count, |limit| {
        start.saturating_add(limit as usize).min(count)
    });
    (start, end)
}

/// The sums a list's tiles show, before they are written as text.
#[derive(Default)]
struct TileSums {
    open: Tally,
    overdue: Tally,
    this_month: Tally,
    drafts: u32,
    due_soon: Tally,
    to_reimburse: Tally,
    waiting: Tally,
    to_invoice: Tally,
    expired_count: u32,
}

/// What is left of what a document put in its account, once as much as `allocated` has been set
/// against it.
fn left_of(held: i64, allocated: i64) -> i64 {
    held.signum() * (held.abs() - allocated)
}

/// What one tile counts: what those in its currency come to and how many they are, and how many
/// more there are in other currencies, which the amount leaves out.
#[derive(Default)]
pub(super) struct Tally {
    pub(super) amount: i128,
    pub(super) count: u32,
    pub(super) other_currencies: u32,
}

impl Tally {
    /// Counts one, and adds what it comes to where that is in the tile's currency.
    pub(super) fn add(&mut self, amount: i64, in_its_currency: bool) {
        if in_its_currency {
            self.amount += i128::from(amount);
            self.count += 1;
        } else {
            self.other_currencies += 1;
        }
    }
}
