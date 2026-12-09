//! Payments and open items driven the way the interface drives them: money received and paid,
//! refunds, early-payment discounts, write-offs, money in another currency, credits set against
//! invoices and taken apart again, payments changed and deleted, and what ageing, the register,
//! a contact's page and the Payments tab make of it all. Every name and figure here is made up.

use std::sync::atomic::{AtomicU64, Ordering};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use books_app::api::{
    AgeBasis, AgeingQuery, Allocate, BusinessDetailsInput, ChooseForLine, Command, CommandResult,
    ContactInput, ContactRef, CreateAccount, DeleteTransaction, DocumentFormat, EditContact,
    EditPayment, EditTransaction, EnterLines, ImportStatement, InboxQuery, InboxRow, InboxShow,
    InvoiceKind, InvoiceLineInput, InvoicePage, InvoiceRef, InvoiceSide, InvoicesQuery,
    IssueInvoice, NewSplit, OpenItemKind, OpenItemView, OpenItemsQuery, OverviewQuery,
    OverviewView, PaymentDraftQuery, PaymentDraftView, PaymentKind, PaymentShare, PaymentsQuery,
    PostTransaction, Proposal, ProposalLevel, RecordPayment, RegisterQuery, SaveInvoice,
    SaveTaxCode, SaveTaxRate, SaveTerms, SetPrice, StatementFile, StatementReading, TaxCodeInput,
    TaxRateInput, TaxRateValueInput, TermsInput, TermsKindView, TransactionChange, Unallocate,
};
use books_app::{App, AppError, Environment, Identity, NewBook};
use books_domain::ErrorCode;
use jiff::Timestamp;
use uuid::Uuid;

const BAKERY: &str = "Harbor Lane Bakery (made up)";
const FLORIST: &str = "Cedar Row Florist (made up)";
const PAPER: &str = "Northmill Paper (made up)";
const ROBIN: &str = "Robin Vale (made up)";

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

fn account(app: &mut App, name: &str, parent: &str, commodity: Option<&str>) {
    dispatch(
        app,
        Command::CreateAccount(CreateAccount {
            name: name.into(),
            parent: Some(parent.into()),
            kind: None,
            commodity: commodity.map(Into::into),
            code: None,
            placeholder: false,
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

fn tax_code(app: &mut App, code: &str, rates: &[&str], recoverable: bool, discount_lowers: bool) {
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
                self_assessed: false,
                category: String::new(),
                exemption_code: String::new(),
                exemption_reason: String::new(),
                discount_lowers,
                notes: Default::default(),
                active: true,
                rates: rates.iter().map(|rate| (*rate).to_owned()).collect(),
            },
        }),
    )
    .unwrap();
}

fn details(discounts: bool) -> BusinessDetailsInput {
    let mut details = BusinessDetailsInput {
        name: "Harbor Lane Studio (made up)".into(),
        receivable: "Assets:Accounts receivable".into(),
        payable: "Liabilities:Accounts payable".into(),
        ..BusinessDetailsInput::default()
    };
    if discounts {
        details.discount_allowed = "Expenses:Discounts allowed".into();
        details.discount_received = "Income:Discounts received".into();
        details.write_off = "Expenses:Write-offs".into();
    }
    details
}

/// A made-up studio: two customers, a supplier and an employee; a sales tax adding up a state's
/// rate and a made-up city's, which a discount leaves alone, and a VAT-like rate it lowers.
/// Nowhere is said yet for discounts and write-offs to go.
fn studio() -> App {
    let new = NewBook {
        name: "Studio".into(),
        currency: "USD".into(),
        starter_accounts: true,
    };
    let identity = Identity {
        device_id: "device-a".into(),
        actor: "tester".into(),
    };
    let mut app = App::in_memory(&new, identity, Box::<TestEnvironment>::default()).unwrap();
    dispatch(&mut app, Command::SetBusinessDetails(details(false))).unwrap();
    account(&mut app, "Sales tax payable", "Liabilities", None);
    account(&mut app, "Input tax", "Assets", None);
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
    tax_code(&mut app, "VAT19", &["VAT"], true, true);
    for (name, customer, supplier, employee) in [
        (BAKERY, true, false, false),
        (FLORIST, true, false, false),
        (PAPER, false, true, false),
        (ROBIN, false, false, true),
    ] {
        let mut input = contact(name, customer, supplier, employee);
        if employee {
            input.card_account = "Liabilities:Credit card".into();
        }
        dispatch(&mut app, Command::CreateContact(input)).unwrap();
    }
    app
}

