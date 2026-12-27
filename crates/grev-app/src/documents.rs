//! Documents: keeping files with the book, the record of each, and what each is linked to.
//!
//! A file is kept as its original, unchanged, in the book's documents folder, under the hash
//! of its content, before its record joins the book in a change set like any other. The same
//! content offered twice is caught by that hash. Deleting a document removes its record and
//! its links, and leaves the original, so that undo and redo always find it.

use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use grev_docs::sniff;
use grev_domain::{
    Amount, CommodityId, Date, DocumentId, DocumentLinkId, ReconcileState, ReconciliationId, Scale,
    TransactionId,
};
use grev_store::{
    ChangeOp, DocumentRow, DocumentState as Stored, DocumentTarget, Found, StoreError, Writer,
    hash_of,
};
use jiff::tz::TimeZone;
use serde_json::{Map, Value};

use crate::accounts::AccountIndex;
use crate::actions::{parse_date, tidy};
use crate::api::{
    AddDocuments, AddedDocuments, ChangeSetView, CommandResult, CommodityView, Counted, Created,
    DocumentChange, DocumentHistoryEntry, DocumentHistoryView, DocumentIds, DocumentLink,
    DocumentLinkView, DocumentOriginalView, DocumentRowView, DocumentSummary, DocumentTargetRef,
    DocumentView, DocumentsQuery, DocumentsView, DuplicateDocument, EditDocument, FieldChange,
    LinkedReconciliation, LinkedStatement, LinkedTransaction, RefusedFile, TargetId,
};
use crate::app::{App, Done, commands};
use crate::document_proposals::Glance;
use crate::error::AppError;
use crate::filter::{Candidate, DocumentFacts, Filter, Language};
use crate::history::{image, text};
use crate::keeping::dated;

/// The largest file kept as a document. The same as for a statement.
pub(crate) const LARGEST_DOCUMENT: usize = 32 * 1024 * 1024;

/// The most rows one documents query returns.
const MAX_ROWS: u32 = 500;

/// Something a document can be linked to, found in the book.
#[derive(Clone, Copy)]
enum Target {
    Transaction(TransactionId),
    Reconciliation(ReconciliationId),
}

/// What a person sees a document called: its title, or its file's name where it has none.
pub(crate) fn display_title(row: &DocumentRow) -> String {
    if row.title.trim().is_empty() {
        row.file_name.clone()
    } else {
        row.title.clone()
    }
}

pub(crate) fn summary(row: &DocumentRow) -> DocumentSummary {
    DocumentSummary {
        id: row.id.to_string(),
        title: display_title(row),
        kind: row.kind.into(),
        state: row.state.into(),
        media_type: row.media_type.clone(),
    }
}

/// The details of a document a person gives: what kind of paper it is and what it says.
pub(crate) struct Details {
    pub(crate) kind: crate::api::DocumentKind,
    pub(crate) issued_on: Option<String>,
    pub(crate) due_on: Option<String>,
    pub(crate) supplier: String,
    pub(crate) number: Option<String>,
    /// An ISO code; without one, amounts are in the record's currency, or else the book's.
    pub(crate) currency: Option<String>,
    pub(crate) total: Option<String>,
    pub(crate) tax: Option<String>,
}

/// A file decoded, checked and named by its hash, ready to be kept.
pub(crate) struct Accepted {
    pub(crate) bytes: Vec<u8>,
    pub(crate) hash: String,
    pub(crate) media_type: &'static str,
}

/// Decodes and checks a file offered as a document. The error is the code for why not.
pub(crate) fn accept(file_name: &str, content: &str) -> Result<Accepted, &'static str> {
    let bytes = STANDARD
        .decode(content.trim())
        .map_err(|_| "document.not_base64")?;
    if bytes.is_empty() {
        return Err("document.empty");
    }
    if bytes.len() > LARGEST_DOCUMENT {
        return Err("document.too_large");
    }
    let file_type = sniff(&bytes, file_name).ok_or("document.unsupported")?;
    Ok(Accepted {
        hash: hash_of(&bytes),
        media_type: file_type.media_type(),
        bytes,
    })
}

