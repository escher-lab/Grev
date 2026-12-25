//! The filter language: what a person types to narrow a list of transactions, statement lines
//! or documents.
//!
//! - **Words** are looked for anywhere: the description, number, memo and notes, and the
//!   other accounts' names and memos. Case does not matter. Every word must be found. A
//!   "quoted phrase" is looked for whole. A document's words are also looked for in the
//!   text read from it, where a word is found from its start.
//! - **`account:groceries`** keeps transactions with a split in another account whose path
//!   contains "groceries". `account:"dining out"` for a name with a space.
//! - **`amount:54.20`**, **`amount>50`**, **`amount>=50`**, **`amount<10`** and
//!   **`amount<=10`** compare the size of the amount, whichever way it went.
//! - **`from:2026-01-01`** and **`to:2026-03-31`** bound the date. A year or a month
//!   stands for its first day in `from:` and its last in `to:`, so `from:2026-03 to:2026-03`
//!   is March.
//! - **`state:cleared`**, **`state:reconciled`** and **`state:unreconciled`**.
//! - **`money:in`** and **`money:out`** keep amounts that went into the account, or out of
//!   it: debits and credits, as a bank account sees them.
//! - In a register, a report or the Explorer, **`document:yes`** and **`document:no`** keep
//!   transactions with a document linked, or without one: spending with no receipt.
//!   **`closing:no`** leaves out closing entries, the year-end transactions that move income
//!   and expenses into equity, as an income statement does; **`closing:yes`** keeps only them.
//!   **`description:"Corner shop"`** keeps transactions described exactly so, case aside.
//!   **`split:yes`** keeps transactions split among two or more other accounts, and
//!   **`split:no`** those with just one other account. **`contact:"Harbor Lane"`** keeps
//!   transactions with a contact whose name contains the words.
//! - For documents, **`kind:receipt`** (or invoice, credit_note, statement, contract,
//!   other), **`supplier:grocer`**, **`state:waiting`** (or filed, superseded) and
//!   **`linked:no`** or **`linked:yes`**. `amount` is the total, and `from:` and `to:` the
//!   date on it.
//!
//! A term the filter cannot understand, such as `amount>lots`, or a key that means nothing
//! for the list at hand, such as `account:` for documents, is reported back and left out,
//! rather than making the whole filter fail. A word with a colon that is not one of these
//! keys, such as `10:30`, is just a word.

use grev_domain::{Amount, Date, ReconcileState, Scale};
use grev_store::{DocumentKind, DocumentState};

/// Which list a filter narrows, and so which keys it understands.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Language {
    /// Statement lines, in the inbox and in rules.
    Lines,
    /// An account's register: as for lines, and `document:`, `closing:`, `description:`,
    /// `split:` and `contact:`.
    Register,
    /// Reports and the Explorer: as for a register.
    Reports,
    /// Documents.
    Documents,
}

impl Language {
    fn knows(self, key: &str) -> bool {
        match self {
            Language::Lines => matches!(
                key,
                "account" | "amount" | "from" | "to" | "state" | "money"
            ),
            Language::Register | Language::Reports => {
                Language::Lines.knows(key)
                    || matches!(
                        key,
                        "document" | "closing" | "description" | "split" | "contact"
                    )
            }
            Language::Documents => matches!(
                key,
                "amount" | "from" | "to" | "state" | "kind" | "supplier" | "linked"
            ),
        }
    }
}

/// Every key some list understands. Another word before a colon is part of a word.
const KEYS: &[&str] = &[
    "account",
    "amount",
    "from",
    "to",
    "state",
    "money",
    "document",
    "kind",
    "supplier",
    "linked",
    "closing",
    "description",
    "split",
    "contact",
];

/// The most words whose finding in a document's text a candidate can carry.
pub(crate) const MOST_SEARCHED: usize = 64;

/// A word or "phrase" to look for, in lower case.
#[derive(Clone, PartialEq, Eq, Debug)]
struct Word {
    text: String,
    /// Whether it was quoted, to be found whole.
    phrase: bool,
}

