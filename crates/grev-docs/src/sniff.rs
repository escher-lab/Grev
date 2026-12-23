//! What a file is, found from its bytes.
//!
//! A file's name is never trusted to say what it holds: a PDF renamed `.jpg` is still a PDF.
//! The name only tells a CSV file from other plain text, where the bytes cannot.

/// The kinds of file a book keeps as documents.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum FileType {
    Pdf,
    Jpeg,
    Png,
    Tiff,
    Webp,
    Gif,
    Bmp,
    /// A photo in the HEIF format, as phones take them.
    Heic,
    /// XML, such as an e-invoice or a CAMT statement.
    Xml,
    Ofx,
    Qif,
    Mt940,
    Csv,
    Text,
}

impl FileType {
    pub const fn media_type(self) -> &'static str {
        match self {
            FileType::Pdf => "application/pdf",
            FileType::Jpeg => "image/jpeg",
            FileType::Png => "image/png",
            FileType::Tiff => "image/tiff",
            FileType::Webp => "image/webp",
            FileType::Gif => "image/gif",
            FileType::Bmp => "image/bmp",
            FileType::Heic => "image/heic",
            FileType::Xml => "application/xml",
            FileType::Ofx => "application/x-ofx",
            FileType::Qif => "application/x-qif",
            FileType::Mt940 => "text/x-mt940",
            FileType::Csv => "text/csv",
            FileType::Text => "text/plain",
        }
    }

    /// Whether it is a picture: a photo, a scan, a screenshot.
    pub const fn is_image(self) -> bool {
        matches!(
            self,
            FileType::Jpeg
                | FileType::Png
                | FileType::Tiff
                | FileType::Webp
                | FileType::Gif
                | FileType::Bmp
                | FileType::Heic
        )
    }
}

/// How far into a file a PDF's header may be found. Some programs put a few bytes before it.
const PDF_HEADER_WITHIN: usize = 1024;

/// How much of a file is looked at to tell text from binary.
const TEXT_SAMPLE: usize = 8 * 1024;

/// What a file is, or `None` for anything a book does not keep as a document.
pub fn sniff(bytes: &[u8], file_name: &str) -> Option<FileType> {
    let starts = |magic: &[u8]| bytes.starts_with(magic);
    if find(&bytes[..bytes.len().min(PDF_HEADER_WITHIN)], b"%PDF-").is_some() {
        return Some(FileType::Pdf);
    }
    if starts(&[0xFF, 0xD8, 0xFF]) {
        return Some(FileType::Jpeg);
    }
    if starts(b"\x89PNG\r\n\x1a\n") {
        return Some(FileType::Png);
    }
    if starts(b"II*\0") || starts(b"MM\0*") {
        return Some(FileType::Tiff);
    }
    if starts(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        return Some(FileType::Webp);
    }
    if starts(b"GIF87a") || starts(b"GIF89a") {
        return Some(FileType::Gif);
    }
    if is_bmp(bytes) {
        return Some(FileType::Bmp);
    }
    if is_heic(bytes) {
        return Some(FileType::Heic);
    }
    text_type(bytes, file_name)
}

/// A BMP file starts with `BM`, and its picture header gives one of the sizes its versions
/// use. Two letters alone would take plenty of other files for pictures.
fn is_bmp(bytes: &[u8]) -> bool {
    if !bytes.starts_with(b"BM") {
        return false;
    }
    let Some(size) = bytes.get(14..18) else {
        return false;
    };
    let size = u32::from_le_bytes([size[0], size[1], size[2], size[3]]);
    matches!(size, 12 | 40 | 52 | 56 | 64 | 108 | 124)
}

/// A HEIF picture is an ISO media file whose `ftyp` box names one of its brands.
fn is_heic(bytes: &[u8]) -> bool {
    const BRANDS: &[&[u8]] = &[
        b"heic", b"heix", b"hevc", b"hevx", b"heim", b"heis", b"mif1", b"msf1",
    ];
    bytes.get(4..8) == Some(b"ftyp")
        && bytes
            .get(8..12)
            .is_some_and(|brand| BRANDS.contains(&brand))
}

