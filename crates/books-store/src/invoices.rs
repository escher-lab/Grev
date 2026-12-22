//! Business documents: invoices and credit notes issued, and bills, supplier credits and
//! expense vouchers entered; their lines, the tax kept when each was issued, who the two sides
//! were that day, each time one went out; and the allocations that pair a contact's items.
//!
//! A document's rows share its subject, `invoice:`, beside the ledger. The transaction it posts
//! keeps its own subject, since it is the ledger. An allocation belongs to its contact.

use books_domain::{
    AccountId, AllocationId, CommodityId, Date, DocumentId, InvoiceId, InvoiceLineId,
    InvoiceSentId, InvoiceSnapshotId, InvoiceTaxId, JobId, PartyId, ScheduleId, SeriesId,
    TaxCodeId, TaxRateId, TermsId, TransactionId,
};
use jiff::Timestamp;
use rusqlite::{OptionalExtension, Row, params, params_from_iter};

use crate::error::StoreError;
use crate::queries::{Queries, parse};
use crate::store::Writer;

// What a transaction holds in an account is found by the transaction's splits. Left to itself,
// SQLite walks every split in the account instead, tens of thousands in a busy receivable: with
// 20,000 invoices, finding each one's this way once took the Sales list minutes. The `+` keeps it
// off the account's index.
const HELD_IN: &str = "SELECT COALESCE(SUM(quantity), 0) FROM split
                        WHERE txn_id = ?1 AND +account_id = ?2";
// The quotes invoices were made from are found among the few documents made from one. Left to
// itself, SQLite read every issued document by its state to find them: with 20,000 issued, several
// milliseconds of each list of sales. The `+` keeps it off that index.
const INVOICED_QUOTES: &str = "SELECT DISTINCT quote_id FROM invoice
                                WHERE quote_id IS NOT NULL AND +state IN ('draft', 'issued')";

/// A business document, as kept.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct InvoiceRow {
    pub id: InvoiceId,
    /// invoice, credit_note, quote, template, bill, supplier_credit or voucher.
    pub kind: String,
    /// draft, issued or cancelled; a quote's also accepted or declined.
    pub state: String,
    pub party: PartyId,
    pub date: Date,
    pub supply_date: Option<Date>,
    pub due_date: Option<Date>,
    pub currency: CommodityId,
    pub prices_include_tax: bool,
    pub terms: Option<TermsId>,
    /// The receivable or payable account its total was posted to.
    pub account: Option<AccountId>,
    pub txn: Option<TransactionId>,
    pub series: Option<SeriesId>,
    pub year: Option<i32>,
    pub seq: Option<i64>,
    pub number: String,
    pub their_number: String,
    pub order_ref: String,
    pub buyer_ref: String,
    pub notes: String,
    pub memo: String,
    pub credits: Option<InvoiceId>,
    pub document: Option<DocumentId>,
    pub net: i64,
    pub tax: i64,
    pub rounding: i64,
    pub total: i64,
    /// The rate it was posted at, as a fraction, where one was needed.
    pub rate: Option<(i64, i64)>,
    pub created_at: Timestamp,
    pub issued_at: Option<Timestamp>,
    /// The job it is for.
    pub job: Option<JobId>,
    /// The quote an invoice was made from.
    pub quote: Option<InvoiceId>,
    /// A template's schedule.
    pub schedule: Option<ScheduleId>,
    /// For a template: whether the invoices it makes are issued at once, rather than left as
    /// drafts.
    pub repeat_issues: bool,
}

/// A document as a list of them reads it: what its row shows, what finds it, and what the list's
/// figures count.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ListedInvoice {
    pub id: InvoiceId,
    pub kind: String,
    pub state: String,
    pub party: PartyId,
    pub date: Date,
    pub due_date: Option<Date>,
    pub currency: CommodityId,
    pub terms: Option<TermsId>,
    pub account: Option<AccountId>,
    pub txn: Option<TransactionId>,
    pub number: String,
    pub their_number: String,
    pub order_ref: String,
    pub notes: String,
    pub total: i64,
}

/// One line of a document.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct InvoiceLineRow {
    pub id: InvoiceLineId,
    pub position: i64,
    pub description: String,
    /// How many, as a fraction.
    pub quantity: (i64, i64),
    /// The price of one, as a fraction of the currency's unit.
    pub price: (i64, i64),
    pub unit: String,
    /// The part off, as a fraction of one.
    pub discount: (i64, i64),
    pub account: Option<AccountId>,
    pub tax_code: Option<TaxCodeId>,
    pub period_from: Option<Date>,
    pub period_to: Option<Date>,
    /// In the currency's smallest units.
    pub amount: i64,
    pub card: bool,
    pub receipt: Option<DocumentId>,
    /// The job it is for.
    pub job: Option<JobId>,
    /// A bill's or voucher's line to charge on: the customer it is to be charged on to.
    pub charge_to: Option<PartyId>,
    /// An invoice's line that charges a cost on: the bill's or voucher's line it charges.
    pub charges: Option<InvoiceLineId>,
}

/// The tax one part of a code charged on an issued document.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct InvoiceTaxRow {
    pub id: InvoiceTaxId,
    pub position: i64,
    pub tax_code: TaxCodeId,
    pub tax_rate: TaxRateId,
    pub rate: (i64, i64),
    pub base: i64,
    pub amount: i64,
    /// Where it was posted; `None` where it became part of a purchase's cost.
    pub account: Option<AccountId>,
}

/// Who the two sides of a document were when it was issued, as JSON.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct InvoiceSnapshotRow {
    pub id: InvoiceSnapshotId,
    pub invoice: InvoiceId,
    pub seller: String,
    pub buyer: String,
}

/// One time a document went out.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct InvoiceSentRow {
    pub id: InvoiceSentId,
    pub invoice: InvoiceId,
    pub sent_at: Timestamp,
    /// marked or saved.
    pub how: String,
    pub format: String,
    pub document: Option<DocumentId>,
    pub note: String,
}

