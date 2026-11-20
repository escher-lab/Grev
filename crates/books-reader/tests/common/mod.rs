//! What the reader's tests share: where the native files are, and made-up PDFs to read.
//!
//! The tests need PDFium and the text recognition models, which `node tools/native/fetch.mjs`
//! puts in Cargo's target folder. Without them a test says so and passes, unless
//! BOOKS_REQUIRE_NATIVE is set, as it is on CI.

#![allow(dead_code)]

use std::path::PathBuf;

use pdf_writer::{Content, Name, Pdf, Rect, Ref, Str};

/// The folder of native files, if they have been fetched.
pub fn native() -> Option<PathBuf> {
    let folder = std::env::var_os("BOOKS_NATIVE_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
                .parent()
                .expect("the target folder")
                .join("native")
                .join("lib")
        });
    if pdfium_render::prelude::Pdfium::pdfium_platform_library_name_at_path(&folder).is_file() {
        return Some(folder);
    }
    assert!(
        std::env::var_os("BOOKS_REQUIRE_NATIVE").is_none(),
        "the native files are not in {}: run `node tools/native/fetch.mjs`",
        folder.display()
    );
    eprintln!(
        "The native files are not in {}, so this test reads nothing. Run `node tools/native/fetch.mjs`.",
        folder.display()
    );
    None
}

/// A line of text drawn on a page: where its baseline starts, in points from the page's
/// bottom left corner, its size, and whether it runs up the page rather than across it.
pub struct Drawn<'a> {
    pub x: f32,
    pub y: f32,
    pub size: f32,
    pub upwards: bool,
    pub text: &'a str,
}

pub fn across(x: f32, y: f32, text: &str) -> Drawn<'_> {
    Drawn {
        x,
        y,
        size: 14.0,
        upwards: false,
        text,
    }
}

/// A one-page A4 PDF in Helvetica, turned `rotate` degrees as it is shown, carrying the
/// `attached` files.
pub fn make_pdf(lines: &[Drawn<'_>], rotate: i32, attached: &[(&str, &[u8])]) -> Vec<u8> {
    let mut pdf = Pdf::new();
    let (catalog, tree, page, font, content) = (
        Ref::new(1),
        Ref::new(2),
        Ref::new(3),
        Ref::new(4),
        Ref::new(5),
    );
    let mut specs = Vec::new();
    for (index, (name, bytes)) in attached.iter().enumerate() {
        let file = Ref::new(10 + 2 * index as i32);
        let spec = Ref::new(11 + 2 * index as i32);
        pdf.embedded_file(file, bytes);
        pdf.file_spec(spec)
            .path(Str(name.as_bytes()))
            .embedded_file(file);
        specs.push((*name, spec));
    }
    {
        let mut root = pdf.catalog(catalog);
        root.pages(tree);
        if !specs.is_empty() {
            let mut names = root.names();
            let mut files = names.embedded_files();
            let mut entries = files.names();
            for (name, spec) in &specs {
                entries.insert(Str(name.as_bytes()), *spec);
            }
        }
    }
    pdf.pages(tree).kids([page]).count(1);
    {
        let mut sheet = pdf.page(page);
        sheet
            .media_box(Rect::new(0.0, 0.0, 595.0, 842.0))
            .parent(tree)
            .contents(content);
        if rotate != 0 {
            sheet.rotate(rotate);
        }
        sheet.resources().fonts().pair(Name(b"F1"), font);
    }
    pdf.type1_font(font).base_font(Name(b"Helvetica"));
    let mut text = Content::new();
    for line in lines {
        text.begin_text();
        text.set_font(Name(b"F1"), line.size);
        if line.upwards {
            text.set_text_matrix([0.0, 1.0, -1.0, 0.0, line.x, line.y]);
        } else {
            text.next_line(line.x, line.y);
        }
        text.show(Str(line.text.as_bytes()));
        text.end_text();
    }
    pdf.stream(content, &text.finish());
    pdf.finish()
}
