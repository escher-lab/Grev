//! The business's details, contacts, terms, tax codes and rates, and series, at a terminal.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use books_app::App;
use books_app::api::{
    BusinessDetailsInput, BusinessView, Command, ContactInput, ContactRef, ContactRole,
    ContactView, ContactsQuery, ContactsView, DocumentFile, DocumentFormat, EditContact,
    InstallTaxPack, SaveSeries, SaveTaxCode, SaveTaxRate, SaveTerms, SeriesInput, SeriesKind,
    SeriesListView, TaxCodeInput, TaxCodesQuery, TaxCodesView, TaxPacksView, TaxRateChange,
    TaxRateFileInput, TaxRateInput, TaxRatePreview, TaxRateValueInput, TaxRef, TermsInput,
    TermsKindView, TermsListView, TermsRef,
};

use crate::{Failure, open, print, render_outcome, widest};

/// The command line left out or got wrong something the command needs.
fn usage(what: impl Into<String>) -> Failure {
    Failure::Usage(what.into())
}

/// What `books business` was given; anything left out keeps what the business has.
#[derive(Default)]
pub(crate) struct BusinessArguments<'a> {
    pub name: Option<&'a str>,
    pub contact: Option<&'a str>,
    pub address: Option<&'a str>,
    pub postcode: Option<&'a str>,
    pub city: Option<&'a str>,
    pub region: Option<&'a str>,
    pub country: Option<&'a str>,
    pub email: Option<&'a str>,
    pub phone: Option<&'a str>,
    pub vat_id: Option<&'a str>,
    pub tax_number: Option<&'a str>,
    pub iban: Option<&'a str>,
    pub language: Option<&'a str>,
    pub receivable: Option<&'a str>,
    pub payable: Option<&'a str>,
    pub logo: Option<&'a Path>,
}

impl BusinessArguments<'_> {
    fn any(&self) -> bool {
        [
            self.name,
            self.contact,
            self.address,
            self.postcode,
            self.city,
            self.region,
            self.country,
            self.email,
            self.phone,
            self.vat_id,
            self.tax_number,
            self.iban,
            self.language,
            self.receivable,
            self.payable,
        ]
        .iter()
        .any(Option::is_some)
            || self.logo.is_some()
    }
}

pub(crate) fn business(
    dir: &Path,
    json: bool,
    given: &BusinessArguments<'_>,
) -> Result<(), Failure> {
    let mut app = open(dir)?;
    if given.any() {
        let current = app.business_view()?.details;
        let set = |value: Option<&str>, kept: &str| value.unwrap_or(kept).to_owned();
        let mut details = BusinessDetailsInput {
            name: set(given.name, &current.name),
            contact: set(given.contact, &current.contact),
            email: set(given.email, &current.email),
            phone: set(given.phone, &current.phone),
            vat_id: set(given.vat_id, &current.vat_id),
            tax_number: set(given.tax_number, &current.tax_number),
            iban: set(given.iban, &current.iban),
            language: set(given.language, &current.language),
            receivable: given.receivable.unwrap_or_default().to_owned(),
            payable: given.payable.unwrap_or_default().to_owned(),
            ..current.clone()
        };
        details.address.lines = set(given.address, &current.address.lines);
        details.address.postcode = set(given.postcode, &current.address.postcode);
        details.address.city = set(given.city, &current.address.city);
        details.address.region = set(given.region, &current.address.region);
        details.address.country = set(given.country, &current.address.country);
        if let Some(path) = given.logo {
            let bytes =
                fs::read(path).map_err(Failure::io(format!("reading {}", path.display())))?;
            details.logo_file = Some(DocumentFile {
                file_name: path
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_default(),
                content: STANDARD.encode(bytes),
            });
        }
        let outcome = app.dispatch(Command::SetBusinessDetails(details))?;
        print(json, &outcome, || render_outcome(&outcome));
        return Ok(());
    }
    let view = app.business_view()?;
    print(json, &view, || render_business(&view));
    Ok(())
}

