//! Keeping documents: how long each kind is kept, replacing a document with a newer version,
//! and removing for good the originals no document holds.
//!
//! A keeping period guards against deleting a filed document too soon, by accident. A
//! document waiting to be reviewed is not yet part of the books, so it can always go; and so
//! one a period holds never goes back to review, whether sent there or left linked to nothing
//! when its transaction is deleted.
//! Removing an original cannot be undone, and Undo does not go back past it: what came
//! before might bring back a document whose file is gone.

use std::collections::{HashMap, HashSet};

use grev_docs::cache::Cache;
use grev_domain::{Date, DocumentId, DocumentLinkId, RemovedOriginalId, RetentionRuleId};
use grev_store::{
    DocumentKind as StoredKind, DocumentRow, DocumentState as Stored, DocumentTarget,
    RemovedOriginalRow, RetentionRule, StoreError,
};
use jiff::tz::TimeZone;

use crate::api::{
    CommandResult, CountedFrom, Created, DocumentSpaceView, KeepingView, KindKeepingView,
    LooseOriginalView, LooseOriginalsView, PastDocumentView, RemoveOriginals, RemovedOriginals,
    SetRetention, SpaceView, SupersedeDocument,
};
use crate::app::{App, Done, commands};
use crate::documents::{accept, display_title};
use crate::error::AppError;
use crate::history::{image, text};

/// The most documents past their period one answer lists.
const MOST_PAST: usize = 500;

/// The longest keeping period, in years.
const LONGEST: u32 = 100;

/// The day a document goes by, in lists and for its keeping period: the date on it, or else the
/// day it was added in `zone`, where the person is.
pub(crate) fn dated(row: &DocumentRow, zone: &TimeZone) -> Date {
    row.issued_on
        .unwrap_or_else(|| zone.to_datetime(row.added_at).date())
}

/// The first day a document dated `dated` may be deleted under `rule`.
pub(crate) fn may_go_on(dated: Date, rule: &RetentionRule) -> Date {
    let years = i16::try_from(rule.years).unwrap_or(i16::MAX);
    let year = dated.year().saturating_add(years);
    match rule.counted_from {
        grev_store::CountedFrom::Date => Date::new(year, dated.month(), dated.day())
            // The 29th of February in a year without one: the 1st of March after it.
            .or_else(|_| Date::new(year, 3, 1))
            .unwrap_or(Date::MAX),
        grev_store::CountedFrom::YearEnd => {
            Date::new(year.saturating_add(1), 1, 1).unwrap_or(Date::MAX)
        }
    }
}

/// The keeping periods set, by kind.
pub(crate) struct Periods {
    rules: HashMap<StoredKind, RetentionRule>,
    zone: TimeZone,
}

impl Periods {
    pub(crate) fn load(app: &App) -> Result<Self, AppError> {
        Ok(Self {
            rules: app
                .store
                .read()
                .retention_rules()?
                .into_iter()
                .map(|rule| (rule.kind, rule))
                .collect(),
            zone: app.environment.time_zone(),
        })
    }

    /// The first day a document may go, where its kind has a period and it is part of the
    /// books: a document waiting to be reviewed is held by none.
    pub(crate) fn end(&self, row: &DocumentRow) -> Option<Date> {
        if row.state == Stored::Waiting {
            return None;
        }
        self.rules
            .get(&row.kind)
            .map(|rule| may_go_on(dated(row, &self.zone), rule))
    }

    /// The first day a document may go, while its period still holds it on `today`.
    pub(crate) fn holds(&self, row: &DocumentRow, today: Date) -> Option<Date> {
        self.end(row).filter(|end| today < *end)
    }
}

/// Bytes as whole kilobytes, rounded up, so that something is never shown as nothing.
pub(crate) fn kilobytes(bytes: u64) -> u32 {
    u32::try_from(bytes.div_ceil(1024)).unwrap_or(u32::MAX)
}

fn count(value: usize) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}

