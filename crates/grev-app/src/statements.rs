//! Bringing in bank statements: reading a file, previewing what it holds, and importing its
//! new lines into the inbox; and the saved CSV layouts that read banks' files.
//!
//! A line already imported is left out. A line with the bank's own id is known by that id.
//! A line without one is known by its fingerprint: its date, amount and words, and its
//! place among identical lines in its file, so that two identical coffees on one day are
//! two lines, and the same file brought in again adds nothing.

use std::collections::{HashMap, HashSet};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use grev_domain::{Amount, CsvLayoutId, DocumentId, Scale, StatementId, StatementLineId};
use grev_import::statement::{
    self as reading, CsvLayout, Format, LineProblem, ReadOptions, Statement, StatementLine,
};
use grev_store::{
    CsvLayoutRow, DocumentKind, DocumentOrigin, DocumentRow, DocumentState, LineState,
    StatementLineRow, StatementRow, StoreError, Writer,
};

use crate::accounts::AccountIndex;
use crate::api::{
    BalanceCheck, CommandResult, Created, CsvPreview, CurrencyMismatch, DateChoice,
    ImportStatement, ImportedBefore, ImportedStatement, LayoutRef, LineProblemView, PreviewLine,
    PreviewStatement, PreviewStatus, SaveCsvLayout, SavedLayoutRef, SavedLayoutView, StatedBalance,
    StatementFile, StatementNote, StatementPart, StatementPreview, StatementReading, StatementView,
    StatementsView,
};
use crate::app::{App, Done, commands};
use crate::documents::statement_media_type;
use crate::error::AppError;
use crate::learn;

/// The document a statement's file is kept as.
enum StatementDocument {
    /// The book already has this content as a document, perhaps still waiting for review.
    Existing { id: DocumentId, waiting: bool },
    /// A new document, its original already kept.
    New(Box<DocumentRow>),
}

impl StatementDocument {
    /// Writes what it takes for the statement to keep this document, and gives its id.
    fn write(&self, writer: &Writer<'_>) -> Result<DocumentId, StoreError> {
        match self {
            StatementDocument::Existing { id, waiting } => {
                if *waiting {
                    writer.set_document_state(*id, DocumentState::Filed)?;
                }
                Ok(*id)
            }
            StatementDocument::New(row) => {
                writer.insert_document(row)?;
                Ok(row.id)
            }
        }
    }
}

/// The largest statement file accepted: far beyond any bank's monthly file.
pub(crate) const LARGEST_FILE: usize = 32 * 1024 * 1024;

/// How many of a file's lines a preview lists.
const PREVIEW_LINES: usize = 200;

/// A statement file, read.
struct Read {
    statement: Statement,
    /// The file as it came, to keep as a document.
    bytes: Vec<u8>,
    /// The file's BLAKE3 hash.
    hash: String,
    /// The saved CSV layout it was read with, if any.
    saved: Option<CsvLayoutRow>,
    /// A CSV file's header row, as saved layouts recognise it.
    signature: Option<String>,
}

/// A line ready to be written, or why it is left out.
enum Arrival {
    New(Box<StatementLineRow>),
    AlreadyImported,
    TooPrecise,
}

impl App {
    fn read_file(
        &self,
        file: &StatementFile,
        choices: &StatementReading,
    ) -> Result<Read, AppError> {
        let bytes = STANDARD
            .decode(file.content.trim())
            .map_err(|_| AppError::StatementEncoding)?;
        if bytes.len() > LARGEST_FILE {
            return Err(AppError::StatementTooLarge {
                size: bytes.len(),
                limit: LARGEST_FILE,
            });
        }
        let mut options = ReadOptions {
            layout: None,
            date_order: choices.date_order.map(Into::into),
            usual_date_order: choices.usual_date_order.map(Into::into),
            part: choices.part as usize,
        };
        let mut saved = None;
        if reading::detect(&bytes, &file.file_name) == Some(Format::Csv) {
            if let Some(id) = &choices.layout_id {
                saved = Some(self.saved_layout(id)?);
            }
            if let Some(view) = &choices.layout {
                options.layout = Some(view.into());
            } else if let Some(row) = &saved {
                options.layout = Some(stored_layout(row)?);
            } else {
                // A saved layout that recognises the file by its header row.
                for row in self.store.read().csv_layouts()? {
                    if row.header.is_empty() {
                        continue;
                    }
                    let layout = stored_layout(&row)?;
                    if reading::csv_header(&bytes, &layout).as_deref() == Some(row.header.as_str())
                    {
                        options.layout = Some(layout);
                        saved = Some(row);
                        break;
                    }
                }
            }
        }
        let statement = reading::read(&bytes, &file.file_name, &options)?;
        let signature = statement
            .csv
            .as_ref()
            .and_then(|found| reading::csv_header(&bytes, &found.layout));
        Ok(Read {
            statement,
            hash: blake3::hash(&bytes).to_hex().to_string(),
            bytes,
            saved,
            signature,
        })
    }

