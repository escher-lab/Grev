//! Issuing an invoice or credit note, entering a bill, supplier's credit or expense voucher,
//! cancelling an invoice, taking a bill back to a draft, and marking a document as sent.
//!
//! Issuing is one change set. It writes the transaction and its splits, the tax kept and the
//! snapshot of both sides first, and the document's own row after them, so that undo, which
//! replays a change set backwards, frees the transaction before deleting it. A number is one
//! more than the highest given in its series and year, so undoing an issue gives its number
//! back, and the next issue takes it again: no gap can arise.

use grev_business::{Pattern, TaxPart, share_out};
use grev_domain::{
    AccountId, AllocationId, Amount, CommodityId, Date, InvoiceId, InvoiceLineId, InvoiceSentId,
    InvoiceSnapshotId, InvoiceTaxId, Price, Rate, ReconcileState, Rounding, SeriesId, Split,
    SplitId, Transaction, TransactionId,
};
use grev_store::{
    AllocationRow, BusinessRow, InvoiceLineRow, InvoiceRow, InvoiceSentRow, InvoiceSnapshotRow,
    InvoiceTaxRow, PartyRow, StoreError, Writer,
};
use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use super::details::NewOwed;
use super::einvoice::profile_of;
use super::invoices::{Worked, has_role, kind_of, money, state_of};
use crate::accounts::AccountIndex;
use crate::actions::{parse_date, validate};
use crate::api::{
    AccountRef, CancelInvoice, CommandResult, CommodityView, Created, ErrorReport, InvoiceKind,
    InvoiceLink, InvoiceRef, InvoiceSide, InvoiceState, IssueInvoice, IssuePreview, IssuedInvoice,
    MarkSent, PostingLine,
};
use crate::app::{App, Done, commands};
use crate::error::AppError;

/// Everything issuing a document will write, worked out before anything is.
pub(crate) struct IssuePlan {
    /// The document as it will be once issued.
    pub(crate) invoice: InvoiceRow,
    /// The account for what is owed that it makes, where the book has none in its currency yet.
    pub(crate) new_account: Option<NewOwed>,
    pub(crate) transaction: Transaction,
    pub(crate) taxes: Vec<InvoiceTaxRow>,
    pub(crate) snapshot: InvoiceSnapshotRow,
    /// A credit's allocation against what it credits.
    pub(crate) allocation: Option<AllocationRow>,
    /// The latest of its series and year, where that is dated after it.
    pub(crate) dated_before: Option<InvoiceRow>,
    /// The rate it is posted at, where one is needed.
    pub(crate) rate: Option<Price>,
    /// The link to the document a bill was entered from.
    pub(crate) link: Option<grev_domain::DocumentLinkId>,
}

/// What issuing a document is told beyond the document and its lines.
#[derive(Clone, Copy, Default)]
pub(crate) struct Told<'a> {
    /// The rate typed, where it posts to an account in another currency.
    pub(crate) rate: Option<&'a str>,
    /// Its contact, where they are made in the same change set and not yet written.
    pub(crate) party: Option<&'a PartyRow>,
    /// The numbers other documents take in the same change set.
    pub(crate) taken: &'a [Taken],
    /// The accounts for what is owed other documents make in the same change set.
    pub(crate) planned: &'a [NewOwed],
    /// The invoice it credits the whole of, to be taxed as that was.
    pub(crate) whole_of: Option<&'a InvoiceRow>,
}

/// A number given in a change set not yet written, so that the next one given in it follows.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Taken {
    pub(crate) series: SeriesId,
    pub(crate) year: i32,
    pub(crate) seq: i64,
}

impl Taken {
    /// The number a planned document takes, where it has one.
    pub(crate) fn of(invoice: &InvoiceRow) -> Option<Taken> {
        match (invoice.series, invoice.year, invoice.seq) {
            (Some(series), Some(year), Some(seq)) => Some(Taken { series, year, seq }),
            _ => None,
        }
    }
}

/// The number a document takes: its series, year and place, the number as written, and the
/// latest of its series and year where that is dated after it.
pub(crate) struct Numbered {
    pub(crate) series: SeriesId,
    pub(crate) year: i32,
    pub(crate) seq: i64,
    pub(crate) number: String,
    pub(crate) dated_before: Option<InvoiceRow>,
}

/// Everything issuing a quote will write: it posts nothing.
pub(crate) struct QuotePlan {
    pub(crate) invoice: InvoiceRow,
    pub(crate) taxes: Vec<InvoiceTaxRow>,
    pub(crate) snapshot: InvoiceSnapshotRow,
}

/// Who one side of a document was, as it is kept with the document. What was added after the
/// first documents were issued reads as empty from theirs.
#[derive(Serialize, Deserialize, Default, Clone, PartialEq, Eq, Debug)]
#[serde(default)]
pub(crate) struct SideSnapshot {
    pub(crate) name: String,
    pub(crate) lines: String,
    pub(crate) postcode: String,
    pub(crate) city: String,
    pub(crate) region: String,
    pub(crate) country: String,
    pub(crate) contact: String,
    pub(crate) email: String,
    pub(crate) phone: String,
    pub(crate) website: String,
    pub(crate) vat_id: String,
    pub(crate) tax_number: String,
    pub(crate) registration: String,
    pub(crate) sales_tax_permit: String,
    pub(crate) endpoint_scheme: String,
    pub(crate) endpoint_id: String,
    pub(crate) iban: String,
    pub(crate) bic: String,
    /// How to pay, in words: the business's own.
    pub(crate) payment_words: String,
    pub(crate) number: String,
    /// The language the document is written in: the contact's, or else the business's.
    pub(crate) language: String,
    /// Where the contact has goods delivered, where that is somewhere of its own: the street
    /// lines, postcode, town, region and country. The business's side leaves it empty.
    pub(crate) delivery_lines: String,
    pub(crate) delivery_postcode: String,
    pub(crate) delivery_city: String,
    pub(crate) delivery_region: String,
    pub(crate) delivery_country: String,
}