/// Two of a contact's items in an account, paired for an amount.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct AllocationRow {
    pub id: AllocationId,
    pub party: PartyId,
    pub account: AccountId,
    /// The item that is a debit in the account.
    pub debit: TransactionId,
    /// The item that is a credit in it.
    pub credit: TransactionId,
    pub amount: i64,
    pub date: Date,
}

/// What a document holding a transaction says about it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Holder {
    pub invoice: InvoiceId,
    pub kind: String,
    pub number: String,
}

pub(crate) const INVOICE_COLUMNS: &str =
    "id, kind, state, party_id, date, supply_date, due_date, currency_id,
     prices_include_tax, terms_id, account_id, txn_id, series_id, year, seq, number,
     their_number, order_ref, buyer_ref, notes, memo, credits_id, document_id, net, tax,
     rounding, total, rate_num, rate_den, created_at, issued_at, job_id, quote_id, schedule_id,
     repeat_issues";

/// What a list reads of each document, in the order `read_listed` takes it.
const LISTED_COLUMNS: &str = "id, kind, state, party_id, date, due_date, currency_id, terms_id,
     account_id, txn_id, number, their_number, order_ref, notes, total";

/// A list reads tens of thousands of documents, so it reads only the columns it shows and counts,
/// and each id and date from the column's text where it lies, not from a copy of it.
fn read_listed(row: &Row<'_>) -> Result<ListedInvoice, StoreError> {
    fn at<T: std::str::FromStr>(row: &Row<'_>, at: usize, what: &str) -> Result<T, StoreError> {
        parse(
            row.get_ref(at)?.as_str().map_err(rusqlite::Error::from)?,
            what,
        )
    }
    fn maybe<T: std::str::FromStr>(
        row: &Row<'_>,
        at: usize,
        what: &str,
    ) -> Result<Option<T>, StoreError> {
        row.get_ref(at)?
            .as_str_or_null()
            .map_err(rusqlite::Error::from)?
            .map(|text| parse(text, what))
            .transpose()
    }
    Ok(ListedInvoice {
        id: at(row, 0, "document id")?,
        kind: row.get(1)?,
        state: row.get(2)?,
        party: at(row, 3, "contact id")?,
        date: at(row, 4, "date")?,
        due_date: maybe(row, 5, "date")?,
        currency: at(row, 6, "commodity id")?,
        terms: maybe(row, 7, "terms id")?,
        account: maybe(row, 8, "account id")?,
        txn: maybe(row, 9, "transaction id")?,
        number: row.get(10)?,
        their_number: row.get(11)?,
        order_ref: row.get(12)?,
        notes: row.get(13)?,
        total: row.get(14)?,
    })
}

pub(crate) fn read_invoice(row: &Row<'_>) -> Result<InvoiceRow, StoreError> {
    let id: String = row.get(0)?;
    let party: String = row.get(3)?;
    let date: String = row.get(4)?;
    let currency: String = row.get(7)?;
    let created_at: String = row.get(29)?;
    let rate_num: Option<i64> = row.get(27)?;
    let rate_den: Option<i64> = row.get(28)?;
    Ok(InvoiceRow {
        id: parse(&id, "document id")?,
        kind: row.get(1)?,
        state: row.get(2)?,
        party: parse(&party, "contact id")?,
        date: parse(&date, "date")?,
        supply_date: opt(row.get(5)?, "date")?,
        due_date: opt(row.get(6)?, "date")?,
        currency: parse(&currency, "commodity id")?,
        prices_include_tax: row.get(8)?,
        terms: opt(row.get(9)?, "terms id")?,
        account: opt(row.get(10)?, "account id")?,
        txn: opt(row.get(11)?, "transaction id")?,
        series: opt(row.get(12)?, "series id")?,
        year: row.get(13)?,
        seq: row.get(14)?,
        number: row.get(15)?,
        their_number: row.get(16)?,
        order_ref: row.get(17)?,
        buyer_ref: row.get(18)?,
        notes: row.get(19)?,
        memo: row.get(20)?,
        credits: opt(row.get(21)?, "document id")?,
        document: opt(row.get(22)?, "document id")?,
        net: row.get(23)?,
        tax: row.get(24)?,
        rounding: row.get(25)?,
        total: row.get(26)?,
        rate: rate_num.zip(rate_den),
        created_at: parse(&created_at, "time")?,
        issued_at: opt(row.get(30)?, "time")?,
        job: opt(row.get(31)?, "job id")?,
        quote: opt(row.get(32)?, "document id")?,
        schedule: opt(row.get(33)?, "schedule id")?,
        repeat_issues: row.get(34)?,
    })
}

const LINE_COLUMNS: &str = "id, position, description, quantity_num, quantity_den, price_num,
     price_den, unit, discount_num, discount_den, account_id, tax_code_id, period_from,
     period_to, amount, card, receipt_id, job_id, charge_party_id, charges_line_id";

fn read_line(row: &Row<'_>) -> Result<InvoiceLineRow, StoreError> {
    read_line_at(row, 0)
}

const TAX_COLUMNS: &str =
    "id, position, tax_code_id, tax_rate_id, rate_num, rate_den, base, amount, account_id";

fn read_tax(row: &Row<'_>) -> Result<InvoiceTaxRow, StoreError> {
    let id: String = row.get(0)?;
    let code: String = row.get(2)?;
    let rate: String = row.get(3)?;
    Ok(InvoiceTaxRow {
        id: parse(&id, "tax id")?,
        position: row.get(1)?,
        tax_code: parse(&code, "tax code id")?,
        tax_rate: parse(&rate, "tax rate id")?,
        rate: (row.get(4)?, row.get(5)?),
        base: row.get(6)?,
        amount: row.get(7)?,
        account: opt(row.get(8)?, "account id")?,
    })
}

const SENT_COLUMNS: &str = "id, invoice_id, sent_at, how, format, document_id, note";

