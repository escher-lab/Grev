//! Accounts: changing one, giving it another place, removing it, and finding what uses it.

use grev_domain::{Account, AccountId};
use rusqlite::params;

use crate::error::StoreError;
use crate::queries::Queries;
use crate::store::Writer;

/// What uses an account, as a person would count it: a bill with three lines in an account is
/// one document that uses it.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum AccountUse {
    /// Transactions with a split in it, or trades entered with it.
    Transactions,
    /// Accounts inside it.
    Accounts,
    /// Bank statements brought in for it.
    Statements,
    /// Statement lines given it as their other side.
    Lines,
    Reconciliations,
    Rules,
    Schedules,
    Budgets,
    /// Invoices, bills and the like that post to it, or would.
    Documents,
    Contacts,
    TaxRates,
    /// The business's own settings.
    Business,
}

/// A column that names an account.
struct Naming {
    table: &'static str,
    column: &'static str,
    /// What uses the account when a row names it, and the column that tells one such thing from
    /// another. `None` where the row is worked out from the account's splits, and so says
    /// nothing they do not.
    used: Option<(AccountUse, &'static str)>,
}

const fn naming(
    table: &'static str,
    column: &'static str,
    used: AccountUse,
    thing: &'static str,
) -> Naming {
    Naming {
        table,
        column,
        used: Some((used, thing)),
    }
}

const fn worked_out(table: &'static str, column: &'static str) -> Naming {
    Naming {
        table,
        column,
        used: None,
    }
}

/// Every column that names an account. A test compares the list with the database itself, so a
/// table added later cannot be forgotten here.
const NAMINGS: &[Naming] = &[
    naming("split", "account_id", AccountUse::Transactions, "txn_id"),
    // What is set against each other is two transactions of the account.
    naming(
        "allocation",
        "account_id",
        AccountUse::Transactions,
        "debit_txn_id",
    ),
    naming("account", "parent_id", AccountUse::Accounts, "id"),
    naming("statement", "account_id", AccountUse::Statements, "id"),
    naming(
        "statement_line",
        "account_id",
        AccountUse::Statements,
        "statement_id",
    ),
    naming(
        "statement_line",
        "chosen_account_id",
        AccountUse::Lines,
        "id",
    ),
    naming(
        "reconciliation",
        "account_id",
        AccountUse::Reconciliations,
        "id",
    ),
    naming("rule", "account_id", AccountUse::Rules, "id"),
    naming("rule", "from_account_id", AccountUse::Rules, "id"),
    naming(
        "schedule_split",
        "account_id",
        AccountUse::Schedules,
        "schedule_id",
    ),
    naming(
        "budget_line",
        "account_id",
        AccountUse::Budgets,
        "budget_id",
    ),
    naming("invoice", "account_id", AccountUse::Documents, "id"),
    naming(
        "invoice_line",
        "account_id",
        AccountUse::Documents,
        "invoice_id",
    ),
    naming(
        "invoice_tax",
        "account_id",
        AccountUse::Documents,
        "invoice_id",
    ),
    naming("party", "income_account_id", AccountUse::Contacts, "id"),
    naming("party", "expense_account_id", AccountUse::Contacts, "id"),
    naming("party", "card_account_id", AccountUse::Contacts, "id"),
    naming("tax_rate", "sales_account_id", AccountUse::TaxRates, "id"),
    naming(
        "tax_rate",
        "purchases_account_id",
        AccountUse::TaxRates,
        "id",
    ),
    naming("business", "charge_account_id", AccountUse::Business, "id"),
    naming(
        "business",
        "discount_allowed_account_id",
        AccountUse::Business,
        "id",
    ),
    naming(
        "business",
        "discount_received_account_id",
        AccountUse::Business,
        "id",
    ),
    naming(
        "business",
        "write_off_account_id",
        AccountUse::Business,
        "id",
    ),
    naming(
        "business",
        "rounding_account_id",
        AccountUse::Business,
        "id",
    ),
    worked_out("account_balance", "account_id"),
    worked_out("account_month", "account_id"),
    worked_out("open_item", "account_id"),
    worked_out("open_item", "money_id"),
];

/// Every kind of use, in the order they are told.
const USES: &[AccountUse] = &[
    AccountUse::Transactions,
    AccountUse::Accounts,
    AccountUse::Statements,
    AccountUse::Lines,
    AccountUse::Reconciliations,
    AccountUse::Rules,
    AccountUse::Schedules,
    AccountUse::Budgets,
    AccountUse::Documents,
    AccountUse::Contacts,
    AccountUse::TaxRates,
    AccountUse::Business,
];

/// SQL that counts one kind of use of the account `?1`, each thing that uses it once.
fn count_sql(used: AccountUse) -> String {
    let mut things: Vec<String> = NAMINGS
        .iter()
        .filter_map(|naming| {
            let (kind, thing) = naming.used?;
            (kind == used).then(|| {
                format!(
                    "SELECT {thing} FROM {} WHERE {} = ?1",
                    naming.table, naming.column
                )
            })
        })
        .collect();
    if used == AccountUse::Transactions {
        // A trade keeps the accounts it was entered with. They are its splits' too, unless the
        // transaction has been changed since; opening it as a trade again needs them all the same.
        things.push("SELECT id FROM trade WHERE instr(details, ?1) > 0".to_owned());
    }
    format!("SELECT COUNT(*) FROM ({})", things.join(" UNION "))
}

/// What may still post to an account without a person choosing it that day, or waits to. Closing
/// an account waits for these; what is over and done with stays as it is.
const PENDING: &[(AccountUse, &str)] = &[
    // An open account inside it.
    (
        AccountUse::Accounts,
        "SELECT COUNT(*) FROM account WHERE parent_id = ?1 AND hidden = 0",
    ),
    // Lines waiting in the inbox, from its own statements or given it as their other side.
    (
        AccountUse::Lines,
        "SELECT COUNT(*) FROM statement_line
          WHERE state = 'waiting' AND (account_id = ?1 OR chosen_account_id = ?1)",
    ),
    // Rules in use that file lines there. One that only looks at its lines posts nothing to it.
    (
        AccountUse::Rules,
        "SELECT COUNT(*) FROM rule WHERE enabled = 1 AND account_id = ?1",
    ),
    // Schedules with a date to come, paused ones too, and those that make invoices from a
    // template with a line there.
    (
        AccountUse::Schedules,
        "SELECT COUNT(*) FROM schedule x
          WHERE x.next_on IS NOT NULL
            AND (EXISTS (SELECT 1 FROM schedule_split s
                          WHERE s.schedule_id = x.id AND s.account_id = ?1)
                 OR EXISTS (SELECT 1 FROM invoice i JOIN invoice_line l ON l.invoice_id = i.id
                             WHERE i.schedule_id = x.id AND l.account_id = ?1))",
    ),
    // Drafts that would post to it once issued or entered. A quote posts nothing, and a template
    // is counted with its schedule.
    (
        AccountUse::Documents,
        "SELECT COUNT(*) FROM invoice i
          WHERE i.state = 'draft' AND i.kind NOT IN ('quote', 'template')
            AND EXISTS (SELECT 1 FROM invoice_line l
                         WHERE l.invoice_id = i.id AND l.account_id = ?1)",
    ),
    (
        AccountUse::Contacts,
        "SELECT COUNT(*) FROM party
          WHERE active = 1
            AND ?1 IN (income_account_id, expense_account_id, card_account_id)",
    ),
    (
        AccountUse::TaxRates,
        "SELECT COUNT(*) FROM tax_rate
          WHERE active = 1 AND ?1 IN (sales_account_id, purchases_account_id)",
    ),
    (
        AccountUse::Business,
        "SELECT COUNT(*) FROM business
          WHERE ?1 IN (charge_account_id, discount_allowed_account_id,
                       discount_received_account_id, write_off_account_id, rounding_account_id)",
    ),
];

impl Queries<'_> {
    /// What uses an account, each kind with how many, leaving out those that do not. An account
    /// with none can be deleted.
    pub fn account_uses(&self, id: AccountId) -> Result<Vec<(AccountUse, u64)>, StoreError> {
        USES.iter()
            .map(|used| Ok((*used, self.count_naming(&count_sql(*used), id)?)))
            .filter(|counted| !matches!(counted, Ok((_, 0))))
            .collect()
    }

