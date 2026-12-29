//! The reading helper, as the program runs it: `grev read-documents` inside its lock, given
//! files one at a time, stopped when it takes too long, holds too much memory or fails, and
//! started afresh for the next file. There is a lock only for Windows yet, and without one
//! nothing is read: see `reading_off.rs`. What the lock keeps out is tried in `grev-sandbox`.
//!
//! These need PDFium and the text recognition models beside the built program, which
//! `node tools/native/fetch.mjs` puts there. Without them a test says so and passes, unless
//! GREV_REQUIRE_NATIVE is set, as it is on CI.

#![cfg(windows)]

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use grev_docs::helper::{ReadFiles, Request};
use grev_docs::reading::{PictureFormat, TextSource, codes};
use grev_reader::read::Reader;
use grev_reader::samples::{self, Kind, Locale, Look};
use grev_reader::{HelperReader, Limits};

fn program() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_grev"))
}

/// The folder the program is in, and the native files with it.
fn folder() -> PathBuf {
    program()
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_default()
}

/// Whether the native files are beside the program.
fn native() -> bool {
    let folder = folder();
    let present = pdfium_render::prelude::Pdfium::pdfium_platform_library_name_at_path(&folder)
        .is_file()
        && folder.join("ocr").join("paddle-det.onnx").is_file();
    if !present {
        assert!(
            std::env::var_os("GREV_REQUIRE_NATIVE").is_none(),
            "the native files are not beside {}: run `node tools/native/fetch.mjs`",
            program().display()
        );
        eprintln!("The native files are not beside the program, so this test reads nothing.");
    }
    present
}

fn helper(limits: Limits) -> HelperReader {
    HelperReader::new(program(), vec!["read-documents".to_owned()]).with_limits(limits)
}

fn request(media_type: &str) -> Request {
    Request {
        media_type: media_type.to_owned(),
        languages: vec!["en-GB".to_owned()],
    }
}

/// A made-up document's file with the given extension, and what it says.
fn sample(locale: Locale, kind: Kind, look: Look, extension: &str) -> (Vec<u8>, samples::Truth) {
    let pdfium = grev_reader::pdf::pdfium(&[folder()]).unwrap();
    let made = samples::sample(pdfium, locale, kind, look, 42).unwrap();
    let file = made
        .files
        .into_iter()
        .find(|(found, _)| *found == extension)
        .map(|(_, bytes)| bytes)
        .unwrap();
    (file, made.truth)
}

#[test]
fn a_pdf_gives_its_text_its_invoice_its_pages_and_a_thumbnail() {
    if !native() {
        return;
    }
    let (pdf, truth) = sample(Locale::DeDe, Kind::Invoice, Look::Clean, "pdf");
    let mut reader = helper(Limits::default());
    let (reading, pictures) = reader.read(&request("application/pdf"), &pdf).unwrap();

    assert_eq!(reading.page_count, 1);
    assert_eq!(reading.pages[0].source, TextSource::Embedded);
    let text = reading.text();
    assert!(text.contains(&truth.facts.supplier), "{text}");
    assert!(
        text.contains(&truth.facts.total_text.replace('\u{a0}', " ")),
        "{text}"
    );
    assert_eq!(reading.engine, None);
    // A German invoice carries its own data, as Factur-X does.
    let invoice = reading.invoice.unwrap();
    assert_eq!(invoice.gross.as_deref(), Some(truth.facts.total.as_str()));

    assert_eq!(pictures.len(), reading.pictures.len());
    let page = reading
        .pictures
        .iter()
        .position(|picture| picture.page == Some(0))
        .unwrap();
    assert_eq!(reading.pictures[page].format, PictureFormat::Png);
    assert!(pictures[page].starts_with(b"\x89PNG"));
    let thumbnail = reading
        .pictures
        .iter()
        .position(|picture| picture.page.is_none())
        .unwrap();
    assert!(pictures[thumbnail].starts_with(&[0xFF, 0xD8]));
    assert!(reading.pictures[thumbnail].width <= 240 && reading.pictures[thumbnail].height <= 240);
}

