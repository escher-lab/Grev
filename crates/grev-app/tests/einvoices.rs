//! E-invoices: an issued invoice or credit note written as XRechnung or Factur-X, read back by
//! Grev's own reader, and what each format needs checked before a number is given. The printer
//! here is a stand-in that notes the data it was asked to attach. Every name, number and
//! figure is made up.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use grev_app::api::{
    AccountKind, AddressInput, BusinessDetailsInput, CancelInvoice, Command, CommandResult,
    ContactInput, CountryVat, CreateAccount, DocumentFormat, EditContact, InstallTaxPack,
    InvoiceFileQuery, InvoiceFormat, InvoiceKind, InvoiceLineInput, InvoicePage, InvoicePrint,
    InvoiceRef, InvoiceState, IssueInvoice, PaymentKind, PaymentShare, RecordPayment, SaveInvoice,
    SaveInvoiceFile, SaveTaxCode, SaveTaxRate, SaveTerms, SetPrice, TaxCodeInput, TaxRateInput,
    TaxRateValueInput, TermsInput, TermsKindView, VatLeftOut, VatLeftOutWhy,
};
use grev_app::{
    App, AppError, Environment, Identity, NewBook, Picture, PrintFailure, PrintReports,
};
use grev_docs::invoice::{Endpoint, Invoice};
use grev_domain::ErrorCode;
use jiff::Timestamp;
use uuid::Uuid;

const CITY: &str = "Stadt Musterhausen, Bauamt (erfunden)";
const FIRM: &str = "Nordlicht Handel AG (erfunden)";
const INCOME: &str = "Income:Other income";

#[derive(Default)]
struct TestEnvironment {
    ticks: AtomicU64,
}

impl Environment for TestEnvironment {
    fn now(&self) -> Timestamp {
        let tick = self.ticks.fetch_add(1, Ordering::Relaxed) + 1;
        Timestamp::from_second(1_800_000_000 + tick as i64).unwrap()
    }

    fn new_uuid(&self) -> Uuid {
        Uuid::from_u128(u128::from(self.ticks.fetch_add(1, Ordering::Relaxed) + 1))
    }
}

fn dispatch(app: &mut App, command: Command) -> Result<CommandResult, AppError> {
    Ok(app.dispatch(command)?.result)
}

fn contact(name: &str) -> ContactInput {
    ContactInput {
        name: name.into(),
        customer: true,
        supplier: false,
        employee: false,
        customer_number: String::new(),
        supplier_number: String::new(),
        employee_number: String::new(),
        contact: String::new(),
        email: String::new(),
        phone: String::new(),
        address: AddressInput::default(),
        delivery: AddressInput::default(),
        vat_id: String::new(),
        tax_number: String::new(),
        registration: String::new(),
        endpoint_scheme: String::new(),
        endpoint_id: String::new(),
        buyer_reference: String::new(),
        iban: String::new(),
        bic: String::new(),
        currency: String::new(),
        terms: String::new(),
        tax_code: String::new(),
        exempt_reason: String::new(),
        exempt_certificate: String::new(),
        exempt_until: String::new(),
        income_account: String::new(),
        expense_account: String::new(),
        card_account: String::new(),
        prices_include_tax: false,
        discount: String::new(),
        credit_limit: String::new(),
        language: String::new(),
        document_format: DocumentFormat::Pdf,
        notes: String::new(),
        active: true,
    }
}

fn address(lines: &str, postcode: &str, city: &str, country: &str) -> AddressInput {
    AddressInput {
        lines: lines.into(),
        postcode: postcode.into(),
        city: city.into(),
        region: String::new(),
        country: country.into(),
    }
}

/// A public body that takes XRechnung, with its Leitweg-ID as both its reference and where its
/// e-invoices go.
fn city() -> ContactInput {
    ContactInput {
        address: address("Rathausplatz 1", "54321", "Musterhausen", "DE"),
        endpoint_scheme: "0204".into(),
        endpoint_id: "991-00000-00".into(),
        buyer_reference: "991-00000-00".into(),
        language: "de".into(),
        document_format: DocumentFormat::Xrechnung,
        ..contact(CITY)
    }
}

/// A firm that takes Factur-X.
fn firm() -> ContactInput {
    ContactInput {
        address: address("Hafenstraße 9", "20095", "Hamburg", "DE"),
        email: "einkauf@example.com".into(),
        vat_id: "DE000000001".into(),
        language: "de".into(),
        document_format: DocumentFormat::FacturX,
        ..contact(FIRM)
    }
}

/// The details of a made-up German design studio: all an e-invoice asks of a seller.
fn details() -> BusinessDetailsInput {
    BusinessDetailsInput {
        name: "Lindenhof Gestaltung GmbH (erfunden)".into(),
        address: address("Lindenallee 7", "12345", "Musterstadt", "DE"),
        contact: "Mara Beispiel".into(),
        email: "rechnung@example.com".into(),
        phone: "+49 30 0000000".into(),
        vat_id: "DE000000000".into(),
        tax_number: "12/345/67890".into(),
        iban: "DE36 0000 0000 0000 0000 00".into(),
        bic: "TESTDEFFXXX".into(),
        language: "de".into(),
        receivable: "Assets:Accounts receivable".into(),
        payable: "Liabilities:Accounts payable".into(),
        ..BusinessDetailsInput::default()
    }
}

/// The studio's book, with the German VAT pack, a second code sharing 19% with the pack's own,
/// and terms with a discount.
fn atelier() -> App {
    let new = NewBook {
        name: "Atelier".into(),
        currency: "EUR".into(),
        chart: Some("household".to_owned()),
    };
    let identity = Identity {
        device_id: "device-a".into(),
        actor: "tester".into(),
    };
    let mut app = App::in_memory(&new, identity, Box::<TestEnvironment>::default()).unwrap();
    dispatch(&mut app, Command::SetBusinessDetails(details())).unwrap();
    dispatch(
        &mut app,
        Command::InstallTaxPack(InstallTaxPack {
            pack: "de".into(),
            choices: Vec::new(),
            sales_account: "Liabilities:VAT payable".into(),
            purchases_account: "Assets:Input VAT".into(),
            account_per_rate: false,
        }),
    )
    .unwrap();
    tax_code(&mut app, "DE19-B", &["DE-S"], "S");
    dispatch(
        &mut app,
        Command::SaveTerms(SaveTerms {
            id: None,
            terms: TermsInput {
                name: "Netto 14, 2 % in 7".into(),
                kind: TermsKindView::Days,
                due: 14,
                cutoff: 0,
                discount_days: 7,
                discount: "2".into(),
                active: true,
            },
        }),
    )
    .unwrap();
    for input in [city(), firm()] {
        dispatch(&mut app, Command::CreateContact(input)).unwrap();
    }
    app
}

fn tax_code(app: &mut App, code: &str, rates: &[&str], category: &str) {
    dispatch(
        app,
        Command::SaveTaxCode(SaveTaxCode {
            id: None,
            code: TaxCodeInput {
                code: code.into(),
                name: format!("{code} (made up)"),
                sales: true,
                purchases: true,
                recoverable: true,
                self_assessed: false,
                category: category.into(),
                exemption_code: String::new(),
                exemption_reason: String::new(),
                discount_lowers: false,
                notes: Default::default(),
                active: true,
                rates: rates.iter().map(|rate| (*rate).to_owned()).collect(),
            },
        }),
    )
    .unwrap();
}

