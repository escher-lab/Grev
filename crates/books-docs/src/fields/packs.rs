//! The words the field rules look for, a pack for each language, kept as data in
//! `packs/documents/` and compiled in. Each pack has the labels of totals, taxes, dates and
//! numbers, the month names, the words of addresses and legal forms, and words common in the
//! language that tell it from the others.

use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

use serde::Deserialize;

use super::text::{Token, fold};

const FILES: [&str; 6] = [
    include_str!("../../../../packs/documents/en.json"),
    include_str!("../../../../packs/documents/de.json"),
    include_str!("../../../../packs/documents/fr.json"),
    include_str!("../../../../packs/documents/es.json"),
    include_str!("../../../../packs/documents/it.json"),
    include_str!("../../../../packs/documents/nl.json"),
];

#[derive(Deserialize)]
struct PackFile {
    language: String,
    day_first: Option<bool>,
    currency: Option<String>,
    detect: Vec<String>,
    months: Vec<Vec<String>>,
    total_strong: Vec<String>,
    total_weak: Vec<String>,
    subtotal: Vec<String>,
    tax: Vec<String>,
    tendered: Vec<String>,
    change: Vec<String>,
    date: Vec<String>,
    due: Vec<String>,
    number: Vec<String>,
    vat: Vec<String>,
    titles: Titles,
    address: Vec<String>,
    legal: Vec<String>,
}

/// The titles that head each kind of paper.
#[derive(Deserialize)]
struct Titles {
    receipt: Vec<String>,
    invoice: Vec<String>,
    credit_note: Vec<String>,
    statement: Vec<String>,
}

/// What kind of paper a title says a document is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Receipt,
    Invoice,
    CreditNote,
    Statement,
}

impl Kind {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Kind::Receipt => "receipt",
            Kind::Invoice => "invoice",
            Kind::CreditNote => "credit_note",
            Kind::Statement => "statement",
        }
    }
}

/// What a label says the words after it are.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Label {
    /// The total, said in a way nothing else is: "amount due", "Gesamtbetrag".
    TotalStrong,
    /// A word that often heads the total, but not only the total: "Total", "Summe".
    TotalWeak,
    Subtotal,
    Tax,
    /// How it was paid: "Card", "Cash", "Bar".
    Tendered,
    Change,
    Date,
    Due,
    Number,
    Vat,
    Title,
}

/// One label's words, folded. A first word written `*summe` matches any word ending so.
struct Phrase {
    label: Label,
    words: Vec<String>,
}

pub(crate) struct Pack {
    pub language: String,
    /// Whether the language writes a numeric date day first. English does either.
    pub day_first: Option<bool>,
    pub currency: Option<String>,
    detect: Vec<String>,
    /// For each month, from January, its names and their short forms.
    months: Vec<Vec<String>>,
    phrases: Vec<Phrase>,
    /// Each kind's titles, their words folded.
    titles: Vec<(Kind, Vec<String>)>,
    pub address: HashSet<String>,
    pub legal: HashSet<String>,
}

