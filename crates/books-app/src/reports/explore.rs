//! The Explorer: entries grouped by one or two things down and one across, and added up.
//!
//! An entry is one account's part of a transaction, as that account's register shows it. The
//! Explorer reads and tests entries exactly as a filtered statement does (see `figures`), and
//! groups them only by what a register can be opened at exactly: an account with or without the
//! accounts below it, filter terms, and the other accounts a transaction must touch. So every
//! figure opens the rows that add up to it.

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

use books_domain::{
    AccountId, Amount, AmountError, Commodity, CommodityKind, Date, DateRange, PartyId, Preset,
    ReconcileState, Scale, Step, YearStart, period,
};
use jiff::ToSpan;

use super::statement::preset_of;
use crate::accounts::AccountIndex;
use crate::actions::parse_date;
use crate::api::{
    CommodityView, ContactLink, Counted, EntriesLeftOut, ExploreAccount, ExploreDescription,
    ExploreDocument, ExploreKey, ExploreLine, ExploreMeasure, ExploreNotes, ExplorePeriod,
    ExploreQuery, ExploreState, ExploreValue, ExploreView, RegisterDrill, ScheduleDay,
};
use crate::app::App;
use crate::error::AppError;
use crate::filter::{Filter, Language};

/// The most rows an exploration shows. The rest are put together in one.
pub(crate) const MOST_LINES: usize = 200;
/// The most columns. A run of months, quarters or years longer than this is refused; other
/// columns past it are put together in one.
pub(crate) const MOST_COLUMNS: usize = 60;
/// How many things rows can be grouped by, one inside the other.
const MOST_ROW_DIMENSIONS: usize = 2;

/// What entries are grouped by.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum Dimension {
    /// Each account itself.
    Account,
    /// Accounts counted at a level of the tree, 1 for the top, each with the accounts below it.
    Level(u32),
    /// The other account a transaction touches.
    Other,
    Description,
    Period(Step),
    State,
    /// Whether a document is linked.
    Document,
    /// The customer, supplier or employee a transaction is with.
    Contact,
}

impl Dimension {
    pub(crate) fn parse(text: &str) -> Result<Self, AppError> {
        Ok(match text.trim().to_lowercase().as_str() {
            "account" => Dimension::Account,
            "account:1" => Dimension::Level(1),
            "account:2" => Dimension::Level(2),
            "account:3" => Dimension::Level(3),
            "other" => Dimension::Other,
            "description" => Dimension::Description,
            "year" => Dimension::Period(Step::Year),
            "quarter" => Dimension::Period(Step::Quarter),
            "month" => Dimension::Period(Step::Month),
            "state" => Dimension::State,
            "document" => Dimension::Document,
            "contact" => Dimension::Contact,
            _ => {
                return Err(AppError::ExploreDimension {
                    text: text.to_owned(),
                });
            }
        })
    }

    pub(crate) fn code(self) -> String {
        match self {
            Dimension::Account => "account".to_owned(),
            Dimension::Level(level) => format!("account:{level}"),
            Dimension::Other => "other".to_owned(),
            Dimension::Description => "description".to_owned(),
            Dimension::Period(Step::Year) => "year".to_owned(),
            Dimension::Period(Step::Quarter) => "quarter".to_owned(),
            Dimension::Period(Step::Month) => "month".to_owned(),
            Dimension::State => "state".to_owned(),
            Dimension::Document => "document".to_owned(),
            Dimension::Contact => "contact".to_owned(),
        }
    }
}

/// The dimensions of a query, checked: one or two for rows, none or one for columns, and none
/// twice.
pub(crate) fn dimensions(
    rows: &[String],
    columns: Option<&str>,
) -> Result<(Vec<Dimension>, Option<Dimension>), AppError> {
    if rows.is_empty() || rows.len() > MOST_ROW_DIMENSIONS {
        return Err(AppError::ExploreDimension {
            text: rows.join(", "),
        });
    }
    let rows: Vec<Dimension> = rows
        .iter()
        .map(|text| Dimension::parse(text))
        .collect::<Result<_, _>>()?;
    let columns = columns
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(Dimension::parse)
        .transpose()?;
    let mut seen: Vec<Dimension> = Vec::new();
    for dimension in rows.iter().copied().chain(columns) {
        if seen.contains(&dimension) {
            return Err(AppError::ExploreDimension {
                text: dimension.code(),
            });
        }
        seen.push(dimension);
    }
    Ok((rows, columns))
}