fn read_sent(row: &Row<'_>) -> Result<InvoiceSentRow, StoreError> {
    let id: String = row.get(0)?;
    let invoice: String = row.get(1)?;
    let sent_at: String = row.get(2)?;
    Ok(InvoiceSentRow {
        id: parse(&id, "send id")?,
        invoice: parse(&invoice, "document id")?,
        sent_at: parse(&sent_at, "time")?,
        how: row.get(3)?,
        format: row.get(4)?,
        document: opt(row.get(5)?, "document id")?,
        note: row.get(6)?,
    })
}

pub(crate) const ALLOCATION_COLUMNS: &str =
    "id, party_id, account_id, debit_txn_id, credit_txn_id, amount, date";

pub(crate) fn read_allocation(row: &Row<'_>) -> Result<AllocationRow, StoreError> {
    let id: String = row.get(0)?;
    let party: String = row.get(1)?;
    let account: String = row.get(2)?;
    let debit: String = row.get(3)?;
    let credit: String = row.get(4)?;
    let date: String = row.get(6)?;
    Ok(AllocationRow {
        id: parse(&id, "allocation id")?,
        party: parse(&party, "contact id")?,
        account: parse(&account, "account id")?,
        debit: parse(&debit, "transaction id")?,
        credit: parse(&credit, "transaction id")?,
        amount: row.get(5)?,
        date: parse(&date, "date")?,
    })
}

fn opt<T: std::str::FromStr>(text: Option<String>, what: &str) -> Result<Option<T>, StoreError> {
    text.map(|text| parse(&text, what)).transpose()
}

fn text_of<T: ToString>(value: Option<T>) -> Option<String> {
    value.map(|value| value.to_string())
}

fn not_found(what: &'static str, id: impl ToString) -> StoreError {
    StoreError::NotFound {
        what,
        id: id.to_string(),
    }
}

impl Writer<'_> {
    /// Writes a new document. Its lines follow with [`Writer::put_invoice_lines`].
    pub fn insert_invoice(&self, row: &InvoiceRow) -> Result<(), StoreError> {
        let sql = format!(
            "INSERT INTO invoice ({INVOICE_COLUMNS})
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17,
                     ?18, ?19, ?20, ?21, ?22, ?23, ?24, ?25, ?26, ?27, ?28, ?29, ?30, ?31, ?32,
                     ?33, ?34, ?35)"
        );
        self.conn
            .prepare_cached(&sql)?
            .execute(params_from_iter(invoice_params(row)))?;
        Ok(())
    }

    /// Writes a document's details in place of what was there. Its kind never changes.
    pub fn update_invoice(&self, row: &InvoiceRow) -> Result<(), StoreError> {
        let assignments: Vec<String> = INVOICE_COLUMNS
            .split(',')
            .map(str::trim)
            .enumerate()
            .skip(1)
            .map(|(index, column)| format!("{column} = ?{}", index + 1))
            .collect();
        let sql = format!(
            "UPDATE invoice SET {} WHERE id = ?1",
            assignments.join(", ")
        );
        let updated = self
            .conn
            .prepare_cached(&sql)?
            .execute(params_from_iter(invoice_params(row)))?;
        if updated != 1 {
            return Err(not_found("document", row.id));
        }
        Ok(())
    }

    /// Removes a draft and its lines. An issued document's lines refuse to go.
    pub fn delete_invoice(&self, id: InvoiceId) -> Result<(), StoreError> {
        let id = id.to_string();
        self.conn
            .prepare_cached("DELETE FROM invoice_line WHERE invoice_id = ?1")?
            .execute([&id])?;
        let deleted = self
            .conn
            .prepare_cached("DELETE FROM invoice WHERE id = ?1")?
            .execute([&id])?;
        if deleted != 1 {
            return Err(not_found("document", id));
        }
        Ok(())
    }

    /// Makes a draft's lines those given, matched by id: a line that keeps its id is changed in
    /// place, one that is gone is removed, and one with a new id is added.
    pub fn put_invoice_lines(
        &self,
        invoice: InvoiceId,
        lines: &[InvoiceLineRow],
    ) -> Result<(), StoreError> {
        let invoice_id = invoice.to_string();
        let existing: Vec<String> = self
            .conn
            .prepare_cached("SELECT id FROM invoice_line WHERE invoice_id = ?1")?
            .query_map([&invoice_id], |row| row.get(0))?
            .collect::<Result<_, _>>()?;
        let kept: Vec<String> = lines.iter().map(|line| line.id.to_string()).collect();
        for gone in existing.iter().filter(|id| !kept.contains(id)) {
            self.conn
                .prepare_cached("DELETE FROM invoice_line WHERE id = ?1")?
                .execute([gone])?;
        }
        for line in lines {
            let values = line_params(&invoice_id, line);
            if existing.contains(&line.id.to_string()) {
                self.conn
                    .prepare_cached(
                        "UPDATE invoice_line
                            SET position = ?3, description = ?4, quantity_num = ?5,
                                quantity_den = ?6, price_num = ?7, price_den = ?8, unit = ?9,
                                discount_num = ?10, discount_den = ?11, account_id = ?12,
                                tax_code_id = ?13, period_from = ?14, period_to = ?15,
                                amount = ?16, card = ?17, receipt_id = ?18, job_id = ?19,
                                charge_party_id = ?20, charges_line_id = ?21
                          WHERE id = ?1 AND invoice_id = ?2",
                    )?
                    .execute(params_from_iter(values))?;
            } else {
                self.conn
                    .prepare_cached(&format!(
                        "INSERT INTO invoice_line (id, invoice_id, {})
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14,
                                 ?15, ?16, ?17, ?18, ?19, ?20, ?21)",
                        LINE_COLUMNS.trim_start_matches("id, ")
                    ))?
                    .execute(params_from_iter(values))?;
            }
        }
        Ok(())
    }

    pub fn insert_invoice_tax(
        &self,
        invoice: InvoiceId,
        tax: &InvoiceTaxRow,
    ) -> Result<(), StoreError> {
        self.conn
            .prepare_cached(&format!(
                "INSERT INTO invoice_tax (invoice_id, {TAX_COLUMNS})
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)"
            ))?
            .execute(params![
                invoice.to_string(),
                tax.id.to_string(),
                tax.position,
                tax.tax_code.to_string(),
                tax.tax_rate.to_string(),
                tax.rate.0,
                tax.rate.1,
                tax.base,
                tax.amount,
                text_of(tax.account),
            ])?;
        Ok(())
    }

    /// Removes the tax kept for a document, as when a bill goes back to being a draft.
    pub fn delete_invoice_taxes(&self, invoice: InvoiceId) -> Result<(), StoreError> {
        self.conn
            .prepare_cached("DELETE FROM invoice_tax WHERE invoice_id = ?1")?
            .execute([invoice.to_string()])?;
        Ok(())
    }

    pub fn insert_invoice_snapshot(&self, row: &InvoiceSnapshotRow) -> Result<(), StoreError> {
        self.conn
            .prepare_cached(
                "INSERT INTO invoice_snapshot (id, invoice_id, seller, buyer)
                 VALUES (?1, ?2, ?3, ?4)",
            )?
            .execute(params![
                row.id.to_string(),
                row.invoice.to_string(),
                row.seller,
                row.buyer
            ])?;
        Ok(())
    }

    pub fn delete_invoice_snapshot(&self, invoice: InvoiceId) -> Result<(), StoreError> {
        self.conn
            .prepare_cached("DELETE FROM invoice_snapshot WHERE invoice_id = ?1")?
            .execute([invoice.to_string()])?;
        Ok(())
    }

    pub fn insert_invoice_sent(&self, row: &InvoiceSentRow) -> Result<(), StoreError> {
        self.conn
            .prepare_cached(&format!(
                "INSERT INTO invoice_sent ({SENT_COLUMNS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)"
            ))?
            .execute(params![
                row.id.to_string(),
                row.invoice.to_string(),
                row.sent_at.to_string(),
                row.how,
                row.format,
                text_of(row.document),
                row.note,
            ])?;
        Ok(())
    }

    pub fn insert_allocation(&self, row: &AllocationRow) -> Result<(), StoreError> {
        self.conn
            .prepare_cached(&format!(
                "INSERT INTO allocation ({ALLOCATION_COLUMNS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)"
            ))?
            .execute(params![
                row.id.to_string(),
                row.party.to_string(),
                row.account.to_string(),
                row.debit.to_string(),
                row.credit.to_string(),
                row.amount,
                row.date.to_string(),
            ])?;
        Ok(())
    }

    pub fn delete_allocation(&self, id: AllocationId) -> Result<(), StoreError> {
        let deleted = self
            .conn
            .prepare_cached("DELETE FROM allocation WHERE id = ?1")?
            .execute([id.to_string()])?;
        if deleted != 1 {
            return Err(not_found("allocation", id));
        }
        Ok(())
    }

    /// Says which supplier a document came from.
    pub fn set_document_party(
        &self,
        document: DocumentId,
        party: Option<PartyId>,
    ) -> Result<(), StoreError> {
        let updated = self
            .conn
            .prepare_cached("UPDATE document SET party_id = ?2 WHERE id = ?1")?
            .execute(params![document.to_string(), text_of(party)])?;
        if updated != 1 {
            return Err(not_found("document", document));
        }
        Ok(())
    }
}

