//! A supplier's document, waiting in Documents, entered as a bill.
//!
//! The supplier is the contact the document names, or one made by that name. The bill is one
//! line of the document's total less its tax, under the tax code chosen, to the account
//! chosen; it is entered at once, and the document is linked to its transaction and to the
//! supplier, all in the one change set that confirms the document.

use books_business::Exact;
use books_domain::{InvoiceId, InvoiceLineId, PartyId, Rate};
use books_store::{Address, DocumentKind, DocumentRow, InvoiceLineRow, InvoiceRow, PartyRow};

use super::invoices::has_role;
use super::issue::write_issue;
use crate::accounts::AccountIndex;
use crate::api::{BillDraft, CommandResult, ConfirmedDocument, InvoiceKind, InvoiceState};
use crate::app::{App, Done, commands};
use crate::error::AppError;

impl App {
    /// Confirms a document by entering it as a bill.
    pub(crate) fn confirm_as_bill(
        &mut self,
        row: DocumentRow,
        draft: &BillDraft,
    ) -> Result<Done, AppError> {
        let read = self.store.read();
        read.business()?.ok_or(AppError::BusinessNotSetUp)?;
        let index = AccountIndex::load(read)?;
        let book = self.book()?;
        let (party, made) = match draft.supplier.trim() {
            "" => match self.supplier_named(&row.supplier)? {
                Some(found) => (found, false),
                None => (self.new_supplier(&row.supplier)?, true),
            },
            text => (self.find_party(text)?, false),
        };
        if !has_role(&party, "supplier") {
            return Err(AppError::InvoiceContact {
                name: party.name.clone(),
                role: "supplier",
            });
        }
        let currency = row.currency.unwrap_or(book.base_currency);
        let scale = index.commodity(currency)?.scale;
        let total = row
            .total
            .ok_or(AppError::DocumentAmountRequired)?
            .minor()
            .abs();
        let tax_code = match draft.tax_code.trim() {
            "" => None,
            text => Some(self.stored_tax_code(text)?.id),
        };
        // With a tax code, the line is the total less the tax the document gives; without one,
        // the whole total is the cost.
        let net = match tax_code {
            Some(_) => total - row.tax.map_or(0, |tax| tax.minor().abs()),
            None => total,
        };
        let account = index.resolve(&draft.account)?.account.id;
        let kind = if row.kind == DocumentKind::CreditNote {
            InvoiceKind::SupplierCredit
        } else {
            InvoiceKind::Bill
        };
        let now = self.environment.now();
        let bill = InvoiceRow {
            id: InvoiceId::from_uuid(self.environment.new_uuid()),
            kind: kind.code().to_owned(),
            state: InvoiceState::Draft.code().to_owned(),
            party: party.id,
            date: row.issued_on.unwrap_or_else(|| self.local_today()),
            supply_date: None,
            due_date: row.due_on,
            currency,
            prices_include_tax: false,
            terms: party.terms,
            account: None,
            txn: None,
            series: None,
            year: None,
            seq: None,
            number: String::new(),
            their_number: row.number.clone().unwrap_or_default(),
            order_ref: String::new(),
            buyer_ref: String::new(),
            notes: String::new(),
            memo: String::new(),
            credits: None,
            document: Some(row.id),
            net: 0,
            tax: 0,
            rounding: 0,
            total: 0,
            rate: None,
            created_at: now,
            issued_at: None,
        };
        let price = Exact::new(net, 10_i64.pow(u32::from(scale.places())))?;
        let line = InvoiceLineRow {
            id: InvoiceLineId::from_uuid(self.environment.new_uuid()),
            position: 0,
            description: line_description(&row),
            quantity: (1, 1),
            price: (price.numerator(), price.denominator()),
            unit: String::new(),
            discount: (0, 1),
            account: Some(account),
            tax_code,
            period_from: None,
            period_to: None,
            amount: net,
            card: false,
            receipt: None,
        };
        let lines = vec![line];
        let plan = self.plan_issue_with(&bill, &lines, None, now, made.then_some(&party))?;
        let detail = if row.supplier.is_empty() {
            party.name.clone()
        } else {
            row.supplier.clone()
        };
        let new = self.change(commands::DOCUMENT_CONFIRM, &detail);
        let entered_at = new.stamp.at;
        let committed = self.store.write(&new, |writer| {
            if made {
                writer.insert_party(&party)?;
            }
            writer.update_document(&row)?;
            writer.insert_invoice(&bill)?;
            writer.put_invoice_lines(bill.id, &lines)?;
            write_issue(writer, &plan, entered_at)?;
            writer.set_document_party(row.id, Some(party.id))
        })?;
        Ok((
            CommandResult::DocumentConfirmed(ConfirmedDocument {
                id: row.id.to_string(),
                transaction: Some(plan.transaction.id.to_string()),
            }),
            committed.change_set,
            committed.tables,
        ))
    }

