//! What a problem found in a book is about, as the book's owner knows it: dates, names and
//! amounts, where the problem itself has only ids.

use std::collections::BTreeMap;

use grev_domain::{Amount, Scale};
use rusqlite::Connection;

use crate::store::Store;
use crate::verify::Problem;

impl Store {
    /// The particulars of a problem, by name, for words on a screen.
    ///
    /// The book may well be damaged where they are looked up, so whatever cannot be read is left
    /// out and is no error.
    pub fn particulars(&self, problem: &Problem) -> BTreeMap<String, String> {
        let mut about = Particulars {
            conn: self.conn(),
            found: BTreeMap::new(),
        };
        match problem {
            Problem::Damaged { detail } => about.say("detail", detail),
            Problem::BrokenReference { table, refers_to } => {
                about.say("table", table);
                about.say("refers_to", refers_to);
            }
            Problem::Unbalanced { txn, imbalance } => {
                about.transaction(txn);
                about.amounts(
                    "SELECT c.scale, c.code FROM txn t JOIN commodity c ON c.id = t.currency_id
                      WHERE t.id = ?1",
                    txn,
                    &[("imbalance", *imbalance)],
                );
            }
            Problem::NoSplits { txn } => about.transaction(txn),
            Problem::HistoryAltered { seq }
            | Problem::HistoryUnlinked { seq }
            | Problem::HistoryUnsealed { seq } => {
                about.say("seq", &seq.to_string());
                about.look_up(
                    "SELECT created_at, command, detail FROM change_set
                      WHERE seq = CAST(?1 AS INTEGER)",
                    &seq.to_string(),
                    &["at", "command", "detail"],
                );
            }
            Problem::OpenChangeSet => {}
            Problem::BalanceOutOfStep {
                account,
                kept,
                actual,
            } => about.kept_and_actual(account, *kept, *actual),
            Problem::MonthOutOfStep {
                account,
                month,
                kept,
                actual,
            } => {
                // The closing entries' part of a month is named by the month and a word.
                about.say("month", month.split(':').next().unwrap_or(month));
                about.kept_and_actual(account, *kept, *actual);
            }
            Problem::OpenItemOutOfStep { txn, account }
            | Problem::AllocationExceeds { txn, account } => {
                about.transaction(txn);
                about.account(account);
            }
            Problem::ReconciledSplitAstray { split } => {
                if let Some([txn, account]) =
                    about.two("SELECT txn_id, account_id FROM split WHERE id = ?1", split)
                {
                    about.transaction(&txn);
                    about.account(&account);
                }
            }
            Problem::OriginalMissing { document }
            | Problem::OriginalWrongSize { document, .. }
            | Problem::OriginalAltered { document } => about.look_up(
                "SELECT title, file_name, added_at FROM document WHERE id = ?1",
                document,
                &["title", "file_name", "at"],
            ),
            Problem::DocumentAstray { table, row } => {
                about.say("table", table);
                let statement = table == "statement";
                if let Some([account, date]) = about.two(
                    if statement {
                        "SELECT account_id, COALESCE(ends_on, closing_date, '') FROM statement
                          WHERE id = ?1"
                    } else {
                        "SELECT account_id, statement_date FROM reconciliation WHERE id = ?1"
                    },
                    row,
                ) {
                    about.account(&account);
                    about.say("date", &date);
                }
            }
            Problem::PriceNotReduced { price }
            | Problem::PriceSourceUnknown { price, .. }
            | Problem::PriceNotInCurrency { price } => {
                about.look_up(
                    "SELECT c.code, p.date, m.code FROM price p
                       LEFT JOIN commodity c ON c.id = p.commodity_id
                       LEFT JOIN commodity m ON m.id = p.currency_id
                      WHERE p.id = ?1",
                    price,
                    &["of", "date", "currency"],
                );
                if let Problem::PriceSourceUnknown { source, .. } = problem {
                    about.say("source", source);
                }
            }
            Problem::RateNotReduced { table, row } => {
                about.say("table", table);
                about.look_up(
                    match table.as_str() {
                        "tax_rate_value" => {
                            "SELECT r.name FROM tax_rate_value v
                               JOIN tax_rate r ON r.id = v.tax_rate_id WHERE v.id = ?1"
                        }
                        "terms" => "SELECT name FROM terms WHERE id = ?1",
                        _ => "SELECT name FROM party WHERE id = ?1",
                    },
                    row,
                    &["name"],
                );
            }
            Problem::DocumentFiguresDiffer { number } => about.say("number", number),
            Problem::NumberMissing {
                number,
                series,
                year,
                ..
            } => {
                about.say("number", number);
                about.look_up("SELECT name FROM series WHERE id = ?1", series, &["series"]);
                // A series that does not begin anew each year has no year.
                if *year != 0 {
                    about.say("year", &year.to_string());
                }
            }
            Problem::AllocationMismatch { allocation } => {
                about.look_up(
                    "SELECT p.name, a.date FROM allocation a LEFT JOIN party p ON p.id = a.party_id
                      WHERE a.id = ?1",
                    allocation,
                    &["name", "date"],
                );
            }
        }
        about.found
    }
}

