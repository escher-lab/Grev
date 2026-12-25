//! An account's register, one transaction, and autocomplete.
//!
//! A register is worked out once per account, with its running balance and the text a
//! filter searches, and kept. A screen then asks for one window of rows at a time as it
//! scrolls, and each window is answered from memory. When the book changes, only the
//! transactions the change touched are read again; the running balances are then worked
//! out afresh in memory, which is quick even for 100,000 rows. A change to an account starts it
//! afresh only where a row would read differently for it: another name does that, while closing or
//! describing one, or adding one, does not.
//!
//! A register can also show an account with every account below it, as a report's figure
//! for a parent account is made of theirs. Each row is then the one that sub-account's own
//! register shows, and the running balance runs over all of them.
//!
//! Asked for another currency, as a report's figure in it opens its rows, each row is also
//! converted into it on its own date, exactly as the report converts it, and the register says
//! what the rows it keeps add up to, and the account's balance at the rate on the report's date.

use std::collections::{HashMap, HashSet};

use grev_domain::{
    AccountId, Amount, AmountError, Commodity, CommodityId, CommodityKind, Date, PartyId,
    ReconcileState, Scale, TransactionId,
};
use grev_store::{AccountRow, Queries, RegisterEntry, StoredTransaction};

use crate::accounts::AccountIndex;
use crate::actions::parse_date;
use crate::api::{
    CommodityView, OtherAccount, OtherSide, RegisterConverted, RegisterQuery, RegisterRow,
    RegisterView, ScheduleDay, SplitCount, SplitView, SuggestQuery, SuggestionsView,
    TransactionView,
};
use crate::app::App;
use crate::convert::{Rates, currency_asked};
use crate::error::AppError;
use crate::filter::{Candidate, Filter, Language};

/// The most rows one register query returns.
const MAX_ROWS: u32 = 1_000;

/// The most suggestions one autocomplete query returns.
const MAX_SUGGESTIONS: u32 = 20;

/// Past this many things changed at once (an import, an undo of one), a register is worked
/// out afresh rather than caught up.
const CATCH_UP_LIMIT: u32 = 1_000;

/// One account's register, kept until the book changes.
pub(crate) struct RegisterCache {
    account: AccountId,
    /// The accounts whose rows it holds, in the chart's order: the account, and when the
    /// accounts below it are shown too, those.
    members: Vec<AccountId>,
    /// The account's own commodity, which the running balance is kept in. Rows of an account
    /// below it in another commodity leave the balance as it was.
    commodity: CommodityId,
    /// The latest change set when it was worked out.
    as_of: i64,
    /// The chart as its rows were read with it.
    chart: ChartRead,
    entries: Vec<Entry>,
    /// Running totals over every entry, debits positive.
    balance: i128,
    cleared: i128,
    reconciled: i128,
    /// The last filter applied, kept until the filter or the entries change.
    filtered: Option<Filtered>,
    /// Every row in another currency, the last asked for, kept until the entries change.
    converted: Option<ConvertedRows>,
}

/// What rows take from the chart: each account's path, which a filter searches, and what the account
/// holds.
type ChartRead = HashMap<AccountId, (String, CommodityId)>;

fn chart_read(index: &AccountIndex) -> ChartRead {
    index
        .in_order()
        .into_iter()
        .filter_map(|(row, _)| {
            let path = index.path_of(row.account.id)?.to_owned();
            Some((row.account.id, (path, row.account.commodity)))
        })
        .collect()
}

/// A register's rows converted into another currency.
struct ConvertedRows {
    into: CommodityId,
    rates: std::sync::Arc<Rates>,
    /// Each entry's amount converted on its own date, in step with the entries; `None` where
    /// there was no rate.
    amounts: Vec<Option<i64>>,
}

/// What a register's filter kept.
struct Filtered {
    /// The filter's text.
    text: String,
    /// The accounts its transactions must also touch.
    with: Vec<AccountId>,
    /// The positions of the entries it keeps.
    keep: Vec<u32>,
    /// The terms it could not understand.
    ignored: Vec<String>,
}

/// One row of a register, with what its filter looks at.
pub(crate) struct Entry {
    stored: RegisterEntry,
    /// The account the row belongs to.
    account: AccountId,
    /// That account's commodity.
    commodity: CommodityId,
    /// That account's place among the register's accounts, which orders the rows of one
    /// transaction.
    rank: usize,
    /// The account's balance once this entry is counted, debits positive.
    running: i128,
    /// Everything a filter word may be found in, in lower case.
    text: String,
    /// The other accounts' paths, in lower case.
    accounts: Vec<String>,
    /// How many accounts other than its own the transaction touches.
    others: u32,
    /// Whether every split is in the transaction's currency.
    simple: bool,
}

