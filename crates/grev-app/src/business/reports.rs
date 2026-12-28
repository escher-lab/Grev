//! The business reports: what is owed by how long it has waited, a contact's statement, sales
//! by customer and purchases by supplier, sales tax by jurisdiction, tax by code, job profit,
//! and the invoice journal.
//!
//! Each is worked out from the documents as they were kept when issued or entered, never worked
//! out again, and from the open items, so its figures agree with the Business screen's and with
//! each other's: a row of one adds up the rows of the report it opens. Every currency is added
//! up apart, the book's own first. Credit notes and suppliers' credits count against the rest.
//!
//! The reports about tax take documents by their tax point, the day tax fell due on them; the
//! rest by their own dates.

use std::cmp::Ordering;
use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet};

use grev_business::{Aged, Item, Owed, Pairing, open_amounts};
use grev_domain::{
    AccountId, Commodity, CommodityId, Date, DateRange, InvoiceId, PartyId, Preset, Rate, Scale,
    TaxCodeId, TaxRateId, YearStart,
};
use grev_store::{
    CodeAmount, DatedBy, InvoiceRow, InvoiceTaxRow, JobLineRow, JobRow, PartyRow, RolePart,
    TaxCodeRow, TaxRateRow,
};

use super::invoices::{corrupt, kind_of, link_of, money, summary_of, was_fixed};
use super::jobs::job_link;
use super::open_items::{OpenBook, names_of};
use crate::accounts::AccountIndex;
use crate::actions::parse_date;
use crate::api::{
    AgeingQuery, BusinessReportBody, BusinessReportKind, BusinessReportQuery, BusinessReportView,
    BusinessSort, ByContactGroup, ByContactReport, ByContactRow, CommodityView, ContactLink,
    InvoiceKind, InvoiceSide, JobProfitReport, JobProfitRow, JournalGroup, JournalReport,
    JournalRow, JournalTotals, JurisdictionRow, SalesTaxGroup, SalesTaxReport, ScheduleDay,
    StatementAccount, StatementLine, StatementReport, TaxByCodeGroup, TaxByCodeReport,
    TaxByCodeRow, TaxLink, UntaxedReason, UntaxedRef, UntaxedRow,
};
use crate::app::App;
use crate::error::AppError;
use crate::reports::preset_of;

/// A sum of smallest units as decimal text.
fn text(sum: i128, scale: Scale) -> String {
    let clamped = i64::try_from(sum).unwrap_or(if sum < 0 { i64::MIN } else { i64::MAX });
    money(clamped, scale)
}

/// What a document of a kind counts as: once, or against the rest where it credits another.
fn sign_of(kind: InvoiceKind) -> i128 {
    i128::from(kind.counts())
}

/// A query's reference, where one is given.
fn given(reference: &Option<String>) -> Option<&str> {
    reference
        .as_deref()
        .map(str::trim)
        .filter(|reference| !reference.is_empty())
}

fn read_date(text: &Option<String>) -> Result<Option<Date>, AppError> {
    given(text).map(parse_date).transpose()
}

/// The dates a query names: given outright, by name, or none. With `up_to_today`, a run of
/// dates by name ends today at the latest, so this year is the year so far.
fn dates_asked(
    query: &BusinessReportQuery,
    year: YearStart,
    today: Date,
    up_to_today: bool,
) -> Result<Option<DateRange>, AppError> {
    Ok(match (read_date(&query.from)?, read_date(&query.to)?) {
        (Some(from), Some(to)) => Some(DateRange::new(from, to)?),
        (None, Some(to)) => Some(DateRange {
            from: year.year_of(to).from.min(to),
            to,
        }),
        (Some(from), None) => Some(DateRange::new(from, today.max(from))?),
        (None, None) => query.preset.map(|preset| {
            let range = preset_of(preset).range(year, today);
            if up_to_today {
                DateRange {
                    from: range.from,
                    to: range.to.min(today).max(range.from),
                }
            } else {
                range
            }
        }),
    })
}

/// A tax code as a report names it.
pub(crate) fn code_link(code: &TaxCodeRow) -> TaxLink {
    TaxLink {
        id: code.id.to_string(),
        code: code.code.clone(),
        name: code.name.clone(),
    }
}

/// A rate, a jurisdiction, as a report names it.
pub(crate) fn rate_link(rate: &TaxRateRow) -> TaxLink {
    TaxLink {
        id: rate.id.to_string(),
        code: rate.code.clone(),
        name: rate.name.clone(),
    }
}

fn contact_link(party: PartyId, names: &HashMap<PartyId, String>) -> ContactLink {
    ContactLink {
        id: party.to_string(),
        name: names.get(&party).cloned().unwrap_or_default(),
    }
}

/// The currencies among `ids`, the book's own first and the rest by code.
fn currencies_in(
    index: &AccountIndex,
    base: CommodityId,
    ids: impl IntoIterator<Item = CommodityId>,
) -> Result<Vec<&Commodity>, AppError> {
    let mut seen: Vec<CommodityId> = ids.into_iter().collect();
    seen.sort();
    seen.dedup();
    let mut found = seen
        .into_iter()
        .map(|id| index.commodity(id))
        .collect::<Result<Vec<_>, _>>()?;
    found.sort_by(|a, b| (a.id != base, &a.code).cmp(&(b.id != base, &b.code)));
    Ok(found)
}

/// The tax point of a document: its date of supply, or its own date.
fn tax_point(invoice: &InvoiceRow) -> Date {
    invoice.supply_date.unwrap_or(invoice.date)
}

