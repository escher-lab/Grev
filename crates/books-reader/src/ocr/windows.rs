//! Windows' own text recognition, part of Windows since Windows 10. It reads the languages whose
//! recognition packs are installed, with one engine for each language.

use books_docs::layout::Placed;
use books_docs::reading::codes;
use image::RgbImage;
use image::imageops::{self, FilterType};
use windows::Globalization::Language;
use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::OcrEngine;
use windows::Storage::Streams::DataWriter;
use windows::core::HSTRING;

use super::Recogniser;
use crate::Failure;

/// The shortest a picture's longer side is read at, in pixels.
const SMALLEST_LONG_SIDE: f32 = 1600.0;

pub struct WindowsOcr {
    engine: OcrEngine,
    language: String,
}

impl WindowsOcr {
    /// The engine for the first of `languages` (tags such as `de-DE` or `fr`) that Windows can
    /// read here, or failing all of them, for the languages of the person's own profile.
    pub fn new(languages: &[&str]) -> Result<Self, Failure> {
        for tag in languages {
            let Ok(language) = Language::CreateLanguage(&HSTRING::from(*tag)) else {
                continue;
            };
            if OcrEngine::IsLanguageSupported(&language).unwrap_or(false)
                && let Ok(engine) = OcrEngine::TryCreateFromLanguage(&language)
            {
                return Ok(Self {
                    engine,
                    language: (*tag).to_owned(),
                });
            }
        }
        let engine = OcrEngine::TryCreateFromUserProfileLanguages()
            .map_err(|error| Failure::with(codes::READER_MISSING, error))?;
        let language = engine
            .RecognizerLanguage()
            .and_then(|language| language.LanguageTag())
            .map(|tag| tag.to_string())
            .unwrap_or_default();
        Ok(Self { engine, language })
    }

    /// The languages Windows can read on this computer.
    pub fn languages() -> Vec<String> {
        OcrEngine::AvailableRecognizerLanguages()
            .map(|languages| {
                languages
                    .into_iter()
                    .filter_map(|language| language.LanguageTag().ok())
                    .map(|tag| tag.to_string())
                    .collect()
            })
            .unwrap_or_default()
    }
}

impl Recogniser for WindowsOcr {
    fn name(&self) -> String {
        format!("Windows OCR ({})", self.language)
    }

    fn recognise(&self, picture: &RgbImage) -> Result<Vec<Vec<Placed>>, Failure> {
        let failed = |error: windows::core::Error| Failure::with(codes::UNREADABLE, error);

        // Windows reads pictures up to a size on each side, so a larger one is read reduced. It
        // misses small text, so a small picture is read enlarged, as PaddleOCR's detector does.
        let largest = OcrEngine::MaxImageDimension().map_err(failed)? as f32;
        let (width, height) = picture.dimensions();
        let long = width.max(height) as f32;
        let scale = long.clamp(SMALLEST_LONG_SIDE, largest) / long;
        let resized;
        let picture = if (scale - 1.0).abs() > 0.01 {
            resized = imageops::resize(
                picture,
                ((width as f32 * scale) as u32).max(1),
                ((height as f32 * scale) as u32).max(1),
                FilterType::CatmullRom,
            );
            &resized
        } else {
            picture
        };

        let mut bytes =
            Vec::with_capacity(picture.width() as usize * picture.height() as usize * 4);
        for pixel in picture.pixels() {
            let [red, green, blue] = pixel.0;
            bytes.extend_from_slice(&[blue, green, red, 255]);
        }
        let writer = DataWriter::new().map_err(failed)?;
        writer.WriteBytes(&bytes).map_err(failed)?;
        let buffer = writer.DetachBuffer().map_err(failed)?;
        let bitmap = SoftwareBitmap::CreateCopyFromBuffer(
            &buffer,
            BitmapPixelFormat::Bgra8,
            picture.width() as i32,
            picture.height() as i32,
        )
        .map_err(failed)?;
        let result = self
            .engine
            .RecognizeAsync(&bitmap)
            .map_err(failed)?
            .join()
            .map_err(failed)?;

        let mut runs = Vec::new();
        for line in result.Lines().map_err(failed)? {
            let mut run = Vec::new();
            for word in line.Words().map_err(failed)? {
                let area = word.BoundingRect().map_err(failed)?;
                run.push(Placed {
                    text: word.Text().map_err(failed)?.to_string(),
                    left: area.X / scale,
                    top: area.Y / scale,
                    right: (area.X + area.Width) / scale,
                    bottom: (area.Y + area.Height) / scale,
                    confidence: None,
                });
            }
            runs.push(run);
        }
        Ok(runs)
    }
}