    fn saved_layout(&self, id: &str) -> Result<CsvLayoutRow, AppError> {
        let not_found = || AppError::LayoutNotFound { id: id.to_owned() };
        let id: CsvLayoutId = id.trim().parse().map_err(|_| not_found())?;
        self.store.read().csv_layout(id)?.ok_or_else(not_found)
    }

    /// The account a statement probably belongs to: the one the last statement naming the
    /// same bank account went to, or the last one read with the same CSV layout. A closed one is
    /// never it.
    fn proposed_account(
        &self,
        index: &AccountIndex,
        statement: &Statement,
        saved: Option<&CsvLayoutRow>,
    ) -> Result<Option<grev_domain::AccountId>, AppError> {
        let read = self.store.read();
        let usable = |row: Option<StatementRow>| {
            row.map(|row| row.account).filter(|account| {
                index
                    .get(*account)
                    .is_some_and(|found| !found.account.hidden)
            })
        };
        if let Some(name) = &statement.account
            && let Some(account) = usable(read.latest_statement_naming(name)?)
        {
            return Ok(Some(account));
        }
        if let Some(layout) = saved
            && let Some(account) = usable(read.latest_statement_read_with(layout.id)?)
        {
            return Ok(Some(account));
        }
        Ok(None)
    }

    /// What a statement file holds, and what importing it would bring in.
    pub fn preview_statement(
        &self,
        query: &PreviewStatement,
    ) -> Result<StatementPreview, AppError> {
        let index = AccountIndex::load(self.store.read())?;
        let read = self.read_file(&query.file, &query.reading)?;
        let statement = &read.statement;
        let account = match query.account.as_deref().map(str::trim) {
            None | Some("") => self.proposed_account(&index, statement, read.saved.as_ref())?,
            Some(reference) => Some(index.resolve_open(reference, &[])?.account.id),
        };

        let mut lines = Vec::new();
        let (mut new_lines, mut already, mut too_precise) = (0_u32, 0_u32, 0_u32);
        let (scale, mismatch) = match account {
            Some(account) => {
                let commodity = index.commodity_of(account)?;
                let mismatch = statement
                    .currency
                    .as_deref()
                    .filter(|code| !code.eq_ignore_ascii_case(&commodity.code))
                    .map(|code| CurrencyMismatch {
                        file: code.to_owned(),
                        account: commodity.code.clone(),
                    });
                (Some(commodity.scale), mismatch)
            }
            None => (None, None),
        };
        let arrivals = match (account, scale) {
            (Some(account), Some(scale)) => Some(self.arrivals(statement, account, scale, None)?),
            _ => None,
        };
        for (at, line) in statement.lines.iter().enumerate() {
            let status = match arrivals.as_ref().map(|all| &all[at]) {
                None | Some(Arrival::New(_)) => PreviewStatus::New,
                Some(Arrival::AlreadyImported) => PreviewStatus::AlreadyImported,
                Some(Arrival::TooPrecise) => PreviewStatus::TooPrecise,
            };
            match status {
                PreviewStatus::New => new_lines += 1,
                PreviewStatus::AlreadyImported => already += 1,
                PreviewStatus::TooPrecise => too_precise += 1,
            }
            if lines.len() < PREVIEW_LINES {
                lines.push(PreviewLine {
                    entry: line.entry,
                    date: line.date.to_string(),
                    payee: line.payee.clone(),
                    memo: line.memo.clone(),
                    amount: shown(&line.amount, scale),
                    status,
                });
            }
        }

        let imported_before = match self
            .store
            .read()
            .statements_with_hash(&read.hash)?
            .into_iter()
            .find(|before| index.get(before.account).is_some())
        {
            Some(before) => Some(ImportedBefore {
                at: before.imported_at.to_string(),
                account: index.account_ref(before.account)?,
            }),
            None => None,
        };

        Ok(StatementPreview {
            format: statement.format.into(),
            bank_account: statement.account.clone(),
            currency: statement.currency.clone(),
            starts_on: statement.starts_on.map(|date| date.to_string()),
            ends_on: statement.ends_on.map(|date| date.to_string()),
            opening: statement.opening.as_ref().map(|balance| StatedBalance {
                amount: shown(&balance.amount, scale),
                date: balance.date.map(|date| date.to_string()),
            }),
            closing: statement.closing.as_ref().map(|balance| StatedBalance {
                amount: shown(&balance.amount, scale),
                date: balance.date.map(|date| date.to_string()),
            }),
            account: account
                .map(|account| index.account_ref(account))
                .transpose()?,
            lines,
            new_lines,
            already_imported: already,
            unreadable: count(statement.problems.len()) + too_precise,
            problems: statement.problems.iter().map(problem_view).collect(),
            notes: statement
                .notes
                .iter()
                .map(|note| StatementNote {
                    code: note.code.to_owned(),
                    count: note.count,
                })
                .collect(),
            parts: statement
                .parts
                .iter()
                .map(|part| StatementPart {
                    bank_account: part.account.clone(),
                    currency: part.currency.clone(),
                    lines: part.lines,
                })
                .collect(),
            date_order: statement.date_order.map(|choice| DateChoice {
                order: choice.order.into(),
                certain: choice.certain,
            }),
            csv: statement.csv.as_ref().map(|found| CsvPreview {
                layout: (&found.layout).into(),
                complete: found.complete,
                header: found.table.header.clone(),
                rows: found.table.rows.clone(),
                columns: found.table.columns,
                total: found.table.total,
                signature: read.signature.clone().unwrap_or_default(),
                saved: read.saved.as_ref().map(|row| SavedLayoutRef {
                    id: row.id.to_string(),
                    name: row.name.clone(),
                }),
            }),
            imported_before,
            currency_mismatch: mismatch,
        })
    }