/// Why no tax was charged on a sale, as it is added up.
#[derive(Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
enum Untaxed {
    Exemption(String),
    Code(String, TaxCodeId),
    NoCode,
}

/// Why a sale under `code` to `party` on `on` charged no tax: the customer's exemption where
/// it held that day, or else the code, or that there was none.
fn untaxed_reason(party: Option<&PartyRow>, on: Date, code: Option<&TaxCodeRow>) -> Untaxed {
    if let Some(party) = party {
        let reason = party.exempt_reason.trim();
        if !reason.is_empty() && party.exempt_until.is_none_or(|until| on <= until) {
            return Untaxed::Exemption(reason.to_owned());
        }
    }
    match code {
        Some(code) => Untaxed::Code(code.code.to_lowercase(), code.id),
        None => Untaxed::NoCode,
    }
}

type CodesById = HashMap<TaxCodeId, TaxCodeRow>;
type PartiesById = HashMap<PartyId, PartyRow>;

/// What a business report reads of the documents in its dates, taken by `dated`.
struct Counted {
    documents: Vec<InvoiceRow>,
    /// The tax kept on each, in the order it was kept.
    taxes: Vec<(InvoiceId, InvoiceTaxRow)>,
    /// What each one's lines under each code came to.
    amounts: Vec<CodeAmount>,
}

/// One document's part under a tax code or a jurisdiction: what was taxed, and the tax.
#[derive(Clone, Copy, Default)]
struct Share {
    net: i64,
    tax: i64,
}

impl Counted {
    /// The codes tax was charged under on each document, each with what it was charged on.
    fn taxed_codes(&self) -> HashMap<(InvoiceId, TaxCodeId), i64> {
        let mut taxed = HashMap::new();
        for (invoice, tax) in &self.taxes {
            // The parts of a code all tax the same: what its lines came to before tax.
            taxed.entry((*invoice, tax.tax_code)).or_insert(tax.base);
        }
        taxed
    }

    /// Each document's part under `code`, at `rate`, or under `code` at any rate.
    fn shares(
        &self,
        code: Option<TaxCodeId>,
        rate: Option<TaxRateId>,
    ) -> HashMap<InvoiceId, Share> {
        let mut shares: HashMap<InvoiceId, Share> = HashMap::new();
        let mut based: HashSet<(InvoiceId, TaxCodeId)> = HashSet::new();
        for (invoice, tax) in &self.taxes {
            if code.is_some_and(|code| code != tax.tax_code)
                || rate.is_some_and(|rate| rate != tax.tax_rate)
            {
                continue;
            }
            let share = shares.entry(*invoice).or_default();
            share.tax += tax.amount;
            // By code, its parts share what they tax; by jurisdiction, each code taxed at it
            // adds what it taxes.
            if rate.is_some() || based.insert((*invoice, tax.tax_code)) {
                share.net += tax.base;
            }
        }
        // A code that charged nothing on a document taxed its lines at nought.
        if let (Some(code), None) = (code, rate) {
            for amount in &self.amounts {
                if amount.code == Some(code) && !shares.contains_key(&amount.invoice) {
                    shares.insert(
                        amount.invoice,
                        Share {
                            net: amount.amount,
                            tax: 0,
                        },
                    );
                }
            }
        }
        shares
    }

    /// What of each document is under no tax code.
    fn under_no_code(&self) -> HashMap<InvoiceId, Share> {
        let mut shares: HashMap<InvoiceId, Share> = HashMap::new();
        for amount in self.amounts.iter().filter(|amount| amount.code.is_none()) {
            shares.entry(amount.invoice).or_default().net += amount.amount;
        }
        shares
    }

    /// What of each sale no tax was charged on, and why, for each code that charged nothing.
    fn untaxed_sales(
        &self,
        codes: &CodesById,
        parties: &PartiesById,
    ) -> Result<Vec<(&InvoiceRow, Untaxed, i64)>, AppError> {
        let mut sales: HashMap<InvoiceId, &InvoiceRow> = HashMap::new();
        for document in &self.documents {
            if kind_of(document)?.side() == InvoiceSide::Sales {
                sales.insert(document.id, document);
            }
        }
        let taxed = self.taxed_codes();
        Ok(self
            .amounts
            .iter()
            .filter(|amount| {
                !amount
                    .code
                    .is_some_and(|code| taxed.contains_key(&(amount.invoice, code)))
            })
            .filter_map(|amount| {
                let document = *sales.get(&amount.invoice)?;
                let reason = untaxed_reason(
                    parties.get(&document.party),
                    tax_point(document),
                    amount.code.and_then(|code| codes.get(&code)),
                );
                Some((document, reason, amount.amount))
            })
            .collect())
    }
}

