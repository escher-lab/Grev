//! The filter language: what a person types to narrow a list of transactions.
//!
//! - **Words** are looked for anywhere: the description, number, memo and notes, and the
//!   other accounts' names and memos. Case does not matter. Every word must be found. A
//!   "quoted phrase" is looked for whole.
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
//!
//! A term the filter cannot understand, such as `amount>lots`, is reported back and left
//! out, rather than making the whole filter fail. A word with a colon that is not one of
//! these keys, such as `10:30`, is just a word.

use books_domain::{Amount, Date, ReconcileState, Scale};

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
    words: Vec<String>,
    accounts: Vec<String>,
    amounts: Vec<(Comparison, i64)>,
    from: Option<Date>,
    to: Option<Date>,
    states: Vec<ReconcileState>,
    /// 1 for money in, -1 for money out.
    directions: Vec<i64>,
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
}

impl Filter {
    /// Reads filter text. Amounts are read in a commodity with `scale` decimal places.
    pub(crate) fn parse(text: &str, scale: Scale) -> Filter {
        let mut filter = Filter::default();
        for token in tokens(text) {
            filter.add(&token, scale);
        }
        filter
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
    }

    /// The `account:` terms, as written. They look at where money went, which a statement
    /// line has not been given yet, so a rule cannot use them.
    pub(crate) fn account_terms(&self) -> Vec<String> {
        self.accounts
            .iter()
            .map(|account| format!("account:{account}"))
            .collect()
    }

    pub(crate) fn matches(&self, candidate: &Candidate<'_>) -> bool {
        self.words
            .iter()
            .all(|word| candidate.text.contains(word.as_str()))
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
    }

    fn add(&mut self, token: &str, scale: Scale) {
        let Some(split_at) = token.find([':', '>', '<', '=']) else {
            self.add_word(token);
            return;
        };
        let key = token[..split_at].to_lowercase();
        let rest = &token[split_at..];
        let understood = match key.as_str() {
            "amount" => self.add_amount(rest, scale),
            "account" | "from" | "to" | "state" | "money" => match rest.strip_prefix(':') {
                Some(value) => {
                    let value = unquote(value);
                    match key.as_str() {
                        "account" => self.add_account(value),
                        "from" => self.add_from(value),
                        "to" => self.add_to(value),
                        "money" => self.add_direction(value),
                        _ => self.add_state(value),
                    }
                }
                None => false,
            },
            // Not a key this filter knows: the whole token is something to look for.
            _ => {
                self.add_word(token);
                true
            }
        };
        if !understood {
            self.ignored.push(token.to_owned());
        }
    }

    fn add_word(&mut self, token: &str) {
        let word = unquote(token).trim().to_lowercase();
        if !word.is_empty() {
            self.words.push(word);
        }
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

    fn add_from(&mut self, value: &str) -> bool {
        match period(value) {
            Some((first, _)) => {
                self.from = Some(first);
                true
            }
            None => false,
        }
    }

    fn add_to(&mut self, value: &str) -> bool {
        match period(value) {
            Some((_, last)) => {
                self.to = Some(last);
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
        assert_eq!(
            period("2024-02"),
            Some((Date::constant(2024, 2, 1), Date::constant(2024, 2, 29)))
        );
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
}