/// What a file of text is, or `None` if it is not text. Text in any 8-bit encoding counts;
/// a zero byte early on says the file is binary.
fn text_type(bytes: &[u8], file_name: &str) -> Option<FileType> {
    let body = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    if body.is_empty() {
        return None;
    }
    let sample = &body[..body.len().min(TEXT_SAMPLE)];
    if sample.contains(&0) {
        return None;
    }
    let lower: Vec<u8> = sample.to_ascii_lowercase();
    let trimmed = lower.trim_ascii_start();

    // A web page saved from an email is text to keep, not data to read.
    let markup = trimmed.starts_with(b"<?xml")
        || (trimmed.first() == Some(&b'<') && trimmed.get(1).is_some_and(u8::is_ascii_alphabetic));
    if markup && !trimmed.starts_with(b"<html") {
        // OFX 2 is XML, and says so in its processing instruction or its root.
        if find(&lower, b"<?ofx").is_some() || find(&lower, b"<ofx>").is_some() {
            return Some(FileType::Ofx);
        }
        return Some(FileType::Xml);
    }
    if find(&lower, b"ofxheader").is_some() || find(&lower, b"<ofx>").is_some() {
        return Some(FileType::Ofx);
    }
    if trimmed.starts_with(b"!type:")
        || trimmed.starts_with(b"!account")
        || trimmed.starts_with(b"!option")
    {
        return Some(FileType::Qif);
    }
    if find(&lower, b":20:").is_some()
        && (find(&lower, b":60f:").is_some() || find(&lower, b":61:").is_some())
    {
        return Some(FileType::Mt940);
    }
    if file_name.to_ascii_lowercase().ends_with(".csv") {
        return Some(FileType::Csv);
    }
    Some(FileType::Text)
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    #[test]
    fn pictures_and_pdfs_are_known_by_their_first_bytes_whatever_they_are_called() {
        let cases: &[(&[u8], FileType)] = &[
            (b"%PDF-1.7\n...", FileType::Pdf),
            (b"\xFF\xD8\xFF\xE0\0\x10JFIF", FileType::Jpeg),
            (b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR", FileType::Png),
            (b"II*\0\x08\0\0\0", FileType::Tiff),
            (b"MM\0*\0\0\0\x08", FileType::Tiff),
            (b"RIFF\x24\0\0\0WEBPVP8 ", FileType::Webp),
            (b"GIF89a\x01\0\x01\0", FileType::Gif),
            (b"BM\x3a\0\0\0\0\0\0\0\x36\0\0\0\x28\0\0\0", FileType::Bmp),
            (b"\0\0\0\x18ftypheic\0\0\0\0", FileType::Heic),
        ];
        for (bytes, expected) in cases {
            assert_eq!(sniff(bytes, "receipt.txt"), Some(*expected), "{expected:?}");
        }
    }

    #[test]
    fn a_pdf_header_after_a_few_stray_bytes_is_still_a_pdf() {
        assert_eq!(sniff(b"\r\n  %PDF-1.4", "scan"), Some(FileType::Pdf));
    }

    #[test]
    fn text_files_are_told_apart_by_what_they_say() {
        let cases: &[(&[u8], &str, FileType)] = &[
            (
                b"\xEF\xBB\xBF<?xml version=\"1.0\"?><rsm:CrossIndustryInvoice/>",
                "invoice.xml",
                FileType::Xml,
            ),
            (b"  <Invoice xmlns=\"urn:oasis\"/>", "x", FileType::Xml),
            (
                b"<?xml version=\"1.0\"?>\n<?OFX OFXHEADER=\"200\"?>\n<OFX>",
                "a",
                FileType::Ofx,
            ),
            (b"OFXHEADER:100\nDATA:OFXSGML\n\n<OFX>", "a", FileType::Ofx),
            (b"!Type:Bank\nD01/02/2026\n^", "a", FileType::Qif),
            (
                b":20:STATEMENT\n:25:DE00\n:60F:C261101EUR1,00\n",
                "a",
                FileType::Mt940,
            ),
            (b"Date;Amount\n2026-11-01;1,00\n", "bank.CSV", FileType::Csv),
            (
                b"Thank you for shopping\nTotal 5.40",
                "mail.txt",
                FileType::Text,
            ),
            (b"Caf\xE9 au lait 3,20", "receipt", FileType::Text),
            (
                b"<html><body>Your order</body></html>",
                "order.htm",
                FileType::Text,
            ),
        ];
        for (bytes, name, expected) in cases {
            assert_eq!(sniff(bytes, name), Some(*expected), "{name} {expected:?}");
        }
    }

    #[test]
    fn binary_files_a_book_does_not_keep_are_refused() {
        for bytes in [
            &b"PK\x03\x04\x14\0\x06\0"[..],
            b"MZ\x90\0\x03\0\0\0",
            b"\0\0\0\x1cftypavif",
            // Starts like a BMP, but its picture header is of no size a BMP uses.
            b"BM\x3a\0\0\0\0\0\0\0\x36\0\0\0\x99\0\0\0",
            b"",
            b"\xEF\xBB\xBF",
        ] {
            assert_eq!(sniff(bytes, "file.pdf"), None, "{bytes:?}");
        }
    }

    proptest! {
        #[test]
        fn any_bytes_are_answered_without_a_panic(
            bytes in proptest::collection::vec(any::<u8>(), 0..2048),
            name in ".{0,20}",
        ) {
            let _ = sniff(&bytes, &name);
        }
    }
}