struct Particulars<'a> {
    conn: &'a Connection,
    found: BTreeMap<String, String>,
}

impl Particulars<'_> {
    fn say(&mut self, name: &str, value: &str) {
        if !value.is_empty() {
            self.found.insert(name.to_owned(), value.to_owned());
        }
    }

    /// The columns of the row a query finds, each under the name given for it.
    fn look_up(&mut self, sql: &str, id: &str, names: &[&str]) {
        let row = self.conn.query_row(sql, [id], |row| {
            (0..names.len())
                .map(|column| row.get::<_, Option<String>>(column))
                .collect::<Result<Vec<_>, _>>()
        });
        for (name, value) in names.iter().zip(row.unwrap_or_default()) {
            self.say(name, &value.unwrap_or_default());
        }
    }

    fn two(&self, sql: &str, id: &str) -> Option<[String; 2]> {
        self.conn
            .query_row(sql, [id], |row| Ok([row.get(0)?, row.get(1)?]))
            .ok()
    }

    fn transaction(&mut self, id: &str) {
        self.look_up(
            "SELECT post_date, description FROM txn WHERE id = ?1",
            id,
            &["date", "description"],
        );
    }

    /// An account by its path, as it is named everywhere else.
    fn account(&mut self, id: &str) {
        self.look_up(
            "WITH RECURSIVE above(parent_id, path, depth) AS (
                 SELECT parent_id, name, 0 FROM account WHERE id = ?1
                 UNION ALL
                 SELECT a.parent_id, a.name || ':' || above.path, above.depth + 1
                   FROM above JOIN account a ON a.id = above.parent_id
                  WHERE above.depth < 100)
             SELECT path FROM above ORDER BY depth DESC LIMIT 1",
            id,
            &["account"],
        );
    }

    fn kept_and_actual(&mut self, account: &str, kept: i64, actual: i64) {
        self.account(account);
        self.amounts(
            "SELECT c.scale, c.code FROM account a JOIN commodity c ON c.id = a.commodity_id
              WHERE a.id = ?1",
            account,
            &[("kept", kept), ("actual", actual)],
        );
    }

    /// Amounts of the commodity a query finds the places and the code of.
    fn amounts(&mut self, sql: &str, id: &str, amounts: &[(&str, i64)]) {
        let commodity: Result<(u8, String), _> = self
            .conn
            .query_row(sql, [id], |row| Ok((row.get(0)?, row.get(1)?)));
        let Ok((places, code)) = commodity else {
            return;
        };
        let Ok(scale) = Scale::new(places) else {
            return;
        };
        self.say("code", &code);
        for (name, amount) in amounts {
            self.say(name, &Amount::from_minor(*amount).to_decimal(scale));
        }
    }
}
