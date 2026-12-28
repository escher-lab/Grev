//! Contacts: anyone the business deals with, as a customer, a supplier or an employee.

use grev_business::Pattern;
use grev_domain::commodity::known_currency;
use grev_domain::{Amount, Commodity, CommodityId, CommodityKind, PartyId, Rate, TaxCodeId};
use grev_store::{Address, PartyRow};

use crate::accounts::AccountIndex;
use crate::actions::parse_date;
use crate::api::{
    CommandResult, CommodityView, ContactInput, ContactRef, ContactRole, ContactSummary,
    ContactView, ContactsQuery, ContactsView, Created, DocumentFormat, EditContact, NextNumbers,
    TaxCodeRefView, TermsRefView,
};
use crate::app::{App, Done, commands};
use crate::business::details::{address_input, address_of};
use crate::business::{iban_from, language, percent_or_zero, percent_text, tidy};
use crate::error::AppError;

impl DocumentFormat {
    pub(crate) const fn code(self) -> &'static str {
        match self {
            DocumentFormat::Pdf => "pdf",
            DocumentFormat::FacturX => "factur_x",
            DocumentFormat::Xrechnung => "xrechnung",
        }
    }

    pub(crate) fn from_code(code: &str) -> DocumentFormat {
        match code {
            "factur_x" => DocumentFormat::FacturX,
            "xrechnung" => DocumentFormat::Xrechnung,
            _ => DocumentFormat::Pdf,
        }
    }
}

/// A contact as worked out from what was typed, with a currency to add to the book where it
/// names one the book does not have yet.
struct Planned {
    party: PartyRow,
    currency: Option<Commodity>,
}

/// A contact with a name and nothing else said of them, not even what they are to the business.
pub(crate) fn plain_contact(id: PartyId, name: &str) -> PartyRow {
    PartyRow {
        id,
        name: name.to_owned(),
        customer: false,
        supplier: false,
        employee: false,
        customer_number: None,
        supplier_number: None,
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
        document_format: DocumentFormat::Pdf.code().to_owned(),
        notes: String::new(),
        active: true,
    }
}

impl App {
    pub(crate) fn create_contact(&mut self, input: ContactInput) -> Result<Done, AppError> {
        let id = PartyId::from_uuid(self.environment.new_uuid());
        let planned = self.party_from(id, &input, None)?;
        let change = self.change(commands::CONTACT_CREATE, &planned.party.name);
        let committed = self.store.write(&change, |writer| {
            if let Some(currency) = &planned.currency {
                writer.insert_commodity(currency)?;
            }
            writer.insert_party(&planned.party)
        })?;
        Ok((
            CommandResult::ContactCreated(Created { id: id.to_string() }),
            committed.change_set,
            committed.tables,
        ))
    }

    pub(crate) fn edit_contact(&mut self, request: EditContact) -> Result<Done, AppError> {
        let existing = self.stored_party(&request.id)?;
        let planned = self.party_from(existing.id, &request.contact, Some(&existing))?;
        let result = CommandResult::ContactEdited(Created {
            id: existing.id.to_string(),
        });
        if planned.party == existing {
            return Ok((result, None, Vec::new()));
        }
        let change = self.change(commands::CONTACT_EDIT, &planned.party.name);
        let committed = self.store.write(&change, |writer| {
            if let Some(currency) = &planned.currency {
                writer.insert_commodity(currency)?;
            }
            writer.update_party(&planned.party)
        })?;
        Ok((result, committed.change_set, committed.tables))
    }

    pub(crate) fn delete_contact(&mut self, request: &ContactRef) -> Result<Done, AppError> {
        let existing = self.stored_party(&request.id)?;
        let uses = self.store.read().party_uses(existing.id)?;
        if uses > 0 {
            return Err(AppError::ContactInUse {
                name: existing.name,
                uses,
            });
        }
        let change = self.change(commands::CONTACT_DELETE, &existing.name);
        let committed = self
            .store
            .write(&change, |writer| writer.delete_party(existing.id))?;
        Ok((
            CommandResult::ContactDeleted(Created {
                id: existing.id.to_string(),
            }),
            committed.change_set,
            committed.tables,
        ))
    }