impl App {
    pub(crate) fn add_documents(&mut self, request: AddDocuments) -> Result<Done, AppError> {
        let target = request
            .link
            .as_ref()
            .map(|link| self.resolve_target(link))
            .transpose()?;
        let state = if target.is_some() {
            Stored::Filed
        } else {
            Stored::Waiting
        };
        let kind = match (request.kind, target) {
            (Some(kind), _) => kind.into(),
            (None, Some(Target::Reconciliation(_))) => grev_store::DocumentKind::Statement,
            (None, _) => grev_store::DocumentKind::Other,
        };

        let mut rows: Vec<DocumentRow> = Vec::new();
        let mut duplicates = Vec::new();
        let mut refused = Vec::new();
        for file in &request.files {
            let file_name = file.file_name.trim().to_owned();
            let accepted = match accept(&file_name, &file.content) {
                Ok(accepted) => accepted,
                Err(code) => {
                    refused.push(RefusedFile {
                        file_name,
                        code: code.to_owned(),
                    });
                    continue;
                }
            };
            let earlier = match self.store.read().document_with_hash(&accepted.hash)? {
                Some(existing) => Some(existing),
                None => rows.iter().find(|row| row.hash == accepted.hash).cloned(),
            };
            if let Some(existing) = earlier {
                // Where the document's own file has gone missing, this is the way to mend it.
                let put_back = self.store.originals().put_back(
                    &accepted.hash,
                    accepted.media_type,
                    &accepted.bytes,
                )?;
                duplicates.push(DuplicateDocument {
                    file_name,
                    id: existing.id.to_string(),
                    title: display_title(&existing),
                    added_at: existing.added_at.to_string(),
                    put_back,
                });
                continue;
            }
            self.store
                .originals()
                .keep(&accepted.hash, accepted.media_type, &accepted.bytes)?;
            rows.push(DocumentRow {
                id: DocumentId::from_uuid(self.environment.new_uuid()),
                kind,
                state,
                title: String::new(),
                file_name,
                media_type: accepted.media_type.to_owned(),
                size: accepted.bytes.len() as u64,
                hash: accepted.hash,
                issued_on: None,
                due_on: None,
                supplier: String::new(),
                number: None,
                currency: None,
                total: None,
                tax: None,
                notes: String::new(),
                origin: request.origin.into(),
                // Set from the change set's own moment below.
                added_at: jiff::Timestamp::UNIX_EPOCH,
                added_by: self.identity.actor.clone(),
                superseded_by: None,
            });
        }
        if rows.len() > 1 && matches!(target, Some(Target::Reconciliation(_))) {
            return Err(AppError::OneStatementPerReconciliation);
        }

        let result = |rows: &[DocumentRow], duplicates, refused| {
            CommandResult::DocumentsAdded(AddedDocuments {
                added: rows.iter().map(|row| row.id.to_string()).collect(),
                duplicates,
                refused,
            })
        };
        if rows.is_empty() {
            return Ok((result(&rows, duplicates, refused), None, Vec::new()));
        }
        let new = match rows.as_slice() {
            [only] => self.change(commands::DOCUMENT_ADD, &display_title(only)),
            many => self.change(commands::DOCUMENT_ADD_MANY, &many.len().to_string()),
        };
        for row in &mut rows {
            row.added_at = new.stamp.at;
        }
        let links: Vec<DocumentLinkId> = rows
            .iter()
            .map(|_| DocumentLinkId::from_uuid(self.environment.new_uuid()))
            .collect();
        let committed = self.store.write(&new, |writer| {
            for (row, link) in rows.iter().zip(&links) {
                writer.insert_document(row)?;
                if let Some(target) = target {
                    link_in(writer, *link, row.id, target)?;
                }
            }
            Ok::<_, StoreError>(())
        })?;
        self.queue_unread(&rows);
        Ok((
            result(&rows, duplicates, refused),
            committed.change_set,
            committed.tables,
        ))
    }

    pub(crate) fn edit_document(&mut self, request: EditDocument) -> Result<Done, AppError> {
        let mut row = self.document_row(&request.id)?;
        self.set_details(
            &mut row,
            Details {
                kind: request.kind,
                issued_on: request.issued_on,
                due_on: request.due_on,
                supplier: request.supplier,
                number: request.number,
                currency: request.currency,
                total: request.total,
                tax: request.tax,
            },
        )?;
        row.title = request.title.trim().to_owned();
        row.notes = request.notes.trim().to_owned();

        let new = self.change(commands::DOCUMENT_EDIT, &display_title(&row));
        let committed = self
            .store
            .write(&new, |writer| writer.update_document(&row))?;
        Ok((
            CommandResult::DocumentEdited(Created {
                id: row.id.to_string(),
            }),
            committed.change_set,
            committed.tables,
        ))
    }