impl App {
    pub(crate) fn set_retention(&mut self, request: &SetRetention) -> Result<Done, AppError> {
        let kind = StoredKind::from(request.kind);
        if let Some(years) = request.years
            && !(1..=LONGEST).contains(&years)
        {
            return Err(AppError::RetentionYears { years });
        }
        let rule = request.years.map(|years| RetentionRule {
            id: RetentionRuleId::from_uuid(self.environment.new_uuid()),
            kind,
            years,
            counted_from: request.counted_from.into(),
        });
        let new = self.change(commands::RETENTION_SET, kind.as_str());
        let committed = self.store.write(&new, |writer| match &rule {
            Some(rule) => writer.set_retention_rule(rule),
            None => writer.delete_retention_rule(kind).map(|_| ()),
        })?;
        Ok((
            CommandResult::RetentionSet(request.clone()),
            committed.change_set,
            committed.tables,
        ))
    }

    /// Refuses to delete documents a keeping period still holds, or to send them back to
    /// review, naming the first of them.
    pub(crate) fn check_retention(
        &self,
        rows: &[DocumentRow],
        returning: bool,
    ) -> Result<(), AppError> {
        let periods = Periods::load(self)?;
        let today = self.local_today();
        let held: Vec<(&DocumentRow, Date)> = rows
            .iter()
            .filter_map(|row| periods.holds(row, today).map(|end| (row, end)))
            .collect();
        match held.first() {
            Some((row, end)) => Err(AppError::DocumentRetained {
                title: display_title(row),
                date: end.to_string(),
                count: count(held.len()),
                returning,
            }),
            None => Ok(()),
        }
    }

    /// Of these documents, those a keeping period holds today.
    pub(crate) fn held(&self, rows: &[DocumentRow]) -> Result<HashSet<DocumentId>, AppError> {
        let periods = Periods::load(self)?;
        let today = self.local_today();
        Ok(rows
            .iter()
            .filter(|row| periods.holds(row, today).is_some())
            .map(|row| row.id)
            .collect())
    }

    pub(crate) fn supersede_document(
        &mut self,
        request: &SupersedeDocument,
    ) -> Result<Done, AppError> {
        let old = self.document_row(&request.id)?;
        self.refuse_kept(old.id)?;
        if old.state == Stored::Superseded {
            return Err(AppError::DocumentSuperseded {
                title: display_title(&old),
            });
        }
        let file_name = request.file.file_name.trim().to_owned();
        let accepted =
            accept(&file_name, &request.file.content).map_err(|code| AppError::FileRefused {
                code,
                file_name: file_name.clone(),
            })?;
        if let Some(existing) = self.store.read().document_with_hash(&accepted.hash)? {
            return Err(AppError::DocumentDuplicate {
                title: display_title(&existing),
            });
        }
        self.store
            .originals()
            .keep(&accepted.hash, accepted.media_type, &accepted.bytes)?;

        let new = self.change(commands::DOCUMENT_SUPERSEDE, &display_title(&old));
        // The newer version says what the older one said, until a person says otherwise, and
        // stands where it stood.
        let newer = DocumentRow {
            id: DocumentId::from_uuid(self.environment.new_uuid()),
            file_name,
            media_type: accepted.media_type.to_owned(),
            size: accepted.bytes.len() as u64,
            hash: accepted.hash,
            origin: request.origin.into(),
            added_at: new.stamp.at,
            added_by: self.identity.actor.clone(),
            superseded_by: None,
            ..old.clone()
        };
        let mut older = old.clone();
        older.state = Stored::Superseded;
        older.superseded_by = Some(newer.id);
        let targets = self.store.read().document_targets(old.id)?;
        let links: Vec<DocumentLinkId> = targets
            .iter()
            .map(|_| DocumentLinkId::from_uuid(self.environment.new_uuid()))
            .collect();
        let committed = self.store.write(&new, |writer| {
            writer.insert_document(&newer)?;
            for (target, link) in targets.iter().zip(&links) {
                match *target {
                    DocumentTarget::Transaction(transaction) => {
                        writer.unlink_document(old.id, transaction)?;
                        writer.link_document(*link, newer.id, transaction)?;
                    }
                    DocumentTarget::Statement(statement) => {
                        writer.set_statement_document(statement, Some(newer.id))?;
                    }
                    DocumentTarget::Reconciliation(reconciliation) => {
                        writer.set_reconciliation_document(reconciliation, Some(newer.id))?;
                    }
                }
            }
            writer.update_document(&older)
        })?;
        self.queue_unread(std::slice::from_ref(&newer));
        Ok((
            CommandResult::DocumentSuperseded(Created {
                id: newer.id.to_string(),
            }),
            committed.change_set,
            committed.tables,
        ))
    }