    /// What may still post to an account by itself, or waits to, each kind with how many.
    pub fn account_pending(&self, id: AccountId) -> Result<Vec<(AccountUse, u64)>, StoreError> {
        PENDING
            .iter()
            .map(|(used, sql)| Ok((*used, self.count_naming(sql, id)?)))
            .filter(|counted| !matches!(counted, Ok((_, 0))))
            .collect()
    }

    fn count_naming(&self, sql: &str, id: AccountId) -> Result<u64, StoreError> {
        let count: i64 = self
            .conn
            .prepare_cached(sql)?
            .query_row([id.to_string()], |row| row.get(0))?;
        Ok(count.unsigned_abs())
    }
}

impl Writer<'_> {
    /// Changes what an account says of itself, and which account it is in. Its place among its
    /// neighbours, what it is for and its tax code are set apart.
    pub fn update_account(&self, account: &Account) -> Result<(), StoreError> {
        let updated = self
            .conn
            .prepare_cached(
                "UPDATE account
                    SET parent_id = ?2, name = ?3, code = ?4, kind = ?5, commodity_id = ?6,
                        placeholder = ?7, hidden = ?8, description = ?9, notes = ?10
                  WHERE id = ?1",
            )?
            .execute(params![
                account.id.to_string(),
                account.parent.map(|parent| parent.to_string()),
                account.name,
                account.code,
                account.kind.as_str(),
                account.commodity.to_string(),
                account.placeholder,
                account.hidden,
                account.description,
                account.notes,
            ])?;
        found(updated, account.id)
    }

    /// Gives an account a place among those beside it.
    pub fn set_account_position(&self, id: AccountId, position: i64) -> Result<(), StoreError> {
        let updated = self
            .conn
            .prepare_cached("UPDATE account SET position = ?2 WHERE id = ?1")?
            .execute(params![id.to_string(), position])?;
        found(updated, id)
    }

    /// Removes an account nothing uses. The database refuses while anything names it, though it
    /// cannot say what: [`Queries::account_uses`] does.
    pub fn delete_account(&self, id: AccountId) -> Result<(), StoreError> {
        let deleted = self
            .conn
            .prepare_cached("DELETE FROM account WHERE id = ?1")?
            .execute([id.to_string()])?;
        found(deleted, id)
    }
}

