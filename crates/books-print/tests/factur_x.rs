//! A Factur-X as Books sets it: the invoice's PDF/A-3b with its data attached, its metadata
//! naming the data, read back through PDFium as Books reads any PDF it is given. With
//! `BOOKS_PRINT_SAMPLES` naming a folder, the file is written there to be looked at or checked.
//! Every name and figure is made up.

use std::path::PathBuf;

use books_app::PrintReports;
use books_app::api::{
    InvoiceKind, InvoicePrint, PrintedFact, PrintedHeads, PrintedLine, PrintedParty, PrintedTotal,
};
use books_docs::invoice::{
    Endpoint, Invoice, InvoiceLine, InvoiceSyntax, Party, Payment, TaxBreakdown,
};
use books_print::Printer;

fn some(text: &str) -> Option<String> {
    Some(text.to_owned())
}

/// The invoice as data: what its page says.
fn data() -> Invoice {
    Invoice {
        syntax: InvoiceSyntax::Cii,
        profile: some("urn:cen.eu:en16931:2017"),
        number: some("RE-2027-0012"),
        issued_on: some("2027-01-15"),
        due_on: some("2027-02-14"),
        delivered_on: some("2027-01-15"),
        currency: some("EUR"),
        seller: Party {
            name: some("Fjord Studio (made up)"),
            vat_id: some("DE000000000"),
            country: some("DE"),
            street: vec!["Musterstraße 1".to_owned()],
            postcode: some("10115"),
            city: some("Berlin"),
            endpoint: Some(Endpoint {
                scheme: "EM".to_owned(),
                id: "studio@example.com".to_owned(),
            }),
            ..Party::default()
        },
        buyer: Party {
            name: some("Harbor Lane Bakery (made up)"),
            country: some("DE"),
            street: vec!["Hafenweg 2".to_owned()],
            postcode: some("20095"),
            city: some("Hamburg"),
            ..Party::default()
        },
        lines_total: some("765.00"),
        net: some("765.00"),
        tax: some("145.35"),
        gross: some("910.35"),
        due: some("910.35"),
        taxes: vec![TaxBreakdown {
            category: some("S"),
            rate: some("19"),
            base: some("765.00"),
            amount: some("145.35"),
            ..TaxBreakdown::default()
        }],
        payment: Payment {
            iban: some("DE00000000000000000000"),
            means: some("58"),
            reference: some("RE-2027-0012"),
            ..Payment::default()
        },
        lines: vec![InvoiceLine {
            id: some("1"),
            name: some("Design work"),
            quantity: some("10"),
            unit: some("HUR"),
            unit_price: some("76.5"),
            gross_price: some("85"),
            price_discount: some("8.5"),
            net: some("765.00"),
            category: some("S"),
            rate: some("19"),
            ..InvoiceLine::default()
        }],
        ..Invoice::default()
    }
}

/// The same invoice on paper.
fn paper() -> InvoicePrint {
    let fact = |label: &str, value: &str| PrintedFact {
        label: label.to_owned(),
        value: value.to_owned(),
    };
    let total = |label: &str, value: &str, strong: bool| PrintedTotal {
        label: label.to_owned(),
        value: value.to_owned(),
        strong,
    };
    InvoicePrint {
        id: "0193f4d2-0000-7000-8000-000000000012".to_owned(),
        date: "2027-01-15".to_owned(),
        language: "en".to_owned(),
        kind: InvoiceKind::Invoice,
        draft: false,
        paper: "a4".to_owned(),
        title: "Invoice".to_owned(),
        number: "RE-2027-0012".to_owned(),
        logo: None,
        seller: PrintedParty {
            name: "Fjord Studio (made up)".to_owned(),
            contact: String::new(),
            address: vec!["Musterstraße 1".to_owned(), "10115 Berlin".to_owned()],
        },
        buyer: PrintedParty {
            name: "Harbor Lane Bakery (made up)".to_owned(),
            contact: String::new(),
            address: vec!["Hafenweg 2".to_owned(), "20095 Hamburg".to_owned()],
        },
        buyer_label: String::new(),
        return_address: "Fjord Studio (made up) · Musterstraße 1 · 10115 Berlin".to_owned(),
        facts: vec![
            fact("Invoice number", "RE-2027-0012"),
            fact("Invoice date", "15 January 2027"),
            fact("Due date", "14 February 2027"),
        ],
        heads: PrintedHeads {
            description: "Description".to_owned(),
            quantity: "Quantity".to_owned(),
            price: "Unit price".to_owned(),
            discount: "Discount".to_owned(),
            tax: "Tax".to_owned(),
            amount: "Amount".to_owned(),
        },
        discounts: true,
        taxes: true,
        lines: vec![PrintedLine {
            description: "Design work".to_owned(),
            detail: Vec::new(),
            quantity: "10 hours".to_owned(),
            price: "85.00".to_owned(),
            discount: "10%".to_owned(),
            tax: "19%".to_owned(),
            amount: "765.00".to_owned(),
        }],
        totals: vec![
            total("Net", "765.00", false),
            total("VAT 19% on 765.00", "145.35", false),
            total("Total", "EUR 910.35", true),
        ],
        payment: vec!["Please pay EUR 910.35 by 14 February 2027.".to_owned()],
        bank: vec![fact("IBAN", "DE00 0000 0000 0000 0000 00")],
        notes: Vec::new(),
        footer: vec![fact("VAT ID", "DE000000000")],
        page: "Page {page} of {pages}".to_owned(),
        draft_mark: "Draft".to_owned(),
    }
}

