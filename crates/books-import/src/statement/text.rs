//! Text as bank files write it: in some encoding, with figures and dates in local forms.

use books_domain::Date;
use encoding_rs::{Encoding, UTF_16BE, UTF_16LE, WINDOWS_1252};
use serde::{Deserialize, Serialize};

// ---------------------------------------------------------------------------------------
// Encodings
// ---------------------------------------------------------------------------------------

/// A file's bytes as text.
///
/// A byte-order mark decides. Otherwise text that is valid UTF-8 is read as UTF-8 whatever
/// the file claims: banks often label UTF-8 files as Windows-1252, and text written in
/// Windows-1252 is almost never valid UTF-8 by accident. Anything else is read in the
/// encoding declared, by its WHATWG label, or failing that in Windows-1252, which gives
/// every byte a character.
pub(crate) fn decode(bytes: &[u8], declared: Option<&str>) -> String {
    if let Some((encoding, length)) = Encoding::for_bom(bytes) {
        return encoding
            .decode_without_bom_handling(&bytes[length..])
            .0
            .into_owned();
    }
    let declared = declared.and_then(|label| Encoding::for_label(label.trim().as_bytes()));
    if let Some(encoding) =
        declared.filter(|encoding| *encoding == UTF_16LE || *encoding == UTF_16BE)
    {
        return encoding.decode_without_bom_handling(bytes).0.into_owned();
    }
    match std::str::from_utf8(bytes) {
        Ok(text) => text.to_owned(),
        Err(_) => declared
            .unwrap_or(WINDOWS_1252)
            .decode_without_bom_handling(bytes)
            .0
            .into_owned(),
    }
}

/// Whether a label names an encoding this reader knows.
pub(crate) fn known_encoding(label: &str) -> bool {
    Encoding::for_label(label.trim().as_bytes()).is_some()
}

// ---------------------------------------------------------------------------------------
// Figures
// ---------------------------------------------------------------------------------------

/// How a file writes the decimal mark in its figures.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DecimalMark {
    /// `1,234.56`
    #[default]
    Point,
    /// `1.234,56`
    Comma,
}

/// What a reader knows about the decimal mark of the figures it reads.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Marks {
    /// The file's layout says.
    Known(DecimalMark),
    /// A full stop or a comma marks the decimals, and nothing groups the digits, as in OFX.
    Either,
    /// Worked out from each figure, as QIF needs: of a full stop and a comma, the later one
    /// marks the decimals; a lone one followed by exactly three digits groups thousands.
    Guess,
}

/// Symbols that may stand beside a figure, and are not part of it.
const CURRENCY_SYMBOLS: &[char] = &[
    '$', '€', '£', '¥', '₹', '₩', '₽', '₺', '¢', '₪', '฿', '₫', '₦', '₱', '₴', '₸', '₡', '₲', '₵',
    '₭', '₮', '₼', '₾', 'ƒ',
];

