//! The business records an import planned, as they are written into the new book, and the check
//! of what they leave open.
//!
//! What transactions name, such as the contacts they are with, is written before them. What
//! names transactions, such as the documents posted as them, is written after.

use books_domain::SeriesId;
use books_import::{
    ContactRole, PlannedBusiness, PlannedContact, PlannedDetails, PlannedDocument, PlannedLine,
    PlannedTax, PlannedTaxCode, PlannedTaxRate,
};
use books_store::{
    Address, AllocationRow, BusinessRow, InvoiceLineRow, InvoiceRow, InvoiceTaxRow, JobRow,
    PartyRow, SeriesRow, StoreError, TaxCodeRow, TaxRateRow, TaxRateValueRow, TermsRow, Writer,
};
use uuid::Uuid;

use super::DEFAULT_SERIES;
use super::contacts::plain_contact;
use super::invoices::money;
use crate::accounts::AccountIndex;
use crate::app::App;
use crate::error::AppError;

/// What says that a tax code or a rate came from GnuCash, where a pack's name would be.
pub(crate) const FROM_GNUCASH: &str = "gnucash";

/// The series the new book numbers from: for each kind the one GnuCash's numbers carry on in,
/// or the one every business starts with; and the closed ones that hold the numbers GnuCash
/// gave. A book with no business has none.
pub(crate) fn series_rows(
    planned: &PlannedBusiness,
    mut new_id: impl FnMut() -> Uuid,
) -> Vec<SeriesRow> {
    if planned.details.is_none() {
        return Vec::new();
    }
    let mut rows: Vec<SeriesRow> = DEFAULT_SERIES
        .iter()
        .map(|(kind, name, pattern, yearly)| {
            let carried = planned.numbering.iter().find(|one| one.kind == *kind);
            SeriesRow {
                id: SeriesId::from_uuid(new_id()),
                kind: (*kind).to_owned(),
                name: (*name).to_owned(),
                pattern: carried.map_or_else(|| (*pattern).to_owned(), |one| one.pattern.clone()),
                // GnuCash's numbers never start again.
                yearly: *yearly && carried.is_none(),
                first: carried.map_or(1, |one| i64::from(one.first)),
                active: true,
            }
        })
        .collect();
    rows.extend(planned.closed_series.iter().map(|closed| SeriesRow {
        id: closed.id,
        kind: closed.kind.to_owned(),
        name: closed.name.to_owned(),
        pattern: closed.pattern.clone(),
        yearly: false,
        first: past_gnucash(planned, closed.kind),
        active: false,
    }));
    rows
}

/// One more than any number GnuCash gave a kind of document, for a closed series that someone
/// opens again. In GnuCash, credits were numbered with what they credit.
fn past_gnucash(planned: &PlannedBusiness, kind: &str) -> i64 {
    let counted_as = match kind {
        "credit_note" => "invoice",
        other => other,
    };
    planned
        .numbering
        .iter()
        .find(|one| one.kind == counted_as)
        .map_or(1, |one| i64::from(one.first))
}

/// Writes what the book's transactions name, and what stands on its own: the business, the
/// accounts for what is owed, terms, tax, contacts, jobs and series.
pub(crate) fn write_records(
    writer: &Writer<'_>,
    planned: &PlannedBusiness,
    series: &[SeriesRow],
) -> Result<(), StoreError> {
    let Some(details) = &planned.details else {
        return Ok(());
    };
    for (account, role) in &planned.roles {
        writer.set_account_role(*account, role)?;
    }
    for terms in &planned.terms {
        writer.insert_terms(&TermsRow {
            id: terms.id,
            name: terms.name.clone(),
            kind: terms.terms.kind.code().to_owned(),
            due: terms.terms.due,
            cutoff: terms.terms.cutoff,
            discount_days: terms.terms.discount_days,
            discount: terms.terms.discount,
            active: terms.active,
        })?;
    }
    for rate in &planned.rates {
        writer.insert_tax_rate(&rate_row(rate))?;
        for (id, from, value) in &rate.values {
            writer.insert_tax_rate_value(&TaxRateValueRow {
                id: *id,
                rate: rate.id,
                from: *from,
                value: *value,
                source: "GnuCash".to_owned(),
            })?;
        }
    }
    for code in &planned.codes {
        writer.insert_tax_code(&code_row(code))?;
    }
    for contact in &planned.contacts {
        writer.insert_party(&contact_row(contact))?;
    }
    for job in &planned.jobs {
        writer.insert_job(&JobRow {
            id: job.id,
            party: job.contact,
            number: job.number.clone(),
            name: job.name.clone(),
            reference: job.reference.clone(),
            rate: job.rate.map(|rate| (rate.numerator(), rate.denominator())),
            notes: String::new(),
            open: job.open,
        })?;
    }
    for one in series {
        writer.insert_series(one)?;
    }
    writer.put_business(&business_row(details))
}