impl SideSnapshot {
    pub(crate) fn of_business(business: &BusinessRow) -> Self {
        SideSnapshot {
            name: business.name.clone(),
            lines: business.address.lines.clone(),
            postcode: business.address.postcode.clone(),
            city: business.address.city.clone(),
            region: business.address.region.clone(),
            country: business.address.country.clone(),
            contact: business.contact.clone(),
            email: business.email.clone(),
            phone: business.phone.clone(),
            website: business.website.clone(),
            vat_id: business.vat_id.clone(),
            tax_number: business.tax_number.clone(),
            registration: business.registration.clone(),
            sales_tax_permit: business.sales_tax_permit.clone(),
            endpoint_scheme: String::new(),
            endpoint_id: String::new(),
            iban: business.iban.clone(),
            bic: business.bic.clone(),
            payment_words: business.payment_words.clone(),
            number: String::new(),
            language: business.language.clone(),
            ..SideSnapshot::default()
        }
    }

    pub(crate) fn of_party(party: &PartyRow, role: &str, business: &BusinessRow) -> Self {
        let number = match role {
            "customer" => party.customer_number.clone(),
            "supplier" => party.supplier_number.clone(),
            _ => party.employee_number.clone(),
        };
        let language = if party.language.trim().is_empty() {
            business.language.clone()
        } else {
            party.language.clone()
        };
        SideSnapshot {
            name: party.name.clone(),
            lines: party.address.lines.clone(),
            postcode: party.address.postcode.clone(),
            city: party.address.city.clone(),
            region: party.address.region.clone(),
            country: party.address.country.clone(),
            contact: party.contact.clone(),
            email: party.email.clone(),
            phone: party.phone.clone(),
            website: String::new(),
            vat_id: party.vat_id.clone(),
            tax_number: party.tax_number.clone(),
            registration: party.registration.clone(),
            sales_tax_permit: String::new(),
            endpoint_scheme: party.endpoint_scheme.clone(),
            endpoint_id: party.endpoint_id.clone(),
            iban: party.iban.clone(),
            bic: party.bic.clone(),
            payment_words: String::new(),
            number: number.unwrap_or_default(),
            language,
            delivery_lines: party.delivery.lines.clone(),
            delivery_postcode: party.delivery.postcode.clone(),
            delivery_city: party.delivery.city.clone(),
            delivery_region: party.delivery.region.clone(),
            delivery_country: party.delivery.country.clone(),
        }
    }
}

/// One part of the transaction being put together: an account, the value in the document's
/// currency, and a memo.
struct Posting {
    account: AccountId,
    value: i128,
    memo: String,
}

/// Adds `value` to the posting to `account`, or a new posting after the others.
fn post(postings: &mut Vec<Posting>, account: AccountId, value: i128, memo: &str) {
    match postings
        .iter_mut()
        .find(|posting| posting.account == account)
    {
        Some(posting) => {
            posting.value += value;
            if posting.memo != memo {
                posting.memo.clear();
            }
        }
        None => postings.push(Posting {
            account,
            value,
            memo: memo.to_owned(),
        }),
    }
}

/// Puts the tax kept when a document was issued in place of what its lines come to at the same
/// rates. Where a code no longer has a rate it was taxed at, which only happens where the tax
/// kept cannot say what its rates were, the figures stay as they are worked out.
fn tax_as_kept(
    worked: &mut Worked,
    issued: &InvoiceRow,
    kept: &[InvoiceTaxRow],
) -> Result<(), AppError> {
    let place_of = |row: &InvoiceTaxRow| {
        let code = (worked.taxed.codes.iter()).position(|code| code.id == row.tax_code)?;
        let part =
            (worked.taxed.parts[code].iter()).position(|(rate, _)| rate.id == row.tax_rate)?;
        Some((code, part))
    };
    let Some(places) = kept.iter().map(place_of).collect::<Option<Vec<_>>>() else {
        return Ok(());
    };
    worked.figures.taxes.clear();
    worked.assessed.clear();
    for (row, (code, part)) in kept.iter().zip(places) {
        // The tax the buyer works out is beside the document's own.
        let parts = if worked.taxed.codes[code].self_assessed {
            &mut worked.assessed
        } else {
            &mut worked.figures.taxes
        };
        // Row by row, since a rate can have been charged at two values.
        parts.push(TaxPart {
            code,
            part,
            rate: Rate::new(row.rate.0, row.rate.1)?,
            base: row.base,
            amount: row.amount,
        });
    }
    worked.figures.tax = issued.tax;
    worked.figures.rounding = issued.rounding;
    worked.figures.total = issued.total;
    worked.missing = None;
    Ok(())
}

/// Writes what a plan says, in the order undo needs.
pub(crate) fn write_issue(
    writer: &Writer<'_>,
    plan: &IssuePlan,
    entered_at: Timestamp,
) -> Result<(), StoreError> {
    if let Some(account) = &plan.new_account {
        account.write(writer)?;
    }
    writer.insert_transaction_with(&plan.transaction, entered_at, plan.invoice.party)?;
    if let (Some(document), Some(link)) = (plan.invoice.document, plan.link) {
        writer.link_document(link, document, plan.transaction.id)?;
    }
    for tax in &plan.taxes {
        writer.insert_invoice_tax(plan.invoice.id, tax)?;
    }
    writer.insert_invoice_snapshot(&plan.snapshot)?;
    writer.update_invoice(&plan.invoice)?;
    if let Some(allocation) = &plan.allocation {
        writer.insert_allocation(allocation)?;
    }
    Ok(())
}