    /// Each line of a statement as it would arrive in an account: new, ready to write, or
    /// left out. New lines get ids of their own only when they are to be written, into the
    /// statement given.
    fn arrivals(
        &self,
        statement: &Statement,
        account: grev_domain::AccountId,
        scale: Scale,
        writing: Option<StatementId>,
    ) -> Result<Vec<Arrival>, AppError> {
        let nil = uuid::Uuid::nil();
        let statement_id = writing.unwrap_or(StatementId::from_uuid(nil));
        let (ids, prints) = self.store.read().line_keys(account)?;
        let mut seen: HashMap<String, u32> = HashMap::new();
        let mut arrivals = Vec::with_capacity(statement.lines.len());
        for line in &statement.lines {
            let Ok(amount) = Amount::parse_decimal(&line.amount, scale) else {
                arrivals.push(Arrival::TooPrecise);
                continue;
            };
            let fingerprint = fingerprint(line, amount, &mut seen);
            let known = match &line.bank_id {
                Some(id) => ids.contains(id),
                None => prints.contains(&fingerprint),
            };
            if known {
                arrivals.push(Arrival::AlreadyImported);
                continue;
            }
            arrivals.push(Arrival::New(Box::new(StatementLineRow {
                id: StatementLineId::from_uuid(if writing.is_some() {
                    self.environment.new_uuid()
                } else {
                    nil
                }),
                statement: statement_id,
                account,
                position: i64::from(line.entry),
                bank_id: line.bank_id.clone(),
                fingerprint,
                post_date: line.date,
                value_date: line.value_date,
                amount,
                payee: line.payee.clone(),
                memo: line.memo.clone(),
                number: line.number.clone(),
                kind: line.kind.clone(),
                hint: line.category.clone(),
                chosen_account: None,
                description: None,
                state: LineState::Waiting,
                transaction: None,
            })));
        }
        Ok(arrivals)
    }

