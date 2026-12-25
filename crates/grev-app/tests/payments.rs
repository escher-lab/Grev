//! Payments and open items driven the way the interface drives them: money received and paid,
//! refunds, early-payment discounts, write-offs, money in another currency, credits set against
//! invoices and taken apart again, payments changed and deleted, and what ageing, the register,
//! a contact's page and the Payments tab make of it all. Every name and figure here is made up.

use std::sync::atomic::{AtomicU64, Ordering};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use grev_app::api::{
    AgeBasis, AgeingQuery, Allocate, BusinessDetailsInput, BusinessSort, ChooseForLine, Command,
    CommandResult, ContactInput, ContactRef, CreateAccount, DeleteTransaction, DocumentFormat,
    EditContact, EditPayment, EditTransaction, EnterLines, ImportStatement, InboxQuery, InboxRow,
    InboxShow, InvoiceKind, InvoiceLineInput, InvoicePage, InvoiceRef, InvoiceSide, InvoicesQuery,
    InvoicesView, IssueInvoice, NewSplit, OpenItemKind, OpenItemView, OpenItemsQuery,
    OverviewQuery, OverviewView, PaymentDraftQuery, PaymentDraftView, PaymentKind, PaymentShare,
    PaymentsQuery, PaymentsView, PostTransaction, Proposal, ProposalLevel, RecordPayment,
    RegisterQuery, SaveInvoice, SaveTaxCode, SaveTaxRate, SaveTerms, SetPrice, StatementFile,
    StatementReading, TaxCodeInput, TaxRateInput, TaxRateValueInput, TermsInput, TermsKindView,
    TransactionChange, Unallocate,
};
use grev_app::{App, AppError, Environment, Identity, NewBook};
use grev_domain::ErrorCode;
use jiff::Timestamp;
use jiff::tz::TimeZone;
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

    fn time_zone(&self) -> TimeZone {
        TimeZone::UTC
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
        chart: Some("household".to_owned()),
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

/// What is written on a transaction's splits, as (account path, memo), in order.
fn memos(app: &App, id: &str) -> Vec<(String, String)> {
    let view = app.transaction_view(id).unwrap();
    view.splits
        .into_iter()
        .map(|split| (split.account_path, split.memo))
        .collect()
}

/// Writes on each of a transaction's splits in turn, as a person does in the register.
fn write_on(app: &mut App, id: &str, words: &[&str]) {
    let view = app.transaction_view(id).unwrap();
    assert_eq!(view.splits.len(), words.len());
    dispatch(
        app,
        Command::EditTransaction(EditTransaction {
            id: id.into(),
            date: view.date,
            description: view.description,
            number: None,
            notes: None,
            currency: None,
            splits: view
                .splits
                .into_iter()
                .zip(words)
                .map(|(split, memo)| NewSplit {
                    id: Some(split.id),
                    account: split.account_id,
                    quantity: split.quantity,
                    value: Some(split.value),
                    memo: Some((*memo).into()),
                    action: None,
                })
                .collect(),
            confirm_reconciled: false,
            contact: None,
        }),
    )
    .unwrap();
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
        owed_account: None,
        transaction: None,
        line: None,
        items: Vec::new(),
        rate: None,
        write_off: None,
    }
}

/// What a recorded payment is listed as.
fn kind_of(app: &App, paid: &str) -> PaymentKind {
    let everything = PaymentsQuery {
        side: None,
        contact: None,
        search: String::new(),
        unallocated: false,
        offset: 0,
        limit: None,
    };
    let listed = app.payments_view(&everything).unwrap().payments;
    let found = listed.iter().find(|payment| payment.transaction == paid);
    found.unwrap().kind
}

/// What the drawer asks for as it opens on money recorded from the bakery, to change it.
fn changing(paid: &str) -> PaymentDraftQuery {
    PaymentDraftQuery {
        date: None,
        transaction: Some(paid.into()),
        ..received_draft("2027-01-10", None)
    }
}

/// What a proposal comes to: what the money is worth, each item's share in turn, what is written
/// off, and what waits on account.
fn comes_to(view: &PaymentDraftView) -> (Option<&str>, Vec<&str>, &str, &str) {
    (
        view.worth.as_deref(),
        view.items.iter().map(|item| item.share.as_str()).collect(),
        view.write_off.as_str(),
        view.on_account.as_str(),
    )
}

/// What the drawer sends to save a proposal as it stands.
fn as_offered(view: &PaymentDraftView) -> RecordPayment {
    RecordPayment {
        contact: view.contact.id.clone(),
        kind: view.kind,
        date: view.date.clone(),
        account: view.account.as_ref().unwrap().id.clone(),
        amount: view.amount.clone(),
        owed_account: view.owed_account.as_ref().map(|account| account.id.clone()),
        shares: view
            .items
            .iter()
            .filter(|item| !item.share.is_empty())
            .map(|item| PaymentShare {
                item: item.item.transaction.clone(),
                amount: item.share.clone(),
                discount: if item.take_discount {
                    item.discount.clone()
                } else {
                    String::new()
                },
            })
            .collect(),
        write_off: view.write_off.clone(),
        rate: None,
        number: view.number.clone(),
        description: view.description.clone(),
        line: None,
    }
}

fn change(app: &mut App, paid: &str, payment: RecordPayment) {
    dispatch(
        app,
        Command::EditPayment(Box::new(EditPayment {
            transaction: paid.into(),
            payment,
        })),
    )
    .unwrap();
}

/// Opens a payment and saves it just as it opened, which must leave it as it was, but for the
/// order of its splits: its money comes first.
fn saved_as_opened(app: &mut App, paid: &str) {
    let as_it_is = |app: &App| {
        let mut view = app.transaction_view(paid).unwrap();
        view.splits.sort_by(|a, b| a.id.cmp(&b.id));
        let open: Vec<(String, String)> = open_items(app, BAKERY, true)
            .into_iter()
            .map(|item| (item.transaction, item.open))
            .collect();
        (view, open)
    };
    let before = as_it_is(app);
    let opening = PaymentDraftQuery {
        kind: kind_of(app, paid),
        ..changing(paid)
    };
    let opened = as_offered(&drawer(app, opening));
    change(app, paid, opened);
    assert_eq!(as_it_is(app), before);
    assert!(app.verify_view().unwrap().healthy);
}

/// Enters a transaction with the bakery in the register: each split's account, what went into
/// it, what that is worth in the transaction's currency where the account's is another, and its
/// memo.
fn entered(app: &mut App, currency: &str, splits: &[(&str, &str, Option<&str>, &str)]) -> String {
    let posted = dispatch(
        app,
        Command::PostTransaction(PostTransaction {
            contact: Some(BAKERY.into()),
            date: "2027-01-10".into(),
            description: "Bakery, by transfer".into(),
            number: None,
            currency: Some(currency.into()),
            notes: None,
            splits: splits
                .iter()
                .map(|(account, quantity, value, memo)| NewSplit {
                    id: None,
                    account: (*account).into(),
                    quantity: (*quantity).into(),
                    value: value.map(Into::into),
                    memo: Some((*memo).into()),
                    action: None,
                })
                .collect(),
        }),
    );
    match posted.unwrap() {
        CommandResult::TransactionPosted(posted) => posted.id,
        other => panic!("expected a transaction, got {other:?}"),
    }
}

const EUROS: &str = "Assets:Euro account";

/// What a euro is worth from a day on.
fn euro(app: &mut App, date: &str, price: &str) {
    dispatch(
        app,
        Command::SetPrice(SetPrice {
            commodity: "EUR".into(),
            currency: Some("USD".into()),
            date: date.into(),
            price: price.into(),
            replaces: None,
        }),
    )
    .unwrap();
}

/// The studio with a bank account in euros, each worth 1.10 dollars from the first of 2027.
fn euro_studio() -> App {
    let mut app = studio();
    discount_accounts(&mut app);
    account(&mut app, "Euro account", "Assets", Some("EUR"));
    euro(&mut app, "2027-01-01", "1.10");
    app
}

