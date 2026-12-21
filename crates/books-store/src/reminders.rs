//! Reminders sent to customers about what is overdue, and what the business reports read of the
//! documents in bulk: their kept figures, the tax of each, what each tax code's lines came to,
//! and the costs marked to charge on to customers, over dates.
//!
//! A reminder belongs to its customer, `party:`, beside the ledger, as their allocations do.

use books_domain::{
    CommodityId, Date, DocumentId, InvoiceId, PartyId, ReminderId, TaxCodeId, TaxRateId,
};
use jiff::Timestamp;
use rusqlite::{Row, params};

use crate::error::StoreError;
use crate::invoices::{INVOICE_COLUMNS, read_invoice};
use crate::queries::{Queries, parse};
use crate::store::Writer;
use crate::{InvoiceRow, InvoiceTaxRow};

/// A reminder, as kept.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ReminderRow {
    pub id: ReminderId,
    pub party: PartyId,
    /// The day the letter is dated.
    pub date: Date,
    /// 1 for a first reminder, 2 for a second, 3 for a final notice.
    pub level: i64,
    pub currency: CommodityId,
    /// The documents it listed and what was open on each, as JSON.
    pub items: String,
    pub total: i64,
    /// The letter as it was sent, a filed document.
    pub document: Option<DocumentId>,
    pub sent_at: Timestamp,
}

const REMINDER_COLUMNS: &str =
    "id, party_id, date, level, currency_id, items, total, document_id, sent_at";

fn read_reminder(row: &Row<'_>) -> Result<ReminderRow, StoreError> {
    let id: String = row.get(0)?;
    let party: String = row.get(1)?;
    let date: String = row.get(2)?;
    let currency: String = row.get(4)?;
    let document: Option<String> = row.get(7)?;
    let sent_at: String = row.get(8)?;
    Ok(ReminderRow {
        id: parse(&id, "reminder id")?,
        party: parse(&party, "contact id")?,
        date: parse(&date, "date")?,
        level: row.get(3)?,
        currency: parse(&currency, "commodity id")?,
        items: row.get(5)?,
        total: row.get(6)?,
        document: document.map(|id| parse(&id, "document id")).transpose()?,
        sent_at: parse(&sent_at, "time")?,
    })
}

/// One line of a document as the business reports count it: what the lines taxed under one code
/// came to, or the lines under none.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct CodeAmount {
    pub invoice: InvoiceId,
    pub code: Option<TaxCodeId>,
    /// The sum of the lines' amounts: without tax, or with it where the document's prices
    /// include tax.
    pub amount: i64,
}

/// A line of an entered bill or voucher marked to charge on to a customer.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ChargedCostRow {
    /// The customer it is to be charged on to.
    pub party: PartyId,
    pub invoice: InvoiceId,
    pub kind: String,
    pub date: Date,
    pub currency: CommodityId,
    pub prices_include_tax: bool,
    /// Its place among its document's lines, from nought.
    pub position: i64,
    pub amount: i64,
}

/// What dates a report's documents are taken by: their own, or the day tax fell due on them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DatedBy {
    /// The document's date.
    Date,
    /// The tax point: the date of supply, where it is not the document's own.
    TaxPoint,
}

impl DatedBy {
    fn column(self) -> &'static str {
        match self {
            DatedBy::Date => "i.date",
            DatedBy::TaxPoint => "coalesce(i.supply_date, i.date)",
        }
    }
}

/// The documents a business report counts: those that post, issued or entered, or cancelled
/// after being issued.
const COUNTED: &str = "i.kind IN ('invoice', 'credit_note', 'bill', 'supplier_credit', 'voucher')
       AND i.state IN ('issued', 'cancelled')";

fn bounds(from: Option<Date>, to: Date) -> (String, String) {
    (
        from.map_or_else(|| "0000-01-01".to_owned(), |from| from.to_string()),
        to.to_string(),
    )
}

impl Writer<'_> {
    pub fn insert_reminder(&self, row: &ReminderRow) -> Result<(), StoreError> {
        self.conn
            .prepare_cached(&format!(
                "INSERT INTO reminder ({REMINDER_COLUMNS})
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)"
            ))?
            .execute(params![
                row.id.to_string(),
                row.party.to_string(),
                row.date.to_string(),
                row.level,
                row.currency.to_string(),
                row.items,
                row.total,
                row.document.map(|id| id.to_string()),
                row.sent_at.to_string(),
            ])?;
        Ok(())
    }
}

