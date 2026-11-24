//! A statement worked out: its dates and columns, every account's figures, laid out section
//! by section as the account tree, with the lines, totals and headline figures its
//! definition names, and where the rows behind each figure are.

use std::collections::{HashMap, HashSet};

use books_domain::{
    AccountId, AccountKind, Amount, AmountError, Commodity, Compare, Date, DateRange, Preset, Step,
    YearStart, period,
};
use jiff::ToSpan;

use super::definitions::{
    Closing, Definition, Layout, Measure, Place, Role, Scope, Selection, Sign, Special,
};
use super::figures::{Figures, Rules, ignored_terms};
use super::tree::tree;
use crate::accounts::AccountIndex;
use crate::actions::parse_date;
use crate::api::{
    AccountRef, BudgetSummary, ColumnKind, CommodityView, DatePreset, Drill, LeftOut,
    RegisterDrill, ReportBy, ReportColumn, ReportCompare, ReportDrill, ReportLayout, ReportMeasure,
    ReportNotes, ReportQuery, ReportRow, ReportRowKind, ReportTile, ReportView, ScheduleDay,
    TaxAccounts, TaxLineView,
};
use crate::app::App;
use crate::error::AppError;

/// What a statement is being worked out with.
struct Setting<'a> {
    definition: &'a Definition,
    index: AccountIndex,
    /// The report's currency: the book's.
    base: Commodity,
    today: Date,
    year: YearStart,
    filter: String,
    depth: Option<u32>,
    zero: bool,
}

/// The display columns and the dates behind each.
struct Columns {
    shown: Vec<ReportColumn>,
    /// The dates whose figures are read: the periods, then the one compared with.
    read: Vec<DateRange>,
    periods: usize,
    total: bool,
    compare: bool,
}

impl Columns {
    /// An account's figures over the dates read, as the columns show them.
    fn expand(&self, read: &[i128]) -> Vec<i128> {
        let mut shown = read[..self.periods].to_vec();
        if self.total {
            shown.push(read[..self.periods].iter().sum());
        }
        if self.compare {
            shown.push(read[self.periods]);
            shown.push(read[0] - read[self.periods]);
        }
        shown
    }
}

fn terms(measure: Measure, range: DateRange) -> String {
    match measure {
        Measure::Balance => format!("to:{}", range.to),
        Measure::Flow => format!("from:{} to:{}", range.from, range.to),
    }
}

fn column(kind: ColumnKind, range: DateRange, terms: String) -> ReportColumn {
    ReportColumn {
        kind,
        from: range.from.to_string(),
        to: range.to.to_string(),
        terms,
        period: None,
    }
}

pub(super) fn preset_of(preset: DatePreset) -> Preset {
    match preset {
        DatePreset::Today => Preset::Today,
        DatePreset::ThisMonth => Preset::ThisMonth,
        DatePreset::LastMonth => Preset::LastMonth,
        DatePreset::ThisQuarter => Preset::ThisQuarter,
        DatePreset::LastQuarter => Preset::LastQuarter,
        DatePreset::ThisYear => Preset::ThisYear,
        DatePreset::LastYear => Preset::LastYear,
        DatePreset::YearToDate => Preset::YearToDate,
        DatePreset::Last12Months => Preset::Last12Months,
    }
}

/// The dates a query asks for.
fn range_of(
    query: &ReportQuery,
    measure: Measure,
    year: YearStart,
    today: Date,
) -> Result<DateRange, AppError> {
    let read = |text: &Option<String>| -> Result<Option<Date>, AppError> {
        match text.as_deref().map(str::trim) {
            Some(text) if !text.is_empty() => parse_date(text).map(Some),
            _ => Ok(None),
        }
    };
    let (from, to) = (read(&query.from)?, read(&query.to)?);
    let range = match (from, to) {
        (Some(from), Some(to)) => DateRange::new(from, to)?,
        (None, Some(to)) => DateRange {
            from: year.year_of(to).from.min(to),
            to,
        },
        (Some(from), None) => DateRange::new(from, today.max(from))?,
        (None, None) => {
            let preset = query.preset.map(preset_of).unwrap_or(match measure {
                Measure::Balance => Preset::Today,
                Measure::Flow => Preset::ThisYear,
            });
            preset.range(year, today)
        }
    };
    Ok(range)
}

/// The accounts chosen, or found, for each role a statement names.
struct Roles {
    /// Each role's accounts as chosen or found, in the chart's order.
    tops: HashMap<Role, Vec<AccountId>>,
    /// Each role's accounts with every account below them.
    members: HashMap<Role, HashSet<AccountId>>,
    /// Whether none was chosen, so that all were found from the book.
    found: bool,
}

impl Roles {
    fn members(&self, role: Role) -> Option<&HashSet<AccountId>> {
        self.members.get(&role)
    }
}

/// Whether an account's name says it keeps sales tax, VAT or GST.
fn names_sales_tax(name: &str) -> bool {
    const WORDS: &[&str] = &[
        "vat", "gst", "hst", "pst", "qst", "tva", "iva", "mwst", "ust", "btw", "moms",
    ];
    let lower = name.to_lowercase();
    lower.contains("sales tax")
        || lower
            .split(|c: char| !c.is_alphanumeric())
            .any(|word| WORDS.contains(&word))
}

/// Whether a section's selection takes an account.
fn selects(
    selection: &Selection,
    index: &AccountIndex,
    id: AccountId,
    roles: Option<&Roles>,
) -> bool {
    let Some(row) = index.get(id) else {
        return false;
    };
    let account = &row.account;
    let kind = selection.kinds.is_empty()
        || selection
            .kinds
            .iter()
            .any(|kind| AccountKind::from(*kind) == account.kind);
    let code = selection.codes.is_empty()
        || account.code.as_deref().is_some_and(|code| {
            selection
                .codes
                .iter()
                .any(|range| range.from.as_str() <= code && code <= range.to.as_str())
        });
    let path = index.path_of(id).unwrap_or_default();
    let place = selection.paths.is_empty()
        || selection.paths.iter().any(|wanted| {
            path.eq_ignore_ascii_case(wanted)
                || path
                    .to_lowercase()
                    .starts_with(&format!("{}:", wanted.to_lowercase()))
        });
    let role = selection.role.is_none_or(|role| {
        roles
            .and_then(|roles| roles.members(role))
            .is_some_and(|members| members.contains(&id))
    });
    kind && code && place && role
}