impl App {
    /// Works out everything issuing or entering a draft would write, refusing it while
    /// anything it needs is missing, so that no number goes to a document that cannot be
    /// posted.
    pub(crate) fn plan_issue(
        &self,
        invoice: &InvoiceRow,
        lines: &[InvoiceLineRow],
        typed_rate: Option<&str>,
        now: Timestamp,
    ) -> Result<IssuePlan, AppError> {
        let told = Told {
            rate: typed_rate,
            ..Told::default()
        };
        self.plan_issue_told(invoice, lines, now, &told)
    }

    /// What issuing anything needs first: the business set up, a line, and a contact with the
    /// document's role.
    fn issue_basics(
        &self,
        invoice: &InvoiceRow,
        lines: &[InvoiceLineRow],
        given: Option<&PartyRow>,
    ) -> Result<(BusinessRow, PartyRow), AppError> {
        let kind = kind_of(invoice)?;
        let read = self.store.read();
        let business = read.business()?.ok_or(AppError::BusinessNotSetUp)?;
        if lines.is_empty() {
            return Err(AppError::InvoiceNoLines);
        }
        let party = match given {
            Some(party) => party.clone(),
            None => read
                .party(invoice.party)?
                .ok_or_else(|| AppError::ContactNotFound {
                    reference: invoice.party.to_string(),
                })?,
        };
        if !has_role(&party, kind.role()) {
            return Err(AppError::InvoiceContact {
                name: party.name.clone(),
                role: kind.role(),
            });
        }
        Ok((business, party))
    }

    /// A document's figures for issuing: every tax code with a rate on its tax point, and
    /// offered on its side. One that credits the whole of an invoice is taxed as that was, to
    /// the cent: one from GnuCash may have been taxed by other rules, or a fixed amount.
    fn issue_figures(
        &self,
        invoice: &InvoiceRow,
        lines: &[InvoiceLineRow],
        whole_of: Option<&InvoiceRow>,
    ) -> Result<Worked, AppError> {
        let kind = kind_of(invoice)?;
        let mut worked = self.work_out_document(invoice, lines)?;
        if let Some(credited) = whole_of {
            let kept = self.store.read().invoice_taxes(credited.id)?;
            tax_as_kept(&mut worked, credited, &kept)?;
        }
        if let Some(problem) = worked.missing {
            return Err(problem);
        }
        for (place, code) in worked.line_codes.iter().enumerate() {
            let Some(code) = code else { continue };
            let code = &worked.taxed.codes[*code];
            let offered = match kind.side() {
                InvoiceSide::Sales => code.sales,
                InvoiceSide::Purchases => code.purchases,
            };
            if !offered {
                return Err(AppError::InvoiceLine {
                    line: line_number(place),
                    why: "tax_side",
                });
            }
        }
        Ok(worked)
    }

    /// The next number of a kind of document, on its date: one more than the highest its
    /// series has given that year, or than any given in the change set being planned, or the
    /// series' first.
    pub(crate) fn next_number(
        &self,
        series_kind: &str,
        date: Date,
        taken: &[Taken],
    ) -> Result<Numbered, AppError> {
        let read = self.store.read();
        let series = read
            .active_series(series_kind)?
            .ok_or_else(|| AppError::SeriesNotFound {
                reference: series_kind.to_owned(),
            })?;
        let pattern = Pattern::parse(&series.pattern)?;
        let year = if series.yearly {
            i32::from(date.year())
        } else {
            0
        };
        let latest = read.latest_in_series(series.id, year)?;
        let first = series.first.max(1);
        let highest = latest
            .as_ref()
            .and_then(|latest| latest.seq)
            .into_iter()
            .chain(
                taken
                    .iter()
                    .filter(|given| given.series == series.id && given.year == year)
                    .map(|given| given.seq),
            )
            .max();
        let seq = highest.map_or(first, |highest| (highest + 1).max(first));
        let number = pattern.format(date.year(), u64::try_from(seq).unwrap_or(u64::MAX));
        Ok(Numbered {
            series: series.id,
            year,
            seq,
            number,
            dated_before: latest.filter(|latest| latest.date > date),
        })
    }

