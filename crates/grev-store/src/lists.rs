//! The book's lists, for taking everything out of it: every row there is, one at a time, however
//! many that are.
//!
//! Where a documented view tells of the same things (`docs/views.md`), a list's columns have the
//! view's names and mean the same, and a test holds them to it. They are fewer. What only helps to
//! group is left out, such as the year of a date, and so is what another column says already. An
//! amount is one column and not two, of whole units and of their places. An account is named by its
//! path, which no other has. An id is there where another list names a row by it.

use grev_domain::{Amount, Rounding, Scale};
use rusqlite::Row;
use rusqlite::types::ValueRef;

use crate::error::StoreError;
use crate::queries::Queries;

/// One of the book's lists.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum BookList {
    Accounts,
    /// The currencies, shares and other things that accounts hold.
    Commodities,
    Transactions,
    /// Each account's part of each transaction.
    Splits,
    Prices,
    /// What each budget plans for each account in each of its periods.
    Budgets,
    Schedules,
    /// What each schedule's transactions are made of.
    ScheduleSplits,
    Rules,
    Contacts,
    /// Every document of the business, bills and quotes included.
    Invoices,
    InvoiceLines,
    InvoiceTax,
    /// Money paid against what is owed, and money paid back.
    Payments,
    /// What was set against what: a payment or a credit note against an invoice, say.
    Settlements,
}

/// A column of a list.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Column {
    pub name: &'static str,
    pub holds: Holds,
}

/// What a column's cells hold.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Holds {
    /// Words as somebody wrote them.
    Words,
    /// One of a few words of the app's own, such as `credit_note`.
    Term,
    /// What another list names the row by, or this one names another's by.
    Id,
    /// A day, `2027-03-14`.
    Day,
    /// A moment in UTC, `2027-03-14T09:26:53Z`.
    Moment,
    /// A whole number of things.
    Count,
    YesNo,
    /// So many of a commodity's smallest units, exactly.
    Amount,
    /// A price or a quantity: an exact fraction.
    Fraction,
    /// A part of a whole, in per cent.
    Percent,
}

impl Holds {
    /// How many columns of SQL one cell is read from.
    const fn width(self) -> usize {
        match self {
            // The units and their places, or what is above the line and what is below it.
            Holds::Amount | Holds::Fraction | Holds::Percent => 2,
            _ => 1,
        }
    }
}

/// One cell of a row.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cell<'a> {
    Nothing,
    /// Words, a term, an id, a day or a moment: the column says which.
    Text(&'a str),
    Count(i64),
    YesNo(bool),
    Amount(Amount, Scale),
    /// The denominator is above nought.
    Fraction(i64, i64),
    /// A part of a whole, as a fraction of one. The denominator is above nought.
    Percent(i64, i64),
}

impl Cell<'_> {
    /// The most decimal places a fraction is written with. One that does not end, such as a third,
    /// is rounded to them.
    pub const MOST_PLACES: u32 = 18;

    /// The same for a percentage.
    pub const MOST_PERCENT_PLACES: u32 = 10;

    /// A figure as decimal text, such as `-54.20`. `None` for anything else.
    pub fn decimal(&self) -> Option<String> {
        match *self {
            Cell::Count(count) => Some(count.to_string()),
            Cell::Amount(amount, scale) => Some(amount.to_decimal(scale)),
            Cell::Fraction(num, den) => Some(decimal(i128::from(num), den, Self::MOST_PLACES)),
            Cell::Percent(num, den) => Some(decimal(
                i128::from(num) * 100,
                den,
                Self::MOST_PERCENT_PLACES,
            )),
            Cell::Nothing | Cell::Text(_) | Cell::YesNo(_) => None,
        }
    }
}

/// `num` over `den` as decimal text, without noughts at its end: exactly where it ends within
/// `places`, and otherwise rounded to them.
fn decimal(num: i128, den: i64, places: u32) -> String {
    let unit = 10_i128.pow(places);
    let scaled = Rounding::HalfAwayFromZero
        .divide(num * unit, i128::from(den))
        .unwrap_or_default();
    let sign = if scaled < 0 { "-" } else { "" };
    let (whole, rest) = (
        scaled.unsigned_abs() / unit.unsigned_abs(),
        scaled.unsigned_abs() % unit.unsigned_abs(),
    );
    let digits = format!("{rest:0width$}", width = places as usize);
    match digits.trim_end_matches('0') {
        "" => format!("{sign}{whole}"),
        kept => format!("{sign}{whole}.{kept}"),
    }
}