fn render_business(view: &BusinessView) -> String {
    if !view.set_up {
        return "The business is not set up yet: give it a name with `books business --name`.\n"
            .to_owned();
    }
    let details = &view.details;
    let mut out = String::new();
    let _ = writeln!(out, "{}", details.name);
    for line in details.address.lines.lines() {
        let _ = writeln!(out, "{line}");
    }
    let place = [
        details.address.postcode.as_str(),
        details.address.city.as_str(),
        details.address.region.as_str(),
        details.address.country.as_str(),
    ]
    .iter()
    .filter(|part| !part.is_empty())
    .copied()
    .collect::<Vec<_>>()
    .join(" ");
    if !place.is_empty() {
        let _ = writeln!(out, "{place}");
    }
    for (label, value) in [
        ("Contact", &details.contact),
        ("Email", &details.email),
        ("Phone", &details.phone),
        ("VAT id", &details.vat_id),
        ("Tax number", &details.tax_number),
        ("IBAN", &details.iban),
        ("Language", &details.language),
    ] {
        if !value.is_empty() {
            let _ = writeln!(out, "{label:<12}{value}");
        }
    }
    let paths = |accounts: &[books_app::api::AccountRef]| {
        accounts
            .iter()
            .map(|account| account.path.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    };
    let _ = writeln!(out, "{:<12}{}", "Receivable", paths(&view.receivable));
    let _ = writeln!(out, "{:<12}{}", "Payable", paths(&view.payable));
    let _ = writeln!(
        out,
        "{} customer(s), {} supplier(s), {} employee(s), {} tax code(s).",
        view.customers, view.suppliers, view.employees, view.tax_codes
    );
    out
}

fn role_of(text: &str) -> Result<ContactRole, Failure> {
    match text.trim().to_lowercase().as_str() {
        "customer" | "customers" => Ok(ContactRole::Customer),
        "supplier" | "suppliers" | "vendor" | "vendors" => Ok(ContactRole::Supplier),
        "employee" | "employees" => Ok(ContactRole::Employee),
        other => Err(usage(format!(
            "`{other}` is not a role: customer, supplier or employee"
        ))),
    }
}

pub(crate) fn contacts(
    dir: &Path,
    json: bool,
    role: Option<&str>,
    search: Option<&str>,
    inactive: bool,
) -> Result<(), Failure> {
    let app = open(dir)?;
    let view = app.contacts_view(&ContactsQuery {
        role: role.map(role_of).transpose()?,
        search: search.unwrap_or_default().to_owned(),
        inactive,
    })?;
    print(json, &view, || render_contacts(&view));
    Ok(())
}

fn render_contacts(view: &ContactsView) -> String {
    if view.contacts.is_empty() {
        return "No contacts.\n".to_owned();
    }
    let numbers: Vec<String> = view
        .contacts
        .iter()
        .map(|contact| {
            [
                contact.customer_number.as_str(),
                contact.supplier_number.as_str(),
                contact.employee_number.as_str(),
            ]
            .iter()
            .filter(|number| !number.is_empty())
            .copied()
            .collect::<Vec<_>>()
            .join(" ")
        })
        .collect();
    let width = widest(numbers.iter().map(String::as_str)).max(6);
    let name_width = widest(view.contacts.iter().map(|contact| contact.name.as_str())).max(4);
    let mut out = format!("{:<width$}  {:<name_width$}  Roles\n", "Number", "Name");
    for (contact, number) in view.contacts.iter().zip(&numbers) {
        let mut roles = Vec::new();
        if contact.customer {
            roles.push("customer");
        }
        if contact.supplier {
            roles.push("supplier");
        }
        if contact.employee {
            roles.push("employee");
        }
        if !contact.active {
            roles.push("(inactive)");
        }
        let _ = writeln!(
            out,
            "{number:<width$}  {:<name_width$}  {}",
            contact.name,
            roles.join(", ")
        );
    }
    out
}

/// What `books contact` was given.
#[derive(Default)]
pub(crate) struct ContactArguments<'a> {
    pub add: Option<&'a str>,
    pub edit: Option<&'a str>,
    pub show: Option<&'a str>,
    pub delete: Option<&'a str>,
    pub name: Option<&'a str>,
    pub roles: Option<&'a str>,
    pub number: Option<&'a str>,
    pub email: Option<&'a str>,
    pub phone: Option<&'a str>,
    pub address: Option<&'a str>,
    pub postcode: Option<&'a str>,
    pub city: Option<&'a str>,
    pub region: Option<&'a str>,
    pub country: Option<&'a str>,
    pub vat_id: Option<&'a str>,
    pub currency: Option<&'a str>,
    pub terms: Option<&'a str>,
    pub tax_code: Option<&'a str>,
    pub exempt: Option<&'a str>,
    pub certificate: Option<&'a str>,
    pub language: Option<&'a str>,
    pub format: Option<&'a str>,
    pub card_account: Option<&'a str>,
    pub reference: Option<&'a str>,
    pub endpoint: Option<&'a str>,
    pub active: Option<bool>,
}

