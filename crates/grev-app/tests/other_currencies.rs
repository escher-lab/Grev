//! Business in a currency the book has not been owed money in before. What is owed in it is kept
//! in an account of its own, made with the first document or payment that needs one: beside the
//! account in the book's own currency, and named after it. Every name and figure here is made up.

use std::sync::atomic::{AtomicU64, Ordering};

use grev_app::api::{
    AccountRef, BusinessDetailsInput, Command, CommandResult, ContactInput, CreateAccount,
    DocumentFormat, EditPayment, Frequency, InstallTaxPack, InvoiceKind, InvoiceLineInput,
    InvoicePage, InvoiceRef, IssueInvoice, OpenItemsQuery, OverviewQuery, PaymentDraftQuery,
    PaymentDraftView, PaymentKind, RecordPayment, RepeatInvoice, RepeatView, SaveInvoice,
    ScheduleDay, ScheduleEntryKind, SetPrice, WeekendRule,
};
use grev_app::{App, AppError, Environment, Identity, NewBook};
use grev_domain::ErrorCode;
use jiff::Timestamp;
use uuid::Uuid;

const BAKERY: &str = "Harbor Lane Bakery (made up)";
const BINDERY: &str = "Rhine Bindery (made up)";
const INCOME: &str = "Income:Other income";
const OWED: &str = "Assets:Accounts receivable";
const OWED_IN_EUROS: &str = "Assets:Accounts receivable (EUR)";
const OWING_IN_EUROS: &str = "Liabilities:Accounts payable (EUR)";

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