    pub(crate) fn import_statement(&mut self, request: ImportStatement) -> Result<Done, AppError> {
        let index = AccountIndex::load(self.store.read())?;
        let row = index.resolve_open(&request.account, &[])?;
        let account = row.account.id;
        if row.account.placeholder {
            return Err(AppError::ImportIntoPlaceholder {
                account: index.path_of(account).unwrap_or_default().to_owned(),
            });
        }
        let commodity = index.commodity(row.account.commodity)?.clone();
        let read = self.read_file(&request.file, &request.reading)?;
        let statement = &read.statement;
        if statement.csv.as_ref().is_some_and(|found| !found.complete) {
            return Err(AppError::LayoutIncomplete);
        }
        if let Some(code) = &statement.currency
            && !code.eq_ignore_ascii_case(&commodity.code)
        {
            return Err(AppError::CurrencyMismatch {
                file: code.clone(),
                account: index.path_of(account).unwrap_or_default().to_owned(),
                commodity: commodity.code.clone(),
            });
        }

        let unreadable = count(statement.problems.len());
        let earlier = self.store.read().statements_with_hash(&read.hash)?;
        if let Some(before) = earlier.iter().find(|before| before.account == account) {
            // This very file came into this account before: nothing in it is new. If it came
            // before documents did, its file is kept with it now.
            let (kept, tables) = if before.document_id.is_none() {
                let new = self.change(commands::STATEMENT_KEEP, &request.file.file_name);
                let document = self.statement_document(&request.file.file_name, &read)?;
                let committed = self.store.write(&new, |writer| {
                    let id = document.write(writer)?;
                    writer.set_statement_document(before.id, Some(id))
                })?;
                (committed.change_set, committed.tables)
            } else {
                (None, Vec::new())
            };
            return Ok((
                CommandResult::StatementImported(ImportedStatement {
                    id: None,
                    added: 0,
                    already_imported: count(statement.lines.len()),
                    unreadable,
                    kept: kept.is_some(),
                }),
                kept,
                tables,
            ));
        }

        let id = StatementId::from_uuid(self.environment.new_uuid());
        let arrivals = self.arrivals(statement, account, commodity.scale, Some(id))?;
        let mut lines = Vec::new();
        let (mut already, mut too_precise) = (0_u32, 0_u32);
        for arrival in arrivals {
            match arrival {
                Arrival::New(line) => lines.push(*line),
                Arrival::AlreadyImported => already += 1,
                Arrival::TooPrecise => too_precise += 1,
            }
        }
        let balance = |stated: Option<&reading::Balance>| {
            stated.and_then(|balance| Amount::parse_decimal(&balance.amount, commodity.scale).ok())
        };
        let layout = read.saved.as_ref().map(|row| row.id).or_else(|| {
            request
                .reading
                .layout_id
                .as_deref()
                .and_then(|id| id.trim().parse().ok())
        });

        let new = self.change(commands::STATEMENT_IMPORT, &request.file.file_name);
        let document = self.statement_document(&request.file.file_name, &read)?;
        let mut row = StatementRow {
            id,
            account,
            format: statement.format.as_str().to_owned(),
            file_name: request.file.file_name.clone(),
            file_hash: read.hash.clone(),
            bank_account: statement.account.clone(),
            layout: if statement.format == Format::Csv {
                layout
            } else {
                None
            },
            starts_on: statement.starts_on,
            ends_on: statement.ends_on,
            opening_balance: balance(statement.opening.as_ref()),
            closing_balance: balance(statement.closing.as_ref()),
            closing_date: statement.closing.as_ref().and_then(|balance| balance.date),
            imported_at: new.stamp.at,
            document_id: None,
        };
        let added = count(lines.len());
        let committed = self.store.write(&new, |writer| {
            row.document_id = Some(document.write(writer)?);
            writer.insert_statement(&row)?;
            for line in &lines {
                writer.insert_statement_line(line)?;
            }
            Ok::<_, StoreError>(())
        })?;
        Ok((
            CommandResult::StatementImported(ImportedStatement {
                id: Some(id.to_string()),
                added,
                already_imported: already,
                unreadable: unreadable + too_precise,
                kept: false,
            }),
            committed.change_set,
            committed.tables,
        ))
    }