impl Entry {
    pub(crate) fn new(
        stored: RegisterEntry,
        index: &AccountIndex,
        account: AccountId,
        rank: usize,
    ) -> Self {
        let own_commodity = index
            .facts(account)
            .map_or(stored.currency, |facts| facts.commodity);
        let accounts: Vec<String> = stored
            .others
            .iter()
            .map(|other| {
                index
                    .path_of(other.account)
                    .unwrap_or_default()
                    .to_lowercase()
            })
            .collect();
        let mut text = String::new();
        for part in [
            stored.description.as_str(),
            stored.number.as_deref().unwrap_or_default(),
            stored.memo.as_str(),
            stored.notes.as_str(),
        ] {
            text.push_str(part);
            text.push('\u{1f}');
        }
        for (other, path) in stored.others.iter().zip(&accounts) {
            text.push_str(path);
            text.push('\u{1f}');
            text.push_str(&other.memo);
            text.push('\u{1f}');
        }
        let text = text.to_lowercase();
        let mut distinct: Vec<AccountId> = Vec::new();
        for other in &stored.others {
            if !distinct.contains(&other.account) {
                distinct.push(other.account);
            }
        }

        let simple = own_commodity == stored.currency
            && stored.others.iter().all(|other| {
                index
                    .facts(other.account)
                    .is_some_and(|facts| facts.commodity == stored.currency)
            });

        Self {
            stored,
            account,
            commodity: own_commodity,
            rank,
            running: 0,
            text,
            accounts,
            others: u32::try_from(distinct.len()).unwrap_or(u32::MAX),
            simple,
        }
    }

    /// What a filter tests it by, with the name of its contact in lower case.
    pub(crate) fn candidate<'a>(&'a self, contact: &'a str) -> Candidate<'a> {
        Candidate {
            text: &self.text,
            accounts: &self.accounts,
            magnitude: self.stored.quantity.minor().saturating_abs(),
            direction: self.stored.quantity.signum(),
            date: self.stored.post_date,
            state: self.stored.state,
            links: self.stored.documents,
            closing: self.stored.closing,
            // The text starts with the description, up to the first separator.
            description: self.text.split('\u{1f}').next().unwrap_or_default(),
            others: self.others,
            contact,
            document: None,
            found: 0,
        }
    }

    /// Where it comes in the register: the order the store lists transactions in, then the
    /// order of the register's accounts.
    fn order(&self) -> (Date, &str, TransactionId, usize) {
        (
            self.stored.post_date,
            self.stored.entered_at.as_str(),
            self.stored.transaction,
            self.rank,
        )
    }
}

/// Every entry of the transactions `only` names, or of every transaction, for the register's
/// accounts, in register order.
fn read_entries(
    queries: Queries<'_>,
    index: &AccountIndex,
    members: &[AccountId],
    only: Option<TransactionId>,
) -> Result<Vec<Entry>, AppError> {
    let mut entries: Vec<Entry> = match (members, only) {
        ([account], None) => queries
            .register(*account)?
            .into_iter()
            .map(|stored| Entry::new(stored, index, *account, 0))
            .collect(),
        ([account], Some(id)) => queries
            .register_entry(*account, id)?
            .into_iter()
            .map(|stored| Entry::new(stored, index, *account, 0))
            .collect(),
        _ => {
            let rank: HashMap<AccountId, usize> = members
                .iter()
                .enumerate()
                .map(|(rank, id)| (*id, rank))
                .collect();
            queries
                .register_set(members, only)?
                .into_iter()
                .map(|(account, stored)| {
                    let rank = rank.get(&account).copied().unwrap_or(usize::MAX);
                    Entry::new(stored, index, account, rank)
                })
                .collect()
        }
    };
    if members.len() > 1 {
        entries.sort_by(|a, b| a.order().cmp(&b.order()));
    }
    Ok(entries)
}

impl RegisterCache {
    fn build(
        app: &App,
        index: &AccountIndex,
        row: &AccountRow,
        subaccounts: bool,
        as_of: i64,
    ) -> Result<Self, AppError> {
        let members = if subaccounts {
            index.subtree(row.account.id)
        } else {
            vec![row.account.id]
        };
        let entries = read_entries(app.store.read(), index, &members, None)?;
        let mut cache = Self {
            account: row.account.id,
            members,
            commodity: row.account.commodity,
            as_of,
            chart: chart_read(index),
            entries,
            balance: 0,
            cleared: 0,
            reconciled: 0,
            filtered: None,
            converted: None,
        };
        cache.total();
        Ok(cache)
    }