/// What one entry is grouped as, for one dimension.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
enum Group {
    /// An account, with the accounts below it or not.
    Account(AccountId, bool),
    Other(AccountId),
    Several,
    NoOther,
    /// In lower case.
    Description(String),
    /// The first day of the period, before it is cut to the dates explored.
    Period(Date),
    State(ReconcileState),
    Document(bool),
    /// The contact a transaction is with, by their name in lower case, then by id; `None` for
    /// transactions with no one.
    Contact(Option<(String, PartyId)>),
}

/// Where a group comes among the others of its dimension.
fn rank(group: &Group, position: &HashMap<AccountId, usize>) -> (u8, i64, String) {
    let at = |account: &AccountId| position.get(account).copied().unwrap_or(usize::MAX) as i64;
    match group {
        Group::Account(account, below) => (0, at(account) * 2 + i64::from(*below), String::new()),
        Group::Other(account) => (0, at(account), String::new()),
        Group::Several => (1, 0, String::new()),
        Group::NoOther => (2, 0, String::new()),
        Group::Description(text) => (0, 0, text.clone()),
        Group::Period(first) => (
            0,
            i64::from(first.year()) * 10_000
                + i64::from(first.month()) * 100
                + i64::from(first.day()),
            String::new(),
        ),
        Group::State(state) => (
            0,
            match state {
                ReconcileState::Unreconciled => 0,
                ReconcileState::Cleared => 1,
                ReconcileState::Reconciled => 2,
            },
            String::new(),
        ),
        Group::Document(linked) => (0, i64::from(!*linked), String::new()),
        Group::Contact(Some((name, _))) => (0, 0, name.clone()),
        Group::Contact(None) => (2, 0, String::new()),
    }
}

fn compare(a: &[Group], b: &[Group], position: &HashMap<AccountId, usize>) -> Ordering {
    for (left, right) in a.iter().zip(b) {
        let order = rank(left, position).cmp(&rank(right, position));
        if order != Ordering::Equal {
            return order;
        }
    }
    a.len().cmp(&b.len())
}

/// One entry counted: where it goes and what it adds.
struct Item {
    line: u32,
    column: u32,
    /// The transaction's place in the ledger read, so that each is counted once.
    transaction: u32,
    quantity: i64,
    /// 1, or -1 for an account read as credits: income, debts and equity.
    sign: i8,
}

/// What a group of entries adds up to.
#[derive(Clone, Copy, Default)]
struct Cell {
    total: i128,
    money_in: i128,
    money_out: i128,
    transactions: u32,
    /// The last transaction counted, so that one with two entries here counts once.
    last: Option<u32>,
    any: bool,
    /// Whether any money went in, or out: a measure of money in has nothing to show, and
    /// nothing to open, where none did.
    any_in: bool,
    any_out: bool,
}

impl Cell {
    fn add(&mut self, item: &Item) {
        let quantity = i128::from(item.quantity);
        self.total += quantity * i128::from(item.sign);
        if quantity > 0 {
            self.money_in += quantity;
            self.any_in = true;
        } else if quantity < 0 {
            self.money_out -= quantity;
            self.any_out = true;
        }
        if self.last != Some(item.transaction) {
            self.transactions += 1;
            self.last = Some(item.transaction);
        }
        self.any = true;
    }

    /// The measure, in the currency's smallest unit, or a count.
    fn measure(&self, measure: ExploreMeasure) -> i128 {
        match measure {
            ExploreMeasure::Total => self.total,
            ExploreMeasure::MoneyIn => self.money_in,
            ExploreMeasure::MoneyOut => self.money_out,
            ExploreMeasure::Transactions => i128::from(self.transactions),
            ExploreMeasure::Average => {
                let count = i128::from(self.transactions.max(1));
                let whole = self.total / count;
                let left = self.total % count;
                // Halves round away from nought.
                if left.abs() * 2 >= count && left != 0 {
                    whole + self.total.signum()
                } else {
                    whole
                }
            }
        }
    }

