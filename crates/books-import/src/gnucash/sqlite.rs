//! GnuCash's SQLite file format.
//!
//! The database is opened read-only. Table and column names follow GnuCash's SQL backend
//! (`libgnucash/backend/sql`): amounts are two integer columns, `_num` and `_denom`; moments
//! are UTC text; calendar dates are `YYYYMMDD`; and anything else an object carries lives in
//! the `slots` table, keyed by the object's guid.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

use jiff::tz::TimeZone;
use rusqlite::types::ValueRef;
use rusqlite::{Connection, OpenFlags, OptionalExtension};

use super::{
    CommodityRef, DiscountKind, DiscountWhen, Format, GcAccount, GcAddress, GcBillTerm, GcBudget,
    GcBudgetAmount, GcCommodity, GcCustomer, GcEmployee, GcEntry, GcEntrySide, GcInvoice, GcJob,
    GcLot, GcOwner, GcPrice, GcRecurrence, GcSchedule, GcSplit, GcTaxLine, GcTaxTable, GcTemplate,
    GcTemplateSplit, GcTransaction, GcVendor, GnuCashBook, OwnerKind, Rational, TermKind,
    calendar_date, posting_date, stored_time,
};
use crate::error::ImportError;

/// GnuCash's numbers for the kinds of value a slot holds.
const SLOT_INT64: i64 = 1;
const SLOT_STRING: i64 = 4;
const SLOT_GUID: i64 = 5;
const SLOT_FRAME: i64 = 9;
const SLOT_GDATE: i64 = 10;

/// The slots that tie lots and transactions to the business records, by their whole path.
const BUSINESS_SLOTS: &[&str] = &[
    "gncInvoice/invoice-guid",
    "gncOwner/owner-type",
    "gncOwner/owner-guid",
    "trans-date-due",
    "trans-txn-type",
    "credit-note",
    "job-rate",
];