/// A figure as canonical decimal text such as `-1234.56`, or `None` if it cannot be read.
///
/// Accepts what banks write around a figure: a currency symbol or code, spaces, apostrophes
/// or the other mark between groups of digits, a minus sign before or after it, brackets
/// for a negative figure, and `CR` or `DR` for money in or out. A mark that groups digits
/// must be followed by exactly three of them, so a figure read with the wrong decimal mark
/// is refused rather than misread a hundredfold.
pub(crate) fn decimal(text: &str, marks: Marks) -> Option<String> {
    let mut core = text.trim();
    let mut negative = false;
    if let Some(inner) = core
        .strip_prefix('(')
        .and_then(|inner| inner.strip_suffix(')'))
    {
        negative = true;
        core = inner.trim();
    }

    let mut figure = String::new();
    // Where the figure stands: not begun, under way, or finished.
    let mut stage = 0_u8;
    let mut signs = 0_u8;
    let mut word = String::new();
    let mut words: Vec<String> = Vec::new();
    for c in core.chars() {
        match c {
            '0'..='9' | '.' | ',' => {
                if stage == 2 {
                    return None;
                }
                stage = 1;
                if !word.is_empty() {
                    words.push(std::mem::take(&mut word));
                }
                figure.push(c);
            }
            ' ' | '\'' | '’' | '\u{a0}' | '\u{202f}' | '\u{2009}' => {
                if !word.is_empty() {
                    words.push(std::mem::take(&mut word));
                }
            }
            '-' | '\u{2212}' | '\u{2013}' => {
                signs += 1;
                negative = !negative;
                if stage == 1 {
                    stage = 2;
                }
            }
            '+' => {
                signs += 1;
                if stage == 1 {
                    stage = 2;
                }
            }
            c if c.is_alphabetic() || CURRENCY_SYMBOLS.contains(&c) => {
                if stage == 1 {
                    stage = 2;
                }
                word.push(c);
            }
            _ => return None,
        }
    }
    if !word.is_empty() {
        words.push(word);
    }
    if signs > 1 || !figure.bytes().any(|byte| byte.is_ascii_digit()) {
        return None;
    }
    for word in &words {
        match word.to_ascii_uppercase().as_str() {
            "DR" | "DB" => negative = !negative,
            "CR" => {}
            // A currency code or symbol says nothing about the figure.
            other
                if other.chars().count() <= 3
                    || other.chars().all(|c| CURRENCY_SYMBOLS.contains(&c)) => {}
            _ => return None,
        }
    }

    let digits = canonical_digits(&figure, marks)?;
    if negative && digits.bytes().any(|byte| (b'1'..=b'9').contains(&byte)) {
        Some(format!("-{digits}"))
    } else {
        Some(digits)
    }
}

/// Digits and marks as digits and at most one full stop.
fn canonical_digits(figure: &str, marks: Marks) -> Option<String> {
    let points = figure.matches('.').count();
    let commas = figure.matches(',').count();
    let decimal = match marks {
        Marks::Known(DecimalMark::Point) => (points > 0).then_some('.'),
        Marks::Known(DecimalMark::Comma) => (commas > 0).then_some(','),
        Marks::Either => match (points, commas) {
            (0, 0) => None,
            (1, 0) => Some('.'),
            (0, 1) => Some(','),
            _ => return None,
        },
        Marks::Guess => {
            let last = figure.rfind(['.', ',']);
            match last.map(|at| &figure[at..=at]) {
                None => None,
                Some(mark) => {
                    let mark = if mark == "." { '.' } else { ',' };
                    let same = figure.matches(mark).count();
                    let other = if mark == '.' { commas } else { points };
                    let after = figure.len() - figure.rfind(mark).unwrap_or(0) - 1;
                    if other > 0 || (same == 1 && after != 3) {
                        Some(mark)
                    } else {
                        None
                    }
                }
            }
        }
    };
    let group = match decimal {
        Some('.') => Some(','),
        Some(_) => Some('.'),
        None => match marks {
            Marks::Known(DecimalMark::Point) => Some(','),
            Marks::Known(DecimalMark::Comma) => Some('.'),
            Marks::Either => None,
            Marks::Guess => figure.chars().find(|c| *c == '.' || *c == ','),
        },
    };
    if decimal.is_some_and(|mark| figure.matches(mark).count() > 1) {
        return None;
    }

    let (whole, fraction) = match decimal {
        Some(mark) => figure.split_once(mark).unwrap_or((figure, "")),
        None => (figure, ""),
    };
    if fraction.contains(['.', ',']) {
        return None;
    }
    let mut digits = String::with_capacity(figure.len());
    match group {
        Some(group) if whole.contains(group) => {
            let mut parts = whole.split(group);
            let first = parts.next().unwrap_or_default();
            if first.is_empty() || first.len() > 3 {
                return None;
            }
            digits.push_str(first);
            for part in parts {
                if part.len() != 3 {
                    return None;
                }
                digits.push_str(part);
            }
        }
        _ => {
            if whole.contains(['.', ',']) {
                return None;
            }
            digits.push_str(whole);
        }
    }
    let digits = digits.trim_start_matches('0');
    let whole = if digits.is_empty() { "0" } else { digits };
    let fraction = fraction.trim_end_matches('0');
    Some(if fraction.is_empty() {
        whole.to_owned()
    } else {
        format!("{whole}.{fraction}")
    })
}