/// Columns by their names, each with what it holds.
macro_rules! columns {
    ($($name:ident: $holds:ident),+ $(,)?) => {
        &[$(Column { name: stringify!($name), holds: Holds::$holds }),+]
    };
}

/// A query that can use `a`: every account by its id, with its path, its kind, the sign it reads
/// with, and the commodity it holds.
macro_rules! with_accounts {
    ($sql:literal) => {
        concat!(
            "WITH a AS MATERIALIZED (
                 SELECT id, path, kind, sign, commodity, places FROM report_accounts) ",
            $sql
        )
    };
}

/// How a list is read.
struct Reading {
    columns: &'static [Column],
    /// How many rows there are.
    count: &'static str,
    /// The rows, in the list's order, with [`Holds::width`] columns for each of the list's.
    rows: &'static str,
}

impl BookList {
    /// Every list, in the order they are told of.
    pub const ALL: [BookList; 15] = [
        BookList::Accounts,
        BookList::Commodities,
        BookList::Transactions,
        BookList::Splits,
        BookList::Prices,
        BookList::Budgets,
        BookList::Schedules,
        BookList::ScheduleSplits,
        BookList::Rules,
        BookList::Contacts,
        BookList::Invoices,
        BookList::InvoiceLines,
        BookList::InvoiceTax,
        BookList::Payments,
        BookList::Settlements,
    ];

