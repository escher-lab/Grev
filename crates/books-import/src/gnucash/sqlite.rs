//! GnuCash's SQLite file format.
//!
//! The database is opened read-only. Table and column names follow GnuCash's SQL backend
//! (`libgnucash/backend/sql`): amounts are two integer columns, `_num` and `_denom`; moments
//! are UTC text; calendar dates are `YYYYMMDD`; and anything else an object carries lives in
//! the `slots` table, keyed by the object's guid.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use rusqlite::{Connection, OpenFlags, OptionalExtension};

use super::{
    CommodityRef, Format, GcAccount, GcCommodity, GcSplit, GcTransaction, GnuCashBook, Rational,
    calendar_date, posting_date, stored_time,
};
use crate::error::ImportError;

/// GnuCash's numbers for the kinds of value a slot holds.
const SLOT_STRING: i64 = 4;
const SLOT_GDATE: i64 = 10;

/// Tables holding business records, which this version does not bring across.
const BUSINESS_TABLES: &[(&str, &str)] = &[
    ("customers", "Customer"),
    ("vendors", "Vendor"),
    ("employees", "Employee"),
    ("invoices", "Invoice"),
    ("entries", "Entry"),
    ("jobs", "Job"),
    ("orders", "Order"),
    ("billterms", "BillTerm"),
    ("taxtables", "TaxTable"),
];

pub(super) fn read(path: &Path) -> Result<GnuCashBook, ImportError> {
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
    let mut statement =
        conn.prepare("SELECT guid, namespace, mnemonic, fullname, fraction FROM commodities")?;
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
    let mut statement = conn.prepare(
        "SELECT tx_guid, guid, account_guid, memo, action, reconcile_state,
                value_num, value_denom, quantity_num, quantity_denom
           FROM splits ORDER BY rowid",
    )?;
    let mut rows = statement.query([])?;
    while let Some(row) = rows.next()? {
        let txn: String = row.get(0)?;
        let rational = |num: Option<i64>, den: Option<i64>| match (num, den) {
            (Some(num), Some(den)) if den > 0 => Some(Rational { num, den }),
            _ => None,
        };
        splits_by_txn.entry(txn).or_default().push(GcSplit {
            guid: row.get(1)?,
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

    let mut statement = conn.prepare(
        "SELECT guid, currency_guid, num, post_date, enter_date, description FROM transactions",
    )?;
    let mut rows = statement.query([])?;
    while let Some(row) = rows.next()? {
        let guid: String = row.get(0)?;
        let splits = splits_by_txn.remove(&guid).unwrap_or_default();
        if splits
            .iter()
            .any(|split| templates.contains(&split.account))
        {
            book.left_behind.templates += 1;
            continue;
        }
        let currency: Option<String> = row.get(1)?;
        let posted_text: Option<String> = row.get(3)?;
        let entered_text: Option<String> = row.get(4)?;
        let posted = posted_dates.get(&guid).copied().or_else(|| {
            posted_text
                .as_deref()
                .and_then(stored_time)
                .map(posting_date)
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
    let left = &mut book.left_behind;
    left.prices = count("prices")?;
    left.scheduled_transactions = count("schedxactions")?;
    left.budgets = count("budgets")?;
    left.lots = count("lots")?;
    for (table, kind) in BUSINESS_TABLES {
        let rows = count(table)?;
        if rows > 0 {
            left.business.insert((*kind).to_owned(), rows);
        }
    }
    Ok(book)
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

/// Every top-level string slot with this name, by the guid of the object it belongs to.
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