fn invoice_params(row: &InvoiceRow) -> Vec<rusqlite::types::Value> {
    use rusqlite::types::Value;
    let text = |value: String| Value::Text(value);
    let optional = |value: Option<String>| value.map_or(Value::Null, Value::Text);
    vec![
        text(row.id.to_string()),
        text(row.kind.clone()),
        text(row.state.clone()),
        text(row.party.to_string()),
        text(row.date.to_string()),
        optional(text_of(row.supply_date)),
        optional(text_of(row.due_date)),
        text(row.currency.to_string()),
        Value::Integer(i64::from(row.prices_include_tax)),
        optional(text_of(row.terms)),
        optional(text_of(row.account)),
        optional(text_of(row.txn)),
        optional(text_of(row.series)),
        row.year
            .map_or(Value::Null, |year| Value::Integer(i64::from(year))),
        row.seq.map_or(Value::Null, Value::Integer),
        text(row.number.clone()),
        text(row.their_number.clone()),
        text(row.order_ref.clone()),
        text(row.buyer_ref.clone()),
        text(row.notes.clone()),
        text(row.memo.clone()),
        optional(text_of(row.credits)),
        optional(text_of(row.document)),
        Value::Integer(row.net),
        Value::Integer(row.tax),
        Value::Integer(row.rounding),
        Value::Integer(row.total),
        row.rate.map_or(Value::Null, |(num, _)| Value::Integer(num)),
        row.rate.map_or(Value::Null, |(_, den)| Value::Integer(den)),
        text(row.created_at.to_string()),
        optional(text_of(row.issued_at)),
        optional(text_of(row.job)),
        optional(text_of(row.quote)),
        optional(text_of(row.schedule)),
        Value::Integer(i64::from(row.repeat_issues)),
    ]
}

fn line_params(invoice: &str, line: &InvoiceLineRow) -> Vec<rusqlite::types::Value> {
    use rusqlite::types::Value;
    let optional = |value: Option<String>| value.map_or(Value::Null, Value::Text);
    vec![
        Value::Text(line.id.to_string()),
        Value::Text(invoice.to_owned()),
        Value::Integer(line.position),
        Value::Text(line.description.clone()),
        Value::Integer(line.quantity.0),
        Value::Integer(line.quantity.1),
        Value::Integer(line.price.0),
        Value::Integer(line.price.1),
        Value::Text(line.unit.clone()),
        Value::Integer(line.discount.0),
        Value::Integer(line.discount.1),
        optional(text_of(line.account)),
        optional(text_of(line.tax_code)),
        optional(text_of(line.period_from)),
        optional(text_of(line.period_to)),
        Value::Integer(line.amount),
        Value::Integer(i64::from(line.card)),
        optional(text_of(line.receipt)),
        optional(text_of(line.job)),
        optional(text_of(line.charge_to)),
        optional(text_of(line.charges)),
    ]
}

