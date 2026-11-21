//! Proposing an account for a statement line, or both accounts for a receipt, from what the
//! book has done before.
//!
//! Every transaction between two accounts teaches something: that its words go with that
//! pair. A line from a bank statement is proposed the account that the earlier transactions
//! with the most similar words used, words that few transactions share counting for more
//! than common ones. How sure the proposal is depends on how consistently those
//! transactions agree, how many there are, and how alike their words are. It is all worked
//! out from the book itself, on this computer.

use std::collections::{HashMap, HashSet};

use books_domain::{AccountId, Date, TransactionId};
use books_store::TransactionWords;

/// The most phrases a line is compared with. A line's rarest words find the phrases
/// worth comparing; a word that thousands of descriptions share adds little.
const MOST_COMPARED: usize = 400;

/// How alike a phrase's words must be to a line's to count at all.
const LEAST_SIMILAR: f64 = 0.5;

/// The words of a piece of text, as lines and transactions are compared by them: in lower
/// case, without punctuation, each once, and without the numbers banks fill descriptions
/// with: card numbers, references and dates.
pub(crate) fn words(text: &str) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    for part in text.split(|c: char| !c.is_alphanumeric()) {
        let length = part.chars().count();
        if length < 2 {
            continue;
        }
        let digits = part.chars().filter(char::is_ascii_digit).count();
        if digits * 2 >= length {
            continue;
        }
        let lower = part.to_lowercase();
        if !found.contains(&lower) {
            found.push(lower);
        }
    }
    found
}

/// How much two sets of words have in common: the share of the shorter that the longer
/// also has.
pub(crate) fn overlap(a: &[String], b: &[String]) -> f64 {
    let (short, long) = if a.len() <= b.len() { (a, b) } else { (b, a) };
    if short.is_empty() {
        return 0.0;
    }
    let shared = short.iter().filter(|word| long.contains(word)).count();
    shared as f64 / short.len() as f64
}

/// One transaction the learner has taken in.
struct Example {
    phrase: String,
    /// Its two accounts, with what it did to each.
    postings: [(AccountId, i64); 2],
    date: Date,
}

/// The transactions that share one set of words.
struct Phrase {
    /// How the latest of them was described.
    text: String,
    words: Vec<String>,
    latest: Date,
    /// For each account, the accounts on the other side, and how often.
    pairs: HashMap<AccountId, HashMap<AccountId, u32>>,
    count: u32,
}

/// What the learner proposes for a line.
#[derive(Clone, PartialEq, Debug)]
pub(crate) struct Learned {
    pub account: AccountId,
    /// From 0 to 99: only a rule or the person's own choice is certain.
    pub confidence: u32,
    /// How many earlier transactions agree.
    pub examples: u32,
    /// The phrases most like the line that point to the account: how each was last
    /// written, how many transactions had it, and the latest of them.
    pub evidence: Vec<(String, u32, Date)>,
}

/// The two accounts a document's supplier is usually paid between: the one money left, which
/// holds or owes money, and the income or expense account on the other side.
#[derive(Clone, PartialEq, Debug)]
pub(crate) struct LearnedPair {
    pub paid_from: AccountId,
    pub other: AccountId,
    /// From 0 to 99.
    pub confidence: u32,
    pub examples: u32,
}

/// One earlier transaction as a rule's condition sees it.
pub(crate) struct Earlier<'a> {
    pub text: &'a str,
    pub postings: &'a [(AccountId, i64); 2],
    pub date: Date,
}

pub(crate) struct Learner {
    examples: HashMap<TransactionId, Example>,
    phrases: HashMap<String, Phrase>,
    /// The phrases each word appears in.
    index: HashMap<String, HashSet<String>>,
}

impl Learner {
    pub(crate) fn new(all: Vec<TransactionWords>) -> Self {
        let mut learner = Learner {
            examples: HashMap::with_capacity(all.len()),
            phrases: HashMap::new(),
            index: HashMap::new(),
        };
        for words in &all {
            learner.learn(words);
        }
        learner
    }