/// Writes the documents, each with its lines, and what settles what. A document is written as a
/// draft and then issued, as any is: once it is issued, its lines and its transaction are not
/// to be touched.
pub(crate) fn write_documents(
    writer: &Writer<'_>,
    planned: &PlannedBusiness,
) -> Result<(), StoreError> {
    for document in &planned.documents {
        let draft = draft_row(document);
        writer.insert_invoice(&draft)?;
        let lines: Vec<InvoiceLineRow> = document.lines.iter().zip(0..).map(line_row).collect();
        writer.put_invoice_lines(document.id, &lines)?;
        let Some(posting) = &document.posting else {
            continue;
        };
        for tax in document.taxes.iter().zip(0..).map(tax_row) {
            writer.insert_invoice_tax(document.id, &tax)?;
        }
        writer.update_invoice(&InvoiceRow {
            state: "issued".to_owned(),
            due_date: Some(posting.due),
            account: Some(posting.account),
            txn: Some(posting.txn),
            series: Some(posting.series),
            number: document.number.clone(),
            issued_at: Some(posting.at),
            ..draft
        })?;
    }
    for allocation in &planned.allocations {
        writer.insert_allocation(&AllocationRow {
            id: allocation.id,
            party: allocation.contact,
            account: allocation.account,
            debit: allocation.debit,
            credit: allocation.credit,
            amount: allocation.amount,
            date: allocation.date,
        })?;
    }
    Ok(())
}

fn lines_only(lines: &str) -> Address {
    Address {
        lines: lines.to_owned(),
        ..Address::default()
    }
}

fn business_row(details: &PlannedDetails) -> BusinessRow {
    BusinessRow {
        name: details.name.clone(),
        address: lines_only(&details.address),
        contact: details.contact.clone(),
        email: details.email.clone(),
        phone: details.phone.clone(),
        website: details.website.clone(),
        vat_id: details.vat_id.clone(),
        tax_number: details.tax_number.clone(),
        language: "en".to_owned(),
        ..BusinessRow::default()
    }
}

fn rate_row(rate: &PlannedTaxRate) -> TaxRateRow {
    TaxRateRow {
        id: rate.id,
        code: rate.code.clone(),
        name: rate.name.clone(),
        pack: FROM_GNUCASH.to_owned(),
        sales_account: rate.account,
        purchases_account: rate.account,
        active: rate.active,
    }
}

/// A tax table's code. GnuCash charges and reclaims by the same tables, and always keeps the tax
/// on a purchase in the table's accounts, never in what was bought.
fn code_row(code: &PlannedTaxCode) -> TaxCodeRow {
    TaxCodeRow {
        id: code.id,
        code: code.code.clone(),
        name: code.name.clone(),
        pack: FROM_GNUCASH.to_owned(),
        sales: true,
        purchases: true,
        recoverable: true,
        self_assessed: false,
        category: String::new(),
        exemption_code: String::new(),
        exemption_reason: String::new(),
        discount_lowers: false,
        notes: "{}".to_owned(),
        active: code.active,
        parts: code.parts.clone(),
    }
}