/// A contact by its id, its name or any of its numbers.
fn find_contact(app: &App, reference: &str) -> Result<String, Failure> {
    let listed = app.contacts_view(&ContactsQuery {
        role: None,
        search: String::new(),
        inactive: true,
    })?;
    let wanted = reference.trim();
    let found: Vec<&books_app::api::ContactSummary> = listed
        .contacts
        .iter()
        .filter(|contact| {
            contact.id == wanted
                || contact.name.eq_ignore_ascii_case(wanted)
                || [
                    &contact.customer_number,
                    &contact.supplier_number,
                    &contact.employee_number,
                ]
                .iter()
                .any(|number| !number.is_empty() && number.eq_ignore_ascii_case(wanted))
        })
        .collect();
    match found.as_slice() {
        [one] => Ok(one.id.clone()),
        [] => Err(usage(format!(
            "no contact is called or numbered `{wanted}`"
        ))),
        _ => Err(usage(format!(
            "several contacts are called `{wanted}`; name one by its number"
        ))),
    }
}

/// Terms by id or by name.
fn find_terms(app: &App, reference: &str) -> Result<String, Failure> {
    let wanted = reference.trim();
    if wanted.is_empty() {
        return Ok(String::new());
    }
    let listed = app.terms_view()?;
    listed
        .terms
        .iter()
        .find(|terms| terms.id == wanted || terms.terms.name.eq_ignore_ascii_case(wanted))
        .map(|terms| terms.id.clone())
        .ok_or_else(|| usage(format!("no terms are called `{wanted}`")))
}

/// Where a contact's e-invoices go, given as a scheme and an id, such as `0204:991-12345-67`;
/// nothing clears it.
fn endpoint_of(text: &str) -> Result<(String, String), Failure> {
    let text = text.trim();
    if text.is_empty() {
        return Ok((String::new(), String::new()));
    }
    match text.split_once(':') {
        Some((scheme, id)) if !scheme.trim().is_empty() && !id.trim().is_empty() => {
            Ok((scheme.trim().to_uppercase(), id.trim().to_owned()))
        }
        _ => Err(usage(format!(
            "`{text}` is not an e-invoice address: give its scheme and id, such as \
             0204:991-12345-67 for a Leitweg-ID or EM:invoices@example.com for an email address"
        ))),
    }
}

fn format_of(text: &str) -> Result<DocumentFormat, Failure> {
    match text.trim().to_lowercase().replace(['-', ' '], "_").as_str() {
        "pdf" => Ok(DocumentFormat::Pdf),
        "factur_x" | "facturx" | "zugferd" => Ok(DocumentFormat::FacturX),
        "xrechnung" => Ok(DocumentFormat::Xrechnung),
        other => Err(usage(format!(
            "`{other}` is not a document format: pdf, factur-x or xrechnung"
        ))),
    }
}