impl Queries<'_> {
    pub fn invoice(&self, id: InvoiceId) -> Result<Option<InvoiceRow>, StoreError> {
        let sql = format!("SELECT {INVOICE_COLUMNS} FROM invoice WHERE id = ?1");
        self.conn
            .prepare_cached(&sql)?
            .query_row([id.to_string()], |row| Ok(read_invoice(row)))
            .optional()?
            .transpose()
    }

    /// How many documents are posted to each receivable or payable account, and the day of the
    /// latest of those with the contact given.
    pub fn documents_by_account(
        &self,
        party: Option<PartyId>,
    ) -> Result<std::collections::HashMap<AccountId, (i64, Option<Date>)>, StoreError> {
        let rows: Vec<(String, i64, Option<String>)> = self
            .conn
            .prepare_cached(
                "SELECT account_id, COUNT(*), MAX(CASE WHEN party_id = ?1 THEN date END)
                   FROM invoice WHERE account_id IS NOT NULL GROUP BY account_id",
            )?
            .query_map([text_of(party)], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?))
            })?
            .collect::<Result<_, _>>()?;
        rows.iter()
            .map(|(account, count, latest)| {
                let latest = latest
                    .as_deref()
                    .map(|date| parse(date, "document date"))
                    .transpose()?;
                Ok((parse(account, "account id")?, (*count, latest)))
            })
            .collect()
    }

    /// The documents carrying a number, as written, of any kind.
    pub fn invoices_numbered(&self, number: &str) -> Result<Vec<InvoiceRow>, StoreError> {
        let sql = format!(
            "SELECT {INVOICE_COLUMNS} FROM invoice
              WHERE number = ?1 COLLATE NOCASE OR their_number = ?1 COLLATE NOCASE
              ORDER BY date, id"
        );
        self.collect_invoices(&sql, params![number.trim()])
    }

    /// Every document of the kinds given, as a list reads it: newest first, and among those of a
    /// day, the highest number first.
    pub fn listed_invoices(&self, kinds: &[&str]) -> Result<Vec<ListedInvoice>, StoreError> {
        let marks: Vec<String> = (1..=kinds.len()).map(|n| format!("?{n}")).collect();
        let sql = format!(
            "SELECT {LISTED_COLUMNS} FROM invoice WHERE kind IN ({})",
            marks.join(", ")
        );
        let mut statement = self.conn.prepare_cached(&sql)?;
        let mut rows = statement.query(params_from_iter(kinds.iter()))?;
        let mut found = Vec::new();
        while let Some(row) = rows.next()? {
            found.push(read_listed(row)?);
        }
        // Sorted here, not by SQLite, which on 20,000 sales takes longer to sort them than to
        // read them. The order is the same: a date and a number compare as their text does, and
        // so does an id, written in lower case.
        found.sort_by(|a, b| {
            (b.date, &b.number)
                .cmp(&(a.date, &a.number))
                .then_with(|| a.id.cmp(&b.id))
        });
        Ok(found)
    }

    /// How many documents of the kinds given are drafts.
    pub fn draft_count(&self, kinds: &[&str]) -> Result<i64, StoreError> {
        let marks: Vec<String> = (1..=kinds.len()).map(|n| format!("?{n}")).collect();
        let sql = format!(
            "SELECT count(*) FROM invoice WHERE state = 'draft' AND kind IN ({})",
            marks.join(", ")
        );
        Ok(self
            .conn
            .query_row(&sql, params_from_iter(kinds.iter()), |row| row.get(0))?)
    }

    /// A contact's documents, newest first.
    pub fn invoices_of_party(&self, party: PartyId) -> Result<Vec<InvoiceRow>, StoreError> {
        let sql = format!(
            "SELECT {INVOICE_COLUMNS} FROM invoice WHERE party_id = ?1
              ORDER BY date DESC, number DESC, id"
        );
        self.collect_invoices(&sql, params![party.to_string()])
    }

    /// The credit notes of an invoice, or the credits of a bill, oldest first.
    pub fn invoices_crediting(&self, id: InvoiceId) -> Result<Vec<InvoiceRow>, StoreError> {
        let sql = format!(
            "SELECT {INVOICE_COLUMNS} FROM invoice WHERE credits_id = ?1 ORDER BY date, id"
        );
        self.collect_invoices(&sql, params![id.to_string()])
    }

    fn collect_invoices(
        &self,
        sql: &str,
        values: impl rusqlite::Params,
    ) -> Result<Vec<InvoiceRow>, StoreError> {
        let mut statement = self.conn.prepare_cached(sql)?;
        let mut rows = statement.query(values)?;
        let mut found = Vec::new();
        while let Some(row) = rows.next()? {
            found.push(read_invoice(row)?);
        }
        Ok(found)
    }

    pub fn invoice_lines(&self, id: InvoiceId) -> Result<Vec<InvoiceLineRow>, StoreError> {
        let sql = format!(
            "SELECT {LINE_COLUMNS} FROM invoice_line WHERE invoice_id = ?1 ORDER BY position, id"
        );
        let mut statement = self.conn.prepare_cached(&sql)?;
        let mut rows = statement.query([id.to_string()])?;
        let mut found = Vec::new();
        while let Some(row) = rows.next()? {
            found.push(read_line(row)?);
        }
        Ok(found)
    }

    pub fn invoice_taxes(&self, id: InvoiceId) -> Result<Vec<InvoiceTaxRow>, StoreError> {
        let sql = format!(
            "SELECT {TAX_COLUMNS} FROM invoice_tax WHERE invoice_id = ?1 ORDER BY position, id"
        );
        let mut statement = self.conn.prepare_cached(&sql)?;
        let mut rows = statement.query([id.to_string()])?;
        let mut found = Vec::new();
        while let Some(row) = rows.next()? {
            found.push(read_tax(row)?);
        }
        Ok(found)
    }

    pub fn invoice_snapshot(
        &self,
        id: InvoiceId,
    ) -> Result<Option<InvoiceSnapshotRow>, StoreError> {
        self.conn
            .prepare_cached(
                "SELECT id, invoice_id, seller, buyer FROM invoice_snapshot WHERE invoice_id = ?1",
            )?
            .query_row([id.to_string()], |row| {
                let id: String = row.get(0)?;
                let invoice: String = row.get(1)?;
                Ok((id, invoice, row.get(2)?, row.get(3)?))
            })
            .optional()?
            .map(|(id, invoice, seller, buyer)| {
                Ok(InvoiceSnapshotRow {
                    id: parse(&id, "snapshot id")?,
                    invoice: parse(&invoice, "document id")?,
                    seller,
                    buyer,
                })
            })
            .transpose()
    }

    /// Each time a document went out, oldest first.
    pub fn invoice_sends(&self, id: InvoiceId) -> Result<Vec<InvoiceSentRow>, StoreError> {
        let sql = format!(
            "SELECT {SENT_COLUMNS} FROM invoice_sent WHERE invoice_id = ?1 ORDER BY sent_at, id"
        );
        let mut statement = self.conn.prepare_cached(&sql)?;
        let mut rows = statement.query([id.to_string()])?;
        let mut found = Vec::new();
        while let Some(row) = rows.next()? {
            found.push(read_sent(row)?);
        }
        Ok(found)
    }

    /// The document with the highest number given in a series and year.
    pub fn latest_in_series(
        &self,
        series: SeriesId,
        year: i32,
    ) -> Result<Option<InvoiceRow>, StoreError> {
        let sql = format!(
            "SELECT {INVOICE_COLUMNS} FROM invoice
              WHERE series_id = ?1 AND year = ?2 AND seq IS NOT NULL
              ORDER BY seq DESC LIMIT 1"
        );
        Ok(self
            .collect_invoices(&sql, params![series.to_string(), year])?
            .pop())
    }

    /// Every number given in each series and year: the series, the year and the numbers, in
    /// order.
    pub fn numbers_given(&self) -> Result<Vec<(SeriesId, i32, Vec<i64>)>, StoreError> {
        let mut statement = self.conn.prepare_cached(
            "SELECT series_id, year, seq FROM invoice
              WHERE seq IS NOT NULL AND series_id IS NOT NULL
              ORDER BY series_id, year, seq",
        )?;
        let mut rows = statement.query([])?;
        let mut found: Vec<(SeriesId, i32, Vec<i64>)> = Vec::new();
        while let Some(row) = rows.next()? {
            let series: String = row.get(0)?;
            let series: SeriesId = parse(&series, "series id")?;
            let year: i32 = row.get(1)?;
            let seq: i64 = row.get(2)?;
            match found.last_mut() {
                Some((last, last_year, seqs)) if *last == series && *last_year == year => {
                    seqs.push(seq);
                }
                _ => found.push((series, year, vec![seq])),
            }
        }
        Ok(found)
    }

    /// The documents that have gone out at least once.
    pub fn sent_invoices(&self) -> Result<std::collections::HashSet<InvoiceId>, StoreError> {
        let mut statement = self
            .conn
            .prepare_cached("SELECT DISTINCT invoice_id FROM invoice_sent")?;
        let mut rows = statement.query([])?;
        let mut found = std::collections::HashSet::new();
        while let Some(row) = rows.next()? {
            let id: String = row.get(0)?;
            found.insert(parse(&id, "document id")?);
        }
        Ok(found)
    }

    /// The quotes a draft or issued invoice was made from: once one is, the quote is invoiced.
    pub fn invoiced_quotes(&self) -> Result<std::collections::HashSet<InvoiceId>, StoreError> {
        let mut statement = self.conn.prepare_cached(INVOICED_QUOTES)?;
        let mut rows = statement.query([])?;
        let mut found = std::collections::HashSet::new();
        while let Some(row) = rows.next()? {
            let id: String = row.get(0)?;
            found.insert(parse(&id, "quote id")?);
        }
        Ok(found)
    }

    /// The document that holds a transaction: issued, entered or cancelled, not a draft.
    pub fn holder_of(&self, txn: TransactionId) -> Result<Option<Holder>, StoreError> {
        let found: Option<(String, String, String)> = self
            .conn
            .prepare_cached(
                "SELECT id, kind, number FROM invoice WHERE txn_id = ?1 AND state <> 'draft'",
            )?
            .query_row([txn.to_string()], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?))
            })
            .optional()?;
        found
            .map(|(id, kind, number)| {
                Ok(Holder {
                    invoice: parse(&id, "document id")?,
                    kind,
                    number,
                })
            })
            .transpose()
    }

    /// The bill entered from a document, whether entered still or taken back to a draft: a bill
    /// keeps what it came from.
    pub fn invoice_from_document(
        &self,
        document: DocumentId,
    ) -> Result<Option<InvoiceRow>, StoreError> {
        let sql = format!(
            "SELECT {INVOICE_COLUMNS} FROM invoice
              WHERE document_id = ?1 ORDER BY date, id LIMIT 1"
        );
        Ok(self
            .collect_invoices(&sql, params![document.to_string()])?
            .pop())
    }

    /// The business document a filed document is the copy of, as it was sent, if it is one.
    pub fn invoice_sent_as(&self, document: DocumentId) -> Result<Option<InvoiceRow>, StoreError> {
        let sql = format!(
            "SELECT {INVOICE_COLUMNS} FROM invoice
              WHERE id IN (SELECT invoice_id FROM invoice_sent WHERE document_id = ?1)
              ORDER BY date, id LIMIT 1"
        );
        Ok(self
            .collect_invoices(&sql, params![document.to_string()])?
            .pop())
    }

    /// The allocations of a transaction, on either side.
    pub fn allocations_of(&self, txn: TransactionId) -> Result<Vec<AllocationRow>, StoreError> {
        let sql = format!(
            "SELECT {ALLOCATION_COLUMNS} FROM allocation WHERE debit_txn_id = ?1
             UNION ALL
             SELECT {ALLOCATION_COLUMNS} FROM allocation WHERE credit_txn_id = ?1
             ORDER BY date, id"
        );
        let mut statement = self.conn.prepare_cached(&sql)?;
        let mut rows = statement.query([txn.to_string()])?;
        let mut found = Vec::new();
        while let Some(row) = rows.next()? {
            found.push(read_allocation(row)?);
        }
        Ok(found)
    }

    /// How much is allocated to a transaction's part in an account, on either side.
    pub fn allocated_to(&self, txn: TransactionId, account: AccountId) -> Result<i64, StoreError> {
        Ok(self
            .conn
            .prepare_cached(
                "SELECT (SELECT COALESCE(SUM(amount), 0) FROM allocation
                      WHERE debit_txn_id = ?1 AND account_id = ?2)
                  + (SELECT COALESCE(SUM(amount), 0) FROM allocation
                      WHERE credit_txn_id = ?1 AND account_id = ?2)",
            )?
            .query_row([txn.to_string(), account.to_string()], |row| row.get(0))?)
    }

    /// What a transaction holds in one account, in the account's own commodity: what a posted
    /// document left owing, which for a voucher with lines paid by card is less than its total.
    pub fn held_in(&self, txn: TransactionId, account: AccountId) -> Result<i64, StoreError> {
        Ok(self
            .conn
            .prepare_cached(HELD_IN)?
            .query_row([txn.to_string(), account.to_string()], |row| row.get(0))?)
    }

    /// The documents a contact names, the transactions and documents with them, its jobs, and
    /// the costs to be charged on to it.
    pub fn invoice_uses_of_party(&self, party: PartyId) -> Result<u64, StoreError> {
        let count: i64 = self.conn.query_row(
            "SELECT (SELECT COUNT(*) FROM invoice WHERE party_id = ?1)
                  + (SELECT COUNT(*) FROM txn WHERE party_id = ?1)
                  + (SELECT COUNT(*) FROM document WHERE party_id = ?1)
                  + (SELECT COUNT(*) FROM job WHERE party_id = ?1)
                  + (SELECT COUNT(*) FROM invoice_line WHERE charge_party_id = ?1)",
            [party.to_string()],
            |row| row.get(0),
        )?;
        Ok(count.unsigned_abs())
    }
}

