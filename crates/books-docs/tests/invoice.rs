//! E-invoices read exactly: made-up CII and UBL files, as Factur-X, ZUGFeRD, XRechnung and
//! Peppol write them.

use books_docs::invoice::{InvoiceSyntax, Party, TaxBreakdown};
use books_docs::read_invoice;
use proptest::prelude::*;

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/einvoice")
            .join(name),
    )
    .unwrap()
}

#[test]
fn a_cii_invoice_gives_its_figures_parties_and_how_to_pay() {
    let invoice = read_invoice(&fixture("cii-en16931-invoice.xml")).unwrap();
    assert_eq!(invoice.syntax, InvoiceSyntax::Cii);
    assert_eq!(invoice.profile.as_deref(), Some("urn:cen.eu:en16931:2017"));
    assert!(!invoice.credit_note);
    assert_eq!(invoice.number.as_deref(), Some("RE-2026-0412"));
    assert_eq!(invoice.issued_on.as_deref(), Some("2026-11-03"));
    assert_eq!(invoice.due_on.as_deref(), Some("2026-12-03"));
    assert_eq!(invoice.currency.as_deref(), Some("EUR"));
    assert_eq!(
        invoice.seller,
        Party {
            name: Some("Stadtwerke Talheim GmbH".to_owned()),
            vat_id: Some("DE987654321".to_owned()),
            country: Some("DE".to_owned()),
            tax_number: Some("999/123/45678".to_owned()),
            street: vec!["Werkstraße 1".to_owned()],
            postcode: Some("34567".to_owned()),
            city: Some("Talheim".to_owned()),
            ..Party::default()
        }
    );
    assert_eq!(invoice.buyer.name.as_deref(), Some("Jana Weber"));
    assert_eq!(
        (
            invoice.net.as_deref(),
            invoice.tax.as_deref(),
            invoice.gross.as_deref(),
            invoice.due.as_deref()
        ),
        (Some("90.50"), Some("17.20"), Some("107.70"), Some("107.70"))
    );
    assert_eq!(
        invoice.taxes,
        [TaxBreakdown {
            category: Some("S".to_owned()),
            rate: Some("19".to_owned()),
            base: Some("90.50".to_owned()),
            amount: Some("17.20".to_owned()),
            ..TaxBreakdown::default()
        }]
    );
    assert_eq!(
        invoice.payment.iban.as_deref(),
        Some("DE85990123450001234567")
    );
    assert_eq!(invoice.payment.bic.as_deref(), Some("QQQQDEXXXXX"));
    assert_eq!(invoice.payment.reference.as_deref(), Some("RE-2026-0412"));
    assert_eq!(invoice.lines.len(), 2);
    assert_eq!(
        invoice.lines[0].name.as_deref(),
        Some("Arbeitspreis Strom Oktober")
    );
    assert_eq!(invoice.lines[0].quantity.as_deref(), Some("250"));
    assert_eq!(invoice.lines[0].unit_price.as_deref(), Some("0.3120"));
    assert_eq!(invoice.lines[0].net.as_deref(), Some("78.00"));
}

#[test]
fn a_ubl_invoice_names_its_seller_by_the_legal_name() {
    let invoice = read_invoice(&fixture("ubl-invoice.xml")).unwrap();
    assert_eq!(invoice.syntax, InvoiceSyntax::Ubl);
    assert!(!invoice.credit_note);
    assert_eq!(invoice.number.as_deref(), Some("F-2026-0315"));
    assert_eq!(invoice.issued_on.as_deref(), Some("2026-10-15"));
    assert_eq!(invoice.due_on.as_deref(), Some("2026-11-14"));
    assert_eq!(
        invoice.seller.name.as_deref(),
        Some("Jardins Rousseau SARL")
    );
    assert_eq!(invoice.seller.vat_id.as_deref(), Some("FR76543210987"));
    assert_eq!(invoice.buyer.name.as_deref(), Some("Hugo Petit"));
    assert_eq!(invoice.net.as_deref(), Some("180.00"));
    assert_eq!(invoice.tax.as_deref(), Some("36.00"));
    assert_eq!(invoice.gross.as_deref(), Some("216.00"));
    assert_eq!(invoice.due.as_deref(), Some("216.00"));
    assert_eq!(invoice.taxes[0].rate.as_deref(), Some("20"));
    assert_eq!(invoice.payment.iban.as_deref(), Some("NL61QQQQ0123456789"));
    assert_eq!(invoice.payment.bic.as_deref(), Some("QQQQNL2X"));
    assert_eq!(invoice.payment.reference.as_deref(), Some("F-2026-0315"));
    assert_eq!(
        invoice.lines[0].name.as_deref(),
        Some("Entretien du jardin")
    );
    assert_eq!(invoice.lines[0].unit_price.as_deref(), Some("45.00"));
}

#[test]
fn a_ubl_credit_note_takes_its_tax_in_its_own_currency() {
    let note = read_invoice(&fixture("ubl-credit-note.xml")).unwrap();
    assert!(note.credit_note);
    assert_eq!(note.number.as_deref(), Some("GS-2026-0007"));
    assert_eq!(note.due_on.as_deref(), Some("2026-11-26"));
    assert_eq!(note.seller.name.as_deref(), Some("Funknetz Nord AG"));
    // The tax total in pounds comes first in the file; the invoice is in euros.
    assert_eq!(note.tax.as_deref(), Some("3.61"));
    assert_eq!(note.taxes.len(), 1);
    assert_eq!(note.due.as_deref(), Some("22.61"));
    assert_eq!(note.lines[0].quantity.as_deref(), Some("1"));
}

proptest! {
    #[test]
    fn any_bytes_are_answered_without_a_panic(bytes in proptest::collection::vec(any::<u8>(), 0..512)) {
        let _ = read_invoice(&bytes);
    }

    #[test]
    fn a_mangled_invoice_is_answered_without_a_panic(cut in 0usize..6000, byte in any::<u8>(), at in 0usize..6000) {
        let mut bytes = fixture("cii-en16931-invoice.xml");
        if at < bytes.len() {
            bytes[at] = byte;
        }
        bytes.truncate(cut.min(bytes.len()));
        let _ = read_invoice(&bytes);
    }
}
