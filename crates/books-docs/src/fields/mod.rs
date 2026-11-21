//! Picking out what a document says: its date, due date, total, tax, currency, supplier,
//! number and the supplier's VAT number, from the text reading found and where each line is.
//!
//! The words the rules look for are data, a pack for each language, and the language is found
//! from the document's own words. Every field says how sure the rules are of it, from 0 to
//! 100, and where on which page it was found. An e-invoice's own data overrides them all and
//! is certain.

mod numbers;
mod packs;
mod text;

use jiff::ToSpan;
use jiff::civil::Date;
use serde::{Deserialize, Serialize};

use crate::invoice::Invoice;
use crate::reading::{Area, Line, PageText, Reading};
use numbers::{Dated, Money, Order};
use packs::{Label, Pack};
use text::{Segment, Token};

/// Where a field was found: the page, counting from 0, and the box of the words it came from.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Place {
    pub page: u32,
    pub area: Area,
}

/// A field, how sure the rules are of it, and where it was found. A field from an e-invoice's
/// own data is certain, and has no place on a page.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Found<T> {
    pub value: T,
    pub confidence: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<Place>,
}

/// What a document says, as far as the rules can tell.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Fields {
    /// The language it is written in, such as `de`.
    pub language: Option<String>,
    /// What kind of paper it says it is: `receipt`, `invoice`, `credit_note` or `statement`.
    pub kind: Option<Found<String>>,
    /// As YYYY-MM-DD.
    pub issued_on: Option<Found<String>>,
    pub due_on: Option<Found<String>>,
    /// Decimal text with a point, such as `84.12`; negative for a credit.
    pub total: Option<Found<String>>,
    pub tax: Option<Found<String>>,
    /// An ISO 4217 code.
    pub currency: Option<Found<String>>,
    pub supplier: Option<Found<String>>,
    pub number: Option<Found<String>>,
    pub vat_id: Option<Found<String>>,
}

/// What the rules are told beside the document.
pub struct Context<'a> {
    /// The reader's locale, such as `en-US`, for a numeric date that could be read either way.
    pub locale: &'a str,
    /// Today: a document dated later, or more than ten years earlier, is misread.
    pub today: Date,
    /// The name the book already knows that a piece of text is, from earlier transactions.
    pub known: &'a dyn Fn(&str) -> Option<String>,
    /// The ISO codes of the currencies the reader keeps, their own first: a bare dollar sign is
    /// the first of them that is a dollar.
    pub currencies: &'a [&'a str],
}

/// What a document says, from its reading.
pub fn fields(reading: &Reading, context: &Context<'_>) -> Fields {
    let mut found = from_pages(&reading.pages, context);
    if let Some(invoice) = &reading.invoice {
        overlay(&mut found, invoice);
    }
    found
}

/// An e-invoice's own data, which is certain, in place of whatever the rules found.
fn overlay(fields: &mut Fields, invoice: &Invoice) {
    let certain = |value: &Option<String>| {
        value.as_ref().map(|value| Found {
            value: value.clone(),
            confidence: 100,
            place: None,
        })
    };
    let kind = if invoice.credit_note {
        "credit_note"
    } else {
        "invoice"
    };
    fields.kind = certain(&Some(kind.to_owned()));
    let pairs = [
        (&mut fields.issued_on, certain(&invoice.issued_on)),
        (&mut fields.due_on, certain(&invoice.due_on)),
        (
            &mut fields.total,
            certain(&invoice.gross.clone().or_else(|| invoice.due.clone())),
        ),
        (&mut fields.tax, certain(&invoice.tax)),
        (&mut fields.currency, certain(&invoice.currency)),
        (&mut fields.supplier, certain(&invoice.seller.name)),
        (&mut fields.number, certain(&invoice.number)),
        (&mut fields.vat_id, certain(&invoice.seller.vat_id)),
    ];
    for (field, value) in pairs {
        if value.is_some() {
            *field = value;
        }
    }
}

/// A line of a page, as the rules work with it.
struct Row<'a> {
    page: u32,
    sheet: &'a PageText,
    line: &'a Line,
    tokens: Vec<Token>,
    labels: Vec<packs::Found>,
    segments: Vec<Segment>,
    money: Vec<Money>,
    dates: Vec<Dated>,
    rates: Vec<u32>,
}

