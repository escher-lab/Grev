//! Proposals for the documents waiting to be reviewed: what each says, and what to do with it.
//!
//! What a document says comes from its record where the person has given it, then from an
//! e-invoice's own data, then from what the field rules found on its pages. A document with a
//! date and a total is matched against the transactions already in the book that could be it:
//! the same amount on a split, in the same currency, dated within a window that suits its
//! kind. A receipt is looked for from three days before its date to ten days after; an
//! invoice from its date to ten days past its due date, or sixty days if it gives none. Where
//! no transaction is surely it, one is drafted, dated the document's date and its accounts
//! learned from the supplier's earlier transactions.
//!
//! Proposals are never stored. They are worked out for every waiting document at once, so
//! that two documents never both surely claim one transaction, and kept until the book
//! changes, a document is read, or the reader's locale or day changes.

use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};

use grev_docs::fields::{self, Context, Fields, Place};
use grev_domain::commodity::known_currency;
use grev_domain::{
    AccountId, Amount, CommodityId, Date, DocumentId, DocumentLinkId, ReconcileState, Scale, Split,
    SplitId, Transaction, TransactionId,
};
use grev_store::{DocumentKind as Kind, DocumentRow, DocumentState as Stored, StoreError};
use jiff::ToSpan;

use crate::accounts::AccountIndex;
use crate::actions::{parse_date, validate};
use crate::api::{
    CommandResult, CommodityKind, CommodityView, ConfirmAction, ConfirmDocument, ConfirmedDocument,
    Counted, DocumentReviewQuery, DocumentReviewView, DraftView, EnterDraft, FieldName, FieldPlace,
    FieldSource, LinkSureMatches, ReadingStatus, ReviewCandidate, ReviewCounts, ReviewField,
    ReviewStatus,
};
use crate::app::{App, Done, commands};
use crate::business::ToldFigures;
use crate::documents::{Details, display_title, linked_transaction};
use crate::error::AppError;
use crate::learn::{self, Learner};
use crate::reading::{readable, ten_thousandths};

/// The reader's locale when none is given.
const DEFAULT_LOCALE: &str = "en-US";
/// A match this sure, with no other near it, is the document's transaction.
const SURE: u32 = 75;
/// How far ahead of the next a sure match must be.
const CLEAR_LEAD: u32 = 15;
/// A match this sure is worth checking.
const WORTH_CHECKING: u32 = 50;
/// A match less sure than this is not offered at all.
const LEAST_OFFERED: u32 = 30;
/// The most transactions a document's review offers.
const MOST_CANDIDATES: usize = 5;

/// One thing a document says, where that comes from, how sure it is, and where it was found.
#[derive(Clone, Debug)]
struct Said<T> {
    value: Option<T>,
    source: FieldSource,
    confidence: u32,
    place: Option<Place>,
}

/// A field from the record where the person gave it, else from what reading found: `certain`
/// when the found value is an e-invoice's own.
fn take<T>(
    given: Option<T>,
    found: Option<&fields::Found<String>>,
    invoice: bool,
    parse: impl FnOnce(&str) -> Option<T>,
) -> Said<T> {
    if let Some(value) = given {
        return Said {
            value: Some(value),
            source: FieldSource::Given,
            confidence: 100,
            place: None,
        };
    }
    match found.and_then(|found| Some((parse(&found.value)?, found))) {
        Some((value, found)) => Said {
            value: Some(value),
            source: if invoice && found.confidence == 100 && found.place.is_none() {
                FieldSource::Invoice
            } else {
                FieldSource::Read
            },
            confidence: found.confidence,
            place: found.place,
        },
        None => Said {
            value: None,
            source: FieldSource::Missing,
            confidence: 0,
            place: None,
        },
    }
}

/// What a document says, all told.
#[derive(Clone, Debug)]
struct Told {
    kind: Kind,
    issued_on: Said<Date>,
    due_on: Said<Date>,
    supplier: Said<String>,
    number: Said<String>,
    total: Said<Amount>,
    tax: Said<Amount>,
    /// The currency its amounts are in, where the book keeps it.
    currency: Option<CommodityId>,
    /// The code of the currency it is in, where the book keeps none of it.
    foreign: Option<String>,
    /// The places its amounts are written to.
    scale: Scale,
}

