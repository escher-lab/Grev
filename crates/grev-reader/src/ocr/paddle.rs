//! PaddleOCR's PP-OCRv5 mobile models, run by rten: a detector that finds the lines of text in
//! a picture, and a reader for Latin script that reads each line. Both models, and the reader's
//! alphabet, are files beside the program, which `tools/native/fetch.mjs` downloads.
//!
//! Each model is fed, and its answer read, as PaddleOCR's own pipeline does: pictures in blue,
//! green, red order; the detector's map of how likely each pixel is to be text turned into
//! boxes and grown a little; and each box straightened, scaled to the reader's height and read
//! with CTC decoding.

use std::path::Path;

use grev_docs::layout::Placed;
use grev_docs::reading::codes;
use image::imageops::{self, FilterType};
use image::{GrayImage, Luma, Rgb, RgbImage};
use imageproc::geometry::min_area_rect;
use imageproc::point::Point;
use imageproc::region_labelling::{Connectivity, connected_components};
use rten::Model;
use rten_tensor::NdTensor;
use rten_tensor::prelude::*;

use super::Recogniser;
use crate::Failure;

/// The engine's files, in the folder of native files.
pub const DETECTOR: &str = "ocr/paddle-det.onnx";
pub const READER: &str = "ocr/paddle-latin-rec.onnx";
pub const ALPHABET: &str = "ocr/paddle-latin-rec.yml";

/// The detector sees a picture scaled so that its longer side lies between these, in pixels:
/// small pictures are enlarged so that their text is large enough to find, and large ones
/// reduced, since text on a page scanned at 300 dpi is still large enough at this size.
const SMALLEST_LONG_SIDE: f32 = 960.0;
const LARGEST_LONG_SIDE: f32 = 1920.0;
/// The detector's sides are multiples of this many pixels.
const STRIDE: f32 = 32.0;
/// How sure the detector must be that a pixel is text, and how sure on average of a box.
const PIXEL_THRESHOLD: f32 = 0.3;
const BOX_THRESHOLD: f32 = 0.6;
/// How far each box is grown, as the detector was trained to expect.
const UNCLIP_RATIO: f32 = 1.5;
/// A box narrower than this many of the detector's pixels is a speck rather than text.
const SMALLEST_BOX: f32 = 3.0;
/// The reader's line height, the narrowest batch it reads, and the widest line it takes.
const LINE_HEIGHT: u32 = 48;
const NARROWEST_BATCH: u32 = 320;
const WIDEST_LINE: u32 = 3200;
/// How many lines the reader reads at once.
const BATCH: usize = 8;

/// The detector's normalisation, channel by channel in blue, green, red order.
const MEAN: [f32; 3] = [0.485, 0.456, 0.406];
const DEVIATION: [f32; 3] = [0.229, 0.224, 0.225];

pub struct Paddle {
    detector: Model,
    reader: Model,
    /// The reader's characters: CTC's blank, then the alphabet, then a space.
    alphabet: Vec<String>,
}

fn failed(error: impl std::fmt::Display) -> Failure {
    Failure::with(codes::UNREADABLE, error)
}

impl Paddle {
    /// Loads the models from the folder of native files.
    pub fn load(folder: &Path) -> Result<Self, Failure> {
        let missing = |name: &str, error: &dyn std::fmt::Display| {
            Failure::with(
                codes::READER_MISSING,
                format!("{}: {error}", folder.join(name).display()),
            )
        };
        // The library could open the file itself, but it asks Windows for the file's whole path
        // first, and not every Windows tells that to a program that is locked in.
        let model = |name: &str| {
            let file = std::fs::read(folder.join(name)).map_err(|error| missing(name, &error))?;
            Model::load(file).map_err(|error| missing(name, &error))
        };
        let detector = model(DETECTOR)?;
        let reader = model(READER)?;
        let settings = std::fs::read_to_string(folder.join(ALPHABET))
            .map_err(|error| missing(ALPHABET, &error))?;
        let listed = alphabet_of(&settings);
        if listed.is_empty() {
            return Err(missing(ALPHABET, &"it lists no characters"));
        }
        let mut alphabet = Vec::with_capacity(listed.len() + 2);
        alphabet.push(String::new());
        alphabet.extend(listed);
        alphabet.push(" ".to_owned());
        Ok(Self {
            detector,
            reader,
            alphabet,
        })
    }