impl App {
    /// One of the business reports.
    pub fn business_report_view(
        &self,
        query: &BusinessReportQuery,
    ) -> Result<BusinessReportView, AppError> {
        let stored = self.book()?;
        let today = self.today(&ScheduleDay {
            today: query.today.clone(),
        })?;
        let index = AccountIndex::load(self.store.read())?;
        let base = index.commodity(stored.base_currency)?.clone();
        let year = stored.year_start;
        let report = query.report;

        let contact = given(&query.contact)
            .map(|reference| self.find_party(reference))
            .transpose()?;
        let tax_code = given(&query.tax_code)
            .map(|reference| self.stored_tax_code(reference))
            .transpose()?;
        let jurisdiction = given(&query.jurisdiction)
            .map(|reference| self.stored_tax_rate(reference))
            .transpose()?;
        let untaxed = query
            .untaxed
            .as_ref()
            .map(|asked| self.untaxed_asked(asked))
            .transpose()?;
        let job = given(&query.job)
            .map(|reference| self.find_job(reference))
            .transpose()?;

        let mut view = BusinessReportView {
            report,
            from: None,
            to: today.to_string(),
            today: today.to_string(),
            year_start: year.to_string(),
            currency: CommodityView::from(&base),
            basis: query.basis,
            sort: query.sort,
            contact: contact.as_ref().map(summary_of),
            side: query.side,
            tax_code: tax_code.as_ref().map(code_link),
            jurisdiction: jurisdiction.as_ref().map(rate_link),
            untaxed: untaxed.as_ref().map(|(_, shown)| shown.clone()),
            no_tax_code: query.no_tax_code,
            job: job.as_ref().map(job_link),
            body: BusinessReportBody::ChooseContact,
        };
        let mut span = |range: DateRange| {
            view.from = Some(range.from.to_string());
            view.to = range.to.to_string();
            range
        };

        let body = match report {
            BusinessReportKind::ReceivablesAgeing | BusinessReportKind::PayablesAgeing => {
                let on = match (read_date(&query.to)?, query.preset) {
                    (Some(to), _) => to,
                    (None, Some(preset)) => preset_of(preset).range(year, today).to.min(today),
                    (None, None) => today,
                };
                let side = if report == BusinessReportKind::ReceivablesAgeing {
                    InvoiceSide::Sales
                } else {
                    InvoiceSide::Purchases
                };
                view.side = Some(side);
                view.to = on.to_string();
                BusinessReportBody::Ageing(self.ageing_view(&AgeingQuery {
                    side,
                    on: Some(on.to_string()),
                    basis: query.basis,
                    sort: query.sort,
                })?)
            }
            BusinessReportKind::ContactStatement => {
                let range = span(
                    dates_asked(query, year, today, true)?
                        .unwrap_or_else(|| Preset::YearToDate.range(year, today)),
                );
                match &contact {
                    None => BusinessReportBody::ChooseContact,
                    Some(party) => {
                        let side = query.side.unwrap_or_else(|| side_of(party));
                        view.side = Some(side);
                        BusinessReportBody::Statement(
                            self.statement_report(party, side, range, &index, base.id)?,
                        )
                    }
                }
            }
            BusinessReportKind::SalesByCustomer | BusinessReportKind::PurchasesBySupplier => {
                let range = span(
                    dates_asked(query, year, today, false)?
                        .unwrap_or_else(|| Preset::ThisYear.range(year, today)),
                );
                let side = if report == BusinessReportKind::SalesByCustomer {
                    InvoiceSide::Sales
                } else {
                    InvoiceSide::Purchases
                };
                view.side = Some(side);
                BusinessReportBody::ByContact(
                    self.by_contact_report(side, range, query.sort, &index, base.id)?,
                )
            }
            BusinessReportKind::SalesTaxByJurisdiction => {
                let range = span(
                    dates_asked(query, year, today, false)?
                        .unwrap_or_else(|| Preset::ThisYear.range(year, today)),
                );
                BusinessReportBody::SalesTax(self.sales_tax_report(range, &index, base.id)?)
            }
            BusinessReportKind::TaxByCode => {
                let range = span(
                    dates_asked(query, year, today, false)?
                        .unwrap_or_else(|| Preset::ThisYear.range(year, today)),
                );
                BusinessReportBody::TaxByCode(self.tax_by_code_report(range, &index, base.id)?)
            }
            BusinessReportKind::JobProfit => {
                let asked = dates_asked(query, year, today, false)?;
                let (report, last) =
                    self.job_profit_report(asked, query.sort, base.id, base.scale)?;
                match asked {
                    Some(range) => {
                        span(range);
                    }
                    None => view.to = last.max(today).to_string(),
                }
                BusinessReportBody::JobProfit(report)
            }
            BusinessReportKind::InvoiceJournal => {
                let range = span(
                    dates_asked(query, year, today, false)?
                        .unwrap_or_else(|| Preset::ThisYear.range(year, today)),
                );
                BusinessReportBody::Journal(self.journal_report(
                    &Filters {
                        side: query.side,
                        contact: contact.as_ref().map(|party| party.id),
                        job: job.as_ref(),
                        code: tax_code.as_ref().map(|code| code.id),
                        rate: jurisdiction.as_ref().map(|rate| rate.id),
                        untaxed: untaxed.as_ref().map(|(reason, _)| reason),
                        no_code: query.no_tax_code,
                    },
                    range,
                    &index,
                    base.id,
                )?)
            }
        };
        view.body = body;
        Ok(view)
    }

    /// Why no tax was charged on the sales asked for: as they are added up, and as shown.
    fn untaxed_asked(&self, asked: &UntaxedRef) -> Result<(Untaxed, UntaxedReason), AppError> {
        Ok(match asked {
            UntaxedRef::Exemption { reason } => {
                let reason = reason.trim().to_owned();
                (
                    Untaxed::Exemption(reason.clone()),
                    UntaxedReason::Exemption { reason },
                )
            }
            UntaxedRef::Code { code } => {
                let code = self.stored_tax_code(code)?;
                (
                    Untaxed::Code(code.code.to_lowercase(), code.id),
                    UntaxedReason::Code {
                        code: code_link(&code),
                    },
                )
            }
            UntaxedRef::NoCode => (Untaxed::NoCode, UntaxedReason::NoCode),
        })
    }