    /// Takes in a transaction. Only one between exactly two accounts teaches anything:
    /// with more, which of them its words belong to cannot be told.
    pub(crate) fn learn(&mut self, transaction: &TransactionWords) {
        self.forget(transaction.transaction);
        let [(a, a_amount), (b, b_amount)] = match transaction.postings.as_slice() {
            [first, second] => [*first, *second],
            _ => return,
        };
        let found = words(&format!("{} {}", transaction.description, transaction.memo));
        if found.is_empty() {
            return;
        }
        let key = found.join(" ");
        let phrase = self.phrases.entry(key.clone()).or_insert_with(|| Phrase {
            text: transaction.description.clone(),
            words: found.clone(),
            latest: transaction.post_date,
            pairs: HashMap::new(),
            count: 0,
        });
        if transaction.post_date >= phrase.latest && !transaction.description.trim().is_empty() {
            phrase.latest = transaction.post_date;
            phrase.text = transaction.description.clone();
        }
        *phrase.pairs.entry(a).or_default().entry(b).or_default() += 1;
        *phrase.pairs.entry(b).or_default().entry(a).or_default() += 1;
        phrase.count += 1;
        if phrase.count == 1 {
            for word in &found {
                self.index
                    .entry(word.clone())
                    .or_default()
                    .insert(key.clone());
            }
        }
        self.examples.insert(
            transaction.transaction,
            Example {
                phrase: key,
                postings: [(a, a_amount.minor()), (b, b_amount.minor())],
                date: transaction.post_date,
            },
        );
    }

    /// Lets go of a transaction that has been changed or deleted.
    pub(crate) fn forget(&mut self, id: TransactionId) {
        let Some(example) = self.examples.remove(&id) else {
            return;
        };
        let Some(phrase) = self.phrases.get_mut(&example.phrase) else {
            return;
        };
        let [(a, _), (b, _)] = example.postings;
        for (side, other) in [(a, b), (b, a)] {
            if let Some(others) = phrase.pairs.get_mut(&side) {
                if let Some(count) = others.get_mut(&other) {
                    *count = count.saturating_sub(1);
                    if *count == 0 {
                        others.remove(&other);
                    }
                }
                if others.is_empty() {
                    phrase.pairs.remove(&side);
                }
            }
        }
        phrase.count = phrase.count.saturating_sub(1);
        if phrase.count == 0 {
            let words = phrase.words.clone();
            self.phrases.remove(&example.phrase);
            for word in words {
                if let Some(keys) = self.index.get_mut(&word) {
                    keys.remove(&example.phrase);
                    if keys.is_empty() {
                        self.index.remove(&word);
                    }
                }
            }
        }
    }

    /// How distinctive a word is: rare words weigh more than common ones.
    fn weight(&self, word: &str) -> f64 {
        let phrases = self.phrases.len() as f64;
        let containing = self.index.get(word).map_or(0, HashSet::len) as f64;
        ((phrases + 1.0) / (containing + 1.0)).ln() + 1.0
    }

    /// The account to propose for a line in `account` with this text, if earlier
    /// transactions suggest one. `category` says whether an account is an income or
    /// expense account: what a transaction in another bank account was filed under says
    /// something, at half the weight, about where a line like it in this one goes.
    /// The phrases most like a text, each with how alike it is, from 0.5 to 1. A text's
    /// rarest words find the phrases worth comparing.
    fn similar(&self, text: &str) -> Vec<(f64, &Phrase)> {
        let line = words(text);
        if line.is_empty() {
            return Vec::new();
        }
        let line_weight: f64 = line.iter().map(|word| self.weight(word)).sum();

        let mut rarest = line.clone();
        rarest.sort_by(|a, b| self.weight(b).total_cmp(&self.weight(a)));
        let mut compared: HashSet<&str> = HashSet::new();
        'gather: for word in &rarest {
            if let Some(keys) = self.index.get(word) {
                for key in keys {
                    compared.insert(key.as_str());
                    if compared.len() >= MOST_COMPARED {
                        break 'gather;
                    }
                }
            }
        }