/// A line of a bill or voucher waiting to be charged on, with the document it is on.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct CostRow {
    pub bill: InvoiceRow,
    pub line: InvoiceLineRow,
}

/// One line of a document that is for a job, with what the job's figures need of its
/// document. A line is for its own job, or else for its document's.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct JobLineRow {
    pub job: JobId,
    pub invoice: InvoiceId,
    pub kind: String,
    pub state: String,
    /// Its document's date.
    pub date: Date,
    pub currency: CommodityId,
    pub prices_include_tax: bool,
    pub line: InvoiceLineId,
    /// Its place among its document's lines, from nought.
    pub position: i64,
    pub amount: i64,
}

/// A line counts as charging its cost while its invoice is a draft or issued: deleting the
/// draft, or cancelling the invoice, frees the cost again.
const LIVE_CHARGE: &str = "SELECT 1 FROM invoice_line c JOIN invoice i ON i.id = c.invoice_id
     WHERE c.charges_line_id = l.id AND i.kind = 'invoice' AND i.state IN ('draft', 'issued')";

impl Queries<'_> {
    /// The lines of entered bills and vouchers waiting to be charged on, to one customer or to
    /// any, oldest first: none charged by a draft or an issued invoice.
    pub fn costs_to_charge(&self, party: Option<PartyId>) -> Result<Vec<CostRow>, StoreError> {
        let line_columns: Vec<String> = LINE_COLUMNS
            .split(',')
            .map(|column| format!("l.{}", column.trim()))
            .collect();
        let sql = format!(
            "SELECT l.invoice_id, {} FROM invoice_line l JOIN invoice b ON b.id = l.invoice_id
              WHERE l.charge_party_id IS NOT NULL
                AND (?1 IS NULL OR l.charge_party_id = ?1)
                AND b.kind IN ('bill', 'voucher') AND b.state = 'issued'
                AND NOT EXISTS ({LIVE_CHARGE})
              ORDER BY b.date, b.number, l.position, l.id",
            line_columns.join(", ")
        );
        let mut statement = self.conn.prepare_cached(&sql)?;
        let mut rows = statement.query(params![text_of(party)])?;
        let mut found: Vec<(InvoiceId, InvoiceLineRow)> = Vec::new();
        while let Some(row) = rows.next()? {
            let invoice: String = row.get(0)?;
            let line = read_line_at(row, 1)?;
            found.push((parse(&invoice, "document id")?, line));
        }
        drop(rows);
        let mut costs = Vec::with_capacity(found.len());
        for (invoice, line) in found {
            let bill = self
                .invoice(invoice)?
                .ok_or_else(|| not_found("document", invoice))?;
            costs.push(CostRow { bill, line });
        }
        Ok(costs)
    }

    /// The draft or issued invoice whose line charges a cost on, if one does.
    pub fn charged_by(&self, line: InvoiceLineId) -> Result<Option<InvoiceRow>, StoreError> {
        let sql = format!(
            "SELECT {INVOICE_COLUMNS} FROM invoice
              WHERE kind = 'invoice' AND state IN ('draft', 'issued')
                AND id IN (SELECT invoice_id FROM invoice_line WHERE charges_line_id = ?1)
              ORDER BY date, id LIMIT 1"
        );
        Ok(self
            .collect_invoices(&sql, params![line.to_string()])?
            .pop())
    }

    /// The draft or issued invoices whose lines charge on the costs of one bill or voucher.
    pub fn charging_lines_of(&self, bill: InvoiceId) -> Result<Vec<InvoiceRow>, StoreError> {
        let sql = format!(
            "SELECT {INVOICE_COLUMNS} FROM invoice
              WHERE kind = 'invoice' AND state IN ('draft', 'issued')
                AND id IN (SELECT c.invoice_id FROM invoice_line c
                            JOIN invoice_line l ON l.id = c.charges_line_id
                           WHERE l.invoice_id = ?1)
              ORDER BY date, id"
        );
        self.collect_invoices(&sql, params![bill.to_string()])
    }

    /// One line of any document, with the document it is on.
    pub fn invoice_line(
        &self,
        id: InvoiceLineId,
    ) -> Result<Option<(InvoiceId, InvoiceLineRow)>, StoreError> {
        let sql = format!("SELECT invoice_id, {LINE_COLUMNS} FROM invoice_line WHERE id = ?1");
        let mut statement = self.conn.prepare_cached(&sql)?;
        let mut rows = statement.query([id.to_string()])?;
        match rows.next()? {
            Some(row) => {
                let invoice: String = row.get(0)?;
                Ok(Some((
                    parse(&invoice, "document id")?,
                    read_line_at(row, 1)?,
                )))
            }
            None => Ok(None),
        }
    }

    /// The template a schedule makes invoices from, if it is one that does.
    pub fn template_of_schedule(
        &self,
        schedule: ScheduleId,
    ) -> Result<Option<InvoiceRow>, StoreError> {
        let sql = format!("SELECT {INVOICE_COLUMNS} FROM invoice WHERE schedule_id = ?1");
        Ok(self
            .collect_invoices(&sql, params![schedule.to_string()])?
            .pop())
    }

    /// The invoices made from a quote, oldest first.
    pub fn invoices_from_quote(&self, quote: InvoiceId) -> Result<Vec<InvoiceRow>, StoreError> {
        let sql =
            format!("SELECT {INVOICE_COLUMNS} FROM invoice WHERE quote_id = ?1 ORDER BY date, id");
        self.collect_invoices(&sql, params![quote.to_string()])
    }

    /// The documents a job names, itself or on any of their lines, newest first.
    pub fn invoices_of_job(&self, job: JobId) -> Result<Vec<InvoiceRow>, StoreError> {
        let sql = format!(
            "SELECT {INVOICE_COLUMNS} FROM invoice
              WHERE job_id = ?1
                 OR id IN (SELECT invoice_id FROM invoice_line WHERE job_id = ?1)
              ORDER BY date DESC, number DESC, id"
        );
        self.collect_invoices(&sql, params![job.to_string()])
    }

    /// Every line that is for a job, its own or its document's, on documents of every kind
    /// and state, or of one job only, with what its document says that the job's figures need.
    pub fn job_lines(&self, job: Option<JobId>) -> Result<Vec<JobLineRow>, StoreError> {
        let mut statement = self.conn.prepare_cached(
            "SELECT coalesce(l.job_id, i.job_id), i.id, i.kind, i.state, i.currency_id,
                    i.prices_include_tax, l.id, l.amount, l.position, i.date
               FROM invoice_line l JOIN invoice i ON i.id = l.invoice_id
              WHERE coalesce(l.job_id, i.job_id) IS NOT NULL
                AND (?1 IS NULL OR coalesce(l.job_id, i.job_id) = ?1)
              ORDER BY i.date, i.id, l.position",
        )?;
        let mut rows = statement.query(params![text_of(job)])?;
        let mut found = Vec::new();
        while let Some(row) = rows.next()? {
            let job: String = row.get(0)?;
            let invoice: String = row.get(1)?;
            let currency: String = row.get(4)?;
            let line: String = row.get(6)?;
            let date: String = row.get(9)?;
            found.push(JobLineRow {
                job: parse(&job, "job id")?,
                invoice: parse(&invoice, "document id")?,
                kind: row.get(2)?,
                state: row.get(3)?,
                date: parse(&date, "date")?,
                currency: parse(&currency, "commodity id")?,
                prices_include_tax: row.get(5)?,
                line: parse(&line, "line id")?,
                amount: row.get(7)?,
                position: row.get(8)?,
            });
        }
        Ok(found)
    }
}

