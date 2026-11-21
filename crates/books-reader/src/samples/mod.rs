//! Made-up receipts and invoices, for showing documents being read, for testing the reading,
//! and for the text recognition trial. Every shop, supplier, person and number in them is
//! invented, and the same seed always makes the same documents.

mod content;
mod einvoice;
mod looks;
mod page;

use pdfium_render::prelude::Pdfium;
use serde::{Deserialize, Serialize};

pub use content::{Facts, Locale, Wanted};
pub use looks::Look;

use crate::{Failure, pdf};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Receipt,
    /// A printed invoice. A German or French one carries its data inside as Factur-X does.
    Invoice,
    /// An invoice sent as data alone, in UBL or CII.
    EInvoice,
}

impl Kind {
    pub const fn name(self) -> &'static str {
        match self {
            Kind::Receipt => "receipt",
            Kind::Invoice => "invoice",
            Kind::EInvoice => "einvoice",
        }
    }
}

/// What a sample says, for checking what reading it finds.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Truth {
    pub locale: Locale,
    pub kind: Kind,
    pub look: Look,
    /// The text as printed, a row at a time.
    pub lines: Vec<String>,
    #[serde(flatten)]
    pub facts: Facts,
}

/// A made-up document: its files, each with its extension (a PDF and a picture of it in its
/// look, or an e-invoice's XML), and what it says.
pub struct Sample {
    /// A name for its files, without an extension.
    pub name: String,
    pub files: Vec<(&'static str, Vec<u8>)>,
    pub truth: Truth,
}

/// A till roll is 80 millimetres wide.
const ROLL_WIDTH: f32 = 226.8;
const A4: (f32, f32) = (595.0, 842.0);

/// One made-up document. PDFium draws it for its picture, at the resolution the look's device
/// would: a thermal printer's 203 dpi, a scanner's 300, or a phone's photo of a whole page.
pub fn sample(
    pdfium: &Pdfium,
    locale: Locale,
    kind: Kind,
    look: Look,
    seed: u64,
) -> Result<Sample, Failure> {
    draw(pdfium, locale, kind, look, seed, None)
}

/// A made-up receipt that says what is `wanted`: for a transaction in a book, say.
pub fn receipt_for(
    pdfium: &Pdfium,
    locale: Locale,
    look: Look,
    seed: u64,
    wanted: &Wanted,
) -> Result<Sample, Failure> {
    draw(pdfium, locale, Kind::Receipt, look, seed, Some(wanted))
}

fn draw(
    pdfium: &Pdfium,
    locale: Locale,
    kind: Kind,
    look: Look,
    seed: u64,
    wanted: Option<&Wanted>,
) -> Result<Sample, Failure> {
    let mut random = Random::new(seed);
    let name = format!(
        "{}-{}-{}-{seed}",
        locale.tag().to_lowercase(),
        kind.name(),
        look.name()
    );
    let (page, facts, width, height, attached) = match kind {
        Kind::Receipt => {
            let (page, facts) = content::receipt(
                locale,
                &mut random,
                ROLL_WIDTH,
                look == Look::Thermal,
                wanted,
            );
            let height = page.natural_height();
            (page, facts, ROLL_WIDTH, height, None)
        }
        Kind::Invoice => {
            let (page, facts, billing) = content::invoice(locale, &mut random);
            let attached = matches!(locale, Locale::DeDe | Locale::FrFr)
                .then(|| einvoice::cii(&billing).into_bytes());
            (page, facts, A4.0, A4.1, attached)
        }
        Kind::EInvoice => {
            let (_, facts, billing) = content::invoice(locale, &mut random);
            let xml = if seed.is_multiple_of(2) {
                einvoice::ubl(&billing)
            } else {
                einvoice::cii(&billing)
            };
            return Ok(Sample {
                name,
                files: vec![("xml", xml.into_bytes())],
                truth: Truth {
                    locale,
                    kind,
                    look,
                    lines: Vec::new(),
                    facts,
                },
            });
        }
    };
    let attachments: Vec<(&str, &[u8])> = attached
        .as_deref()
        .map(|xml| vec![("factur-x.xml", xml)])
        .unwrap_or_default();
    let bytes = page.pdf(height, &attachments);

    let dpi = match (kind, look) {
        (_, Look::Thermal) => 203.0,
        (Kind::Receipt, _) | (_, Look::Scanned) => 300.0,
        _ => 200.0,
    };
    let drawn = {
        let document = pdf::open(pdfium, &bytes)?;
        let first = document
            .pages()
            .get(0)
            .map_err(|error| Failure::with(books_docs::reading::codes::UNREADABLE, error))?;
        pdf::render(&first, (width / 72.0 * dpi).round() as i32, 20_000)?.to_rgb8()
    };
    let (picture, extension) = looks::picture(&drawn, look, &mut random);

    Ok(Sample {
        name,
        files: vec![("pdf", bytes), (extension, picture)],
        truth: Truth {
            locale,
            kind,
            look,
            lines: page.lines(),
            facts,
        },
    })
}

/// The trial's 120 documents, each with its own seed: for each locale, twenty receipts, five
/// in each look, and ten invoices, four clean, three scanned and three photographed.
pub fn trial_set(seed: u64) -> Vec<(Locale, Kind, Look, u64)> {
    let mut set = Vec::new();
    for locale in Locale::ALL {
        for look in Look::ALL {
            for _ in 0..5 {
                set.push((locale, Kind::Receipt, look));
            }
        }
        for (look, count) in [
            (Look::Clean, 4),
            (Look::Scanned, 3),
            (Look::Photographed, 3),
        ] {
            for _ in 0..count {
                set.push((locale, Kind::Invoice, look));
            }
        }
    }
    set.into_iter()
        .enumerate()
        .map(|(index, (locale, kind, look))| (locale, kind, look, seed * 10_000 + index as u64))
        .collect()
}

/// A mixed handful: receipts, invoices and e-invoices in turn, through the locales and looks.
pub fn mixed_set(count: u32, seed: u64) -> Vec<(Locale, Kind, Look, u64)> {
    (0..u64::from(count))
        .map(|index| {
            let locale = Locale::ALL[(index % 4) as usize];
            let kind = match index % 6 {
                5 => Kind::EInvoice,
                2 => Kind::Invoice,
                _ => Kind::Receipt,
            };
            let look = match kind {
                Kind::Receipt => Look::ALL[((index / 4) % 4) as usize],
                Kind::Invoice => Look::ALL[((index / 4) % 3) as usize],
                Kind::EInvoice => Look::Clean,
            };
            (locale, kind, look, seed * 10_000 + index)
        })
        .collect()
}

/// SplitMix64: small, fast and the same everywhere, which is all made-up documents need. Not
/// for anything that must be unpredictable.
pub(crate) struct Random(u64);

impl Random {
    pub(crate) fn new(seed: u64) -> Self {
        Self(seed)
    }

    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// A whole number from 0 up to, but not including, `bound`.
    pub(crate) fn below(&mut self, bound: u64) -> u64 {
        self.next() % bound.max(1)
    }

