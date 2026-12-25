//! Reports kept by name: a statement with the options it was shown with, an exploration, or
//! an investment or business report.
//! Saving, changing and deleting one are each a change set, undone like anything else.

use grev_domain::SavedReportId;
use grev_store::{SavedReportRow, StoreError};

use super::definitions;
use super::explore::dimensions;
use crate::api::{
    CommandResult, Created, EditReport, SaveReport, SavedDefinition, SavedKind, SavedReportEntry,
    SavedReportRef, SavedReportView,
};
use crate::app::{App, Done, commands};
use crate::error::AppError;

/// The edition of a saved report's definition this version writes, and the latest it reads.
const FORMAT: u32 = 1;

fn kind_of(definition: &SavedDefinition) -> &'static str {
    match definition {
        SavedDefinition::Statement(_) => "statement",
        SavedDefinition::Exploration(_) => "exploration",
        SavedDefinition::Investment(_) => "investment",
        SavedDefinition::Business(_) => "business",
    }
}

/// A definition checked, as it is kept: without the day it was saved on, so that it counts
/// from the day it is opened.
fn checked(definition: &SavedDefinition) -> Result<SavedDefinition, AppError> {
    match definition {
        SavedDefinition::Statement(query) => {
            let report = query.report.trim();
            definitions::definition(report).ok_or_else(|| AppError::ReportNotFound {
                report: query.report.clone(),
            })?;
            let mut query = query.clone();
            query.report = report.to_owned();
            query.today = None;
            Ok(SavedDefinition::Statement(query))
        }
        SavedDefinition::Exploration(query) => {
            dimensions(&query.rows, query.columns.as_deref())?;
            let mut query = query.clone();
            query.today = None;
            Ok(SavedDefinition::Exploration(query))
        }
        SavedDefinition::Investment(query) => {
            let mut query = query.clone();
            query.today = None;
            Ok(SavedDefinition::Investment(query))
        }
        SavedDefinition::Business(query) => {
            let mut query = query.clone();
            query.today = None;
            Ok(SavedDefinition::Business(query))
        }
    }
}

fn written(definition: &SavedDefinition) -> Result<String, AppError> {
    serde_json::to_string(definition).map_err(|error| {
        StoreError::Corrupt {
            what: format!("a report's definition could not be written: {error}"),
        }
        .into()
    })
}

/// What a saved report shows, as this version reads it.
fn read(row: &SavedReportRow) -> Result<SavedDefinition, AppError> {
    if row.format > FORMAT
        || !matches!(
            row.kind.as_str(),
            "statement" | "exploration" | "investment" | "business"
        )
    {
        return Err(AppError::NewerDefinition {
            name: row.name.clone(),
        });
    }
    serde_json::from_str(&row.definition).map_err(|error| {
        StoreError::Corrupt {
            what: format!("the saved report {} cannot be read: {error}", row.id),
        }
        .into()
    })
}

impl App {
    fn stored_report(&self, id: &str) -> Result<SavedReportRow, AppError> {
        let not_found = || AppError::ReportNotFound {
            report: id.to_owned(),
        };
        let parsed: SavedReportId = id.trim().parse().map_err(|_| not_found())?;
        self.store
            .read()
            .saved_report(parsed)?
            .ok_or_else(not_found)
    }

    /// A name for a saved report: not empty, and no other's, case aside.
    fn report_name(&self, name: &str, except: Option<SavedReportId>) -> Result<String, AppError> {
        let name = name.trim();
        if name.is_empty() {
            return Err(AppError::ReportNameRequired);
        }
        let wanted = name.to_lowercase();
        let taken = self
            .store
            .read()
            .saved_reports()?
            .iter()
            .any(|row| Some(row.id) != except && row.name.trim().to_lowercase() == wanted);
        if taken {
            return Err(AppError::ReportNameTaken {
                name: name.to_owned(),
            });
        }
        Ok(name.to_owned())
    }

