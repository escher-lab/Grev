//! The ledger as plain text, in the format that hledger and Ledger read. Written from their manuals.
//!
//! In that format a line break ends a line, two spaces end an account's name, a semicolon begins a
//! comment, and some words in a comment are acted on. Words from the book are put into it so that
//! they are none of these. Where that changes a name, the note beside the file says so.
//!
//! An amount in a transaction's own currency stands as it is. Any other says what it cost in that
//! currency as a whole, so that each transaction adds up to nothing exactly. A gain can also be kept
//! in an account of shares as an amount of money and no shares. The format has no way to say that,
//! so these amounts go to an account of their own, and every other balance is the book's.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::io::Write;

use grev_domain::{
    Account, AccountId, AccountKind, Amount, Commodity, CommodityId, CommodityKind, Date, PartyId,
    ReconcileState, Scale,
};
use grev_store::{LedgerSplit, LedgerTransaction, PriceRow};

use super::documents::Documents;
use super::{LEDGER_FILE, at};
use crate::accounts::AccountIndex;
use crate::app::App;
use crate::error::AppError;

/// The account for gains that are kept without shares, unless the book has one of this name.
const GAINS: &str = "Gains without shares";

/// Where an amount begins, if the account's name leaves room for that.
const AMOUNT_AT: usize = 48;

/// Words that hledger or Ledger acts on in a comment when a colon follows them.
const ACTED_ON: [&str; 22] = [
    "alias",
    "assert",
    "atcost-disposal",
    "conversion-posting",
    "cost-posting",
    "date",
    "date2",
    "feesplit-posting",
    "generated-posting",
    "generated-transaction",
    "lot-parent-assertion",
    "lots",
    "lotsplit-posting",
    "modified-transaction",
    "payee",
    "ptype",
    "retain",
    "start",
    "t",
    "type",
    "uuid",
    "value",
];

/// What the note has to tell of the file.
#[derive(Default)]
pub(super) struct Facts {
    /// The accounts that have another name there, by both names.
    pub(super) accounts: Vec<(String, String)>,
    pub(super) commodities: Vec<(String, String)>,
    /// How many descriptions, numbers, notes and memos are not quite as they are in the book.
    pub(super) words: u64,
    pub(super) gains: Option<Gains>,
}

/// The gains that are kept without shares.
pub(super) struct Gains {
    pub(super) account: String,
    pub(super) splits: u64,
}

/// Writes the whole ledger. `on` hears of each transaction.
pub(super) fn write(
    app: &App,
    documents: &Documents,
    file: &mut dyn Write,
    on: &mut dyn FnMut(u64) -> Result<(), AppError>,
) -> Result<Facts, AppError> {
    let queries = app.store.read();
    let index = AccountIndex::load(queries)?;
    let commodities = queries.commodities()?;
    let mut facts = Facts::default();
    let symbols = symbols(&commodities, &mut facts.commodities);
    let accounts = account_names(&index, &mut facts.accounts);
    let mut ledger = Ledger {
        contacts: queries
            .parties()?
            .into_iter()
            .map(|party| (party.id, party.name))
            .collect(),
        documents: documents.by_transaction(),
        gains: free_name(&accounts),
        symbols,
        accounts,
        index: &index,
        words: 0,
        gains_met: 0,
        text: String::new(),
    };

    ledger.head(&app.book_name()?);
    for commodity in &commodities {
        ledger.commodity(commodity)?;
    }
    for (row, _) in index.in_order() {
        ledger.account(&row.account);
    }
    let has_gains = queries.has_gains_without_shares()?;
    if has_gains {
        ledger.gains_account();
    }
    ledger.prices(&queries.all_prices()?)?;
    ledger.write_to(file)?;

    // A year at a time, so that a long history is never held whole.
    if let Some(first) = queries.first_post_date()? {
        let last = queries.last_post_date()?.unwrap_or(first);
        for year in first.year()..=last.year() {
            let day = |month, day| Date::new(year, month, day).expect("every year has it");
            for transaction in queries.ledger(Some(day(1, 1)), day(12, 31), true)? {
                ledger.transaction(&transaction)?;
                ledger.write_to(file)?;
                on(1)?;
            }
        }
    }
    facts.words = ledger.words;
    facts.gains = has_gains.then_some(Gains {
        account: ledger.gains,
        splits: ledger.gains_met,
    });
    Ok(facts)
}

