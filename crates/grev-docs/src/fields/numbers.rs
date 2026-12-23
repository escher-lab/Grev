//! Amounts, rates and dates, as documents print them.

use jiff::civil::Date;

use super::packs::Pack;
use super::text::{Chunk, chunks, tokens};

/// An amount printed on a document, in hundredths, with where it is in its line's text and
/// the currency printed with it, if any.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Money {
    pub cents: i64,
    pub start: usize,
    pub end: usize,
    pub currency: Option<&'static str>,
}

/// Signs and codes of currencies, folded, with their ISO codes.
const CURRENCIES: [(&str, &str); 24] = [
    ("€", "EUR"),
    ("eur", "EUR"),
    ("euro", "EUR"),
    ("euros", "EUR"),
    // A bare dollar sign, which many currencies use: the rules settle which.
    ("$", DOLLAR),
    ("usd", "USD"),
    ("us$", "USD"),
    ("£", "GBP"),
    ("gbp", "GBP"),
    ("chf", "CHF"),
    ("sfr", "CHF"),
    ("c$", "CAD"),
    ("cad", "CAD"),
    ("a$", "AUD"),
    ("aud", "AUD"),
    ("sek", "SEK"),
    ("nok", "NOK"),
    ("dkk", "DKK"),
    ("pln", "PLN"),
    ("zł", "PLN"),
    ("czk", "CZK"),
    ("kč", "CZK"),
    ("¥", "JPY"),
    ("jpy", "JPY"),
];

/// What a bare dollar sign stands for until the rules settle which dollar it is.
pub(crate) const DOLLAR: &str = "$";

/// The currencies written with a bare dollar sign, the likeliest first.
const DOLLARS: [&str; 8] = ["USD", "CAD", "AUD", "NZD", "SGD", "HKD", "MXN", "TWD"];

/// Which dollar a bare dollar sign is: the first of the reader's currencies that is one, or
/// else the US dollar.
pub(crate) fn dollar(currencies: &[&str]) -> &'static str {
    currencies
        .iter()
        .find_map(|code| {
            DOLLARS
                .iter()
                .find(|dollar| code.eq_ignore_ascii_case(dollar))
        })
        .copied()
        .unwrap_or(DOLLARS[0])
}

/// The currency a sign or code stands for.
pub(crate) fn currency_of(marker: &str) -> Option<&'static str> {
    let marker = marker.trim().to_lowercase();
    CURRENCIES
        .iter()
        .find(|(sign, _)| *sign == marker)
        .map(|(_, code)| *code)
}

fn is_minus(ch: char) -> bool {
    matches!(ch, '-' | '−' | '–')
}

/// The amount a piece of text is, if it is one, in hundredths, with any currency stuck to it.
fn parse(text: &str) -> Option<(i64, Option<&'static str>)> {
    let mut negative = false;
    let mut text = text.trim_end_matches([',', ';', ':', '*', '.']);
    if let Some(inner) = text
        .strip_prefix('(')
        .and_then(|text| text.strip_suffix(')'))
    {
        negative = true;
        text = inner;
    }
    let first = text.find(|ch: char| ch.is_ascii_digit())?;
    let last = text.rfind(|ch: char| ch.is_ascii_digit())?;
    let (before, number, after) = (&text[..first], &text[first..=last], &text[last + 1..]);

    let mut currency = None;
    for side in [before, after] {
        let mut marker = side;
        if let Some(rest) = marker.strip_prefix(is_minus) {
            negative = true;
            marker = rest;
        }
        if let Some(rest) = marker.strip_suffix(is_minus) {
            negative = true;
            marker = rest;
        }
        if marker.is_empty() {
            continue;
        }
        currency = Some(currency_of(marker)?);
    }

    // The decimals: the last mark, a comma or a point, then exactly two digits.
    let decimal_at = number.rfind(|ch: char| !ch.is_ascii_digit())?;
    let decimal_mark = number[decimal_at..].chars().next()?;
    let decimals = &number[decimal_at + decimal_mark.len_utf8()..];
    if !matches!(decimal_mark, '.' | ',') || decimals.len() != 2 {
        return None;
    }
    let whole = &number[..decimal_at];
    if whole.is_empty() {
        return None;
    }
    // Thousands, if marked, in groups of three, all marked alike and unlike the decimals.
    let mut groups: Vec<&str> = Vec::new();
    let mut mark = None;
    let mut start = 0;
    for (at, ch) in whole.char_indices() {
        if !ch.is_ascii_digit() {
            if !matches!(ch, '.' | ',' | '\'' | '’' | '\u{a0}' | '\u{202f}') || ch == decimal_mark
            {
                return None;
            }
            if mark.is_some_and(|mark| mark != ch) {
                return None;
            }
            mark = Some(ch);
            groups.push(&whole[start..at]);
            start = at + ch.len_utf8();
        }
    }
    groups.push(&whole[start..]);
    if groups.len() > 1
        && (groups[0].is_empty()
            || groups[0].len() > 3
            || groups[1..].iter().any(|group| group.len() != 3))
    {
        return None;
    }
    let digits: String = groups.concat();
    if digits.len() > 15 {
        return None;
    }
    let units: i64 = digits.parse().ok()?;
    let cents = units
        .checked_mul(100)?
        .checked_add(decimals.parse::<i64>().ok()?)?;
    Some((if negative { -cents } else { cents }, currency))
}