fn amount_text(raw: i128, scale: books_domain::Scale) -> Result<String, AppError> {
    i64::try_from(raw)
        .map(|minor| Amount::from_minor(minor).to_decimal(scale))
        .map_err(|_| AmountError::Overflow.into())
}

impl App {
    /// A statement worked out over the dates the query asks for.
    pub fn statement_view(&self, query: &ReportQuery) -> Result<ReportView, AppError> {
        let definition = super::definitions::definition(query.report.trim()).ok_or_else(|| {
            AppError::ReportNotFound {
                report: query.report.clone(),
            }
        })?;
        let book = self.book()?;
        let index = AccountIndex::load(self.store.read())?;
        let base = index.commodity(book.base_currency)?.clone();
        let today = self.today(&ScheduleDay {
            today: query.today.clone(),
        })?;
        let setting = Setting {
            definition,
            index,
            base,
            today,
            year: book.year_start,
            filter: query.filter.trim().to_owned(),
            depth: query.depth.filter(|depth| *depth > 0),
            zero: query.zero,
        };
        match definition.layout {
            Layout::Budget => self.budget_statement(&setting, query),
            Layout::DebitCredit => self.debit_credit_statement(&setting, query),
            Layout::Tree => self.tree_statement(&setting, query),
            Layout::Lines => self.lines_statement(&setting, query),
        }
    }

