//! GnuCash's business records as Books' own: the firm's details, its contacts, jobs, terms and
//! numbering here, and its tax tables, documents and lots in modules of their own.
//!
//! Every record keeps what GnuCash knew of it. What Books has no place for goes into the notes
//! kept with the record, and what had to change is listed in the import's report.

mod documents;
mod figures;
mod lots;
mod settling;
mod tax;

use std::collections::{HashMap, HashSet};
use std::iter::Peekable;
use std::str::Chars;

use books_business::{Exact, Pattern, Terms, TermsKind};
use books_domain::{
    AccountId, AllocationId, Amount, CommodityId, Date, InvoiceId, InvoiceLineId, InvoiceTaxId,
    JobId, PartyId, Rate, Scale, SeriesId, TaxCodeId, TaxCodePartId, TaxRateId, TaxRateValueId,
    TermsId, Transaction, TransactionId,
};
use jiff::{Timestamp, ZonedDateTime};

use self::figures::Fraction;
use self::tax::TableBecame;
use super::{Planner, tidy_text};
use crate::gnucash::{
    CommodityRef, GcAddress, GcBillTerm, GcBusiness, GcOwner, GnuCashBook, OwnerKind, TermKind,
};

/// GnuCash's business records as Books keeps them. Empty for a book that has none.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct PlannedBusiness {
    /// The business's own details. A book without them has no business, and nothing else here
    /// holds anything.
    pub details: Option<PlannedDetails>,
    /// The accounts that hold what is owed, each `receivable` or `payable`.
    pub roles: Vec<(AccountId, &'static str)>,
    pub terms: Vec<PlannedTerms>,
    pub rates: Vec<PlannedTaxRate>,
    pub codes: Vec<PlannedTaxCode>,
    pub contacts: Vec<PlannedContact>,
    pub jobs: Vec<PlannedJob>,
    /// How each kind of number carries on from GnuCash's. A kind left out starts afresh.
    pub numbering: Vec<PlannedNumbering>,
    /// The series the numbers GnuCash gave are kept in, which give no more.
    pub closed_series: Vec<PlannedSeries>,
    /// Purchases first, so that a cost is there before the invoice that charges it on.
    pub documents: Vec<PlannedDocument>,
    pub allocations: Vec<PlannedAllocation>,
    /// Who each transaction is with.
    pub parties: HashMap<TransactionId, PartyId>,
    /// What GnuCash leaves open on each transaction with a part in a receivable or payable
    /// account. Checked once everything is written.
    pub expected_open: Vec<ExpectedOpen>,
}

/// The business's own details, from the book's Business options.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct PlannedDetails {
    pub name: String,
    /// Its lines, as they were typed.
    pub address: String,
    pub contact: String,
    pub phone: String,
    pub email: String,
    pub website: String,
    pub vat_id: String,
    pub tax_number: String,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct PlannedTerms {
    pub id: TermsId,
    pub name: String,
    pub terms: Terms,
    pub active: bool,
}

/// A rate of tax, from the lines of GnuCash's tax tables that share an account and a figure.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct PlannedTaxRate {
    pub id: TaxRateId,
    pub code: String,
    pub name: String,
    /// The account its tax is kept in, charged or paid: GnuCash has one for both.
    pub account: Option<AccountId>,
    /// What it is from each date on, the earliest first. None for a fixed amount, which Books
    /// keeps for the documents that charged it but cannot charge again.
    pub values: Vec<(TaxRateValueId, Date, Rate)>,
    pub active: bool,
}

/// One of GnuCash's tax tables.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct PlannedTaxCode {
    pub id: TaxCodeId,
    pub code: String,
    pub name: String,
    pub parts: Vec<(TaxCodePartId, TaxRateId)>,
    pub active: bool,
}

/// What a contact is to the business. GnuCash keeps a list for each.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ContactRole {
    Customer,
    Supplier,
    Employee,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct PlannedContact {
    pub id: PartyId,
    pub role: ContactRole,
    pub name: String,
    /// Its number in its role, unless another contact has the same.
    pub number: Option<String>,
    pub contact: String,
    pub email: String,
    pub phone: String,
    /// Its lines, as they were typed.
    pub address: String,
    pub delivery: String,
    /// Its currency, where that is not the book's.
    pub currency: Option<CommodityId>,
    pub terms: Option<TermsId>,
    pub tax_code: Option<TaxCodeId>,
    pub card_account: Option<AccountId>,
    pub prices_include_tax: bool,
    pub discount: Rate,
    /// In its currency's smallest units.
    pub credit_limit: Option<i64>,
    pub notes: String,
    pub active: bool,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct PlannedJob {
    pub id: JobId,
    pub contact: PartyId,
    pub number: Option<String>,
    pub name: String,
    pub reference: String,
    pub rate: Option<Exact>,
    pub open: bool,
}

/// How one kind of number carries on.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct PlannedNumbering {
    /// `invoice`, `bill`, `voucher`, `customer`, `supplier`, `employee` or `job`.
    pub kind: &'static str,
    /// GnuCash's format for it, as a pattern such as `INV-{number:5}`.
    pub pattern: String,
    /// One more than the highest GnuCash gave or anyone typed.
    pub first: u32,
}

