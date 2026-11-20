//! Words and lines from characters and boxes.
//!
//! A PDF gives its text a character at a time, each with the box it is drawn in, in the order
//! the file draws them, which is not always the order a person reads them. Text recognition
//! gives words, or runs of words. Both become the same thing here: words with their boxes,
//! gathered into lines from the top of the page down, each read from left to right.

use crate::reading::{Area, Line, Word};

/// A character and the box it is drawn in, in the page's own units, measured from the page's
/// top left corner.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Glyph {
    pub ch: char,
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

impl Glyph {
    fn has_box(&self) -> bool {
        self.right > self.left && self.bottom > self.top
    }

    fn height(&self) -> f32 {
        self.bottom - self.top
    }
}

/// A word and its box, in the page's own units, measured from the page's top left corner.
#[derive(Clone, Debug, PartialEq)]
pub struct Placed {
    pub text: String,
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    pub confidence: Option<f32>,
}

impl Placed {
    fn height(&self) -> f32 {
        self.bottom - self.top
    }

    fn middle(&self) -> f32 {
        (self.top + self.bottom) / 2.0
    }

    fn centre(&self) -> f32 {
        (self.left + self.right) / 2.0
    }

    fn widen(&mut self, glyph: &Glyph) {
        self.left = self.left.min(glyph.left);
        self.top = self.top.min(glyph.top);
        self.right = self.right.max(glyph.right);
        self.bottom = self.bottom.max(glyph.bottom);
    }
}

/// How far apart two characters on a line may be, as a share of their height, and still
/// belong to one word.
const WORD_GAP: f32 = 0.3;

/// Words from characters in the order a file draws them. A space or a line break ends a word,
/// and so does a gap wider than a third of the characters' height, a step back to the left,
/// or a move to another line. A character drawn with no box, such as an accent drawn apart,
/// joins the word it follows.
pub fn words_from_glyphs(glyphs: &[Glyph]) -> Vec<Placed> {
    let mut words: Vec<Placed> = Vec::new();
    let mut current: Option<(Placed, Glyph)> = None;
    for glyph in glyphs {
        if glyph.ch.is_whitespace() || glyph.ch.is_control() {
            words.extend(current.take().map(|(word, _)| word));
            continue;
        }
        if !glyph.has_box() {
            if let Some((word, _)) = current.as_mut() {
                word.text.push(glyph.ch);
            }
            continue;
        }
        if let Some((word, last)) = current.as_mut() {
            let height = last.height().max(glyph.height());
            let overlap = last.bottom.min(glyph.bottom) - last.top.max(glyph.top);
            let same_line = overlap >= 0.5 * last.height().min(glyph.height());
            let gap = glyph.left - last.right;
            let backwards = glyph.left < last.left - 0.5 * height;
            if same_line && gap <= WORD_GAP * height && !backwards {
                word.text.push(glyph.ch);
                word.widen(glyph);
                *last = *glyph;
                continue;
            }
        }
        words.extend(current.take().map(|(word, _)| word));
        current = Some((
            Placed {
                text: glyph.ch.to_string(),
                left: glyph.left,
                top: glyph.top,
                right: glyph.right,
                bottom: glyph.bottom,
                confidence: None,
            },
            *glyph,
        ));
    }
    words.extend(current.map(|(word, _)| word));
    words
}

/// Lines from words, from the top of the page down, each read from left to right. A word
/// belongs to a line when its middle lies within half a line's height of the line's middle,
/// so that a label at the left and its amount far to the right make one line, as a person
/// reads them. Boxes become fractions of a page `width` by `height`.
pub fn lines_from_words(words: Vec<Placed>, width: f32, height: f32) -> Vec<Line> {
    lines_from_runs(
        words.into_iter().map(|word| vec![word]).collect(),
        width,
        height,
    )
}