pub(super) fn read(path: &Path, zone: &TimeZone) -> Result<GnuCashBook, ImportError> {
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let conn = Connection::open_with_flags(path, flags)?;

    let tables: HashSet<String> = conn
        .prepare("SELECT name FROM sqlite_master WHERE type = 'table'")?
        .query_map([], |row| row.get(0))?
        .collect::<Result<_, _>>()?;
    let required = ["books", "accounts", "commodities", "transactions", "splits"];
    if !required.iter().all(|table| tables.contains(*table)) {
        return Err(ImportError::NotGnuCash {
            path: path.to_owned(),
        });
    }

    let mut book = GnuCashBook::new(Format::Sqlite);

    let template_root: Option<String> = conn
        .query_row("SELECT root_template_guid FROM books LIMIT 1", [], |row| {
            row.get(0)
        })
        .optional()?
        .flatten();

    // Commodities, by guid, because accounts and transactions refer to them that way.
    let mut commodities: HashMap<String, CommodityRef> = HashMap::new();
    let mut statement = conn.prepare(
        "SELECT guid, namespace, mnemonic, fullname, fraction, cusip, quote_flag FROM commodities",
    )?;
    let mut rows = statement.query([])?;
    while let Some(row) = rows.next()? {
        let guid: String = row.get(0)?;
        let reference = CommodityRef {
            space: row.get::<_, Option<String>>(1)?.unwrap_or_default(),
            code: row.get::<_, Option<String>>(2)?.unwrap_or_default(),
        };
        if !reference.is_template() && !reference.code.is_empty() {
            book.commodities.push(GcCommodity {
                reference: reference.clone(),
                name: row.get::<_, Option<String>>(3)?.unwrap_or_default(),
                fraction: row.get(4)?,
                identifier: row
                    .get::<_, Option<String>>(5)?
                    .unwrap_or_default()
                    .trim()
                    .to_owned(),
                get_quotes: row.get::<_, Option<i64>>(6)?.unwrap_or(0) != 0,
            });
        }
        commodities.insert(guid, reference);
    }

    let notes = string_slots(&conn, "notes")?;

    // Accounts, leaving out the tree that only holds templates.
    let mut accounts = Vec::new();
    let mut statement = conn.prepare(
        "SELECT guid, name, account_type, commodity_guid, parent_guid, code, description,
                hidden, placeholder
           FROM accounts",
    )?;
    let mut rows = statement.query([])?;
    while let Some(row) = rows.next()? {
        let guid: String = row.get(0)?;
        let commodity: Option<String> = row.get(3)?;
        accounts.push(GcAccount {
            notes: notes.get(&guid).cloned().unwrap_or_default(),
            guid,
            name: row.get::<_, Option<String>>(1)?.unwrap_or_default(),
            account_type: row.get::<_, Option<String>>(2)?.unwrap_or_default(),
            commodity: commodity.and_then(|guid| commodities.get(&guid).cloned()),
            parent: row.get(4)?,
            code: row.get::<_, Option<String>>(5)?.unwrap_or_default(),
            description: row.get::<_, Option<String>>(6)?.unwrap_or_default(),
            hidden: row.get::<_, Option<i64>>(7)?.unwrap_or(0) != 0,
            placeholder: row.get::<_, Option<i64>>(8)?.unwrap_or(0) != 0,
        });
    }
    let templates = template_accounts(&accounts, template_root.as_deref());
    accounts.retain(|account| !templates.contains(&account.guid));
    book.accounts = accounts;

    // Splits, gathered by transaction, in the order GnuCash wrote them.
    let mut splits_by_txn: HashMap<String, Vec<GcSplit>> = HashMap::new();
    // The split a gain was posted for, by the guid of the split that posts it.
    let gains_sources = guid_slots(&conn, "gains-source")?;
    let mut statement = conn.prepare(
        "SELECT tx_guid, guid, account_guid, memo, action, reconcile_state,
                value_num, value_denom, quantity_num, quantity_denom, lot_guid
           FROM splits ORDER BY rowid",
    )?;
    let mut rows = statement.query([])?;
    while let Some(row) = rows.next()? {
        let txn: String = row.get(0)?;
        let rational = |num: Option<i64>, den: Option<i64>| match (num, den) {
            (Some(num), Some(den)) if den > 0 => Some(Rational { num, den }),
            _ => None,
        };
        let guid: String = row.get(1)?;
        splits_by_txn.entry(txn).or_default().push(GcSplit {
            gains_source: gains_sources.get(&guid).cloned(),
            lot: row
                .get::<_, Option<String>>(10)?
                .filter(|lot| !lot.trim().is_empty()),
            guid,
            account: row.get::<_, Option<String>>(2)?.unwrap_or_default(),
            memo: row.get::<_, Option<String>>(3)?.unwrap_or_default(),
            action: row.get::<_, Option<String>>(4)?.unwrap_or_default(),
            state: row
                .get::<_, Option<String>>(5)?
                .and_then(|state| state.chars().next())
                .unwrap_or('n'),
            value: rational(row.get(6)?, row.get(7)?),
            quantity: rational(row.get(8)?, row.get(9)?),
        });
    }

    let posted_dates = date_slots(&conn, "date-posted")?;
    let void_reasons = string_slots(&conn, "void-reason")?;
    let closing = marked_slots(&conn, "book_closing")?;
    let template_slots = template_slots(&conn)?;
    let mut business_slots = business_slots(&conn)?;

    let mut statement = conn.prepare(
        "SELECT guid, currency_guid, num, post_date, enter_date, description FROM transactions",
    )?;
    let mut rows = statement.query([])?;
    while let Some(row) = rows.next()? {
        let guid: String = row.get(0)?;
        let splits = splits_by_txn.remove(&guid).unwrap_or_default();
        let currency: Option<String> = row.get(1)?;
        if splits
            .iter()
            .any(|split| templates.contains(&split.account))
        {
            book.templates.push(GcTemplate {
                notes: notes.get(&guid).cloned().unwrap_or_default(),
                currency: currency.and_then(|guid| commodities.get(&guid).cloned()),
                number: row.get::<_, Option<String>>(2)?.unwrap_or_default(),
                description: row.get::<_, Option<String>>(5)?.unwrap_or_default(),
                splits: splits
                    .iter()
                    .map(|split| {
                        let slots = template_slots.get(&split.guid).cloned().unwrap_or_default();
                        GcTemplateSplit {
                            guid: split.guid.clone(),
                            template_account: split.account.clone(),
                            account: slots.account,
                            memo: split.memo.clone(),
                            debit_formula: slots.debit_formula,
                            credit_formula: slots.credit_formula,
                            debit: slots.debit,
                            credit: slots.credit,
                        }
                    })
                    .collect(),
                guid,
            });
            continue;
        }
        let posted_text: Option<String> = row.get(3)?;
        let entered_text: Option<String> = row.get(4)?;
        let posted = posted_dates.get(&guid).copied().or_else(|| {
            posted_text
                .as_deref()
                .and_then(stored_time)
                .map(|moment| posting_date(moment, zone))
        });
        let voided =
            void_reasons.contains_key(&guid) || splits.iter().any(|split| split.state == 'v');
        book.transactions.push(GcTransaction {
            notes: notes.get(&guid).cloned().unwrap_or_default(),
            currency: currency.and_then(|guid| commodities.get(&guid).cloned()),
            number: row.get::<_, Option<String>>(2)?.unwrap_or_default(),
            posted,
            entered: entered_text.as_deref().and_then(stored_time),
            description: row.get::<_, Option<String>>(5)?.unwrap_or_default(),
            voided,
            closing: closing.contains(&guid),
            invoice: business_slots.invoices.remove(&guid),
            due: business_slots
                .due
                .remove(&guid)
                .as_deref()
                .and_then(stored_time)
                .map(|moment| posting_date(moment, zone)),
            kind: business_slots
                .kinds
                .remove(&guid)
                .and_then(|kind| kind.trim().chars().next()),
            splits,
            guid,
        });
    }

    let count = |table: &str| -> Result<u64, ImportError> {
        if !tables.contains(table) {
            return Ok(0);
        }
        let rows: i64 =
            conn.query_row(&format!("SELECT COUNT(*) FROM \"{table}\""), [], |row| {
                row.get(0)
            })?;
        Ok(rows.unsigned_abs())
    };
    let mut recurrences = if tables.contains("recurrences") {
        recurrences_by_owner(&conn)?
    } else {
        HashMap::new()
    };
    if tables.contains("schedxactions") {
        book.schedules = schedules(&conn, &mut recurrences)?;
    }
    if tables.contains("budgets") {
        book.budgets = budgets(&conn, tables.contains("budget_amounts"), &mut recurrences)?;
    }
    // The features a book uses are slots in a frame named `features`, each by its name.
    book.features = conn
        .prepare("SELECT name FROM slots WHERE name LIKE 'features/%' ORDER BY id")?
        .query_map([], |row| row.get::<_, String>(0))?
        .map(|name| name.map(|name| name.trim_start_matches("features/").to_owned()))
        .collect::<Result<_, _>>()?;

    if tables.contains("prices") {
        book.prices = prices(&conn, &commodities, zone)?;
    }

    if tables.contains("lots") {
        let titles = string_slots(&conn, "title")?;
        let lot_notes = string_slots(&conn, "notes")?;
        let said = |found: &HashMap<String, String>, guid: &str| {
            found.get(guid).is_some_and(|text| !text.trim().is_empty())
        };
        let mut statement = conn.prepare("SELECT guid, account_guid FROM lots ORDER BY rowid")?;
        let mut rows = statement.query([])?;
        while let Some(row) = rows.next()? {
            let guid: String = row.get(0)?;
            let owner = business_slots
                .owner_kinds
                .remove(&guid)
                .and_then(OwnerKind::from_number)
                .zip(business_slots.owner_guids.remove(&guid))
                .map(|(kind, guid)| GcOwner { kind, guid });
            book.lots.push(GcLot {
                titled: said(&titles, &guid) || said(&lot_notes, &guid),
                account: row.get::<_, Option<String>>(1)?.unwrap_or_default(),
                invoice: business_slots.invoices.remove(&guid),
                owner,
                guid,
            });
        }
    }

    read_business(
        &conn,
        &tables,
        &commodities,
        &mut business_slots,
        zone,
        &mut book,
    )?;
    book.business.orders = count("orders")?;
    Ok(book)
}