    /// Its columns, in their order.
    pub const fn columns(self) -> &'static [Column] {
        self.reading().columns
    }

    const fn reading(self) -> Reading {
        match self {
            BookList::Accounts => Reading {
                columns: columns![
                    path: Words, kind: Term, commodity: Words, balance: Amount, code: Words,
                    description: Words, notes: Words, placeholder: YesNo, hidden: YesNo, role: Term,
                    cost_basis: Term, tax: Term,
                ],
                count: "SELECT COUNT(*) FROM report_accounts",
                // As the app lists them: by their places, each followed by those inside it.
                rows: "WITH RECURSIVE tree (id, place, level) AS (
                           SELECT id, printf('%010d%s', position, lower(name)), 1
                             FROM account WHERE parent_id IS NULL
                            UNION ALL
                           SELECT c.id,
                                  tree.place || char(1) || printf('%010d%s', c.position, lower(c.name)),
                                  tree.level + 1
                             FROM account c JOIN tree ON c.parent_id = tree.id
                            WHERE tree.level < 64
                       )
                       SELECT r.path, r.kind, r.commodity,
                              COALESCE(b.quantity, 0) * r.sign, r.places,
                              r.code, r.description, c.notes, r.placeholder, r.hidden,
                              c.role, c.cost_basis, NULLIF(c.tax, 'taxable')
                         FROM tree
                         JOIN report_accounts r ON r.id = tree.id
                         JOIN account c ON c.id = tree.id
                         LEFT JOIN account_balance b ON b.account_id = tree.id
                        ORDER BY tree.place, r.path",
            },
            BookList::Commodities => Reading {
                columns: columns![
                    code: Words, name: Words, kind: Term, exchange: Words, identifier: Words,
                    places: Count, quote_symbol: Words, quote_currency: Words, fetched: YesNo,
                ],
                count: "SELECT COUNT(*) FROM commodity",
                rows: "SELECT code, name, kind, exchange, identifier, scale, quote_symbol,
                              quote_currency, fetch
                         FROM commodity
                        ORDER BY kind, code, exchange",
            },
            BookList::Transactions => Reading {
                columns: columns![
                    date: Day, number: Words, description: Words, notes: Words, contact: Words,
                    currency: Words, trade: Term, closing: YesNo, documents: Count,
                    entered_at: Moment, contact_id: Id, id: Id,
                ],
                count: "SELECT COUNT(*) FROM txn",
                rows: "SELECT t.post_date, t.number, t.description, t.notes, p.name, c.code, d.kind,
                              t.closing,
                              (SELECT COUNT(*) FROM txn_document l WHERE l.txn_id = t.id),
                              t.entered_at, t.party_id, t.id
                         FROM txn t
                         JOIN commodity c ON c.id = t.currency_id
                         LEFT JOIN party p ON p.id = t.party_id
                         LEFT JOIN trade d ON d.id = t.id
                        ORDER BY t.post_date, t.entered_at, t.id",
            },
            BookList::Splits => Reading {
                columns: columns![
                    date: Day, number: Words, description: Words, account: Words, kind: Term,
                    amount: Amount, commodity: Words, other_account: Words, memo: Words,
                    state: Term, action: Words, closing: YesNo, value: Amount, currency: Words,
                    transaction_id: Id,
                ],
                count: "SELECT COUNT(*) FROM split",
                // The view of the same things finds each split's account by itself, and would have
                // to be sorted. Walked by the transactions' order, there is nothing to sort.
                rows: with_accounts!(
                    "SELECT t.post_date, t.number, t.description, a.path, a.kind,
                            s.quantity * a.sign, a.places, a.commodity,
                            (SELECT o.path FROM a o WHERE o.id = (
                                 SELECT CASE WHEN COUNT(DISTINCT x.account_id) = 2
                                             THEN CASE WHEN MIN(x.account_id) = s.account_id
                                                       THEN MAX(x.account_id)
                                                       ELSE MIN(x.account_id) END
                                        END
                                   FROM split x WHERE x.txn_id = s.txn_id)),
                            s.memo,
                            CASE s.reconcile WHEN 'c' THEN 'cleared' WHEN 'y' THEN 'reconciled'
                                 ELSE 'unreconciled' END,
                            s.action, t.closing, s.value, c.scale, c.code, t.id
                       FROM txn t
                      CROSS JOIN split s ON s.txn_id = t.id
                       JOIN a ON a.id = s.account_id
                       JOIN commodity c ON c.id = t.currency_id
                      ORDER BY t.post_date, t.entered_at, t.id, s.position"
                ),
            },
            BookList::Prices => Reading {
                columns: columns![
                    commodity: Words, exchange: Words, commodity_kind: Term, date: Day,
                    price: Fraction, currency: Words, source: Term,
                ],
                count: "SELECT COUNT(*) FROM price",
                rows: "SELECT c.code, c.exchange, c.kind, p.date, p.num, p.den, u.code, p.source
                         FROM commodity c
                        CROSS JOIN price p ON p.commodity_id = c.id
                         JOIN commodity u ON u.id = p.currency_id
                        ORDER BY c.code, c.kind, c.exchange, p.currency_id, p.date, p.source",
            },
            BookList::Budgets => Reading {
                columns: columns![
                    budget: Words, period: Term, starts_on: Day, ends_on: Day, account: Words,
                    amount: Amount, commodity: Words, notes: Words,
                ],
                count: "SELECT COUNT(*)
                          FROM budget b
                          LEFT JOIN budget_line l ON l.budget_id = b.id
                          LEFT JOIN budget_amount x ON x.line_id = l.id",
                // One with nothing planned yet has a row all the same, or it would be lost.
                rows: with_accounts!(
                    "SELECT b.name, b.period,
                            date(b.starts_on, (x.period * m.months) || ' months'),
                            date(b.starts_on, ((x.period + 1) * m.months) || ' months', '-1 day'),
                            a.path, x.amount * a.sign, a.places, a.commodity, b.notes
                       FROM budget b
                       JOIN (SELECT 'month' AS period, 1 AS months UNION ALL
                             SELECT 'quarter', 3 UNION ALL SELECT 'year', 12) m
                         ON m.period = b.period
                       LEFT JOIN budget_line l ON l.budget_id = b.id
                       LEFT JOIN a ON a.id = l.account_id
                       LEFT JOIN budget_amount x ON x.line_id = l.id
                      ORDER BY b.name, b.id, a.path, x.period"
                ),
            },
            BookList::Schedules => Reading {
                columns: columns![
                    description: Words, number: Words, notes: Words, currency: Words,
                    starts_on: Day, frequency: Term, interval: Count, month_day: Count,
                    weekend: Term, times: Count, ends_on: Day, done: Count, next_on: Day,
                    entry: Term, days_ahead: Count, enabled: YesNo, makes_invoices: YesNo, id: Id,
                ],
                count: "SELECT COUNT(*) FROM schedule",
                rows: "SELECT s.description, s.number, s.notes, c.code, s.starts_on, s.frequency,
                              s.interval, s.month_day, s.weekend, s.times, s.ends_on, s.done,
                              s.next_on, s.entry, s.days_ahead, s.enabled,
                              EXISTS (SELECT 1 FROM invoice i WHERE i.schedule_id = s.id), s.id
                         FROM schedule s
                         JOIN commodity c ON c.id = s.currency_id
                        ORDER BY s.description, s.id",
            },
            BookList::ScheduleSplits => Reading {
                columns: columns![
                    schedule: Words, account: Words, amount: Amount, currency: Words, memo: Words,
                    schedule_id: Id,
                ],
                count: "SELECT COUNT(*) FROM schedule_split",
                rows: with_accounts!(
                    "SELECT s.description, a.path, x.amount * a.sign, c.scale, c.code, x.memo, s.id
                       FROM schedule s
                       JOIN schedule_split x ON x.schedule_id = s.id
                       JOIN a ON a.id = x.account_id
                       JOIN commodity c ON c.id = s.currency_id
                      ORDER BY s.description, s.id, x.position"
                ),
            },
            BookList::Rules => Reading {
                columns: columns![
                    place: Count, name: Words, condition: Words, from_account: Words,
                    account: Words, description: Words, enabled: YesNo,
                ],
                count: "SELECT COUNT(*) FROM rule",
                rows: with_accounts!(
                    "SELECT ROW_NUMBER() OVER (ORDER BY r.position, r.id), r.name, r.condition,
                            f.path, a.path, r.description, r.enabled
                       FROM rule r
                       JOIN a ON a.id = r.account_id
                       LEFT JOIN a f ON f.id = r.from_account_id
                      ORDER BY r.position, r.id"
                ),
            },
            BookList::Contacts => Reading {
                columns: columns![
                    name: Words, customer: YesNo, supplier: YesNo, employee: YesNo,
                    customer_number: Words, supplier_number: Words, employee_number: Words,
                    contact: Words, email: Words, phone: Words, address: Words, postcode: Words,
                    city: Words, region: Words, country: Words, delivery_address: Words,
                    delivery_postcode: Words, delivery_city: Words, delivery_region: Words,
                    delivery_country: Words, vat_id: Words, tax_number: Words, registration: Words,
                    exempt_reason: Words, exempt_certificate: Words, exempt_until: Day, iban: Words,
                    bic: Words, currency: Words, terms: Words, discount_percent: Percent,
                    credit_limit: Amount, buyer_reference: Words, endpoint_scheme: Words,
                    endpoint_id: Words, language: Term, document_format: Term, notes: Words,
                    active: YesNo, id: Id,
                ],
                count: "SELECT COUNT(*) FROM party",
                rows: "SELECT r.name, r.customer, r.supplier, r.employee, r.customer_number,
                              r.supplier_number, r.employee_number, r.contact, r.email, r.phone,
                              r.address, r.postcode, r.city, r.region, r.country,
                              p.delivery_address, p.delivery_postcode, p.delivery_city,
                              p.delivery_region, p.delivery_country, r.vat_id, r.tax_number,
                              p.registration, p.exempt_reason, p.exempt_certificate, p.exempt_until,
                              p.iban, p.bic, r.currency, r.terms, p.discount_num, p.discount_den,
                              p.credit_limit, c.scale, p.buyer_reference, p.endpoint_scheme,
                              p.endpoint_id, p.language, p.document_format, p.notes, r.active, r.id
                         FROM report_contacts r
                         JOIN party p ON p.id = r.id
                         JOIN commodity c ON c.id = COALESCE(
                                  p.currency_id, (SELECT base_currency FROM book))
                        ORDER BY r.name, r.id",
            },
            BookList::Invoices => Reading {
                columns: columns![
                    kind: Term, state: Term, number: Words, their_number: Words, date: Day,
                    tax_point: Day, due_date: Day, contact: Words, currency: Words, net: Amount,
                    tax: Amount, rounding: Amount, total: Amount, open: Amount, sign: Count,
                    job: Words, order_reference: Words, buyer_reference: Words, notes: Words,
                    memo: Words, account: Words, contact_id: Id, transaction_id: Id, credits_id: Id,
                    quote_id: Id, schedule_id: Id, document_id: Id, id: Id,
                ],
                count: "SELECT COUNT(*) FROM invoice",
                // What is open is told as the rest of a document's figures are, as printed on it:
                // of a credit note, what of it is not used yet.
                rows: with_accounts!(
                    "SELECT r.kind, r.state, r.number, r.their_number, r.date, r.tax_point,
                            r.due_date, r.contact, r.currency, r.net, r.places, r.tax, r.places,
                            r.rounding, r.places, r.total, r.places,
                            (o.quantity
                               - COALESCE((SELECT SUM(x.amount) FROM allocation x
                                            WHERE x.debit_txn_id = o.txn_id
                                              AND x.account_id = o.account_id), 0)
                               + COALESCE((SELECT SUM(x.amount) FROM allocation x
                                            WHERE x.credit_txn_id = o.txn_id
                                              AND x.account_id = o.account_id), 0))
                              * CASE e.role WHEN 'receivable' THEN 1 ELSE -1 END * r.sign,
                            a.places, r.sign, r.job, i.order_ref, i.buyer_ref, i.notes, i.memo,
                            a.path, r.contact_id, r.transaction_id, r.credits_id, i.quote_id,
                            i.schedule_id, i.document_id, r.id
                       FROM report_invoices r
                       JOIN invoice i ON i.id = r.id
                       LEFT JOIN a ON a.id = i.account_id
                       LEFT JOIN account e ON e.id = i.account_id
                       LEFT JOIN open_item o ON o.txn_id = i.txn_id AND o.account_id = i.account_id
                      ORDER BY r.date, r.kind, r.number, r.id"
                ),
            },
            BookList::InvoiceLines => Reading {
                columns: columns![
                    kind: Term, number: Words, date: Day, contact: Words, line: Count,
                    description: Words, quantity: Fraction, unit: Words, price: Fraction,
                    discount_percent: Percent, amount: Amount, currency: Words, tax_code: Words,
                    account: Words, period_from: Day, period_to: Day, card: YesNo, job: Words,
                    charge_to: Words, receipt_id: Id, invoice_id: Id,
                ],
                count: "SELECT COUNT(*) FROM invoice_line",
                rows: with_accounts!(
                    "SELECT i.kind, i.number, i.date, p.name,
                            ROW_NUMBER() OVER (PARTITION BY i.date, i.kind, i.number, i.id
                                                   ORDER BY x.position, x.id),
                            x.description, x.quantity_num, x.quantity_den, x.unit,
                            x.price_num, x.price_den, x.discount_num, x.discount_den,
                            x.amount, c.scale, c.code, t.code, a.path, x.period_from, x.period_to,
                            x.card, j.name, h.name, x.receipt_id, i.id
                       FROM invoice i
                       JOIN invoice_line x ON x.invoice_id = i.id
                       JOIN party p ON p.id = i.party_id
                       JOIN commodity c ON c.id = i.currency_id
                       LEFT JOIN tax_code t ON t.id = x.tax_code_id
                       LEFT JOIN a ON a.id = x.account_id
                       LEFT JOIN job j ON j.id = x.job_id
                       LEFT JOIN party h ON h.id = x.charge_party_id
                      ORDER BY i.date, i.kind, i.number, i.id, x.position, x.id"
                ),
            },
            BookList::InvoiceTax => Reading {
                columns: columns![
                    kind: Term, number: Words, tax_point: Day, contact: Words, tax_code: Words,
                    tax_rate: Words, rate_percent: Percent, base: Amount, amount: Amount,
                    currency: Words, sign: Count, account: Words, invoice_id: Id,
                ],
                count: "SELECT COUNT(*) FROM invoice_tax",
                rows: with_accounts!(
                    "SELECT r.kind, r.number, r.tax_point, r.contact, t.code, k.code,
                            x.rate_num, x.rate_den, x.base, r.places, x.amount, r.places,
                            r.currency, r.sign, a.path, r.id
                       FROM report_invoices r
                       JOIN invoice_tax x ON x.invoice_id = r.id
                       JOIN tax_code t ON t.id = x.tax_code_id
                       JOIN tax_rate k ON k.id = x.tax_rate_id
                       LEFT JOIN a ON a.id = x.account_id
                      ORDER BY r.date, r.kind, r.number, r.id, x.position"
                ),
            },
            BookList::Payments => Reading {
                columns: columns![
                    date: Day, kind: Term, side: Term, contact: Words, number: Words,
                    description: Words, amount: Amount, open: Amount, currency: Words,
                    money_account: Words, account: Words, contact_id: Id, transaction_id: Id,
                ],
                count: "SELECT COUNT(*) FROM open_item o
                         WHERE o.money_id IS NOT NULL
                           AND NOT EXISTS (SELECT 1 FROM invoice i
                                            WHERE i.txn_id = o.txn_id AND i.state <> 'draft')",
                // The money itself is never less than nothing: the kind says which way it went.
                rows: with_accounts!(
                    "SELECT r.date, r.kind, r.side, r.contact, r.number, r.description,
                            abs(r.amount), r.places, abs(r.open), r.places, r.currency, m.path,
                            r.account, r.contact_id, r.transaction_id
                       FROM report_open_items r
                       JOIN open_item o ON o.txn_id = r.transaction_id
                                       AND o.account_id = r.account_id
                       LEFT JOIN a m ON m.id = o.money_id
                      WHERE r.kind IN ('payment', 'refund')
                      ORDER BY o.post_date, o.entered_at, o.txn_id, o.account_id"
                ),
            },
            BookList::Settlements => Reading {
                columns: columns![
                    date: Day, side: Term, contact: Words, kind: Term, number: Words,
                    against_kind: Term, against_number: Words, amount: Amount, currency: Words,
                    contact_id: Id, transaction_id: Id, against_transaction_id: Id,
                ],
                count: "SELECT COUNT(*) FROM allocation",
                // First what settles, then what is settled by it. A customer owes what is debited
                // to them, and a supplier is owed what is credited.
                rows: with_accounts!(
                    ", item AS NOT MATERIALIZED (
                         SELECT o.txn_id, o.account_id,
                                CASE WHEN i.id IS NOT NULL THEN i.kind
                                     WHEN o.money_id IS NULL THEN 'other'
                                     WHEN o.quantity
                                          * CASE e.role WHEN 'receivable' THEN 1 ELSE -1 END < 0
                                     THEN 'payment' ELSE 'refund' END AS kind,
                                CASE WHEN i.id IS NOT NULL THEN i.number ELSE o.number END AS number
                           FROM open_item o
                           JOIN account e ON e.id = o.account_id
                           LEFT JOIN invoice i ON i.txn_id = o.txn_id AND i.state <> 'draft'),
                     pair AS NOT MATERIALIZED (
                         SELECT x.*,
                                CASE e.role WHEN 'receivable' THEN 'sales' ELSE 'purchases' END
                                    AS side,
                                CASE e.role WHEN 'receivable' THEN x.credit_txn_id
                                     ELSE x.debit_txn_id END AS settles,
                                CASE e.role WHEN 'receivable' THEN x.debit_txn_id
                                     ELSE x.credit_txn_id END AS settled
                           FROM allocation x JOIN account e ON e.id = x.account_id)
                     SELECT x.date, x.side, p.name, s.kind, s.number, d.kind, d.number,
                            x.amount, a.places, a.commodity, x.party_id, x.settles, x.settled
                       FROM pair x
                       JOIN a ON a.id = x.account_id
                       JOIN party p ON p.id = x.party_id
                       LEFT JOIN item s ON s.txn_id = x.settles AND s.account_id = x.account_id
                       LEFT JOIN item d ON d.txn_id = x.settled AND d.account_id = x.account_id
                      ORDER BY x.date, p.name, x.id"
                ),
            },
        }
    }
}

