//! Reading one file, in the helper: what kind of file it is decides how.
//!
//! - A PDF gives the text it carries, page by page; a page with none, a scan, is drawn at 300 dpi
//!   and read by text recognition. An e-invoice's XML inside it is read too.
//! - A picture is turned the way its camera says, and read by text recognition; a TIFF a page at
//!   a time.
//! - An e-invoice's XML is read exactly, and has no pages.
//!
//! Each page is drawn for the viewer, and the first page made into a thumbnail. A page drawn
//! from a PDF is kept as a PNG with nothing it does not need: most documents are black on
//! white, and their pages are kept as grey, in a third of the room.

use std::io::Cursor;
use std::path::PathBuf;

use books_docs::invoice::Invoice;
use books_docs::layout;
use books_docs::read_invoice;
use books_docs::reading::{PageText, Picture, PictureFormat, Reading, TextSource, codes};
use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use image::metadata::Orientation;
use image::{DynamicImage, GrayImage, ImageDecoder, ImageFormat, ImageReader, Limits, RgbImage};

use crate::ocr::Recogniser;
use crate::ocr::paddle::{self, Paddle};
use crate::{Failure, pdf};

/// The widest each PDF page is drawn for the viewer, and the tallest.
const VIEW_WIDTH: i32 = 1400;
const VIEW_TALLEST: i32 = 4000;
/// The longest side a picture is shown at.
const VIEW_LONGEST: u32 = 1600;
/// The longest side of a thumbnail.
const THUMBNAIL_LONGEST: u32 = 240;
/// A page without text is drawn at a scanner's resolution for text recognition, but never wider
/// than this.
const SCAN_DPI: f32 = 300.0;
const SCAN_WIDEST: f32 = 3600.0;
/// How many pages of a long document are read.
pub const MOST_PAGES: usize = 50;
/// The largest picture decoded, on each side, and the most memory decoding one may take.
const LARGEST_SIDE: u32 = 20_000;
const MOST_DECODING_MEMORY: u64 = 512 * 1024 * 1024;
/// A PDF page with fewer letters and digits than this is taken for a scan.
const FEWEST_CHARACTERS: usize = 8;

fn unreadable(error: impl std::fmt::Display) -> Failure {
    Failure::with(codes::UNREADABLE, error)
}

/// What reading has made so far.
#[derive(Default)]
struct Made {
    pages: Vec<PageText>,
    pictures: Vec<Picture>,
    bytes: Vec<Vec<u8>>,
    engine: Option<String>,
}

impl Made {
    fn keep(&mut self, page: Option<u32>, picture: &DynamicImage, format: PictureFormat) {
        let mut bytes = Vec::new();
        match format {
            PictureFormat::Png => lossless(picture)
                .write_to(&mut Cursor::new(&mut bytes), ImageFormat::Png)
                .expect("a picture in memory can always be encoded"),
            PictureFormat::Jpeg => JpegEncoder::new_with_quality(&mut bytes, 85)
                .encode_image(&DynamicImage::ImageRgb8(picture.to_rgb8()))
                .expect("a picture in memory can always be encoded"),
        }
        self.pictures.push(Picture {
            page,
            format,
            width: picture.width(),
            height: picture.height(),
        });
        self.bytes.push(bytes);
    }

    fn thumbnail(&mut self, picture: &DynamicImage) {
        let small = picture.resize(THUMBNAIL_LONGEST, THUMBNAIL_LONGEST, FilterType::Triangle);
        self.keep(None, &small, PictureFormat::Jpeg);
    }

    fn finish(self, page_count: usize, invoice: Option<Invoice>) -> (Reading, Vec<Vec<u8>>) {
        (
            Reading {
                pages: self.pages,
                page_count: page_count as u32,
                engine: self.engine,
                invoice,
                pictures: self.pictures,
            },
            self.bytes,
        )
    }
}

/// A picture as small as it can be kept without losing anything: without its alpha where every
/// pixel is opaque, as a page drawn on white always is, and as grey where every pixel is.
fn lossless(picture: &DynamicImage) -> DynamicImage {
    let rgba = picture.to_rgba8();
    if rgba.pixels().any(|pixel| pixel[3] != u8::MAX) {
        return DynamicImage::ImageRgba8(rgba);
    }
    if rgba
        .pixels()
        .all(|pixel| pixel[0] == pixel[1] && pixel[1] == pixel[2])
    {
        DynamicImage::ImageLuma8(picture.to_luma8())
    } else {
        DynamicImage::ImageRgb8(picture.to_rgb8())
    }
}