    fn text(&self, measure: ExploreMeasure, scale: Scale) -> Result<Option<String>, AppError> {
        let any = match measure {
            ExploreMeasure::MoneyIn => self.any_in,
            ExploreMeasure::MoneyOut => self.any_out,
            _ => self.any,
        };
        if !any {
            return Ok(None);
        }
        let value = self.measure(measure);
        if measure == ExploreMeasure::Transactions {
            return Ok(Some(value.to_string()));
        }
        i64::try_from(value)
            .map(|minor| Some(Amount::from_minor(minor).to_decimal(scale)))
            .map_err(|_| AmountError::Overflow.into())
    }
}

/// The dates a query asks for: this financial year unless it says.
fn dates(query: &ExploreQuery, year: YearStart, today: Date) -> Result<DateRange, AppError> {
    let read = |text: &Option<String>| -> Result<Option<Date>, AppError> {
        match text.as_deref().map(str::trim) {
            Some(text) if !text.is_empty() => parse_date(text).map(Some),
            _ => Ok(None),
        }
    };
    Ok(match (read(&query.from)?, read(&query.to)?) {
        (Some(from), Some(to)) => DateRange::new(from, to)?,
        (None, Some(to)) => DateRange {
            from: year.year_of(to).from.min(to),
            to,
        },
        (Some(from), None) => DateRange::new(from, today.max(from))?,
        (None, None) => query
            .preset
            .map(preset_of)
            .unwrap_or(Preset::ThisYear)
            .range(year, today),
    })
}

/// Every period of `step` that `range` covers, each by its first day, uncut.
fn every_period(year: YearStart, step: Step, range: DateRange) -> Result<Vec<Date>, AppError> {
    let mut found = Vec::new();
    let mut current = period::period_containing(year, step, range.from);
    loop {
        if found.len() == MOST_COLUMNS {
            return Err(books_domain::PeriodError::TooManyColumns { most: MOST_COLUMNS }.into());
        }
        found.push(current.from);
        if current.to >= range.to {
            return Ok(found);
        }
        let Ok(next) = current.to.checked_add(1.day()) else {
            return Ok(found);
        };
        current = period::period_containing(year, step, next);
    }
}

/// What every account explored is grouped as, by each account dimension asked for.
struct Explored<'a> {
    index: &'a AccountIndex,
    /// The accounts explored, each with the root it is under.
    scope: HashMap<AccountId, AccountId>,
    /// Each account's level, 1 for the top.
    level: HashMap<AccountId, u32>,
    /// Each account's place in the chart's order.
    position: HashMap<AccountId, usize>,
}

impl Explored<'_> {
    /// The account an entry in `account` is counted under at `level`, with whether the
    /// accounts below it come too.
    fn at_level(&self, account: AccountId, level: u32) -> (AccountId, bool) {
        let root = self.scope.get(&account).copied().unwrap_or(account);
        let root_level = self.level.get(&root).copied().unwrap_or(1);
        if root_level >= level {
            // The account explored stands for everything below it.
            return (root, true);
        }
        let own = self.level.get(&account).copied().unwrap_or(1);
        match own.cmp(&level) {
            // Above the level: its own entries, apart from those of the accounts below it.
            Ordering::Less => (account, false),
            Ordering::Equal => (account, true),
            Ordering::Greater => {
                let mut current = account;
                while self.level.get(&current).copied().unwrap_or(1) > level {
                    match self.index.get(current).and_then(|row| row.account.parent) {
                        Some(parent) => current = parent,
                        None => break,
                    }
                }
                (current, true)
            }
        }
    }
}