fn line(
    description: &str,
    quantity: &str,
    price: &str,
    unit: &str,
    code: &str,
) -> InvoiceLineInput {
    InvoiceLineInput {
        description: description.into(),
        quantity: quantity.into(),
        price: price.into(),
        unit: unit.into(),
        account: INCOME.into(),
        tax_code: code.into(),
        ..InvoiceLineInput::default()
    }
}

fn draft(contact: &str, lines: Vec<InvoiceLineInput>) -> SaveInvoice {
    SaveInvoice {
        id: None,
        kind: InvoiceKind::Invoice,
        contact: contact.into(),
        date: Some("2027-03-01".into()),
        supply_date: None,
        due_date: None,
        currency: None,
        prices_include_tax: None,
        terms: None,
        their_number: String::new(),
        order_ref: String::new(),
        buyer_ref: String::new(),
        notes: String::new(),
        memo: String::new(),
        credits: None,
        lines,
        job: String::new(),
        costs: Vec::new(),
    }
}

fn save(app: &mut App, request: SaveInvoice) -> String {
    match dispatch(app, Command::SaveInvoice(Box::new(request))).unwrap() {
        CommandResult::InvoiceSaved(made) => made.id,
        other => panic!("expected a draft, got {other:?}"),
    }
}

fn issue(app: &mut App, id: &str) -> Result<String, AppError> {
    match dispatch(
        app,
        Command::IssueInvoice(IssueInvoice {
            id: id.into(),
            rate: None,
        }),
    )? {
        CommandResult::InvoiceIssued(issued) => Ok(issued.number),
        other => panic!("expected an issue, got {other:?}"),
    }
}

/// A document as a file of `format`: its name, its media type and its bytes.
fn file(app: &App, id: &str, format: InvoiceFormat) -> Result<(String, String, Vec<u8>), AppError> {
    let view = app.invoice_file(&InvoiceFileQuery {
        id: id.into(),
        format,
    })?;
    Ok((
        view.file_name,
        view.media_type,
        STANDARD.decode(view.content).unwrap(),
    ))
}

fn read(xml: &[u8]) -> Invoice {
    grev_docs::read_invoice(xml).expect("Grev's reader reads what Grev writes")
}

/// Sets every PDF as a few bytes naming its number, and notes the data each Factur-X was given.
#[derive(Default)]
struct StandIn {
    attached: Mutex<Vec<(InvoicePrint, Vec<u8>)>>,
}

impl PrintReports for StandIn {
    fn print(
        &self,
        _report: &grev_app::api::PrintedReport,
        _format: grev_app::api::FileFormat,
    ) -> Result<Vec<u8>, PrintFailure> {
        Err(PrintFailure::new("reports are not printed here"))
    }

    fn document(
        &self,
        print: &InvoicePrint,
        _template: Option<&str>,
        _logo: Option<&Picture>,
    ) -> Result<Vec<u8>, PrintFailure> {
        Ok(format!("%PDF-stand-in {}", print.number).into_bytes())
    }

    fn factur_x(
        &self,
        print: &InvoicePrint,
        _template: Option<&str>,
        _logo: Option<&Picture>,
        xml: &[u8],
    ) -> Result<Vec<u8>, PrintFailure> {
        self.attached
            .lock()
            .unwrap()
            .push((print.clone(), xml.to_vec()));
        Ok(format!("%PDF-stand-in factur-x {}", print.number).into_bytes())
    }
}

fn with_printer(app: &mut App) -> Arc<StandIn> {
    let printer = Arc::new(StandIn::default());
    app.set_printer(printer.clone());
    printer
}