    /// The book's tax codes and contacts by id, as what was not taxed is explained from them.
    fn codes_and_parties(&self) -> Result<(CodesById, PartiesById), AppError> {
        let read = self.store.read();
        let codes = read.tax_codes()?;
        let parties = read.parties()?;
        Ok((
            codes.into_iter().map(|code| (code.id, code)).collect(),
            parties.into_iter().map(|party| (party.id, party)).collect(),
        ))
    }

    /// What a business report reads of the documents dated in `range`, taken by `dated`.
    fn counted(&self, range: DateRange, dated: DatedBy) -> Result<Counted, AppError> {
        let read = self.store.read();
        Ok(Counted {
            documents: read.counted_documents(Some(range.from), range.to, dated)?,
            taxes: read.counted_taxes(Some(range.from), range.to, dated)?,
            amounts: read.counted_code_amounts(Some(range.from), range.to, dated)?,
        })
    }

    /// One contact's account on one side over `range`: what was owed before, each item with
    /// what was owed after it, what was owed at the end, and how long that had waited.
    fn statement_report(
        &self,
        party: &PartyRow,
        side: InvoiceSide,
        range: DateRange,
        index: &AccountIndex,
        base: CommodityId,
    ) -> Result<StatementReport, AppError> {
        // Only the contact's own items and allocations are read below.
        let book = self.open_book_of(party.id)?;
        let parts: Vec<&RolePart> = book
            .parts
            .iter()
            .filter(|part| {
                part.party == Some(party.id)
                    && part.date <= range.to
                    && book.side_of(part.account) == Some(side)
            })
            .collect();
        let items: Vec<Item> = parts
            .iter()
            .map(|part| Item {
                txn: part.txn,
                account: part.account,
                date: part.date,
                amount: part.quantity,
            })
            .collect();
        let pairings: Vec<Pairing> = book
            .allocations
            .iter()
            .filter(|allocation| allocation.party == party.id)
            .map(|allocation| Pairing {
                account: allocation.account,
                debit: allocation.debit,
                credit: allocation.credit,
                amount: allocation.amount,
            })
            .collect();
        let open = open_amounts(&items, &pairings, Some(range.to));

        let own = party.currency.unwrap_or(base);
        let mut accounts: Vec<AccountId> = parts.iter().map(|part| part.account).collect();
        accounts.sort();
        accounts.dedup();
        let mut keyed = Vec::with_capacity(accounts.len());
        for account in accounts {
            let commodity = index.commodity_of(account)?;
            let path = index.account_ref(account)?.path;
            keyed.push(((commodity.id != own, commodity.code.clone(), path), account));
        }
        keyed.sort();

        let mut statements = Vec::with_capacity(keyed.len());
        for (_, account) in keyed {
            let currency = index.commodity_of(account)?;
            let scale = currency.scale;
            let sign = book.sign(account);
            let mut before = 0_i128;
            let mut balance = 0_i128;
            let mut aged = Aged::default();
            let mut lines = Vec::new();
            for part in parts.iter().filter(|part| part.account == account) {
                let amount = i128::from(sign) * i128::from(part.quantity);
                let left = open.get(&(part.txn, part.account)).copied().unwrap_or(0);
                let owed = left.saturating_mul(sign);
                if owed != 0 {
                    aged.add(
                        range.to,
                        grev_business::AgeBasis::Due,
                        &Owed {
                            date: part.date,
                            due: book.due_of(part),
                            amount: owed,
                        },
                    );
                }
                if part.date < range.from {
                    before += amount;
                    balance = before;
                    continue;
                }
                balance += amount;
                lines.push(StatementLine {
                    transaction: part.txn.to_string(),
                    date: part.date.to_string(),
                    kind: book.kind_of(part),
                    invoice: book
                        .posted
                        .get(&part.txn)
                        .map(|posted| posted.invoice.to_string()),
                    number: book.number_of(part),
                    // Issuing and payments write whom a transaction is with as its
                    // description, which the statement says once already.
                    description: if part
                        .description
                        .trim()
                        .eq_ignore_ascii_case(party.name.trim())
                    {
                        String::new()
                    } else {
                        part.description.clone()
                    },
                    due: book.due_of(part).map(|due| due.to_string()),
                    amount: text(amount, scale),
                    balance: text(balance, scale),
                    open: money(owed, scale),
                });
            }
            statements.push(StatementAccount {
                account: index.account_ref(account)?,
                currency: CommodityView::from(currency),
                before: text(before, scale),
                lines,
                after: text(balance, scale),
                buckets: aged
                    .buckets
                    .iter()
                    .map(|bucket| money(*bucket, scale))
                    .collect(),
                credit: money(aged.credit, scale),
            });
        }
        Ok(StatementReport {
            contact: summary_of(party),
            side,
            accounts: statements,
        })
    }