/// Lines from the runs of words text recognition finds, each run a piece of a line the engine
/// read as one. A run is kept whole, even when a photo tilts it, and runs side by side on the
/// page, such as a label and its amount far to the right, join into one line, allowing for the
/// tilt of the photo. Boxes become fractions of a picture `width` by `height`.
pub fn lines_from_runs(runs: Vec<Vec<Placed>>, width: f32, height: f32) -> Vec<Line> {
    struct Run {
        words: Vec<Placed>,
        /// The run's middle, as it would be on the page held level.
        middle: f32,
        size: f32,
        left: f32,
    }
    let mut runs: Vec<Vec<Placed>> = runs
        .into_iter()
        .map(|mut words| {
            words.retain(|word| !word.text.trim().is_empty() && word.height() > 0.0);
            words
        })
        .filter(|words| !words.is_empty())
        .collect();
    let slope = slope_of(&runs);
    let mut runs: Vec<Run> = runs
        .drain(..)
        .map(|words| {
            let count = words.len() as f32;
            Run {
                middle: words
                    .iter()
                    .map(|word| word.middle() - slope * word.centre())
                    .sum::<f32>()
                    / count,
                size: words.iter().map(Placed::height).sum::<f32>() / count,
                left: words.iter().map(|word| word.left).fold(f32::MAX, f32::min),
                words,
            }
        })
        .collect();
    runs.sort_by(|a, b| a.middle.total_cmp(&b.middle));

    // Each line keeps the running mean of its runs' middles and heights.
    let mut rows: Vec<(Vec<Run>, f32, f32)> = Vec::new();
    for run in runs {
        if let Some((members, middle, size)) = rows.last_mut()
            && (run.middle - *middle).abs() <= 0.5 * size.min(run.size)
        {
            let count = members.len() as f32;
            *middle = (*middle * count + run.middle) / (count + 1.0);
            *size = (*size * count + run.size) / (count + 1.0);
            members.push(run);
            continue;
        }
        let (middle, size) = (run.middle, run.size);
        rows.push((vec![run], middle, size));
    }

    rows.into_iter()
        .map(|(mut members, _, _)| {
            members.sort_by(|a, b| a.left.total_cmp(&b.left));
            line_of(
                members.into_iter().flat_map(|run| run.words).collect(),
                width,
                height,
            )
        })
        .collect()
}

/// How far the page's lines fall for each unit across, from the runs of two words or more: the
/// middle of their slopes, since a photo taken at an angle tilts every line alike. A page held
/// level, or with no such runs, has none.
fn slope_of(runs: &[Vec<Placed>]) -> f32 {
    let mut slopes: Vec<f32> = runs
        .iter()
        .filter(|run| run.len() >= 2)
        .filter_map(|run| {
            let count = run.len() as f32;
            let across = run.iter().map(Placed::centre).sum::<f32>() / count;
            let down = run.iter().map(Placed::middle).sum::<f32>() / count;
            let spread: f32 = run
                .iter()
                .map(|word| (word.centre() - across).powi(2))
                .sum();
            let together: f32 = run
                .iter()
                .map(|word| (word.centre() - across) * (word.middle() - down))
                .sum();
            (spread > 0.0).then(|| together / spread)
        })
        .collect();
    if slopes.is_empty() {
        return 0.0;
    }
    slopes.sort_by(f32::total_cmp);
    // No photo of a document is turned by more than about fourteen degrees and still read.
    slopes[slopes.len() / 2].clamp(-0.25, 0.25)
}

/// A line of words already in reading order.
fn line_of(members: Vec<Placed>, width: f32, height: f32) -> Line {
    let area = area_of(
        members
            .iter()
            .map(|word| word.left)
            .fold(f32::MAX, f32::min),
        members.iter().map(|word| word.top).fold(f32::MAX, f32::min),
        members
            .iter()
            .map(|word| word.right)
            .fold(f32::MIN, f32::max),
        members
            .iter()
            .map(|word| word.bottom)
            .fold(f32::MIN, f32::max),
        width,
        height,
    );
    let words: Vec<Word> = members
        .into_iter()
        .map(|word| Word {
            area: area_of(word.left, word.top, word.right, word.bottom, width, height),
            text: word.text,
            confidence: word.confidence,
        })
        .collect();
    Line {
        text: words
            .iter()
            .map(|word| word.text.as_str())
            .collect::<Vec<_>>()
            .join(" "),
        area,
        words,
    }
}

