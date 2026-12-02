//! Terms of payment: when a document falls due, and any discount for paying early.

use books_business::{Terms, TermsKind};
use books_domain::TermsId;
use books_store::TermsRow;

use crate::api::{
    CommandResult, Created, SaveTerms, TermsInput, TermsKindView, TermsListView, TermsRef,
    TermsView,
};
use crate::app::{App, Done, commands};
use crate::business::{percent_or_zero, percent_text, tidy};
use crate::error::AppError;

impl From<TermsKindView> for TermsKind {
    fn from(kind: TermsKindView) -> Self {
        match kind {
            TermsKindView::Days => TermsKind::Days,
            TermsKindView::NextMonth => TermsKind::NextMonth,
        }
    }
}

impl From<TermsKind> for TermsKindView {
    fn from(kind: TermsKind) -> Self {
        match kind {
            TermsKind::Days => TermsKindView::Days,
            TermsKind::NextMonth => TermsKindView::NextMonth,
        }
    }
}

/// Stored terms as the rules read them.
pub(crate) fn terms_of(row: &TermsRow) -> Terms {
    Terms {
        kind: TermsKind::from_code(&row.kind).unwrap_or(TermsKind::Days),
        due: row.due,
        cutoff: row.cutoff,
        discount_days: row.discount_days,
        discount: row.discount,
    }
}

impl App {
    pub(crate) fn save_terms(&mut self, request: SaveTerms) -> Result<Done, AppError> {
        let input = &request.terms;
        let name = tidy(&input.name);
        if name.is_empty() {
            return Err(AppError::TermsNameRequired);
        }
        let discount = percent_or_zero(&input.discount)?;
        let checked = Terms::new(
            input.kind.into(),
            input.due,
            input.cutoff,
            input.discount_days,
            discount,
        )?;
        let existing = match request.id.as_deref() {
            Some(id) => Some(self.stored_terms(id)?),
            None => None,
        };
        let row = TermsRow {
            id: existing.as_ref().map_or_else(
                || TermsId::from_uuid(self.environment.new_uuid()),
                |row| row.id,
            ),
            name: name.clone(),
            kind: checked.kind.code().to_owned(),
            due: checked.due,
            cutoff: checked.cutoff,
            discount_days: checked.discount_days,
            discount: checked.discount,
            active: input.active,
        };
        let result = CommandResult::TermsSaved(Created {
            id: row.id.to_string(),
        });
        if existing.as_ref() == Some(&row) {
            return Ok((result, None, Vec::new()));
        }
        let change = self.change(commands::TERMS_SAVE, &name);
        let committed = self.store.write(&change, |writer| match &existing {
            Some(_) => writer.update_terms(&row),
            None => writer.insert_terms(&row),
        })?;
        Ok((result, committed.change_set, committed.tables))
    }

    pub(crate) fn delete_terms(&mut self, request: &TermsRef) -> Result<Done, AppError> {
        let existing = self.stored_terms(&request.id)?;
        let uses = self.store.read().terms_uses(existing.id)?;
        if uses > 0 {
            return Err(AppError::TermsInUse {
                name: existing.name,
                uses,
            });
        }
        let change = self.change(commands::TERMS_DELETE, &existing.name);
        let committed = self
            .store
            .write(&change, |writer| writer.delete_terms(existing.id))?;
        Ok((
            CommandResult::TermsDeleted(Created {
                id: existing.id.to_string(),
            }),
            committed.change_set,
            committed.tables,
        ))
    }

    /// Every set of terms, by name, each with what it means for a document dated today.
    pub fn terms_view(&self) -> Result<TermsListView, AppError> {
        let read = self.store.read();
        let today = self.local_today();
        let mut terms = Vec::new();
        for row in read.terms_list()? {
            let rules = terms_of(&row);
            terms.push(TermsView {
                id: row.id.to_string(),
                terms: TermsInput {
                    name: row.name.clone(),
                    kind: rules.kind.into(),
                    due: row.due,
                    cutoff: row.cutoff,
                    discount_days: row.discount_days,
                    discount: percent_text(row.discount),
                    active: row.active,
                },
                example_date: today.to_string(),
                example_due: rules.due_on(today).to_string(),
                example_discount: rules.discount_until(today).map(|date| date.to_string()),
                in_use: read.terms_uses(row.id)? > 0,
            });
        }
        Ok(TermsListView {
            terms,
            default_terms: read
                .business()?
                .and_then(|row| row.terms)
                .map(|id| id.to_string()),
        })
    }
}