impl Told {
    /// The days its transaction may be dated, or none for a bank statement, which is no one
    /// transaction.
    fn window(&self) -> Option<(Date, Date)> {
        let date = self.issued_on.value?;
        if self.kind == Kind::Statement {
            return None;
        }
        Some(match self.due_days() {
            Some(due) => (date, shifted(date, due.max(0) + 10)),
            None if self.billed() => (date, shifted(date, 60)),
            None => (shifted(date, -3), shifted(date, 10)),
        })
    }

    /// Whether it is paid some time after its date, as an invoice is, rather than on the day.
    fn billed(&self) -> bool {
        matches!(self.kind, Kind::Invoice | Kind::CreditNote)
            || (self.kind != Kind::Receipt && self.due_on.value.is_some())
    }

    /// How many days after its date it is due, for one paid later.
    fn due_days(&self) -> Option<i64> {
        if !self.billed() {
            return None;
        }
        let (date, due) = (self.issued_on.value?, self.due_on.value?);
        date.until(due).ok().map(|span| i64::from(span.get_days()))
    }

    /// Points for a transaction dated `days` after it, from 40 down to none.
    fn date_points(&self, days: i64) -> i64 {
        let points = if self.billed() {
            let due = self.due_days().unwrap_or(30).max(0);
            if (0..=due).contains(&days) {
                40
            } else {
                40 - 2 * (days - due).abs()
            }
        } else {
            40 - 4 * days.abs()
        };
        points.max(0)
    }

    /// Whether money comes in rather than going out: a credit note, or a negative total.
    fn incoming(&self) -> bool {
        self.kind == Kind::CreditNote || self.total.value.is_some_and(Amount::is_negative)
    }
}

/// A transaction a document may be, and how sure that is.
#[derive(Clone, Debug)]
struct Candidate {
    transaction: TransactionId,
    score: u32,
    days: i32,
    words: bool,
    number: bool,
    has_document: bool,
}

/// A transaction to enter for a document.
#[derive(Clone, Debug)]
struct Draft {
    date: Date,
    description: String,
    /// Always positive.
    amount: Amount,
    paid_from: Option<AccountId>,
    other: Option<AccountId>,
    incoming: bool,
    confidence: u32,
    examples: u32,
}

/// What the review proposes for one document.
#[derive(Clone, Debug)]
pub(crate) struct Proposal {
    status: ReviewStatus,
    told: Told,
    candidates: Vec<Candidate>,
    draft: Option<Draft>,
    missing: Vec<&'static str>,
}

/// What the proposals were worked out from.
#[derive(Clone, PartialEq, Eq, Debug)]
struct ReviewKey {
    as_of: i64,
    readings: u64,
    locale: String,
    today: Date,
}

/// What the field rules found in one reading, and whether it was an e-invoice's.
type FoundIn = (Fields, bool);

/// The proposals for every document waiting to be reviewed, and what the field rules found
/// in each reading, kept between questions.
#[derive(Default)]
pub(crate) struct ReviewCache {
    key: Option<ReviewKey>,
    proposals: HashMap<DocumentId, Proposal>,
    /// By the original's hash, when it was read, and the reader's locale. A name the book
    /// learns later shows in a document read before only once it is read again.
    found: HashMap<(String, String, String), FoundIn>,
}

/// What a waiting document says at a glance, for the list: who it is from, when, and its total.
pub(crate) struct Glance {
    pub(crate) status: ReviewStatus,
    /// The kind its record gives, or where that says other, the kind reading found.
    pub(crate) kind: Kind,
    pub(crate) supplier: Option<String>,
    pub(crate) issued_on: Option<Date>,
    pub(crate) total: Option<(Amount, CommodityId)>,
}

impl ReviewCache {
    pub(crate) fn glance(&self, id: DocumentId) -> Option<Glance> {
        let proposal = self.proposals.get(&id)?;
        let told = &proposal.told;
        Some(Glance {
            status: proposal.status,
            kind: told.kind,
            supplier: told.supplier.value.clone(),
            issued_on: told.issued_on.value,
            total: told.total.value.zip(told.currency),
        })
    }

    /// The documents that stand where `wanted` says.
    pub(crate) fn standing(&self, wanted: ReviewStatus) -> HashSet<DocumentId> {
        self.proposals
            .iter()
            .filter(|(_, proposal)| proposal.status == wanted)
            .map(|(id, _)| *id)
            .collect()
    }

