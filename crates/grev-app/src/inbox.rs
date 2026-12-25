//! The inbox: lines from imported statements, waiting for the person, and what the book
//! proposes doing with each.
//!
//! Proposals are worked out afresh whenever the book has changed, never stored, so they
//! follow every rule added and every transaction entered. For each waiting line, the first
//! of these that applies:
//!
//! 1. the account the person chose for it;
//! 2. a transaction already in the book that it is: the same amount in the same account,
//!    not yet reconciled or matched to another line, near in date, alike in its words or
//!    its number;
//! 3. the other side of a transfer: a line waiting in another of the person's accounts
//!    with the opposite amount, a few days apart at most;
//! 4. a line it seems to repeat: one from another statement with the same amount and day
//!    and alike words, which a bank that changed its ids would give;
//! 5. a payment of what a contact owes, or is owed: a line giving a document's number, for
//!    what is open on one of a contact's items or several of them, or naming the contact;
//! 6. the first rule that matches it;
//! 7. what earlier transactions like it were filed under;
//! 8. the category the statement file itself named.
//!
//! A line that would go to a receivable or payable account must say who it is with, so it is
//! entered as a payment instead.

use std::collections::{HashMap, HashSet};

use grev_domain::{
    AccountId, Amount, AmountError, Date, ReconcileState, Scale, Split, SplitId, StatementId,
    StatementLineId, Transaction, TransactionId,
};
use grev_store::{LineState, OpenEntry, RuleRow, StatementLineRow, StoreError};
use jiff::ToSpan;

use crate::accounts::AccountIndex;
use crate::actions::validate;
use crate::api::{
    AccountProposal, ChooseForLine, CommandResult, Counted, Created, DuplicateProposal, EnterLines,
    InboxAccount, InboxLineView, InboxQuery, InboxRow, InboxShow, InboxView, LearnedExample,
    LineIds, MatchLine, MatchProposal, PaymentProposal, PaymentProposalItem, PaymentShare,
    Proposal, ProposalLevel, ProposalSource, RecordPayment, TransferProposal,
};
use crate::app::{App, Done, Subject, commands};
use crate::business::{PaymentFinder, PaymentPlan, ProposedPayment, write_payment};
use crate::error::AppError;
use crate::filter::{Candidate, Filter};
use crate::learn::{self, Learner};

/// A proposal this sure is ready to enter without a look.
const READY: u32 = 75;

/// A proposal less sure than this is not made at all.
const CHECK: u32 = 50;

/// The most rows one inbox query returns.
const MAX_ROWS: u32 = 1_000;

/// Past this many things changed at once, what the inbox learned is worked out afresh.
const CATCH_UP_LIMIT: u32 = 5_000;

/// How far apart, in days, a line and the transaction it matches may be dated. A cheque
/// can take weeks to be paid in, so when the numbers agree the window is wider.
const MATCH_DAYS: i64 = 7;
const CHEQUE_DAYS: i64 = 60;

/// How far apart the two sides of a transfer may be dated.
const TRANSFER_DAYS: i64 = 5;

/// Words that suggest money moving between the person's own accounts.
const TRANSFER_WORDS: &[&str] = &[
    "transfer",
    "xfer",
    "trf",
    "payment",
    "pmt",
    "savings",
    "overboeking",
    "umbuchung",
    "überweisung",
    "ueberweisung",
    "virement",
    "sparen",
];

/// An account the inbox proposes, and why.
#[derive(Clone, PartialEq, Debug)]
pub(crate) struct Guess {
    pub(crate) account: AccountId,
    pub(crate) source: ProposalSource,
    pub(crate) confidence: u32,
    /// The rule's name, when a rule made it.
    pub(crate) rule: Option<String>,
    pub(crate) examples: u32,
    /// The rule's wording for the transaction.
    pub(crate) description: Option<String>,
}

#[derive(Clone, PartialEq, Debug)]
pub(crate) enum Proposed {
    Account(Guess),
    Match {
        transaction: TransactionId,
        date: Date,
        description: String,
        confidence: u32,
    },
    Transfer {
        line: StatementLineId,
        account: AccountId,
        date: Date,
        confidence: u32,
    },
    Duplicate {
        line: StatementLineId,
        file_name: String,
        state: LineState,
        confidence: u32,
    },
    Payment(Box<ProposedPayment>),
    Nothing,
}

impl Proposed {
    fn level(&self) -> ProposalLevel {
        match self {
            Proposed::Account(guess) => match guess.source {
                ProposalSource::Chosen | ProposalSource::Rule => ProposalLevel::Ready,
                _ if guess.confidence >= READY => ProposalLevel::Ready,
                _ if guess.confidence >= CHECK => ProposalLevel::Check,
                _ => ProposalLevel::Choose,
            },
            Proposed::Match { confidence, .. } | Proposed::Transfer { confidence, .. } => {
                if *confidence >= READY {
                    ProposalLevel::Ready
                } else {
                    ProposalLevel::Check
                }
            }
            Proposed::Payment(payment) => {
                if payment.confidence >= READY {
                    ProposalLevel::Ready
                } else {
                    ProposalLevel::Check
                }
            }
            Proposed::Duplicate { .. } => ProposalLevel::Duplicate,
            Proposed::Nothing => ProposalLevel::Choose,
        }
    }
}

/// A waiting line, with what is proposed for it.
#[derive(Clone, Debug)]
pub(crate) struct Waiting {
    pub(crate) line: StatementLineRow,
    pub(crate) proposal: Proposed,
    /// The account it would be entered with, were it not a match, a transfer or a
    /// duplicate.
    pub(crate) fallback: Option<Guess>,
    /// The words it is compared by.
    words: Vec<String>,
    /// Everything a filter word is looked for in, in lower case.
    text: String,
    /// Whether it would go to a receivable or payable account with no one to say it is with,
    /// so that it cannot be entered as it is.
    needs_contact: bool,
}

impl Waiting {
    /// How sure the inbox is of what it proposes. A line that needs a contact is never ready.
    pub(crate) fn level(&self) -> ProposalLevel {
        match self.proposal.level() {
            ProposalLevel::Ready if self.needs_contact => ProposalLevel::Check,
            level => level,
        }
    }

    /// What the transaction it becomes will be called.
    pub(crate) fn description(&self) -> String {
        if let Proposed::Match { description, .. } = &self.proposal {
            return description.clone();
        }
        if let Proposed::Payment(payment) = &self.proposal {
            return self
                .line
                .description
                .clone()
                .unwrap_or_else(|| payment.name.clone());
        }
        let rule = match &self.proposal {
            Proposed::Account(guess) => guess.description.clone(),
            _ => self
                .fallback
                .as_ref()
                .and_then(|guess| guess.description.clone()),
        };
        self.line
            .description
            .clone()
            .or(rule)
            .unwrap_or_else(|| bank_wording(&self.line))
    }