/// Says where discounts and write-offs go.
fn discount_accounts(app: &mut App) {
    account(app, "Discounts allowed", "Expenses", None);
    account(app, "Write-offs", "Expenses", None);
    account(app, "Discounts received", "Income", None);
    dispatch(app, Command::SetBusinessDetails(details(true))).unwrap();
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

/// Issues a draft invoice or credit note: its number and its transaction.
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

/// Enters a draft bill, supplier's credit or voucher: its number and its transaction.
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

/// An invoice of one untaxed line, issued: the document and its transaction.
fn invoice_for(app: &mut App, contact: &str, date: &str, price: &str) -> (String, String) {
    let id = save(
        app,
        draft(
            InvoiceKind::Invoice,
            contact,
            date,
            vec![line("Design work", "1", price, "Income:Other income", "")],
        ),
    );
    let (_, txn) = issue(app, &id);
    (id, txn)
}

/// The bakery's usual invoice: 914.97 and 94.18 of sales tax, 1,009.15 in all.
fn bakery_invoice(app: &mut App, date: &str) -> String {
    save(
        app,
        draft(
            InvoiceKind::Invoice,
            BAKERY,
            date,
            vec![
                line("Design work", "10", "85", "Income:Other income", "SEA"),
                line("Printing", "3", "19.99", "Income:Other income", "SEA"),
                line("Delivery", "", "5", "Income:Other income", ""),
            ],
        ),
    )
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

fn pairs(expected: &[(&str, &str)]) -> Vec<(String, String)> {
    expected
        .iter()
        .map(|(account, value)| ((*account).to_owned(), (*value).to_owned()))
        .collect()
}

/// A payment through Checking, settling the items given by their transactions.
fn payment(
    contact: &str,
    kind: PaymentKind,
    date: &str,
    amount: &str,
    shares: &[(&str, &str)],
) -> RecordPayment {
    RecordPayment {
        contact: contact.into(),
        kind,
        date: date.into(),
        account: "Assets:Checking".into(),
        amount: amount.into(),
        owed_account: None,
        shares: shares
            .iter()
            .map(|(item, amount)| PaymentShare {
                item: (*item).into(),
                amount: (*amount).into(),
                discount: String::new(),
            })
            .collect(),
        write_off: String::new(),
        rate: None,
        number: String::new(),
        description: String::new(),
        line: None,
    }
}

fn pay(app: &mut App, request: RecordPayment) -> String {
    match dispatch(app, Command::RecordPayment(Box::new(request))).unwrap() {
        CommandResult::PaymentRecorded(made) => made.id,
        other => panic!("expected a payment, got {other:?}"),
    }
}

fn refused(app: &mut App, request: RecordPayment) -> String {
    code_of(dispatch(app, Command::RecordPayment(Box::new(request))))
}

fn allocate(from: &str, to: &[(&str, &str)]) -> Command {
    Command::Allocate(Allocate {
        from: from.into(),
        account: None,
        to: to
            .iter()
            .map(|(item, amount)| PaymentShare {
                item: (*item).into(),
                amount: (*amount).into(),
                discount: String::new(),
            })
            .collect(),
    })
}

fn open_items(app: &App, contact: &str, settled: bool) -> Vec<OpenItemView> {
    app.open_items_view(&OpenItemsQuery {
        contact: Some(contact.into()),
        side: None,
        on: None,
        settled,
    })
    .unwrap()
    .items
}

fn drawer(app: &App, query: PaymentDraftQuery) -> PaymentDraftView {
    let view = app.payment_draft(&query).unwrap();
    assert!(view.problem.is_none(), "{:?}", view.problem);
    view
}

fn received_draft(date: &str, amount: Option<&str>) -> PaymentDraftQuery {
    PaymentDraftQuery {
        contact: BAKERY.into(),
        kind: PaymentKind::Received,
        date: Some(date.into()),
        amount: amount.map(Into::into),
        account: None,
        transaction: None,
        line: None,
        items: Vec::new(),
    }
}

fn register(app: &App, account: &str) -> books_app::api::RegisterView {
    app.register_view(&RegisterQuery {
        account: account.into(),
        filter: String::new(),
        offset: 0,
        limit: 100,
        subaccounts: false,
        with: Vec::new(),
        currency: None,
        on: None,
    })
    .unwrap()
}

#[test]
fn a_payment_settles_an_invoice_and_undo_takes_it_back_whole() {
    let mut app = studio();
    let id = bakery_invoice(&mut app, "2027-01-05");
    let (number, invoice_txn) = issue(&mut app, &id);
    let before = app.content_digest().unwrap();

    let paid = pay(
        &mut app,
        payment(
            BAKERY,
            PaymentKind::Received,
            "2027-01-10",
            "1009.15",
            &[(&invoice_txn, "1009.15")],
        ),
    );
    // Money in, and what the bakery owes down by as much.
    assert_eq!(
        splits(&app, &paid),
        pairs(&[
            ("Assets:Checking", "1009.15"),
            ("Assets:Accounts receivable", "-1009.15"),
        ])
    );
    let view = app.transaction_view(&paid).unwrap();
    assert_eq!(
        view.contact.map(|contact| contact.name).as_deref(),
        Some(BAKERY)
    );
    assert_eq!(view.description, BAKERY);
    let settled = page(&app, &id);
    assert_eq!(settled.open, "0.00");
    assert_eq!(settled.settled_by.len(), 1);
    assert_eq!(settled.settled_by[0].transaction, paid);
    assert_eq!(settled.settled_by[0].kind, OpenItemKind::Payment);
    assert_eq!(settled.settled_by[0].amount, "1009.15");

    // Nothing is open with the bakery now; both items are among the settled ones.
    assert!(open_items(&app, BAKERY, false).is_empty());
    let all = open_items(&app, BAKERY, true);
    assert_eq!(all.len(), 2);
    assert_eq!(
        (all[0].kind, all[0].number.as_str()),
        (OpenItemKind::Invoice, number.as_str())
    );
    assert_eq!(all[1].kind, OpenItemKind::Payment);
    assert_eq!(
        all[1].money.as_ref().map(|account| account.path.as_str()),
        Some("Assets:Checking")
    );
    assert!(app.verify_view().unwrap().healthy);

    // Undo takes the payment and what it settled back together; redo brings both again.
    app.dispatch(Command::Undo).unwrap();
    assert_eq!(app.content_digest().unwrap(), before);
    assert_eq!(page(&app, &id).open, "1009.15");
    assert!(page(&app, &id).settled_by.is_empty());
    app.dispatch(Command::Redo).unwrap();
    assert_eq!(page(&app, &id).open, "0.00");
    assert!(app.verify_view().unwrap().healthy);
}

#[test]
fn what_is_not_shared_out_waits_on_account_until_set_against_the_next_invoice() {
    let mut app = studio();
    let first = bakery_invoice(&mut app, "2027-01-05");
    let (first_number, first_txn) = issue(&mut app, &first);
    pay(
        &mut app,
        payment(
            BAKERY,
            PaymentKind::Received,
            "2027-01-08",
            "500",
            &[(&first_txn, "500")],
        ),
    );
    assert_eq!(page(&app, &first).open, "509.15");
    let over = pay(
        &mut app,
        payment(
            BAKERY,
            PaymentKind::Received,
            "2027-01-10",
            "600",
            &[(&first_txn, "509.15")],
        ),
    );
    assert_eq!(page(&app, &first).open, "0.00");

    // The 90.85 left over is a credit the bakery has with the business.
    let open = open_items(&app, BAKERY, false);
    assert_eq!(open.len(), 1);
    assert_eq!(
        (
            open[0].transaction.as_str(),
            open[0].kind,
            open[0].open.as_str()
        ),
        (over.as_str(), OpenItemKind::Payment, "-90.85")
    );
    let contact = app
        .contact_page_view(&ContactRef { id: BAKERY.into() })
        .unwrap();
    assert_eq!(
        (
            contact.tiles.owes_you.as_str(),
            contact.tiles.credit.as_str()
        ),
        ("-90.85", "90.85")
    );
    assert_eq!(contact.tiles.sales_this_year, "1009.15");
    assert_eq!(contact.documents.len(), 1);
    assert_eq!(contact.payments.len(), 2);
    let payments = app
        .payments_view(&PaymentsQuery {
            side: None,
            contact: None,
            search: String::new(),
        })
        .unwrap();
    assert_eq!(
        (
            payments.tiles.unallocated_count,
            payments.tiles.unallocated.as_str()
        ),
        (1, "90.85")
    );
    assert_eq!(payments.tiles.received_this_month, "1100.00");
    // Newest first, each with what it settled and what is left.
    let newest = &payments.payments[0];
    assert_eq!(newest.transaction, over);
    assert_eq!(newest.kind, PaymentKind::Received);
    assert_eq!(
        (newest.amount.as_str(), newest.unallocated.as_str()),
        ("600.00", "90.85")
    );
    assert_eq!(newest.settled.len(), 1);
    assert_eq!(
        (
            newest.settled[0].number.as_str(),
            newest.settled[0].amount.as_str()
        ),
        (first_number.as_str(), "509.15")
    );

    // Set against the next invoice, the credit leaves less to pay; never more than it is.
    let second = bakery_invoice(&mut app, "2027-01-12");
    let (_, second_txn) = issue(&mut app, &second);
    let before = app.content_digest().unwrap();
    assert_eq!(
        code_of(dispatch(&mut app, allocate(&over, &[(&second_txn, "100")]))),
        "payment.exceeds"
    );
    let done = dispatch(&mut app, allocate(&over, &[(&second_txn, "90.85")])).unwrap();
    assert!(matches!(done, CommandResult::Allocated(ref counted) if counted.count == 1));
    assert_eq!(page(&app, &second).open, "918.30");
    let settled = page(&app, &second).settled_by;
    assert_eq!(settled.len(), 1);
    assert_eq!(settled[0].transaction, over);
    assert!(
        open_items(&app, BAKERY, false)
            .iter()
            .all(|item| item.transaction != over)
    );

    // Taken apart, the credit waits on account again.
    let taken = dispatch(
        &mut app,
        Command::Unallocate(Unallocate {
            ids: vec![settled[0].allocation.clone()],
        }),
    )
    .unwrap();
    assert!(matches!(taken, CommandResult::Unallocated(ref counted) if counted.count == 1));
    assert_eq!(page(&app, &second).open, "1009.15");
    assert_eq!(
        code_of(dispatch(
            &mut app,
            Command::Unallocate(Unallocate {
                ids: vec![settled[0].allocation.clone()],
            })
        )),
        "allocation.not_found"
    );

    // Undone one at a time, each comes back as it was.
    app.dispatch(Command::Undo).unwrap();
    assert_eq!(page(&app, &second).open, "918.30");
    app.dispatch(Command::Undo).unwrap();
    assert_eq!(app.content_digest().unwrap(), before);
    assert!(app.verify_view().unwrap().healthy);
}

#[test]
fn a_payment_is_refused_while_anything_about_it_is_wrong() {
    let mut app = studio();
    let id = bakery_invoice(&mut app, "2027-01-05");
    let (_, txn) = issue(&mut app, &id);
    let (_, florist_txn) = invoice_for(&mut app, FLORIST, "2027-01-06", "50");
    let before = app.content_digest().unwrap();
    let received = PaymentKind::Received;

    // A supplier does not pay as a customer does, nor an employee.
    assert_eq!(
        refused(&mut app, payment(PAPER, received, "2027-01-10", "10", &[])),
        "payment.contact"
    );
    assert_eq!(
        refused(&mut app, payment(ROBIN, received, "2027-01-10", "10", &[])),
        "payment.contact"
    );
    // Money moves through a bank, cash or card account: not income, nor what is owed itself.
    for wrong in ["Income:Other income", "Assets:Accounts receivable"] {
        let mut request = payment(BAKERY, received, "2027-01-10", "10", &[]);
        request.account = wrong.into();
        assert_eq!(refused(&mut app, request), "payment.account", "{wrong}");
    }
    assert_eq!(
        refused(&mut app, payment(BAKERY, received, "2027-01-10", "0", &[])),
        "payment.amount"
    );
    // No more than is open on an item, no more shared out than was paid, and only the
    // contact's own items.
    assert_eq!(
        refused(
            &mut app,
            payment(BAKERY, received, "2027-01-10", "2000", &[(&txn, "1009.16")])
        ),
        "payment.exceeds"
    );
    assert_eq!(
        refused(
            &mut app,
            payment(BAKERY, received, "2027-01-10", "100", &[(&txn, "100.01")])
        ),
        "payment.shares"
    );
    assert_eq!(
        refused(
            &mut app,
            payment(
                BAKERY,
                received,
                "2027-01-10",
                "50",
                &[(&florist_txn, "50")]
            )
        ),
        "payment.item"
    );
    // A difference written off, or a discount, needs somewhere to go.
    let mut short = payment(
        BAKERY,
        received,
        "2027-01-10",
        "1009.10",
        &[(&txn, "1009.15")],
    );
    short.write_off = "0.05".into();
    assert_eq!(refused(&mut app, short), "payment.account");
    let mut discounted = payment(BAKERY, received, "2027-01-10", "1000", &[]);
    discounted.shares = vec![PaymentShare {
        item: txn.clone(),
        amount: "1009.15".into(),
        discount: "9.15".into(),
    }];
    assert_eq!(refused(&mut app, discounted), "payment.account");
    // Nothing was written.
    assert_eq!(app.content_digest().unwrap(), before);
}

#[test]
fn an_early_payment_discount_lowers_the_tax_it_was_charged() {
    let mut app = studio();
    discount_accounts(&mut app);
    dispatch(
        &mut app,
        Command::SaveTerms(SaveTerms {
            id: None,
            terms: TermsInput {
                name: "2/10 net 30".into(),
                kind: TermsKindView::Days,
                due: 30,
                cutoff: 0,
                discount: "2".into(),
                discount_days: 10,
                active: true,
            },
        }),
    )
    .unwrap();
    let mut issued = Vec::new();
    for _ in 0..2 {
        let mut vat = draft(
            InvoiceKind::Invoice,
            BAKERY,
            "2027-01-05",
            vec![line(
                "Consulting",
                "1",
                "1000",
                "Income:Other income",
                "VAT19",
            )],
        );
        vat.terms = Some("2/10 net 30".into());
        let vat = save(&mut app, vat);
        let (_, txn) = issue(&mut app, &vat);
        assert_eq!(page(&app, &vat).total, "1190.00");
        issued.push((vat, txn));
    }
    let (first, first_txn) = issued[0].clone();
    let (_, second_txn) = issued[1].clone();

    // Paid within ten days, 2% of 1,190.00 comes off: 1,166.20 settles the first in full.
    let offer = drawer(&app, received_draft("2027-01-12", Some("1166.20")));
    assert_eq!(offer.items.len(), 2);
    let item = &offer.items[0];
    assert_eq!(item.item.transaction, first_txn);
    assert_eq!(
        (
            item.share.as_str(),
            item.discount.as_str(),
            item.take_discount
        ),
        ("1190.00", "23.80", true)
    );
    assert_eq!(item.discount_until.as_deref(), Some("2027-01-15"));
    assert_eq!(
        (offer.items[1].share.as_str(), offer.items[1].take_discount),
        ("", false)
    );
    assert_eq!(offer.on_account, "0.00");
    assert_eq!(
        offer
            .discount_account
            .as_ref()
            .map(|account| account.path.as_str()),
        Some("Expenses:Discounts allowed")
    );

    let mut request = payment(BAKERY, PaymentKind::Received, "2027-01-12", "1166.20", &[]);
    request.shares = vec![PaymentShare {
        item: first_txn.clone(),
        amount: "1190.00".into(),
        discount: "23.80".into(),
    }];
    let paid = pay(&mut app, request);
    // 23.80 of the 1,190.00 was tax at 19%: 3.80 comes off the tax owed, 20.00 is the discount.
    assert_eq!(
        splits(&app, &paid),
        pairs(&[
            ("Assets:Checking", "1166.20"),
            ("Assets:Accounts receivable", "-1190.00"),
            ("Liabilities:Sales tax payable", "3.80"),
            ("Expenses:Discounts allowed", "20.00"),
        ])
    );
    assert_eq!(page(&app, &first).open, "0.00");
    assert!(app.verify_view().unwrap().healthy);

    // Opened again to change it, the drawer shows the payment as it was recorded.
    let again = drawer(
        &app,
        PaymentDraftQuery {
            date: None,
            transaction: Some(paid.clone()),
            ..received_draft("2027-01-12", None)
        },
    );
    assert_eq!(
        (again.date.as_str(), again.amount.as_str()),
        ("2027-01-12", "1166.20")
    );
    let kept = again
        .items
        .iter()
        .find(|item| item.item.transaction == first_txn)
        .unwrap();
    assert_eq!(
        (
            kept.share.as_str(),
            kept.discount.as_str(),
            kept.take_discount
        ),
        ("1190.00", "23.80", true)
    );
    assert_eq!(
        (again.write_off.as_str(), again.on_account.as_str()),
        ("", "0.00")
    );

    // After the tenth day no discount is offered, and settling the rest takes it all.
    let late = drawer(&app, received_draft("2027-01-16", None));
    assert_eq!(late.items.len(), 1);
    assert_eq!(late.items[0].item.transaction, second_txn);
    assert_eq!(
        (
            late.items[0].share.as_str(),
            late.items[0].discount.as_str(),
            late.items[0].take_discount
        ),
        ("1190.00", "", false)
    );
    assert_eq!(late.amount, "1190.00");
}

#[test]
fn a_small_difference_is_written_off() {
    let mut app = studio();
    discount_accounts(&mut app);
    let id = bakery_invoice(&mut app, "2027-01-05");
    let (_, txn) = issue(&mut app, &id);
    let mut short = payment(
        BAKERY,
        PaymentKind::Received,
        "2027-01-10",
        "1009.10",
        &[(&txn, "1009.15")],
    );
    short.write_off = "0.05".into();
    let paid = pay(&mut app, short);
    assert_eq!(
        splits(&app, &paid),
        pairs(&[
            ("Assets:Checking", "1009.10"),
            ("Assets:Accounts receivable", "-1009.15"),
            ("Expenses:Write-offs", "0.05"),
        ])
    );
    assert_eq!(page(&app, &id).open, "0.00");
    let again = drawer(
        &app,
        PaymentDraftQuery {
            transaction: Some(paid),
            ..received_draft("2027-01-10", None)
        },
    );
    assert_eq!(
        (
            again.amount.as_str(),
            again.write_off.as_str(),
            again.on_account.as_str()
        ),
        ("1009.10", "0.05", "0.00")
    );
    assert_eq!(again.items[0].share, "1009.15");
    assert!(app.verify_view().unwrap().healthy);
}

#[test]
fn money_in_another_currency_settles_at_the_rate_on_its_day() {
    let mut app = studio();
    account(&mut app, "Euro account", "Assets", Some("EUR"));
    dispatch(
        &mut app,
        Command::SetPrice(SetPrice {
            commodity: "EUR".into(),
            currency: Some("USD".into()),
            date: "2027-01-01".into(),
            price: "1.10".into(),
            replaces: None,
        }),
    )
    .unwrap();
    let id = bakery_invoice(&mut app, "2027-01-05");
    let (_, txn) = issue(&mut app, &id);

    // 917.41 euros at 1.10 are 1,009.15 dollars.
    let offer = drawer(
        &app,
        PaymentDraftQuery {
            account: Some("Assets:Euro account".into()),
            ..received_draft("2027-01-10", Some("917.41"))
        },
    );
    assert_eq!(
        offer.rate.as_deref().map(|rate| rate.trim_end_matches('0')),
        Some("1.1")
    );
    assert_eq!(offer.items[0].share, "1009.15");
    assert_eq!(
        (offer.amount.as_str(), offer.on_account.as_str()),
        ("917.41", "0.00")
    );
    let mut request = payment(
        BAKERY,
        PaymentKind::Received,
        "2027-01-10",
        "917.41",
        &[(&txn, "1009.15")],
    );
    request.account = "Assets:Euro account".into();
    let paid = pay(&mut app, request);
    let view = app.transaction_view(&paid).unwrap();
    assert_eq!(view.currency.code, "USD");
    let euros = &view.splits[0];
    assert_eq!(
        (
            euros.account_path.as_str(),
            euros.quantity.as_str(),
            euros.value.as_str()
        ),
        ("Assets:Euro account", "917.41", "1009.15")
    );
    assert_eq!(page(&app, &id).open, "0.00");

    // A rate typed is taken instead of the price list's.
    let (second, second_txn) = invoice_for(&mut app, BAKERY, "2027-01-06", "500");
    let mut typed = payment(
        BAKERY,
        PaymentKind::Received,
        "2027-01-10",
        "100",
        &[(&second_txn, "120")],
    );
    typed.account = "Assets:Euro account".into();
    typed.rate = Some("1.2".into());
    pay(&mut app, typed);
    assert_eq!(page(&app, &second).open, "380.00");
    assert!(app.verify_view().unwrap().healthy);

    // A contact who pays in euros needs a receivable account in euros first.
    let mut euro = contact("Rhine Bindery (made up)", true, false, false);
    euro.currency = "EUR".into();
    dispatch(&mut app, Command::CreateContact(euro)).unwrap();
    let problem = app
        .payment_draft(&PaymentDraftQuery {
            contact: "Rhine Bindery (made up)".into(),
            ..received_draft("2027-01-10", None)
        })
        .unwrap()
        .problem;
    assert_eq!(
        problem.map(|problem| problem.code).as_deref(),
        Some("invoice.account")
    );
}

#[test]
fn a_payment_changed_keeps_its_transaction_and_settles_anew() {
    let mut app = studio();
    let first = bakery_invoice(&mut app, "2027-01-05");
    let (_, first_txn) = issue(&mut app, &first);
    let second = bakery_invoice(&mut app, "2027-01-06");
    let (_, second_txn) = issue(&mut app, &second);
    let paid = pay(
        &mut app,
        payment(
            BAKERY,
            PaymentKind::Received,
            "2027-01-10",
            "500",
            &[(&first_txn, "500")],
        ),
    );
    let ids = |app: &App| -> Vec<String> {
        app.transaction_view(&paid)
            .unwrap()
            .splits
            .iter()
            .map(|split| split.id.clone())
            .collect()
    };
    let split_ids = ids(&app);
    let before = app.content_digest().unwrap();

    // Its own share of the first invoice is open to it again as it changes.
    let changed = dispatch(
        &mut app,
        Command::EditPayment(Box::new(EditPayment {
            transaction: paid.clone(),
            payment: payment(
                BAKERY,
                PaymentKind::Received,
                "2027-01-11",
                "1500",
                &[(&first_txn, "1009.15"), (&second_txn, "490.85")],
            ),
        })),
    )
    .unwrap();
    assert!(matches!(changed, CommandResult::PaymentEdited(ref edited) if edited.id == paid));
    assert_eq!(page(&app, &first).open, "0.00");
    assert_eq!(page(&app, &second).open, "518.30");
    assert_eq!(app.transaction_view(&paid).unwrap().date, "2027-01-11");
    assert_eq!(ids(&app), split_ids);
    assert_eq!(
        splits(&app, &paid),
        pairs(&[
            ("Assets:Checking", "1500.00"),
            ("Assets:Accounts receivable", "-1500.00"),
        ])
    );
    assert!(app.verify_view().unwrap().healthy);

    // Undone, it is as it was, with what it settled.
    app.dispatch(Command::Undo).unwrap();
    assert_eq!(app.content_digest().unwrap(), before);
    assert_eq!(page(&app, &first).open, "509.15");
    assert_eq!(page(&app, &second).open, "1009.15");

    // Only a payment is changed this way: an invoice's transaction is its document's, and an
    // ordinary one is no payment.
    let change = |transaction: &str| {
        Command::EditPayment(Box::new(EditPayment {
            transaction: transaction.into(),
            payment: payment(BAKERY, PaymentKind::Received, "2027-01-11", "10", &[]),
        }))
    };
    assert_eq!(
        code_of(dispatch(&mut app, change(&first_txn))),
        "transaction.locked"
    );
    let transfer = match dispatch(
        &mut app,
        Command::PostTransaction(PostTransaction {
            contact: None,
            date: "2027-01-12".into(),
            description: "To savings".into(),
            number: None,
            currency: None,
            notes: None,
            splits: vec![
                NewSplit {
                    id: None,
                    account: "Assets:Savings".into(),
                    quantity: "10".into(),
                    value: None,
                    memo: None,
                    action: None,
                },
                NewSplit {
                    id: None,
                    account: "Assets:Checking".into(),
                    quantity: "-10".into(),
                    value: None,
                    memo: None,
                    action: None,
                },
            ],
        }),
    )
    .unwrap()
    {
        CommandResult::TransactionPosted(posted) => posted.id,
        other => panic!("expected a transaction, got {other:?}"),
    };
    assert_eq!(
        code_of(dispatch(&mut app, change(&transfer))),
        "payment.not_found"
    );
}

#[test]
fn a_payment_with_allocations_changes_in_the_register_only_so_far() {
    let mut app = studio();
    let id = bakery_invoice(&mut app, "2027-01-05");
    let (number, txn) = issue(&mut app, &id);
    let paid = pay(
        &mut app,
        payment(
            BAKERY,
            PaymentKind::Received,
            "2027-01-10",
            "1009.15",
            &[(&txn, "1009.15")],
        ),
    );
    let edit = |amount: &str, contact: Option<&str>| {
        Command::EditTransaction(EditTransaction {
            contact: contact.map(Into::into),
            id: paid.clone(),
            date: "2027-01-10".into(),
            description: "Bakery, by transfer".into(),
            number: None,
            notes: None,
            currency: None,
            splits: vec![
                NewSplit {
                    id: None,
                    account: "Assets:Checking".into(),
                    quantity: amount.into(),
                    value: None,
                    memo: None,
                    action: None,
                },
                NewSplit {
                    id: None,
                    account: "Assets:Accounts receivable".into(),
                    quantity: format!("-{amount}"),
                    value: None,
                    memo: None,
                    action: None,
                },
            ],
            confirm_reconciled: true,
        })
    };
    // Less than it settles, or with someone else: refused, naming what to free first.
    let error = dispatch(&mut app, edit("900", None)).unwrap_err();
    assert_eq!(error.code(), "transaction.allocated");
    assert!(
        error
            .report()
            .details
            .values()
            .any(|value| value.contains(&number)),
        "{:?}",
        error.report()
    );
    assert_eq!(
        code_of(dispatch(&mut app, edit("1009.15", Some(FLORIST)))),
        "transaction.allocated"
    );
    // More is fine, the rest waiting on account; so is a new description.
    dispatch(&mut app, edit("1100", None)).unwrap();
    assert_eq!(page(&app, &id).open, "0.00");
    assert_eq!(open_items(&app, BAKERY, false)[0].open, "-90.85");
    assert!(app.verify_view().unwrap().healthy);

    // Deleting it frees what it settled, and undo puts both back.
    dispatch(
        &mut app,
        Command::DeleteTransaction(DeleteTransaction {
            id: paid.clone(),
            confirm_reconciled: true,
        }),
    )
    .unwrap();
    assert_eq!(page(&app, &id).open, "1009.15");
    assert!(page(&app, &id).settled_by.is_empty());
    assert!(app.verify_view().unwrap().healthy);
    app.dispatch(Command::Undo).unwrap();
    assert_eq!(page(&app, &id).open, "0.00");
    assert!(app.verify_view().unwrap().healthy);
}

#[test]
fn a_credit_note_stays_set_against_what_it_credits_and_a_free_one_is_applied() {
    let mut app = studio();
    let id = bakery_invoice(&mut app, "2027-01-05");
    let (number, txn) = issue(&mut app, &id);
    let mut credit = draft(
        InvoiceKind::CreditNote,
        BAKERY,
        "2027-01-08",
        vec![line(
            "Printing returned",
            "3",
            "19.99",
            "Income:Other income",
            "SEA",
        )],
    );
    credit.credits = Some(number);
    let credit = save(&mut app, credit);
    issue(&mut app, &credit);
    let settled = page(&app, &id).settled_by;
    assert_eq!(settled.len(), 1);
    assert_eq!(
        (
            settled[0].kind,
            settled[0].number.as_str(),
            settled[0].amount.as_str()
        ),
        (OpenItemKind::CreditNote, "CN-2027-0001", "66.18")
    );
    assert_eq!(
        code_of(dispatch(
            &mut app,
            Command::Unallocate(Unallocate {
                ids: vec![settled[0].allocation.clone()],
            })
        )),
        "allocation.kept"
    );

    // A credit note for nothing in particular waits on account until it is applied.
    let free = save(
        &mut app,
        draft(
            InvoiceKind::CreditNote,
            BAKERY,
            "2027-01-09",
            vec![line("Goodwill", "1", "50", "Income:Other income", "")],
        ),
    );
    let (_, free_txn) = issue(&mut app, &free);
    assert_eq!(page(&app, &free).open, "50.00");
    let waiting = open_items(&app, BAKERY, false);
    assert!(
        waiting
            .iter()
            .any(|item| item.transaction == free_txn && item.open == "-50.00")
    );
    // Discounts are taken with money, never here.
    let mut discounted = Allocate {
        from: free_txn.clone(),
        account: None,
        to: vec![PaymentShare {
            item: txn.clone(),
            amount: "50".into(),
            discount: "1".into(),
        }],
    };
    assert_eq!(
        code_of(dispatch(&mut app, Command::Allocate(discounted.clone()))),
        "payment.amount"
    );
    discounted.to[0].discount = String::new();
    dispatch(&mut app, Command::Allocate(discounted)).unwrap();
    assert_eq!(page(&app, &id).open, "892.97");
    assert_eq!(page(&app, &free).open, "0.00");
    let applied = page(&app, &id).settled_by;
    let goodwill = applied
        .iter()
        .find(|settled| settled.transaction == free_txn)
        .unwrap();
    dispatch(
        &mut app,
        Command::Unallocate(Unallocate {
            ids: vec![goodwill.allocation.clone()],
        }),
    )
    .unwrap();
    assert_eq!(page(&app, &id).open, "942.97");
    assert!(app.verify_view().unwrap().healthy);
}

#[test]
fn bills_are_paid_employees_paid_back_and_refunds_settle_credits() {
    let mut app = studio();
    let bill = save(
        &mut app,
        draft(
            InvoiceKind::Bill,
            PAPER,
            "2027-01-04",
            vec![line("Paper", "10", "12.50", "Expenses:Other expenses", "")],
        ),
    );
    let (_, bill_txn) = enter(&mut app, &bill);
    let paid = pay(
        &mut app,
        payment(
            PAPER,
            PaymentKind::Paid,
            "2027-01-10",
            "125",
            &[(&bill_txn, "125")],
        ),
    );
    assert_eq!(
        splits(&app, &paid),
        pairs(&[
            ("Assets:Checking", "-125.00"),
            ("Liabilities:Accounts payable", "125.00"),
        ])
    );
    assert_eq!(page(&app, &bill).open, "0.00");

    // An employee is paid back what a voucher owes them, but never pays as a customer.
    let voucher = save(
        &mut app,
        draft(
            InvoiceKind::Voucher,
            ROBIN,
            "2027-01-06",
            vec![line(
                "Lunch with a client",
                "1",
                "25.50",
                "Expenses:Dining out",
                "",
            )],
        ),
    );
    let (_, voucher_txn) = enter(&mut app, &voucher);
    pay(
        &mut app,
        payment(
            ROBIN,
            PaymentKind::Paid,
            "2027-01-10",
            "25.50",
            &[(&voucher_txn, "25.50")],
        ),
    );
    assert_eq!(page(&app, &voucher).open, "0.00");

    // A supplier's credit, paid back by the supplier.
    let credit = save(
        &mut app,
        draft(
            InvoiceKind::SupplierCredit,
            PAPER,
            "2027-01-11",
            vec![line(
                "Damaged paper",
                "2",
                "12.50",
                "Expenses:Other expenses",
                "",
            )],
        ),
    );
    let (_, credit_txn) = enter(&mut app, &credit);
    let refund = pay(
        &mut app,
        payment(
            PAPER,
            PaymentKind::RefundFromThem,
            "2027-01-12",
            "25",
            &[(&credit_txn, "25")],
        ),
    );
    assert_eq!(
        splits(&app, &refund),
        pairs(&[
            ("Assets:Checking", "25.00"),
            ("Liabilities:Accounts payable", "-25.00"),
        ])
    );
    assert_eq!(page(&app, &credit).open, "0.00");

    // A customer's credit on account, paid back to them.
    let over = pay(
        &mut app,
        payment(BAKERY, PaymentKind::Received, "2027-01-12", "40", &[]),
    );
    let back = pay(
        &mut app,
        payment(
            BAKERY,
            PaymentKind::RefundToThem,
            "2027-01-13",
            "40",
            &[(&over, "40")],
        ),
    );
    assert_eq!(
        splits(&app, &back),
        pairs(&[
            ("Assets:Checking", "-40.00"),
            ("Assets:Accounts receivable", "40.00"),
        ])
    );
    assert!(open_items(&app, BAKERY, false).is_empty());

    // The Payments tab tells them apart, newest first.
    let purchases = app
        .payments_view(&PaymentsQuery {
            side: Some(InvoiceSide::Purchases),
            contact: None,
            search: String::new(),
        })
        .unwrap();
    let kinds: Vec<PaymentKind> = purchases.payments.iter().map(|paid| paid.kind).collect();
    assert_eq!(
        kinds,
        [
            PaymentKind::RefundFromThem,
            PaymentKind::Paid,
            PaymentKind::Paid
        ]
    );
    assert_eq!(purchases.tiles.paid_this_month, "150.50");
    let found = app
        .payments_view(&PaymentsQuery {
            side: None,
            contact: None,
            search: "robin".into(),
        })
        .unwrap();
    assert_eq!(found.payments.len(), 1);
    assert!(app.verify_view().unwrap().healthy);
}

#[test]
fn ageing_puts_what_is_open_in_buckets_of_days_past_due_with_credit_apart() {
    let mut app = studio();
    for (date, price) in [
        ("2027-01-15", "100"),
        ("2026-12-20", "200"),
        ("2026-11-01", "300"),
        ("2026-08-01", "400"),
    ] {
        invoice_for(&mut app, BAKERY, date, price);
    }
    invoice_for(&mut app, FLORIST, "2026-12-01", "50");
    pay(
        &mut app,
        payment(BAKERY, PaymentKind::Received, "2027-01-10", "50", &[]),
    );

    let ageing = app
        .ageing_view(&AgeingQuery {
            side: InvoiceSide::Sales,
            on: Some("2027-01-15".into()),
            basis: AgeBasis::Due,
        })
        .unwrap();
    assert_eq!(ageing.groups.len(), 1);
    let group = &ageing.groups[0];
    assert_eq!(group.currency.code, "USD");
    // By name: Cedar Row before Harbor Lane.
    let names: Vec<&str> = group
        .rows
        .iter()
        .map(|row| row.contact_name.as_str())
        .collect();
    assert_eq!(names, [FLORIST, BAKERY]);
    // The florist's 50.00 has waited 45 days.
    assert_eq!(
        group.rows[0].buckets,
        ["0.00", "0.00", "50.00", "0.00", "0.00"]
    );
    let bakery = &group.rows[1];
    assert_eq!(
        bakery.buckets,
        ["100.00", "200.00", "0.00", "300.00", "400.00"]
    );
    assert_eq!(
        (bakery.credit.as_str(), bakery.total.as_str()),
        ("-50.00", "950.00")
    );
    assert_eq!(
        group.total.buckets,
        ["100.00", "200.00", "50.00", "300.00", "400.00"]
    );
    assert_eq!(group.total.total, "1000.00");

    // As it stood at the end of the year: nothing from January, and each had waited less.
    let year_end = app
        .ageing_view(&AgeingQuery {
            side: InvoiceSide::Sales,
            on: Some("2026-12-31".into()),
            basis: AgeBasis::Due,
        })
        .unwrap();
    let bakery = year_end.groups[0]
        .rows
        .iter()
        .find(|row| row.contact_name == BAKERY)
        .unwrap();
    assert_eq!(
        bakery.buckets,
        ["0.00", "200.00", "300.00", "0.00", "400.00"]
    );
    assert_eq!(
        (bakery.credit.as_str(), bakery.total.as_str()),
        ("0.00", "900.00")
    );
    let open = app
        .open_items_view(&OpenItemsQuery {
            contact: Some(BAKERY.into()),
            side: None,
            on: Some("2026-12-31".into()),
            settled: false,
        })
        .unwrap();
    assert_eq!(open.on, "2026-12-31");
    assert_eq!(open.items.len(), 3);
    assert!(open.items.iter().all(|item| item.overdue));
    // Nothing is owed to suppliers.
    let payables = app
        .ageing_view(&AgeingQuery {
            side: InvoiceSide::Purchases,
            on: None,
            basis: AgeBasis::Issued,
        })
        .unwrap();
    assert!(payables.groups.is_empty());
}

#[test]
fn the_drawer_proposes_an_exact_match_first_then_the_oldest_due() {
    let mut app = studio();
    let (_, a) = invoice_for(&mut app, BAKERY, "2027-01-01", "100");
    let (_, b) = invoice_for(&mut app, BAKERY, "2027-01-02", "200");
    let (_, c) = invoice_for(&mut app, BAKERY, "2027-01-03", "300");
    let proposed = |app: &App, amount: Option<&str>, items: &[&str]| {
        let view = drawer(
            app,
            PaymentDraftQuery {
                items: items.iter().map(|item| (*item).to_owned()).collect(),
                ..received_draft("2027-01-10", amount)
            },
        );
        let shares: Vec<(String, String)> = view
            .items
            .iter()
            .map(|item| (item.item.transaction.clone(), item.share.clone()))
            .collect();
        (shares, view.amount, view.on_account)
    };
    let shares = |expected: &[(&str, &str)]| pairs(expected);

    // 200.00 is exactly what the second invoice asks.
    assert_eq!(
        proposed(&app, Some("200"), &[]),
        (
            shares(&[(&a, ""), (&b, "200.00"), (&c, "")]),
            "200.00".to_owned(),
            "0.00".to_owned()
        )
    );
    // Otherwise the oldest first, and what is left over waits on account.
    assert_eq!(
        proposed(&app, Some("350"), &[]).0,
        shares(&[(&a, "100.00"), (&b, "200.00"), (&c, "50.00")])
    );
    assert_eq!(proposed(&app, Some("700"), &[]).2, "100.00");
    // Opened from one invoice, it settles that one.
    assert_eq!(
        proposed(&app, None, &[&c]),
        (
            shares(&[(&c, "300.00"), (&a, ""), (&b, "")]),
            "300.00".to_owned(),
            "0.00".to_owned()
        )
    );
    // The money account last used with the contact is proposed again.
    let mut savings = payment(
        BAKERY,
        PaymentKind::Received,
        "2027-01-10",
        "100",
        &[(&a, "100")],
    );
    savings.account = "Assets:Savings".into();
    pay(&mut app, savings);
    let next = drawer(&app, received_draft("2027-01-11", None));
    assert_eq!(
        next.account.map(|account| account.path),
        Some("Assets:Savings".to_owned())
    );
    assert!(
        next.accounts
            .iter()
            .any(|account| account.path == "Assets:Checking")
    );
    assert!(
        next.accounts
            .iter()
            .all(|account| account.path != "Assets:Accounts receivable")
    );
}

#[test]
fn the_register_says_who_each_row_is_with_and_what_is_still_open() {
    let mut app = studio();
    let id = bakery_invoice(&mut app, "2027-01-05");
    let (_, txn) = issue(&mut app, &id);
    let paid = pay(
        &mut app,
        payment(
            BAKERY,
            PaymentKind::Received,
            "2027-01-10",
            "500",
            &[(&txn, "500")],
        ),
    );
    let owed = register(&app, "Assets:Accounts receivable");
    assert!(owed.business);
    let row = |id: &str| {
        owed.rows
            .iter()
            .find(|row| row.transaction_id == id)
            .map(|row| (row.contact_name.clone(), row.open.clone()))
            .unwrap()
    };
    assert_eq!(row(&txn), (BAKERY.to_owned(), Some("509.15".to_owned())));
    assert_eq!(row(&paid), (BAKERY.to_owned(), Some("0.00".to_owned())));

    // Elsewhere a row says who it is with, and nothing about what is open.
    let checking = register(&app, "Assets:Checking");
    assert!(!checking.business);
    let money = checking
        .rows
        .iter()
        .find(|row| row.transaction_id == paid)
        .unwrap();
    assert_eq!(
        (money.contact_name.as_str(), money.open.as_deref()),
        (BAKERY, None)
    );
}

#[test]
fn a_register_keeps_the_rows_with_a_contact_it_is_asked_for() {
    let mut app = studio();
    let id = bakery_invoice(&mut app, "2027-01-05");
    let (_, bakery) = issue(&mut app, &id);
    let (_, florist) = invoice_for(&mut app, FLORIST, "2027-01-06", "200");
    let kept = |app: &App, filter: &str| {
        let view = app
            .register_view(&RegisterQuery {
                account: "Assets:Accounts receivable".into(),
                filter: filter.into(),
                offset: 0,
                limit: 100,
                subaccounts: false,
                with: Vec::new(),
                currency: None,
                on: None,
            })
            .unwrap();
        assert!(view.ignored.is_empty(), "{:?}", view.ignored);
        view.rows
            .into_iter()
            .map(|row| row.transaction_id)
            .collect::<Vec<_>>()
    };
    assert_eq!(
        kept(&app, "contact:\"harbor lane\""),
        std::slice::from_ref(&bakery)
    );
    assert_eq!(
        kept(&app, "contact:Florist"),
        std::slice::from_ref(&florist)
    );
    assert!(kept(&app, "contact:nobody").is_empty());

    // A contact renamed is found by the new name straight away, and no longer by the old.
    let florist_id = register(&app, "Assets:Accounts receivable")
        .rows
        .into_iter()
        .find(|row| row.transaction_id == florist)
        .and_then(|row| row.contact)
        .unwrap();
    dispatch(
        &mut app,
        Command::EditContact(EditContact {
            id: florist_id,
            contact: contact("Juniper Hall Flowers (made up)", true, false, false),
        }),
    )
    .unwrap();
    assert!(kept(&app, "contact:cedar").is_empty());
    assert_eq!(kept(&app, "contact:juniper"), [florist]);
}

#[test]
fn a_transaction_s_history_names_who_it_was_with() {
    let mut app = studio();
    let splits = || {
        vec![
            NewSplit {
                id: None,
                account: "Assets:Savings".into(),
                quantity: "25".into(),
                value: None,
                memo: None,
                action: None,
            },
            NewSplit {
                id: None,
                account: "Assets:Checking".into(),
                quantity: "-25".into(),
                value: None,
                memo: None,
                action: None,
            },
        ]
    };
    let id = match dispatch(
        &mut app,
        Command::PostTransaction(PostTransaction {
            contact: None,
            date: "2027-01-12".into(),
            description: "Deposit returned".into(),
            number: None,
            currency: None,
            notes: None,
            splits: splits(),
        }),
    )
    .unwrap()
    {
        CommandResult::TransactionPosted(posted) => posted.id,
        other => panic!("expected a transaction, got {other:?}"),
    };
    let with = |contact: &str| {
        Command::EditTransaction(EditTransaction {
            contact: Some(contact.into()),
            id: id.clone(),
            date: "2027-01-12".into(),
            description: "Deposit returned".into(),
            number: None,
            notes: None,
            currency: None,
            splits: splits(),
            confirm_reconciled: false,
        })
    };
    dispatch(&mut app, with(FLORIST)).unwrap();
    dispatch(&mut app, with("")).unwrap();

    // Each change of who it is with is told by name, never by an id.
    let changed: Vec<(String, String)> = app
        .transaction_history_view(&id)
        .unwrap()
        .entries
        .iter()
        .flat_map(|entry| entry.changes.iter())
        .filter_map(|change| match change {
            TransactionChange::Field(field) if field.field == "contact" => {
                Some((field.before.clone(), field.after.clone()))
            }
            _ => None,
        })
        .collect();
    assert_eq!(
        changed,
        [
            (String::new(), FLORIST.to_owned()),
            (FLORIST.to_owned(), String::new())
        ]
    );
}

/// A document of one untaxed line, falling due on the day given.
fn due_on(
    kind: InvoiceKind,
    contact: &str,
    date: &str,
    due: &str,
    price: &str,
    account: &str,
) -> SaveInvoice {
    SaveInvoice {
        due_date: Some(due.into()),
        ..draft(
            kind,
            contact,
            date,
            vec![line("Work", "1", price, account, "")],
        )
    }
}

#[test]
fn the_overview_says_what_is_owed_each_way_and_what_waits_to_be_done() {
    let mut app = studio();
    let overview = |app: &App| {
        app.overview_view(&OverviewQuery {
            today: Some("2027-01-15".into()),
        })
        .unwrap()
    };
    let counts = |view: &OverviewView| {
        let waiting = &view.attention;
        (
            waiting.overdue_invoices,
            waiting.bills_due,
            waiting.drafts,
            waiting.unallocated_payments,
        )
    };
    let quiet = overview(&app);
    assert_eq!(
        quiet
            .business
            .as_ref()
            .map(|figures| figures.owed_to_you.as_str()),
        Some("0.00")
    );
    assert_eq!(counts(&quiet), (0, 0, 0, 0));

    let income = "Income:Other income";
    let costs = "Expenses:Other expenses";
    let late = save(
        &mut app,
        due_on(
            InvoiceKind::Invoice,
            BAKERY,
            "2026-12-10",
            "2027-01-10",
            "300",
            income,
        ),
    );
    issue(&mut app, &late);
    let current = save(
        &mut app,
        due_on(
            InvoiceKind::Invoice,
            FLORIST,
            "2027-01-12",
            "2027-02-11",
            "200",
            income,
        ),
    );
    let (_, current_txn) = issue(&mut app, &current);
    pay(
        &mut app,
        payment(
            FLORIST,
            PaymentKind::Received,
            "2027-01-13",
            "50",
            &[(&current_txn, "50")],
        ),
    );
    // Money on account is not set against anything yet, and a credit counts against what is
    // owed.
    pay(
        &mut app,
        payment(BAKERY, PaymentKind::Received, "2027-01-14", "80", &[]),
    );
    let goodwill = save(
        &mut app,
        draft(
            InvoiceKind::CreditNote,
            BAKERY,
            "2027-01-14",
            vec![line("Goodwill", "1", "20", income, "")],
        ),
    );
    issue(&mut app, &goodwill);
    for (date, due, price) in [
        ("2027-01-02", "2027-01-20", "125"),
        ("2026-12-01", "2027-01-05", "40"),
        ("2027-01-10", "2027-02-28", "60"),
    ] {
        let bill = save(
            &mut app,
            due_on(InvoiceKind::Bill, PAPER, date, due, price, costs),
        );
        enter(&mut app, &bill);
    }
    save(
        &mut app,
        draft(
            InvoiceKind::Invoice,
            BAKERY,
            "2027-01-15",
            vec![line("Next month", "1", "90", income, "")],
        ),
    );

    let busy = overview(&app);
    let figures = busy.business.clone().unwrap();
    assert_eq!(
        (
            figures.owed_to_you.as_str(),
            figures.overdue.as_str(),
            figures.you_owe.as_str(),
            figures.you_owe_overdue.as_str(),
            figures.due_soon.as_str()
        ),
        ("430.00", "300.00", "225.00", "40.00", "125.00")
    );
    // One invoice is late; two bills are to pay within the week, one of them already late.
    assert_eq!(counts(&busy), (1, 2, 1, 1));

    // The Sales and Purchases tabs say the same.
    let tiles = |side: InvoiceSide| {
        app.invoices_view(&InvoicesQuery {
            side,
            kind: None,
            state: None,
            contact: None,
            job: None,
            search: String::new(),
        })
        .unwrap()
        .tiles
    };
    let (sales, purchases) = (tiles(InvoiceSide::Sales), tiles(InvoiceSide::Purchases));
    assert_eq!(
        (
            sales.open,
            sales.overdue,
            purchases.open,
            purchases.overdue,
            purchases.due_soon
        ),
        (
            figures.owed_to_you,
            figures.overdue,
            figures.you_owe,
            figures.you_owe_overdue,
            figures.due_soon
        )
    );
}

#[test]
fn discounts_and_write_offs_go_to_accounts_of_their_kind() {
    let mut app = studio();
    for (field, wrong) in [
        ("discount allowed", "Income:Other income"),
        ("discount received", "Expenses:Other expenses"),
        ("write-off", "Assets:Checking"),
    ] {
        let mut details = details(false);
        match field {
            "discount allowed" => details.discount_allowed = wrong.into(),
            "discount received" => details.discount_received = wrong.into(),
            _ => details.write_off = wrong.into(),
        }
        assert_eq!(
            code_of(dispatch(&mut app, Command::SetBusinessDetails(details))),
            "business.account_kind",
            "{field}"
        );
    }
    discount_accounts(&mut app);
    let given = app.business_view().unwrap().details;
    assert_eq!(
        (
            given.discount_allowed.as_str(),
            given.discount_received.as_str(),
            given.write_off.as_str()
        ),
        (
            "Expenses:Discounts allowed",
            "Income:Discounts received",
            "Expenses:Write-offs"
        )
    );
    // A write-off can as well go to income.
    let mut details = details(true);
    details.write_off = "Income:Other income".into();
    dispatch(&mut app, Command::SetBusinessDetails(details)).unwrap();
    assert_eq!(
        app.business_view().unwrap().details.write_off,
        "Income:Other income"
    );
}

/// A made-up bank statement for Checking in January 2027: each line's day, amount, payee and
/// memo.
fn statement(app: &mut App, name: &str, lines: &[(&str, &str, &str, &str)]) {
    let mut text = String::from(
        "OFXHEADER:100\nDATA:OFXSGML\nVERSION:102\nSECURITY:NONE\nENCODING:USASCII\n\
         CHARSET:1252\nCOMPRESSION:NONE\nOLDFILEUID:NONE\nNEWFILEUID:NONE\n\n<OFX>\n\
         <SIGNONMSGSRSV1>\n<SONRS>\n<STATUS>\n<CODE>0\n<SEVERITY>INFO\n</STATUS>\n\
         <DTSERVER>20270131120000\n<LANGUAGE>ENG\n</SONRS>\n</SIGNONMSGSRSV1>\n\
         <BANKMSGSRSV1>\n<STMTTRNRS>\n<TRNUID>1\n<STATUS>\n<CODE>0\n<SEVERITY>INFO\n</STATUS>\n\
         <STMTRS>\n<CURDEF>USD\n<BANKACCTFROM>\n<BANKID>999999999\n<ACCTID>000123456789\n\
         <ACCTTYPE>CHECKING\n</BANKACCTFROM>\n<BANKTRANLIST>\n<DTSTART>20270101\n\
         <DTEND>20270131\n",
    );
    for (at, (day, amount, payee, memo)) in lines.iter().enumerate() {
        text.push_str(&format!(
            "<STMTTRN>\n<TRNTYPE>OTHER\n<DTPOSTED>{day}\n<TRNAMT>{amount}\n\
             <FITID>{name}{at:04}\n<NAME>{payee}\n<MEMO>{memo}\n</STMTTRN>\n"
        ));
    }
    text.push_str("</BANKTRANLIST>\n</STMTRS>\n</STMTTRNRS>\n</BANKMSGSRSV1>\n</OFX>\n");
    let outcome = app
        .dispatch(Command::ImportStatement(ImportStatement {
            file: StatementFile {
                file_name: format!("{name}.ofx"),
                content: STANDARD.encode(text.as_bytes()),
            },
            reading: StatementReading::default(),
            account: "Assets:Checking".into(),
        }))
        .unwrap();
    assert!(
        matches!(outcome.result, CommandResult::StatementImported(_)),
        "{:?}",
        outcome.result
    );
}

fn waiting(app: &App) -> Vec<InboxRow> {
    app.inbox_view(&InboxQuery {
        account: None,
        show: InboxShow::All,
        filter: String::new(),
        offset: 0,
        limit: 1_000,
    })
    .unwrap()
    .rows
}

fn waiting_from(app: &App, payee: &str) -> InboxRow {
    waiting(app)
        .into_iter()
        .find(|row| row.payee == payee)
        .unwrap_or_else(|| panic!("no waiting line from {payee}"))
}

fn enter_lines(app: &mut App, lines: &[&str], ready: bool) -> u32 {
    match dispatch(
        app,
        Command::EnterLines(EnterLines {
            lines: lines.iter().map(|id| (*id).to_owned()).collect(),
            ready,
            account: None,
        }),
    )
    .unwrap()
    {
        CommandResult::LinesEntered(counted) => counted.count,
        other => panic!("expected lines entered, got {other:?}"),
    }
}

#[test]
fn the_inbox_proposes_payments_and_only_amount_and_number_together_are_ready() {
    let mut app = studio();
    let invoice = bakery_invoice(&mut app, "2027-01-05");
    let (number, _) = issue(&mut app, &invoice);
    let (florist, _) = invoice_for(&mut app, FLORIST, "2027-01-06", "50");
    let mut bill = draft(
        InvoiceKind::Bill,
        PAPER,
        "2027-01-04",
        vec![line("Paper", "10", "12.50", "Expenses:Other expenses", "")],
    );
    bill.their_number = "NP-4471".into();
    let bill = save(&mut app, bill);
    enter(&mut app, &bill);
    statement(
        &mut app,
        "january",
        &[
            ("20270110", "1009.15", "HARBOR LANE BAKERY", &number),
            ("20270111", "50.00", "CEDAR ROW FLORIST", "With thanks"),
            ("20270112", "-125.00", "NORTHMILL PAPER", "NP 4471"),
            ("20270112", "300.00", "HARBOR LANE BAKERY", "Advance"),
            ("20270113", "-42.00", "CORNER GROCER", "Card 4321"),
        ],
    );

    // The amount and the invoice's number agree: ready, with what it settles.
    let bakery: Vec<InboxRow> = waiting(&app)
        .into_iter()
        .filter(|row| row.payee == "HARBOR LANE BAKERY")
        .collect();
    let [paid, advance] = bakery.as_slice() else {
        panic!("expected two lines from the bakery, got {bakery:?}");
    };
    assert_eq!(paid.level, ProposalLevel::Ready);
    assert_eq!(paid.description, BAKERY);
    let Proposal::Payment(proposed) = &paid.proposal else {
        panic!("expected a payment, got {:?}", paid.proposal);
    };
    assert_eq!(
        (
            proposed.contact_name.as_str(),
            proposed.kind,
            proposed.on_account.as_str()
        ),
        (BAKERY, PaymentKind::Received, "0.00")
    );
    assert_eq!(proposed.items.len(), 1);
    assert_eq!(
        (
            proposed.items[0].number.as_str(),
            proposed.items[0].amount.as_str()
        ),
        (number.as_str(), "1009.15")
    );
    // A supplier's own number, written the bank's way, finds their bill.
    let supplier = waiting_from(&app, "NORTHMILL PAPER");
    assert_eq!(supplier.level, ProposalLevel::Ready);
    assert!(
        matches!(&supplier.proposal, Proposal::Payment(payment) if payment.kind == PaymentKind::Paid)
    );
    // The amount from a contact named, with no number: to check.
    let florist_line = waiting_from(&app, "CEDAR ROW FLORIST");
    assert_eq!(florist_line.level, ProposalLevel::Check);
    assert!(
        matches!(&florist_line.proposal, Proposal::Payment(payment) if payment.contact_name == FLORIST)
    );
    // The contact alone, for another amount: to check, as far as the money goes.
    assert_eq!(advance.level, ProposalLevel::Check);
    let Proposal::Payment(part) = &advance.proposal else {
        panic!("expected a payment, got {:?}", advance.proposal);
    };
    assert_eq!(part.items[0].amount, "300.00");
    // Nothing to go on for the grocer.
    assert!(matches!(
        waiting_from(&app, "CORNER GROCER").proposal,
        Proposal::Nothing
    ));

    // Entering what is ready enters the two payments and settles what they pay.
    let before = app.content_digest().unwrap();
    assert_eq!(enter_lines(&mut app, &[], true), 2);
    assert_eq!(page(&app, &invoice).open, "0.00");
    assert_eq!(page(&app, &bill).open, "0.00");
    let settled = page(&app, &invoice).settled_by;
    let payment = app.transaction_view(&settled[0].transaction).unwrap();
    assert_eq!(
        payment.contact.map(|contact| contact.name).as_deref(),
        Some(BAKERY)
    );
    // The money's side is cleared, as the statement shows it.
    assert_eq!(
        payment.splits[0].state,
        books_app::api::ReconcileState::Cleared
    );
    assert_eq!(waiting(&app).len(), 3);

    // With the invoice paid, the advance waits on account.
    let advance = waiting_from(&app, "HARBOR LANE BAKERY");
    let Proposal::Payment(ahead) = &advance.proposal else {
        panic!("expected a payment, got {:?}", advance.proposal);
    };
    assert!(ahead.items.is_empty());
    assert_eq!(ahead.on_account, "300.00");
    let florist_line = waiting_from(&app, "CEDAR ROW FLORIST");
    assert_eq!(
        enter_lines(&mut app, &[&advance.line_id, &florist_line.line_id], false),
        2
    );
    assert_eq!(page(&app, &florist).open, "0.00");
    let credit = open_items(&app, BAKERY, false);
    assert_eq!(credit.len(), 1);
    assert_eq!(credit[0].open, "-300.00");
    assert!(app.verify_view().unwrap().healthy);

    // Undone, the lines wait again; undone again, the first two too.
    app.dispatch(Command::Undo).unwrap();
    assert_eq!(waiting(&app).len(), 3);
    app.dispatch(Command::Undo).unwrap();
    assert_eq!(app.content_digest().unwrap(), before);
    assert_eq!(page(&app, &invoice).open, "1009.15");
}

#[test]
fn two_lines_never_settle_one_invoice_twice() {
    let mut app = studio();
    let invoice = bakery_invoice(&mut app, "2027-01-05");
    let (number, _) = issue(&mut app, &invoice);
    statement(
        &mut app,
        "twice",
        &[
            ("20270110", "1009.15", "HARBOR LANE BAKERY", &number),
            ("20270111", "1009.15", "HARBOR LANE BAKERY", &number),
        ],
    );
    let rows = waiting(&app);
    assert!(rows.iter().all(|row| row.level == ProposalLevel::Ready));
    let ids: Vec<&str> = rows.iter().map(|row| row.line_id.as_str()).collect();
    assert_eq!(enter_lines(&mut app, &ids, false), 2);
    // The first settles it; the second waits on account as a credit.
    assert_eq!(page(&app, &invoice).open, "0.00");
    let credit = open_items(&app, BAKERY, false);
    assert_eq!(credit.len(), 1);
    assert_eq!(credit[0].open, "-1009.15");
    assert!(app.verify_view().unwrap().healthy);
}

#[test]
fn an_early_payment_from_the_bank_takes_its_discount() {
    let mut app = studio();
    discount_accounts(&mut app);
    dispatch(
        &mut app,
        Command::SaveTerms(SaveTerms {
            id: None,
            terms: TermsInput {
                name: "2/10 net 30".into(),
                kind: TermsKindView::Days,
                due: 30,
                cutoff: 0,
                discount: "2".into(),
                discount_days: 10,
                active: true,
            },
        }),
    )
    .unwrap();
    let mut vat = draft(
        InvoiceKind::Invoice,
        BAKERY,
        "2027-01-05",
        vec![line(
            "Consulting",
            "1",
            "1000",
            "Income:Other income",
            "VAT19",
        )],
    );
    vat.terms = Some("2/10 net 30".into());
    let vat = save(&mut app, vat);
    let (number, _) = issue(&mut app, &vat);
    statement(
        &mut app,
        "early",
        &[("20270112", "1166.20", "HARBOR LANE BAKERY", &number)],
    );
    let row = waiting_from(&app, "HARBOR LANE BAKERY");
    assert_eq!(row.level, ProposalLevel::Ready);
    let Proposal::Payment(proposed) = &row.proposal else {
        panic!("expected a payment, got {:?}", row.proposal);
    };
    assert_eq!(
        (
            proposed.items[0].amount.as_str(),
            proposed.items[0].discount.as_str()
        ),
        ("1190.00", "23.80")
    );
    enter_lines(&mut app, &[&row.line_id], false);
    assert_eq!(page(&app, &vat).open, "0.00");
    let paid = &page(&app, &vat).settled_by[0].transaction;
    assert_eq!(
        splits(&app, paid),
        pairs(&[
            ("Assets:Checking", "1166.20"),
            ("Assets:Accounts receivable", "-1190.00"),
            ("Liabilities:Sales tax payable", "3.80"),
            ("Expenses:Discounts allowed", "20.00"),
        ])
    );
}

#[test]
fn a_line_to_a_receivable_account_asks_who_it_is_from() {
    let mut app = studio();
    statement(
        &mut app,
        "unknown",
        &[("20270110", "75.00", "TRANSFER 0042", "Ref 77")],
    );
    let row = waiting(&app).remove(0);
    dispatch(
        &mut app,
        Command::ChooseForLine(ChooseForLine {
            line: row.line_id.clone(),
            account: Some("Assets:Accounts receivable".into()),
            description: None,
        }),
    )
    .unwrap();
    // Chosen, but never ready: it cannot be entered without a contact.
    assert_eq!(waiting(&app)[0].level, ProposalLevel::Check);
    assert_eq!(
        code_of(dispatch(
            &mut app,
            Command::EnterLines(EnterLines {
                lines: vec![row.line_id.clone()],
                ready: false,
                account: None,
            })
        )),
        "inbox.needs_contact"
    );
    assert_eq!(enter_lines(&mut app, &[], true), 0);

    // The drawer takes the line's day, money and account, and records it as a payment.
    let offer = drawer(
        &app,
        PaymentDraftQuery {
            date: None,
            line: Some(row.line_id.clone()),
            ..received_draft("2027-01-10", None)
        },
    );
    assert_eq!(
        (
            offer.date.as_str(),
            offer.amount.as_str(),
            offer.account.as_ref().map(|account| account.path.as_str())
        ),
        ("2027-01-10", "75.00", Some("Assets:Checking"))
    );
    let mut request = payment(BAKERY, PaymentKind::Received, "2027-01-10", "75", &[]);
    request.line = Some(row.line_id.clone());
    // The line's money must be the payment's.
    let mut wrong = request.clone();
    wrong.amount = "70".into();
    assert_eq!(refused(&mut app, wrong), "payment.line");
    pay(&mut app, request);
    assert!(waiting(&app).is_empty());
    assert_eq!(open_items(&app, BAKERY, false)[0].open, "-75.00");
    assert!(app.verify_view().unwrap().healthy);
}