    pub(crate) fn remove_originals(&mut self, request: &RemoveOriginals) -> Result<Done, AppError> {
        let sizes: HashMap<String, u64> = self
            .store
            .originals()
            .list()?
            .into_iter()
            .map(|file| (file.hash, file.size))
            .collect();
        let mut going: Vec<(String, u64)> = Vec::new();
        for hash in &request.hashes {
            let hash = hash.trim();
            if let Some(row) = self.store.read().document_with_hash(hash)? {
                return Err(AppError::OriginalInUse {
                    title: display_title(&row),
                });
            }
            // One already gone has nothing left to remove.
            if let Some(size) = sizes.get(hash)
                && !going.iter().any(|(seen, _)| seen == hash)
            {
                going.push((hash.to_owned(), *size));
            }
        }
        if going.is_empty() {
            let nothing = RemovedOriginals {
                count: 0,
                kilobytes: 0,
                failed: Vec::new(),
            };
            return Ok((CommandResult::OriginalsRemoved(nothing), None, Vec::new()));
        }

        let wanted: HashSet<String> = going.iter().map(|(hash, _)| hash.clone()).collect();
        let known = self.store.read().last_known_documents(&wanted)?;
        let stamp = self.stamp();
        let rows: Vec<RemovedOriginalRow> = going
            .iter()
            .map(|(hash, size)| {
                let last = known.get(hash).map(|last| image(Some(&last.image)));
                let said = |column: &str| {
                    last.as_ref()
                        .map(|last| text(last, column))
                        .filter(|value| !value.is_empty())
                };
                RemovedOriginalRow {
                    id: RemovedOriginalId::from_uuid(self.environment.new_uuid()),
                    hash: hash.clone(),
                    media_type: said("media_type")
                        .unwrap_or_else(|| "application/octet-stream".to_owned()),
                    size: *size,
                    file_name: said("file_name").unwrap_or_default(),
                    removed_at: stamp.at,
                    removed_by: self.identity.actor.clone(),
                }
            })
            .collect();
        // One is named by its file, or where the history knows none, by its hash's start.
        let (command, detail) = match rows.as_slice() {
            [only] if only.file_name.is_empty() => (
                commands::DOCUMENT_REMOVE_ORIGINAL,
                only.hash[..12].to_owned(),
            ),
            [only] => (commands::DOCUMENT_REMOVE_ORIGINAL, only.file_name.clone()),
            many => (commands::DOCUMENT_REMOVE_ORIGINALS, many.len().to_string()),
        };
        let new = grev_store::NewChangeSet {
            stamp,
            command: command.to_owned(),
            detail,
        };
        let committed = self.store.write(&new, |writer| {
            for row in &rows {
                writer.insert_removed_original(row)?;
            }
            Ok::<_, StoreError>(())
        })?;

        // The files go once the book has recorded that they go, and what reading found with
        // them. A file that will not go stays listed, to be removed again.
        let (mut removed, mut freed, mut failed) = (0, 0, Vec::new());
        for row in &rows {
            match self.store.originals().remove(&row.hash) {
                Ok(bytes) => {
                    removed += 1;
                    freed += bytes;
                }
                Err(_) => failed.push(row.hash.clone()),
            }
            let _ = self.with_cache(|cache| cache.remove(&row.hash));
        }
        Ok((
            CommandResult::OriginalsRemoved(RemovedOriginals {
                count: removed,
                kilobytes: kilobytes(freed),
                failed,
            }),
            committed.change_set,
            committed.tables,
        ))
    }

    // -----------------------------------------------------------------------------------
    // Queries
    // -----------------------------------------------------------------------------------