impl App {
    /// Entries grouped and added up, as the query asks.
    pub fn explore_view(&self, query: &ExploreQuery) -> Result<ExploreView, AppError> {
        let (rows, columns) = dimensions(&query.rows, query.columns.as_deref())?;
        let book = self.book()?;
        let index = AccountIndex::load(self.store.read())?;
        let today = self.today(&ScheduleDay {
            today: query.today.clone(),
        })?;
        let year = book.year_start;
        let range = dates(query, year, today)?;
        let base = index.commodity(book.base_currency)?.clone();
        let filter_text = query.filter.trim();

        // The accounts explored: each named one with the accounts below it, or every account.
        let order = index.in_order();
        let mut level = HashMap::new();
        let mut position = HashMap::new();
        for (place, (row, depth)) in order.iter().enumerate() {
            level.insert(row.account.id, depth + 1);
            position.insert(row.account.id, place);
        }
        let mut named: Vec<AccountId> = Vec::new();
        for reference in &query.accounts {
            if reference.trim().is_empty() {
                continue;
            }
            let id = index.resolve(reference)?.account.id;
            if !named.contains(&id) {
                named.push(id);
            }
        }
        let roots: Vec<AccountId> = if named.is_empty() {
            order
                .iter()
                .filter(|(_, depth)| *depth == 0)
                .map(|(row, _)| row.account.id)
                .collect()
        } else {
            // An account below another one named is already explored with it.
            let all: HashSet<AccountId> = named
                .iter()
                .flat_map(|id| index.subtree(*id).into_iter().skip(1))
                .collect();
            let mut roots: Vec<AccountId> =
                named.into_iter().filter(|id| !all.contains(id)).collect();
            roots.sort_by_key(|id| position.get(id).copied().unwrap_or(usize::MAX));
            roots
        };
        let mut scope = HashMap::new();
        for root in &roots {
            for id in index.subtree(*root) {
                scope.insert(id, *root);
            }
        }
        let explored = Explored {
            index: &index,
            scope,
            level,
            position,
        };

        // The currency figures are in, and every one the explored accounts hold.
        let mut held: Vec<Commodity> = Vec::new();
        for id in explored.scope.keys() {
            let commodity = index.commodity_of(*id)?;
            if !held.iter().any(|known| known.id == commodity.id) {
                held.push(commodity.clone());
            }
        }
        if !held.iter().any(|known| known.id == base.id) {
            held.push(base.clone());
        }
        held.sort_by(|a, b| (a.id != base.id, &a.code).cmp(&(b.id != base.id, &b.code)));
        let currency = match query.currency.as_deref().map(str::trim) {
            Some(code) if !code.is_empty() => held
                .iter()
                .find(|known| known.code.eq_ignore_ascii_case(code))
                .cloned()
                .ok_or_else(|| AppError::CommodityNotFound {
                    code: code.to_owned(),
                })?,
            _ => base.clone(),
        };
        // Into a currency, every entry is converted; a security's shares are only ever counted
        // as they are.
        let own = query.own || currency.kind != CommodityKind::Currency;
        let rates = if own {
            None
        } else {
            Some(self.rates(&index, &currency)?)
        };

        // Closing entries are left out, as from an income statement, unless the filter asks
        // about them.
        let filter = Filter::parse_in(Language::Reports, filter_text, currency.scale);
        let skip_closing = !filter.has_closing();
        let ignored = filter.ignored.clone();

        // Each column's group, in order: for dates, every period of them.
        let mut column_groups: Vec<Group> = Vec::new();
        let mut column_at: HashMap<Group, u32> = HashMap::new();
        if let Some(Dimension::Period(step)) = columns {
            for first in every_period(year, step, range)? {
                column_at.insert(Group::Period(first), column_groups.len() as u32);
                column_groups.push(Group::Period(first));
            }
        }

        let describe =
            rows.contains(&Dimension::Description) || columns == Some(Dimension::Description);
        // Each contact's name, where entries are grouped by whom they are with.
        let contacts: HashMap<PartyId, (String, String)> =
            if rows.contains(&Dimension::Contact) || columns == Some(Dimension::Contact) {
                self.store
                    .read()
                    .parties()?
                    .into_iter()
                    .map(|party| (party.id, (party.name.to_lowercase(), party.name)))
                    .collect()
            } else {
                HashMap::new()
            };
        let mut screen = self.screen(&index, filter_text)?;
        let ledger =
            self.store
                .read()
                .ledger(Some(range.from), range.to, screen.words || describe)?;

        let mut line_groups: Vec<Vec<Group>> = Vec::new();
        let mut line_at: HashMap<Vec<Group>, u32> = HashMap::new();
        let mut descriptions: HashMap<String, String> = HashMap::new();
        let mut periods: HashMap<(Step, Date), Date> = HashMap::new();
        let mut items: Vec<Item> = Vec::new();
        let mut left_out: Vec<(Commodity, u32, Option<Date>)> = Vec::new();
        let mut converted: Vec<Commodity> = Vec::new();
        let mut closing_left_out = 0_u32;
        let mut splits: Vec<(AccountId, i64, i64)> = Vec::new();

        for (place, transaction) in ledger.iter().enumerate() {
            let touches = || {
                transaction
                    .splits
                    .iter()
                    .any(|split| explored.scope.contains_key(&split.account))
            };
            if skip_closing && transaction.closing {
                if touches() {
                    closing_left_out += 1;
                }
                continue;
            }
            if !touches() {
                continue;
            }
            let kept = screen.kept(transaction)?;
            // The transaction converted, the first time an entry needs it.
            let mut parts: Option<Option<HashMap<AccountId, i128>>> = None;
            for part in kept {
                if !explored.scope.contains_key(&part.account) {
                    continue;
                }
                let commodity = index.commodity_of(part.account)?;
                let mut amount = part.amount;
                if commodity.id != currency.id {
                    let found = rates.as_ref().and_then(|rates| {
                        parts
                            .get_or_insert_with(|| {
                                splits.clear();
                                splits.extend(
                                    transaction
                                        .splits
                                        .iter()
                                        .map(|split| (split.account, split.quantity, split.value)),
                                );
                                rates.by_account(
                                    &index,
                                    transaction.currency,
                                    transaction.post_date,
                                    &splits,
                                )
                            })
                            .as_ref()
                            .map(|parts| parts.get(&part.account).copied().unwrap_or(0))
                    });
                    match found {
                        Some(found) => {
                            amount = found;
                            if !converted.iter().any(|known| known.id == commodity.id) {
                                converted.push(commodity.clone());
                            }
                        }
                        None => {
                            // Each in its own, or no rate on its date.
                            let date = rates.is_some().then_some(transaction.post_date);
                            match left_out
                                .iter_mut()
                                .find(|(known, _, _)| known.id == commodity.id)
                            {
                                Some((_, count, first)) => {
                                    *count += 1;
                                    if let Some(date) = date {
                                        *first = Some(first.map_or(date, |kept| kept.min(date)));
                                    }
                                }
                                None => left_out.push((commodity.clone(), 1, date)),
                            }
                            continue;
                        }
                    }
                }
                let mut group_of = |dimension: Dimension| -> Group {
                    match dimension {
                        Dimension::Account => Group::Account(part.account, false),
                        Dimension::Level(at) => {
                            let (account, below) = explored.at_level(part.account, at);
                            Group::Account(account, below)
                        }
                        Dimension::Other => match (part.others, part.other) {
                            (1, Some(other)) => Group::Other(other),
                            (0, _) => Group::NoOther,
                            _ => Group::Several,
                        },
                        Dimension::Description => {
                            let lower = transaction.description.to_lowercase();
                            descriptions
                                .entry(lower.clone())
                                .or_insert_with(|| transaction.description.clone());
                            Group::Description(lower)
                        }
                        Dimension::Period(step) => Group::Period(
                            *periods
                                .entry((step, transaction.post_date))
                                .or_insert_with(|| {
                                    period::period_containing(year, step, transaction.post_date)
                                        .from
                                }),
                        ),
                        Dimension::State => Group::State(part.state),
                        Dimension::Document => Group::Document(transaction.documents > 0),
                        Dimension::Contact => Group::Contact(transaction.party.map(|party| {
                            let lower = contacts
                                .get(&party)
                                .map(|(lower, _)| lower.clone())
                                .unwrap_or_default();
                            (lower, party)
                        })),
                    }
                };
                let key: Vec<Group> = rows.iter().map(|dimension| group_of(*dimension)).collect();
                let column = match columns {
                    None => 0,
                    Some(dimension) => {
                        let group = group_of(dimension);
                        match column_at.get(&group) {
                            Some(at) => *at,
                            None => {
                                let at = column_groups.len() as u32;
                                column_at.insert(group.clone(), at);
                                column_groups.push(group);
                                at
                            }
                        }
                    }
                };
                let line = match line_at.get(&key) {
                    Some(at) => *at,
                    None => {
                        let at = line_groups.len() as u32;
                        line_at.insert(key.clone(), at);
                        line_groups.push(key);
                        at
                    }
                };
                let sign = index
                    .get(part.account)
                    .map_or(1, |row| row.account.kind.natural_sign());
                items.push(Item {
                    line,
                    column,
                    transaction: place as u32,
                    quantity: i64::try_from(amount).map_err(|_| AmountError::Overflow)?,
                    sign: if sign < 0 { -1 } else { 1 },
                });
            }
        }

        let measure = query.measure;
        let scale = currency.scale;

        // Rows and columns past the most shown are put together, the smallest first.
        let (line_order, lines_together) = arrange(
            &line_groups,
            &items,
            |item| item.line,
            measure,
            MOST_LINES,
            &explored.position,
        );
        let fold_columns = !matches!(columns, Some(Dimension::Period(_)) | None);
        let column_singles: Vec<Vec<Group>> = column_groups
            .iter()
            .map(|group| vec![group.clone()])
            .collect();
        let (column_order, columns_together) = if fold_columns {
            arrange(
                &column_singles,
                &items,
                |item| item.column,
                measure,
                MOST_COLUMNS,
                &explored.position,
            )
        } else {
            ((0..column_groups.len()).map(Slot::Kept).collect(), 0)
        };

        let line_count = line_order.len();
        let column_count = column_order.len().max(1);
        let line_slot = slots(&line_order, line_groups.len());
        let column_slot = slots(&column_order, column_groups.len());
        let mut cells = vec![Cell::default(); line_count * column_count];
        let mut line_totals = vec![Cell::default(); line_count];
        let mut column_totals = vec![Cell::default(); column_count];
        let mut grand = Cell::default();
        for item in &items {
            let line = line_slot[item.line as usize];
            let column = if columns.is_some() {
                column_slot[item.column as usize]
            } else {
                0
            };
            cells[line * column_count + column].add(item);
            line_totals[line].add(item);
            column_totals[column].add(item);
            grand.add(item);
        }

        // Each group in words, with where its entries are.
        let keys = Keys {
            index: &index,
            range,
            descriptions: &descriptions,
            contacts: &contacts,
            columns_step: match columns {
                Some(Dimension::Period(step)) => Some(step),
                _ => None,
            },
        };
        let row_steps: Vec<Option<Step>> = rows
            .iter()
            .map(|dimension| match dimension {
                Dimension::Period(step) => Some(*step),
                _ => None,
            })
            .collect();
        // A row or column with nothing to show for the measure, such as an account money only
        // went into when money out is asked for, is left out; a run of dates keeps every period.
        let shown_columns: Vec<usize> = if columns.is_some() {
            let mut shown = Vec::new();
            for (column, total) in column_totals.iter().enumerate().take(column_order.len()) {
                if !fold_columns || total.text(measure, scale)?.is_some() {
                    shown.push(column);
                }
            }
            shown
        } else {
            Vec::new()
        };
        let mut lines = Vec::with_capacity(line_count);
        for (slot_index, slot) in line_order.iter().enumerate() {
            let total = line_totals[slot_index].text(measure, scale)?;
            if total.is_none() {
                continue;
            }
            let line_keys = match slot {
                Slot::Kept(at) => line_groups[*at]
                    .iter()
                    .zip(&row_steps)
                    .map(|(group, step)| keys.key(group, *step))
                    .collect::<Result<Vec<_>, _>>()?,
                Slot::Rest(count) => rows.iter().map(|_| keys.rest(*count)).collect(),
            };
            let mut figures = Vec::with_capacity(shown_columns.len() + 1);
            for column in &shown_columns {
                figures.push(cells[slot_index * column_count + column].text(measure, scale)?);
            }
            figures.push(total);
            lines.push(ExploreLine {
                keys: line_keys,
                figures,
            });
        }
        let mut heads = Vec::new();
        let mut totals = Vec::new();
        for column in &shown_columns {
            heads.push(match column_order[*column] {
                Slot::Kept(at) => keys.key(&column_groups[at], keys.columns_step)?,
                Slot::Rest(count) => keys.rest(count),
            });
            totals.push(column_totals[*column].text(measure, scale)?);
        }
        totals.push(grand.text(measure, scale)?);

        let mut terms = format!("from:{} to:{}", range.from, range.to);
        if skip_closing && closing_left_out > 0 {
            terms.push_str(" closing:no");
        }
        let accounts = if query.accounts.iter().all(|text| text.trim().is_empty()) {
            Vec::new()
        } else {
            roots
                .iter()
                .map(|id| index.account_ref(*id))
                .collect::<Result<_, _>>()?
        };
        Ok(ExploreView {
            from: range.from.to_string(),
            to: range.to.to_string(),
            today: today.to_string(),
            year_start: year.to_string(),
            rows: rows.iter().map(|dimension| dimension.code()).collect(),
            columns: columns.map(Dimension::code),
            measure,
            accounts,
            currency: CommodityView::from(&currency),
            own,
            currencies: held.iter().map(CommodityView::from).collect(),
            filter: filter_text.to_owned(),
            terms,
            measure_terms: match measure {
                ExploreMeasure::MoneyIn => "money:in".to_owned(),
                ExploreMeasure::MoneyOut => "money:out".to_owned(),
                _ => String::new(),
            },
            register: match roots.as_slice() {
                [root] => Some(RegisterDrill {
                    account: root.to_string(),
                    subaccounts: true,
                    with: Vec::new(),
                }),
                _ => None,
            },
            heads,
            lines,
            totals,
            notes: ExploreNotes {
                entries: u32::try_from(items.len()).unwrap_or(u32::MAX),
                left_out: left_out
                    .into_iter()
                    .map(|(commodity, entries, on)| EntriesLeftOut {
                        commodity: CommodityView::from(&commodity),
                        entries,
                        on: on.map(|date| date.to_string()),
                    })
                    .collect(),
                converted: converted.iter().map(CommodityView::from).collect(),
                closing_left_out,
                ignored,
                rows_together: lines_together,
                columns_together,
            },
        })
    }
}