    fn tree_statement(
        &self,
        setting: &Setting<'_>,
        query: &ReportQuery,
    ) -> Result<ReportView, AppError> {
        let definition = setting.definition;
        let measure = definition.measure;
        let range = range_of(query, measure, setting.year, setting.today)?;
        let periods = match query.by {
            ReportBy::One => vec![range],
            ReportBy::Month => period::periods(setting.year, Step::Month, range)?,
            ReportBy::Quarter => period::periods(setting.year, Step::Quarter, range)?,
            ReportBy::Year => period::periods(setting.year, Step::Year, range)?,
        };
        // A balance in one column is on one date.
        let periods = if measure == Measure::Balance && periods.len() == 1 {
            vec![DateRange {
                from: range.to,
                to: range.to,
            }]
        } else {
            periods
        };
        let compared = if periods.len() == 1 {
            match query.compare {
                ReportCompare::Nothing => None,
                ReportCompare::Previous => Some(Compare::Previous.range(setting.year, periods[0])),
                ReportCompare::Year => Some(Compare::YearBefore.range(setting.year, periods[0])),
            }
        } else {
            None
        };
        // Where closing entries fall in the dates and the statement leaves them out, the rows
        // behind its figures leave them out too.
        let span = periods
            .iter()
            .chain(&compared)
            .fold(range, |span, range| DateRange {
                from: span.from.min(range.from),
                to: span.to.max(range.to),
            });
        let closing_left_out = definition.closing == Closing::Exclude
            && self.store.read().closing_between(span.from, span.to)?;
        let roles = if definition
            .sections
            .iter()
            .any(|section| section.accounts.role.is_some() || section.through.is_some())
        {
            Some(self.roles(setting, query, span)?)
        } else {
            None
        };
        let terms = |measure: Measure, range: DateRange| {
            let terms = terms(measure, range);
            if closing_left_out {
                format!("{terms} closing:no")
            } else {
                terms
            }
        };
        let mut shown: Vec<ReportColumn> = periods
            .iter()
            .map(|period| column(ColumnKind::Period, *period, terms(measure, *period)))
            .collect();
        let total = measure == Measure::Flow && periods.len() > 1;
        if total {
            let all = DateRange {
                from: periods[0].from,
                to: periods[periods.len() - 1].to,
            };
            shown.push(column(ColumnKind::Total, all, terms(measure, all)));
        }
        if let Some(compared) = compared {
            shown.push(column(
                ColumnKind::Compare,
                compared,
                terms(measure, compared),
            ));
            shown.push(column(ColumnKind::Change, periods[0], String::new()));
        }
        let columns = Columns {
            shown,
            read: periods.iter().copied().chain(compared).collect(),
            periods: periods.len(),
            total,
            compare: compared.is_some(),
        };

        // The cash accounts, for a statement of what moves through them.
        let cash: Option<HashSet<AccountId>> = match definition.scope {
            Scope::All => None,
            Scope::Cash => Some(self.cash_accounts(setting, &query.cash, span)?),
        };
        let rules = Rules {
            skip_closing: definition.closing == Closing::Exclude,
            filter: &setting.filter,
            through: cash.as_ref(),
        };
        let read: Figures = match measure {
            Measure::Flow => self.flows(&setting.index, &columns.read, &rules)?,
            Measure::Balance => {
                let ends: Vec<Date> = columns.read.iter().map(|range| range.to).collect();
                self.balances(&setting.index, &ends, &setting.filter)?
            }
        };
        let own: HashMap<AccountId, Vec<i128>> = read
            .iter()
            .map(|(account, figures)| (*account, columns.expand(figures)))
            .collect();
        // For each role a section counts through: every account's figures in the transactions
        // that also touch the role's accounts.
        let mut through_own: HashMap<Role, HashMap<AccountId, Vec<i128>>> = HashMap::new();
        if let Some(roles) = &roles {
            for role in definition
                .sections
                .iter()
                .filter_map(|section| section.through)
            {
                if through_own.contains_key(&role) {
                    continue;
                }
                let empty = HashSet::new();
                let rules = Rules {
                    skip_closing: definition.closing == Closing::Exclude,
                    filter: &setting.filter,
                    through: Some(roles.members(role).unwrap_or(&empty)),
                };
                let figures = self.flows(&setting.index, &columns.read, &rules)?;
                through_own.insert(
                    role,
                    figures
                        .iter()
                        .map(|(account, figures)| (*account, columns.expand(figures)))
                        .collect(),
                );
            }
        }
        let width = columns.shown.len();

        // Lines worked out rather than read from an account, as the ledger keeps them.
        let mut specials: HashMap<Special, Option<Vec<i128>>> = HashMap::new();
        let in_base = |id: &AccountId| {
            setting
                .index
                .get(*id)
                .is_some_and(|row| row.account.commodity == setting.base.id)
        };
        let earnings: Vec<i128> = {
            let mut sum = vec![0; width];
            for (account, figures) in &own {
                let category = setting.index.is_category(*account);
                if category && in_base(account) {
                    for (total, part) in sum.iter_mut().zip(figures) {
                        *total += part;
                    }
                }
            }
            sum
        };
        specials.insert(Special::Earnings, Some(earnings));
        let cash_lines_left_out = cash.is_some() && !setting.filter.is_empty();
        if let Some(cash) = &cash {
            if cash_lines_left_out {
                specials.insert(Special::OpeningCash, None);
                specials.insert(Special::ClosingCash, None);
            } else {
                let opening_ends: Vec<Date> = columns
                    .read
                    .iter()
                    .map(|range| range.from.checked_sub(1.day()).unwrap_or(range.from))
                    .collect();
                let closing_ends: Vec<Date> = columns.read.iter().map(|range| range.to).collect();
                let sum_cash = |figures: &Figures| -> Vec<i128> {
                    let mut sum = vec![0; columns.read.len()];
                    for account in cash {
                        if !in_base(account) {
                            continue;
                        }
                        if let Some(figures) = figures.get(account) {
                            for (total, part) in sum.iter_mut().zip(figures) {
                                *total += part;
                            }
                        }
                    }
                    sum
                };
                let opening = sum_cash(&self.balances(&setting.index, &opening_ends, "")?);
                let closing = sum_cash(&self.balances(&setting.index, &closing_ends, "")?);
                // Across all the periods, cash opens where the first opens and closes where
                // the last closes.
                let spread = |read: &[i128], first: bool| -> Vec<i128> {
                    let mut shown = read[..columns.periods].to_vec();
                    if columns.total {
                        shown.push(if first {
                            read[0]
                        } else {
                            read[columns.periods - 1]
                        });
                    }
                    if columns.compare {
                        shown.push(read[columns.periods]);
                        shown.push(read[0] - read[columns.periods]);
                    }
                    shown
                };
                specials.insert(Special::OpeningCash, Some(spread(&opening, true)));
                specials.insert(Special::ClosingCash, Some(spread(&closing, false)));
            }
        }

        let mut builder = Builder::new(setting, width);
        let with: Vec<String> = cash.iter().flatten().map(ToString::to_string).collect();
        let first_date = self
            .store
            .read()
            .first_post_date()?
            .unwrap_or(setting.today)
            .to_string();
        let single_cash = cash
            .as_ref()
            .filter(|cash| cash.len() == 1)
            .and_then(|cash| cash.iter().next().copied());

        for line in definition
            .lines
            .iter()
            .filter(|line| line.at == Place::Start)
        {
            builder.line(
                &line.id,
                specials.get(&line.figure).cloned().flatten(),
                super::definitions::Sign::Debit,
                special_drill(line.figure, &first_date, single_cash),
            )?;
        }
        let mut taken: HashSet<AccountId> = HashSet::new();
        for section in &definition.sections {
            let members: HashSet<AccountId> = setting
                .index
                .in_order()
                .into_iter()
                .map(|(row, _)| row.account.id)
                .filter(|id| {
                    (section.through.is_some() || !taken.contains(id))
                        && !cash.as_ref().is_some_and(|cash| cash.contains(id))
                        && selects(&section.accounts, &setting.index, *id, roles.as_ref())
                })
                .collect();
            // A section counted through another role's transactions may take accounts another
            // section takes, and takes none from those after it.
            let (figures, section_with) = match (section.through, &roles) {
                (Some(role), Some(roles)) => {
                    let mut with: Vec<String> = roles
                        .members(role)
                        .into_iter()
                        .flatten()
                        .map(ToString::to_string)
                        .collect();
                    with.sort();
                    (through_own.get(&role).unwrap_or(&own), with)
                }
                _ => {
                    taken.extend(&members);
                    (&own, with.clone())
                }
            };
            builder.section(section, &members, figures, &section_with)?;
            for line in &section.lines {
                builder.line(
                    &line.id,
                    specials.get(&line.figure).cloned().flatten(),
                    section.sign,
                    special_drill(line.figure, &first_date, single_cash),
                )?;
            }
            builder.close_section(section)?;
        }
        for total in &definition.totals {
            builder.total(total, ReportRowKind::Total)?;
        }
        for line in definition.lines.iter().filter(|line| line.at == Place::End) {
            builder.line(
                &line.id,
                specials.get(&line.figure).cloned().flatten(),
                super::definitions::Sign::Debit,
                special_drill(line.figure, &first_date, single_cash),
            )?;
        }
        if let Some(check) = &definition.check {
            builder.total(check, ReportRowKind::Check)?;
        }
        // A cash account in another currency is left out of the cash added up.
        for account in cash.iter().flatten() {
            if let Some(row) = setting.index.get(*account)
                && row.account.commodity != setting.base.id
            {
                let commodity = setting.index.commodity(row.account.commodity)?;
                builder
                    .left_out
                    .entry(commodity.code.clone())
                    .or_insert_with(|| (CommodityView::from(commodity), HashSet::new()))
                    .1
                    .insert(*account);
            }
        }

        let cash_refs = match &cash {
            Some(cash) => {
                let mut refs: Vec<AccountRef> = cash
                    .iter()
                    .map(|id| setting.index.account_ref(*id))
                    .collect::<Result<_, _>>()?;
                refs.sort_by(|a, b| a.path.cmp(&b.path));
                refs
            }
            None => Vec::new(),
        };
        let shown_from = match measure {
            Measure::Balance if columns.periods == 1 => None,
            _ => Some(periods[0].from.to_string()),
        };
        let mut view = builder.finish(
            definition,
            columns.shown,
            shown_from,
            periods[periods.len() - 1].to.to_string(),
            ReportNotes {
                left_out: Vec::new(),
                closing_left_out,
                ignored: ignored_terms(&setting.filter, setting.base.scale),
                cash_lines_left_out,
            },
            cash_refs,
            None,
            Vec::new(),
        )?;
        if let Some(roles) = roles {
            let refs = |role: Role| -> Result<Vec<AccountRef>, AppError> {
                roles
                    .tops
                    .get(&role)
                    .into_iter()
                    .flatten()
                    .map(|id| setting.index.account_ref(*id))
                    .collect()
            };
            view.tax_accounts = Some(TaxAccounts {
                sales: refs(Role::Sales)?,
                purchases: refs(Role::Purchases)?,
                tax: refs(Role::Tax)?,
                found: roles.found,
            });
        }
        Ok(view)
    }