    /// Each entry converted into `rates.into` on its own date, as a report converts it: the
    /// entry's transaction as a whole, and the entry's account's part of it.
    fn convert(&self, index: &AccountIndex, rates: &Rates) -> Vec<Option<i64>> {
        let into = rates.into.id;
        let mut splits: Vec<(AccountId, i64, i64)> = Vec::new();
        self.entries
            .iter()
            .map(|entry| {
                let stored = &entry.stored;
                if index.holds(entry.account, into) {
                    return Some(stored.quantity.minor());
                }
                splits.clear();
                splits.push((entry.account, stored.quantity.minor(), stored.value.minor()));
                splits.extend(
                    stored
                        .others
                        .iter()
                        .map(|other| (other.account, other.quantity.minor(), other.value.minor())),
                );
                rates
                    .parts(index, stored.currency, stored.post_date, &splits)?
                    .into_iter()
                    .find(|(account, _)| *account == entry.account)
                    .map(|(_, part)| part)
            })
            .collect()
    }

    /// Works out the running balance after every entry, and the totals, in order.
    fn total(&mut self) {
        let (mut balance, mut cleared, mut reconciled) = (0_i128, 0_i128, 0_i128);
        for entry in &mut self.entries {
            let quantity = if entry.commodity == self.commodity {
                i128::from(entry.stored.quantity.minor())
            } else {
                0
            };
            balance += quantity;
            match entry.stored.state {
                ReconcileState::Unreconciled => {}
                ReconcileState::Cleared => cleared += quantity,
                ReconcileState::Reconciled => {
                    cleared += quantity;
                    reconciled += quantity;
                }
            }
            entry.running = balance;
        }
        self.balance = balance;
        self.cleared = cleared;
        self.reconciled = reconciled;
    }

    /// Whether its rows still read as they would if they were worked out with the chart as it is
    /// now: the same accounts below it, in the same order, and every account with the path and the
    /// commodity it had. No row kept names an account that is new since, or one that is gone.
    fn reads_the_same(&self, index: &AccountIndex, now: &ChartRead) -> bool {
        (self.members.len() == 1 || self.members == index.subtree(self.account))
            && self
                .chart
                .iter()
                .all(|(id, was)| now.get(id).is_none_or(|now| now == was))
    }

    /// Catches up with the changes made since it was worked out, reading again only the
    /// transactions they touched. False when that will not do: an account changed in a way its rows
    /// show, a commodity or the book itself changed, which can alter how every row reads, or so
    /// much changed that working it out afresh is quicker. The caller then does that.
    fn catch_up(&mut self, app: &App, index: &AccountIndex, as_of: i64) -> Result<bool, AppError> {
        let Some(subjects) = app
            .store
            .read()
            .subjects_since(self.as_of, CATCH_UP_LIMIT)?
        else {
            return Ok(false);
        };
        let mut changed = HashSet::with_capacity(subjects.len());
        let mut chart_changed = false;
        for subject in &subjects {
            match crate::app::Subject::of(subject) {
                crate::app::Subject::Transaction(id) => {
                    changed.insert(id.parse::<TransactionId>()?);
                }
                // Statements, the inbox, rules and the like do not change how a register
                // reads.
                crate::app::Subject::Aside => {}
                crate::app::Subject::Structure if subject.starts_with("account:") => {
                    chart_changed = true;
                }
                crate::app::Subject::Structure => return Ok(false),
            }
        }
        if chart_changed {
            let now = chart_read(index);
            if !self.reads_the_same(index, &now) {
                return Ok(false);
            }
            self.chart = now;
        }

        let queries = app.store.read();
        let mut fresh = Vec::new();
        for id in &changed {
            fresh.extend(read_entries(queries, index, &self.members, Some(*id))?);
        }
        fresh.sort_by(|a, b| a.order().cmp(&b.order()));

        // Both lists are in register order: merge them, leaving out the old version of
        // everything that changed.
        let kept = std::mem::take(&mut self.entries)
            .into_iter()
            .filter(|entry| !changed.contains(&entry.stored.transaction));
        let mut merged = Vec::with_capacity(kept.size_hint().1.unwrap_or(0) + fresh.len());
        let mut fresh = fresh.into_iter().peekable();
        for entry in kept {
            while let Some(next) = fresh.next_if(|next| next.order() < entry.order()) {
                merged.push(next);
            }
            merged.push(entry);
        }
        merged.extend(fresh);

        self.entries = merged;
        self.as_of = as_of;
        self.filtered = None;
        self.converted = None;
        self.total();
        Ok(true)
    }