    /// The boxes of text in a picture, each as four corners in the picture's pixels: top left,
    /// top right, bottom right and bottom left, as the text runs.
    fn find_lines(&self, picture: &RgbImage) -> Result<Vec<[(f32, f32); 4]>, Failure> {
        let (width, height) = picture.dimensions();
        if width == 0 || height == 0 {
            return Ok(Vec::new());
        }
        let long = width.max(height) as f32;
        let scale = long.clamp(SMALLEST_LONG_SIDE, LARGEST_LONG_SIDE) / long;
        let side =
            |pixels: u32| ((pixels as f32 * scale / STRIDE).round().max(1.0) * STRIDE) as u32;
        let (w, h) = (side(width), side(height));
        let scaled = imageops::resize(picture, w, h, FilterType::Triangle);

        let plane = w as usize * h as usize;
        let mut data = vec![0.0_f32; 3 * plane];
        for (index, pixel) in scaled.pixels().enumerate() {
            let [red, green, blue] = pixel.0;
            for (channel, value) in [blue, green, red].into_iter().enumerate() {
                data[channel * plane + index] =
                    (f32::from(value) / 255.0 - MEAN[channel]) / DEVIATION[channel];
            }
        }
        let input = NdTensor::from_data([1, 3, h as usize, w as usize], data);
        let output = self.detector.run_one(input.into(), None).map_err(failed)?;
        let map: NdTensor<f32, 4> = output.try_into().map_err(failed)?;
        if map.shape() != [1, 1, h as usize, w as usize] {
            return Err(failed(format!(
                "the detector answered {:?} for a {w} by {h} picture",
                map.shape()
            )));
        }
        let map = map.to_vec();

        // Each patch of likely pixels is a candidate line.
        let mask = GrayImage::from_fn(w, h, |x, y| {
            Luma([u8::from(map[(y * w + x) as usize] > PIXEL_THRESHOLD) * 255])
        });
        let labels = connected_components(&mask, Connectivity::Eight, Luma([0_u8]));
        let mut patches: Vec<(Vec<Point<i32>>, f32)> = Vec::new();
        for (x, y, label) in labels.enumerate_pixels() {
            let label = label.0[0] as usize;
            if label == 0 {
                continue;
            }
            if patches.len() < label {
                patches.resize_with(label, || (Vec::new(), 0.0));
            }
            let (points, sum) = &mut patches[label - 1];
            points.push(Point::new(x as i32, y as i32));
            *sum += map[(y * w + x) as usize];
        }

        let (across, down) = (width as f32 / w as f32, height as f32 / h as f32);
        let mut boxes = Vec::new();
        for (points, sum) in patches {
            if points.len() < 4 || sum / (points.len() as f32) < BOX_THRESHOLD {
                continue;
            }
            if let Some(grown) = unclip(min_area_rect(&points)) {
                boxes.push(in_reading_order(grown.map(|(x, y)| (x * across, y * down))));
            }
        }
        Ok(boxes)
    }

