//! How wide text comes out in Hanken Grotesk, near enough to decide how a table is laid on
//! the page. Measured from the font: its figures are all 0.56 of the type's size, as tabular
//! figures are; lower-case letters average 0.50 and capitals 0.64; marks are narrower. The
//! guesses lean wide, so a column judged to fit does.

/// The width of text in ems, as set in Hanken Grotesk at the weight given.
pub(crate) fn ems(text: &str, strong: bool) -> f64 {
    let width: f64 = text
        .chars()
        .map(|c| match c {
            '0'..='9' => 0.56,
            '.' | ',' | ':' | ';' | '\'' | '!' | '|' | 'i' | 'j' | 'l' => 0.25,
            '(' | ')' | '[' | ']' | ' ' => 0.28,
            '-' => 0.33,
            'f' | 't' | 'r' => 0.36,
            'm' | 'w' => 0.84,
            'M' | 'W' => 0.98,
            c if c.is_uppercase() => 0.68,
            _ => 0.54,
        })
        .sum();
    if strong { width * 1.03 } else { width }
}