    /// The accounts each role counts: those asked for, each with the accounts below it, or
    /// else found from the book. The tax accounts are the asset and liability accounts named for
    /// sales tax, VAT or GST; sales and purchases, the income and expense accounts that the tax
    /// accounts' transactions touch over the dates.
    fn roles(
        &self,
        setting: &Setting<'_>,
        query: &ReportQuery,
        span: DateRange,
    ) -> Result<Roles, AppError> {
        let index = &setting.index;
        let order: Vec<AccountId> = index
            .in_order()
            .into_iter()
            .map(|(row, _)| row.account.id)
            .collect();
        let resolve = |references: &[String]| -> Result<Vec<AccountId>, AppError> {
            let mut found: Vec<AccountId> = Vec::new();
            for reference in references {
                if reference.trim().is_empty() {
                    continue;
                }
                let id = index.resolve(reference)?.account.id;
                if !found.contains(&id) {
                    found.push(id);
                }
            }
            found.sort_by_key(|id| order.iter().position(|known| known == id));
            Ok(found)
        };
        let mut tax = resolve(&query.tax)?;
        let mut sales = resolve(&query.sales)?;
        let mut purchases = resolve(&query.purchases)?;
        let found = tax.is_empty() && sales.is_empty() && purchases.is_empty();
        if tax.is_empty() {
            tax = index
                .in_order()
                .into_iter()
                .filter(|(row, _)| {
                    matches!(
                        row.account.kind,
                        AccountKind::Asset | AccountKind::Liability
                    ) && !row.account.placeholder
                        && names_sales_tax(&row.account.name)
                })
                .map(|(row, _)| row.account.id)
                .collect();
        }
        let expand = |tops: &[AccountId]| -> HashSet<AccountId> {
            tops.iter().flat_map(|id| index.subtree(*id)).collect()
        };
        let tax_members = expand(&tax);
        if (sales.is_empty() || purchases.is_empty()) && !tax_members.is_empty() {
            let through: Vec<AccountId> = tax_members.iter().copied().collect();
            let touched = self
                .store
                .read()
                .flows_through(&through, span.from, span.to)?;
            let touched_of = |kind: AccountKind| -> Vec<AccountId> {
                order
                    .iter()
                    .copied()
                    .filter(|id| {
                        touched.contains_key(id)
                            && index.get(*id).is_some_and(|row| row.account.kind == kind)
                    })
                    .collect()
            };
            if sales.is_empty() {
                sales = touched_of(AccountKind::Income);
            }
            if purchases.is_empty() {
                purchases = touched_of(AccountKind::Expense);
            }
        }
        let members = HashMap::from([
            (Role::Sales, expand(&sales)),
            (Role::Purchases, expand(&purchases)),
            (Role::Tax, tax_members),
        ]);
        Ok(Roles {
            tops: HashMap::from([
                (Role::Sales, sales),
                (Role::Purchases, purchases),
                (Role::Tax, tax),
            ]),
            members,
            found,
        })
    }

    /// Lines a person names, each adding up the accounts chosen for it over one run of dates,
    /// as a tax return asks: income read as earned, spending as spent. A line with any income
    /// account reads as income, less the spending in it.
    fn lines_statement(
        &self,
        setting: &Setting<'_>,
        query: &ReportQuery,
    ) -> Result<ReportView, AppError> {
        let definition = setting.definition;
        let index = &setting.index;
        let base = &setting.base;
        let range = range_of(query, Measure::Flow, setting.year, setting.today)?;
        let skip_closing = definition.closing == Closing::Exclude;
        let closing_left_out =
            skip_closing && self.store.read().closing_between(range.from, range.to)?;
        let mut column_terms = terms(Measure::Flow, range);
        if closing_left_out {
            column_terms.push_str(" closing:no");
        }
        let columns = vec![column(ColumnKind::Period, range, column_terms)];
        let figures = self.flows(
            index,
            &[range],
            &Rules {
                skip_closing,
                filter: &setting.filter,
                through: None,
            },
        )?;
        let figure_of = |id: &AccountId| -> i128 {
            figures
                .get(id)
                .and_then(|figures| figures.first())
                .copied()
                .unwrap_or(0)
        };
        let in_base = |id: &AccountId| {
            index
                .get(*id)
                .is_some_and(|row| row.account.commodity == base.id)
        };

        let mut rows = Vec::new();
        let mut lines = Vec::new();
        let mut left_out: HashMap<String, (CommodityView, HashSet<AccountId>)> = HashMap::new();
        for input in &query.lines {
            let name = input.name.trim();
            if name.is_empty() {
                return Err(AppError::TaxLineNameRequired);
            }
            let mut accounts: Vec<AccountId> = Vec::new();
            for reference in &input.accounts {
                if reference.trim().is_empty() {
                    continue;
                }
                let id = index.resolve(reference)?.account.id;
                if !accounts.contains(&id) {
                    accounts.push(id);
                }
            }
            let sign = if accounts.iter().any(|id| {
                index
                    .get(*id)
                    .is_some_and(|row| row.account.kind == AccountKind::Income)
            }) {
                Sign::Credit
            } else {
                Sign::Debit
            };
            let mut members: HashSet<AccountId> = HashSet::new();
            let mut account_rows = Vec::new();
            for id in &accounts {
                let subtree = index.subtree(*id);
                let mut sum = 0_i128;
                for member in &subtree {
                    let amount = figure_of(member);
                    if in_base(member) {
                        sum += amount;
                    } else if amount != 0
                        && let Some(row) = index.get(*member)
                    {
                        let commodity = index.commodity(row.account.commodity)?;
                        left_out
                            .entry(commodity.code.clone())
                            .or_insert_with(|| (CommodityView::from(commodity), HashSet::new()))
                            .1
                            .insert(*member);
                    }
                }
                account_rows.push(ReportRow {
                    kind: ReportRowKind::Account,
                    key: name.to_owned(),
                    account: Some(index.account_ref(*id)?),
                    depth: 1,
                    has_children: false,
                    figures: vec![Some(amount_text(sign.apply(sum), base.scale)?)],
                    drill: Some(Drill::Register(RegisterDrill {
                        account: id.to_string(),
                        subaccounts: subtree.len() > 1,
                        with: Vec::new(),
                    })),
                    left_out: 0,
                });
                members.extend(subtree);
            }
            // An account chosen twice, or inside another chosen, counts once in the line.
            let total: i128 = members.iter().filter(|id| in_base(id)).map(figure_of).sum();
            rows.push(ReportRow {
                kind: ReportRowKind::Line,
                key: name.to_owned(),
                account: None,
                depth: 0,
                has_children: !accounts.is_empty(),
                figures: vec![Some(amount_text(sign.apply(total), base.scale)?)],
                drill: match accounts.as_slice() {
                    [only] => Some(Drill::Register(RegisterDrill {
                        account: only.to_string(),
                        subaccounts: index.subtree(*only).len() > 1,
                        with: Vec::new(),
                    })),
                    _ => None,
                },
                left_out: 0,
            });
            rows.extend(account_rows);
            lines.push(TaxLineView {
                name: name.to_owned(),
                accounts: accounts
                    .iter()
                    .map(|id| index.account_ref(*id))
                    .collect::<Result<_, _>>()?,
            });
        }
        let mut left_out: Vec<LeftOut> = left_out
            .into_values()
            .map(|(commodity, accounts)| LeftOut {
                commodity,
                accounts: u32::try_from(accounts.len()).unwrap_or(u32::MAX),
            })
            .collect();
        left_out.sort_by(|a, b| a.commodity.code.cmp(&b.commodity.code));
        Ok(ReportView {
            report: definition.id.clone(),
            measure: ReportMeasure::Flow,
            layout: ReportLayout::Lines,
            from: Some(range.from.to_string()),
            to: range.to.to_string(),
            today: setting.today.to_string(),
            year_start: setting.year.to_string(),
            currency: CommodityView::from(base),
            columns,
            rows,
            tiles: Vec::new(),
            notes: ReportNotes {
                left_out,
                closing_left_out,
                ignored: ignored_terms(&setting.filter, base.scale),
                cash_lines_left_out: false,
            },
            filter: setting.filter.clone(),
            cash: Vec::new(),
            budget: None,
            budgets: Vec::new(),
            tax_accounts: None,
            tax_lines: lines,
        })
    }

