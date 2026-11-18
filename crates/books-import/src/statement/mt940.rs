//! SWIFT MT940, the customer statement message many European banks still offer.
//!
//! An MT940 file is a run of tagged fields: `:25:` names the account, `:60F:` gives the
//! opening balance, each `:61:` is one entry and the `:86:` after it describes it, and
//! `:62F:` gives the closing balance. Figures use a comma for the decimal mark, and dates
//! are `YYMMDD`. A file often holds one statement a day; those for the same account are
//! read as one.

use books_domain::Date;

use super::text::{self, DecimalMark, Marks};
use super::{Balance, Format, LineProblem, Note, Statement, StatementError, StatementLine};

/// One statement's fields, in order, with their continuation lines joined.
struct Message {
    fields: Vec<(String, String)>,
}

pub(super) fn read(text: &str, part: usize) -> Result<Statement, StatementError> {
    let messages = messages(text);
    if messages.is_empty() {
        return Err(StatementError::Unrecognised);
    }
    let mut groups: Vec<(Option<String>, Vec<Message>)> = Vec::new();
    for message in messages {
        let account = message
            .fields
            .iter()
            .find(|(tag, _)| tag == "25")
            .map(|(_, value)| text::tidy(value));
        match groups.iter_mut().find(|(seen, _)| *seen == account) {
            Some((_, members)) => members.push(message),
            None => groups.push((account, vec![message])),
        }
    }
    let statements = groups
        .into_iter()
        .map(|(account, members)| account_statement(account, &members))
        .collect();
    super::choose(statements, part)
}

/// The file split into messages at each `:20:`, its fields gathered.
fn messages(text: &str) -> Vec<Message> {
    let mut messages: Vec<Message> = Vec::new();
    let mut current: Option<Message> = None;
    for raw in text.lines() {
        // A space at the end of a line can end a word in a description that runs on to the
        // next line, so only the line break itself is taken off.
        let line = raw.trim_end_matches('\r');
        // SWIFT's own envelope, `{1:...}{2:...}{4:` and the closing `-}`, is passed over.
        let line = match line.rfind("{4:") {
            Some(at) => &line[at + 3..],
            None => line,
        };
        let bare = line.trim();
        if bare == "-" || bare == "-}" || bare.starts_with("{5:") || bare.is_empty() {
            continue;
        }
        if let Some((tag, value)) = tagged(line) {
            if tag == "20" {
                if let Some(done) = current.take() {
                    messages.push(done);
                }
                current = Some(Message { fields: Vec::new() });
            }
            let message = current.get_or_insert_with(|| Message { fields: Vec::new() });
            message.fields.push((tag.to_owned(), value.to_owned()));
        } else if let Some(message) = current.as_mut()
            && let Some((_, value)) = message.fields.last_mut()
        {
            value.push('\n');
            value.push_str(line);
        }
    }
    if let Some(done) = current {
        messages.push(done);
    }
    messages.retain(|message| {
        message
            .fields
            .iter()
            .any(|(tag, _)| matches!(tag.as_str(), "61" | "60F" | "60M" | "62F" | "62M"))
    });
    messages
}

/// A line that begins a field, `:61:...`, as its tag and the rest.
fn tagged(line: &str) -> Option<(&str, &str)> {
    let rest = line.strip_prefix(':')?;
    let end = rest.find(':')?;
    let tag = &rest[..end];
    let bytes = tag.as_bytes();
    let valid = (2..=3).contains(&bytes.len())
        && bytes[..2].iter().all(u8::is_ascii_digit)
        && bytes[2..].iter().all(u8::is_ascii_uppercase);
    valid.then(|| (tag, &rest[end + 1..]))
}