/// What the business slots say, by the guid of the object each belongs to.
#[derive(Default)]
struct BusinessSlots {
    /// `gncInvoice/invoice-guid`, on lots and transactions.
    invoices: HashMap<String, String>,
    /// `gncOwner/owner-type` and `gncOwner/owner-guid`, on lots.
    owner_kinds: HashMap<String, i64>,
    owner_guids: HashMap<String, String>,
    /// `trans-date-due`, as stored.
    due: HashMap<String, String>,
    /// `trans-txn-type`.
    kinds: HashMap<String, String>,
    /// `credit-note`, on invoices.
    credit_notes: HashSet<String>,
    /// `job-rate`, on jobs.
    job_rates: HashMap<String, Rational>,
    counters: BTreeMap<String, i64>,
    counter_formats: BTreeMap<String, String>,
    options: BTreeMap<String, String>,
}

/// Reads every business slot in one pass. A slot inside a frame is kept under the frame's own
/// guid, which a slot of the frame's name holds; frames are followed back to what they belong
/// to.
fn business_slots(conn: &Connection) -> Result<BusinessSlots, ImportError> {
    let mut frames: HashMap<String, String> = HashMap::new();
    let mut statement =
        conn.prepare("SELECT obj_guid, guid_val FROM slots WHERE slot_type = ?1")?;
    let mut rows = statement.query([SLOT_FRAME])?;
    while let Some(row) = rows.next()? {
        let owner: String = row.get(0)?;
        if let Some(frame) = row.get::<_, Option<String>>(1)? {
            frames.insert(frame, owner);
        }
    }
    let owner_of = |guid: String| {
        let mut guid = guid;
        // Frames nest only a few deep; the limit stops a damaged file going round in circles.
        for _ in 0..8 {
            match frames.get(&guid) {
                Some(owner) => guid = owner.clone(),
                None => break,
            }
        }
        guid
    };

    let mut found = BusinessSlots::default();
    let names = BUSINESS_SLOTS
        .iter()
        .map(|name| format!("'{name}'"))
        .collect::<Vec<_>>()
        .join(", ");
    let mut statement = conn.prepare(&format!(
        "SELECT obj_guid, name, int64_val, string_val, guid_val, timespec_val, numeric_val_num,
                numeric_val_denom
           FROM slots
          WHERE name IN ({names}) OR name LIKE 'counters/%' OR name LIKE 'counter_formats/%'
                OR name LIKE 'options/Business/%'"
    ))?;
    let mut rows = statement.query([])?;
    while let Some(row) = rows.next()? {
        let owner = owner_of(row.get::<_, String>(0)?);
        let name: String = row.get(1)?;
        let number: Option<i64> = row.get(2)?;
        let text: Option<String> = row.get(3)?;
        let guid = row
            .get::<_, Option<String>>(4)?
            .map(|guid| guid.trim().to_owned())
            .filter(|guid| !guid.is_empty());
        let time: Option<String> = row.get(5)?;
        let numeric = match (row.get::<_, Option<i64>>(6)?, row.get::<_, Option<i64>>(7)?) {
            (Some(num), Some(den)) if den > 0 => Some(Rational { num, den }),
            _ => None,
        };
        match name.as_str() {
            "gncInvoice/invoice-guid" => {
                if let Some(guid) = guid {
                    found.invoices.insert(owner, guid);
                }
            }
            "gncOwner/owner-type" => {
                if let Some(number) = number {
                    found.owner_kinds.insert(owner, number);
                }
            }
            "gncOwner/owner-guid" => {
                if let Some(guid) = guid {
                    found.owner_guids.insert(owner, guid);
                }
            }
            "trans-date-due" => {
                if let Some(time) = time {
                    found.due.insert(owner, time);
                }
            }
            "trans-txn-type" => {
                if let Some(text) = text {
                    found.kinds.insert(owner, text);
                }
            }
            "credit-note" => {
                if number.is_some_and(|number| number != 0) {
                    found.credit_notes.insert(owner);
                }
            }
            "job-rate" => {
                if let Some(rate) = numeric {
                    found.job_rates.insert(owner, rate);
                }
            }
            other => {
                if let Some(counter) = other.strip_prefix("counters/") {
                    if let Some(number) = number {
                        found.counters.insert(counter.to_owned(), number);
                    }
                } else if let Some(counter) = other.strip_prefix("counter_formats/") {
                    if let Some(text) = text {
                        found.counter_formats.insert(counter.to_owned(), text);
                    }
                } else if let Some(option) = other.strip_prefix("options/Business/")
                    && let Some(text) = text.or(guid)
                {
                    found.options.insert(option.to_owned(), text);
                }
            }
        }
    }
    Ok(found)
}

