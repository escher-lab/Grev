//! The business's details, contacts, terms, tax codes and rates, and series, at a terminal.

use std::collections::{BTreeMap, HashSet};
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use books_app::App;
use books_app::api::{
    AddressInput, BusinessView, Command, ContactInput, ContactRef, ContactRole, ContactView,
    ContactsQuery, ContactsView, DocumentFile, DocumentFormat, EditContact, InstallTaxPack,
    SaveSeries, SaveTaxCode, SaveTaxRate, SaveTerms, SeriesInput, SeriesKind, SeriesListView,
    TaxCodeInput, TaxCodesQuery, TaxCodesView, TaxPacksView, TaxRateChange, TaxRateFileInput,
    TaxRateInput, TaxRatePreview, TaxRateValueInput, TaxRef, TermsInput, TermsKindView,
    TermsListView, TermsRef,
};

use crate::{Failure, open, print, render_outcome, widest};

/// The command line left out or got wrong something the command needs.
fn usage(what: impl Into<String>) -> Failure {
    Failure::Usage(what.into())
}

/// What `books business` was given; anything left out keeps what the business has.
#[derive(clap::Args, Default, PartialEq, Eq)]
pub(crate) struct BusinessArguments {
    #[arg(long)]
    name: Option<String>,
    /// The person to ask about invoices, whom XRechnung names.
    #[arg(long)]
    contact: Option<String>,
    /// The street lines; a new line between them as \n.
    #[arg(long)]
    address: Option<String>,
    #[arg(long)]
    postcode: Option<String>,
    #[arg(long)]
    city: Option<String>,
    #[arg(long)]
    region: Option<String>,
    /// An ISO 3166 country code, such as US or DE.
    #[arg(long)]
    country: Option<String>,
    #[arg(long)]
    email: Option<String>,
    #[arg(long)]
    phone: Option<String>,
    #[arg(long)]
    website: Option<String>,
    #[arg(long)]
    vat_id: Option<String>,
    #[arg(long)]
    tax_number: Option<String>,
    /// The company's registration, such as its entry in a commercial register.
    #[arg(long)]
    registration: Option<String>,
    #[arg(long)]
    sales_tax_permit: Option<String>,
    /// Whether the business charges no VAT under Germany's small-business exemption: yes or no.
    #[arg(long, value_parser = crate::invest::yes)]
    small_business: Option<bool>,
    #[arg(long)]
    iban: Option<String>,
    #[arg(long)]
    bic: Option<String>,
    /// How to pay, in words, for customers who do not pay by IBAN.
    #[arg(long)]
    payment_words: Option<String>,
    /// The terms contacts have unless they have their own, by name. Empty for none.
    #[arg(long)]
    terms: Option<String>,
    /// The language invoices are written in: en or de.
    #[arg(long)]
    language: Option<String>,
    /// The account what customers owe is kept in, by path; made where it is not there yet.
    #[arg(long)]
    receivable: Option<String>,
    /// The account what is owed to suppliers is kept in, by path; made where it is not
    /// there yet.
    #[arg(long)]
    payable: Option<String>,
    /// The expense account for discounts customers take for paying early, by path. Empty for
    /// none.
    #[arg(long)]
    discount_allowed: Option<String>,
    /// The income account for discounts taken from suppliers for paying early, by path. Empty
    /// for none.
    #[arg(long)]
    discount_received: Option<String>,
    /// The income or expense account for small differences written off, by path. Empty for none.
    #[arg(long)]
    write_off: Option<String>,
    /// A picture to set at the head of invoices: a PNG, JPEG, GIF or WebP file.
    #[arg(long)]
    logo: Option<PathBuf>,
}

/// Puts what was given in place of what is there; what was left out stays as it is.
fn set(field: &mut String, given: Option<&String>) {
    if let Some(given) = given {
        given.clone_into(field);
    }
}

/// The same for text of several lines, a new line between them written as `\n`.
fn set_lines(field: &mut String, given: Option<&String>) {
    if let Some(given) = given {
        *field = given.replace("\\n", "\n");
    }
}

