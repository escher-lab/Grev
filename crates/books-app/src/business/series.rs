//! Series: where numbers come from, and how each is written.
//!
//! An invoice's number will be one more than the highest its series has given that year, so
//! no counter is kept: undoing an issue gives its number back. A contact's or a job's number is
//! one more than the highest of its kind that the series' pattern can read.

use books_business::Pattern;
use books_domain::SeriesId;
use books_store::SeriesRow;

use crate::api::{
    CommandResult, Created, SaveSeries, SeriesInput, SeriesKind, SeriesListView, SeriesView,
};
use crate::app::{App, Done, commands};
use crate::business::tidy;
use crate::error::AppError;

/// The series a business is set up with: kind, name, pattern, and whether it starts again
/// each year.
pub(crate) const DEFAULT_SERIES: &[(&str, &str, &str, bool)] = &[
    ("invoice", "Invoices", "INV-{year}-{number:4}", true),
    ("credit_note", "Credit notes", "CN-{year}-{number:4}", true),
    ("quote", "Quotes", "Q-{year}-{number:4}", true),
    ("voucher", "Expense vouchers", "EXP-{year}-{number:4}", true),
    ("bill", "Bills", "BILL-{year}-{number:4}", true),
    ("customer", "Customers", "C-{number:4}", false),
    ("supplier", "Suppliers", "S-{number:4}", false),
    ("employee", "Employees", "E-{number:3}", false),
    ("job", "Jobs", "J-{number:4}", false),
];

impl SeriesKind {
    pub(crate) const fn code(self) -> &'static str {
        match self {
            SeriesKind::Invoice => "invoice",
            SeriesKind::CreditNote => "credit_note",
            SeriesKind::Quote => "quote",
            SeriesKind::Voucher => "voucher",
            SeriesKind::Bill => "bill",
            SeriesKind::Customer => "customer",
            SeriesKind::Supplier => "supplier",
            SeriesKind::Employee => "employee",
            SeriesKind::Job => "job",
        }
    }

    pub(crate) fn from_code(code: &str) -> Option<SeriesKind> {
        Some(match code {
            "invoice" => SeriesKind::Invoice,
            "credit_note" => SeriesKind::CreditNote,
            "quote" => SeriesKind::Quote,
            "voucher" => SeriesKind::Voucher,
            "bill" => SeriesKind::Bill,
            "customer" => SeriesKind::Customer,
            "supplier" => SeriesKind::Supplier,
            "employee" => SeriesKind::Employee,
            "job" => SeriesKind::Job,
            _ => return None,
        })
    }

    /// Whether the series numbers contacts or jobs, rather than documents.
    const fn numbers_contacts(self) -> bool {
        matches!(
            self,
            SeriesKind::Customer | SeriesKind::Supplier | SeriesKind::Employee | SeriesKind::Job
        )
    }
}

impl App {
    pub(crate) fn save_series(&mut self, request: SaveSeries) -> Result<Done, AppError> {
        let input = &request.series;
        let name = tidy(&input.name);
        if name.is_empty() {
            return Err(AppError::SeriesNameRequired);
        }
        let pattern_text = input.pattern.trim().to_owned();
        let pattern = Pattern::parse(&pattern_text)?;
        if input.yearly && !pattern.has_year() {
            return Err(AppError::SeriesYearMissing);
        }
        let existing = match request.id.as_deref() {
            Some(id) => Some(self.stored_series(id)?),
            None => None,
        };
        let row = SeriesRow {
            id: existing.as_ref().map_or_else(
                || SeriesId::from_uuid(self.environment.new_uuid()),
                |row| row.id,
            ),
            // A series numbers one kind of thing for life.
            kind: existing
                .as_ref()
                .map_or_else(|| input.kind.code().to_owned(), |row| row.kind.clone()),
            name: name.clone(),
            pattern: pattern_text,
            yearly: input.yearly,
            first: i64::from(input.first.max(1)),
            active: input.active,
        };
        let result = CommandResult::SeriesSaved(Created {
            id: row.id.to_string(),
        });
        if existing.as_ref() == Some(&row) {
            return Ok((result, None, Vec::new()));
        }
        let change = self.change(commands::SERIES_SAVE, &name);
        let committed = self.store.write(&change, |writer| match &existing {
            Some(_) => writer.update_series(&row),
            None => writer.insert_series(&row),
        })?;
        Ok((result, committed.change_set, committed.tables))
    }

    /// Every series, by kind, the active one of each kind first, with the next number each
    /// would give.
    pub fn series_view(&self) -> Result<SeriesListView, AppError> {
        let year = self.local_today().year();
        let read = self.store.read();
        let mut series = Vec::new();
        for row in read.series_list()? {
            let Some(kind) = SeriesKind::from_code(&row.kind) else {
                continue;
            };
            let next = if !row.active {
                String::new()
            } else if kind.numbers_contacts() {
                self.next_party_number(kind.code(), year, &[])?
                    .unwrap_or_default()
            } else {
                // A document series gives one more than the highest it has given this year
                // (or ever, when it does not start again each year), as issuing does.
                let first = row.first.max(1);
                let latest =
                    read.latest_in_series(row.id, if row.yearly { i32::from(year) } else { 0 })?;
                let seq = latest
                    .and_then(|latest| latest.seq)
                    .map_or(first, |highest| (highest + 1).max(first));
                Pattern::parse(&row.pattern)
                    .map(|pattern| pattern.format(year, u64::try_from(seq).unwrap_or(1)))
                    .unwrap_or_default()
            };
            series.push(SeriesView {
                id: row.id.to_string(),
                series: SeriesInput {
                    kind,
                    name: row.name.clone(),
                    pattern: row.pattern.clone(),
                    yearly: row.yearly,
                    first: u32::try_from(row.first).unwrap_or(1),
                    active: row.active,
                },
                next,
            });
        }
        // Documents first, then contacts and jobs, as a business is set up with them; the
        // active series of each kind before those it took the place of.
        let order = |kind: SeriesKind| {
            DEFAULT_SERIES
                .iter()
                .position(|(code, ..)| *code == kind.code())
                .unwrap_or(usize::MAX)
        };
        series.sort_by_key(|one| (order(one.series.kind), !one.series.active));
        Ok(SeriesListView { series })
    }

    /// A series by id.
    pub(crate) fn stored_series(&self, id: &str) -> Result<SeriesRow, AppError> {
        let not_found = || AppError::SeriesNotFound {
            reference: id.to_owned(),
        };
        let id: SeriesId = id.trim().parse().map_err(|_| not_found())?;
        self.store.read().series(id)?.ok_or_else(not_found)
    }
}