/// A series that only holds the numbers GnuCash gave.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct PlannedSeries {
    pub id: SeriesId,
    pub kind: &'static str,
    pub name: &'static str,
    pub pattern: String,
}

/// An invoice, a bill, an expense voucher, or a credit for one of them.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct PlannedDocument {
    pub id: InvoiceId,
    /// `invoice`, `credit_note`, `bill`, `supplier_credit` or `voucher`.
    pub kind: &'static str,
    pub contact: PartyId,
    pub job: Option<JobId>,
    pub date: Date,
    pub currency: CommodityId,
    pub prices_include_tax: bool,
    pub terms: Option<TermsId>,
    /// GnuCash's number for it, for one that was posted. A draft has none.
    pub number: String,
    pub their_number: String,
    pub order_ref: String,
    /// What it says to whoever it is for.
    pub notes: String,
    /// What is kept about it.
    pub memo: String,
    pub net: i64,
    pub tax: i64,
    pub rounding: i64,
    pub total: i64,
    pub created_at: Timestamp,
    /// What posting it made, or `None` for a draft.
    pub posting: Option<PlannedPosting>,
    pub lines: Vec<PlannedLine>,
    /// Kept for a document that was posted.
    pub taxes: Vec<PlannedTax>,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct PlannedPosting {
    pub txn: TransactionId,
    /// The receivable or payable account.
    pub account: AccountId,
    pub series: SeriesId,
    pub due: Date,
    pub at: Timestamp,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct PlannedLine {
    pub id: InvoiceLineId,
    pub description: String,
    pub quantity: Exact,
    pub unit: String,
    pub price: Exact,
    pub discount: Rate,
    pub amount: i64,
    pub account: Option<AccountId>,
    pub tax_code: Option<TaxCodeId>,
    /// The day it was for, where that is neither the day the document was opened nor its own.
    pub served: Option<Date>,
    /// Paid by company card.
    pub card: bool,
    /// Who its cost is to be charged on to.
    pub charge_to: Option<PartyId>,
    /// The job that cost is charged on under.
    pub job: Option<JobId>,
    /// The bill's line whose cost this one charges on.
    pub charges: Option<InvoiceLineId>,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct PlannedTax {
    pub id: InvoiceTaxId,
    pub tax_code: TaxCodeId,
    pub tax_rate: TaxRateId,
    /// What it was charged at; nought for a fixed amount.
    pub rate: Rate,
    pub base: i64,
    pub amount: i64,
    pub account: Option<AccountId>,
}

/// Some of one transaction set against another: a payment against an invoice.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct PlannedAllocation {
    pub id: AllocationId,
    pub contact: PartyId,
    pub account: AccountId,
    pub debit: TransactionId,
    pub credit: TransactionId,
    pub amount: i64,
    pub date: Date,
}

/// What GnuCash leaves open on a transaction, debits positive.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ExpectedOpen {
    pub txn: TransactionId,
    pub account: AccountId,
    pub open: i64,
    /// How to name it: `Invoice 000004`, or what the transaction is for and when.
    pub label: String,
}

/// The book's ledger, as its business records are tied to it.
struct Ledger<'a> {
    book: &'a GnuCashBook,
    /// Every transaction planned, with when it was entered.
    transactions: &'a [(Transaction, Timestamp)],
    /// The accounts for what is owed, each with its role.
    roles: Vec<(AccountId, &'static str)>,
    /// The book's currency.
    base: usize,
    now: &'a ZonedDateTime,
}

impl Ledger<'_> {
    /// Whether an account is for what customers owe, or what suppliers and employees are owed.
    fn is_owed(&self, account: AccountId) -> bool {
        self.roles.iter().any(|(owed, _)| *owed == account)
    }
}

/// What GnuCash's records became, by their guids there.
#[derive(Default)]
struct Became {
    contacts: HashMap<GcOwner, PartyId>,
    jobs: HashMap<String, (JobId, GcOwner)>,
    terms: HashMap<String, TermsId>,
    tables: HashMap<String, TableBecame>,
}

/// Who something is for in the end: a job's customer or vendor, with the job.
#[derive(Clone, Copy)]
struct Whose {
    contact: PartyId,
    kind: OwnerKind,
    job: Option<JobId>,
}