/// Canonical decimal text as a whole number of units of its last place, with that many
/// places, for exact sums and differences.
fn units(text: &str) -> Option<(i128, u32)> {
    let (negative, unsigned) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text),
    };
    let (whole, fraction) = unsigned.split_once('.').unwrap_or((unsigned, ""));
    let places = u32::try_from(fraction.len()).ok()?;
    let mut value: i128 = 0;
    for byte in whole.bytes().chain(fraction.bytes()) {
        if !byte.is_ascii_digit() {
            return None;
        }
        value = value
            .checked_mul(10)?
            .checked_add(i128::from(byte - b'0'))?;
    }
    Some((if negative { -value } else { value }, places))
}

fn from_units(value: i128, places: u32) -> String {
    let magnitude = value.unsigned_abs().to_string();
    let places = places as usize;
    let padded = format!("{magnitude:0>width$}", width = places + 1);
    let (whole, fraction) = padded.split_at(padded.len() - places);
    let fraction = fraction.trim_end_matches('0');
    let sign = if value < 0 { "-" } else { "" };
    if fraction.is_empty() {
        format!("{sign}{whole}")
    } else {
        format!("{sign}{whole}.{fraction}")
    }
}

/// `a - b`, both canonical decimal text, exactly.
pub(crate) fn subtract(a: &str, b: &str) -> Option<String> {
    let (a, a_places) = units(a)?;
    let (b, b_places) = units(b)?;
    let places = a_places.max(b_places);
    let a = a.checked_mul(10_i128.checked_pow(places - a_places)?)?;
    let b = b.checked_mul(10_i128.checked_pow(places - b_places)?)?;
    Some(from_units(a.checked_sub(b)?, places))
}

/// The same canonical decimal text with its sign turned.
pub(crate) fn negate(text: &str) -> String {
    match text.strip_prefix('-') {
        Some(rest) => rest.to_owned(),
        None if text.bytes().any(|byte| (b'1'..=b'9').contains(&byte)) => format!("-{text}"),
        None => text.to_owned(),
    }
}

/// Whether canonical decimal text is zero.
pub(crate) fn is_zero(text: &str) -> bool {
    !text.bytes().any(|byte| (b'1'..=b'9').contains(&byte))
}

// ---------------------------------------------------------------------------------------
// Dates
// ---------------------------------------------------------------------------------------

/// The order a file writes the parts of a date in.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DateOrder {
    /// 2026-11-05
    #[default]
    Ymd,
    /// 05/11/2026
    Dmy,
    /// 11/05/2026
    Mdy,
}

impl DateOrder {
    pub const ALL: [DateOrder; 3] = [DateOrder::Ymd, DateOrder::Dmy, DateOrder::Mdy];
}

const MONTHS: [&str; 12] = [
    "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
];

fn month_named(word: &str) -> Option<i8> {
    let lower = word.to_lowercase();
    let short: String = lower.chars().take(3).collect();
    let index = MONTHS.iter().position(|month| *month == short)?;
    i8::try_from(index + 1).ok()
}

/// A year as written: four digits as they are, two digits in this century or the last
/// (70 and over are the 1900s), or after an apostrophe, as Quicken writes years from 2000,
/// in this century whatever their length.
fn year(digits: &str, apostrophe: bool) -> Option<i16> {
    let value: i16 = digits.parse().ok()?;
    match (digits.len(), apostrophe) {
        (1..=2, true) => Some(2000 + value),
        (2, false) => Some(if value >= 70 {
            1900 + value
        } else {
            2000 + value
        }),
        (4, _) => Some(value),
        _ => None,
    }
}