pub(crate) fn contact(dir: &Path, json: bool, given: &ContactArguments<'_>) -> Result<(), Failure> {
    let mut app = open(dir)?;
    if let Some(reference) = given.show {
        let id = find_contact(&app, reference)?;
        let view = app.contact_view(&id)?;
        print(json, &view, || render_contact(&view));
        return Ok(());
    }
    if let Some(reference) = given.delete {
        let id = find_contact(&app, reference)?;
        let outcome = app.dispatch(Command::DeleteContact(ContactRef { id }))?;
        print(json, &outcome, || render_outcome(&outcome));
        return Ok(());
    }
    let (id, mut input) = match (given.add, given.edit) {
        (Some(name), _) => (
            None,
            ContactInput {
                name: name.to_owned(),
                ..blank_contact()
            },
        ),
        (None, Some(reference)) => {
            let id = find_contact(&app, reference)?;
            let current = app.contact_view(&id)?.contact;
            (Some(id), current)
        }
        (None, None) => {
            return Err(usage("say --add, --edit, --show or --delete".to_owned()));
        }
    };
    if let Some(name) = given.name {
        input.name = name.to_owned();
    }
    if let Some(roles) = given.roles {
        input.customer = false;
        input.supplier = false;
        input.employee = false;
        for role in roles.split(',') {
            match role_of(role)? {
                ContactRole::Customer => input.customer = true,
                ContactRole::Supplier => input.supplier = true,
                ContactRole::Employee => input.employee = true,
            }
        }
    } else if id.is_none() {
        input.customer = true;
    }
    if let Some(number) = given.number {
        if input.customer {
            input.customer_number = number.to_owned();
        } else if input.supplier {
            input.supplier_number = number.to_owned();
        } else {
            input.employee_number = number.to_owned();
        }
    }
    let set = |field: &mut String, value: Option<&str>| {
        if let Some(value) = value {
            *field = value.to_owned();
        }
    };
    set(&mut input.email, given.email);
    set(&mut input.phone, given.phone);
    set(&mut input.address.lines, given.address);
    set(&mut input.address.postcode, given.postcode);
    set(&mut input.address.city, given.city);
    set(&mut input.address.region, given.region);
    set(&mut input.address.country, given.country);
    set(&mut input.vat_id, given.vat_id);
    set(&mut input.currency, given.currency);
    set(&mut input.tax_code, given.tax_code);
    set(&mut input.exempt_reason, given.exempt);
    set(&mut input.exempt_certificate, given.certificate);
    set(&mut input.language, given.language);
    set(&mut input.card_account, given.card_account);
    set(&mut input.buyer_reference, given.reference);
    if let Some(endpoint) = given.endpoint {
        (input.endpoint_scheme, input.endpoint_id) = endpoint_of(endpoint)?;
    }
    if let Some(terms) = given.terms {
        input.terms = find_terms(&app, terms)?;
    }
    if let Some(format) = given.format {
        input.document_format = format_of(format)?;
    }
    if let Some(active) = given.active {
        input.active = active;
    }
    let command = match id {
        Some(id) => Command::EditContact(EditContact { id, contact: input }),
        None => Command::CreateContact(input),
    };
    let outcome = app.dispatch(command)?;
    print(json, &outcome, || render_outcome(&outcome));
    Ok(())
}

fn blank_contact() -> ContactInput {
    ContactInput {
        name: String::new(),
        customer: false,
        supplier: false,
        employee: false,
        customer_number: String::new(),
        supplier_number: String::new(),
        employee_number: String::new(),
        contact: String::new(),
        email: String::new(),
        phone: String::new(),
        address: Default::default(),
        delivery: Default::default(),
        vat_id: String::new(),
        tax_number: String::new(),
        registration: String::new(),
        endpoint_scheme: String::new(),
        endpoint_id: String::new(),
        buyer_reference: String::new(),
        iban: String::new(),
        bic: String::new(),
        currency: String::new(),
        terms: String::new(),
        tax_code: String::new(),
        exempt_reason: String::new(),
        exempt_certificate: String::new(),
        exempt_until: String::new(),
        income_account: String::new(),
        expense_account: String::new(),
        card_account: String::new(),
        prices_include_tax: false,
        discount: String::new(),
        credit_limit: String::new(),
        language: String::new(),
        document_format: DocumentFormat::Pdf,
        notes: String::new(),
        active: true,
    }
}