impl Queries<'_> {
    /// Every reminder sent, or those sent to one customer, oldest first.
    pub fn reminders(&self, party: Option<PartyId>) -> Result<Vec<ReminderRow>, StoreError> {
        let mut statement = self.conn.prepare_cached(&format!(
            "SELECT {REMINDER_COLUMNS} FROM reminder
              WHERE ?1 IS NULL OR party_id = ?1
              ORDER BY date, sent_at, id"
        ))?;
        let mut rows = statement.query(params![party.map(|id| id.to_string())])?;
        let mut found = Vec::new();
        while let Some(row) = rows.next()? {
            found.push(read_reminder(row)?);
        }
        Ok(found)
    }

    /// The documents a business report counts that are dated in the dates, by `dated`: oldest
    /// first, and a day's by number.
    pub fn counted_documents(
        &self,
        from: Option<Date>,
        to: Date,
        dated: DatedBy,
    ) -> Result<Vec<InvoiceRow>, StoreError> {
        let column = dated.column();
        let columns: Vec<String> = INVOICE_COLUMNS
            .split(',')
            .map(|name| format!("i.{}", name.trim()))
            .collect();
        let mut statement = self.conn.prepare_cached(&format!(
            "SELECT {} FROM invoice i
              WHERE {COUNTED} AND {column} BETWEEN ?1 AND ?2
              ORDER BY {column}, i.number, i.id",
            columns.join(", ")
        ))?;
        let (from, to) = bounds(from, to);
        let mut rows = statement.query(params![from, to])?;
        let mut found = Vec::new();
        while let Some(row) = rows.next()? {
            found.push(read_invoice(row)?);
        }
        Ok(found)
    }

    /// The tax kept on each document a business report counts in the dates, by `dated`.
    pub fn counted_taxes(
        &self,
        from: Option<Date>,
        to: Date,
        dated: DatedBy,
    ) -> Result<Vec<(InvoiceId, InvoiceTaxRow)>, StoreError> {
        let column = dated.column();
        let mut statement = self.conn.prepare_cached(&format!(
            "SELECT x.invoice_id, x.id, x.position, x.tax_code_id, x.tax_rate_id, x.rate_num,
                    x.rate_den, x.base, x.amount, x.account_id
               FROM invoice i JOIN invoice_tax x ON x.invoice_id = i.id
              WHERE {COUNTED} AND {column} BETWEEN ?1 AND ?2
              ORDER BY x.invoice_id, x.position"
        ))?;
        let (from, to) = bounds(from, to);
        let mut rows = statement.query(params![from, to])?;
        let mut found = Vec::new();
        while let Some(row) = rows.next()? {
            let invoice: String = row.get(0)?;
            let id: String = row.get(1)?;
            let code: String = row.get(3)?;
            let rate: String = row.get(4)?;
            let account: Option<String> = row.get(9)?;
            found.push((
                parse(&invoice, "document id")?,
                InvoiceTaxRow {
                    id: parse(&id, "tax id")?,
                    position: row.get(2)?,
                    tax_code: parse::<TaxCodeId>(&code, "tax code id")?,
                    tax_rate: parse::<TaxRateId>(&rate, "tax rate id")?,
                    rate: (row.get(5)?, row.get(6)?),
                    base: row.get(7)?,
                    amount: row.get(8)?,
                    account: account.map(|id| parse(&id, "account id")).transpose()?,
                },
            ));
        }
        Ok(found)
    }

    /// What the lines under each tax code, and those under none, came to on each document a
    /// business report counts in the dates, by `dated`.
    pub fn counted_code_amounts(
        &self,
        from: Option<Date>,
        to: Date,
        dated: DatedBy,
    ) -> Result<Vec<CodeAmount>, StoreError> {
        let column = dated.column();
        let mut statement = self.conn.prepare_cached(&format!(
            "SELECT l.invoice_id, l.tax_code_id, SUM(l.amount)
               FROM invoice i JOIN invoice_line l ON l.invoice_id = i.id
              WHERE {COUNTED} AND {column} BETWEEN ?1 AND ?2
              GROUP BY l.invoice_id, l.tax_code_id
              ORDER BY l.invoice_id, min(l.position)"
        ))?;
        let (from, to) = bounds(from, to);
        let mut rows = statement.query(params![from, to])?;
        let mut found = Vec::new();
        while let Some(row) = rows.next()? {
            let invoice: String = row.get(0)?;
            let code: Option<String> = row.get(1)?;
            found.push(CodeAmount {
                invoice: parse(&invoice, "document id")?,
                code: code.map(|id| parse(&id, "tax code id")).transpose()?,
                amount: row.get(2)?,
            });
        }
        Ok(found)
    }

    /// The lines of entered bills and vouchers dated in the dates that are marked to charge on
    /// to a customer, whether or not an invoice has charged them yet, with suppliers' credits
    /// that take such costs back.
    pub fn charged_costs(
        &self,
        from: Option<Date>,
        to: Date,
    ) -> Result<Vec<ChargedCostRow>, StoreError> {
        let mut statement = self.conn.prepare_cached(
            "SELECT l.charge_party_id, i.id, i.kind, i.date, i.currency_id, i.prices_include_tax,
                    l.position, l.amount
               FROM invoice i JOIN invoice_line l ON l.invoice_id = i.id
              WHERE i.kind IN ('bill', 'supplier_credit', 'voucher') AND i.state = 'issued'
                AND l.charge_party_id IS NOT NULL AND i.date BETWEEN ?1 AND ?2
              ORDER BY i.date, i.id, l.position",
        )?;
        let (from, to) = bounds(from, to);
        let mut rows = statement.query(params![from, to])?;
        let mut found = Vec::new();
        while let Some(row) = rows.next()? {
            let party: String = row.get(0)?;
            let invoice: String = row.get(1)?;
            let date: String = row.get(3)?;
            let currency: String = row.get(4)?;
            found.push(ChargedCostRow {
                party: parse(&party, "contact id")?,
                invoice: parse(&invoice, "document id")?,
                kind: row.get(2)?,
                date: parse(&date, "date")?,
                currency: parse(&currency, "commodity id")?,
                prices_include_tax: row.get(5)?,
                position: row.get(6)?,
                amount: row.get(7)?,
            });
        }
        Ok(found)
    }
}
