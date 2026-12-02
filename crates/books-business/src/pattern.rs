//! How a series writes its numbers.
//!
//! A pattern is text with places for the number and the year: `INV-{year}-{number:4}` writes
//! the twelfth invoice of 2027 as `INV-2027-0012`. `{number}` writes the number as it is, and
//! `{number:4}` pads it with noughts to four digits; `{year}` is the year in full and `{yy}` its
//! last two digits. Every pattern has its number once. The same pattern reads a number back out
//! of what it wrote, so that numbering can carry on from the highest given.

use std::fmt::Write;

/// One piece of a pattern.
#[derive(Clone, PartialEq, Eq, Debug)]
enum Piece {
    Text(String),
    /// The year in full.
    Year,
    /// The year's last two digits.
    ShortYear,
    /// The number, padded with noughts to at least so many digits.
    Number {
        width: usize,
    },
}

/// How a series writes its numbers.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Pattern {
    pieces: Vec<Piece>,
}

impl Pattern {
    /// The longest a number may be padded to.
    pub const MAX_WIDTH: usize = 12;

    /// Reads a pattern such as `INV-{year}-{number:4}`.
    pub fn parse(text: &str) -> Result<Pattern, PatternError> {
        let mut pieces = Vec::new();
        let mut rest = text;
        let mut numbers = 0;
        while !rest.is_empty() {
            match rest.find(['{', '}']) {
                None => {
                    pieces.push(Piece::Text(rest.to_owned()));
                    rest = "";
                }
                Some(at) if rest[at..].starts_with('}') => {
                    return Err(PatternError::Unknown {
                        place: rest[at..].chars().take(12).collect(),
                    });
                }
                Some(at) => {
                    if at > 0 {
                        pieces.push(Piece::Text(rest[..at].to_owned()));
                    }
                    let after = &rest[at + 1..];
                    let Some(end) = after.find('}') else {
                        return Err(PatternError::Unclosed);
                    };
                    let place = &after[..end];
                    let piece = match place.trim() {
                        "year" => Piece::Year,
                        "yy" => Piece::ShortYear,
                        "number" => Piece::Number { width: 0 },
                        other => match other.strip_prefix("number:") {
                            Some(width) => match width.trim().parse::<usize>() {
                                Ok(width) if width <= Self::MAX_WIDTH => Piece::Number { width },
                                _ => {
                                    return Err(PatternError::Unknown {
                                        place: place.to_owned(),
                                    });
                                }
                            },
                            None => {
                                return Err(PatternError::Unknown {
                                    place: place.to_owned(),
                                });
                            }
                        },
                    };
                    if matches!(piece, Piece::Number { .. }) {
                        numbers += 1;
                    }
                    pieces.push(piece);
                    rest = &after[end + 1..];
                }
            }
        }
        match numbers {
            0 => Err(PatternError::NoNumber),
            1 => Ok(Pattern { pieces }),
            _ => Err(PatternError::TwoNumbers),
        }
    }

    /// Whether the pattern writes the year, as a series that starts again each year must, or
    /// its numbers would repeat.
    pub fn has_year(&self) -> bool {
        self.pieces
            .iter()
            .any(|piece| matches!(piece, Piece::Year | Piece::ShortYear))
    }

    /// The number as the pattern writes it, in the year given.
    pub fn format(&self, year: i16, number: u64) -> String {
        let mut text = String::new();
        for piece in &self.pieces {
            match piece {
                Piece::Text(words) => text.push_str(words),
                Piece::Year => {
                    let _ = write!(text, "{year:04}");
                }
                Piece::ShortYear => {
                    let _ = write!(text, "{:02}", year.rem_euclid(100));
                }
                Piece::Number { width } => {
                    let _ = write!(text, "{number:0width$}");
                }
            }
        }
        text
    }