/// Where PDFium was fetched to, as the reader's own tests find it. None skips the reading back,
/// unless `BOOKS_REQUIRE_NATIVE` says PDFium must be there.
fn native() -> Option<PathBuf> {
    let folder = std::env::var_os("BOOKS_NATIVE_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
                .parent()
                .expect("the target folder")
                .join("native")
                .join("lib")
        });
    if books_reader::pdf::pdfium(std::slice::from_ref(&folder)).is_ok() {
        return Some(folder);
    }
    assert!(
        std::env::var_os("BOOKS_REQUIRE_NATIVE").is_none(),
        "the native files are not in {}: run `node tools/native/fetch.mjs`",
        folder.display()
    );
    None
}

/// The name after `key` in a PDF's text, such as `Alternative` after `/AFRelationship`.
fn name_after<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    let rest = text[text.find(key)? + key.len()..].trim_start();
    let rest = rest.strip_prefix('/')?;
    let end = rest
        .find(|c: char| c.is_whitespace() || "/<>[]()".contains(c))
        .unwrap_or(rest.len());
    Some(&rest[..end])
}

#[test]
fn a_factur_x_carries_its_data_and_its_metadata_says_so() {
    let printer = Printer::new();
    let xml = books_docs::einvoice::write(&data());
    let file = printer.factur_x(&paper(), None, None, &xml).unwrap();
    assert_eq!(
        printer.factur_x(&paper(), None, None, &xml).unwrap(),
        file,
        "the same invoice twice gives the same file"
    );
    if let Some(folder) = std::env::var_os("BOOKS_PRINT_SAMPLES") {
        std::fs::write(PathBuf::from(folder).join("factur-x.pdf"), &file).unwrap();
    }

    let text = String::from_utf8_lossy(&file).into_owned();
    assert_eq!(name_after(&text, "/AFRelationship"), Some("Alternative"));
    assert_eq!(
        text.matches("startxref").count(),
        2,
        "one update, after Typst's file"
    );
    assert!(file.ends_with(b"%%EOF\n"));
    // The metadata's last version names the data, and is still PDF/A-3b's.
    let metadata = &text[text.rfind("<?xpacket begin").unwrap()..];
    for said in [
        "<pdfaid:part>3</pdfaid:part>",
        "<pdfaSchema:namespaceURI>urn:factur-x:pdfa:CrossIndustryDocument:invoice:1p0#",
        "<fx:DocumentType>INVOICE</fx:DocumentType>",
        "<fx:DocumentFileName>factur-x.xml</fx:DocumentFileName>",
        "<fx:Version>1.0</fx:Version>",
        "<fx:ConformanceLevel>EN 16931</fx:ConformanceLevel>",
    ] {
        assert!(metadata.contains(said), "the metadata does not say {said}");
    }

    // Read back as Books reads a PDF it is given: the pages as the paper alone, and the data.
    let Some(folder) = native() else { return };
    let pdfium = books_reader::pdf::pdfium(&[folder]).unwrap();
    let plain = printer.document(&paper(), None, None).unwrap();
    let pages = books_reader::pdf::open(pdfium, &plain)
        .unwrap()
        .pages()
        .len();
    let document = books_reader::pdf::open(pdfium, &file).unwrap();
    assert_eq!(document.pages().len(), pages, "the data adds no page");
    let attached = books_reader::pdf::attachments(&document);
    assert_eq!(attached.len(), 1);
    assert_eq!(attached[0].0, "factur-x.xml");
    assert_eq!(attached[0].1, xml);
    assert_eq!(books_docs::read_invoice(&attached[0].1), Some(data()));
}