#[test]
fn a_photo_is_read_by_text_recognition() {
    if !native() {
        return;
    }
    let (photo, truth) = sample(Locale::EnGb, Kind::Receipt, Look::Photographed, "jpg");
    let mut reader = helper(Limits::default());
    let (reading, pictures) = reader.read(&request("image/jpeg"), &photo).unwrap();

    assert_eq!(reading.pages.len(), 1);
    assert_eq!(reading.pages[0].source, TextSource::Recognised);
    assert!(reading.engine.as_deref().unwrap().starts_with("PaddleOCR"));
    let text = reading.text();
    assert!(text.contains(&truth.facts.total_text), "{text}");
    assert!(text.contains(&truth.facts.supplier), "{text}");
    assert_eq!(pictures.len(), 2);
}

/// A photo as an iPhone keeps it, made from a JPEG by Windows' own encoder. Not every Windows
/// has one, and one that has none has no way to read such a photo either.
fn heic_of(jpeg: &[u8]) -> windows::core::Result<Vec<u8>> {
    use windows::Graphics::Imaging::{BitmapDecoder, BitmapEncoder};
    use windows::Storage::Streams::{DataReader, DataWriter, InMemoryRandomAccessStream};

    let stream = InMemoryRandomAccessStream::new()?;
    let writer = DataWriter::CreateDataWriter(&stream)?;
    writer.WriteBytes(jpeg)?;
    writer.StoreAsync()?.join()?;
    writer.DetachStream()?;
    stream.Seek(0)?;
    let decoder = BitmapDecoder::CreateAsync(&stream)?.join()?;
    let picture = decoder.GetSoftwareBitmapAsync()?.join()?;

    let made = InMemoryRandomAccessStream::new()?;
    let encoder = BitmapEncoder::CreateAsync(BitmapEncoder::HeifEncoderId()?, &made)?.join()?;
    encoder.SetSoftwareBitmap(&picture)?;
    encoder.FlushAsync()?.join()?;
    made.Seek(0)?;
    let size = made.Size()? as u32;
    let reader = DataReader::CreateDataReader(&made)?;
    reader.LoadAsync(size)?.join()?;
    let mut bytes = vec![0; size as usize];
    reader.ReadBytes(&mut bytes)?;
    Ok(bytes)
}

#[test]
fn what_is_read_inside_the_lock_is_what_is_read_outside_it() {
    if !native() {
        return;
    }
    let (pdf, _) = sample(Locale::FrFr, Kind::Invoice, Look::Clean, "pdf");
    let (xml, _) = sample(Locale::DeDe, Kind::EInvoice, Look::Clean, "xml");
    let (photo, truth) = sample(Locale::EnGb, Kind::Receipt, Look::Photographed, "jpg");
    let mut files = vec![("application/pdf", pdf), ("application/xml", xml)];
    match heic_of(&photo) {
        Ok(heic) => files.push(("image/heic", heic)),
        Err(error) => eprintln!("Windows makes no HEIC photo here, so none is read: {error}"),
    }
    files.push(("image/jpeg", photo));

    let mut inside = helper(Limits::default());
    let mut outside = Reader::new(vec![folder()]);
    for (media_type, file) in files {
        let read = inside.read(&request(media_type), &file).unwrap();
        if media_type.starts_with("image/") {
            let text = read.0.text();
            assert!(text.contains(&truth.facts.total_text), "{text}");
        }
        let same = read == outside.read(media_type, &file, &mut |_, _| {}).unwrap();
        assert!(same, "{media_type}");
    }
}

