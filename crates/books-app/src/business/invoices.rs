//! Business documents: drafts written and changed and deleted, and what each document says,
//! alone and in lists. Issuing, entering, cancelling and the rest are in `issue`.
//!
//! A draft keeps its lines' amounts and its totals whenever it is saved, worked out from the
//! rates on its tax point as they stand then. Issuing works them out once more, and keeps them.

use std::collections::HashMap;

use books_business::{Exact, Figures, Line, TaxPart, line_amount, work_out};
use books_domain::{Amount, Date, InvoiceId, InvoiceLineId, PartyId, Rate, Rounding};
use books_store::{InvoiceLineRow, InvoiceRow, PartyRow, TaxCodeRow, TaxRateRow, TaxRateValueRow};

use super::{percent_or_zero, percent_text, tidy};
use crate::accounts::AccountIndex;
use crate::actions::parse_date;
use crate::api::{
    CommodityView, ContactSummary, Created, InvoiceKind, InvoiceLineInput, InvoiceLink,
    InvoicePage, InvoicePageLine, InvoicePageTax, InvoiceRef, InvoiceSentView, InvoiceSide,
    InvoiceState, InvoiceSummary, InvoiceTaxCodeView, InvoiceTiles, InvoicesQuery, InvoicesView,
    SaveInvoice,
};
use crate::app::{App, Done, commands};
use crate::documents::summary as summary_of_document;
use crate::error::AppError;