/// A row or column shown: one group, or the rest put together.
#[derive(Clone, Copy, Debug)]
enum Slot {
    Kept(usize),
    /// How many groups it puts together.
    Rest(u32),
}

/// The groups in the order they are shown, keeping at most `most`: past that, all but the
/// largest `most - 1` are put together last. Also how many were.
fn arrange(
    groups: &[Vec<Group>],
    items: &[Item],
    place: impl Fn(&Item) -> u32,
    measure: ExploreMeasure,
    most: usize,
    position: &HashMap<AccountId, usize>,
) -> (Vec<Slot>, u32) {
    let mut kept: Vec<usize> = (0..groups.len()).collect();
    let mut together = 0;
    if groups.len() > most {
        let mut sizes = vec![Cell::default(); groups.len()];
        for item in items {
            sizes[place(item) as usize].add(item);
        }
        kept.sort_by(|a, b| {
            sizes[*b]
                .measure(measure)
                .abs()
                .cmp(&sizes[*a].measure(measure).abs())
                .then_with(|| compare(&groups[*a], &groups[*b], position))
        });
        kept.truncate(most - 1);
        together = (groups.len() - kept.len()) as u32;
    }
    kept.sort_by(|a, b| compare(&groups[*a], &groups[*b], position));
    let mut order: Vec<Slot> = kept.into_iter().map(Slot::Kept).collect();
    if together > 0 {
        order.push(Slot::Rest(together));
    }
    (order, together)
}