fn is_group(chunk: &Chunk<'_>) -> bool {
    chunk.text.len() == 3 && chunk.text.bytes().all(|byte| byte.is_ascii_digit())
}

/// The amounts printed in a line, left to right. A rate, followed by a percent sign, is not
/// one, and nor is a whole number: every amount on a receipt or invoice shows its cents.
pub(crate) fn amounts(text: &str) -> Vec<Money> {
    let pieces = chunks(text);
    let mut found = Vec::new();
    let mut at = 0;
    while at < pieces.len() {
        let piece = pieces[at];
        let next = pieces.get(at + 1);
        if next.is_some_and(|next| next.text.starts_with('%')) || piece.text.ends_with('%') {
            at += 1;
            continue;
        }
        // Thousands set apart by spaces, as French prints them: "1 234,56".
        let leading = piece.text.len() <= 3
            && piece.text.bytes().all(|byte| byte.is_ascii_digit())
            && next.is_some_and(|next| {
                next.text.len() >= 6
                    && next
                        .text
                        .get(..3)
                        .is_some_and(|head| head.bytes().all(|byte| byte.is_ascii_digit()))
            });
        if leading {
            let mut joined = piece.text.to_owned();
            let mut last = at;
            while let Some(following) = pieces.get(last + 1) {
                if is_group(following) {
                    joined.push_str(following.text);
                    last += 1;
                    continue;
                }
                let head = following.text.get(..3).unwrap_or("");
                if head.len() == 3 && head.bytes().all(|byte| byte.is_ascii_digit()) {
                    joined.push_str(following.text);
                    last += 1;
                }
                break;
            }
            if last > at
                && let Some((cents, currency)) = parse(&joined)
            {
                found.push(Money {
                    cents,
                    start: piece.start,
                    end: pieces[last].end,
                    currency: currency.or_else(|| neighbouring(&pieces, at, last)),
                });
                at = last + 1;
                continue;
            }
        }
        if let Some((cents, currency)) = parse(piece.text) {
            found.push(Money {
                cents,
                start: piece.start,
                end: piece.end,
                currency: currency.or_else(|| neighbouring(&pieces, at, at)),
            });
        }
        at += 1;
    }
    found
}

