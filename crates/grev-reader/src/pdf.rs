//! PDFs, read through PDFium: the text each page carries with where each word is drawn, the
//! files a PDF keeps inside it (which is where Factur-X and ZUGFeRD invoices keep their XML),
//! and each page drawn as a picture.

use std::path::PathBuf;
use std::sync::OnceLock;

use grev_docs::layout::{self, Glyph};
use grev_docs::reading::{Line, codes};
use image::DynamicImage;
use pdfium_render::prelude::*;

use crate::Failure;

/// The width, in pixels, of the imaginary drawing that text positions are measured on: wide
/// enough that rounding to whole pixels moves nothing that matters.
const MEASURE_WIDTH: i32 = 10_000;

/// The largest file a PDF may carry inside it and still be looked at. E-invoices are a few
/// hundred kilobytes at most.
const LARGEST_ATTACHMENT: usize = 8 * 1024 * 1024;

static PDFIUM: OnceLock<Result<Pdfium, String>> = OnceLock::new();

/// PDFium's file, in the folder of native files.
pub(crate) fn library() -> PathBuf {
    Pdfium::pdfium_platform_library_name().into()
}

/// PDFium, loaded the first time it is needed from the first of `folders` that holds it.
pub fn pdfium(folders: &[PathBuf]) -> Result<&'static Pdfium, Failure> {
    let loaded = PDFIUM.get_or_init(|| {
        let mut looked = Vec::new();
        for folder in folders {
            let path = folder.join(library());
            if path.is_file() {
                return Pdfium::bind_to_library(&path)
                    .map(Pdfium::new)
                    .map_err(|error| format!("{}: {error}", path.display()));
            }
            looked.push(folder.display().to_string());
        }
        Err(format!("PDFium is in none of: {}", looked.join(", ")))
    });
    loaded
        .as_ref()
        .map_err(|detail| Failure::with(codes::READER_MISSING, detail))
}

/// Opens a PDF from its bytes.
pub fn open<'a>(pdfium: &'a Pdfium, bytes: &'a [u8]) -> Result<PdfDocument<'a>, Failure> {
    pdfium
        .load_pdf_from_byte_slice(bytes, None)
        .map_err(|error| match error {
            PdfiumError::PdfiumLibraryInternalError(PdfiumInternalError::PasswordError) => {
                Failure::new(codes::ENCRYPTED)
            }
            error => Failure::with(codes::UNREADABLE, error),
        })
}

/// A page's size in points as it is shown, and the text it carries as lines.
pub fn page_text(page: &PdfPage<'_>) -> Result<(f32, f32, Vec<Line>), Failure> {
    let unreadable = |error: PdfiumError| Failure::with(codes::UNREADABLE, error);
    let (width, height) = (page.width().value, page.height().value);
    if !(width > 0.0 && height > 0.0) {
        return Err(Failure::with(codes::UNREADABLE, "a page has no size"));
    }

    // How the page is drawn, turned and cropped as it is shown, is a fixed mapping from the
    // page's own space, so three points settle it for every character.
    let config = PdfRenderConfig::new().set_target_width(MEASURE_WIDTH);
    let place = |x: f32, y: f32| {
        page.points_to_pixels(PdfPoints::new(x), PdfPoints::new(y), &config)
            .map(|(x, y)| (x as f32, y as f32))
    };
    let (ox, oy) = place(0.0, 0.0).map_err(unreadable)?;
    let (ax, ay) = place(1000.0, 0.0).map_err(unreadable)?;
    let (bx, by) = place(0.0, 1000.0).map_err(unreadable)?;
    let map = |x: f32, y: f32| {
        (
            ox + (ax - ox) * x / 1000.0 + (bx - ox) * y / 1000.0,
            oy + (ay - oy) * x / 1000.0 + (by - oy) * y / 1000.0,
        )
    };

    let text = page.text().map_err(unreadable)?;
    let mut glyphs = Vec::new();
    for character in text.chars().iter() {
        let Some(ch) = character.unicode_char() else {
            continue;
        };
        let glyph = match character.loose_bounds() {
            Ok(bounds) => {
                let (x1, y1) = map(bounds.left().value, bounds.bottom().value);
                let (x2, y2) = map(bounds.right().value, bounds.top().value);
                Glyph {
                    ch,
                    left: x1.min(x2),
                    top: y1.min(y2),
                    right: x1.max(x2),
                    bottom: y1.max(y2),
                }
            }
            Err(_) => Glyph {
                ch,
                left: 0.0,
                top: 0.0,
                right: 0.0,
                bottom: 0.0,
            },
        };
        glyphs.push(glyph);
    }
    let measure_height = (MEASURE_WIDTH as f32 * height / width).round();
    let lines = layout::lines_from_words(
        layout::words_from_glyphs(&glyphs),
        MEASURE_WIDTH as f32,
        measure_height,
    );
    Ok((width, height, lines))
}

/// The page drawn `width` pixels wide and at most `tallest` pixels high, on white.
pub fn render(page: &PdfPage<'_>, width: i32, tallest: i32) -> Result<DynamicImage, Failure> {
    let config = PdfRenderConfig::new()
        .set_target_width(width)
        .set_maximum_height(tallest)
        .render_form_data(true);
    page.render_with_config(&config)
        .and_then(|bitmap| bitmap.as_image())
        .map_err(|error| Failure::with(codes::UNREADABLE, error))
}

/// The files the PDF carries inside it, by name, leaving out any too large to be an invoice.
pub fn attachments(document: &PdfDocument<'_>) -> Vec<(String, Vec<u8>)> {
    document
        .attachments()
        .iter()
        .filter_map(|attachment| {
            let bytes = attachment.save_to_bytes().ok()?;
            (bytes.len() <= LARGEST_ATTACHMENT).then(|| (attachment.name(), bytes))
        })
        .collect()
}