impl Became {
    fn whose(&self, owner: &GcOwner) -> Option<Whose> {
        let (owner, job) = if owner.kind == OwnerKind::Job {
            let (job, owner) = self.jobs.get(&owner.guid)?;
            (owner, Some(*job))
        } else {
            (owner, None)
        };
        Some(Whose {
            contact: *self.contacts.get(owner)?,
            kind: owner.kind,
            job,
        })
    }
}

/// What GnuCash keeps of every contact, whatever its role.
struct Contact<'a> {
    kind: OwnerKind,
    guid: &'a str,
    id: &'a str,
    name: &'a str,
    address: &'a GcAddress,
    notes: &'a str,
    active: bool,
    currency: Option<&'a CommodityRef>,
}

impl Planner<'_> {
    /// What the book's business records become. A book with none has no business, unless its
    /// options name a company.
    pub(super) fn plan_business(
        &mut self,
        book: &GnuCashBook,
        book_name: &str,
        base: usize,
        transactions: &[(Transaction, Timestamp)],
        now: &ZonedDateTime,
    ) -> PlannedBusiness {
        let source = &book.business;
        self.notes.count("import.orders", source.orders);
        if source.is_empty() && option(source, "Company Name").is_empty() {
            return PlannedBusiness::default();
        }
        let ledger = Ledger {
            book,
            transactions,
            roles: self.roles_of(book),
            base,
            now,
        };
        let mut became = Became::default();
        let terms = self.plan_terms(source, &mut became);
        let taxes = self.plan_taxes(book, first_day(book, now.date()), &mut became);
        let contacts = self.plan_contacts(source, base, &mut became);
        let jobs = self.plan_jobs(source, &mut became);
        let documents = self.plan_documents(&ledger, &taxes, &became);
        let items = self.plan_lots(&ledger, &documents, &became);
        PlannedBusiness {
            details: Some(self.plan_details(source, book_name)),
            roles: ledger.roles,
            terms,
            rates: taxes.rates,
            codes: taxes.codes,
            contacts,
            jobs,
            numbering: numbering(source, &became),
            closed_series: documents.closed,
            documents: documents.planned,
            allocations: items.allocations,
            parties: items.parties,
            expected_open: items.open,
        }
    }

    /// GnuCash's receivable and payable accounts, each with its role. One that only groups
    /// others takes none, since nothing can be posted to it.
    fn roles_of(&self, book: &GnuCashBook) -> Vec<(AccountId, &'static str)> {
        let groups: HashSet<AccountId> = self
            .drafts
            .iter()
            .filter(|draft| draft.account.placeholder)
            .map(|draft| draft.account.id)
            .collect();
        book.accounts
            .iter()
            .filter_map(|account| {
                let role = match account.account_type.as_str() {
                    "RECEIVABLE" => "receivable",
                    "PAYABLE" => "payable",
                    _ => return None,
                };
                let (id, _) = self.account_ids.get(&account.guid)?;
                (!groups.contains(id)).then_some((*id, role))
            })
            .collect()
    }

    /// The business's details, from the book's options.
    fn plan_details(&mut self, source: &GcBusiness, book_name: &str) -> PlannedDetails {
        let given = tidy_text(option(source, "Company Name"), usize::MAX);
        let name = if given.is_empty() {
            self.notes.add(
                "import.business_details",
                "it has no name, so the book's own is used",
            );
            book_name.to_owned()
        } else {
            given
        };
        let fax = option(source, "Company Fax Number");
        if !fax.is_empty() {
            self.notes.add(
                "import.business_details",
                &format!("the fax number, {fax}, was left out"),
            );
        }
        let number = option(source, "Company ID");
        let (vat_id, tax_number) = if is_vat_id(number) {
            (number, "")
        } else {
            ("", number)
        };
        PlannedDetails {
            name,
            address: lines_of(option(source, "Company Address").lines()),
            contact: option(source, "Company Contact Person").to_owned(),
            phone: option(source, "Company Phone Number").to_owned(),
            email: option(source, "Company Email Address").to_owned(),
            website: option(source, "Company Website URL").to_owned(),
            vat_id: vat_id.to_owned(),
            tax_number: tax_number.to_owned(),
        }
    }

    /// GnuCash's terms. Posting a document froze a hidden copy of its terms. A copy that still
    /// says what they say is those terms; one that says something else is kept, no longer
    /// offered, for the documents that used it.
    fn plan_terms(&mut self, source: &GcBusiness, became: &mut Became) -> Vec<PlannedTerms> {
        let mut planned: Vec<PlannedTerms> = Vec::new();
        let name_of = |term: &GcBillTerm| {
            first_of(&[&term.name, &term.description]).unwrap_or_else(|| "Terms".to_owned())
        };
        for term in source.terms.iter().filter(|term| !term.hidden) {
            let (terms, changed) = terms_of(term);
            let name = name_of(term);
            if let Some(changed) = changed {
                self.notes
                    .add("import.terms", &format!("{name}: {changed}"));
            }
            let id = TermsId::from_uuid(self.ids.for_guid(&term.guid));
            became.terms.insert(term.guid.clone(), id);
            planned.push(PlannedTerms {
                id,
                name,
                terms,
                active: true,
            });
        }

        let used: HashSet<&str> = source
            .invoices
            .iter()
            .map(|invoice| &invoice.terms)
            .chain(source.customers.iter().map(|customer| &customer.terms))
            .chain(source.vendors.iter().map(|vendor| &vendor.terms))
            .filter_map(|terms| terms.as_deref())
            .collect();
        for copy in source
            .terms
            .iter()
            .filter(|term| term.hidden && used.contains(term.guid.as_str()))
        {
            let (terms, _) = terms_of(copy);
            let name = name_of(copy);
            let copied = copy
                .parent
                .as_ref()
                .and_then(|parent| became.terms.get(parent))
                .copied();
            let same = planned
                .iter()
                .find(|one| {
                    one.terms == terms
                        && (Some(one.id) == copied || (!one.active && one.name == name))
                })
                .map(|one| one.id);
            let id = same.unwrap_or_else(|| {
                let id = TermsId::from_uuid(self.ids.for_guid(&copy.guid));
                planned.push(PlannedTerms {
                    id,
                    name,
                    terms,
                    active: false,
                });
                id
            });
            became.terms.insert(copy.guid.clone(), id);
        }
        planned
    }

    /// GnuCash's customers, vendors and employees, each a contact of its own.
    fn plan_contacts(
        &mut self,
        source: &GcBusiness,
        base: usize,
        became: &mut Became,
    ) -> Vec<PlannedContact> {
        let kept = numbers_kept(
            source
                .customers
                .iter()
                .map(|one| (OwnerKind::Customer, &one.guid, &one.id, one.active))
                .chain(
                    source
                        .vendors
                        .iter()
                        .map(|one| (OwnerKind::Vendor, &one.guid, &one.id, one.active)),
                )
                .chain(
                    source
                        .employees
                        .iter()
                        .map(|one| (OwnerKind::Employee, &one.guid, &one.id, one.active)),
                ),
        );
        let default_code = |became: &Became, option_name: &str| {
            became
                .tables
                .get(option(source, option_name))
                .map(|table| table.code)
        };
        let code_of = |became: &Became, own: bool, table: Option<&String>, default| {
            if own {
                became.tables.get(table?).map(|table| table.code)
            } else {
                default
            }
        };
        let customers_code = default_code(became, "Default Customer TaxTable");
        let vendors_code = default_code(became, "Default Vendor TaxTable");

        let mut planned = Vec::new();
        for one in &source.customers {
            let mut extra = Vec::new();
            let ship = &one.ship_address;
            let delivery = delivery_of(&one.address, ship);
            if !delivery.is_empty() {
                for (what, text, main) in [
                    ("phone", &ship.phone, &one.address.phone),
                    ("fax", &ship.fax, &one.address.fax),
                    ("email", &ship.email, &one.address.email),
                ] {
                    if !text.trim().is_empty() && text.trim() != main.trim() {
                        extra.push(format!("Delivery {what}: {}", text.trim()));
                    }
                }
            }
            let mut contact = self.plan_contact(
                &Contact {
                    kind: OwnerKind::Customer,
                    guid: &one.guid,
                    id: &one.id,
                    name: &one.name,
                    address: &one.address,
                    notes: &one.notes,
                    active: one.active,
                    currency: one.currency.as_ref(),
                },
                extra,
                &kept,
                base,
                became,
            );
            contact.delivery = delivery;
            contact.terms = self.terms_named(one.terms.as_ref(), became);
            contact.tax_code = code_of(became, one.own_tax, one.tax_table.as_ref(), customers_code);
            contact.prices_include_tax = one.tax_included == "YES";
            let discount = Fraction::of(one.discount.unwrap_or(crate::gnucash::Rational::ZERO));
            if !discount.is_zero() {
                match discount
                    .hundredth()
                    .and_then(Fraction::to_rate)
                    .filter(|rate| rate.numerator() < rate.denominator())
                {
                    Some(rate) => contact.discount = rate,
                    None => self.notes.add(
                        "import.contacts",
                        &format!(
                            "{}: a discount of {}% was left out",
                            contact.name,
                            discount.to_text()
                        ),
                    ),
                }
            }
            let currency = one
                .currency
                .as_ref()
                .map_or(base, |currency| self.commodity(currency));
            contact.credit_limit = one
                .credit_limit
                .and_then(|limit| limit.to_minor_rounded(self.commodities[currency].places()))
                .filter(|limit| *limit > 0);
            planned.push(contact);
        }
        for one in &source.vendors {
            let mut contact = self.plan_contact(
                &Contact {
                    kind: OwnerKind::Vendor,
                    guid: &one.guid,
                    id: &one.id,
                    name: &one.name,
                    address: &one.address,
                    notes: &one.notes,
                    active: one.active,
                    currency: one.currency.as_ref(),
                },
                Vec::new(),
                &kept,
                base,
                became,
            );
            contact.terms = self.terms_named(one.terms.as_ref(), became);
            contact.tax_code = code_of(became, one.own_tax, one.tax_table.as_ref(), vendors_code);
            contact.prices_include_tax = one.tax_included == "YES";
            planned.push(contact);
        }
        for one in &source.employees {
            let mut extra = Vec::new();
            if !one.username.trim().is_empty() {
                extra.push(format!("Username: {}", one.username.trim()));
            }
            let rate = Fraction::of(one.rate.unwrap_or(crate::gnucash::Rational::ZERO));
            if !rate.is_zero() {
                extra.push(format!("Rate: {} an hour", rate.to_text()));
            }
            let name = first_of(&[&one.address.name, &one.username]).unwrap_or_default();
            let mut contact = self.plan_contact(
                &Contact {
                    kind: OwnerKind::Employee,
                    guid: &one.guid,
                    id: &one.id,
                    name: &name,
                    address: &one.address,
                    notes: "",
                    active: one.active,
                    currency: one.currency.as_ref(),
                },
                extra,
                &kept,
                base,
                became,
            );
            contact.card_account = one
                .card_account
                .as_ref()
                .and_then(|account| self.account_ids.get(account))
                .map(|(id, _)| *id);
            planned.push(contact);
        }
        planned
    }

    /// What every contact has, whatever its role. `extra` are lines for its notes.
    fn plan_contact(
        &mut self,
        one: &Contact<'_>,
        mut extra: Vec<String>,
        kept: &HashSet<GcOwner>,
        base: usize,
        became: &mut Became,
    ) -> PlannedContact {
        let given = first_of(&[one.name, &one.address.name]);
        let name = given
            .clone()
            .or_else(|| first_of(&[one.id]))
            .unwrap_or_else(|| "Unnamed".to_owned());
        if given.is_none() {
            self.notes
                .add("import.contacts", &format!("{name}: it had no name"));
        }
        let owner = GcOwner {
            kind: one.kind,
            guid: one.guid.to_owned(),
        };
        let mut number = Some(one.id.trim().to_owned()).filter(|id| !id.is_empty());
        if let Some(taken) = number.take_if(|_| !kept.contains(&owner)) {
            self.notes.add(
                "import.contacts",
                &format!("{name}: number {taken} was already another's"),
            );
            extra.insert(0, format!("Number in GnuCash: {taken}"));
        }
        if !one.address.fax.trim().is_empty() {
            extra.push(format!("Fax: {}", one.address.fax.trim()));
        }
        let id = PartyId::from_uuid(self.ids.for_guid(one.guid));
        became.contacts.insert(owner, id);
        let currency = one
            .currency
            .map(|currency| self.commodity(currency))
            .filter(|currency| *currency != base)
            .map(|currency| self.commodities[currency].id);
        PlannedContact {
            id,
            role: match one.kind {
                OwnerKind::Vendor => ContactRole::Supplier,
                OwnerKind::Employee => ContactRole::Employee,
                OwnerKind::Customer | OwnerKind::Job => ContactRole::Customer,
            },
            number,
            // Who to ask for, where that is not the contact itself.
            contact: first_of(&[&one.address.name])
                .filter(|who| who.to_lowercase() != name.to_lowercase())
                .unwrap_or_default(),
            name,
            email: one.address.email.trim().to_owned(),
            phone: one.address.phone.trim().to_owned(),
            address: lines_of(one.address.lines.iter().map(String::as_str)),
            delivery: String::new(),
            currency,
            terms: None,
            tax_code: None,
            card_account: None,
            prices_include_tax: false,
            discount: Rate::ZERO,
            credit_limit: None,
            notes: notes_with(one.notes, &extra),
            active: one.active,
        }
    }

    fn terms_named(&self, guid: Option<&String>, became: &Became) -> Option<TermsId> {
        became.terms.get(guid?).copied()
    }

    /// GnuCash's jobs, each with its customer or vendor.
    fn plan_jobs(&mut self, source: &GcBusiness, became: &mut Became) -> Vec<PlannedJob> {
        let kept = numbers_kept(
            source
                .jobs
                .iter()
                .map(|job| (OwnerKind::Job, &job.guid, &job.id, job.active)),
        );
        let mut planned = Vec::new();
        for job in &source.jobs {
            let name = first_of(&[&job.name, &job.reference, &job.id])
                .unwrap_or_else(|| "Unnamed".to_owned());
            let whose = job
                .owner
                .as_ref()
                .filter(|owner| owner.kind != OwnerKind::Job)
                .and_then(|owner| Some((owner.clone(), *became.contacts.get(owner)?)));
            let Some((owner, contact)) = whose else {
                self.notes.add(
                    "import.contacts",
                    &format!("job {name}: left out, since the file does not say whose it is"),
                );
                continue;
            };
            let mut number = Some(job.id.trim().to_owned()).filter(|id| !id.is_empty());
            let this = GcOwner {
                kind: OwnerKind::Job,
                guid: job.guid.clone(),
            };
            if let Some(taken) = number.take_if(|_| !kept.contains(&this)) {
                self.notes.add(
                    "import.contacts",
                    &format!("job {name}: number {taken} was already another's"),
                );
            }
            let id = JobId::from_uuid(self.ids.for_guid(&job.guid));
            became.jobs.insert(job.guid.clone(), (id, owner));
            planned.push(PlannedJob {
                id,
                contact,
                number,
                name,
                reference: job.reference.trim().to_owned(),
                rate: job
                    .rate
                    .map(Fraction::of)
                    .filter(|rate| !rate.is_zero() && !rate.is_negative())
                    .and_then(Fraction::to_exact),
                open: job.active,
            });
        }
        planned
    }

    /// An amount in words, such as `937.50`.
    fn money(&self, minor: i64, commodity: usize) -> String {
        let scale = Scale::new(self.commodities[commodity].places()).unwrap_or(Scale::ZERO);
        Amount::from_minor(minor).to_decimal(scale)
    }
}