    /// Writes the details a person gave into a document's record, checked: dates as
    /// YYYY-MM-DD, amounts in the currency given, or the record's, or the book's.
    pub(crate) fn set_details(
        &self,
        row: &mut DocumentRow,
        details: Details,
    ) -> Result<(), AppError> {
        let book = self.book()?;
        let index = AccountIndex::load(self.store.read())?;

        let total = tidy(details.total);
        let tax = tidy(details.tax);
        let currency = match tidy(details.currency) {
            Some(code) => Some(
                self.find_commodity(&code)?
                    .ok_or(AppError::CommodityNotFound { code })?,
            ),
            None if total.is_some() || tax.is_some() => Some(
                index
                    .commodity(row.currency.unwrap_or(book.base_currency))?
                    .clone(),
            ),
            None => None,
        };
        let scale = currency
            .as_ref()
            .map_or(grev_domain::Scale::ZERO, |currency| currency.scale);
        let amount = |text: Option<String>| -> Result<Option<Amount>, AppError> {
            text.map(|text| Amount::parse_decimal(&text, scale).map_err(AppError::from))
                .transpose()
        };

        row.kind = details.kind.into();
        row.issued_on = tidy(details.issued_on)
            .map(|text| parse_date(&text))
            .transpose()?;
        row.due_on = tidy(details.due_on)
            .map(|text| parse_date(&text))
            .transpose()?;
        row.supplier = details.supplier.trim().to_owned();
        row.number = tidy(details.number);
        row.total = amount(total)?;
        row.tax = amount(tax)?;
        row.currency = currency.map(|currency| currency.id);
        Ok(())
    }

    pub(crate) fn link_document(&mut self, request: &DocumentLink) -> Result<Done, AppError> {
        let row = self.document_row(&request.document)?;
        let target = self.resolve_target(&request.target)?;
        let link = DocumentLinkId::from_uuid(self.environment.new_uuid());
        let new = self.change(commands::DOCUMENT_LINK, &display_title(&row));
        let committed = self.store.write(&new, |writer| {
            link_in(writer, link, row.id, target)?;
            if row.state == Stored::Waiting {
                writer.set_document_state(row.id, Stored::Filed)?;
            }
            Ok::<_, StoreError>(())
        })?;
        Ok((
            CommandResult::DocumentLinked(Created {
                id: row.id.to_string(),
            }),
            committed.change_set,
            committed.tables,
        ))
    }

    pub(crate) fn unlink_document(&mut self, request: &DocumentLink) -> Result<Done, AppError> {
        let row = self.document_row(&request.document)?;
        self.refuse_kept(row.id)?;
        let target = self.resolve_target(&request.target)?;
        let keeps = match target {
            Target::Reconciliation(id) => self
                .store
                .read()
                .reconciliation(id)?
                .is_some_and(|reconciliation| reconciliation.document_id == Some(row.id)),
            Target::Transaction(_) => true,
        };
        let new = self.change(commands::DOCUMENT_UNLINK, &display_title(&row));
        let committed = self.store.write(&new, |writer| {
            match target {
                Target::Transaction(transaction) => {
                    writer.unlink_document(row.id, transaction)?;
                }
                Target::Reconciliation(id) if keeps => {
                    writer.set_reconciliation_document(id, None)?;
                }
                Target::Reconciliation(_) => {}
            }
            Ok::<_, StoreError>(())
        })?;
        Ok((
            CommandResult::DocumentUnlinked(Created {
                id: row.id.to_string(),
            }),
            committed.change_set,
            committed.tables,
        ))
    }

    /// Moves documents that stand `from` to stand `to`; others are left as they are.
    fn move_documents(
        &mut self,
        request: &DocumentIds,
        from: Stored,
        to: Stored,
        codes: (&str, &str),
    ) -> Result<(Vec<DocumentRow>, Done), AppError> {
        let rows = self.document_rows(&request.ids)?;
        let moving: Vec<DocumentRow> = rows.into_iter().filter(|row| row.state == from).collect();
        let new = match moving.as_slice() {
            [only] => self.change(codes.0, &display_title(only)),
            many => self.change(codes.1, &many.len().to_string()),
        };
        let committed = self.store.write(&new, |writer| {
            for row in &moving {
                writer.set_document_state(row.id, to)?;
            }
            Ok::<_, StoreError>(())
        })?;
        let count = Counted {
            count: u32::try_from(moving.len()).unwrap_or(u32::MAX),
        };
        let result = if to == Stored::Filed {
            CommandResult::DocumentsFiled(count)
        } else {
            CommandResult::DocumentsReturned(count)
        };
        Ok((moving, (result, committed.change_set, committed.tables)))
    }

    pub(crate) fn file_documents(&mut self, request: &DocumentIds) -> Result<Done, AppError> {
        let codes = (commands::DOCUMENT_FILE, commands::DOCUMENT_FILE_MANY);
        Ok(self
            .move_documents(request, Stored::Waiting, Stored::Filed, codes)?
            .1)
    }

    pub(crate) fn return_documents(&mut self, request: &DocumentIds) -> Result<Done, AppError> {
        // Back in review, a document could be deleted or entered again: one a keeping period
        // holds, or that a bill was entered from, stays filed.
        let filed: Vec<DocumentRow> = self
            .document_rows(&request.ids)?
            .into_iter()
            .filter(|row| row.state == Stored::Filed)
            .collect();
        for row in &filed {
            self.refuse_kept(row.id)?;
        }
        self.check_retention(&filed, true)?;
        let codes = (commands::DOCUMENT_RETURN, commands::DOCUMENT_RETURN_MANY);
        Ok(self
            .move_documents(request, Stored::Filed, Stored::Waiting, codes)?
            .1)
    }