    /// Contacts by name: those of one role, or all; holding some words; active, or all.
    pub fn contacts_view(&self, query: &ContactsQuery) -> Result<ContactsView, AppError> {
        let parties = self.store.read().parties()?;
        let words: Vec<String> = query
            .search
            .split_whitespace()
            .map(str::to_lowercase)
            .collect();
        let count = |test: &dyn Fn(&PartyRow) -> bool| {
            u32::try_from(parties.iter().filter(|party| test(party)).count()).unwrap_or(u32::MAX)
        };
        let contacts = parties
            .iter()
            .filter(|party| query.inactive || party.active)
            .filter(|party| match query.role {
                None => true,
                Some(ContactRole::Customer) => party.customer,
                Some(ContactRole::Supplier) => party.supplier,
                Some(ContactRole::Employee) => party.employee,
            })
            .filter(|party| {
                let haystack = [
                    party.name.as_str(),
                    party.customer_number.as_deref().unwrap_or_default(),
                    party.supplier_number.as_deref().unwrap_or_default(),
                    party.employee_number.as_deref().unwrap_or_default(),
                    party.email.as_str(),
                    party.address.city.as_str(),
                    party.contact.as_str(),
                    party.vat_id.as_str(),
                ]
                .join(" ")
                .to_lowercase();
                words.iter().all(|word| haystack.contains(word.as_str()))
            })
            .map(|party| ContactSummary {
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
            })
            .collect();
        let year = self.local_today().year();
        Ok(ContactsView {
            contacts,
            customers: count(&|party| party.customer),
            suppliers: count(&|party| party.supplier),
            employees: count(&|party| party.employee),
            inactive: count(&|party| !party.active),
            next: NextNumbers {
                customer: self
                    .next_party_number("customer", year, &[])?
                    .unwrap_or_default(),
                supplier: self
                    .next_party_number("supplier", year, &[])?
                    .unwrap_or_default(),
                employee: self
                    .next_party_number("employee", year, &[])?
                    .unwrap_or_default(),
            },
        })
    }

    /// One contact, with everything it names spelled out.
    pub fn contact_view(&self, id: &str) -> Result<ContactView, AppError> {
        let party = self.stored_party(id)?;
        let read = self.store.read();
        let index = AccountIndex::load(read)?;
        let currency = match party.currency {
            Some(id) => read.commodity(id)?.map(|found| CommodityView::from(&found)),
            None => None,
        };
        let terms = match party.terms {
            Some(id) => read.terms(id)?.map(|found| TermsRefView {
                id: found.id.to_string(),
                name: found.name,
            }),
            None => None,
        };
        let tax_code = match party.tax_code {
            Some(id) => read.tax_code(id)?.map(|found| TaxCodeRefView {
                id: found.id.to_string(),
                code: found.code,
                name: found.name,
            }),
            None => None,
        };
        let book = self.book()?;
        let scale = match party.currency {
            Some(id) => index.commodity(id)?.scale,
            None => index.commodity(book.base_currency)?.scale,
        };
        Ok(ContactView {
            id: party.id.to_string(),
            contact: contact_input(&party, currency.as_ref(), scale),
            currency,
            terms,
            tax_code,
            income_account: Self::account_ref_or_none(&index, party.income_account),
            expense_account: Self::account_ref_or_none(&index, party.expense_account),
            card_account: Self::account_ref_or_none(&index, party.card_account),
            deletable: read.party_uses(party.id)? == 0,
        })
    }

    /// A contact by id.
    pub(crate) fn stored_party(&self, id: &str) -> Result<PartyRow, AppError> {
        let not_found = || AppError::ContactNotFound {
            reference: id.to_owned(),
        };
        let id: PartyId = id.trim().parse().map_err(|_| not_found())?;
        self.store.read().party(id)?.ok_or_else(not_found)
    }

    /// The number the next new contact of a role would be given, where its series gives one:
    /// one more than the highest that series wrote, or its first. `taken` holds numbers given
    /// in the same command but not yet written.
    pub(crate) fn next_party_number(
        &self,
        role: &str,
        year: i16,
        taken: &[String],
    ) -> Result<Option<String>, AppError> {
        let read = self.store.read();
        let Some(series) = read.active_series(role)? else {
            return Ok(None);
        };
        let pattern = Pattern::parse(&series.pattern)?;
        let first = u64::try_from(series.first).unwrap_or(1).max(1);
        let highest = read
            .party_numbers(role)?
            .iter()
            .chain(taken)
            .filter_map(|number| pattern.read(number))
            .max();
        let next = highest.map_or(first, |highest| (highest + 1).max(first));
        Ok(Some(pattern.format(year, next)))
    }