/// A line read from columns that start at `at`, in [`LINE_COLUMNS`] order.
fn read_line_at(row: &Row<'_>, at: usize) -> Result<InvoiceLineRow, StoreError> {
    let id: String = row.get(at)?;
    Ok(InvoiceLineRow {
        id: parse(&id, "line id")?,
        position: row.get(at + 1)?,
        description: row.get(at + 2)?,
        quantity: (row.get(at + 3)?, row.get(at + 4)?),
        price: (row.get(at + 5)?, row.get(at + 6)?),
        unit: row.get(at + 7)?,
        discount: (row.get(at + 8)?, row.get(at + 9)?),
        account: opt(row.get(at + 10)?, "account id")?,
        tax_code: opt(row.get(at + 11)?, "tax code id")?,
        period_from: opt(row.get(at + 12)?, "date")?,
        period_to: opt(row.get(at + 13)?, "date")?,
        amount: row.get(at + 14)?,
        card: row.get(at + 15)?,
        receipt: opt(row.get(at + 16)?, "document id")?,
        job: opt(row.get(at + 17)?, "job id")?,
        charge_to: opt(row.get(at + 18)?, "contact id")?,
        charges: opt(row.get(at + 19)?, "line id")?,
    })
}

#[cfg(test)]
mod tests {
    use super::{HELD_IN, INVOICED_QUOTES};
    use crate::query_plan::plan;

    #[test]
    fn what_a_document_holds_is_found_by_its_transaction_not_by_walking_its_account() {
        let folder = tempfile::tempdir().unwrap();
        let store = crate::Store::create(&folder.path().join("book")).unwrap();
        let plan = plan(&store, HELD_IN, &["t", "a"]);
        assert!(plan.contains("split_txn"), "{plan}");
        assert!(!plan.contains("split_account"), "{plan}");
    }

    #[test]
    fn invoiced_quotes_are_found_among_documents_made_from_one_not_by_state() {
        let folder = tempfile::tempdir().unwrap();
        let store = crate::Store::create(&folder.path().join("book")).unwrap();
        let plan = plan(&store, INVOICED_QUOTES, &[]);
        assert!(plan.contains("invoice_by_quote"), "{plan}");
        assert!(!plan.contains("invoice_by_state"), "{plan}");
    }
}