    /// The account the money goes to or comes from, if one is proposed.
    fn other_account(&self) -> Option<AccountId> {
        match &self.proposal {
            Proposed::Account(guess) => Some(guess.account),
            Proposed::Transfer { account, .. } => Some(*account),
            Proposed::Payment(payment) => Some(payment.account),
            _ => None,
        }
    }
}

/// The bank's own wording for a line: who was paid, or failing that, the memo.
pub(crate) fn bank_wording(line: &StatementLineRow) -> String {
    if line.payee.trim().is_empty() {
        line.memo.clone()
    } else {
        line.payee.clone()
    }
}

/// The inbox as last worked out.
pub(crate) struct InboxCache {
    /// The latest change set when it was worked out.
    as_of: i64,
    pub(crate) waiting: Vec<Waiting>,
}

/// What the book's transactions have taught, shared by the inbox and the review of
/// documents, and caught up as the book changes.
pub(crate) struct LearnerCache {
    /// The latest change set when it was caught up.
    as_of: i64,
    learner: Learner,
}

pub(crate) fn days_apart(a: Date, b: Date) -> i64 {
    a.since(b)
        .map_or(i64::MAX, |span| i64::from(span.get_days()).abs())
}

fn shifted(date: Date, days: i64) -> Date {
    date.checked_add(days.days()).unwrap_or(date)
}

fn same_number(a: Option<&str>, b: Option<&str>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => {
            let a = a.trim().trim_start_matches('0');
            let b = b.trim().trim_start_matches('0');
            !a.is_empty() && a == b
        }
        _ => false,
    }
}

/// How sure the inbox is that a line is this transaction already in the book, or `None`
/// if it cannot be. The amount must be the same; then the nearer the date, the more alike
/// the words, and a cheque number in common, the surer.
pub(crate) fn match_score(
    line: &StatementLineRow,
    words: &[String],
    entry: &OpenEntry,
) -> Option<u32> {
    if entry.quantity != line.amount {
        return None;
    }
    let days = days_apart(line.post_date, entry.post_date);
    let numbers = same_number(line.number.as_deref(), entry.number.as_deref());
    let window = if numbers { CHEQUE_DAYS } else { MATCH_DAYS };
    if days > window {
        return None;
    }
    let date_points = if numbers {
        40 - days.min(40) / 2
    } else {
        40 - 5 * days
    };
    let theirs = learn::words(&format!("{} {}", entry.description, entry.memo));
    let word_points = (learn::overlap(words, &theirs) * 40.0).round() as i64;
    let number_points = if numbers { 20 } else { 0 };
    let score = (20 + date_points + word_points + number_points).clamp(0, 100);
    Some(u32::try_from(score).unwrap_or(0))
}

impl App {
    /// Runs `work` over the inbox as it now stands, worked out afresh first if the book has
    /// changed since it last was.
    pub(crate) fn with_inbox<T>(
        &self,
        index: &AccountIndex,
        work: impl FnOnce(&InboxCache) -> Result<T, AppError>,
    ) -> Result<T, AppError> {
        let latest = self.store.read().latest_change()?;
        let mut slot = self.inbox.borrow_mut();
        if slot.as_ref().is_none_or(|cache| cache.as_of != latest) {
            let waiting = self.with_learner(|learner| self.propose(index, learner))?;
            *slot = Some(InboxCache {
                as_of: latest,
                waiting,
            });
        }
        let Some(cache) = slot.as_ref() else {
            unreachable!("the inbox was just worked out");
        };
        work(cache)
    }

    /// Runs `work` with what the book's transactions have taught, caught up first with any
    /// change since it last was. `work` must not ask for the learner again.
    pub(crate) fn with_learner<T>(
        &self,
        work: impl FnOnce(&Learner) -> Result<T, AppError>,
    ) -> Result<T, AppError> {
        let latest = self.store.read().latest_change()?;
        {
            let mut slot = self.learner.borrow_mut();
            if slot.as_ref().is_none_or(|cache| cache.as_of != latest) {
                let learner = match slot.take() {
                    Some(mut cache) if cache.as_of < latest => {
                        if self.catch_up(&mut cache.learner, cache.as_of)? {
                            cache.learner
                        } else {
                            Learner::new(self.store.read().transaction_words()?)
                        }
                    }
                    _ => Learner::new(self.store.read().transaction_words()?),
                };
                *slot = Some(LearnerCache {
                    as_of: latest,
                    learner,
                });
            }
        }
        let slot = self.learner.borrow();
        let Some(cache) = slot.as_ref() else {
            unreachable!("the learner was just caught up");
        };
        work(&cache.learner)
    }

    /// Brings what the inbox learned up to date with the transactions changed since
    /// `since`. False when so much changed that learning afresh is quicker.
    fn catch_up(&self, learner: &mut Learner, since: i64) -> Result<bool, AppError> {
        let read = self.store.read();
        let Some(subjects) = read.subjects_since(since, CATCH_UP_LIMIT)? else {
            return Ok(false);
        };
        for subject in &subjects {
            if let Subject::Transaction(id) = Subject::of(subject) {
                let id: TransactionId = id.parse()?;
                match read.transaction_words_of(id)? {
                    Some(words) => learner.learn(&words),
                    None => learner.forget(id),
                }
            }
        }
        Ok(true)
    }