/// A currency or a share as the file writes it.
struct Symbol {
    text: String,
    scale: Scale,
    /// Whether amounts keep noughts at their end, as money does.
    is_money: bool,
}

impl Symbol {
    fn amount(&self, units: i64) -> String {
        let mut text = Amount::from_minor(units).to_decimal(self.scale);
        if !self.is_money && text.contains('.') {
            let kept = text.trim_end_matches('0').trim_end_matches('.').len();
            text.truncate(kept);
        }
        text
    }
}

struct Ledger<'a> {
    index: &'a AccountIndex,
    symbols: HashMap<CommodityId, Symbol>,
    accounts: HashMap<AccountId, String>,
    contacts: HashMap<PartyId, String>,
    /// The files of each transaction's documents.
    documents: HashMap<grev_domain::TransactionId, Vec<&'a str>>,
    /// The account for gains without shares.
    gains: String,
    gains_met: u64,
    words: u64,
    /// What is still to be written to the file.
    text: String,
}

impl Ledger<'_> {
    fn write_to(&mut self, file: &mut dyn Write) -> Result<(), AppError> {
        file.write_all(self.text.as_bytes())
            .map_err(at(LEDGER_FILE.as_ref()))?;
        self.text.clear();
        Ok(())
    }

    fn head(&mut self, book: &str) {
        let _ = write!(
            self.text,
            "; {}\n; The whole ledger of this book. \"Read me.txt\" beside this file says how it was \
             made.\n\n",
            comment(book)
        );
    }

    fn symbol(&self, id: CommodityId) -> Result<&Symbol, AppError> {
        self.symbols
            .get(&id)
            .ok_or_else(|| missing(format!("commodity {id}")))
    }

    fn commodity(&mut self, commodity: &Commodity) -> Result<(), AppError> {
        let symbol = self.symbol(commodity.id)?;
        let mut lines = format!("commodity {}\n", symbol.text);
        if symbol.is_money && commodity.scale.places() > 0 {
            let one_thousand = Amount::from_minor(1_000 * commodity.scale.units_per_whole());
            let _ = writeln!(
                lines,
                "    format {} {}",
                one_thousand.to_decimal(commodity.scale),
                symbol.text
            );
        }
        let name = one_line(&commodity.name);
        if !name.is_empty() {
            let _ = writeln!(lines, "    note {name}");
        }
        lines.push('\n');
        self.text.push_str(&lines);
        Ok(())
    }

    fn account(&mut self, account: &Account) {
        let kind = match account.kind {
            AccountKind::Asset => 'A',
            AccountKind::Liability => 'L',
            AccountKind::Equity => 'E',
            AccountKind::Income => 'R',
            AccountKind::Expense => 'X',
        };
        let name = &self.accounts[&account.id];
        let _ = write!(self.text, "account {name}\n    ; type: {kind}\n");
        if let Some(code) = &account.code {
            let _ = writeln!(self.text, "    ; code: {}", comment(code));
        }
        let description = one_line(&account.description);
        if !description.is_empty() {
            let _ = writeln!(self.text, "    note {description}");
        }
        self.text.push('\n');
    }

    fn gains_account(&mut self) {
        let _ = write!(
            self.text,
            "account {}\n    ; type: E\n    note Gains and losses that the book keeps in accounts of \
             shares\n\n",
            self.gains
        );
    }

    /// Each day's price of a thing in a currency. Of several, the last is the one to go by.
    fn prices(&mut self, prices: &[PriceRow]) -> Result<(), AppError> {
        for (place, price) in prices.iter().enumerate() {
            let same = |next: &PriceRow| {
                (next.commodity, next.currency, next.date)
                    == (price.commodity, price.currency, price.date)
            };
            if prices.get(place + 1).is_some_and(same) {
                continue;
            }
            let line = format!(
                "P {} {} {} {}\n",
                price.date,
                self.symbol(price.commodity)?.text,
                price.price.to_decimal(0, 18),
                self.symbol(price.currency)?.text
            );
            self.text.push_str(&line);
        }
        if !prices.is_empty() {
            self.text.push('\n');
        }
        Ok(())
    }

    fn transaction(&mut self, transaction: &LedgerTransaction) -> Result<(), AppError> {
        let _ = write!(self.text, "{}", transaction.post_date);
        // What all its splits have in common is said of the transaction.
        let first = transaction.splits.first().map(|split| split.reconcile);
        let common = first.filter(|first| {
            let is_same = |split: &LedgerSplit| split.reconcile == *first;
            transaction.splits.iter().all(is_same)
        });
        if let Some(mark) = common.and_then(mark) {
            let _ = write!(self.text, " {mark}");
        }
        let description = self.kept(&transaction.description, description);
        let number = transaction.number.as_deref().unwrap_or_default();
        let number = self.kept(number, number_in_brackets);
        // One that begins like a mark or a number would be read as that. An empty number before it
        // says that this is none.
        if !number.is_empty() || description.starts_with(['*', '!', '(']) {
            let _ = write!(self.text, " ({number})");
        }
        if !description.is_empty() {
            let _ = write!(self.text, " {description}");
        }
        self.text.push('\n');

        if transaction.closing {
            self.text.push_str("    ; closing:\n");
        }
        let contact = transaction.party.and_then(|id| self.contacts.get(&id));
        if let Some(contact) = contact {
            let _ = writeln!(self.text, "    ; Contact: {}", comment(contact));
        }
        for path in self.documents.get(&transaction.id).into_iter().flatten() {
            let _ = writeln!(self.text, "    ; Document: {}", comment(path));
        }
        for line in transaction.notes.lines() {
            let line = self.kept(line, comment);
            if !line.is_empty() {
                let _ = writeln!(self.text, "    ; {line}");
            }
        }
        for split in &transaction.splits {
            let mark = if common.is_none() {
                mark(split.reconcile)
            } else {
                None
            };
            self.split(split, transaction.currency, mark)?;
        }
        self.text.push('\n');
        Ok(())
    }

    fn split(
        &mut self,
        split: &LedgerSplit,
        currency: CommodityId,
        mark: Option<char>,
    ) -> Result<(), AppError> {
        let id = split.account;
        let name = self
            .accounts
            .get(&id)
            .ok_or_else(|| missing(format!("account {id}")))?;
        let holds = self.index.commodity_of(id)?.id;
        let (own, money) = (self.symbol(holds)?, self.symbol(currency)?);
        let is_gain = holds != currency && split.quantity == 0 && split.value != 0;
        let amount = if holds == currency || is_gain {
            format!("{} {}", money.amount(split.value), money.text)
        } else {
            let mut amount = format!("{} {}", own.amount(split.quantity), own.text);
            if split.quantity != 0 {
                // What it cost has no sign of its own: it goes the way the amount goes.
                let cost = money.amount(split.value);
                let cost = cost.trim_start_matches('-');
                let _ = write!(amount, " @@ {cost} {}", money.text);
            }
            amount
        };
        let mut account = String::new();
        if let Some(mark) = mark {
            account.push(mark);
            account.push(' ');
        }
        account.push_str(if is_gain { &self.gains } else { name });
        let mut line = format!("    {account:<AMOUNT_AT$}  {amount}");
        let whose = is_gain.then(|| name.clone());

        let memo = self.kept(&split.memo, comment);
        if !memo.is_empty() {
            let _ = write!(line, "  ; {memo}");
        }
        line.push('\n');
        if let Some(whose) = whose {
            self.gains_met += 1;
            let _ = writeln!(line, "    ; Account: {}", comment(&whose));
        }
        self.text.push_str(&line);
        Ok(())
    }

    /// Words as `put` puts them into the file. Counts those that this changes, apart from white space
    /// around them.
    fn kept(&mut self, words: &str, put: fn(&str) -> Cow<'_, str>) -> String {
        let written = put(words);
        if written != words.trim() {
            self.words += 1;
        }
        written.into_owned()
    }
}