    /// As [`App::plan_issue`], told more than the document says.
    pub(crate) fn plan_issue_told(
        &self,
        invoice: &InvoiceRow,
        lines: &[InvoiceLineRow],
        now: Timestamp,
        told: &Told<'_>,
    ) -> Result<IssuePlan, AppError> {
        let kind = kind_of(invoice)?;
        if !kind.posts() {
            return Err(AppError::InvoiceKindWrong {
                wanted: "an invoice, credit note, bill or voucher",
                kind: kind.code(),
            });
        }
        let (business, party) = self.issue_basics(invoice, lines, told.party)?;
        let read = self.store.read();
        let mut index = AccountIndex::load(read)?;
        let currency = index.commodity(invoice.currency)?.clone();
        for (place, line) in lines.iter().enumerate() {
            if line.account.is_none() {
                return Err(AppError::InvoiceLine {
                    line: line_number(place),
                    why: "account",
                });
            }
        }
        let worked = self.issue_figures(invoice, lines, told.whole_of)?;

        // What it credits, and the account its total goes to: a credit's is what it credits'.
        let credited = match invoice.credits {
            Some(id) => {
                let credited = read.invoice(id)?.ok_or(AppError::InvoiceCredits)?;
                if kind.credits() != Some(kind_of(&credited)?)
                    || state_of(&credited)? != InvoiceState::Issued
                    || credited.party != invoice.party
                {
                    return Err(AppError::InvoiceCredits);
                }
                // In another currency, it could not be set against it.
                if credited.currency != invoice.currency {
                    return Err(AppError::InvoiceCreditCurrency {
                        number: credited.number,
                        wanted: index.commodity(credited.currency)?.code.clone(),
                        currency: currency.code,
                    });
                }
                Some(credited)
            }
            None => None,
        };
        let role = kind.account_role();
        let (owed, new_account) = match credited.as_ref().and_then(|credited| credited.account) {
            Some(account) => (account, None),
            None => self.owed_account_or_new(
                &mut index,
                role,
                &currency,
                Some(invoice.party),
                told.planned,
            )?,
        };

        // For a contact who takes e-invoices, everything their format needs, before a number
        // goes to a document that could not be sent.
        if matches!(kind, InvoiceKind::Invoice | InvoiceKind::CreditNote)
            && let Some(profile) = profile_of(party.document_format.trim())
        {
            self.einvoice_of(invoice, lines, Some(&party), profile)?;
        }

        // Its number: kept, for a bill taken back to a draft and entered again; otherwise one
        // more than the highest its series has given this year, or the series' first. A number
        // GnuCash gave has no place in its series' count, and keeps none.
        let (series, year, seq, number, dated_before) = match invoice.series {
            Some(series) if !invoice.number.is_empty() => (
                series,
                invoice.year,
                invoice.seq,
                invoice.number.clone(),
                None,
            ),
            _ => {
                let numbered = self.next_number(kind.series(), invoice.date, told.taken)?;
                (
                    numbered.series,
                    Some(numbered.year),
                    Some(numbered.seq),
                    numbered.number,
                    numbered.dated_before,
                )
            }
        };
        let due = self.due_of(invoice)?;

        // The postings, in the document's currency, before any is converted.
        let figures = &worked.figures;
        let sign = i128::from(kind.owed_sign());
        let scale = currency.scale;
        let mut postings: Vec<Posting> = Vec::new();
        let mut taxes: Vec<InvoiceTaxRow> = Vec::new();
        // Tax that is part of a purchase's cost goes to its lines, shared by their nets.
        let mut extra_cost: Vec<i64> = vec![0; lines.len()];
        let mut line_tax: Vec<i64> = vec![0; lines.len()];
        for part in &figures.taxes {
            let code = &worked.taxed.codes[part.code];
            if code.self_assessed {
                continue;
            }
            let (rate, _) = &worked.taxed.parts[part.code][part.part];
            let members: Vec<usize> = (0..lines.len())
                .filter(|place| worked.line_codes[*place] == Some(part.code))
                .collect();
            let weights: Vec<i64> = members.iter().map(|place| figures.nets[*place]).collect();
            let shares = share_out(part.amount, &weights).unwrap_or_default();
            for (place, share) in members.iter().zip(&shares) {
                line_tax[*place] += share;
            }
            let account = match kind.side() {
                InvoiceSide::Sales => {
                    Some(
                        rate.sales_account
                            .ok_or_else(|| AppError::TaxAccountRequired {
                                code: rate.code.clone(),
                                side: "sales",
                            })?,
                    )
                }
                InvoiceSide::Purchases if code.recoverable => Some(
                    rate.purchases_account
                        .ok_or_else(|| AppError::TaxAccountRequired {
                            code: rate.code.clone(),
                            side: "purchases",
                        })?,
                ),
                InvoiceSide::Purchases => {
                    for (place, share) in members.iter().zip(&shares) {
                        extra_cost[*place] += share;
                    }
                    None
                }
            };
            if let Some(account) = account
                && part.amount != 0
            {
                post(
                    &mut postings,
                    account,
                    -sign * i128::from(part.amount),
                    &format!("{} {}", rate.code, rate.name),
                );
            }
            taxes.push(InvoiceTaxRow {
                id: InvoiceTaxId::from_uuid(self.environment.new_uuid()),
                position: i64::try_from(taxes.len()).unwrap_or(i64::MAX),
                tax_code: code.id,
                tax_rate: rate.id,
                rate: (part.rate.numerator(), part.rate.denominator()),
                base: part.base,
                amount: part.amount,
                account,
            });
        }
        // Tax the buyer works out is owed and reclaimed at once: on both sides.
        for part in &worked.assessed {
            let code = &worked.taxed.codes[part.code];
            let (rate, _) = &worked.taxed.parts[part.code][part.part];
            let reclaimed = rate
                .purchases_account
                .ok_or_else(|| AppError::TaxAccountRequired {
                    code: rate.code.clone(),
                    side: "purchases",
                })?;
            let owed_tax = rate
                .sales_account
                .ok_or_else(|| AppError::TaxAccountRequired {
                    code: rate.code.clone(),
                    side: "sales",
                })?;
            if part.amount != 0 {
                let memo = format!("{} {}", rate.code, rate.name);
                post(
                    &mut postings,
                    reclaimed,
                    -sign * i128::from(part.amount),
                    &memo,
                );
                post(
                    &mut postings,
                    owed_tax,
                    sign * i128::from(part.amount),
                    &memo,
                );
            }
            taxes.push(InvoiceTaxRow {
                id: InvoiceTaxId::from_uuid(self.environment.new_uuid()),
                position: i64::try_from(taxes.len()).unwrap_or(i64::MAX),
                tax_code: code.id,
                tax_rate: rate.id,
                rate: (part.rate.numerator(), part.rate.denominator()),
                base: part.base,
                amount: part.amount,
                account: Some(reclaimed),
            });
        }
        // Each line's net, and its share of tax that is part of its cost, to its account.
        let mut line_postings: Vec<Posting> = Vec::new();
        for (place, line) in lines.iter().enumerate() {
            let account = line.account.expect("checked above");
            let value = -sign * i128::from(figures.nets[place] + extra_cost[place]);
            post(&mut line_postings, account, value, &line.description);
        }
        // Lines paid by company card are owed to the card, not to the employee.
        let mut card_total = 0_i128;
        if kind == InvoiceKind::Voucher {
            for (place, line) in lines.iter().enumerate() {
                if line.card {
                    card_total += i128::from(figures.nets[place] + line_tax[place]);
                }
            }
        }
        // Rounding goes to the business's rounding account, or else to the largest line.
        if figures.rounding != 0 {
            let largest = line_postings
                .iter()
                .max_by_key(|posting| posting.value.unsigned_abs())
                .map(|posting| posting.account);
            let account = business.rounding_account.or(largest);
            if let Some(account) = account {
                post(
                    &mut line_postings,
                    account,
                    -sign * i128::from(figures.rounding),
                    "",
                );
            }
        }
        let total = i128::from(figures.total);
        let mut all: Vec<Posting> = Vec::new();
        post(&mut all, owed, sign * (total - card_total), "");
        if card_total != 0 {
            let card = party.card_account.ok_or_else(|| {
                let place = lines.iter().position(|line| line.card).unwrap_or(0);
                AppError::InvoiceLine {
                    line: line_number(place),
                    why: "card",
                }
            })?;
            post(&mut all, card, sign * card_total, "");
        }
        all.extend(line_postings);
        all.extend(postings);

        // Each posting in its account's own currency: at one rate, for one other currency.
        let others: Vec<CommodityId> = {
            let mut others = Vec::new();
            for posting in &all {
                let commodity = index.commodity_of(posting.account)?.id;
                if commodity != currency.id && !others.contains(&commodity) {
                    others.push(commodity);
                }
            }
            others
        };
        let rate = match others.as_slice() {
            [] => None,
            [other] => {
                let other = index.commodity(*other)?.clone();
                match told.rate {
                    Some(text) if !text.trim().is_empty() => {
                        Some(Price::parse_decimal(text.trim())?)
                    }
                    _ => match invoice.rate {
                        Some((num, den)) => Some(Price::new(num, den)?),
                        None => {
                            let rates = self.rates(&index, &other)?;
                            Some(
                                rates
                                    .rate(currency.id, invoice.date)
                                    .map(|rate| rate.price)
                                    .ok_or_else(|| AppError::InvoiceRate {
                                        from: currency.code.clone(),
                                        to: other.code.clone(),
                                        date: invoice.date.to_string(),
                                    })?,
                            )
                        }
                    },
                }
            }
            [first, second, ..] => {
                return Err(AppError::InvoiceRate {
                    from: index.commodity(*first)?.code.clone(),
                    to: index.commodity(*second)?.code.clone(),
                    date: invoice.date.to_string(),
                });
            }
        };
        let mut splits = Vec::with_capacity(all.len());
        for (place, posting) in all.iter().enumerate() {
            // The total's part is kept even at nought, so the transaction always has a split.
            if posting.value == 0 && place > 0 {
                continue;
            }
            let value = Amount::from_minor(
                i64::try_from(posting.value).map_err(|_| grev_business::FiguresError::TooLarge)?,
            );
            let commodity = index.commodity_of(posting.account)?;
            let quantity = if commodity.id == currency.id {
                value
            } else {
                let price = rate.expect("a rate for each other currency");
                price.value_of(value, scale, commodity.scale, Rounding::HalfAwayFromZero)?
            };
            splits.push(Split {
                id: SplitId::from_uuid(self.environment.new_uuid()),
                account: posting.account,
                value,
                quantity,
                memo: posting.memo.clone(),
                action: String::new(),
                reconcile: ReconcileState::Unreconciled,
            });
        }
        let transaction = Transaction {
            id: TransactionId::from_uuid(self.environment.new_uuid()),
            post_date: invoice.date,
            currency: currency.id,
            description: party.name.clone(),
            number: Some(number.clone()),
            notes: String::new(),
            splits,
        };
        validate(&transaction, &index, &currency, &[])?;

        // A credit is allocated against what it credits, and takes from what is open on it: never
        // more than all of that, nor the other way. What is open on a document that came to less
        // than nothing is below nothing, and so is a credit of it.
        let allocation = match &credited {
            Some(credited) if figures.total != 0 => {
                let open = self.open_on(credited)?;
                let credit = figures.total;
                let other_way = credit.signum() * open.signum() < 0;
                if other_way || credit.abs() > open.abs() {
                    let scale = index.commodity(credited.currency)?.scale;
                    return Err(AppError::InvoiceCreditExceeds {
                        number: credited.number.clone(),
                        credit: money(credit, scale),
                        open: money(open, scale),
                        why: if other_way { "way" } else { "more" },
                    });
                }
                let credited_txn = credited.txn.ok_or(AppError::InvoiceCredits)?;
                // The one that holds a debit in the account, and the one that holds a credit.
                let (debit, credit_txn) = if kind.owed_sign() * credit > 0 {
                    (transaction.id, credited_txn)
                } else {
                    (credited_txn, transaction.id)
                };
                Some(AllocationRow {
                    id: AllocationId::from_uuid(self.environment.new_uuid()),
                    party: invoice.party,
                    account: owed,
                    debit,
                    credit: credit_txn,
                    amount: credit.abs(),
                    date: invoice.date.max(credited.date),
                })
            }
            _ => None,
        };

        let snapshot = self.snapshot_of(invoice, &business, &party)?;
        let issued = InvoiceRow {
            state: InvoiceState::Issued.code().to_owned(),
            account: Some(owed),
            txn: Some(transaction.id),
            series: Some(series),
            year,
            seq,
            number,
            due_date: Some(due),
            net: figures.net,
            tax: figures.tax,
            rounding: figures.rounding,
            total: figures.total,
            rate: rate.map(|price| (price.numerator(), price.denominator())),
            issued_at: Some(now),
            ..invoice.clone()
        };
        let link = invoice
            .document
            .map(|_| grev_domain::DocumentLinkId::from_uuid(self.environment.new_uuid()));
        Ok(IssuePlan {
            invoice: issued,
            new_account,
            transaction,
            taxes,
            snapshot,
            allocation,
            dated_before,
            rate,
            link,
        })
    }

