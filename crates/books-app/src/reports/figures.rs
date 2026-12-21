//! The figures behind a statement: what each account's splits add up to over some dates, or
//! its balance on a date.
//!
//! Without a filter, whole months come from the kept monthly totals and the days of a part
//! month from the splits, so a statement costs about the same whatever the book's length.
//! With a filter, each account's transactions over the dates are read and tested exactly as
//! its own register tests them, so that every figure is the sum of the rows its register
//! shows under the same filter.

use std::collections::{HashMap, HashSet};

use books_domain::{AccountId, Date, DateRange, PartyId, ReconcileState, Scale};
use books_store::LedgerTransaction;
use jiff::ToSpan;

use crate::accounts::AccountIndex;
use crate::app::App;
use crate::error::AppError;
use crate::filter::{Candidate, Filter, Language};

/// Figures by account, one for each column, in each account's own commodity, debits
/// positive. An account with nothing in any column may be missing.
pub(crate) type Figures = HashMap<AccountId, Vec<i128>>;

/// Which transactions count towards a statement's figures.
pub(crate) struct Rules<'a> {
    /// Leave out closing entries.
    pub(crate) skip_closing: bool,
    /// The statement's filter, in the register's language; empty for none.
    pub(crate) filter: &'a str,
    /// Count only what moves money into or out of these accounts, by the other accounts.
    pub(crate) through: Option<&'a HashSet<AccountId>>,
}

/// The earliest day a book could hold, for "from the start".
pub(super) fn beginning() -> Date {
    Date::constant(1, 1, 1)
}

/// Whole months, by their first day, and the parts of months, that a run of dates covers.
fn pieces(range: DateRange) -> (Vec<Date>, Vec<DateRange>) {
    let mut months = Vec::new();
    let mut parts = Vec::new();
    let mut cursor = range.from;
    while cursor <= range.to {
        let first = cursor.first_of_month();
        let last = cursor.last_of_month();
        if cursor == first && last <= range.to {
            months.push(first);
        } else {
            parts.push(DateRange {
                from: cursor,
                to: last.min(range.to),
            });
        }
        let Ok(next) = last.checked_add(1.day()) else {
            break;
        };
        cursor = next;
    }
    (months, parts)
}

pub(super) fn add(
    figures: &mut Figures,
    account: AccountId,
    columns: usize,
    column: usize,
    amount: i128,
) {
    figures.entry(account).or_insert_with(|| vec![0; columns])[column] += amount;
}

/// Tests each account's part of a transaction as that account's register would: its amount,
/// date, state and documents, and the words of the transaction, its own memos and the other
/// accounts with their memos.
pub(crate) struct Screen<'a> {
    index: &'a AccountIndex,
    text: &'a str,
    /// The filter, read once for each number of decimal places it meets.
    read: HashMap<Scale, Filter>,
    /// Each account's path in lower case, worked out the first time it is needed.
    paths: HashMap<AccountId, String>,
    /// Whether the filter looks at words, or at the other accounts, at all.
    pub(crate) words: bool,
    accounts: bool,
    /// Whether it asks whom a transaction is with, and so needs `names`.
    contacts: bool,
    /// Each contact's name, in lower case, where the filter asks about contacts.
    names: HashMap<PartyId, String>,
}

/// One account's part of a transaction.
struct Part {
    account: AccountId,
    quantity: i64,
    state: ReconcileState,
}

/// One account's part of a transaction that a filter kept, as that account's register shows it.
pub(crate) struct Kept {
    pub(crate) account: AccountId,
    /// In the account's commodity, debits positive.
    pub(crate) amount: i128,
    /// The least reconciled of the account's splits in the transaction.
    pub(crate) state: ReconcileState,
    /// How many accounts other than its own the transaction touches.
    pub(crate) others: u32,
    /// That other account, where there is just one.
    pub(crate) other: Option<AccountId>,
}

impl<'a> Screen<'a> {
    pub(crate) fn new(index: &'a AccountIndex, text: &'a str) -> Self {
        let sample = Filter::parse_in(
            Language::Reports,
            text,
            Scale::new(2).expect("two places is a scale"),
        );
        Self {
            index,
            text,
            read: HashMap::new(),
            paths: HashMap::new(),
            words: sample.has_words(),
            accounts: sample.has_accounts(),
            contacts: sample.has_contacts(),
            names: HashMap::new(),
        }
    }

    fn path(&mut self, account: AccountId) -> &str {
        let index = self.index;
        self.paths
            .entry(account)
            .or_insert_with(|| index.path_of(account).unwrap_or_default().to_lowercase())
    }

