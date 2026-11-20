//! Text recognition: the words in a picture, with where each one is.
//!
//! Documents are read by PaddleOCR's PP-OCRv5 mobile models, run by rten, on every system. A
//! measured trial (the `ocr-trial` example, results in the README) chose it over Windows' own
//! engine, which is kept behind the `windows-ocr` feature so that the trial can be run again.

use books_docs::layout::Placed;
use image::RgbImage;

use crate::Failure;

pub mod paddle;
#[cfg(all(windows, feature = "windows-ocr"))]
pub mod windows;

/// A text recognition engine.
pub trait Recogniser {
    /// The engine's name, kept with each reading it makes.
    fn name(&self) -> String;

    /// The words in a picture, run by run as the engine read them, with boxes in the picture's
    /// own pixels.
    fn recognise(&self, picture: &RgbImage) -> Result<Vec<Vec<Placed>>, Failure>;
}