    /// Applies a filter, and keeps only transactions that also touch one of `with` when it
    /// names any, reusing the last result when neither has changed. Contacts' names, which
    /// can change without the register changing, are read afresh, through `names`, whenever
    /// the filter asks about them.
    fn apply_filter(
        &mut self,
        text: &str,
        with: &[AccountId],
        scale: Scale,
        names: impl FnOnce() -> Result<HashMap<PartyId, String>, AppError>,
    ) -> Result<(), AppError> {
        if text.is_empty() && with.is_empty() {
            self.filtered = None;
            return Ok(());
        }
        let filter = Filter::parse_in(Language::Register, text, scale);
        if !filter.has_contacts()
            && self
                .filtered
                .as_ref()
                .is_some_and(|previous| previous.text == text && previous.with == with)
        {
            return Ok(());
        }
        let names: HashMap<PartyId, String> = if filter.has_contacts() {
            names()?
                .into_iter()
                .map(|(party, name)| (party, name.to_lowercase()))
                .collect()
        } else {
            HashMap::new()
        };
        let keep: Vec<u32> = self
            .entries
            .iter()
            .enumerate()
            .filter(|(_, entry)| {
                let contact = entry
                    .stored
                    .party
                    .and_then(|party| names.get(&party))
                    .map_or("", String::as_str);
                (filter.is_empty() || filter.matches(&entry.candidate(contact)))
                    && (with.is_empty()
                        || entry
                            .stored
                            .others
                            .iter()
                            .any(|other| with.contains(&other.account)))
            })
            .map(|(position, _)| position as u32)
            .collect();
        self.filtered = Some(Filtered {
            text: text.to_owned(),
            with: with.to_vec(),
            keep,
            ignored: filter.ignored,
        });
        Ok(())
    }
}