    /// Every saved report this version can open, by name.
    pub(crate) fn saved_report_entries(&self) -> Result<Vec<SavedReportEntry>, AppError> {
        let mut entries = Vec::new();
        for row in self.store.read().saved_reports()? {
            // One saved by a later version, of a kind this one does not know, is left out.
            let Ok(definition) = read(&row) else {
                continue;
            };
            let (kind, report) = match definition {
                SavedDefinition::Statement(query) => (SavedKind::Statement, Some(query.report)),
                SavedDefinition::Exploration(_) => (SavedKind::Exploration, None),
                SavedDefinition::Investment(query) => {
                    (SavedKind::Investment, Some(query.report.code().to_owned()))
                }
                SavedDefinition::Business(query) => {
                    (SavedKind::Business, Some(query.report.code().to_owned()))
                }
            };
            entries.push(SavedReportEntry {
                id: row.id.to_string(),
                name: row.name,
                notes: row.notes,
                kind,
                report,
            });
        }
        Ok(entries)
    }

    /// Every saved report this version can open, by name, with what it shows.
    pub(crate) fn saved_definitions(
        &self,
    ) -> Result<Vec<(SavedReportId, String, SavedDefinition)>, AppError> {
        Ok(self
            .store
            .read()
            .saved_reports()?
            .into_iter()
            .filter_map(|row| {
                let definition = read(&row).ok()?;
                Some((row.id, row.name, definition))
            })
            .collect())
    }

    /// A saved report and what it shows.
    pub fn saved_report_view(&self, request: &SavedReportRef) -> Result<SavedReportView, AppError> {
        let row = self.stored_report(&request.id)?;
        let definition = read(&row)?;
        Ok(SavedReportView {
            id: row.id.to_string(),
            name: row.name,
            notes: row.notes,
            definition,
        })
    }

    pub(crate) fn save_report(&mut self, request: &SaveReport) -> Result<Done, AppError> {
        let name = self.report_name(&request.name, None)?;
        let definition = checked(&request.definition)?;
        let id = SavedReportId::from_uuid(self.environment.new_uuid());
        let row = SavedReportRow {
            id,
            name,
            notes: request.notes.trim().to_owned(),
            kind: kind_of(&definition).to_owned(),
            format: FORMAT,
            definition: written(&definition)?,
        };
        let new = self.change(commands::REPORT_SAVE, &row.name);
        let committed = self
            .store
            .write(&new, |writer| writer.insert_saved_report(&row))?;
        Ok((
            CommandResult::ReportSaved(Created { id: id.to_string() }),
            committed.change_set,
            committed.tables,
        ))
    }

    pub(crate) fn edit_report(&mut self, request: &EditReport) -> Result<Done, AppError> {
        let existing = self.stored_report(&request.id)?;
        let id = existing.id;
        let name = match &request.name {
            Some(name) => self.report_name(name, Some(id))?,
            None => existing.name.clone(),
        };
        let notes = request
            .notes
            .as_ref()
            .map_or_else(|| existing.notes.clone(), |notes| notes.trim().to_owned());
        let (format, definition) = match &request.definition {
            Some(definition) => {
                let definition = checked(definition)?;
                if kind_of(&definition) != existing.kind {
                    return Err(AppError::ReportKindFixed {
                        name: existing.name.clone(),
                    });
                }
                (FORMAT, written(&definition)?)
            }
            None => (existing.format, existing.definition.clone()),
        };
        let row = SavedReportRow {
            id,
            name,
            notes,
            kind: existing.kind.clone(),
            format,
            definition,
        };
        let done = CommandResult::ReportEdited(Created { id: id.to_string() });
        if row == existing {
            return Ok((done, None, Vec::new()));
        }
        let new = self.change(commands::REPORT_EDIT, &row.name);
        let committed = self
            .store
            .write(&new, |writer| writer.update_saved_report(&row))?;
        Ok((done, committed.change_set, committed.tables))
    }

    pub(crate) fn delete_report(&mut self, request: &SavedReportRef) -> Result<Done, AppError> {
        let existing = self.stored_report(&request.id)?;
        let new = self.change(commands::REPORT_DELETE, &existing.name);
        let committed = self
            .store
            .write(&new, |writer| writer.delete_saved_report(existing.id))?;
        Ok((
            CommandResult::ReportDeleted(Created {
                id: existing.id.to_string(),
            }),
            committed.change_set,
            committed.tables,
        ))
    }
}
