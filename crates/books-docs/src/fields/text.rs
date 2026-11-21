//! Text as the field rules see it: folded so that a label matches however a document writes
//! it, cut into tokens that remember where they came from, and lines split where a wide gap
//! shows two things printed side by side.

use crate::reading::{Area, Line, PageText};

/// Text folded for matching: lower case, with accents and the like taken off, so that
/// "Fällig", "FALLIG" and "fällig" are one word, and "Échéance" is "echeance".
pub(crate) fn fold(text: &str) -> String {
    let mut folded = String::with_capacity(text.len());
    for ch in text.chars().flat_map(char::to_lowercase) {
        match ch {
            'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' => folded.push('a'),
            'æ' => folded.push_str("ae"),
            'ç' | 'č' | 'ć' => folded.push('c'),
            'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ę' | 'ě' => folded.push('e'),
            'ì' | 'í' | 'î' | 'ï' | 'ī' => folded.push('i'),
            'ñ' | 'ń' | 'ň' => folded.push('n'),
            'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'ō' => folded.push('o'),
            'œ' => folded.push_str("oe"),
            'ù' | 'ú' | 'û' | 'ü' | 'ū' | 'ů' => folded.push('u'),
            'ý' | 'ÿ' => folded.push('y'),
            'ß' => folded.push_str("ss"),
            'ł' => folded.push('l'),
            'ś' | 'š' => folded.push('s'),
            'ź' | 'ż' | 'ž' => folded.push('z'),
            'ř' => folded.push('r'),
            other => folded.push(other),
        }
    }
    folded
}

/// A run of letters and digits in a line, folded, with where it is in the line's own text.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Token {
    pub folded: String,
    pub start: usize,
    pub end: usize,
}

/// The tokens of a text: its runs of letters and digits. Everything else separates them.
pub(crate) fn tokens(text: &str) -> Vec<Token> {
    let mut found = Vec::new();
    let mut start = None;
    for (at, ch) in text.char_indices() {
        if ch.is_alphanumeric() {
            start.get_or_insert(at);
        } else if let Some(begun) = start.take() {
            found.push(Token {
                folded: fold(&text[begun..at]),
                start: begun,
                end: at,
            });
        }
    }
    if let Some(begun) = start {
        found.push(Token {
            folded: fold(&text[begun..]),
            start: begun,
            end: text.len(),
        });
    }
    found
}

/// A piece of a text between spaces, with where it is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Chunk<'a> {
    pub text: &'a str,
    pub start: usize,
    pub end: usize,
}

/// The pieces of a text between spaces.
pub(crate) fn chunks(text: &str) -> Vec<Chunk<'_>> {
    let mut found = Vec::new();
    let mut start = None;
    for (at, ch) in text.char_indices() {
        if ch.is_whitespace() {
            if let Some(begun) = start.take() {
                found.push(Chunk {
                    text: &text[begun..at],
                    start: begun,
                    end: at,
                });
            }
        } else {
            start.get_or_insert(at);
        }
    }
    if let Some(begun) = start {
        found.push(Chunk {
            text: &text[begun..],
            start: begun,
            end: text.len(),
        });
    }
    found
}

/// The box that a span of a line's text was drawn in: the boxes of the words it touches. A
/// line's text is its words joined by single spaces, which is how a span finds its words.
pub(crate) fn area_of_span(line: &Line, start: usize, end: usize) -> Area {
    let mut offset = 0;
    let mut touched: Option<Area> = None;
    for word in &line.words {
        let (from, to) = (offset, offset + word.text.len());
        if from < end && start < to {
            touched = Some(match touched {
                None => word.area,
                Some(area) => union(area, word.area),
            });
        }
        offset = to + 1;
    }
    touched.unwrap_or(line.area)
}

fn union(a: Area, b: Area) -> Area {
    let x = a.x.min(b.x);
    let y = a.y.min(b.y);
    Area {
        x,
        y,
        width: (a.x + a.width).max(b.x + b.width) - x,
        height: (a.y + a.height).max(b.y + b.height) - y,
    }
}

/// Part of a line set apart from the rest by a wide gap: a label at the left and its amount at
/// the right, or a supplier's name and the word "Invoice" across the head of a page.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Segment {
    pub text: String,
    pub start: usize,
    pub end: usize,
    pub area: Area,
}

/// A line cut where the gap between two words is wider than its words are tall.
pub(crate) fn segments(line: &Line, page: &PageText) -> Vec<Segment> {
    let mut found: Vec<Segment> = Vec::new();
    let mut offset = 0;
    let mut previous_right: Option<f32> = None;
    for word in &line.words {
        let height = word.area.height * page.height;
        let left = word.area.x * page.width;
        let gap = previous_right.map(|right| left - right);
        let starts_new = match gap {
            Some(gap) => gap > 1.2 * height.max(1e-6),
            None => true,
        };
        let (from, to) = (offset, offset + word.text.len());
        match found.last_mut() {
            Some(segment) if !starts_new => {
                segment.text.push(' ');
                segment.text.push_str(&word.text);
                segment.end = to;
                segment.area = union(segment.area, word.area);
            }
            _ => found.push(Segment {
                text: word.text.clone(),
                start: from,
                end: to,
                area: word.area,
            }),
        }
        previous_right = Some((word.area.x + word.area.width) * page.width);
        offset = to + 1;
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folding_takes_off_case_and_accents() {
        assert_eq!(fold("Fällig AM"), "fallig am");
        assert_eq!(fold("Échéance"), "echeance");
        assert_eq!(fold("Straße"), "strasse");
        assert_eq!(fold("N°"), "n°");
    }

    #[test]
    fn tokens_remember_where_they_are() {
        let text = "Rechnungs-Nr.: RE-2026";
        let found = tokens(text);
        let folded: Vec<&str> = found.iter().map(|token| token.folded.as_str()).collect();
        assert_eq!(folded, ["rechnungs", "nr", "re", "2026"]);
        assert_eq!(&text[found[1].start..found[1].end], "Nr");
    }

    #[test]
    fn chunks_are_the_pieces_between_spaces() {
        let found = chunks("  TOTAL  £18.74 ");
        assert_eq!(found.len(), 2);
        assert_eq!(found[1].text, "£18.74");
        assert_eq!(found[1].start, 9);
    }
}