    /// The accounts a cash flow counts as cash: those asked for, or else every asset account
    /// a statement was imported into or that was reconciled, or else every asset account in
    /// the book's currency that money moved through over the dates.
    fn cash_accounts(
        &self,
        setting: &Setting<'_>,
        asked: &[String],
        span: DateRange,
    ) -> Result<HashSet<AccountId>, AppError> {
        let index = &setting.index;
        if !asked.is_empty() {
            return asked
                .iter()
                .map(|reference| index.resolve(reference).map(|row| row.account.id))
                .collect();
        }
        let banked: HashSet<AccountId> = self
            .store
            .read()
            .banked_accounts()?
            .into_iter()
            .filter(|id| {
                index
                    .get(*id)
                    .is_some_and(|row| row.account.kind == AccountKind::Asset)
            })
            .collect();
        if !banked.is_empty() {
            return Ok(banked);
        }
        let moved: HashSet<AccountId> = self
            .store
            .read()
            .month_totals(span.from, span.to)?
            .into_iter()
            .map(|total| total.account)
            .collect();
        Ok(index
            .in_order()
            .into_iter()
            .filter(|(row, _)| {
                row.account.kind == AccountKind::Asset
                    && !row.account.placeholder
                    && row.account.commodity == setting.base.id
                    && moved.contains(&row.account.id)
            })
            .map(|(row, _)| row.account.id)
            .collect())
    }

    fn debit_credit_statement(
        &self,
        setting: &Setting<'_>,
        query: &ReportQuery,
    ) -> Result<ReportView, AppError> {
        let range = range_of(query, Measure::Balance, setting.year, setting.today)?;
        let on = range.to;
        let read = self.balances(&setting.index, &[on], &setting.filter)?;
        let date = DateRange { from: on, to: on };
        let terms = format!("to:{on}");
        let shown = vec![
            column(ColumnKind::Debit, date, terms.clone()),
            column(ColumnKind::Credit, date, terms),
        ];
        let base = &setting.base;
        let section = &setting.definition.sections[0];
        let mut rows = Vec::new();
        let (mut debits, mut credits) = (0_i128, 0_i128);
        let mut left_out: HashMap<String, (CommodityView, u32)> = HashMap::new();
        for (row, _) in setting.index.in_order() {
            let id = row.account.id;
            if !selects(&section.accounts, &setting.index, id, None) {
                continue;
            }
            let balance = read.get(&id).map_or(0, |figures| figures[0]);
            if balance == 0 && !(setting.zero && !row.account.placeholder) {
                continue;
            }
            let commodity = setting.index.commodity(row.account.commodity)?;
            if commodity.id == base.id {
                if balance >= 0 {
                    debits += balance;
                } else {
                    credits -= balance;
                }
            } else if balance != 0 {
                left_out
                    .entry(commodity.code.clone())
                    .or_insert_with(|| (CommodityView::from(commodity), 0))
                    .1 += 1;
            }
            let (debit, credit) = if balance >= 0 {
                (Some(amount_text(balance, commodity.scale)?), None)
            } else {
                (None, Some(amount_text(-balance, commodity.scale)?))
            };
            rows.push(ReportRow {
                kind: ReportRowKind::Account,
                key: section.id.clone(),
                account: Some(setting.index.account_ref(id)?),
                depth: 0,
                has_children: false,
                figures: vec![debit, credit],
                drill: Some(Drill::Register(RegisterDrill {
                    account: id.to_string(),
                    subaccounts: false,
                    with: Vec::new(),
                })),
                left_out: 0,
            });
        }
        rows.push(ReportRow {
            kind: ReportRowKind::Total,
            key: section.id.clone(),
            account: None,
            depth: 0,
            has_children: false,
            figures: vec![
                Some(amount_text(debits, base.scale)?),
                Some(amount_text(credits, base.scale)?),
            ],
            drill: None,
            left_out: 0,
        });
        rows.push(ReportRow {
            kind: ReportRowKind::Check,
            key: "debits-less-credits".to_owned(),
            account: None,
            depth: 0,
            has_children: false,
            figures: vec![Some(amount_text(debits - credits, base.scale)?), None],
            drill: None,
            left_out: 0,
        });
        let mut left_out: Vec<LeftOut> = left_out
            .into_values()
            .map(|(commodity, accounts)| LeftOut {
                commodity,
                accounts,
            })
            .collect();
        left_out.sort_by(|a, b| a.commodity.code.cmp(&b.commodity.code));
        Ok(ReportView {
            report: setting.definition.id.clone(),
            measure: ReportMeasure::Balance,
            layout: ReportLayout::DebitCredit,
            from: None,
            to: on.to_string(),
            today: setting.today.to_string(),
            year_start: setting.year.to_string(),
            currency: CommodityView::from(base),
            columns: shown,
            rows,
            tiles: vec![
                ReportTile {
                    key: "debits".to_owned(),
                    figure: amount_text(debits, base.scale)?,
                },
                ReportTile {
                    key: "credits".to_owned(),
                    figure: amount_text(credits, base.scale)?,
                },
            ],
            notes: ReportNotes {
                left_out,
                closing_left_out: false,
                ignored: ignored_terms(&setting.filter, base.scale),
                cash_lines_left_out: false,
            },
            filter: setting.filter.clone(),
            cash: Vec::new(),
            budget: None,
            budgets: Vec::new(),
            tax_accounts: None,
            tax_lines: Vec::new(),
        })
    }