    /// Issues an invoice or credit note.
    pub(crate) fn issue_invoice(&mut self, request: IssueInvoice) -> Result<Done, AppError> {
        self.post_document(&request, true)
    }

    /// Enters a bill, a supplier's credit or an expense voucher.
    pub(crate) fn post_bill(&mut self, request: IssueInvoice) -> Result<Done, AppError> {
        self.post_document(&request, false)
    }

    fn post_document(&mut self, request: &IssueInvoice, sales: bool) -> Result<Done, AppError> {
        let invoice = self.find_invoice(&request.id)?;
        let kind = kind_of(&invoice)?;
        // A quote issued is sent, and posts nothing.
        if sales && kind == InvoiceKind::Quote {
            return self.issue_quote(&InvoiceRef {
                id: invoice.id.to_string(),
            });
        }
        if (kind.side() == InvoiceSide::Sales) != sales {
            return Err(if sales {
                AppError::InvoiceKindWrong {
                    wanted: "an invoice or credit note",
                    kind: "sales",
                }
            } else {
                AppError::InvoiceKindWrong {
                    wanted: "a bill, a supplier's credit or a voucher",
                    kind: "purchases",
                }
            });
        }
        if state_of(&invoice)? != InvoiceState::Draft {
            return Err(AppError::InvoiceNotDraft {
                number: invoice.number.clone(),
            });
        }
        let lines = self.store.read().invoice_lines(invoice.id)?;
        let now = self.environment.now();
        let plan = self.plan_issue(&invoice, &lines, request.rate.as_deref(), now)?;
        let detail = self.document_detail(&plan.invoice)?;
        let command = if sales {
            commands::INVOICE_ISSUE
        } else {
            commands::BILL_POST
        };
        let new = self.change(command, &detail);
        let entered_at = new.stamp.at;
        let committed = self
            .store
            .write(&new, |writer| write_issue(writer, &plan, entered_at))?;
        let issued = IssuedInvoice {
            id: plan.invoice.id.to_string(),
            number: plan.invoice.number.clone(),
            transaction: plan.transaction.id.to_string(),
        };
        let result = if sales {
            CommandResult::InvoiceIssued(issued)
        } else {
            CommandResult::BillPosted(issued)
        };
        Ok((result, committed.change_set, committed.tables))
    }