    /// A statement file's original, kept, and the document that will hold it: the one the
    /// book already has for this content, or a new one.
    fn statement_document(
        &mut self,
        file_name: &str,
        read: &Read,
    ) -> Result<StatementDocument, AppError> {
        if let Some(existing) = self.store.read().document_with_hash(&read.hash)? {
            return Ok(StatementDocument::Existing {
                id: existing.id,
                waiting: existing.state == DocumentState::Waiting,
            });
        }
        let media_type = statement_media_type(read.statement.format);
        self.store
            .originals()
            .keep(&read.hash, media_type, &read.bytes)?;
        Ok(StatementDocument::New(Box::new(DocumentRow {
            id: DocumentId::from_uuid(self.environment.new_uuid()),
            kind: DocumentKind::Statement,
            state: DocumentState::Filed,
            title: String::new(),
            file_name: file_name.trim().to_owned(),
            media_type: media_type.to_owned(),
            size: read.bytes.len() as u64,
            hash: read.hash.clone(),
            issued_on: read
                .statement
                .closing
                .as_ref()
                .and_then(|balance| balance.date),
            due_on: None,
            supplier: String::new(),
            number: None,
            currency: None,
            total: None,
            tax: None,
            notes: String::new(),
            origin: DocumentOrigin::Statement,
            added_at: self.environment.now(),
            added_by: self.identity.actor.clone(),
            superseded_by: None,
        })))
    }

    pub(crate) fn save_csv_layout(&mut self, request: SaveCsvLayout) -> Result<Done, AppError> {
        let name = request.name.trim().to_owned();
        if name.is_empty() {
            return Err(AppError::LayoutNameRequired);
        }
        let layout: CsvLayout = (&request.layout).into();
        let json = serde_json::to_string(&layout).map_err(|error| StoreError::Corrupt {
            what: format!("a CSV layout could not be written: {error}"),
        })?;
        let existing = request
            .id
            .as_deref()
            .map(|id| self.saved_layout(id))
            .transpose()?;
        let row = CsvLayoutRow {
            id: existing.as_ref().map_or_else(
                || CsvLayoutId::from_uuid(self.environment.new_uuid()),
                |row| row.id,
            ),
            name,
            header: request.signature.clone(),
            layout: json,
        };
        let new = self.change(commands::LAYOUT_SAVE, &row.name);
        let committed = self.store.write(&new, |writer| match existing {
            Some(_) => writer.update_csv_layout(&row),
            None => writer.insert_csv_layout(&row),
        })?;
        Ok((
            CommandResult::LayoutSaved(Created {
                id: row.id.to_string(),
            }),
            committed.change_set,
            committed.tables,
        ))
    }

    pub(crate) fn delete_csv_layout(&mut self, request: &LayoutRef) -> Result<Done, AppError> {
        let row = self.saved_layout(&request.id)?;
        let new = self.change(commands::LAYOUT_DELETE, &row.name);
        let committed = self
            .store
            .write(&new, |writer| writer.delete_csv_layout(row.id))?;
        Ok((
            CommandResult::LayoutDeleted(Created {
                id: row.id.to_string(),
            }),
            committed.change_set,
            committed.tables,
        ))
    }