    fn budget_statement(
        &self,
        setting: &Setting<'_>,
        query: &ReportQuery,
    ) -> Result<ReportView, AppError> {
        let budgets = self.store.read().budgets()?;
        let summaries: Vec<BudgetSummary> = budgets.iter().map(crate::budgets::summary).collect();
        let chosen = match query.budget.as_deref().map(str::trim) {
            Some(id) if !id.is_empty() => {
                let id: books_domain::BudgetId = id.parse()?;
                Some(
                    budgets
                        .iter()
                        .find(|budget| budget.id == id)
                        .ok_or_else(|| AppError::BudgetNotFound { id: id.to_string() })?,
                )
            }
            _ => budgets
                .iter()
                .find(|budget| budget.periods.index_of(setting.today).is_some())
                .or_else(|| budgets.first()),
        };
        let base = &setting.base;
        let Some(budget) = chosen else {
            return Ok(ReportView {
                report: setting.definition.id.clone(),
                measure: ReportMeasure::Flow,
                layout: ReportLayout::Budget,
                from: None,
                to: setting.today.to_string(),
                today: setting.today.to_string(),
                year_start: setting.year.to_string(),
                currency: CommodityView::from(base),
                columns: Vec::new(),
                rows: Vec::new(),
                tiles: Vec::new(),
                notes: ReportNotes::default(),
                filter: setting.filter.clone(),
                cash: Vec::new(),
                budget: None,
                budgets: summaries,
                tax_accounts: None,
                tax_lines: Vec::new(),
            });
        };
        let periods = budget.periods;
        let asked = query.from.is_some() || query.to.is_some() || query.preset.is_some();
        let (first, last) = if asked {
            let range = range_of(query, Measure::Flow, setting.year, setting.today)?;
            let inside: Vec<u16> = (0..periods.count())
                .filter(|index| {
                    let (Some(from), Some(to)) =
                        (periods.first_day(*index), periods.last_day(*index))
                    else {
                        return false;
                    };
                    from <= range.to && to >= range.from
                })
                .collect();
            match (inside.first(), inside.last()) {
                (Some(first), Some(last)) => (*first, *last),
                _ => {
                    let nearest = periods.nearest(range.from);
                    (nearest, nearest)
                }
            }
        } else {
            let year = periods.year_of(periods.nearest(setting.today));
            (year.start, year.end - 1)
        };
        let last =
            last.min(first.saturating_add(u16::try_from(period::MAX_COLUMNS).unwrap_or(24) - 1));
        let ranges: Vec<(u16, DateRange)> = (first..=last)
            .filter_map(|index| {
                Some((
                    index,
                    DateRange {
                        from: periods.first_day(index)?,
                        to: periods.last_day(index)?,
                    },
                ))
            })
            .collect();
        let read_ranges: Vec<DateRange> = ranges.iter().map(|(_, range)| *range).collect();
        let actual = self.flows(
            &setting.index,
            &read_ranges,
            &Rules {
                skip_closing: true,
                filter: &setting.filter,
                through: None,
            },
        )?;
        let closing_left_out = match (ranges.first(), ranges.last()) {
            (Some((_, first)), Some((_, last))) => {
                self.store.read().closing_between(first.from, last.to)?
            }
            _ => false,
        };
        let mut shown = Vec::new();
        for (index, range) in &ranges {
            for kind in [
                ColumnKind::Planned,
                ColumnKind::Actual,
                ColumnKind::Difference,
            ] {
                let terms = match kind {
                    ColumnKind::Actual if closing_left_out => {
                        format!("{} closing:no", terms(Measure::Flow, *range))
                    }
                    ColumnKind::Actual => terms(Measure::Flow, *range),
                    _ => String::new(),
                };
                let mut column = column(kind, *range, terms);
                column.period = Some(*index);
                shown.push(column);
            }
        }
        let width = shown.len();
        // Planned, actual and the difference for each period, as the ledger keeps them.
        let mut own: HashMap<AccountId, Vec<i128>> = HashMap::new();
        let mut planned_accounts: HashSet<AccountId> = HashSet::new();
        let mut accounts: HashSet<AccountId> = actual.keys().copied().collect();
        for line in &budget.lines {
            planned_accounts.insert(line.account);
            accounts.insert(line.account);
        }
        for account in accounts {
            let done = actual.get(&account);
            let line = budget.line_for(account);
            let mut figures = Vec::with_capacity(width);
            for (position, (index, _)) in ranges.iter().enumerate() {
                let planned = line.map_or(0, |line| i128::from(line.amount_for(*index)));
                let happened = done.map_or(0, |done| done[position]);
                figures.extend([planned, happened, planned - happened]);
            }
            own.insert(account, figures);
        }

        let mut builder = Builder::new(setting, width);
        let mut taken: HashSet<AccountId> = HashSet::new();
        for section in &setting.definition.sections {
            let members: HashSet<AccountId> = setting
                .index
                .in_order()
                .into_iter()
                .map(|(row, _)| row.account.id)
                .filter(|id| {
                    !taken.contains(id)
                        && selects(&section.accounts, &setting.index, *id, None)
                        && (planned_accounts.contains(id)
                            || (setting.index.is_category(*id)
                                && actual
                                    .get(id)
                                    .is_some_and(|figures| figures.iter().any(|f| *f != 0))))
                })
                .collect();
            // The accounts above them, to hold them.
            let mut held = members.clone();
            for id in &members {
                let mut parent = setting.index.get(*id).and_then(|row| row.account.parent);
                while let Some(above) = parent {
                    if !selects(&section.accounts, &setting.index, above, None)
                        || !held.insert(above)
                    {
                        break;
                    }
                    parent = setting.index.get(above).and_then(|row| row.account.parent);
                }
            }
            taken.extend(&held);
            builder.section(section, &held, &own, &[])?;
            builder.close_section(section)?;
        }
        for total in &setting.definition.totals {
            builder.total(total, ReportRowKind::Total)?;
        }
        let mut view = builder.finish(
            setting.definition,
            shown,
            Some(
                ranges
                    .first()
                    .map_or(setting.today, |(_, range)| range.from)
                    .to_string(),
            ),
            ranges
                .last()
                .map_or(setting.today, |(_, range)| range.to)
                .to_string(),
            ReportNotes {
                left_out: Vec::new(),
                closing_left_out,
                ignored: ignored_terms(&setting.filter, base.scale),
                cash_lines_left_out: false,
            },
            Vec::new(),
            Some(crate::budgets::summary(budget)),
            summaries,
        )?;
        // The headline figures are what happened over all the periods shown.
        for tile in &mut view.tiles {
            if let Some(figures) = builder_figures(&view.rows, &tile.key) {
                let mut sum = 0_i128;
                for (position, figure) in figures.iter().enumerate() {
                    if position % 3 == 1 {
                        sum += figure
                            .as_deref()
                            .and_then(|text| Amount::parse_decimal(text, base.scale).ok())
                            .map_or(0, |amount| i128::from(amount.minor()));
                    }
                }
                tile.figure = amount_text(sum, base.scale)?;
            }
        }
        Ok(view)
    }
}