    /// Every waiting line, with what is proposed for it.
    fn propose(&self, index: &AccountIndex, learner: &Learner) -> Result<Vec<Waiting>, AppError> {
        let read = self.store.read();
        let lines = read.lines_in_state(LineState::Waiting, None)?;
        if lines.is_empty() {
            return Ok(Vec::new());
        }
        let rules: Vec<RuleRow> = read
            .rules()?
            .into_iter()
            .filter(|rule| rule.enabled)
            .collect();
        let mut filters: HashMap<u8, Vec<Filter>> = HashMap::new();

        // The account each line would be entered with on its own merits.
        let mut waiting = Vec::with_capacity(lines.len());
        for line in lines {
            let scale = index.commodity_of(line.account)?.scale;
            let parsed = filters.entry(scale.places()).or_insert_with(|| {
                rules
                    .iter()
                    .map(|rule| Filter::parse(&rule.condition, scale))
                    .collect()
            });
            let words = learn::words(&format!("{} {}", line.payee, line.memo));
            let text = searchable(&line);
            let fallback = guess(index, learner, &rules, parsed, &line, &text)?;
            waiting.push(Waiting {
                line,
                proposal: Proposed::Nothing,
                fallback,
                words,
                text,
                needs_contact: false,
            });
        }

        let mut by_account: HashMap<AccountId, Vec<usize>> = HashMap::new();
        for (at, item) in waiting.iter().enumerate() {
            by_account.entry(item.line.account).or_default().push(at);
        }
        let chosen = |item: &Waiting| {
            item.fallback
                .as_ref()
                .is_some_and(|guess| guess.source == ProposalSource::Chosen)
        };

        // Transactions already in the book that lines are.
        let mut matches: HashMap<usize, Proposed> = HashMap::new();
        for (account, members) in &by_account {
            let (first, last) = span_of(&waiting, members);
            let entries =
                read.open_entries(*account, shifted(first, -CHEQUE_DAYS), shifted(last, 10))?;
            if entries.is_empty() {
                continue;
            }
            let linked = read.linked_transactions(*account)?;
            let mut by_amount: HashMap<i64, Vec<usize>> = HashMap::new();
            for (at, entry) in entries.iter().enumerate() {
                if !linked.contains(&entry.transaction) {
                    by_amount
                        .entry(entry.quantity.minor())
                        .or_default()
                        .push(at);
                }
            }
            let mut scored: Vec<(u32, usize, usize)> = Vec::new();
            for &member in members {
                let item = &waiting[member];
                if chosen(item) {
                    continue;
                }
                for &at in by_amount
                    .get(&item.line.amount.minor())
                    .map(Vec::as_slice)
                    .unwrap_or_default()
                {
                    if let Some(score) = match_score(&item.line, &item.words, &entries[at])
                        && score >= CHECK
                    {
                        scored.push((score, member, at));
                    }
                }
            }
            // The surest pairs first; each line and each transaction is used once.
            scored.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
            let mut lines_used = HashSet::new();
            let mut entries_used = HashSet::new();
            for (score, member, at) in scored {
                if lines_used.contains(&member) || entries_used.contains(&at) {
                    continue;
                }
                lines_used.insert(member);
                entries_used.insert(at);
                let entry = &entries[at];
                matches.insert(
                    member,
                    Proposed::Match {
                        transaction: entry.transaction,
                        date: entry.post_date,
                        description: entry.description.clone(),
                        confidence: score,
                    },
                );
            }
        }

        // Transfers between two of the person's own accounts, both sides waiting.
        let mut transfers: HashMap<usize, Proposed> = HashMap::new();
        {
            let free = |at: usize| !matches.contains_key(&at) && !chosen(&waiting[at]);
            let mut by_amount: HashMap<i64, Vec<usize>> = HashMap::new();
            for at in (0..waiting.len()).filter(|at| free(*at)) {
                by_amount
                    .entry(waiting[at].line.amount.minor())
                    .or_default()
                    .push(at);
            }
            let mut scored: Vec<(u32, usize, usize)> = Vec::new();
            for at in (0..waiting.len()).filter(|at| free(*at)) {
                let item = &waiting[at];
                let Some(opposite) = item.line.amount.minor().checked_neg() else {
                    continue;
                };
                for &other in by_amount
                    .get(&opposite)
                    .map(Vec::as_slice)
                    .unwrap_or_default()
                {
                    let partner = &waiting[other];
                    if other <= at
                        || partner.line.account == item.line.account
                        || index.commodity_of(partner.line.account)?.id
                            != index.commodity_of(item.line.account)?.id
                    {
                        continue;
                    }
                    let days = days_apart(item.line.post_date, partner.line.post_date);
                    if days > TRANSFER_DAYS {
                        continue;
                    }
                    let score = if transfer_evidence(index, item, partner)
                        || transfer_evidence(index, partner, item)
                    {
                        90 - 10 * days
                    } else {
                        60 - 5 * days
                    };
                    let score = u32::try_from(score).unwrap_or(0);
                    if score >= CHECK {
                        scored.push((score, at, other));
                    }
                }
            }
            scored.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
            let mut used = HashSet::new();
            for (score, at, other) in scored {
                if used.contains(&at) || used.contains(&other) {
                    continue;
                }
                used.insert(at);
                used.insert(other);
                for (this, that) in [(at, other), (other, at)] {
                    transfers.insert(
                        this,
                        Proposed::Transfer {
                            line: waiting[that].line.id,
                            account: waiting[that].line.account,
                            date: waiting[that].line.post_date,
                            confidence: score,
                        },
                    );
                }
            }
        }

        // Lines that repeat one from another statement.
        let mut duplicates: HashMap<usize, Proposed> = HashMap::new();
        let mut file_names: HashMap<StatementId, String> = HashMap::new();
        for (account, members) in &by_account {
            let members: Vec<usize> = members
                .iter()
                .copied()
                .filter(|at| {
                    !matches.contains_key(at)
                        && !transfers.contains_key(at)
                        && !chosen(&waiting[*at])
                })
                .collect();
            if members.is_empty() {
                continue;
            }
            let (first, last) = span_of(&waiting, &members);
            let others = read.lines_between(*account, shifted(first, -1), shifted(last, 1))?;
            // A line can only repeat one with its amount, so each is compared with those
            // alone, in the same order: not every line of a long statement with every other.
            let mut by_amount: HashMap<Amount, Vec<&StatementLineRow>> = HashMap::new();
            for other in &others {
                by_amount.entry(other.amount).or_default().push(other);
            }
            for at in members {
                let item = &waiting[at];
                let same_amount = by_amount
                    .get(&item.line.amount)
                    .map(Vec::as_slice)
                    .unwrap_or_default();
                let found = same_amount.iter().copied().find(|other| {
                    other.id != item.line.id
                        && other.statement != item.line.statement
                        && other.state != LineState::Dismissed
                        && other.amount == item.line.amount
                        && days_apart(other.post_date, item.line.post_date) <= 1
                        && !(other.bank_id.is_some() && other.bank_id == item.line.bank_id)
                        // Of two waiting lines, only the one imported later is in doubt.
                        && (other.state != LineState::Waiting || other.statement < item.line.statement)
                        && learn::overlap(
                            &item.words,
                            &learn::words(&format!("{} {}", other.payee, other.memo)),
                        ) >= 0.6
                });
                if let Some(other) = found {
                    let file_name = match file_names.get(&other.statement) {
                        Some(name) => name.clone(),
                        None => {
                            let name = read
                                .statement(other.statement)?
                                .map(|statement| statement.file_name)
                                .unwrap_or_default();
                            file_names.insert(other.statement, name.clone());
                            name
                        }
                    };
                    duplicates.insert(
                        at,
                        Proposed::Duplicate {
                            line: other.id,
                            file_name,
                            state: other.state,
                            confidence: if other.post_date == item.line.post_date {
                                80
                            } else {
                                70
                            },
                        },
                    );
                }
            }
        }

        // Payments of what contacts owe, or are owed.
        let book = self.open_book()?;
        let mut payments: HashMap<usize, Proposed> = HashMap::new();
        let finder = PaymentFinder::new(&read, index, &book)?;
        if !finder.is_empty() {
            for (at, item) in waiting.iter().enumerate() {
                if matches.contains_key(&at)
                    || transfers.contains_key(&at)
                    || duplicates.contains_key(&at)
                    || chosen(item)
                    || book.is_owed(item.line.account)
                {
                    continue;
                }
                let commodity = index.commodity_of(item.line.account)?.id;
                if let Some(payment) = finder.find(&item.line, commodity, &item.words) {
                    payments.insert(at, Proposed::Payment(Box::new(payment)));
                }
            }
        }

        for (at, item) in waiting.iter_mut().enumerate() {
            item.proposal = match &item.fallback {
                Some(guess) if guess.source == ProposalSource::Chosen => {
                    Proposed::Account(guess.clone())
                }
                fallback => matches
                    .remove(&at)
                    .or_else(|| transfers.remove(&at))
                    .or_else(|| duplicates.remove(&at))
                    .or_else(|| payments.remove(&at))
                    .or_else(|| fallback.clone().map(Proposed::Account))
                    .unwrap_or(Proposed::Nothing),
            };
            item.needs_contact = matches!(
                &item.proposal,
                Proposed::Account(guess) if book.is_owed(guess.account)
            );
        }
        Ok(waiting)
    }