    /// Each account's part of `transaction` that the filter keeps.
    pub(crate) fn kept(&mut self, transaction: &LedgerTransaction) -> Result<Vec<Kept>, AppError> {
        let mut parts: Vec<Part> = Vec::new();
        for split in &transaction.splits {
            match parts.iter_mut().find(|part| part.account == split.account) {
                Some(part) => {
                    part.quantity += split.quantity;
                    part.state = least_reconciled(part.state, split.reconcile);
                }
                None => parts.push(Part {
                    account: split.account,
                    quantity: split.quantity,
                    state: split.reconcile,
                }),
            }
        }

        // The words every part shares, and each split's path and memo, in lower case, once.
        // Each field ends with a separator no word holds, so the order of the fields does not
        // change what is found.
        let shared = if self.words {
            let mut shared = String::new();
            for piece in [
                transaction.description.as_str(),
                transaction.number.as_deref().unwrap_or_default(),
                transaction.notes.as_str(),
            ] {
                shared.push_str(&piece.to_lowercase());
                shared.push('\u{1f}');
            }
            shared
        } else {
            String::new()
        };
        let mut split_paths: Vec<String> = Vec::with_capacity(transaction.splits.len());
        if self.words || self.accounts {
            for split in &transaction.splits {
                let path = self.path(split.account).to_owned();
                split_paths.push(path);
            }
        }
        let memos: Vec<String> = if self.words {
            transaction
                .splits
                .iter()
                .map(|split| split.memo.to_lowercase())
                .collect()
        } else {
            Vec::new()
        };

        let touched = u32::try_from(parts.len().saturating_sub(1)).unwrap_or(u32::MAX);
        let accounts_touched: Vec<AccountId> = parts.iter().map(|part| part.account).collect();
        let description = shared.split('\u{1f}').next().unwrap_or_default();
        let mut kept = Vec::new();
        for part in parts {
            let mut text = String::new();
            let mut others: Vec<String> = Vec::new();
            if self.words {
                text.push_str(&shared);
                // The account's own memos, joined as its register joins them.
                let own: Vec<&str> = transaction
                    .splits
                    .iter()
                    .zip(&memos)
                    .filter(|(split, memo)| split.account == part.account && !memo.is_empty())
                    .map(|(_, memo)| memo.as_str())
                    .collect();
                text.push_str(&own.join(" · "));
                text.push('\u{1f}');
            }
            for (position, split) in transaction.splits.iter().enumerate() {
                if split.account == part.account {
                    continue;
                }
                if self.words {
                    text.push_str(&split_paths[position]);
                    text.push('\u{1f}');
                    text.push_str(&memos[position]);
                    text.push('\u{1f}');
                }
                if self.accounts {
                    others.push(split_paths[position].clone());
                }
            }
            let scale = self.index.commodity_of(part.account)?.scale;
            let text_of_filter = self.text;
            let filter = self
                .read
                .entry(scale)
                .or_insert_with(|| Filter::parse_in(Language::Reports, text_of_filter, scale));
            let keeps = filter.matches(&Candidate {
                text: &text,
                accounts: &others,
                magnitude: part.quantity.saturating_abs(),
                direction: part.quantity.signum(),
                date: transaction.post_date,
                state: part.state,
                links: transaction.documents,
                closing: transaction.closing,
                description,
                others: touched,
                contact: transaction
                    .party
                    .and_then(|party| self.names.get(&party))
                    .map_or("", String::as_str),
                document: None,
                found: 0,
            });
            if keeps {
                kept.push(Kept {
                    account: part.account,
                    amount: i128::from(part.quantity),
                    state: part.state,
                    others: touched,
                    other: match accounts_touched.as_slice() {
                        [a, b] if *a == part.account => Some(*b),
                        [a, _] => Some(*a),
                        _ => None,
                    },
                });
            }
        }
        Ok(kept)
    }
}

fn least_reconciled(a: ReconcileState, b: ReconcileState) -> ReconcileState {
    let rank = |state: ReconcileState| match state {
        ReconcileState::Unreconciled => 0,
        ReconcileState::Cleared => 1,
        ReconcileState::Reconciled => 2,
    };
    if rank(a) <= rank(b) { a } else { b }
}

