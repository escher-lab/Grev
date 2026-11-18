//! QIF, the Quicken Interchange Format: an old text format that many programs still write.
//!
//! A QIF file is a list of records, one field to a line, each line beginning with a letter
//! that says what it holds, and each record ending with `^`. Its dates and figures follow
//! the habits of whatever wrote it, so the order of day and month is worked out from the
//! whole file, and each figure's decimal mark from the figure itself.

use super::text::{self, DateOrder, Marks};
use super::{
    DateChoice, Format, LineProblem, Note, ReadOptions, Statement, StatementError, StatementLine,
};

/// What the records under the latest `!` line are.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Section {
    /// A bank, cash, card or other account's transactions.
    Transactions,
    /// An investment account's transactions, which this version does not read.
    Investments,
    /// The description of the account whose transactions follow.
    Account,
    /// A list of categories, classes, securities or the like.
    Other,
}

/// One transaction's fields as written.
#[derive(Default)]
struct Record {
    date: Option<String>,
    amount: Option<String>,
    payee: Option<String>,
    memo: Option<String>,
    number: Option<String>,
    category: Option<String>,
    splits: u32,
    /// An account description's name.
    name: Option<String>,
}

impl Record {
    fn is_empty(&self) -> bool {
        self.date.is_none() && self.amount.is_none() && self.payee.is_none() && self.memo.is_none()
    }
}

/// One account's transactions, each with its place in the file.
type Group = (Option<String>, Vec<(u32, Record)>);

pub(super) fn read(text: &str, options: &ReadOptions) -> Result<Statement, StatementError> {
    let mut section = Section::Transactions;
    let mut account: Option<String> = None;
    let mut groups: Vec<Group> = Vec::new();
    let mut record = Record::default();
    let mut entry = 0_u32;
    let mut investments = 0_u32;

    let mut finish = |record: Record, section: Section, account: &mut Option<String>| match section
    {
        Section::Account => *account = record.name,
        Section::Transactions if !record.is_empty() => {
            entry += 1;
            match groups.iter_mut().find(|(name, _)| name == account) {
                Some((_, records)) => records.push((entry, record)),
                None => groups.push((account.clone(), vec![(entry, record)])),
            }
        }
        Section::Investments if !record.is_empty() => investments += 1,
        _ => {}
    };

    for line in text.lines() {
        let line = line.trim_end();
        let Some(code) = line.chars().next() else {
            continue;
        };
        let value = line[code.len_utf8()..].trim();
        if code == '!' {
            let header = value.to_ascii_lowercase();
            if header == "account" {
                section = Section::Account;
            } else if let Some(kind) = header.strip_prefix("type:") {
                section = match kind.trim() {
                    "bank" | "cash" | "ccard" | "oth a" | "oth l" => Section::Transactions,
                    "invst" => Section::Investments,
                    _ => Section::Other,
                };
            }
            continue;
        }
        if code == '^' {
            finish(std::mem::take(&mut record), section, &mut account);
            if section == Section::Account {
                // An account's own description is followed by its transactions' type.
                section = Section::Other;
            }
            continue;
        }
        let value = value.to_owned();
        match (section, code) {
            (Section::Account, 'N') => record.name = Some(value),
            (Section::Transactions, 'D') => record.date = Some(value),
            (Section::Transactions, 'T') => record.amount = Some(value),
            (Section::Transactions, 'U') if record.amount.is_none() => record.amount = Some(value),
            (Section::Transactions, 'P') => record.payee = Some(value),
            (Section::Transactions, 'M') => record.memo = Some(value),
            (Section::Transactions, 'N') => record.number = Some(value),
            (Section::Transactions, 'L') => record.category = Some(value),
            (Section::Transactions, 'S') => record.splits += 1,
            (Section::Investments, 'D') => record.date = Some(value),
            _ => {}
        }
    }
    // The last record may lack its closing `^`.
    finish(record, section, &mut account);

    if groups.is_empty() {
        return Err(if investments > 0 {
            StatementError::Investment
        } else {
            StatementError::Empty
        });
    }
    let statements = groups
        .into_iter()
        .map(|(account, records)| account_statement(account, &records, options))
        .collect();
    super::choose(statements, options.part)
}