impl App {
    /// One window of an account's register.
    pub fn register_view(&self, query: &RegisterQuery) -> Result<RegisterView, AppError> {
        let book = self.book()?;
        let index = AccountIndex::load(self.store.read())?;
        let row = index.resolve(&query.account)?.clone();
        let commodity = index.commodity(row.account.commodity)?.clone();
        let as_of = self.store.read().latest_change()?;
        // With nothing below it, an account's register with its sub-accounts is its own.
        let subaccounts = query.subaccounts && index.subtree(row.account.id).len() > 1;
        let with: Vec<AccountId> = query
            .with
            .iter()
            .map(|reference| index.resolve(reference).map(|found| found.account.id))
            .collect::<Result<_, _>>()?;

        let mut slot = self.register.borrow_mut();
        let same = |cache: &RegisterCache| {
            cache.account == row.account.id && (cache.members.len() > 1) == subaccounts
        };
        let current = match slot.as_mut() {
            Some(cache) if same(cache) && cache.as_of == as_of => true,
            Some(cache) if same(cache) && cache.as_of < as_of => {
                cache.catch_up(self, &index, as_of)?
            }
            _ => false,
        };
        if !current {
            *slot = Some(RegisterCache::build(
                self,
                &index,
                &row,
                subaccounts,
                as_of,
            )?);
        }
        let Some(cache) = slot.as_mut() else {
            unreachable!("the register was just worked out");
        };
        cache.apply_filter(query.filter.trim(), &with, commodity.scale, || {
            crate::business::names_of(&self.store.read())
        })?;

        // Another currency, where one is asked for and something shown is in another.
        let into: Option<Commodity> = match query.currency.as_deref().map(str::trim) {
            Some(code) if !code.is_empty() => {
                let into = currency_asked(&index, book.base_currency, Some(code))?;
                cache
                    .members
                    .iter()
                    .any(|member| !index.holds(*member, into.id))
                    .then_some(into)
            }
            _ => None,
        };
        if let Some(into) = &into
            && cache
                .converted
                .as_ref()
                .is_none_or(|converted| converted.into != into.id)
        {
            let rates = self.rates(&index, into)?;
            let amounts = cache.convert(&index, &rates);
            cache.converted = Some(ConvertedRows {
                into: into.id,
                rates,
                amounts,
            });
        }

        let (matches, ignored) = match &cache.filtered {
            Some(filtered) => (Some(&filtered.keep), filtered.ignored.clone()),
            None => (None, Vec::new()),
        };
        let match_count = matches.map_or(cache.entries.len(), Vec::len);
        let start = (query.offset as usize).min(match_count);
        let end = start
            .saturating_add(query.limit.min(MAX_ROWS) as usize)
            .min(match_count);

        let sign = i128::from(row.account.kind.natural_sign());
        let scale = commodity.scale;
        // A receivable or payable account's rows say who each is with and what is still open.
        let read = self.store.read();
        let mut owed_accounts: HashSet<AccountId> =
            read.accounts_with_role("receivable")?.into_iter().collect();
        owed_accounts.extend(read.accounts_with_role("payable")?);
        let business = owed_accounts.contains(&row.account.id);
        let open_book = if cache
            .members
            .iter()
            .any(|member| owed_accounts.contains(member))
        {
            Some(self.open_book()?)
        } else {
            None
        };
        let names: HashMap<PartyId, String> = if (start..end).any(|position| {
            let entry_index = matches.map_or(position, |keep| keep[position] as usize);
            cache.entries[entry_index].stored.party.is_some()
        }) {
            crate::business::names_of(&read)?
        } else {
            HashMap::new()
        };
        let mut rows = Vec::with_capacity(end - start);
        for position in start..end {
            let entry_index = matches.map_or(position, |keep| keep[position] as usize);
            let entry = &cache.entries[entry_index];
            let stored = &entry.stored;
            let own = if entry.commodity == commodity.id {
                None
            } else {
                Some(index.commodity(entry.commodity)?)
            };
            let holds = own.unwrap_or(&commodity);
            let traded = if holds.kind == CommodityKind::Currency {
                None
            } else {
                Some(self.traded(
                    stored,
                    entry.account,
                    holds,
                    index.commodity(stored.currency)?,
                )?)
            };
            rows.push(RegisterRow {
                transaction_id: stored.transaction.to_string(),
                index: position as u32,
                date: stored.post_date.to_string(),
                number: stored.number.clone(),
                description: stored.description.clone(),
                memo: stored.memo.clone(),
                amount: stored
                    .quantity
                    .to_decimal(own.map_or(scale, |own| own.scale)),
                balance: amount(entry.running * sign)?.to_decimal(scale),
                state: stored.state.into(),
                other: other_side(stored, &index),
                simple: entry.simple,
                documents: stored.documents,
                account: (cache.members.len() > 1).then(|| OtherAccount {
                    id: entry.account.to_string(),
                    path: index.path_of(entry.account).unwrap_or_default().to_owned(),
                }),
                commodity: own.map(CommodityView::from),
                value: traded.as_ref().map(|traded| traded.value.clone()),
                value_currency: traded.as_ref().map(|traded| traded.currency.clone()),
                price: traded.as_ref().and_then(|traded| traded.price.clone()),
                marked: traded.as_ref().is_some_and(|traded| traded.marked),
                trade: traded.and_then(|traded| traded.kind),
                converted: match (&into, &cache.converted) {
                    (Some(into), Some(converted)) => converted.amounts[entry_index]
                        .map(|part| Amount::from_minor(part).to_decimal(into.scale)),
                    _ => None,
                },
                held: held_by(&self.store.read(), stored.transaction)?,
                contact: stored.party.map(|party| party.to_string()),
                contact_name: stored
                    .party
                    .and_then(|party| names.get(&party).cloned())
                    .unwrap_or_default(),
                open: open_book
                    .as_ref()
                    .filter(|book| book.is_owed(entry.account))
                    .map(|book| {
                        let left = book
                            .open
                            .get(&(stored.transaction, entry.account))
                            .copied()
                            .unwrap_or(0);
                        Amount::from_minor(book.sign(entry.account) * left)
                            .to_decimal(own.map_or(scale, |own| own.scale))
                    }),
            });
        }
        let converted = match (&into, &cache.converted) {
            (Some(into), Some(converted)) => Some(self.register_converted(
                cache,
                converted,
                into,
                matches,
                &index,
                query.on.as_deref(),
                sign,
            )?),
            _ => None,
        };

        let account = index
            .view(index.commodity(book.base_currency)?)?
            .accounts
            .into_iter()
            .find(|view| view.id == row.account.id.to_string())
            .ok_or_else(|| AppError::AccountNotFound {
                reference: query.account.clone(),
            })?;

        Ok(RegisterView {
            account,
            total_count: count(cache.entries.len()),
            match_count: count(match_count),
            offset: count(start),
            rows,
            balance: amount(cache.balance * sign)?.to_decimal(scale),
            cleared: amount(cache.cleared * sign)?.to_decimal(scale),
            reconciled: amount(cache.reconciled * sign)?.to_decimal(scale),
            ignored,
            waiting: u32::try_from(self.store.read().waiting_lines(Some(row.account.id))?)
                .unwrap_or(u32::MAX),
            subaccounts,
            with: with
                .iter()
                .map(|id| index.account_ref(*id))
                .collect::<Result<_, _>>()?,
            converted,
            business,
        })
    }