impl Pack {
    fn from_file(file: PackFile) -> Self {
        let mut phrases = Vec::new();
        let titles: Vec<(Kind, Vec<String>)> = [
            (Kind::Receipt, file.titles.receipt),
            (Kind::Invoice, file.titles.invoice),
            (Kind::CreditNote, file.titles.credit_note),
            (Kind::Statement, file.titles.statement),
        ]
        .into_iter()
        .flat_map(|(kind, names)| {
            names
                .into_iter()
                .map(move |name| (kind, name.split_whitespace().map(fold).collect()))
        })
        .collect();
        let groups = [
            (Label::TotalStrong, file.total_strong),
            (Label::TotalWeak, file.total_weak),
            (Label::Subtotal, file.subtotal),
            (Label::Tax, file.tax),
            (Label::Tendered, file.tendered),
            (Label::Change, file.change),
            (Label::Date, file.date),
            (Label::Due, file.due),
            (Label::Number, file.number),
            (Label::Vat, file.vat),
            (
                Label::Title,
                titles.iter().map(|(_, words)| words.join(" ")).collect(),
            ),
        ];
        for (label, words) in groups {
            for phrase in words {
                let words: Vec<String> = phrase
                    .split_whitespace()
                    .map(|word| {
                        if word.starts_with('*') {
                            word.to_owned()
                        } else {
                            fold(word)
                        }
                    })
                    .collect();
                if !words.is_empty() {
                    phrases.push(Phrase { label, words });
                }
            }
        }
        Self {
            language: file.language,
            day_first: file.day_first,
            currency: file.currency,
            detect: file.detect.iter().map(|word| fold(word)).collect(),
            months: file
                .months
                .into_iter()
                .map(|names| names.iter().map(|name| fold(name)).collect())
                .collect(),
            phrases,
            titles,
            address: file.address.iter().map(|word| fold(word)).collect(),
            legal: file.legal.iter().map(|word| fold(word)).collect(),
        }
    }

    /// The month a folded word names, from 1, if it names one.
    pub fn month(&self, word: &str) -> Option<u8> {
        self.months
            .iter()
            .position(|names| names.iter().any(|name| name == word))
            .and_then(|index| u8::try_from(index + 1).ok())
    }
}

/// The kind of paper a piece of text names when it begins with a title, such as "Tax invoice
/// No. 12", and how many of its tokens the title takes. The longest title wins.
pub(crate) fn title(tokens: &[Token], packs: &[&Pack]) -> Option<(Kind, usize)> {
    let mut best: Option<(Kind, usize)> = None;
    for pack in packs {
        for (kind, words) in &pack.titles {
            let fits = !words.is_empty()
                && words.len() <= tokens.len()
                && words
                    .iter()
                    .zip(tokens)
                    .all(|(word, token)| *word == token.folded);
            if fits && best.is_none_or(|(_, length)| words.len() > length) {
                best = Some((*kind, words.len()));
            }
        }
    }
    best
}

/// Every pack, read once.
pub(crate) fn packs() -> &'static [Pack] {
    static PACKS: OnceLock<Vec<Pack>> = OnceLock::new();
    PACKS.get_or_init(|| {
        FILES
            .iter()
            .map(|json| {
                let file: PackFile =
                    serde_json::from_str(json).expect("the packs are tested to be well formed");
                Pack::from_file(file)
            })
            .collect()
    })
}

/// A label found among a line's tokens, from its first token to its last.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Found {
    pub label: Label,
    pub first: usize,
    pub last: usize,
}

impl Found {
    fn length(&self) -> usize {
        self.last - self.first + 1
    }

    fn within(&self, other: &Found) -> bool {
        self.first >= other.first && self.last <= other.last && self.length() < other.length()
    }
}

fn word_matches(pattern: &str, token: &str) -> bool {
    match pattern.strip_prefix('*') {
        Some(ending) => token.len() > ending.len() && token.ends_with(ending),
        None => pattern == token,
    }
}

/// The labels in a line's tokens, by the words of `packs`. Where one label lies within a
/// longer one, the longer says what the words mean: "Total HT" is a subtotal, not a total.
pub(crate) fn labels(tokens: &[Token], packs: &[&Pack]) -> Vec<Found> {
    let mut found: Vec<Found> = Vec::new();
    for pack in packs {
        for phrase in &pack.phrases {
            let length = phrase.words.len();
            if length > tokens.len() {
                continue;
            }
            for first in 0..=tokens.len() - length {
                let fits = phrase
                    .words
                    .iter()
                    .zip(&tokens[first..first + length])
                    .all(|(pattern, token)| word_matches(pattern, &token.folded));
                if fits {
                    let label = Found {
                        label: phrase.label,
                        first,
                        last: first + length - 1,
                    };
                    if !found.contains(&label) {
                        found.push(label);
                    }
                }
            }
        }
    }
    // A word that may head the total gives way to any other label on the very same words:
    // "Zwischensumme" ends like "Summe", but is a subtotal.
    let gives_way = |label: &Found| {
        label.label == Label::TotalWeak
            && found.iter().any(|other| {
                other.first == label.first
                    && other.last == label.last
                    && matches!(
                        other.label,
                        Label::Subtotal | Label::Tax | Label::Tendered | Label::Change
                    )
            })
    };
    found
        .iter()
        .copied()
        .filter(|label| !found.iter().any(|other| label.within(other)) && !gives_way(label))
        .collect()
}