/// What a document is, as a filter of documents looks at it.
pub(crate) struct DocumentFacts<'a> {
    pub(crate) kind: DocumentKind,
    pub(crate) state: DocumentState,
    /// Who it is from, in lower case.
    pub(crate) supplier: &'a str,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Comparison {
    Equal,
    Greater,
    GreaterOrEqual,
    Less,
    LessOrEqual,
}

impl Comparison {
    fn holds(self, left: i64, right: i64) -> bool {
        match self {
            Comparison::Equal => left == right,
            Comparison::Greater => left > right,
            Comparison::GreaterOrEqual => left >= right,
            Comparison::Less => left < right,
            Comparison::LessOrEqual => left <= right,
        }
    }
}

/// A parsed filter.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub(crate) struct Filter {
    words: Vec<Word>,
    accounts: Vec<String>,
    amounts: Vec<(Comparison, i64)>,
    from: Option<Date>,
    to: Option<Date>,
    states: Vec<ReconcileState>,
    /// 1 for money in, -1 for money out.
    directions: Vec<i64>,
    /// Whether something is linked: a document to a transaction, or a document to anything.
    linked: Vec<bool>,
    /// Whether a transaction is a closing entry.
    closing: Vec<bool>,
    /// Whole descriptions, in lower case, each of which a transaction's must be.
    descriptions: Vec<String>,
    /// Whether a transaction is split among several other accounts.
    split: Vec<bool>,
    /// Words each of which the name of the transaction's contact must contain, in lower case.
    contacts: Vec<String>,
    kinds: Vec<DocumentKind>,
    suppliers: Vec<String>,
    document_states: Vec<DocumentState>,
    /// Terms that could not be understood.
    pub(crate) ignored: Vec<String>,
}

/// What a filter is tested against. Text is expected in lower case already.
pub(crate) struct Candidate<'a> {
    /// Everything a word may be found in, joined.
    pub(crate) text: &'a str,
    /// The paths of the other accounts.
    pub(crate) accounts: &'a [String],
    /// The size of the amount in the commodity's smallest unit, without its sign.
    pub(crate) magnitude: i64,
    /// Which way the amount went: 1 into the account, -1 out of it, 0 for nothing.
    pub(crate) direction: i64,
    pub(crate) date: Date,
    pub(crate) state: ReconcileState,
    /// How many documents a transaction has, or how many things a document is linked to.
    pub(crate) links: u32,
    /// Whether the transaction is a closing entry.
    pub(crate) closing: bool,
    /// The transaction's description, in lower case.
    pub(crate) description: &'a str,
    /// How many accounts other than the candidate's own the transaction touches.
    pub(crate) others: u32,
    /// The name of the transaction's contact, in lower case; empty for none.
    pub(crate) contact: &'a str,
    /// A document's own facts, where documents are filtered.
    pub(crate) document: Option<DocumentFacts<'a>>,
    /// Which words were found in a document's text, each by its place among the filter's
    /// words, as bits.
    pub(crate) found: u64,
}

impl Filter {
    /// Reads filter text for statement lines. Amounts are read in a commodity with `scale`
    /// decimal places.
    pub(crate) fn parse(text: &str, scale: Scale) -> Filter {
        Filter::parse_in(Language::Lines, text, scale)
    }

    /// Reads filter text for one kind of list.
    pub(crate) fn parse_in(language: Language, text: &str, scale: Scale) -> Filter {
        let mut filter = Filter::default();
        for token in tokens(text) {
            filter.add(&token, scale, language);
        }
        filter
    }

    /// Whether it looks at what a transaction says, so that the text and description a
    /// candidate carries matter: words to look for, or whole descriptions.
    pub(crate) fn has_words(&self) -> bool {
        !self.words.is_empty() || !self.descriptions.is_empty()
    }

    /// Whether it has `contact:` terms, so that the contact a candidate carries matters.
    pub(crate) fn has_contacts(&self) -> bool {
        !self.contacts.is_empty()
    }