/// Reads files, loading text recognition the first time a file needs it.
pub struct Reader {
    folders: Vec<PathBuf>,
    recogniser: Option<Paddle>,
}

impl Reader {
    /// A reader that looks for PDFium and the models in `folders`.
    pub fn new(folders: Vec<PathBuf>) -> Self {
        Self {
            folders,
            recogniser: None,
        }
    }

    fn recogniser(&mut self) -> Result<&Paddle, Failure> {
        if self.recogniser.is_none() {
            let folder = self
                .folders
                .iter()
                .find(|folder| folder.join(paddle::DETECTOR).is_file())
                .ok_or_else(|| {
                    Failure::with(
                        codes::READER_MISSING,
                        "PaddleOCR's models are not beside the program",
                    )
                })?;
            self.recogniser = Some(Paddle::load(folder)?);
        }
        Ok(self.recogniser.as_ref().expect("loaded just now"))
    }

    /// Reads one file of the given type. `progress` hears of each page as it is read, with
    /// how many pages there are.
    pub fn read(
        &mut self,
        media_type: &str,
        bytes: &[u8],
        progress: &mut dyn FnMut(u32, u32),
    ) -> Result<(Reading, Vec<Vec<u8>>), Failure> {
        match media_type {
            "application/pdf" => self.pdf(bytes, progress),
            "image/tiff" => {
                let pages = tiff_pages(bytes).or_else(|_| decode(bytes).map(|page| vec![page]))?;
                self.pictures(pages, progress)
            }
            "image/heic" => self.pictures(vec![heic(bytes)?], progress),
            media if media.starts_with("image/") => self.pictures(vec![decode(bytes)?], progress),
            "application/xml" | "text/xml" => {
                let invoice =
                    read_invoice(bytes).ok_or_else(|| Failure::new(codes::NOTHING_TO_READ))?;
                Ok(Made::default().finish(0, Some(invoice)))
            }
            _ => Err(Failure::new(codes::NOTHING_TO_READ)),
        }
    }

    fn pdf(
        &mut self,
        bytes: &[u8],
        progress: &mut dyn FnMut(u32, u32),
    ) -> Result<(Reading, Vec<Vec<u8>>), Failure> {
        let pdfium = pdf::pdfium(&self.folders)?;
        let document = pdf::open(pdfium, bytes)?;
        let count = usize::try_from(document.pages().len()).unwrap_or(0);
        let invoice = pdf::attachments(&document)
            .iter()
            .filter(|(name, _)| name.to_ascii_lowercase().ends_with(".xml"))
            .find_map(|(_, xml)| read_invoice(xml));
        let reading_count = count.min(MOST_PAGES) as u32;

        let mut made = Made::default();
        for (index, page) in document.pages().iter().enumerate().take(MOST_PAGES) {
            let (width, height, lines) = pdf::page_text(&page)?;
            let characters: usize = lines
                .iter()
                .map(|line| line.text.chars().filter(|ch| ch.is_alphanumeric()).count())
                .sum();
            let (source, lines) = if characters >= FEWEST_CHARACTERS {
                (TextSource::Embedded, lines)
            } else {
                let across = (width / 72.0 * SCAN_DPI).min(SCAN_WIDEST);
                let down = across * height / width;
                let scan = pdf::render(&page, across as i32, down.ceil() as i32 + 1)?.to_rgb8();
                let recogniser = self.recogniser()?;
                let name = recogniser.name();
                let runs = recogniser.recognise(&scan)?;
                made.engine = Some(name);
                let found =
                    layout::lines_from_runs(runs, scan.width() as f32, scan.height() as f32);
                let source = if found.is_empty() {
                    TextSource::None
                } else {
                    TextSource::Recognised
                };
                (source, found)
            };
            made.pages.push(PageText {
                width,
                height,
                source,
                lines,
            });
            let view = pdf::render(&page, VIEW_WIDTH, VIEW_TALLEST)?;
            if index == 0 {
                made.thumbnail(&view);
            }
            made.keep(Some(index as u32), &view, PictureFormat::Png);
            progress(index as u32 + 1, reading_count);
        }
        Ok(made.finish(count, invoice))
    }