impl InvoiceKind {
    pub(crate) const fn code(self) -> &'static str {
        match self {
            InvoiceKind::Invoice => "invoice",
            InvoiceKind::CreditNote => "credit_note",
            InvoiceKind::Bill => "bill",
            InvoiceKind::SupplierCredit => "supplier_credit",
            InvoiceKind::Voucher => "voucher",
        }
    }

    pub(crate) fn from_code(code: &str) -> Option<InvoiceKind> {
        match code {
            "invoice" => Some(InvoiceKind::Invoice),
            "credit_note" => Some(InvoiceKind::CreditNote),
            "bill" => Some(InvoiceKind::Bill),
            "supplier_credit" => Some(InvoiceKind::SupplierCredit),
            "voucher" => Some(InvoiceKind::Voucher),
            _ => None,
        }
    }

    pub const fn side(self) -> InvoiceSide {
        match self {
            InvoiceKind::Invoice | InvoiceKind::CreditNote => InvoiceSide::Sales,
            _ => InvoiceSide::Purchases,
        }
    }

    /// The kinds on one side.
    pub(crate) fn of_side(side: InvoiceSide) -> &'static [InvoiceKind] {
        match side {
            InvoiceSide::Sales => &[InvoiceKind::Invoice, InvoiceKind::CreditNote],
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
            InvoiceKind::Invoice | InvoiceKind::CreditNote => "customer",
            InvoiceKind::Bill | InvoiceKind::SupplierCredit => "supplier",
            InvoiceKind::Voucher => "employee",
        }
    }

    /// The series its numbers come from.
    pub(crate) const fn series(self) -> &'static str {
        match self {
            InvoiceKind::Invoice => "invoice",
            InvoiceKind::CreditNote => "credit_note",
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

    /// The role of the account its total is posted to.
    pub(crate) const fn account_role(self) -> &'static str {
        match self.side() {
            InvoiceSide::Sales => "receivable",
            InvoiceSide::Purchases => "payable",
        }
    }

    /// The sign of its total in that account: a debit for an invoice and a supplier's credit,
    /// a credit for a credit note, a bill and a voucher.
    pub(crate) const fn owed_sign(self) -> i64 {
        match self {
            InvoiceKind::Invoice | InvoiceKind::SupplierCredit => 1,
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
        }
    }

    pub(crate) fn from_code(code: &str) -> Option<InvoiceState> {
        match code {
            "draft" => Some(InvoiceState::Draft),
            "issued" => Some(InvoiceState::Issued),
            "cancelled" => Some(InvoiceState::Cancelled),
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

fn corrupt(what: String) -> AppError {
    AppError::Store(books_store::StoreError::Corrupt { what })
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

/// An amount in a currency's smallest units, as decimal text.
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

pub(crate) fn money(minor: i64, scale: books_domain::Scale) -> String {
    Amount::from_minor(minor).to_decimal(scale)
}

/// A stored exact figure as decimal text.
fn exact_text((num, den): (i64, i64)) -> Result<String, AppError> {
    Ok(Exact::new(num, den)?.to_decimal())
}

/// The tax codes a document's lines are taxed under, in order of first use, each with its
/// rates and their values on the document's tax point.
pub(crate) struct Taxed {
    pub(crate) codes: Vec<TaxCodeRow>,
    /// Each code's parts: the rate, and its value on the tax point where it has one.
    pub(crate) parts: Vec<Vec<(TaxRateRow, Option<Rate>)>>,
}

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
    /// A code with a rate that has no value on the tax point, and that day.
    pub(crate) missing: Option<(String, Date)>,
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
        let currency = match &request.currency {
            Some(code) if !code.trim().is_empty() => {
                self.find_commodity(code.trim())?
                    .ok_or_else(|| AppError::CommodityNotFound {
                        code: code.trim().to_owned(),
                    })?
                    .id
            }
            _ => party.currency.unwrap_or(book.base_currency),
        };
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
        let id = existing.as_ref().map_or_else(
            || InvoiceId::from_uuid(self.environment.new_uuid()),
            |found| found.id,
        );
        let prices_include_tax = request
            .prices_include_tax
            .unwrap_or(party.prices_include_tax);
        let scale = index.commodity(currency)?.scale;
        let lines = match (&credits, request.lines.is_empty(), &existing) {
            // A new credit given no lines takes those of what it credits.
            (Some(credited), true, None) => read
                .invoice_lines(credited.id)?
                .into_iter()
                .map(|line| InvoiceLineRow {
                    id: InvoiceLineId::from_uuid(self.environment.new_uuid()),
                    ..line
                })
                .collect(),
            _ => self.draft_lines(kind, &request.lines, &party, &index, scale)?,
        };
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
        };
        let worked = self.work_out_document(&row, &lines)?;
        row.net = worked.figures.net;
        row.tax = worked.figures.tax;
        row.rounding = worked.figures.rounding;
        row.total = worked.figures.total;

        let new = self.change(commands::INVOICE_SAVE, &party.name);
        let fresh = existing.is_none();
        let committed = self.store.write(&new, |writer| {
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
        let new = self.change(commands::INVOICE_DELETE, &name);
        let committed = self
            .store
            .write(&new, |writer| writer.delete_invoice(invoice.id))?;
        Ok((
            crate::api::CommandResult::InvoiceDeleted(Created {
                id: invoice.id.to_string(),
            }),
            committed.change_set,
            committed.tables,
        ))
    }

    /// A draft's lines as typed, checked, with their amounts. An account left out is the
    /// contact's own for its side, where it has one.
    fn draft_lines(
        &self,
        kind: InvoiceKind,
        inputs: &[InvoiceLineInput],
        party: &PartyRow,
        index: &AccountIndex,
        scale: books_domain::Scale,
    ) -> Result<Vec<InvoiceLineRow>, AppError> {
        let fallback = match kind.side() {
            InvoiceSide::Sales => party.income_account,
            InvoiceSide::Purchases => party.expense_account,
        };
        let mut lines = Vec::with_capacity(inputs.len());
        for (place, input) in inputs.iter().enumerate() {
            let number = u32::try_from(place + 1).unwrap_or(u32::MAX);
            let wrong = |why: &'static str| AppError::InvoiceLine { line: number, why };
            let quantity = match input.quantity.trim() {
                "" => Exact::ONE,
                text => Exact::parse(text).map_err(|_| wrong("quantity"))?,
            };
            let price = Exact::parse(input.price.trim()).map_err(|_| wrong("price"))?;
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
                    let row = index.resolve(text)?;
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
            });
        }
        Ok(lines)
    }

    /// Works out a document's figures from its lines and the rates on its tax point.
    pub(crate) fn work_out_document(
        &self,
        invoice: &InvoiceRow,
        lines: &[InvoiceLineRow],
    ) -> Result<Worked, AppError> {
        let read = self.store.read();
        let tax_point = invoice.supply_date.unwrap_or(invoice.date);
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
            let mut parts = Vec::with_capacity(code.parts.len());
            for (_, rate_id) in &code.parts {
                let rate = rates
                    .iter()
                    .find(|rate| rate.id == *rate_id)
                    .ok_or_else(|| corrupt(format!("tax rate {rate_id} is missing")))?
                    .clone();
                let value = super::tax::value_on(&values, rate.id, tax_point);
                if value.is_none() && missing.is_none() {
                    missing = Some((code.code.clone(), tax_point));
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
                        .ok_or(books_business::FiguresError::TooLarge)?,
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

    /// A document by id, or by its number: the business's own first, then a supplier's.
    pub(crate) fn find_invoice(&self, reference: &str) -> Result<InvoiceRow, AppError> {
        let reference = reference.trim();
        let read = self.store.read();
        if let Ok(id) = reference.parse::<InvoiceId>()
            && let Some(found) = read.invoice(id)?
        {
            return Ok(found);
        }
        let mut numbered = read.invoices_numbered(reference)?;
        numbered.sort_by_key(|invoice| !invoice.number.eq_ignore_ascii_case(reference));
        numbered
            .into_iter()
            .next()
            .ok_or_else(|| AppError::InvoiceNotFound {
                reference: reference.to_owned(),
            })
    }

    /// Terms by id or by name.
    pub(crate) fn find_terms(&self, reference: &str) -> Result<books_store::TermsRow, AppError> {
        let reference = reference.trim();
        let read = self.store.read();
        if let Ok(id) = reference.parse::<books_domain::TermsId>()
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

    /// What is still open on an issued document, as a positive figure in its account's
    /// currency: its total less what is allocated to it.
    pub(crate) fn open_on(&self, invoice: &InvoiceRow) -> Result<i64, AppError> {
        let (Some(txn), Some(account)) = (invoice.txn, invoice.account) else {
            return Ok(invoice.total.abs());
        };
        // What the transaction left owing, not the total: a voucher's lines paid by card were
        // never owed to the employee.
        let read = self.store.read();
        Ok(read.held_in(txn, account)?.abs() - read.allocated_to(txn, account)?)
    }

    /// The documents of one side, with the figures the list leads with.
    pub fn invoices_view(&self, query: &InvoicesQuery) -> Result<InvoicesView, AppError> {
        let read = self.store.read();
        let index = AccountIndex::load(read)?;
        let book = self.book()?;
        let base = index.commodity(book.base_currency)?.clone();
        let kinds: Vec<&str> = InvoiceKind::of_side(query.side)
            .iter()
            .filter(|kind| query.kind.is_none_or(|wanted| wanted == **kind))
            .map(|kind| kind.code())
            .collect();
        let names: HashMap<PartyId, String> = read
            .parties()?
            .into_iter()
            .map(|party| (party.id, party.name))
            .collect();
        let allocated = read.allocated_by_txn()?;
        let held = read.held_by_invoice()?;
        let sent = read.sent_invoices()?;
        let today = self.local_today();
        let words: Vec<String> = query
            .search
            .split_whitespace()
            .map(str::to_lowercase)
            .collect();
        let contact: Option<PartyId> = query
            .contact
            .as_deref()
            .and_then(|text| text.trim().parse().ok());
        let soon = today
            .checked_add(jiff::Span::new().days(7))
            .unwrap_or(today);
        let month = (today.year(), today.month());
        let mut tiles = TileSums::default();
        let mut invoices = Vec::new();
        for invoice in read.invoices(&kinds)? {
            let kind = kind_of(&invoice)?;
            let state = state_of(&invoice)?;
            if query.state.is_some_and(|wanted| wanted != state)
                || contact.is_some_and(|wanted| wanted != invoice.party)
            {
                continue;
            }
            let name = names.get(&invoice.party).cloned().unwrap_or_default();
            if !words.is_empty() {
                let haystack = format!(
                    "{} {} {} {} {}",
                    invoice.number, invoice.their_number, name, invoice.notes, invoice.order_ref
                )
                .to_lowercase();
                if !words.iter().all(|word| haystack.contains(word.as_str())) {
                    continue;
                }
            }
            let open = match (state, invoice.txn) {
                (InvoiceState::Draft, _) => invoice.total.abs(),
                (_, Some(txn)) => {
                    held.get(&invoice.id).copied().unwrap_or(0).abs()
                        - allocated.get(&txn).copied().unwrap_or(0)
                }
                _ => 0,
            };
            let due = self.due_of(&invoice)?;
            // A credit is never due: what is left of one waits to be set against something.
            let owed = kind.credits().is_none();
            let overdue = owed && state == InvoiceState::Issued && open > 0 && due < today;
            let currency = index.commodity(invoice.currency)?;
            if invoice.currency == base.id {
                // Credits count against what is owed.
                let signed = if kind.credits().is_some() {
                    -open
                } else {
                    open
                };
                match state {
                    InvoiceState::Draft => tiles.drafts += 1,
                    InvoiceState::Issued => {
                        tiles.open += i128::from(signed);
                        if overdue {
                            tiles.overdue += i128::from(signed);
                            tiles.overdue_count += 1;
                        }
                        if owed && open > 0 && due >= today && due <= soon {
                            tiles.due_soon += i128::from(signed);
                        }
                        if kind == InvoiceKind::Voucher {
                            tiles.to_reimburse += i128::from(signed);
                        }
                    }
                    InvoiceState::Cancelled => {}
                }
                if state != InvoiceState::Draft
                    && (invoice.date.year(), invoice.date.month()) == month
                {
                    let total = if kind.credits().is_some() {
                        -invoice.total.abs()
                    } else {
                        invoice.total.abs()
                    };
                    tiles.this_month += i128::from(total);
                }
            }
            invoices.push(InvoiceSummary {
                id: invoice.id.to_string(),
                kind,
                state,
                number: invoice.number.clone(),
                their_number: invoice.their_number.clone(),
                date: invoice.date.to_string(),
                due_date: (owed && state != InvoiceState::Draft).then(|| due.to_string()),
                contact: invoice.party.to_string(),
                contact_name: name,
                currency: CommodityView::from(currency),
                total: money(invoice.total, currency.scale),
                open: money(open, currency.scale),
                overdue,
                sent: sent.contains(&invoice.id),
            });
        }
        let text = |sum: i128| money(i64::try_from(sum).unwrap_or(i64::MAX), base.scale);
        Ok(InvoicesView {
            side: query.side,
            currency: CommodityView::from(&base),
            tiles: InvoiceTiles {
                open: text(tiles.open),
                overdue: text(tiles.overdue),
                overdue_count: tiles.overdue_count,
                this_month: text(tiles.this_month),
                drafts: tiles.drafts,
                due_soon: text(tiles.due_soon),
                to_reimburse: text(tiles.to_reimburse),
            },
            invoices,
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
        let code_view = |code: &TaxCodeRow| InvoiceTaxCodeView {
            id: code.id.to_string(),
            code: code.code.clone(),
            name: code.name.clone(),
        };
        let mut line_views = Vec::with_capacity(lines.len());
        for (place, line) in lines.iter().enumerate() {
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
            });
        }
        let percent = |rate: Rate| rate.to_percent(Rate::MAX_PERCENT_PLACES);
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
                        rate: percent(part.rate),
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
                        rate: percent(Rate::new(tax.rate.0, tax.rate.1)?),
                        base: money(tax.base, scale),
                        amount: money(tax.amount, scale),
                    })
                })
                .collect::<Result<_, AppError>>()?
        };
        let link = |linked: &InvoiceRow| link_of(&index, linked);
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
        let problems = if state == InvoiceState::Draft {
            match self.plan_issue(&invoice, &lines, None, self.environment.now()) {
                Ok(_) => Vec::new(),
                Err(error) => vec![error.report()],
            }
        } else {
            Vec::new()
        };
        let open = if state == InvoiceState::Draft {
            0
        } else {
            self.open_on(&invoice)?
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
            due_date: match kind.credits() {
                None => Some(self.due_of(&invoice)?.to_string()),
                Some(_) => None,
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
            issued_at: invoice.issued_at.map(|at| at.to_string()),
            problems,
        })
    }
}

/// The sums a list's tiles show, before they are written as text.
#[derive(Default)]
struct TileSums {
    open: i128,
    overdue: i128,
    overdue_count: u32,
    this_month: i128,
    drafts: u32,
    due_soon: i128,
    to_reimburse: i128,
}