    /// Reads each box, a batch of lines of similar shape at a time.
    fn read_lines(
        &self,
        picture: &RgbImage,
        boxes: Vec<[(f32, f32); 4]>,
    ) -> Result<Vec<Vec<Placed>>, Failure> {
        let mut lines: Vec<Straightened> = boxes
            .into_iter()
            .filter_map(|corners| straighten(picture, corners))
            .collect();
        lines.sort_by_key(|line| line.image.width());

        let mut runs = Vec::with_capacity(lines.len());
        for batch in lines.chunks(BATCH) {
            let widest = batch
                .iter()
                .map(|line| line.image.width())
                .max()
                .unwrap_or(0)
                .max(NARROWEST_BATCH);
            let plane = (LINE_HEIGHT * widest) as usize;
            let mut data = vec![0.0_f32; batch.len() * 3 * plane];
            for (number, line) in batch.iter().enumerate() {
                for (x, y, pixel) in line.image.enumerate_pixels() {
                    let [red, green, blue] = pixel.0;
                    let at = (y * widest + x) as usize;
                    for (channel, value) in [blue, green, red].into_iter().enumerate() {
                        data[(number * 3 + channel) * plane + at] = f32::from(value) / 127.5 - 1.0;
                    }
                }
            }
            let input = NdTensor::from_data(
                [batch.len(), 3, LINE_HEIGHT as usize, widest as usize],
                data,
            );
            let output = self.reader.run_one(input.into(), None).map_err(failed)?;
            let read: NdTensor<f32, 3> = output.try_into().map_err(failed)?;
            let [count, steps, classes] = read.shape();
            if count != batch.len() || classes != self.alphabet.len() || steps == 0 {
                return Err(Failure::with(
                    codes::READER_MISSING,
                    format!(
                        "the reader answered {:?} for {} lines and an alphabet of {}",
                        read.shape(),
                        batch.len(),
                        self.alphabet.len()
                    ),
                ));
            }
            let probabilities = read.to_vec();
            for (number, line) in batch.iter().enumerate() {
                let rows = &probabilities[number * steps * classes..(number + 1) * steps * classes];
                let characters = decode(rows, steps, classes);
                runs.push(line.words(&characters, &self.alphabet, steps, widest));
            }
        }
        Ok(runs)
    }
}

impl Recogniser for Paddle {
    fn name(&self) -> String {
        "PaddleOCR PP-OCRv5 mobile, Latin".to_owned()
    }

    fn recognise(&self, picture: &RgbImage) -> Result<Vec<Vec<Placed>>, Failure> {
        let boxes = self.find_lines(picture)?;
        self.read_lines(picture, boxes)
    }
}

/// The characters listed under `character_dict:` in a reader's YAML settings, one to an item.
pub(crate) fn alphabet_of(settings: &str) -> Vec<String> {
    let mut alphabet = Vec::new();
    let items = settings
        .lines()
        .skip_while(|line| line.trim() != "character_dict:")
        .skip(1);
    for line in items {
        let Some(item) = line.trim_start().strip_prefix("- ") else {
            break;
        };
        let item = item.trim_end();
        let character = if let Some(quoted) = item
            .strip_prefix('\'')
            .and_then(|item| item.strip_suffix('\''))
        {
            quoted.replace("''", "'")
        } else if item.starts_with('"') {
            match serde_json::from_str::<String>(item) {
                Ok(character) => character,
                Err(_) => continue,
            }
        } else {
            item.to_owned()
        };
        if !character.is_empty() {
            alphabet.push(character);
        }
    }
    alphabet
}

fn distance(a: (f32, f32), b: (f32, f32)) -> f32 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

/// A box grown on every side by its area times the ratio over its perimeter, as PaddleOCR's
/// detector expects, or none if it is too small to be text.
fn unclip(corners: [Point<i32>; 4]) -> Option<[(f32, f32); 4]> {
    let corners = corners.map(|point| (point.x as f32, point.y as f32));
    let along = distance(corners[0], corners[1]);
    let across = distance(corners[1], corners[2]);
    if along.min(across) < SMALLEST_BOX {
        return None;
    }
    let grow = along * across * UNCLIP_RATIO / (2.0 * (along + across));
    let centre = (
        (corners[0].0 + corners[2].0) / 2.0,
        (corners[0].1 + corners[2].1) / 2.0,
    );
    let first = (
        (corners[1].0 - corners[0].0) / along,
        (corners[1].1 - corners[0].1) / along,
    );
    let second = (
        (corners[2].0 - corners[1].0) / across,
        (corners[2].1 - corners[1].1) / across,
    );
    let (half_along, half_across) = (along / 2.0 + grow, across / 2.0 + grow);
    if 2.0 * half_along.min(half_across) < SMALLEST_BOX + 2.0 {
        return None;
    }
    Some(
        [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)].map(|(i, j): (f32, f32)| {
            (
                centre.0 + first.0 * half_along * i + second.0 * half_across * j,
                centre.1 + first.1 * half_along * i + second.1 * half_across * j,
            )
        }),
    )
}