    pub(crate) fn counts(&self) -> ReviewCounts {
        let mut counts = ReviewCounts {
            matches: 0,
            check: 0,
            ready: 0,
            needs_details: 0,
        };
        for proposal in self.proposals.values() {
            match proposal.status {
                ReviewStatus::Matches => counts.matches += 1,
                ReviewStatus::Check => counts.check += 1,
                ReviewStatus::Ready => counts.ready += 1,
                ReviewStatus::NeedsDetails => counts.needs_details += 1,
                ReviewStatus::Reading | ReviewStatus::Unreadable => {}
            }
        }
        counts
    }
}

fn shifted(date: Date, days: i64) -> Date {
    date.checked_add(days.days()).unwrap_or(date)
}

/// Text as a number is compared: its letters and digits only, in lower case.
fn plain(text: &str) -> String {
    text.chars()
        .filter(|ch| ch.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// How sure it is that `entry` is the document `told` describes, or `None` if it cannot be.
fn score(
    told: &Told,
    total: i64,
    supplier: &[String],
    number: Option<&str>,
    entry: &grev_store::WindowEntry,
) -> Option<Candidate> {
    if !entry.splits.iter().any(|(_, value)| value.abs() == total) {
        return None;
    }
    let date = told.issued_on.value?;
    let days = date
        .until(entry.post_date)
        .map_or(0, |span| i64::from(span.get_days()));
    let theirs = learn::words(&format!("{} {}", entry.description, entry.memo));
    let word_points = (learn::overlap(supplier, &theirs) * 40.0).round() as i64;
    let number = number.is_some_and(|number| {
        plain(&format!(
            "{} {} {}",
            entry.number.as_deref().unwrap_or_default(),
            entry.description,
            entry.memo
        ))
        .contains(number)
    });
    let has_document = entry.documents.contains(&told.kind);
    let points = 20 + told.date_points(days) + word_points + if number { 20 } else { 0 }
        - if has_document { 30 } else { 0 };
    Some(Candidate {
        transaction: entry.transaction,
        score: u32::try_from(points.clamp(0, 100)).unwrap_or(0),
        days: i32::try_from(days).unwrap_or(i32::MAX),
        words: word_points > 0,
        number,
        has_document,
    })
}

impl App {
    /// Today where the person is.
    pub(crate) fn local_today(&self) -> Date {
        self.environment
            .now()
            .to_zoned_datetime(self.environment.time_zone())
            .date()
    }

    fn review_key(&self, locale: Option<&str>) -> Result<ReviewKey, AppError> {
        Ok(ReviewKey {
            as_of: self.store.read().latest_change()?,
            readings: self.reading_generation(),
            locale: locale
                .map(str::trim)
                .filter(|locale| !locale.is_empty())
                .unwrap_or(DEFAULT_LOCALE)
                .to_owned(),
            today: self.local_today(),
        })
    }

    /// Runs `work` over the proposals for the documents waiting to be reviewed, worked out
    /// afresh first if anything they depend on has changed.
    pub(crate) fn with_review<T>(
        &self,
        locale: Option<&str>,
        work: impl FnOnce(&ReviewCache) -> Result<T, AppError>,
    ) -> Result<T, AppError> {
        let key = self.review_key(locale)?;
        {
            let mut cache = self.review.borrow_mut();
            if cache.key.as_ref() != Some(&key) {
                let waiting: Vec<DocumentRow> = self
                    .documents_newest_first()?
                    .into_iter()
                    .filter(|row| row.state == Stored::Waiting)
                    .collect();
                let mut found = std::mem::take(&mut cache.found);
                let proposals = self.propose_documents(&waiting, &key, &mut found)?;
                cache.proposals = waiting.iter().map(|row| row.id).zip(proposals).collect();
                cache.found = found;
                cache.key = Some(key);
            }
        }
        work(&self.review.borrow())
    }

    /// The proposals for these documents, in their order. Two documents never both surely
    /// claim one transaction: the surer keeps it, and the other is left to check.
    fn propose_documents(
        &self,
        rows: &[DocumentRow],
        key: &ReviewKey,
        found: &mut HashMap<(String, String, String), FoundIn>,
    ) -> Result<Vec<Proposal>, AppError> {
        if rows.is_empty() {
            found.clear();
            return Ok(Vec::new());
        }
        let book = self.book()?;
        let index = AccountIndex::load(self.store.read())?;
        let currencies = index.currencies(book.base_currency);
        let codes: Vec<&str> = currencies
            .iter()
            .map(|currency| currency.code.as_str())
            .collect();
        let refs: Vec<&DocumentRow> = rows.iter().collect();
        let statuses = self.reading_statuses(&refs);
        let recent = self.store.read().recent_document_accounts()?;

        self.with_learner(|learner| {
            // What each says.
            let mut used = HashSet::new();
            let mut told = Vec::with_capacity(rows.len());
            for row in rows {
                let read = self.found_in(row, key, learner, &codes, found, &mut used);
                told.push(tell(
                    row,
                    read.as_ref(),
                    &index,
                    book.base_currency,
                    &currencies,
                )?);
            }
            found.retain(|memo, _| used.contains(memo));

            // The transactions each could be, looked up once for each stretch of days.
            let mut wanted: HashMap<CommodityId, Vec<(Date, Date)>> = HashMap::new();
            for told in &told {
                if let (Some(currency), Some(window)) = (told.currency, told.window()) {
                    wanted.entry(currency).or_default().push(window);
                }
            }
            let mut entries: HashMap<CommodityId, Vec<grev_store::WindowEntry>> = HashMap::new();
            for (currency, mut windows) in wanted {
                windows.sort();
                let mut merged: Vec<(Date, Date)> = Vec::new();
                for (from, to) in windows {
                    match merged.last_mut() {
                        Some(last) if from <= shifted(last.1, 1) => last.1 = last.1.max(to),
                        _ => merged.push((from, to)),
                    }
                }
                let mut list = Vec::new();
                for (from, to) in merged {
                    list.extend(self.store.read().transactions_between(currency, from, to)?);
                }
                entries.insert(currency, list);
            }

            let mut proposals = Vec::with_capacity(rows.len());
            for ((row, told), reading) in rows.iter().zip(told).zip(&statuses) {
                let candidates = match (told.currency, told.window(), told.total.value) {
                    (Some(currency), Some((from, to)), Some(total)) if !total.is_zero() => {
                        let supplier = learn::words(told.supplier.value.as_deref().unwrap_or(""));
                        let number = told
                            .number
                            .value
                            .as_deref()
                            .map(plain)
                            .filter(|number| number.chars().count() >= 4);
                        let list = entries.get(&currency).map_or(&[][..], Vec::as_slice);
                        let start = list.partition_point(|entry| entry.post_date < from);
                        let mut candidates: Vec<Candidate> = list[start..]
                            .iter()
                            .take_while(|entry| entry.post_date <= to)
                            .filter_map(|entry| {
                                score(
                                    &told,
                                    total.minor().saturating_abs(),
                                    &supplier,
                                    number.as_deref(),
                                    entry,
                                )
                            })
                            .filter(|candidate| candidate.score >= LEAST_OFFERED)
                            .collect();
                        candidates.sort_by_key(|candidate| {
                            (Reverse(candidate.score), candidate.days.abs())
                        });
                        candidates.truncate(MOST_CANDIDATES);
                        candidates
                    }
                    _ => Vec::new(),
                };
                let draft = draft(row, &told, learner, &index, &recent);
                proposals.push(settle(*reading, told, candidates, draft));
            }

            // A transaction surely claimed by two documents goes to the surer.
            let mut sure: Vec<usize> = (0..proposals.len())
                .filter(|at| proposals[*at].status == ReviewStatus::Matches)
                .collect();
            sure.sort_by_key(|at| Reverse(proposals[*at].candidates[0].score));
            let mut claimed = HashSet::new();
            for at in sure {
                if !claimed.insert(proposals[at].candidates[0].transaction) {
                    proposals[at].status = ReviewStatus::Check;
                }
            }
            Ok(proposals)
        })
    }

    /// What the field rules find in a document's reading, worked out once for each reading.
    fn found_in(
        &self,
        row: &DocumentRow,
        key: &ReviewKey,
        learner: &Learner,
        currencies: &[&str],
        found: &mut HashMap<(String, String, String), FoundIn>,
        used: &mut HashSet<(String, String, String)>,
    ) -> Option<FoundIn> {
        if !readable(&row.media_type) {
            return None;
        }
        let read_at = self
            .with_cache(|cache| cache.read_at(&row.hash))
            .ok()
            .flatten()?;
        let memo = (row.hash.clone(), read_at, key.locale.clone());
        if let Some(earlier) = found.get(&memo) {
            used.insert(memo);
            return Some(earlier.clone());
        }
        let reading = self
            .with_cache(|cache| cache.stored(&row.hash))
            .ok()
            .flatten()?
            .reading?;
        let fields = fields::fields(
            &reading,
            &Context {
                locale: &key.locale,
                today: key.today,
                known: &|text| learner.known_name(text),
                currencies,
            },
        );
        let read = (fields, reading.invoice.is_some());
        found.insert(memo.clone(), read.clone());
        used.insert(memo);
        Some(read)
    }

    /// The proposal for one document, and what it says.
    fn proposal(&self, row: &DocumentRow, locale: Option<&str>) -> Result<Proposal, AppError> {
        if row.state == Stored::Waiting
            && let Some(proposal) =
                self.with_review(locale, |cache| Ok(cache.proposals.get(&row.id).cloned()))?
        {
            return Ok(proposal);
        }
        let key = self.review_key(locale)?;
        let mut found = HashMap::new();
        Ok(self
            .propose_documents(std::slice::from_ref(row), &key, &mut found)?
            .remove(0))
    }

    /// What a document says and what to do with it, for the review.
    pub fn document_review(
        &self,
        query: &DocumentReviewQuery,
    ) -> Result<DocumentReviewView, AppError> {
        let row = self.document_row(&query.id)?;
        let proposal = self.proposal(&row, query.locale.as_deref())?;
        let index = AccountIndex::load(self.store.read())?;
        let told = &proposal.told;
        let scale = told.scale;
        let currency = match (told.currency, &told.foreign) {
            (Some(id), _) => CommodityView::from(index.commodity(id)?),
            (None, foreign) => {
                let code = foreign.clone().unwrap_or_default();
                CommodityView {
                    id: String::new(),
                    kind: CommodityKind::Currency,
                    name: known_currency(&code)
                        .map_or_else(|| code.clone(), |known| known.name.to_owned()),
                    code,
                    scale: told.scale.places(),
                }
            }
        };
        let fields = vec![
            field(FieldName::IssuedOn, &told.issued_on, Date::to_string),
            field(FieldName::DueOn, &told.due_on, Date::to_string),
            field(FieldName::Supplier, &told.supplier, Clone::clone),
            field(FieldName::Number, &told.number, Clone::clone),
            field(FieldName::Total, &told.total, |amount| {
                amount.to_decimal(scale)
            }),
            field(FieldName::Tax, &told.tax, |amount| amount.to_decimal(scale)),
        ];
        let mut candidates = Vec::with_capacity(proposal.candidates.len());
        for candidate in &proposal.candidates {
            if let Some(stored) = self.store.read().transaction(candidate.transaction)? {
                candidates.push(ReviewCandidate {
                    transaction: linked_transaction(&stored.transaction, &index)?,
                    score: candidate.score,
                    days: candidate.days,
                    words: candidate.words,
                    number: candidate.number,
                    has_document: candidate.has_document,
                });
            }
        }
        let account = |id: Option<AccountId>| id.map(|id| index.account_ref(id)).transpose();
        let draft = match &proposal.draft {
            Some(draft) => Some(DraftView {
                date: draft.date.to_string(),
                description: draft.description.clone(),
                amount: draft.amount.to_decimal(scale),
                paid_from: account(draft.paid_from)?,
                other: account(draft.other)?,
                incoming: draft.incoming,
                confidence: draft.confidence,
                examples: draft.examples,
            }),
            None => None,
        };
        let bill_lines = self.bill_lines_view(
            &row,
            &ToldFigures {
                kind: told.kind,
                issued_on: told.issued_on.value,
                currency: told.currency,
                total: told.total.value,
                tax: told.tax.value,
            },
        )?;
        Ok(DocumentReviewView {
            id: row.id.to_string(),
            status: proposal.status,
            kind: told.kind.into(),
            fields,
            currency,
            candidates,
            draft,
            bill_lines,
            missing: proposal
                .missing
                .iter()
                .map(|name| (*name).to_owned())
                .collect(),
        })
    }

    pub(crate) fn confirm_document(&mut self, request: ConfirmDocument) -> Result<Done, AppError> {
        let mut row = self.document_row(&request.id)?;
        // A document a bill was entered from has been dealt with, once and for all.
        self.refuse_kept(row.id)?;
        let fields = request.fields;
        self.set_details(
            &mut row,
            Details {
                kind: fields.kind,
                issued_on: fields.issued_on,
                due_on: fields.due_on,
                supplier: fields.supplier,
                number: fields.number,
                currency: fields.currency,
                total: fields.total,
                tax: fields.tax,
            },
        )?;
        if row.state == Stored::Waiting {
            row.state = Stored::Filed;
        }
        if let ConfirmAction::Bill(draft) = &request.action {
            return self.confirm_as_bill(row, draft);
        }
        let index = AccountIndex::load(self.store.read())?;
        let (linked, entered) = match &request.action {
            ConfirmAction::Link { transaction } => {
                let id: TransactionId = transaction.trim().parse()?;
                if self.store.read().transaction(id)?.is_none() {
                    return Err(AppError::TransactionNotFound {
                        id: transaction.clone(),
                    });
                }
                (Some(id), None)
            }
            ConfirmAction::Enter(draft) => {
                let transaction = self.drafted(&row, draft, &index)?;
                (Some(transaction.id), Some(transaction))
            }
            ConfirmAction::File | ConfirmAction::Bill(_) => (None, None),
        };

        let detail = if row.supplier.is_empty() {
            display_title(&row)
        } else {
            row.supplier.clone()
        };
        let new = self.change(commands::DOCUMENT_CONFIRM, &detail);
        let entered_at = new.stamp.at;
        let link = DocumentLinkId::from_uuid(self.environment.new_uuid());
        let committed = self.store.write(&new, |writer| {
            writer.update_document(&row)?;
            if let Some(transaction) = &entered {
                writer.insert_transaction(transaction, entered_at)?;
            }
            if let Some(transaction) = linked {
                writer.link_document(link, row.id, transaction)?;
            }
            Ok::<_, StoreError>(())
        })?;
        Ok((
            CommandResult::DocumentConfirmed(ConfirmedDocument {
                id: row.id.to_string(),
                transaction: linked.map(|id| id.to_string()),
            }),
            committed.change_set,
            committed.tables,
        ))
    }

    /// The transaction a person enters for a document, between the two accounts they chose,
    /// in the document's currency.
    fn drafted(
        &self,
        row: &DocumentRow,
        draft: &EnterDraft,
        index: &AccountIndex,
    ) -> Result<Transaction, AppError> {
        let paid_from = index.resolve(&draft.paid_from)?.account.id;
        let other = index.resolve(&draft.other)?.account.id;
        if paid_from == other {
            return Err(AppError::DocumentSameAccount);
        }
        let currency = match row.currency {
            Some(id) => index.commodity(id)?.clone(),
            None => index.commodity(self.book()?.base_currency)?.clone(),
        };
        for account in [paid_from, other] {
            if index.commodity_of(account)?.id != currency.id {
                return Err(AppError::DocumentOtherCommodity {
                    account: index.path_of(account).unwrap_or_default().to_owned(),
                });
            }
        }
        let amount = Amount::parse_decimal(draft.amount.trim(), currency.scale)?;
        let amount = Amount::from_minor(amount.minor().saturating_abs());
        if amount.is_zero() {
            return Err(AppError::DocumentAmountRequired);
        }
        let (into, out_of) = if draft.incoming {
            (paid_from, other)
        } else {
            (other, paid_from)
        };
        let split = |account: AccountId, value: Amount| Split {
            id: SplitId::from_uuid(self.environment.new_uuid()),
            account,
            value,
            quantity: value,
            memo: String::new(),
            action: String::new(),
            reconcile: ReconcileState::Unreconciled,
        };
        let transaction = Transaction {
            id: TransactionId::from_uuid(self.environment.new_uuid()),
            post_date: parse_date(&draft.date)?,
            currency: currency.id,
            description: draft.description.trim().to_owned(),
            number: None,
            notes: String::new(),
            splits: vec![
                split(out_of, Amount::from_minor(-amount.minor())),
                split(into, amount),
            ],
        };
        validate(&transaction, index, &currency, &[])?;
        Ok(transaction)
    }

    pub(crate) fn link_sure_matches(
        &mut self,
        request: &LinkSureMatches,
    ) -> Result<Done, AppError> {
        let sure: Vec<(DocumentId, Told, TransactionId)> =
            self.with_review(request.locale.as_deref(), |cache| {
                Ok(cache
                    .proposals
                    .iter()
                    .filter(|(_, proposal)| proposal.status == ReviewStatus::Matches)
                    .map(|(id, proposal)| {
                        (
                            *id,
                            proposal.told.clone(),
                            proposal.candidates[0].transaction,
                        )
                    })
                    .collect())
            })?;
        let mut linking: Vec<(DocumentRow, TransactionId)> = Vec::with_capacity(sure.len());
        for (id, told, transaction) in sure {
            let Some(mut row) = self.store.read().document(id)? else {
                continue;
            };
            row.kind = told.kind;
            row.issued_on = told.issued_on.value;
            row.due_on = told.due_on.value;
            row.supplier = told.supplier.value.unwrap_or_default();
            row.number = told.number.value;
            row.currency = told.currency;
            row.total = told.total.value;
            row.tax = told.tax.value;
            row.state = Stored::Filed;
            linking.push((row, transaction));
        }
        let count = Counted {
            count: u32::try_from(linking.len()).unwrap_or(u32::MAX),
        };
        if linking.is_empty() {
            return Ok((CommandResult::SureMatchesLinked(count), None, Vec::new()));
        }
        linking.sort_by_key(|(row, _)| (row.issued_on, row.id));
        let new = self.change(commands::DOCUMENT_LINK_SURE, &linking.len().to_string());
        let links: Vec<DocumentLinkId> = linking
            .iter()
            .map(|_| DocumentLinkId::from_uuid(self.environment.new_uuid()))
            .collect();
        let committed = self.store.write(&new, |writer| {
            for ((row, transaction), link) in linking.iter().zip(&links) {
                writer.update_document(row)?;
                writer.link_document(*link, row.id, *transaction)?;
            }
            Ok::<_, StoreError>(())
        })?;
        Ok((
            CommandResult::SureMatchesLinked(count),
            committed.change_set,
            committed.tables,
        ))
    }
}

/// What a document says, from its record and from what the field rules found.
fn tell(
    row: &DocumentRow,
    read: Option<&FoundIn>,
    index: &AccountIndex,
    base: CommodityId,
    currencies: &[&grev_domain::Commodity],
) -> Result<Told, AppError> {
    let fields = read.map(|(fields, _)| fields);
    let invoice = read.is_some_and(|(_, invoice)| *invoice);
    let kind = if row.kind == Kind::Other {
        fields
            .and_then(|fields| fields.kind.as_ref())
            .and_then(|kind| Kind::from_stored(&kind.value))
            .unwrap_or(Kind::Other)
    } else {
        row.kind
    };
    let (currency, foreign, scale) = match row.currency {
        Some(id) => (Some(id), None, index.commodity(id)?.scale),
        None => match fields.and_then(|fields| fields.currency.as_ref()) {
            Some(found) => match currencies
                .iter()
                .find(|currency| currency.code.eq_ignore_ascii_case(&found.value))
            {
                Some(currency) => (Some(currency.id), None, currency.scale),
                None => (
                    None,
                    Some(found.value.to_uppercase()),
                    known_currency(&found.value)
                        .and_then(|known| Scale::new(known.places).ok())
                        .unwrap_or(index.commodity(base)?.scale),
                ),
            },
            None => (Some(base), None, index.commodity(base)?.scale),
        },
    };
    let date = |text: &str| text.trim().parse::<Date>().ok();
    let money = |text: &str| Amount::parse_decimal(text.trim(), scale).ok();
    let text = |text: &str| Some(text.trim().to_owned()).filter(|text| !text.is_empty());
    let found = |pick: fn(&Fields) -> &Option<fields::Found<String>>| {
        fields.and_then(|fields| pick(fields).as_ref())
    };
    Ok(Told {
        kind,
        issued_on: take(row.issued_on, found(|f| &f.issued_on), invoice, date),
        due_on: take(row.due_on, found(|f| &f.due_on), invoice, date),
        supplier: take(text(&row.supplier), found(|f| &f.supplier), invoice, text),
        number: take(row.number.clone(), found(|f| &f.number), invoice, text),
        total: take(row.total, found(|f| &f.total), invoice, money),
        tax: take(row.tax, found(|f| &f.tax), invoice, money),
        currency,
        foreign,
        scale,
    })
}

/// A transaction to enter for a document with a date and a total in a currency the book
/// keeps: paid from the account its supplier's earlier transactions were, or else the one
/// last paid from for a document, to the account they went to. A closed account is never
/// proposed.
fn draft(
    row: &DocumentRow,
    told: &Told,
    learner: &Learner,
    index: &AccountIndex,
    recent: &[AccountId],
) -> Option<Draft> {
    let (date, total, currency) = (told.issued_on.value?, told.total.value?, told.currency?);
    if told.kind == Kind::Statement || total.is_zero() {
        return None;
    }
    let holds = |account: AccountId| {
        index
            .get(account)
            .is_some_and(|row| row.account.commodity == currency && !row.account.hidden)
    };
    let supplier = told.supplier.value.clone().unwrap_or_default();
    let learned = if supplier.is_empty() {
        None
    } else {
        learner.propose_pair(&supplier, &|account| index.is_category(account))
    }
    .filter(|pair| holds(pair.paid_from) && holds(pair.other));
    let (paid_from, other, confidence, examples) = match learned {
        Some(pair) => (
            Some(pair.paid_from),
            Some(pair.other),
            pair.confidence,
            pair.examples,
        ),
        None => (
            recent
                .iter()
                .copied()
                .find(|account| !index.is_category(*account) && holds(*account)),
            None,
            0,
            0,
        ),
    };
    let description = if supplier.is_empty() {
        row.title.trim().to_owned()
    } else {
        supplier
    };
    Some(Draft {
        date,
        description,
        amount: Amount::from_minor(total.minor().saturating_abs()),
        paid_from,
        other,
        incoming: told.incoming(),
        confidence,
        examples,
    })
}

/// Where a document stands in review, and what it still needs.
fn settle(
    reading: ReadingStatus,
    told: Told,
    candidates: Vec<Candidate>,
    draft: Option<Draft>,
) -> Proposal {
    let mut missing = Vec::new();
    if told.issued_on.value.is_none() {
        missing.push("issuedOn");
    }
    if told.total.value.is_none_or(Amount::is_zero) {
        missing.push("total");
    }
    if told.foreign.is_some() {
        missing.push("currency");
    }
    let given =
        told.issued_on.source == FieldSource::Given && told.total.source == FieldSource::Given;
    let best = candidates.first().map_or(0, |candidate| candidate.score);
    let next = candidates.get(1).map_or(0, |candidate| candidate.score);
    let status = match reading {
        ReadingStatus::Waiting | ReadingStatus::Reading if !given => ReviewStatus::Reading,
        ReadingStatus::Failed if !given => ReviewStatus::Unreadable,
        _ if told.kind == Kind::Statement || !missing.is_empty() => ReviewStatus::NeedsDetails,
        _ if best >= SURE && best >= next + CLEAR_LEAD => ReviewStatus::Matches,
        _ if best >= WORTH_CHECKING => ReviewStatus::Check,
        _ if draft
            .as_ref()
            .is_some_and(|draft| draft.paid_from.is_some() && draft.other.is_some()) =>
        {
            ReviewStatus::Ready
        }
        _ => {
            missing.push("accounts");
            ReviewStatus::NeedsDetails
        }
    };
    Proposal {
        status,
        told,
        candidates,
        draft,
        missing,
    }
}

/// A field as the review shows it.
fn field<T>(name: FieldName, said: &Said<T>, show: impl Fn(&T) -> String) -> ReviewField {
    ReviewField {
        name,
        value: said.value.as_ref().map(show),
        source: said.source,
        confidence: said.confidence,
        place: said.place.map(|place| FieldPlace {
            page: place.page + 1,
            x: ten_thousandths(place.area.x),
            y: ten_thousandths(place.area.y),
            width: ten_thousandths(place.area.width),
            height: ten_thousandths(place.area.height),
        }),
    }
}