    /// Cancels an issued invoice: issues a credit note for all of it, allocated against it,
    /// and marks it cancelled, in one change set.
    pub(crate) fn cancel_invoice(&mut self, request: CancelInvoice) -> Result<Done, AppError> {
        let invoice = self.find_invoice(&request.id)?;
        if kind_of(&invoice)? != InvoiceKind::Invoice {
            return Err(AppError::InvoiceKindWrong {
                wanted: "an invoice",
                kind: "invoice",
            });
        }
        if state_of(&invoice)? != InvoiceState::Issued {
            return Err(match state_of(&invoice)? {
                InvoiceState::Draft => AppError::InvoiceNotIssued,
                _ => AppError::InvoiceCreditExceeds {
                    number: invoice.number.clone(),
                    credit: money(invoice.total, self.scale_of(invoice.currency)?),
                    open: money(0, self.scale_of(invoice.currency)?),
                    why: "more",
                },
            });
        }
        let date = match &request.date {
            Some(text) if !text.trim().is_empty() => parse_date(text)?,
            _ => self.local_today(),
        };
        let read = self.store.read();
        let lines: Vec<InvoiceLineRow> = read
            .invoice_lines(invoice.id)?
            .into_iter()
            .map(|line| InvoiceLineRow {
                id: InvoiceLineId::from_uuid(self.environment.new_uuid()),
                // Cancelling the invoice frees the costs it charged on; its credit note charges
                // none.
                charges: None,
                charge_to: None,
                ..line
            })
            .collect();
        let now = self.environment.now();
        // Taxed at the rates the invoice was, so that it is undone exactly, but on its own day, so
        // that a month whose tax has been filed stays as it was.
        let credit = InvoiceRow {
            id: InvoiceId::from_uuid(self.environment.new_uuid()),
            kind: InvoiceKind::CreditNote.code().to_owned(),
            state: InvoiceState::Draft.code().to_owned(),
            date,
            supply_date: None,
            due_date: None,
            account: None,
            txn: None,
            series: None,
            year: None,
            seq: None,
            number: String::new(),
            their_number: String::new(),
            notes: String::new(),
            memo: String::new(),
            credits: Some(invoice.id),
            document: None,
            created_at: now,
            issued_at: None,
            quote: None,
            schedule: None,
            repeat_issues: false,
            ..invoice.clone()
        };
        let told = Told {
            whole_of: Some(&invoice),
            ..Told::default()
        };
        let plan = self.plan_issue_told(&credit, &lines, now, &told)?;
        let cancelled = InvoiceRow {
            state: InvoiceState::Cancelled.code().to_owned(),
            ..invoice.clone()
        };
        let detail = self.document_detail(&invoice)?;
        let new = self.change(commands::INVOICE_CANCEL, &detail);
        let entered_at = new.stamp.at;
        let committed = self.store.write(&new, |writer| {
            writer.insert_invoice(&credit)?;
            writer.put_invoice_lines(credit.id, &lines)?;
            write_issue(writer, &plan, entered_at)?;
            writer.update_invoice(&cancelled)
        })?;
        Ok((
            CommandResult::InvoiceCancelled(IssuedInvoice {
                id: plan.invoice.id.to_string(),
                number: plan.invoice.number.clone(),
                transaction: plan.transaction.id.to_string(),
            }),
            committed.change_set,
            committed.tables,
        ))
    }