    /// The documents of one side dated in `range`, added up by contact; for sales, with the
    /// costs marked to charge on to each customer and what is left after them.
    fn by_contact_report(
        &self,
        side: InvoiceSide,
        range: DateRange,
        sort: BusinessSort,
        index: &AccountIndex,
        base: CommodityId,
    ) -> Result<ByContactReport, AppError> {
        #[derive(Default)]
        struct Sums {
            documents: u32,
            net: i128,
            tax: i128,
            total: i128,
            costs: i128,
        }
        let read = self.store.read();
        let mut sums: HashMap<(CommodityId, PartyId), Sums> = HashMap::new();
        for document in read.counted_documents(Some(range.from), range.to, DatedBy::Date)? {
            let kind = kind_of(&document)?;
            if kind.side() != side {
                continue;
            }
            let sign = sign_of(kind);
            let sum = sums.entry((document.currency, document.party)).or_default();
            sum.documents += 1;
            sum.net += sign * i128::from(document.net);
            sum.tax += sign * i128::from(document.tax);
            sum.total += sign * i128::from(document.total);
        }
        let charging = side == InvoiceSide::Sales;
        if charging {
            // A bill whose prices include tax has its lines' nets worked out once.
            let mut nets: HashMap<InvoiceId, Vec<i64>> = HashMap::new();
            for cost in read.charged_costs(Some(range.from), range.to)? {
                let net = if cost.prices_include_tax {
                    if let Entry::Vacant(vacant) = nets.entry(cost.invoice) {
                        let bill = read.invoice(cost.invoice)?.ok_or_else(|| {
                            corrupt(format!("document {} is missing", cost.invoice))
                        })?;
                        let lines = read.invoice_lines(cost.invoice)?;
                        vacant.insert(self.work_out_document(&bill, &lines)?.figures.nets);
                    }
                    usize::try_from(cost.position)
                        .ok()
                        .and_then(|place| nets.get(&cost.invoice)?.get(place).copied())
                        .unwrap_or(cost.amount)
                } else {
                    cost.amount
                };
                let sign = if cost.kind == InvoiceKind::SupplierCredit.code() {
                    -1
                } else {
                    1
                };
                sums.entry((cost.currency, cost.party)).or_default().costs +=
                    sign * i128::from(net);
            }
        }

        let names = names_of(&read)?;
        let mut groups = Vec::new();
        for currency in currencies_in(index, base, sums.keys().map(|(currency, _)| *currency))? {
            let scale = currency.scale;
            let row = |contact: Option<ContactLink>, sum: &Sums| ByContactRow {
                contact,
                documents: sum.documents,
                net: text(sum.net, scale),
                tax: text(sum.tax, scale),
                total: text(sum.total, scale),
                costs: charging.then(|| text(sum.costs, scale)),
                margin: charging.then(|| text(sum.net - sum.costs, scale)),
            };
            let mut total = Sums::default();
            let mut rows: Vec<(String, i128, ByContactRow)> = Vec::new();
            for ((held, party), sum) in &sums {
                if *held != currency.id {
                    continue;
                }
                total.documents += sum.documents;
                total.net += sum.net;
                total.tax += sum.tax;
                total.total += sum.total;
                total.costs += sum.costs;
                let link = contact_link(*party, &names);
                rows.push((link.name.to_lowercase(), sum.total, row(Some(link), sum)));
            }
            rows.sort_by(|a, b| {
                let order = match sort {
                    BusinessSort::Total => b.1.cmp(&a.1),
                    BusinessSort::Name | BusinessSort::Oldest => Ordering::Equal,
                };
                order.then_with(|| a.0.cmp(&b.0))
            });
            groups.push(ByContactGroup {
                currency: CommodityView::from(currency),
                rows: rows.into_iter().map(|(_, _, row)| row).collect(),
                total: row(None, &total),
            });
        }
        Ok(ByContactReport { side, groups })
    }

