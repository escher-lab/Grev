use std::collections::BTreeMap;

use proptest::prelude::*;

use super::*;
use crate::invoice::{InvoiceSyntax, Party, Payment};
use crate::reading::{TextSource, Word};

/// A page drawn from lines of fixed-width text: each character one unit wide, each line two
/// units tall and two and a half apart, so that several spaces in a row are a wide gap.
fn page_of(lines: &[&str]) -> PageText {
    let width = lines
        .iter()
        .map(|line| line.chars().count())
        .max()
        .unwrap_or(0)
        .max(98) as f32
        + 2.0;
    let height = lines.len() as f32 * 2.5 + 4.0;
    let mut drawn = Vec::new();
    for (row, line) in lines.iter().enumerate() {
        let top = 2.0 + row as f32 * 2.5;
        let mut words = Vec::new();
        let mut start = None;
        let chars: Vec<char> = line.chars().collect();
        for column in 0..=chars.len() {
            let blank = chars.get(column).is_none_or(|ch| ch.is_whitespace());
            match (start, blank) {
                (None, false) => start = Some(column),
                (Some(begun), true) => {
                    let text: String = chars[begun..column].iter().collect();
                    words.push(Word {
                        area: Area {
                            x: (begun as f32 + 1.0) / width,
                            y: top / height,
                            width: (column - begun) as f32 / width,
                            height: 2.0 / height,
                        },
                        text,
                        confidence: None,
                    });
                    start = None;
                }
                _ => {}
            }
        }
        let Some(first) = words.first() else {
            continue;
        };
        let last = words.last().unwrap_or(first);
        let area = Area {
            x: first.area.x,
            y: top / height,
            width: last.area.x + last.area.width - first.area.x,
            height: 2.0 / height,
        };
        drawn.push(Line {
            text: words
                .iter()
                .map(|word| word.text.as_str())
                .collect::<Vec<_>>()
                .join(" "),
            area,
            words,
        });
    }
    PageText {
        width,
        height,
        source: TextSource::Embedded,
        lines: drawn,
    }
}

fn reading_of(lines: &[&str]) -> Reading {
    Reading {
        pages: vec![page_of(lines)],
        page_count: 1,
        engine: None,
        invoice: None,
        pictures: Vec::new(),
    }
}

fn read(reading: &Reading, locale: &str, known: &dyn Fn(&str) -> Option<String>) -> Fields {
    fields(
        reading,
        &Context {
            locale,
            today: jiff::civil::date(2026, 11, 20),
            known,
            currencies: &[],
        },
    )
}

fn value(found: &Option<Found<String>>) -> String {
    found
        .as_ref()
        .map_or_else(|| "-".to_owned(), |found| found.value.clone())
}

#[test]
fn every_fixture_reads_as_it_says() {
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/fields");
    let mut checked = 0;
    let mut wrong = Vec::new();
    let mut entries: Vec<_> = std::fs::read_dir(&folder)
        .unwrap()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "txt"))
        .collect();
    entries.sort();
    for path in entries {
        let text = std::fs::read_to_string(&path).unwrap();
        let mut expected = BTreeMap::new();
        let mut lines = Vec::new();
        for line in text.lines() {
            match line.strip_prefix("# ") {
                Some(expectation) => {
                    let (key, value) = expectation.split_once(": ").unwrap();
                    expected.insert(key.to_owned(), value.to_owned());
                }
                None => lines.push(line),
            }
        }
        let locale = expected
            .remove("locale")
            .unwrap_or_else(|| "en-GB".to_owned());
        let found = read(&reading_of(&lines), &locale, &|_| None);
        let actual = |key: &str| match key {
            "language" => found.language.clone().unwrap_or_else(|| "-".to_owned()),
            "kind" => value(&found.kind),
            "issued_on" => value(&found.issued_on),
            "due_on" => value(&found.due_on),
            "total" => value(&found.total),
            "tax" => value(&found.tax),
            "currency" => value(&found.currency),
            "supplier" => value(&found.supplier),
            "number" => value(&found.number),
            "vat_id" => value(&found.vat_id),
            other => panic!("no field called {other}"),
        };
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        for (key, wanted) in &expected {
            let got = actual(key);
            if &got != wanted {
                wrong.push(format!("{name}: {key} is {got}, not {wanted}"));
            }
            checked += 1;
        }
    }
    assert!(checked > 80, "only {checked} fields were checked");
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn a_name_the_book_knows_comes_first() {
    let reading = reading_of(&["CORNER GROCER LTD", "12 Mill Lane", "TOTAL   £5.00"]);
    let known = |text: &str| {
        text.to_lowercase()
            .contains("corner grocer")
            .then(|| "Corner Grocer".to_owned())
    };
    let found = read(&reading, "en-GB", &known);
    let supplier = found.supplier.unwrap();
    assert_eq!(supplier.value, "Corner Grocer");
    assert_eq!(supplier.confidence, 90);
    assert_eq!(supplier.place.unwrap().page, 0);
}