    // -----------------------------------------------------------------------------------
    // Showing the inbox
    // -----------------------------------------------------------------------------------

    /// One window of the inbox.
    pub fn inbox_view(&self, query: &InboxQuery) -> Result<InboxView, AppError> {
        let book = self.book()?;
        let index = AccountIndex::load(self.store.read())?;
        let scope = query
            .account
            .as_deref()
            .map(|reference| index.resolve(reference).map(|row| row.account.id))
            .transpose()?;
        let scale = match scope {
            Some(account) => index.commodity_of(account)?.scale,
            None => index.commodity(book.base_currency)?.scale,
        };
        let filter = Filter::parse(query.filter.trim(), scale);
        let dismissed = self
            .store
            .read()
            .lines_in_state(LineState::Dismissed, scope)?;
        // Statements ready to reconcile against, for the first window only: later ones are
        // the same list of lines further down.
        let reconcile = if query.offset == 0 {
            self.statements_done(&index, scope)?
        } else {
            Vec::new()
        };

        self.with_inbox(&index, |cache| {
            let in_scope: Vec<&Waiting> = cache
                .waiting
                .iter()
                .filter(|item| scope.is_none_or(|account| item.line.account == account))
                .collect();
            let count_of = |level: ProposalLevel| {
                count(in_scope.iter().filter(|item| item.level() == level).count())
            };

            let mut accounts: Vec<InboxAccount> = Vec::new();
            let mut waiting_by_account: HashMap<AccountId, u32> = HashMap::new();
            for item in &cache.waiting {
                *waiting_by_account.entry(item.line.account).or_default() += 1;
            }
            for (account, waiting) in waiting_by_account {
                accounts.push(InboxAccount {
                    account: index.account_ref(account)?,
                    waiting,
                });
            }
            accounts.sort_by(|a, b| a.account.path.cmp(&b.account.path));

            let kept: Vec<InboxRowSource<'_>> = if query.show == InboxShow::Dismissed {
                dismissed
                    .iter()
                    .filter(|line| {
                        if filter.is_empty() {
                            return true;
                        }
                        let text = searchable(line);
                        let mut candidate = line_candidate(line, &[]);
                        candidate.text = &text;
                        filter.matches(&candidate)
                    })
                    .map(InboxRowSource::Put)
                    .collect()
            } else {
                in_scope
                    .iter()
                    .copied()
                    .filter(|item| match query.show {
                        InboxShow::All | InboxShow::Dismissed => true,
                        InboxShow::Ready => item.level() == ProposalLevel::Ready,
                        InboxShow::Check => item.level() == ProposalLevel::Check,
                        InboxShow::Choose => item.level() == ProposalLevel::Choose,
                        InboxShow::Duplicates => item.level() == ProposalLevel::Duplicate,
                    })
                    .filter(|item| {
                        if filter.is_empty() {
                            return true;
                        }
                        let path = item
                            .other_account()
                            .and_then(|account| index.path_of(account))
                            .map(str::to_lowercase);
                        let accounts: Vec<String> = path.into_iter().collect();
                        let mut candidate = line_candidate(&item.line, &accounts);
                        candidate.text = &item.text;
                        filter.matches(&candidate)
                    })
                    .map(InboxRowSource::Waiting)
                    .collect()
            };

            let start = (query.offset as usize).min(kept.len());
            let end = start
                .saturating_add(query.limit.min(MAX_ROWS) as usize)
                .min(kept.len());
            let mut rows = Vec::with_capacity(end - start);
            for (position, source) in kept[start..end].iter().enumerate() {
                let position = count(start + position);
                rows.push(match source {
                    InboxRowSource::Waiting(item) => self.inbox_row(&index, item, position)?,
                    InboxRowSource::Put(line) => put_aside_row(&index, line, position)?,
                });
            }

            Ok(InboxView {
                total_count: count(in_scope.len()),
                match_count: count(kept.len()),
                offset: count(start),
                rows,
                ready: count_of(ProposalLevel::Ready),
                check: count_of(ProposalLevel::Check),
                choose: count_of(ProposalLevel::Choose),
                duplicates: count_of(ProposalLevel::Duplicate),
                dismissed: count(dismissed.len()),
                accounts,
                ignored: filter.ignored.clone(),
                reconcile,
            })
        })
    }

    fn inbox_row(
        &self,
        index: &AccountIndex,
        item: &Waiting,
        position: u32,
    ) -> Result<InboxRow, AppError> {
        let line = &item.line;
        let commodity = index.commodity_of(line.account)?;
        Ok(InboxRow {
            line_id: line.id.to_string(),
            index: position,
            account: index.account_ref(line.account)?,
            date: line.post_date.to_string(),
            payee: line.payee.clone(),
            memo: line.memo.clone(),
            number: line.number.clone(),
            amount: line.amount.to_decimal(commodity.scale),
            description: item.description(),
            state: line.state.into(),
            level: item.level(),
            proposal: proposal_view(index, &item.proposal)?,
        })
    }

    /// One line in full, with why the inbox proposes what it does.
    pub fn inbox_line_view(&self, id: &str) -> Result<InboxLineView, AppError> {
        let id: StatementLineId = id.trim().parse()?;
        let index = AccountIndex::load(self.store.read())?;
        let read = self.store.read();
        let line = read
            .statement_line(id)?
            .ok_or_else(|| AppError::LineNotFound { id: id.to_string() })?;
        let statement = read.statement(line.statement)?.ok_or_else(|| {
            AppError::Store(StoreError::Corrupt {
                what: format!("statement {} is missing", line.statement),
            })
        })?;

        let words = learn::words(&format!("{} {}", line.payee, line.memo));
        let entries = read.open_entries(
            line.account,
            shifted(line.post_date, -CHEQUE_DAYS),
            shifted(line.post_date, CHEQUE_DAYS),
        )?;
        let linked = read.linked_transactions(line.account)?;
        let mut candidates: Vec<MatchProposal> = entries
            .iter()
            .filter(|entry| {
                !linked.contains(&entry.transaction) || line.transaction == Some(entry.transaction)
            })
            .filter_map(|entry| {
                match_score(&line, &words, entry).map(|confidence| MatchProposal {
                    transaction_id: entry.transaction.to_string(),
                    date: entry.post_date.to_string(),
                    description: entry.description.clone(),
                    confidence,
                })
            })
            .collect();
        candidates.sort_by(|a, b| b.confidence.cmp(&a.confidence).then(a.date.cmp(&b.date)));
        candidates.truncate(5);

        self.with_inbox(&index, |cache| {
            let waiting = cache.waiting.iter().find(|item| item.line.id == id);
            let row = match waiting {
                Some(item) => self.inbox_row(&index, item, 0)?,
                None => put_aside_row(&index, &line, 0)?,
            };
            let account = waiting
                .and_then(|item| item.fallback.as_ref())
                .map(|guess| account_proposal(&index, guess))
                .transpose()?;
            let learned = self.with_learner(|learner| {
                Ok(learner.propose(
                    line.account,
                    &format!("{} {}", line.payee, line.memo),
                    &|account| index.is_category(account),
                ))
            })?;
            let examples = match learned {
                Some(learned) => {
                    let account = index.account_ref(learned.account)?;
                    learned
                        .evidence
                        .into_iter()
                        .map(|(description, count, date)| LearnedExample {
                            description,
                            account: account.clone(),
                            count,
                            date: date.to_string(),
                        })
                        .collect()
                }
                None => Vec::new(),
            };
            Ok(InboxLineView {
                row,
                bank_id: line.bank_id.clone(),
                kind: line.kind.clone(),
                value_date: line.value_date.map(|date| date.to_string()),
                hint: line.hint.clone(),
                statement_id: statement.id.to_string(),
                file_name: statement.file_name.clone(),
                imported_at: statement.imported_at.to_string(),
                account,
                candidates,
                examples,
            })
        })
    }

    // -----------------------------------------------------------------------------------
    // Acting on lines
    // -----------------------------------------------------------------------------------

    /// The waiting lines asked for, by id, as the inbox now proposes them.
    fn waiting_lines(
        &self,
        index: &AccountIndex,
        ids: &[String],
    ) -> Result<Vec<Waiting>, AppError> {
        let ids: Vec<StatementLineId> = ids
            .iter()
            .map(|id| id.trim().parse())
            .collect::<Result<_, _>>()?;
        self.with_inbox(index, |cache| {
            ids.iter()
                .map(
                    |id| match cache.waiting.iter().find(|item| item.line.id == *id) {
                        Some(item) => Ok(item.clone()),
                        None => Err(self.not_waiting(*id)),
                    },
                )
                .collect()
        })
    }

    /// Why a line is not in the inbox: it does not exist, or something has become of it.
    fn not_waiting(&self, id: StatementLineId) -> AppError {
        match self.store.read().statement_line(id) {
            Ok(Some(line)) => AppError::LineNotWaiting {
                payee: bank_wording(&line),
            },
            Ok(None) => AppError::LineNotFound { id: id.to_string() },
            Err(error) => error.into(),
        }
    }

    pub(crate) fn choose_for_line(&mut self, request: ChooseForLine) -> Result<Done, AppError> {
        let index = AccountIndex::load(self.store.read())?;
        let item = self
            .waiting_lines(&index, std::slice::from_ref(&request.line))?
            .remove(0);
        let line = &item.line;
        let account = match request.account.as_deref().map(str::trim) {
            None | Some("") => None,
            Some(reference) => {
                let row = index.resolve(reference)?;
                check_other_account(&index, line.account, row.account.id)?;
                Some(row.account.id)
            }
        };
        let description = request
            .description
            .map(|text| text.trim().to_owned())
            .filter(|text| !text.is_empty());

        let new = self.change(commands::INBOX_CHOOSE, &bank_wording(line));
        let id = line.id;
        let committed = self.store.write(&new, |writer| {
            writer.choose_for_line(id, account, description.as_deref())
        })?;
        Ok((
            CommandResult::LineChosen(Created { id: id.to_string() }),
            committed.change_set,
            committed.tables,
        ))
    }

    pub(crate) fn enter_lines(&mut self, request: &EnterLines) -> Result<Done, AppError> {
        let index = AccountIndex::load(self.store.read())?;
        let scope = request
            .account
            .as_deref()
            .map(|reference| index.resolve(reference).map(|row| row.account.id))
            .transpose()?;
        let mut asked = self.waiting_lines(&index, &request.lines)?;
        let everything: Vec<Waiting> =
            self.with_inbox(&index, |cache| Ok(cache.waiting.clone()))?;
        if request.ready {
            for item in &everything {
                if item.level() == ProposalLevel::Ready
                    && scope.is_none_or(|account| item.line.account == account)
                    && !asked.iter().any(|seen| seen.line.id == item.line.id)
                {
                    asked.push(item.clone());
                }
            }
        }

        let mut plans: Vec<Plan> = Vec::new();
        let mut settled: HashSet<StatementLineId> = HashSet::new();
        // What payments planned so far settle, so that two lines never settle one item twice.
        let mut taken: HashMap<(TransactionId, AccountId), i64> = HashMap::new();
        for item in &asked {
            if settled.contains(&item.line.id) {
                continue;
            }
            settled.insert(item.line.id);
            let plan = match &item.proposal {
                Proposed::Match { transaction, .. } => Plan::Match {
                    line: item.line.id,
                    account: item.line.account,
                    transaction: *transaction,
                    description: item.description(),
                },
                Proposed::Transfer { line: other, .. } => {
                    match everything.iter().find(|partner| partner.line.id == *other) {
                        Some(partner) if !settled.contains(other) => {
                            settled.insert(*other);
                            Plan::New {
                                lines: vec![item.line.id, partner.line.id],
                                transaction: self.transfer(&index, item, partner)?,
                            }
                        }
                        _ => self.new_entry(&index, item, item.fallback.as_ref())?,
                    }
                }
                Proposed::Account(guess) => self.new_entry(&index, item, Some(guess))?,
                Proposed::Payment(payment) => {
                    self.inbox_payment(&index, item, payment, &mut taken)?
                }
                Proposed::Duplicate { .. } | Proposed::Nothing => {
                    self.new_entry(&index, item, item.fallback.as_ref())?
                }
            };
            plans.push(plan);
        }
        if plans.is_empty() {
            return Ok((
                CommandResult::LinesEntered(Counted { count: 0 }),
                None,
                Vec::new(),
            ));
        }

        let lines: usize = plans.iter().map(Plan::lines).sum();
        let new = if lines == 1 {
            self.change(commands::INBOX_ENTER, &plans[0].description())
        } else {
            self.change(commands::INBOX_ENTER_MANY, &lines.to_string())
        };
        let entered_at = new.stamp.at;
        let committed = self.store.write(&new, |writer| {
            for plan in &plans {
                match plan {
                    Plan::New { lines, transaction } => {
                        writer.insert_transaction(transaction, entered_at)?;
                        for line in lines {
                            writer.settle_line(*line, LineState::Entered, Some(transaction.id))?;
                        }
                    }
                    Plan::Match {
                        line,
                        account,
                        transaction,
                        ..
                    } => {
                        writer.mark_cleared(*transaction, *account)?;
                        writer.settle_line(*line, LineState::Matched, Some(*transaction))?;
                    }
                    Plan::Payment(payment) => write_payment(writer, payment, entered_at)?,
                }
            }
            Ok::<_, StoreError>(())
        })?;
        Ok((
            CommandResult::LinesEntered(Counted {
                count: count(lines),
            }),
            committed.change_set,
            committed.tables,
        ))
    }

    /// A new transaction for a line, against the account proposed or chosen.
    fn new_entry(
        &self,
        index: &AccountIndex,
        item: &Waiting,
        guess: Option<&Guess>,
    ) -> Result<Plan, AppError> {
        let line = &item.line;
        let Some(guess) = guess else {
            return Err(AppError::NeedsAccount {
                payee: bank_wording(line),
            });
        };
        check_other_account(index, line.account, guess.account)?;
        if self.open_book()?.is_owed(guess.account) {
            return Err(AppError::InboxNeedsContact {
                payee: bank_wording(line),
            });
        }
        let opposite = line.amount.checked_neg().ok_or(AmountError::Overflow)?;
        let transaction = self.entry(
            index,
            line,
            &item.description(),
            vec![
                (
                    line.account,
                    line.amount,
                    line.memo.clone(),
                    ReconcileState::Cleared,
                ),
                (
                    guess.account,
                    opposite,
                    String::new(),
                    ReconcileState::Unreconciled,
                ),
            ],
        )?;
        Ok(Plan::New {
            lines: vec![line.id],
            transaction,
        })
    }

    /// A payment the inbox proposed for a line, worked out afresh: each share no more than is
    /// still open once the payments planned before it in the same batch are counted.
    fn inbox_payment(
        &self,
        index: &AccountIndex,
        item: &Waiting,
        proposed: &ProposedPayment,
        taken: &mut HashMap<(TransactionId, AccountId), i64>,
    ) -> Result<Plan, AppError> {
        let line = &item.line;
        let scale = index.commodity_of(proposed.account)?.scale;
        let money_scale = index.commodity_of(line.account)?.scale;
        let book = self.open_book()?;
        let mut shares = Vec::with_capacity(proposed.shares.len());
        for share in &proposed.shares {
            let key = (share.txn, proposed.account);
            let open = book.open.get(&key).copied().unwrap_or(0).abs()
                - taken.get(&key).copied().unwrap_or(0);
            let amount = share.amount.min(open);
            if amount <= 0 {
                continue;
            }
            let discount = if amount == share.amount {
                share.discount
            } else {
                0
            };
            *taken.entry(key).or_insert(0) += amount;
            shares.push(PaymentShare {
                item: share.txn.to_string(),
                amount: Amount::from_minor(amount).to_decimal(scale),
                discount: if discount > 0 {
                    Amount::from_minor(discount).to_decimal(scale)
                } else {
                    String::new()
                },
            });
        }
        let request = RecordPayment {
            contact: proposed.party.to_string(),
            kind: proposed.kind,
            date: line.post_date.to_string(),
            account: line.account.to_string(),
            amount: Amount::from_minor(line.amount.minor().saturating_abs())
                .to_decimal(money_scale),
            owed_account: Some(proposed.account.to_string()),
            shares,
            write_off: String::new(),
            rate: None,
            number: line.number.clone().unwrap_or_default(),
            description: line.description.clone().unwrap_or_default(),
            line: Some(line.id.to_string()),
        };
        Ok(Plan::Payment(Box::new(self.plan_payment(&request, None)?)))
    }

    /// One transaction for both sides of a transfer, each side cleared, as both
    /// statements show it.
    fn transfer(
        &self,
        index: &AccountIndex,
        first: &Waiting,
        second: &Waiting,
    ) -> Result<Transaction, AppError> {
        let earlier = if second.line.post_date < first.line.post_date {
            second
        } else {
            first
        };
        self.entry(
            index,
            &earlier.line,
            &first.description(),
            vec![
                (
                    first.line.account,
                    first.line.amount,
                    first.line.memo.clone(),
                    ReconcileState::Cleared,
                ),
                (
                    second.line.account,
                    second.line.amount,
                    second.line.memo.clone(),
                    ReconcileState::Cleared,
                ),
            ],
        )
    }

    fn entry(
        &self,
        index: &AccountIndex,
        line: &StatementLineRow,
        description: &str,
        splits: Vec<(AccountId, Amount, String, ReconcileState)>,
    ) -> Result<Transaction, AppError> {
        let currency = index.commodity_of(line.account)?.clone();
        let transaction = Transaction {
            id: TransactionId::from_uuid(self.environment.new_uuid()),
            post_date: line.post_date,
            currency: currency.id,
            description: description.trim().to_owned(),
            number: line.number.clone(),
            notes: String::new(),
            splits: splits
                .into_iter()
                .map(|(account, amount, memo, reconcile)| Split {
                    id: SplitId::from_uuid(self.environment.new_uuid()),
                    account,
                    value: amount,
                    quantity: amount,
                    memo,
                    action: String::new(),
                    reconcile,
                })
                .collect(),
        };
        validate(&transaction, index, &currency, &[])?;
        Ok(transaction)
    }

    pub(crate) fn match_line(&mut self, request: &MatchLine) -> Result<Done, AppError> {
        let index = AccountIndex::load(self.store.read())?;
        let item = self
            .waiting_lines(&index, std::slice::from_ref(&request.line))?
            .remove(0);
        let line = &item.line;
        let transaction: TransactionId = request.transaction.trim().parse()?;
        let stored = self
            .store
            .read()
            .transaction(transaction)?
            .ok_or_else(|| AppError::TransactionNotFound {
                id: transaction.to_string(),
            })?
            .transaction;
        let moved: i128 = stored
            .splits
            .iter()
            .filter(|split| split.account == line.account)
            .map(|split| i128::from(split.quantity.minor()))
            .sum();
        if moved != i128::from(line.amount.minor()) {
            let scale = index.commodity_of(line.account)?.scale;
            return Err(AppError::MatchAmount {
                account: index.path_of(line.account).unwrap_or_default().to_owned(),
                amount: line.amount.to_decimal(scale),
            });
        }
        if self
            .store
            .read()
            .linked_transactions(line.account)?
            .contains(&transaction)
        {
            return Err(AppError::MatchTaken);
        }

        let new = self.change(commands::INBOX_MATCH, &stored.description);
        let (id, account) = (line.id, line.account);
        let committed = self.store.write(&new, |writer| {
            writer.mark_cleared(transaction, account)?;
            writer.settle_line(id, LineState::Matched, Some(transaction))
        })?;
        Ok((
            CommandResult::LineMatched(Created { id: id.to_string() }),
            committed.change_set,
            committed.tables,
        ))
    }

    pub(crate) fn dismiss_lines(&mut self, request: &LineIds) -> Result<Done, AppError> {
        let index = AccountIndex::load(self.store.read())?;
        let lines: Vec<StatementLineRow> = self
            .waiting_lines(&index, &request.lines)?
            .into_iter()
            .map(|item| item.line)
            .collect();
        self.settle_all(
            &lines,
            LineState::Dismissed,
            (commands::INBOX_DISMISS, commands::INBOX_DISMISS_MANY),
            CommandResult::LinesDismissed,
        )
    }

    pub(crate) fn restore_lines(&mut self, request: &LineIds) -> Result<Done, AppError> {
        let read = self.store.read();
        let mut lines = Vec::with_capacity(request.lines.len());
        for id in &request.lines {
            let id: StatementLineId = id.trim().parse()?;
            let line = read
                .statement_line(id)?
                .ok_or_else(|| AppError::LineNotFound { id: id.to_string() })?;
            if line.state != LineState::Dismissed {
                return Err(AppError::LineNotDismissed {
                    payee: bank_wording(&line),
                });
            }
            lines.push(line);
        }
        self.settle_all(
            &lines,
            LineState::Waiting,
            (commands::INBOX_RESTORE, commands::INBOX_RESTORE_MANY),
            CommandResult::LinesRestored,
        )
    }

    fn settle_all(
        &mut self,
        lines: &[StatementLineRow],
        state: LineState,
        (one, many): (&str, &str),
        result: fn(Counted) -> CommandResult,
    ) -> Result<Done, AppError> {
        if lines.is_empty() {
            return Ok((result(Counted { count: 0 }), None, Vec::new()));
        }
        let new = match lines {
            [only] => self.change(one, &bank_wording(only)),
            _ => self.change(many, &lines.len().to_string()),
        };
        let committed = self.store.write(&new, |writer| {
            for line in lines {
                writer.settle_line(line.id, state, None)?;
            }
            Ok::<_, StoreError>(())
        })?;
        Ok((
            result(Counted {
                count: count(lines.len()),
            }),
            committed.change_set,
            committed.tables,
        ))
    }
}