    /// Refuses to let go of a document a bill was entered from, or the copy of a document as it
    /// was sent.
    pub(crate) fn refuse_kept(&self, document: books_domain::DocumentId) -> Result<(), AppError> {
        let read = self.store.read();
        let keeping = match read.invoice_from_document(document)? {
            Some(bill) => Some(bill),
            None => read.invoice_sent_as(document)?,
        };
        match keeping {
            Some(invoice) => Err(AppError::InvoiceDocumentKept {
                number: invoice.number,
            }),
            None => Ok(()),
        }
    }

    /// The contact a document names: a supplier of that name first, then anyone of it.
    fn supplier_named(&self, name: &str) -> Result<Option<PartyRow>, AppError> {
        let name = name.trim();
        if name.is_empty() {
            return Ok(None);
        }
        let mut named: Vec<PartyRow> = self
            .store
            .read()
            .parties()?
            .into_iter()
            .filter(|party| party.name.eq_ignore_ascii_case(name))
            .collect();
        named.sort_by_key(|party| !party.supplier);
        Ok(named.into_iter().next())
    }

    /// A new supplier by the name a document gives, numbered from its series.
    fn new_supplier(&self, name: &str) -> Result<PartyRow, AppError> {
        let name = name.trim();
        if name.is_empty() {
            return Err(AppError::ContactNameRequired);
        }
        let year = self.local_today().year();
        Ok(PartyRow {
            id: PartyId::from_uuid(self.environment.new_uuid()),
            name: name.to_owned(),
            customer: false,
            supplier: true,
            employee: false,
            customer_number: None,
            supplier_number: self.next_party_number("supplier", year, &[])?,
            employee_number: None,
            contact: String::new(),
            email: String::new(),
            phone: String::new(),
            address: Address::default(),
            delivery: Address::default(),
            vat_id: String::new(),
            tax_number: String::new(),
            registration: String::new(),
            endpoint_scheme: String::new(),
            endpoint_id: String::new(),
            buyer_reference: String::new(),
            iban: String::new(),
            bic: String::new(),
            currency: None,
            terms: None,
            tax_code: None,
            exempt_reason: String::new(),
            exempt_certificate: String::new(),
            exempt_until: None,
            income_account: None,
            expense_account: None,
            card_account: None,
            prices_include_tax: false,
            discount: Rate::ZERO,
            credit_limit: None,
            language: String::new(),
            document_format: "pdf".to_owned(),
            notes: String::new(),
            active: true,
        })
    }
}

/// What a bill's one line says: the title the document was given, or else who it is from and
/// their number for it, or else the file's name.
fn line_description(row: &DocumentRow) -> String {
    if !row.title.trim().is_empty() {
        return row.title.trim().to_owned();
    }
    let said: Vec<&str> = [
        row.supplier.trim(),
        row.number.as_deref().unwrap_or("").trim(),
    ]
    .into_iter()
    .filter(|text| !text.is_empty())
    .collect();
    if said.is_empty() {
        row.file_name.clone()
    } else {
        said.join(" ")
    }
}