pub(crate) fn business(dir: &Path, json: bool, given: &BusinessArguments) -> Result<(), Failure> {
    let mut app = open(dir)?;
    if *given != BusinessArguments::default() {
        let mut details = app.business_view()?.details;
        for (field, given) in [
            (&mut details.name, &given.name),
            (&mut details.contact, &given.contact),
            (&mut details.address.postcode, &given.postcode),
            (&mut details.address.city, &given.city),
            (&mut details.address.region, &given.region),
            (&mut details.address.country, &given.country),
            (&mut details.email, &given.email),
            (&mut details.phone, &given.phone),
            (&mut details.website, &given.website),
            (&mut details.vat_id, &given.vat_id),
            (&mut details.tax_number, &given.tax_number),
            (&mut details.registration, &given.registration),
            (&mut details.sales_tax_permit, &given.sales_tax_permit),
            (&mut details.iban, &given.iban),
            (&mut details.bic, &given.bic),
            (&mut details.language, &given.language),
            (&mut details.discount_allowed, &given.discount_allowed),
            (&mut details.discount_received, &given.discount_received),
            (&mut details.write_off, &given.write_off),
        ] {
            set(field, given.as_ref());
        }
        set_lines(&mut details.address.lines, given.address.as_ref());
        set_lines(&mut details.payment_words, given.payment_words.as_ref());
        // Left empty, these stay as they are.
        details.receivable = given.receivable.clone().unwrap_or_default();
        details.payable = given.payable.clone().unwrap_or_default();
        if let Some(small_business) = given.small_business {
            details.small_business = small_business;
        }
        if let Some(terms) = &given.terms {
            details.terms = find_terms(&app, terms)?;
        }
        if let Some(path) = &given.logo {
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
    let listed = app.terms_view()?;
    let terms = listed
        .terms
        .iter()
        .find(|terms| terms.id == view.details.terms)
        .map_or("", |terms| &terms.terms.name);
    print(json, &view, || render_business(&view, terms));
    Ok(())
}

/// The accounts that hold what is owed, by id, before something is posted: the first in a
/// currency makes one more.
pub(crate) fn owed_accounts(app: &App) -> Result<HashSet<String>, Failure> {
    let view = app.business_view()?;
    let accounts = view.receivable.into_iter().chain(view.payable);
    Ok(accounts.map(|account| account.id).collect())
}

/// What is said of the accounts for what is owed that were made since: nothing, as a rule.
pub(crate) fn owed_accounts_made(app: &App, before: &HashSet<String>) -> Result<String, Failure> {
    let view = app.business_view()?;
    let mut said = String::new();
    for account in view.receivable.iter().chain(&view.payable) {
        if !before.contains(&account.id) {
            let _ = writeln!(
                said,
                "Made the account {} for what is owed in {}.",
                account.path, account.commodity.code
            );
        }
    }
    Ok(said)
}

/// An address as it is written: its street lines, then the place.
fn address_words(address: &AddressInput) -> Vec<String> {
    let place = [
        address.postcode.as_str(),
        address.city.as_str(),
        address.region.as_str(),
        address.country.as_str(),
    ]
    .iter()
    .filter(|part| !part.is_empty())
    .copied()
    .collect::<Vec<_>>()
    .join(" ");
    let mut words: Vec<String> = address.lines.lines().map(str::to_owned).collect();
    if !place.is_empty() {
        words.push(place);
    }
    words
}

/// The business's details, with the name of the terms its contacts have.
fn render_business(view: &BusinessView, terms: &str) -> String {
    if !view.set_up {
        return "The business is not set up yet: give it a name with `books business --name`.\n"
            .to_owned();
    }
    let details = &view.details;
    let mut out = String::new();
    let _ = writeln!(out, "{}", details.name);
    for line in address_words(&details.address) {
        let _ = writeln!(out, "{line}");
    }
    let small_business = if details.small_business { "yes" } else { "" };
    for (label, value) in [
        ("Contact", details.contact.as_str()),
        ("Email", &details.email),
        ("Phone", &details.phone),
        ("Website", &details.website),
        ("VAT id", &details.vat_id),
        ("Tax number", &details.tax_number),
        ("Registration", &details.registration),
        ("Sales tax permit", &details.sales_tax_permit),
        ("Small business", small_business),
        ("IBAN", &details.iban),
        ("BIC", &details.bic),
        ("Terms", terms),
        ("Language", &details.language),
        ("Discounts allowed", &details.discount_allowed),
        ("Discounts received", &details.discount_received),
        ("Written off", &details.write_off),
    ] {
        if !value.is_empty() {
            let _ = writeln!(out, "{label:<20}{value}");
        }
    }
    for (index, line) in details.payment_words.lines().enumerate() {
        let label = if index == 0 { "How to pay" } else { "" };
        let _ = writeln!(out, "{label:<20}{line}");
    }
    let paths = |accounts: &[books_app::api::AccountRef]| {
        accounts
            .iter()
            .map(|account| account.path.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    };
    let _ = writeln!(out, "{:<20}{}", "Receivable", paths(&view.receivable));
    let _ = writeln!(out, "{:<20}{}", "Payable", paths(&view.payable));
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

/// What `books contact` was given; anything left out keeps what the contact has.
#[derive(clap::Args)]
pub(crate) struct ContactArguments {
    /// Add a contact with this name.
    #[arg(long)]
    add: Option<String>,
    /// Change the contact with this name or number.
    #[arg(long)]
    edit: Option<String>,
    /// Show the contact with this name or number.
    #[arg(long)]
    show: Option<String>,
    /// Delete the contact with this name or number.
    #[arg(long)]
    delete: Option<String>,
    #[arg(long)]
    name: Option<String>,
    /// What the contact is, separated by commas: customer, supplier, employee. A new
    /// contact is a customer unless this says otherwise.
    #[arg(long)]
    roles: Option<String>,
    /// Their number in their first role. Left out, a new contact takes the next in the
    /// role's series.
    #[arg(long)]
    number: Option<String>,
    /// The person to ask for there.
    #[arg(long)]
    contact: Option<String>,
    #[arg(long)]
    email: Option<String>,
    #[arg(long)]
    phone: Option<String>,
    /// The street lines; a new line between them as \n.
    #[arg(long)]
    address: Option<String>,
    #[arg(long)]
    postcode: Option<String>,
    #[arg(long)]
    city: Option<String>,
    #[arg(long)]
    region: Option<String>,
    /// An ISO 3166 country code, such as US or DE.
    #[arg(long)]
    country: Option<String>,
    /// Where goods go, where that is somewhere else: its street lines, as above.
    #[arg(long)]
    delivery_address: Option<String>,
    #[arg(long)]
    delivery_postcode: Option<String>,
    #[arg(long)]
    delivery_city: Option<String>,
    #[arg(long)]
    delivery_region: Option<String>,
    #[arg(long)]
    delivery_country: Option<String>,
    #[arg(long)]
    vat_id: Option<String>,
    #[arg(long)]
    tax_number: Option<String>,
    /// Their registration, such as an entry in a commercial register.
    #[arg(long)]
    registration: Option<String>,
    #[arg(long)]
    iban: Option<String>,
    #[arg(long)]
    bic: Option<String>,
    /// The currency their documents are in, such as EUR.
    #[arg(long)]
    currency: Option<String>,
    /// Their terms, by name.
    #[arg(long)]
    terms: Option<String>,
    /// The tax code their lines take, such as EXEMPT.
    #[arg(long)]
    tax_code: Option<String>,
    /// Whether the prices on their documents include tax: yes or no.
    #[arg(long, value_parser = crate::invest::yes)]
    prices_include_tax: Option<bool>,
    /// Why a customer is exempt from sales tax, such as resale.
    #[arg(long)]
    exempt: Option<String>,
    /// The exemption certificate's number.
    #[arg(long)]
    certificate: Option<String>,
    /// The last day the exemption holds, as YYYY-MM-DD.
    #[arg(long)]
    exempt_until: Option<String>,
    /// The account their lines are posted to when they buy, by path.
    #[arg(long)]
    income_account: Option<String>,
    /// The account their lines are posted to when they sell, by path.
    #[arg(long)]
    expense_account: Option<String>,
    /// A discount on every line, as a percentage such as 2.5.
    #[arg(long)]
    discount: Option<String>,
    /// The most they may owe, in their currency.
    #[arg(long)]
    credit_limit: Option<String>,
    /// The language their documents are written in: en or de.
    #[arg(long)]
    language: Option<String>,
    /// What their documents are sent as: pdf, factur-x or xrechnung.
    #[arg(long)]
    format: Option<String>,
    /// The reference they ask for on every invoice, such as a German public body's
    /// Leitweg-ID.
    #[arg(long)]
    reference: Option<String>,
    /// Where their e-invoices go, as a scheme and an id: 0204:991-12345-67 for a
    /// Leitweg-ID, EM:invoices@example.com for an email address. Empty clears it.
    #[arg(long)]
    endpoint: Option<String>,
    /// For an employee: the company card account their card payments are charged to.
    #[arg(long)]
    card_account: Option<String>,
    /// Anything worth keeping about them; a new line as \n.
    #[arg(long)]
    notes: Option<String>,
    /// Whether they are still active: yes or no.
    #[arg(long, value_parser = crate::invest::yes)]
    active: Option<bool>,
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

pub(crate) fn contact(dir: &Path, json: bool, given: &ContactArguments) -> Result<(), Failure> {
    let mut app = open(dir)?;
    if let Some(reference) = &given.show {
        let id = find_contact(&app, reference)?;
        let view = app.contact_view(&id)?;
        print(json, &view, || render_contact(&view));
        return Ok(());
    }
    if let Some(reference) = &given.delete {
        let id = find_contact(&app, reference)?;
        let outcome = app.dispatch(Command::DeleteContact(ContactRef { id }))?;
        print(json, &outcome, || render_outcome(&outcome));
        return Ok(());
    }
    let (id, mut input) = match (&given.add, &given.edit) {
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
    if let Some(roles) = &given.roles {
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
    if let Some(number) = &given.number {
        if input.customer {
            input.customer_number.clone_from(number);
        } else if input.supplier {
            input.supplier_number.clone_from(number);
        } else {
            input.employee_number.clone_from(number);
        }
    }
    for (field, given) in [
        (&mut input.name, &given.name),
        (&mut input.contact, &given.contact),
        (&mut input.email, &given.email),
        (&mut input.phone, &given.phone),
        (&mut input.address.postcode, &given.postcode),
        (&mut input.address.city, &given.city),
        (&mut input.address.region, &given.region),
        (&mut input.address.country, &given.country),
        (&mut input.delivery.postcode, &given.delivery_postcode),
        (&mut input.delivery.city, &given.delivery_city),
        (&mut input.delivery.region, &given.delivery_region),
        (&mut input.delivery.country, &given.delivery_country),
        (&mut input.vat_id, &given.vat_id),
        (&mut input.tax_number, &given.tax_number),
        (&mut input.registration, &given.registration),
        (&mut input.iban, &given.iban),
        (&mut input.bic, &given.bic),
        (&mut input.currency, &given.currency),
        (&mut input.tax_code, &given.tax_code),
        (&mut input.exempt_reason, &given.exempt),
        (&mut input.exempt_certificate, &given.certificate),
        (&mut input.exempt_until, &given.exempt_until),
        (&mut input.income_account, &given.income_account),
        (&mut input.expense_account, &given.expense_account),
        (&mut input.discount, &given.discount),
        (&mut input.credit_limit, &given.credit_limit),
        (&mut input.language, &given.language),
        (&mut input.card_account, &given.card_account),
        (&mut input.buyer_reference, &given.reference),
    ] {
        set(field, given.as_ref());
    }
    set_lines(&mut input.address.lines, given.address.as_ref());
    set_lines(&mut input.delivery.lines, given.delivery_address.as_ref());
    set_lines(&mut input.notes, given.notes.as_ref());
    if let Some(endpoint) = &given.endpoint {
        (input.endpoint_scheme, input.endpoint_id) = endpoint_of(endpoint)?;
    }
    if let Some(terms) = &given.terms {
        input.terms = find_terms(&app, terms)?;
    }
    if let Some(format) = &given.format {
        input.document_format = format_of(format)?;
    }
    if let Some(include) = given.prices_include_tax {
        input.prices_include_tax = include;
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
            let _ = writeln!(out, "{label:<16}{value}");
        }
    }
    for line in address_words(&contact.address) {
        let _ = writeln!(out, "{:<16}{line}", "");
    }
    for (index, line) in address_words(&contact.delivery).iter().enumerate() {
        let label = if index == 0 { "Delivered to" } else { "" };
        let _ = writeln!(out, "{label:<16}{line}");
    }
    let path = |account: &Option<books_app::api::AccountRef>| {
        account
            .as_ref()
            .map(|account| account.path.clone())
            .unwrap_or_default()
    };
    for (label, value) in [
        ("Contact", contact.contact.clone()),
        ("Email", contact.email.clone()),
        ("Phone", contact.phone.clone()),
        ("VAT id", contact.vat_id.clone()),
        ("Tax number", contact.tax_number.clone()),
        ("Registration", contact.registration.clone()),
        ("IBAN", contact.iban.clone()),
        ("BIC", contact.bic.clone()),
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
        (
            "Prices",
            if contact.prices_include_tax {
                "include tax".to_owned()
            } else {
                String::new()
            },
        ),
        ("Exempt", contact.exempt_reason.clone()),
        ("Certificate", contact.exempt_certificate.clone()),
        ("Exempt until", contact.exempt_until.clone()),
        ("Income", path(&view.income_account)),
        ("Expense", path(&view.expense_account)),
        ("Company card", path(&view.card_account)),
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
            let _ = writeln!(out, "{label:<16}{value}");
        }
    }
    for (index, line) in contact.notes.lines().enumerate() {
        let label = if index == 0 { "Notes" } else { "" };
        let _ = writeln!(out, "{label:<16}{line}");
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
