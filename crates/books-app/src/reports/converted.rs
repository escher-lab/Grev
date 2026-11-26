//! Statements' figures in one currency, and the lines that converting them makes.
//!
//! An account kept in the report's currency is read as it always was, from the kept monthly
//! totals. An account in another commodity is converted as `convert` says: its balance at the
//! price and rate on each date, what moved on each transaction's own date. The transactions of
//! accounts holding a security are kept in memory with their lots; the few of other accounts in
//! another currency are read.
//!
//! Converting at the rate on a balance's date while what moved is converted on its own leaves a
//! gap: what the holdings in other currencies and securities gained or lost while they were
//! held. A statement shows it in lines of its own: the gains on investments sold that no
//! account was posted with, worked out from the lots; the unrealized gains on investments; and
//! the unrealized gains on other currencies. A cash flow shows what rates did to cash in other
//! currencies.

use std::collections::{HashMap, HashSet};

use books_domain::{AccountId, AccountKind, CommodityKind, Date, DateRange};
use jiff::ToSpan;

use super::figures::{Figures, Rules, Screen, add, beginning, span};
use crate::accounts::AccountIndex;
use crate::app::App;
use crate::convert::{Rates, lots_opened};
use crate::error::AppError;

/// Figures in the report's currency, by account, one for each column, debits positive.
#[derive(Default)]
pub(crate) struct Converted {
    /// An account with nothing in any column may be missing.
    pub(crate) figures: Figures,
    /// The accounts left out, each with the first date no rate or price was found for.
    pub(crate) missing: HashMap<AccountId, Date>,
    /// For accounts that hold or owe another commodity, converted at the rate on each date:
    /// what they came to as each transaction was converted on its own date. Asked for with
    /// their balances.
    pub(crate) history: Figures,
    /// The figures of the accounts left out, in their own commodity.
    pub(crate) apart: Figures,
}

/// Notes an account left out for want of a rate on `date`, keeping the first such date.
pub(crate) fn note_missing(missing: &mut HashMap<AccountId, Date>, account: AccountId, date: Date) {
    missing
        .entry(account)
        .and_modify(|first| *first = (*first).min(date))
        .or_insert(date);
}

impl Converted {
    fn left_out(&mut self, account: AccountId, date: Date) {
        note_missing(&mut self.missing, account, date);
    }

    /// Adds what one transaction did to the accounts in `counted`, converted, to each column
    /// whose dates hold it.
    #[allow(clippy::too_many_arguments)]
    fn take(
        &mut self,
        index: &AccountIndex,
        rates: &Rates,
        ranges: &[DateRange],
        rules: &Rules<'_>,
        date: Date,
        currency: books_domain::CommodityId,
        closing: bool,
        splits: &[(AccountId, i64, i64)],
        counted: &HashSet<AccountId>,
    ) {
        if rules.skip_closing && closing {
            return;
        }
        let through = rules.through;
        if let Some(through) = through
            && !splits
                .iter()
                .any(|(account, _, _)| through.contains(account))
        {
            return;
        }
        let hits: Vec<usize> = (0..ranges.len())
            .filter(|column| ranges[*column].contains(date))
            .collect();
        if hits.is_empty() {
            return;
        }
        let counts = |account: &AccountId| {
            counted.contains(account) && !through.is_some_and(|through| through.contains(account))
        };
        match rates.parts(index, currency, date, splits) {
            Some(parts) => {
                for (account, part) in parts {
                    if !counts(&account) {
                        continue;
                    }
                    for column in &hits {
                        add(
                            &mut self.figures,
                            account,
                            ranges.len(),
                            *column,
                            i128::from(part),
                        );
                    }
                }
            }
            None => {
                for (account, _, _) in splits {
                    if counts(account) {
                        self.left_out(*account, date);
                    }
                }
            }
        }
    }

    /// Leaves out every account found missing: its converted figures go, and its own, from
    /// `own`, are kept apart.
    fn settle(mut self, own: &Figures) -> Self {
        for account in self.missing.keys() {
            self.figures.remove(account);
            self.history.remove(account);
            if let Some(figures) = own.get(account) {
                self.apart.insert(*account, figures.clone());
            }
        }
        self
    }
}

/// Whether an account holds a security rather than a currency.
pub(crate) fn holds_security(index: &AccountIndex, account: AccountId) -> bool {
    index
        .commodity_of(account)
        .is_ok_and(|commodity| commodity.kind != CommodityKind::Currency)
}