    pub(crate) fn delete_documents(&mut self, request: &DocumentIds) -> Result<Done, AppError> {
        let rows = self.document_rows(&request.ids)?;
        for row in &rows {
            self.refuse_kept(row.id)?;
        }
        self.check_retention(&rows, false)?;
        let new = match rows.as_slice() {
            [only] => self.change(commands::DOCUMENT_DELETE, &display_title(only)),
            many => self.change(commands::DOCUMENT_DELETE_MANY, &many.len().to_string()),
        };
        let handovers = self.handovers(&rows)?;
        let committed = self.store.write(&new, |writer| {
            for row in &rows {
                if let Some(handover) = handovers.get(&row.id) {
                    hand_back(writer, handover)?;
                }
                writer.delete_document(row.id)?;
                // The version it replaced stands where it stood, unless a keeping period holds it.
                if let Some(handover) = handovers.get(&row.id)
                    && row.state == Stored::Waiting
                    && !handover.older_held
                {
                    writer.set_document_state(handover.older, Stored::Waiting)?;
                }
            }
            Ok::<_, StoreError>(())
        })?;
        Ok((
            CommandResult::DocumentsDeleted(Counted {
                count: u32::try_from(rows.len()).unwrap_or(u32::MAX),
            }),
            committed.change_set,
            committed.tables,
        ))
    }

    /// For each newer version about to be deleted, the version it replaced, which takes its
    /// place and its links back. Where it replaced several, the one added last does; one that
    /// is going too takes nothing.
    fn handovers(&self, rows: &[DocumentRow]) -> Result<HashMap<DocumentId, Handover>, AppError> {
        let going: HashSet<DocumentId> = rows.iter().map(|row| row.id).collect();
        let read = self.store.read();
        let all = read.documents()?;
        let held = self.held(&all)?;
        let mut handovers = HashMap::new();
        for row in rows {
            let older = all
                .iter()
                .filter(|other| other.superseded_by == Some(row.id) && !going.contains(&other.id))
                .max_by_key(|other| (other.added_at, other.id));
            if let Some(older) = older {
                let targets = read.document_targets(row.id)?;
                let links = targets
                    .iter()
                    .map(|_| DocumentLinkId::from_uuid(self.environment.new_uuid()))
                    .collect();
                handovers.insert(
                    row.id,
                    Handover {
                        older: older.id,
                        older_held: held.contains(&older.id),
                        targets,
                        links,
                    },
                );
            }
        }
        Ok(handovers)
    }

    // -----------------------------------------------------------------------------------
    // Queries
    // -----------------------------------------------------------------------------------