    /// What a register's rows come to in another currency: those the filter keeps, each on its
    /// own date, and the account's balance at the end of `on`, at the price and rate that day.
    #[allow(clippy::too_many_arguments)]
    fn register_converted(
        &self,
        cache: &RegisterCache,
        converted: &ConvertedRows,
        into: &Commodity,
        matches: Option<&Vec<u32>>,
        index: &AccountIndex,
        on: Option<&str>,
        sign: i128,
    ) -> Result<RegisterConverted, AppError> {
        let on = match on.map(str::trim) {
            Some(text) if !text.is_empty() => parse_date(text)?,
            _ => self.today(&ScheduleDay { today: None })?,
        };
        let text = |raw: i128| -> Result<String, AppError> {
            Ok(amount(raw * sign)?.to_decimal(into.scale))
        };
        let mut missing: Option<Date> = None;
        let mut note = |date: Date| missing = Some(missing.map_or(date, |kept| kept.min(date)));

        // The rows kept, each as converted.
        let kept: Box<dyn Iterator<Item = usize>> = match matches {
            Some(keep) => Box::new(keep.iter().map(|position| *position as usize)),
            None => Box::new(0..cache.entries.len()),
        };
        let mut sum: Option<i128> = Some(0);
        for at in kept {
            match converted.amounts[at] {
                Some(part) => {
                    sum = sum.map(|sum| sum + i128::from(part));
                }
                None => {
                    sum = None;
                    note(cache.entries[at].stored.post_date);
                }
            }
        }

        // The balance on the day: each account's own, at the price and rate that day.
        let mut held: HashMap<AccountId, i128> = HashMap::new();
        for entry in &cache.entries {
            if entry.stored.post_date > on {
                break;
            }
            *held.entry(entry.account).or_default() += i128::from(entry.stored.quantity.minor());
        }
        let read = self.store.read();
        let mut balance: Option<i128> = Some(0);
        for (account, quantity) in held {
            if quantity == 0 {
                continue;
            }
            let holds = index.commodity_of(account)?;
            let Ok(quantity) = i64::try_from(quantity) else {
                return Err(AmountError::Overflow.into());
            };
            let value = if holds.id == into.id {
                Some(quantity)
            } else if holds.kind == CommodityKind::Currency {
                converted.rates.convert(quantity, holds.id, on)
            } else {
                converted
                    .rates
                    .value_of_security(&read, holds, quantity, on)?
                    .map(|valued| valued.value)
            };
            match value {
                Some(value) => balance = balance.map(|balance| balance + i128::from(value)),
                None => {
                    balance = None;
                    note(on);
                }
            }
        }
        Ok(RegisterConverted {
            currency: CommodityView::from(into),
            sum: sum.map(text).transpose()?,
            balance: balance.map(text).transpose()?,
            on: on.to_string(),
            missing: missing.map(|date| date.to_string()),
        })
    }

    /// One transaction with all its splits.
    pub fn transaction_view(&self, id: &str) -> Result<TransactionView, AppError> {
        let id: TransactionId = id.trim().parse()?;
        let stored = self
            .store
            .read()
            .transaction(id)?
            .ok_or_else(|| AppError::TransactionNotFound { id: id.to_string() })?;
        let index = AccountIndex::load(self.store.read())?;
        view_of(&stored, &index, self.store.read())
    }

    /// For each earlier description that starts with what has been typed, the latest
    /// transaction that had it.
    pub fn suggest(&self, query: &SuggestQuery) -> Result<SuggestionsView, AppError> {
        let text = query.text.trim();
        if text.is_empty() {
            return Ok(SuggestionsView {
                transactions: Vec::new(),
            });
        }
        let index = AccountIndex::load(self.store.read())?;
        let account = query
            .account
            .as_deref()
            .map(|reference| index.resolve(reference).map(|row| row.account.id))
            .transpose()?;
        let read = self.store.read();
        let ids =
            read.latest_by_description(text, account, query.limit.clamp(1, MAX_SUGGESTIONS))?;
        let mut transactions = Vec::with_capacity(ids.len());
        for id in ids {
            if let Some(stored) = read.transaction(id)? {
                transactions.push(view_of(&stored, &index, read)?);
            }
        }
        Ok(SuggestionsView { transactions })
    }
}