    /// How long each kind of document is kept, and the documents past their period.
    pub fn keeping_view(&self) -> Result<KeepingView, AppError> {
        let rows = self.store.read().documents()?;
        let periods = Periods::load(self)?;
        let today = self.local_today();

        let mut kinds: Vec<KindKeepingView> = StoredKind::ALL
            .iter()
            .map(|kind| {
                let rule = periods.rules.get(kind);
                KindKeepingView {
                    kind: (*kind).into(),
                    years: rule.map(|rule| rule.years),
                    counted_from: rule
                        .map_or(CountedFrom::YearEnd, |rule| rule.counted_from.into()),
                    kept: 0,
                    past: 0,
                }
            })
            .collect();
        let mut past: Vec<(&DocumentRow, Date)> = Vec::new();
        for row in &rows {
            let Some(end) = periods.end(row) else {
                continue;
            };
            let Some(place) = StoredKind::ALL.iter().position(|kind| *kind == row.kind) else {
                continue;
            };
            if today < end {
                kinds[place].kept += 1;
            } else {
                kinds[place].past += 1;
                past.push((row, end));
            }
        }
        past.sort_by(|(a, a_end), (b, b_end)| a_end.cmp(b_end).then(a.id.cmp(&b.id)));
        let past_count = count(past.len());
        let past = past
            .into_iter()
            .take(MOST_PAST)
            .map(|(row, end)| PastDocumentView {
                id: row.id.to_string(),
                title: display_title(row),
                kind: row.kind.into(),
                state: row.state.into(),
                dated: dated(row, &periods.zone).to_string(),
                may_go_on: end.to_string(),
            })
            .collect();

        Ok(KeepingView {
            kinds,
            past,
            past_count,
            today: today.to_string(),
        })
    }

    /// The room documents take: every original, those no document holds, and the cache. It
    /// looks at every file in both folders, so it takes a while for a book of many documents.
    pub fn document_space_view(&self) -> Result<DocumentSpaceView, AppError> {
        let rows = self.store.read().documents()?;
        let held: HashSet<&str> = rows.iter().map(|row| row.hash.as_str()).collect();
        let (mut all, mut loose) = ((0, 0_u64), (0, 0_u64));
        for file in self.store.originals().list()? {
            all = (all.0 + 1, all.1 + file.size);
            if !held.contains(file.hash.as_str()) {
                loose = (loose.0 + 1, loose.1 + file.size);
            }
        }
        let space = |(files, bytes): (usize, u64)| SpaceView {
            count: count(files),
            kilobytes: kilobytes(bytes),
        };
        Ok(DocumentSpaceView {
            originals: space(all),
            loose: space(loose),
            cache_kilobytes: kilobytes(Cache::size(&self.cache_place)),
        })
    }

    /// The originals no document in the book holds, each with what the history last knew of
    /// the document that held it.
    pub fn loose_originals_view(&self) -> Result<LooseOriginalsView, AppError> {
        let held: HashSet<String> = self
            .store
            .read()
            .documents()?
            .into_iter()
            .map(|row| row.hash)
            .collect();
        let files: Vec<_> = self
            .store
            .originals()
            .list()?
            .into_iter()
            .filter(|file| !held.contains(&file.hash))
            .collect();
        let wanted: HashSet<String> = files.iter().map(|file| file.hash.clone()).collect();
        let known = self.store.read().last_known_documents(&wanted)?;
        let mut originals: Vec<LooseOriginalView> = files
            .into_iter()
            .map(|file| {
                let last = known.get(&file.hash);
                let record = image(last.map(|last| last.image.as_str()));
                let optional = |column: &str| Some(text(&record, column)).filter(|v| !v.is_empty());
                LooseOriginalView {
                    size: u32::try_from(file.size).unwrap_or(u32::MAX),
                    file_name: text(&record, "file_name"),
                    title: text(&record, "title"),
                    kind: optional("kind")
                        .and_then(|kind| StoredKind::from_stored(&kind))
                        .map(Into::into),
                    supplier: text(&record, "supplier"),
                    issued_on: optional("issued_on"),
                    left_at: last.filter(|last| last.gone).map(|last| last.at.clone()),
                    hash: file.hash,
                }
            })
            .collect();
        originals.sort_by(|a, b| {
            b.left_at
                .cmp(&a.left_at)
                .then_with(|| a.file_name.cmp(&b.file_name))
                .then_with(|| a.hash.cmp(&b.hash))
        });
        Ok(LooseOriginalsView { originals })
    }

    /// The first day a document may go, while a keeping period holds it.
    pub(crate) fn kept_until(&self, row: &DocumentRow) -> Result<Option<Date>, AppError> {
        Ok(Periods::load(self)?.holds(row, self.local_today()))
    }
}
