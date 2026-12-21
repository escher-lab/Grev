//! Reports: statements defined as data, worked out from the kept monthly totals or, under a
//! filter, from each account's transactions as its own register reads them.

mod converted;
mod definitions;
mod explore;
mod figures;
mod investment;
mod reconciliation;
mod saved;
mod statement;
pub(crate) mod tree;

use books_domain::YearStart;

pub(crate) use figures::Rules;
pub(crate) use statement::preset_of;

use crate::api::{
    CommandResult, ReportEntry, ReportGroup, ReportMeasure, ReportsView, SetYearStart,
};
use crate::app::{App, Done, commands};
use crate::error::AppError;

impl App {
    /// Every report there is to open.
    pub fn reports_view(&self) -> Result<ReportsView, AppError> {
        let book = self.book()?;
        Ok(ReportsView {
            year_start: book.year_start.to_string(),
            statements: definitions::definitions()
                .iter()
                .map(|definition| ReportEntry {
                    id: definition.id.clone(),
                    measure: match definition.measure {
                        definitions::Measure::Balance => ReportMeasure::Balance,
                        definitions::Measure::Flow => ReportMeasure::Flow,
                    },
                    group: match definition.group {
                        definitions::Group::Statements => ReportGroup::Statements,
                        definitions::Group::Tax => ReportGroup::Tax,
                    },
                })
                .collect(),
            saved: self.saved_report_entries()?,
        })
    }

    /// Sets the month and day the book's financial year starts on.
    pub(crate) fn set_year_start(&mut self, request: &SetYearStart) -> Result<Done, AppError> {
        let start = YearStart::parse(&request.year_start)?;
        let echo = SetYearStart {
            year_start: start.to_string(),
        };
        if self.book()?.year_start == start {
            return Ok((CommandResult::YearStartSet(echo), None, Vec::new()));
        }
        let new = self.change(commands::BOOK_YEAR_START, &start.to_string());
        let committed = self
            .store
            .write(&new, |writer| writer.set_year_start(start))?;
        Ok((
            CommandResult::YearStartSet(echo),
            committed.change_set,
            committed.tables,
        ))
    }
}