/// One of the book's Business options, or nothing where it has none.
fn option<'a>(source: &'a GcBusiness, name: &str) -> &'a str {
    source.options.get(name).map_or("", |value| value.trim())
}

/// The first day of the first year anything in the book is dated, or else of this year.
fn first_day(book: &GnuCashBook, today: Date) -> Date {
    let invoices = book
        .business
        .invoices
        .iter()
        .flat_map(|invoice| [invoice.opened, invoice.posted]);
    book.transactions
        .iter()
        .map(|transaction| transaction.posted)
        .chain(invoices)
        .flatten()
        .min()
        .unwrap_or(today)
        .first_of_year()
}

/// The first text that says anything, on one line.
fn first_of(texts: &[&str]) -> Option<String> {
    texts
        .iter()
        .map(|text| tidy_text(text, usize::MAX))
        .find(|text| !text.is_empty())
}

/// An address's lines, without the empty ones.
fn lines_of<'a>(lines: impl Iterator<Item = &'a str>) -> String {
    lines
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

/// Where a customer's goods go: GnuCash's shipping address, its name first, where it has one
/// that is not its own address.
fn delivery_of(address: &GcAddress, ship: &GcAddress) -> String {
    let lines = lines_of(ship.lines.iter().map(String::as_str));
    if lines.is_empty() || lines == lines_of(address.lines.iter().map(String::as_str)) {
        return String::new();
    }
    lines_of([ship.name.as_str()].into_iter().chain(lines.lines()))
}

/// GnuCash's notes, with a line for each thing Books has no place of its own for.
fn notes_with(notes: &str, extra: &[String]) -> String {
    [notes.trim()]
        .into_iter()
        .chain(extra.iter().map(String::as_str))
        .filter(|text| !text.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

/// Whose numbers can be kept. GnuCash lets two have the same; Books does not, so it stays with
/// the one still in use, or else the first.
fn numbers_kept<'a>(
    all: impl Iterator<Item = (OwnerKind, &'a String, &'a String, bool)>,
) -> HashSet<GcOwner> {
    let mut all: Vec<_> = all.collect();
    all.sort_by_key(|(_, _, _, active)| !active);
    let mut taken = HashSet::new();
    all.into_iter()
        .filter(|(kind, _, id, _)| taken.insert((*kind, id.trim().to_lowercase())))
        .map(|(kind, guid, _, _)| GcOwner {
            kind,
            guid: guid.clone(),
        })
        .collect()
}

/// Whether a company's number looks like a VAT id: a country's two letters, then eight to
/// twelve letters and digits.
fn is_vat_id(number: &str) -> bool {
    let plain: Vec<u8> = number
        .bytes()
        .filter(|byte| !matches!(byte, b' ' | b'.' | b'-'))
        .collect();
    let (country, rest) = plain.split_at(plain.len().min(2));
    country.len() == 2
        && country.iter().all(u8::is_ascii_alphabetic)
        && (8..=12).contains(&rest.len())
        && rest.iter().all(u8::is_ascii_alphanumeric)
        && rest.iter().filter(|byte| byte.is_ascii_digit()).count() >= 7
}

/// GnuCash's terms as Books', with what had to be left out or brought within Books' limits.
fn terms_of(term: &GcBillTerm) -> (Terms, Option<&'static str>) {
    let within = |value: i64, least: i32, most: i32| {
        i32::try_from(value.clamp(i64::from(least), i64::from(most))).unwrap_or(least)
    };
    let (kind, due, cutoff) = match term.kind {
        TermKind::Days => (TermsKind::Days, within(term.due_days, 0, 3660), 0),
        TermKind::Proximo => (
            TermsKind::NextMonth,
            within(term.due_days, 1, 31),
            within(term.cutoff, -31, 31),
        ),
    };
    let moved = i64::from(due) != term.due_days
        || (kind == TermsKind::NextMonth && i64::from(cutoff) != term.cutoff);
    let changed = moved.then_some("its days were brought within what Books allows");
    let plain = Terms {
        kind,
        due,
        cutoff,
        discount_days: 0,
        discount: Rate::ZERO,
    };
    let Some(off) = term.discount.map(Fraction::of).filter(|off| !off.is_zero()) else {
        return (plain, changed);
    };
    off.hundredth()
        .and_then(Fraction::to_rate)
        .zip(i32::try_from(term.discount_days).ok())
        .and_then(|(off, days)| Terms::new(kind, due, cutoff, days, off).ok())
        .map_or(
            (plain, Some("its early-payment discount was left out")),
            |terms| (terms, changed),
        )
}

/// How each kind of number carries on: GnuCash's format for it, from one more than the highest
/// its counter gave or anyone typed. Credit notes shared their invoices' counter in GnuCash; in
/// Books they have a series of their own, which starts afresh.
fn numbering(source: &GcBusiness, became: &Became) -> Vec<PlannedNumbering> {
    let documents = |kind: OwnerKind| -> Vec<&str> {
        source
            .invoices
            .iter()
            .filter(|invoice| {
                invoice
                    .owner
                    .as_ref()
                    .and_then(|owner| became.whose(owner))
                    .is_some_and(|whose| whose.kind == kind)
            })
            .map(|invoice| invoice.id.as_str())
            .collect()
    };
    let kinds: [(&'static str, &str, Vec<&str>); 7] = [
        ("invoice", "gncInvoice", documents(OwnerKind::Customer)),
        ("bill", "gncBill", documents(OwnerKind::Vendor)),
        ("voucher", "gncExpVoucher", documents(OwnerKind::Employee)),
        (
            "customer",
            "gncCustomer",
            source.customers.iter().map(|one| one.id.as_str()).collect(),
        ),
        (
            "supplier",
            "gncVendor",
            source.vendors.iter().map(|one| one.id.as_str()).collect(),
        ),
        (
            "employee",
            "gncEmployee",
            source.employees.iter().map(|one| one.id.as_str()).collect(),
        ),
        (
            "job",
            "gncJob",
            source.jobs.iter().map(|one| one.id.as_str()).collect(),
        ),
    ];
    kinds
        .into_iter()
        .filter_map(|(kind, counter, ids)| {
            let last = source
                .counters
                .get(counter)
                .and_then(|last| u64::try_from(*last).ok())
                .filter(|last| *last > 0);
            let format = source
                .counter_formats
                .get(counter)
                .filter(|format| !format.trim().is_empty());
            if last.is_none() && format.is_none() && ids.is_empty() {
                return None;
            }
            let pattern = pattern_of(format.map_or(DEFAULT_FORMAT, String::as_str));
            // Someone may have typed `7` where GnuCash writes `000007`: both are the seventh.
            let any_width = Pattern::parse(&unpadded(&pattern)).ok();
            let highest = ids
                .iter()
                .filter_map(|id| any_width.as_ref()?.read(id.trim()))
                .chain(last)
                .filter(|number| *number < u64::from(u32::MAX))
                .max()
                .unwrap_or(0);
            Some(PlannedNumbering {
                kind,
                pattern,
                first: u32::try_from(highest + 1).unwrap_or(u32::MAX),
            })
        })
        .collect()
}

/// How GnuCash writes a number until it is told otherwise.
const DEFAULT_FORMAT: &str = "%.6li";

/// A counter's `printf` format, such as `INV-%05li`, as a pattern: `INV-{number:5}`. One that
/// is not a format for a whole number is written as GnuCash writes it: six digits.
fn pattern_of(format: &str) -> String {
    pattern_in(format).unwrap_or_else(|| "{number:6}".to_owned())
}

fn pattern_in(format: &str) -> Option<String> {
    let mut pattern = String::new();
    let mut numbers = 0;
    let mut rest = format.chars().peekable();
    while let Some(next) = rest.next() {
        match next {
            '{' | '}' => return None,
            '%' if rest.next_if_eq(&'%').is_some() => pattern.push('%'),
            '%' => {
                let mut zeros = false;
                while let Some(flag) =
                    rest.next_if(|flag| matches!(flag, '0' | '-' | '+' | ' ' | '#' | '\''))
                {
                    zeros |= flag == '0';
                }
                let width = figure_in(&mut rest);
                let precision = rest
                    .next_if_eq(&'.')
                    .is_some()
                    .then(|| figure_in(&mut rest));
                // How long a whole number is meant: `l`, `ll`, or Windows' `I64`.
                while rest
                    .next_if(|size| matches!(size, 'h' | 'l' | 'q' | 'j' | 'z' | 't' | 'L'))
                    .is_some()
                {}
                if rest.next_if_eq(&'I').is_some() {
                    figure_in(&mut rest);
                }
                rest.next_if(|kind| matches!(kind, 'd' | 'i' | 'u'))?;
                numbers += 1;
                let digits = precision
                    .unwrap_or(if zeros { width } else { 0 })
                    .min(Pattern::MAX_WIDTH);
                if digits > 1 {
                    pattern.push_str(&format!("{{number:{digits}}}"));
                } else {
                    pattern.push_str("{number}");
                }
            }
            other => pattern.push(other),
        }
    }
    (numbers == 1).then_some(pattern)
}

/// The pattern with its number at any width.
fn unpadded(pattern: &str) -> String {
    pattern
        .split_once("{number")
        .and_then(|(before, rest)| Some((before, rest.split_once('}')?.1)))
        .map_or_else(
            || pattern.to_owned(),
            |(before, after)| format!("{before}{{number}}{after}"),
        )
}

/// The whole number that comes next in a format, or nought where none does.
fn figure_in(rest: &mut Peekable<Chars<'_>>) -> usize {
    let mut figure = 0_usize;
    while let Some(digit) = rest.next_if(char::is_ascii_digit) {
        let digit = digit.to_digit(10).unwrap_or(0) as usize;
        figure = figure.saturating_mul(10).saturating_add(digit);
    }
    figure
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gnucash::Rational;

    #[test]
    fn a_counter_s_format_becomes_a_pattern() {
        let cases = [
            ("%.6li", "{number:6}"),
            ("INV-%05li", "INV-{number:5}"),
            ("%li", "{number}"),
            ("%.6lli/A", "{number:6}/A"),
            ("%.4I64i", "{number:4}"),
            ("100%%-%d", "100%-{number}"),
            // Padded with spaces, which a number is not written with.
            ("%5li", "{number}"),
            ("%020li", "{number:12}"),
            // Not formats for one whole number, so GnuCash uses its own.
            ("INV", "{number:6}"),
            ("%s", "{number:6}"),
            ("%li-%li", "{number:6}"),
            ("{%li}", "{number:6}"),
        ];
        for (format, pattern) in cases {
            assert_eq!(pattern_of(format), pattern, "{format}");
            Pattern::parse(&pattern_of(format)).unwrap();
        }
        assert_eq!(unpadded("INV-{number:5}/A"), "INV-{number}/A");
        assert_eq!(unpadded("{number}"), "{number}");
    }

    #[test]
    fn a_company_s_number_is_told_from_a_vat_id() {
        for number in [
            "DE123456789",
            "GB 123 4567 89",
            "ATU12345678",
            "NL123456789B01",
        ] {
            assert!(is_vat_id(number), "{number}");
        }
        for number in ["12-3456789", "", "DE12", "Company House 1234", "AB"] {
            assert!(!is_vat_id(number), "{number}");
        }
    }

    #[test]
    fn terms_keep_what_books_can_hold() {
        let term = |kind, due_days, discount_days, discount: &str, cutoff| GcBillTerm {
            guid: String::new(),
            name: String::new(),
            description: String::new(),
            hidden: false,
            parent: None,
            kind,
            due_days,
            discount_days,
            discount: Rational::from_figure(discount),
            cutoff,
        };
        let (terms, changed) = terms_of(&term(TermKind::Days, 14, 7, "2", 0));
        assert_eq!((terms.due, terms.discount_days, changed), (14, 7, None));
        assert_eq!(terms.discount, Rate::new(1, 50).unwrap());
        // A discount that outlasts the due date is none Books can offer.
        let (terms, changed) = terms_of(&term(TermKind::Days, 14, 30, "2", 0));
        assert_eq!((terms.due, terms.discount), (14, Rate::ZERO));
        assert!(changed.is_some());
        // A number of days with nothing off says nothing, and loses nothing.
        let (terms, changed) = terms_of(&term(TermKind::Days, 14, 30, "0", 0));
        assert_eq!((terms.discount_days, changed), (0, None));
        let (terms, changed) = terms_of(&term(TermKind::Proximo, 10, 0, "0", -3));
        assert_eq!((terms.kind, terms.cutoff), (TermsKind::NextMonth, -3));
        assert_eq!(changed, None);
        let (terms, changed) = terms_of(&term(TermKind::Proximo, 0, 0, "0", 40));
        assert_eq!((terms.due, terms.cutoff), (1, 31));
        assert!(changed.is_some());
    }
}