fn contact_row(contact: &PlannedContact) -> PartyRow {
    let number = |role| {
        (contact.role == role)
            .then(|| contact.number.clone())
            .flatten()
    };
    PartyRow {
        customer: contact.role == ContactRole::Customer,
        supplier: contact.role == ContactRole::Supplier,
        employee: contact.role == ContactRole::Employee,
        customer_number: number(ContactRole::Customer),
        supplier_number: number(ContactRole::Supplier),
        employee_number: number(ContactRole::Employee),
        contact: contact.contact.clone(),
        email: contact.email.clone(),
        phone: contact.phone.clone(),
        address: lines_only(&contact.address),
        delivery: lines_only(&contact.delivery),
        currency: contact.currency,
        terms: contact.terms,
        tax_code: contact.tax_code,
        card_account: contact.card_account,
        prices_include_tax: contact.prices_include_tax,
        discount: contact.discount,
        credit_limit: contact.credit_limit,
        notes: contact.notes.clone(),
        active: contact.active,
        ..plain_contact(contact.id, &contact.name)
    }
}

fn draft_row(document: &PlannedDocument) -> InvoiceRow {
    InvoiceRow {
        id: document.id,
        kind: document.kind.to_owned(),
        state: "draft".to_owned(),
        party: document.contact,
        date: document.date,
        supply_date: None,
        due_date: None,
        currency: document.currency,
        prices_include_tax: document.prices_include_tax,
        terms: document.terms,
        account: None,
        txn: None,
        series: None,
        // A year and a place in it are for the numbers Books gives, which it can then show have
        // none missing between them. GnuCash's are kept as they read.
        year: None,
        seq: None,
        number: String::new(),
        their_number: document.their_number.clone(),
        order_ref: document.order_ref.clone(),
        buyer_ref: String::new(),
        notes: document.notes.clone(),
        memo: document.memo.clone(),
        credits: None,
        document: None,
        net: document.net,
        tax: document.tax,
        rounding: document.rounding,
        total: document.total,
        // GnuCash's accounts for what is owed are in the document's own currency.
        rate: None,
        created_at: document.created_at,
        issued_at: None,
        job: document.job,
        quote: None,
        schedule: None,
        repeat_issues: false,
    }
}

fn line_row((line, position): (&PlannedLine, i64)) -> InvoiceLineRow {
    InvoiceLineRow {
        id: line.id,
        position,
        description: line.description.clone(),
        quantity: (line.quantity.numerator(), line.quantity.denominator()),
        price: (line.price.numerator(), line.price.denominator()),
        unit: line.unit.clone(),
        discount: (line.discount.numerator(), line.discount.denominator()),
        account: line.account,
        tax_code: line.tax_code,
        period_from: line.served,
        period_to: line.served,
        amount: line.amount,
        card: line.card,
        receipt: None,
        job: line.job,
        charge_to: line.charge_to,
        charges: line.charges,
    }
}

fn tax_row((tax, position): (&PlannedTax, i64)) -> InvoiceTaxRow {
    InvoiceTaxRow {
        id: tax.id,
        position,
        tax_code: tax.tax_code,
        tax_rate: tax.tax_rate,
        rate: (tax.rate.numerator(), tax.rate.denominator()),
        base: tax.base,
        amount: tax.amount,
        account: tax.account,
    }
}

impl App {
    /// Where the new book leaves another amount open than GnuCash did, each in words: what it
    /// is, and both figures. What is owed reads as it does on screen, to the business or by it.
    pub(crate) fn open_amounts_that_differ(
        &self,
        planned: &PlannedBusiness,
    ) -> Result<Vec<String>, AppError> {
        if planned.expected_open.is_empty() {
            return Ok(Vec::new());
        }
        let book = self.open_book()?;
        let index = AccountIndex::load(self.store.read())?;
        let mut differ = Vec::new();
        for expected in &planned.expected_open {
            let open = book
                .open
                .get(&(expected.txn, expected.account))
                .copied()
                .unwrap_or_default();
            if open == expected.open {
                continue;
            }
            let scale = index.commodity_of(expected.account)?.scale;
            let sign = book.sign(expected.account);
            differ.push(format!(
                "{}: {} open in GnuCash, {} in Books",
                expected.label,
                money(expected.open * sign, scale),
                money(open * sign, scale),
            ));
        }
        Ok(differ)
    }
}
