//! Business documents on paper: what the engine says an invoice, a credit note or an expense
//! claim says, the file of an issued one kept as the copy sent, and a book's own template. The
//! printer here is a stand-in that notes what it was given. Every name and figure is made up.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use grev_app::api::{
    AddressInput, BusinessDetailsInput, CancelInvoice, Command, CommandResult, ContactInput,
    CreateAccount, DocumentFormat, DocumentIds, DocumentLink, DocumentTargetRef, EditContact,
    InvoiceFileQuery, InvoiceFormat, InvoiceKind, InvoiceLineInput, InvoicePage, InvoicePrint,
    InvoiceRef, IssueInvoice, PaymentKind, PaymentShare, RecordPayment, SaveInvoice,
    SaveInvoiceFile, SaveTaxCode, SaveTaxRate, SetTemplate, TargetId, TaxCodeInput, TaxRateInput,
    TaxRateValueInput, TemplateFile, TemplateKind, TemplateQuery,
};
use grev_app::{
    App, AppError, Environment, Identity, NewBook, Picture, PrintFailure, PrintReports,
};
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
        // 2027-01-15, give or take the ticks.
        Timestamp::from_second(1_800_000_000 + tick as i64).unwrap()
    }

    fn new_uuid(&self) -> Uuid {
        Uuid::from_u128(u128::from(self.ticks.fetch_add(1, Ordering::Relaxed) + 1))
    }
}

fn dispatch(app: &mut App, command: Command) -> Result<CommandResult, AppError> {
    Ok(app.dispatch(command)?.result)
}

fn code_of(result: Result<CommandResult, AppError>) -> String {
    match result {
        Ok(result) => panic!("expected a refusal, got {result:?}"),
        Err(error) => error.code().to_owned(),
    }
}