fn render_contact(view: &ContactView) -> String {
    let contact = &view.contact;
    let mut out = format!("{}\n", contact.name);
    for (label, value) in [
        ("Customer", &contact.customer_number),
        ("Supplier", &contact.supplier_number),
        ("Employee", &contact.employee_number),
    ] {
        if !value.is_empty() {
            let _ = writeln!(out, "{label:<14}{value}");
        }
    }
    for line in contact.address.lines.lines() {
        let _ = writeln!(out, "{:<14}{line}", "");
    }
    let place = [
        contact.address.postcode.as_str(),
        contact.address.city.as_str(),
        contact.address.region.as_str(),
        contact.address.country.as_str(),
    ]
    .iter()
    .filter(|part| !part.is_empty())
    .copied()
    .collect::<Vec<_>>()
    .join(" ");
    if !place.is_empty() {
        let _ = writeln!(out, "{:<14}{place}", "");
    }
    for (label, value) in [
        ("Email", contact.email.clone()),
        ("Phone", contact.phone.clone()),
        ("VAT id", contact.vat_id.clone()),
        (
            "Currency",
            view.currency
                .as_ref()
                .map(|currency| currency.code.clone())
                .unwrap_or_default(),
        ),
        (
            "Terms",
            view.terms
                .as_ref()
                .map(|terms| terms.name.clone())
                .unwrap_or_default(),
        ),
        (
            "Tax code",
            view.tax_code
                .as_ref()
                .map(|code| code.code.clone())
                .unwrap_or_default(),
        ),
        ("Exempt", contact.exempt_reason.clone()),
        ("Discount", contact.discount.clone()),
        ("Credit limit", contact.credit_limit.clone()),
        ("Language", contact.language.clone()),
        ("Reference", contact.buyer_reference.clone()),
        (
            "E-invoices to",
            if contact.endpoint_id.is_empty() {
                String::new()
            } else {
                format!("{}:{}", contact.endpoint_scheme, contact.endpoint_id)
            },
        ),
        (
            "Sent as",
            match contact.document_format {
                DocumentFormat::Pdf => String::new(),
                DocumentFormat::FacturX => "Factur-X".to_owned(),
                DocumentFormat::Xrechnung => "XRechnung".to_owned(),
            },
        ),
    ] {
        if !value.is_empty() {
            let _ = writeln!(out, "{label:<14}{value}");
        }
    }
    if !contact.active {
        out.push_str("No longer active.\n");
    }
    out
}

/// What `books terms` was given.
#[derive(Default)]
pub(crate) struct TermsArguments<'a> {
    pub add: Option<&'a str>,
    pub edit: Option<&'a str>,
    pub delete: Option<&'a str>,
    pub days: Option<i32>,
    pub day_of_next_month: Option<i32>,
    pub cutoff: Option<i32>,
    pub discount: Option<&'a str>,
    pub discount_days: Option<i32>,
}

pub(crate) fn terms(dir: &Path, json: bool, given: &TermsArguments<'_>) -> Result<(), Failure> {
    let mut app = open(dir)?;
    if let Some(reference) = given.delete {
        let id = find_terms(&app, reference)?;
        let outcome = app.dispatch(Command::DeleteTerms(TermsRef { id }))?;
        print(json, &outcome, || render_outcome(&outcome));
        return Ok(());
    }
    let (id, mut input) = match (given.add, given.edit) {
        (Some(name), _) => (
            None,
            TermsInput {
                name: name.to_owned(),
                kind: TermsKindView::Days,
                due: 30,
                cutoff: 0,
                discount_days: 0,
                discount: String::new(),
                active: true,
            },
        ),
        (None, Some(reference)) => {
            let id = find_terms(&app, reference)?;
            let listed = app.terms_view()?;
            let current = listed
                .terms
                .into_iter()
                .find(|terms| terms.id == id)
                .map(|terms| terms.terms)
                .ok_or_else(|| usage(format!("no terms are called `{reference}`")))?;
            (Some(id), current)
        }
        (None, None) => {
            let view = app.terms_view()?;
            print(json, &view, || render_terms(&view));
            return Ok(());
        }
    };
    if let Some(days) = given.days {
        input.kind = TermsKindView::Days;
        input.due = days;
    }
    if let Some(day) = given.day_of_next_month {
        input.kind = TermsKindView::NextMonth;
        input.due = day;
    }
    if let Some(cutoff) = given.cutoff {
        input.cutoff = cutoff;
    }
    if let Some(discount) = given.discount {
        input.discount = discount.to_owned();
    }
    if let Some(days) = given.discount_days {
        input.discount_days = days;
    }
    let outcome = app.dispatch(Command::SaveTerms(SaveTerms { id, terms: input }))?;
    print(json, &outcome, || render_outcome(&outcome));
    Ok(())
}

fn render_terms(view: &TermsListView) -> String {
    if view.terms.is_empty() {
        return "No terms yet: add some with `books terms --add`.\n".to_owned();
    }
    let width = widest(view.terms.iter().map(|terms| terms.terms.name.as_str())).max(5);
    let mut out = format!("{:<width$}  Means\n", "Terms");
    for terms in &view.terms {
        let mut means = format!("dated {} is due {}", terms.example_date, terms.example_due);
        if let Some(discount) = &terms.example_discount {
            let _ = write!(
                means,
                "; {}% off if paid by {discount}",
                terms.terms.discount
            );
        }
        let _ = writeln!(out, "{:<width$}  {means}", terms.terms.name);
    }
    out
}

