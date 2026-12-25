//! A supplier's document, waiting in Documents, entered as a bill.
//!
//! The supplier is the contact whose VAT id the document's e-invoice gives, or else the contact
//! the document names, or one made by that name with what the e-invoice says of them. An
//! e-invoice's lines come across exactly, each with the tax code of its category and its rate on
//! the bill's date, to the account chosen, wherever every line can and they come to what the
//! document says. Any other document is one line of its total less its tax, under the tax code
//! chosen. The bill is entered at once, and the document is linked to its transaction and to
//! the supplier, all in the one change set that confirms the document.
//!
//! An invoice whose total is below nought, such as a final one that gives back more than it
//! charges, is a bill for less than nothing, which the supplier owes. A credit note is a credit
//! for as much as it says, whether or not its paper prints that below nought.

use grev_business::{Exact, line_amount};
use grev_docs::einvoice::unit_word;
use grev_docs::invoice::{Invoice, InvoiceLine};
use grev_domain::{Amount, Date, InvoiceId, InvoiceLineId, PartyId, Rate, Scale, TaxCodeId};
use grev_store::{
    Address, DocumentKind, DocumentRow, InvoiceLineRow, InvoiceRow, PartyRow, TaxCodeRow,
    TaxRateValueRow,
};

use super::compact_iban;
use super::contacts::plain_contact;
use super::invoices::has_role;
use super::issue::{Told, write_issue};
use super::tax::value_on;
use crate::accounts::AccountIndex;
use crate::api::{
    BillDraft, BillLineView, CommandResult, ConfirmedDocument, InvoiceKind, InvoiceState,
};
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
        let einvoice = self.einvoice_in(&row);
        let (party, made) = match draft.supplier.trim() {
            "" => match self.supplier_of(einvoice.as_ref(), &row.supplier)? {
                Some(found) => (found, false),
                None => (self.new_supplier(&row.supplier, einvoice.as_ref())?, true),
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
        let total = as_entered(row.kind, row.total.ok_or(AppError::DocumentAmountRequired)?);
        let tax = row.tax.map_or(0, |tax| as_entered(row.kind, tax));
        let tax_code = match draft.tax_code.trim() {
            "" => None,
            text => Some(self.stored_tax_code(text)?.id),
        };
        let account = index.resolve_open(&draft.account, &[])?.account.id;
        let kind = if row.kind == DocumentKind::CreditNote {
            InvoiceKind::SupplierCredit
        } else {
            InvoiceKind::Bill
        };
        let now = self.environment.now();
        let date = row.issued_on.unwrap_or_else(|| self.local_today());
        let mut bill = InvoiceRow {
            id: InvoiceId::from_uuid(self.environment.new_uuid()),
            kind: kind.code().to_owned(),
            state: InvoiceState::Draft.code().to_owned(),
            party: party.id,
            date,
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
            job: None,
            quote: None,
            schedule: None,
            repeat_issues: false,
        };

        // The e-invoice's lines where they come across exactly; otherwise one line, of the
        // total less the tax the document gives where it is taxed, or else the whole total.
        let exact = match &einvoice {
            Some(invoice) => self.bill_lines(invoice, &bill, total, tax, tax_code)?,
            None => None,
        };
        let lines = match exact {
            Some(lines) => {
                if let Some(order) = einvoice
                    .as_ref()
                    .and_then(|invoice| invoice.order_reference.as_deref())
                {
                    order.trim().clone_into(&mut bill.order_ref);
                }
                lines
                    .into_iter()
                    .map(|line| InvoiceLineRow {
                        account: Some(account),
                        ..line
                    })
                    .collect()
            }
            None => {
                let net = match tax_code {
                    Some(_) => total - tax,
                    None => total,
                };
                // A price is never below nought, so it is how many that says the supplier owes.
                let price = Exact::new(net.abs(), 10_i64.pow(u32::from(scale.places())))?;
                vec![InvoiceLineRow {
                    id: InvoiceLineId::from_uuid(self.environment.new_uuid()),
                    position: 0,
                    description: line_description(&row),
                    quantity: (if net < 0 { -1 } else { 1 }, 1),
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
                    job: None,
                    charge_to: None,
                    charges: None,
                }]
            }
        };
        let told = Told {
            party: made.then_some(&party),
            rate: draft.rate.as_deref(),
            ..Told::default()
        };
        let plan = self.plan_issue_told(&bill, &lines, now, &told)?;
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

    /// The lines a document's e-invoice gives a bill, as review shows them before it is
    /// entered: none where they would not come across exactly, so that it is one line. The
    /// document's kind, date, currency and figures are as review has them.
    pub(crate) fn bill_lines_view(
        &self,
        row: &DocumentRow,
        told: &ToldFigures,
    ) -> Result<Vec<BillLineView>, AppError> {
        let read = self.store.read();
        if read.business()?.is_none()
            || !matches!(told.kind, DocumentKind::Invoice | DocumentKind::CreditNote)
        {
            return Ok(Vec::new());
        }
        let Some(einvoice) = self.einvoice_in(row) else {
            return Ok(Vec::new());
        };
        let (Some(total), Some(currency)) = (told.total, told.currency) else {
            return Ok(Vec::new());
        };
        let index = AccountIndex::load(read)?;
        let scale = index.commodity(currency)?.scale;
        let probe = InvoiceRow {
            id: InvoiceId::from_uuid(uuid::Uuid::nil()),
            kind: InvoiceKind::Bill.code().to_owned(),
            state: InvoiceState::Draft.code().to_owned(),
            party: PartyId::from_uuid(uuid::Uuid::nil()),
            date: told.issued_on.unwrap_or_else(|| self.local_today()),
            supply_date: None,
            due_date: None,
            currency,
            prices_include_tax: false,
            terms: None,
            account: None,
            txn: None,
            series: None,
            year: None,
            seq: None,
            number: String::new(),
            their_number: String::new(),
            order_ref: String::new(),
            buyer_ref: String::new(),
            notes: String::new(),
            memo: String::new(),
            credits: None,
            document: None,
            net: 0,
            tax: 0,
            rounding: 0,
            total: 0,
            rate: None,
            created_at: self.environment.now(),
            issued_at: None,
            job: None,
            quote: None,
            schedule: None,
            repeat_issues: false,
        };
        let total = as_entered(told.kind, total);
        let tax = told.tax.map_or(0, |tax| as_entered(told.kind, tax));
        let Some(lines) = self.bill_lines(&einvoice, &probe, total, tax, None)? else {
            return Ok(Vec::new());
        };
        let codes = read.tax_codes()?;
        Ok(lines
            .iter()
            .map(|line| BillLineView {
                description: line.description.clone(),
                quantity: Exact::new(line.quantity.0, line.quantity.1)
                    .map(Exact::to_decimal)
                    .unwrap_or_default(),
                unit: line.unit.clone(),
                price: Exact::new(line.price.0, line.price.1)
                    .map(Exact::to_decimal)
                    .unwrap_or_default(),
                amount: super::invoices::money(line.amount, scale),
                tax_code: line.tax_code.and_then(|id| {
                    codes
                        .iter()
                        .find(|code| code.id == id)
                        .map(|code| code.code.clone())
                }),
            })
            .collect())
    }

    /// An e-invoice's lines as a bill's, with no account yet: none unless every line comes
    /// across exactly and, worked out as Grev works out a document, they come to the total and
    /// the tax the document gives. `chosen` is the tax code to prefer where several fit.
    fn bill_lines(
        &self,
        invoice: &Invoice,
        bill: &InvoiceRow,
        total: i64,
        tax: i64,
        chosen: Option<TaxCodeId>,
    ) -> Result<Option<Vec<InvoiceLineRow>>, AppError> {
        let read = self.store.read();
        let index = AccountIndex::load(read)?;
        let currency = index.commodity(bill.currency)?;
        // Lines in another currency than the bill's, or allowances and charges on the whole
        // document, which are not lines of their own, leave it one line.
        if invoice.lines.is_empty()
            || invoice.currency.as_deref() != Some(currency.code.as_str())
            || invoice.lines_total != invoice.net
        {
            return Ok(None);
        }
        let scale = currency.scale;
        let codes = read.tax_codes()?;
        let values = read.tax_rate_values(None)?;
        let tax_point = bill.supply_date.unwrap_or(bill.date);
        let mut lines = Vec::with_capacity(invoice.lines.len());
        for (position, line) in invoice.lines.iter().enumerate() {
            let Some((quantity, price, amount)) = line_figures(line, scale) else {
                return Ok(None);
            };
            let Some(tax_code) = code_for(line, &codes, &values, tax_point, chosen) else {
                return Ok(None);
            };
            lines.push(InvoiceLineRow {
                id: InvoiceLineId::from_uuid(self.environment.new_uuid()),
                position: i64::try_from(position).unwrap_or(i64::MAX),
                description: line
                    .name
                    .as_deref()
                    .map(str::trim)
                    .filter(|name| !name.is_empty())
                    .unwrap_or("-")
                    .to_owned(),
                quantity: (quantity.numerator(), quantity.denominator()),
                price: (price.numerator(), price.denominator()),
                unit: line
                    .unit
                    .as_deref()
                    .and_then(unit_word)
                    .unwrap_or("")
                    .to_owned(),
                discount: (0, 1),
                account: None,
                tax_code,
                period_from: line.period_from.as_deref().and_then(|on| on.parse().ok()),
                period_to: line.period_to.as_deref().and_then(|on| on.parse().ok()),
                amount,
                card: false,
                receipt: None,
                job: None,
                charge_to: None,
                charges: None,
            });
        }
        let worked = self.work_out_document(bill, &lines)?;
        let figures = &worked.figures;
        if worked.missing.is_some() || figures.total != total || figures.tax != tax {
            return Ok(None);
        }
        Ok(Some(lines))
    }

    /// The e-invoice a document carries, as reading found it.
    fn einvoice_in(&self, row: &DocumentRow) -> Option<Invoice> {
        self.with_cache(|cache| cache.stored(&row.hash))
            .ok()
            .flatten()?
            .reading?
            .invoice
    }

    /// Refuses to let go of a document a bill was entered from, or the copy of a document as it
    /// was sent.
    pub(crate) fn refuse_kept(&self, document: grev_domain::DocumentId) -> Result<(), AppError> {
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

    /// The contact a document is from: the one with the VAT id its e-invoice gives the seller,
    /// a supplier first; or else one of the name it gives.
    fn supplier_of(
        &self,
        einvoice: Option<&Invoice>,
        name: &str,
    ) -> Result<Option<PartyRow>, AppError> {
        if let Some(vat_id) = einvoice
            .and_then(|invoice| invoice.seller.vat_id.as_deref())
            .map(vat_key)
            .filter(|key| !key.is_empty())
        {
            let mut found: Vec<PartyRow> = self
                .store
                .read()
                .parties()?
                .into_iter()
                .filter(|party| vat_key(&party.vat_id) == vat_id)
                .collect();
            found.sort_by_key(|party| !party.supplier);
            if let Some(party) = found.into_iter().next() {
                return Ok(Some(party));
            }
        }
        self.supplier_named(name)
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

    /// A new supplier by the name a document gives, numbered from its series, with what its
    /// e-invoice says of them: their address, ids, how to reach them and their bank account.
    fn new_supplier(&self, name: &str, einvoice: Option<&Invoice>) -> Result<PartyRow, AppError> {
        let name = name.trim();
        if name.is_empty() {
            return Err(AppError::ContactNameRequired);
        }
        let year = self.local_today().year();
        let mut party = PartyRow {
            supplier: true,
            supplier_number: self.next_party_number("supplier", year, &[])?,
            ..plain_contact(PartyId::from_uuid(self.environment.new_uuid()), name)
        };
        if let Some(invoice) = einvoice {
            let seller = &invoice.seller;
            let text = |value: &Option<String>| value.as_deref().unwrap_or("").trim().to_owned();
            party.contact = text(&seller.contact);
            party.email = text(&seller.email);
            party.phone = text(&seller.phone);
            party.address = Address {
                lines: seller.street.join("\n"),
                postcode: text(&seller.postcode),
                city: text(&seller.city),
                region: text(&seller.region),
                country: text(&seller.country),
            };
            party.vat_id = text(&seller.vat_id);
            party.tax_number = text(&seller.tax_number);
            party.registration = text(&seller.legal_id);
            if let Some(endpoint) = &seller.endpoint {
                endpoint
                    .scheme
                    .trim()
                    .clone_into(&mut party.endpoint_scheme);
                endpoint.id.trim().clone_into(&mut party.endpoint_id);
            }
            party.iban = compact_iban(&text(&invoice.payment.iban));
            party.bic = text(&invoice.payment.bic);
        }
        Ok(party)
    }
}

/// What review has of a document, as a bill's lines are checked against it.
pub(crate) struct ToldFigures {
    pub(crate) kind: DocumentKind,
    pub(crate) issued_on: Option<Date>,
    pub(crate) currency: Option<grev_domain::CommodityId>,
    pub(crate) total: Option<Amount>,
    pub(crate) tax: Option<Amount>,
}

/// A document's total or its tax, as what is entered from it has it: a credit is for as much
/// as its paper says, below nought or not, and anything else keeps its sign.
fn as_entered(kind: DocumentKind, amount: Amount) -> i64 {
    if kind == DocumentKind::CreditNote {
        amount.minor().abs()
    } else {
        amount.minor()
    }
}

/// A VAT id as it is compared: its letters and digits alone, in capitals.
fn vat_key(vat_id: &str) -> String {
    vat_id
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .collect::<String>()
        .to_ascii_uppercase()
}

/// A line's quantity, price and amount as a bill keeps them: the quantity and price the
/// e-invoice gives where they multiply out to its amount, the amount shared exactly over the
/// quantity where they do not, and one of the amount where nothing else will do. A line below
/// nought, such as a deposit given back, is so many less than nought, since no price can be.
/// None where its amount is not one the currency can hold.
fn line_figures(line: &InvoiceLine, scale: Scale) -> Option<(Exact, Exact, i64)> {
    let net = Exact::parse(line.net.as_deref()?).ok()?;
    let unit = i128::from(10_i64.pow(u32::from(scale.places())));
    let scaled = i128::from(net.numerator()) * unit;
    let den = i128::from(net.denominator());
    if scaled % den != 0 {
        return None;
    }
    let amount = i64::try_from(scaled / den).ok()?;
    let quantity = match line.quantity.as_deref().map(Exact::parse) {
        Some(Ok(quantity)) if !quantity.is_zero() => quantity,
        Some(Ok(_) | Err(_)) => return one_of(amount, scale),
        None => Exact::ONE,
    };
    let given = line
        .unit_price
        .as_deref()
        .and_then(|price| Exact::parse(price).ok())
        .filter(|price| !price.is_negative());
    if let Some(price) = given
        && line_amount(quantity, price, Rate::ZERO, scale.places()) == Some(amount)
    {
        return Some((quantity, price, amount));
    }
    // The amount over the quantity, where that is a figure a price can be, the quantity then
    // having the amount's sign.
    let size = quantity.numerator().checked_abs()?;
    let quantity = Exact::new(
        if amount < 0 { -size } else { size },
        quantity.denominator(),
    )
    .ok()?;
    let shared = Exact::new(
        i64::try_from(i128::from(amount).abs() * i128::from(quantity.denominator())).ok()?,
        i64::try_from(unit * i128::from(size)).ok()?,
    );
    match shared {
        Ok(price) if line_amount(quantity, price, Rate::ZERO, scale.places()) == Some(amount) => {
            Some((quantity, price, amount))
        }
        _ => one_of(amount, scale),
    }
}

/// One of `amount`, or one less than nought of an amount below it.
fn one_of(amount: i64, scale: Scale) -> Option<(Exact, Exact, i64)> {
    let price = Exact::new(amount.checked_abs()?, 10_i64.pow(u32::from(scale.places()))).ok()?;
    let quantity = Exact::whole(if amount < 0 { -1 } else { 1 });
    Some((quantity, price, amount))
}

/// The tax code a line is under: one for purchases whose category is the line's and whose rate
/// on `on` is the line's, `chosen` first where it fits. A code the buyer assesses fits a line
/// that charges nothing. A line that charges nothing under a category no code here has, such
/// as an exemption, needs none. None where no code fits a line that needs one.
fn code_for(
    line: &InvoiceLine,
    codes: &[TaxCodeRow],
    values: &[TaxRateValueRow],
    on: Date,
    chosen: Option<TaxCodeId>,
) -> Option<Option<TaxCodeId>> {
    let category = line.category.as_deref()?.trim();
    // A rate given as a percentage, such as 19 or 7.5; outside VAT gives none, and charges
    // nothing.
    let percent = match line.rate.as_deref() {
        Some(rate) => Exact::parse(rate).ok()?,
        None if category == "O" => Exact::ZERO,
        None => return None,
    };
    let rate_of = |code: &TaxCodeRow| -> Option<Rate> {
        code.parts.iter().try_fold(Rate::ZERO, |sum, (_, rate)| {
            sum.plus(value_on(values, *rate, on)?).ok()
        })
    };
    let fits = |code: &&TaxCodeRow| {
        code.active
            && code.purchases
            && code.category.trim() == category
            && if code.self_assessed {
                percent.is_zero()
            } else {
                rate_of(code).is_some_and(|rate| {
                    // rate is a share of one; the line's is a percentage.
                    i128::from(rate.numerator()) * 100 * i128::from(percent.denominator())
                        == i128::from(percent.numerator()) * i128::from(rate.denominator())
                })
            }
    };
    let mut fitting: Vec<&TaxCodeRow> = codes.iter().filter(fits).collect();
    fitting.sort_by(|one, other| one.code.cmp(&other.code));
    if let Some(code) = fitting
        .iter()
        .find(|code| Some(code.id) == chosen)
        .or_else(|| fitting.first())
    {
        return Some(Some(code.id));
    }
    // Nothing charged and nothing for the buyer to assess: no code is needed.
    (percent.is_zero() && ["E", "Z", "G", "O"].contains(&category)).then_some(None)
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

#[cfg(test)]
mod tests {
    use super::*;

    fn line(quantity: &str, price: &str, net: &str) -> InvoiceLine {
        InvoiceLine {
            quantity: Some(quantity.to_owned()),
            unit_price: Some(price.to_owned()),
            net: Some(net.to_owned()),
            ..InvoiceLine::default()
        }
    }

    fn figures(line: &InvoiceLine) -> Option<(String, String, i64)> {
        line_figures(line, Scale::new(2).unwrap())
            .map(|(quantity, price, amount)| (quantity.to_decimal(), price.to_decimal(), amount))
    }

    #[test]
    fn a_line_keeps_its_quantity_and_price_where_they_make_its_amount() {
        assert_eq!(
            figures(&line("12", "85", "1020.00")),
            Some(("12".into(), "85".into(), 102_000))
        );
        // A charge on the line: the price is the amount shared over the quantity.
        assert_eq!(
            figures(&line("4", "10", "42.00")),
            Some(("4".into(), "10.5".into(), 4200))
        );
        // Shared over three it would not end: one of the amount.
        assert_eq!(
            figures(&line("3", "10", "31.00")),
            Some(("1".into(), "31".into(), 3100))
        );
        // Finer than a cent: not a bill's line.
        assert_eq!(figures(&line("1", "10", "10.001")), None);
    }

    #[test]
    fn a_line_below_nought_is_so_many_less_than_nought() {
        // A deposit given back, as the standard has it: the quantity is below nought.
        assert_eq!(
            figures(&line("-1", "50", "-50.00")),
            Some(("-1".into(), "50".into(), -5000))
        );
        // Written the other ways some do: a price below nought, or only the amount.
        assert_eq!(
            figures(&line("3", "-10", "-30.00")),
            Some(("-3".into(), "10".into(), -3000))
        );
        assert_eq!(
            figures(&line("1", "10", "-10.00")),
            Some(("-1".into(), "10".into(), -1000))
        );
        // Two signs that undo each other.
        assert_eq!(
            figures(&line("-2", "-10", "20.00")),
            Some(("2".into(), "10".into(), 2000))
        );
        // A charge on the line, shared over the quantity, and one that would not end.
        assert_eq!(
            figures(&line("-4", "10", "-42.00")),
            Some(("-4".into(), "10.5".into(), -4200))
        );
        assert_eq!(
            figures(&line("-3", "10", "-31.00")),
            Some(("-1".into(), "31".into(), -3100))
        );
    }

    #[test]
    fn vat_ids_are_compared_by_their_letters_and_digits() {
        assert_eq!(vat_key("de 123.456.789"), "DE123456789");
        assert_eq!(vat_key(""), "");
    }
}
