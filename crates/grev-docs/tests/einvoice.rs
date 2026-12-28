//! E-invoices written as CII and read back: made-up invoices from a made-up German business,
//! each written, read again and compared whole, and what each format needs first.

use grev_docs::einvoice::{Need, Profile, needs, write};
use grev_docs::invoice::{
    Endpoint, Invoice, InvoiceLine, InvoiceSyntax, Party, Payment, TaxBreakdown,
};
use grev_docs::read_invoice;
use proptest::prelude::*;

fn text(value: &str) -> Option<String> {
    Some(value.to_owned())
}

/// A made-up seller: a design studio in a made-up German town.
fn seller() -> Party {
    Party {
        name: text("Lindenhof Gestaltung GmbH"),
        vat_id: text("DE000000000"),
        country: text("DE"),
        legal_id: text("HRB 00000, Amtsgericht Musterstadt"),
        tax_number: text("000/000/00000"),
        street: vec!["Lindenallee 12".to_owned(), "Hinterhaus".to_owned()],
        postcode: text("99999"),
        city: text("Musterstadt"),
        contact: text("Erika Beispiel"),
        phone: text("+49 0000 000000"),
        email: text("rechnung@lindenhof.example"),
        endpoint: Some(Endpoint {
            scheme: "EM".to_owned(),
            id: "rechnung@lindenhof.example".to_owned(),
        }),
        ..Party::default()
    }
}

/// A made-up public body, with a made-up Leitweg-ID to route to.
fn public_body() -> Party {
    Party {
        name: text("Stadt Musterhausen, Bauamt"),
        country: text("DE"),
        id: text("C-0042"),
        street: vec!["Rathausplatz 1".to_owned()],
        postcode: text("99998"),
        city: text("Musterhausen"),
        region: text("Musterland"),
        contact: text("Max Muster"),
        email: text("bauamt@musterhausen.example"),
        endpoint: Some(Endpoint {
            scheme: "0204".to_owned(),
            id: "991-00000-00".to_owned(),
        }),
        ..Party::default()
    }
}

/// An XRechnung for design work at two rates, with a discount on one line's price and a
/// period on another.
fn xrechnung() -> Invoice {
    Invoice {
        syntax: InvoiceSyntax::Cii,
        profile: text(Profile::Xrechnung.guideline()),
        process: Profile::Xrechnung.process().map(str::to_owned),
        credit_note: false,
        number: text("RE-2027-0001"),
        issued_on: text("2027-01-15"),
        due_on: text("2027-02-14"),
        delivered_on: text("2027-01-15"),
        currency: text("EUR"),
        buyer_reference: text("991-00000-00"),
        order_reference: text("B-77 & Co <Los 2>"),
        notes: vec![
            "Leistungszeitraum Januar 2027.".to_owned(),
            "Zweite Zeile\nmit Umbruch".to_owned(),
        ],
        seller: seller(),
        buyer: public_body(),
        lines_total: text("1025.00"),
        net: text("1025.00"),
        tax: text("183.75"),
        gross: text("1208.75"),
        due: text("1208.75"),
        taxes: vec![
            TaxBreakdown {
                category: text("S"),
                rate: text("19"),
                base: text("925.00"),
                amount: text("175.75"),
                ..TaxBreakdown::default()
            },
            TaxBreakdown {
                category: text("S"),
                rate: text("7"),
                base: text("100.00"),
                amount: text("7.00"),
                ..TaxBreakdown::default()
            },
        ],
        payment: Payment {
            iban: text("DE00000000000000000000"),
            bic: text("QQQQDEQQXXX"),
            reference: text("RE-2027-0001"),
            means: text("58"),
            terms: text(
                "#SKONTO#TAGE=10#PROZENT=2.00#\nBitte zahlen Sie 1.208,75 EUR bis zum 14. Februar 2027.",
            ),
        },
        lines: vec![
            InvoiceLine {
                id: text("1"),
                name: text("Entwurf, Stufe 1"),
                quantity: text("10"),
                unit: text("HUR"),
                unit_price: text("76.5"),
                gross_price: text("85"),
                price_discount: text("8.5"),
                net: text("765.00"),
                category: text("S"),
                rate: text("19"),
                period_from: text("2027-01-01"),
                period_to: text("2027-01-15"),
            },
            InvoiceLine {
                id: text("2"),
                name: text("Druckvorlage"),
                quantity: text("0.5"),
                unit: text("DAY"),
                unit_price: text("320"),
                net: text("160.00"),
                category: text("S"),
                rate: text("19"),
                ..InvoiceLine::default()
            },
            InvoiceLine {
                id: text("3"),
                name: text("Fachbuch"),
                quantity: text("2"),
                unit: text("H87"),
                unit_price: text("50"),
                net: text("100.00"),
                category: text("S"),
                rate: text("7"),
                ..InvoiceLine::default()
            },
        ],
        ..Invoice::default()
    }
}