    /// Whether it says anything about closing entries.
    pub(crate) fn has_closing(&self) -> bool {
        !self.closing.is_empty()
    }

    /// Whether it has `account:` terms, so that the other accounts a candidate carries matter.
    pub(crate) fn has_accounts(&self) -> bool {
        !self.accounts.is_empty()
    }

    /// Whether the filter keeps everything.
    pub(crate) fn is_empty(&self) -> bool {
        self.words.is_empty()
            && self.accounts.is_empty()
            && self.amounts.is_empty()
            && self.from.is_none()
            && self.to.is_none()
            && self.states.is_empty()
            && self.directions.is_empty()
            && self.linked.is_empty()
            && self.closing.is_empty()
            && self.descriptions.is_empty()
            && self.split.is_empty()
            && self.contacts.is_empty()
            && self.kinds.is_empty()
            && self.suppliers.is_empty()
            && self.document_states.is_empty()
    }

    /// The words to look for in documents' text, each by its place among the filter's words,
    /// as full-text queries: a word found from its start, a phrase whole. Words with nothing
    /// to search by, such as a lone dash, are left out.
    pub(crate) fn text_queries(&self) -> Vec<(usize, String)> {
        self.words
            .iter()
            .enumerate()
            .take(MOST_SEARCHED)
            .filter(|(_, word)| word.text.chars().any(char::is_alphanumeric))
            .map(|(place, word)| {
                let quoted = format!("\"{}\"", word.text.replace('"', "\"\""));
                (
                    place,
                    if word.phrase {
                        quoted
                    } else {
                        format!("{quoted}*")
                    },
                )
            })
            .collect()
    }

    /// The `account:` terms, as written. They look at where money went, which a statement
    /// line has not been given yet, so a rule cannot use them.
    pub(crate) fn account_terms(&self) -> Vec<String> {
        self.accounts
            .iter()
            .map(|account| format!("account:{account}"))
            .collect()
    }

    /// Everything it looks for in accounts' paths, in lower case: its words, which are looked for
    /// there too, and what its `account:` terms ask for.
    pub(crate) fn sought_in_paths(&self) -> impl Iterator<Item = &str> {
        self.words
            .iter()
            .map(|word| word.text.as_str())
            .chain(self.accounts.iter().map(String::as_str))
    }

    pub(crate) fn matches(&self, candidate: &Candidate<'_>) -> bool {
        let found = |place: usize| place < MOST_SEARCHED && candidate.found & (1 << place) != 0;
        let document = candidate.document.as_ref();
        self.words
            .iter()
            .enumerate()
            .all(|(place, word)| candidate.text.contains(word.text.as_str()) || found(place))
            && self.accounts.iter().all(|wanted| {
                candidate
                    .accounts
                    .iter()
                    .any(|path| path.contains(wanted.as_str()))
            })
            && self
                .amounts
                .iter()
                .all(|(comparison, amount)| comparison.holds(candidate.magnitude, *amount))
            && self.from.is_none_or(|from| candidate.date >= from)
            && self.to.is_none_or(|to| candidate.date <= to)
            && (self.states.is_empty() || self.states.contains(&candidate.state))
            && (self.directions.is_empty() || self.directions.contains(&candidate.direction))
            && (self.linked.is_empty() || self.linked.contains(&(candidate.links > 0)))
            && (self.closing.is_empty() || self.closing.contains(&candidate.closing))
            && self
                .descriptions
                .iter()
                .all(|wanted| candidate.description == wanted)
            && (self.split.is_empty()
                || (candidate.others > 0 && self.split.contains(&(candidate.others > 1))))
            && self
                .contacts
                .iter()
                .all(|wanted| candidate.contact.contains(wanted.as_str()))
            && (self.kinds.is_empty()
                || document.is_some_and(|facts| self.kinds.contains(&facts.kind)))
            && self.suppliers.iter().all(|wanted| {
                document.is_some_and(|facts| facts.supplier.contains(wanted.as_str()))
            })
            && (self.document_states.is_empty()
                || document.is_some_and(|facts| self.document_states.contains(&facts.state)))
    }