pub(crate) fn tax_codes(dir: &Path, json: bool, on: Option<&str>) -> Result<(), Failure> {
    let app = open(dir)?;
    let view = app.tax_codes_view(&TaxCodesQuery {
        on: on.map(str::to_owned),
    })?;
    print(json, &view, || render_tax_codes(&view));
    Ok(())
}

fn render_tax_codes(view: &TaxCodesView) -> String {
    let mut out = String::new();
    if view.codes.is_empty() {
        out.push_str("No tax codes yet: install a pack with `books tax-pack`.\n");
        return out;
    }
    let width = widest(view.codes.iter().map(|code| code.code.code.as_str())).max(4);
    let _ = writeln!(out, "Tax codes on {}", view.on);
    for code in &view.codes {
        let rates = code
            .rates
            .iter()
            .map(|rate| rate.code.as_str())
            .collect::<Vec<_>>()
            .join(" + ");
        // A fixed amount, from GnuCash, has no rate and never will.
        let rate = match &code.rate {
            Some(rate) => format!("{rate}%"),
            None if code.fixed => "past only".to_owned(),
            None => "no rate yet".to_owned(),
        };
        let _ = writeln!(
            out,
            "{:<width$}  {:>11}  {}{}",
            code.code.code,
            rate,
            code.code.name,
            if rates.is_empty() {
                String::new()
            } else {
                format!(" ({rates})")
            }
        );
    }
    out
}

pub(crate) fn tax_pack(
    dir: &Path,
    json: bool,
    pack: Option<&str>,
    choices: &[String],
    sales_account: Option<&str>,
    purchases_account: Option<&str>,
    per_rate: bool,
) -> Result<(), Failure> {
    let mut app = open(dir)?;
    let Some(pack) = pack else {
        let view = app.tax_packs_view()?;
        print(json, &view, || render_packs(&view));
        return Ok(());
    };
    let outcome = app.dispatch(Command::InstallTaxPack(InstallTaxPack {
        pack: pack.to_owned(),
        choices: choices.to_vec(),
        sales_account: sales_account.unwrap_or_default().to_owned(),
        purchases_account: purchases_account.unwrap_or_default().to_owned(),
        account_per_rate: per_rate,
    }))?;
    print(json, &outcome, || render_outcome(&outcome));
    Ok(())
}

fn render_packs(view: &TaxPacksView) -> String {
    let mut out = String::new();
    for pack in &view.packs {
        let _ = writeln!(out, "{} ({}), checked {}", pack.name, pack.id, pack.checked);
        for choice in &pack.choices {
            let rate = if choice.none {
                "no such tax".to_owned()
            } else {
                choice
                    .rate
                    .as_ref()
                    .map_or_else(String::new, |rate| format!("{rate}%"))
            };
            let _ = writeln!(
                out,
                "  {:<10}  {:>12}  {}{}",
                choice.code,
                rate,
                choice.name,
                if choice.installed { " (installed)" } else { "" }
            );
        }
    }
    out
}

/// What `books tax-rate` was given.
pub(crate) struct TaxRateArguments<'a> {
    pub code: &'a str,
    pub name: Option<&'a str>,
    pub rate: Option<&'a str>,
    pub from: Option<&'a str>,
    pub sales_account: Option<&'a str>,
    pub delete: bool,
}