/// The figures of the total row with this key.
fn builder_figures<'a>(rows: &'a [ReportRow], key: &str) -> Option<&'a Vec<Option<String>>> {
    rows.iter()
        .rev()
        .find(|row| row.kind == ReportRowKind::Total && row.key == key)
        .map(|row| &row.figures)
}

fn special_drill(
    special: Special,
    first_date: &str,
    single_cash: Option<AccountId>,
) -> Option<Drill> {
    match special {
        Special::Earnings => Some(Drill::Report(ReportDrill {
            report: "income-statement".to_owned(),
            from: first_date.to_owned(),
        })),
        Special::OpeningCash | Special::ClosingCash => single_cash.map(|account| {
            Drill::Register(RegisterDrill {
                account: account.to_string(),
                subaccounts: false,
                with: Vec::new(),
            })
        }),
    }
}

/// Lays out a statement's rows, keeping each section's, line's and total's figures as they
/// read, so later totals can be made from them.
struct Builder<'a> {
    setting: &'a Setting<'a>,
    width: usize,
    rows: Vec<ReportRow>,
    /// Figures by section, line and total, as they read, in the report's currency.
    named: HashMap<String, Vec<i128>>,
    /// Accounts in another commodity that had something, by commodity code.
    left_out: HashMap<String, (CommodityView, HashSet<AccountId>)>,
    /// The section being built: its figures so far, the account its rows all sit under, and
    /// the accounts its transactions must also touch.
    current: Option<(Vec<i128>, Option<AccountId>, Vec<String>)>,
}

impl<'a> Builder<'a> {
    fn new(setting: &'a Setting<'a>, width: usize) -> Self {
        Self {
            setting,
            width,
            rows: Vec::new(),
            named: HashMap::new(),
            left_out: HashMap::new(),
            current: None,
        }
    }

    fn texts(
        &self,
        figures: &[i128],
        scale: books_domain::Scale,
    ) -> Result<Vec<Option<String>>, AppError> {
        figures
            .iter()
            .map(|figure| amount_text(*figure, scale).map(Some))
            .collect()
    }

    fn section(
        &mut self,
        section: &super::definitions::Section,
        members: &HashSet<AccountId>,
        own: &HashMap<AccountId, Vec<i128>>,
        with: &[String],
    ) -> Result<(), AppError> {
        let index = &self.setting.index;
        let base = self.setting.base.id;
        let mut rows = tree(index, members, own, self.width);
        // The section's figures: every account in it that holds the report's currency.
        let mut sum = vec![0_i128; self.width];
        for row in &rows {
            let holds = index
                .get(row.account)
                .map(|stored| stored.account.commodity);
            if holds == Some(base) {
                for (total, part) in sum.iter_mut().zip(&row.own) {
                    *total += section.sign.apply(*part);
                }
            } else if row.own.iter().any(|figure| *figure != 0)
                && let Some(holds) = holds
            {
                let commodity = index.commodity(holds)?;
                self.left_out
                    .entry(commodity.code.clone())
                    .or_insert_with(|| (CommodityView::from(commodity), HashSet::new()))
                    .1
                    .insert(row.account);
            }
        }
        // With one account at the top of the section and nothing of its own, the section's
        // name stands for it.
        let roots: Vec<usize> = (0..rows.len()).filter(|at| rows[*at].depth == 0).collect();
        let mut root = None;
        if let [only] = roots.as_slice() {
            root = Some(rows[*only].account);
            if rows[*only].has_children && rows[*only].own.iter().all(|figure| *figure == 0) {
                rows.remove(*only);
                for row in &mut rows {
                    row.depth -= 1;
                }
            }
        }

        self.rows.push(ReportRow {
            kind: ReportRowKind::Section,
            key: section.id.clone(),
            account: None,
            depth: 0,
            has_children: false,
            figures: vec![None; self.width],
            drill: None,
            left_out: 0,
        });
        let depth = self.setting.depth;
        for row in &rows {
            if !self.setting.zero && !row.anything {
                continue;
            }
            if depth.is_some_and(|depth| row.depth >= depth) {
                continue;
            }
            let account = index.account_ref(row.account)?;
            let scale = index.commodity_of(row.account)?.scale;
            let shown: Vec<i128> = row
                .totals
                .iter()
                .map(|figure| section.sign.apply(*figure))
                .collect();
            let at_limit = depth.is_some_and(|depth| row.depth + 1 >= depth);
            self.rows.push(ReportRow {
                kind: ReportRowKind::Account,
                key: section.id.clone(),
                account: Some(account),
                depth: row.depth,
                has_children: row.has_children && !at_limit,
                figures: self.texts(&shown, scale)?,
                drill: Some(Drill::Register(RegisterDrill {
                    account: row.account.to_string(),
                    subaccounts: row.has_children,
                    with: with.to_vec(),
                })),
                left_out: row.left_out,
            });
        }
        self.current = Some((sum, root, with.to_vec()));
        Ok(())
    }