/// A currency printed on its own just before or just after an amount: "EUR 84,12", "84,12 €".
fn neighbouring(pieces: &[Chunk<'_>], first: usize, last: usize) -> Option<&'static str> {
    let before = first
        .checked_sub(1)
        .and_then(|at| pieces.get(at))
        .and_then(|piece| currency_of(piece.text.trim_end_matches(':')));
    let after = pieces
        .get(last + 1)
        .and_then(|piece| currency_of(piece.text.trim_end_matches(['.', ','])));
    before.or(after)
}

/// The rates printed in a line, such as "20%" or "19 %", in hundredths of a percent.
pub(crate) fn rates(text: &str) -> Vec<u32> {
    let pieces = chunks(text);
    let mut found = Vec::new();
    for (at, piece) in pieces.iter().enumerate() {
        let number = if let Some(number) = piece.text.strip_suffix('%') {
            number
        } else if pieces.get(at + 1).is_some_and(|next| next.text == "%") {
            piece.text
        } else {
            continue;
        };
        let number = number.replace(',', ".");
        if let Ok(rate) = number.parse::<f64>()
            && (0.0..100.0).contains(&rate)
        {
            found.push((rate * 100.0).round() as u32);
        }
    }
    found
}

/// Which comes first in a numeric date that could be read either way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Order {
    DayFirst,
    MonthFirst,
}

/// A date printed in a line, with where it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Dated {
    pub date: Date,
    pub start: usize,
    pub end: usize,
    /// For a numeric date whose day is over twelve, which way round the document writes
    /// dates: it tells how to read the others.
    pub shows: Option<Order>,
}

fn year_of(text: &str) -> Option<i16> {
    let value: i16 = text.parse().ok()?;
    match text.len() {
        4 => Some(value),
        2 => Some(if value < 70 {
            2000 + value
        } else {
            1900 + value
        }),
        _ => None,
    }
}

/// The date a numeric piece of text is: day, month and year with dots, slashes or dashes
/// between, or year, month and day.
fn numeric(text: &str, order: Order) -> Option<(Date, Option<Order>)> {
    let text = text
        .trim_start_matches('(')
        .trim_end_matches([',', '.', ';', ':', ')']);
    let separator = text.chars().find(|ch| matches!(ch, '.' | '/' | '-'))?;
    let parts: Vec<&str> = text.split(separator).collect();
    if parts.len() != 3
        || parts
            .iter()
            .any(|part| part.is_empty() || !part.bytes().all(|byte| byte.is_ascii_digit()))
    {
        return None;
    }
    if parts[0].len() == 4 {
        let year: i16 = parts[0].parse().ok()?;
        let date = Date::new(year, parts[1].parse().ok()?, parts[2].parse().ok()?).ok()?;
        return Some((date, None));
    }
    if parts[0].len() > 2 || parts[1].len() > 2 {
        return None;
    }
    let (a, b): (i8, i8) = (parts[0].parse().ok()?, parts[1].parse().ok()?);
    let year = year_of(parts[2])?;
    let (day, month, shows) = if separator == '.' {
        (a, b, None)
    } else if a > 12 && b <= 12 {
        (a, b, Some(Order::DayFirst))
    } else if b > 12 && a <= 12 {
        (b, a, Some(Order::MonthFirst))
    } else if order == Order::DayFirst {
        (a, b, None)
    } else {
        (b, a, None)
    };
    Some((Date::new(year, month, day).ok()?, shows))
}

fn day_of(word: &str) -> Option<i8> {
    let digits = word
        .trim_end_matches("st")
        .trim_end_matches("nd")
        .trim_end_matches("rd")
        .trim_end_matches("th")
        .trim_end_matches("er");
    let day: i8 = digits.parse().ok()?;
    (1..=31).contains(&day).then_some(day)
}

/// The dates printed in a line: numeric ones, read in `order` where they could be read either
/// way, and those with a month's name in any of `packs`.
pub(crate) fn dates(text: &str, packs: &[&Pack], order: Order) -> Vec<Dated> {
    let mut found = Vec::new();
    for piece in chunks(text) {
        if let Some((date, shows)) = numeric(piece.text, order) {
            found.push(Dated {
                date,
                start: piece.start,
                end: piece.end,
                shows,
            });
        }
    }
    let words = tokens(text);
    let month = |word: &str| packs.iter().find_map(|pack| pack.month(word));
    for (at, word) in words.iter().enumerate() {
        let Some(month) = month(&word.folded) else {
            continue;
        };
        let get = |offset: isize| {
            at.checked_add_signed(offset)
                .and_then(|index| words.get(index))
        };
        // "8 November 2026", "8. Nov 2026", "08-Nov-2026", "8 novembre 2026"
        let day_before = get(-1).and_then(|before| Some((before, day_of(&before.folded)?)));
        let year_after = get(1).and_then(|after| Some((after, year_of(&after.folded)?)));
        if let (Some((before, day)), Some((after, year))) = (day_before, year_after)
            && let Ok(date) = Date::new(year, month as i8, day)
        {
            found.push(Dated {
                date,
                start: before.start,
                end: after.end,
                shows: None,
            });
            continue;
        }
        // "November 8, 2026", "Nov 8 2026"
        let day_after = get(1).and_then(|after| day_of(&after.folded));
        let year_later = get(2).and_then(|later| Some((later, year_of(&later.folded)?)));
        if let (Some(day), Some((later, year))) = (day_after, year_later)
            && later.folded.len() == 4
            && let Ok(date) = Date::new(year, month as i8, day)
        {
            found.push(Dated {
                date,
                start: word.start,
                end: later.end,
                shows: None,
            });
        }
    }
    found.sort_by_key(|dated| dated.start);
    found
}