    /// A window of the book's documents, newest first.
    pub fn documents_view(&self, query: &DocumentsQuery) -> Result<DocumentsView, AppError> {
        let book = self.book()?;
        let index = AccountIndex::load(self.store.read())?;
        let base = index.commodity(book.base_currency)?;
        let read = self.store.read();
        let all = self.documents_newest_first()?;
        let links = read.document_link_counts()?;
        let counts = read.document_counts()?;
        let zone = self.environment.time_zone();

        let filter = Filter::parse_in(Language::Documents, query.filter.trim(), base.scale);
        let found = self.found_in_text(&filter)?;
        let scales: HashMap<CommodityId, Scale> = index
            .currencies(book.base_currency)
            .into_iter()
            .map(|commodity| (commodity.id, commodity.scale))
            .collect();
        let state = query.state.map(Stored::from);
        let kind = query.kind.map(grev_store::DocumentKind::from);
        let kept: Vec<&DocumentRow> = self.with_review(query.locale.as_deref(), |cache| {
            let standing = query.review.map(|wanted| cache.standing(wanted));
            Ok(all
                .iter()
                .filter(|row| state.is_none_or(|state| row.state == state))
                .filter(|row| standing.as_ref().is_none_or(|ids| ids.contains(&row.id)))
                .filter(|row| {
                    if kind.is_none() && filter.is_empty() {
                        return true;
                    }
                    // A document waiting to be reviewed is found by what reading found, where
                    // its record does not yet say, as its row shows it.
                    let glance = cache.glance(row.id);
                    let shown = glance.as_ref().map_or(row.kind, |glance| glance.kind);
                    kind.is_none_or(|kind| shown == kind)
                        && (filter.is_empty() || {
                            let facts = Facts::of(
                                row,
                                glance.as_ref(),
                                &links,
                                &found,
                                |id| scales.get(&id).copied(),
                                base.scale,
                                &zone,
                            );
                            filter.matches(&facts.as_candidate())
                        })
                })
                .collect())
        })?;

        let start = (query.offset as usize).min(kept.len());
        let end = start
            .saturating_add(query.limit.min(MAX_ROWS) as usize)
            .min(kept.len());
        let window = &kept[start..end];
        let statuses = self.reading_statuses(window);
        let (glances, review) = self.with_review(query.locale.as_deref(), |cache| {
            let glances: Vec<Option<Glance>> =
                window.iter().map(|row| cache.glance(row.id)).collect();
            Ok((glances, cache.counts()))
        })?;
        let mut rows = Vec::with_capacity(end - start);
        for (position, ((row, reading), glance)) in
            window.iter().zip(statuses).zip(glances).enumerate()
        {
            // A document waiting to be reviewed says what reading found, where its record
            // does not yet say.
            let mut row = (*row).clone();
            let review = glance.as_ref().map(|glance| glance.status);
            if let Some(glance) = glance {
                row.kind = glance.kind;
                if row.supplier.is_empty() {
                    row.supplier = glance.supplier.unwrap_or_default();
                }
                row.issued_on = row.issued_on.or(glance.issued_on);
                if row.total.is_none()
                    && let Some((total, currency)) = glance.total
                {
                    row.total = Some(total);
                    row.currency = Some(currency);
                }
            }
            let row = &row;
            let currency = row.currency.map(|id| index.commodity(id)).transpose()?;
            rows.push(DocumentRowView {
                id: row.id.to_string(),
                index: count(start + position),
                kind: row.kind.into(),
                state: row.state.into(),
                title: display_title(row),
                file_name: row.file_name.clone(),
                media_type: row.media_type.clone(),
                size: u32::try_from(row.size).unwrap_or(u32::MAX),
                issued_on: row.issued_on.map(|date| date.to_string()),
                supplier: row.supplier.clone(),
                total: match (row.total, currency) {
                    (Some(total), Some(currency)) => Some(total.to_decimal(currency.scale)),
                    _ => None,
                },
                currency: currency.map(|currency| currency.code.clone()),
                links: links.get(&row.id).copied().unwrap_or_default(),
                added_at: row.added_at.to_string(),
                reading,
                review,
            });
        }
        Ok(DocumentsView {
            total_count: count(all.len()),
            match_count: count(kept.len()),
            offset: count(start),
            rows,
            waiting: count_i64(counts.waiting),
            filed: count_i64(counts.filed),
            superseded: count_i64(counts.superseded),
            ignored: filter.ignored,
            reading: self.reading_progress(),
            review,
        })
    }

    /// Which originals' read text holds each of a filter's words, by the word's place among
    /// them. A word full-text search cannot take finds nothing there, rather than failing
    /// the list.
    fn found_in_text(&self, filter: &Filter) -> Result<Vec<(usize, HashSet<String>)>, AppError> {
        let queries = filter.text_queries();
        if queries.is_empty() {
            return Ok(Vec::new());
        }
        self.with_cache(|cache| {
            Ok(queries
                .into_iter()
                .map(|(place, query)| {
                    let hashes = cache.matching(&query).unwrap_or_default();
                    (place, hashes.into_iter().collect())
                })
                .collect())
        })
    }