    fn add(&mut self, token: &str, scale: Scale, language: Language) {
        let Some(split_at) = token.find([':', '>', '<', '=']) else {
            self.add_word(token);
            return;
        };
        let key = token[..split_at].to_lowercase();
        if !KEYS.contains(&key.as_str()) {
            // Not a key any filter knows: the whole token is something to look for.
            self.add_word(token);
            return;
        }
        let rest = &token[split_at..];
        let understood = language.knows(&key)
            && match key.as_str() {
                "amount" => self.add_amount(rest, scale),
                _ => match rest.strip_prefix(':') {
                    Some(value) => {
                        let value = unquote(value);
                        match key.as_str() {
                            "account" => self.add_account(value),
                            "from" => self.add_from(value),
                            "to" => self.add_to(value),
                            "money" => self.add_direction(value),
                            "state" if language == Language::Documents => {
                                self.add_document_state(value)
                            }
                            "state" => self.add_state(value),
                            "document" | "linked" => self.add_linked(value),
                            "closing" => self.add_closing(value),
                            "description" => self.add_description(value),
                            "split" => self.add_split(value),
                            "contact" => self.add_contact(value),
                            "kind" => self.add_kind(value),
                            _ => self.add_supplier(value),
                        }
                    }
                    None => false,
                },
            };
        if !understood {
            self.ignored.push(token.to_owned());
        }
    }

    fn add_word(&mut self, token: &str) {
        let word = unquote(token).trim().to_lowercase();
        if !word.is_empty() {
            self.words.push(Word {
                text: word,
                phrase: token.starts_with('"'),
            });
        }
    }

    fn add_linked(&mut self, value: &str) -> bool {
        let linked = match value.trim().to_lowercase().as_str() {
            "yes" | "y" | "true" => true,
            "no" | "n" | "false" | "none" => false,
            _ => return false,
        };
        if !self.linked.contains(&linked) {
            self.linked.push(linked);
        }
        true
    }

    fn add_closing(&mut self, value: &str) -> bool {
        let closing = match value.trim().to_lowercase().as_str() {
            "yes" | "y" | "true" => true,
            "no" | "n" | "false" => false,
            _ => return false,
        };
        if !self.closing.contains(&closing) {
            self.closing.push(closing);
        }
        true
    }

    /// A description is matched whole, spaces and all, so it is kept as written.
    fn add_description(&mut self, value: &str) -> bool {
        self.descriptions.push(value.to_lowercase());
        true
    }

    fn add_split(&mut self, value: &str) -> bool {
        let split = match value.trim().to_lowercase().as_str() {
            "yes" | "y" | "true" => true,
            "no" | "n" | "false" => false,
            _ => return false,
        };
        if !self.split.contains(&split) {
            self.split.push(split);
        }
        true
    }

    fn add_kind(&mut self, value: &str) -> bool {
        let wanted = value.trim().to_lowercase().replace(['-', ' '], "_");
        let kind = match wanted.as_str() {
            "credit" | "credit_note" | "credit_notes" => DocumentKind::CreditNote,
            other => match DocumentKind::from_stored(other)
                .or_else(|| other.strip_suffix('s').and_then(DocumentKind::from_stored))
            {
                Some(kind) => kind,
                None => return false,
            },
        };
        if !self.kinds.contains(&kind) {
            self.kinds.push(kind);
        }
        true
    }

    fn add_contact(&mut self, value: &str) -> bool {
        let wanted = value.trim().to_lowercase();
        if wanted.is_empty() {
            return false;
        }
        self.contacts.push(wanted);
        true
    }

    fn add_supplier(&mut self, value: &str) -> bool {
        let wanted = value.trim().to_lowercase();
        if wanted.is_empty() {
            return false;
        }
        self.suppliers.push(wanted);
        true
    }