/// A table's columns, by name, so that a table from an older GnuCash, which lacks some, still
/// reads.
struct Columns(HashMap<String, usize>);

impl Columns {
    fn of(statement: &rusqlite::Statement<'_>) -> Self {
        Self(
            statement
                .column_names()
                .enumerate()
                .map(|(index, name)| (name.to_owned(), index))
                .collect(),
        )
    }

    fn value<'row>(&self, row: &'row rusqlite::Row<'_>, name: &str) -> Option<ValueRef<'row>> {
        let index = *self.0.get(name)?;
        row.get_ref(index).ok()
    }

    /// Text, or a number written as text; empty when missing.
    fn text(&self, row: &rusqlite::Row<'_>, name: &str) -> String {
        match self.value(row, name) {
            Some(ValueRef::Text(text)) => String::from_utf8_lossy(text).into_owned(),
            Some(ValueRef::Integer(number)) => number.to_string(),
            _ => String::new(),
        }
    }

    /// A guid naming another record, or `None` when there is none.
    fn guid(&self, row: &rusqlite::Row<'_>, name: &str) -> Option<String> {
        Some(self.text(row, name).trim().to_owned()).filter(|guid| !guid.is_empty())
    }

    fn number(&self, row: &rusqlite::Row<'_>, name: &str) -> Option<i64> {
        match self.value(row, name)? {
            ValueRef::Integer(number) => Some(number),
            ValueRef::Text(text) => std::str::from_utf8(text).ok()?.trim().parse().ok(),
            _ => None,
        }
    }

    fn flag(&self, row: &rusqlite::Row<'_>, name: &str, otherwise: bool) -> bool {
        self.number(row, name)
            .map_or(otherwise, |number| number != 0)
    }

    /// An amount kept as `name_num` and `name_denom`: nought where the column is missing or
    /// empty, and `None` where it cannot be an amount.
    fn amount(&self, row: &rusqlite::Row<'_>, name: &str) -> Option<Rational> {
        match (
            self.number(row, &format!("{name}_num")),
            self.number(row, &format!("{name}_denom")),
        ) {
            (Some(num), Some(den)) => (den > 0).then_some(Rational { num, den }),
            _ => Some(Rational::ZERO),
        }
    }

    /// The date of a moment kept in UTC, as GnuCash shows it.
    fn date(
        &self,
        row: &rusqlite::Row<'_>,
        name: &str,
        zone: &TimeZone,
    ) -> Option<books_domain::Date> {
        stored_time(&self.text(row, name)).map(|moment| posting_date(moment, zone))
    }

    fn currency(
        &self,
        row: &rusqlite::Row<'_>,
        name: &str,
        commodities: &HashMap<String, CommodityRef>,
    ) -> Option<CommodityRef> {
        commodities.get(&self.guid(row, name)?).cloned()
    }

    /// A customer, job, vendor or employee, kept as `name_type` and `name_guid`.
    fn owner(&self, row: &rusqlite::Row<'_>, name: &str) -> Option<GcOwner> {
        Some(GcOwner {
            kind: OwnerKind::from_number(self.number(row, &format!("{name}_type"))?)?,
            guid: self.guid(row, &format!("{name}_guid"))?,
        })
    }

    /// An address kept as `name_name`, `name_addr1` and so on.
    fn address(&self, row: &rusqlite::Row<'_>, name: &str) -> GcAddress {
        let part = |field: &str| self.text(row, &format!("{name}_{field}"));
        GcAddress {
            name: part("name"),
            lines: [part("addr1"), part("addr2"), part("addr3"), part("addr4")],
            phone: part("phone"),
            fax: part("fax"),
            email: part("email"),
        }
    }
}