fn account_statement(account: Option<String>, members: &[Message]) -> Statement {
    let mut statement = Statement::new(Format::Mt940);
    statement.account = account;
    let mut entry = 0_u32;
    let mut zero = 0_u32;
    for message in members {
        let mut fields = message.fields.iter().peekable();
        while let Some((tag, value)) = fields.next() {
            match tag.as_str() {
                "60F" | "60M" if statement.opening.is_none() => {
                    if let Some((balance, currency)) = balance(value) {
                        statement.opening = Some(balance);
                        statement.currency.get_or_insert(currency);
                    }
                }
                "62F" | "62M" => {
                    if let Some((balance, currency)) = balance(value) {
                        statement.closing = Some(balance);
                        statement.currency.get_or_insert(currency);
                    }
                }
                "61" => {
                    entry += 1;
                    let information = fields
                        .next_if(|(next, _)| next == "86")
                        .map(|(_, value)| value.as_str());
                    match line(value, information, entry) {
                        Ok(Some(line)) => statement.lines.push(line),
                        Ok(None) => zero += 1,
                        Err(problem) => statement.problems.push(problem),
                    }
                }
                _ => {}
            }
        }
    }
    statement.add_note(Note::ZERO_LEFT_OUT, zero);
    statement.finish();
    statement
}

/// A balance field: `C261130EUR1234,56`, credit or debit, date, currency, figure.
fn balance(value: &str) -> Option<(Balance, String)> {
    let value = value.trim();
    let mark = value.get(..1)?;
    let date = yymmdd(value.get(1..7)?)?;
    let currency = value.get(7..10)?.to_owned();
    let size = text::decimal(value.get(10..)?, Marks::Known(DecimalMark::Comma))?;
    let amount = if mark == "D" {
        text::negate(&size)
    } else {
        size
    };
    Some((
        Balance {
            amount,
            date: Some(date),
        },
        currency,
    ))
}

fn yymmdd(digits: &str) -> Option<Date> {
    if digits.len() != 6 || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let year: i16 = digits[0..2].parse().ok()?;
    Date::new(
        2000 + year,
        digits[2..4].parse().ok()?,
        digits[4..6].parse().ok()?,
    )
    .ok()
}

/// One `:61:` entry and the `:86:` that describes it.
///
/// The entry reads: value date `YYMMDD`, an optional booking date `MMDD`, the direction
/// (`C`, `D`, or `RC` and `RD` for reversals), an optional letter of the currency, the
/// figure, a four-character type such as `NTRF`, the account holder's reference, and after
/// `//` the bank's. A second line may add details.
fn line(
    value: &str,
    information: Option<&str>,
    entry: u32,
) -> Result<Option<StatementLine>, LineProblem> {
    let (first, details) = value.split_once('\n').unwrap_or((value, ""));
    let first = first.trim();
    let value_date = first.get(..6).and_then(yymmdd);
    let Some(value_date) = value_date else {
        return Err(LineProblem::date(entry, first.get(..6).unwrap_or(first)));
    };
    let mut rest = &first[6..];
    let mut date = value_date;
    if let Some(booking) = rest
        .get(..4)
        .filter(|part| part.bytes().all(|byte| byte.is_ascii_digit()))
    {
        let month: i8 = booking[..2].parse().unwrap_or(0);
        let day: i8 = booking[2..].parse().unwrap_or(0);
        // The booking date's year is the value date's, or the one either side of it
        // where the two straddle a new year.
        let year = value_date.year();
        let candidates = [year - 1, year, year + 1];
        if let Some(booked) = candidates
            .iter()
            .filter_map(|year| Date::new(*year, month, day).ok())
            .min_by_key(|booked| {
                booked
                    .since(value_date)
                    .ok()
                    .map_or(i64::MAX, |span| i64::from(span.get_days()).abs())
            })
        {
            date = booked;
        }
        rest = &rest[4..];
    }
    let (sign, after) = if let Some(after) = rest.strip_prefix("RC") {
        (-1, after)
    } else if let Some(after) = rest.strip_prefix("RD") {
        (1, after)
    } else if let Some(after) = rest.strip_prefix('C') {
        (1, after)
    } else if let Some(after) = rest.strip_prefix('D') {
        (-1, after)
    } else {
        return Err(LineProblem::amount(entry, rest));
    };
    // The third letter of the currency, given when the account holds several.
    let after = match after.chars().next() {
        Some(letter) if letter.is_ascii_alphabetic() => &after[1..],
        _ => after,
    };
    let figure_end = after
        .find(|c: char| !c.is_ascii_digit() && c != ',')
        .unwrap_or(after.len());
    let size = text::decimal(&after[..figure_end], Marks::Known(DecimalMark::Comma))
        .ok_or_else(|| LineProblem::amount(entry, &after[..figure_end]))?;
    if text::is_zero(&size) {
        return Ok(None);
    }
    let amount = if sign < 0 { text::negate(&size) } else { size };
    let after = &after[figure_end..];
    let kind = after
        .get(..4)
        .map(str::to_owned)
        .filter(|kind| !kind.trim().is_empty());
    let references = after.get(4..).unwrap_or_default();
    let (own, bank) = match references.split_once("//") {
        Some((own, bank)) => (own, Some(bank)),
        None => (references, None),
    };
    let reference = |text: &str| -> Option<String> {
        let text = text.trim();
        (!text.is_empty() && !text.eq_ignore_ascii_case("NONREF")).then(|| text.to_owned())
    };

    let (payee, memo) = information.map(described).unwrap_or_default();
    let memo = if memo.is_empty() {
        text::tidy(details)
    } else {
        memo
    };
    Ok(Some(StatementLine {
        bank_id: bank.and_then(reference),
        date,
        value_date: Some(value_date),
        amount,
        payee,
        memo,
        number: reference(own),
        kind,
        category: None,
        entry,
    }))
}

