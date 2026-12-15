//! GnuCash's tax tables as tax codes.
//!
//! A GnuCash tax table lists what is added to a line of an invoice or a bill: percentages or
//! fixed amounts, each kept in an account. Here a table is a code, and its lines are the rates
//! the code adds up. Tables that charge the same percentage to the same account share a rate.
//!
//! GnuCash's tables have no dates, so changing a percentage loses the one before it. But posting
//! a document freezes a hidden copy of each table it used. Where a copy says another percentage
//! than its table does now, the documents that used it say when that was charged, and the rate
//! is dated by them.
//!
//! A fixed amount is none of Books' rates, and neither is a percentage below nought, as some
//! countries' income tax held back is. Each becomes a rate with no value, for the documents that
//! charged it.

use std::collections::{BTreeMap, HashMap, HashSet};

use books_domain::{AccountId, Date, Rate, TaxCodeId, TaxCodePartId, TaxRateId, TaxRateValueId};
use jiff::ToSpan;

use super::figures::Fraction;
use super::{Became, PlannedTaxCode, PlannedTaxRate, first_of};
use crate::gnucash::{GcBusiness, GcTaxLine, GcTaxTable, GnuCashBook};
use crate::plan::Planner;

/// The longest a code made from a name may be, unless it needs a figure to tell it apart.
const LONGEST_CODE: usize = 24;

/// What the book's tax tables become.
pub(super) struct Taxes {
    pub(super) rates: Vec<PlannedTaxRate>,
    pub(super) codes: Vec<PlannedTaxCode>,
}

impl Taxes {
    /// What each of a code's rates is on a day; nought for one with no value then.
    pub(super) fn rates_on(&self, code: TaxCodeId, date: Date) -> Vec<Rate> {
        self.codes
            .iter()
            .filter(|one| one.id == code)
            .flat_map(|one| &one.parts)
            .map(|(_, part)| {
                self.rates
                    .iter()
                    .find(|rate| rate.id == *part)
                    .and_then(|rate| rate.values.iter().rev().find(|(_, from, _)| *from <= date))
                    .map_or(Rate::ZERO, |(_, _, rate)| *rate)
            })
            .collect()
    }
}

/// What one of GnuCash's tables became, or one of the copies posting froze.
pub(super) struct TableBecame {
    pub(super) code: TaxCodeId,
    /// The rate each of its lines became, in the table's order.
    pub(super) rates: Vec<TaxRateId>,
}

/// A rate while the tables it comes from are gone through.
struct RateDraft<'a> {
    id: TaxRateId,
    line: &'a GcTaxLine,
    figure: Fraction,
    /// Two lines of one table can charge the same to the same account: each is a rate.
    nth: usize,
    active: bool,
    /// What documents were charged at it, by the day they were posted.
    charged: BTreeMap<Date, Vec<Rate>>,
}

struct CodeDraft<'a> {
    id: TaxCodeId,
    table: &'a GcTaxTable,
    /// Its lines' rates, by their places among the drafts.
    rates: Vec<usize>,
    active: bool,
}