/// Runs a query over every row of a table, with its columns by name.
fn each_row(
    conn: &Connection,
    sql: &str,
    mut take: impl FnMut(&Columns, &rusqlite::Row<'_>),
) -> Result<(), ImportError> {
    let mut statement = conn.prepare(sql)?;
    let columns = Columns::of(&statement);
    let mut rows = statement.query([])?;
    while let Some(row) = rows.next()? {
        take(&columns, row);
    }
    Ok(())
}

/// GnuCash's numbers for whether prices include tax, as its customers table keeps them.
fn tax_included(number: Option<i64>) -> String {
    match number {
        Some(1) => "YES",
        Some(2) => "NO",
        _ => "USEGLOBAL",
    }
    .to_owned()
}

/// The business records, from the tables GnuCash's SQL backend keeps them in.
fn read_business(
    conn: &Connection,
    tables: &HashSet<String>,
    commodities: &HashMap<String, CommodityRef>,
    slots: &mut BusinessSlots,
    zone: &TimeZone,
    book: &mut GnuCashBook,
) -> Result<(), ImportError> {
    let business = &mut book.business;
    business.counters = std::mem::take(&mut slots.counters);
    business.counter_formats = std::mem::take(&mut slots.counter_formats);
    business.options = std::mem::take(&mut slots.options);

    if tables.contains("customers") {
        each_row(conn, "SELECT * FROM customers ORDER BY rowid", |c, row| {
            business.customers.push(GcCustomer {
                guid: c.text(row, "guid"),
                id: c.text(row, "id").trim().to_owned(),
                name: c.text(row, "name"),
                address: c.address(row, "addr"),
                ship_address: c.address(row, "shipaddr"),
                notes: c.text(row, "notes"),
                active: c.flag(row, "active", true),
                discount: c.amount(row, "discount"),
                credit_limit: c.amount(row, "credit"),
                currency: c.currency(row, "currency", commodities),
                terms: c.guid(row, "terms"),
                tax_included: tax_included(c.number(row, "tax_included")),
                own_tax: c.flag(row, "tax_override", false),
                tax_table: c
                    .flag(row, "tax_override", false)
                    .then(|| c.guid(row, "taxtable"))
                    .flatten(),
            });
        })?;
    }
    if tables.contains("vendors") {
        each_row(conn, "SELECT * FROM vendors ORDER BY rowid", |c, row| {
            business.vendors.push(GcVendor {
                guid: c.text(row, "guid"),
                id: c.text(row, "id").trim().to_owned(),
                name: c.text(row, "name"),
                address: c.address(row, "addr"),
                notes: c.text(row, "notes"),
                active: c.flag(row, "active", true),
                currency: c.currency(row, "currency", commodities),
                terms: c.guid(row, "terms"),
                tax_included: c.text(row, "tax_inc").trim().to_owned(),
                own_tax: c.flag(row, "tax_override", false),
                tax_table: c
                    .flag(row, "tax_override", false)
                    .then(|| c.guid(row, "tax_table"))
                    .flatten(),
            });
        })?;
    }
    if tables.contains("employees") {
        each_row(conn, "SELECT * FROM employees ORDER BY rowid", |c, row| {
            business.employees.push(GcEmployee {
                guid: c.text(row, "guid"),
                id: c.text(row, "id").trim().to_owned(),
                username: c.text(row, "username"),
                address: c.address(row, "addr"),
                active: c.flag(row, "active", true),
                currency: c.currency(row, "currency", commodities),
                card_account: c.guid(row, "ccard_guid"),
                rate: c.amount(row, "rate"),
            });
        })?;
    }
    if tables.contains("jobs") {
        each_row(conn, "SELECT * FROM jobs ORDER BY rowid", |c, row| {
            let guid = c.text(row, "guid");
            business.jobs.push(GcJob {
                id: c.text(row, "id").trim().to_owned(),
                name: c.text(row, "name"),
                reference: c.text(row, "reference"),
                active: c.flag(row, "active", true),
                owner: c.owner(row, "owner"),
                rate: slots.job_rates.remove(&guid),
                guid,
            });
        })?;
    }
    if tables.contains("billterms") {
        each_row(conn, "SELECT * FROM billterms ORDER BY rowid", |c, row| {
            business.terms.push(GcBillTerm {
                guid: c.text(row, "guid"),
                name: c.text(row, "name"),
                description: c.text(row, "description"),
                hidden: c.flag(row, "invisible", false),
                parent: c.guid(row, "parent"),
                kind: if c.text(row, "type").contains("PROXIMO") {
                    TermKind::Proximo
                } else {
                    TermKind::Days
                },
                due_days: c.number(row, "duedays").unwrap_or(0),
                discount_days: c.number(row, "discountdays").unwrap_or(0),
                discount: c.amount(row, "discount"),
                cutoff: c.number(row, "cutoff").unwrap_or(0),
            });
        })?;
    }
    if tables.contains("taxtables") {
        let mut lines: HashMap<String, Vec<GcTaxLine>> = HashMap::new();
        if tables.contains("taxtable_entries") {
            each_row(
                conn,
                "SELECT * FROM taxtable_entries ORDER BY id",
                |c, row| {
                    let (Some(table), Some(account), Some(amount)) = (
                        c.guid(row, "taxtable"),
                        c.guid(row, "account"),
                        c.amount(row, "amount"),
                    ) else {
                        return;
                    };
                    lines.entry(table).or_default().push(GcTaxLine {
                        account,
                        amount,
                        // GnuCash's numbers: 1 for a fixed amount, 2 for a percentage.
                        percent: c.number(row, "type") != Some(1),
                    });
                },
            )?;
        }
        each_row(conn, "SELECT * FROM taxtables ORDER BY rowid", |c, row| {
            let guid = c.text(row, "guid");
            business.tax_tables.push(GcTaxTable {
                name: c.text(row, "name"),
                hidden: c.flag(row, "invisible", false),
                parent: c.guid(row, "parent"),
                lines: lines.remove(&guid).unwrap_or_default(),
                guid,
            });
        })?;
    }
    if tables.contains("invoices") {
        each_row(conn, "SELECT * FROM invoices ORDER BY rowid", |c, row| {
            let guid = c.text(row, "guid");
            business.invoices.push(GcInvoice {
                id: c.text(row, "id").trim().to_owned(),
                owner: c.owner(row, "owner"),
                opened: c.date(row, "date_opened", zone),
                posted: c.date(row, "date_posted", zone),
                terms: c.guid(row, "terms"),
                billing_id: c.text(row, "billing_id"),
                notes: c.text(row, "notes"),
                active: c.flag(row, "active", true),
                currency: c.currency(row, "currency", commodities),
                posted_txn: c.guid(row, "post_txn"),
                posted_lot: c.guid(row, "post_lot"),
                posted_account: c.guid(row, "post_acc"),
                bill_to: c.owner(row, "billto"),
                charge_amount: c.amount(row, "charge_amt"),
                credit_note: slots.credit_notes.contains(&guid),
                guid,
            });
        })?;
    }
    if tables.contains("entries") {
        each_row(conn, "SELECT * FROM entries ORDER BY rowid", |c, row| {
            let discount_kind = match c.text(row, "i_disc_type").trim() {
                "VALUE" => DiscountKind::Value,
                _ => DiscountKind::Percent,
            };
            let discount_when = match c.text(row, "i_disc_how").trim() {
                "SAMETIME" => DiscountWhen::WithTax,
                "POSTTAX" => DiscountWhen::AfterTax,
                _ => DiscountWhen::BeforeTax,
            };
            business.entries.push(GcEntry {
                guid: c.text(row, "guid"),
                date: c.date(row, "date", zone),
                entered: stored_time(&c.text(row, "date_entered")),
                description: c.text(row, "description"),
                action: c.text(row, "action"),
                notes: c.text(row, "notes"),
                quantity: c.amount(row, "quantity"),
                invoice: c.guid(row, "invoice"),
                sale: GcEntrySide {
                    account: c.guid(row, "i_acct"),
                    price: c.amount(row, "i_price"),
                    taxable: c.flag(row, "i_taxable", true),
                    tax_included: c.flag(row, "i_taxincluded", false),
                    tax_table: c.guid(row, "i_taxtable"),
                    discount: c.amount(row, "i_discount"),
                    discount_kind,
                    discount_when,
                },
                bill: c.guid(row, "bill"),
                purchase: GcEntrySide {
                    account: c.guid(row, "b_acct"),
                    price: c.amount(row, "b_price"),
                    taxable: c.flag(row, "b_taxable", true),
                    tax_included: c.flag(row, "b_taxincluded", false),
                    tax_table: c.guid(row, "b_taxtable"),
                    ..GcEntrySide::default()
                },
                // GnuCash's numbers: 1 for cash, 2 for the company card.
                card: c.number(row, "b_paytype") == Some(2),
                billable: c.flag(row, "billable", false),
                bill_to: c.owner(row, "billto"),
            });
        })?;
    }
    Ok(())
}

/// The price database. GnuCash keeps each price's moment in UTC, as it keeps a transaction's;
/// its day is found the same way.
fn prices(
    conn: &Connection,
    commodities: &HashMap<String, CommodityRef>,
    zone: &TimeZone,
) -> Result<Vec<GcPrice>, ImportError> {
    let mut statement = conn.prepare(
        "SELECT guid, commodity_guid, currency_guid, date, source, value_num, value_denom
           FROM prices ORDER BY rowid",
    )?;
    let mut rows = statement.query([])?;
    let mut found = Vec::new();
    while let Some(row) = rows.next()? {
        let commodity: Option<String> = row.get(1)?;
        let currency: Option<String> = row.get(2)?;
        let time = row
            .get::<_, Option<String>>(3)?
            .as_deref()
            .and_then(stored_time);
        let value = match (row.get::<_, Option<i64>>(5)?, row.get::<_, Option<i64>>(6)?) {
            (Some(num), Some(den)) if den > 0 => Some(Rational { num, den }),
            _ => None,
        };
        found.push(GcPrice {
            guid: row.get::<_, Option<String>>(0)?.unwrap_or_default(),
            commodity: commodity.and_then(|guid| commodities.get(&guid).cloned()),
            currency: currency.and_then(|guid| commodities.get(&guid).cloned()),
            date: time.map(|moment| posting_date(moment, zone)),
            time,
            source: row.get::<_, Option<String>>(4)?.unwrap_or_default(),
            value,
        });
    }
    Ok(found)
}

/// The template root and every account below it.
fn template_accounts(accounts: &[GcAccount], template_root: Option<&str>) -> HashSet<String> {
    let mut templates: HashSet<String> = template_root.map(str::to_owned).into_iter().collect();
    // Descendants are found by repeated passes, which settle within the depth of the tree.
    loop {
        let before = templates.len();
        for account in accounts {
            if account
                .parent
                .as_ref()
                .is_some_and(|parent| templates.contains(parent))
            {
                templates.insert(account.guid.clone());
            }
        }
        if templates.len() == before {
            return templates;
        }
    }
}

/// How each scheduled transaction repeats and each budget's periods fall, by the guid of
/// the one it belongs to.
fn recurrences_by_owner(
    conn: &Connection,
) -> Result<HashMap<String, Vec<GcRecurrence>>, ImportError> {
    let mut recurrences: HashMap<String, Vec<GcRecurrence>> = HashMap::new();
    let mut statement = conn.prepare(
        "SELECT obj_guid, recurrence_mult, recurrence_period_type, recurrence_period_start,
                recurrence_weekend_adjust
           FROM recurrences ORDER BY id",
    )?;
    let mut rows = statement.query([])?;
    while let Some(row) = rows.next()? {
        let owner: String = row.get(0)?;
        let start: Option<String> = row.get(3)?;
        recurrences.entry(owner).or_default().push(GcRecurrence {
            multiplier: row.get::<_, Option<i64>>(1)?.unwrap_or(1),
            period: row.get::<_, Option<String>>(2)?.unwrap_or_default(),
            start: start.as_deref().and_then(calendar_date),
            weekend: row.get::<_, Option<String>>(4)?.unwrap_or_default(),
        });
    }
    Ok(recurrences)
}

/// Every budget, with how its periods fall and everything it plans.
fn budgets(
    conn: &Connection,
    with_amounts: bool,
    recurrences: &mut HashMap<String, Vec<GcRecurrence>>,
) -> Result<Vec<GcBudget>, ImportError> {
    let mut amounts: HashMap<String, Vec<GcBudgetAmount>> = HashMap::new();
    if with_amounts {
        let mut statement = conn.prepare(
            "SELECT budget_guid, account_guid, period_num, amount_num, amount_denom
               FROM budget_amounts ORDER BY id",
        )?;
        let mut rows = statement.query([])?;
        while let Some(row) = rows.next()? {
            let budget: String = row.get(0)?;
            let (Some(num), Some(den)) =
                (row.get::<_, Option<i64>>(3)?, row.get::<_, Option<i64>>(4)?)
            else {
                continue;
            };
            if den <= 0 {
                continue;
            }
            amounts.entry(budget).or_default().push(GcBudgetAmount {
                account: row.get::<_, Option<String>>(1)?.unwrap_or_default(),
                period: row.get::<_, Option<i64>>(2)?.unwrap_or(-1),
                amount: Rational { num, den },
            });
        }
    }

    let mut statement = conn.prepare("SELECT guid, name, description, num_periods FROM budgets")?;
    let mut rows = statement.query([])?;
    let mut found = Vec::new();
    while let Some(row) = rows.next()? {
        let guid: String = row.get(0)?;
        found.push(GcBudget {
            name: row.get::<_, Option<String>>(1)?.unwrap_or_default(),
            description: row.get::<_, Option<String>>(2)?.unwrap_or_default(),
            periods: row.get::<_, Option<i64>>(3)?.unwrap_or(0),
            recurrence: recurrences
                .remove(&guid)
                .and_then(|mut found| (!found.is_empty()).then(|| found.remove(0))),
            amounts: amounts.remove(&guid).unwrap_or_default(),
            guid,
        });
    }
    Ok(found)
}

/// Every scheduled transaction, with how it repeats.
fn schedules(
    conn: &Connection,
    recurrences: &mut HashMap<String, Vec<GcRecurrence>>,
) -> Result<Vec<GcSchedule>, ImportError> {
    let mut statement = conn.prepare(
        "SELECT guid, name, enabled, start_date, end_date, last_occur, num_occur, rem_occur,
                auto_create, adv_creation, template_act_guid
           FROM schedxactions",
    )?;
    let mut rows = statement.query([])?;
    let mut found = Vec::new();
    while let Some(row) = rows.next()? {
        let guid: String = row.get(0)?;
        let date = |column: usize| -> Result<Option<books_domain::Date>, rusqlite::Error> {
            Ok(row
                .get::<_, Option<String>>(column)?
                .as_deref()
                .and_then(calendar_date))
        };
        // GnuCash writes nought for a schedule that does not end after a count.
        let occurrences = row.get::<_, Option<i64>>(6)?.filter(|count| *count > 0);
        found.push(GcSchedule {
            name: row.get::<_, Option<String>>(1)?.unwrap_or_default(),
            enabled: row.get::<_, Option<i64>>(2)?.unwrap_or(1) != 0,
            start: date(3)?,
            end: date(4)?,
            last: date(5)?,
            remaining: occurrences.and(row.get::<_, Option<i64>>(7)?),
            occurrences,
            auto_create: row.get::<_, Option<i64>>(8)?.unwrap_or(0) != 0,
            advance_days: row.get::<_, Option<i64>>(9)?.unwrap_or(0),
            template_account: row.get::<_, Option<String>>(10)?.unwrap_or_default(),
            recurrences: recurrences.remove(&guid).unwrap_or_default(),
            guid,
        });
    }
    Ok(found)
}

/// What a template split stands for, from its `sched-xaction` frame of slots.
#[derive(Clone, Default)]
struct TemplateSlots {
    account: Option<String>,
    debit_formula: String,
    credit_formula: String,
    debit: Option<Rational>,
    credit: Option<Rational>,
}

/// Every template split's `sched-xaction` slots, by the split's guid.
///
/// A frame of slots is a slot of its own, whose `guid_val` is the guid its contents are kept
/// under, each named by its whole path, such as `sched-xaction/account`.
fn template_slots(conn: &Connection) -> Result<HashMap<String, TemplateSlots>, ImportError> {
    let mut frames: HashMap<String, String> = HashMap::new();
    let mut statement = conn.prepare(
        "SELECT obj_guid, guid_val FROM slots WHERE name = 'sched-xaction' AND slot_type = ?1",
    )?;
    let mut rows = statement.query([SLOT_FRAME])?;
    while let Some(row) = rows.next()? {
        let split: String = row.get(0)?;
        if let Some(frame) = row.get::<_, Option<String>>(1)? {
            frames.insert(frame, split);
        }
    }

    let mut found: HashMap<String, TemplateSlots> = HashMap::new();
    let mut statement = conn.prepare(
        "SELECT obj_guid, name, string_val, guid_val, numeric_val_num, numeric_val_denom
           FROM slots WHERE name LIKE 'sched-xaction/%'",
    )?;
    let mut rows = statement.query([])?;
    while let Some(row) = rows.next()? {
        let owner: String = row.get(0)?;
        let owner = frames.get(&owner).cloned().unwrap_or(owner);
        let name: String = row.get(1)?;
        let text: Option<String> = row.get(2)?;
        let numeric = match (row.get::<_, Option<i64>>(4)?, row.get::<_, Option<i64>>(5)?) {
            (Some(num), Some(den)) if den > 0 => Some(Rational { num, den }),
            _ => None,
        };
        let entry = found.entry(owner).or_default();
        match name.trim_start_matches("sched-xaction/") {
            "account" => entry.account = row.get::<_, Option<String>>(3)?.or(text),
            "debit-formula" => entry.debit_formula = text.unwrap_or_default(),
            "credit-formula" => entry.credit_formula = text.unwrap_or_default(),
            "debit-numeric" => entry.debit = numeric,
            "credit-numeric" => entry.credit = numeric,
            _ => {}
        }
    }
    Ok(found)
}

/// Every top-level string slot with this name, by the guid of the object it belongs to.
/// Every slot of one name that holds a guid, by the guid of what it belongs to.
fn guid_slots(conn: &Connection, name: &str) -> Result<HashMap<String, String>, ImportError> {
    let mut statement =
        conn.prepare("SELECT obj_guid, guid_val FROM slots WHERE name = ?1 AND slot_type = ?2")?;
    let slots = statement
        .query_map(rusqlite::params![name, SLOT_GUID], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, Option<String>>(1)?))
        })?
        .filter_map(|row| match row {
            Ok((owner, Some(guid))) if !guid.trim().is_empty() => Some(Ok((owner, guid))),
            Ok(_) => None,
            Err(error) => Some(Err(error)),
        })
        .collect::<Result<_, _>>()?;
    Ok(slots)
}

