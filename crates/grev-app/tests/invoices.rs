//! Business documents driven the way the interface drives them: drafts written, issued and
//! cancelled, credited, bills and vouchers entered and reopened, documents marked as sent, and
//! what undo makes of each. Every name and figure here is made up.

use std::sync::atomic::{AtomicU64, Ordering};

use grev_app::api::{
    BusinessDetailsInput, CancelInvoice, Command, CommandResult, ContactInput, CreateAccount,
    DeleteTransaction, DocumentFormat, EditTransaction, InvoiceKind, InvoiceLineInput, InvoicePage,
    InvoiceRef, InvoiceSide, InvoiceState, InvoicesQuery, InvoicesView, IssueInvoice, MarkSent,
    NewSplit, SaveInvoice, SaveTaxCode, SaveTaxRate, SaveTerms, SeriesKind, TaxCodeInput,
    TaxCodesQuery, TaxRateInput, TaxRateValueInput, TermsInput, TermsKindView,
};
use grev_app::{App, AppError, Environment, Identity, NewBook};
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

fn enter(app: &mut App, id: &str) -> (String, String) {
    match dispatch(
        app,
        Command::PostBill(IssueInvoice {
            id: id.into(),
            rate: None,
        }),
    )
    .unwrap()
    {
        CommandResult::BillPosted(entered) => (entered.number, entered.transaction),
        other => panic!("expected a bill entered, got {other:?}"),
    }
}

fn page(app: &App, id: &str) -> InvoicePage {
    app.invoice_view(&InvoiceRef { id: id.into() }).unwrap()
}