    fn pictures(
        &mut self,
        pages: Vec<DynamicImage>,
        progress: &mut dyn FnMut(u32, u32),
    ) -> Result<(Reading, Vec<Vec<u8>>), Failure> {
        let count = pages.len();
        let reading_count = count.min(MOST_PAGES) as u32;
        let recogniser = self.recogniser()?;
        let mut made = Made {
            engine: Some(recogniser.name()),
            ..Made::default()
        };
        for (index, page) in pages.into_iter().enumerate().take(MOST_PAGES) {
            let colour = page.to_rgb8();
            let runs = recogniser.recognise(&colour)?;
            let (width, height) = (colour.width() as f32, colour.height() as f32);
            let lines = layout::lines_from_runs(runs, width, height);
            made.pages.push(PageText {
                width,
                height,
                source: if lines.is_empty() {
                    TextSource::None
                } else {
                    TextSource::Recognised
                },
                lines,
            });
            let view = if page.width().max(page.height()) > VIEW_LONGEST {
                page.resize(VIEW_LONGEST, VIEW_LONGEST, FilterType::Triangle)
            } else {
                page
            };
            if index == 0 {
                made.thumbnail(&view);
            }
            made.keep(Some(index as u32), &view, PictureFormat::Jpeg);
            progress(index as u32 + 1, reading_count);
        }
        Ok(made.finish(count, None))
    }
}

/// A picture decoded, within limits that stop a file claiming a vast size from taking all the
/// memory there is, and turned the way its camera says.
fn decode(bytes: &[u8]) -> Result<DynamicImage, Failure> {
    let mut reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(unreadable)?;
    let mut limits = Limits::default();
    limits.max_image_width = Some(LARGEST_SIDE);
    limits.max_image_height = Some(LARGEST_SIDE);
    limits.max_alloc = Some(MOST_DECODING_MEMORY);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().map_err(unreadable)?;
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    let mut picture = DynamicImage::from_decoder(decoder).map_err(unreadable)?;
    picture.apply_orientation(orientation);
    Ok(picture)
}

/// Every page of a TIFF, for the kinds of page scanners and fax machines make: black and white,
/// grey, or colour. Any other kind is left to [`decode`], which reads the first page.
fn tiff_pages(bytes: &[u8]) -> Result<Vec<DynamicImage>, Failure> {
    use tiff::ColorType;
    use tiff::decoder::{Decoder, DecodingResult};

    let mut limits = tiff::decoder::Limits::default();
    limits.decoding_buffer_size = MOST_DECODING_MEMORY as usize;
    let mut decoder = Decoder::new(Cursor::new(bytes))
        .map_err(unreadable)?
        .with_limits(limits);
    let mut pages = Vec::new();
    loop {
        let (width, height) = decoder.dimensions().map_err(unreadable)?;
        if width > LARGEST_SIDE || height > LARGEST_SIDE {
            return Err(unreadable("a page larger than any scan"));
        }
        let colour = decoder.colortype().map_err(unreadable)?;
        let data = decoder.read_image().map_err(unreadable)?;
        let page = match (colour, data) {
            (ColorType::Gray(8), DecodingResult::U8(data)) => {
                GrayImage::from_raw(width, height, data).map(DynamicImage::ImageLuma8)
            }
            (ColorType::Gray(16), DecodingResult::U16(data)) => GrayImage::from_raw(
                width,
                height,
                data.iter().map(|value| (value >> 8) as u8).collect(),
            )
            .map(DynamicImage::ImageLuma8),
            (ColorType::Gray(1), DecodingResult::U8(data)) => {
                // Eight pixels to a byte, each row starting on a new byte; set bits are white.
                let row_bytes = width.div_ceil(8) as usize;
                Some(DynamicImage::ImageLuma8(GrayImage::from_fn(
                    width,
                    height,
                    |x, y| {
                        let byte = data
                            .get(y as usize * row_bytes + x as usize / 8)
                            .copied()
                            .unwrap_or(0);
                        image::Luma([if byte & (0x80 >> (x % 8)) == 0 {
                            0
                        } else {
                            255
                        }])
                    },
                )))
            }
            (ColorType::RGB(8), DecodingResult::U8(data)) => {
                RgbImage::from_raw(width, height, data).map(DynamicImage::ImageRgb8)
            }
            (ColorType::RGBA(8), DecodingResult::U8(data)) => {
                image::RgbaImage::from_raw(width, height, data).map(DynamicImage::ImageRgba8)
            }
            _ => None,
        };
        pages.push(page.ok_or_else(|| unreadable("a kind of TIFF page not read here"))?);
        if pages.len() >= MOST_PAGES || !decoder.more_images() {
            break;
        }
        decoder.next_image().map_err(unreadable)?;
    }
    Ok(pages)
}