impl Planner<'_> {
    /// Every tax table still in use as a code, and the copies documents froze as the codes they
    /// were copied from. `first_day` is when the rates start.
    pub(super) fn plan_taxes(
        &mut self,
        book: &GnuCashBook,
        first_day: Date,
        became: &mut Became,
    ) -> Taxes {
        let source = &book.business;
        let by_guid: HashMap<&str, &GcTaxTable> = source
            .tax_tables
            .iter()
            .map(|table| (table.guid.as_str(), table))
            .collect();
        let charged = charged_on(source);
        let used = used_tables(source);
        let mut rates: Vec<RateDraft<'_>> = Vec::new();
        let mut codes: Vec<CodeDraft<'_>> = Vec::new();

        for table in source.tax_tables.iter().filter(|table| !table.hidden) {
            let places = self.rates_of(table, true, &mut rates);
            charge(&mut rates, &places, table, &charged);
            let code = TaxCodeId::from_uuid(self.ids.for_guid(&table.guid));
            became
                .tables
                .insert(table.guid.clone(), became_of(code, &places, &rates));
            codes.push(CodeDraft {
                id: code,
                table,
                rates: places,
                active: true,
            });
        }
        for copy in source
            .tax_tables
            .iter()
            .filter(|table| table.hidden && used.contains(table.guid.as_str()))
        {
            // Books for posting, copies of copies included, go back to the table they came from.
            let mut root = copy;
            for _ in 0..8 {
                match root
                    .parent
                    .as_deref()
                    .and_then(|parent| by_guid.get(parent))
                {
                    Some(parent) if root.hidden => root = parent,
                    _ => break,
                }
            }
            let known = codes
                .iter()
                .position(|code| code.table.guid == root.guid && !root.hidden)
                .or_else(|| {
                    // The table it came from is gone: one code for all the copies that say the
                    // same.
                    codes.iter().position(|code| {
                        !code.active
                            && code.table.name == copy.name
                            && says_the_same(code.table, copy)
                    })
                });
            let (code, places) = match known {
                Some(known) => {
                    let table = codes[known].table;
                    if !says_the_same(table, copy) {
                        self.notes
                            .add("import.tax_tables_changed", &changed(table, copy));
                    }
                    let places = self.matched(copy, table, &codes[known].rates, &mut rates);
                    (codes[known].id, places)
                }
                None => {
                    let places = self.rates_of(copy, false, &mut rates);
                    let code = TaxCodeId::from_uuid(self.ids.for_guid(&copy.guid));
                    codes.push(CodeDraft {
                        id: code,
                        table: copy,
                        rates: places.clone(),
                        active: false,
                    });
                    (code, places)
                }
            };
            charge(&mut rates, &places, copy, &charged);
            became
                .tables
                .insert(copy.guid.clone(), became_of(code, &places, &rates));
        }
        self.finish_taxes(&rates, &codes, first_day)
    }

    /// The rates a table's lines charge, each found among those there are or made.
    fn rates_of<'a>(
        &mut self,
        table: &'a GcTaxTable,
        active: bool,
        rates: &mut Vec<RateDraft<'a>>,
    ) -> Vec<usize> {
        let mut places: Vec<usize> = Vec::with_capacity(table.lines.len());
        for (at, line) in table.lines.iter().enumerate() {
            let nth = table.lines[..at]
                .iter()
                .filter(|earlier| same_line(earlier, line))
                .count();
            places.push(self.rate_for(line, nth, active, rates));
        }
        places
    }

    fn rate_for<'a>(
        &mut self,
        line: &'a GcTaxLine,
        nth: usize,
        active: bool,
        rates: &mut Vec<RateDraft<'a>>,
    ) -> usize {
        if let Some(place) = rates
            .iter()
            .position(|rate| rate.nth == nth && same_line(rate.line, line))
        {
            rates[place].active |= active;
            return place;
        }
        rates.push(RateDraft {
            id: TaxRateId::from_uuid(self.ids.fresh()),
            line,
            figure: Fraction::of(line.amount),
            nth,
            active,
            charged: BTreeMap::new(),
        });
        rates.len() - 1
    }

    /// The rate each of a copy's lines is: the one of the table's own lines it was copied from,
    /// which may charge another percentage by now, or else one kept only for the copy.
    fn matched<'a>(
        &mut self,
        copy: &'a GcTaxTable,
        table: &GcTaxTable,
        table_rates: &[usize],
        rates: &mut Vec<RateDraft<'a>>,
    ) -> Vec<usize> {
        let mut found: Vec<Option<usize>> = vec![None; copy.lines.len()];
        let mut free: Vec<bool> = vec![true; table.lines.len()];
        // Those that have not changed first, so that the rest can only be the ones that have.
        for changed in [false, true] {
            for (line, found) in copy.lines.iter().zip(&mut found) {
                if found.is_some() {
                    continue;
                }
                let place = (0..table.lines.len()).find(|&at| {
                    let here = &table.lines[at];
                    free[at]
                        && (same_line(here, line)
                            || (changed
                                && here.account == line.account
                                && is_rate(here)
                                && is_rate(line)))
                });
                if let Some(place) = place {
                    free[place] = false;
                    *found = Some(table_rates[place]);
                }
            }
        }
        let alone = self.rates_left(copy, &found, rates);
        found
            .into_iter()
            .zip(alone)
            .map(|(found, alone)| found.unwrap_or(alone))
            .collect()
    }

    /// A rate for each line of a copy that its table no longer has.
    fn rates_left<'a>(
        &mut self,
        copy: &'a GcTaxTable,
        found: &[Option<usize>],
        rates: &mut Vec<RateDraft<'a>>,
    ) -> Vec<usize> {
        copy.lines
            .iter()
            .enumerate()
            .map(|(at, line)| match found[at] {
                Some(place) => place,
                None => {
                    let nth = copy.lines[..at]
                        .iter()
                        .filter(|earlier| same_line(earlier, line))
                        .count();
                    self.rate_for(line, nth, false, rates)
                }
            })
            .collect()
    }

    /// The rates and codes with the names and short codes they go by, and the rates dated.
    fn finish_taxes(
        &mut self,
        rates: &[RateDraft<'_>],
        codes: &[CodeDraft<'_>],
        first_day: Date,
    ) -> Taxes {
        let accounts: Vec<Option<AccountId>> = rates
            .iter()
            .map(|rate| {
                self.account_ids
                    .get(&rate.line.account)
                    .map(|(account, _)| *account)
            })
            .collect();
        let names = self.names_of(&accounts);
        let mut taken = HashSet::new();
        let mut planned = Vec::with_capacity(rates.len());
        for ((rate, account), name) in rates.iter().zip(&accounts).zip(names) {
            let shared = rates
                .iter()
                .filter(|other| other.line.account == rate.line.account)
                .count()
                > 1;
            let mut code = code_from(&name);
            let figure = if rate.line.percent {
                rate.figure.to_text()
            } else {
                rate.figure.to_money()
            };
            if shared || !is_rate(rate.line) {
                code = format!("{code}-{}", figure.replace('-', ""));
            }
            if !is_rate(rate.line) && rate.active {
                let sign = if rate.line.percent { "%" } else { "" };
                self.notes.add(
                    "import.tax_fixed_amounts",
                    &format!("{name} {figure}{sign}"),
                );
            }
            planned.push(PlannedTaxRate {
                id: rate.id,
                code: unique(code, &mut taken),
                name,
                account: *account,
                values: dated(rate, first_day)
                    .into_iter()
                    .map(|(from, value)| (TaxRateValueId::from_uuid(self.ids.fresh()), from, value))
                    .collect(),
                active: rate.active,
            });
        }
        let mut taken = HashSet::new();
        let codes = codes
            .iter()
            .map(|code| {
                let name = first_of(&[&code.table.name]).unwrap_or_else(|| "Tax".to_owned());
                PlannedTaxCode {
                    id: code.id,
                    code: unique(code_from(&name), &mut taken),
                    name,
                    parts: code
                        .rates
                        .iter()
                        .map(|place| (TaxCodePartId::from_uuid(self.ids.fresh()), rates[*place].id))
                        .collect(),
                    active: code.active,
                }
            })
            .collect();
        Taxes {
            rates: planned,
            codes,
        }
    }

    /// What to call each rate: its account's name, after that of the account it is under where
    /// two accounts have the same.
    fn names_of(&self, accounts: &[Option<AccountId>]) -> Vec<String> {
        let account_of = |id: AccountId| {
            self.drafts
                .iter()
                .map(|draft| &draft.account)
                .find(|account| account.id == id)
        };
        let found: Vec<_> = accounts.iter().map(|id| id.and_then(account_of)).collect();
        found
            .iter()
            .map(|account| {
                let Some(account) = account else {
                    return "Tax".to_owned();
                };
                let shared = found.iter().flatten().any(|other| {
                    other.id != account.id
                        && other.name.to_lowercase() == account.name.to_lowercase()
                });
                match account.parent.and_then(account_of).filter(|_| shared) {
                    Some(parent) => format!("{}, {}", parent.name, account.name),
                    None => account.name.clone(),
                }
            })
            .collect()
    }
}

fn became_of(code: TaxCodeId, places: &[usize], rates: &[RateDraft<'_>]) -> TableBecame {
    TableBecame {
        code,
        rates: places.iter().map(|place| rates[*place].id).collect(),
    }
}

/// Keeps what documents posted with `table` were charged, at the rates its lines became.
fn charge(
    rates: &mut [RateDraft<'_>],
    places: &[usize],
    table: &GcTaxTable,
    charged: &HashMap<&str, Vec<Date>>,
) {
    let Some(days) = charged.get(table.guid.as_str()) else {
        return;
    };
    for (line, place) in table.lines.iter().zip(places) {
        let Some(rate) = rate_in(line) else {
            continue;
        };
        for day in days {
            let on = rates[*place].charged.entry(*day).or_default();
            if !on.contains(&rate) {
                on.push(rate);
            }
        }
    }
}

/// What a rate was from each date on. It is what its table says now from the beginning, unless
/// documents were charged something else: then each figure starts with the first document it
/// was charged on, and today's the day after the last that was charged another.
fn dated(rate: &RateDraft<'_>, first_day: Date) -> Vec<(Date, Rate)> {
    let Some(now) = rate_in(rate.line) else {
        return Vec::new();
    };
    let always = vec![(first_day, now)];
    let mut runs: Vec<(Date, Rate)> = Vec::new();
    let mut last = first_day;
    for (day, charged) in &rate.charged {
        let [figure] = charged.as_slice() else {
            // Two at once are two things kept in one account, which no date tells apart.
            return always;
        };
        if runs.last().is_none_or(|(_, before)| before != figure) {
            runs.push((*day, *figure));
        }
        last = *day;
    }
    match runs.first_mut() {
        None => return always,
        Some(first) => first.0 = first.0.min(first_day),
    }
    if runs.last().is_some_and(|(_, figure)| *figure != now) {
        runs.push((last.saturating_add(1.day()), now));
    }
    runs
}

/// The days documents that used each table were posted.
fn charged_on(source: &GcBusiness) -> HashMap<&str, Vec<Date>> {
    let posted: HashMap<&str, Date> = source
        .invoices
        .iter()
        .filter_map(|invoice| Some((invoice.guid.as_str(), invoice.posted?)))
        .collect();
    let mut days: HashMap<&str, Vec<Date>> = HashMap::new();
    for entry in &source.entries {
        for (document, side) in [
            (&entry.invoice, &entry.sale),
            (&entry.bill, &entry.purchase),
        ] {
            if side.taxable
                && let Some(table) = side.tax_table.as_deref()
                && let Some(day) = document.as_deref().and_then(|guid| posted.get(guid))
            {
                days.entry(table).or_default().push(*day);
            }
        }
    }
    days
}

/// The tables anything names: an entry on either of its documents, or a contact.
fn used_tables(source: &GcBusiness) -> HashSet<&str> {
    source
        .entries
        .iter()
        .flat_map(|entry| {
            [
                (&entry.invoice, &entry.sale),
                (&entry.bill, &entry.purchase),
            ]
        })
        .filter(|(document, _)| document.is_some())
        .map(|(_, side)| &side.tax_table)
        .chain(source.customers.iter().map(|customer| &customer.tax_table))
        .chain(source.vendors.iter().map(|vendor| &vendor.tax_table))
        .filter_map(|table| table.as_deref())
        .collect()
}

/// A line's percentage as a rate, or `None` for a fixed amount or a percentage below nought.
pub(super) fn rate_in(line: &GcTaxLine) -> Option<Rate> {
    if !line.percent {
        return None;
    }
    Fraction::of(line.amount).hundredth()?.to_rate()
}

fn is_rate(line: &GcTaxLine) -> bool {
    rate_in(line).is_some()
}

/// Whether two lines charge the same to the same account.
fn same_line(a: &GcTaxLine, b: &GcTaxLine) -> bool {
    a.account == b.account
        && a.percent == b.percent
        && Fraction::of(a.amount) == Fraction::of(b.amount)
}

fn says_the_same(a: &GcTaxTable, b: &GcTaxTable) -> bool {
    a.lines.len() == b.lines.len() && a.lines.iter().zip(&b.lines).all(|(a, b)| same_line(a, b))
}

/// A table that has changed since a copy of it was posted with, such as
/// `Sales tax (8.5%, now 8.75%)`.
fn changed(table: &GcTaxTable, copy: &GcTaxTable) -> String {
    let adds_up = |table: &GcTaxTable| {
        let sum = |percent: bool| {
            table
                .lines
                .iter()
                .filter(|line| line.percent == percent)
                .try_fold(Fraction::ZERO, |sum, line| {
                    sum.plus(Fraction::of(line.amount))
                })
                .unwrap_or(Fraction::ZERO)
        };
        match (sum(true), sum(false)) {
            (percent, fixed) if fixed.is_zero() => format!("{}%", percent.to_text()),
            (percent, fixed) if percent.is_zero() => fixed.to_money(),
            (percent, fixed) => format!("{}% and {}", percent.to_text(), fixed.to_money()),
        }
    };
    let name = table.name.trim();
    let (then, now) = (adds_up(copy), adds_up(table));
    if then == now {
        format!("{name} (its lines changed)")
    } else {
        format!("{name} ({then}, now {now})")
    }
}

/// A short code from a name: `Sales tax, state` is `SALES-TAX-STATE`. A long name gives its
/// first words.
fn code_from(name: &str) -> String {
    let mut code = String::new();
    for word in name
        .split(|letter: char| !letter.is_alphanumeric() && letter != '.')
        .map(|word| word.trim_matches('.').to_uppercase())
        .filter(|word| !word.is_empty())
    {
        if code.is_empty() {
            code = word.chars().take(LONGEST_CODE).collect();
        } else if code.chars().count() + 1 + word.chars().count() <= LONGEST_CODE {
            code = format!("{code}-{word}");
        } else {
            break;
        }
    }
    if code.is_empty() {
        "TAX".to_owned()
    } else {
        code
    }
}

/// The code, with a number after it where another already has it.
fn unique(code: String, taken: &mut HashSet<String>) -> String {
    let mut candidate = code.clone();
    let mut counter = 2;
    while !taken.insert(candidate.to_lowercase()) {
        candidate = format!("{code}-{counter}");
        counter += 1;
    }
    candidate
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gnucash::Rational;

    fn line(amount: &str) -> GcTaxLine {
        GcTaxLine {
            account: "vat".to_owned(),
            amount: Rational::from_figure(amount).unwrap(),
            percent: true,
        }
    }

    fn rate(text: &str) -> Rate {
        Rate::parse_percent(text).unwrap()
    }

    fn day(text: &str) -> Date {
        text.parse().unwrap()
    }

    /// What a rate charged at 19% now was, from the days documents were charged each figure.
    fn dates(charged: &[(&str, &str)]) -> Vec<(String, String)> {
        let now = line("19");
        let mut draft = RateDraft {
            id: TaxRateId::from_uuid(uuid::Uuid::nil()),
            figure: Fraction::of(now.amount),
            line: &now,
            nth: 0,
            active: true,
            charged: BTreeMap::new(),
        };
        for (on, figure) in charged {
            draft.charged.entry(day(on)).or_default().push(rate(figure));
        }
        dated(&draft, day("2019-01-01"))
            .into_iter()
            .map(|(from, rate)| (from.to_string(), rate.to_percent(4)))
            .collect()
    }

    fn owned(expected: &[(&str, &str)]) -> Vec<(String, String)> {
        expected
            .iter()
            .map(|(from, rate)| ((*from).to_owned(), (*rate).to_owned()))
            .collect()
    }

    #[test]
    fn a_rate_is_dated_by_the_documents_it_was_charged_on() {
        assert_eq!(dates(&[]), owned(&[("2019-01-01", "19")]));
        assert_eq!(
            dates(&[("2020-02-03", "19"), ("2021-05-01", "19")]),
            owned(&[("2019-01-01", "19")])
        );
        // Germany charged 16% for the second half of 2020, and 19% again after it.
        assert_eq!(
            dates(&[
                ("2020-06-12", "19"),
                ("2020-07-04", "16"),
                ("2020-12-30", "16"),
                ("2021-01-15", "19"),
            ]),
            owned(&[
                ("2019-01-01", "19"),
                ("2020-07-04", "16"),
                ("2021-01-15", "19"),
            ])
        );
        // Nothing has been charged at today's yet, so it starts after the last at another.
        assert_eq!(
            dates(&[("2020-07-04", "16"), ("2020-12-31", "16")]),
            owned(&[("2019-01-01", "16"), ("2021-01-01", "19")])
        );
        // Two on one day are two things kept in one account.
        assert_eq!(
            dates(&[
                ("2020-07-04", "16"),
                ("2020-07-04", "19"),
                ("2020-08-01", "16"),
            ]),
            owned(&[("2019-01-01", "19")])
        );
    }

    #[test]
    fn a_name_gives_a_short_code() {
        let cases = [
            ("Sales tax", "SALES-TAX"),
            ("Sales tax, state", "SALES-TAX-STATE"),
            ("MwSt. 19 %", "MWST-19"),
            ("GST/HST (13.5%)", "GST-HST-13.5"),
            ("  ", "TAX"),
            (
                "California state, county and district sales tax",
                "CALIFORNIA-STATE-COUNTY",
            ),
            ("Umsatzsteuervoranmeldungskonto", "UMSATZSTEUERVORANMELDUNG"),
        ];
        for (name, code) in cases {
            assert_eq!(code_from(name), code, "{name}");
        }
        let mut taken = HashSet::new();
        assert_eq!(unique("VAT".to_owned(), &mut taken), "VAT");
        assert_eq!(unique("vat".to_owned(), &mut taken), "vat-2");
        assert_eq!(unique("VAT".to_owned(), &mut taken), "VAT-3");
    }
}