fn mark(state: ReconcileState) -> Option<char> {
    match state {
        ReconcileState::Reconciled => Some('*'),
        ReconcileState::Cleared => Some('!'),
        ReconcileState::Unreconciled => None,
    }
}

fn missing(what: String) -> AppError {
    grev_store::StoreError::Corrupt {
        what: format!("{what} is missing"),
    }
    .into()
}

/// Whether a character ends a line for some program, or is none that is read.
fn ends_a_line(c: char) -> bool {
    c.is_control() || matches!(c, '\u{2028}' | '\u{2029}')
}

/// `text` without white space around it, with some characters replaced.
fn replaced(text: &str, by: impl Fn(char) -> Option<char>) -> Cow<'_, str> {
    let text = text.trim();
    if text.chars().all(|c| by(c).is_none()) {
        return Cow::Borrowed(text);
    }
    let text: String = text.chars().map(|c| by(c).unwrap_or(c)).collect();
    Cow::Owned(text.trim().to_owned())
}

fn one_line(text: &str) -> Cow<'_, str> {
    replaced(text, |c| ends_a_line(c).then_some(' '))
}

/// A transaction's description, which a semicolon would end.
fn description(text: &str) -> Cow<'_, str> {
    replaced(text, |c| match c {
        ';' => Some(','),
        c => ends_a_line(c).then_some(' '),
    })
}