fn found(rows: usize, id: AccountId) -> Result<(), StoreError> {
    if rows == 1 {
        return Ok(());
    }
    Err(StoreError::NotFound {
        what: "account",
        id: id.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use grev_domain::ChangeSetId;
    use jiff::Timestamp;
    use rusqlite::Connection;
    use uuid::Uuid;

    use super::*;
    use crate::changes::{NewChangeSet, Stamp};
    use crate::schema::TRACKED_TABLES;
    use crate::store::Store;

    fn change(number: u128) -> NewChangeSet {
        NewChangeSet {
            stamp: Stamp {
                id: ChangeSetId::from_uuid(Uuid::from_u128(number)),
                at: Timestamp::from_second(1_800_000_000).unwrap(),
                actor: "tester".into(),
                device_id: "device-a".into(),
            },
            command: "test".into(),
            detail: String::new(),
        }
    }

    /// Lets anything at all be written in a book held in memory: rows that name what is not
    /// there, that break the rules of their table, and that no change set records.
    fn lift_every_rule(conn: &Connection) {
        conn.execute_batch("PRAGMA foreign_keys = OFF; PRAGMA ignore_check_constraints = ON;")
            .unwrap();
        let triggers: Vec<String> = conn
            .prepare("SELECT name FROM sqlite_schema WHERE type = 'trigger'")
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        for trigger in triggers {
            conn.execute(&format!("DROP TRIGGER \"{trigger}\""), [])
                .unwrap();
        }
    }

    /// Puts a row in a table with something in every column that needs it, and `value` in
    /// `column`. What it says is nonsense: only what it names matters here.
    fn insert_row(conn: &Connection, table: &str, column: &str, value: &str) {
        let columns: Vec<(String, String)> = conn
            .prepare(
                "SELECT name, type FROM pragma_table_info(?1)
                  WHERE name = ?2 OR pk > 0 OR (\"notnull\" = 1 AND dflt_value IS NULL)",
            )
            .unwrap()
            .query_map([table, column], |row| Ok((row.get(0)?, row.get(1)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        let names: Vec<String> = columns
            .iter()
            .map(|(name, _)| format!("\"{name}\""))
            .collect();
        let values: Vec<String> = columns
            .iter()
            .map(|(name, kind)| match kind.as_str() {
                _ if name == column => format!("'{value}'"),
                "TEXT" => format!("'{table} {name}'"),
                "BLOB" => "x'00'".to_owned(),
                _ => "0".to_owned(),
            })
            .collect();
        let sql = format!(
            "INSERT INTO \"{table}\" ({}) VALUES ({})",
            names.join(", "),
            values.join(", ")
        );
        conn.execute(&sql, [])
            .unwrap_or_else(|error| panic!("{sql}: {error}"));
    }

    /// Every column of the book that names an account: those the database itself links to one,
    /// and those whose name says so.
    fn naming_columns(store: &Store) -> BTreeSet<(String, String)> {
        let conn = store.conn();
        let tables: Vec<String> = conn
            .prepare("SELECT name FROM sqlite_schema WHERE type = 'table'")
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        let mut columns = BTreeSet::new();
        for table in &tables {
            let linked = conn
                .prepare(
                    "SELECT \"from\" FROM pragma_foreign_key_list(?1) WHERE \"table\" = 'account'",
                )
                .unwrap()
                .query_map([table], |row| row.get::<_, String>(0))
                .unwrap()
                .collect::<Result<Vec<_>, _>>()
                .unwrap();
            let named = conn
                .prepare("SELECT name FROM pragma_table_info(?1)")
                .unwrap()
                .query_map([table], |row| row.get::<_, String>(0))
                .unwrap()
                .collect::<Result<Vec<_>, _>>()
                .unwrap()
                .into_iter()
                .filter(|column| column.ends_with("account_id") || column == "money_id");
            columns.extend(
                linked
                    .into_iter()
                    .chain(named)
                    .map(|column| (table.clone(), column)),
            );
        }
        columns
    }

    #[test]
    fn every_column_that_names_an_account_is_known() {
        let store = Store::in_memory().unwrap();
        let known: BTreeSet<(String, String)> = NAMINGS
            .iter()
            .map(|naming| (naming.table.to_owned(), naming.column.to_owned()))
            .collect();
        assert_eq!(known.len(), NAMINGS.len(), "one is listed twice");
        assert_eq!(naming_columns(&store), known);
    }

    #[test]
    fn only_what_is_worked_out_is_left_uncounted() {
        // What makes up the book is recorded in its history; a table that is not is worked out
        // from those that are.
        for naming in NAMINGS {
            assert_eq!(
                naming.used.is_some(),
                TRACKED_TABLES.contains(&naming.table),
                "{}.{}",
                naming.table,
                naming.column
            );
        }
    }

    #[test]
    fn an_account_named_in_any_table_is_counted_there_and_cannot_be_deleted() {
        let id = AccountId::from_uuid(Uuid::from_u128(7));
        for naming in NAMINGS {
            let Some((used, _)) = naming.used else {
                continue;
            };
            let column = format!("{}.{}", naming.table, naming.column);
            let mut store = Store::in_memory().unwrap();
            // One row at a time: whatever else it would need is not there.
            lift_every_rule(store.conn());
            insert_row(store.conn(), "account", "id", &id.to_string());
            insert_row(store.conn(), naming.table, naming.column, &id.to_string());
            store
                .conn()
                .execute_batch("PRAGMA foreign_keys = ON;")
                .unwrap();

            assert_eq!(
                store.read().account_uses(id).unwrap(),
                [(used, 1)],
                "{column}"
            );
            let refused = store.write(&change(1), |writer| writer.delete_account(id));
            assert!(
                matches!(&refused, Err(StoreError::Sqlite(error))
                    if error.to_string().contains("FOREIGN KEY")),
                "{column}"
            );
            let left: i64 = store
                .conn()
                .query_row(
                    "SELECT COUNT(*) FROM account WHERE id = ?1",
                    [id.to_string()],
                    |row| row.get(0),
                )
                .unwrap();
            assert_eq!(left, 1, "{column}");
        }
    }

    #[test]
    fn every_kind_of_use_is_counted_once() {
        let listed: BTreeSet<AccountUse> = USES.iter().copied().collect();
        assert_eq!(listed.len(), USES.len());
        let named: BTreeSet<AccountUse> = NAMINGS
            .iter()
            .filter_map(|naming| naming.used.map(|(used, _)| used))
            .collect();
        assert_eq!(listed, named);
        let store = Store::in_memory().unwrap();
        for used in USES {
            store.conn().prepare(&count_sql(*used)).unwrap();
        }
        for (used, sql) in PENDING {
            assert!(store.conn().prepare(sql).is_ok(), "{used:?}");
        }
    }
}