    /// Takes an entered bill, supplier's credit or voucher back to a draft, while nothing is
    /// allocated to it. It keeps its number, and takes it again when entered.
    pub(crate) fn reopen_bill(&mut self, request: &InvoiceRef) -> Result<Done, AppError> {
        let invoice = self.find_invoice(&request.id)?;
        if kind_of(&invoice)?.side() != InvoiceSide::Purchases {
            return Err(AppError::InvoiceKindWrong {
                wanted: "a bill, a supplier's credit or a voucher",
                kind: "purchases",
            });
        }
        if state_of(&invoice)? != InvoiceState::Issued {
            return Err(AppError::InvoiceNotIssued);
        }
        let (Some(txn), Some(account)) = (invoice.txn, invoice.account) else {
            return Err(AppError::InvoiceNotIssued);
        };
        if self.store.read().allocated_to(txn, account)? != 0 {
            return Err(AppError::BillAllocated {
                number: invoice.number.clone(),
            });
        }
        // A cost an invoice charges on stays as it was charged.
        if let Some(charging) = self.store.read().charging_lines_of(invoice.id)?.first() {
            return Err(AppError::BillCharged {
                number: charging.number.clone(),
                draft: state_of(charging)? == InvoiceState::Draft,
            });
        }
        // Entering kept the due date its terms gave; a draft lets its terms say again, and keeps
        // only a date typed otherwise.
        let by_terms = self.due_of(&InvoiceRow {
            due_date: None,
            ..invoice.clone()
        })?;
        let draft = InvoiceRow {
            state: InvoiceState::Draft.code().to_owned(),
            account: None,
            txn: None,
            rate: None,
            issued_at: None,
            due_date: invoice.due_date.filter(|due| *due != by_terms),
            ..invoice.clone()
        };
        let detail = self.document_detail(&invoice)?;
        let new = self.change(commands::BILL_REOPEN, &detail);
        // The document lets go of its transaction first, so that it can be deleted; undo puts
        // the transaction back before the document takes hold of it again.
        let committed = self.store.write(&new, |writer| {
            writer.update_invoice(&draft)?;
            writer.delete_invoice_taxes(invoice.id)?;
            writer.delete_invoice_snapshot(invoice.id)?;
            writer.delete_transaction(txn)
        })?;
        Ok((
            CommandResult::BillReopened(Created {
                id: invoice.id.to_string(),
            }),
            committed.change_set,
            committed.tables,
        ))
    }

    /// Records that an issued invoice or credit note went out some other way.
    pub(crate) fn mark_sent(&mut self, request: &MarkSent) -> Result<Done, AppError> {
        let invoice = self.find_invoice(&request.id)?;
        if kind_of(&invoice)?.side() != InvoiceSide::Sales {
            return Err(AppError::InvoiceKindWrong {
                wanted: "an invoice or credit note",
                kind: "sales",
            });
        }
        if state_of(&invoice)? == InvoiceState::Draft {
            return Err(AppError::InvoiceNotIssued);
        }
        let row = InvoiceSentRow {
            id: InvoiceSentId::from_uuid(self.environment.new_uuid()),
            invoice: invoice.id,
            sent_at: self.environment.now(),
            how: "marked".to_owned(),
            format: String::new(),
            document: None,
            note: request.note.trim().to_owned(),
        };
        let detail = self.document_detail(&invoice)?;
        let new = self.change(commands::INVOICE_MARK_SENT, &detail);
        let committed = self
            .store
            .write(&new, |writer| writer.insert_invoice_sent(&row))?;
        Ok((
            CommandResult::InvoiceMarkedSent(Created {
                id: invoice.id.to_string(),
            }),
            committed.change_set,
            committed.tables,
        ))
    }

    /// Works out everything issuing a quote would write: its number, its figures and tax as
    /// they are on its tax point, and both sides as they are today. It posts nothing.
    pub(crate) fn plan_quote(
        &self,
        invoice: &InvoiceRow,
        lines: &[InvoiceLineRow],
        now: Timestamp,
    ) -> Result<QuotePlan, AppError> {
        self.plan_quote_told(invoice, lines, now, &[])
    }

    /// As [`App::plan_quote`], told the numbers other documents take in the same change set.
    pub(crate) fn plan_quote_told(
        &self,
        invoice: &InvoiceRow,
        lines: &[InvoiceLineRow],
        now: Timestamp,
        taken: &[Taken],
    ) -> Result<QuotePlan, AppError> {
        let kind = kind_of(invoice)?;
        let (business, party) = self.issue_basics(invoice, lines, None)?;
        let worked = self.issue_figures(invoice, lines, None)?;
        let numbered = self.next_number(kind.series(), invoice.date, taken)?;
        let figures = &worked.figures;
        let mut taxes = Vec::with_capacity(figures.taxes.len() + worked.assessed.len());
        // Tax the buyer works out is kept as they will owe it, once, as an invoice keeps it.
        for part in figures
            .taxes
            .iter()
            .filter(|part| !worked.taxed.codes[part.code].self_assessed)
            .chain(&worked.assessed)
        {
            let code = &worked.taxed.codes[part.code];
            let (rate, _) = &worked.taxed.parts[part.code][part.part];
            taxes.push(InvoiceTaxRow {
                id: InvoiceTaxId::from_uuid(self.environment.new_uuid()),
                position: i64::try_from(taxes.len()).unwrap_or(i64::MAX),
                tax_code: code.id,
                tax_rate: rate.id,
                rate: (part.rate.numerator(), part.rate.denominator()),
                base: part.base,
                amount: part.amount,
                account: None,
            });
        }
        let snapshot = self.snapshot_of(invoice, &business, &party)?;
        Ok(QuotePlan {
            invoice: InvoiceRow {
                state: InvoiceState::Issued.code().to_owned(),
                series: Some(numbered.series),
                year: Some(numbered.year),
                seq: Some(numbered.seq),
                number: numbered.number,
                net: figures.net,
                tax: figures.tax,
                rounding: figures.rounding,
                total: figures.total,
                issued_at: Some(now),
                ..invoice.clone()
            },
            taxes,
            snapshot,
        })
    }