pub(crate) fn tax_rate(
    dir: &Path,
    json: bool,
    given: &TaxRateArguments<'_>,
) -> Result<(), Failure> {
    let mut app = open(dir)?;
    let view = app.tax_codes_view(&TaxCodesQuery::default())?;
    let existing = view
        .rates
        .iter()
        .find(|rate| rate.rate.code.eq_ignore_ascii_case(given.code));
    if given.delete {
        let id = existing
            .map(|rate| rate.id.clone())
            .ok_or_else(|| usage(format!("no tax rate is coded `{}`", given.code)))?;
        let outcome = app.dispatch(Command::DeleteTaxRate(TaxRef { id }))?;
        print(json, &outcome, || render_outcome(&outcome));
        return Ok(());
    }
    let mut input = match existing {
        Some(found) => found.rate.clone(),
        None => TaxRateInput {
            code: given.code.to_owned(),
            name: given.name.unwrap_or(given.code).to_owned(),
            sales_account: String::new(),
            purchases_account: String::new(),
            active: true,
            values: Vec::new(),
        },
    };
    if let Some(name) = given.name {
        input.name = name.to_owned();
    }
    if let Some(account) = given.sales_account {
        input.sales_account = account.to_owned();
    }
    if let Some(rate) = given.rate {
        let from = given
            .from
            .ok_or_else(|| usage("a rate needs --from, the day it takes effect".to_owned()))?;
        match input.values.iter_mut().find(|value| value.from == from) {
            Some(value) => {
                value.rate = rate.to_owned();
                value.source = String::new();
            }
            None => input.values.push(TaxRateValueInput {
                id: None,
                from: from.to_owned(),
                rate: rate.to_owned(),
                source: String::new(),
            }),
        }
    }
    let outcome = app.dispatch(Command::SaveTaxRate(SaveTaxRate {
        id: existing.map(|rate| rate.id.clone()),
        rate: input,
    }))?;
    print(json, &outcome, || render_outcome(&outcome));
    Ok(())
}

/// What `books tax-code` was given.
pub(crate) struct TaxCodeArguments<'a> {
    pub code: &'a str,
    pub name: Option<&'a str>,
    pub rates: Option<&'a str>,
    pub category: Option<&'a str>,
    pub reason: Option<&'a str>,
    pub recoverable: Option<bool>,
    pub delete: bool,
}

pub(crate) fn tax_code(
    dir: &Path,
    json: bool,
    given: &TaxCodeArguments<'_>,
) -> Result<(), Failure> {
    let mut app = open(dir)?;
    let view = app.tax_codes_view(&TaxCodesQuery::default())?;
    let existing = view
        .codes
        .iter()
        .find(|code| code.code.code.eq_ignore_ascii_case(given.code));
    if given.delete {
        let id = existing
            .map(|code| code.id.clone())
            .ok_or_else(|| usage(format!("no tax code is `{}`", given.code)))?;
        let outcome = app.dispatch(Command::DeleteTaxCode(TaxRef { id }))?;
        print(json, &outcome, || render_outcome(&outcome));
        return Ok(());
    }
    let mut input = match existing {
        Some(found) => found.code.clone(),
        None => TaxCodeInput {
            code: given.code.to_owned(),
            name: given.name.unwrap_or(given.code).to_owned(),
            sales: true,
            purchases: true,
            recoverable: false,
            self_assessed: false,
            category: String::new(),
            exemption_code: String::new(),
            exemption_reason: String::new(),
            discount_lowers: false,
            notes: BTreeMap::new(),
            active: true,
            rates: Vec::new(),
        },
    };
    if let Some(name) = given.name {
        input.name = name.to_owned();
    }
    if let Some(rates) = given.rates {
        input.rates = rates
            .split(',')
            .map(str::trim)
            .filter(|rate| !rate.is_empty())
            .map(str::to_owned)
            .collect();
    }
    if let Some(category) = given.category {
        input.category = category.to_owned();
    }
    if let Some(reason) = given.reason {
        input.exemption_reason = reason.to_owned();
    }
    if let Some(recoverable) = given.recoverable {
        input.recoverable = recoverable;
    }
    let outcome = app.dispatch(Command::SaveTaxCode(SaveTaxCode {
        id: existing.map(|code| code.id.clone()),
        code: input,
    }))?;
    print(json, &outcome, || render_outcome(&outcome));
    Ok(())
}

pub(crate) fn import_tax_rates(
    dir: &Path,
    json: bool,
    file: &Path,
    from: Option<&str>,
    only: &[String],
    sales_account: Option<&str>,
    preview: bool,
) -> Result<(), Failure> {
    let mut app = open(dir)?;
    let bytes = fs::read(file).map_err(Failure::io(format!("reading {}", file.display())))?;
    let input = TaxRateFileInput {
        file_name: file
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default(),
        content: STANDARD.encode(bytes),
        layout: None,
        from: from.map(str::to_owned),
        usual_date_order: None,
        only: only.to_vec(),
        sales_account: sales_account.unwrap_or_default().to_owned(),
    };
    if preview {
        let view = app.preview_tax_rates(&input)?;
        print(json, &view, || render_rate_preview(&view));
        return Ok(());
    }
    let outcome = app.dispatch(Command::ImportTaxRates(input))?;
    print(json, &outcome, || render_outcome(&outcome));
    Ok(())
}