/// Whether an account holds or owes, rather than being equity, income or spending.
pub(crate) fn holds_or_owes(index: &AccountIndex, account: AccountId) -> bool {
    index.get(account).is_some_and(|row| {
        matches!(
            row.account.kind,
            AccountKind::Asset | AccountKind::Liability
        )
    })
}

/// The accounts not kept in the report's currency.
pub(crate) fn foreign_accounts(index: &AccountIndex, rates: &Rates) -> HashSet<AccountId> {
    index
        .in_order()
        .iter()
        .map(|(row, _)| row.account.id)
        .filter(|id| !index.holds(*id, rates.into.id))
        .collect()
}

impl App {
    /// What each account's splits add up to over each run of dates, in the report's currency:
    /// where an account is in another commodity, each transaction converted on its own date.
    pub(crate) fn converted_flows(
        &self,
        index: &AccountIndex,
        ranges: &[DateRange],
        rules: &Rules<'_>,
        rates: &Rates,
    ) -> Result<Converted, AppError> {
        if !rules.filter.trim().is_empty() {
            return self.filtered_flows(index, ranges, rules, rates);
        }
        let own = self.flows(index, ranges, rules)?;
        let foreign = foreign_accounts(index, rates);
        let mut converted = if foreign.is_empty() {
            Converted::default()
        } else {
            self.foreign_flows(index, &foreign, ranges, rules, rates)?
        };
        for (account, figures) in &own {
            if !foreign.contains(account) {
                converted.figures.insert(*account, figures.clone());
            }
        }
        Ok(converted.settle(&own))
    }