/// A box as fractions of the page, kept within it.
fn area_of(left: f32, top: f32, right: f32, bottom: f32, width: f32, height: f32) -> Area {
    if !(width > 0.0 && height > 0.0) {
        return Area::default();
    }
    let x = (left / width).clamp(0.0, 1.0);
    let y = (top / height).clamp(0.0, 1.0);
    Area {
        x,
        y,
        width: (right / width).clamp(0.0, 1.0) - x,
        height: (bottom / height).clamp(0.0, 1.0) - y,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Characters of one size drawn left to right from `left` on the line whose top is `top`.
    fn typed(text: &str, left: f32, top: f32) -> Vec<Glyph> {
        text.chars()
            .enumerate()
            .map(|(index, ch)| {
                let left = left + index as f32 * 6.0;
                Glyph {
                    ch,
                    left,
                    top,
                    right: if ch == ' ' { left } else { left + 6.0 },
                    bottom: top + 10.0,
                }
            })
            .collect()
    }

    fn texts(lines: &[Line]) -> Vec<&str> {
        lines.iter().map(|line| line.text.as_str()).collect()
    }

    #[test]
    fn characters_become_words_at_spaces_and_wide_gaps() {
        let mut glyphs = typed("Total due", 10.0, 100.0);
        glyphs.extend(typed("84.12", 200.0, 100.0));
        let words = words_from_glyphs(&glyphs);
        let texts: Vec<&str> = words.iter().map(|word| word.text.as_str()).collect();
        assert_eq!(texts, ["Total", "due", "84.12"]);
        assert_eq!(words[2].left, 200.0);
        assert_eq!(words[2].right, 230.0);
    }

    #[test]
    fn lines_run_top_down_and_read_left_to_right_whatever_order_they_were_drawn_in() {
        let mut glyphs = typed("84.12", 200.0, 100.0);
        glyphs.extend(typed("Corner Grocer", 10.0, 20.0));
        glyphs.extend(typed("Total", 10.0, 101.0));
        let lines = lines_from_words(words_from_glyphs(&glyphs), 300.0, 400.0);
        assert_eq!(texts(&lines), ["Corner Grocer", "Total 84.12"]);

        let total = &lines[1];
        assert!((total.area.x - 10.0 / 300.0).abs() < 1e-6);
        assert!((total.area.y - 100.0 / 400.0).abs() < 1e-6);
        assert!((total.area.width - 220.0 / 300.0).abs() < 1e-6);
        assert_eq!(total.words[1].text, "84.12");
    }

    #[test]
    fn a_character_with_no_box_joins_the_word_it_follows() {
        let mut glyphs = typed("Cafe", 10.0, 10.0);
        glyphs.push(Glyph {
            ch: '\u{301}',
            left: 0.0,
            top: 0.0,
            right: 0.0,
            bottom: 0.0,
        });
        let words = words_from_glyphs(&glyphs);
        assert_eq!(words.len(), 1);
        assert_eq!(words[0].text, "Cafe\u{301}");
    }

    #[test]
    fn a_tilted_run_stays_whole_and_a_run_beside_another_joins_its_line() {
        let word = |text: &str, left: f32, top: f32| Placed {
            text: text.to_owned(),
            left,
            top,
            right: left + 40.0,
            bottom: top + 10.0,
            confidence: Some(0.95),
        };
        // A photo tilts every line down to the right, 0.12 for each unit across: the heading by
        // more than half a line over its words, and the amount lower than its label, far to its
        // left, by more than a whole line.
        let runs = vec![
            vec![word("84.12", 200.0, 62.8)],
            vec![
                word("Corner", 10.0, 10.0),
                word("Grocer", 60.0, 16.0),
                word("Ltd", 110.0, 22.0),
            ],
            vec![word("Total", 10.0, 40.0)],
        ];
        let lines = lines_from_runs(runs, 300.0, 400.0);
        assert_eq!(texts(&lines), ["Corner Grocer Ltd", "Total 84.12"]);
    }

    #[test]
    fn boxes_stay_within_the_page() {
        let lines = lines_from_words(
            vec![Placed {
                text: "edge".to_owned(),
                left: -5.0,
                top: 390.0,
                right: 320.0,
                bottom: 410.0,
                confidence: Some(0.9),
            }],
            300.0,
            400.0,
        );
        let area = lines[0].area;
        assert_eq!((area.x, area.width), (0.0, 1.0));
        assert!(area.y + area.height <= 1.0);
        assert_eq!(lines[0].words[0].confidence, Some(0.9));
    }
}