/// A date with its parts in `order`, separated by anything that is neither a digit nor a
/// letter, with a two- or four-digit year and the month as a number or an English name.
/// Anything after the third part, such as a time of day, is ignored.
pub(crate) fn date(text: &str, order: DateOrder) -> Option<Date> {
    let mut parts: Vec<(String, bool)> = Vec::with_capacity(3);
    let mut current = String::new();
    let mut apostrophe = false;
    let mut current_apostrophe = false;
    for c in text.trim().chars() {
        let same_kind = current
            .chars()
            .next()
            .is_none_or(|first| first.is_ascii_digit() == c.is_ascii_digit());
        if c.is_ascii_digit() || c.is_alphabetic() {
            if !same_kind {
                parts.push((std::mem::take(&mut current), current_apostrophe));
                current_apostrophe = apostrophe;
                apostrophe = false;
            }
            if current.is_empty() {
                current_apostrophe = apostrophe;
                apostrophe = false;
            }
            current.push(c);
        } else {
            if !current.is_empty() {
                parts.push((std::mem::take(&mut current), current_apostrophe));
                if parts.len() == 3 {
                    break;
                }
            }
            apostrophe = c == '\'';
        }
    }
    if !current.is_empty() && parts.len() < 3 {
        parts.push((current, current_apostrophe));
    }

    match parts.as_slice() {
        [(only, _)] if only.bytes().all(|byte| byte.is_ascii_digit()) => compact(only, order),
        [_, _, _, ..] => separated(&parts[..3], order),
        _ => None,
    }
}

/// A date written without separators: `20261105`, or six digits with a two-digit year.
fn compact(digits: &str, order: DateOrder) -> Option<Date> {
    let (y, m, d) = match (digits.len(), order) {
        (8, DateOrder::Ymd) => (&digits[0..4], &digits[4..6], &digits[6..8]),
        (8, DateOrder::Dmy) => (&digits[4..8], &digits[2..4], &digits[0..2]),
        (8, DateOrder::Mdy) => (&digits[4..8], &digits[0..2], &digits[2..4]),
        (6, DateOrder::Ymd) => (&digits[0..2], &digits[2..4], &digits[4..6]),
        (6, DateOrder::Dmy) => (&digits[4..6], &digits[2..4], &digits[0..2]),
        (6, DateOrder::Mdy) => (&digits[4..6], &digits[0..2], &digits[2..4]),
        _ => return None,
    };
    Date::new(year(y, false)?, m.parse().ok()?, d.parse().ok()?).ok()
}

fn separated(parts: &[(String, bool)], order: DateOrder) -> Option<Date> {
    let named = parts
        .iter()
        .position(|(part, _)| part.chars().any(char::is_alphabetic));
    let (year_part, month, day_part) = match named {
        Some(at) => {
            let month = month_named(&parts[at].0)?;
            let numbers: Vec<&(String, bool)> = parts
                .iter()
                .enumerate()
                .filter(|(index, _)| *index != at)
                .map(|(_, part)| part)
                .collect();
            if numbers
                .iter()
                .any(|(part, _)| part.chars().any(char::is_alphabetic))
            {
                return None;
            }
            // A four-digit number is the year wherever it stands. Otherwise the order
            // says, with the month taking whichever place its name holds.
            let (year_part, day_part) = if numbers[0].0.len() == 4 {
                (numbers[0], numbers[1])
            } else if numbers[1].0.len() == 4 || at == 0 || order != DateOrder::Ymd {
                (numbers[1], numbers[0])
            } else {
                (numbers[0], numbers[1])
            };
            (year_part, month, day_part)
        }
        None => {
            let (y, m, d) = match order {
                DateOrder::Ymd => (&parts[0], &parts[1], &parts[2]),
                DateOrder::Dmy => (&parts[2], &parts[1], &parts[0]),
                DateOrder::Mdy => (&parts[2], &parts[0], &parts[1]),
            };
            if m.0.len() > 2 {
                return None;
            }
            (y, m.0.parse().ok()?, d)
        }
    };
    if day_part.0.len() > 2 {
        return None;
    }
    Date::new(
        year(&year_part.0, year_part.1)?,
        month,
        day_part.0.parse().ok()?,
    )
    .ok()
}

/// The orders that read every one of these dates: the first of them, and whether it was
/// the only one. `None` when no order reads them all. Where more than one does, `usual` is
/// taken if it is among them.
pub(crate) fn date_order(texts: &[&str], usual: Option<DateOrder>) -> Option<(DateOrder, bool)> {
    let fits: Vec<DateOrder> = DateOrder::ALL
        .into_iter()
        .filter(|order| texts.iter().all(|text| date(text, *order).is_some()))
        .collect();
    match fits.as_slice() {
        [] => None,
        [only] => Some((*only, true)),
        several => {
            let chosen = usual
                .filter(|usual| several.contains(usual))
                .unwrap_or(several[0]);
            Some((chosen, false))
        }
    }
}