fn contact(name: &str, currency: &str) -> ContactInput {
    ContactInput {
        name: name.into(),
        customer: true,
        supplier: true,
        employee: false,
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
        currency: currency.into(),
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

fn set_up(app: &mut App, receivable: &str, payable: &str) {
    dispatch(
        app,
        Command::SetBusinessDetails(BusinessDetailsInput {
            name: "Harbor Lane Studio (made up)".into(),
            receivable: receivable.into(),
            payable: payable.into(),
            ..BusinessDetailsInput::default()
        }),
    )
    .unwrap();
}

/// A made-up studio in dollars, new enough that nothing in it is in euros but the bindery, a
/// contact who buys and sells in them.
fn studio() -> App {
    let mut app = book();
    set_up(&mut app, OWED, "Liabilities:Accounts payable");
    app
}

/// The studio's book before its business is set up.
fn book() -> App {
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
    for (name, currency) in [(BAKERY, ""), (BINDERY, "EUR")] {
        dispatch(&mut app, Command::CreateContact(contact(name, currency))).unwrap();
    }
    app
}

fn listed(app: &mut App, date: &str, dollars: &str) {
    dispatch(
        app,
        Command::SetPrice(SetPrice {
            commodity: "EUR".into(),
            currency: Some("USD".into()),
            date: date.into(),
            price: dollars.into(),
            replaces: None,
        }),
    )
    .unwrap();
}

/// A draft of one untaxed line, in its contact's currency.
fn draft(app: &mut App, kind: InvoiceKind, contact: &str, account: &str, price: &str) -> String {
    draft_in(app, kind, contact, None, account, price)
}

/// A draft of one untaxed line, in the currency given.
fn draft_in(
    app: &mut App,
    kind: InvoiceKind,
    contact: &str,
    currency: Option<&str>,
    account: &str,
    price: &str,
) -> String {
    let line = InvoiceLineInput {
        description: "Design work".into(),
        quantity: "1".into(),
        price: price.into(),
        account: account.into(),
        ..InvoiceLineInput::default()
    };
    draft_of(app, kind, contact, currency, line)
}

/// A draft of the one line given.
fn draft_of(
    app: &mut App,
    kind: InvoiceKind,
    contact: &str,
    currency: Option<&str>,
    line: InvoiceLineInput,
) -> String {
    let made = dispatch(
        app,
        Command::SaveInvoice(Box::new(SaveInvoice {
            id: None,
            kind,
            contact: contact.into(),
            date: Some("2027-01-15".into()),
            supply_date: None,
            due_date: None,
            currency: currency.map(Into::into),
            prices_include_tax: None,
            terms: None,
            their_number: String::new(),
            order_ref: String::new(),
            buyer_ref: String::new(),
            notes: String::new(),
            memo: String::new(),
            credits: None,
            lines: vec![line],
            job: String::new(),
            costs: Vec::new(),
        })),
    );
    match made.unwrap() {
        CommandResult::InvoiceSaved(made) => made.id,
        other => panic!("expected a draft, got {other:?}"),
    }
}

fn at(id: &str, rate: Option<&str>) -> IssueInvoice {
    IssueInvoice {
        id: id.into(),
        rate: rate.map(Into::into),
    }
}

/// Issues or enters a draft, and gives its transaction.
fn post(app: &mut App, sales: bool, id: &str, rate: Option<&str>) -> String {
    let request = at(id, rate);
    let command = if sales {
        Command::IssueInvoice(request)
    } else {
        Command::PostBill(request)
    };
    match dispatch(app, command).unwrap() {
        CommandResult::InvoiceIssued(issued) | CommandResult::BillPosted(issued) => {
            issued.transaction
        }
        other => panic!("expected a document posted, got {other:?}"),
    }
}

/// A transaction's splits as (account, value, quantity), in order.
fn splits(app: &App, transaction: &str) -> Vec<(String, String, String)> {
    app.transaction_view(transaction)
        .unwrap()
        .splits
        .into_iter()
        .map(|split| (split.account_path, split.value, split.quantity))
        .collect()
}

fn expected(splits: &[(&str, &str, &str)]) -> Vec<(String, String, String)> {
    splits
        .iter()
        .map(|(account, value, quantity)| {
            (
                (*account).to_owned(),
                (*value).to_owned(),
                (*quantity).to_owned(),
            )
        })
        .collect()
}

fn paths(accounts: &[AccountRef]) -> Vec<&str> {
    accounts
        .iter()
        .map(|account| account.path.as_str())
        .collect()
}

/// The accounts that hold what customers owe, and those that hold what suppliers are owed.
fn kept_in(app: &App) -> (Vec<String>, Vec<String>) {
    let view = app.business_view().unwrap();
    let owned = |accounts: &[AccountRef]| -> Vec<String> {
        paths(accounts).into_iter().map(str::to_owned).collect()
    };
    (owned(&view.receivable), owned(&view.payable))
}

/// What is open, as (account, amount), in the order it is dated.
fn open_items(app: &App) -> Vec<(String, String)> {
    let query = OpenItemsQuery {
        contact: None,
        side: None,
        on: None,
        settled: false,
    };
    app.open_items_view(&query)
        .unwrap()
        .items
        .into_iter()
        .map(|item| (item.account.path, item.open))
        .collect()
}

fn page(app: &App, id: &str) -> InvoicePage {
    app.invoice_view(&InvoiceRef { id: id.into() }).unwrap()
}

/// Undoes the last change and does it again: each must give back exactly the book there was.
fn undone_and_redone(app: &mut App, before: &str) {
    let after = app.content_digest().unwrap();
    app.dispatch(Command::Undo).unwrap();
    assert_eq!(app.content_digest().unwrap(), before);
    assert!(app.verify_view().unwrap().healthy);
    app.dispatch(Command::Redo).unwrap();
    assert_eq!(app.content_digest().unwrap(), after);
    assert!(app.verify_view().unwrap().healthy);
}

/// Makes an invoice repeat each month from 15 January 2027, issued at once: its schedule and its
/// template.
fn repeating(app: &mut App, id: &str) -> (String, String) {
    let made = dispatch(
        app,
        Command::RepeatInvoice(RepeatInvoice {
            id: id.into(),
            starts_on: "2027-01-15".into(),
            repeat: RepeatView {
                every: Frequency::Monthly,
                interval: 1,
                month_day: Some(15),
                weekend: WeekendRule::Keep,
                times: None,
                ends_on: None,
            },
            issue: true,
            entry: ScheduleEntryKind::Automatic,
            days_ahead: 0,
            enabled: true,
        }),
    );
    match made.unwrap() {
        CommandResult::InvoiceRepeated(made) => (made.schedule, made.template),
        other => panic!("expected a repeating invoice, got {other:?}"),
    }
}

fn drawer(app: &App, amount: Option<&str>, owed_account: Option<&str>) -> PaymentDraftView {
    app.payment_draft(&PaymentDraftQuery {
        contact: BINDERY.into(),
        kind: PaymentKind::Received,
        date: Some("2027-01-15".into()),
        amount: amount.map(Into::into),
        account: Some("Assets:Checking".into()),
        owed_account: owed_account.map(Into::into),
        transaction: None,
        line: None,
        items: Vec::new(),
        rate: Some("0.9".into()),
        write_off: None,
    })
    .unwrap()
}

/// Dollars received at 0.90 euros each, all of it on account.
fn received(contact: &str, amount: &str) -> RecordPayment {
    RecordPayment {
        contact: contact.into(),
        kind: PaymentKind::Received,
        date: "2027-01-15".into(),
        account: "Assets:Checking".into(),
        amount: amount.into(),
        owed_account: None,
        shares: Vec::new(),
        write_off: String::new(),
        rate: None,
        number: String::new(),
        description: String::new(),
        line: None,
    }
}

#[test]
fn the_first_invoice_in_a_currency_makes_the_account_for_what_is_owed_in_it() {
    let mut app = studio();
    let id = draft(&mut app, InvoiceKind::Invoice, BINDERY, INCOME, "100");
    let before = app.content_digest().unwrap();

    // Issuing says first which account it will make, and what it will post there.
    let preview = app.invoice_preview(&at(&id, Some("1.10"))).unwrap();
    assert_eq!(preview.problem, None);
    let makes = preview.makes.expect("an account to make");
    assert_eq!(
        (makes.path.as_str(), makes.commodity.code.as_str()),
        (OWED_IN_EUROS, "EUR")
    );
    // It has no id until it is made, and is named by its path.
    assert_eq!(makes.id, OWED_IN_EUROS);
    let posting: Vec<(&str, &str, Option<&str>)> = preview
        .posting
        .iter()
        .map(|line| {
            (
                line.account.path.as_str(),
                line.value.as_str(),
                line.quantity.as_deref(),
            )
        })
        .collect();
    assert_eq!(
        posting,
        [
            (OWED_IN_EUROS, "100.00", None),
            (INCOME, "-100.00", Some("-110.00")),
        ]
    );
    assert_eq!(app.content_digest().unwrap(), before);

    // Issued, it is in the book, beside the one in the book's own currency.
    let transaction = post(&mut app, true, &id, Some("1.10"));
    assert_eq!(
        splits(&app, &transaction),
        expected(&[
            (OWED_IN_EUROS, "100.00", "100.00"),
            (INCOME, "-100.00", "-110.00"),
        ])
    );
    assert_eq!(kept_in(&app).0, [OWED, OWED_IN_EUROS]);
    assert_eq!(app.business_view().unwrap().details.receivable, OWED);
    assert_eq!(page(&app, &id).open, "100.00");
    assert_eq!(
        open_items(&app),
        [(OWED_IN_EUROS.to_owned(), "100.00".to_owned())]
    );
    undone_and_redone(&mut app, &before);

    // The next goes to the same account, and makes none.
    let next = draft(&mut app, InvoiceKind::Invoice, BINDERY, INCOME, "40");
    let preview = app.invoice_preview(&at(&next, Some("1.10"))).unwrap();
    assert_eq!(preview.makes, None);
    assert_ne!(preview.posting[0].account.id, OWED_IN_EUROS);
    post(&mut app, true, &next, Some("1.10"));
    assert_eq!(kept_in(&app).0, [OWED, OWED_IN_EUROS]);
    // What is owed in dollars still goes where it did.
    let dollars = draft(&mut app, InvoiceKind::Invoice, BAKERY, INCOME, "75");
    let transaction = post(&mut app, true, &dollars, None);
    assert_eq!(splits(&app, &transaction)[0].0, OWED);
    assert!(app.verify_view().unwrap().healthy);
}

#[test]
fn a_rate_in_the_price_list_is_used_before_any_account_holds_the_currency() {
    let mut app = studio();
    listed(&mut app, "2027-01-02", "1.08");
    let id = draft(&mut app, InvoiceKind::Invoice, BINDERY, INCOME, "100");
    // The Overview adds up what the book holds, all of it in dollars: that must not leave the
    // price list's rates out of what comes next.
    app.overview_view(&OverviewQuery {
        today: Some("2027-01-15".into()),
    })
    .unwrap();
    assert!(page(&app, &id).problems.is_empty());
    let preview = app.invoice_preview(&at(&id, None)).unwrap();
    assert_eq!(preview.problem, None);
    let transaction = post(&mut app, true, &id, None);
    assert_eq!(
        splits(&app, &transaction)[1],
        (INCOME.into(), "-100.00".into(), "-108.00".into())
    );
}

#[test]
fn a_missing_rate_is_asked_for_and_nothing_is_made() {
    let mut app = studio();
    let id = draft(&mut app, InvoiceKind::Invoice, BINDERY, INCOME, "100");
    let before = app.content_digest().unwrap();
    let preview = app.invoice_preview(&at(&id, None)).unwrap();
    assert_eq!(preview.problem.unwrap().code, "invoice.rate");
    assert_eq!(preview.makes, None);
    assert_eq!(
        dispatch(&mut app, Command::IssueInvoice(at(&id, None)))
            .unwrap_err()
            .code(),
        "invoice.rate"
    );
    assert_eq!(app.content_digest().unwrap(), before);
}

#[test]
fn the_first_bill_in_a_currency_makes_the_account_for_what_is_owed_to_suppliers() {
    let mut app = studio();
    let id = draft(
        &mut app,
        InvoiceKind::Bill,
        BINDERY,
        "Expenses:Other expenses",
        "80",
    );
    let before = app.content_digest().unwrap();
    let transaction = post(&mut app, false, &id, Some("1.25"));
    assert_eq!(
        splits(&app, &transaction),
        expected(&[
            (OWING_IN_EUROS, "-80.00", "-80.00"),
            ("Expenses:Other expenses", "80.00", "100.00"),
        ])
    );
    let (receivable, payable) = kept_in(&app);
    assert_eq!(receivable, [OWED]);
    assert_eq!(payable, ["Liabilities:Accounts payable", OWING_IN_EUROS]);
    undone_and_redone(&mut app, &before);
}

#[test]
fn a_draft_says_how_many_costs_wait_in_currencies_it_cannot_charge_on() {
    let mut app = studio();
    // A cost to be charged on to the bakery, which is usually billed in dollars.
    let cost = |app: &mut App, currency: &str, rate: Option<&str>| {
        let line = InvoiceLineInput {
            description: "Proofs by courier".into(),
            quantity: "1".into(),
            price: "45".into(),
            account: "Expenses:Other expenses".into(),
            charge_to: BAKERY.into(),
            ..InvoiceLineInput::default()
        };
        let bill = draft_of(app, InvoiceKind::Bill, BINDERY, Some(currency), line);
        post(app, false, &bill, rate);
        bill
    };
    let waiting = |app: &App, id: &str| {
        let page = page(app, id);
        (page.costs_waiting, page.costs_elsewhere)
    };

    // One in euros can go only on an invoice in euros.
    let bill = cost(&mut app, "EUR", Some("1.10"));
    let invoice = |app: &mut App, contact: &str, currency: &str| {
        draft_in(
            app,
            InvoiceKind::Invoice,
            contact,
            Some(currency),
            INCOME,
            "100",
        )
    };
    let dollars = invoice(&mut app, BAKERY, "USD");
    let euros = invoice(&mut app, BAKERY, "EUR");
    let another = invoice(&mut app, BINDERY, "EUR");
    assert_eq!(waiting(&app, &dollars), (0, 1));
    assert_eq!(waiting(&app, &euros), (1, 0));
    // It waits for nobody else, and a bill charges nothing on.
    assert_eq!(waiting(&app, &another), (0, 0));
    assert_eq!(waiting(&app, &bill), (0, 0));

    // One in dollars is counted apart from it.
    cost(&mut app, "USD", None);
    assert_eq!(waiting(&app, &dollars), (1, 1));
    assert_eq!(waiting(&app, &euros), (1, 1));
    // Once issued, an invoice takes no more costs, and says nothing of them.
    post(&mut app, true, &dollars, None);
    assert_eq!(waiting(&app, &dollars), (0, 0));
}

#[test]
fn money_received_before_anything_is_owed_in_its_currency_waits_in_a_new_account() {
    let mut app = studio();
    let before = app.content_digest().unwrap();

    // The drawer says which account it goes through, and that it will be made.
    let offer = drawer(&app, Some("50"), None);
    assert_eq!(offer.problem, None);
    assert_eq!(offer.makes, offer.owed_account);
    let owed = offer.owed_account.unwrap();
    assert_eq!(owed.path, OWED_IN_EUROS);
    assert_eq!(offer.currency.unwrap().code, "EUR");
    assert_eq!(offer.on_account, "45.00");
    assert_eq!(app.content_digest().unwrap(), before);

    // It sends back the account it was given, though that is still to be made.
    let CommandResult::PaymentRecorded(paid) = dispatch(
        &mut app,
        Command::RecordPayment(Box::new(RecordPayment {
            owed_account: Some(owed.id),
            rate: Some("0.9".into()),
            ..received(BINDERY, "50")
        })),
    )
    .unwrap() else {
        panic!("expected a payment recorded");
    };
    assert_eq!(
        splits(&app, &paid.id),
        expected(&[
            ("Assets:Checking", "45.00", "50.00"),
            (OWED_IN_EUROS, "-45.00", "-45.00"),
        ])
    );
    assert_eq!(kept_in(&app).0, [OWED, OWED_IN_EUROS]);
    undone_and_redone(&mut app, &before);

    // Now that it is there, the drawer names it as it does any other.
    let offer = drawer(&app, Some("50"), None);
    assert_eq!(offer.makes, None);
    assert_ne!(offer.owed_account.unwrap().id, OWED_IN_EUROS);
}

#[test]
fn a_payment_can_go_through_an_account_still_to_be_made_or_settle_what_is_owed_in_another() {
    let mut app = studio();
    // The bindery, who usually pays in euros, owes 75 dollars.
    let id = draft_in(
        &mut app,
        InvoiceKind::Invoice,
        BINDERY,
        Some("USD"),
        INCOME,
        "75",
    );
    post(&mut app, true, &id, None);
    let dollars = page(&app, &id);
    assert_eq!(
        (dollars.currency.code.as_str(), dollars.open.as_str()),
        ("USD", "75.00")
    );

    // It starts with what is owed, in dollars, and offers the euros beside it.
    let offer = drawer(&app, None, None);
    assert_eq!(offer.owed_account.as_ref().unwrap().path, OWED);
    assert_eq!(offer.makes, None);
    let through: Vec<(&str, u32)> = offer
        .owed_accounts
        .iter()
        .map(|one| (one.account.path.as_str(), one.items))
        .collect();
    assert_eq!(through, [(OWED_IN_EUROS, 0), (OWED, 1)]);

    // Asked for, the euros are taken, though their account is still to be made.
    let euros = offer.owed_accounts[0].account.id.clone();
    let offer = drawer(&app, Some("50"), Some(&euros));
    assert_eq!(offer.owed_account.as_ref().unwrap().path, OWED_IN_EUROS);
    assert_eq!(offer.makes, offer.owed_account);
    assert!(offer.items.is_empty());
    // An account that is neither there nor to be made is still refused.
    let refused = dispatch(
        &mut app,
        Command::RecordPayment(Box::new(RecordPayment {
            owed_account: Some("Assets:Accounts receivable (GBP)".into()),
            rate: Some("0.9".into()),
            ..received(BINDERY, "50")
        })),
    );
    assert_eq!(refused.unwrap_err().code(), "account.not_found");
}

#[test]
fn a_payment_changed_to_another_contact_makes_the_account_their_currency_needs() {
    let mut app = studio();
    let CommandResult::PaymentRecorded(paid) = dispatch(
        &mut app,
        Command::RecordPayment(Box::new(received(BAKERY, "50"))),
    )
    .unwrap() else {
        panic!("expected a payment recorded");
    };
    let before = app.content_digest().unwrap();
    dispatch(
        &mut app,
        Command::EditPayment(Box::new(EditPayment {
            transaction: paid.id.clone(),
            payment: RecordPayment {
                owed_account: Some(OWED_IN_EUROS.into()),
                rate: Some("0.9".into()),
                ..received(BINDERY, "50")
            },
        })),
    )
    .unwrap();
    assert_eq!(
        splits(&app, &paid.id),
        expected(&[
            ("Assets:Checking", "45.00", "50.00"),
            (OWED_IN_EUROS, "-45.00", "-45.00"),
        ])
    );
    undone_and_redone(&mut app, &before);
}

#[test]
fn invoices_issued_together_share_the_account_they_make() {
    let mut app = studio();
    listed(&mut app, "2027-01-02", "1.10");
    for price in ["100", "200"] {
        let id = draft(&mut app, InvoiceKind::Invoice, BINDERY, INCOME, price);
        repeating(&mut app, &id);
    }
    let before = app.content_digest().unwrap();
    let entered = dispatch(
        &mut app,
        Command::EnterDueSchedules(ScheduleDay {
            today: Some("2027-01-15".into()),
        }),
    )
    .unwrap();
    let CommandResult::DueSchedulesEntered(entered) = entered else {
        panic!("expected dates entered, got {entered:?}");
    };
    assert_eq!((entered.invoices, entered.drafts), (2, 0));
    assert_eq!(kept_in(&app).0, [OWED, OWED_IN_EUROS]);
    assert_eq!(
        open_items(&app),
        ["100.00", "200.00"].map(|open| (OWED_IN_EUROS.to_owned(), open.to_owned()))
    );
    undone_and_redone(&mut app, &before);
}

#[test]
fn an_account_of_the_same_name_is_left_as_it_is() {
    let mut app = studio();
    dispatch(
        &mut app,
        Command::CreateAccount(CreateAccount {
            name: "accounts receivable (eur)".into(),
            parent: Some("Assets".into()),
            kind: None,
            commodity: None,
            code: None,
            placeholder: false,
            ..Default::default()
        }),
    )
    .unwrap();
    let id = draft(&mut app, InvoiceKind::Invoice, BINDERY, INCOME, "100");
    let transaction = post(&mut app, true, &id, Some("1.10"));
    assert_eq!(
        splits(&app, &transaction)[0].0,
        "Assets:Accounts receivable (EUR) 2"
    );
    assert!(app.verify_view().unwrap().healthy);
}

#[test]
fn with_no_account_for_what_is_owed_the_business_is_to_name_one_first() {
    let mut app = book();
    set_up(&mut app, "", "");
    for (contact, rate) in [(BAKERY, None), (BINDERY, Some("1.10"))] {
        let id = draft(&mut app, InvoiceKind::Invoice, contact, INCOME, "100");
        let problem = app
            .invoice_preview(&at(&id, rate))
            .unwrap()
            .problem
            .expect("nowhere for it to post to");
        // Whatever the invoice is in, the one missing is the book's own.
        assert_eq!(problem.code, "invoice.account");
        assert_eq!(problem.details["currency"], "USD");
        assert_eq!(problem.details["role"], "receivable");
    }
    // Named, it takes what is owed in dollars, and the one in euros is made after it.
    set_up(&mut app, "Assets:Debtors", "");
    let id = draft(&mut app, InvoiceKind::Invoice, BINDERY, INCOME, "100");
    post(&mut app, true, &id, Some("1.10"));
    assert_eq!(kept_in(&app).0, ["Assets:Debtors", "Assets:Debtors (EUR)"]);
}

fn today() -> ScheduleDay {
    ScheduleDay {
        today: Some("2027-01-15".into()),
    }
}

/// A draft as its page saves it again: the same in everything but its currency.
fn again_in(view: &InvoicePage, currency: Option<&str>) -> SaveInvoice {
    SaveInvoice {
        id: Some(view.id.clone()),
        kind: view.kind,
        contact: view.contact.id.clone(),
        date: Some(view.date.clone()),
        supply_date: view.supply_date.clone(),
        due_date: view.due_typed.clone(),
        currency: currency.map(Into::into),
        prices_include_tax: Some(view.prices_include_tax),
        terms: view.terms.clone(),
        their_number: view.their_number.clone(),
        order_ref: view.order_ref.clone(),
        buyer_ref: view.buyer_ref.clone(),
        notes: view.notes.clone(),
        memo: view.memo.clone(),
        credits: None,
        lines: view
            .lines
            .iter()
            .map(|line| InvoiceLineInput {
                id: Some(line.id.clone()),
                description: line.description.clone(),
                quantity: line.quantity.clone(),
                price: line.price.clone(),
                account: INCOME.into(),
                ..InvoiceLineInput::default()
            })
            .collect(),
        job: String::new(),
        costs: Vec::new(),
    }
}

#[test]
fn a_draft_can_be_put_into_a_currency_the_book_has_never_held() {
    let mut app = studio();
    let id = draft(&mut app, InvoiceKind::Invoice, BAKERY, INCOME, "99.50");
    assert_eq!(page(&app, &id).makes, None);
    let before = app.content_digest().unwrap();

    // What was typed stays as it was typed; its amount is in whole yen, as they are.
    let request = again_in(&page(&app, &id), Some("jpy"));
    dispatch(&mut app, Command::SaveInvoice(Box::new(request))).unwrap();
    let view = page(&app, &id);
    assert_eq!(
        (view.currency.code.as_str(), view.currency.scale),
        ("JPY", 0)
    );
    assert_eq!(view.lines[0].price, "99.5");
    assert_eq!(view.total, "100");
    // It says which account issuing it would make.
    let makes = view.makes.expect("an account to make");
    assert_eq!(makes.path, "Assets:Accounts receivable (JPY)");
    // One change, that takes the currency back with it.
    undone_and_redone(&mut app, &before);

    // Saved again without a word of it, it stays in yen.
    let request = again_in(&page(&app, &id), None);
    dispatch(&mut app, Command::SaveInvoice(Box::new(request))).unwrap();
    assert_eq!(page(&app, &id).currency.code, "JPY");
    // And it goes back to dollars, where there is an account already.
    let request = again_in(&page(&app, &id), Some("USD"));
    dispatch(&mut app, Command::SaveInvoice(Box::new(request))).unwrap();
    let view = page(&app, &id);
    assert_eq!(
        (view.currency.code.as_str(), view.total.as_str()),
        ("USD", "99.50")
    );
    assert_eq!(view.makes, None);

    // What is no currency is refused.
    let request = again_in(&view, Some("ZZZ"));
    let refused = dispatch(&mut app, Command::SaveInvoice(Box::new(request))).unwrap_err();
    assert_eq!(refused.code(), "commodity.not_found");
}

#[test]
fn a_repeating_invoice_put_into_another_currency_takes_its_schedule_with_it() {
    let mut app = studio();
    listed(&mut app, "2027-01-02", "1.10");
    let id = draft(&mut app, InvoiceKind::Invoice, BAKERY, INCOME, "100");
    let (schedule, template) = repeating(&mut app, &id);
    let shown = |app: &App| {
        let found = app
            .schedules_view(&today())
            .unwrap()
            .schedules
            .into_iter()
            .find(|one| one.id == schedule)
            .unwrap();
        let invoice = found.invoice.unwrap();
        (
            found.currency.code,
            found.amount,
            invoice.makes.map(|account| account.path),
        )
    };
    assert_eq!(shown(&app), ("USD".into(), "100.00".into(), None));
    assert_eq!(page(&app, &template).makes, None);
    let before = app.content_digest().unwrap();

    let request = again_in(&page(&app, &template), Some("EUR"));
    dispatch(&mut app, Command::SaveInvoice(Box::new(request))).unwrap();
    // Both say that the first invoice will make an account, and which.
    assert_eq!(
        shown(&app),
        ("EUR".into(), "100.00".into(), Some(OWED_IN_EUROS.into()))
    );
    let view = page(&app, &template);
    assert_eq!(view.currency.code, "EUR");
    assert_eq!(view.makes.unwrap().path, OWED_IN_EUROS);
    undone_and_redone(&mut app, &before);

    // It does, when its day comes, and from then on neither says so.
    dispatch(&mut app, Command::EnterDueSchedules(today())).unwrap();
    assert_eq!(kept_in(&app).0, [OWED, OWED_IN_EUROS]);
    assert_eq!(shown(&app), ("EUR".into(), "100.00".into(), None));
    assert_eq!(page(&app, &template).makes, None);
    assert!(app.verify_view().unwrap().healthy);
}

#[test]
fn an_american_sales_tax_is_given_in_the_document_s_currency_alone() {
    let mut app = studio();
    dispatch(
        &mut app,
        Command::InstallTaxPack(InstallTaxPack {
            pack: "us".into(),
            choices: vec!["WA".into()],
            sales_account: "Liabilities:Sales tax payable".into(),
            purchases_account: String::new(),
            account_per_rate: false,
        }),
    )
    .unwrap();
    let line = InvoiceLineInput {
        description: "Prints".into(),
        quantity: "1".into(),
        price: "100".into(),
        account: INCOME.into(),
        tax_code: "WA".into(),
        ..InvoiceLineInput::default()
    };
    let id = draft_of(&mut app, InvoiceKind::Invoice, BINDERY, None, line);
    let transaction = post(&mut app, true, &id, Some("1.10"));
    // Posted in dollars, as before, and said nowhere but in the book.
    let tax = splits(&app, &transaction)
        .into_iter()
        .find(|(account, _, _)| account == "Liabilities:Sales tax payable")
        .unwrap();
    assert_eq!((tax.1.as_str(), tax.2.as_str()), ("-6.50", "-7.15"));
    assert_eq!(page(&app, &id).country_vat, None);
}