    /// The tax charged on sales in `range`, by tax point, for each jurisdiction, with what was
    /// sold with no tax charged, by why.
    fn sales_tax_report(
        &self,
        range: DateRange,
        index: &AccountIndex,
        base: CommodityId,
    ) -> Result<SalesTaxReport, AppError> {
        #[derive(Default)]
        struct Jurisdiction {
            taxable: i128,
            tax: i128,
            documents: HashSet<InvoiceId>,
            rates: Vec<(i64, i64)>,
        }
        #[derive(Default)]
        struct Free {
            amount: i128,
            documents: HashSet<InvoiceId>,
        }
        let counted = self.counted(range, DatedBy::TaxPoint)?;
        let read = self.store.read();
        let mut documents: HashMap<InvoiceId, (&InvoiceRow, i128)> = HashMap::new();
        for document in &counted.documents {
            let kind = kind_of(document)?;
            if kind.side() == InvoiceSide::Sales {
                documents.insert(document.id, (document, sign_of(kind)));
            }
        }
        let rates: HashMap<TaxRateId, TaxRateRow> = read
            .tax_rates()?
            .into_iter()
            .map(|rate| (rate.id, rate))
            .collect();
        let (codes, parties) = self.codes_and_parties()?;

        let mut jurisdictions: HashMap<(CommodityId, TaxRateId), Jurisdiction> = HashMap::new();
        for (invoice, tax) in &counted.taxes {
            let Some((document, sign)) = documents.get(invoice) else {
                continue;
            };
            let jurisdiction = jurisdictions
                .entry((document.currency, tax.tax_rate))
                .or_default();
            jurisdiction.taxable += sign * i128::from(tax.base);
            jurisdiction.tax += sign * i128::from(tax.amount);
            jurisdiction.documents.insert(*invoice);
            if !was_fixed(tax) && !jurisdiction.rates.contains(&tax.rate) {
                jurisdiction.rates.push(tax.rate);
            }
        }
        let taxed = counted.taxed_codes();
        let mut taxable: HashMap<CommodityId, i128> = HashMap::new();
        for ((invoice, _), charged_on) in &taxed {
            if let Some((document, sign)) = documents.get(invoice) {
                *taxable.entry(document.currency).or_default() += sign * i128::from(*charged_on);
            }
        }
        let mut free: HashMap<(CommodityId, Untaxed), Free> = HashMap::new();
        for (document, reason, amount) in counted.untaxed_sales(&codes, &parties)? {
            let sum = free.entry((document.currency, reason)).or_default();
            sum.amount += sign_of(kind_of(document)?) * i128::from(amount);
            sum.documents.insert(document.id);
        }

        let held = jurisdictions
            .keys()
            .map(|(currency, _)| *currency)
            .chain(free.keys().map(|(currency, _)| *currency));
        let mut groups = Vec::new();
        for currency in currencies_in(index, base, held)? {
            let scale = currency.scale;
            let mut rows: Vec<(String, JurisdictionRow)> = Vec::new();
            let mut tax = 0_i128;
            for ((held, rate), sum) in &jurisdictions {
                if *held != currency.id {
                    continue;
                }
                let rate = rates
                    .get(rate)
                    .ok_or_else(|| corrupt(format!("tax rate {rate} is missing")))?;
                let mut kept = sum.rates.clone();
                kept.sort_by(|a, b| {
                    (i128::from(a.0) * i128::from(b.1)).cmp(&(i128::from(b.0) * i128::from(a.1)))
                });
                let percents = kept
                    .into_iter()
                    .map(|(num, den)| Ok(Rate::new(num, den)?.to_percent(Rate::MAX_PERCENT_PLACES)))
                    .collect::<Result<Vec<String>, AppError>>()?;
                tax += sum.tax;
                rows.push((
                    rate.code.to_lowercase(),
                    JurisdictionRow {
                        rate: rate_link(rate),
                        percents,
                        taxable: text(sum.taxable, scale),
                        tax: text(sum.tax, scale),
                        documents: u32::try_from(sum.documents.len()).unwrap_or(u32::MAX),
                    },
                ));
            }
            rows.sort_by(|a, b| a.0.cmp(&b.0));
            let mut untaxed: Vec<(&Untaxed, UntaxedRow)> = Vec::new();
            let mut untaxed_total = 0_i128;
            for ((held, reason), sum) in &free {
                if *held != currency.id {
                    continue;
                }
                untaxed_total += sum.amount;
                let shown = match reason {
                    Untaxed::Exemption(reason) => UntaxedReason::Exemption {
                        reason: reason.clone(),
                    },
                    Untaxed::Code(_, code) => UntaxedReason::Code {
                        code: code_link(
                            codes
                                .get(code)
                                .ok_or_else(|| corrupt(format!("tax code {code} is missing")))?,
                        ),
                    },
                    Untaxed::NoCode => UntaxedReason::NoCode,
                };
                untaxed.push((
                    reason,
                    UntaxedRow {
                        reason: shown,
                        amount: text(sum.amount, scale),
                        documents: u32::try_from(sum.documents.len()).unwrap_or(u32::MAX),
                    },
                ));
            }
            untaxed.sort_by(|a, b| a.0.cmp(b.0));
            let taxable = taxable.get(&currency.id).copied().unwrap_or(0);
            groups.push(SalesTaxGroup {
                currency: CommodityView::from(currency),
                jurisdictions: rows.into_iter().map(|(_, row)| row).collect(),
                untaxed: untaxed.into_iter().map(|(_, row)| row).collect(),
                taxable: text(taxable, scale),
                untaxed_total: text(untaxed_total, scale),
                sales: text(taxable + untaxed_total, scale),
                tax: text(tax, scale),
            });
        }
        Ok(SalesTaxReport { groups })
    }