impl Queries<'_> {
    /// How many rows a list has.
    pub fn list_length(&self, list: BookList) -> Result<u64, StoreError> {
        let count: i64 = self
            .conn
            .query_row(list.reading().count, [], |row| row.get(0))?;
        u64::try_from(count).map_err(StoreError::corrupt)
    }

    /// Hands every row of a list to `each`, in the list's order, a cell for each of its columns.
    /// The first error `each` gives is the end of it.
    pub fn each_row<E: From<StoreError>>(
        &self,
        list: BookList,
        mut each: impl FnMut(&[Cell<'_>]) -> Result<(), E>,
    ) -> Result<(), E> {
        let reading = list.reading();
        let mut statement = self.conn.prepare(reading.rows).map_err(StoreError::from)?;
        let mut rows = statement.query([]).map_err(StoreError::from)?;
        while let Some(row) = rows.next().map_err(StoreError::from)? {
            each(&read_cells(row, reading.columns)?)?;
        }
        Ok(())
    }
}

fn read_cells<'row>(row: &'row Row<'_>, columns: &[Column]) -> Result<Vec<Cell<'row>>, StoreError> {
    let mut cells = Vec::with_capacity(columns.len());
    let mut at = 0;
    for column in columns {
        let odd = |found: ValueRef<'_>| {
            let what = found.data_type();
            StoreError::corrupt(format!("`{}` holds {what}", column.name))
        };
        let whole = |found: ValueRef<'_>| found.as_i64().map_err(|_| odd(found));
        let value = row.get_ref(at)?;
        let beside = if column.holds.width() == 2 {
            row.get_ref(at + 1)?
        } else {
            ValueRef::Null
        };
        at += column.holds.width();
        cells.push(if value == ValueRef::Null {
            Cell::Nothing
        } else {
            match column.holds {
                Holds::Words | Holds::Term | Holds::Id | Holds::Day | Holds::Moment => {
                    Cell::Text(value.as_str().map_err(|_| odd(value))?)
                }
                Holds::Count => Cell::Count(whole(value)?),
                Holds::YesNo => Cell::YesNo(whole(value)? != 0),
                Holds::Amount => {
                    let places = u8::try_from(whole(beside)?).map_err(StoreError::corrupt)?;
                    let scale = Scale::new(places).map_err(StoreError::corrupt)?;
                    Cell::Amount(Amount::from_minor(whole(value)?), scale)
                }
                Holds::Fraction | Holds::Percent => {
                    let (num, den) = (whole(value)?, whole(beside)?);
                    if den <= 0 {
                        return Err(odd(beside));
                    }
                    if column.holds == Holds::Percent {
                        Cell::Percent(num, den)
                    } else {
                        Cell::Fraction(num, den)
                    }
                }
            }
        });
    }
    Ok(cells)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::copies::tests::household;
    use crate::store::Store;

    #[test]
    fn every_list_is_read_from_as_many_columns_as_its_cells_need() {
        let book = household();
        let store = Store::open_to_read(book.dir.path()).unwrap();
        for list in BookList::ALL {
            let reading = list.reading();
            let needed: usize = reading
                .columns
                .iter()
                .map(|column| column.holds.width())
                .sum();
            let statement = store.conn().prepare(reading.rows).unwrap();
            assert_eq!(statement.column_count(), needed, "{list:?}");
            let mut names: Vec<_> = reading.columns.iter().map(|column| column.name).collect();
            names.sort_unstable();
            names.dedup();
            assert_eq!(names.len(), reading.columns.len(), "{list:?}");

            let mut found = 0;
            store
                .read()
                .each_row(list, |cells| {
                    assert_eq!(cells.len(), reading.columns.len(), "{list:?}");
                    found += 1;
                    Ok::<_, StoreError>(())
                })
                .unwrap();
            assert_eq!(
                store.read().list_length(list).unwrap(),
                found,
                "{list:?} is as long as it says"
            );
        }
    }

    #[test]
    fn a_figure_is_written_exactly_where_it_ends() {
        let two = Scale::new(2).unwrap();
        for (cell, written) in [
            (Cell::Amount(Amount::from_minor(-5420), two), "-54.20"),
            (Cell::Amount(Amount::from_minor(5), two), "0.05"),
            (
                Cell::Amount(Amount::from_minor(1500), Scale::new(0).unwrap()),
                "1500",
            ),
            (Cell::Fraction(3749, 20), "187.45"),
            (Cell::Fraction(-1, 4), "-0.25"),
            (Cell::Fraction(12, 1), "12"),
            (Cell::Fraction(0, 7), "0"),
            (Cell::Fraction(1, 3), "0.333333333333333333"),
            (Cell::Fraction(-2, 3), "-0.666666666666666667"),
            (Cell::Fraction(i64::MAX, 1), "9223372036854775807"),
            (Cell::Fraction(1, i64::MAX), "0"),
            (Cell::Percent(19, 100), "19"),
            (Cell::Percent(13, 200), "6.5"),
            (Cell::Percent(1, 3), "33.3333333333"),
            (Cell::Percent(0, 1), "0"),
            (Cell::Count(-1), "-1"),
        ] {
            assert_eq!(cell.decimal().as_deref(), Some(written), "{cell:?}");
        }
        for cell in [Cell::Nothing, Cell::Text("5"), Cell::YesNo(true)] {
            assert_eq!(cell.decimal(), None, "{cell:?}");
        }
    }
}