impl App {
    /// A screen for `text`, which knows every contact's name where the filter asks about
    /// contacts.
    pub(crate) fn screen<'a>(
        &self,
        index: &'a AccountIndex,
        text: &'a str,
    ) -> Result<Screen<'a>, AppError> {
        let mut screen = Screen::new(index, text);
        if screen.contacts {
            screen.names = self
                .store
                .read()
                .parties()?
                .into_iter()
                .map(|party| (party.id, party.name.to_lowercase()))
                .collect();
        }
        Ok(screen)
    }

    /// What each account's splits add up to over each run of dates.
    pub(crate) fn flows(
        &self,
        index: &AccountIndex,
        ranges: &[DateRange],
        rules: &Rules<'_>,
    ) -> Result<Figures, AppError> {
        let columns = ranges.len();
        let mut figures = Figures::new();
        let Some(span) = span(ranges) else {
            return Ok(figures);
        };
        if !rules.filter.trim().is_empty() {
            let mut screen = self.screen(index, rules.filter.trim())?;
            let ledger = self
                .store
                .read()
                .ledger(Some(span.from), span.to, screen.words)?;
            for transaction in &ledger {
                if rules.skip_closing && transaction.closing {
                    continue;
                }
                if let Some(through) = rules.through
                    && !transaction
                        .splits
                        .iter()
                        .any(|split| through.contains(&split.account))
                {
                    continue;
                }
                let hits: Vec<usize> = (0..columns)
                    .filter(|column| ranges[*column].contains(transaction.post_date))
                    .collect();
                for part in screen.kept(transaction)? {
                    if rules
                        .through
                        .is_some_and(|through| through.contains(&part.account))
                    {
                        continue;
                    }
                    for column in &hits {
                        add(&mut figures, part.account, columns, *column, part.amount);
                    }
                }
            }
            return Ok(figures);
        }

        if let Some(through) = rules.through {
            let through: Vec<AccountId> = through.iter().copied().collect();
            for (column, range) in ranges.iter().enumerate() {
                for (account, total) in self
                    .store
                    .read()
                    .flows_through(&through, range.from, range.to)?
                {
                    add(&mut figures, account, columns, column, i128::from(total));
                }
            }
            return Ok(figures);
        }

        let skip = |closing: i64| {
            if rules.skip_closing {
                i128::from(closing)
            } else {
                0
            }
        };
        let months = self.store.read().month_totals(span.from, span.to)?;
        let mut by_month: HashMap<Date, Vec<(AccountId, i128)>> = HashMap::new();
        for total in months {
            by_month.entry(total.month).or_default().push((
                total.account,
                i128::from(total.quantity) - skip(total.closing),
            ));
        }
        for (column, range) in ranges.iter().enumerate() {
            let (whole, parts) = pieces(*range);
            for month in whole {
                for (account, amount) in by_month.get(&month).into_iter().flatten() {
                    add(&mut figures, *account, columns, column, *amount);
                }
            }
            for part in parts {
                for (account, total) in self.store.read().day_totals(part.from, part.to)? {
                    let amount = i128::from(total.quantity) - skip(total.closing);
                    add(&mut figures, account, columns, column, amount);
                }
            }
        }
        Ok(figures)
    }

    /// Each account's balance at the end of each of `ends`, closing entries counted.
    pub(crate) fn balances(
        &self,
        index: &AccountIndex,
        ends: &[Date],
        filter: &str,
    ) -> Result<Figures, AppError> {
        let columns = ends.len();
        let mut figures = Figures::new();
        let Some(last) = ends.iter().max().copied() else {
            return Ok(figures);
        };
        if !filter.trim().is_empty() {
            let mut screen = self.screen(index, filter.trim())?;
            let ledger = self.store.read().ledger(None, last, screen.words)?;
            for transaction in &ledger {
                let hits: Vec<usize> = (0..columns)
                    .filter(|column| transaction.post_date <= ends[*column])
                    .collect();
                for part in screen.kept(transaction)? {
                    for column in &hits {
                        add(&mut figures, part.account, columns, *column, part.amount);
                    }
                }
            }
            return Ok(figures);
        }

        let months = self.store.read().month_totals(beginning(), last)?;
        for (column, end) in ends.iter().enumerate() {
            let month = end.first_of_month();
            let whole_month = *end == end.last_of_month();
            for total in &months {
                if total.month < month || (whole_month && total.month == month) {
                    add(
                        &mut figures,
                        total.account,
                        columns,
                        column,
                        i128::from(total.quantity),
                    );
                }
            }
            if !whole_month {
                for (account, total) in self.store.read().day_totals(month, *end)? {
                    add(
                        &mut figures,
                        account,
                        columns,
                        column,
                        i128::from(total.quantity),
                    );
                }
            }
        }
        Ok(figures)
    }
}

/// The filter terms not understood, read in a currency with `scale` places.
pub(crate) fn ignored_terms(filter: &str, scale: Scale) -> Vec<String> {
    Filter::parse_in(Language::Reports, filter.trim(), scale).ignored
}

/// From the first day of the earliest range to the last of the latest.
pub(super) fn span(ranges: &[DateRange]) -> Option<DateRange> {
    let from = ranges.iter().map(|range| range.from).min()?;
    let to = ranges.iter().map(|range| range.to).max()?;
    Some(DateRange { from, to })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(year: i16, month: i8, day: i8) -> Date {
        Date::constant(year, month, day)
    }

    #[test]
    fn dates_divide_into_whole_months_and_parts() {
        let (months, parts) = pieces(DateRange {
            from: day(2026, 1, 15),
            to: day(2026, 4, 10),
        });
        assert_eq!(months, [day(2026, 2, 1), day(2026, 3, 1)]);
        assert_eq!(
            parts,
            [
                DateRange {
                    from: day(2026, 1, 15),
                    to: day(2026, 1, 31)
                },
                DateRange {
                    from: day(2026, 4, 1),
                    to: day(2026, 4, 10)
                },
            ]
        );
        let (months, parts) = pieces(DateRange {
            from: day(2026, 1, 1),
            to: day(2026, 12, 31),
        });
        assert_eq!(months.len(), 12);
        assert!(parts.is_empty());
    }
}