    fn add_document_state(&mut self, value: &str) -> bool {
        let state = match value.trim().to_lowercase().as_str() {
            "waiting" | "review" | "to_review" => DocumentState::Waiting,
            "filed" => DocumentState::Filed,
            "superseded" | "replaced" => DocumentState::Superseded,
            _ => return false,
        };
        if !self.document_states.contains(&state) {
            self.document_states.push(state);
        }
        true
    }

    fn add_account(&mut self, value: &str) -> bool {
        let wanted = value.trim().to_lowercase();
        if wanted.is_empty() {
            return false;
        }
        self.accounts.push(wanted);
        true
    }

    fn add_amount(&mut self, rest: &str, scale: Scale) -> bool {
        let (comparison, value) = if let Some(value) = rest.strip_prefix(">=") {
            (Comparison::GreaterOrEqual, value)
        } else if let Some(value) = rest.strip_prefix("<=") {
            (Comparison::LessOrEqual, value)
        } else if let Some(value) = rest.strip_prefix('>') {
            (Comparison::Greater, value)
        } else if let Some(value) = rest.strip_prefix('<') {
            (Comparison::Less, value)
        } else if let Some(value) = rest.strip_prefix(':').or_else(|| rest.strip_prefix('=')) {
            (Comparison::Equal, value)
        } else {
            return false;
        };
        match Amount::parse_decimal(unquote(value).trim(), scale) {
            Ok(amount) => match amount.minor().checked_abs() {
                Some(magnitude) => {
                    self.amounts.push((comparison, magnitude));
                    true
                }
                None => false,
            },
            Err(_) => false,
        }
    }

    /// Like every term, each `from:` must hold, so the latest one given counts.
    fn add_from(&mut self, value: &str) -> bool {
        match period(value) {
            Some((first, _)) => {
                self.from = Some(self.from.map_or(first, |from| from.max(first)));
                true
            }
            None => false,
        }
    }

    /// Each `to:` must hold too, so the earliest one given counts.
    fn add_to(&mut self, value: &str) -> bool {
        match period(value) {
            Some((_, last)) => {
                self.to = Some(self.to.map_or(last, |to| to.min(last)));
                true
            }
            None => false,
        }
    }

    fn add_direction(&mut self, value: &str) -> bool {
        let direction = match value.trim().to_lowercase().as_str() {
            "in" => 1,
            "out" => -1,
            _ => return false,
        };
        if !self.directions.contains(&direction) {
            self.directions.push(direction);
        }
        true
    }

    fn add_state(&mut self, value: &str) -> bool {
        let state = match value.trim().to_lowercase().as_str() {
            "unreconciled" | "uncleared" | "n" => ReconcileState::Unreconciled,
            "cleared" | "c" => ReconcileState::Cleared,
            "reconciled" | "y" | "r" => ReconcileState::Reconciled,
            _ => return false,
        };
        if !self.states.contains(&state) {
            self.states.push(state);
        }
        true
    }
}

/// Splits filter text at spaces, keeping "quoted phrases" whole.
fn tokens(text: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    for c in text.chars() {
        if c == '"' {
            quoted = !quoted;
            current.push(c);
        } else if c.is_whitespace() && !quoted {
            if !current.is_empty() {
                tokens.push(std::mem::take(&mut current));
            }
        } else {
            current.push(c);
        }
    }
    if !current.is_empty() {
        tokens.push(current);
    }
    tokens
}

fn unquote(text: &str) -> &str {
    let text = text.strip_prefix('"').unwrap_or(text);
    text.strip_suffix('"').unwrap_or(text)
}