/// Who and what, from an `:86:` field. Banks write it as free text, or structured: German
/// banks with `?` and a two-digit code before each part, Dutch banks with `/KEY/value`.
fn described(information: &str) -> (String, String) {
    if information.contains('?') && information.find('?').is_some_and(|at| at <= 4) {
        // The field's lines break wherever 65 characters run out, so they join without
        // a space.
        let joined: String = information.lines().collect();
        let mut purpose = Vec::new();
        let mut name = Vec::new();
        for part in joined.split('?').skip(1) {
            let at = part.char_indices().nth(2).map_or(part.len(), |(at, _)| at);
            let (code, value) = part.split_at(at);
            // Each part keeps its own spaces: a part that ends in one ends a word.
            match code {
                "20" | "21" | "22" | "23" | "24" | "25" | "26" | "27" | "28" | "29" | "60"
                | "61" | "62" | "63" => purpose.push(value),
                "32" | "33" => name.push(value),
                _ => {}
            }
        }
        return (text::tidy(&name.concat()), text::tidy(&purpose.concat()));
    }
    let joined: String = information.lines().collect::<Vec<_>>().join("");
    if joined.starts_with('/') {
        let mut name = String::new();
        let mut purpose = String::new();
        let parts: Vec<&str> = joined.split('/').collect();
        let mut index = 1;
        while index + 1 < parts.len() {
            let key = parts[index];
            let value = parts[index + 1];
            match key {
                "NAME" => name = value.to_owned(),
                "REMI" | "PREF" if purpose.is_empty() => purpose = value.to_owned(),
                _ => {}
            }
            index += 2;
        }
        if !name.is_empty() || !purpose.is_empty() {
            return (text::tidy(&name), text::tidy(&purpose));
        }
    }
    let free = text::tidy(&information.lines().collect::<Vec<_>>().join(" "));
    (free, String::new())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_lines_that_begin_a_field_are_tagged() {
        assert_eq!(
            tagged(":61:2611051105D12,50NTRF"),
            Some(("61", "2611051105D12,50NTRF"))
        );
        assert_eq!(
            tagged(":60F:C261101EUR1,00"),
            Some(("60F", "C261101EUR1,00"))
        );
        assert_eq!(tagged(":1x:no"), None);
        assert_eq!(tagged("?20Rent"), None);
    }

    #[test]
    fn german_and_dutch_structures_and_free_text_are_read() {
        // Parts break wherever their room runs out, even inside a word.
        let german =
            "166?00SEPA-UEBERWEISUNG?20Miete Novem?21ber, Wohnung 4?32Hausverwaltung \n?33Lindgren";
        assert_eq!(
            described(german),
            (
                "Hausverwaltung Lindgren".to_owned(),
                "Miete November, Wohnung 4".to_owned()
            )
        );
        let dutch = "/TRTP/SEPA OVERBOEKING/IBAN/NL02TEST0123456789/NAME/J. de Vries/REMI/Factuur 2026-118/";
        assert_eq!(
            described(dutch),
            ("J. de Vries".to_owned(), "Factuur 2026-118".to_owned())
        );
        assert_eq!(
            described("CARD PAYMENT\nCORNER GROCER"),
            ("CARD PAYMENT CORNER GROCER".to_owned(), String::new())
        );
    }
}