/// What entering a line, or a pair of them, will write.
enum Plan {
    /// A new transaction, and the lines it settles.
    New {
        lines: Vec<StatementLineId>,
        transaction: Transaction,
    },
    /// A transaction already in the book, which the line is.
    Match {
        line: StatementLineId,
        account: AccountId,
        transaction: TransactionId,
        description: String,
    },
    /// A payment, with what it settles.
    Payment(Box<PaymentPlan>),
}

impl Plan {
    fn lines(&self) -> usize {
        match self {
            Plan::New { lines, .. } => lines.len(),
            Plan::Match { .. } | Plan::Payment(_) => 1,
        }
    }

    fn description(&self) -> String {
        match self {
            Plan::New { transaction, .. } => transaction.description.clone(),
            Plan::Match { description, .. } => description.clone(),
            Plan::Payment(payment) => payment.transaction.description.clone(),
        }
    }
}

/// A row to show: a waiting line with its proposal, or one put aside.
enum InboxRowSource<'a> {
    Waiting(&'a Waiting),
    Put(&'a StatementLineRow),
}

/// The account a line would be entered with on its own merits: the person's choice, the
/// first rule that matches it, what earlier transactions like it were filed under, or the
/// category its statement named.
fn guess(
    index: &AccountIndex,
    learner: &Learner,
    rules: &[RuleRow],
    filters: &[Filter],
    line: &StatementLineRow,
    text: &str,
) -> Result<Option<Guess>, AppError> {
    let usable = |account: AccountId| check_other_account(index, line.account, account).is_ok();
    if let Some(account) = line.chosen_account {
        return Ok(Some(Guess {
            account,
            source: ProposalSource::Chosen,
            confidence: 100,
            rule: None,
            examples: 0,
            description: line.description.clone(),
        }));
    }
    let mut candidate = line_candidate(line, &[]);
    candidate.text = text;
    for (rule, filter) in rules.iter().zip(filters) {
        if rule.from_account.is_none_or(|from| from == line.account)
            && usable(rule.account)
            && !filter.is_empty()
            && filter.matches(&candidate)
        {
            return Ok(Some(Guess {
                account: rule.account,
                source: ProposalSource::Rule,
                confidence: 100,
                rule: Some(if rule.name.trim().is_empty() {
                    rule.condition.clone()
                } else {
                    rule.name.clone()
                }),
                examples: 0,
                description: rule.description.clone(),
            }));
        }
    }
    if let Some(learned) = learner.propose(
        line.account,
        &format!("{} {}", line.payee, line.memo),
        &|account| index.is_category(account),
    ) && usable(learned.account)
    {
        return Ok(Some(Guess {
            account: learned.account,
            source: ProposalSource::Learned,
            confidence: learned.confidence,
            rule: None,
            examples: learned.examples,
            description: None,
        }));
    }
    if let Some(hint) = &line.hint {
        let name = hint.trim().trim_start_matches('[').trim_end_matches(']');
        if let Ok(row) = index.resolve(name)
            && usable(row.account.id)
        {
            return Ok(Some(Guess {
                account: row.account.id,
                source: ProposalSource::Statement,
                confidence: 60,
                rule: None,
                examples: 0,
                description: None,
            }));
        }
    }
    Ok(None)
}

/// Whether money can go between a line's account and another: a different account, one
/// that can be posted to and is not closed, holding the same commodity.
fn check_other_account(
    index: &AccountIndex,
    own: AccountId,
    other: AccountId,
) -> Result<(), AppError> {
    if own == other {
        return Err(AppError::SameAccount);
    }
    let row = index.get(other).ok_or_else(|| AppError::AccountNotFound {
        reference: other.to_string(),
    })?;
    let path = || index.path_of(other).unwrap_or_default().to_owned();
    if row.account.placeholder {
        return Err(grev_domain::TransactionError::PlaceholderAccount { account: other }.into());
    }
    index.refuse_closed(other)?;
    if index.commodity_of(own)?.id != row.account.commodity {
        return Err(AppError::OtherCommodity { account: path() });
    }
    Ok(())
}

/// Whether a line says something that makes it look like a transfer to `to`'s account:
/// words such as transfer, the other account's name, or a proposal of that account.
fn transfer_evidence(index: &AccountIndex, from: &Waiting, to: &Waiting) -> bool {
    if from
        .fallback
        .as_ref()
        .is_some_and(|guess| guess.account == to.line.account)
    {
        return true;
    }
    if from
        .words
        .iter()
        .any(|word| TRANSFER_WORDS.contains(&word.as_str()))
    {
        return true;
    }
    index
        .get(to.line.account)
        .map(|row| learn::words(&row.account.name))
        .is_some_and(|name| !name.is_empty() && name.iter().all(|word| from.words.contains(word)))
}

/// The first and last dates among some waiting lines.
fn span_of(waiting: &[Waiting], members: &[usize]) -> (Date, Date) {
    let dates = members.iter().map(|at| waiting[*at].line.post_date);
    let first = dates.clone().min().unwrap_or(Date::constant(2000, 1, 1));
    let last = dates.max().unwrap_or(first);
    (first, last)
}

/// Everything a filter word is looked for in on a line, in lower case.
fn searchable(line: &StatementLineRow) -> String {
    format!(
        "{}\u{1f}{}\u{1f}{}\u{1f}{}",
        line.payee,
        line.memo,
        line.number.as_deref().unwrap_or_default(),
        line.description.as_deref().unwrap_or_default()
    )
    .to_lowercase()
}

/// A line as a filter sees it. The caller supplies the text when it has it worked out.
fn line_candidate<'a>(line: &StatementLineRow, accounts: &'a [String]) -> Candidate<'a> {
    Candidate {
        text: "",
        accounts,
        magnitude: line.amount.minor().saturating_abs(),
        direction: line.amount.signum(),
        date: line.post_date,
        state: ReconcileState::Unreconciled,
        links: 0,
        closing: false,
        description: "",
        others: 0,
        contact: "",
        document: None,
        found: 0,
    }
}