/// A HEIC photo, decoded by Windows' own decoder when its HEIF extension is installed.
#[cfg(windows)]
fn heic(bytes: &[u8]) -> Result<DynamicImage, Failure> {
    use windows::Graphics::Imaging::{
        BitmapAlphaMode, BitmapDecoder, BitmapPixelFormat, BitmapTransform, ColorManagementMode,
        ExifOrientationMode,
    };
    use windows::Storage::Streams::{DataReader, DataWriter, InMemoryRandomAccessStream};

    let failed = |error: windows::core::Error| unreadable(error);
    let stream = InMemoryRandomAccessStream::new().map_err(failed)?;
    let writer = DataWriter::CreateDataWriter(&stream).map_err(failed)?;
    writer.WriteBytes(bytes).map_err(failed)?;
    writer
        .StoreAsync()
        .map_err(failed)?
        .join()
        .map_err(failed)?;
    writer.DetachStream().map_err(failed)?;
    stream.Seek(0).map_err(failed)?;

    // Without the HEIF extension Windows has no decoder for the file at all, which it says with
    // this code; anything else means the photo itself is damaged.
    const NO_DECODER: i32 = 0x8898_2F50_u32 as i32;
    let decoder = BitmapDecoder::CreateAsync(&stream)
        .and_then(|operation| operation.join())
        .map_err(|error| {
            if error.code().0 == NO_DECODER {
                Failure::with(codes::NEEDS_HEIF, error)
            } else {
                unreadable(error)
            }
        })?;
    let bitmap = decoder
        .GetSoftwareBitmapTransformedAsync(
            BitmapPixelFormat::Rgba8,
            BitmapAlphaMode::Ignore,
            &BitmapTransform::new().map_err(failed)?,
            ExifOrientationMode::RespectExifOrientation,
            ColorManagementMode::ColorManageToSRgb,
        )
        .map_err(failed)?
        .join()
        .map_err(failed)?;
    let (width, height) = (
        bitmap.PixelWidth().map_err(failed)?,
        bitmap.PixelHeight().map_err(failed)?,
    );
    let (width, height) = (
        u32::try_from(width).unwrap_or(0),
        u32::try_from(height).unwrap_or(0),
    );
    if width == 0 || height == 0 || width > LARGEST_SIDE || height > LARGEST_SIDE {
        return Err(unreadable(
            "a photo of no size, or larger than any camera's",
        ));
    }
    let buffer = windows::Storage::Streams::Buffer::Create(width * height * 4).map_err(failed)?;
    bitmap.CopyToBuffer(&buffer).map_err(failed)?;
    let reader = DataReader::FromBuffer(&buffer).map_err(failed)?;
    let mut pixels = vec![0_u8; (width * height * 4) as usize];
    reader.ReadBytes(&mut pixels).map_err(failed)?;
    image::RgbaImage::from_raw(width, height, pixels)
        .map(DynamicImage::ImageRgba8)
        .ok_or_else(|| unreadable("the photo's pixels did not fill it"))
}

#[cfg(not(windows))]
fn heic(_bytes: &[u8]) -> Result<DynamicImage, Failure> {
    Err(Failure::new(codes::NEEDS_HEIF))
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ColorType, Rgba, RgbaImage};

    /// A page as PDFium draws one: opaque, black text on white, perhaps a coloured mark.
    fn page(mark: Rgba<u8>) -> DynamicImage {
        let mut page = RgbaImage::from_pixel(40, 60, Rgba([255, 255, 255, 255]));
        for x in 5..35 {
            page.put_pixel(x, 10, Rgba([0, 0, 0, 255]));
            page.put_pixel(x, 11, Rgba([128, 128, 128, 255]));
        }
        page.put_pixel(20, 30, mark);
        DynamicImage::ImageRgba8(page)
    }

    fn kept(picture: &DynamicImage) -> (ColorType, RgbaImage) {
        let mut made = Made::default();
        made.keep(Some(0), picture, PictureFormat::Png);
        let back = image::load_from_memory(&made.bytes[0]).unwrap();
        (back.color(), back.to_rgba8())
    }

    #[test]
    fn a_page_is_kept_as_grey_or_without_its_alpha_and_loses_nothing() {
        let black_and_white = page(Rgba([0, 0, 0, 255]));
        let (colour, back) = kept(&black_and_white);
        assert_eq!(colour, ColorType::L8);
        assert_eq!(back, black_and_white.to_rgba8());

        let stamped = page(Rgba([200, 30, 30, 255]));
        let (colour, back) = kept(&stamped);
        assert_eq!(colour, ColorType::Rgb8);
        assert_eq!(back, stamped.to_rgba8());

        let see_through = page(Rgba([0, 0, 0, 0]));
        let (colour, back) = kept(&see_through);
        assert_eq!(colour, ColorType::Rgba8);
        assert_eq!(back, see_through.to_rgba8());
    }
}