#[cfg(test)]
mod tests {
    use super::super::packs::packs;
    use super::*;

    fn cents(text: &str) -> Vec<(i64, Option<&'static str>)> {
        amounts(text)
            .into_iter()
            .map(|money| (money.cents, money.currency))
            .collect()
    }

    #[test]
    fn amounts_are_read_however_they_are_written() {
        assert_eq!(cents("TOTAL £18.74"), [(1874, Some("GBP"))]);
        assert_eq!(cents("Gesamtbetrag 1.234,56 EUR"), [(123_456, Some("EUR"))]);
        assert_eq!(cents("Net à payer 1 234,56 €"), [(123_456, Some("EUR"))]);
        assert_eq!(cents("Total 1,234.56"), [(123_456, None)]);
        assert_eq!(cents("Summe CHF 1'234.50"), [(123_450, Some("CHF"))]);
        assert_eq!(
            cents("Discount -2.50 Refund 3.00- (4.25)"),
            [(-250, None), (-300, None), (-425, None)]
        );
        assert_eq!(cents("$-5.00"), [(-500, Some(DOLLAR))]);
        assert_eq!(cents("US$ 5.00"), [(500, Some("USD"))]);
        assert_eq!(dollar(&["EUR", "CAD"]), "CAD");
        assert_eq!(dollar(&["GBP"]), "USD");
    }

    #[test]
    fn rates_whole_numbers_and_references_are_not_amounts() {
        assert!(cents("VAT 20.00% Till 3 Receipt 4544").is_empty());
        assert!(cents("INV-2026-1107 12.345.67 1,23,4.00").is_empty());
        assert!(cents("1.2345").is_empty());
        assert_eq!(rates("MwSt 19 % 1,24 VAT 20% 8.25%"), [1900, 2000, 825]);
    }

    #[test]
    fn dates_are_read_in_the_order_the_document_writes_them() {
        let all: Vec<&Pack> = packs().iter().collect();
        let day = |text: &str, order| {
            dates(text, &all, order)
                .into_iter()
                .map(|dated| dated.date.to_string())
                .collect::<Vec<_>>()
        };
        assert_eq!(day("08.11.2026 14:32", Order::MonthFirst), ["2026-11-08"]);
        assert_eq!(day("11/08/2026", Order::MonthFirst), ["2026-11-08"]);
        assert_eq!(day("11/08/2026", Order::DayFirst), ["2026-08-11"]);
        assert_eq!(
            day("25/12/26 and 2026-12-24", Order::MonthFirst),
            ["2026-12-25", "2026-12-24"]
        );
        assert_eq!(day("Date 8 November 2026", Order::DayFirst), ["2026-11-08"]);
        assert_eq!(
            day("Rechnungsdatum 8. März 2026", Order::DayFirst),
            ["2026-03-08"]
        );
        assert_eq!(day("le 1er août 2026", Order::DayFirst), ["2026-08-01"]);
        assert_eq!(day("November 8, 2026", Order::DayFirst), ["2026-11-08"]);
        assert_eq!(day("08-Nov-2026", Order::DayFirst), ["2026-11-08"]);
        assert!(day("31/02/2026 13/13/2026 1.2.3", Order::DayFirst).is_empty());
        let shows = dates("25/12/2026", &all, Order::MonthFirst)[0].shows;
        assert_eq!(shows, Some(Order::DayFirst));
    }
}