    /// A whole number from `low` to `high`, both included.
    pub(crate) fn between(&mut self, low: i64, high: i64) -> i64 {
        let span = u64::try_from(high - low).unwrap_or(0) + 1;
        low + i64::try_from(self.below(span)).unwrap_or(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_trial_set_has_thirty_documents_for_each_locale() {
        let set = trial_set(1);
        assert_eq!(set.len(), 120);
        for locale in Locale::ALL {
            let mine: Vec<_> = set.iter().filter(|item| item.0 == locale).collect();
            assert_eq!(mine.len(), 30);
            let thermal = mine.iter().filter(|item| item.2 == Look::Thermal).count();
            assert_eq!(thermal, 5);
        }
        let mut seeds: Vec<u64> = set.iter().map(|item| item.3).collect();
        seeds.dedup();
        assert_eq!(seeds.len(), 120);
    }

    #[test]
    fn the_same_seed_makes_the_same_receipt() {
        let make = || {
            content::receipt(Locale::DeDe, &mut Random::new(7), ROLL_WIDTH, false, None)
                .0
                .lines()
        };
        assert_eq!(make(), make());
        assert!(make().iter().any(|line| line.starts_with("SUMME ")));
    }

    #[test]
    fn a_receipt_says_what_is_wanted_and_adds_up() {
        for (locale, total) in [
            (Locale::EnUs, 8_412),
            (Locale::EnGb, 1_234),
            (Locale::DeDe, 7),
        ] {
            for seed in 0..40 {
                let wanted = Wanted {
                    supplier: "Corner grocer".to_owned(),
                    date: jiff::civil::date(2026, 11, 8),
                    total,
                };
                let (page, facts) = content::receipt(
                    locale,
                    &mut Random::new(seed),
                    ROLL_WIDTH,
                    false,
                    Some(&wanted),
                );
                assert_eq!(facts.supplier, "Corner grocer");
                assert_eq!(facts.date, "2026-11-08");
                assert_eq!(facts.total, format!("{}.{:02}", total / 100, total % 100));
                assert_eq!(page.lines()[0], "Corner grocer");
            }
        }
    }
}