    /// Every imported statement, newest first, and the saved CSV layouts.
    pub fn statements_view(&self) -> Result<StatementsView, AppError> {
        let index = AccountIndex::load(self.store.read())?;
        let read = self.store.read();
        let found = read.statements()?;
        let reconciled = read.reconciled_statements()?;
        let reconcilable: HashSet<StatementId> = read
            .statements_to_reconcile(None, false)?
            .into_iter()
            .map(|row| row.id)
            .collect();
        let mut used: HashMap<CsvLayoutId, u32> = HashMap::new();
        let mut statements = Vec::with_capacity(found.len());
        for (row, counts) in found {
            if let Some(layout) = row.layout {
                *used.entry(layout).or_default() += 1;
            }
            let Some(account) = index.get(row.account) else {
                continue;
            };
            let scale = index.commodity(account.account.commodity)?.scale;
            let sign = account.account.kind.natural_sign();
            let shown = |amount: Amount| natural(amount, sign).to_decimal(scale);
            let balance_check = match (row.closing_balance, row.closing_date) {
                (Some(closing), Some(date)) => {
                    let book = read.balance_on(row.account, date)?;
                    Some(BalanceCheck {
                        book: shown(book),
                        agrees: book == closing,
                    })
                }
                _ => None,
            };
            statements.push(StatementView {
                reconciled: reconciled.contains(&row.id),
                reconcilable: reconcilable.contains(&row.id),
                id: row.id.to_string(),
                account: index.account_ref(row.account)?,
                format: Format::from_stored(&row.format)
                    .unwrap_or(Format::Csv)
                    .into(),
                file_name: row.file_name,
                starts_on: row.starts_on.map(|date| date.to_string()),
                ends_on: row.ends_on.map(|date| date.to_string()),
                opening: row.opening_balance.map(shown),
                closing: row.closing_balance.map(shown),
                closing_date: row.closing_date.map(|date| date.to_string()),
                imported_at: row.imported_at.to_string(),
                waiting: count_i64(counts.waiting),
                entered: count_i64(counts.entered),
                matched: count_i64(counts.matched),
                dismissed: count_i64(counts.dismissed),
                balance_check,
                document: match row.document_id {
                    Some(id) => read.document(id)?.as_ref().map(crate::documents::summary),
                    None => None,
                },
            });
        }
        let mut layouts = Vec::new();
        for row in read.csv_layouts()? {
            let layout = stored_layout(&row)?;
            layouts.push(SavedLayoutView {
                id: row.id.to_string(),
                name: row.name.clone(),
                columns: if row.header.is_empty() {
                    Vec::new()
                } else {
                    row.header.split('\u{1f}').map(str::to_owned).collect()
                },
                layout: (&layout).into(),
                used: used.get(&row.id).copied().unwrap_or(0),
            });
        }
        Ok(StatementsView {
            statements,
            layouts,
        })
    }
}

/// A line's fingerprint: what it says, apart from any id, with its place among identical
/// lines of its file, as a short hash.
fn fingerprint(line: &StatementLine, amount: Amount, seen: &mut HashMap<String, u32>) -> String {
    let words = learn::words(&format!("{} {}", line.payee, line.memo)).join(" ");
    let key = format!("{}|{}|{}", line.date, amount.minor(), words);
    let place = seen.entry(key.clone()).or_default();
    *place += 1;
    let hash = blake3::hash(format!("{key}|{place}").as_bytes()).to_hex();
    hash[..32].to_owned()
}

/// A layout as stored with the book.
fn stored_layout(row: &CsvLayoutRow) -> Result<CsvLayout, AppError> {
    serde_json::from_str(&row.layout).map_err(|error| {
        StoreError::Corrupt {
            what: format!("CSV layout {} cannot be read: {error}", row.id),
        }
        .into()
    })
}

/// A figure from a file, in the account's number of places where the account is known
/// and the figure fits it, and otherwise as the file wrote it.
fn shown(amount: &str, scale: Option<Scale>) -> String {
    scale
        .and_then(|scale| {
            Amount::parse_decimal(amount, scale)
                .ok()
                .map(|value| value.to_decimal(scale))
        })
        .unwrap_or_else(|| amount.to_owned())
}

/// An amount signed the way a person reads the account: what is owed on a card shown as a
/// positive figure.
fn natural(amount: Amount, sign: i64) -> Amount {
    Amount::from_minor(amount.minor().saturating_mul(sign))
}

fn problem_view(problem: &LineProblem) -> LineProblemView {
    LineProblemView {
        entry: problem.entry,
        code: problem.code.to_owned(),
        text: problem.text.clone(),
    }
}

fn count(value: usize) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}

fn count_i64(value: i64) -> u32 {
    u32::try_from(value).unwrap_or(0)
}