fn render_rate_preview(view: &TaxRatePreview) -> String {
    let mut out = String::new();
    if !view.complete {
        out.push_str(
            "The file's codes, rates and dates could not all be found; give the day they take effect with --from.\n",
        );
    }
    let _ = writeln!(out, "{} line(s) would come in:", view.count);
    for line in &view.lines {
        let change = match line.change {
            TaxRateChange::New => "new rate",
            TaxRateChange::Value => "new value",
            TaxRateChange::Same => "no change",
        };
        let _ = writeln!(
            out,
            "  {:<10} {:>8}%  from {}  {change}  {}",
            line.code, line.rate, line.from, line.name
        );
    }
    for problem in &view.problems {
        let _ = writeln!(
            out,
            "  Line {} left out ({}): `{}`",
            problem.line, problem.code, problem.text
        );
    }
    out
}

/// What `books series` was given.
pub(crate) struct SeriesArguments<'a> {
    pub add: Option<&'a str>,
    pub edit: Option<&'a str>,
    pub name: Option<&'a str>,
    pub pattern: Option<&'a str>,
    pub yearly: Option<bool>,
    pub first: Option<u32>,
    pub active: Option<bool>,
}

fn kind_of(text: &str) -> Result<SeriesKind, Failure> {
    Ok(
        match text.trim().to_lowercase().replace(['-', ' '], "_").as_str() {
            "invoice" | "invoices" => SeriesKind::Invoice,
            "credit_note" | "credit_notes" => SeriesKind::CreditNote,
            "quote" | "quotes" => SeriesKind::Quote,
            "voucher" | "vouchers" => SeriesKind::Voucher,
            "bill" | "bills" => SeriesKind::Bill,
            "customer" | "customers" => SeriesKind::Customer,
            "supplier" | "suppliers" => SeriesKind::Supplier,
            "employee" | "employees" => SeriesKind::Employee,
            "job" | "jobs" => SeriesKind::Job,
            other => {
                return Err(usage(format!(
                    "`{other}` is not something a series numbers"
                )));
            }
        },
    )
}

pub(crate) fn series(dir: &Path, json: bool, given: &SeriesArguments<'_>) -> Result<(), Failure> {
    let mut app = open(dir)?;
    let listed = app.series_view()?;
    let (id, mut input) = match (given.add, given.edit) {
        (Some(kind), _) => (
            None,
            SeriesInput {
                kind: kind_of(kind)?,
                name: given.name.unwrap_or(kind).to_owned(),
                pattern: String::new(),
                yearly: false,
                first: 1,
                active: true,
            },
        ),
        (None, Some(reference)) => {
            let found = listed
                .series
                .iter()
                .find(|one| one.id == reference || one.series.name.eq_ignore_ascii_case(reference))
                .ok_or_else(|| usage(format!("no series is called `{reference}`")))?;
            (Some(found.id.clone()), found.series.clone())
        }
        (None, None) => {
            print(json, &listed, || render_series(&listed));
            return Ok(());
        }
    };
    if let Some(name) = given.name {
        input.name = name.to_owned();
    }
    if let Some(pattern) = given.pattern {
        input.pattern = pattern.to_owned();
    }
    if let Some(yearly) = given.yearly {
        input.yearly = yearly;
    }
    if let Some(first) = given.first {
        input.first = first;
    }
    if let Some(active) = given.active {
        input.active = active;
    }
    let outcome = app.dispatch(Command::SaveSeries(SaveSeries { id, series: input }))?;
    print(json, &outcome, || render_outcome(&outcome));
    Ok(())
}

fn render_series(view: &SeriesListView) -> String {
    if view.series.is_empty() {
        return "No series yet: they are made when the business is set up.\n".to_owned();
    }
    let width = widest(view.series.iter().map(|one| one.series.name.as_str())).max(6);
    let mut out = format!("{:<width$}  {:<24}  Next\n", "Series", "Pattern");
    for one in &view.series {
        let _ = writeln!(
            out,
            "{:<width$}  {:<24}  {}",
            one.series.name,
            one.series.pattern,
            if one.series.active {
                one.next.as_str()
            } else {
                "none: it is closed"
            }
        );
    }
    out
}