#[test]
fn an_e_invoice_is_read_exactly_and_has_no_pages() {
    if !native() {
        return;
    }
    let (xml, truth) = sample(Locale::FrFr, Kind::EInvoice, Look::Clean, "xml");
    let mut reader = helper(Limits::default());
    let (reading, pictures) = reader.read(&request("application/xml"), &xml).unwrap();
    assert!(reading.pages.is_empty() && pictures.is_empty());
    let invoice = reading.invoice.unwrap();
    assert_eq!(invoice.number, truth.facts.number);
    assert_eq!(invoice.gross.as_deref(), Some(truth.facts.total.as_str()));
}

#[test]
fn damaged_files_are_unreadable_and_the_helper_carries_on() {
    if !native() {
        return;
    }
    let mut reader = helper(Limits::default());
    let damaged = reader
        .read(&request("application/pdf"), b"%PDF-1.7\nnothing after this")
        .unwrap_err();
    assert_eq!(damaged.code, codes::UNREADABLE);

    let (pdf, _) = sample(Locale::EnUs, Kind::Invoice, Look::Clean, "pdf");
    let cut = reader
        .read(&request("application/pdf"), &pdf[..pdf.len() / 3])
        .unwrap_err();
    assert_eq!(cut.code, codes::UNREADABLE);

    // A PNG whose header claims a picture of 100,000 pixels square.
    let mut huge = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
    huge.extend_from_slice(&100_000_u32.to_be_bytes());
    huge.extend_from_slice(&100_000_u32.to_be_bytes());
    huge.extend_from_slice(&[8, 2, 0, 0, 0, 0, 0, 0, 0]);
    let claimed = reader.read(&request("image/png"), &huge).unwrap_err();
    assert_eq!(claimed.code, codes::UNREADABLE);

    let (xml, _) = sample(Locale::DeDe, Kind::EInvoice, Look::Clean, "xml");
    assert!(reader.read(&request("application/xml"), &xml).is_ok());
}

#[test]
fn a_crash_fails_only_its_own_file() {
    if !native() {
        return;
    }
    let mut reader = helper(Limits::default());
    let crashed = reader
        .read(&request("application/pdf"), b"GREV-TEST-CRASH")
        .unwrap_err();
    assert_eq!(crashed.code, codes::HELPER_FAILED);

    let (xml, _) = sample(Locale::DeDe, Kind::EInvoice, Look::Clean, "xml");
    assert!(reader.read(&request("application/xml"), &xml).is_ok());
}

#[test]
fn a_file_that_takes_too_long_is_stopped() {
    if !native() {
        return;
    }
    let mut reader = helper(Limits {
        first_page: Duration::from_secs(2),
        ..Limits::default()
    });
    let started = Instant::now();
    let hung = reader
        .read(&request("application/pdf"), b"GREV-TEST-HANG")
        .unwrap_err();
    assert_eq!(hung.code, codes::TIMED_OUT);
    assert!(started.elapsed() < Duration::from_secs(10));

    let (xml, _) = sample(Locale::DeDe, Kind::EInvoice, Look::Clean, "xml");
    assert!(reader.read(&request("application/xml"), &xml).is_ok());
}

#[test]
fn a_file_that_eats_memory_is_stopped() {
    if !native() {
        return;
    }
    let mut reader = helper(Limits {
        memory: 400 * 1024 * 1024,
        ..Limits::default()
    });
    let hog = reader
        .read(&request("application/pdf"), b"GREV-TEST-HOG")
        .unwrap_err();
    assert_eq!(hog.code, codes::TOO_DEMANDING, "{hog:?}");

    let (xml, _) = sample(Locale::DeDe, Kind::EInvoice, Look::Clean, "xml");
    assert!(reader.read(&request("application/xml"), &xml).is_ok());
}

#[test]
fn a_helper_that_rests_is_started_again_for_more() {
    if !native() {
        return;
    }
    let mut reader = helper(Limits::default());
    let (xml, _) = sample(Locale::DeDe, Kind::EInvoice, Look::Clean, "xml");
    assert!(reader.read(&request("application/xml"), &xml).is_ok());
    reader.rest();
    assert!(reader.read(&request("application/xml"), &xml).is_ok());
    reader.rest();
}