fn register(app: &App, account: &str) -> grev_app::api::RegisterView {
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
            unallocated: false,
            offset: 0,
            limit: None,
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
    // Saved so, it stays as it was, though the studio has come to keep discounts elsewhere.
    account(&mut app, "Off for paying early", "Expenses", None);
    let mut elsewhere = details(true);
    elsewhere.discount_allowed = "Expenses:Off for paying early".into();
    dispatch(&mut app, Command::SetBusinessDetails(elsewhere)).unwrap();
    saved_as_opened(&mut app, &paid);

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

    // Another invoice asks just what the second does when it is paid early: the money is for the
    // one it is recorded from.
    let (_, other_txn) = invoice_for(&mut app, BAKERY, "2027-01-06", "1166.20");
    for (from, share, discount) in [
        (&second_txn, "1190.00", true),
        (&other_txn, "1166.20", false),
    ] {
        let offer = drawer(
            &app,
            PaymentDraftQuery {
                items: vec![from.clone()],
                ..received_draft("2027-01-12", Some("1166.20"))
            },
        );
        let [item, other] = offer.items.as_slice() else {
            panic!("expected two items, got {:?}", offer.items);
        };
        assert_eq!(item.item.transaction, *from);
        assert_eq!((item.share.as_str(), item.take_discount), (share, discount));
        assert_eq!(
            (other.share.as_str(), offer.on_account.as_str()),
            ("", "0.00")
        );
    }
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

    // With a contact who pays in euros, the first payment makes an account for what is owed in
    // them.
    let mut euro = contact("Rhine Bindery (made up)", true, false, false);
    euro.currency = "EUR".into();
    dispatch(&mut app, Command::CreateContact(euro)).unwrap();
    let theirs = PaymentDraftQuery {
        contact: "Rhine Bindery (made up)".into(),
        account: Some("Assets:Checking".into()),
        ..received_draft("2027-01-10", None)
    };
    let offer = app.payment_draft(&theirs).unwrap();
    assert_eq!(offer.problem, None);
    assert_eq!(
        offer.makes.map(|account| account.path).as_deref(),
        Some("Assets:Accounts receivable (EUR)")
    );
    // What they owe in dollars can be paid without it.
    let mut dollars = draft(
        InvoiceKind::Invoice,
        "Rhine Bindery (made up)",
        "2027-01-07",
        vec![line("Design work", "1", "75", "Income:Other income", "")],
    );
    dollars.currency = Some("USD".into());
    let dollars = save(&mut app, dollars);
    issue(&mut app, &dollars);
    let offer = drawer(&app, theirs);
    assert_eq!(
        (offer.currency.unwrap().code.as_str(), offer.amount.as_str()),
        ("USD", "75.00")
    );
    assert_eq!(offer.makes, None);
    let through: Vec<(&str, u32)> = offer
        .owed_accounts
        .iter()
        .map(|one| (one.account.path.as_str(), one.items))
        .collect();
    assert_eq!(
        through,
        [
            ("Assets:Accounts receivable (EUR)", 0),
            ("Assets:Accounts receivable", 1)
        ]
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
fn a_payment_changed_to_another_amount_stays_with_what_it_settled() {
    let mut app = studio();
    let (large, large_txn) = invoice_for(&mut app, BAKERY, "2027-01-01", "500");
    let (small, small_txn) = invoice_for(&mut app, BAKERY, "2027-01-02", "90");
    let paid = pay(
        &mut app,
        payment(
            BAKERY,
            PaymentKind::Received,
            "2027-01-10",
            "500",
            &[(&large_txn, "500")],
        ),
    );
    let with = |app: &App, amount: &str, items: &[&str]| {
        drawer(
            app,
            PaymentDraftQuery {
                amount: Some(amount.into()),
                items: items.iter().map(|item| (*item).to_owned()).collect(),
                ..changing(&paid)
            },
        )
    };
    let shares = |view: &PaymentDraftView| -> Vec<(String, String)> {
        view.items
            .iter()
            .map(|item| (item.item.transaction.clone(), item.share.clone()))
            .collect()
    };
    // 90.00 is just what the other invoice asks, but the payment was for this one.
    let part = with(&app, "90", &[]);
    assert_eq!(
        shares(&part),
        pairs(&[(&large_txn, "90.00"), (&small_txn, "")])
    );
    // What it settled comes first, and what is left then goes to the other.
    assert_eq!(
        shares(&with(&app, "590", &[])),
        pairs(&[(&large_txn, "500.00"), (&small_txn, "90.00")])
    );
    // Where another is asked for, that one does, whatever the money was.
    for (amount, rest) in [("100", "10.00"), ("500", "410.00")] {
        assert_eq!(
            shares(&with(&app, amount, &[&small_txn])),
            pairs(&[(&small_txn, "90.00"), (&large_txn, rest)])
        );
    }
    change(&mut app, &paid, as_offered(&part));
    assert_eq!(page(&app, &large).open, "410.00");
    assert_eq!(page(&app, &small).open, "90.00");
    assert!(app.verify_view().unwrap().healthy);
}

#[test]
fn a_payment_changed_keeps_what_was_written_on_its_splits() {
    let mut app = studio();
    discount_accounts(&mut app);
    let (_, txn) = invoice_for(&mut app, BAKERY, "2027-01-05", "100");
    let mut short = payment(
        BAKERY,
        PaymentKind::Received,
        "2027-01-10",
        "98.50",
        &[(&txn, "100")],
    );
    short.write_off = "1.50".into();
    let paid = pay(&mut app, short);
    write_on(
        &mut app,
        &paid,
        &["Counter slip 12", "Their note", "Kept by their bank"],
    );
    saved_as_opened(&mut app, &paid);

    // Another day, another account for the money and other figures, and the words are still there.
    let mut other = as_offered(&drawer(&app, changing(&paid)));
    other.date = "2027-01-11".into();
    other.account = "Assets:Savings".into();
    other.amount = "98".into();
    other.write_off = "2".into();
    change(&mut app, &paid, other);
    assert_eq!(
        splits(&app, &paid),
        pairs(&[
            ("Assets:Savings", "98.00"),
            ("Assets:Accounts receivable", "-100.00"),
            ("Expenses:Write-offs", "2.00"),
        ])
    );
    assert_eq!(
        memos(&app, &paid),
        pairs(&[
            ("Assets:Savings", "Counter slip 12"),
            ("Assets:Accounts receivable", "Their note"),
            ("Expenses:Write-offs", "Kept by their bank"),
        ])
    );

    // What is owed can be in more splits than one, which a change makes one of: what each said
    // is said once.
    let parts = entered(
        &mut app,
        "USD",
        &[
            ("Assets:Checking", "60", None, "Cheque 12"),
            ("Assets:Accounts receivable", "-30", None, "For January"),
            ("Assets:Accounts receivable", "-20", None, "On account"),
            ("Assets:Accounts receivable", "-9", None, "For January"),
            ("Assets:Accounts receivable", "-1", None, ""),
        ],
    );
    let opened = as_offered(&drawer(&app, changing(&parts)));
    change(&mut app, &parts, opened);
    assert_eq!(
        memos(&app, &parts),
        pairs(&[
            ("Assets:Checking", "Cheque 12"),
            ("Assets:Accounts receivable", "For January; On account"),
        ])
    );
    assert!(app.verify_view().unwrap().healthy);
}

#[test]
fn a_payment_changed_to_another_kind_is_offered_what_that_settles() {
    let mut app = studio();
    discount_accounts(&mut app);
    let (id, txn) = invoice_for(&mut app, BAKERY, "2027-01-05", "40");
    let credit = pay(
        &mut app,
        payment(BAKERY, PaymentKind::Received, "2027-01-08", "60", &[]),
    );
    let mut wrong = payment(
        BAKERY,
        PaymentKind::Received,
        "2027-01-10",
        "39.50",
        &[(&txn, "40")],
    );
    wrong.write_off = "0.50".into();
    let paid = pay(&mut app, wrong);
    let shares = |view: &PaymentDraftView| -> Vec<(String, String)> {
        view.items
            .iter()
            .map(|item| (item.item.transaction.clone(), item.share.clone()))
            .collect()
    };
    let as_a = |app: &App, kind: PaymentKind| {
        drawer(
            app,
            PaymentDraftQuery {
                kind,
                ..changing(&paid)
            },
        )
    };

    // It turns out to have been paid back to them, out of what they had on account: for the same
    // money, which wrote nothing off.
    let refund = as_a(&app, PaymentKind::RefundToThem);
    assert_eq!(refund.kind, PaymentKind::RefundToThem);
    assert_eq!(refund.amount, "39.50");
    assert_eq!(shares(&refund), pairs(&[(&credit, "39.50")]));
    assert_eq!(
        (refund.write_off.as_str(), refund.on_account.as_str()),
        ("", "0.00")
    );
    change(&mut app, &paid, as_offered(&refund));
    assert_eq!(
        splits(&app, &paid),
        pairs(&[
            ("Assets:Checking", "-39.50"),
            ("Assets:Accounts receivable", "39.50"),
        ])
    );
    assert_eq!(page(&app, &id).open, "40.00");

    // And the other way about.
    let received = as_a(&app, PaymentKind::Received);
    assert_eq!(shares(&received), pairs(&[(&txn, "39.50")]));
    change(&mut app, &paid, as_offered(&received));
    assert_eq!(page(&app, &id).open, "0.50");

    // Money from someone who is a supplier too can have been money paid to them. What was
    // written on it goes with it, to the account for what is owed to them.
    const BOTH: &str = "Tidewater Print (made up)";
    dispatch(
        &mut app,
        Command::CreateContact(contact(BOTH, true, true, false)),
    )
    .unwrap();
    let bill = save(
        &mut app,
        draft(
            InvoiceKind::Bill,
            BOTH,
            "2027-01-04",
            vec![line("Cards", "1", "25", "Expenses:Other expenses", "")],
        ),
    );
    let (_, bill_txn) = enter(&mut app, &bill);
    let from_them = pay(
        &mut app,
        payment(BOTH, PaymentKind::Received, "2027-01-10", "25", &[]),
    );
    write_on(&mut app, &from_them, &["Transfer 9", "Cards"]);
    let opened = drawer(
        &app,
        PaymentDraftQuery {
            contact: BOTH.into(),
            kind: PaymentKind::Paid,
            ..changing(&from_them)
        },
    );
    assert_eq!(shares(&opened), pairs(&[(&bill_txn, "25.00")]));
    change(&mut app, &from_them, as_offered(&opened));
    assert_eq!(page(&app, &bill).open, "0.00");
    assert_eq!(
        memos(&app, &from_them),
        pairs(&[
            ("Assets:Checking", "Transfer 9"),
            ("Liabilities:Accounts payable", "Cards"),
        ])
    );
    assert!(app.verify_view().unwrap().healthy);
}

#[test]
fn a_rate_typed_says_what_the_money_settles() {
    let mut app = euro_studio();
    let (first, first_txn) = invoice_for(&mut app, BAKERY, "2026-12-20", "120");
    invoice_for(&mut app, BAKERY, "2026-12-21", "110");
    let query = |date: &str, amount: Option<&str>, rate: Option<&str>| PaymentDraftQuery {
        account: Some(EUROS.into()),
        rate: rate.map(Into::into),
        ..received_draft(date, amount)
    };

    // A hundred euros are exactly the second invoice at the price list's 1.10, which an empty
    // rate stands for too, and exactly the first at 1.2.
    for rate in [None, Some("")] {
        let offer = drawer(&app, query("2027-01-10", Some("100"), rate));
        assert_eq!(offer.rate.as_deref(), Some("1.1"));
        assert_eq!(
            comes_to(&offer),
            (Some("110.00"), vec!["", "110.00"], "", "0.00")
        );
    }
    let offer = drawer(&app, query("2027-01-10", Some("100"), Some("1.2")));
    assert_eq!(offer.rate.as_deref(), Some("1.2"));
    assert_eq!(
        comes_to(&offer),
        (Some("120.00"), vec!["120.00", ""], "", "0.00")
    );
    // With no amount typed, the money asked for is what settles everything at that rate.
    let offer = drawer(&app, query("2027-01-10", None, Some("1.15")));
    assert_eq!(offer.amount, "200.00");
    assert_eq!(
        comes_to(&offer),
        (Some("230.00"), vec!["120.00", "110.00"], "", "0.00")
    );

    // Before the price list's first rate, nothing says what the money is worth: until one is
    // typed, which is then all it needs.
    let unknown = app
        .payment_draft(&query("2026-12-28", Some("100"), None))
        .unwrap();
    assert_eq!(
        unknown
            .problem
            .as_ref()
            .map(|problem| problem.code.as_str()),
        Some("invoice.rate")
    );
    assert_eq!(unknown.rate, None);
    assert_eq!(comes_to(&unknown), (None, vec!["", ""], "", ""));
    let offer = drawer(&app, query("2026-12-28", Some("100"), Some("1.2")));
    assert_eq!(
        comes_to(&offer),
        (Some("120.00"), vec!["120.00", ""], "", "0.00")
    );
    let mut early = payment(
        BAKERY,
        PaymentKind::Received,
        "2026-12-28",
        "100",
        &[(&first_txn, "120")],
    );
    early.account = EUROS.into();
    early.rate = Some("1.2".into());
    pay(&mut app, early);
    assert_eq!(page(&app, &first).open, "0.00");

    // One that cannot be a rate is named as what is wrong, and the rest of the form stands.
    for (rate, wrong) in [
        ("0", "price.invalid"),
        ("one", "price.invalid"),
        ("1.2345678901234567891", "price.too_precise"),
        ("9999999999999999", "price.overflow"),
    ] {
        let view = app
            .payment_draft(&query("2027-01-10", Some("100"), Some(rate)))
            .unwrap();
        assert_eq!(
            view.problem.map(|problem| problem.code).as_deref(),
            Some(wrong),
            "{rate}"
        );
        assert_eq!((view.amount.as_str(), view.worth), ("100.00", None));
    }
}

#[test]
fn the_money_asked_for_is_worth_what_it_settles() {
    let mut app = euro_studio();
    let (id, _) = invoice_for(&mut app, BAKERY, "2027-01-05", "100.09");
    // 87.03 euros at 1.15 are a cent short of it.
    let offer = drawer(
        &app,
        PaymentDraftQuery {
            account: Some(EUROS.into()),
            rate: Some("1.15".into()),
            ..received_draft("2027-01-10", None)
        },
    );
    assert_eq!(offer.amount, "87.04");
    assert_eq!(
        comes_to(&offer),
        (Some("100.10"), vec!["100.09"], "", "0.01")
    );
    let mut request = as_offered(&offer);
    request.rate = Some("1.15".into());
    pay(&mut app, request);
    assert_eq!(page(&app, &id).open, "0.00");
}

#[test]
fn a_payment_keeps_the_rate_typed_for_it() {
    let mut app = euro_studio();
    let (_, first) = invoice_for(&mut app, BAKERY, "2026-12-20", "500");
    // It would go to this one, were what it settles worked out afresh.
    invoice_for(&mut app, BAKERY, "2026-12-21", "129.99");
    let mut typed = payment(
        BAKERY,
        PaymentKind::Received,
        "2027-01-10",
        "99.99",
        &[(&first, "119.99")],
    );
    typed.account = EUROS.into();
    typed.rate = Some("1.2".into());
    let paid = pay(&mut app, typed);

    // The rate is worked out from the two figures, and told as it was typed.
    let opened = drawer(&app, changing(&paid));
    assert_eq!(
        (opened.amount.as_str(), opened.rate.as_deref()),
        ("99.99", Some("1.2"))
    );
    assert_eq!(
        comes_to(&opened),
        (Some("119.99"), vec!["119.99", ""], "", "0.00")
    );
    saved_as_opened(&mut app, &paid);

    // On another day it keeps its rate.
    let later = drawer(
        &app,
        PaymentDraftQuery {
            date: Some("2027-01-12".into()),
            ..changing(&paid)
        },
    );
    assert_eq!(later.rate.as_deref(), Some("1.2"));
    assert_eq!(
        comes_to(&later),
        (Some("119.99"), vec!["119.99", ""], "", "0.00")
    );
    let worth = |app: &App| splits(app, &paid)[0].1.clone();
    change(&mut app, &paid, as_offered(&later));
    assert_eq!(worth(&app), "119.99");

    // At another rate it settles more or less of what it settled, and nothing else; and an empty
    // one is the price list's.
    let at = |app: &App, rate: &str| {
        drawer(
            app,
            PaymentDraftQuery {
                rate: Some(rate.into()),
                ..changing(&paid)
            },
        )
    };
    assert_eq!(
        comes_to(&at(&app, "1.3")),
        (Some("129.99"), vec!["129.99", ""], "", "0.00")
    );
    let listed = at(&app, "");
    assert_eq!(listed.rate.as_deref(), Some("1.1"));
    assert_eq!(
        comes_to(&listed),
        (Some("109.99"), vec!["109.99", ""], "", "0.00")
    );
    let mut cleared = as_offered(&listed);
    cleared.rate = Some(String::new());
    change(&mut app, &paid, cleared);
    assert_eq!(worth(&app), "109.99");
}

#[test]
fn a_payment_at_the_price_list_s_rate_takes_another_day_s_but_not_a_later_price() {
    let mut app = euro_studio();
    euro(&mut app, "2027-01-12", "1.15");
    let (_, txn) = invoice_for(&mut app, BAKERY, "2026-12-20", "500");
    let mut listed = payment(
        BAKERY,
        PaymentKind::Received,
        "2027-01-10",
        "100",
        &[(&txn, "110")],
    );
    listed.account = EUROS.into();
    let paid = pay(&mut app, listed);
    saved_as_opened(&mut app, &paid);

    // Moved to a day with another rate, it settles what it is worth there.
    let later = drawer(
        &app,
        PaymentDraftQuery {
            date: Some("2027-01-12".into()),
            ..changing(&paid)
        },
    );
    assert_eq!(later.rate.as_deref(), Some("1.15"));
    assert_eq!(
        comes_to(&later),
        (Some("115.00"), vec!["115.00"], "", "0.00")
    );
    change(&mut app, &paid, as_offered(&later));
    assert_eq!(splits(&app, &paid)[0].1, "115.00");

    // A price put right since says nothing of what the payment was recorded at.
    euro(&mut app, "2027-01-12", "1.25");
    let opened = drawer(&app, changing(&paid));
    assert_eq!(opened.rate.as_deref(), Some("1.15"));
    assert_eq!(
        comes_to(&opened),
        (Some("115.00"), vec!["115.00"], "", "0.00")
    );
    saved_as_opened(&mut app, &paid);
}

#[test]
fn a_difference_written_off_settles_as_the_money_does() {
    let mut app = studio();
    discount_accounts(&mut app);
    invoice_for(&mut app, BAKERY, "2027-01-04", "50");
    invoice_for(&mut app, BAKERY, "2027-01-05", "20");
    let query = |amount: Option<&str>, write_off: &str| PaymentDraftQuery {
        write_off: Some(write_off.into()),
        ..received_draft("2027-01-10", amount)
    };
    // 19.60 with 0.40 written off is exactly the second invoice.
    assert_eq!(
        comes_to(&drawer(&app, query(Some("19.60"), "0.40"))),
        (Some("19.60"), vec!["", "20.00"], "0.40", "0.00")
    );
    // With no amount typed, the money asked for is what is then left to settle, if anything.
    let offer = drawer(&app, query(None, "0.40"));
    assert_eq!(offer.amount, "69.60");
    assert_eq!(
        comes_to(&offer),
        (Some("69.60"), vec!["50.00", "20.00"], "0.40", "0.00")
    );
    let offer = drawer(&app, query(None, "75"));
    assert_eq!(offer.amount, "0.00");
    assert_eq!(
        comes_to(&offer),
        (Some("0.00"), vec!["50.00", "20.00"], "75.00", "5.00")
    );
    // One that cannot be written off is named as what is wrong, and the rest of the form stands.
    for (write_off, wrong) in [
        ("-1", "payment.amount"),
        ("99999999999999999999", "amount.overflow"),
    ] {
        let view = app.payment_draft(&query(Some("19.60"), write_off)).unwrap();
        assert_eq!(
            view.problem.map(|problem| problem.code).as_deref(),
            Some(wrong)
        );
        assert_eq!((view.amount.as_str(), view.items.len()), ("19.60", 2));
    }
}

#[test]
fn an_amount_that_cannot_be_taken_is_what_is_wrong_and_the_rest_of_the_form_stands() {
    let mut app = studio();
    discount_accounts(&mut app);
    let (_, txn) = invoice_for(&mut app, BAKERY, "2027-01-04", "50");
    let paid = pay(
        &mut app,
        payment(
            BAKERY,
            PaymentKind::Received,
            "2027-01-10",
            "20",
            &[(&txn, "20")],
        ),
    );
    let wrong = |view: &PaymentDraftView| view.problem.as_ref().map(|problem| problem.code.clone());
    for (amount, code) in [
        ("99999999999999999999", "amount.overflow"),
        ("12.345", "amount.too_precise"),
        ("twelve", "amount.invalid"),
    ] {
        for query in [received_draft("2027-01-10", None), changing(&paid)] {
            let view = app
                .payment_draft(&PaymentDraftQuery {
                    amount: Some(amount.into()),
                    ..query
                })
                .unwrap();
            assert_eq!(wrong(&view).as_deref(), Some(code), "{amount}");
            // What is open is listed, and nothing is proposed for it.
            assert_eq!(view.amount, "", "{amount}");
            assert_eq!(comes_to(&view), (None, vec![""], "", ""), "{amount}");
        }
    }

    // The most that can be kept is taken, though not with a difference beside it.
    const MOST: &str = "92233720368547758.07";
    let most = received_draft("2027-01-10", Some(MOST));
    assert_eq!(
        comes_to(&drawer(&app, most.clone())),
        (Some(MOST), vec!["30.00"], "", "92233720368547728.07")
    );
    let view = app
        .payment_draft(&PaymentDraftQuery {
            write_off: Some("0.01".into()),
            ..most
        })
        .unwrap();
    assert_eq!(wrong(&view).as_deref(), Some("amount.overflow"));
    assert_eq!(view.amount, MOST);
    assert_eq!(comes_to(&view), (None, vec![""], "0.01", ""));

    // Nor is it recorded so, or as more than one part of an item.
    let mut over = payment(
        BAKERY,
        PaymentKind::Received,
        "2027-01-10",
        MOST,
        &[(&txn, "30")],
    );
    over.write_off = "0.01".into();
    assert_eq!(refused(&mut app, over), "amount.overflow");
    let twice = payment(
        BAKERY,
        PaymentKind::Received,
        "2027-01-10",
        "30",
        &[(&txn, MOST), (&txn, MOST)],
    );
    assert_eq!(refused(&mut app, twice), "amount.overflow");
}

#[test]
fn a_write_off_stays_where_it_was_put_as_the_payment_changes() {
    let mut app = studio();
    discount_accounts(&mut app);
    let (id, txn) = invoice_for(&mut app, BAKERY, "2027-01-05", "20");
    let mut short = payment(
        BAKERY,
        PaymentKind::Received,
        "2027-01-10",
        "19.60",
        &[(&txn, "20")],
    );
    short.write_off = "0.40".into();
    let paid = pay(&mut app, short);
    // From now on the studio keeps its write-offs somewhere else.
    account(&mut app, "Small differences", "Expenses", None);
    let mut elsewhere = details(true);
    elsewhere.write_off = "Expenses:Small differences".into();
    dispatch(&mut app, Command::SetBusinessDetails(elsewhere)).unwrap();
    let kept_in = |view: &PaymentDraftView| {
        view.write_off_account
            .as_ref()
            .map(|account| account.path.clone())
    };
    assert_eq!(
        kept_in(&drawer(&app, received_draft("2027-01-10", None))).as_deref(),
        Some("Expenses:Small differences")
    );

    let opened = drawer(&app, changing(&paid));
    assert_eq!(
        comes_to(&opened),
        (Some("19.60"), vec!["20.00"], "0.40", "0.00")
    );
    assert_eq!(kept_in(&opened).as_deref(), Some("Expenses:Write-offs"));
    saved_as_opened(&mut app, &paid);

    // Typed again, the same amount is the same payment. With another, what to write off is for
    // whoever types it to say.
    let with = |app: &App, amount: &str, write_off: Option<&str>| {
        drawer(
            app,
            PaymentDraftQuery {
                amount: Some(amount.into()),
                write_off: write_off.map(Into::into),
                ..changing(&paid)
            },
        )
    };
    assert_eq!(
        comes_to(&with(&app, "19.60", None)),
        (Some("19.60"), vec!["20.00"], "0.40", "0.00")
    );
    assert_eq!(
        comes_to(&with(&app, "20", None)),
        (Some("20.00"), vec!["20.00"], "", "0.00")
    );
    // With less written off, the same money settles less of what it settled.
    assert_eq!(
        comes_to(&with(&app, "19.60", Some("0.30"))),
        (Some("19.60"), vec!["19.90"], "0.30", "0.00")
    );
    let less = with(&app, "19.50", Some("0.50"));
    assert_eq!(
        comes_to(&less),
        (Some("19.50"), vec!["20.00"], "0.50", "0.00")
    );
    // Another difference goes where the last one did.
    change(&mut app, &paid, as_offered(&less));
    assert_eq!(
        splits(&app, &paid),
        pairs(&[
            ("Assets:Checking", "19.50"),
            ("Assets:Accounts receivable", "-20.00"),
            ("Expenses:Write-offs", "0.50"),
        ])
    );
    // And none at all leaves the rest open again.
    let mut none = as_offered(&less);
    none.write_off = String::new();
    none.shares[0].amount = "19.50".into();
    change(&mut app, &paid, none);
    assert_eq!(splits(&app, &paid).len(), 2);
    assert_eq!(page(&app, &id).open, "0.50");

    // Written off anew, it goes where the studio now says; and the other way about where it turns
    // out to have been a refund.
    let mut refund = as_offered(&less);
    change(&mut app, &paid, refund.clone());
    refund.kind = PaymentKind::RefundToThem;
    refund.shares.clear();
    change(&mut app, &paid, refund);
    assert_eq!(
        splits(&app, &paid),
        pairs(&[
            ("Assets:Checking", "-19.50"),
            ("Assets:Accounts receivable", "20.00"),
            ("Expenses:Small differences", "-0.50"),
        ])
    );
}

#[test]
fn a_discount_and_a_write_off_kept_in_one_account_stay_two_splits() {
    let mut app = studio();
    discount_accounts(&mut app);
    let mut business = details(true);
    business.write_off = "Expenses:Discounts allowed".into();
    dispatch(&mut app, Command::SetBusinessDetails(business)).unwrap();
    let (_, txn) = invoice_for(&mut app, BAKERY, "2027-01-05", "100");
    let mut paid = payment(
        BAKERY,
        PaymentKind::Received,
        "2027-01-10",
        "94.60",
        &[(&txn, "100")],
    );
    paid.shares[0].discount = "5".into();
    paid.write_off = "0.40".into();
    let mut less = paid.clone();
    let paid = pay(&mut app, paid);
    let each = |app: &App| -> Vec<String> {
        let view = app.transaction_view(&paid).unwrap();
        view.splits.into_iter().map(|split| split.id).collect()
    };
    let before = each(&app);

    // More is written off, and the discount is what it was.
    less.amount = "94.50".into();
    less.write_off = "0.50".into();
    change(&mut app, &paid, less.clone());
    assert_eq!(
        splits(&app, &paid),
        pairs(&[
            ("Assets:Checking", "94.50"),
            ("Assets:Accounts receivable", "-100.00"),
            ("Expenses:Discounts allowed", "5.00"),
            ("Expenses:Discounts allowed", "0.50"),
        ])
    );
    assert_eq!(each(&app), before);

    // All of it is written off instead: the number the discount was known by goes with it.
    less.shares[0].discount = String::new();
    less.write_off = "5.50".into();
    change(&mut app, &paid, less);
    assert_eq!(
        memos(&app, &paid),
        pairs(&[
            ("Assets:Checking", ""),
            ("Assets:Accounts receivable", ""),
            ("Expenses:Discounts allowed", ""),
        ])
    );
    let opened = drawer(&app, changing(&paid));
    assert_eq!(
        comes_to(&opened),
        (Some("94.50"), vec!["100.00"], "5.50", "0.00")
    );
    assert!(!opened.items[0].take_discount);
}

#[test]
fn what_the_bank_kept_of_a_payment_stays_what_it_was() {
    // Nowhere is said for write-offs to go.
    let mut app = studio();
    account(&mut app, "Bank charges", "Expenses", None);
    account(&mut app, "Postage", "Expenses", None);
    let (_, txn) = invoice_for(&mut app, BAKERY, "2027-01-05", "100");
    let (_, next) = invoice_for(&mut app, BAKERY, "2027-01-06", "200");

    // What a payment entered in the register did beside its money is kept split by split, in
    // the accounts and the words it was entered in.
    let paid = entered(
        &mut app,
        "USD",
        &[
            ("Assets:Checking", "98.50", None, ""),
            ("Expenses:Bank charges", "1.25", None, "Kept back"),
            ("Expenses:Postage", "0.25", None, "For the letter"),
            ("Assets:Accounts receivable", "-100", None, ""),
        ],
    );
    dispatch(&mut app, allocate(&paid, &[(&txn, "100")])).unwrap();
    let opened = drawer(&app, changing(&paid));
    assert_eq!(
        comes_to(&opened),
        (Some("98.50"), vec!["100.00", ""], "1.50", "0.00")
    );
    assert_eq!(opened.write_off_account, None);
    saved_as_opened(&mut app, &paid);

    // So is one the other way, though none can be typed so.
    let over = entered(
        &mut app,
        "USD",
        &[
            ("Assets:Checking", "200.05", None, ""),
            ("Income:Other income", "-0.05", None, "Rounded up"),
            ("Assets:Accounts receivable", "-200", None, ""),
        ],
    );
    dispatch(&mut app, allocate(&over, &[(&next, "200")])).unwrap();
    let opened = drawer(&app, changing(&over));
    assert_eq!(
        comes_to(&opened),
        (Some("200.05"), vec!["200.00"], "-0.05", "0.00")
    );
    saved_as_opened(&mut app, &over);
    let mut other = as_offered(&opened);
    other.write_off = "-0.04".into();
    assert_eq!(
        code_of(dispatch(
            &mut app,
            Command::EditPayment(Box::new(EditPayment {
                transaction: over,
                payment: other,
            }))
        )),
        "payment.amount"
    );

    // What names the item it was kept from is a discount on it: but not more than was settled of
    // it, nor on a refund, which takes none.
    let (number, large) = {
        let id = bakery_invoice(&mut app, "2027-01-07");
        issue(&mut app, &id)
    };
    let part = entered(
        &mut app,
        "USD",
        &[
            ("Assets:Checking", "7", None, ""),
            ("Expenses:Bank charges", "5", None, &number),
            ("Assets:Accounts receivable", "-12", None, ""),
        ],
    );
    dispatch(&mut app, allocate(&part, &[(&large, "4")])).unwrap();
    let opened = drawer(&app, changing(&part));
    assert_eq!(
        comes_to(&opened),
        (Some("7.00"), vec!["4.00"], "5.00", "8.00")
    );
    saved_as_opened(&mut app, &part);
    // Another amount kept back is still no discount, so it no longer names the item.
    let mut less = as_offered(&opened);
    less.write_off = "3".into();
    change(&mut app, &part, less);
    let opened = drawer(&app, changing(&part));
    assert_eq!(
        comes_to(&opened),
        (Some("7.00"), vec!["4.00"], "3.00", "6.00")
    );
    let (number, credit) = {
        let goodwill = line("Goodwill", "1", "8", "Income:Other income", "");
        let note = draft(
            InvoiceKind::CreditNote,
            BAKERY,
            "2027-01-09",
            vec![goodwill],
        );
        let id = save(&mut app, note);
        issue(&mut app, &id)
    };
    let refund = entered(
        &mut app,
        "USD",
        &[
            ("Assets:Checking", "-6", None, ""),
            ("Income:Other income", "-2", None, &number),
            ("Assets:Accounts receivable", "8", None, ""),
        ],
    );
    dispatch(&mut app, allocate(&credit, &[(&refund, "8")])).unwrap();
    let kind = kind_of(&app, &refund);
    assert_eq!(kind, PaymentKind::RefundToThem);
    let opened = drawer(
        &app,
        PaymentDraftQuery {
            kind,
            ..changing(&refund)
        },
    );
    assert_eq!(
        comes_to(&opened),
        (Some("6.00"), vec!["8.00", ""], "2.00", "0.00")
    );
    saved_as_opened(&mut app, &refund);
}

#[test]
fn a_payment_entered_in_its_money_s_currency_is_worth_what_it_settles() {
    let mut app = euro_studio();
    account(&mut app, "Bank charges", "Expenses", None);
    account(&mut app, "Euro charges", "Expenses", Some("EUR"));
    let (_, txn) = invoice_for(&mut app, BAKERY, "2027-01-05", "120");
    // A hundred euros for an invoice in dollars, entered in euros, of which the bank kept one:
    // half of it counted in dollars, at a rate of the bank's.
    let paid = entered(
        &mut app,
        "EUR",
        &[
            (EUROS, "99", None, ""),
            ("Expenses:Bank charges", "0.61", Some("0.50"), "Half"),
            ("Expenses:Euro charges", "0.50", None, "The other half"),
            ("Assets:Accounts receivable", "-120", Some("-100"), ""),
        ],
    );
    dispatch(&mut app, allocate(&paid, &[(&txn, "120")])).unwrap();
    let opened = drawer(&app, changing(&paid));
    assert_eq!(
        (opened.amount.as_str(), opened.rate.as_deref()),
        ("99.00", Some("1.1999"))
    );
    assert_eq!(
        comes_to(&opened),
        (Some("118.79"), vec!["120.00"], "1.21", "0.00")
    );

    // Saved as it opened, it is counted in dollars now, and each account holds what it did.
    let held = |app: &App| -> Vec<(String, String, String)> {
        let mut splits = app.transaction_view(&paid).unwrap().splits;
        splits.sort_by(|a, b| a.id.cmp(&b.id));
        splits
            .into_iter()
            .map(|split| (split.account_path, split.quantity, split.memo))
            .collect()
    };
    let before = held(&app);
    change(&mut app, &paid, as_offered(&opened));
    assert_eq!(held(&app), before);
    assert_eq!(splits(&app, &paid)[0].1, "118.79");
    saved_as_opened(&mut app, &paid);
}

#[test]
fn a_difference_kept_in_the_money_s_currency_goes_at_the_payment_s_rate() {
    let mut app = euro_studio();
    account(&mut app, "Euro differences", "Expenses", Some("EUR"));
    let mut business = details(true);
    business.write_off = "Expenses:Euro differences".into();
    dispatch(&mut app, Command::SetBusinessDetails(business)).unwrap();
    let (id, txn) = invoice_for(&mut app, BAKERY, "2026-12-20", "120");
    // On a day the price list has no rate for.
    let mut short = payment(
        BAKERY,
        PaymentKind::Received,
        "2026-12-28",
        "99.50",
        &[(&txn, "120")],
    );
    short.account = EUROS.into();
    short.rate = Some("1.2".into());
    short.write_off = "0.60".into();
    let paid = pay(&mut app, short);
    let view = app.transaction_view(&paid).unwrap();
    let written = view.splits.last().unwrap();
    assert_eq!(
        (
            written.account_path.as_str(),
            written.quantity.as_str(),
            written.value.as_str()
        ),
        ("Expenses:Euro differences", "0.50", "0.60")
    );
    assert_eq!(page(&app, &id).open, "0.00");
    saved_as_opened(&mut app, &paid);

    // One entered as something else stays that, while the money is what it was; and follows the
    // rate once that is another.
    let (_, next) = invoice_for(&mut app, BAKERY, "2027-01-05", "120");
    let odd = entered(
        &mut app,
        "USD",
        &[
            (EUROS, "99", Some("118.80"), ""),
            ("Expenses:Euro differences", "0.95", Some("1.20"), ""),
            ("Assets:Accounts receivable", "-120", None, ""),
        ],
    );
    dispatch(&mut app, allocate(&odd, &[(&next, "120")])).unwrap();
    saved_as_opened(&mut app, &odd);
    let mut dearer = as_offered(&drawer(
        &app,
        PaymentDraftQuery {
            rate: Some("1.25".into()),
            ..changing(&odd)
        },
    ));
    dearer.rate = Some("1.25".into());
    change(&mut app, &odd, dearer);
    let splits = app.transaction_view(&odd).unwrap().splits;
    assert_eq!(
        (splits[2].quantity.as_str(), splits[2].value.as_str()),
        ("0.96", "1.20")
    );
}

#[test]
fn a_payment_moved_to_an_account_in_another_currency_brings_its_figure() {
    let mut app = euro_studio();
    account(&mut app, "Yen account", "Assets", Some("JPY"));
    let (_, txn) = invoice_for(&mut app, BAKERY, "2027-01-05", "500");
    let paid = pay(
        &mut app,
        payment(
            BAKERY,
            PaymentKind::Received,
            "2027-01-10",
            "100",
            &[(&txn, "100")],
        ),
    );
    // A hundred dollars typed for a hundred yen, which have no smaller coin.
    let moved = drawer(
        &app,
        PaymentDraftQuery {
            account: Some("Assets:Yen account".into()),
            rate: Some("0.0065".into()),
            ..changing(&paid)
        },
    );
    assert_eq!(moved.amount, "100");
    assert_eq!(comes_to(&moved), (Some("0.65"), vec!["0.65"], "", "0.00"));

    // A rate euros were recorded at was for euros: yen have none here, so one is asked for.
    let mut euros = payment(
        BAKERY,
        PaymentKind::Received,
        "2027-01-11",
        "100",
        &[(&txn, "120")],
    );
    euros.account = EUROS.into();
    euros.rate = Some("1.2".into());
    let euros = pay(&mut app, euros);
    let moved = app
        .payment_draft(&PaymentDraftQuery {
            account: Some("Assets:Yen account".into()),
            ..changing(&euros)
        })
        .unwrap();
    assert_eq!((moved.amount.as_str(), moved.rate), ("100", None));
    assert_eq!(
        moved.problem.map(|problem| problem.code).as_deref(),
        Some("invoice.rate")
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

/// A document of one line for less than nothing, issued or entered: its id and its transaction.
fn below_nothing(
    app: &mut App,
    kind: InvoiceKind,
    contact: &str,
    date: &str,
    price: &str,
) -> (String, String) {
    let sold = kind == InvoiceKind::Invoice;
    let account = if sold {
        "Income:Other income"
    } else {
        "Expenses:Other expenses"
    };
    let lines = vec![line("Given back", "-1", price, account, "")];
    let id = save(app, draft(kind, contact, date, lines));
    let (_, txn) = if sold {
        issue(app, &id)
    } else {
        enter(app, &id)
    };
    (id, txn)
}

#[test]
fn what_a_document_below_nothing_leaves_open_is_set_against_what_is_owed_or_paid_back() {
    let mut app = studio();
    let (owed, owed_txn) = invoice_for(&mut app, BAKERY, "2027-01-05", "100");
    let (back, back_txn) =
        below_nothing(&mut app, InvoiceKind::Invoice, BAKERY, "2027-01-06", "30");
    let page_of = |app: &App, contact: &str| {
        app.contact_page_view(&ContactRef { id: contact.into() })
            .unwrap()
    };
    // Their page takes the 30 the bakery is owed off what it owes, and only what it owes is
    // late: both are past the day they were due.
    let bakery = page_of(&app, BAKERY);
    let said: Vec<(&str, &str, bool)> = bakery
        .documents
        .iter()
        .map(|one| (one.total.as_str(), one.open.as_str(), one.overdue))
        .collect();
    assert_eq!(
        said,
        [("-30.00", "-30.00", false), ("100.00", "100.00", true)]
    );
    let tiles = &bakery.tiles;
    assert_eq!(
        (
            tiles.owes_you.as_str(),
            tiles.credit.as_str(),
            (tiles.overdue.as_str(), tiles.overdue_count),
            tiles.sales_this_year.as_str()
        ),
        ("70.00", "30.00", ("100.00", 1), "70.00")
    );

    // Set against the other invoice, it pays part of it, and undo takes the two apart again.
    dispatch(&mut app, allocate(&back_txn, &[(&owed_txn, "30")])).unwrap();
    assert_eq!(page(&app, &owed).open, "70.00");
    assert_eq!(page(&app, &back).open, "0.00");
    app.dispatch(Command::Undo).unwrap();

    // Or it is paid back, all of it or part, with a refund: money received cannot settle it.
    let refund = |amount: &str| {
        payment(
            BAKERY,
            PaymentKind::RefundToThem,
            "2027-01-12",
            amount,
            &[(&back_txn, amount)],
        )
    };
    let received = RecordPayment {
        kind: PaymentKind::Received,
        ..refund("10")
    };
    assert_eq!(refused(&mut app, received), "payment.exceeds");
    let offered = drawer(
        &app,
        PaymentDraftQuery {
            kind: PaymentKind::RefundToThem,
            items: vec![back_txn.clone()],
            ..received_draft("2027-01-12", None)
        },
    );
    assert_eq!(offered.amount, "30.00");
    assert_eq!(offered.items.len(), 1);
    pay(&mut app, refund("10"));
    assert_eq!(page(&app, &back).open, "-20.00");
    assert_eq!(refused(&mut app, refund("20.01")), "payment.exceeds");
    let rest = pay(&mut app, refund("20"));
    assert_eq!(
        splits(&app, &rest),
        pairs(&[
            ("Assets:Checking", "-20.00"),
            ("Assets:Accounts receivable", "20.00"),
        ])
    );
    assert_eq!(page(&app, &back).open, "0.00");
    assert_eq!(page(&app, &back).settled_by.len(), 2);

    // Purchases the same way: a bill the supplier owes on, and a claim the employee does.
    for (kind, contact) in [(InvoiceKind::Bill, PAPER), (InvoiceKind::Voucher, ROBIN)] {
        let (id, txn) = below_nothing(&mut app, kind, contact, "2027-01-07", "50");
        let theirs = page_of(&app, contact);
        let only = &theirs.documents[0];
        assert_eq!((only.open.as_str(), only.overdue), ("-50.00", false));
        assert_eq!(
            (
                theirs.tiles.you_owe.as_str(),
                theirs.tiles.credit.as_str(),
                theirs.tiles.purchases_this_year.as_str()
            ),
            ("-50.00", "50.00", "-50.00")
        );
        let paid = payment(
            contact,
            PaymentKind::RefundFromThem,
            "2027-01-12",
            "50",
            &[(&txn, "50")],
        );
        pay(&mut app, paid);
        assert_eq!(page(&app, &id).open, "0.00");
    }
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
            unallocated: false,
            offset: 0,
            limit: None,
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
            unallocated: false,
            offset: 0,
            limit: None,
        })
        .unwrap();
    assert_eq!(found.payments.len(), 1);
    assert!(app.verify_view().unwrap().healthy);
}

#[test]
fn the_payments_figures_are_of_every_payment_however_its_list_is_narrowed() {
    let mut app = studio();
    let (_, invoice) = invoice_for(&mut app, BAKERY, "2027-01-05", "100");
    // The bakery pays 40.00 more than it owes; the florist and the studio pay for nothing yet.
    for (contact, kind, date, amount, shares) in [
        (
            BAKERY,
            PaymentKind::Received,
            "2027-01-08",
            "140",
            vec![(invoice.as_str(), "100")],
        ),
        (
            FLORIST,
            PaymentKind::Received,
            "2027-01-09",
            "60",
            Vec::new(),
        ),
        (PAPER, PaymentKind::Paid, "2027-01-10", "25", Vec::new()),
    ] {
        pay(&mut app, payment(contact, kind, date, amount, &shares));
    }
    // How many are listed, under which figures.
    let shown = |contact: Option<&str>, side: Option<InvoiceSide>, search: &str| {
        let view = app
            .payments_view(&PaymentsQuery {
                side,
                contact: contact.map(Into::into),
                search: search.into(),
                unallocated: false,
                offset: 0,
                limit: None,
            })
            .unwrap();
        (view.payments.len(), view.tiles)
    };
    let (listed, whole) = shown(None, None, "");
    assert_eq!(listed, 3);
    assert_eq!(
        (
            whole.received_this_month.as_str(),
            whole.paid_this_month.as_str()
        ),
        ("200.00", "25.00")
    );
    assert_eq!(
        (whole.unallocated.as_str(), whole.unallocated_count),
        ("125.00", 3)
    );

    // A side or words narrow the list alone. One that finds nothing must not say that every
    // payment is set against something.
    for (side, search, found) in [
        (Some(InvoiceSide::Sales), "", 2),
        (Some(InvoiceSide::Purchases), "", 1),
        (None, "florist", 1),
        (Some(InvoiceSide::Purchases), "florist", 0),
        (None, "nobody of that name", 0),
    ] {
        assert_eq!(
            shown(None, side, search),
            (found, whole.clone()),
            "{side:?}, {search:?}"
        );
    }

    // A contact says whose payments these are, so it narrows the figures too, but words do not.
    for (search, found) in [("", 1), ("florist", 0)] {
        let (listed, bakery) = shown(Some(BAKERY), None, search);
        assert_eq!(listed, found, "{search:?}");
        assert_eq!(
            (
                bakery.received_this_month.as_str(),
                bakery.paid_this_month.as_str(),
                bakery.unallocated.as_str(),
                bakery.unallocated_count
            ),
            ("140.00", "0.00", "40.00", 1),
            "{search:?}"
        );
    }
}

#[test]
fn the_payments_with_money_left_over_are_listed_alone_as_the_overview_counts_them() {
    let mut app = studio();
    let (_, first) = invoice_for(&mut app, BAKERY, "2027-01-05", "100");
    let (_, second) = invoice_for(&mut app, FLORIST, "2027-01-06", "60");
    // The bakery pays 40.00 more than it owes, the florist just what it does, and the studio pays
    // a supplier for nothing yet.
    for (contact, kind, date, amount, shares) in [
        (
            BAKERY,
            PaymentKind::Received,
            "2027-01-08",
            "140",
            vec![(first.as_str(), "100")],
        ),
        (
            FLORIST,
            PaymentKind::Received,
            "2027-01-09",
            "60",
            vec![(second.as_str(), "60")],
        ),
        (PAPER, PaymentKind::Paid, "2027-01-10", "25", Vec::new()),
    ] {
        pay(&mut app, payment(contact, kind, date, amount, &shares));
    }
    let shown = |unallocated: bool, side: Option<InvoiceSide>, search: &str| {
        let view = app
            .payments_view(&PaymentsQuery {
                side,
                contact: None,
                search: search.into(),
                unallocated,
                offset: 0,
                limit: None,
            })
            .unwrap();
        let left: Vec<String> = view
            .payments
            .iter()
            .map(|paid| format!("{} {}", paid.contact_name, paid.unallocated))
            .collect();
        (left, view.match_count, view.tiles)
    };
    let (every, count, tiles) = shown(false, None, "");
    assert_eq!((every.len(), count), (3, 3));
    let (left, count, narrowed) = shown(true, None, "");
    assert_eq!(
        left,
        [format!("{PAPER} 25.00"), format!("{BAKERY} 40.00")],
        "newest first"
    );
    assert_eq!(count, 2);
    // The figures are of every payment, as they are under a side or words.
    assert_eq!(narrowed, tiles);
    let overview = app
        .overview_view(&OverviewQuery {
            today: Some("2027-01-15".into()),
        })
        .unwrap();
    assert_eq!(overview.attention.unallocated_payments, count);

    // It narrows what a side or words keep.
    for (side, search, found) in [
        (Some(InvoiceSide::Sales), "", 1),
        (Some(InvoiceSide::Purchases), "", 1),
        (None, "florist", 0),
        (Some(InvoiceSide::Sales), "bakery", 1),
    ] {
        assert_eq!(shown(true, side, search).1, found, "{side:?}, {search:?}");
    }
}

#[test]
fn the_payments_list_is_sent_a_window_at_a_time_and_every_window_counts_the_whole_list() {
    let mut app = studio();
    // Five payments over five days: three received, from the bakery and the florist, two paid.
    for (contact, kind, date, amount) in [
        (BAKERY, PaymentKind::Received, "2027-01-04", "10"),
        (PAPER, PaymentKind::Paid, "2027-01-05", "20"),
        (FLORIST, PaymentKind::Received, "2027-01-06", "30"),
        (BAKERY, PaymentKind::Received, "2027-01-07", "40"),
        (PAPER, PaymentKind::Paid, "2027-01-08", "50"),
    ] {
        pay(&mut app, payment(contact, kind, date, amount, &[]));
    }
    let ask = |app: &App, side, search: &str, offset, limit| {
        app.payments_view(&PaymentsQuery {
            side,
            contact: None,
            search: search.into(),
            unallocated: false,
            offset,
            limit,
        })
        .unwrap()
    };
    let ids = |view: &PaymentsView| -> Vec<String> {
        view.payments
            .iter()
            .map(|paid| paid.transaction.clone())
            .collect()
    };
    // Asked for no number of them, every one comes.
    let whole = ask(&app, None, "", 0, None);
    assert_eq!(
        (whole.payments.len(), whole.match_count, whole.offset),
        (5, 5, 0)
    );

    // Windows of two, one after the other, are the whole list in its order, and each counts all
    // of it and leads with the figures of all of it.
    let mut paged = Vec::new();
    for offset in [0, 2, 4] {
        let window = ask(&app, None, "", offset, Some(2));
        assert_eq!((window.match_count, window.offset), (5, offset));
        assert_eq!(window.tiles, whole.tiles);
        paged.extend(ids(&window));
    }
    assert_eq!(paged, ids(&whole));
    let past = ask(&app, None, "", 8, Some(2));
    assert_eq!(
        (past.payments.len(), past.match_count, past.offset),
        (0, 5, 5)
    );

    // A side and words narrow the whole list before a window is taken from it.
    let paid = ask(&app, Some(InvoiceSide::Purchases), "", 1, Some(1));
    assert_eq!((paid.match_count, paid.payments.len()), (2, 1));
    assert_eq!(paid.payments[0].date, "2027-01-05");
    let bakery = ask(&app, None, "BAKERY", 1, Some(5));
    assert_eq!((bakery.match_count, bakery.payments.len()), (2, 1));
    assert_eq!(bakery.payments[0].date, "2027-01-04");

    // The next window asked for has the payment made since.
    pay(
        &mut app,
        payment(FLORIST, PaymentKind::Received, "2027-01-09", "60", &[]),
    );
    let newest = ask(&app, None, "", 0, Some(1));
    assert_eq!(
        (newest.match_count, newest.payments[0].date.as_str()),
        (6, "2027-01-09")
    );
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
            sort: BusinessSort::Name,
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
            sort: BusinessSort::Name,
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
            sort: BusinessSort::Name,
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
fn what_is_asked_for_is_settled_before_what_the_money_matches() {
    let mut app = studio();
    let (_, large) = invoice_for(&mut app, BAKERY, "2027-01-01", "500");
    let (_, middle) = invoice_for(&mut app, BAKERY, "2027-01-02", "200");
    let (_, small) = invoice_for(&mut app, BAKERY, "2027-01-03", "90");
    let settles = |amount: &str, items: &[&str]| {
        let view = drawer(
            &app,
            PaymentDraftQuery {
                items: items.iter().map(|item| (*item).to_owned()).collect(),
                ..received_draft("2027-01-10", Some(amount))
            },
        );
        [&large, &middle, &small].map(|txn| {
            view.items
                .iter()
                .find(|item| item.item.transaction == *txn)
                .unwrap()
                .share
                .clone()
        })
    };
    // 90.00 is just what the small invoice asks, but it is a part payment of the large one.
    assert_eq!(settles("90", &[&large]), ["90.00", "", ""]);
    // What that leaves goes to the rest as money does where nothing is asked for: to one it
    // settles exactly, or else to the oldest due.
    assert_eq!(settles("590", &[&large]), ["500.00", "", "90.00"]);
    assert_eq!(settles("600", &[&large]), ["500.00", "100.00", ""]);
    assert_eq!(settles("500", &[&small]), ["410.00", "", "90.00"]);
    // Of several asked for, one the money settles exactly comes first, or else each in the order
    // they were asked for.
    assert_eq!(settles("90", &[&middle, &small]), ["", "", "90.00"]);
    assert_eq!(settles("100", &[&middle, &small]), ["", "100.00", ""]);
    assert_eq!(settles("100", &[&small, &middle]), ["", "10.00", "90.00"]);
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
            waiting.sales_drafts,
            waiting.purchase_drafts,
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
    assert_eq!(counts(&quiet), (0, 0, 0, 0, 0));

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
    // An invoice still to issue, and two bills still to enter.
    for (kind, contact, account) in [
        (InvoiceKind::Invoice, BAKERY, income),
        (InvoiceKind::Bill, PAPER, costs),
        (InvoiceKind::Bill, PAPER, costs),
    ] {
        let lines = vec![line("Next month", "1", "90", account, "")];
        save(&mut app, draft(kind, contact, "2027-01-15", lines));
    }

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
    // One invoice is late; two bills are to pay within the week, one of them already late. The
    // drafts are counted by side, for each side lists only its own.
    assert_eq!(counts(&busy), (1, 2, 1, 2, 1));

    // The Sales and Purchases tabs say the same.
    let tiles = |side: InvoiceSide| {
        app.invoices_view(&InvoicesQuery {
            side,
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
fn the_bills_listed_as_due_are_the_ones_the_overview_counts() {
    let costs = "Expenses:Other expenses";
    let mut app = studio();
    // Today is 2027-01-15, so what falls due by the 22nd is within seven days.
    let bills = [
        // Overdue, due today, and due on the last of the seven days.
        ("2026-12-01", "2026-12-31", "200", true),
        ("2027-01-02", "2027-01-15", "80", true),
        ("2027-01-03", "2027-01-22", "60", true),
        // Due the day after that.
        ("2027-01-04", "2027-01-23", "40", false),
        // Each less than nothing, one past its day and one not yet: the supplier owes them.
        ("2026-12-02", "2027-01-05", "-30", false),
        ("2027-01-05", "2027-01-18", "-50", false),
        // Overdue and due soon, then paid in part, and one paid in full.
        ("2026-12-03", "2027-01-04", "90", true),
        ("2027-01-06", "2027-01-19", "70", true),
        ("2026-12-04", "2027-01-06", "20", false),
    ];
    let mut listed = Vec::new();
    for (date, due, amount, is_due) in bills {
        // A line's price is never less than nothing, but how many there are of it may be.
        let (quantity, price) = match amount.strip_prefix('-') {
            Some(price) => ("-1", price),
            None => ("1", amount),
        };
        let bill = SaveInvoice {
            due_date: Some(due.into()),
            ..draft(
                InvoiceKind::Bill,
                PAPER,
                date,
                vec![line("Paper", quantity, price, costs, "")],
            )
        };
        let bill = save(&mut app, bill);
        let (number, transaction) = enter(&mut app, &bill);
        if matches!(amount, "90" | "70" | "20") {
            let paid = payment(
                PAPER,
                PaymentKind::Paid,
                "2027-01-14",
                "20",
                &[(&transaction, "20")],
            );
            pay(&mut app, paid);
        }
        if is_due {
            listed.push((date, number));
        }
    }
    // Newest first, as every list is.
    listed.sort_by(|a, b| b.cmp(a));
    let listed: Vec<String> = listed.into_iter().map(|(_, number)| number).collect();
    // A bill still to enter, a supplier's credit and a voucher, each past its day: the first two
    // are not owed, and the last is no bill.
    let unentered = due_on(
        InvoiceKind::Bill,
        PAPER,
        "2026-12-05",
        "2026-12-20",
        "15",
        costs,
    );
    save(&mut app, unentered);
    let mut others = Vec::new();
    for (kind, contact) in [
        (InvoiceKind::SupplierCredit, PAPER),
        (InvoiceKind::Voucher, ROBIN),
    ] {
        let lines = vec![line("Paper", "1", "10", costs, "")];
        let id = save(&mut app, draft(kind, contact, "2027-01-08", lines));
        others.push(enter(&mut app, &id).0);
    }

    let ask = |side, kind, due| {
        app.invoices_view(&InvoicesQuery {
            side,
            kind,
            state: None,
            overdue: false,
            due,
            contact: None,
            job: None,
            search: String::new(),
            offset: 0,
            limit: None,
        })
        .unwrap()
    };
    let numbers = |view: &InvoicesView| -> Vec<String> {
        view.invoices.iter().map(|one| one.number.clone()).collect()
    };
    let counted = app
        .overview_view(&OverviewQuery {
            today: Some("2027-01-15".into()),
        })
        .unwrap()
        .attention
        .bills_due;
    let due = ask(InvoiceSide::Purchases, Some(InvoiceKind::Bill), true);
    assert_eq!(numbers(&due), listed);
    assert_eq!((due.match_count, counted), (5, 5));

    // Every kind together has the voucher too, the newest of them, which is owed from its day.
    let every = ask(InvoiceSide::Purchases, None, true);
    assert_eq!(numbers(&every), [&others[1..], &listed[..]].concat());
    // The figures over the list are of all of it, however it is narrowed.
    let whole = ask(InvoiceSide::Purchases, None, false);
    assert_eq!((whole.match_count, whole.tiles), (12, every.tiles));
    // A supplier's credit alone is never due, and nothing is sold here.
    for (side, kind) in [
        (InvoiceSide::Purchases, Some(InvoiceKind::SupplierCredit)),
        (InvoiceSide::Sales, None),
    ] {
        assert_eq!(ask(side, kind, true).match_count, 0, "{side:?} {kind:?}");
    }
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
        grev_app::api::ReconcileState::Cleared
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
fn a_payment_paid_back_goes_by_its_number_or_else_by_its_day() {
    let mut app = studio();
    let received = PaymentKind::Received;
    let back = PaymentKind::RefundToThem;
    // Two payments wait on account: one with no number, and a cheque.
    let unnumbered = pay(&mut app, payment(BAKERY, received, "2027-01-12", "40", &[]));
    let mut cheque = payment(BAKERY, received, "2027-01-13", "25", &[]);
    cheque.number = "1042".into();
    let cheque = pay(&mut app, cheque);
    statement(
        &mut app,
        "back",
        &[
            ("20270114", "-40.00", "HARBOR LANE BAKERY", "PAID BACK"),
            ("20270114", "-25.00", "HARBOR LANE BAKERY CHEQUE", "CHEQUE"),
        ],
    );

    // The inbox says what each was, and when, where it has no number to go by.
    for (payee, transaction, number, date, amount) in [
        ("HARBOR LANE BAKERY", &unnumbered, "", "2027-01-12", "40.00"),
        (
            "HARBOR LANE BAKERY CHEQUE",
            &cheque,
            "1042",
            "2027-01-13",
            "25.00",
        ),
    ] {
        let row = waiting_from(&app, payee);
        let Proposal::Payment(proposed) = &row.proposal else {
            panic!("{payee}: {:?}", row.proposal);
        };
        assert_eq!(proposed.kind, back, "{payee}");
        assert_eq!(proposed.items.len(), 1, "{payee}");
        let item = &proposed.items[0];
        assert_eq!(&item.transaction, transaction, "{payee}");
        assert_eq!(item.invoice, None, "{payee}");
        assert_eq!(item.kind, OpenItemKind::Payment, "{payee}");
        assert_eq!(
            (
                item.number.as_str(),
                item.date.as_str(),
                item.amount.as_str()
            ),
            (number, date, amount),
            "{payee}"
        );
    }

    // So does the refusal to set more against one than it has, from either side.
    let (_, owed) = invoice_for(&mut app, BAKERY, "2027-01-14", "60");
    let before = app.content_digest().unwrap();
    let more = |app: &mut App, command: Command| dispatch(app, command).unwrap_err().report();
    let refund = |item: &str| {
        let shares = [(item, "50")];
        Command::RecordPayment(Box::new(payment(BAKERY, back, "2027-01-14", "50", &shares)))
    };
    for (command, kind, number, date, words) in [
        (
            refund(&unnumbered),
            "payment",
            "",
            "2027-01-12",
            "the payment of 2027-01-12 than the 40.00",
        ),
        (
            refund(&cheque),
            "payment",
            "1042",
            "2027-01-13",
            "payment 1042 than the 25.00",
        ),
        (
            allocate(&unnumbered, &[(&owed, "50")]),
            "payment",
            "",
            "2027-01-12",
            "the payment of 2027-01-12 than the 40.00",
        ),
        (
            allocate(&unnumbered, &[(&owed, "70")]),
            "invoice",
            "INV-2027-0001",
            "2027-01-14",
            "INV-2027-0001 than the 60.00",
        ),
    ] {
        let report = more(&mut app, command);
        assert_eq!(report.code, "payment.exceeds");
        assert_eq!(
            report.message,
            format!("more would be set against {words} still open on it")
        );
        let told = |name: &str| report.details[name].as_str();
        assert_eq!(
            (told("kind"), told("number"), told("date")),
            (kind, number, date)
        );
    }
    assert_eq!(app.content_digest().unwrap(), before);
}

#[test]
fn an_item_goes_by_its_number_and_by_what_it_is_where_no_document_holds_it() {
    let named = |kind: OpenItemKind, number: &str| kind.named(number, "2027-01-12");
    for (kind, unnumbered) in [
        (OpenItemKind::Invoice, "the invoice of 2027-01-12"),
        (OpenItemKind::CreditNote, "the credit note of 2027-01-12"),
        (OpenItemKind::Bill, "the bill of 2027-01-12"),
        (
            OpenItemKind::SupplierCredit,
            "the supplier's credit of 2027-01-12",
        ),
        (OpenItemKind::Voucher, "the expense voucher of 2027-01-12"),
    ] {
        assert_eq!(named(kind, "A-17"), "A-17");
        assert_eq!(named(kind, ""), unnumbered);
    }
    for (kind, numbered, unnumbered) in [
        (
            OpenItemKind::Payment,
            "payment A-17",
            "the payment of 2027-01-12",
        ),
        (
            OpenItemKind::Refund,
            "refund A-17",
            "the refund of 2027-01-12",
        ),
        (OpenItemKind::Other, "entry A-17", "the entry of 2027-01-12"),
    ] {
        assert_eq!(named(kind, "A-17"), numbered);
        assert_eq!(named(kind, ""), unnumbered);
    }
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