/// Corners in reading order: top left, top right, bottom right, bottom left.
fn in_reading_order(mut corners: [(f32, f32); 4]) -> [(f32, f32); 4] {
    corners.sort_by(|a, b| a.0.total_cmp(&b.0));
    let upper = |a: (f32, f32), b: (f32, f32)| if a.1 <= b.1 { (a, b) } else { (b, a) };
    let (top_left, bottom_left) = upper(corners[0], corners[1]);
    let (top_right, bottom_right) = upper(corners[2], corners[3]);
    [top_left, top_right, bottom_right, bottom_left]
}

/// A box of text cut from the picture, turned upright and scaled for the reader.
struct Straightened {
    corners: [(f32, f32); 4],
    /// Whether the box ran down the page, and was turned to read across.
    turned: bool,
    image: RgbImage,
}

fn straighten(picture: &RgbImage, corners: [(f32, f32); 4]) -> Option<Straightened> {
    let along = distance(corners[0], corners[1]).max(distance(corners[3], corners[2]));
    let across = distance(corners[0], corners[3]).max(distance(corners[1], corners[2]));
    let (w, h) = (along.round() as u32, across.round() as u32);
    if w < 2 || h < 2 {
        return None;
    }
    let mut cut = RgbImage::new(w, h);
    for (u, v, pixel) in cut.enumerate_pixels_mut() {
        let (along, across) = ((u as f32 + 0.5) / w as f32, (v as f32 + 0.5) / h as f32);
        *pixel = sample(picture, point_in(&corners, along, across));
    }
    let turned = h as f32 >= 1.5 * w as f32;
    let cut = if turned {
        imageops::rotate270(&cut)
    } else {
        cut
    };
    let width = ((LINE_HEIGHT as f32 * cut.width() as f32 / cut.height() as f32).ceil() as u32)
        .clamp(1, WIDEST_LINE);
    Some(Straightened {
        corners,
        turned,
        image: imageops::resize(&cut, width, LINE_HEIGHT, FilterType::Triangle),
    })
}

/// The point a share of the way along a box and a share of the way across it.
fn point_in(corners: &[(f32, f32); 4], along: f32, across: f32) -> (f32, f32) {
    (
        corners[0].0
            + (corners[1].0 - corners[0].0) * along
            + (corners[3].0 - corners[0].0) * across,
        corners[0].1
            + (corners[1].1 - corners[0].1) * along
            + (corners[3].1 - corners[0].1) * across,
    )
}

/// The colour at a point of the picture, blended from the four pixels around it. Beyond the
/// picture's edge, the edge's own colour carries on.
fn sample(picture: &RgbImage, (x, y): (f32, f32)) -> Rgb<u8> {
    let (right, bottom) = (picture.width() as i64 - 1, picture.height() as i64 - 1);
    let (x, y) = (x - 0.5, y - 0.5);
    let (left, top) = (x.floor(), y.floor());
    let (dx, dy) = (x - left, y - top);
    let at = |px: i64, py: i64| {
        picture
            .get_pixel(px.clamp(0, right) as u32, py.clamp(0, bottom) as u32)
            .0
    };
    let (left, top) = (left as i64, top as i64);
    let corners = [
        (at(left, top), (1.0 - dx) * (1.0 - dy)),
        (at(left + 1, top), dx * (1.0 - dy)),
        (at(left, top + 1), (1.0 - dx) * dy),
        (at(left + 1, top + 1), dx * dy),
    ];
    let mut blended = [0.0_f32; 3];
    for (colour, weight) in corners {
        for channel in 0..3 {
            blended[channel] += f32::from(colour[channel]) * weight;
        }
    }
    Rgb(blended.map(|value| value.round().clamp(0.0, 255.0) as u8))
}

/// CTC's greedy decoding: the likeliest class at each step, repeats merged and blanks left
/// out, each character kept with its step and how likely it was.
fn decode(probabilities: &[f32], steps: usize, classes: usize) -> Vec<(usize, usize, f32)> {
    let mut characters = Vec::new();
    let mut previous = 0;
    for step in 0..steps {
        let row = &probabilities[step * classes..(step + 1) * classes];
        let (class, probability) =
            row.iter()
                .copied()
                .enumerate()
                .fold((0, f32::MIN), |best, (class, probability)| {
                    if probability > best.1 {
                        (class, probability)
                    } else {
                        best
                    }
                });
        if class != 0 && class != previous {
            characters.push((class, step, probability));
        }
        previous = class;
    }
    characters
}