/// A transaction's number, which stands in round brackets.
fn number_in_brackets(text: &str) -> Cow<'_, str> {
    replaced(text, |c| match c {
        '(' => Some('['),
        ')' => Some(']'),
        ';' => Some(','),
        c => ends_a_line(c).then_some(' '),
    })
}

/// Words in a comment, where hledger and Ledger look for more than words. A name before a colon can
/// be one that they act on, two colons are the beginning of a formula, and a date in square brackets
/// is another date for the split.
fn comment(text: &str) -> Cow<'_, str> {
    let line = one_line(text);
    if !line.contains([':', '[']) {
        return line;
    }
    let mut written = String::with_capacity(line.len() + 4);
    let mut in_date = false;
    let mut letters = line.chars().peekable();
    while let Some(letter) = letters.next() {
        match letter {
            ':' => {
                let name = written
                    .rsplit(|c: char| c == ':' || c.is_whitespace())
                    .next()
                    .unwrap_or_default()
                    .trim_start_matches('_')
                    .to_lowercase();
                if written.ends_with(':') || ACTED_ON.contains(&name.as_str()) {
                    written.push(' ');
                }
                written.push(':');
            }
            '[' if letters
                .peek()
                .is_some_and(|next| next.is_ascii_digit() || "/-.=".contains(*next)) =>
            {
                in_date = true;
                written.push('(');
            }
            ']' if in_date => {
                in_date = false;
                written.push(')');
            }
            letter => written.push(letter),
        }
    }
    if written == *line {
        line
    } else {
        Cow::Owned(written)
    }
}

/// How each currency and share is written. No two are the same: one that would be is told apart by
/// its exchange, or by a number.
fn symbols(
    commodities: &[Commodity],
    renamed: &mut Vec<(String, String)>,
) -> HashMap<CommodityId, Symbol> {
    let mut taken = HashSet::new();
    let mut symbols = HashMap::with_capacity(commodities.len());
    // A currency keeps its code before a share does.
    let (money, others): (Vec<_>, Vec<_>) = commodities
        .iter()
        .partition(|commodity| commodity.kind == CommodityKind::Currency);
    for commodity in money.into_iter().chain(others) {
        let plain = |text: &str| {
            replaced(text, |c| match c {
                '"' => Some('\''),
                ';' => Some(','),
                c => ends_a_line(c).then_some(' '),
            })
            .into_owned()
        };
        let code = plain(&commodity.code);
        let with_exchange = (!commodity.exchange.is_empty())
            .then(|| format!("{code} {}", plain(&commodity.exchange)));
        let numbered = (2_u32..).map(|number| format!("{code} {number}"));
        let name = std::iter::once(code.clone())
            .chain(with_exchange)
            .chain(numbered)
            .find(|name| !taken.contains(name))
            .expect("there is always another number");
        taken.insert(name.clone());
        if name != commodity.code {
            let from = [commodity.code.as_str(), commodity.exchange.as_str()];
            renamed.push((from.join(" ").trim().to_owned(), name.clone()));
        }
        let is_plain = name.bytes().all(|byte| byte.is_ascii_alphabetic());
        symbols.insert(
            commodity.id,
            Symbol {
                text: if is_plain {
                    name
                } else {
                    format!("\"{name}\"")
                },
                scale: commodity.scale,
                is_money: commodity.kind == CommodityKind::Currency,
            },
        );
    }
    symbols
}

