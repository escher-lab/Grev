//! Text recognition on a page PDFium draws at 300 dpi, as a scanner would: each engine finds
//! the words and where they are.

mod common;

use books_docs::layout;
use books_docs::reading::Line;
use books_reader::ocr::Recogniser;
use books_reader::ocr::paddle::Paddle;
use books_reader::pdf;
use common::{Drawn, across, make_pdf, native};
use image::RgbImage;

/// A receipt's page, scanned.
fn scanned_receipt(folder: &std::path::Path) -> RgbImage {
    let pdfium = pdf::pdfium(&[folder.to_owned()]).unwrap();
    let bytes = make_pdf(
        &[
            Drawn {
                x: 60.0,
                y: 760.0,
                size: 22.0,
                upwards: false,
                text: "Corner Grocer",
            },
            across(60.0, 720.0, "8 Nov 2026"),
            across(60.0, 680.0, "Groceries"),
            across(400.0, 680.0, "84.12"),
            across(60.0, 640.0, "Total"),
            across(400.0, 640.0, "84.12"),
        ],
        0,
        &[],
    );
    let document = pdf::open(pdfium, &bytes).unwrap();
    let page = document.pages().get(0).unwrap();
    // 300 dpi: A4 is 8.27 inches wide.
    pdf::render(&page, 2480, 4000).unwrap().to_rgb8()
}

fn read(engine: &dyn Recogniser, picture: &RgbImage) -> Vec<Line> {
    let runs = engine.recognise(picture).unwrap();
    layout::lines_from_runs(runs, picture.width() as f32, picture.height() as f32)
}

fn assert_reads_the_receipt(lines: &[Line]) {
    let texts: Vec<&str> = lines.iter().map(|line| line.text.as_str()).collect();
    assert!(texts.contains(&"Corner Grocer"), "{texts:?}");
    assert!(texts.contains(&"Total 84.12"), "{texts:?}");
    assert!(texts.contains(&"8 Nov 2026"), "{texts:?}");

    // The total's amount is where it was drawn: 400 points from the left, 640 up.
    let total = lines
        .iter()
        .find(|line| line.text == "Total 84.12")
        .unwrap();
    let amount = &total.words[1];
    assert!(
        (amount.area.x - 400.0 / 595.0).abs() < 0.02,
        "{:?}",
        amount.area
    );
    let baseline = (842.0 - 640.0) / 842.0;
    assert!(amount.area.y < baseline && amount.area.y + amount.area.height > baseline - 0.005);
}

#[test]
fn paddle_reads_a_scanned_page() {
    let Some(folder) = native() else { return };
    let picture = scanned_receipt(&folder);
    let engine = Paddle::load(&folder).unwrap();
    let lines = read(&engine, &picture);
    assert_reads_the_receipt(&lines);
    let confidence = lines[0].words[0].confidence.unwrap();
    assert!(confidence > 0.8 && confidence <= 1.0, "{confidence}");
}

#[cfg(all(windows, feature = "windows-ocr"))]
#[test]
fn windows_reads_a_scanned_page() {
    use books_reader::ocr::windows::WindowsOcr;

    let Some(folder) = native() else { return };
    let picture = scanned_receipt(&folder);
    let engine = WindowsOcr::new(&["en-US"]).unwrap();
    assert_reads_the_receipt(&read(&engine, &picture));
}