    /// The number in text the pattern wrote, or `None` where the text does not have the
    /// pattern's shape, as a number typed in another way does not.
    pub fn read(&self, text: &str) -> Option<u64> {
        let mut rest = text;
        let mut number = None;
        for (index, piece) in self.pieces.iter().enumerate() {
            match piece {
                Piece::Text(words) => rest = rest.strip_prefix(words.as_str())?,
                Piece::Year => rest = digits(rest, Some(4))?.1,
                Piece::ShortYear => rest = digits(rest, Some(2))?.1,
                Piece::Number { width } => {
                    // The number takes every digit up to the next piece's own text.
                    let (found, after) = match self.pieces.get(index + 1) {
                        Some(Piece::Text(next)) => {
                            let end = rest.find(next.as_str())?;
                            let found = &rest[..end];
                            (found, &rest[end..])
                        }
                        Some(_) => digits(rest, None)?,
                        None => (rest, ""),
                    };
                    if found.is_empty()
                        || found.len() < *width
                        || !found.bytes().all(|b| b.is_ascii_digit())
                    {
                        return None;
                    }
                    number = Some(found.parse().ok()?);
                    rest = after;
                }
            }
        }
        if rest.is_empty() { number } else { None }
    }
}

/// The digits at the start of `text`: exactly `count` of them where a count is given, else
/// all there are. `None` where there are not so many.
fn digits(text: &str, count: Option<usize>) -> Option<(&str, &str)> {
    let available = text.bytes().take_while(u8::is_ascii_digit).count();
    let taken = match count {
        Some(count) if available >= count => count,
        Some(_) => return None,
        None if available > 0 => available,
        None => return None,
    };
    Some(text.split_at(taken))
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PatternError {
    #[error("a pattern needs a place for the number, such as {{number:4}}")]
    NoNumber,
    #[error("a pattern can have only one place for the number")]
    TwoNumbers,
    #[error("`{{{place}}}` is not a place a pattern knows")]
    Unknown { place: String },
    #[error("a place in the pattern is opened with {{ but never closed")]
    Unclosed,
}

impl books_domain::ErrorCode for PatternError {
    fn code(&self) -> &'static str {
        "series.pattern_invalid"
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    #[test]
    fn writes_numbers_by_the_pattern() {
        let pattern = Pattern::parse("INV-{year}-{number:4}").unwrap();
        assert_eq!(pattern.format(2027, 12), "INV-2027-0012");
        assert_eq!(pattern.format(2027, 12_345), "INV-2027-12345");
        assert!(pattern.has_year());
        let pattern = Pattern::parse("{number:6}").unwrap();
        assert_eq!(pattern.format(2027, 42), "000042");
        assert!(!pattern.has_year());
        assert_eq!(
            Pattern::parse("CN{yy}/{number}").unwrap().format(2027, 7),
            "CN27/7"
        );
    }

    #[test]
    fn reads_back_what_it_wrote_and_nothing_else() {
        let pattern = Pattern::parse("INV-{year}-{number:4}").unwrap();
        assert_eq!(pattern.read("INV-2027-0012"), Some(12));
        assert_eq!(pattern.read("INV-2027-12345"), Some(12_345));
        assert_eq!(pattern.read("INV-27-0012"), None);
        assert_eq!(pattern.read("INV-2027-12"), None);
        assert_eq!(pattern.read("Special order"), None);
        let pattern = Pattern::parse("C-{number:4}").unwrap();
        assert_eq!(pattern.read("C-0004"), Some(4));
        assert_eq!(pattern.read("C-0004x"), None);
        let pattern = Pattern::parse("{number}/{year}").unwrap();
        assert_eq!(pattern.read("17/2027"), Some(17));
    }

    #[test]
    fn refuses_a_pattern_without_one_number() {
        assert_eq!(Pattern::parse("INV-{year}"), Err(PatternError::NoNumber));
        assert_eq!(
            Pattern::parse("{number}-{number}"),
            Err(PatternError::TwoNumbers)
        );
        assert_eq!(Pattern::parse("INV-{number"), Err(PatternError::Unclosed));
        assert!(matches!(
            Pattern::parse("INV-{month}-{number}"),
            Err(PatternError::Unknown { .. })
        ));
        assert!(matches!(
            Pattern::parse("INV-{number:20}"),
            Err(PatternError::Unknown { .. })
        ));
        assert!(matches!(
            Pattern::parse("INV}-{number}"),
            Err(PatternError::Unknown { .. })
        ));
    }

    proptest! {
        #[test]
        fn every_number_written_reads_back(
            prefix in "[A-Z]{0,4}",
            separator in "[-/ ]{0,1}",
            width in 0usize..8,
            year in 2000i16..2100,
            number in 1u64..10_000_000,
        ) {
            let pattern =
                Pattern::parse(&format!("{prefix}{{year}}{separator}{{number:{width}}}")).unwrap();
            let written = pattern.format(year, number);
            prop_assert_eq!(pattern.read(&written), Some(number));
        }
    }
}