/// What each account is called there: its path, as far as the format allows. No two are the same.
fn account_names(
    index: &AccountIndex,
    renamed: &mut Vec<(String, String)>,
) -> HashMap<AccountId, String> {
    let mut taken: HashSet<String> = HashSet::new();
    let mut names: HashMap<AccountId, String> = HashMap::with_capacity(index.len());
    // Those above an account come before it.
    for (row, _) in index.in_order() {
        let account = &row.account;
        let own = account_name(&account.name);
        let path = match account.parent.and_then(|parent| names.get(&parent)) {
            Some(parent) => format!("{parent}{}{own}", Account::PATH_SEPARATOR),
            // What a line begins with can mean something else than a name.
            None if own.starts_with(|c: char| c.is_ascii_punctuation()) => format!("_{own}"),
            None => own,
        };
        let name = first_free(&path, &taken);
        taken.insert(name.clone());
        let from = index.path_of(account.id).unwrap_or_default();
        if name != from {
            renamed.push((from.to_owned(), name.clone()));
        }
        names.insert(account.id, name);
    }
    names
}

/// One name in an account's path. Two spaces would end it, a semicolon can begin a comment, and
/// braces are for lots of shares.
fn account_name(name: &str) -> String {
    let name = replaced(name, |c| match c {
        ';' => Some(','),
        '{' => Some('('),
        '}' => Some(')'),
        c => ends_a_line(c).then_some(' '),
    });
    let words: Vec<_> = name.split_whitespace().collect();
    if words.is_empty() {
        "_".to_owned()
    } else {
        words.join(" ")
    }
}

/// The account for gains without shares, by a name that no other has.
fn free_name(accounts: &HashMap<AccountId, String>) -> String {
    first_free(GAINS, &accounts.values().cloned().collect())
}

fn first_free(name: &str, taken: &HashSet<String>) -> String {
    std::iter::once(name.to_owned())
        .chain((2_u32..).map(|number| format!("{name} {number}")))
        .find(|name| !taken.contains(name))
        .expect("there is always another number")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_stay_on_their_line_and_say_nothing_to_the_program_that_reads_them() {
        for (words, expected) in [
            ("Rent for March", "Rent for March"),
            ("  Miete für März ", "Miete für März"),
            ("one\ninclude /etc/passwd", "one include /etc/passwd"),
            ("one\r\n\ttwo", "one   two"),
            ("one\u{2028}two\u{85}three", "one two three"),
            ("a; b", "a, b"),
        ] {
            assert_eq!(description(words), expected, "{words:?}");
        }
        for (words, expected) in [
            ("INV-0042", "INV-0042"),
            ("12 (b)", "12 [b]"),
            ("1\n2;3", "1 2,3"),
        ] {
            assert_eq!(number_in_brackets(words), expected, "{words:?}");
        }
    }

    #[test]
    fn a_comment_holds_nothing_that_is_acted_on() {
        for (words, expected) in [
            ("Paid at the till", "Paid at the till"),
            ("Order: 1234, by post", "Order: 1234, by post"),
            ("https://example.com/a", "https://example.com/a"),
            ("date: 2027-13-45", "date : 2027-13-45"),
            ("Date:yesterday", "Date :yesterday"),
            ("see :date:never", "see :date :never"),
            ("(type: X)", "(type: X)"),
            ("its type: X", "its type : X"),
            ("_ptype: x", "_ptype : x"),
            ("Payee: somebody", "Payee : somebody"),
            ("total:: 1 / 0", "total: : 1 / 0"),
            (":::", ": : :"),
            ("booked [2027-02-30]", "booked (2027-02-30)"),
            ("[=1/2] and [see page 3]", "(=1/2) and [see page 3]"),
            ("[[12]]", "[(12)]"),
            ("one\n; two", "one ; two"),
        ] {
            assert_eq!(comment(words), expected, "{words:?}");
        }
    }

    #[test]
    fn an_account_is_called_what_it_is_as_far_as_that_can_be() {
        for (name, expected) in [
            ("Groceries", "Groceries"),
            ("Bank  of   Somewhere", "Bank of Somewhere"),
            ("Tea; coffee", "Tea, coffee"),
            ("Shares {old}", "Shares (old)"),
            ("普通預金", "普通預金"),
            ("a\u{2028}b\u{a0}c", "a b c"),
            ("\u{2029}", "_"),
        ] {
            assert_eq!(account_name(name), expected, "{name:?}");
        }
    }
}