/// The language a document is written in, by its words: each word common in a language and
/// found in the document counts towards it, less where other languages share the word.
pub(crate) fn language<'a>(words: impl IntoIterator<Item = &'a str>) -> Option<&'static Pack> {
    let all = packs();
    let present: HashSet<&str> = words.into_iter().collect();
    let mut shared: HashMap<&str, usize> = HashMap::new();
    for pack in all {
        for word in &pack.detect {
            *shared.entry(word.as_str()).or_default() += 1;
        }
    }
    let mut scores: Vec<(f64, &Pack)> = all
        .iter()
        .map(|pack| {
            let score = pack
                .detect
                .iter()
                .filter(|word| present.contains(word.as_str()))
                .map(|word| 1.0 / shared.get(word.as_str()).copied().unwrap_or(1) as f64)
                .sum();
            (score, pack)
        })
        .collect();
    scores.sort_by(|a, b| b.0.total_cmp(&a.0));
    match scores.as_slice() {
        [(best, pack), (second, _), ..] if *best >= 2.0 && best - second >= 0.5 => Some(*pack),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::super::text::tokens;
    use super::*;

    fn pack(language: &str) -> &'static Pack {
        packs()
            .iter()
            .find(|pack| pack.language == language)
            .unwrap()
    }

    #[test]
    fn every_pack_is_read() {
        let languages: Vec<&str> = packs().iter().map(|pack| pack.language.as_str()).collect();
        assert_eq!(languages, ["en", "de", "fr", "es", "it", "nl"]);
        assert_eq!(pack("de").month("marz"), Some(3));
        assert_eq!(pack("fr").month("aout"), Some(8));
        assert_eq!(pack("en").month("sept"), Some(9));
    }

    #[test]
    fn the_longer_label_says_what_words_mean() {
        let french = [pack("fr"), pack("en")];
        let found = labels(&tokens("Total HT 584,00"), &french);
        assert_eq!(
            found.iter().map(|label| label.label).collect::<Vec<_>>(),
            [Label::Subtotal]
        );
        let found = labels(&tokens("Net à payer 694,96 €"), &french);
        assert_eq!(found[0].label, Label::TotalStrong);
        let german = [pack("de")];
        let found = labels(&tokens("Gesamtsumme 12,40"), &german);
        assert!(found.iter().any(|label| label.label == Label::TotalStrong));
        let found = labels(&tokens("Zwischensumme 10,00"), &german);
        assert_eq!(
            found.iter().map(|label| label.label).collect::<Vec<_>>(),
            [Label::Subtotal]
        );
    }

    #[test]
    fn the_language_is_found_from_its_common_words() {
        let words = tokens("Vielen Dank für Ihren Einkauf! Summe 12,40 MwSt Bar");
        let found = language(words.iter().map(|token| token.folded.as_str()));
        assert_eq!(found.map(|pack| pack.language.as_str()), Some("de"));
        let words = tokens("Merci de votre visite ! Total TTC 12,40 € TVA 20 %");
        let found = language(words.iter().map(|token| token.folded.as_str()));
        assert_eq!(found.map(|pack| pack.language.as_str()), Some("fr"));
        assert!(language(["1234", "x"]).is_none());
    }
}