    /// One document in full, with what it is linked to.
    pub fn document_view(&self, id: &str) -> Result<DocumentView, AppError> {
        let row = self.document_row(id)?;
        let index = AccountIndex::load(self.store.read())?;
        let read = self.store.read();
        let currency = row.currency.map(|id| index.commodity(id)).transpose()?;
        let scale = currency.map_or(grev_domain::Scale::ZERO, |currency| currency.scale);

        let mut links = Vec::new();
        for target in read.document_targets(row.id)? {
            match target {
                DocumentTarget::Transaction(id) => {
                    if let Some(stored) = read.transaction(id)? {
                        links.push(DocumentLinkView::Transaction(linked_transaction(
                            &stored.transaction,
                            &index,
                        )?));
                    }
                }
                DocumentTarget::Statement(id) => {
                    if let Some(statement) = read.statement(id)? {
                        links.push(DocumentLinkView::Statement(LinkedStatement {
                            id: statement.id.to_string(),
                            account: index.account_ref(statement.account)?,
                            file_name: statement.file_name,
                            starts_on: statement.starts_on.map(|date| date.to_string()),
                            ends_on: statement.ends_on.map(|date| date.to_string()),
                        }));
                    }
                }
                DocumentTarget::Reconciliation(id) => {
                    if let Some(reconciliation) = read.reconciliation(id)? {
                        links.push(DocumentLinkView::Reconciliation(LinkedReconciliation {
                            id: reconciliation.id.to_string(),
                            account: index.account_ref(reconciliation.account)?,
                            statement_date: reconciliation.statement_date.to_string(),
                        }));
                    }
                }
            }
        }
        let superseded_by = row
            .superseded_by
            .map(|id| read.document(id))
            .transpose()?
            .flatten()
            .as_ref()
            .map(summary);
        let supersedes = self
            .documents_newest_first()?
            .iter()
            .filter(|other| other.superseded_by == Some(row.id))
            .map(summary)
            .collect();
        let original_present =
            self.store
                .originals()
                .check(&row.hash, &row.media_type, row.size)?
                == Found::Present;
        let reading = self.document_reading(&row);
        let kept_until = self.kept_until(&row)?.map(|date| date.to_string());
        let bill = read
            .invoice_from_document(row.id)?
            .map(|bill| crate::business::link_of(&index, &bill))
            .transpose()?;

        Ok(DocumentView {
            id: row.id.to_string(),
            kind: row.kind.into(),
            state: row.state.into(),
            title: row.title.clone(),
            file_name: row.file_name.clone(),
            media_type: row.media_type.clone(),
            size: u32::try_from(row.size).unwrap_or(u32::MAX),
            hash: row.hash.clone(),
            issued_on: row.issued_on.map(|date| date.to_string()),
            due_on: row.due_on.map(|date| date.to_string()),
            supplier: row.supplier.clone(),
            number: row.number.clone(),
            currency: currency.map(CommodityView::from),
            total: row.total.map(|total| total.to_decimal(scale)),
            tax: row.tax.map(|tax| tax.to_decimal(scale)),
            notes: row.notes.clone(),
            origin: row.origin.into(),
            added_at: row.added_at.to_string(),
            added_by: row.added_by.clone(),
            superseded_by,
            supersedes,
            links,
            original_present,
            kept_until,
            bill,
            reading,
        })
    }

    /// A document's original, to open or save.
    pub fn document_original(&self, id: &str) -> Result<DocumentOriginalView, AppError> {
        let row = self.document_row(id)?;
        let bytes = self
            .store
            .originals()
            .read(&row.hash, &row.media_type)
            .map_err(|_| AppError::OriginalMissing {
                title: display_title(&row),
            })?;
        Ok(DocumentOriginalView {
            file_name: row.file_name,
            media_type: row.media_type,
            content: STANDARD.encode(bytes),
        })
    }

    /// Where a document's original is kept on disk, for opening it in the system's own app.
    pub fn original_path(&self, id: &str) -> Result<std::path::PathBuf, AppError> {
        let row = self.document_row(id)?;
        let missing = || AppError::OriginalMissing {
            title: display_title(&row),
        };
        let path = self
            .store
            .originals()
            .path(&row.hash, &row.media_type)?
            .ok_or_else(missing)?;
        if self
            .store
            .originals()
            .check(&row.hash, &row.media_type, row.size)?
            != Found::Present
        {
            return Err(missing());
        }
        Ok(path)
    }

    /// Everything ever done to a document's record, oldest first.
    pub fn document_history_view(&self, id: &str) -> Result<DocumentHistoryView, AppError> {
        let id: DocumentId = id.trim().parse()?;
        let history = self
            .store
            .read()
            .subject_history(&format!("document:{id}"))?;
        if history.is_empty() {
            return Err(AppError::DocumentNotFound { id: id.to_string() });
        }
        let index = AccountIndex::load(self.store.read())?;
        let entries = history
            .iter()
            .map(|entry| {
                let mut changes = Vec::new();
                for change in &entry.changes {
                    let before = image(change.before.as_deref());
                    let after = image(change.after.as_deref());
                    match change.op {
                        ChangeOp::Insert => changes.push(DocumentChange::Added),
                        ChangeOp::Delete => changes.push(DocumentChange::Deleted),
                        ChangeOp::Update => describe_update(&before, &after, &index, &mut changes),
                    }
                }
                DocumentHistoryEntry {
                    change_set: ChangeSetView::from(&entry.set),
                    actor: entry.set.actor.clone(),
                    changes,
                }
            })
            .collect();
        Ok(DocumentHistoryView { entries })
    }

    // -----------------------------------------------------------------------------------
    // Shared
    // -----------------------------------------------------------------------------------

    /// Every document, newest first: by the date on it, or the day it was added where it has
    /// none, and those of one day by when they were added.
    pub(crate) fn documents_newest_first(&self) -> Result<Vec<DocumentRow>, AppError> {
        let zone = self.environment.time_zone();
        let mut rows = self.store.read().documents()?;
        rows.sort_by_cached_key(|row| Reverse((dated(row, &zone), row.added_at, row.id)));
        Ok(rows)
    }