impl Row<'_> {
    fn has(&self, label: Label) -> bool {
        self.labels.iter().any(|found| found.label == label)
    }

    /// Where in the line's text the last of these labels ends.
    fn end_of(&self, wanted: &[Label]) -> Option<usize> {
        self.labels
            .iter()
            .filter(|found| wanted.contains(&found.label))
            .filter_map(|found| self.tokens.get(found.last))
            .map(|token| token.end)
            .max()
    }

    /// Where the piece of the line holding `at` ends: what stands beyond a wide gap belongs to
    /// something else. A label that ends its piece has its value in the next one.
    fn piece_end(&self, at: usize) -> usize {
        let Some(index) = self
            .segments
            .iter()
            .position(|segment| segment.start <= at && at <= segment.end)
        else {
            return self.line.text.len();
        };
        let segment = &self.segments[index];
        let rest = self.line.text.get(at..segment.end).unwrap_or("");
        if rest.chars().any(char::is_alphanumeric) {
            segment.end
        } else {
            self.segments
                .get(index + 1)
                .map_or(segment.end, |next| next.end)
        }
    }

    fn place(&self, start: usize, end: usize) -> Place {
        Place {
            page: self.page,
            area: text::area_of_span(self.line, start, end),
        }
    }

    /// How tall the line is on its page, in the page's own units.
    fn height(&self) -> f32 {
        self.line.area.height * self.sheet.height
    }
}

fn decimal(cents: i64) -> String {
    let sign = if cents < 0 { "-" } else { "" };
    let cents = cents.unsigned_abs();
    format!("{sign}{}.{:02}", cents / 100, cents % 100)
}

fn from_pages(pages: &[PageText], context: &Context<'_>) -> Fields {
    // The language, from every word of the document.
    let all_tokens: Vec<Vec<Token>> = pages
        .iter()
        .flat_map(|page| page.lines.iter().map(|line| text::tokens(&line.text)))
        .collect();
    let language = packs::language(
        all_tokens
            .iter()
            .flatten()
            .map(|token| token.folded.as_str()),
    );
    let english = packs::packs().iter().find(|pack| pack.language == "en");
    let used: Vec<&Pack> = match language {
        Some(pack) if pack.language == "en" => vec![pack],
        Some(pack) => vec![pack].into_iter().chain(english).collect(),
        None => packs::packs().iter().collect(),
    };

    let dollar = numbers::dollar(context.currencies);
    let mut tokens = all_tokens.into_iter();
    let mut rows: Vec<Row<'_>> = Vec::new();
    for (number, sheet) in pages.iter().enumerate() {
        for line in &sheet.lines {
            let tokens = tokens.next().unwrap_or_default();
            let labels = packs::labels(&tokens, &used);
            let segments = text::segments(line, sheet);
            let money = segments
                .iter()
                .flat_map(|segment| {
                    numbers::amounts(&segment.text)
                        .into_iter()
                        .map(move |money| Money {
                            start: money.start + segment.start,
                            end: money.end + segment.start,
                            currency: money.currency.map(|code| {
                                if code == numbers::DOLLAR {
                                    dollar
                                } else {
                                    code
                                }
                            }),
                            ..money
                        })
                })
                .collect();
            rows.push(Row {
                page: u32::try_from(number).unwrap_or(u32::MAX),
                sheet,
                line,
                tokens,
                labels,
                segments,
                money,
                dates: Vec::new(),
                rates: numbers::rates(&line.text),
            });
        }
    }

    let order = order_of(&rows, &used, language, context.locale);
    for row in &mut rows {
        row.dates = numbers::dates(&row.line.text, &used, order);
    }

    let mut fields = Fields {
        language: language.map(|pack| pack.language.clone()),
        ..Fields::default()
    };
    let total = total(&rows);
    fields.tax = tax(&rows, total.as_ref().map(|(found, _)| found));
    fields.currency = currency(&rows, total.as_ref().map(|(_, money)| money), language);
    fields.total = total.map(|(found, _)| Found {
        value: decimal(found.value),
        confidence: found.confidence,
        place: found.place,
    });
    let (issued, due) = issued_and_due(&rows, context.today);
    fields.issued_on = issued;
    fields.due_on = due;
    fields.supplier = supplier(&rows, &used, context);
    fields.number = number(&rows);
    fields.vat_id = vat_id(&rows);
    fields.kind = kind(&rows, &used);
    fields
}

