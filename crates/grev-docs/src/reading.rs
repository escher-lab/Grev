//! What reading a document finds: the text of each page with where each word sits, the
//! pictures made of it, and an e-invoice's own data. The reading helper sends it, the cache
//! keeps it, and the engine answers from it.

use serde::{Deserialize, Serialize};

use crate::invoice::Invoice;

/// The version of how documents are read. A reading made by an earlier version is made
/// again, so that improvements reach the documents already in a book.
pub const READER_VERSION: u32 = 1;

/// Why a document could not be read. Each is a code the interface turns into words.
pub mod codes {
    /// PDFium, or the text recognition engine, is not installed beside the program.
    pub const READER_MISSING: &str = "document.reader_missing";
    /// The PDF needs a password to open.
    pub const ENCRYPTED: &str = "document.encrypted";
    /// The file is damaged, or is not what its contents first suggested.
    pub const UNREADABLE: &str = "document.unreadable";
    /// Reading took longer than a document of its size should.
    pub const TIMED_OUT: &str = "document.timed_out";
    /// Reading needed more memory than the helper may use.
    pub const TOO_DEMANDING: &str = "document.too_demanding";
    /// The helper stopped without saying why.
    pub const HELPER_FAILED: &str = "document.helper_failed";
    /// The helper could not be locked in, so nothing is read. This is about the computer and
    /// not the document, so it is never kept as what became of one.
    pub const NOT_LOCKED: &str = "reader.not_locked";
    /// A HEIC photo, which needs Windows' HEIF extension to be read.
    pub const NEEDS_HEIF: &str = "document.needs_heif";
    /// A kind of file that has no text to read, such as a CSV statement.
    pub const NOTHING_TO_READ: &str = "document.nothing_to_read";
}

/// A box on a page, as fractions of the page's width and height measured from its top left
/// corner, so that it fits the page however large the page is drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Area {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

/// A word read from a page.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Word {
    pub text: String,
    pub area: Area,
    /// How sure text recognition was of the word, from 0 to 1. Text a PDF carries is
    /// certain, and has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub confidence: Option<f32>,
}

/// A line of words, from left to right.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Line {
    pub text: String,
    pub area: Area,
    pub words: Vec<Word>,
}

/// Where a page's text came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextSource {
    /// The text a PDF carries.
    Embedded,
    /// Text recognition, from a picture of the page.
    Recognised,
    /// No text was found: a blank page, or one too far into a long document to be read.
    None,
}

/// One page's text, its lines from the top of the page down.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PageText {
    /// The page's size in its own units: points for a PDF, pixels for a picture. Only the
    /// proportion matters, since every box is a fraction of it.
    pub width: f32,
    pub height: f32,
    pub source: TextSource,
    pub lines: Vec<Line>,
}

impl PageText {
    /// The page's text, a line at a time.
    pub fn text(&self) -> String {
        let mut text = String::new();
        for line in &self.lines {
            text.push_str(&line.text);
            text.push('\n');
        }
        text
    }
}

/// How a picture made while reading is encoded.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PictureFormat {
    Png,
    Jpeg,
}

impl PictureFormat {
    pub const fn media_type(self) -> &'static str {
        match self {
            PictureFormat::Png => "image/png",
            PictureFormat::Jpeg => "image/jpeg",
        }
    }

    pub const fn extension(self) -> &'static str {
        match self {
            PictureFormat::Png => "png",
            PictureFormat::Jpeg => "jpg",
        }
    }
}

/// A picture made while reading: a page drawn for the viewer, or the document's thumbnail.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Picture {
    /// The page it shows, counted from 0, or none for the thumbnail.
    pub page: Option<u32>,
    pub format: PictureFormat,
    pub width: u32,
    pub height: u32,
}

/// Everything reading one document found. The pictures' bytes travel beside it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Reading {
    /// The pages read, in order.
    pub pages: Vec<PageText>,
    /// How many pages the document has. A long document has only its first pages read.
    pub page_count: u32,
    /// The text recognition engine that read any of the pages, with its version.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub engine: Option<String>,
    /// An e-invoice's own data, from the XML file itself or the one a PDF carries.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub invoice: Option<Invoice>,
    pub pictures: Vec<Picture>,
}

impl Reading {
    /// All the text found, page after page.
    pub fn text(&self) -> String {
        self.pages
            .iter()
            .map(PageText::text)
            .collect::<Vec<_>>()
            .join("\n")
    }
}