    pub(crate) fn document_row(&self, id: &str) -> Result<DocumentRow, AppError> {
        let parsed: DocumentId = id.trim().parse()?;
        self.store
            .read()
            .document(parsed)?
            .ok_or_else(|| AppError::DocumentNotFound {
                id: id.trim().to_owned(),
            })
    }

    /// Documents by id, each once, in the order given.
    fn document_rows(&self, ids: &[String]) -> Result<Vec<DocumentRow>, AppError> {
        let mut seen = HashSet::new();
        let mut rows = Vec::new();
        for id in ids {
            let row = self.document_row(id)?;
            if seen.insert(row.id) {
                rows.push(row);
            }
        }
        Ok(rows)
    }

    fn resolve_target(&self, target: &DocumentTargetRef) -> Result<Target, AppError> {
        match target {
            DocumentTargetRef::Transaction(TargetId { id }) => {
                let parsed: TransactionId = id.trim().parse()?;
                if self.store.read().transaction(parsed)?.is_none() {
                    return Err(AppError::TransactionNotFound { id: id.clone() });
                }
                Ok(Target::Transaction(parsed))
            }
            DocumentTargetRef::Reconciliation(TargetId { id }) => {
                let parsed: ReconciliationId = id.trim().parse()?;
                if self.store.read().reconciliation(parsed)?.is_none() {
                    return Err(AppError::ReconciliationNotFound { id: id.clone() });
                }
                Ok(Target::Reconciliation(parsed))
            }
        }
    }
}

/// What a newer version gives back to the version it replaced as it is deleted.
struct Handover {
    older: DocumentId,
    /// Whether a keeping period holds the older version, which then stays filed.
    older_held: bool,
    targets: Vec<DocumentTarget>,
    /// A new link for each target that is a transaction.
    links: Vec<DocumentLinkId>,
}

/// Links the older version to everything the newer one is linked to, before the newer one
/// lets go of it all.
fn hand_back(writer: &Writer<'_>, handover: &Handover) -> Result<(), StoreError> {
    for (target, link) in handover.targets.iter().zip(&handover.links) {
        match *target {
            DocumentTarget::Transaction(transaction) => {
                writer.link_document(*link, handover.older, transaction)?;
            }
            DocumentTarget::Statement(statement) => {
                writer.set_statement_document(statement, Some(handover.older))?;
            }
            DocumentTarget::Reconciliation(reconciliation) => {
                writer.set_reconciliation_document(reconciliation, Some(handover.older))?;
            }
        }
    }
    Ok(())
}

/// Links a document within a write. A reconciliation keeps one statement, so a document
/// linked to one takes the place of any it kept before.
fn link_in(
    writer: &Writer<'_>,
    link: DocumentLinkId,
    document: DocumentId,
    target: Target,
) -> Result<(), StoreError> {
    match target {
        Target::Transaction(transaction) => {
            writer.link_document(link, document, transaction)?;
        }
        Target::Reconciliation(reconciliation) => {
            writer.set_reconciliation_document(reconciliation, Some(document))?;
        }
    }
    Ok(())
}

/// A transaction as a document's links show it.
pub(crate) fn linked_transaction(
    transaction: &grev_domain::Transaction,
    index: &AccountIndex,
) -> Result<LinkedTransaction, AppError> {
    let currency = index.commodity(transaction.currency)?;
    let moved: i64 = transaction
        .splits
        .iter()
        .map(|split| split.value.minor().max(0))
        .sum();
    let mut accounts: Vec<String> = Vec::new();
    for split in &transaction.splits {
        let path = index.path_of(split.account).unwrap_or_default().to_owned();
        if !accounts.contains(&path) {
            accounts.push(path);
        }
    }
    Ok(LinkedTransaction {
        id: transaction.id.to_string(),
        date: transaction.post_date.to_string(),
        description: transaction.description.clone(),
        amount: Amount::from_minor(moved).to_decimal(currency.scale),
        currency: CommodityView::from(currency),
        accounts,
    })
}

/// What a filter of documents looks at in one document, owned: its record, and for one
/// waiting to be reviewed, what reading found where the record does not yet say.
struct Facts {
    /// Everything a word may be found in, in lower case.
    text: String,
    supplier: String,
    /// The total's size, in the book's own currency's smallest unit.
    magnitude: i64,
    date: Date,
    links: u32,
    found: u64,
    kind: grev_store::DocumentKind,
    state: Stored,
}