    /// Both sides of a document as they are today, to keep with it.
    fn snapshot_of(
        &self,
        invoice: &InvoiceRow,
        business: &BusinessRow,
        party: &PartyRow,
    ) -> Result<InvoiceSnapshotRow, AppError> {
        let kind = kind_of(invoice)?;
        let (seller, buyer) = match kind.side() {
            InvoiceSide::Sales => (
                SideSnapshot::of_business(business),
                SideSnapshot::of_party(party, kind.role(), business),
            ),
            InvoiceSide::Purchases => (
                SideSnapshot::of_party(party, kind.role(), business),
                SideSnapshot::of_business(business),
            ),
        };
        let json = |side: &SideSnapshot| {
            serde_json::to_string(side).map_err(|error| {
                AppError::Store(StoreError::Corrupt {
                    what: format!("a document's snapshot could not be written: {error}"),
                })
            })
        };
        Ok(InvoiceSnapshotRow {
            id: InvoiceSnapshotId::from_uuid(self.environment.new_uuid()),
            invoice: invoice.id,
            seller: json(&seller)?,
            buyer: json(&buyer)?,
        })
    }

    /// What issuing or entering a draft would do: the number it would take and the transaction
    /// it would post, or what stops it.
    pub fn invoice_preview(&self, request: &IssueInvoice) -> Result<IssuePreview, AppError> {
        let invoice = self.find_invoice(&request.id)?;
        let kind = kind_of(&invoice)?;
        let read = self.store.read();
        let mut index = AccountIndex::load(read)?;
        let currency = index.commodity(invoice.currency)?.clone();
        let lines = read.invoice_lines(invoice.id)?;
        let now = self.environment.now();
        let blank = |problem: Option<ErrorReport>| IssuePreview {
            id: invoice.id.to_string(),
            kind,
            number: invoice.number.clone(),
            date: invoice.date.to_string(),
            due_date: invoice
                .due_date
                .filter(|_| kind.credits().is_none())
                .map(|due| due.to_string()),
            total: money(invoice.total, currency.scale),
            currency: CommodityView::from(&currency),
            makes: None,
            posting: Vec::new(),
            dated_before: None,
            rate: None,
            country_vat: None,
            problem,
        };
        if state_of(&invoice)? != InvoiceState::Draft {
            let error = AppError::InvoiceNotDraft {
                number: invoice.number.clone(),
            };
            return Ok(blank(Some(error.report())));
        }
        // A quote takes a number and posts nothing.
        if kind == InvoiceKind::Quote {
            return Ok(match self.plan_quote(&invoice, &lines, now) {
                Ok(plan) => IssuePreview {
                    number: plan.invoice.number.clone(),
                    due_date: plan.invoice.due_date.map(|until| until.to_string()),
                    total: money(plan.invoice.total, currency.scale),
                    ..blank(None)
                },
                Err(error) => blank(Some(error.report())),
            });
        }
        let plan = match self.plan_issue(&invoice, &lines, request.rate.as_deref(), now) {
            Ok(plan) => plan,
            Err(error) => return Ok(blank(Some(error.report()))),
        };
        let makes = match &plan.new_account {
            Some(new) => {
                index.plan(new.account.clone())?;
                Some(index.account_ref(new.account.id)?)
            }
            None => None,
        };
        let mut posting = Vec::with_capacity(plan.transaction.splits.len());
        for split in &plan.transaction.splits {
            let account: AccountRef = index.account_ref(split.account)?;
            let commodity = index.commodity_of(split.account)?;
            posting.push(PostingLine {
                quantity: (commodity.id != currency.id)
                    .then(|| split.quantity.to_decimal(commodity.scale)),
                account,
                value: split.value.to_decimal(currency.scale),
                memo: split.memo.clone(),
            });
        }
        let dated_before = match &plan.dated_before {
            Some(latest) => Some(InvoiceLink {
                id: latest.id.to_string(),
                kind: kind_of(latest)?,
                state: state_of(latest)?,
                number: latest.number.clone(),
                date: latest.date.to_string(),
                total: money(latest.total, index.commodity(latest.currency)?.scale),
            }),
            None => None,
        };
        let country_vat = self.planned_country_vat(&index, &plan)?;
        Ok(IssuePreview {
            id: invoice.id.to_string(),
            kind,
            number: plan.invoice.number.clone(),
            date: plan.invoice.date.to_string(),
            due_date: plan
                .invoice
                .due_date
                .filter(|_| kind.credits().is_none())
                .map(|due| due.to_string()),
            total: money(plan.invoice.total, currency.scale),
            currency: CommodityView::from(&currency),
            makes,
            posting,
            dated_before,
            rate: plan.rate.map(|price| price.to_decimal(0, 10)),
            country_vat,
            problem: None,
        })
    }

    /// What a change set says a document was: its number, or for a draft none, and its contact.
    pub(crate) fn document_detail(&self, invoice: &InvoiceRow) -> Result<String, AppError> {
        let name = self
            .store
            .read()
            .party(invoice.party)?
            .map(|party| party.name)
            .unwrap_or_default();
        Ok(if invoice.number.is_empty() {
            name
        } else {
            format!("{}, {name}", invoice.number)
        })
    }

    fn scale_of(&self, commodity: CommodityId) -> Result<grev_domain::Scale, AppError> {
        Ok(AccountIndex::load(self.store.read())?
            .commodity(commodity)?
            .scale)
    }
}

fn line_number(place: usize) -> u32 {
    u32::try_from(place + 1).unwrap_or(u32::MAX)
}