#[test]
fn an_xrechnung_says_what_the_invoice_kept_and_reads_back_whole() {
    let mut app = atelier();
    // No printer: XRechnung is data alone.
    let mut request = draft(
        CITY,
        vec![
            line("Entwurf Plakat", "12", "85", "hour", "DE19"),
            line("Fachbuch", "2", "24.50", "", "DE7"),
            line("Druck", "500", "0.37", "piece", "DE19-B"),
        ],
    );
    request.terms = Some("Netto 14, 2 % in 7".into());
    let id = save(&mut app, request);
    let number = issue(&mut app, &id).unwrap();

    let (name, media, xml) = file(&app, &id, InvoiceFormat::Xrechnung).unwrap();
    assert_eq!(name, format!("{number}.xml"));
    assert_eq!(media, "application/xml");
    let invoice = read(&xml);
    assert_eq!(
        invoice.profile.as_deref(),
        Some("urn:cen.eu:en16931:2017#compliant#urn:xeinkauf.de:kosit:xrechnung_3.0")
    );
    assert_eq!(
        invoice.process.as_deref(),
        Some("urn:fdc:peppol.eu:2017:poacc:billing:01:1.0")
    );
    assert!(!invoice.credit_note);
    assert_eq!(invoice.number.as_deref(), Some(number.as_str()));
    assert_eq!(invoice.issued_on.as_deref(), Some("2027-03-01"));
    assert_eq!(invoice.due_on.as_deref(), Some("2027-03-15"));
    assert_eq!(invoice.currency.as_deref(), Some("EUR"));
    assert_eq!(invoice.buyer_reference.as_deref(), Some("991-00000-00"));

    // Both sides, as they were the day it was issued.
    assert_eq!(
        invoice.seller.name.as_deref(),
        Some("Lindenhof Gestaltung GmbH (erfunden)")
    );
    assert_eq!(invoice.seller.vat_id.as_deref(), Some("DE000000000"));
    assert_eq!(invoice.seller.tax_number.as_deref(), Some("12/345/67890"));
    assert_eq!(invoice.seller.street, ["Lindenallee 7"]);
    assert_eq!(invoice.seller.phone.as_deref(), Some("+49 30 0000000"));
    assert_eq!(
        invoice.seller.endpoint,
        Some(Endpoint {
            scheme: "EM".into(),
            id: "rechnung@example.com".into()
        })
    );
    assert_eq!(invoice.buyer.city.as_deref(), Some("Musterhausen"));
    assert_eq!(
        invoice.buyer.endpoint,
        Some(Endpoint {
            scheme: "0204".into(),
            id: "991-00000-00".into()
        })
    );

    // The two codes at 19% are one line of the breakdown.
    let taxes: Vec<(&str, &str, &str, &str)> = invoice
        .taxes
        .iter()
        .map(|tax| {
            (
                tax.category.as_deref().unwrap(),
                tax.rate.as_deref().unwrap(),
                tax.base.as_deref().unwrap(),
                tax.amount.as_deref().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        taxes,
        [
            ("S", "19", "1205.00", "228.95"),
            ("S", "7", "49.00", "3.43")
        ]
    );
    assert_eq!(invoice.net.as_deref(), Some("1254.00"));
    assert_eq!(invoice.tax.as_deref(), Some("232.38"));
    assert_eq!(invoice.gross.as_deref(), Some("1486.38"));
    assert_eq!(invoice.paid, None);
    assert_eq!(invoice.due.as_deref(), Some("1486.38"));

    // Each line with its unit, price and tax.
    let lines: Vec<(&str, &str, &str, &str, &str)> = invoice
        .lines
        .iter()
        .map(|line| {
            (
                line.quantity.as_deref().unwrap(),
                line.unit.as_deref().unwrap(),
                line.unit_price.as_deref().unwrap(),
                line.net.as_deref().unwrap(),
                line.rate.as_deref().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        lines,
        [
            ("12", "HUR", "85", "1020.00", "19"),
            ("2", "C62", "24.5", "49.00", "7"),
            ("500", "H87", "0.37", "185.00", "19")
        ]
    );

    // Paid into the business's account, with the discount as public bodies read one first.
    assert_eq!(invoice.payment.means.as_deref(), Some("58"));
    assert_eq!(
        invoice.payment.iban.as_deref(),
        Some("DE36000000000000000000")
    );
    assert_eq!(invoice.payment.reference.as_deref(), Some(number.as_str()));
    let terms = invoice.payment.terms.unwrap();
    assert!(
        terms.starts_with("#SKONTO#TAGE=7#PROZENT=2.00#\n"),
        "{terms}"
    );
}

#[test]
fn issuing_to_a_contact_who_takes_xrechnung_names_what_it_still_needs() {
    let mut app = atelier();
    let body = "Gemeinde Beispielhausen (erfunden)";
    let mut input = ContactInput {
        address: address("Marktplatz 3", "", "Beispielhausen", "DE"),
        document_format: DocumentFormat::Xrechnung,
        ..contact(body)
    };
    let made = match dispatch(&mut app, Command::CreateContact(input.clone())).unwrap() {
        CommandResult::ContactCreated(made) => made.id,
        other => panic!("expected a contact, got {other:?}"),
    };
    let id = save(
        &mut app,
        draft(body, vec![line("Beratung", "1", "100", "", "DE19")]),
    );

    let refused = issue(&mut app, &id).unwrap_err();
    assert_eq!(refused.code(), "einvoice.missing");
    let details = refused.report().details;
    assert_eq!(details["format"], "xrechnung");
    assert_eq!(details["kind"], "invoice");
    assert_eq!(
        details["fields"],
        "buyer_postcode,buyer_reference,buyer_endpoint"
    );
    // A draft can still be given everything.
    assert_eq!(details["kept"], "");
    // No number went to it.
    let page = app.invoice_view(&InvoiceRef { id: id.clone() }).unwrap();
    assert_eq!(page.state, InvoiceState::Draft);
    assert!(page.number.is_empty());

    // Given what it needs, it is issued.
    input.address.postcode = "54322".into();
    input.endpoint_scheme = "0204".into();
    input.endpoint_id = "991-00001-00".into();
    input.buyer_reference = "991-00001-00".into();
    dispatch(
        &mut app,
        Command::EditContact(EditContact {
            id: made,
            contact: input,
        }),
    )
    .unwrap();
    let mut again = draft(body, vec![line("Beratung", "1", "100", "", "DE19")]);
    again.id = Some(id.clone());
    save(&mut app, again);
    let number = issue(&mut app, &id).unwrap();
    let (_, _, xml) = file(&app, &id, InvoiceFormat::Xrechnung).unwrap();
    assert_eq!(read(&xml).number.as_deref(), Some(number.as_str()));
}

#[test]
fn an_issued_invoice_keeps_what_it_went_out_without() {
    let mut app = atelier();
    // A body sent PDFs: nothing an e-invoice needs is checked as its invoice is issued.
    let body = "Gemeinde Talblick (erfunden)";
    let mut input = ContactInput {
        address: address("Rathausplatz 1", "", "Talblick", "DE"),
        ..contact(body)
    };
    let made = match dispatch(&mut app, Command::CreateContact(input.clone())).unwrap() {
        CommandResult::ContactCreated(made) => made.id,
        other => panic!("expected a contact, got {other:?}"),
    };
    let id = save(
        &mut app,
        draft(body, vec![line("Beratung", "1", "100", "", "DE19")]),
    );
    issue(&mut app, &id).unwrap();

    // Asked for as XRechnung, it says what it went out without, and that only a new invoice
    // can carry it.
    let kept = "buyer_postcode,buyer_reference,buyer_endpoint";
    let refused = file(&app, &id, InvoiceFormat::Xrechnung).unwrap_err();
    assert_eq!(refused.code(), "einvoice.missing");
    let details = refused.report().details;
    assert_eq!(details["kind"], "invoice");
    assert_eq!(details["fields"], "");
    assert_eq!(details["kept"], kept);
    assert!(
        refused
            .to_string()
            .contains("cancel it and issue a new one"),
        "{refused}"
    );

    // Given now, the contact's details change what is issued after, not what went out.
    input.address.postcode = "54329".into();
    input.endpoint_scheme = "0204".into();
    input.endpoint_id = "991-00002-00".into();
    input.buyer_reference = "991-00002-00".into();
    dispatch(
        &mut app,
        Command::EditContact(EditContact {
            id: made,
            contact: input,
        }),
    )
    .unwrap();
    let again = file(&app, &id, InvoiceFormat::Xrechnung).unwrap_err();
    assert_eq!(again.report().details["kept"], kept);
    let next = save(
        &mut app,
        draft(body, vec![line("Beratung", "1", "100", "", "DE19")]),
    );
    let number = issue(&mut app, &next).unwrap();
    let (_, _, xml) = file(&app, &next, InvoiceFormat::Xrechnung).unwrap();
    assert_eq!(read(&xml).number.as_deref(), Some(number.as_str()));
}

#[test]
fn a_tax_code_an_e_invoice_cannot_carry_is_named() {
    let mut app = atelier();
    // A made-up sales tax, as US codes are: no e-invoice category.
    dispatch(
        &mut app,
        Command::SaveTaxRate(SaveTaxRate {
            id: None,
            rate: TaxRateInput {
                code: "ZZ-STATE".into(),
                name: "A made-up state".into(),
                sales_account: "Liabilities:VAT payable".into(),
                purchases_account: String::new(),
                active: true,
                values: vec![TaxRateValueInput {
                    id: None,
                    from: "2020-01-01".into(),
                    rate: "6.5".into(),
                    source: String::new(),
                }],
            },
        }),
    )
    .unwrap();
    tax_code(&mut app, "ZZ-SALES", &["ZZ-STATE"], "");
    let id = save(
        &mut app,
        draft(FIRM, vec![line("Beratung", "1", "100", "", "ZZ-SALES")]),
    );
    let refused = issue(&mut app, &id).unwrap_err();
    assert_eq!(refused.code(), "einvoice.tax_code");
    let details = refused.report().details;
    assert_eq!(details["code"], "ZZ-SALES");
    assert_eq!(details["why"], "category");

    // Reverse charge asks for the buyer's VAT id; a buyer with one is invoiced without tax.
    let plain = "Ohne Nummer GmbH (erfunden)";
    dispatch(
        &mut app,
        Command::CreateContact(ContactInput {
            address: address("Am Hang 2", "80331", "München", "DE"),
            document_format: DocumentFormat::FacturX,
            ..contact(plain)
        }),
    )
    .unwrap();
    let id = save(
        &mut app,
        draft(plain, vec![line("Montage", "1", "900", "", "DE-RC")]),
    );
    let refused = issue(&mut app, &id).unwrap_err();
    assert_eq!(refused.code(), "einvoice.missing");
    assert_eq!(refused.report().details["fields"], "buyer_vat_id");
}

#[test]
fn a_factur_x_is_the_paper_with_its_data_attached() {
    let mut app = atelier();
    let printer = with_printer(&mut app);
    let mut request = draft(
        FIRM,
        vec![
            line("Montage", "1", "900", "", "DE-RC"),
            line("Anfahrt", "1", "60", "", "DE-RC"),
        ],
    );
    request.notes = "Vielen Dank für Ihren Auftrag.".into();
    request.terms = Some("Netto 14, 2 % in 7".into());
    let id = save(&mut app, request);
    let number = issue(&mut app, &id).unwrap();

    let (name, media, bytes) = file(&app, &id, InvoiceFormat::FacturX).unwrap();
    assert_eq!(name, format!("{number}.pdf"));
    assert_eq!(media, "application/pdf");
    assert_eq!(
        bytes,
        format!("%PDF-stand-in factur-x {number}").into_bytes()
    );

    let (print, xml) = printer.attached.lock().unwrap().last().cloned().unwrap();
    assert_eq!(print.number, number);
    let invoice = read(&xml);
    assert_eq!(invoice.profile.as_deref(), Some("urn:cen.eu:en16931:2017"));
    assert_eq!(invoice.process, None);
    // The paper's words are the data's: its notes, and how to pay, with no discount line,
    // which only XRechnung writes.
    assert_eq!(invoice.notes, print.notes);
    assert_eq!(invoice.payment.terms, Some(print.payment.join("\n")));
    // Reverse charge: no tax, the reason given, both VAT ids named.
    assert_eq!(invoice.taxes.len(), 1);
    let tax = &invoice.taxes[0];
    assert_eq!(tax.category.as_deref(), Some("AE"));
    assert_eq!(tax.rate.as_deref(), Some("0"));
    assert_eq!(tax.base.as_deref(), Some("960.00"));
    assert_eq!(tax.amount.as_deref(), Some("0.00"));
    assert_eq!(tax.exemption_code.as_deref(), Some("VATEX-EU-AE"));
    assert!(tax.exemption_reason.is_some());
    assert_eq!(invoice.buyer.vat_id.as_deref(), Some("DE000000001"));
    assert_eq!(invoice.due.as_deref(), Some("960.00"));

    // Saved to send, the Factur-X is the copy kept.
    match dispatch(
        &mut app,
        Command::SaveInvoiceFile(SaveInvoiceFile {
            id: id.clone(),
            format: InvoiceFormat::FacturX,
        }),
    )
    .unwrap()
    {
        CommandResult::InvoiceFileSaved(saved) => {
            assert_eq!(saved.file_name, format!("{number}.pdf"));
            assert_eq!(saved.media_type, "application/pdf");
        }
        other => panic!("expected a file saved, got {other:?}"),
    }
}

#[test]
fn a_credit_note_is_written_as_one_naming_what_it_credits() {
    let mut app = atelier();
    let id = save(
        &mut app,
        draft(CITY, vec![line("Beratung", "2", "150", "hour", "DE19")]),
    );
    let number = issue(&mut app, &id).unwrap();
    let credit = match dispatch(
        &mut app,
        Command::CancelInvoice(CancelInvoice {
            id: id.clone(),
            date: Some("2027-03-05".into()),
        }),
    )
    .unwrap()
    {
        CommandResult::InvoiceCancelled(issued) => issued.id,
        other => panic!("expected a cancellation, got {other:?}"),
    };

    let (_, _, xml) = file(&app, &credit, InvoiceFormat::Xrechnung).unwrap();
    let invoice = read(&xml);
    assert!(invoice.credit_note);
    assert_eq!(invoice.preceding.as_deref(), Some(number.as_str()));
    assert_eq!(invoice.preceding_on.as_deref(), Some("2027-03-01"));
    assert_eq!(invoice.payment.means.as_deref(), Some("97"));
    // A credit note's figures are its own, not negative.
    assert_eq!(invoice.net.as_deref(), Some("300.00"));
    assert_eq!(invoice.tax.as_deref(), Some("57.00"));
    assert_eq!(invoice.due.as_deref(), Some("357.00"));
    // The invoice it cancelled, now settled by it, says so.
    let (_, _, xml) = file(&app, &id, InvoiceFormat::Xrechnung).unwrap();
    let cancelled = read(&xml);
    assert_eq!(cancelled.paid.as_deref(), Some("357.00"));
    assert_eq!(cancelled.due.as_deref(), Some("0.00"));
}

#[test]
fn a_credit_note_names_the_day_of_the_supply_it_credits() {
    let mut app = atelier();
    let mut request = draft(CITY, vec![line("Beratung", "2", "150", "hour", "DE19")]);
    request.supply_date = Some("2027-02-20".into());
    let id = save(&mut app, request);
    issue(&mut app, &id).unwrap();
    let supplied = |app: &App, id: &str| {
        let (_, _, xml) = file(app, id, InvoiceFormat::Xrechnung).unwrap();
        read(&xml).delivered_on
    };
    assert_eq!(supplied(&app, &id).as_deref(), Some("2027-02-20"));

    // Half of it credited twice: once naming no day, and once with a day of its own.
    for (typed, day) in [(None, "2027-02-20"), (Some("2027-03-04"), "2027-03-04")] {
        let mut credit = draft(CITY, vec![line("Beratung", "1", "150", "hour", "DE19")]);
        credit.kind = InvoiceKind::CreditNote;
        credit.date = Some("2027-03-05".into());
        credit.supply_date = typed.map(Into::into);
        credit.credits = Some(id.clone());
        let credit = save(&mut app, credit);
        issue(&mut app, &credit).unwrap();
        assert_eq!(supplied(&app, &credit).as_deref(), Some(day));
    }

    // One cancelled in another month: the credit note names the day of the work all the same.
    let mut request = draft(CITY, vec![line("Beratung", "2", "150", "hour", "DE19")]);
    request.supply_date = Some("2027-02-20".into());
    let id = save(&mut app, request);
    issue(&mut app, &id).unwrap();
    let cancelled = dispatch(
        &mut app,
        Command::CancelInvoice(CancelInvoice {
            id,
            date: Some("2027-04-02".into()),
        }),
    )
    .unwrap();
    let CommandResult::InvoiceCancelled(whole) = cancelled else {
        panic!("expected a cancellation, got {cancelled:?}");
    };
    assert_eq!(supplied(&app, &whole.id).as_deref(), Some("2027-02-20"));
}

#[test]
fn an_invoice_below_nothing_says_how_much_the_seller_owes() {
    let mut app = atelier();
    let printer = with_printer(&mut app);
    for (contact, format) in [
        (CITY, InvoiceFormat::Xrechnung),
        (FIRM, InvoiceFormat::FacturX),
    ] {
        // An hour's work, less a deposit that was more, on terms with a discount.
        let mut request = draft(
            contact,
            vec![
                line("Beratung", "1", "100", "hour", "DE19"),
                line("Anzahlung", "-1", "500", "", "DE19"),
            ],
        );
        request.terms = Some("Netto 14, 2 % in 7".into());
        let id = save(&mut app, request);
        issue(&mut app, &id).unwrap();
        let written = |app: &App| {
            let (_, _, bytes) = file(app, &id, format).unwrap();
            match format {
                InvoiceFormat::FacturX => read(&printer.attached.lock().unwrap().last().unwrap().1),
                _ => read(&bytes),
            }
        };

        let invoice = written(&app);
        assert!(!invoice.credit_note);
        let figures = |invoice: &Invoice| {
            [
                &invoice.net,
                &invoice.tax,
                &invoice.gross,
                &invoice.paid,
                &invoice.due,
            ]
            .map(|figure| figure.clone().unwrap_or_default())
        };
        assert_eq!(
            figures(&invoice),
            ["-400.00", "-76.00", "-476.00", "", "-476.00"]
        );
        let deposit = &invoice.lines[1];
        assert_eq!(
            [&deposit.quantity, &deposit.unit_price, &deposit.net]
                .map(|figure| figure.as_deref().unwrap_or_default()),
            ["-1", "500", "-500.00"]
        );
        // Nothing is asked for, so there is no day to pay by, no account to pay into and no
        // discount: it is settled between the two, as a credit note is.
        assert_eq!(invoice.due_on, None);
        assert_eq!(invoice.payment.means.as_deref(), Some("97"));
        assert_eq!(
            (&invoice.payment.iban, &invoice.payment.bic),
            (&None, &None)
        );
        assert_eq!(
            invoice.payment.terms.as_deref(),
            Some("Wir schulden Ihnen 476,00 EUR.")
        );

        // Part of it paid back: as much paid, below nothing, and the rest due the same way.
        let item = app
            .invoice_view(&InvoiceRef { id: id.clone() })
            .unwrap()
            .transaction
            .unwrap();
        dispatch(
            &mut app,
            Command::RecordPayment(Box::new(RecordPayment {
                contact: contact.into(),
                kind: PaymentKind::RefundToThem,
                date: "2027-03-02".into(),
                account: "Assets:Checking".into(),
                amount: "76".into(),
                owed_account: None,
                shares: vec![PaymentShare {
                    item,
                    amount: "76".into(),
                    discount: String::new(),
                }],
                write_off: String::new(),
                rate: None,
                number: String::new(),
                description: String::new(),
                line: None,
            })),
        )
        .unwrap();
        assert_eq!(
            figures(&written(&app)),
            ["-400.00", "-76.00", "-476.00", "-76.00", "-400.00"]
        );
    }
}

#[test]
fn what_tiny_prices_leave_over_puts_no_price_below_nothing() {
    let mut app = atelier();
    // Ten copies at three cents each, tax included, a line apiece. Each is worth 0.03 without
    // its tax and all of them 0.25, and the five cents too many come off five of them.
    let mut request = draft(CITY, vec![line("Kopie", "1", "0.03", "", "DE19"); 10]);
    request.prices_include_tax = Some(true);
    let id = save(&mut app, request);
    issue(&mut app, &id).unwrap();
    let (_, _, xml) = file(&app, &id, InvoiceFormat::Xrechnung).unwrap();
    let invoice = read(&xml);
    assert_eq!(
        [&invoice.net, &invoice.tax, &invoice.gross]
            .map(|figure| figure.as_deref().unwrap_or_default()),
        ["0.25", "0.05", "0.30"]
    );
    let lines: Vec<_> = invoice
        .lines
        .iter()
        .map(|line| {
            [&line.quantity, &line.unit_price, &line.net]
                .map(|figure| figure.as_deref().unwrap_or_default())
        })
        .collect();
    assert_eq!(lines[..5], [["1", "0.03", "0.03"]; 5]);
    assert_eq!(lines[5..], [["1", "0.02", "0.02"]; 5]);
}

#[test]
fn a_sale_outside_vat_gives_xrechnung_a_rate_of_nothing() {
    let mut app = atelier();
    let printer = with_printer(&mut app);
    // Outside the scope of VAT the seller's VAT id may not be shown, so its registration says
    // who it is.
    dispatch(
        &mut app,
        Command::SetBusinessDetails(BusinessDetailsInput {
            registration: "HRB 00000 Musterstadt".into(),
            ..details()
        }),
    )
    .unwrap();
    dispatch(
        &mut app,
        Command::SaveTaxCode(SaveTaxCode {
            id: None,
            code: TaxCodeInput {
                code: "AUSSER".into(),
                name: "Nicht steuerbar".into(),
                sales: true,
                purchases: false,
                recoverable: false,
                self_assessed: false,
                category: "O".into(),
                exemption_code: "VATEX-EU-O".into(),
                exemption_reason: "Nicht steuerbar".into(),
                discount_lowers: false,
                notes: Default::default(),
                active: true,
                rates: Vec::new(),
            },
        }),
    )
    .unwrap();
    for (quantity, due) in [("1", "300.00"), ("-1", "-300.00")] {
        let damages = line("Schadenersatz", quantity, "300", "", "AUSSER");
        let id = save(&mut app, draft(CITY, vec![damages]));
        issue(&mut app, &id).unwrap();
        let (_, _, xml) = file(&app, &id, InvoiceFormat::Xrechnung).unwrap();
        file(&app, &id, InvoiceFormat::FacturX).unwrap();
        let attached = printer.attached.lock().unwrap().last().unwrap().1.clone();
        // XRechnung wants the tax's rate even so (BR-DE-14), which the standard has left out.
        // No line has one in either (BR-O-05).
        for (xml, rate) in [(xml, Some("0")), (attached, None)] {
            let invoice = read(&xml);
            assert_eq!(invoice.due.as_deref(), Some(due));
            assert_eq!(invoice.seller.vat_id, None);
            assert_eq!(invoice.taxes.len(), 1);
            let (tax, line) = (&invoice.taxes[0], &invoice.lines[0]);
            assert_eq!(
                (tax.category.as_deref(), tax.rate.as_deref()),
                (Some("O"), rate)
            );
            assert_eq!(
                (line.category.as_deref(), line.rate.as_deref()),
                (Some("O"), None)
            );
        }
    }
}

#[test]
fn a_draft_has_no_e_invoice() {
    let mut app = atelier();
    with_printer(&mut app);
    let id = save(
        &mut app,
        draft(FIRM, vec![line("Beratung", "1", "100", "", "DE19")]),
    );
    for format in [InvoiceFormat::FacturX, InvoiceFormat::Xrechnung] {
        let refused = file(&app, &id, format).unwrap_err();
        assert_eq!(refused.code(), "invoice.not_issued");
    }
    // The paper of a draft is still there to look at.
    let (_, media, _) = file(&app, &id, InvoiceFormat::Pdf).unwrap();
    assert_eq!(media, "application/pdf");
}

const AUSTRIA: &str = "Alpenblick Druck GmbH (erfunden)";
const SWISS: &str = "Seeblick Verlag AG (erfunden)";

#[test]
fn every_german_sales_code_is_written_in_its_category_and_reads_back() {
    let mut app = atelier();
    with_printer(&mut app);
    // A firm in another EU country, whose goods go to a warehouse of its own, and one outside
    // the EU.
    dispatch(
        &mut app,
        Command::CreateContact(ContactInput {
            address: address("Bergstrasse 3", "6020", "Innsbruck", "AT"),
            delivery: address("Lagerweg 5", "6060", "Hall in Tirol", "AT"),
            vat_id: "ATU00000000".into(),
            email: "einkauf@example.org".into(),
            ..contact(AUSTRIA)
        }),
    )
    .unwrap();
    dispatch(
        &mut app,
        Command::CreateContact(ContactInput {
            address: address("Seestrasse 4", "8001", "Zuerich", "CH"),
            email: "buchhaltung@example.net".into(),
            ..contact(SWISS)
        }),
    )
    .unwrap();

    for (code, to, category, rate) in [
        ("DE19", FIRM, "S", "19"),
        ("DE7", FIRM, "S", "7"),
        ("DE0", FIRM, "Z", "0"),
        ("DE-EX", FIRM, "E", "0"),
        ("DE-RC", FIRM, "AE", "0"),
        ("DE-EU", AUSTRIA, "K", "0"),
        ("DE-EXPORT", SWISS, "G", "0"),
        ("DE-KU", FIRM, "E", "0"),
    ] {
        let mut request = draft(to, vec![line("Ware", "2", "50", "piece", code)]);
        // XRechnung asks for the buyer's reference.
        request.buyer_ref = "KST-4711".into();
        let id = save(&mut app, request);
        issue(&mut app, &id).unwrap();
        // Each format is read back by Grev's own reader before it is given out.
        file(&app, &id, InvoiceFormat::FacturX).unwrap();
        let (_, _, xml) = file(&app, &id, InvoiceFormat::Xrechnung).unwrap();
        let invoice = read(&xml);

        assert_eq!(invoice.taxes.len(), 1, "{code}");
        let tax = &invoice.taxes[0];
        assert_eq!(tax.category.as_deref(), Some(category), "{code}");
        assert_eq!(
            tax.rate.as_deref().map(|rate| rate.trim_end_matches(".00")),
            Some(rate),
            "{code}"
        );
        assert_eq!(
            invoice.lines[0].category.as_deref(),
            Some(category),
            "{code}"
        );
        // What is not taxed says why.
        assert_eq!(
            tax.exemption_reason.is_some(),
            !["S", "Z"].contains(&category),
            "{code}"
        );
        if category == "K" {
            assert_eq!(
                tax.exemption_reason.as_deref(),
                Some("Steuerfreie innergemeinschaftliche Lieferung")
            );
            // Goods to another EU country name where they went, by the contact's delivery
            // address.
            let place = invoice.deliver_to.expect("where the goods went");
            assert_eq!(place.name.as_deref(), Some(AUSTRIA));
            assert_eq!(place.street, ["Lagerweg 5"]);
            assert_eq!(place.postcode.as_deref(), Some("6060"));
            assert_eq!(place.city.as_deref(), Some("Hall in Tirol"));
            assert_eq!(place.country.as_deref(), Some("AT"));
            assert_eq!(place.vat_id, None);
            assert_eq!(invoice.buyer.vat_id.as_deref(), Some("ATU00000000"));
        } else {
            assert_eq!(invoice.deliver_to, None, "{code}");
        }
    }
}

const VAT: &str = "Liabilities:VAT payable";
const OCEAN: &str = "Harbor Lane Prints Inc. (made up)";

/// A made-up studio in a book of the currency given, with the German VAT pack and what it
/// charges kept where it is told, and three customers: the city, the firm, and one who reads
/// English.
fn studio_in(currency: &str, account_per_rate: bool) -> App {
    let new = NewBook {
        name: "Studio".into(),
        currency: currency.into(),
        chart: Some("household".to_owned()),
    };
    let identity = Identity {
        device_id: "device-a".into(),
        actor: "tester".into(),
    };
    let mut app = App::in_memory(&new, identity, Box::<TestEnvironment>::default()).unwrap();
    dispatch(&mut app, Command::SetBusinessDetails(details())).unwrap();
    dispatch(
        &mut app,
        Command::InstallTaxPack(InstallTaxPack {
            pack: "de".into(),
            choices: Vec::new(),
            sales_account: VAT.into(),
            purchases_account: "Assets:Input VAT".into(),
            account_per_rate,
        }),
    )
    .unwrap();
    let ocean = ContactInput {
        address: address("1 Example Pier", "10115", "Berlin", "DE"),
        email: "bills@example.net".into(),
        buyer_reference: "HL-7".into(),
        language: "en".into(),
        ..contact(OCEAN)
    };
    for input in [city(), firm(), ocean] {
        dispatch(&mut app, Command::CreateContact(input)).unwrap();
    }
    app
}

fn draft_in(currency: &str, contact: &str, lines: Vec<InvoiceLineInput>) -> SaveInvoice {
    SaveInvoice {
        currency: Some(currency.into()),
        // XRechnung asks for it.
        buyer_ref: "KST-4711".into(),
        ..draft(contact, lines)
    }
}

fn issue_at(app: &mut App, id: &str, rate: &str) -> String {
    let request = IssueInvoice {
        id: id.into(),
        rate: Some(rate.into()),
    };
    match dispatch(app, Command::IssueInvoice(request)).unwrap() {
        CommandResult::InvoiceIssued(issued) => issued.number,
        other => panic!("expected an issue, got {other:?}"),
    }
}

fn page(app: &App, id: &str) -> InvoicePage {
    app.invoice_view(&InvoiceRef { id: id.into() }).unwrap()
}

/// Both e-invoices of a document, as Grev reads them back.
fn both(app: &App, printer: &StandIn, id: &str) -> [Invoice; 2] {
    let (_, _, xml) = file(app, id, InvoiceFormat::Xrechnung).unwrap();
    file(app, id, InvoiceFormat::FacturX).unwrap();
    let attached = printer.attached.lock().unwrap().last().unwrap().1.clone();
    [read(&xml), read(&attached)]
}

/// The last of the figures under a document's lines on paper, as `label: value`.
fn last_figure(app: &App, printer: &StandIn, id: &str) -> String {
    file(app, id, InvoiceFormat::FacturX).unwrap();
    let print = printer.attached.lock().unwrap().last().unwrap().0.clone();
    let last = print.totals.last().unwrap();
    assert!(!last.strong || last.label == "Total" || last.label.starts_with("Gesamt"));
    format!("{}: {}", last.label, last.value)
}

/// What a document posted to the accounts given, in their own currency, as whole cents: what
/// was charged is above nought.
fn posted(app: &App, id: &str, accounts: &[&str]) -> i64 {
    let transaction = page(app, id).transaction.expect("an issued document");
    app.transaction_view(&transaction)
        .unwrap()
        .splits
        .iter()
        .filter(|split| accounts.contains(&split.account_path.as_str()))
        .map(|split| -split.quantity.replace('.', "").parse::<i64>().unwrap())
        .sum()
}

/// What an issued document says of its VAT in the country's currency, having checked that its
/// page, its paper, both its e-invoices and the book give one figure: the currency, the figure,
/// and what the paper says.
fn agreed(app: &App, printer: &StandIn, id: &str, accounts: &[&str]) -> (String, String, String) {
    let view = page(app, id);
    let Some(CountryVat::Stated(vat)) = view.country_vat else {
        panic!("expected its VAT to be given, got {:?}", view.country_vat);
    };
    let sign = if view.kind == InvoiceKind::CreditNote {
        -1
    } else {
        1
    };
    assert_eq!(
        vat.amount.replace('.', "").parse::<i64>().unwrap(),
        sign * posted(app, id, accounts),
        "the page and the book"
    );
    for invoice in both(app, printer, id) {
        assert_eq!(
            invoice.currency.as_deref(),
            Some(view.currency.code.as_str())
        );
        assert_eq!(
            invoice.tax_currency.as_deref(),
            Some(vat.currency.code.as_str())
        );
        assert_eq!(
            invoice.tax_in_tax_currency.as_deref(),
            Some(vat.amount.as_str())
        );
    }
    (vat.currency.code, vat.amount, last_figure(app, printer, id))
}

fn agreed_as(code: &str, amount: &str, paper: &str) -> (String, String, String) {
    (code.to_owned(), amount.to_owned(), paper.to_owned())
}

/// Checks that a document gives its VAT in no other currency than its own, on its paper or in
/// either of its e-invoices.
fn gives_none(app: &App, printer: &StandIn, id: &str) {
    for invoice in both(app, printer, id) {
        assert_eq!(invoice.tax_currency, None);
        assert_eq!(invoice.tax_in_tax_currency, None);
    }
    let last = last_figure(app, printer, id);
    assert!(
        last.starts_with("Total: ") || last.starts_with("Gesamt"),
        "{last}"
    );
}

fn left_out(why: VatLeftOutWhy, currency: &str, kept_in: &str) -> Option<CountryVat> {
    Some(CountryVat::LeftOut(VatLeftOut {
        currency: currency.into(),
        kept_in: kept_in.into(),
        why,
    }))
}

#[test]
fn an_invoice_in_another_currency_gives_its_vat_as_it_was_posted() {
    // At two rates of tax. Each turned into euros by itself would be 58.42 and 2.15, a cent more
    // than the two together: what the book holds decides, and it depends on where they are kept.
    let lines = || {
        vec![
            line("Entwurf", "1", "333.33", "piece", "DE19"),
            line("Fachbuch", "1", "33.33", "piece", "DE7"),
        ]
    };
    let mut app = studio_in("EUR", false);
    let printer = with_printer(&mut app);
    let id = save(&mut app, draft_in("USD", FIRM, lines()));
    // With no rate for the day, there is no figure yet, and the page says what is missing.
    let view = page(&app, &id);
    assert_eq!(view.country_vat, None);
    assert_eq!(view.problems.len(), 1);

    // At the rate typed, the drawer that issues it says what the document will.
    let preview = app
        .invoice_preview(&IssueInvoice {
            id: id.clone(),
            rate: Some("0.9224".into()),
        })
        .unwrap();
    assert_eq!(preview.problem, None);
    issue_at(&mut app, &id, "0.9224");
    assert_eq!(page(&app, &id).country_vat, preview.country_vat);
    assert_eq!(
        agreed(&app, &printer, &id, &[VAT]),
        agreed_as(
            "EUR",
            "60.56",
            "USt. in EUR, Kurs 1 USD = 0,9224 EUR: 60,56 EUR"
        )
    );
    // Its other figures are in its own currency, as they were.
    let [xrechnung, _] = both(&app, &printer, &id);
    assert_eq!(xrechnung.tax.as_deref(), Some("65.66"));
    assert_eq!(xrechnung.gross.as_deref(), Some("432.32"));

    // The same with an account for each rate.
    let mut app = studio_in("EUR", true);
    let printer = with_printer(&mut app);
    let id = save(&mut app, draft_in("USD", OCEAN, lines()));
    issue_at(&mut app, &id, "0.9224");
    let transaction = page(&app, &id).transaction.unwrap();
    let accounts: Vec<String> = app
        .transaction_view(&transaction)
        .unwrap()
        .splits
        .into_iter()
        .map(|split| split.account_path)
        .filter(|path| path.starts_with(VAT))
        .collect();
    assert_eq!(accounts.len(), 2);
    let accounts: Vec<&str> = accounts.iter().map(String::as_str).collect();
    assert_eq!(
        agreed(&app, &printer, &id, &accounts),
        agreed_as(
            "EUR",
            "60.57",
            "VAT in EUR, at USD 1 = EUR 0.9224: EUR 60.57"
        )
    );
    assert!(app.verify_view().unwrap().healthy);
}

#[test]
fn a_currency_with_three_decimal_places_goes_out_on_paper_alone() {
    let mut app = studio_in("EUR", false);
    let printer = with_printer(&mut app);
    let lines = || vec![line("Entwurf", "1", "37.035", "piece", "DE19")];

    // For a customer who takes e-invoices, the drawer says so and no number is given.
    let id = save(&mut app, draft_in("KWD", FIRM, lines()));
    let asked = IssueInvoice {
        id: id.clone(),
        rate: Some("2.9876".into()),
    };
    let refused = dispatch(&mut app, Command::IssueInvoice(asked.clone())).unwrap_err();
    assert_eq!(refused.code(), "einvoice.missing");
    assert_eq!(refused.report().details["fields"], "two_decimal_currency");
    let preview = app.invoice_preview(&asked).unwrap();
    assert_eq!(preview.problem, Some(refused.report()));
    assert_eq!(page(&app, &id).state, InvoiceState::Draft);

    // One who takes PDFs gets theirs, with its VAT in euros to the cent, and it is written
    // neither way as an e-invoice.
    let id = save(&mut app, draft_in("KWD", OCEAN, lines()));
    issue_at(&mut app, &id, "2.9876");
    let Some(CountryVat::Stated(vat)) = page(&app, &id).country_vat else {
        panic!("expected its VAT in euros");
    };
    // 19% of 37.035 is 7.037 dinars.
    assert_eq!(vat.amount, "21.02");
    assert_eq!(posted(&app, &id, &[VAT]), 2102);
    let (name, _, _) = file(&app, &id, InvoiceFormat::Pdf).unwrap();
    assert!(name.ends_with(".pdf"), "{name}");
    for format in [InvoiceFormat::FacturX, InvoiceFormat::Xrechnung] {
        let refused = file(&app, &id, format).unwrap_err();
        assert_eq!(refused.code(), "einvoice.missing");
        assert_eq!(refused.report().details["kept"], "two_decimal_currency");
    }
    assert!(printer.attached.lock().unwrap().is_empty());
}

#[test]
fn a_draft_gives_its_vat_at_the_price_list_s_rate_the_way_round_it_is_listed() {
    let mut app = studio_in("EUR", false);
    let printer = with_printer(&mut app);
    // As the European Central Bank gives it: what one euro is worth.
    dispatch(
        &mut app,
        Command::SetPrice(SetPrice {
            commodity: "EUR".into(),
            currency: Some("USD".into()),
            date: "2027-02-26".into(),
            price: "1.0841".into(),
            replaces: None,
        }),
    )
    .unwrap();
    let id = save(
        &mut app,
        draft_in("USD", OCEAN, vec![line("Design", "1", "1000", "", "DE19")]),
    );
    let before = page(&app, &id);
    assert!(before.problems.is_empty());
    issue(&mut app, &id).unwrap();
    assert_eq!(page(&app, &id).country_vat, before.country_vat);
    assert_eq!(
        agreed(&app, &printer, &id, &[VAT]),
        agreed_as(
            "EUR",
            "175.26",
            "VAT in EUR, at EUR 1 = USD 1.0841: EUR 175.26"
        )
    );
}

#[test]
fn credits_and_invoices_below_nothing_give_their_vat_with_the_sign_of_their_figures() {
    let mut app = studio_in("EUR", false);
    let printer = with_printer(&mut app);
    let id = save(
        &mut app,
        draft_in(
            "USD",
            CITY,
            vec![line("Entwurf", "1", "500", "piece", "DE19")],
        ),
    );
    issue_at(&mut app, &id, "0.9");
    let invoiced = agreed(&app, &printer, &id, &[VAT]);
    assert_eq!(invoiced.1, "85.50");

    // Cancelled, the credit note gives back what the invoice took, and its figures are its own.
    let credit = match dispatch(
        &mut app,
        Command::CancelInvoice(CancelInvoice {
            id,
            date: Some("2027-03-05".into()),
        }),
    )
    .unwrap()
    {
        CommandResult::InvoiceCancelled(issued) => issued.id,
        other => panic!("expected a cancellation, got {other:?}"),
    };
    assert_eq!(agreed(&app, &printer, &credit, &[VAT]), invoiced);

    // Less a deposit that came to more, an invoice gives VAT back too, and says so.
    let id = save(
        &mut app,
        draft_in(
            "USD",
            CITY,
            vec![
                line("Entwurf", "1", "100", "piece", "DE19"),
                line("Anzahlung", "-1", "600", "piece", "DE19"),
            ],
        ),
    );
    issue_at(&mut app, &id, "0.9");
    assert_eq!(
        agreed(&app, &printer, &id, &[VAT]),
        agreed_as(
            "EUR",
            "-85.50",
            "USt. in EUR, Kurs 1 USD = 0,9 EUR: -85,50 EUR"
        )
    );
}

#[test]
fn vat_kept_in_another_currency_than_the_country_s_is_left_out() {
    // A book in dollars that charges German VAT, in an account in dollars: a figure in dollars
    // is not what the law asks for, and the book has none in euros.
    let mut app = studio_in("USD", false);
    let printer = with_printer(&mut app);
    let work = || vec![line("Entwurf", "1", "1000", "piece", "DE19")];
    let id = save(&mut app, draft_in("USD", FIRM, work()));
    let none = left_out(VatLeftOutWhy::KeptInAnother, "EUR", "USD");
    assert_eq!(page(&app, &id).country_vat, none);
    issue(&mut app, &id).unwrap();
    assert_eq!(page(&app, &id).country_vat, none);
    gives_none(&app, &printer, &id);

    // In pounds it is the same: the dollars the book keeps are not given in their place.
    let id = save(&mut app, draft_in("GBP", FIRM, work()));
    issue_at(&mut app, &id, "1.25");
    assert_eq!(page(&app, &id).country_vat, none);
    gives_none(&app, &printer, &id);

    // Invoiced in euros, its VAT is in euros already.
    let id = save(&mut app, draft_in("EUR", FIRM, work()));
    issue_at(&mut app, &id, "1.1");
    assert_eq!(page(&app, &id).country_vat, None);
    gives_none(&app, &printer, &id);

    // One that keeps its German VAT in euros has the figure, whatever else it is in.
    let mut app = studio_in("USD", false);
    let printer = with_printer(&mut app);
    dispatch(
        &mut app,
        Command::CreateAccount(CreateAccount {
            name: "German VAT".into(),
            parent: Some("Liabilities".into()),
            kind: Some(AccountKind::Liability),
            commodity: Some("EUR".into()),
            ..CreateAccount::default()
        }),
    )
    .unwrap();
    own_rate(&mut app, "DE-EUR", "19", "Liabilities:German VAT");
    tax_code(&mut app, "DE19-EUR", &["DE-EUR"], "S");
    let id = save(
        &mut app,
        draft_in(
            "USD",
            FIRM,
            vec![line("Entwurf", "1", "1000", "piece", "DE19-EUR")],
        ),
    );
    issue_at(&mut app, &id, "0.9224");
    assert_eq!(
        agreed(&app, &printer, &id, &["Liabilities:German VAT"]),
        agreed_as(
            "EUR",
            "175.26",
            "USt. in EUR, Kurs 1 USD = 0,9224 EUR: 175,26 EUR"
        )
    );
}

/// A rate typed by hand, kept in the account given.
fn own_rate(app: &mut App, code: &str, percent: &str, account: &str) {
    dispatch(
        app,
        Command::SaveTaxRate(SaveTaxRate {
            id: None,
            rate: TaxRateInput {
                code: code.into(),
                name: format!("{code} (made up)"),
                sales_account: account.into(),
                purchases_account: String::new(),
                active: true,
                values: vec![TaxRateValueInput {
                    id: None,
                    from: "2020-01-01".into(),
                    rate: percent.into(),
                    source: String::new(),
                }],
            },
        }),
    )
    .unwrap();
}

#[test]
fn vat_posted_together_with_another_tax_is_left_out() {
    let mut app = studio_in("EUR", false);
    // A tax that is not VAT, kept in the same account.
    own_rate(&mut app, "ZZ-CITY", "5", VAT);
    tax_code(&mut app, "ZZ-STAY", &["ZZ-CITY"], "");
    let id = save(
        &mut app,
        draft_in(
            "USD",
            OCEAN,
            vec![
                line("Room", "1", "100", "", "DE19"),
                line("Room", "1", "100", "", "ZZ-STAY"),
            ],
        ),
    );
    issue_at(&mut app, &id, "0.9");
    assert_eq!(
        page(&app, &id).country_vat,
        left_out(VatLeftOutWhy::PostedTogether, "EUR", "EUR")
    );

    // One line put on the account itself is another entry there, and does not count.
    let mut request = draft_in(
        "USD",
        OCEAN,
        vec![
            line("Room", "1", "100", "", "DE19"),
            line("A correction", "1", "30", "", ""),
        ],
    );
    request.lines[1].account = VAT.into();
    let id = save(&mut app, request);
    issue_at(&mut app, &id, "0.9");
    let Some(CountryVat::Stated(vat)) = page(&app, &id).country_vat else {
        panic!("expected its VAT to be given");
    };
    assert_eq!(vat.amount, "17.10");
    assert_eq!(posted(&app, &id, &[VAT]), 1710 + 2700);
}

#[test]
fn only_vat_a_document_charges_is_given_in_the_country_s_currency() {
    let mut app = studio_in("EUR", false);
    let printer = with_printer(&mut app);
    // What the buyer owes the tax office is no part of the total, and neither is nothing.
    for code in ["DE-RC", "DE0"] {
        let id = save(
            &mut app,
            draft_in("USD", FIRM, vec![line("Montage", "1", "900", "", code)]),
        );
        issue_at(&mut app, &id, "0.9");
        assert_eq!(page(&app, &id).country_vat, None, "{code}");
        gives_none(&app, &printer, &id);
    }
    // Neither is a tax that is not VAT, such as an American sales tax.
    own_rate(&mut app, "ZZ-STATE", "6.5", VAT);
    tax_code(&mut app, "ZZ-SALES", &["ZZ-STATE"], "");
    let id = save(
        &mut app,
        draft_in(
            "USD",
            OCEAN,
            vec![line("Prints", "1", "900", "", "ZZ-SALES")],
        ),
    );
    issue_at(&mut app, &id, "0.9");
    assert_eq!(page(&app, &id).country_vat, None);

    // A bill says what its supplier's paper does, and a quote asks for no tax.
    let mut supplier = contact("Beispiel Papier GmbH (erfunden)");
    supplier.supplier = true;
    dispatch(&mut app, Command::CreateContact(supplier)).unwrap();
    for (kind, to) in [
        (InvoiceKind::Bill, "Beispiel Papier GmbH (erfunden)"),
        (InvoiceKind::Quote, FIRM),
    ] {
        let mut request = draft_in("USD", to, vec![line("Papier", "1", "50", "", "DE19")]);
        request.kind = kind;
        let id = save(&mut app, request);
        assert_eq!(page(&app, &id).country_vat, None, "{kind:?}");
    }
}

#[test]
fn codes_typed_by_hand_go_by_the_country_the_business_is_in() {
    let typed = |vat_id: &str, country: &str, book: &str, document: &str| {
        let mut app = studio_in(book, false);
        let mut details = details();
        details.vat_id = vat_id.into();
        details.address.country = country.into();
        dispatch(&mut app, Command::SetBusinessDetails(details)).unwrap();
        own_rate(&mut app, "OWN-S", "20", VAT);
        tax_code(&mut app, "OWN20", &["OWN-S"], "S");
        let id = save(
            &mut app,
            draft_in(
                document,
                OCEAN,
                vec![line("Prints", "1", "100", "", "OWN20")],
            ),
        );
        issue_at(&mut app, &id, "0.8");
        match page(&app, &id).country_vat {
            Some(CountryVat::Stated(vat)) => format!("{} {}", vat.currency.code, vat.amount),
            Some(CountryVat::LeftOut(vat)) => {
                format!("{:?} {:?} {}", vat.why, vat.currency, vat.kept_in)
            }
            None => String::new(),
        }
    };
    // By its VAT number first, which can be another country's than its address.
    assert_eq!(typed("GB000000000", "GB", "GBP", "EUR"), "GBP 16.00");
    assert_eq!(typed("XI000000000", "GB", "GBP", "EUR"), "GBP 16.00");
    assert_eq!(typed("ATU00000000", "CH", "EUR", "USD"), "EUR 16.00");
    // Then by its address.
    assert_eq!(typed("", "cz", "CZK", "EUR"), "CZK 16.00");
    // A country Grev knows no such rule for asks for nothing.
    assert_eq!(typed("CHE-000.000.000", "CH", "CHF", "EUR"), "");
    // With neither, nobody can say in which currency it is due.
    assert_eq!(typed("", "", "EUR", "USD"), "CountryUnknown \"\" EUR");
}