/// A stored transaction as the interface sees it.
pub(crate) fn view_of(
    stored: &StoredTransaction,
    index: &AccountIndex,
    read: Queries<'_>,
) -> Result<TransactionView, AppError> {
    let transaction = &stored.transaction;
    let currency = index.commodity(transaction.currency)?;
    let mut splits = Vec::with_capacity(transaction.splits.len());
    let mut simple = true;
    for split in &transaction.splits {
        let commodity = index.commodity_of(split.account)?;
        simple &= commodity.id == currency.id;
        splits.push(SplitView {
            id: split.id.to_string(),
            account_id: split.account.to_string(),
            account_path: index.path_of(split.account).unwrap_or_default().to_owned(),
            commodity: CommodityView::from(commodity),
            quantity: split.quantity.to_decimal(commodity.scale),
            value: split.value.to_decimal(currency.scale),
            memo: split.memo.clone(),
            action: split.action.clone(),
            state: split.reconcile.into(),
        });
    }
    let mark = read.trade(transaction.id)?;
    let trade = mark
        .as_ref()
        .and_then(|mark| crate::api::TradeKind::from_code(&mark.kind));
    let contact = match read.txn_party(transaction.id)? {
        Some(party) => read.party(party)?.as_ref().map(crate::business::summary_of),
        None => None,
    };
    Ok(TransactionView {
        trade,
        marked: mark.as_ref().is_some_and(crate::invest::is_marked),
        held: held_by(&read, transaction.id)?,
        contact,
        id: transaction.id.to_string(),
        date: transaction.post_date.to_string(),
        number: transaction.number.clone(),
        description: transaction.description.clone(),
        notes: transaction.notes.clone(),
        currency: CommodityView::from(currency),
        entered_at: stored.entered_at.to_string(),
        splits,
        simple,
        documents: read
            .transaction_documents(transaction.id)?
            .iter()
            .map(crate::documents::summary)
            .collect(),
    })
}

/// The posted document that holds a transaction, if one does.
pub(crate) fn held_by(
    read: &grev_store::Queries<'_>,
    transaction: grev_domain::TransactionId,
) -> Result<Option<crate::api::HeldBy>, AppError> {
    Ok(match read.holder_of(transaction)? {
        Some(holder) => Some(crate::api::HeldBy {
            invoice: holder.invoice.to_string(),
            kind: crate::api::InvoiceKind::from_code(&holder.kind).ok_or_else(|| {
                AppError::Store(grev_store::StoreError::Corrupt {
                    what: format!("document {} has kind `{}`", holder.invoice, holder.kind),
                })
            })?,
            number: holder.number,
        }),
        None => None,
    })
}

fn other_side(entry: &RegisterEntry, index: &AccountIndex) -> OtherSide {
    let mut distinct: Vec<AccountId> = Vec::new();
    for other in &entry.others {
        if !distinct.contains(&other.account) {
            distinct.push(other.account);
        }
    }
    match distinct.as_slice() {
        [] => OtherSide::None,
        [only] => OtherSide::Account(OtherAccount {
            id: only.to_string(),
            path: index.path_of(*only).unwrap_or_default().to_owned(),
        }),
        many => OtherSide::Split(SplitCount {
            count: count(many.len()),
        }),
    }
}

fn amount(raw: i128) -> Result<Amount, AppError> {
    i64::try_from(raw)
        .map(Amount::from_minor)
        .map_err(|_| AmountError::Overflow.into())
}