#[test]
fn every_field_says_where_it_was_found() {
    let reading = reading_of(&["Corner Grocer", "", "", "TOTAL                    £18.74"]);
    let total = read(&reading, "en-GB", &|_| None).total.unwrap();
    let area = total.place.unwrap().area;
    // The amount, not its label: well to the right, on the fourth line, about two thirds of
    // the way down a page of four lines.
    assert!(area.x > 0.2, "{area:?}");
    assert!(area.y > 0.6 && area.y < 0.75, "{area:?}");
}

#[test]
fn dates_in_the_future_or_long_ago_are_not_taken() {
    let reading = reading_of(&[
        "Corner Grocer",
        "01/01/2030",
        "02/02/2001",
        "03/03/2026",
        "TOTAL   £1.00",
    ]);
    let found = read(&reading, "en-GB", &|_| None);
    assert_eq!(value(&found.issued_on), "2026-03-03");
}

#[test]
fn an_e_invoice_s_own_data_is_certain() {
    let mut reading = reading_of(&["Bright Power Ltd", "Total due   £96.00"]);
    reading.invoice = Some(Invoice {
        syntax: InvoiceSyntax::Cii,
        profile: None,
        credit_note: false,
        number: Some("INV-2026-1107".to_owned()),
        issued_on: Some("2026-11-10".to_owned()),
        due_on: None,
        currency: Some("GBP".to_owned()),
        seller: Party {
            name: Some("Bright Power Ltd".to_owned()),
            vat_id: Some("GB987654321".to_owned()),
            country: None,
            ..Party::default()
        },
        buyer: Party::default(),
        net: None,
        tax: Some("16.07".to_owned()),
        gross: Some("96.40".to_owned()),
        due: Some("96.40".to_owned()),
        taxes: Vec::new(),
        payment: Payment::default(),
        lines: Vec::new(),
        ..Invoice::default()
    });
    let found = read(&reading, "en-GB", &|_| None);
    let total = found.total.unwrap();
    assert_eq!(
        (total.value.as_str(), total.confidence, total.place),
        ("96.40", 100, None)
    );
    assert_eq!(value(&found.number), "INV-2026-1107");
    assert_eq!(value(&found.vat_id), "GB987654321");
}

proptest! {
    #[test]
    fn any_lines_are_answered_without_a_panic(lines in proptest::collection::vec(".{0,60}", 0..12)) {
        let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
        let _ = read(&reading_of(&lines), "en-US", &|_| None);
    }

    #[test]
    fn lines_of_figures_and_labels_are_answered_without_a_panic(
        lines in proptest::collection::vec(
            "(TOTAL|Summe|TVA|Date|Rechnungsnummer|N° TVA|[0-9]{1,4}[.,/-][0-9]{1,3}([.,/-][0-9]{2,4})?| |€|£|\\$|-|%){0,8}",
            0..12,
        )
    ) {
        let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
        let _ = read(&reading_of(&lines), "de-DE", &|_| None);
    }
}