/// What kind of paper the document says it is, from a title heading a piece of a line on its
/// first page: "INVOICE", "Kassenbon", "Avoir n° 12". The topmost wins, and one in the head is
/// surer. A title followed by more words is a label in the text, such as "Invoice date", not a
/// heading.
fn kind(rows: &[Row<'_>], used: &[&Pack]) -> Option<Found<String>> {
    for row in rows.iter().filter(|row| row.page == 0) {
        for segment in &row.segments {
            let tokens = text::tokens(&segment.text);
            let Some((kind, length)) = packs::title(&tokens, used) else {
                continue;
            };
            let heading = tokens[length..].iter().all(|token| {
                token.folded.chars().any(|ch| ch.is_ascii_digit())
                    || token.folded.chars().count() <= 3
            });
            if !heading {
                continue;
            }
            let head = row.line.area.y < 0.4;
            return Some(Found {
                value: kind.as_str().to_owned(),
                confidence: if head { 75 } else { 55 },
                place: Some(row.place(segment.start, segment.end)),
            });
        }
    }
    None
}

/// Which way round the document writes a numeric date: as one of its dates shows, by having a
/// day over twelve; else as its language does; else by its currency; else as the reader does.
fn order_of(rows: &[Row<'_>], used: &[&Pack], language: Option<&Pack>, locale: &str) -> Order {
    let mut day_first = 0;
    let mut month_first = 0;
    for row in rows {
        for dated in numbers::dates(&row.line.text, used, Order::DayFirst) {
            match dated.shows {
                Some(Order::DayFirst) => day_first += 1,
                Some(Order::MonthFirst) => month_first += 1,
                None => {}
            }
        }
    }
    if day_first != month_first {
        return if day_first > month_first {
            Order::DayFirst
        } else {
            Order::MonthFirst
        };
    }
    if let Some(day_first) = language.and_then(|pack| pack.day_first) {
        return if day_first {
            Order::DayFirst
        } else {
            Order::MonthFirst
        };
    }
    let currencies: Vec<&str> = rows
        .iter()
        .flat_map(|row| row.money.iter().filter_map(|money| money.currency))
        .collect();
    if currencies.contains(&"USD") {
        return Order::MonthFirst;
    }
    if currencies
        .iter()
        .any(|code| *code == "GBP" || *code == "EUR")
    {
        return Order::DayFirst;
    }
    if locale.eq_ignore_ascii_case("en-US") || locale.eq_ignore_ascii_case("en-PH") {
        Order::MonthFirst
    } else {
        Order::DayFirst
    }
}

/// The total, with the amount it was read from.
fn total(rows: &[Row<'_>]) -> Option<(Found<i64>, Money)> {
    let median_height = {
        let mut heights: Vec<f32> = rows.iter().map(Row::height).collect();
        heights.sort_by(f32::total_cmp);
        heights.get(heights.len() / 2).copied().unwrap_or(0.0)
    };
    let last_amount = |row: &Row<'_>, labels: &[Label]| {
        row.money.last().and_then(|money| {
            let after = row.end_of(labels).unwrap_or(0);
            (money.start >= after).then_some(*money)
        })
    };
    let subtotals: Vec<i64> = rows
        .iter()
        .filter(|row| row.has(Label::Subtotal))
        .filter_map(|row| last_amount(row, &[Label::Subtotal]).map(|money| money.cents))
        .collect();
    let taxes: Vec<i64> = rows
        .iter()
        .filter(|row| row.has(Label::Tax) && !row.has(Label::TotalStrong))
        .filter_map(|row| last_amount(row, &[Label::Tax]).map(|money| money.cents))
        .collect();
    let paid: Vec<i64> = rows
        .iter()
        .filter(|row| row.has(Label::Tendered))
        .flat_map(|row| row.money.iter().map(|money| money.cents))
        .collect();

    let mut best: Option<(u32, usize, Money, usize)> = None;
    for (at, row) in rows.iter().enumerate() {
        let strong = row.has(Label::TotalStrong);
        let weak = row.has(Label::TotalWeak);
        if !strong && !weak {
            continue;
        }
        let other = [Label::Subtotal, Label::Tax, Label::Tendered, Label::Change]
            .iter()
            .any(|label| row.has(*label));
        if !strong && other {
            continue;
        }
        // The amount after the label on its own line, or failing that the one just below.
        let mut source = at;
        let mut amount = last_amount(row, &[Label::TotalStrong, Label::TotalWeak]);
        if amount.is_none()
            && let Some(below) = rows.get(at + 1)
            && below.page == row.page
            && below.labels.is_empty()
            && below.line.area.y - (row.line.area.y + row.line.area.height)
                < 2.0 * row.line.area.height
        {
            amount = below.money.first().copied();
            source = at + 1;
        }
        let Some(money) = amount else {
            continue;
        };
        let mut score: u32 = if strong { 70 } else { 50 };
        if rows[source].height() > 1.15 * median_height {
            score += 10;
        }
        if row.line.area.y > 0.5 {
            score += 5;
        }
        let sums = subtotals.iter().any(|subtotal| {
            taxes
                .iter()
                .any(|tax| (subtotal + tax - money.cents).abs() <= 1)
        });
        if sums {
            score += 20;
        }
        if paid.contains(&money.cents) {
            score += 10;
        }
        let better = match &best {
            None => true,
            Some((best_score, best_at, _, _)) => {
                score > *best_score || (score == *best_score && at > *best_at)
            }
        };
        if better {
            best = Some((score, at, money, source));
        }
    }
    if let Some((score, _, money, source)) = best {
        let row = &rows[source];
        return Some((
            Found {
                value: money.cents,
                confidence: score.min(95),
                place: Some(row.place(money.start, money.end)),
            },
            money,
        ));
    }
    // Failing a label, the largest amount printed: often the total, but not sure.
    let (row, money) = rows
        .iter()
        .flat_map(|row| row.money.iter().map(move |money| (row, *money)))
        .max_by_key(|(_, money)| money.cents)?;
    Some((
        Found {
            value: money.cents,
            confidence: 30,
            place: Some(row.place(money.start, money.end)),
        },
        money,
    ))
}

/// The tax, checked where it can be against the total and the rate printed beside it.
fn tax(rows: &[Row<'_>], total: Option<&Found<i64>>) -> Option<Found<String>> {
    let lines: Vec<(&Row<'_>, Money)> = rows
        .iter()
        .filter(|row| row.has(Label::Tax) && !row.has(Label::TotalStrong))
        .filter_map(|row| {
            let after = row.end_of(&[Label::Tax]).unwrap_or(0);
            let money = row.money.iter().rev().find(|money| money.start >= after)?;
            Some((row, *money))
        })
        .collect();
    let (row, money) = *lines.first()?;
    let mut amount: i64 = money.cents;
    let mut place = Some(row.place(money.start, money.end));
    let mut confidence = 65;
    if lines.len() > 1 {
        // Tax at several rates: their sum.
        let mut seen = Vec::new();
        for (_, money) in &lines {
            if !seen.contains(&money.cents) {
                seen.push(money.cents);
            }
        }
        amount = seen.iter().sum();
        place = None;
        confidence = 50;
    }
    if let (Some(total), Some(rate)) = (total, row.rates.first())
        && lines.len() == 1
    {
        let rate = i64::from(*rate);
        let included = total.value * rate / (10_000 + rate);
        let added = (total.value - amount) * rate / 10_000;
        if (included - amount).abs() <= 2 || (added - amount).abs() <= 2 {
            confidence = 90;
        }
    }
    Some(Found {
        value: decimal(amount),
        confidence,
        place,
    })
}

/// The currency: the total's own sign, else the sign printed most, else the language's.
fn currency(
    rows: &[Row<'_>],
    total: Option<&Money>,
    language: Option<&Pack>,
) -> Option<Found<String>> {
    if let Some(code) = total.and_then(|money| money.currency) {
        return Some(Found {
            value: code.to_owned(),
            confidence: 90,
            place: None,
        });
    }
    let mut counts: Vec<(&str, usize)> = Vec::new();
    for code in rows
        .iter()
        .flat_map(|row| row.money.iter().filter_map(|money| money.currency))
    {
        match counts.iter_mut().find(|(seen, _)| *seen == code) {
            Some((_, count)) => *count += 1,
            None => counts.push((code, 1)),
        }
    }
    if let Some((code, _)) = counts.iter().max_by_key(|(_, count)| *count) {
        return Some(Found {
            value: (*code).to_owned(),
            confidence: 70,
            place: None,
        });
    }
    language
        .and_then(|pack| pack.currency.clone())
        .map(|value| Found {
            value,
            confidence: 50,
            place: None,
        })
}

/// The date the document was issued and the date it is due: each labelled, or failing a
/// label, the first date near the top of the first page.
fn issued_and_due(rows: &[Row<'_>], today: Date) -> (Option<Found<String>>, Option<Found<String>>) {
    let earliest = today.checked_sub(10.years()).unwrap_or(today);
    let latest_issue = today.checked_add(1.day()).unwrap_or(today);
    let latest_due = today.checked_add(3.years()).unwrap_or(today);
    let after_label = |row: &Row<'_>, label: Label| {
        let after = row.end_of(&[label]).unwrap_or(0);
        row.dates.iter().find(|dated| dated.start >= after).copied()
    };
    let found = |row: &Row<'_>, dated: Dated, confidence: u32| Found {
        value: dated.date.to_string(),
        confidence,
        place: Some(row.place(dated.start, dated.end)),
    };

    let due = rows.iter().find_map(|row| {
        if !row.has(Label::Due) {
            return None;
        }
        let dated = after_label(row, Label::Due)?;
        (dated.date >= earliest && dated.date <= latest_due).then(|| (row, found(row, dated, 85)))
    });
    let due_span = due
        .as_ref()
        .map(|(row, found)| (row.page, row.line.area.y, found.value.clone()));
    let is_due = |row: &Row<'_>, dated: &Dated| {
        due_span.as_ref().is_some_and(|(page, y, value)| {
            *page == row.page
                && (*y - row.line.area.y).abs() < 1e-6
                && *value == dated.date.to_string()
        })
    };
    let usable = |dated: &Dated| dated.date >= earliest && dated.date <= latest_issue;

    let labelled = rows.iter().find_map(|row| {
        if !row.has(Label::Date) || row.has(Label::Due) {
            return None;
        }
        let dated = after_label(row, Label::Date)?;
        usable(&dated).then(|| found(row, dated, 85))
    });
    let issued = labelled
        .or_else(|| {
            rows.iter()
                .filter(|row| row.page == 0 && row.line.area.y < 0.4)
                .find_map(|row| {
                    let dated = row
                        .dates
                        .iter()
                        .find(|dated| usable(dated) && !is_due(row, dated))?;
                    Some(found(row, *dated, 60))
                })
        })
        .or_else(|| {
            rows.iter().find_map(|row| {
                let dated = row
                    .dates
                    .iter()
                    .find(|dated| usable(dated) && !is_due(row, dated))?;
                Some(found(row, *dated, 40))
            })
        });
    (issued, due.map(|(_, found)| found))
}

/// Whether a piece of text is a name: mostly letters, a few words, and not a title, an
/// address, a date, an amount or a way to get in touch.
fn name_like(segment: &Segment, tokens: &[Token], used: &[&Pack]) -> bool {
    let letters = segment.text.chars().filter(|ch| ch.is_alphabetic()).count();
    let digits = segment
        .text
        .chars()
        .filter(|ch| ch.is_ascii_digit())
        .count();
    let words = segment.text.split_whitespace().count();
    let lower = segment.text.to_lowercase();
    let titles_only = !tokens.is_empty()
        && packs::labels(tokens, used).iter().any(|found| {
            found.label == Label::Title && found.last + 1 - found.first == tokens.len()
        });
    letters >= 3
        && digits * 5 <= letters
        && (1..=7).contains(&words)
        && !titles_only
        && !lower.contains('@')
        && !lower.contains("www.")
        && !lower.contains("http")
        && !["tel", "phone", "fax", "telefon", "tél"]
            .iter()
            .any(|word| tokens.first().is_some_and(|token| token.folded == *word))
        && !address_like(tokens, used)
}

/// Whether tokens are an address: a street with its number, or a postcode and town.
fn address_like(tokens: &[Token], used: &[&Pack]) -> bool {
    let has_number = tokens
        .iter()
        .any(|token| token.folded.chars().any(|ch| ch.is_ascii_digit()));
    let street = tokens
        .iter()
        .any(|token| used.iter().any(|pack| pack.address.contains(&token.folded)));
    let postcode = tokens.iter().any(|token| {
        token.folded.len() >= 4 && token.folded.bytes().all(|byte| byte.is_ascii_digit())
    }) || tokens.windows(2).any(|pair| {
        // British postcodes: "TN99 4QX".
        let (a, b) = (&pair[0].folded, &pair[1].folded);
        (2..=4).contains(&a.len())
            && b.len() == 3
            && a.chars().next().is_some_and(char::is_alphabetic)
            && a.chars().any(|ch| ch.is_ascii_digit())
            && b.chars().next().is_some_and(|ch| ch.is_ascii_digit())
    });
    (has_number && street) || postcode
}

/// A name cut after its legal form, so that whatever stands beside it on the line is left out:
/// "Bright Power Ltd" from "Bright Power Ltd Invoice".
fn through_legal_form(segment: &Segment, tokens: &[Token], used: &[&Pack]) -> Option<String> {
    let legal = tokens
        .iter()
        .rposition(|token| used.iter().any(|pack| pack.legal.contains(&token.folded)))?;
    // A legal form on its own, or at the very start, is not a name.
    if legal == 0 {
        return None;
    }
    let end = tokens[legal].end;
    let mut name = segment.text.get(..end)?.to_owned();
    if segment.text.get(end..end + 1) == Some(".") {
        name.push('.');
    }
    Some(name.trim().to_owned())
}

/// Who the document is from: a name the book already knows, near the top; else a name with
/// its legal form near the top; else the first name near the top of the first page; else a
/// name with its legal form lower on the first page; else a web address.
fn supplier(rows: &[Row<'_>], used: &[&Pack], context: &Context<'_>) -> Option<Found<String>> {
    let head: Vec<&Row<'_>> = rows
        .iter()
        .filter(|row| row.page == 0 && row.line.area.y < 0.35)
        .collect();
    let pieces = |row: &Row<'_>| -> Vec<(Segment, Vec<Token>)> {
        row.segments
            .iter()
            .map(|segment| (segment.clone(), text::tokens(&segment.text)))
            .collect()
    };
    let place = |row: &Row<'_>, segment: &Segment| Some(row.place(segment.start, segment.end));

    for row in &head {
        for (segment, _) in pieces(row) {
            if let Some(name) = (context.known)(&segment.text) {
                return Some(Found {
                    value: name,
                    confidence: 90,
                    place: place(row, &segment),
                });
            }
        }
    }
    let with_legal_form = |row: &Row<'_>, confidence: u32| {
        pieces(row).into_iter().find_map(|(segment, tokens)| {
            if address_like(&tokens, used) {
                return None;
            }
            let name = through_legal_form(&segment, &tokens, used)?;
            Some(Found {
                value: name,
                confidence,
                place: place(row, &segment),
            })
        })
    };
    if let Some(found) = head.iter().find_map(|row| with_legal_form(row, 80)) {
        return Some(found);
    }
    let tallest = head.iter().map(|row| row.height()).fold(0.0, f32::max);
    for row in &head {
        for (segment, tokens) in pieces(row) {
            if name_like(&segment, &tokens, used) {
                let confidence = if row.height() >= tallest { 65 } else { 55 };
                return Some(Found {
                    value: segment.text.trim().to_owned(),
                    confidence,
                    place: place(row, &segment),
                });
            }
        }
    }
    if let Some(found) = rows
        .iter()
        .filter(|row| row.page == 0)
        .find_map(|row| with_legal_form(row, 60))
    {
        return Some(found);
    }
    rows.iter().find_map(|row| {
        let chunk = text::chunks(&row.line.text).into_iter().find(|chunk| {
            let lower = chunk.text.to_lowercase();
            lower.starts_with("www.") && lower.matches('.').count() >= 2
        })?;
        let name = chunk.text.split('.').nth(1)?;
        let mut letters = name.chars();
        let first = letters.next()?;
        Some(Found {
            value: first.to_uppercase().chain(letters).collect(),
            confidence: 40,
            place: Some(row.place(chunk.start, chunk.end)),
        })
    })
}

/// A reference after its label: letters and digits, with dashes, slashes, dots and the like.
fn reference_after(row: &Row<'_>, after: usize) -> Option<(String, usize, usize)> {
    let until = row.piece_end(after);
    text::chunks(&row.line.text)
        .into_iter()
        .filter(|chunk| chunk.start >= after && chunk.end <= until)
        .find_map(|chunk| {
            let value = chunk
                .text
                .trim_matches(|ch: char| matches!(ch, ':' | '#' | '.' | ',' | '°' | 'º'));
            let usable = (2..=30).contains(&value.len())
                && value.chars().any(|ch| ch.is_ascii_digit())
                && value
                    .chars()
                    .all(|ch| ch.is_alphanumeric() || matches!(ch, '-' | '/' | '.' | '_'))
                && numbers::amounts(value).is_empty()
                && numbers::dates(value, &[], Order::DayFirst).is_empty();
            usable.then(|| (value.to_owned(), chunk.start, chunk.end))
        })
}

/// The document's number, after its label, on the label's line or just below it.
fn number(rows: &[Row<'_>]) -> Option<Found<String>> {
    for (at, row) in rows.iter().enumerate() {
        if !row.has(Label::Number) {
            continue;
        }
        let after = row.end_of(&[Label::Number]).unwrap_or(0);
        if let Some((value, start, end)) = reference_after(row, after) {
            return Some(Found {
                value,
                confidence: 80,
                place: Some(row.place(start, end)),
            });
        }
        if let Some(below) = rows.get(at + 1)
            && below.page == row.page
            && below.labels.is_empty()
            && let Some((value, start, end)) = reference_after(below, 0)
        {
            return Some(Found {
                value,
                confidence: 60,
                place: Some(below.place(start, end)),
            });
        }
    }
    None
}

/// The supplier's VAT number, after its label: two letters, then digits and letters, however
/// spaced.
fn vat_id(rows: &[Row<'_>]) -> Option<Found<String>> {
    rows.iter()
        .filter(|row| row.has(Label::Vat))
        .find_map(|row| {
            let after = row.end_of(&[Label::Vat]).unwrap_or(0);
            let until = row.piece_end(after);
            let pieces: Vec<_> = text::chunks(&row.line.text)
                .into_iter()
                .filter(|chunk| chunk.start >= after && chunk.end <= until)
                .collect();
            let mut value = String::new();
            let (mut start, mut end) = (None, 0);
            for piece in pieces {
                let clean: String = piece
                    .text
                    .chars()
                    .filter(|ch| ch.is_alphanumeric())
                    .collect();
                let tidy = piece
                    .text
                    .chars()
                    .all(|ch| ch.is_alphanumeric() || matches!(ch, '.' | '-' | ':'));
                if clean.is_empty() || !tidy {
                    if value.is_empty() {
                        continue;
                    }
                    break;
                }
                if value.is_empty() {
                    // It begins with its country's two letters.
                    if !clean.chars().take(2).all(|ch| ch.is_ascii_uppercase()) {
                        continue;
                    }
                } else if !clean.chars().all(|ch| ch.is_ascii_digit()) {
                    // After them come only digits, however spaced.
                    break;
                }
                value.push_str(&clean);
                start.get_or_insert(piece.start);
                end = piece.end;
                if value.len() >= 14 {
                    break;
                }
            }
            let usable = (10..=14).contains(&value.len())
                && value.chars().take(2).all(|ch| ch.is_ascii_uppercase())
                && value
                    .chars()
                    .skip(2)
                    .filter(|ch| ch.is_ascii_digit())
                    .count()
                    >= 8;
            usable.then(|| Found {
                value,
                confidence: 80,
                place: start.map(|start| row.place(start, end)),
            })
        })
}

#[cfg(test)]
mod tests;