fn count(value: usize) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicU64, Ordering};

    use base64::Engine;
    use base64::engine::general_purpose::STANDARD;
    use jiff::Timestamp;
    use uuid::Uuid;

    use super::*;
    use crate::api::{
        AccountNamed, Command, CreateAccount, EditAccount, ImportStatement, MoveAccount, NewSplit,
        PostTransaction, StatementFile, StatementReading,
    };
    use crate::app::NewBook;
    use crate::environment::{Environment, Identity};

    #[derive(Default)]
    struct Ticks(AtomicU64);

    impl Environment for Ticks {
        fn now(&self) -> Timestamp {
            let tick = self.0.fetch_add(1, Ordering::Relaxed) + 1;
            Timestamp::from_second(1_800_000_000 + tick as i64).unwrap()
        }

        fn new_uuid(&self) -> Uuid {
            Uuid::from_u128(u128::from(self.0.fetch_add(1, Ordering::Relaxed) + 1))
        }
    }

    fn split(account: &str, quantity: &str) -> NewSplit {
        NewSplit {
            id: None,
            account: account.into(),
            quantity: quantity.into(),
            value: None,
            memo: None,
            action: None,
        }
    }

    /// Whether the register's cache can catch up with the book as it now is, rather than
    /// being worked out afresh.
    fn catches_up(app: &App) -> bool {
        let index = AccountIndex::load(app.store.read()).unwrap();
        let latest = app.store.read().latest_change().unwrap();
        let mut slot = app.register.borrow_mut();
        let cache = slot.as_mut().expect("the register was asked for");
        cache.catch_up(app, &index, latest).unwrap()
    }

    /// A household's book with one transaction in it.
    fn household() -> App {
        let book = NewBook {
            name: "Household".into(),
            currency: "USD".into(),
            chart: Some("household".to_owned()),
        };
        let identity = Identity {
            device_id: "device-a".into(),
            actor: "tester".into(),
        };
        let mut app = App::in_memory(&book, identity, Box::<Ticks>::default()).unwrap();
        app.dispatch(Command::PostTransaction(PostTransaction {
            contact: None,
            date: "2026-11-01".into(),
            description: "Shop".into(),
            number: None,
            currency: None,
            notes: None,
            splits: vec![split("Groceries", "5.00"), split("Checking", "-5.00")],
        }))
        .unwrap();
        app
    }

    fn asked(account: &str, subaccounts: bool) -> RegisterQuery {
        RegisterQuery {
            account: account.into(),
            limit: 10,
            subaccounts,
            ..Default::default()
        }
    }

    #[test]
    fn work_in_the_inbox_does_not_cost_the_register_its_cache() {
        let mut app = household();
        app.register_view(&asked("Checking", false)).unwrap();

        let statement = "OFXHEADER:100\n\n<OFX><BANKMSGSRSV1><STMTTRNRS><STMTRS><CURDEF>USD\
            <BANKACCTFROM><ACCTID>1</BANKACCTFROM><BANKTRANLIST><STMTTRN><TRNTYPE>DEBIT\
            <DTPOSTED>20261102<TRNAMT>-3.00<FITID>F1<NAME>CAFE</STMTTRN></BANKTRANLIST>\
            </STMTRS></STMTTRNRS></BANKMSGSRSV1></OFX>";
        app.dispatch(Command::ImportStatement(ImportStatement {
            file: StatementFile {
                file_name: "a.ofx".into(),
                content: STANDARD.encode(statement),
            },
            reading: StatementReading::default(),
            account: "Checking".into(),
        }))
        .unwrap();
        assert!(
            catches_up(&app),
            "a statement does not change how a register reads"
        );
    }

    #[test]
    fn only_what_a_row_shows_of_an_account_costs_the_register_its_cache() {
        let pets = || {
            Command::CreateAccount(CreateAccount {
                name: "Pets".into(),
                parent: Some("Expenses".into()),
                ..Default::default()
            })
        };
        let named = |account: &str| AccountNamed {
            account: account.into(),
        };
        let edit = |name: Option<&str>, notes: Option<&str>| {
            Command::EditAccount(EditAccount {
                account: "Groceries".into(),
                name: name.map(Into::into),
                notes: notes.map(Into::into),
                ..Default::default()
            })
        };
        let moved = |parent: Option<&str>, position: Option<u32>| {
            Command::MoveAccount(MoveAccount {
                account: "Groceries".into(),
                parent: parent.map(Into::into),
                position,
            })
        };
        // Each change in turn, with whether the register of one account, and that of the expenses
        // with every account below them, are kept through it.
        let steps = [
            ("adding an account", pets(), true, false),
            ("notes", edit(None, Some("Weekly")), true, true),
            ("closing", Command::CloseAccount(named("Pets")), true, true),
            (
                "reopening",
                Command::ReopenAccount(named("Pets")),
                true,
                true,
            ),
            (
                "another place in the list",
                moved(None, Some(2)),
                true,
                false,
            ),
            ("another name", edit(Some("Food"), None), false, false),
            ("undoing that", Command::Undo, false, false),
            (
                "moving into another",
                moved(Some("Pets"), None),
                false,
                false,
            ),
            ("undoing that", Command::Undo, false, false),
            (
                "deleting",
                Command::DeleteAccount(named("Pets")),
                true,
                false,
            ),
        ];
        for (query, whole) in [
            (asked("Checking", false), false),
            (asked("Expenses", true), true),
        ] {
            let mut app = household();
            for (what, command, one, many) in steps.clone() {
                app.register_view(&query).unwrap();
                app.dispatch(command).unwrap();
                let kept = if whole { many } else { one };
                assert_eq!(catches_up(&app), kept, "{what}, in {}", query.account);
            }
        }
    }
}