impl Facts {
    fn of(
        row: &DocumentRow,
        glance: Option<&Glance>,
        links: &HashMap<DocumentId, u32>,
        found: &[(usize, HashSet<String>)],
        scale_of: impl Fn(CommodityId) -> Option<Scale>,
        base: Scale,
        zone: &TimeZone,
    ) -> Facts {
        let supplier = match glance {
            Some(glance) if row.supplier.is_empty() => glance.supplier.clone().unwrap_or_default(),
            _ => row.supplier.clone(),
        };
        let mut text = String::new();
        for part in [
            row.title.as_str(),
            supplier.as_str(),
            row.file_name.as_str(),
            row.number.as_deref().unwrap_or_default(),
            row.notes.as_str(),
        ] {
            text.push_str(part);
            text.push('\u{1f}');
        }
        let total = match (row.total, row.currency, glance) {
            (Some(total), Some(currency), _) => Some((total, currency)),
            (None, _, Some(glance)) => glance.total,
            _ => None,
        };
        let magnitude = total.map_or(0, |(total, currency)| {
            let scale = scale_of(currency).unwrap_or(base);
            rescale(total.minor().saturating_abs(), scale, base)
        });
        Facts {
            text: text.to_lowercase(),
            supplier: supplier.to_lowercase(),
            magnitude,
            date: row
                .issued_on
                .or_else(|| glance.and_then(|glance| glance.issued_on))
                .unwrap_or_else(|| dated(row, zone)),
            links: links.get(&row.id).copied().unwrap_or_default(),
            found: found
                .iter()
                .filter(|(_, hashes)| hashes.contains(&row.hash))
                .fold(0, |bits, (place, _)| bits | (1 << place)),
            kind: glance.map_or(row.kind, |glance| glance.kind),
            state: row.state,
        }
    }

    fn as_candidate(&self) -> Candidate<'_> {
        Candidate {
            text: &self.text,
            accounts: &[],
            magnitude: self.magnitude,
            direction: 0,
            date: self.date,
            state: ReconcileState::Unreconciled,
            links: self.links,
            closing: false,
            description: "",
            others: 0,
            contact: "",
            document: Some(DocumentFacts {
                kind: self.kind,
                state: self.state,
                supplier: &self.supplier,
            }),
            found: self.found,
        }
    }
}

/// An amount in one scale's smallest unit, in another's, so that a filter's amount, read in
/// the book's own currency, compares with a total in any other. Places a scale lacks are
/// dropped.
fn rescale(minor: i64, from: Scale, to: Scale) -> i64 {
    let (from, to) = (u32::from(from.places()), u32::from(to.places()));
    if to >= from {
        minor.saturating_mul(10_i64.saturating_pow(to - from))
    } else {
        minor / 10_i64.saturating_pow(from - to)
    }
}

/// The details of a document that its history follows, by column, with the name the
/// interface knows each by.
const DOCUMENT_FIELDS: &[(&str, &str)] = &[
    ("kind", "kind"),
    ("state", "state"),
    ("title", "title"),
    ("issued_on", "issuedOn"),
    ("due_on", "dueOn"),
    ("supplier", "supplier"),
    ("number", "number"),
    ("currency_id", "currency"),
    ("total", "total"),
    ("tax", "tax"),
    ("notes", "notes"),
    ("superseded_by", "supersededBy"),
];

fn describe_update(
    before: &Map<String, Value>,
    after: &Map<String, Value>,
    index: &AccountIndex,
    out: &mut Vec<DocumentChange>,
) {
    let currency = |row: &Map<String, Value>| {
        text(row, "currency_id")
            .parse()
            .ok()
            .and_then(|id| index.commodity(id).ok())
    };
    let (old_currency, new_currency) = (currency(before), currency(after));
    for (column, field) in DOCUMENT_FIELDS {
        let (old, new) = match *column {
            "currency_id" => (
                old_currency.map(|c| c.code.clone()).unwrap_or_default(),
                new_currency.map(|c| c.code.clone()).unwrap_or_default(),
            ),
            "total" | "tax" => (
                money(before, column, old_currency.map(|c| c.scale)),
                money(after, column, new_currency.map(|c| c.scale)),
            ),
            _ => (text(before, column), text(after, column)),
        };
        if old != new {
            out.push(DocumentChange::Field(FieldChange {
                field: (*field).to_owned(),
                before: old,
                after: new,
            }));
        }
    }
}

fn money(row: &Map<String, Value>, column: &str, scale: Option<grev_domain::Scale>) -> String {
    match (row.get(column).and_then(Value::as_i64), scale) {
        (Some(minor), Some(scale)) => Amount::from_minor(minor).to_decimal(scale),
        (Some(minor), None) => minor.to_string(),
        (None, _) => String::new(),
    }
}

/// Where a statement file's content was found to be, by the format the statement reader
/// read it as.
pub(crate) fn statement_media_type(format: grev_import::statement::Format) -> &'static str {
    use grev_import::statement::Format;
    match format {
        Format::Ofx => "application/x-ofx",
        Format::Qif => "application/x-qif",
        Format::Csv => "text/csv",
        Format::Camt => "application/xml",
        Format::Mt940 => "text/x-mt940",
    }
}

fn count(value: usize) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}

fn count_i64(value: i64) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}