/// A Factur-X credit note under the reverse charge, to a made-up firm in another EU country,
/// naming the invoice it corrects, with its tax also in the currency VAT is accounted in.
fn credit_note() -> Invoice {
    Invoice {
        syntax: InvoiceSyntax::Cii,
        profile: text(Profile::FacturX.guideline()),
        credit_note: true,
        number: text("GS-2027-0001"),
        issued_on: text("2027-02-01"),
        delivered_on: text("2027-01-20"),
        deliver_to: Some(Party {
            name: text("Bergblick Handel AG, Lager"),
            street: vec!["Lagerstrasse 1".to_owned()],
            postcode: text("9998"),
            city: text("Talheim"),
            country: text("AT"),
            ..Party::default()
        }),
        currency: text("CHF"),
        tax_currency: text("EUR"),
        preceding: text("RE-2027-0002"),
        preceding_on: text("2027-01-20"),
        seller: seller(),
        buyer: Party {
            name: text("Bergblick Handel AG"),
            vat_id: text("ATU00000000"),
            country: text("AT"),
            street: vec!["Talweg 3".to_owned()],
            postcode: text("9999"),
            city: text("Bergdorf"),
            ..Party::default()
        },
        lines_total: text("200.00"),
        net: text("200.00"),
        tax: text("0.00"),
        tax_in_tax_currency: text("0.00"),
        gross: text("200.00"),
        due: text("200.00"),
        taxes: vec![TaxBreakdown {
            category: text("AE"),
            rate: text("0"),
            base: text("200.00"),
            amount: text("0.00"),
            exemption_reason: text("Steuerschuldnerschaft des Leistungsempfängers"),
            exemption_code: text("VATEX-EU-AE"),
        }],
        payment: Payment {
            means: text("97"),
            terms: text("Wir verrechnen die Gutschrift mit Ihrer offenen Rechnung."),
            ..Payment::default()
        },
        lines: vec![InvoiceLine {
            id: text("1"),
            name: text("Rücknahme: Muster"),
            quantity: text("4"),
            unit: text("C62"),
            unit_price: text("50"),
            net: text("200.00"),
            category: text("AE"),
            rate: text("0"),
            ..InvoiceLine::default()
        }],
        ..Invoice::default()
    }
}

#[test]
fn an_xrechnung_is_read_back_exactly_as_written() {
    let invoice = xrechnung();
    let written = write(&invoice);
    assert_eq!(read_invoice(&written), Some(invoice));
}

#[test]
fn a_credit_note_is_read_back_exactly_as_written() {
    let note = credit_note();
    let written = write(&note);
    let text = String::from_utf8(written.clone()).unwrap();
    assert!(text.contains("<ram:TypeCode>381</ram:TypeCode>"));
    assert!(text.contains("<ram:TaxTotalAmount currencyID=\"EUR\">0.00</ram:TaxTotalAmount>"));
    assert!(text.contains("<qdt:DateTimeString format=\"102\">20270120</qdt:DateTimeString>"));
    assert_eq!(read_invoice(&written), Some(note));
}

#[test]
fn what_is_written_follows_the_schema_s_order() {
    let text = String::from_utf8(write(&xrechnung())).unwrap();
    let place = |element: &str| {
        text.find(element)
            .unwrap_or_else(|| panic!("{element} is missing"))
    };
    let order = [
        "<rsm:ExchangedDocumentContext>",
        "<ram:BusinessProcessSpecifiedDocumentContextParameter>",
        "<ram:GuidelineSpecifiedDocumentContextParameter>",
        "<rsm:ExchangedDocument>",
        "<ram:IncludedNote>",
        "<rsm:SupplyChainTradeTransaction>",
        "<ram:IncludedSupplyChainTradeLineItem>",
        "<ram:GrossPriceProductTradePrice>",
        "<ram:NetPriceProductTradePrice>",
        "<ram:BilledQuantity unitCode=\"HUR\">10</ram:BilledQuantity>",
        "<ram:BillingSpecifiedPeriod>",
        "<ram:ApplicableHeaderTradeAgreement>",
        "<ram:BuyerReference>",
        "<ram:SellerTradeParty>",
        "<ram:SpecifiedLegalOrganization>",
        "<ram:DefinedTradeContact>",
        "<ram:PostalTradeAddress>",
        "<ram:URIID schemeID=\"EM\">",
        "<ram:ID schemeID=\"VA\">",
        "<ram:ID schemeID=\"FC\">",
        "<ram:BuyerTradeParty>",
        "<ram:BuyerOrderReferencedDocument>",
        "<ram:ApplicableHeaderTradeDelivery>",
        "<ram:ApplicableHeaderTradeSettlement>",
        "<ram:PaymentReference>",
        "<ram:InvoiceCurrencyCode>",
        "<ram:SpecifiedTradeSettlementPaymentMeans>",
        "<ram:CalculatedAmount>175.75</ram:CalculatedAmount>",
        "<ram:SpecifiedTradePaymentTerms>",
        "<ram:SpecifiedTradeSettlementHeaderMonetarySummation>",
    ];
    for pair in order.windows(2) {
        assert!(
            place(pair[0]) < place(pair[1]),
            "{} comes after {}",
            pair[0],
            pair[1]
        );
    }
    // Text that means something to XML is escaped, and read back as it was.
    assert!(text.contains("B-77 &amp; Co &lt;Los 2&gt;"));
}