    /// A currency by its code, for a contact or a document: one the book has, or else one this
    /// version knows, made ready to add. The second figure says whether it still needs adding.
    pub(super) fn currency_or_new(&self, code: &str) -> Result<(Commodity, bool), AppError> {
        let not_found = || AppError::CommodityNotFound {
            code: code.to_owned(),
        };
        match self.commodity_named(code) {
            Ok(found) if found.kind == CommodityKind::Currency => Ok((found, false)),
            Ok(_) => Err(not_found()),
            Err(_) => {
                let known = known_currency(code).ok_or_else(not_found)?;
                let currency = Commodity::new(
                    CommodityId::from_uuid(self.environment.new_uuid()),
                    CommodityKind::Currency,
                    known.code,
                    known.name,
                    known.scale(),
                )?;
                Ok((currency, true))
            }
        }
    }

    /// A contact as typed, checked, and with the numbers it lacks given.
    fn party_from(
        &self,
        id: PartyId,
        input: &ContactInput,
        existing: Option<&PartyRow>,
    ) -> Result<Planned, AppError> {
        let name = tidy(&input.name);
        if name.is_empty() {
            return Err(AppError::ContactNameRequired);
        }
        if !(input.customer || input.supplier || input.employee) {
            return Err(AppError::ContactRoleRequired);
        }
        let read = self.store.read();
        let index = AccountIndex::load(read)?;
        let book = self.book()?;
        let year = self.local_today().year();
        let others: Vec<PartyRow> = read
            .parties()?
            .into_iter()
            .filter(|party| party.id != id)
            .collect();

        let number = |role: &'static str,
                      wanted: bool,
                      typed: &str,
                      kept: Option<&String>|
         -> Result<Option<String>, AppError> {
            if !wanted {
                return Ok(None);
            }
            let typed = tidy(typed);
            let number = if !typed.is_empty() {
                typed
            } else if let Some(kept) = kept {
                kept.clone()
            } else {
                match self.next_party_number(role, year, &[])? {
                    Some(next) => next,
                    None => return Ok(None),
                }
            };
            let taken = others.iter().any(|other| {
                let theirs = match role {
                    "customer" => other.customer_number.as_ref(),
                    "supplier" => other.supplier_number.as_ref(),
                    _ => other.employee_number.as_ref(),
                };
                theirs.is_some_and(|theirs| theirs.eq_ignore_ascii_case(&number))
            });
            if taken {
                return Err(AppError::ContactNumberTaken { role, number });
            }
            Ok(Some(number))
        };
        let customer_number = number(
            "customer",
            input.customer,
            &input.customer_number,
            existing.and_then(|party| party.customer_number.as_ref()),
        )?;
        let supplier_number = number(
            "supplier",
            input.supplier,
            &input.supplier_number,
            existing.and_then(|party| party.supplier_number.as_ref()),
        )?;
        let employee_number = number(
            "employee",
            input.employee,
            &input.employee_number,
            existing.and_then(|party| party.employee_number.as_ref()),
        )?;

        let (currency, new_currency) = match input.currency.trim() {
            "" => (None, None),
            code => {
                let (found, new) = self.currency_or_new(code)?;
                (
                    Some(found.id).filter(|id| *id != book.base_currency),
                    new.then_some(found),
                )
            }
        };
        let scale = match (&new_currency, currency) {
            (Some(new), _) => new.scale,
            (None, Some(id)) => index.commodity(id)?.scale,
            (None, None) => index.commodity(book.base_currency)?.scale,
        };
        let terms = match input.terms.trim() {
            "" => None,
            id => Some(self.stored_terms(id)?.id),
        };
        let tax_code: Option<TaxCodeId> = match input.tax_code.trim() {
            "" => None,
            reference => Some(self.stored_tax_code(reference)?.id),
        };
        let exempt_until = match input.exempt_until.trim() {
            "" => None,
            text => Some(parse_date(text)?),
        };
        let discount = percent_or_zero(&input.discount)?;
        if discount.numerator() >= discount.denominator() {
            return Err(AppError::Rate(grev_domain::RateError::Invalid {
                text: input.discount.clone(),
            }));
        }
        let credit_limit = match input.credit_limit.trim() {
            "" => None,
            text => {
                let amount = Amount::parse_decimal(text, scale)?;
                if amount.minor() < 0 {
                    return Err(AppError::Amount(grev_domain::AmountError::Invalid {
                        text: text.to_owned(),
                    }));
                }
                Some(amount.minor())
            }
        };
        // A closed account the contact has already may stay, unless it is being taken up again.
        let had = existing.filter(|party| party.active || !input.active);
        let party = PartyRow {
            id,
            name,
            customer: input.customer,
            supplier: input.supplier,
            employee: input.employee,
            customer_number,
            supplier_number,
            employee_number,
            contact: tidy(&input.contact),
            email: tidy(&input.email),
            phone: tidy(&input.phone),
            address: address_of(&input.address),
            delivery: address_of(&input.delivery),
            vat_id: tidy(&input.vat_id).to_uppercase().replace(' ', ""),
            tax_number: tidy(&input.tax_number),
            registration: tidy(&input.registration),
            endpoint_scheme: tidy(&input.endpoint_scheme),
            endpoint_id: tidy(&input.endpoint_id),
            buyer_reference: tidy(&input.buyer_reference),
            iban: iban_from(&input.iban, existing.map_or("", |party| &party.iban))?,
            bic: tidy(&input.bic).to_uppercase().replace(' ', ""),
            currency,
            terms,
            tax_code,
            exempt_reason: tidy(&input.exempt_reason),
            exempt_certificate: tidy(&input.exempt_certificate),
            exempt_until,
            income_account: self.account_or_none(
                &index,
                &input.income_account,
                had.and_then(|party| party.income_account),
            )?,
            expense_account: self.account_or_none(
                &index,
                &input.expense_account,
                had.and_then(|party| party.expense_account),
            )?,
            card_account: self.account_or_none(
                &index,
                &input.card_account,
                had.and_then(|party| party.card_account),
            )?,
            prices_include_tax: input.prices_include_tax,
            discount,
            credit_limit,
            language: language(&input.language)?,
            document_format: input.document_format.code().to_owned(),
            notes: input.notes.trim().to_owned(),
            active: input.active,
        };
        Ok(Planned {
            party,
            currency: new_currency,
        })
    }
}

