//! A supplier's e-invoice entered as a bill: its lines exactly, each with the tax code of its
//! category and rate, and the supplier found by VAT id, then by name, or made from what the
//! e-invoice says of them. The e-invoices are written by Grev and read by its own reader.
//! Every name, number and figure is made up.

use std::sync::atomic::{AtomicU64, Ordering};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use grev_app::api::{
    AddDocuments, AddressInput, BillDraft, BusinessDetailsInput, Command, CommandResult,
    ConfirmAction, ConfirmDocument, ConfirmedFields, ContactInput, DocumentFile, DocumentFormat,
    DocumentOrigin, DocumentReviewQuery, DocumentReviewView, EditContact, FieldName,
    InstallTaxPack, InvoicePage, InvoiceRef,
};
use grev_app::{App, AppError, Environment, Identity, NewBook};
use grev_docs::helper::{ReadFiles, Refusal, Request};
use grev_docs::invoice::{
    Endpoint, Invoice, InvoiceLine, InvoiceSyntax, Party, Payment, TaxBreakdown,
};
use grev_docs::reading::Reading;
use grev_domain::ErrorCode;
use jiff::Timestamp;
use uuid::Uuid;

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

/// Reads an XML file as Grev's own reader does; nothing else is given here.
struct XmlOnly;

impl ReadFiles for XmlOnly {
    fn read(
        &mut self,
        _request: &Request,
        bytes: &[u8],
    ) -> Result<(Reading, Vec<Vec<u8>>), Refusal> {
        let invoice = grev_docs::read_invoice(bytes).expect("an e-invoice");
        Ok((
            Reading {
                pages: Vec::new(),
                page_count: 0,
                engine: None,
                invoice: Some(invoice),
                pictures: Vec::new(),
            },
            Vec::new(),
        ))
    }
}

fn some(text: &str) -> Option<String> {
    Some(text.to_owned())
}

/// A German studio with the German VAT pack.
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
    app.dispatch(Command::SetBusinessDetails(BusinessDetailsInput {
        name: "Lindenhof Gestaltung GmbH (erfunden)".into(),
        receivable: "Assets:Accounts receivable".into(),
        payable: "Liabilities:Accounts payable".into(),
        ..BusinessDetailsInput::default()
    }))
    .unwrap();
    app.dispatch(Command::InstallTaxPack(InstallTaxPack {
        pack: "de".into(),
        choices: Vec::new(),
        sales_account: "Liabilities:VAT payable".into(),
        purchases_account: "Assets:Input VAT".into(),
        account_per_rate: false,
    }))
    .unwrap();
    app
}

fn line(id: &str, name: &str, quantity: &str, price: &str, net: &str, rate: &str) -> InvoiceLine {
    InvoiceLine {
        id: some(id),
        name: some(name),
        quantity: some(quantity),
        unit: some("C62"),
        unit_price: some(price),
        net: some(net),
        category: some("S"),
        rate: some(rate),
        ..InvoiceLine::default()
    }
}

/// A supplier's invoice to the studio: paper at 19%, a journal at 7%, and postage at 19%.
fn supplier_invoice(seller: &str, vat_id: &str, journal_rate: &str) -> Invoice {
    Invoice {
        syntax: InvoiceSyntax::Cii,
        profile: some("urn:cen.eu:en16931:2017"),
        number: some("PN-2027-0815"),
        issued_on: some("2027-02-10"),
        due_on: some("2027-03-12"),
        currency: some("EUR"),
        order_reference: some("B-0042"),
        seller: Party {
            name: some(seller),
            vat_id: some(vat_id),
            country: some("DE"),
            street: vec!["Hafenkante 4".to_owned()],
            postcode: some("24103"),
            city: some("Kiel"),
            email: some("rechnung@papier.example"),
            endpoint: Some(Endpoint {
                scheme: "EM".to_owned(),
                id: "rechnung@papier.example".to_owned(),
            }),
            ..Party::default()
        },
        buyer: Party {
            name: some("Lindenhof Gestaltung GmbH (erfunden)"),
            country: some("DE"),
            ..Party::default()
        },
        lines_total: some("102.00"),
        net: some("102.00"),
        tax: some("17.94"),
        gross: some("119.94"),
        due: some("119.94"),
        taxes: vec![
            TaxBreakdown {
                category: some("S"),
                rate: some("19"),
                base: some("90.00"),
                amount: some("17.10"),
                ..TaxBreakdown::default()
            },
            TaxBreakdown {
                category: some("S"),
                rate: some(journal_rate),
                base: some("12.00"),
                amount: some("0.84"),
                ..TaxBreakdown::default()
            },
        ],
        payment: Payment {
            iban: some("DE00 0000 0000 0000 0000 99"),
            means: some("58"),
            ..Payment::default()
        },
        lines: vec![
            line("1", "Kopierpapier A4", "20", "4.25", "85.00", "19"),
            line("2", "Fachzeitschrift", "1", "12", "12.00", journal_rate),
            line("3", "Versand", "1", "5", "5.00", "19"),
        ],
        ..Invoice::default()
    }
}