    /// Sales and purchases in `range`, by tax point, under each tax code.
    fn tax_by_code_report(
        &self,
        range: DateRange,
        index: &AccountIndex,
        base: CommodityId,
    ) -> Result<TaxByCodeReport, AppError> {
        #[derive(Default)]
        struct Sums {
            sales_net: i128,
            sales_tax: i128,
            purchases_net: i128,
            purchases_tax: i128,
            reclaimed: i128,
        }
        impl Sums {
            fn absorb(&mut self, other: &Sums) {
                self.sales_net += other.sales_net;
                self.sales_tax += other.sales_tax;
                self.purchases_net += other.purchases_net;
                self.purchases_tax += other.purchases_tax;
                self.reclaimed += other.reclaimed;
            }
        }
        let counted = self.counted(range, DatedBy::TaxPoint)?;
        let read = self.store.read();
        let documents: HashMap<InvoiceId, (&InvoiceRow, InvoiceSide, i128)> = counted
            .documents
            .iter()
            .map(|document| {
                let kind = kind_of(document)?;
                Ok((document.id, (document, kind.side(), sign_of(kind))))
            })
            .collect::<Result<_, AppError>>()?;
        let codes: HashMap<TaxCodeId, TaxCodeRow> = read
            .tax_codes()?
            .into_iter()
            .map(|code| (code.id, code))
            .collect();

        let mut sums: HashMap<(CommodityId, Option<TaxCodeId>), Sums> = HashMap::new();
        let mut based: HashSet<(InvoiceId, TaxCodeId)> = HashSet::new();
        for (invoice, tax) in &counted.taxes {
            let Some((document, side, sign)) = documents.get(invoice) else {
                continue;
            };
            let sum = sums
                .entry((document.currency, Some(tax.tax_code)))
                .or_default();
            let net = if based.insert((*invoice, tax.tax_code)) {
                sign * i128::from(tax.base)
            } else {
                0
            };
            let amount = sign * i128::from(tax.amount);
            match side {
                InvoiceSide::Sales => {
                    sum.sales_net += net;
                    sum.sales_tax += amount;
                }
                InvoiceSide::Purchases => {
                    sum.purchases_net += net;
                    sum.purchases_tax += amount;
                    if tax.account.is_some() {
                        sum.reclaimed += amount;
                    }
                }
            }
        }
        for amount in &counted.amounts {
            let Some((document, side, sign)) = documents.get(&amount.invoice) else {
                continue;
            };
            if amount
                .code
                .is_some_and(|code| based.contains(&(amount.invoice, code)))
            {
                continue;
            }
            let sum = sums.entry((document.currency, amount.code)).or_default();
            let net = sign * i128::from(amount.amount);
            match side {
                InvoiceSide::Sales => sum.sales_net += net,
                InvoiceSide::Purchases => sum.purchases_net += net,
            }
        }

        let mut groups = Vec::new();
        for currency in currencies_in(index, base, sums.keys().map(|(currency, _)| *currency))? {
            let scale = currency.scale;
            let row = |code: Option<TaxLink>, total: bool, sum: &Sums| TaxByCodeRow {
                code,
                total,
                sales_net: text(sum.sales_net, scale),
                sales_tax: text(sum.sales_tax, scale),
                purchases_net: text(sum.purchases_net, scale),
                purchases_tax: text(sum.purchases_tax, scale),
                reclaimed: text(sum.reclaimed, scale),
            };
            let mut total = Sums::default();
            let mut rows: Vec<((bool, String), TaxByCodeRow)> = Vec::new();
            for ((held, code), sum) in &sums {
                if *held != currency.id {
                    continue;
                }
                total.absorb(sum);
                match code {
                    Some(code) => {
                        let code = codes
                            .get(code)
                            .ok_or_else(|| corrupt(format!("tax code {code} is missing")))?;
                        rows.push((
                            (false, code.code.to_lowercase()),
                            row(Some(code_link(code)), false, sum),
                        ));
                    }
                    None => rows.push(((true, String::new()), row(None, false, sum))),
                }
            }
            rows.sort_by(|a, b| a.0.cmp(&b.0));
            groups.push(TaxByCodeGroup {
                currency: CommodityView::from(currency),
                rows: rows.into_iter().map(|(_, row)| row).collect(),
                total: row(None, true, &total),
            });
        }
        Ok(TaxByCodeReport { groups })
    }

    /// What each job earned and cost on documents dated in `range`, or on all of them, in the
    /// book's currency; and the latest day any of its documents is dated.
    fn job_profit_report(
        &self,
        range: Option<DateRange>,
        sort: BusinessSort,
        base: CommodityId,
        scale: Scale,
    ) -> Result<(JobProfitReport, Date), AppError> {
        let read = self.store.read();
        let jobs: Vec<JobRow> = read.jobs()?;
        let lines: Vec<JobLineRow> = read
            .job_lines(None)?
            .into_iter()
            .filter(|line| {
                range
                    .as_ref()
                    .is_none_or(|range| range.from <= line.date && line.date <= range.to)
            })
            .collect();
        let last = lines
            .iter()
            .map(|line| line.date)
            .max()
            .unwrap_or(Date::constant(1970, 1, 1));
        let sums = self.job_sums(&lines, base)?;
        let names = names_of(&read)?;
        let mut other: HashSet<InvoiceId> = HashSet::new();
        let (mut income, mut costs) = (0_i128, 0_i128);
        let mut rows: Vec<((String, String), i128, JobProfitRow)> = Vec::new();
        for job in &jobs {
            let sum = sums.get(&job.id);
            if range.is_some() && sum.is_none() {
                continue;
            }
            let (earned, cost) = sum.map_or((0, 0), |sum| (sum.income, sum.costs));
            if let Some(sum) = sum {
                other.extend(sum.other_currencies.iter().copied());
            }
            income += earned;
            costs += cost;
            rows.push((
                (
                    job.number.clone().unwrap_or_default().to_lowercase(),
                    job.name.to_lowercase(),
                ),
                earned,
                JobProfitRow {
                    job: Some(job_link(job)),
                    contact: Some(contact_link(job.party, &names)),
                    open: job.open,
                    income: text(earned, scale),
                    costs: text(cost, scale),
                    margin: text(earned - cost, scale),
                },
            ));
        }
        rows.sort_by(|a, b| {
            let order = match sort {
                BusinessSort::Total => b.1.cmp(&a.1),
                BusinessSort::Name | BusinessSort::Oldest => Ordering::Equal,
            };
            order.then_with(|| a.0.cmp(&b.0))
        });
        Ok((
            JobProfitReport {
                rows: rows.into_iter().map(|(_, _, row)| row).collect(),
                total: JobProfitRow {
                    job: None,
                    contact: None,
                    open: false,
                    income: text(income, scale),
                    costs: text(costs, scale),
                    margin: text(income - costs, scale),
                },
                other_currencies: u32::try_from(other.len()).unwrap_or(u32::MAX),
            },
            last,
        ))
    }