/// A stored contact as the interface types it.
fn contact_input(
    party: &PartyRow,
    currency: Option<&CommodityView>,
    scale: grev_domain::Scale,
) -> ContactInput {
    let id_text = |id: Option<String>| id.unwrap_or_default();
    ContactInput {
        name: party.name.clone(),
        customer: party.customer,
        supplier: party.supplier,
        employee: party.employee,
        customer_number: party.customer_number.clone().unwrap_or_default(),
        supplier_number: party.supplier_number.clone().unwrap_or_default(),
        employee_number: party.employee_number.clone().unwrap_or_default(),
        contact: party.contact.clone(),
        email: party.email.clone(),
        phone: party.phone.clone(),
        address: address_input(&party.address),
        delivery: address_input(&party.delivery),
        vat_id: party.vat_id.clone(),
        tax_number: party.tax_number.clone(),
        registration: party.registration.clone(),
        endpoint_scheme: party.endpoint_scheme.clone(),
        endpoint_id: party.endpoint_id.clone(),
        buyer_reference: party.buyer_reference.clone(),
        iban: party.iban.clone(),
        bic: party.bic.clone(),
        currency: currency.map(|found| found.code.clone()).unwrap_or_default(),
        terms: id_text(party.terms.map(|id| id.to_string())),
        tax_code: id_text(party.tax_code.map(|id| id.to_string())),
        exempt_reason: party.exempt_reason.clone(),
        exempt_certificate: party.exempt_certificate.clone(),
        exempt_until: id_text(party.exempt_until.map(|date| date.to_string())),
        income_account: id_text(party.income_account.map(|id| id.to_string())),
        expense_account: id_text(party.expense_account.map(|id| id.to_string())),
        card_account: id_text(party.card_account.map(|id| id.to_string())),
        prices_include_tax: party.prices_include_tax,
        discount: percent_text(party.discount),
        credit_limit: party
            .credit_limit
            .map(|limit| Amount::from_minor(limit).to_decimal(scale))
            .unwrap_or_default(),
        language: party.language.clone(),
        document_format: DocumentFormat::from_code(&party.document_format),
        notes: party.notes.clone(),
        active: party.active,
    }
}