fn contact(name: &str, customer: bool, supplier: bool, employee: bool) -> ContactInput {
    ContactInput {
        name: name.into(),
        customer,
        supplier,
        employee,
        customer_number: String::new(),
        supplier_number: String::new(),
        employee_number: String::new(),
        contact: String::new(),
        email: String::new(),
        phone: String::new(),
        address: Default::default(),
        delivery: Default::default(),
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

fn account(app: &mut App, name: &str, parent: &str) {
    dispatch(
        app,
        Command::CreateAccount(CreateAccount {
            name: name.into(),
            parent: Some(parent.into()),
            kind: None,
            commodity: None,
            code: None,
            placeholder: false,
            ..Default::default()
        }),
    )
    .unwrap();
}

fn rate(app: &mut App, code: &str, percent: &str, sales: &str, purchases: &str) {
    dispatch(
        app,
        Command::SaveTaxRate(SaveTaxRate {
            id: None,
            rate: TaxRateInput {
                code: code.into(),
                name: format!("{code} (made up)"),
                sales_account: sales.into(),
                purchases_account: purchases.into(),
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

fn tax_code(app: &mut App, code: &str, rates: &[&str], recoverable: bool, self_assessed: bool) {
    dispatch(
        app,
        Command::SaveTaxCode(SaveTaxCode {
            id: None,
            code: TaxCodeInput {
                code: code.into(),
                name: format!("{code} (made up)"),
                sales: true,
                purchases: true,
                recoverable,
                self_assessed,
                category: String::new(),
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

/// A made-up studio: a customer, a supplier and an employee, Washington's rate and a made-up
/// city's adding up to SEA, and VAT-like rates for purchases.
fn studio() -> App {
    let new = NewBook {
        name: "Studio".into(),
        currency: "USD".into(),
        chart: Some("household".to_owned()),
    };
    let identity = Identity {
        device_id: "device-a".into(),
        actor: "tester".into(),
    };
    let mut app = App::in_memory(&new, identity, Box::<TestEnvironment>::default()).unwrap();
    dispatch(
        &mut app,
        Command::SetBusinessDetails(BusinessDetailsInput {
            name: "Harbor Lane Studio (made up)".into(),
            address: AddressInput {
                lines: "1 Example Pier".into(),
                postcode: "98101".into(),
                city: "Seattle".into(),
                region: "WA".into(),
                country: "US".into(),
            },
            email: "studio@example.com".into(),
            sales_tax_permit: "000-000-000".into(),
            payment_words: "Cheques to Harbor Lane Studio.".into(),
            receivable: "Assets:Accounts receivable".into(),
            payable: "Liabilities:Accounts payable".into(),
            ..BusinessDetailsInput::default()
        }),
    )
    .unwrap();
    account(&mut app, "Sales tax payable", "Liabilities");
    account(&mut app, "Input tax", "Assets");
    rate(&mut app, "WA", "6.5", "Liabilities:Sales tax payable", "");
    rate(
        &mut app,
        "ZZ-TOWN",
        "3.85",
        "Liabilities:Sales tax payable",
        "",
    );
    rate(
        &mut app,
        "VAT",
        "19",
        "Liabilities:Sales tax payable",
        "Assets:Input tax",
    );
    tax_code(&mut app, "SEA", &["WA", "ZZ-TOWN"], false, false);
    tax_code(&mut app, "VAT19", &["VAT"], true, false);
    tax_code(&mut app, "RC19", &["VAT"], true, true);
    for (name, customer, supplier, employee) in [
        ("Harbor Lane Bakery (made up)", true, false, false),
        ("Northmill Paper (made up)", false, true, false),
        ("Robin Vale (made up)", false, false, true),
    ] {
        let mut input = contact(name, customer, supplier, employee);
        if employee {
            input.card_account = "Liabilities:Credit card".into();
        }
        dispatch(&mut app, Command::CreateContact(input)).unwrap();
    }
    app
}

fn line(
    description: &str,
    quantity: &str,
    price: &str,
    account: &str,
    code: &str,
) -> InvoiceLineInput {
    InvoiceLineInput {
        description: description.into(),
        quantity: quantity.into(),
        price: price.into(),
        account: account.into(),
        tax_code: code.into(),
        ..InvoiceLineInput::default()
    }
}

fn draft(
    kind: InvoiceKind,
    contact: &str,
    date: &str,
    lines: Vec<InvoiceLineInput>,
) -> SaveInvoice {
    SaveInvoice {
        id: None,
        kind,
        contact: contact.into(),
        date: Some(date.into()),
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

fn issue(app: &mut App, id: &str) -> (String, String) {
    match dispatch(
        app,
        Command::IssueInvoice(IssueInvoice {
            id: id.into(),
            rate: None,
        }),
    )
    .unwrap()
    {
        CommandResult::InvoiceIssued(issued) => (issued.number, issued.transaction),
        other => panic!("expected an issue, got {other:?}"),
    }
}

fn page(app: &App, id: &str) -> InvoicePage {
    app.invoice_view(&InvoiceRef { id: id.into() }).unwrap()
}

fn bakery_invoice(app: &mut App, date: &str) -> String {
    save(
        app,
        draft(
            InvoiceKind::Invoice,
            "Harbor Lane Bakery (made up)",
            date,
            vec![
                line("Design work", "10", "85", "Income:Other income", "SEA"),
                line("Printing", "3", "19.99", "Income:Other income", "SEA"),
                line("Delivery", "", "5", "Income:Other income", ""),
            ],
        ),
    )
}

/// Makes every document a few bytes naming it and the template it was given, notes what it was
/// asked to set, and refuses any template with `#broken` in it as Typst would.
#[derive(Default)]
struct StandIn {
    asked: Mutex<Vec<(InvoicePrint, Option<String>, bool)>>,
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
        template: Option<&str>,
        logo: Option<&Picture>,
    ) -> Result<Vec<u8>, PrintFailure> {
        if template.is_some_and(|template| template.contains("#broken")) {
            return Err(PrintFailure::new("line 3: unknown variable: broken"));
        }
        self.asked.lock().unwrap().push((
            print.clone(),
            template.map(str::to_owned),
            logo.is_some(),
        ));
        Ok(format!(
            "%PDF-stand-in {} {}",
            print.number,
            template.unwrap_or("built-in")
        )
        .into_bytes())
    }

    fn template(&self, kind: TemplateKind) -> Option<String> {
        let _ = kind;
        Some("// the built-in template".to_owned())
    }
}

fn with_printer(app: &mut App) -> Arc<StandIn> {
    let printer = Arc::new(StandIn::default());
    app.set_printer(printer.clone());
    printer
}

fn last_print(printer: &StandIn) -> InvoicePrint {
    printer.asked.lock().unwrap().last().unwrap().0.clone()
}

fn file(app: &App, id: &str) -> (String, Vec<u8>) {
    let view = app
        .invoice_file(&InvoiceFileQuery {
            id: id.into(),
            format: InvoiceFormat::Pdf,
        })
        .unwrap();
    assert_eq!(view.media_type, "application/pdf");
    (view.file_name, STANDARD.decode(view.content).unwrap())
}

fn save_file(app: &mut App, id: &str) -> Result<grev_app::api::SavedInvoiceFile, AppError> {
    match dispatch(
        app,
        Command::SaveInvoiceFile(SaveInvoiceFile {
            id: id.into(),
            format: InvoiceFormat::Pdf,
        }),
    )? {
        CommandResult::InvoiceFileSaved(saved) => Ok(saved),
        other => panic!("expected a file saved, got {other:?}"),
    }
}

fn bakery_id(app: &App) -> String {
    app.contacts_view(&grev_app::api::ContactsQuery::default())
        .unwrap()
        .contacts
        .into_iter()
        .find(|contact| contact.name.starts_with("Harbor Lane Bakery"))
        .unwrap()
        .id
}

#[test]
fn an_issued_invoice_says_what_was_kept_when_it_was_issued() {
    let mut app = studio();
    let printer = with_printer(&mut app);
    let id = bakery_invoice(&mut app, "2027-01-15");
    let (number, _) = issue(&mut app, &id);
    let (name, bytes) = file(&app, &id);
    assert_eq!(name, format!("{number}.pdf"));
    assert!(bytes.starts_with(b"%PDF-stand-in INV-2027-0001 built-in"));

    let print = last_print(&printer);
    assert_eq!(print.title, "Invoice");
    assert_eq!(print.number, number);
    assert!(!print.draft);
    assert_eq!(print.paper, "us-letter");
    assert_eq!(print.language, "en");
    assert_eq!(print.seller.name, "Harbor Lane Studio (made up)");
    assert_eq!(
        print.seller.address,
        ["1 Example Pier", "Seattle, WA 98101"]
    );
    assert_eq!(print.buyer.name, "Harbor Lane Bakery (made up)");
    let facts: Vec<(&str, &str)> = print
        .facts
        .iter()
        .map(|fact| (fact.label.as_str(), fact.value.as_str()))
        .collect();
    assert!(
        facts.contains(&("Invoice number", "INV-2027-0001")),
        "{facts:?}"
    );
    assert!(
        facts.contains(&("Invoice date", "January 15, 2027")),
        "{facts:?}"
    );
    assert_eq!(print.lines.len(), 3);
    assert_eq!(print.lines[0].description, "Design work");
    assert_eq!(print.lines[0].price, "85.00");
    assert_eq!(print.lines[0].amount, "850.00");
    assert_eq!(print.lines[0].tax, "10.35%");
    assert!(print.lines[2].tax.is_empty(), "delivery is not taxed");
    assert!(print.taxes && !print.discounts);
    // The net, each part's tax on what it was charged on, and the total with its currency.
    let totals: Vec<(&str, &str, bool)> = print
        .totals
        .iter()
        .map(|total| (total.label.as_str(), total.value.as_str(), total.strong))
        .collect();
    assert_eq!(totals[0], ("Net", "914.97", false));
    assert_eq!(
        totals[1],
        ("Sales tax, WA (made up) 6.5% on 909.97", "59.15", false)
    );
    assert_eq!(
        totals[2],
        (
            "Sales tax, ZZ-TOWN (made up) 3.85% on 909.97",
            "35.03",
            false
        )
    );
    assert_eq!(totals.last().unwrap(), &("Total", "USD 1,009.15", true));
    assert!(
        print.payment[0].starts_with("Please pay USD 1,009.15"),
        "{:?}",
        print.payment
    );
    assert!(
        print
            .payment
            .contains(&"Please give INV-2027-0001 as the reference.".to_owned())
    );
    assert!(
        print
            .payment
            .contains(&"Cheques to Harbor Lane Studio.".to_owned())
    );
    assert!(print.footer.iter().any(|fact| fact.value == "000-000-000"));
    assert!(
        print
            .footer
            .iter()
            .any(|fact| fact.value == "studio@example.com")
    );

    // A later change of the customer's address leaves the issued invoice as it went out.
    let bakery = bakery_id(&app);
    let mut input = contact("Harbor Lane Bakery (made up)", true, false, false);
    input.address = AddressInput {
        lines: "9 New Road".into(),
        postcode: "98104".into(),
        city: "Seattle".into(),
        region: "WA".into(),
        country: "US".into(),
    };
    dispatch(
        &mut app,
        Command::EditContact(EditContact {
            id: bakery,
            contact: input,
        }),
    )
    .unwrap();
    file(&app, &id);
    assert!(last_print(&printer).buyer.address.is_empty());
    let draft = bakery_invoice(&mut app, "2027-01-20");
    file(&app, &draft);
    assert_eq!(
        last_print(&printer).buyer.address,
        ["9 New Road", "Seattle, WA 98104"]
    );
}

#[test]
fn a_draft_is_printed_as_a_draft_with_no_number() {
    let mut app = studio();
    let printer = with_printer(&mut app);
    let id = bakery_invoice(&mut app, "2027-01-15");
    let (name, _) = file(&app, &id);
    let print = last_print(&printer);
    assert!(print.draft);
    assert_eq!(print.title, "Draft invoice");
    assert!(print.number.is_empty());
    assert!(
        !print
            .facts
            .iter()
            .any(|fact| fact.label == "Invoice number")
    );
    assert_eq!(name, "Draft invoice Harbor Lane Bakery (made up).pdf");
    assert_eq!(print.totals.last().unwrap().value, "USD 1,009.15");
    // A draft has not gone out, so there is nothing to keep.
    assert_eq!(
        code_of(save_file(&mut app, &id).map(|_| CommandResult::NothingToUndo)),
        "invoice.not_issued"
    );
}

#[test]
fn a_customer_who_reads_german_gets_german_words_and_figures() {
    let mut app = studio();
    let printer = with_printer(&mut app);
    let bakery = bakery_id(&app);
    let mut input = contact("Harbor Lane Bakery (made up)", true, false, false);
    input.language = "de".into();
    input.address = AddressInput {
        lines: "Hafenweg 2".into(),
        postcode: "20095".into(),
        city: "Hamburg".into(),
        region: String::new(),
        country: "DE".into(),
    };
    dispatch(
        &mut app,
        Command::EditContact(EditContact {
            id: bakery,
            contact: input,
        }),
    )
    .unwrap();
    let id = bakery_invoice(&mut app, "2027-01-15");
    issue(&mut app, &id);
    file(&app, &id);
    let print = last_print(&printer);
    assert_eq!(print.language, "de");
    assert_eq!(print.title, "Rechnung");
    assert_eq!(
        print.buyer.address,
        ["Hafenweg 2", "20095 Hamburg", "Deutschland"]
    );
    assert!(
        print
            .facts
            .iter()
            .any(|fact| fact.label == "Rechnungsnummer")
    );
    // German invoices always say when the work was done.
    assert!(
        print
            .facts
            .iter()
            .any(|fact| fact.label == "Leistungsdatum" && fact.value == "15.01.2027")
    );
    assert_eq!(print.lines[0].amount, "850,00");
    assert_eq!(print.lines[0].tax, "10,35 %");
    assert_eq!(print.totals.last().unwrap().value, "1.009,15 USD");
    assert_eq!(print.page, "Seite {page} von {pages}");
}

#[test]
fn a_credit_note_gives_the_date_of_supply_where_its_invoice_does() {
    const BAKERY: &str = "Harbor Lane Bakery (made up)";
    let mut app = studio();
    let printer = with_printer(&mut app);
    // The days a document's paper says its work was done.
    let done = |app: &App, id: &str| -> Vec<String> {
        file(app, id);
        (last_print(&printer).facts.into_iter())
            .filter(|fact| ["Leistungsdatum", "Date of supply"].contains(&fact.label.as_str()))
            .map(|fact| fact.value)
            .collect()
    };
    let work = || vec![line("Work", "1", "100", "Income:Other income", "VAT19")];
    let supplied_on = |request: SaveInvoice, day: Option<&str>| SaveInvoice {
        supply_date: day.map(Into::into),
        ..request
    };
    for (language, papers) in [
        // In German always, as the law asks: the invoice's own day where no other is typed.
        (
            "de",
            [
                (None, vec!["15.01.2027"]),
                (Some("2027-01-08"), vec!["08.01.2027"]),
            ],
        ),
        // In English only where a day is typed.
        (
            "en",
            [
                (None, vec![]),
                (Some("2027-01-08"), vec!["January 8, 2027"]),
            ],
        ),
    ] {
        let mut input = contact(BAKERY, true, false, false);
        input.language = language.into();
        let bakery = bakery_id(&app);
        dispatch(
            &mut app,
            Command::EditContact(EditContact {
                id: bakery,
                contact: input,
            }),
        )
        .unwrap();
        for (supplied, days) in papers {
            let request = draft(InvoiceKind::Invoice, BAKERY, "2027-01-15", work());
            let id = save(&mut app, supplied_on(request, supplied));
            issue(&mut app, &id);
            assert_eq!(done(&app, &id), days, "{language}, the invoice");

            // Cancelled later, which is then taken back.
            let cancelled = dispatch(
                &mut app,
                Command::CancelInvoice(CancelInvoice {
                    id: id.clone(),
                    date: Some("2027-02-20".into()),
                }),
            )
            .unwrap();
            let CommandResult::InvoiceCancelled(whole) = cancelled else {
                panic!("expected a cancellation, got {cancelled:?}");
            };
            assert_eq!(done(&app, &whole.id), days, "{language}, cancelled");
            app.dispatch(Command::Undo).unwrap();

            // Credited later.
            let mut credit = draft(InvoiceKind::CreditNote, BAKERY, "2027-02-20", Vec::new());
            credit.credits = Some(id);
            let credit = save(&mut app, credit);
            assert_eq!(done(&app, &credit), days, "{language}, a draft credit");
            issue(&mut app, &credit);
            assert_eq!(done(&app, &credit), days, "{language}, credited");
        }

        // A day typed on the credit itself is the day it gives; one that credits nothing in
        // particular goes by its own.
        let credit = draft(InvoiceKind::CreditNote, BAKERY, "2027-02-20", work());
        let typed = save(&mut app, supplied_on(credit.clone(), Some("2027-02-18")));
        let own = save(&mut app, credit);
        let days: [&[&str]; 2] = match language {
            "de" => [&["18.02.2027"], &["20.02.2027"]],
            _ => [&["February 18, 2027"], &[]],
        };
        assert_eq!([done(&app, &typed), done(&app, &own)], days);
    }
}

/// What a paper says under its lines: its figures, each with its label, and how it is settled.
fn says(app: &App, printer: &StandIn, id: &str) -> (Vec<(String, String)>, Vec<String>) {
    file(app, id);
    let print = last_print(printer);
    let figures = print
        .totals
        .into_iter()
        .map(|total| (total.label, total.value))
        .collect();
    (figures, print.payment)
}

/// The same as it should be.
fn said(figures: &[(&str, &str)], settled: &[&str]) -> (Vec<(String, String)>, Vec<String>) {
    (
        figures
            .iter()
            .map(|(label, value)| ((*label).to_owned(), (*value).to_owned()))
            .collect(),
        settled.iter().map(|line| (*line).to_owned()).collect(),
    )
}

#[test]
fn a_paper_below_nothing_says_who_owes_it() {
    const BAKERY: &str = "Harbor Lane Bakery (made up)";
    const ROBIN: &str = "Robin Vale (made up)";
    let mut app = studio();
    let printer = with_printer(&mut app);
    let work = |quantity, price| line("Work", quantity, price, "Income:Other income", "VAT19");
    let vat = |base: &str| format!("Sales tax, VAT (made up) 19% on {base}");

    // Two days' work, less a deposit that came to more, and a day by which to pay it.
    let mut request = draft(
        InvoiceKind::Invoice,
        BAKERY,
        "2027-01-15",
        vec![work("2", "100"), work("-1", "1500")],
    );
    request.due_date = Some("2027-02-14".into());
    let id = save(&mut app, request);
    // The draft says what the invoice will. The business owes the bakery, so neither asks to be
    // paid, says how or by when.
    let whole = [
        ("Net", "-1,300.00"),
        (&vat("-1,300.00"), "-247.00"),
        ("Total", "USD -1,547.00"),
    ];
    assert_eq!(
        says(&app, &printer, &id),
        said(&whole, &["We owe you USD 1,547.00."])
    );
    let (number, txn) = issue(&mut app, &id);
    assert_eq!(
        says(&app, &printer, &id),
        said(&whole, &["We owe you USD 1,547.00."])
    );
    let print = last_print(&printer);
    let lines: Vec<(&str, &str, &str)> = print
        .lines
        .iter()
        .map(|line| {
            (
                line.quantity.as_str(),
                line.price.as_str(),
                line.amount.as_str(),
            )
        })
        .collect();
    assert_eq!(
        lines,
        [("2", "100.00", "200.00"), ("-1", "1,500.00", "-1,500.00")]
    );
    assert!(!print.facts.iter().any(|fact| fact.label == "Due date"));
    // The copy kept says the same, and is due on no day.
    let copy = save_file(&mut app, &id).unwrap().copy;
    let copy = app.document_view(&copy).unwrap();
    assert_eq!(
        (copy.total.as_deref(), copy.tax.as_deref(), copy.due_on),
        (Some("-1547.00"), Some("-247.00"), None)
    );

    // Part of it taken back by a credit note, as far below nothing itself: that part is charged
    // to the bakery, and the rest is still theirs.
    let mut credit = draft(
        InvoiceKind::CreditNote,
        BAKERY,
        "2027-01-16",
        vec![work("-1", "300")],
    );
    credit.credits = Some(number);
    let credit = save(&mut app, credit);
    issue(&mut app, &credit);
    assert_eq!(
        says(&app, &printer, &credit),
        said(
            &[
                ("Net", "-300.00"),
                (&vat("-300.00"), "-57.00"),
                ("Total", "USD -357.00"),
            ],
            &[
                "This credit note corrects invoice INV-2027-0001 of January 15, 2027.",
                "The amount is charged to your account.",
            ]
        )
    );
    let after = |more: &[(&'static str, &'static str)]| {
        let mut figures = vec![
            ("Net", "-1,300.00"),
            ("Sales tax, VAT (made up) 19% on -1,300.00", "-247.00"),
            ("Total", "USD -1,547.00"),
            ("Credited", "-357.00"),
        ];
        figures.extend(more);
        figures
    };
    assert_eq!(
        says(&app, &printer, &id),
        said(
            &after(&[("Amount due", "USD -1,190.00")]),
            &["We owe you USD 1,190.00."]
        )
    );
    // The rest paid back to them.
    dispatch(
        &mut app,
        Command::RecordPayment(Box::new(RecordPayment {
            contact: BAKERY.into(),
            kind: PaymentKind::RefundToThem,
            date: "2027-01-17".into(),
            account: "Assets:Checking".into(),
            amount: "1190".into(),
            owed_account: None,
            shares: vec![PaymentShare {
                item: txn,
                amount: "1190".into(),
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
        says(&app, &printer, &id),
        said(
            &after(&[("Paid", "-1,190.00"), ("Amount due", "USD 0.00")]),
            &["This invoice is settled."]
        )
    );

    // An ordinary invoice keeps the sign of a line below nothing, and still asks to be paid.
    let id = save(
        &mut app,
        draft(
            InvoiceKind::Invoice,
            BAKERY,
            "2027-01-15",
            vec![work("2", "100"), work("-1", "50")],
        ),
    );
    let (_, asks) = says(&app, &printer, &id);
    assert_eq!(asks[0], "Please pay USD 178.50 on receipt.");
    let amounts: Vec<String> = last_print(&printer)
        .lines
        .into_iter()
        .map(|line| line.amount)
        .collect();
    assert_eq!(amounts, ["200.00", "-50.00"]);

    // A claim for less than nothing is money the employee owes.
    let claim = save(
        &mut app,
        draft(
            InvoiceKind::Voucher,
            ROBIN,
            "2027-01-15",
            vec![line("Fare", "-1", "25.50", "Expenses:Other expenses", "")],
        ),
    );
    dispatch(
        &mut app,
        Command::PostBill(IssueInvoice {
            id: claim.clone(),
            rate: None,
        }),
    )
    .unwrap();
    assert_eq!(
        says(&app, &printer, &claim),
        said(
            &[("Total", "USD -25.50")],
            &["To be paid back by Robin Vale (made up): USD 25.50."]
        )
    );

    // In German.
    let mut input = contact(BAKERY, true, false, false);
    input.language = "de".into();
    let bakery = bakery_id(&app);
    dispatch(
        &mut app,
        Command::EditContact(EditContact {
            id: bakery,
            contact: input,
        }),
    )
    .unwrap();
    let id = save(
        &mut app,
        draft(
            InvoiceKind::Invoice,
            BAKERY,
            "2027-01-15",
            vec![work("-1", "1500")],
        ),
    );
    let (figures, settled) = says(&app, &printer, &id);
    let total = &figures.last().unwrap().1;
    assert_eq!(
        (total.as_str(), settled),
        (
            "-1.785,00 USD",
            vec!["Wir schulden Ihnen 1.785,00 USD.".to_owned()]
        )
    );
}

#[test]
fn a_line_prints_the_days_it_was_for_even_when_it_has_only_one() {
    let mut app = studio();
    let printer = with_printer(&mut app);
    let for_days = |description: &str, from: Option<&str>, to: Option<&str>| InvoiceLineInput {
        period_from: from.map(str::to_owned),
        period_to: to.map(str::to_owned),
        ..line(description, "1", "40", "Income:Other income", "")
    };
    let id = save(
        &mut app,
        draft(
            InvoiceKind::Invoice,
            "Harbor Lane Bakery (made up)",
            "2027-01-15",
            vec![
                for_days("One day", Some("2025-02-12"), Some("2025-02-12")),
                for_days("From a day on", Some("2026-12-18"), None),
                for_days("Until a day", None, Some("2027-01-08")),
                for_days("Several days", Some("2027-01-04"), Some("2027-01-08")),
                for_days("No days given", None, None),
            ],
        ),
    );
    let printed = |app: &App| -> Vec<Vec<String>> {
        file(app, &id);
        let print = last_print(&printer);
        print.lines.into_iter().map(|line| line.detail).collect()
    };
    assert_eq!(
        printed(&app),
        [
            vec!["For February 12, 2025"],
            vec!["From December 18, 2026"],
            vec!["Until January 8, 2027"],
            vec!["January 4, 2027 to January 8, 2027"],
            vec![],
        ]
    );

    // The customer's own language, once the customer has one.
    let bakery = bakery_id(&app);
    let mut input = contact("Harbor Lane Bakery (made up)", true, false, false);
    input.language = "de".into();
    dispatch(
        &mut app,
        Command::EditContact(EditContact {
            id: bakery,
            contact: input,
        }),
    )
    .unwrap();
    assert_eq!(
        printed(&app),
        [
            vec!["Am 12.02.2025"],
            vec!["Ab 18.12.2026"],
            vec!["Bis 08.01.2027"],
            vec!["04.01.2027 bis 08.01.2027"],
            vec![],
        ]
    );
}

#[test]
fn saving_an_issued_invoice_keeps_the_copy_sent_and_undo_asks_first() {
    let mut app = studio();
    with_printer(&mut app);
    let id = bakery_invoice(&mut app, "2027-01-15");
    let (number, transaction) = issue(&mut app, &id);
    let saved = save_file(&mut app, &id).unwrap();
    assert_eq!(saved.file_name, format!("{number}.pdf"));
    assert_eq!(saved.media_type, "application/pdf");

    // The copy is a filed document of the invoice's kind, tied to its transaction, holding
    // the very file made.
    let original = app.document_original(&saved.copy).unwrap();
    assert!(
        STANDARD
            .decode(original.content)
            .unwrap()
            .starts_with(b"%PDF-stand-in INV-2027-0001")
    );
    let linked = app.transaction_view(&transaction).unwrap().documents;
    assert_eq!(linked.len(), 1);
    assert_eq!(linked[0].id, saved.copy);
    let sends = page(&app, &id).sends;
    assert_eq!(sends.len(), 1);
    assert_eq!(sends[0].how, "saved");
    assert_eq!(sends[0].format, "pdf");
    assert_eq!(
        sends[0].copy.as_ref().map(|copy| copy.id.as_str()),
        Some(saved.copy.as_str())
    );

    // The same file saved again is the same copy, sent twice; and undoing that will ask.
    let again = app
        .dispatch(Command::SaveInvoiceFile(SaveInvoiceFile {
            id: id.clone(),
            format: InvoiceFormat::Pdf,
        }))
        .unwrap();
    assert!(again.undo.undo.as_ref().is_some_and(|undo| undo.asks));
    let CommandResult::InvoiceFileSaved(again) = again.result else {
        panic!("expected a file saved");
    };
    assert_eq!(again.copy, saved.copy);
    assert_eq!(page(&app, &id).sends.len(), 2);
    assert_eq!(
        app.transaction_view(&transaction).unwrap().documents.len(),
        1
    );

    // The copy stays with the invoice: it cannot be unlinked or deleted.
    let unlink = dispatch(
        &mut app,
        Command::UnlinkDocument(DocumentLink {
            document: saved.copy.clone(),
            target: DocumentTargetRef::Transaction(TargetId {
                id: transaction.clone(),
            }),
        }),
    );
    assert_eq!(code_of(unlink), "invoice.document_kept");
    let delete = dispatch(
        &mut app,
        Command::DeleteDocuments(DocumentIds {
            ids: vec![saved.copy.clone()],
        }),
    );
    assert_eq!(code_of(delete), "invoice.document_kept");

    // Undoing a save asks first, since the file has gone out; each confirmed undo takes one
    // back, and the last takes the copy with it.
    assert_eq!(code_of(dispatch(&mut app, Command::Undo)), "undo.sent");
    dispatch(&mut app, Command::UndoConfirmed).unwrap();
    assert_eq!(page(&app, &id).sends.len(), 1);
    assert!(app.document_original(&saved.copy).is_ok());
    dispatch(&mut app, Command::UndoConfirmed).unwrap();
    assert!(page(&app, &id).sends.is_empty());
    assert!(app.document_original(&saved.copy).is_err());
    assert!(
        app.transaction_view(&transaction)
            .unwrap()
            .documents
            .is_empty()
    );
    // Redo brings the copy back as it was.
    dispatch(&mut app, Command::Redo).unwrap();
    assert_eq!(page(&app, &id).sends.len(), 1);
    assert!(app.document_original(&saved.copy).is_ok());
}

#[test]
fn only_issued_sales_documents_are_saved_as_sent() {
    let mut app = studio();
    with_printer(&mut app);
    let bill = save(
        &mut app,
        draft(
            InvoiceKind::Bill,
            "Northmill Paper (made up)",
            "2027-01-10",
            vec![line("Paper", "1", "40", "Expenses:Other expenses", "")],
        ),
    );
    let refused = save_file(&mut app, &bill).map(|_| CommandResult::NothingToUndo);
    assert_eq!(code_of(refused), "invoice.kind");
    assert!(
        app.invoice_file(&InvoiceFileQuery {
            id: bill,
            format: InvoiceFormat::Pdf,
        })
        .is_err_and(|error| error.code() == "invoice.kind")
    );
}

#[test]
fn without_a_printer_nothing_is_made_or_recorded() {
    let mut app = studio();
    let id = bakery_invoice(&mut app, "2027-01-15");
    issue(&mut app, &id);
    let refused = save_file(&mut app, &id).map(|_| CommandResult::NothingToUndo);
    assert_eq!(code_of(refused), "report.printer_missing");
    assert!(page(&app, &id).sends.is_empty());
}

#[test]
fn a_book_s_own_template_is_tried_before_it_is_kept() {
    let mut app = studio();
    let printer = with_printer(&mut app);
    let id = bakery_invoice(&mut app, "2027-01-15");
    let view = app
        .template_view(&TemplateQuery {
            kind: TemplateKind::Invoice,
        })
        .unwrap();
    assert!(view.own.is_none());
    assert_eq!(view.built_in, "// the built-in template");

    let set = |content: &str| {
        Command::SetTemplate(SetTemplate {
            kind: TemplateKind::Invoice,
            template: Some(TemplateFile {
                file_name: "ours.typ".into(),
                content: content.into(),
            }),
        })
    };
    // One that cannot set a sample is refused with Typst's words, and nothing is kept.
    let broken = dispatch(&mut app, set("#let x = 1\n\n#broken\n"));
    let Err(error) = broken else {
        panic!("a broken template is refused")
    };
    assert_eq!(error.code(), "print.template");
    assert!(error.to_string().contains("line 3"), "{error}");
    assert_eq!(code_of(dispatch(&mut app, set("  \n"))), "print.template");
    assert!(
        app.template_view(&TemplateQuery {
            kind: TemplateKind::Invoice
        })
        .unwrap()
        .own
        .is_none()
    );

    // One that can is kept, and documents are set with it from then on.
    dispatch(&mut app, set("\u{feff}// ours\n")).unwrap();
    let own = app
        .template_view(&TemplateQuery {
            kind: TemplateKind::Invoice,
        })
        .unwrap()
        .own
        .unwrap();
    assert_eq!(own.file_name, "ours.typ");
    assert_eq!(own.content, "// ours\n");
    let (_, bytes) = file(&app, &id);
    assert!(bytes.ends_with(b"// ours\n"));
    assert_eq!(
        printer.asked.lock().unwrap().last().unwrap().1.as_deref(),
        Some("// ours\n")
    );

    // Undo takes it back; going back to the built-in one is its own step, and a second time
    // does nothing.
    dispatch(&mut app, Command::Undo).unwrap();
    let (_, bytes) = file(&app, &id);
    assert!(bytes.ends_with(b"built-in"));
    dispatch(&mut app, Command::Redo).unwrap();
    let built_in = Command::SetTemplate(SetTemplate {
        kind: TemplateKind::Invoice,
        template: None,
    });
    assert!(app.dispatch(built_in.clone()).unwrap().change_set.is_some());
    assert!(app.dispatch(built_in).unwrap().change_set.is_none());
    let (_, bytes) = file(&app, &id);
    assert!(bytes.ends_with(b"built-in"));
}

/// The first bytes of a PNG file, which is all the engine looks at to know it is one.
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x01\0\0\0\x01\x08\x06\0\0\0";

fn business(app: &App) -> BusinessDetailsInput {
    app.business_view().unwrap().details
}

#[test]
fn a_logo_given_as_a_picture_is_kept_with_the_details_in_one_step() {
    let mut app = studio();
    let printer = with_printer(&mut app);
    let details = business(&app);
    assert!(details.logo.is_empty());

    // Anything but a picture a document can show is refused, and nothing is kept.
    let refused = dispatch(
        &mut app,
        Command::SetBusinessDetails(BusinessDetailsInput {
            logo_file: Some(grev_app::api::DocumentFile {
                file_name: "logo.txt".into(),
                content: STANDARD.encode("not a picture"),
            }),
            ..details.clone()
        }),
    );
    assert_eq!(code_of(refused), "business.logo_unreadable");
    assert!(business(&app).logo.is_empty());

    // A picture is kept as a filed document and becomes the logo, in the same change.
    dispatch(
        &mut app,
        Command::SetBusinessDetails(BusinessDetailsInput {
            logo_file: Some(grev_app::api::DocumentFile {
                file_name: "studio-logo.png".into(),
                content: STANDARD.encode(PNG),
            }),
            ..details.clone()
        }),
    )
    .unwrap();
    let logo = business(&app).logo;
    assert!(!logo.is_empty());
    let kept = app.document_view(&logo).unwrap();
    assert_eq!(kept.file_name, "studio-logo.png");
    assert_eq!(kept.media_type, "image/png");
    assert_eq!(kept.state, grev_app::api::DocumentState::Filed);

    // Invoices are then printed with it.
    let id = bakery_invoice(&mut app, "2027-01-15");
    issue(&mut app, &id);
    file(&app, &id);
    assert_eq!(last_print(&printer).logo.as_deref(), Some("/logo.png"));
    assert!(printer.asked.lock().unwrap().last().unwrap().2);

    // The same picture given again is the same document, and changes nothing.
    let again = app
        .dispatch(Command::SetBusinessDetails(BusinessDetailsInput {
            logo_file: Some(grev_app::api::DocumentFile {
                file_name: "copy-of-logo.png".into(),
                content: STANDARD.encode(PNG),
            }),
            ..business(&app)
        }))
        .unwrap();
    assert!(again.change_set.is_none());
    assert_eq!(business(&app).logo, logo);

    // Undoing the issue and the invoice, then the details, takes the picture back with them.
    dispatch(&mut app, Command::Undo).unwrap();
    dispatch(&mut app, Command::Undo).unwrap();
    dispatch(&mut app, Command::Undo).unwrap();
    assert!(business(&app).logo.is_empty());
    assert!(app.document_view(&logo).is_err());
    dispatch(&mut app, Command::Redo).unwrap();
    assert_eq!(business(&app).logo, logo);
    assert_eq!(
        app.document_view(&logo).unwrap().file_name,
        "studio-logo.png"
    );
}