    /// Every document in `range` that `filters` let through, with what of each was settled and
    /// still open at the end of the last day.
    fn journal_report(
        &self,
        filters: &Filters<'_>,
        range: DateRange,
        index: &AccountIndex,
        base: CommodityId,
    ) -> Result<JournalReport, AppError> {
        #[derive(Default)]
        struct Sums {
            documents: u32,
            net: i128,
            tax: i128,
            total: i128,
            settled: i128,
            open: i128,
        }
        let by_tax = filters.no_code
            || filters.code.is_some()
            || filters.rate.is_some()
            || filters.untaxed.is_some();
        let dated = if by_tax {
            DatedBy::TaxPoint
        } else {
            DatedBy::Date
        };
        let read = self.store.read();
        let (documents, shares) = if by_tax {
            let counted = self.counted(range, dated)?;
            let shares = match filters.untaxed {
                None if filters.no_code => counted.under_no_code(),
                None => counted.shares(filters.code, filters.rate),
                Some(asked) => {
                    let (codes, parties) = self.codes_and_parties()?;
                    let mut shares: HashMap<InvoiceId, Share> = HashMap::new();
                    for (document, reason, amount) in counted.untaxed_sales(&codes, &parties)? {
                        if reason == *asked {
                            shares.entry(document.id).or_default().net += amount;
                        }
                    }
                    shares
                }
            };
            (counted.documents, Some(shares))
        } else {
            (
                read.counted_documents(Some(range.from), range.to, dated)?,
                None,
            )
        };
        let of_job: Option<HashSet<InvoiceId>> = filters
            .job
            .map(|job| -> Result<HashSet<InvoiceId>, AppError> {
                Ok(read
                    .job_lines(Some(job.id))?
                    .into_iter()
                    .map(|line| line.invoice)
                    .collect())
            })
            .transpose()?;
        let book: std::sync::Arc<OpenBook> = self.open_book()?;
        let open = book.open_at(Some(range.to));
        let names = names_of(&read)?;

        let mut rows: HashMap<CommodityId, (Vec<JournalRow>, Sums)> = HashMap::new();
        for document in &documents {
            let kind = kind_of(document)?;
            if filters.side.is_some_and(|side| side != kind.side())
                || filters.contact.is_some_and(|party| party != document.party)
                || of_job
                    .as_ref()
                    .is_some_and(|of_job| !of_job.contains(&document.id))
            {
                continue;
            }
            let (net, tax, total) = match &shares {
                Some(shares) => match shares.get(&document.id) {
                    Some(share) => (
                        i128::from(share.net),
                        i128::from(share.tax),
                        i128::from(document.total),
                    ),
                    None => continue,
                },
                None => (
                    i128::from(document.net),
                    i128::from(document.tax),
                    i128::from(document.total),
                ),
            };
            let sign = sign_of(kind);
            // What is open on the document's own item, read the way it is owed; it is in the
            // document's currency, as its account is. What is not, of its own total, was
            // settled, whether against payments or credits, or paid by card.
            let left = match (document.txn, document.account) {
                (Some(txn), Some(account)) => {
                    let left = open.get(&(txn, account)).copied().unwrap_or(0);
                    i128::from(left.saturating_mul(book.sign(account)))
                }
                _ => 0,
            };
            let whole = sign * i128::from(document.total);
            let scale = index.commodity(document.currency)?.scale;
            let (list, sum) = rows.entry(document.currency).or_default();
            sum.documents += 1;
            sum.net += sign * net;
            sum.tax += sign * tax;
            sum.total += sign * total;
            sum.settled += whole - left;
            sum.open += left;
            list.push(JournalRow {
                invoice: link_of(index, document)?,
                contact: contact_link(document.party, &names),
                tax_point: tax_point(document).to_string(),
                net: text(sign * net, scale),
                tax: text(sign * tax, scale),
                total: text(sign * total, scale),
                settled: text(whole - left, scale),
                open: text(left, scale),
            });
        }
        let mut groups = Vec::new();
        for currency in currencies_in(index, base, rows.keys().copied())? {
            let scale = currency.scale;
            let Some((list, sum)) = rows.remove(&currency.id) else {
                continue;
            };
            groups.push(JournalGroup {
                currency: CommodityView::from(currency),
                rows: list,
                total: JournalTotals {
                    documents: sum.documents,
                    net: text(sum.net, scale),
                    tax: text(sum.tax, scale),
                    total: text(sum.total, scale),
                    settled: text(sum.settled, scale),
                    open: text(sum.open, scale),
                },
            });
        }
        Ok(JournalReport { by_tax, groups })
    }
}

/// What the journal lists: documents of one side, with one contact, for one job, taxed under
/// one code or at one rate, not taxed for one reason, or under no code.
struct Filters<'a> {
    side: Option<InvoiceSide>,
    contact: Option<PartyId>,
    job: Option<&'a JobRow>,
    code: Option<TaxCodeId>,
    rate: Option<TaxRateId>,
    untaxed: Option<&'a Untaxed>,
    no_code: bool,
}

/// The side a contact's statement shows unless asked: what they owe, where they are a customer,
/// or else what they are owed.
pub(crate) fn side_of(party: &PartyRow) -> InvoiceSide {
    if party.customer || !(party.supplier || party.employee) {
        InvoiceSide::Sales
    } else {
        InvoiceSide::Purchases
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_credit_counts_against_the_rest() {
        assert_eq!(sign_of(InvoiceKind::Invoice), 1);
        assert_eq!(sign_of(InvoiceKind::CreditNote), -1);
        assert_eq!(sign_of(InvoiceKind::Bill), 1);
        assert_eq!(sign_of(InvoiceKind::SupplierCredit), -1);
        assert_eq!(sign_of(InvoiceKind::Voucher), 1);
    }

    #[test]
    fn sums_too_large_to_keep_are_written_at_the_limit() {
        assert_eq!(
            text(i128::MAX, Scale::new(2).unwrap()),
            money(i64::MAX, Scale::new(2).unwrap())
        );
        assert_eq!(text(-15, Scale::new(2).unwrap()), "-0.15");
    }
}