    /// As `converted_flows`, under a filter: each account's part of each transaction tested as
    /// its own register tests it, and converted with the transaction.
    fn filtered_flows(
        &self,
        index: &AccountIndex,
        ranges: &[DateRange],
        rules: &Rules<'_>,
        rates: &Rates,
    ) -> Result<Converted, AppError> {
        let columns = ranges.len();
        let mut converted = Converted::default();
        let Some(span) = span(ranges) else {
            return Ok(converted);
        };
        let into = rates.into.id;
        // What the accounts in other commodities moved, in their own, for any left out.
        let mut own = Figures::new();
        let mut screen = Screen::new(index, rules.filter.trim());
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
            let kept = screen.kept(transaction)?;
            let parts = if kept.iter().any(|part| !index.holds(part.account, into)) {
                let splits: Vec<(AccountId, i64, i64)> = transaction
                    .splits
                    .iter()
                    .map(|split| (split.account, split.quantity, split.value))
                    .collect();
                rates.by_account(index, transaction.currency, transaction.post_date, &splits)
            } else {
                None
            };
            for part in kept {
                if rules
                    .through
                    .is_some_and(|through| through.contains(&part.account))
                {
                    continue;
                }
                let amount = if index.holds(part.account, into) {
                    part.amount
                } else {
                    for column in &hits {
                        add(&mut own, part.account, columns, *column, part.amount);
                    }
                    if let Some(parts) = &parts {
                        parts.get(&part.account).copied().unwrap_or(0)
                    } else {
                        converted.left_out(part.account, transaction.post_date);
                        continue;
                    }
                };
                for column in &hits {
                    add(
                        &mut converted.figures,
                        part.account,
                        columns,
                        *column,
                        amount,
                    );
                }
            }
        }
        Ok(converted.settle(&own))
    }

    /// What `accounts`, none of them kept in the report's currency, moved over each run of
    /// dates, each transaction converted on its own date.
    fn foreign_flows(
        &self,
        index: &AccountIndex,
        accounts: &HashSet<AccountId>,
        ranges: &[DateRange],
        rules: &Rules<'_>,
        rates: &Rates,
    ) -> Result<Converted, AppError> {
        let mut converted = Converted::default();
        let Some(span) = span(ranges) else {
            return Ok(converted);
        };
        let (held, other): (HashSet<AccountId>, HashSet<AccountId>) = accounts
            .iter()
            .partition(|account| holds_security(index, **account));
        // The holdings' transactions are kept with their lots.
        if !held.is_empty() {
            let worked = self.worked_out()?;
            let events = &worked.inputs.events;
            let first = events.partition_point(|event| event.date < span.from);
            let mut splits: Vec<(AccountId, i64, i64)> = Vec::new();
            for event in &events[first..] {
                if event.date > span.to {
                    break;
                }
                if !event.legs.iter().any(|leg| held.contains(&leg.account)) {
                    continue;
                }
                splits.clear();
                splits.extend(
                    event
                        .legs
                        .iter()
                        .map(|leg| (leg.account, leg.quantity, leg.value)),
                );
                converted.take(
                    index,
                    rates,
                    ranges,
                    rules,
                    event.date,
                    event.currency,
                    false,
                    &splits,
                    &held,
                );
            }
        }
        if !other.is_empty() {
            let list: Vec<AccountId> = other.iter().copied().collect();
            let ledger = self
                .store
                .read()
                .ledger_touching(&list, Some(span.from), span.to)?;
            let mut splits: Vec<(AccountId, i64, i64)> = Vec::new();
            for transaction in &ledger {
                splits.clear();
                splits.extend(
                    transaction
                        .splits
                        .iter()
                        .map(|split| (split.account, split.quantity, split.value)),
                );
                converted.take(
                    index,
                    rates,
                    ranges,
                    rules,
                    transaction.post_date,
                    transaction.currency,
                    transaction.closing,
                    &splits,
                    &other,
                );
            }
        }
        Ok(converted)
    }

    /// Each account's balance at the end of each of `ends`, in the report's currency. An
    /// account that holds or owes another commodity is converted at the price and rate on each
    /// date, with its `history` alongside where asked; equity, income and spending in another
    /// are converted as they moved, each transaction on its own date.
    pub(crate) fn converted_balances(
        &self,
        index: &AccountIndex,
        ends: &[Date],
        filter: &str,
        rates: &Rates,
        history: bool,
    ) -> Result<Converted, AppError> {
        let columns = ends.len();
        let own = self.balances(index, ends, filter)?;
        let foreign = foreign_accounts(index, rates);
        let mut converted = Converted::default();
        let read = self.store.read();
        for (account, figures) in &own {
            if !foreign.contains(account) {
                converted.figures.insert(*account, figures.clone());
                continue;
            }
            if !holds_or_owes(index, *account) {
                continue;
            }
            let commodity = index.commodity_of(*account)?;
            let mut shown = Vec::with_capacity(columns);
            for (column, end) in ends.iter().enumerate() {
                let balance = figures[column];
                let value = if balance == 0 {
                    Some(0)
                } else {
                    let Ok(balance) = i64::try_from(balance) else {
                        return Err(books_domain::AmountError::Overflow.into());
                    };
                    if commodity.kind == CommodityKind::Currency {
                        rates.convert(balance, commodity.id, *end)
                    } else {
                        rates
                            .value_of_security(&read, commodity, balance, *end)?
                            .map(|valued| valued.value)
                    }
                };
                match value {
                    Some(value) => shown.push(i128::from(value)),
                    None => {
                        converted.left_out(*account, *end);
                        break;
                    }
                }
            }
            if shown.len() == columns {
                converted.figures.insert(*account, shown);
            }
        }

        // Equity, income and spending in another commodity, and where asked the history of
        // what holds or owes one: everything up to each date, as it moved.
        let wanted: HashSet<AccountId> = foreign
            .iter()
            .copied()
            .filter(|account| history || !holds_or_owes(index, *account))
            .collect();
        if !wanted.is_empty() {
            let ranges: Vec<DateRange> = ends
                .iter()
                .map(|end| DateRange {
                    from: beginning(),
                    to: *end,
                })
                .collect();
            let rules = Rules {
                skip_closing: false,
                filter,
                through: None,
            };
            let moved = if filter.trim().is_empty() {
                self.foreign_flows(index, &wanted, &ranges, &rules, rates)?
            } else {
                self.filtered_flows(index, &ranges, &rules, rates)?
            };
            for (account, date) in moved.missing {
                if wanted.contains(&account) {
                    converted.left_out(account, date);
                }
            }
            for (account, figures) in moved.figures {
                if !wanted.contains(&account) {
                    continue;
                }
                if holds_or_owes(index, account) {
                    converted.history.insert(account, figures);
                } else {
                    converted.figures.insert(account, figures);
                }
            }
        }
        Ok(converted.settle(&own))
    }

    /// The gains on investments sold over each run of dates that no account was posted with,
    /// in the report's currency, as the ledger keeps them: a gain is a credit, below nought.
    /// `None` where the book holds no securities. A sale whose gain cannot be converted leaves
    /// its account out, with the date.
    pub(crate) fn unposted_gains(
        &self,
        index: &AccountIndex,
        ranges: &[DateRange],
        rates: &Rates,
        missing: &mut HashMap<AccountId, Date>,
    ) -> Result<Option<Vec<i128>>, AppError> {
        let worked = self.worked_out()?;
        if worked.inputs.holdings.is_empty() {
            return Ok(None);
        }
        let mut leave_out = |account: AccountId, date: Date| note_missing(missing, account, date);
        let mut figures = vec![0_i128; ranges.len()];
        let columns_of = |date: Date| -> Vec<usize> {
            (0..ranges.len())
                .filter(|column| ranges[*column].contains(date))
                .collect()
        };
        let opened = lots_opened(&worked.lots);
        for disposal in &worked.lots.disposals {
            let hits = columns_of(disposal.date);
            if hits.is_empty() {
                continue;
            }
            let came_in = disposal
                .lot
                .and_then(|lot| opened.get(&(disposal.account, lot)).copied())
                .unwrap_or(disposal.date);
            let Some(gain) = rates.gain_of(disposal, came_in) else {
                leave_out(disposal.account, disposal.date);
                continue;
            };
            for column in hits {
                // A gain is a credit.
                figures[column] -= i128::from(gain);
            }
        }
        // What was posted to the gains accounts in the sales, or for them, is in those
        // accounts already.
        let gains = &worked.inputs.gains_accounts;
        let mut splits: Vec<(AccountId, i64, i64)> = Vec::new();
        for event in &worked.inputs.events {
            if !event.legs.iter().any(|leg| gains.contains(&leg.account)) {
                continue;
            }
            let hits = columns_of(event.date);
            if hits.is_empty() {
                continue;
            }
            splits.clear();
            splits.extend(
                event
                    .legs
                    .iter()
                    .map(|leg| (leg.account, leg.quantity, leg.value)),
            );
            let Some(parts) = rates.parts(index, event.currency, event.date, &splits) else {
                for leg in &event.legs {
                    if gains.contains(&leg.account) {
                        leave_out(leg.account, event.date);
                    }
                }
                continue;
            };
            let posted: i128 = parts
                .iter()
                .filter(|(account, _)| gains.contains(account))
                .map(|(_, part)| i128::from(*part))
                .sum();
            for column in &hits {
                figures[*column] -= posted;
            }
        }
        Ok(Some(figures))
    }

    /// For each run of dates, what exchange rates did to the cash in `cash` kept in other
    /// currencies: what it came to at the rate on the last day, less what it came to at the
    /// rate on the day before the first, less what moved in and out, each on its own date.
    pub(crate) fn exchange_effect(
        &self,
        index: &AccountIndex,
        cash: &HashSet<AccountId>,
        ranges: &[DateRange],
        rates: &Rates,
        missing: &mut HashMap<AccountId, Date>,
    ) -> Result<Vec<i128>, AppError> {
        let mut effect = vec![0_i128; ranges.len()];
        let foreign: HashSet<AccountId> = cash
            .iter()
            .copied()
            .filter(|account| !index.holds(*account, rates.into.id))
            .collect();
        if foreign.is_empty() {
            return Ok(effect);
        }
        let opening: Vec<Date> = ranges
            .iter()
            .map(|range| range.from.checked_sub(1.day()).unwrap_or(range.from))
            .collect();
        let closing: Vec<Date> = ranges.iter().map(|range| range.to).collect();
        let before = self.converted_balances(index, &opening, "", rates, false)?;
        let after = self.converted_balances(index, &closing, "", rates, false)?;
        let rules = Rules {
            skip_closing: true,
            filter: "",
            through: None,
        };
        let moved = self.foreign_flows(index, &foreign, ranges, &rules, rates)?;
        for account in &foreign {
            let first = [&before.missing, &after.missing, &moved.missing]
                .iter()
                .filter_map(|found| found.get(account))
                .min()
                .copied();
            if let Some(date) = first {
                note_missing(missing, *account, date);
                continue;
            }
            for (column, effect) in effect.iter_mut().enumerate() {
                let at = |figures: &Figures| {
                    figures
                        .get(account)
                        .and_then(|figures| figures.get(column))
                        .copied()
                        .unwrap_or(0)
                };
                *effect += at(&after.figures) - at(&before.figures) - at(&moved.figures);
            }
        }
        Ok(effect)
    }
}