/// A transaction's splits as (account path, value), in order.
fn splits(app: &App, id: &str) -> Vec<(String, String)> {
    app.transaction_view(id)
        .unwrap()
        .splits
        .iter()
        .map(|split| (split.account_path.clone(), split.value.clone()))
        .collect()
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

#[test]
fn an_invoice_is_issued_with_its_number_and_posts_one_transaction() {
    let mut app = studio();
    let id = bakery_invoice(&mut app, "2027-01-15");

    // A draft has no number yet, and its figures are worked out as it is saved.
    let draft = page(&app, &id);
    assert_eq!(draft.state, InvoiceState::Draft);
    assert_eq!(draft.number, "");
    assert_eq!(
        (draft.net.as_str(), draft.tax.as_str()),
        ("914.97", "94.18")
    );
    assert!(draft.problems.is_empty(), "{:?}", draft.problems);

    let (number, txn) = issue(&mut app, &id);
    assert_eq!(number, "INV-2027-0001");
    let issued = page(&app, &id);
    assert_eq!(issued.state, InvoiceState::Issued);
    // 909.97 taxed under SEA: 6.5% is 59.14805, 3.85% is 35.033845; 5.00 untaxed.
    assert_eq!(issued.net, "914.97");
    assert_eq!(issued.tax, "94.18");
    assert_eq!(issued.total, "1009.15");
    assert_eq!(issued.open, "1009.15");
    assert_eq!(issued.taxes.len(), 2);
    assert_eq!(issued.due_date.as_deref(), Some("2027-01-15"));
    // What customers owe, the income, and each rate's tax.
    assert_eq!(
        splits(&app, &txn),
        [
            (
                "Assets:Accounts receivable".to_owned(),
                "1009.15".to_owned()
            ),
            ("Income:Other income".to_owned(), "-914.97".to_owned()),
            (
                "Liabilities:Sales tax payable".to_owned(),
                "-94.18".to_owned()
            ),
        ]
    );
    assert!(app.verify_view().unwrap().healthy);
}

#[test]
fn numbers_come_without_gaps_whatever_undo_and_redo_do() {
    let mut app = studio();
    let first = bakery_invoice(&mut app, "2027-01-15");
    let second = bakery_invoice(&mut app, "2027-01-16");
    let third = bakery_invoice(&mut app, "2027-01-17");
    assert_eq!(next_invoice_number(&app), "INV-2027-0001");
    assert_eq!(issue(&mut app, &first).0, "INV-2027-0001");
    let before = app.content_digest().unwrap();
    assert_eq!(next_invoice_number(&app), "INV-2027-0002");
    assert_eq!(issue(&mut app, &second).0, "INV-2027-0002");
    assert_eq!(next_invoice_number(&app), "INV-2027-0003");

    // Undoing the issue gives its number back and frees its transaction; the book is as it was.
    app.dispatch(Command::Undo).unwrap();
    assert_eq!(app.content_digest().unwrap(), before);
    assert_eq!(page(&app, &second).state, InvoiceState::Draft);
    assert_eq!(next_invoice_number(&app), "INV-2027-0002");
    // The next issue takes the number again.
    assert_eq!(issue(&mut app, &third).0, "INV-2027-0002");
    assert_eq!(issue(&mut app, &second).0, "INV-2027-0003");

    // Redo after undo gives back the same number.
    app.dispatch(Command::Undo).unwrap();
    let redone = app.dispatch(Command::Redo).unwrap();
    assert!(matches!(redone.result, CommandResult::Redone(_)));
    assert_eq!(page(&app, &second).number, "INV-2027-0003");
    assert_eq!(next_invoice_number(&app), "INV-2027-0004");
    assert!(app.verify_view().unwrap().healthy);
}

/// The next number the settings page says the active invoice series will give.
fn next_invoice_number(app: &App) -> String {
    app.series_view()
        .unwrap()
        .series
        .into_iter()
        .find(|one| one.series.kind == SeriesKind::Invoice && one.series.active)
        .unwrap()
        .next
}

#[test]
fn a_posted_documents_transaction_changes_only_through_the_document() {
    let mut app = studio();
    let id = bakery_invoice(&mut app, "2027-01-15");
    let (_, txn) = issue(&mut app, &id);

    let edit = Command::EditTransaction(EditTransaction {
        contact: None,
        id: txn.clone(),
        date: "2027-01-15".into(),
        description: "Changed".into(),
        number: None,
        notes: None,
        currency: None,
        splits: vec![
            NewSplit {
                id: None,
                account: "Assets:Accounts receivable".into(),
                quantity: "1".into(),
                value: None,
                memo: None,
                action: None,
            },
            NewSplit {
                id: None,
                account: "Income:Other income".into(),
                quantity: "-1".into(),
                value: None,
                memo: None,
                action: None,
            },
        ],
        confirm_reconciled: true,
    });
    assert_eq!(code_of(dispatch(&mut app, edit)), "transaction.locked");
    let delete = Command::DeleteTransaction(DeleteTransaction {
        id: txn.clone(),
        confirm_reconciled: true,
    });
    assert_eq!(code_of(dispatch(&mut app, delete)), "transaction.locked");
    // A draft cannot be deleted once issued, nor changed.
    assert_eq!(
        code_of(dispatch(
            &mut app,
            Command::DeleteInvoice(InvoiceRef { id: id.clone() })
        )),
        "invoice.not_draft"
    );
    let mut changed = draft(
        InvoiceKind::Invoice,
        "Harbor Lane Bakery (made up)",
        "2027-01-15",
        vec![line("Other", "1", "1", "Income:Other income", "")],
    );
    changed.id = Some(id);
    assert_eq!(
        code_of(dispatch(&mut app, Command::SaveInvoice(Box::new(changed)))),
        "invoice.not_draft"
    );
}

#[test]
fn a_credit_note_is_allocated_against_its_invoice_and_never_more_than_is_open() {
    let mut app = studio();
    let id = bakery_invoice(&mut app, "2027-01-15");
    let (number, _) = issue(&mut app, &id);

    // A credit note for part of it, by the invoice's number.
    let mut credit = draft(
        InvoiceKind::CreditNote,
        "Harbor Lane Bakery (made up)",
        "2027-01-20",
        vec![line(
            "Printing returned",
            "3",
            "19.99",
            "Income:Other income",
            "SEA",
        )],
    );
    credit.credits = Some(number.clone());
    let saved = save(&mut app, credit.clone());
    // Saved again without saying what it credits, as the editor saves a draft, it still
    // credits the invoice.
    let credit = save(
        &mut app,
        SaveInvoice {
            id: Some(saved),
            credits: None,
            ..credit
        },
    );
    assert_eq!(
        page(&app, &credit).credits.map(|link| link.number),
        Some(number.clone())
    );
    let (credit_number, credit_txn) = issue(&mut app, &credit);
    assert_eq!(credit_number, "CN-2027-0001");
    // 59.97 and its tax at 10.35% (3.898 and 2.309): 66.18 credited.
    assert_eq!(page(&app, &credit).total, "66.18");
    // A credit is never due.
    assert_eq!(page(&app, &credit).due_date, None);
    assert_eq!(page(&app, &id).open, "942.97");
    assert_eq!(page(&app, &id).credited_by.len(), 1);
    assert_eq!(
        splits(&app, &credit_txn)[0],
        ("Assets:Accounts receivable".to_owned(), "-66.18".to_owned())
    );

    // Taking the rest, and more, is refused.
    let mut too_much = draft(
        InvoiceKind::CreditNote,
        "Harbor Lane Bakery (made up)",
        "2027-01-21",
        vec![line("Everything", "1", "1000", "Income:Other income", "")],
    );
    too_much.credits = Some(number);
    let too_much = save(&mut app, too_much);
    assert_eq!(
        code_of(dispatch(
            &mut app,
            Command::IssueInvoice(IssueInvoice {
                id: too_much,
                rate: None
            })
        )),
        "invoice.credit_exceeds"
    );
    assert!(app.verify_view().unwrap().healthy);
}

#[test]
fn cancelling_issues_a_credit_note_for_all_of_it_and_undo_takes_both_back() {
    let mut app = studio();
    let id = bakery_invoice(&mut app, "2027-01-15");
    issue(&mut app, &id);
    let before = app.content_digest().unwrap();

    let cancelled = dispatch(
        &mut app,
        Command::CancelInvoice(CancelInvoice {
            id: id.clone(),
            date: Some("2027-01-18".into()),
        }),
    )
    .unwrap();
    let CommandResult::InvoiceCancelled(credit) = cancelled else {
        panic!("expected a cancellation, got {cancelled:?}");
    };
    assert_eq!(credit.number, "CN-2027-0001");
    let invoice = page(&app, &id);
    assert_eq!(invoice.state, InvoiceState::Cancelled);
    assert_eq!(invoice.open, "0.00");
    assert_eq!(page(&app, &credit.id).total, invoice.total);
    // Cancelled once is enough.
    assert_eq!(
        code_of(dispatch(
            &mut app,
            Command::CancelInvoice(CancelInvoice {
                id: id.clone(),
                date: None
            })
        )),
        "invoice.credit_exceeds"
    );

    app.dispatch(Command::Undo).unwrap();
    assert_eq!(app.content_digest().unwrap(), before);
    assert_eq!(page(&app, &id).state, InvoiceState::Issued);
}

#[test]
fn a_document_below_nothing_is_credited_and_cancelled_the_other_way_round() {
    const BAKERY: &str = "Harbor Lane Bakery (made up)";
    const PAPER: &str = "Northmill Paper (made up)";
    let mut app = studio();
    let taxed = |quantity, price, account| vec![line("Deposit", quantity, price, account, "VAT19")];
    let sold = |quantity, price| taxed(quantity, price, "Income:Other income");
    let bought = |quantity, price| taxed(quantity, price, "Expenses:Other expenses");
    // Writes a credit of what is named, and issues or enters it.
    let credit = |app: &mut App, kind, contact, of: &str, lines| {
        let mut credit = draft(kind, contact, "2027-01-12", lines);
        credit.credits = Some(of.into());
        let id = save(app, credit);
        let post = IssueInvoice {
            id: id.clone(),
            rate: None,
        };
        let done = dispatch(
            app,
            if kind == InvoiceKind::CreditNote {
                Command::IssueInvoice(post)
            } else {
                Command::PostBill(post)
            },
        );
        done.map(|_| id)
    };

    // A deposit given back: the bakery is owed 50.00 and its tax.
    let id = save(
        &mut app,
        draft(InvoiceKind::Invoice, BAKERY, "2027-01-10", sold("-1", "50")),
    );
    let (number, txn) = issue(&mut app, &id);
    let owed_to_them = ("Assets:Accounts receivable".to_owned(), "-59.50".to_owned());
    assert_eq!(splits(&app, &txn)[0], owed_to_them);
    let issued = app.content_digest().unwrap();

    // Cancelled, it is undone by a credit note for all of it, as far below nothing.
    let cancelled = dispatch(
        &mut app,
        Command::CancelInvoice(CancelInvoice {
            id: id.clone(),
            date: Some("2027-01-12".into()),
        }),
    )
    .unwrap();
    let CommandResult::InvoiceCancelled(whole) = cancelled else {
        panic!("expected a cancellation, got {cancelled:?}");
    };
    let invoice = page(&app, &id);
    assert_eq!(
        (invoice.state, invoice.open.as_str()),
        (InvoiceState::Cancelled, "0.00")
    );
    let note = page(&app, &whole.id);
    assert_eq!(
        (note.total.as_str(), note.open.as_str()),
        ("-59.50", "0.00")
    );
    assert!(app.verify_view().unwrap().healthy);
    app.dispatch(Command::Undo).unwrap();
    assert_eq!(app.content_digest().unwrap(), issued);

    // A credit takes from what is left, whichever way that runs: never more than all of it, and
    // never adding to it. The refusal says which it was.
    let positive = save(
        &mut app,
        draft(InvoiceKind::Invoice, BAKERY, "2027-01-10", sold("1", "50")),
    );
    let (positive_number, _) = issue(&mut app, &positive);
    let note = InvoiceKind::CreditNote;
    for (of, lines, why, credited, open) in [
        (&number, sold("-1", "60"), "more", "-71.40", "-59.50"),
        (&number, sold("1", "10"), "way", "11.90", "-59.50"),
        (&positive_number, sold("1", "60"), "more", "71.40", "59.50"),
        (&positive_number, sold("-1", "10"), "way", "-11.90", "59.50"),
    ] {
        let told = credit(&mut app, note, BAKERY, of, lines)
            .unwrap_err()
            .report();
        assert_eq!(told.code, "invoice.credit_exceeds");
        let said = ["number", "why", "credit", "open"].map(|name| told.details[name].as_str());
        assert_eq!(said, [of.as_str(), why, credited, open]);
    }
    let part = credit(&mut app, note, BAKERY, &number, sold("-1", "20")).unwrap();
    let credited = page(&app, &id);
    assert_eq!(credited.open, "-35.70");
    // The two refused stay drafts, so only this one is issued.
    let issued: Vec<&str> = credited
        .credited_by
        .iter()
        .filter(|one| one.state == InvoiceState::Issued)
        .map(|one| one.id.as_str())
        .collect();
    assert_eq!(issued, [part.as_str()]);
    assert_eq!(page(&app, &part).open, "0.00");
    let rest = credit(&mut app, note, BAKERY, &number, sold("-1", "30")).unwrap();
    assert_eq!(page(&app, &id).open, "0.00");
    assert_eq!(page(&app, &rest).open, "0.00");
    // The ordinary one is as it was.
    assert_eq!(page(&app, &positive).open, "59.50");

    // A bill for less than nothing, and the supplier's own credit of part of it.
    let bill = save(
        &mut app,
        draft(InvoiceKind::Bill, PAPER, "2027-01-10", bought("-1", "50")),
    );
    let (bill_number, bill_txn) = enter(&mut app, &bill);
    let owed_by_them = (
        "Liabilities:Accounts payable".to_owned(),
        "59.50".to_owned(),
    );
    assert_eq!(splits(&app, &bill_txn)[0], owed_by_them);
    let theirs = InvoiceKind::SupplierCredit;
    let part = credit(&mut app, theirs, PAPER, &bill_number, bought("-1", "20")).unwrap();
    assert_eq!(page(&app, &bill).open, "-35.70");
    assert_eq!(page(&app, &part).open, "0.00");
    assert!(app.verify_view().unwrap().healthy);
}

/// Issues or enters a draft, whichever its kind asks for.
fn post(app: &mut App, id: &str) -> Result<CommandResult, AppError> {
    let request = IssueInvoice {
        id: id.into(),
        rate: None,
    };
    match page(app, id).kind.side() {
        InvoiceSide::Sales => dispatch(app, Command::IssueInvoice(request)),
        InvoiceSide::Purchases => dispatch(app, Command::PostBill(request)),
    }
}

/// A draft credit of a document as the interface's "Credit" and "Record a credit" ask for one:
/// saying nothing of its lines, its currency, whether its prices include tax or its tax point.
fn credit_of(app: &mut App, id: &str, date: &str) -> String {
    let credited = page(app, id);
    let kind = match credited.kind {
        InvoiceKind::Invoice => InvoiceKind::CreditNote,
        _ => InvoiceKind::SupplierCredit,
    };
    let mut credit = draft(kind, &credited.contact.id, date, Vec::new());
    credit.credits = Some(id.into());
    save(app, credit)
}

/// Credits all of a document that way, checks that the credit undoes it to the cent, and that
/// undo and redo take back and give back both steps. An invoice is cancelled first, which comes
/// to the same, and that is taken back. Gives back the credit.
fn credited_in_full(app: &mut App, id: &str, date: &str) -> InvoicePage {
    let credited = page(app, id);
    let before = app.content_digest().unwrap();
    let figures = |page: &InvoicePage| {
        (
            page.currency.code.clone(),
            page.prices_include_tax,
            page.taxes.clone(),
            [&page.net, &page.tax, &page.rounding, &page.total].map(Clone::clone),
        )
    };
    if credited.kind == InvoiceKind::Invoice {
        let cancelled = dispatch(
            app,
            Command::CancelInvoice(CancelInvoice {
                id: id.into(),
                date: Some(date.into()),
            }),
        )
        .unwrap();
        let CommandResult::InvoiceCancelled(whole) = cancelled else {
            panic!("expected a cancellation, got {cancelled:?}");
        };
        let whole = page(app, &whole.id);
        assert_eq!(figures(&whole), figures(&credited));
        // The day its tax counts from is its own, as a credit's is.
        assert_eq!((whole.date.as_str(), &whole.supply_date), (date, &None));
        assert_eq!(page(app, id).open, "0.00");
        app.dispatch(Command::Undo).unwrap();
        assert_eq!(app.content_digest().unwrap(), before);
    }
    let credit = credit_of(app, id, date);
    let drafted = page(app, &credit);
    assert!(drafted.problems.is_empty(), "{:?}", drafted.problems);
    assert_eq!(figures(&drafted), figures(&credited));
    post(app, &credit).unwrap();
    let after = app.content_digest().unwrap();
    assert_eq!(figures(&page(app, &credit)), figures(&credited));
    assert_eq!(page(app, id).open, "0.00");

    for _ in 0..2 {
        app.dispatch(Command::Undo).unwrap();
    }
    assert_eq!(app.content_digest().unwrap(), before);
    for _ in 0..2 {
        app.dispatch(Command::Redo).unwrap();
    }
    assert_eq!(app.content_digest().unwrap(), after);
    page(app, &credit)
}

#[test]
fn a_credit_gives_its_prices_as_what_it_credits_does() {
    const BAKERY: &str = "Harbor Lane Bakery (made up)";
    const PAPER: &str = "Northmill Paper (made up)";
    const SHOP: &str = "Lakeside Shop (made up)";
    const KIOSK: &str = "Quay Kiosk (made up)";
    let mut app = studio();
    // Two whose prices usually include tax, beside the two whose do not.
    for (name, customer) in [(SHOP, true), (KIOSK, false)] {
        let mut input = contact(name, customer, !customer, false);
        input.prices_include_tax = true;
        dispatch(&mut app, Command::CreateContact(input)).unwrap();
    }
    let (income, costs) = ("Income:Other income", "Expenses:Other expenses");
    for (kind, contact, account, include_tax, total) in [
        // The contact's usual way, and the other.
        (InvoiceKind::Invoice, BAKERY, income, None, "141.61"),
        (InvoiceKind::Invoice, BAKERY, income, Some(true), "119.00"),
        (InvoiceKind::Invoice, SHOP, income, None, "119.00"),
        (InvoiceKind::Invoice, SHOP, income, Some(false), "141.61"),
        (InvoiceKind::Bill, PAPER, costs, None, "141.61"),
        (InvoiceKind::Bill, PAPER, costs, Some(true), "119.00"),
        (InvoiceKind::Bill, KIOSK, costs, None, "119.00"),
        (InvoiceKind::Bill, KIOSK, costs, Some(false), "141.61"),
    ] {
        let mut request = draft(
            kind,
            contact,
            "2027-01-10",
            vec![line("Work", "1", "119", account, "VAT19")],
        );
        request.prices_include_tax = include_tax;
        let id = save(&mut app, request);
        post(&mut app, &id).unwrap();
        assert_eq!(page(&app, &id).total, total, "{contact}, {include_tax:?}");
        credited_in_full(&mut app, &id, "2027-01-12");
    }

    // What a request says outright still wins: a refund agreed before tax, of an invoice whose
    // prices include it.
    let mut request = draft(
        InvoiceKind::Invoice,
        SHOP,
        "2027-01-10",
        vec![line("Work", "1", "119", income, "VAT19")],
    );
    request.prices_include_tax = Some(true);
    let id = save(&mut app, request);
    post(&mut app, &id).unwrap();
    let mut part = draft(
        InvoiceKind::CreditNote,
        SHOP,
        "2027-01-12",
        vec![line("Agreed refund", "1", "50", income, "VAT19")],
    );
    part.credits = Some(id.clone());
    part.prices_include_tax = Some(false);
    let part = save(&mut app, part);
    assert_eq!(page(&app, &part).total, "59.50");
    post(&mut app, &part).unwrap();
    assert_eq!(page(&app, &id).open, "59.50");
    assert!(app.verify_view().unwrap().healthy);
}

#[test]
fn a_credit_is_in_the_currency_of_what_it_credits() {
    const RHINE: &str = "Rhine Bindery (made up)";
    let mut app = studio();
    // Bought from and sold to, and usually in euros; but these documents are in dollars.
    let mut input = contact(RHINE, true, true, false);
    input.currency = "EUR".into();
    dispatch(&mut app, Command::CreateContact(input)).unwrap();
    let in_dollars = |kind, account| SaveInvoice {
        currency: Some("USD".into()),
        ..draft(
            kind,
            RHINE,
            "2027-01-10",
            vec![line("Binding", "1", "100", account, "VAT19")],
        )
    };
    for (kind, account) in [
        (InvoiceKind::Invoice, "Income:Other income"),
        (InvoiceKind::Bill, "Expenses:Other expenses"),
    ] {
        let id = save(&mut app, in_dollars(kind, account));
        post(&mut app, &id).unwrap();
        let credit = credited_in_full(&mut app, &id, "2027-01-12");
        assert_eq!(credit.currency.code, "USD");
    }

    // In another currency it could never be set against the invoice, and the draft says why.
    let id = save(
        &mut app,
        in_dollars(InvoiceKind::Invoice, "Income:Other income"),
    );
    let (number, _) = issue(&mut app, &id);
    let wrong = SaveInvoice {
        credits: Some(id.clone()),
        currency: Some("EUR".into()),
        ..draft(InvoiceKind::CreditNote, RHINE, "2027-01-12", Vec::new())
    };
    let credit = save(&mut app, wrong.clone());
    let told = post(&mut app, &credit).unwrap_err().report();
    assert_eq!(told.code, "invoice.credit_currency");
    assert_eq!(
        ["number", "wanted", "currency"].map(|name| told.details[name].as_str()),
        [number.as_str(), "USD", "EUR"]
    );
    assert_eq!(page(&app, &credit).problems, [told]);
    // Saved again without naming one, as the editor saves a draft, it is put right.
    let again = page(&app, &credit).lines[0].clone();
    save(
        &mut app,
        SaveInvoice {
            id: Some(credit.clone()),
            credits: None,
            currency: None,
            lines: vec![InvoiceLineInput {
                id: Some(again.id),
                ..line("Binding", "1", "100", "Income:Other income", "VAT19")
            }],
            ..wrong
        },
    );
    assert_eq!(page(&app, &credit).currency.code, "USD");
    post(&mut app, &credit).unwrap();
    assert_eq!(page(&app, &id).open, "0.00");
    assert!(app.verify_view().unwrap().healthy);
}

#[test]
fn a_draft_saved_again_keeps_its_currency_and_its_way_of_giving_prices() {
    const BAKERY: &str = "Harbor Lane Bakery (made up)";
    const RHINE: &str = "Rhine Bindery (made up)";
    let mut app = studio();
    let mut input = contact(RHINE, true, false, false);
    input.currency = "EUR".into();
    input.prices_include_tax = true;
    dispatch(&mut app, Command::CreateContact(input)).unwrap();
    let request = draft(
        InvoiceKind::Invoice,
        RHINE,
        "2027-01-10",
        vec![line("Binding", "1", "100", "Income:Other income", "VAT19")],
    );
    let says = |app: &App, id: &str| {
        let page = page(app, id);
        (page.currency.code, page.prices_include_tax, page.total)
    };
    // The contact's own way, where nothing else is said.
    let usual = save(&mut app, request.clone());
    let theirs = ("EUR".to_owned(), true, "100.00".to_owned());
    assert_eq!(says(&app, &usual), theirs);

    // Another way, said once: the editor, which has no field for the currency, sends none.
    let id = save(
        &mut app,
        SaveInvoice {
            currency: Some("USD".into()),
            prices_include_tax: Some(false),
            ..request.clone()
        },
    );
    let ours = ("USD".to_owned(), false, "119.00".to_owned());
    assert_eq!(says(&app, &id), ours);
    let again = SaveInvoice {
        id: Some(id.clone()),
        ..request
    };
    save(&mut app, again.clone());
    assert_eq!(says(&app, &id), ours);

    // Made out to another contact, it goes by that contact's way.
    save(
        &mut app,
        SaveInvoice {
            id: Some(usual.clone()),
            contact: BAKERY.into(),
            ..again
        },
    );
    assert_eq!(says(&app, &usual), ours);
}

#[test]
fn a_credit_is_taxed_at_the_rates_its_document_was() {
    const BAKERY: &str = "Harbor Lane Bakery (made up)";
    const PAPER: &str = "Northmill Paper (made up)";
    let mut app = studio();
    // Two rates lowered for the second half of 2026, as Germany's were in 2020.
    let values = |usual: &str, lowered: &str| -> Vec<TaxRateValueInput> {
        [
            ("2020-01-01", usual),
            ("2026-07-01", lowered),
            ("2027-01-01", usual),
        ]
        .map(|(from, rate)| TaxRateValueInput {
            id: None,
            from: from.into(),
            rate: rate.into(),
            source: String::new(),
        })
        .into()
    };
    let half_year = |code: &str, values: Vec<TaxRateValueInput>| TaxRateInput {
        code: code.into(),
        name: format!("{code} (made up)"),
        sales_account: "Liabilities:Sales tax payable".into(),
        purchases_account: "Assets:Input tax".into(),
        active: true,
        values,
    };
    let mut standard = String::new();
    for (code, usual, lowered) in [("FULL", "19", "16"), ("LOW", "7", "5")] {
        let saved = dispatch(
            &mut app,
            Command::SaveTaxRate(SaveTaxRate {
                id: None,
                rate: half_year(code, values(usual, lowered)),
            }),
        )
        .unwrap();
        let CommandResult::TaxRateSaved(made) = saved else {
            panic!("expected a rate, got {saved:?}");
        };
        if code == "FULL" {
            standard = made.id;
        }
        tax_code(&mut app, code, &[code], true, false);
    }
    tax_code(&mut app, "REVERSE", &["FULL"], true, true);
    let (income, costs) = ("Income:Other income", "Expenses:Other expenses");
    let work = |quantity, account, code| vec![line("Work", quantity, "100", account, code)];
    let rates = |page: &InvoicePage| -> Vec<(String, String)> {
        page.taxes
            .iter()
            .map(|tax| (tax.rate.clone(), tax.amount.clone()))
            .collect()
    };
    let at = |rate: &str, amount: &str| vec![(rate.to_owned(), amount.to_owned())];

    for (kind, contact, account, code) in [
        (InvoiceKind::Invoice, BAKERY, income, "FULL"),
        (InvoiceKind::Bill, PAPER, costs, "FULL"),
        // Its tax worked out by the buyer, beside the bill.
        (InvoiceKind::Bill, PAPER, costs, "REVERSE"),
    ] {
        for (date, supplied, credited_on, rate, amount) in [
            // Before the rate went back up, and credited after.
            ("2026-12-15", None, "2027-01-12", "16", "16.00"),
            // Before it went down, and credited while it was lower: never too little.
            ("2026-06-15", None, "2026-12-10", "19", "19.00"),
            // Invoiced after, for work done before.
            (
                "2027-01-05",
                Some("2026-12-20"),
                "2027-01-12",
                "16",
                "16.00",
            ),
        ] {
            let mut request = draft(kind, contact, date, work("1", account, code));
            request.supply_date = supplied.map(Into::into);
            let id = save(&mut app, request);
            post(&mut app, &id).unwrap();
            assert_eq!(rates(&page(&app, &id)), at(rate, amount));
            let credit = credited_in_full(&mut app, &id, credited_on);
            assert_eq!(rates(&credit), at(rate, amount));
            // The day its tax counts from is its own.
            assert_eq!(credit.supply_date, None);
        }
    }

    // Changed before it is issued, a credit keeps those rates: for part of a line, whatever day
    // its tax is to count from, and for a code the invoice did not charge, on the invoice's day.
    let id = save(
        &mut app,
        draft(
            InvoiceKind::Invoice,
            BAKERY,
            "2026-12-15",
            work("1", income, "FULL"),
        ),
    );
    issue(&mut app, &id);
    let credit = credit_of(&mut app, &id, "2027-01-12");
    let mut change = |supplied: Option<&str>, lines| {
        let mut request = draft(InvoiceKind::CreditNote, BAKERY, "2027-01-12", lines);
        request.id = Some(credit.clone());
        request.supply_date = supplied.map(Into::into);
        save(&mut app, request);
        rates(&page(&app, &credit))
    };
    assert_eq!(change(None, work("0.5", income, "FULL")), at("16", "8.00"));
    assert_eq!(
        change(Some("2027-01-10"), work("0.5", income, "FULL")),
        at("16", "8.00")
    );
    assert_eq!(change(None, work("0.5", income, "LOW")), at("5", "2.50"));

    // A rate put right after the invoice went out changes neither it nor what is credited.
    dispatch(
        &mut app,
        Command::SaveTaxRate(SaveTaxRate {
            id: Some(standard),
            rate: half_year("FULL", values("19", "15")),
        }),
    )
    .unwrap();
    assert_eq!(rates(&page(&app, &id)), at("16", "16.00"));
    let credit = credited_in_full(&mut app, &id, "2027-01-12");
    assert_eq!(rates(&credit), at("16", "16.00"));
    assert!(app.verify_view().unwrap().healthy);
}

#[test]
fn a_code_given_a_rate_since_credits_what_was_charged_without_one() {
    const BAKERY: &str = "Harbor Lane Bakery (made up)";
    let mut app = studio();
    // Set up without its rate, and an invoice sent before anyone noticed.
    tax_code(&mut app, "TOWN", &[], true, false);
    let work = |date| {
        let mut request = draft(
            InvoiceKind::Invoice,
            BAKERY,
            date,
            vec![line("Work", "1", "119", "Income:Other income", "TOWN")],
        );
        request.prices_include_tax = Some(true);
        request
    };
    let id = save(&mut app, work("2027-01-10"));
    issue(&mut app, &id);
    let taxes = app.tax_codes_view(&TaxCodesQuery::default()).unwrap();
    let town = taxes.codes.iter().find(|one| one.code.code == "TOWN");
    let town = town.unwrap().clone();
    dispatch(
        &mut app,
        Command::SaveTaxCode(SaveTaxCode {
            id: Some(town.id),
            code: TaxCodeInput {
                rates: vec!["VAT".into()],
                ..town.code
            },
        }),
    )
    .unwrap();

    // The invoice charged no tax, so its credit gives none back; what follows is taxed.
    let issued = page(&app, &id);
    assert_eq!(
        (issued.net.as_str(), issued.tax.as_str()),
        ("119.00", "0.00")
    );
    assert_eq!(issued.lines[0].net, "119.00");
    let credit = credited_in_full(&mut app, &id, "2027-01-12");
    assert_eq!(credit.tax, "0.00");
    let next = save(&mut app, work("2027-01-12"));
    let next = page(&app, &next);
    assert_eq!((next.net.as_str(), next.tax.as_str()), ("100.00", "19.00"));
    assert!(app.verify_view().unwrap().healthy);
}

#[test]
fn a_draft_credit_of_a_bill_taken_back_waits_for_it_with_its_tax() {
    let mut app = studio();
    let bill = save(
        &mut app,
        draft(
            InvoiceKind::Bill,
            "Northmill Paper (made up)",
            "2027-01-10",
            vec![line("Card", "1", "100", "Expenses:Other expenses", "VAT19")],
        ),
    );
    post(&mut app, &bill).unwrap();
    let credit = credit_of(&mut app, &bill, "2027-01-12");
    let reopen = Command::ReopenBill(InvoiceRef { id: bill.clone() });
    dispatch(&mut app, reopen).unwrap();

    // Nothing is kept of the bill's tax until it is entered again, so the credit is worked out
    // at the rates in force on its day, and cannot be entered.
    let waiting = page(&app, &credit);
    assert_eq!(
        (waiting.tax.as_str(), waiting.total.as_str()),
        ("19.00", "119.00")
    );
    assert_eq!(waiting.problems[0].code, "invoice.credits");
    assert_eq!(code_of(post(&mut app, &credit)), "invoice.credits");
    post(&mut app, &bill).unwrap();
    post(&mut app, &credit).unwrap();
    assert_eq!(page(&app, &bill).open, "0.00");
    assert!(app.verify_view().unwrap().healthy);
}

#[test]
fn a_rate_put_right_leaves_the_lines_of_what_was_issued_as_they_were() {
    let mut app = studio();
    let rate = |id: Option<String>, percent: &str| {
        Command::SaveTaxRate(SaveTaxRate {
            id,
            rate: TaxRateInput {
                code: "TOWN".into(),
                name: "Town (made up)".into(),
                sales_account: "Liabilities:Sales tax payable".into(),
                purchases_account: "Assets:Input tax".into(),
                active: true,
                values: vec![TaxRateValueInput {
                    id: None,
                    from: "2020-01-01".into(),
                    rate: percent.into(),
                    source: String::new(),
                }],
            },
        })
    };
    let CommandResult::TaxRateSaved(made) = dispatch(&mut app, rate(None, "25")).unwrap() else {
        panic!("expected a rate");
    };
    tax_code(&mut app, "TOWN", &["TOWN"], true, false);
    let nets = |app: &App, id: &str| -> Vec<String> {
        let page = page(app, id);
        page.lines.into_iter().map(|line| line.net).collect()
    };
    // Prices that include tax: each line's net is worked out from its rate.
    let mut documents = Vec::new();
    for (kind, contact, account) in [
        (
            InvoiceKind::Invoice,
            "Harbor Lane Bakery (made up)",
            "Income:Other income",
        ),
        (
            InvoiceKind::Bill,
            "Northmill Paper (made up)",
            "Expenses:Other expenses",
        ),
    ] {
        let mut request = draft(
            kind,
            contact,
            "2027-01-10",
            vec![
                line("Work", "1", "100", account, "TOWN"),
                line("Delivery", "1", "50", account, "TOWN"),
            ],
        );
        request.prices_include_tax = Some(true);
        let unposted = save(&mut app, request.clone());
        let id = save(&mut app, request);
        post(&mut app, &id).unwrap();
        assert_eq!(nets(&app, &id), ["80.00", "40.00"]);
        documents.push((id, unposted));
    }

    // The rate was wrong all along. What went out keeps what it said; a draft is put right.
    dispatch(&mut app, rate(Some(made.id), "20")).unwrap();
    for (id, unposted) in documents {
        assert_eq!(page(&app, &id).net, "120.00");
        assert_eq!(nets(&app, &id), ["80.00", "40.00"]);
        assert_eq!(nets(&app, &unposted), ["83.33", "41.67"]);
    }
}

#[test]
fn a_bill_is_entered_with_its_tax_reclaimed_or_part_of_its_cost_and_reopened() {
    let mut app = studio();
    // Reclaimed VAT goes to its own account; US sales tax is part of the cost.
    let mut bill = draft(
        InvoiceKind::Bill,
        "Northmill Paper (made up)",
        "2027-01-12",
        vec![
            line("Paper", "10", "20", "Expenses:Other expenses", "VAT19"),
            line("Ink", "1", "100", "Expenses:Other expenses", "SEA"),
        ],
    );
    bill.their_number = "NP-4471".into();
    let bill = save(&mut app, bill);
    let (number, txn) = enter(&mut app, &bill);
    assert_eq!(number, "BILL-2027-0001");
    // 200 at 19% is 38; 100 at 10.35% is 10.35 (6.50 and 3.85), part of the ink's cost.
    assert_eq!(page(&app, &bill).total, "348.35");
    assert_eq!(page(&app, &bill).their_number, "NP-4471");
    assert_eq!(
        splits(&app, &txn),
        [
            (
                "Liabilities:Accounts payable".to_owned(),
                "-348.35".to_owned()
            ),
            ("Expenses:Other expenses".to_owned(), "310.35".to_owned()),
            ("Assets:Input tax".to_owned(), "38.00".to_owned()),
        ]
    );

    // Entering kept the due date its terms gave.
    let entered = page(&app, &bill);
    assert_eq!(entered.due_typed, entered.due_date);
    assert!(entered.due_typed.is_some());

    // Back to a draft it keeps its number, and takes it again when entered. Its terms say again
    // when it is due, since no date was typed.
    let reopened = dispatch(
        &mut app,
        Command::ReopenBill(InvoiceRef { id: bill.clone() }),
    );
    assert!(matches!(reopened, Ok(CommandResult::BillReopened(_))));
    let draft = page(&app, &bill);
    assert_eq!(draft.state, InvoiceState::Draft);
    assert_eq!(draft.transaction, None);
    assert_eq!(draft.due_typed, None);
    assert_eq!(draft.due_date, entered.due_date);
    assert_eq!(draft.number, "BILL-2027-0001");
    // Its number stays given, so the draft cannot be deleted.
    assert_eq!(
        code_of(dispatch(
            &mut app,
            Command::DeleteInvoice(InvoiceRef { id: bill.clone() })
        )),
        "invoice.numbered"
    );
    assert_eq!(enter(&mut app, &bill).0, "BILL-2027-0001");
    assert!(app.verify_view().unwrap().healthy);
}

#[test]
fn tax_the_buyer_works_out_is_owed_and_reclaimed_at_once() {
    let mut app = studio();
    let bill = save(
        &mut app,
        draft(
            InvoiceKind::Bill,
            "Northmill Paper (made up)",
            "2027-01-12",
            vec![line(
                "Consulting",
                "1",
                "1000",
                "Expenses:Other expenses",
                "RC19",
            )],
        ),
    );
    let (_, txn) = enter(&mut app, &bill);
    // Nothing is owed to the supplier but the net; the 190 sits on both sides.
    assert_eq!(page(&app, &bill).total, "1000.00");
    assert_eq!(page(&app, &bill).tax, "0.00");
    assert_eq!(
        splits(&app, &txn),
        [
            (
                "Liabilities:Accounts payable".to_owned(),
                "-1000.00".to_owned()
            ),
            ("Expenses:Other expenses".to_owned(), "1000.00".to_owned()),
            ("Assets:Input tax".to_owned(), "190.00".to_owned()),
            (
                "Liabilities:Sales tax payable".to_owned(),
                "-190.00".to_owned()
            ),
        ]
    );
}

#[test]
fn a_voucher_owes_the_employee_all_but_what_went_on_the_company_card() {
    let mut app = studio();
    let mut card = line("Train", "1", "40", "Expenses:Transport", "");
    card.card = true;
    let voucher = save(
        &mut app,
        draft(
            InvoiceKind::Voucher,
            "Robin Vale (made up)",
            "2027-01-14",
            vec![
                line(
                    "Lunch with a client",
                    "1",
                    "25.50",
                    "Expenses:Dining out",
                    "",
                ),
                card,
            ],
        ),
    );
    let (number, txn) = enter(&mut app, &voucher);
    assert_eq!(number, "EXP-2027-0001");
    assert_eq!(
        splits(&app, &txn),
        [
            (
                "Liabilities:Accounts payable".to_owned(),
                "-25.50".to_owned()
            ),
            ("Liabilities:Credit card".to_owned(), "-40.00".to_owned()),
            ("Expenses:Dining out".to_owned(), "25.50".to_owned()),
            ("Expenses:Transport".to_owned(), "40.00".to_owned()),
        ]
    );
    // What is still owed is what the employee paid, not the voucher's total.
    let entered = page(&app, &voucher);
    assert_eq!(
        (entered.total.as_str(), entered.open.as_str()),
        ("65.50", "25.50")
    );
    let purchases = app
        .invoices_view(&InvoicesQuery {
            side: InvoiceSide::Purchases,
            kind: None,
            state: None,
            overdue: false,
            due: false,
            contact: None,
            job: None,
            search: String::new(),
            offset: 0,
            limit: None,
        })
        .unwrap();
    assert_eq!(purchases.invoices[0].open, "25.50");
    assert_eq!(purchases.tiles.to_reimburse, "25.50");
}

#[test]
fn undoing_what_went_out_asks_first() {
    let mut app = studio();
    let id = bakery_invoice(&mut app, "2027-01-15");
    issue(&mut app, &id);
    let marked = app
        .dispatch(Command::MarkSent(MarkSent {
            id: id.clone(),
            note: "By post".into(),
        }))
        .unwrap();
    assert!(marked.undo.undo.as_ref().is_some_and(|undo| undo.asks));
    assert_eq!(page(&app, &id).sends.len(), 1);

    assert_eq!(code_of(dispatch(&mut app, Command::Undo)), "undo.sent");
    assert_eq!(page(&app, &id).sends.len(), 1);
    let undone = app.dispatch(Command::UndoConfirmed).unwrap();
    assert!(matches!(undone.result, CommandResult::Undone(_)));
    assert!(page(&app, &id).sends.is_empty());
    // The issue itself, undone after it, needs nothing more.
    assert!(!undone.undo.undo.unwrap().asks);
    assert!(matches!(
        app.dispatch(Command::Undo).unwrap().result,
        CommandResult::Undone(_)
    ));
    assert_eq!(page(&app, &id).state, InvoiceState::Draft);
}

#[test]
fn prices_that_include_tax_post_their_net_and_tax() {
    let mut app = studio();
    let mut request = draft(
        InvoiceKind::Invoice,
        "Harbor Lane Bakery (made up)",
        "2027-01-15",
        vec![
            line("Workshop", "1", "119", "Income:Other income", "VAT19"),
            line("Workbook", "1", "0.03", "Income:Other income", "VAT19"),
        ],
    );
    request.prices_include_tax = Some(true);
    let id = save(&mut app, request);
    let (_, txn) = issue(&mut app, &id);
    let issued = page(&app, &id);
    // 119.03 with 19% in it: 100.03 net (100.0252), and 19.01 tax (19.0057): 119.04, so a cent
    // comes off as rounding, to the largest line's account.
    assert_eq!(
        (
            issued.net.as_str(),
            issued.tax.as_str(),
            issued.rounding.as_str(),
            issued.total.as_str()
        ),
        ("100.03", "19.01", "-0.01", "119.03")
    );
    assert_eq!(
        splits(&app, &txn),
        [
            ("Assets:Accounts receivable".to_owned(), "119.03".to_owned()),
            ("Income:Other income".to_owned(), "-100.02".to_owned()),
            (
                "Liabilities:Sales tax payable".to_owned(),
                "-19.01".to_owned()
            ),
        ]
    );
}

#[test]
fn what_stops_an_issue_is_said_before_any_number_is_given() {
    let mut app = studio();
    // Nothing to issue.
    let empty = save(
        &mut app,
        draft(
            InvoiceKind::Invoice,
            "Harbor Lane Bakery (made up)",
            "2027-01-15",
            vec![],
        ),
    );
    assert_eq!(page(&app, &empty).problems[0].code, "invoice.no_lines");
    assert_eq!(
        code_of(dispatch(
            &mut app,
            Command::IssueInvoice(IssueInvoice {
                id: empty,
                rate: None
            })
        )),
        "invoice.no_lines"
    );
    // A rate with no value on the tax point.
    let early = save(
        &mut app,
        draft(
            InvoiceKind::Invoice,
            "Harbor Lane Bakery (made up)",
            "2019-06-30",
            vec![line("Old work", "1", "10", "Income:Other income", "SEA")],
        ),
    );
    assert_eq!(
        code_of(dispatch(
            &mut app,
            Command::IssueInvoice(IssueInvoice {
                id: early.clone(),
                rate: None
            })
        )),
        "tax.no_rate"
    );
    // The preview says so too, and gives no number.
    let preview = app
        .invoice_preview(&IssueInvoice {
            id: early,
            rate: None,
        })
        .unwrap();
    assert_eq!(preview.problem.unwrap().code, "tax.no_rate");
    // An invoice is for a customer.
    assert_eq!(
        code_of(dispatch(
            &mut app,
            Command::SaveInvoice(Box::new(draft(
                InvoiceKind::Invoice,
                "Northmill Paper (made up)",
                "2027-01-15",
                vec![]
            )))
        )),
        "invoice.contact"
    );
    // A line needs a price.
    assert_eq!(
        code_of(dispatch(
            &mut app,
            Command::SaveInvoice(Box::new(draft(
                InvoiceKind::Invoice,
                "Harbor Lane Bakery (made up)",
                "2027-01-15",
                vec![line("Nothing", "1", "", "Income:Other income", "")]
            )))
        )),
        "invoice.line"
    );
    // No number was given to anything.
    let numbers: Vec<String> = app
        .invoices_view(&InvoicesQuery {
            side: InvoiceSide::Sales,
            kind: None,
            state: None,
            overdue: false,
            due: false,
            contact: None,
            job: None,
            search: String::new(),
            offset: 0,
            limit: None,
        })
        .unwrap()
        .invoices
        .into_iter()
        .map(|invoice| invoice.number)
        .filter(|number| !number.is_empty())
        .collect();
    assert!(numbers.is_empty(), "{numbers:?}");
}

#[test]
fn terms_set_when_an_invoice_falls_due_and_the_list_counts_what_is_owed() {
    let mut app = studio();
    dispatch(
        &mut app,
        Command::SaveTerms(SaveTerms {
            id: None,
            terms: TermsInput {
                name: "Net 30".into(),
                kind: TermsKindView::Days,
                due: 30,
                cutoff: 0,
                discount: String::new(),
                discount_days: 0,
                active: true,
            },
        }),
    )
    .unwrap();
    let mut late = draft(
        InvoiceKind::Invoice,
        "Harbor Lane Bakery (made up)",
        "2026-11-01",
        vec![line("Old job", "1", "100", "Income:Other income", "")],
    );
    late.terms = Some("Net 30".into());
    let late = save(&mut app, late);
    issue(&mut app, &late);
    assert_eq!(page(&app, &late).due_date.as_deref(), Some("2026-12-01"));
    let current = bakery_invoice(&mut app, "2027-01-15");
    issue(&mut app, &current);
    save(
        &mut app,
        draft(
            InvoiceKind::Invoice,
            "Harbor Lane Bakery (made up)",
            "2027-01-15",
            vec![],
        ),
    );

    let sales = app
        .invoices_view(&InvoicesQuery {
            side: InvoiceSide::Sales,
            kind: None,
            state: None,
            overdue: false,
            due: false,
            contact: None,
            job: None,
            search: String::new(),
            offset: 0,
            limit: None,
        })
        .unwrap();
    assert_eq!(sales.invoices.len(), 3);
    assert_eq!(sales.tiles.open, "1109.15");
    assert_eq!(
        (sales.tiles.overdue.as_str(), sales.tiles.overdue_count),
        ("100.00", 1)
    );
    assert_eq!(sales.tiles.drafts, 1);
    let overdue: Vec<&str> = sales
        .invoices
        .iter()
        .filter(|invoice| invoice.overdue)
        .map(|invoice| invoice.number.as_str())
        .collect();
    assert_eq!(overdue, ["INV-2026-0001"]);
    // Found by its number.
    let found = app
        .invoices_view(&InvoicesQuery {
            side: InvoiceSide::Sales,
            kind: None,
            state: None,
            overdue: false,
            due: false,
            contact: None,
            job: None,
            search: "2026-0001".into(),
            offset: 0,
            limit: None,
        })
        .unwrap();
    assert_eq!(found.invoices.len(), 1);
}

#[test]
fn tiles_are_of_the_whole_tab_however_its_list_is_narrowed() {
    const BAKERY: &str = "Harbor Lane Bakery (made up)";
    const ROBIN: &str = "Robin Vale (made up)";
    let mut app = studio();
    let work = |price| vec![line("Design work", "1", price, "Income:Other income", "")];
    let costs = |price| vec![line("Paper", "1", price, "Expenses:Other expenses", "")];
    // Sales: an invoice past due, a credit not yet set against it, a quote out, and a draft.
    let mut late = draft(InvoiceKind::Invoice, BAKERY, "2026-11-01", work("100"));
    late.due_date = Some("2026-12-01".into());
    let late = save(&mut app, late);
    issue(&mut app, &late);
    let credit = draft(InvoiceKind::CreditNote, BAKERY, "2027-01-10", work("30"));
    let credit = save(&mut app, credit);
    issue(&mut app, &credit);
    let mut quote = draft(InvoiceKind::Quote, BAKERY, "2027-01-10", work("500"));
    quote.due_date = Some("2027-02-15".into());
    let quote = save(&mut app, quote);
    dispatch(&mut app, Command::IssueQuote(InvoiceRef { id: quote })).unwrap();
    save(
        &mut app,
        draft(InvoiceKind::Invoice, BAKERY, "2027-01-15", vec![]),
    );
    // Purchases: a bill, and a voucher owed to an employee.
    for (kind, contact, price) in [
        (InvoiceKind::Bill, "Northmill Paper (made up)", "200"),
        (InvoiceKind::Voucher, ROBIN, "25.50"),
    ] {
        let id = save(&mut app, draft(kind, contact, "2027-01-12", costs(price)));
        enter(&mut app, &id);
    }

    let query = |side, kind, state, search: &str| InvoicesQuery {
        side,
        kind,
        state,
        overdue: false,
        due: false,
        contact: None,
        job: None,
        search: search.into(),
        offset: 0,
        limit: None,
    };
    let ask = |query: &InvoicesQuery| app.invoices_view(query).unwrap();
    let sales = ask(&query(InvoiceSide::Sales, None, None, "")).tiles;
    assert_eq!(
        (sales.open.as_str(), sales.overdue.as_str(), sales.drafts),
        ("70.00", "100.00", 1)
    );
    let purchases = ask(&query(InvoiceSide::Purchases, None, None, "")).tiles;
    assert_eq!(
        (purchases.open.as_str(), purchases.to_reimburse.as_str()),
        ("225.50", "25.50")
    );
    // Quotes ask for nothing to be paid, so they have tiles of their own, of every quote.
    let quotes = ask(&query(
        InvoiceSide::Sales,
        Some(InvoiceKind::Quote),
        None,
        "",
    ))
    .tiles;
    assert_eq!(
        (quotes.waiting.as_str(), quotes.open.as_str(), quotes.drafts),
        ("500.00", "0.00", 0)
    );

    let (invoice, credit_note) = (Some(InvoiceKind::Invoice), Some(InvoiceKind::CreditNote));
    let (quote, bill) = (Some(InvoiceKind::Quote), Some(InvoiceKind::Bill));
    let (drafts, cancelled) = (Some(InvoiceState::Draft), Some(InvoiceState::Cancelled));
    for (narrowed, listed, tiles) in [
        (query(InvoiceSide::Sales, None, drafts, ""), 1, &sales),
        (query(InvoiceSide::Sales, None, cancelled, ""), 0, &sales),
        (query(InvoiceSide::Sales, None, None, "nobody"), 0, &sales),
        (query(InvoiceSide::Sales, invoice, None, ""), 2, &sales),
        (query(InvoiceSide::Sales, credit_note, None, ""), 1, &sales),
        (query(InvoiceSide::Sales, quote, drafts, ""), 0, &quotes),
        (query(InvoiceSide::Sales, quote, None, "nobody"), 0, &quotes),
        (query(InvoiceSide::Purchases, bill, None, ""), 1, &purchases),
        (
            query(InvoiceSide::Purchases, None, drafts, ""),
            0,
            &purchases,
        ),
        // A side has no documents of the other's kinds, quotes included.
        (query(InvoiceSide::Sales, bill, None, ""), 0, &sales),
        (
            query(InvoiceSide::Purchases, invoice, None, ""),
            0,
            &purchases,
        ),
        (
            query(InvoiceSide::Purchases, quote, None, ""),
            0,
            &purchases,
        ),
    ] {
        let view = ask(&narrowed);
        assert_eq!(
            (view.invoices.len(), &view.tiles),
            (listed, tiles),
            "{narrowed:?}"
        );
    }

    // A contact says whose documents they are, so the tiles are of theirs alone.
    let mut of_robin = query(InvoiceSide::Purchases, None, drafts, "");
    of_robin.contact = Some(ROBIN.into());
    let of_robin = ask(&of_robin);
    assert_eq!(
        (of_robin.invoices.len(), of_robin.tiles.open.as_str()),
        (0, "25.50")
    );
}

#[test]
fn overdue_lists_only_what_is_owed_past_its_day_as_the_tile_counts_it() {
    const BAKERY: &str = "Harbor Lane Bakery (made up)";
    const PAPER: &str = "Northmill Paper (made up)";
    let mut app = studio();
    let work = |price| vec![line("Design work", "1", price, "Income:Other income", "")];
    let costs = |price| vec![line("Paper", "1", price, "Expenses:Other expenses", "")];
    let due = |mut request: SaveInvoice, on: &str| {
        request.due_date = Some(on.into());
        request
    };
    // Today is 2027-01-15. Two invoices are past due and one is not yet; a draft, a credit note
    // and a quote are past their day too, though none of them is owed.
    let mut late = Vec::new();
    for (date, on) in [("2026-11-01", "2026-12-01"), ("2026-12-20", "2027-01-05")] {
        let id = save(
            &mut app,
            due(draft(InvoiceKind::Invoice, BAKERY, date, work("100")), on),
        );
        late.push(issue(&mut app, &id).0);
    }
    let current = due(
        draft(InvoiceKind::Invoice, BAKERY, "2027-01-10", work("40")),
        "2027-02-09",
    );
    let current = save(&mut app, current);
    issue(&mut app, &current);
    let unsent = due(
        draft(InvoiceKind::Invoice, BAKERY, "2026-11-01", work("70")),
        "2026-12-01",
    );
    save(&mut app, unsent);
    let credit = save(
        &mut app,
        draft(InvoiceKind::CreditNote, BAKERY, "2026-11-15", work("30")),
    );
    issue(&mut app, &credit);
    let quote = due(
        draft(InvoiceKind::Quote, BAKERY, "2026-12-01", work("500")),
        "2026-12-31",
    );
    let quote = save(&mut app, quote);
    dispatch(&mut app, Command::IssueQuote(InvoiceRef { id: quote })).unwrap();
    // Purchases: a bill past due, and one not yet.
    let bill = due(
        draft(InvoiceKind::Bill, PAPER, "2026-12-01", costs("200")),
        "2026-12-31",
    );
    let bill = save(&mut app, bill);
    let late_bill = enter(&mut app, &bill).0;
    let next = due(
        draft(InvoiceKind::Bill, PAPER, "2027-01-12", costs("80")),
        "2027-02-11",
    );
    let next = save(&mut app, next);
    enter(&mut app, &next);

    let query = |side, kind, state| InvoicesQuery {
        side,
        kind,
        state,
        overdue: true,
        due: false,
        contact: None,
        job: None,
        search: String::new(),
        offset: 0,
        limit: None,
    };
    let ask = |query: &InvoicesQuery| app.invoices_view(query).unwrap();
    let numbers = |view: &InvoicesView| -> Vec<String> {
        view.invoices.iter().map(|one| one.number.clone()).collect()
    };
    let sales = ask(&query(InvoiceSide::Sales, None, None));
    // Newest first, as every list is, and just what the tile counts.
    assert_eq!(numbers(&sales), [late[1].clone(), late[0].clone()]);
    assert!(
        sales
            .invoices
            .iter()
            .all(|one| one.overdue && one.open == "100.00")
    );
    assert_eq!(
        (sales.tiles.overdue.as_str(), sales.tiles.overdue_count),
        ("200.00", 2)
    );
    // The figures the list leads with are of every document, however it is narrowed.
    let every = ask(&InvoicesQuery {
        overdue: false,
        ..query(InvoiceSide::Sales, None, None)
    });
    assert_eq!((every.match_count, &every.tiles), (6, &sales.tiles));
    for (kind, state, listed) in [
        (Some(InvoiceKind::Invoice), None, 2),
        (None, Some(InvoiceState::Issued), 2),
        // A draft is not yet owed, a credit is never due, and a quote past its day expired.
        (None, Some(InvoiceState::Draft), 0),
        (Some(InvoiceKind::CreditNote), None, 0),
        (Some(InvoiceKind::Quote), None, 0),
    ] {
        let view = ask(&query(InvoiceSide::Sales, kind, state));
        assert_eq!(view.match_count, listed, "{kind:?} {state:?}");
    }
    let quotes = ask(&InvoicesQuery {
        overdue: false,
        ..query(InvoiceSide::Sales, Some(InvoiceKind::Quote), None)
    });
    assert_eq!(quotes.tiles.expired_count, 1);

    let purchases = ask(&query(InvoiceSide::Purchases, None, None));
    assert_eq!(numbers(&purchases), [late_bill]);
    assert_eq!(
        (
            purchases.tiles.overdue.as_str(),
            purchases.tiles.overdue_count
        ),
        ("200.00", 1)
    );
}

/// A document of one line: its kind, who it is with, its date, the day it is due, and what it
/// comes to.
type Made<'a> = (InvoiceKind, &'a str, &'a str, Option<&'a str>, &'a str);

#[test]
fn a_document_below_nothing_counts_against_what_is_owed_and_is_never_due() {
    const BAKERY: &str = "Harbor Lane Bakery (made up)";
    const PAPER: &str = "Northmill Paper (made up)";
    const ROBIN: &str = "Robin Vale (made up)";
    use InvoiceKind::{Bill, CreditNote, Invoice, Quote, SupplierCredit, Voucher};
    let mut app = studio();
    // A line's price is never below nought, but how many there are of it may be. Each document
    // has one line: its date, the day it is due where it has one, and what it comes to, newest
    // first as every list is. Today is 2027-01-15.
    let sold = [
        // A credit, and one below nothing, which the bakery owes.
        (CreditNote, BAKERY, "2027-01-08", None, "-5.00"),
        (CreditNote, BAKERY, "2027-01-07", None, "15.00"),
        // An invoice due within seven days, and one as soon that the bakery is owed.
        (Invoice, BAKERY, "2027-01-06", Some("2027-01-21"), "-40.00"),
        (Invoice, BAKERY, "2027-01-05", Some("2027-01-20"), "250.00"),
        // The same two ways past their day.
        (Invoice, BAKERY, "2026-12-20", Some("2027-01-05"), "-30.00"),
        (Invoice, BAKERY, "2026-11-01", Some("2026-12-01"), "100.00"),
    ];
    let bought = [
        // A claim due today, and one for less than nothing, which the employee owes.
        (Voucher, ROBIN, "2027-01-15", None, "25.50"),
        (Voucher, ROBIN, "2027-01-10", None, "-5.50"),
        (SupplierCredit, PAPER, "2027-01-07", None, "-8.00"),
        (SupplierCredit, PAPER, "2027-01-06", None, "12.00"),
        (Bill, PAPER, "2027-01-05", Some("2027-01-18"), "-20.00"),
        (Bill, PAPER, "2027-01-04", Some("2027-01-20"), "60.00"),
        (Bill, PAPER, "2026-12-02", Some("2027-01-02"), "-50.00"),
        (Bill, PAPER, "2026-12-01", Some("2026-12-31"), "200.00"),
    ];
    let made = |app: &mut App, (kind, contact, date, due, comes_to): Made| {
        let (quantity, price) = match comes_to.strip_prefix('-') {
            Some(price) => ("-1", price),
            None => ("1", comes_to),
        };
        let account = match kind {
            Bill | SupplierCredit | Voucher => "Expenses:Other expenses",
            _ => "Income:Other income",
        };
        let lines = vec![line("Work", quantity, price, account, "")];
        let mut request = draft(kind, contact, date, lines);
        request.due_date = due.map(Into::into);
        save(app, request)
    };
    let mut pages = Vec::new();
    for one in sold.into_iter().chain(bought) {
        let id = made(&mut app, one);
        match one.0 {
            Invoice | CreditNote => issue(&mut app, &id),
            _ => enter(&mut app, &id),
        };
        pages.push((id, one.4));
    }
    let ask = |app: &App, side, kind, overdue, due| {
        app.invoices_view(&InvoicesQuery {
            side,
            kind,
            state: None,
            overdue,
            due,
            contact: None,
            job: None,
            search: String::new(),
            offset: 0,
            limit: None,
        })
        .unwrap()
    };
    let listed = |view: &InvoicesView| -> Vec<(String, String, bool)> {
        view.invoices
            .iter()
            .map(|one| (one.total.clone(), one.open.clone(), one.overdue))
            .collect()
    };
    let rows = |amounts: &[(&str, bool)]| -> Vec<(String, String, bool)> {
        amounts
            .iter()
            .map(|(amount, late)| ((*amount).to_owned(), (*amount).to_owned(), *late))
            .collect()
    };

    // What is open on each is what it comes to, below nothing or not, and only what is owed is
    // ever late.
    let sales = ask(&app, InvoiceSide::Sales, None, false, false);
    assert_eq!(
        listed(&sales),
        rows(&[
            ("-5.00", false),
            ("15.00", false),
            ("-40.00", false),
            ("250.00", false),
            ("-30.00", false),
            ("100.00", true),
        ])
    );
    // 100, 250 and 5 owed to the business, less 30, 40 and 15 that the bakery is owed.
    let tiles = &sales.tiles;
    assert_eq!(
        (
            tiles.open.as_str(),
            (tiles.overdue.as_str(), tiles.overdue_count),
            tiles.due_soon.as_str(),
            tiles.this_month.as_str()
        ),
        ("270.00", ("100.00", 1), "250.00", "200.00")
    );
    let purchases = ask(&app, InvoiceSide::Purchases, None, false, false);
    assert_eq!(
        listed(&purchases),
        rows(&[
            ("25.50", false),
            ("-5.50", false),
            ("-8.00", false),
            ("12.00", false),
            ("-20.00", false),
            ("60.00", false),
            ("-50.00", false),
            ("200.00", true),
        ])
    );
    let tiles = &purchases.tiles;
    assert_eq!(
        (
            tiles.open.as_str(),
            (tiles.overdue.as_str(), tiles.overdue_count),
            tiles.due_soon.as_str(),
            tiles.this_month.as_str(),
            tiles.to_reimburse.as_str()
        ),
        ("206.00", ("200.00", 1), "85.50", "56.00", "20.00")
    );
    // Asked for what is late, or due within seven days, the lists leave them out too.
    for (side, overdue, due, wanted) in [
        (InvoiceSide::Sales, true, false, &["100.00"][..]),
        (InvoiceSide::Sales, false, true, &["250.00", "100.00"]),
        (InvoiceSide::Purchases, true, false, &["200.00"]),
        (
            InvoiceSide::Purchases,
            false,
            true,
            &["25.50", "60.00", "200.00"],
        ),
    ] {
        let view = ask(&app, side, None, overdue, due);
        let amounts: Vec<&str> = view.invoices.iter().map(|one| one.open.as_str()).collect();
        assert_eq!(amounts, wanted, "{side:?}");
    }
    for (id, comes_to) in &pages {
        let page = page(&app, id);
        assert_eq!(
            (page.total.as_str(), page.open.as_str()),
            (*comes_to, *comes_to)
        );
    }

    // A draft is owed nothing until it is issued: the list says what it would leave open, and
    // the figures leave it out. A quote below nothing takes from what the others come to.
    let unsent = made(&mut app, (Invoice, BAKERY, "2027-01-15", None, "-70.00"));
    let unsent = page(&app, &unsent);
    assert_eq!(
        (unsent.total.as_str(), unsent.open.as_str()),
        ("-70.00", "0.00")
    );
    for comes_to in ["320.00", "-20.00"] {
        let quote = made(&mut app, (Quote, BAKERY, "2027-01-15", None, comes_to));
        dispatch(&mut app, Command::IssueQuote(InvoiceRef { id: quote })).unwrap();
    }
    let sales = ask(&app, InvoiceSide::Sales, Some(Invoice), false, false);
    assert_eq!(sales.invoices[0].open, "-70.00");
    assert_eq!(
        (sales.tiles.open.as_str(), sales.tiles.drafts),
        ("270.00", 1)
    );
    let quotes = ask(&app, InvoiceSide::Sales, Some(Quote), false, false);
    assert_eq!(
        (quotes.tiles.waiting.as_str(), quotes.tiles.waiting_count),
        ("300.00", 2)
    );
    assert!(app.verify_view().unwrap().healthy);
}

#[test]
fn a_list_is_sent_a_window_at_a_time_and_every_window_counts_the_whole_list() {
    const BAKERY: &str = "Harbor Lane Bakery (made up)";
    let mut app = studio();
    let work = |price| vec![line("Design work", "1", price, "Income:Other income", "")];
    // Seven invoices over four days: two of them drafts, three of them for menu boards.
    for (day, price, notes, issued) in [
        ("2027-01-04", "10", "Menu boards", true),
        ("2027-01-05", "20", "Shop front", true),
        ("2027-01-05", "30", "Menu boards", false),
        ("2027-01-06", "40", "Shop front", true),
        ("2027-01-07", "50", "Menu boards", true),
        ("2027-01-07", "60", "Shop front", false),
        ("2027-01-07", "70", "Shop front", true),
    ] {
        let mut request = draft(InvoiceKind::Invoice, BAKERY, day, work(price));
        request.notes = notes.into();
        let id = save(&mut app, request);
        if issued {
            issue(&mut app, &id);
        }
    }
    let ask = |app: &App, state, search: &str, offset, limit| {
        app.invoices_view(&InvoicesQuery {
            side: InvoiceSide::Sales,
            kind: None,
            state,
            overdue: false,
            due: false,
            contact: None,
            job: None,
            search: search.into(),
            offset,
            limit,
        })
        .unwrap()
    };
    let ids = |view: &InvoicesView| -> Vec<String> {
        view.invoices
            .iter()
            .map(|invoice| invoice.id.clone())
            .collect()
    };
    let purchases = |app: &App| {
        app.invoices_view(&InvoicesQuery {
            side: InvoiceSide::Purchases,
            kind: None,
            state: None,
            overdue: false,
            due: false,
            contact: None,
            job: None,
            search: String::new(),
            offset: 0,
            limit: Some(3),
        })
        .unwrap()
    };
    // Asked for no number of them, every one comes.
    let whole = ask(&app, None, "", 0, None);
    assert_eq!(
        (whole.invoices.len(), whole.match_count, whole.offset),
        (7, 7, 0)
    );

    // Windows of three, one after the other, are the whole list in its order, and each counts
    // all of it and leads with the figures of all of it.
    let mut paged = Vec::new();
    for offset in [0, 3, 6] {
        let window = ask(&app, None, "", offset, Some(3));
        assert_eq!((window.match_count, window.offset), (7, offset));
        assert_eq!(window.tiles, whole.tiles);
        paged.extend(ids(&window));
    }
    assert_eq!(paged, ids(&whole));
    // A window past the end is empty and starts at the end; a window of none still counts.
    let past = ask(&app, None, "", 9, Some(3));
    assert_eq!(
        (past.invoices.len(), past.match_count, past.offset),
        (0, 7, 7)
    );
    let none = ask(&app, None, "", 0, Some(0));
    assert_eq!(
        (none.invoices.len(), none.match_count, &none.tiles),
        (0, 7, &whole.tiles)
    );

    // Words and a state narrow the whole list before a window is taken from it.
    let menus = ask(&app, None, "MENU", 0, None);
    assert_eq!(menus.match_count, 3);
    let first = ask(&app, None, "MENU", 0, Some(2));
    let rest = ask(&app, None, "menu", 2, Some(2));
    assert_eq!((first.match_count, rest.match_count), (3, 3));
    assert_eq!([ids(&first), ids(&rest)].concat(), ids(&menus));
    let drafts = ask(&app, Some(InvoiceState::Draft), "", 1, Some(1));
    assert_eq!((drafts.match_count, drafts.invoices.len()), (2, 1));
    let menu_drafts = ask(&app, Some(InvoiceState::Draft), "menu", 0, Some(5));
    assert_eq!(menu_drafts.match_count, 1);

    // Sales is kept while Purchases is asked for, and found as it was on coming back.
    assert_eq!(purchases(&app).match_count, 0);
    let again = ask(&app, None, "", 0, None);
    assert_eq!((ids(&again), &again.tiles), (ids(&whole), &whole.tiles));

    // The next window asked for has the change made since, though Purchases was asked for in
    // between: a draft issued is a draft no longer.
    let issued = drafts.invoices[0].id.clone();
    issue(&mut app, &issued);
    assert_eq!(purchases(&app).match_count, 0);
    let drafts = ask(&app, Some(InvoiceState::Draft), "", 0, Some(1));
    assert_eq!((drafts.match_count, drafts.tiles.drafts), (1, 1));
    let whole = ask(&app, None, "", 0, None);
    let found = whole.invoices.iter().find(|invoice| invoice.id == issued);
    assert_eq!(
        found.map(|invoice| invoice.state),
        Some(InvoiceState::Issued)
    );
}