/// Adds the e-invoice as a document, reads it, and gives its id.
fn add(app: &mut App, invoice: &Invoice) -> String {
    let xml = grev_docs::einvoice::write(invoice);
    let outcome = app
        .dispatch(Command::AddDocuments(AddDocuments {
            files: vec![DocumentFile {
                file_name: "rechnung.xml".into(),
                content: STANDARD.encode(xml),
            }],
            origin: DocumentOrigin::Dropped,
            kind: None,
            link: None,
        }))
        .unwrap();
    let id = match outcome.result {
        CommandResult::DocumentsAdded(added) => added.added[0].clone(),
        other => panic!("expected documents added, got {other:?}"),
    };
    app.read_now(&mut XmlOnly, std::slice::from_ref(&id))
        .unwrap();
    id
}

fn review(app: &App, id: &str) -> DocumentReviewView {
    app.document_review(&DocumentReviewQuery {
        id: id.into(),
        locale: Some("de-DE".into()),
    })
    .unwrap()
}

fn value(view: &DocumentReviewView, name: FieldName) -> Option<String> {
    view.fields
        .iter()
        .find(|field| field.name == name)
        .and_then(|field| field.value.clone())
}

/// Enters the document as a bill as review shows it, and gives the bill.
fn enter(app: &mut App, id: &str) -> InvoicePage {
    enter_at(app, id, None).unwrap()
}

/// The same, at a rate typed for a document in another currency than the book's.
fn enter_at(app: &mut App, id: &str, rate: Option<&str>) -> Result<InvoicePage, AppError> {
    let view = review(app, id);
    let result = app
        .dispatch(Command::ConfirmDocument(ConfirmDocument {
            id: id.into(),
            fields: ConfirmedFields {
                kind: view.kind,
                issued_on: value(&view, FieldName::IssuedOn),
                due_on: value(&view, FieldName::DueOn),
                supplier: value(&view, FieldName::Supplier).unwrap_or_default(),
                number: value(&view, FieldName::Number),
                currency: Some(view.currency.code.clone()),
                total: value(&view, FieldName::Total),
                tax: value(&view, FieldName::Tax),
            },
            action: ConfirmAction::Bill(BillDraft {
                supplier: String::new(),
                account: "Expenses:Utilities".into(),
                tax_code: String::new(),
                rate: rate.map(Into::into),
            }),
        }))?
        .result;
    let CommandResult::DocumentConfirmed(confirmed) = result else {
        panic!("expected the document confirmed, got {result:?}");
    };
    let entered = app
        .transaction_view(&confirmed.transaction.unwrap())
        .unwrap();
    app.invoice_view(&InvoiceRef {
        id: entered.held.unwrap().invoice,
    })
}