/// OFX's date and time, `YYYYMMDD` followed by an optional time and zone. The calendar
/// date is the one the bank wrote.
pub(crate) fn compact_date(text: &str) -> Option<Date> {
    let text = text.trim();
    let digits = text.get(..8)?;
    if !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    compact(digits, DateOrder::Ymd)
}

/// An ISO 8601 date, or the date of an ISO 8601 date and time.
pub(crate) fn iso_date(text: &str) -> Option<Date> {
    text.trim().get(..10)?.parse().ok()
}

/// Text with every run of space, tab or line break made one space, and none at either end.
pub(crate) fn tidy(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn point(text: &str) -> Option<String> {
        decimal(text, Marks::Known(DecimalMark::Point))
    }

    fn comma(text: &str) -> Option<String> {
        decimal(text, Marks::Known(DecimalMark::Comma))
    }

    #[test]
    fn figures_come_out_canonical_whatever_surrounds_them() {
        assert_eq!(point("54.20").as_deref(), Some("54.2"));
        assert_eq!(point("-1,234.56").as_deref(), Some("-1234.56"));
        assert_eq!(point("$1,234.56").as_deref(), Some("1234.56"));
        assert_eq!(point("(12.50)").as_deref(), Some("-12.5"));
        assert_eq!(point("12.50-").as_deref(), Some("-12.5"));
        assert_eq!(point("12.50 DR").as_deref(), Some("-12.5"));
        assert_eq!(point("12.50 CR").as_deref(), Some("12.5"));
        assert_eq!(point("USD 7").as_deref(), Some("7"));
        assert_eq!(point("−3.00").as_deref(), Some("-3"));
        assert_eq!(point("0.00").as_deref(), Some("0"));
        assert_eq!(point("-0.00").as_deref(), Some("0"));
        assert_eq!(comma("-1.234,56 €").as_deref(), Some("-1234.56"));
        assert_eq!(comma("1 234,5").as_deref(), Some("1234.5"));
        assert_eq!(point("1'234.50").as_deref(), Some("1234.5"));
    }

    #[test]
    fn a_figure_read_with_the_wrong_mark_is_refused_rather_than_misread() {
        // Read as if a point marked the decimals, 12,50 would be twelve hundred and fifty.
        assert_eq!(point("12,50"), None);
        assert_eq!(comma("1.5"), None);
        assert_eq!(point("1.2.3"), None);
        assert_eq!(point("1,23,456.00"), None);
    }

    #[test]
    fn text_that_is_not_a_figure_is_refused() {
        for text in [
            "",
            "-",
            "abc",
            "1e3",
            "12.5x9",
            "--5",
            "+-5",
            "12.50 total due",
            "1/2",
        ] {
            assert_eq!(point(text), None, "{text:?}");
        }
    }

    #[test]
    fn ofx_takes_either_mark_and_no_grouping() {
        assert_eq!(decimal("-12,50", Marks::Either).as_deref(), Some("-12.5"));
        assert_eq!(decimal("1.5", Marks::Either).as_deref(), Some("1.5"));
        assert_eq!(decimal("1,234.56", Marks::Either), None);
    }

    #[test]
    fn qif_figures_are_worked_out_one_by_one() {
        assert_eq!(
            decimal("1,234.56", Marks::Guess).as_deref(),
            Some("1234.56")
        );
        assert_eq!(
            decimal("1.234,56", Marks::Guess).as_deref(),
            Some("1234.56")
        );
        assert_eq!(decimal("-12,50", Marks::Guess).as_deref(), Some("-12.5"));
        assert_eq!(decimal("1,500", Marks::Guess).as_deref(), Some("1500"));
        assert_eq!(
            decimal("2.000.000", Marks::Guess).as_deref(),
            Some("2000000")
        );
        assert_eq!(decimal("75", Marks::Guess).as_deref(), Some("75"));
    }

    #[test]
    fn differences_are_exact() {
        assert_eq!(subtract("100.1", "0.15").as_deref(), Some("99.95"));
        assert_eq!(subtract("5", "12.5").as_deref(), Some("-7.5"));
        assert_eq!(subtract("1.10", "1.1").as_deref(), Some("0"));
        assert_eq!(negate("-3.5"), "3.5");
        assert_eq!(negate("3.5"), "-3.5");
        assert_eq!(negate("0"), "0");
        assert!(is_zero("0") && !is_zero("0.01"));
    }

    fn day(y: i16, m: i8, d: i8) -> Option<Date> {
        Some(Date::constant(y, m, d))
    }

    #[test]
    fn dates_are_read_in_the_order_given() {
        assert_eq!(date("2026-11-05", DateOrder::Ymd), day(2026, 11, 5));
        assert_eq!(date("05/11/2026", DateOrder::Dmy), day(2026, 11, 5));
        assert_eq!(date("11/05/2026", DateOrder::Mdy), day(2026, 11, 5));
        assert_eq!(date("5.11.26", DateOrder::Dmy), day(2026, 11, 5));
        assert_eq!(date("20261105", DateOrder::Ymd), day(2026, 11, 5));
        assert_eq!(date("05112026", DateOrder::Dmy), day(2026, 11, 5));
        assert_eq!(
            date("2026-11-05 14:32:11", DateOrder::Ymd),
            day(2026, 11, 5)
        );
        assert_eq!(date("05.11.2026 14:32", DateOrder::Dmy), day(2026, 11, 5));
        assert_eq!(date("31/02/2026", DateOrder::Dmy), None);
        assert_eq!(date("2026-11", DateOrder::Ymd), None);
    }

    #[test]
    fn month_names_and_quicken_years_are_understood() {
        assert_eq!(date("5 Nov 2026", DateOrder::Dmy), day(2026, 11, 5));
        assert_eq!(date("Nov 5, 2026", DateOrder::Mdy), day(2026, 11, 5));
        assert_eq!(date("05-NOV-26", DateOrder::Dmy), day(2026, 11, 5));
        assert_eq!(date("November 5 2026", DateOrder::Dmy), day(2026, 11, 5));
        assert_eq!(date("1/ 2'05", DateOrder::Mdy), day(2005, 1, 2));
        assert_eq!(date("12/31'99", DateOrder::Mdy), day(2099, 12, 31));
        assert_eq!(date("12/31/99", DateOrder::Mdy), day(1999, 12, 31));
    }

    #[test]
    fn the_order_of_a_whole_file_is_settled_by_any_date_that_only_one_order_reads() {
        assert_eq!(
            date_order(&["01/02/2026", "13/02/2026"], None),
            Some((DateOrder::Dmy, true))
        );
        assert_eq!(
            date_order(&["01/02/2026", "02/13/2026"], None),
            Some((DateOrder::Mdy, true))
        );
        assert_eq!(
            date_order(&["01/02/2026", "02/03/2026"], Some(DateOrder::Mdy)),
            Some((DateOrder::Mdy, false))
        );
        assert_eq!(
            date_order(&["2026-02-01"], None),
            Some((DateOrder::Ymd, true))
        );
        assert_eq!(date_order(&["soon"], None), None);
    }

    #[test]
    fn ofx_and_iso_dates() {
        assert_eq!(
            compact_date("20261130120000.000[-5:EST]"),
            day(2026, 11, 30)
        );
        assert_eq!(compact_date("20261130"), day(2026, 11, 30));
        assert_eq!(compact_date("2026113"), None);
        assert_eq!(iso_date("2026-11-30T10:00:00+01:00"), day(2026, 11, 30));
        assert_eq!(iso_date("2026-11-30"), day(2026, 11, 30));
    }

    #[test]
    fn a_byte_order_mark_decides_and_valid_utf8_beats_a_wrong_label() {
        assert_eq!(decode(b"\xEF\xBB\xBFcaf\xC3\xA9", None), "café");
        assert_eq!(decode(b"caf\xC3\xA9", Some("windows-1252")), "café");
        assert_eq!(decode(b"caf\xE9", Some("windows-1252")), "café");
        assert_eq!(decode(b"caf\xE9", None), "café");
        assert_eq!(decode(b"\xFF\xFEc\x00a\x00", None), "ca");
        assert!(known_encoding("latin1") && !known_encoding("klingon"));
    }

    #[test]
    fn tidy_text_has_single_spaces() {
        assert_eq!(tidy("  CORNER   GROCER\n LONDON "), "CORNER GROCER LONDON");
    }
}