fn account_proposal(index: &AccountIndex, guess: &Guess) -> Result<AccountProposal, AppError> {
    Ok(AccountProposal {
        account: index.account_ref(guess.account)?,
        source: guess.source,
        confidence: guess.confidence,
        rule: guess.rule.clone(),
        examples: guess.examples,
    })
}

fn proposal_view(index: &AccountIndex, proposal: &Proposed) -> Result<Proposal, AppError> {
    Ok(match proposal {
        Proposed::Account(guess) => Proposal::Account(account_proposal(index, guess)?),
        Proposed::Match {
            transaction,
            date,
            description,
            confidence,
        } => Proposal::Match(MatchProposal {
            transaction_id: transaction.to_string(),
            date: date.to_string(),
            description: description.clone(),
            confidence: *confidence,
        }),
        Proposed::Transfer {
            line,
            account,
            date,
            confidence,
        } => Proposal::Transfer(TransferProposal {
            line_id: line.to_string(),
            account: index.account_ref(*account)?,
            date: date.to_string(),
            confidence: *confidence,
        }),
        Proposed::Duplicate {
            line,
            file_name,
            state,
            confidence,
        } => Proposal::Duplicate(DuplicateProposal {
            line_id: line.to_string(),
            file_name: file_name.clone(),
            state: (*state).into(),
            confidence: *confidence,
        }),
        Proposed::Payment(payment) => {
            let scale = index.commodity_of(payment.account)?.scale;
            Proposal::Payment(PaymentProposal {
                contact: payment.party.to_string(),
                contact_name: payment.name.clone(),
                kind: payment.kind,
                account: index.account_ref(payment.account)?,
                items: payment
                    .shares
                    .iter()
                    .map(|share| PaymentProposalItem {
                        transaction: share.txn.to_string(),
                        invoice: share.invoice.map(|invoice| invoice.to_string()),
                        kind: share.kind,
                        number: share.number.clone(),
                        date: share.date.to_string(),
                        amount: Amount::from_minor(share.amount).to_decimal(scale),
                        discount: if share.discount > 0 {
                            Amount::from_minor(share.discount).to_decimal(scale)
                        } else {
                            String::new()
                        },
                    })
                    .collect(),
                on_account: Amount::from_minor(payment.on_account).to_decimal(scale),
                confidence: payment.confidence,
            })
        }
        Proposed::Nothing => Proposal::Nothing,
    })
}

/// A row for a line that is not waiting: put aside, or entered.
fn put_aside_row(
    index: &AccountIndex,
    line: &StatementLineRow,
    position: u32,
) -> Result<InboxRow, AppError> {
    let scale: Scale = index.commodity_of(line.account)?.scale;
    Ok(InboxRow {
        line_id: line.id.to_string(),
        index: position,
        account: index.account_ref(line.account)?,
        date: line.post_date.to_string(),
        payee: line.payee.clone(),
        memo: line.memo.clone(),
        number: line.number.clone(),
        amount: line.amount.to_decimal(scale),
        description: line
            .description
            .clone()
            .unwrap_or_else(|| bank_wording(line)),
        state: line.state.into(),
        level: ProposalLevel::Choose,
        proposal: Proposal::Nothing,
    })
}

fn count(value: usize) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}