impl Straightened {
    /// The words read from this line, each with its box in the picture. Each step of the
    /// reader covers an equal slice of the batch's width, and the line fills the first part of
    /// it, so a character's step says where along the line it is.
    fn words(
        &self,
        characters: &[(usize, usize, f32)],
        alphabet: &[String],
        steps: usize,
        batch_width: u32,
    ) -> Vec<Placed> {
        let step = batch_width as f32 / steps as f32;
        let share = |at: f32| (at * step / self.image.width() as f32).clamp(0.0, 1.0);
        let mut words = Vec::new();
        // The word so far: its text, its first and last steps, and its probabilities' sum.
        let mut current: Option<(String, usize, usize, f32, usize)> = None;
        for &(class, at, probability) in characters {
            let character = &alphabet[class];
            if character.trim().is_empty() {
                words.extend(current.take());
                continue;
            }
            match current.as_mut() {
                Some(word) => {
                    word.0.push_str(character);
                    word.2 = at;
                    word.3 += probability;
                    word.4 += 1;
                }
                None => current = Some((character.clone(), at, at, probability, 1)),
            }
        }
        words.extend(current);

        words
            .into_iter()
            .map(|(text, first, last, sum, count)| {
                // A character is read about its middle, so a word reaches a step either side.
                let (start, end) = if self.turned {
                    (0.0, 1.0)
                } else {
                    (share(first as f32 - 1.0), share(last as f32 + 2.0))
                };
                let corners = [
                    point_in(&self.corners, start, 0.0),
                    point_in(&self.corners, end, 0.0),
                    point_in(&self.corners, end, 1.0),
                    point_in(&self.corners, start, 1.0),
                ];
                Placed {
                    text,
                    left: corners.iter().map(|point| point.0).fold(f32::MAX, f32::min),
                    top: corners.iter().map(|point| point.1).fold(f32::MAX, f32::min),
                    right: corners.iter().map(|point| point.0).fold(f32::MIN, f32::max),
                    bottom: corners.iter().map(|point| point.1).fold(f32::MIN, f32::max),
                    confidence: Some(sum / count as f32),
                }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_alphabet_is_read_from_the_settings_quoted_or_not() {
        let settings = "PostProcess:\n  name: CTCLabelDecode\n  character_dict:\n  - '0'\n  - A\n  - ''''\n  - '#'\n  - \"\\u00e9\"\n  - ' '\n  - ß\nOther: 1\n";
        assert_eq!(alphabet_of(settings), ["0", "A", "'", "#", "é", " ", "ß"]);
    }

    #[test]
    fn decoding_merges_repeats_and_leaves_out_blanks() {
        // Three classes: blank, "a", "b". Steps: a, a, blank, a, b, b.
        let rows = [
            [0.1, 0.8, 0.1],
            [0.1, 0.7, 0.2],
            [0.9, 0.05, 0.05],
            [0.2, 0.6, 0.2],
            [0.1, 0.1, 0.8],
            [0.1, 0.2, 0.7],
        ];
        let flat: Vec<f32> = rows.iter().flatten().copied().collect();
        let read = decode(&flat, 6, 3);
        let classes: Vec<usize> = read.iter().map(|(class, _, _)| *class).collect();
        assert_eq!(classes, [1, 1, 2]);
        assert_eq!(read[1].1, 3);
    }

    #[test]
    fn a_box_is_grown_on_every_side_and_put_in_reading_order() {
        let grown = unclip([
            Point::new(10, 10),
            Point::new(110, 10),
            Point::new(110, 30),
            Point::new(10, 30),
        ])
        .unwrap();
        let [top_left, top_right, bottom_right, bottom_left] = in_reading_order(grown);
        // Grown by 100 × 20 × 1.5 / 240 = 12.5 on each side.
        assert_eq!(top_left, (-2.5, -2.5));
        assert_eq!(top_right, (122.5, -2.5));
        assert_eq!(bottom_right, (122.5, 42.5));
        assert_eq!(bottom_left, (-2.5, 42.5));
        assert!(unclip([Point::new(0, 0); 4]).is_none());
    }
}