    fn line(
        &mut self,
        id: &str,
        figures: Option<Vec<i128>>,
        sign: super::definitions::Sign,
        drill: Option<Drill>,
    ) -> Result<(), AppError> {
        let scale = self.setting.base.scale;
        let shown: Option<Vec<i128>> =
            figures.map(|figures| figures.iter().map(|figure| sign.apply(*figure)).collect());
        if let (Some(shown), Some((sum, _, _))) = (&shown, self.current.as_mut()) {
            for (total, part) in sum.iter_mut().zip(shown) {
                *total += part;
            }
        }
        let texts = match &shown {
            Some(shown) => self.texts(shown, scale)?,
            None => vec![None; self.width],
        };
        if let Some(shown) = shown {
            self.named.insert(id.to_owned(), shown);
        }
        self.rows.push(ReportRow {
            kind: ReportRowKind::Line,
            key: id.to_owned(),
            account: None,
            depth: 0,
            has_children: false,
            figures: texts,
            drill,
            left_out: 0,
        });
        Ok(())
    }

    fn close_section(&mut self, section: &super::definitions::Section) -> Result<(), AppError> {
        let Some((sum, root, with)) = self.current.take() else {
            return Ok(());
        };
        let texts = self.texts(&sum, self.setting.base.scale)?;
        self.named.insert(section.id.clone(), sum);
        self.rows.push(ReportRow {
            kind: ReportRowKind::Total,
            key: section.id.clone(),
            account: None,
            depth: 0,
            has_children: false,
            figures: texts,
            drill: root.map(|root| {
                Drill::Register(RegisterDrill {
                    account: root.to_string(),
                    subaccounts: true,
                    with,
                })
            }),
            left_out: 0,
        });
        Ok(())
    }

    fn total(
        &mut self,
        total: &super::definitions::Total,
        kind: ReportRowKind,
    ) -> Result<(), AppError> {
        let mut sum = vec![0_i128; self.width];
        let mut known = true;
        for (parts, sign) in [(&total.add, 1_i128), (&total.subtract, -1)] {
            for part in parts {
                match self.named.get(part) {
                    Some(figures) => {
                        for (sum, figure) in sum.iter_mut().zip(figures) {
                            *sum += sign * figure;
                        }
                    }
                    // A line left out, such as cash under a filter, leaves out what it makes.
                    None => known = false,
                }
            }
        }
        let texts = if known {
            self.texts(&sum, self.setting.base.scale)?
        } else {
            vec![None; self.width]
        };
        if known {
            self.named.insert(total.id.clone(), sum);
        }
        self.rows.push(ReportRow {
            kind,
            key: total.id.clone(),
            account: None,
            depth: 0,
            has_children: false,
            figures: texts,
            drill: None,
            left_out: 0,
        });
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn finish(
        self,
        definition: &Definition,
        columns: Vec<ReportColumn>,
        from: Option<String>,
        to: String,
        mut notes: ReportNotes,
        cash: Vec<AccountRef>,
        budget: Option<BudgetSummary>,
        budgets: Vec<BudgetSummary>,
    ) -> Result<ReportView, AppError> {
        let base = &self.setting.base;
        // The headline figures are the whole of the dates: the total of flows by period, the
        // latest of balances by period, else the one column asked for.
        let headline = columns
            .iter()
            .position(|column| column.kind == ColumnKind::Total)
            .or_else(|| {
                (definition.measure == Measure::Balance)
                    .then(|| {
                        columns
                            .iter()
                            .rposition(|column| column.kind == ColumnKind::Period)
                    })
                    .flatten()
            })
            .unwrap_or(0);
        let mut tiles = Vec::new();
        for key in &definition.tiles {
            let figure = match self.named.get(key) {
                Some(figures) => amount_text(
                    figures
                        .get(headline)
                        .or(figures.first())
                        .copied()
                        .unwrap_or(0),
                    base.scale,
                )?,
                None => continue,
            };
            tiles.push(ReportTile {
                key: key.clone(),
                figure,
            });
        }
        let mut left_out: Vec<LeftOut> = self
            .left_out
            .into_values()
            .map(|(commodity, accounts)| LeftOut {
                commodity,
                accounts: u32::try_from(accounts.len()).unwrap_or(u32::MAX),
            })
            .collect();
        left_out.sort_by(|a, b| a.commodity.code.cmp(&b.commodity.code));
        notes.left_out = left_out;
        Ok(ReportView {
            report: definition.id.clone(),
            measure: match definition.measure {
                Measure::Balance => ReportMeasure::Balance,
                Measure::Flow => ReportMeasure::Flow,
            },
            layout: match definition.layout {
                Layout::Tree => ReportLayout::Tree,
                Layout::DebitCredit => ReportLayout::DebitCredit,
                Layout::Budget => ReportLayout::Budget,
                Layout::Lines => ReportLayout::Lines,
            },
            from,
            to,
            today: self.setting.today.to_string(),
            year_start: self.setting.year.to_string(),
            currency: CommodityView::from(base),
            columns,
            rows: self.rows,
            tiles,
            notes,
            filter: self.setting.filter.clone(),
            cash,
            budget,
            budgets,
            tax_accounts: None,
            tax_lines: Vec::new(),
        })
    }
}