fn string_slots(conn: &Connection, name: &str) -> Result<HashMap<String, String>, ImportError> {
    let mut statement =
        conn.prepare("SELECT obj_guid, string_val FROM slots WHERE name = ?1 AND slot_type = ?2")?;
    let slots = statement
        .query_map(rusqlite::params![name, SLOT_STRING], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, Option<String>>(1)?))
        })?
        .filter_map(|row| match row {
            Ok((guid, Some(text))) => Some(Ok((guid, text))),
            Ok(_) => None,
            Err(error) => Some(Err(error)),
        })
        .collect::<Result<_, _>>()?;
    Ok(slots)
}

/// The guids of the objects with a whole-number slot of this name that is not nought.
fn marked_slots(
    conn: &Connection,
    name: &str,
) -> Result<std::collections::HashSet<String>, ImportError> {
    let mut statement = conn.prepare(
        "SELECT obj_guid FROM slots WHERE name = ?1 AND slot_type = ?2 AND int64_val <> 0",
    )?;
    let marked = statement
        .query_map(rusqlite::params![name, SLOT_INT64], |row| row.get(0))?
        .collect::<Result<_, _>>()?;
    Ok(marked)
}

/// Every top-level calendar-date slot with this name, by the guid of its object.
fn date_slots(
    conn: &Connection,
    name: &str,
) -> Result<HashMap<String, books_domain::Date>, ImportError> {
    let mut statement =
        conn.prepare("SELECT obj_guid, gdate_val FROM slots WHERE name = ?1 AND slot_type = ?2")?;
    let mut rows = statement.query(rusqlite::params![name, SLOT_GDATE])?;
    let mut dates = HashMap::new();
    while let Some(row) = rows.next()? {
        let guid: String = row.get(0)?;
        let text: Option<String> = row.get(1)?;
        if let Some(date) = text.as_deref().and_then(calendar_date) {
            dates.insert(guid, date);
        }
    }
    Ok(dates)
}