/// The first and last day of a period written as `YYYY`, `YYYY-MM` or `YYYY-MM-DD`.
fn period(text: &str) -> Option<(Date, Date)> {
    let text = text.trim();
    let parts: Vec<&str> = text.split('-').collect();
    let number = |part: &str, width: usize| -> Option<i16> {
        (part.len() == width && part.bytes().all(|b| b.is_ascii_digit()))
            .then(|| part.parse().ok())
            .flatten()
    };
    match parts.as_slice() {
        [year] => {
            let year = number(year, 4)?;
            Some((Date::new(year, 1, 1).ok()?, Date::new(year, 12, 31).ok()?))
        }
        [year, month] => {
            let first =
                Date::new(number(year, 4)?, i8::try_from(number(month, 2)?).ok()?, 1).ok()?;
            Some((first, first.last_of_month()))
        }
        [_, _, _] => {
            let day: Date = text.parse().ok()?;
            Some((day, day))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cents() -> Scale {
        Scale::new(2).unwrap()
    }

    fn parse(text: &str) -> Filter {
        Filter::parse(text, cents())
    }

    struct Row {
        text: String,
        accounts: Vec<String>,
        /// Negative for money out.
        cents: i64,
        date: Date,
        state: ReconcileState,
    }

    fn row(text: &str, account: &str, cents: i64, date: Date, state: ReconcileState) -> Row {
        Row {
            text: text.to_lowercase(),
            accounts: vec![account.to_lowercase()],
            cents,
            date,
            state,
        }
    }

    fn keeps(filter: &Filter, row: &Row) -> bool {
        filter.matches(&Candidate {
            text: &row.text,
            accounts: &row.accounts,
            magnitude: row.cents.saturating_abs(),
            direction: row.cents.signum(),
            date: row.date,
            state: row.state,
            links: 0,
            closing: false,
            description: row.text.split('\u{1f}').next().unwrap_or_default(),
            others: 1,
            contact: "",
            document: None,
            found: 0,
        })
    }

    fn shop() -> Row {
        row(
            "Weekly shop at the Co-op",
            "Expenses:Dining out",
            -5_420,
            Date::constant(2026, 3, 14),
            ReconcileState::Cleared,
        )
    }

    #[test]
    fn money_terms_keep_what_went_in_or_out() {
        assert!(keeps(&parse("money:out"), &shop()));
        assert!(!keeps(&parse("money:in"), &shop()));
        assert!(keeps(&parse("money:in money:out"), &shop()));
        assert_eq!(parse("money:sideways").ignored, ["money:sideways"]);
    }

    #[test]
    fn an_empty_filter_keeps_everything() {
        let filter = parse("   ");
        assert!(filter.is_empty());
        assert!(keeps(&filter, &shop()));
    }

    #[test]
    fn every_word_must_be_found_and_case_does_not_matter() {
        assert!(keeps(&parse("weekly CO-OP"), &shop()));
        assert!(!keeps(&parse("weekly market"), &shop()));
        assert!(keeps(&parse("\"shop at the\""), &shop()));
        assert!(!keeps(&parse("\"shop the\""), &shop()));
    }

    #[test]
    fn account_terms_look_at_the_other_accounts() {
        assert!(keeps(&parse("account:dining"), &shop()));
        assert!(keeps(&parse("account:\"dining out\""), &shop()));
        assert!(!keeps(&parse("account:groceries"), &shop()));
    }

    #[test]
    fn amounts_compare_the_size_whichever_way_it_went() {
        assert!(keeps(&parse("amount:54.20"), &shop()));
        assert!(keeps(&parse("amount=54.2"), &shop()));
        assert!(keeps(&parse("amount>50"), &shop()));
        assert!(keeps(&parse("amount>=54.20 amount<=54.20"), &shop()));
        assert!(!keeps(&parse("amount<54.20"), &shop()));
        assert!(keeps(&parse("amount>-50"), &shop()));
    }

    #[test]
    fn dates_bound_the_period_and_a_month_or_year_stands_for_all_of_it() {
        assert!(keeps(&parse("from:2026-03-14 to:2026-03-14"), &shop()));
        assert!(keeps(&parse("from:2026-03 to:2026-03"), &shop()));
        assert!(keeps(&parse("from:2026 to:2026"), &shop()));
        assert!(!keeps(&parse("from:2026-04"), &shop()));
        assert!(!keeps(&parse("to:2026-02"), &shop()));
        // Every term must hold: a second `from:` or `to:` narrows, never widens.
        assert!(!keeps(&parse("from:2026-03-15 from:2026-01"), &shop()));
        assert!(!keeps(&parse("to:2026-03-13 to:2026-12"), &shop()));
        assert_eq!(
            period("2024-02"),
            Some((Date::constant(2024, 2, 1), Date::constant(2024, 2, 29)))
        );
    }

    fn register(text: &str) -> Filter {
        Filter::parse_in(Language::Register, text, cents())
    }

    #[test]
    fn a_description_is_matched_whole_with_case_aside() {
        assert!(keeps(
            &register("description:\"weekly shop at the co-op\""),
            &shop()
        ));
        assert!(keeps(
            &register("description:\"Weekly Shop at the Co-op\""),
            &shop()
        ));
        // A part of it is not the whole of it.
        assert!(!keeps(&register("description:\"weekly shop\""), &shop()));
        assert!(!keeps(&register("description:Weekly"), &shop()));
        // Statement lines have no such key.
        assert_eq!(
            parse("description:\"weekly shop\"").ignored,
            ["description:\"weekly shop\""]
        );
        assert!(register("description:\"x\"").has_words());
    }

    #[test]
    fn split_says_how_many_other_accounts_a_transaction_touches() {
        let filter = |text: &str, others: u32| {
            let row = shop();
            register(text).matches(&Candidate {
                text: &row.text,
                accounts: &row.accounts,
                magnitude: 5_420,
                direction: -1,
                date: row.date,
                state: row.state,
                links: 0,
                closing: false,
                description: &row.text,
                others,
                contact: "",
                document: None,
                found: 0,
            })
        };
        assert!(filter("split:no", 1));
        assert!(!filter("split:no", 2));
        assert!(filter("split:yes", 3));
        assert!(!filter("split:yes", 1));
        // A transaction that touches no other account is neither.
        assert!(!filter("split:yes", 0) && !filter("split:no", 0));
        assert_eq!(register("split:maybe").ignored, ["split:maybe"]);
    }

    #[test]
    fn state_terms_keep_any_of_the_states_named() {
        assert!(keeps(&parse("state:cleared"), &shop()));
        assert!(!keeps(&parse("state:reconciled"), &shop()));
        assert!(keeps(&parse("state:reconciled state:cleared"), &shop()));
    }

    #[test]
    fn terms_that_cannot_be_understood_are_reported_and_left_out() {
        let filter = parse("shop amount>lots from:soon state:maybe account: to>2026");
        assert_eq!(
            filter.ignored,
            [
                "amount>lots",
                "from:soon",
                "state:maybe",
                "account:",
                "to>2026"
            ]
        );
        assert!(keeps(&filter, &shop()));
        assert!(!filter.is_empty());
    }

    #[test]
    fn an_unknown_key_is_just_a_word_to_look_for() {
        let filter = parse("10:30");
        assert!(filter.ignored.is_empty());
        assert!(!keeps(&filter, &shop()));
        let at = row(
            "Taxi at 10:30",
            "Transport",
            900,
            Date::constant(2026, 1, 1),
            ReconcileState::Unreconciled,
        );
        assert!(keeps(&filter, &at));
    }

    #[test]
    fn more_decimal_places_than_the_commodity_has_are_not_rounded_away() {
        let filter = parse("amount>54.205");
        assert_eq!(filter.ignored, ["amount>54.205"]);
    }

    /// A receipt from the Corner Grocer, as a filter of documents sees it.
    fn receipt(links: u32, found: u64) -> Candidate<'static> {
        Candidate {
            text: "corner grocer\u{1f}receipt-0412.pdf\u{1f}",
            accounts: &[],
            magnitude: 5_420,
            direction: 0,
            date: Date::constant(2026, 3, 14),
            state: ReconcileState::Unreconciled,
            links,
            closing: false,
            description: "",
            others: 0,
            contact: "",
            document: Some(DocumentFacts {
                kind: DocumentKind::Receipt,
                state: DocumentState::Filed,
                supplier: "corner grocer",
            }),
            found,
        }
    }

    fn documents(text: &str) -> Filter {
        Filter::parse_in(Language::Documents, text, cents())
    }

    #[test]
    fn document_terms_keep_their_kind_supplier_state_and_links() {
        assert!(documents("kind:receipt").matches(&receipt(1, 0)));
        assert!(documents("kind:receipts kind:invoice").matches(&receipt(1, 0)));
        assert!(!documents("kind:invoice").matches(&receipt(1, 0)));
        assert!(documents("kind:credit-note").ignored.is_empty());
        assert!(documents("supplier:grocer").matches(&receipt(1, 0)));
        assert!(documents("supplier:\"corner grocer\"").matches(&receipt(1, 0)));
        assert!(!documents("supplier:bakery").matches(&receipt(1, 0)));
        assert!(documents("state:filed").matches(&receipt(1, 0)));
        assert!(!documents("state:waiting").matches(&receipt(1, 0)));
        assert!(documents("linked:yes").matches(&receipt(1, 0)));
        assert!(!documents("linked:no").matches(&receipt(1, 0)));
        assert!(documents("linked:no").matches(&receipt(0, 0)));
        assert!(documents("amount:54.20 from:2026-03 to:2026-03").matches(&receipt(0, 0)));
        assert_eq!(
            documents("kind:napkin state:cleared account:food money:out").ignored,
            ["kind:napkin", "state:cleared", "account:food", "money:out"]
        );
    }

    #[test]
    fn a_word_is_found_in_the_record_or_in_the_text_read() {
        let filter = documents("grocer milk");
        assert!(!filter.matches(&receipt(0, 0)));
        // "milk" is the second word: found in the text read from the receipt.
        assert!(filter.matches(&receipt(0, 0b10)));
        assert!(!filter.matches(&receipt(0, 0b01)));
        assert_eq!(
            documents("milk \"oat milk\" - x\"y").text_queries(),
            [
                (0, "\"milk\"*".to_owned()),
                (1, "\"oat milk\"".to_owned()),
                (3, "\"x\"\"y\"*".to_owned())
            ]
        );
    }

    #[test]
    fn a_register_keeps_transactions_with_documents_or_without() {
        let filter = Filter::parse_in(Language::Register, "document:no", cents());
        assert!(filter.ignored.is_empty());
        assert!(keeps(&filter, &shop()));
        assert!(!filter.matches(&Candidate {
            links: 2,
            ..receipt(2, 0)
        }));
        // Statement lines have no documents.
        assert_eq!(parse("document:yes").ignored, ["document:yes"]);
        assert_eq!(parse("kind:receipt").ignored, ["kind:receipt"]);
    }

    #[test]
    fn a_register_keeps_transactions_with_a_contact_whose_name_has_the_words() {
        let row = shop();
        let with = |text: &str, contact: &str| {
            register(text).matches(&Candidate {
                text: &row.text,
                accounts: &row.accounts,
                magnitude: 5_420,
                direction: -1,
                date: row.date,
                state: row.state,
                links: 0,
                closing: false,
                description: &row.text,
                others: 1,
                contact,
                document: None,
                found: 0,
            })
        };
        assert!(with("contact:\"Harbor Lane\"", "harbor lane bakery"));
        assert!(with("contact:bakery", "harbor lane bakery"));
        assert!(!with("contact:\"harbor lane\"", "corner grocer"));
        // A transaction with no one is with no contact a filter names.
        assert!(!with("contact:harbor", ""));
        // Every term must be found.
        assert!(!with("contact:harbor contact:grocer", "harbor lane bakery"));
        assert!(register("contact:harbor").has_contacts());
        assert!(!register("harbor").has_contacts());
        assert_eq!(register("contact:\"\"").ignored, ["contact:\"\""]);
        // Reports and the Explorer know contacts as a register does; statement lines and
        // documents have none, so far.
        assert!(
            Filter::parse_in(Language::Reports, "contact:harbor", cents())
                .ignored
                .is_empty()
        );
        assert_eq!(parse("contact:harbor").ignored, ["contact:harbor"]);
        assert_eq!(documents("contact:harbor").ignored, ["contact:harbor"]);
    }
}