#[test]
fn an_xrechnung_needs_nothing_more() {
    assert_eq!(needs(&xrechnung(), Profile::Xrechnung), Vec::<Need>::new());
    assert_eq!(needs(&credit_note(), Profile::FacturX), Vec::<Need>::new());
}

#[test]
fn xrechnung_asks_for_more_than_factur_x() {
    let mut invoice = xrechnung();
    invoice.seller.contact = None;
    invoice.seller.phone = None;
    invoice.seller.postcode = None;
    invoice.buyer.endpoint = None;
    invoice.buyer_reference = None;
    invoice.payment.iban = None;
    invoice.lines[1].category = None;
    invoice.lines[1].rate = None;
    let codes = |profile| {
        needs(&invoice, profile)
            .iter()
            .map(Need::code)
            .collect::<Vec<_>>()
    };
    assert_eq!(
        codes(Profile::Xrechnung),
        [
            "seller_postcode",
            "seller_contact",
            "seller_phone",
            "seller_iban",
            "buyer_reference",
            "buyer_endpoint",
            "line_tax:2",
        ]
    );
    assert_eq!(codes(Profile::FacturX), ["line_tax:2"]);
}

#[test]
fn xrechnung_asks_for_an_account_only_where_money_is_to_be_paid_into_it() {
    let mut invoice = xrechnung();
    invoice.payment.iban = None;
    invoice.payment.bic = None;
    assert_eq!(needs(&invoice, Profile::Xrechnung), [Need::SellerIban]);
    // An invoice below nothing asks for no money: it is settled between the two.
    invoice.payment.means = text("97");
    assert_eq!(needs(&invoice, Profile::Xrechnung), []);
}

#[test]
fn a_currency_with_three_decimal_places_does_not_fit_the_standard() {
    // A yen has none and a cent two; a dinar's third place counts even where it is nought.
    for (due, fits) in [("1230", true), ("1230.00", true), ("1230.000", false)] {
        let mut invoice = xrechnung();
        invoice.due = text(due);
        let wanted: &[Need] = if fits {
            &[]
        } else {
            &[Need::TwoDecimalCurrency]
        };
        for profile in [Profile::Xrechnung, Profile::FacturX] {
            assert_eq!(needs(&invoice, profile), wanted, "{due}");
        }
    }
    assert_eq!(Need::TwoDecimalCurrency.code(), "two_decimal_currency");
}

#[test]
fn categories_ask_for_the_ids_and_reasons_their_rules_need() {
    let mut note = credit_note();
    note.buyer.vat_id = None;
    note.taxes[0].exemption_reason = None;
    note.taxes[0].exemption_code = None;
    note.seller.vat_id = None;
    note.seller.legal_id = None;
    let codes: Vec<String> = needs(&note, Profile::FacturX)
        .iter()
        .map(Need::code)
        .collect();
    // The tax number will do for a reverse charge, but nothing names the seller to the
    // buyer's systems without a VAT id or a registration.
    assert_eq!(
        codes,
        ["seller_identifier", "buyer_vat_id", "tax_reason:AE"]
    );

    let mut export = credit_note();
    export.lines[0].category = Some("K".to_owned());
    export.taxes[0].category = Some("K".to_owned());
    export.seller.vat_id = None;
    let codes: Vec<String> = needs(&export, Profile::FacturX)
        .iter()
        .map(Need::code)
        .collect();
    assert_eq!(codes, ["seller_vat_id"]);
}

fn words() -> impl Strategy<Value = String> {
    // Printable text, with what XML must escape, and no space at either end.
    "[A-Za-z0-9äöüß&<>\"'][A-Za-z0-9äöüß&<>\"' .,#/-]{0,30}[A-Za-z0-9&<>\"'äöüß]"
}

proptest! {
    #[test]
    fn any_words_are_read_back_as_written(
        name in words(),
        city in words(),
        note in words(),
        line in words(),
        reference in words(),
    ) {
        let mut invoice = xrechnung();
        invoice.seller.name = Some(name);
        invoice.buyer.city = Some(city);
        invoice.notes = vec![note];
        invoice.lines[0].name = Some(line);
        invoice.buyer_reference = Some(reference);
        let written = write(&invoice);
        prop_assert_eq!(read_invoice(&written), Some(invoice));
    }
}