        let mut found = Vec::new();
        for key in compared {
            let Some(phrase) = self.phrases.get(key) else {
                continue;
            };
            let phrase_weight: f64 = phrase.words.iter().map(|word| self.weight(word)).sum();
            if phrase_weight <= 0.0 || line_weight <= 0.0 {
                continue;
            }
            let shared: f64 = phrase
                .words
                .iter()
                .filter(|word| line.contains(word))
                .map(|word| self.weight(word))
                .sum();
            // How much of the earlier description the line has counts for more than how
            // much of the line the description has: banks add their own words.
            let similarity = 0.7 * shared / phrase_weight + 0.3 * shared / line_weight;
            if similarity >= LEAST_SIMILAR {
                found.push((similarity, phrase));
            }
        }
        found
    }

    pub(crate) fn propose(
        &self,
        account: AccountId,
        text: &str,
        category: &dyn Fn(AccountId) -> bool,
    ) -> Option<Learned> {
        // For each account: the weight of the votes for it, how many transactions they
        // stand for, and the phrases that cast them.
        struct Votes<'a> {
            weight: f64,
            count: u32,
            phrases: Vec<(f64, &'a Phrase, u32)>,
        }
        let mut votes: HashMap<AccountId, Votes<'_>> = HashMap::new();
        for (similarity, phrase) in self.similar(text) {
            let mut vote = |other: AccountId, count: u32, factor: f64| {
                let entry = votes.entry(other).or_insert_with(|| Votes {
                    weight: 0.0,
                    count: 0,
                    phrases: Vec::new(),
                });
                entry.weight += similarity * f64::from(count) * factor;
                entry.count += count;
                entry.phrases.push((similarity, phrase, count));
            };
            if let Some(others) = phrase.pairs.get(&account) {
                for (other, count) in others {
                    vote(*other, *count, 1.0);
                }
            }
            for (side, others) in &phrase.pairs {
                if *side == account {
                    continue;
                }
                for (other, count) in others {
                    if *other != account && category(*other) {
                        vote(*other, *count, 0.5);
                    }
                }
            }
        }

        let total: f64 = votes.values().map(|votes| votes.weight).sum();
        let (winner, best) = votes
            .into_iter()
            .max_by(|(_, a), (_, b)| a.weight.total_cmp(&b.weight))?;
        if total <= 0.0 {
            return None;
        }
        let share = best.weight / total;
        let support = f64::from(best.count);
        let alike = best
            .phrases
            .iter()
            .map(|(similarity, _, _)| *similarity)
            .fold(0.0, f64::max);
        let confidence = (100.0 * share * (support / (support + 1.0)) * alike).round();
        let mut evidence = best.phrases;
        evidence.sort_by(|a, b| b.0.total_cmp(&a.0).then(b.2.cmp(&a.2)));
        Some(Learned {
            account: winner,
            confidence: confidence.clamp(0.0, 99.0) as u32,
            examples: best.count,
            evidence: evidence
                .into_iter()
                .take(5)
                .map(|(_, phrase, count)| (phrase.text.clone(), count, phrase.latest))
                .collect(),
        })
    }

    /// The two accounts a supplier's earlier transactions moved money between, for a receipt
    /// or invoice from it: the account that holds or owes the money, and the income or
    /// expense account. `category` says which accounts are income or expense accounts.
    pub(crate) fn propose_pair(
        &self,
        text: &str,
        category: &dyn Fn(AccountId) -> bool,
    ) -> Option<LearnedPair> {
        let mut votes: HashMap<(AccountId, AccountId), (f64, u32, f64)> = HashMap::new();
        for (similarity, phrase) in self.similar(text) {
            for (side, others) in &phrase.pairs {
                if category(*side) {
                    continue;
                }
                for (other, count) in others {
                    if !category(*other) {
                        continue;
                    }
                    let entry = votes.entry((*side, *other)).or_insert((0.0, 0, 0.0));
                    entry.0 += similarity * f64::from(*count);
                    entry.1 += count;
                    entry.2 = entry.2.max(similarity);
                }
            }
        }
        let total: f64 = votes.values().map(|vote| vote.0).sum();
        let ((paid_from, other), (weight, count, alike)) = votes
            .into_iter()
            .max_by(|(_, a), (_, b)| a.0.total_cmp(&b.0))?;
        if total <= 0.0 {
            return None;
        }
        let support = f64::from(count);
        let confidence = (100.0 * (weight / total) * (support / (support + 1.0)) * alike).round();
        Some(LearnedPair {
            paid_from,
            other,
            confidence: confidence.clamp(0.0, 99.0) as u32,
            examples: count,
        })
    }

    /// The name, as the book last wrote it, of a payee whose every word a piece of text has:
    /// "Corner Grocer" for "CORNER GROCER LTD". The longest such name wins.
    pub(crate) fn known_name(&self, text: &str) -> Option<String> {
        let line = words(text);
        if line.is_empty() {
            return None;
        }
        let mut best: Option<(usize, u32, &str)> = None;
        let mut seen: HashSet<&str> = HashSet::new();
        for word in &line {
            let Some(keys) = self.index.get(word) else {
                continue;
            };
            if keys.len() > MOST_COMPARED {
                // A word too common to say whose name it is.
                continue;
            }
            for key in keys {
                if !seen.insert(key.as_str()) {
                    continue;
                }
                let Some(phrase) = self.phrases.get(key) else {
                    continue;
                };
                let name = words(&phrase.text);
                let fits = !name.is_empty()
                    && name.iter().all(|word| line.contains(word))
                    && name.iter().map(String::len).sum::<usize>() >= 4;
                if fits {
                    let better = best.is_none_or(|(length, count, _)| {
                        (name.len(), phrase.count) > (length, count)
                    });
                    if better {
                        best = Some((name.len(), phrase.count, phrase.text.as_str()));
                    }
                }
            }
        }
        best.map(|(_, _, text)| text.to_owned())
    }

    /// Every transaction taken in, as a rule's condition sees it.
    pub(crate) fn earlier(&self) -> impl Iterator<Item = Earlier<'_>> {
        self.examples.values().filter_map(|example| {
            let phrase = self.phrases.get(&example.phrase)?;
            Some(Earlier {
                text: &phrase.text,
                postings: &example.postings,
                date: example.date,
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;
    use books_domain::Amount;

    fn account(n: u128) -> AccountId {
        AccountId::from_uuid(Uuid::from_u128(n))
    }

    const CHECKING: u128 = 1;
    const CARD: u128 = 2;
    const GROCERIES: u128 = 10;
    const DINING: u128 = 11;
    const SAVINGS: u128 = 3;

    fn spent(id: u128, from: u128, to: u128, description: &str) -> TransactionWords {
        TransactionWords {
            transaction: TransactionId::from_uuid(Uuid::from_u128(1000 + id)),
            post_date: Date::constant(2026, 10, 1),
            description: description.into(),
            memo: String::new(),
            postings: vec![
                (account(to), Amount::from_minor(500)),
                (account(from), Amount::from_minor(-500)),
            ],
        }
    }

    fn category(account: AccountId) -> bool {
        account == self::account(GROCERIES) || account == self::account(DINING)
    }

    #[test]
    fn words_leave_out_numbers_and_punctuation() {
        assert_eq!(
            words("POS 4321 CORNER-GROCER, London 05/11 #A1B2C3D4"),
            ["pos", "corner", "grocer", "london"]
        );
        assert_eq!(words("Café 7eleven"), ["café", "7eleven"]);
    }

    #[test]
    fn many_agreeing_transactions_make_a_sure_proposal() {
        let history: Vec<TransactionWords> = (0..12)
            .map(|n| spent(n, CHECKING, GROCERIES, "Corner grocer"))
            .chain([spent(50, CHECKING, DINING, "Noodle bar")])
            .collect();
        let learner = Learner::new(history);
        let learned = learner
            .propose(account(CHECKING), "CORNER GROCER LONDON", &category)
            .unwrap();
        assert_eq!(learned.account, account(GROCERIES));
        assert_eq!(learned.examples, 12);
        assert!(learned.confidence >= 75, "{learned:?}");
        assert_eq!(learned.evidence[0].0, "Corner grocer");
    }

    #[test]
    fn one_example_or_disagreeing_ones_make_an_unsure_proposal() {
        let learner = Learner::new(vec![spent(1, CHECKING, GROCERIES, "Market stall")]);
        let learned = learner
            .propose(account(CHECKING), "MARKET STALL", &category)
            .unwrap();
        assert!(learned.confidence < 75, "{learned:?}");

        let split = Learner::new(vec![
            spent(1, CHECKING, GROCERIES, "Market stall"),
            spent(2, CHECKING, GROCERIES, "Market stall"),
            spent(3, CHECKING, DINING, "Market stall"),
            spent(4, CHECKING, DINING, "Market stall"),
        ]);
        let learned = split
            .propose(account(CHECKING), "MARKET STALL", &category)
            .unwrap();
        assert!(learned.confidence < 50, "{learned:?}");
    }

    #[test]
    fn unrelated_words_propose_nothing() {
        let learner = Learner::new(vec![spent(1, CHECKING, GROCERIES, "Corner grocer")]);
        assert_eq!(
            learner.propose(account(CHECKING), "AIRLINE TICKETS", &category),
            None
        );
    }

    #[test]
    fn what_another_card_was_filed_under_counts_at_half_weight() {
        let learner = Learner::new(vec![
            spent(1, CARD, GROCERIES, "Corner grocer"),
            spent(2, CARD, GROCERIES, "Corner grocer"),
        ]);
        let learned = learner
            .propose(account(CHECKING), "CORNER GROCER", &category)
            .unwrap();
        assert_eq!(learned.account, account(GROCERIES));
        // A transfer from the card to savings would not be proposed for checking: savings
        // is not a category.
        let transfers = Learner::new(vec![spent(1, CARD, SAVINGS, "Transfer")]);
        assert_eq!(
            transfers.propose(account(CHECKING), "TRANSFER", &category),
            None
        );
    }

    #[test]
    fn a_forgotten_transaction_no_longer_counts() {
        let first = spent(1, CHECKING, GROCERIES, "Corner grocer");
        let mut learner = Learner::new(vec![first.clone()]);
        learner.forget(first.transaction);
        assert_eq!(
            learner.propose(account(CHECKING), "CORNER GROCER", &category),
            None
        );
        assert!(learner.index.is_empty() && learner.phrases.is_empty());
    }
}