fn contact(name: &str, vat_id: &str) -> ContactInput {
    ContactInput {
        name: name.into(),
        customer: false,
        supplier: true,
        employee: false,
        customer_number: String::new(),
        supplier_number: String::new(),
        employee_number: String::new(),
        contact: String::new(),
        email: String::new(),
        phone: String::new(),
        address: AddressInput::default(),
        delivery: AddressInput::default(),
        vat_id: vat_id.into(),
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

#[test]
fn a_suppliers_e_invoice_becomes_a_bill_line_by_line_from_the_supplier_of_its_vat_id() {
    let mut app = atelier();
    // The supplier is known by another name, and their VAT id typed with spaces.
    app.dispatch(Command::CreateContact(contact(
        "Papier Nord (erfunden)",
        "de 000 000 002",
    )))
    .unwrap();
    let id = add(
        &mut app,
        &supplier_invoice("Papier Nord GmbH (erfunden)", "DE000000002", "7"),
    );

    // Review shows the lines it will bring, each with its tax code.
    let view = review(&app, &id);
    let shown: Vec<(&str, &str, &str, Option<&str>)> = view
        .bill_lines
        .iter()
        .map(|line| {
            (
                line.description.as_str(),
                line.quantity.as_str(),
                line.amount.as_str(),
                line.tax_code.as_deref(),
            )
        })
        .collect();
    assert_eq!(
        shown,
        [
            ("Kopierpapier A4", "20", "85.00", Some("DE19")),
            ("Fachzeitschrift", "1", "12.00", Some("DE7")),
            ("Versand", "1", "5.00", Some("DE19"))
        ]
    );

    let bill = enter(&mut app, &id);
    assert_eq!(bill.contact.name, "Papier Nord (erfunden)");
    assert_eq!(bill.their_number, "PN-2027-0815");
    assert_eq!(bill.order_ref, "B-0042");
    let lines: Vec<(&str, &str, &str, &str)> = bill
        .lines
        .iter()
        .map(|line| {
            (
                line.description.as_str(),
                line.quantity.as_str(),
                line.price.as_str(),
                line.tax_code.as_ref().map_or("", |code| code.code.as_str()),
            )
        })
        .collect();
    assert_eq!(
        lines,
        [
            ("Kopierpapier A4", "20", "4.25", "DE19"),
            ("Fachzeitschrift", "1", "12", "DE7"),
            ("Versand", "1", "5", "DE19")
        ]
    );
    assert_eq!(bill.net, "102.00");
    assert_eq!(bill.tax, "17.94");
    assert_eq!(bill.total, "119.94");
}

#[test]
fn an_e_invoice_that_gives_back_more_than_it_charges_is_a_bill_line_by_line() {
    let mut app = atelier();
    // The deposit paid on the paper comes off its last invoice, and is more than the rest.
    let mut invoice = supplier_invoice("Papier Nord GmbH (erfunden)", "DE000000002", "7");
    invoice
        .lines
        .push(line("4", "Anzahlung", "-1", "200", "-200.00", "19"));
    invoice.lines_total = some("-98.00");
    invoice.net = some("-98.00");
    invoice.tax = some("-20.06");
    invoice.gross = some("-118.06");
    invoice.due = some("-118.06");
    invoice.taxes[0].base = some("-110.00");
    invoice.taxes[0].amount = some("-20.90");
    let id = add(&mut app, &invoice);

    let view = review(&app, &id);
    assert_eq!(view.bill_lines.len(), 4);
    let deposit = &view.bill_lines[3];
    assert_eq!(
        (
            deposit.description.as_str(),
            deposit.quantity.as_str(),
            deposit.price.as_str(),
            deposit.amount.as_str(),
            deposit.tax_code.as_deref()
        ),
        ("Anzahlung", "-1", "200", "-200.00", Some("DE19"))
    );

    // The supplier owes the difference, and its tax comes off what is reclaimed.
    let bill = enter(&mut app, &id);
    assert_eq!(bill.lines.len(), 4);
    assert_eq!(bill.net, "-98.00");
    assert_eq!(bill.tax, "-20.06");
    assert_eq!(bill.total, "-118.06");
    assert_eq!(bill.open, "-118.06");
}

#[test]
fn an_e_invoice_in_another_currency_is_entered_at_the_rate_typed() {
    let mut app = atelier();
    // A supplier who bills in dollars, the first thing in them that the book holds.
    let mut supplier = contact("Papier Nord (erfunden)", "DE000000002");
    supplier.currency = "USD".into();
    app.dispatch(Command::CreateContact(supplier)).unwrap();
    let mut invoice = supplier_invoice("Papier Nord GmbH (erfunden)", "DE000000002", "7");
    invoice.currency = some("USD");
    let id = add(&mut app, &invoice);

    // Nothing says what a dollar is worth, so nothing is entered.
    let before = app.content_digest().unwrap();
    let refused = enter_at(&mut app, &id, None).unwrap_err();
    assert_eq!(refused.code(), "invoice.rate");
    assert_eq!(app.content_digest().unwrap(), before);

    // At the rate typed, it is owed in dollars, in an account made for that, and its cost and
    // the tax to reclaim are in euros.
    let bill = enter_at(&mut app, &id, Some("0.90")).unwrap();
    assert_eq!(bill.lines.len(), 3);
    assert_eq!(
        (bill.currency.code.as_str(), bill.total.as_str()),
        ("USD", "119.94")
    );
    let posted = app.transaction_view(&bill.transaction.unwrap()).unwrap();
    let splits: Vec<(&str, &str, &str)> = posted
        .splits
        .iter()
        .map(|split| {
            (
                split.account_path.as_str(),
                split.value.as_str(),
                split.quantity.as_str(),
            )
        })
        .collect();
    assert_eq!(
        splits,
        [
            ("Liabilities:Accounts payable (USD)", "-119.94", "-119.94"),
            ("Expenses:Utilities", "102.00", "91.80"),
            ("Assets:Input VAT", "17.94", "16.15"),
        ]
    );
    assert!(app.verify_view().unwrap().healthy);
}

#[test]
fn a_supplier_not_known_is_made_from_what_the_e_invoice_says_of_them() {
    let mut app = atelier();
    let id = add(
        &mut app,
        &supplier_invoice("Papier Nord GmbH (erfunden)", "DE000000002", "7"),
    );
    let bill = enter(&mut app, &id);
    assert_eq!(bill.contact.name, "Papier Nord GmbH (erfunden)");
    let made = app.contact_view(&bill.contact.id).unwrap();
    assert_eq!(made.contact.vat_id, "DE000000002");
    assert_eq!(made.contact.address.city, "Kiel");
    assert_eq!(made.contact.address.lines, "Hafenkante 4");
    assert_eq!(made.contact.iban, "DE00000000000000000099");
    assert_eq!(made.contact.email, "rechnung@papier.example");
    assert_eq!(made.contact.endpoint_scheme, "EM");

    // The IBAN is kept as the e-invoice gave it, though its check digits do not fit, and it is
    // no reason to refuse another change to them. Another that does not fit is refused.
    let mut contact = made.contact;
    contact.phone = "+49 431 0000000".into();
    let change = |contact: &ContactInput| {
        Command::EditContact(EditContact {
            id: bill.contact.id.clone(),
            contact: contact.clone(),
        })
    };
    app.dispatch(change(&contact)).unwrap();
    contact.iban = "DE00000000000000000098".into();
    let refused = app.dispatch(change(&contact)).unwrap_err();
    assert_eq!(refused.code(), "iban.invalid");
    let kept = app.contact_view(&bill.contact.id).unwrap().contact;
    assert_eq!(kept.iban, "DE00000000000000000099");
    assert_eq!(kept.phone, "+49 431 0000000");
}

#[test]
fn an_e_invoice_at_a_rate_no_code_has_is_one_line() {
    let mut app = atelier();
    // A rate the book has no code for on that day: the bill is one line, as any document's.
    let id = add(
        &mut app,
        &supplier_invoice("Papier Nord GmbH (erfunden)", "DE000000002", "5"),
    );
    assert!(review(&app, &id).bill_lines.is_empty());
    let bill = enter(&mut app, &id);
    assert_eq!(bill.lines.len(), 1);
    assert_eq!(bill.total, "119.94");
}