fn account_statement(
    account: Option<String>,
    records: &[(u32, Record)],
    options: &ReadOptions,
) -> Statement {
    let mut statement = Statement::new(Format::Qif);
    statement.account = account;

    let dates: Vec<&str> = records
        .iter()
        .filter_map(|(_, record)| record.date.as_deref())
        .collect();
    let choice = match options.date_order {
        Some(order) => DateChoice {
            order,
            certain: true,
        },
        None => match text::date_order(&dates, options.usual_date_order.or(Some(DateOrder::Mdy))) {
            Some((order, certain)) => DateChoice { order, certain },
            // No one order reads every date: take the one that reads most, and let the
            // rest be reported.
            None => {
                let order = DateOrder::ALL
                    .into_iter()
                    .max_by_key(|order| {
                        dates
                            .iter()
                            .filter(|date| text::date(date, *order).is_some())
                            .count()
                    })
                    .unwrap_or(DateOrder::Mdy);
                DateChoice {
                    order,
                    certain: false,
                }
            }
        },
    };
    statement.date_order = Some(choice);

    let mut zero = 0;
    for (entry, record) in records {
        let written = record.date.as_deref().unwrap_or_default();
        let Some(date) = text::date(written, choice.order) else {
            statement.problems.push(LineProblem::date(*entry, written));
            continue;
        };
        let written = record.amount.as_deref().unwrap_or_default();
        let Some(amount) = text::decimal(written, Marks::Guess) else {
            statement
                .problems
                .push(LineProblem::amount(*entry, written));
            continue;
        };
        if text::is_zero(&amount) {
            zero += 1;
            continue;
        }
        // A number field holds a cheque number, or a word such as ATM, DEP or XFR.
        let number = record
            .number
            .as_deref()
            .map(str::trim)
            .filter(|n| !n.is_empty());
        let (number, kind) = match number {
            Some(n)
                if n.trim_start_matches('#')
                    .bytes()
                    .all(|b| b.is_ascii_digit()) =>
            {
                (Some(n.trim_start_matches('#').to_owned()), None)
            }
            Some(word) => (None, Some(word.to_ascii_uppercase())),
            None => (None, None),
        };
        statement.lines.push(StatementLine {
            bank_id: None,
            date,
            value_date: None,
            amount,
            payee: text::tidy(record.payee.as_deref().unwrap_or_default()),
            memo: text::tidy(record.memo.as_deref().unwrap_or_default()),
            number,
            kind,
            category: if record.splits > 0 {
                None
            } else {
                record.category.as_deref().and_then(category)
            },
            entry: *entry,
        });
    }
    statement.add_note(Note::ZERO_LEFT_OUT, zero);
    statement.finish();
    statement
}

/// A category as written, without the class that may follow a `/`. A transfer names the
/// other account in brackets, `[Savings]`, and keeps them, so it can be told from a
/// category of the same name.
fn category(written: &str) -> Option<String> {
    let written = written.trim();
    let category = if written.starts_with('[') {
        match written.find(']') {
            Some(end) => &written[..=end],
            None => written,
        }
    } else {
        written.split('/').next().unwrap_or_default()
    };
    let category = category.trim();
    (!category.is_empty() && category != "[]").then(|| category.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_category_loses_its_class_and_a_transfer_keeps_its_brackets() {
        assert_eq!(
            category("Food:Groceries/Home").as_deref(),
            Some("Food:Groceries")
        );
        assert_eq!(category("[Savings]/Home").as_deref(), Some("[Savings]"));
        assert_eq!(category("Rent").as_deref(), Some("Rent"));
        assert_eq!(category("/Home"), None);
        assert_eq!(category(""), None);
    }
}
