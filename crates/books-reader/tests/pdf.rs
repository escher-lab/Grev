//! Reading PDFs through PDFium.

mod common;

use books_docs::reading::codes;
use books_reader::pdf;
use common::{Drawn, across, make_pdf, native};

#[test]
fn text_comes_as_lines_from_the_top_of_the_page_with_where_each_word_is() {
    let Some(folder) = native() else { return };
    let pdfium = pdf::pdfium(&[folder]).unwrap();
    let bytes = make_pdf(
        &[
            across(400.0, 600.0, "84.12"),
            across(50.0, 780.0, "Corner Grocer"),
            across(50.0, 600.0, "Total"),
        ],
        0,
        &[],
    );
    let document = pdf::open(pdfium, &bytes).unwrap();
    let page = document.pages().get(0).unwrap();
    let (width, height, lines) = pdf::page_text(&page).unwrap();

    assert_eq!((width, height), (595.0, 842.0));
    let texts: Vec<&str> = lines.iter().map(|line| line.text.as_str()).collect();
    assert_eq!(texts, ["Corner Grocer", "Total 84.12"]);

    // The heading's box starts 50 points in, its baseline 62 points from the top.
    let heading = lines[0].area;
    assert!((heading.x - 50.0 / 595.0).abs() < 0.005, "{heading:?}");
    assert!(heading.y < 62.0 / 842.0 && heading.y + heading.height > 62.0 / 842.0);
    let amount = &lines[1].words[1];
    assert_eq!(amount.text, "84.12");
    assert!((amount.area.x - 400.0 / 595.0).abs() < 0.005);
    assert_eq!(amount.confidence, None);
}

#[test]
fn a_page_turned_as_it_is_shown_has_its_boxes_where_they_are_seen() {
    let Some(folder) = native() else { return };
    let pdfium = pdf::pdfium(&[folder]).unwrap();
    // A landscape page kept upright and turned a quarter clockwise to be shown, its text drawn
    // running up the page so that it reads across once turned.
    let bytes = make_pdf(
        &[Drawn {
            x: 100.0,
            y: 100.0,
            size: 14.0,
            upwards: true,
            text: "Turned page",
        }],
        90,
        &[],
    );
    let document = pdf::open(pdfium, &bytes).unwrap();
    let page = document.pages().get(0).unwrap();
    let (width, height, lines) = pdf::page_text(&page).unwrap();

    assert_eq!((width, height), (842.0, 595.0));
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0].text, "Turned page");
    // As shown, the line starts 100 points from the left with its baseline 100 points down.
    let area = lines[0].area;
    assert!((area.x - 100.0 / 842.0).abs() < 0.005, "{area:?}");
    assert!(area.y < 100.0 / 595.0 && area.y + area.height > 100.0 / 595.0);
}

#[test]
fn the_files_a_pdf_carries_are_found_by_name() {
    let Some(folder) = native() else { return };
    let pdfium = pdf::pdfium(&[folder]).unwrap();
    let xml = b"<rsm:CrossIndustryInvoice xmlns:rsm=\"urn:x\"/>";
    let bytes = make_pdf(
        &[across(50.0, 780.0, "Invoice")],
        0,
        &[("factur-x.xml", xml)],
    );
    let document = pdf::open(pdfium, &bytes).unwrap();
    assert_eq!(
        pdf::attachments(&document),
        [("factur-x.xml".to_owned(), xml.to_vec())]
    );
}

#[test]
fn a_page_is_drawn_at_the_width_asked_for() {
    let Some(folder) = native() else { return };
    let pdfium = pdf::pdfium(&[folder]).unwrap();
    let bytes = make_pdf(&[across(50.0, 780.0, "Corner Grocer")], 0, &[]);
    let document = pdf::open(pdfium, &bytes).unwrap();
    let page = document.pages().get(0).unwrap();
    let picture = pdf::render(&page, 595, 2000).unwrap();
    assert_eq!((picture.width(), picture.height()), (595, 842));
}

#[test]
fn damaged_bytes_are_unreadable() {
    let Some(folder) = native() else { return };
    let pdfium = pdf::pdfium(&[folder]).unwrap();
    let failure = pdf::open(pdfium, b"%PDF-1.7\nnot a PDF after all").unwrap_err();
    assert_eq!(failure.code, codes::UNREADABLE);
}
