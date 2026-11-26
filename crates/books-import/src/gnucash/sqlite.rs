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
    CommodityRef, Format, GcAccount, GcBudget, GcBudgetAmount, GcCommodity, GcLot, GcPrice,
    GcRecurrence, GcSchedule, GcSplit, GcTemplate, GcTemplateSplit, GcTransaction, GnuCashBook,
    Rational, calendar_date, posting_date, stored_time,
};
use crate::error::ImportError;

/// GnuCash's numbers for the kinds of value a slot holds.
const SLOT_INT64: i64 = 1;
const SLOT_STRING: i64 = 4;
const SLOT_GUID: i64 = 5;
const SLOT_FRAME: i64 = 9;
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
            closing: closing.contains(&guid),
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
        book.prices = prices(&conn, &commodities)?;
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
            book.lots.push(GcLot {
                titled: said(&titles, &guid) || said(&lot_notes, &guid),
                account: row.get::<_, Option<String>>(1)?.unwrap_or_default(),
                guid,
            });
        }
    }

    let left = &mut book.left_behind;
    for (table, kind) in BUSINESS_TABLES {
        let rows = count(table)?;
        if rows > 0 {
            left.business.insert((*kind).to_owned(), rows);
        }
    }
    Ok(book)
}

/// The price database. GnuCash keeps each price's moment in UTC, as it keeps a transaction's;
/// its day is found the same way.
fn prices(
    conn: &Connection,
    commodities: &HashMap<String, CommodityRef>,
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
            date: time.map(posting_date),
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