/// For each group by its first place, where it is shown.
fn slots(order: &[Slot], count: usize) -> Vec<usize> {
    let rest = order
        .iter()
        .position(|slot| matches!(slot, Slot::Rest(_)))
        .unwrap_or(0);
    let mut at = vec![rest; count];
    for (shown, slot) in order.iter().enumerate() {
        if let Slot::Kept(group) = slot {
            at[*group] = shown;
        }
    }
    at
}

/// Puts groups into words, with where their entries are.
struct Keys<'a> {
    index: &'a AccountIndex,
    range: DateRange,
    descriptions: &'a HashMap<String, String>,
    /// Each contact's name in lower case, and as written.
    contacts: &'a HashMap<PartyId, (String, String)>,
    columns_step: Option<Step>,
}

impl Keys<'_> {
    fn key(&self, group: &Group, step: Option<Step>) -> Result<ExploreKey, AppError> {
        let plain = |value: ExploreValue, terms: String| ExploreKey {
            value,
            terms,
            with: Vec::new(),
            register: None,
            opens: true,
        };
        Ok(match group {
            Group::Account(account, below) => ExploreKey {
                value: ExploreValue::Account(ExploreAccount {
                    account: self.index.account_ref(*account)?,
                    subaccounts: *below,
                }),
                terms: String::new(),
                with: Vec::new(),
                register: Some(RegisterDrill {
                    account: account.to_string(),
                    subaccounts: *below,
                    with: Vec::new(),
                }),
                opens: true,
            },
            Group::Other(account) => ExploreKey {
                value: ExploreValue::Other(self.index.account_ref(*account)?),
                terms: "split:no".to_owned(),
                with: vec![account.to_string()],
                register: None,
                opens: true,
            },
            Group::Several => plain(ExploreValue::Several, "split:yes".to_owned()),
            Group::NoOther => ExploreKey {
                opens: false,
                ..plain(ExploreValue::NoOther, String::new())
            },
            Group::Description(lower) => {
                let text = self
                    .descriptions
                    .get(lower)
                    .cloned()
                    .unwrap_or_else(|| lower.clone());
                // A description with a quotation mark in it cannot be written as a term.
                let opens = !text.contains('"');
                ExploreKey {
                    opens,
                    ..plain(
                        ExploreValue::Description(ExploreDescription { text: text.clone() }),
                        if opens {
                            format!("description:\"{text}\"")
                        } else {
                            String::new()
                        },
                    )
                }
            }
            Group::Period(first) => {
                let step = step.or(self.columns_step).unwrap_or(Step::Month);
                let last = first
                    .checked_add(step.months().months())
                    .and_then(|next| next.checked_sub(1.day()))
                    .unwrap_or(Date::MAX);
                let from = (*first).max(self.range.from);
                let to = last.min(self.range.to);
                plain(
                    ExploreValue::Period(ExplorePeriod {
                        from: from.to_string(),
                        to: to.to_string(),
                    }),
                    format!("from:{from} to:{to}"),
                )
            }
            Group::State(state) => plain(
                ExploreValue::State(ExploreState {
                    state: (*state).into(),
                }),
                format!(
                    "state:{}",
                    match state {
                        ReconcileState::Unreconciled => "unreconciled",
                        ReconcileState::Cleared => "cleared",
                        ReconcileState::Reconciled => "reconciled",
                    }
                ),
            ),
            Group::Document(linked) => plain(
                ExploreValue::Document(ExploreDocument { linked: *linked }),
                format!("document:{}", if *linked { "yes" } else { "no" }),
            ),
            Group::Contact(Some((_, party))) => {
                let name = self
                    .contacts
                    .get(party)
                    .map(|(_, name)| name.clone())
                    .unwrap_or_else(|| party.to_string());
                // The register keeps a contact's transactions by the words of their name, which
                // a name with a quotation mark in it cannot be written as. Nor can they be told
                // apart from another contact's whose name holds all of them.
                let lower = name.to_lowercase();
                let opens = !name.contains('"')
                    && !self
                        .contacts
                        .iter()
                        .any(|(other, (theirs, _))| other != party && theirs.contains(&lower));
                ExploreKey {
                    opens,
                    ..plain(
                        ExploreValue::Contact(ContactLink {
                            id: party.to_string(),
                            name: name.clone(),
                        }),
                        if opens {
                            format!("contact:\"{name}\"")
                        } else {
                            String::new()
                        },
                    )
                }
            }
            // The register has no term for transactions with no one.
            Group::Contact(None) => ExploreKey {
                opens: false,
                ..plain(ExploreValue::NoContact, String::new())
            },
        })
    }

    fn rest(&self, count: u32) -> ExploreKey {
        ExploreKey {
            value: ExploreValue::Rest(Counted { count }),
            terms: String::new(),
            with: Vec::new(),
            register: None,
            opens: false,
        }
    }
}
