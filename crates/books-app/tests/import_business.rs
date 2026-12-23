//! A GnuCash book with a business in it, brought across and then lived in: its documents, what
//! is open, the numbers that follow, and what can be done with documents GnuCash made.
//!
//! The book is invented: `books-import/tests/fixtures/business.gnucash`, whose figures are
//! GnuCash's own, as `tools/gnucash-crosscheck/make_business_fixture.py` works them out.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use books_app::api::{
    BusinessReportBody, BusinessReportKind, BusinessReportQuery, BusinessView, Command,
    CommandResult, ContactRef, ContactsQuery, CostsQuery, ImportReport, InvoiceFileQuery,
    InvoiceFormat, InvoiceKind, InvoicePage, InvoicePrint, InvoiceRef, InvoiceSide, InvoiceState,
    InvoiceTiles, InvoicesQuery, JobsQuery, OpenItemsQuery, OverviewQuery, PaymentsQuery,
    SeriesKind, TaxCodesQuery, TemplateKind,
};
use books_app::{App, AppError, Environment, Identity, Picture, PrintFailure, PrintReports};
use books_domain::ErrorCode;
use jiff::Timestamp;
use jiff::tz::TimeZone;
use serde_json::{Value, json};
use uuid::Uuid;

const BAKERY: &str = "Harbor Lane Bakery";
/// A customer who pays in euros, where the book is kept in dollars.
const ABROAD: &str = "Ostwind Möbel GmbH";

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

fn fixture() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../books-import/tests/fixtures/business.gnucash")
}

fn import(file: &Path) -> (tempfile::TempDir, App, ImportReport) {
    let dir = tempfile::tempdir().unwrap();
    let identity = Identity {
        device_id: "device-a".into(),
        actor: "tester".into(),
    };
    let (app, report) = App::import_gnucash_with(
        &dir.path().join("studio"),
        file,
        identity,
        Box::<TestEnvironment>::default(),
    )
    .unwrap();
    (dir, app, report)
}

fn imported() -> (tempfile::TempDir, App, ImportReport) {
    import(&fixture())
}

/// Sends a command as the interface would write it.
fn send(app: &mut App, command: Value) -> Result<CommandResult, AppError> {
    let command: Command = serde_json::from_value(command).unwrap();
    Ok(app.dispatch(command)?.result)
}

fn refused(result: Result<CommandResult, AppError>) -> String {
    match result {
        Ok(result) => panic!("expected a refusal, got {result:?}"),
        Err(error) => error.code().to_owned(),
    }
}

fn saved(result: Result<CommandResult, AppError>) -> String {
    match result.unwrap() {
        CommandResult::InvoiceSaved(saved) => saved.id,
        other => panic!("expected a draft, got {other:?}"),
    }
}

fn recorded(result: Result<CommandResult, AppError>) -> String {
    match result.unwrap() {
        CommandResult::PaymentRecorded(made) => made.id,
        other => panic!("expected a payment, got {other:?}"),
    }
}

fn page(app: &App, reference: &str) -> InvoicePage {
    app.invoice_view(&InvoiceRef {
        id: reference.into(),
    })
    .unwrap()
}

/// Writes a draft of one line, at a price in a currency. A quote is good until the day given.
fn draft(
    app: &mut App,
    kind: &str,
    contact: &str,
    (price, currency): (&str, &str),
    until: Option<&str>,
) -> String {
    let id = saved(send(
        app,
        json!({
            "type": "saveInvoice", "kind": kind, "contact": contact, "currency": currency,
            "date": "2026-12-01", "dueDate": until,
            "lines": [{"description": "Stand design", "price": price,
                       "account": "Income:Design"}],
        }),
    ));
    let made = page(app, &id);
    assert_eq!(
        (made.total.as_str(), made.currency.code.as_str()),
        (price, currency)
    );
    id
}

/// The tiles over one side's documents, or over one kind of them alone.
fn tiles(app: &App, side: InvoiceSide, kind: Option<InvoiceKind>) -> InvoiceTiles {
    app.invoices_view(&InvoicesQuery {
        side,
        kind,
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
}

/// What is open: who with, what it is, and how much.
fn open_items(app: &App) -> Vec<(String, String, String)> {
    let everyone = OpenItemsQuery {
        contact: None,
        side: None,
        on: None,
        settled: false,
    };
    app.open_items_view(&everyone)
        .unwrap()
        .items
        .into_iter()
        .map(|item| (item.contact_name, item.number, item.open))
        .collect()
}

fn healthy(app: &App) {
    let verify = app.verify_view().unwrap();
    assert!(verify.healthy, "{:?}", verify.problems);
}

fn note<'a>(report: &'a ImportReport, code: &str) -> (u32, &'a str) {
    report
        .notes
        .iter()
        .find(|note| note.code == code)
        .map_or((0, ""), |note| (note.count, note.detail.as_str()))
}

fn strings<const N: usize>(rows: [(&str, &str, &str); N]) -> Vec<(String, String, String)> {
    rows.map(|(a, b, c)| (a.to_owned(), b.to_owned(), c.to_owned()))
        .to_vec()
}

#[test]
fn a_gnucash_business_comes_across_and_leaves_open_what_gnucash_did() {
    let (_dir, app, report) = imported();
    assert_eq!((report.contacts, report.invoices, report.lots), (6, 10, 0));
    let codes: Vec<&str> = report.notes.iter().map(|note| note.code.as_str()).collect();
    assert_eq!(
        codes,
        [
            "import.business_details",
            "import.business_repairs",
            "import.contacts",
            "import.invoice_tax",
            "import.orders",
            "import.tax_fixed_amounts",
            "import.tax_tables_changed",
        ]
    );
    healthy(&app);

    let business: BusinessView = app.business_view().unwrap();
    assert!(business.set_up);
    assert_eq!(business.details.name, "Marlow & Finch Design");
    assert_eq!(
        business.details.address.lines,
        "22 Kestrel Row\nPort Ellis, WA 98001"
    );
    assert_eq!(business.details.language, "en");
    assert_eq!(
        (business.customers, business.suppliers, business.employees),
        (4, 1, 1)
    );

    assert_eq!(
        open_items(&app),
        strings([
            (BAKERY, "000001", "174.14"),
            (BAKERY, "", "-12.68"),
            ("Ostwind Möbel GmbH", "INV-00012", "500.00"),
            ("Quarry Hill Books", "", "-261.38"),
        ])
    );

    // Every document, newest first, with what GnuCash posted and what is left of it.
    let listed = |side| -> Vec<(String, String, String)> {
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
        .invoices
        .into_iter()
        .map(|one| {
            let state = if one.state == InvoiceState::Draft {
                "draft".to_owned()
            } else {
                one.open
            };
            (one.number, one.total, state)
        })
        .collect()
    };
    assert_eq!(
        listed(InvoiceSide::Sales),
        strings([
            ("", "105.00", "draft"),
            ("INV-00012", "500.00", "500.00"),
            ("000005", "137.32", "0.00"),
            ("000004", "938.62", "0.00"),
            ("000003", "54.38", "0.00"),
            ("000002", "437.13", "0.00"),
            ("000001", "1074.14", "174.14"),
        ])
    );
    assert_eq!(
        listed(InvoiceSide::Purchases),
        strings([
            ("000001", "326.40", "0.00"),
            ("000002", "41.25", "0.00"),
            ("000001", "566.90", "0.00"),
        ])
    );

    // It is one entry in the history, as any import is.
    assert_eq!(app.history_view(10).unwrap().entries.len(), 1);
}

#[test]
fn the_sales_tab_and_the_overview_count_the_same_invoices_overdue() {
    let (_dir, app, _) = imported();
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
    let late: Vec<(&str, &str, &str)> = sales
        .invoices
        .iter()
        .filter(|invoice| invoice.overdue)
        .map(|invoice| {
            (
                invoice.number.as_str(),
                invoice.currency.code.as_str(),
                invoice.open.as_str(),
            )
        })
        .collect();
    assert_eq!(
        late,
        [("INV-00012", "EUR", "500.00"), ("000001", "USD", "174.14")]
    );

    // The amount holds only the book's currency, so the one in euros is counted apart.
    let tiles = &sales.tiles;
    assert_eq!(
        (
            tiles.overdue.as_str(),
            tiles.overdue_count,
            tiles.overdue_other_currencies
        ),
        ("174.14", 1, 1)
    );
    let overview = app.overview_view(&OverviewQuery { today: None }).unwrap();
    assert_eq!(
        overview.attention.overdue_invoices,
        tiles.overdue_count + tiles.overdue_other_currencies
    );
}

#[test]
fn drafts_and_expired_quotes_are_counted_in_every_currency() {
    let (_dir, mut app, _) = imported();
    // The book's one draft is in dollars. These are in euros, and one of the quotes is sent and
    // past the last day it was good for.
    let euros = ("500.00", "EUR");
    draft(&mut app, "invoice", ABROAD, euros, None);
    draft(&mut app, "quote", ABROAD, euros, Some("2027-02-15"));
    draft(&mut app, "bill", "Paper & Ink Supply", euros, None);
    let lapsed = draft(&mut app, "quote", ABROAD, euros, Some("2026-12-31"));
    send(&mut app, json!({"type": "issueQuote", "id": lapsed})).unwrap();

    let sales = tiles(&app, InvoiceSide::Sales, None);
    let purchases = tiles(&app, InvoiceSide::Purchases, None);
    assert_eq!((sales.drafts, purchases.drafts), (3, 1));
    // The Overview says the same of each, so that a link to either leads to as many.
    let overview = app.overview_view(&OverviewQuery { today: None }).unwrap();
    assert_eq!(
        (
            overview.attention.sales_drafts,
            overview.attention.purchase_drafts
        ),
        (3, 1)
    );
    let quotes = tiles(&app, InvoiceSide::Sales, Some(InvoiceKind::Quote));
    assert_eq!((quotes.drafts, quotes.expired_count), (1, 1));
    // An expired quote waits for nothing.
    assert_eq!(
        (quotes.waiting_count, quotes.waiting_other_currencies),
        (0, 0)
    );
    // The amounts are still in the book's currency alone.
    assert_eq!(sales.open, "174.14");
}

#[test]
fn quotes_in_other_currencies_are_counted_beside_the_amounts_that_leave_them_out() {
    let (_dir, mut app, _) = imported();
    // What waits for an answer, and what is accepted and not yet invoiced: each an amount, the
    // quotes in it, and the quotes it leaves out.
    let stand = |app: &App| {
        let quotes = tiles(app, InvoiceSide::Sales, Some(InvoiceKind::Quote));
        [
            (
                quotes.waiting,
                quotes.waiting_count,
                quotes.waiting_other_currencies,
            ),
            (
                quotes.to_invoice,
                quotes.to_invoice_count,
                quotes.to_invoice_other_currencies,
            ),
        ]
    };
    let nothing = || ("0.00".to_owned(), 0, 0);
    let one_abroad = || ("0.00".to_owned(), 0, 1);
    let one_of_each = || ("320.00".to_owned(), 1, 1);
    assert_eq!(stand(&app), [nothing(), nothing()]);

    // A draft is not out yet. Once sent, the only quote out is in euros.
    let until = Some("2027-02-15");
    let abroad = draft(&mut app, "quote", ABROAD, ("500.00", "EUR"), until);
    assert_eq!(stand(&app), [nothing(), nothing()]);
    send(&mut app, json!({"type": "issueQuote", "id": abroad})).unwrap();
    assert_eq!(stand(&app), [one_abroad(), nothing()]);

    // One in dollars beside it is all the amount holds.
    let home = draft(&mut app, "quote", BAKERY, ("320.00", "USD"), until);
    send(&mut app, json!({"type": "issueQuote", "id": home})).unwrap();
    assert_eq!(stand(&app), [one_of_each(), nothing()]);

    // Accepted, each waits to be invoiced, until it is.
    send(&mut app, json!({"type": "acceptQuote", "id": home})).unwrap();
    assert_eq!(stand(&app), [one_abroad(), ("320.00".to_owned(), 1, 0)]);
    send(&mut app, json!({"type": "acceptQuote", "id": abroad})).unwrap();
    assert_eq!(stand(&app), [nothing(), one_of_each()]);
    send(&mut app, json!({"type": "quoteToInvoice", "id": home})).unwrap();
    assert_eq!(stand(&app), [nothing(), one_abroad()]);
    send(&mut app, json!({"type": "quoteToInvoice", "id": abroad})).unwrap();
    assert_eq!(stand(&app), [nothing(), nothing()]);

    // One declined waits for nothing, whatever its currency.
    let declined = draft(&mut app, "quote", ABROAD, ("500.00", "EUR"), until);
    send(&mut app, json!({"type": "issueQuote", "id": declined})).unwrap();
    assert_eq!(stand(&app), [one_abroad(), nothing()]);
    send(&mut app, json!({"type": "declineQuote", "id": declined})).unwrap();
    assert_eq!(stand(&app), [nothing(), nothing()]);
}

#[test]
fn payments_in_other_currencies_are_counted_beside_the_amount_that_leaves_them_out() {
    let (_dir, mut app, _) = imported();
    // What waits to be set against anything, on how many payments, and how many it leaves out.
    let waiting = |app: &App| {
        let every = PaymentsQuery {
            side: None,
            contact: None,
            search: String::new(),
            unallocated: false,
            offset: 0,
            limit: None,
        };
        let tiles = app.payments_view(&every).unwrap().tiles;
        (
            tiles.unallocated,
            tiles.unallocated_count,
            tiles.unallocated_other_currencies,
        )
    };
    let overview = |app: &App| {
        app.overview_view(&OverviewQuery { today: None })
            .unwrap()
            .attention
            .unallocated_payments
    };
    let in_dollars = |others: u32| ("274.06".to_owned(), 2, others);
    assert_eq!((waiting(&app), overview(&app)), (in_dollars(0), 2));

    // 110 dollars, which are 100 euros to the customer abroad, for nothing yet.
    let paid = recorded(send(
        &mut app,
        json!({
            "type": "recordPayment", "contact": ABROAD, "kind": "received",
            "date": "2027-01-12", "account": "Assets:Checking", "amount": "110",
            "rate": "0.9091",
        }),
    ));
    // The Overview counts payments in any currency.
    assert_eq!((waiting(&app), overview(&app)), (in_dollars(1), 3));

    // Set against what they owe, it waits no more.
    let invoice = page(&app, "INV-00012");
    send(
        &mut app,
        json!({
            "type": "allocate", "from": paid,
            "to": [{"item": invoice.transaction, "amount": "100"}],
        }),
    )
    .unwrap();
    assert_eq!((waiting(&app), overview(&app)), (in_dollars(0), 2));
}

#[test]
fn a_contact_s_page_counts_what_is_late_or_waiting_in_other_currencies_beside_its_own() {
    let (_dir, mut app, _) = imported();
    // What is past due and on how many items, and their credit, each with how many it leaves out.
    let figures = |app: &App, contact: &str| {
        let tiles = app
            .contact_page_view(&ContactRef { id: contact.into() })
            .unwrap()
            .tiles;
        (
            (
                tiles.overdue,
                tiles.overdue_count,
                tiles.overdue_other_currencies,
            ),
            (tiles.credit, tiles.credit_other_currencies),
        )
    };
    // This customer pays in euros, so the page's figures are in euros.
    let stand =
        |late: u32, waiting: u32| (("500.00".to_owned(), 1, late), ("0.00".to_owned(), waiting));
    assert_eq!(figures(&app, ABROAD), stand(0, 0));

    // An invoice in dollars, past due as well.
    let dollars = draft(
        &mut app,
        "invoice",
        ABROAD,
        ("310.00", "USD"),
        Some("2026-12-31"),
    );
    send(&mut app, json!({"type": "issueInvoice", "id": dollars})).unwrap();
    assert_eq!(figures(&app, ABROAD), stand(1, 0));

    // And dollars on account, with nothing to settle yet.
    send(
        &mut app,
        json!({
            "type": "recordPayment", "contact": ABROAD, "kind": "received",
            "date": "2027-01-12", "account": "Assets:Checking", "amount": "50",
            "owedAccount": "Assets:Accounts Receivable",
        }),
    )
    .unwrap();
    assert_eq!(figures(&app, ABROAD), stand(1, 1));

    // One whose items are all in the page's currency has nothing left out.
    assert_eq!(
        figures(&app, BAKERY),
        (("174.14".to_owned(), 1, 0), ("12.68".to_owned(), 0))
    );
}

#[test]
fn every_amount_says_how_many_in_other_currencies_it_leaves_out() {
    let (_dir, mut app, _) = imported();
    // What is owed, and what was issued this month (January 2027), each with how many more
    // documents in other currencies the amount leaves out. The invoice in euros is open.
    let sales = |app: &App| {
        let tiles = tiles(app, InvoiceSide::Sales, None);
        [
            (tiles.open, tiles.open_other_currencies),
            (tiles.this_month, tiles.this_month_other_currencies),
        ]
    };
    let overview = |app: &App| {
        let business = app
            .overview_view(&OverviewQuery { today: None })
            .unwrap()
            .business
            .unwrap();
        (business.owed_to_you, business.owed_to_you_other_currencies)
    };
    let figures =
        |pairs: [(&str, u32); 2]| pairs.map(|(amount, others)| (amount.to_owned(), others));
    assert_eq!(sales(&app), figures([("174.14", 1), ("0.00", 0)]));
    assert_eq!(overview(&app), ("174.14".to_owned(), 1));

    // One issued this month in euros adds to neither amount, only to what each leaves out.
    let line = json!([{"description": "Stand design", "price": "200.00",
                       "account": "Income:Design"}]);
    let euros = saved(send(
        &mut app,
        json!({
            "type": "saveInvoice", "kind": "invoice", "contact": ABROAD, "currency": "EUR",
            "date": "2027-01-10", "lines": line,
        }),
    ));
    send(&mut app, json!({"type": "issueInvoice", "id": euros})).unwrap();
    assert_eq!(sales(&app), figures([("174.14", 2), ("0.00", 1)]));
    assert_eq!(overview(&app), ("174.14".to_owned(), 2));

    // Money from them this month, in dollars, settles what they owe in euros: a payment in
    // euros, which the amount received leaves out.
    let received = |app: &App| {
        let every = PaymentsQuery {
            side: None,
            contact: None,
            search: String::new(),
            unallocated: false,
            offset: 0,
            limit: None,
        };
        let tiles = app.payments_view(&every).unwrap().tiles;
        (tiles.received_this_month, tiles.received_other_currencies)
    };
    let (before, others) = received(&app);
    assert_eq!(others, 0);
    send(
        &mut app,
        json!({
            "type": "recordPayment", "contact": ABROAD, "kind": "received",
            "date": "2027-01-12", "account": "Assets:Checking", "amount": "110",
            "rate": "0.9091",
        }),
    )
    .unwrap();
    assert_eq!(received(&app), (before, 1));

    // Their own page is in euros. It counts what they owe and bought in euros, and leaves out
    // an invoice in dollars, issued this year.
    let dollars = saved(send(
        &mut app,
        json!({
            "type": "saveInvoice", "kind": "invoice", "contact": ABROAD, "currency": "USD",
            "date": "2027-01-11", "lines": [{"description": "Stand design", "price": "310.00",
                                             "account": "Income:Design"}],
        }),
    ));
    send(&mut app, json!({"type": "issueInvoice", "id": dollars})).unwrap();
    let theirs = app
        .contact_page_view(&ContactRef { id: ABROAD.into() })
        .unwrap()
        .tiles;
    assert_eq!(
        [
            (theirs.owes_you, theirs.owes_you_other_currencies),
            (theirs.sales_this_year, theirs.sales_other_currencies),
        ],
        figures([("600.00", 1), ("200.00", 1)])
    );
    // In dollars, it is in the Sales tab's amounts, and in the Overview's.
    assert_eq!(sales(&app), figures([("484.14", 2), ("310.00", 1)]));
    assert_eq!(overview(&app), ("484.14".to_owned(), 2));

    // A contact whose documents are all in the page's currency has nothing left out.
    let bakery = app
        .contact_page_view(&ContactRef { id: BAKERY.into() })
        .unwrap()
        .tiles;
    assert_eq!(
        (
            bakery.owes_you_other_currencies,
            bakery.sales_other_currencies
        ),
        (0, 0)
    );
}

/// What the drawer offers for money from the customer abroad, into the dollar account.
#[derive(Debug, PartialEq)]
struct Offer {
    /// The currency of what it would settle, and the money that takes.
    currency: String,
    amount: String,
    /// Each item by its number, with the share proposed for it.
    items: Vec<(String, String)>,
    /// How many items are open in each currency it could settle.
    open: Vec<(String, u32)>,
}

impl Offer {
    fn new(
        (currency, amount): (&str, &str),
        items: &[(&str, &str)],
        (euros, dollars): (u32, Option<u32>),
    ) -> Offer {
        let mut open = vec![("EUR".to_owned(), euros)];
        open.extend(dollars.map(|count| ("USD".to_owned(), count)));
        Offer {
            currency: currency.into(),
            amount: amount.into(),
            items: items
                .iter()
                .map(|(number, share)| ((*number).to_owned(), (*share).to_owned()))
                .collect(),
            open,
        }
    }
}

fn offer(app: &App, more: Value) -> Offer {
    let mut query = json!({
        "contact": ABROAD, "kind": "received", "date": "2027-01-12",
        "account": "Assets:Checking",
    });
    let Value::Object(more) = more else {
        panic!("expected an object, got {more}");
    };
    query.as_object_mut().unwrap().extend(more);
    let view = app
        .payment_draft(&serde_json::from_value(query).unwrap())
        .unwrap();
    assert!(view.problem.is_none(), "{:?}", view.problem);
    Offer {
        currency: view.currency.unwrap().code,
        amount: view.amount,
        items: view
            .items
            .into_iter()
            .map(|item| (item.item.number, item.share))
            .collect(),
        open: view
            .owed_accounts
            .into_iter()
            .map(|owed| (owed.account.commodity.code, owed.items))
            .collect(),
    }
}

/// The book with an invoice in dollars, for 310.00, to the customer who pays in euros, where a
/// euro is worth 1.10 dollars.
fn owed_in_two_currencies() -> (tempfile::TempDir, App, InvoicePage) {
    let (dir, mut app, _) = imported();
    send(
        &mut app,
        json!({
            "type": "setPrice", "commodity": "EUR", "currency": "USD", "date": "2027-01-01",
            "price": "1.10",
        }),
    )
    .unwrap();
    let id = draft(&mut app, "invoice", ABROAD, ("310.00", "USD"), None);
    send(&mut app, json!({"type": "issueInvoice", "id": id})).unwrap();
    let invoice = page(&app, &id);
    (dir, app, invoice)
}

const DOLLARS: &str = "Assets:Accounts Receivable";

#[test]
fn a_payment_is_offered_what_is_open_in_each_currency() {
    let (_dir, mut app, dollars) = owed_in_two_currencies();
    let number = dollars.number.as_str();
    let euros = page(&app, "INV-00012");

    // It starts with the customer's own currency, and says what is open in the other.
    let in_euros = Offer::new(("EUR", "550.00"), &[("INV-00012", "500.00")], (1, Some(1)));
    let in_dollars = Offer::new(("USD", "310.00"), &[(number, "310.00")], (1, Some(1)));
    assert_eq!(offer(&app, json!({})), in_euros);
    assert_eq!(offer(&app, json!({"owedAccount": DOLLARS})), in_dollars);
    // An item asked for brings its own currency with it, unless another is chosen.
    assert_eq!(
        offer(&app, json!({"items": [dollars.transaction]})),
        in_dollars
    );
    assert_eq!(
        offer(
            &app,
            json!({"items": [euros.transaction], "owedAccount": DOLLARS})
        ),
        in_dollars
    );
    // An item of somebody else's says nothing of this customer's.
    let another = page(&app, "invoice 000001");
    assert_ne!(another.contact.name, ABROAD);
    assert_eq!(
        offer(&app, json!({"items": [another.transaction]})),
        in_euros
    );
    // The money goes as far as it can.
    assert_eq!(
        offer(&app, json!({"amount": "100", "owedAccount": DOLLARS})),
        Offer::new(("USD", "100.00"), &[(number, "100.00")], (1, Some(1)))
    );

    // With nothing left open in euros, it starts with what is open in dollars.
    recorded(send(
        &mut app,
        json!({
            "type": "recordPayment", "contact": ABROAD, "kind": "received",
            "date": "2027-01-12", "account": "Assets:Checking", "amount": "550",
            "shares": [{"item": euros.transaction, "amount": "500"}],
        }),
    ));
    assert_eq!(
        offer(&app, json!({})),
        Offer::new(("USD", "310.00"), &[(number, "310.00")], (0, Some(1)))
    );

    // And with nothing open at all, with the customer's own again.
    recorded(send(
        &mut app,
        json!({
            "type": "recordPayment", "contact": ABROAD, "kind": "received",
            "date": "2027-01-12", "account": "Assets:Checking", "amount": "310",
            "shares": [{"item": dollars.transaction, "amount": "310"}],
        }),
    ));
    assert_eq!(
        offer(&app, json!({})),
        Offer::new(("EUR", "0.00"), &[], (0, None))
    );
}

#[test]
fn a_payment_changed_can_settle_what_is_open_in_another_currency() {
    let (_dir, mut app, dollars) = owed_in_two_currencies();
    let number = dollars.number.as_str();
    let euros = page(&app, "INV-00012");
    let paid = recorded(send(
        &mut app,
        json!({
            "type": "recordPayment", "contact": ABROAD, "kind": "received",
            "date": "2027-01-12", "account": "Assets:Checking", "amount": "550",
            "shares": [{"item": euros.transaction, "amount": "500"}],
        }),
    ));

    // It opens as it was recorded, and its money can go to the invoice in dollars instead.
    assert_eq!(
        offer(&app, json!({"transaction": paid})),
        Offer::new(("EUR", "550.00"), &[("INV-00012", "500.00")], (1, Some(1)))
    );
    assert_eq!(
        offer(&app, json!({"transaction": paid, "owedAccount": DOLLARS})),
        Offer::new(("USD", "550.00"), &[(number, "310.00")], (1, Some(1)))
    );
    send(
        &mut app,
        json!({
            "type": "editPayment", "transaction": paid,
            "payment": {
                "contact": ABROAD, "kind": "received", "date": "2027-01-12",
                "account": "Assets:Checking", "amount": "550", "owedAccount": DOLLARS,
                "shares": [{"item": dollars.transaction, "amount": "310"}],
            },
        }),
    )
    .unwrap();
    assert_eq!(page(&app, "INV-00012").open, "500.00");
    assert_eq!(page(&app, number).open, "0.00");

    // What is left of it can be paid back, in dollars.
    assert_eq!(
        offer(&app, json!({"kind": "refund_to_them"})),
        Offer::new(("USD", "240.00"), &[("", "240.00")], (0, Some(1)))
    );
    healthy(&app);
}

#[test]
fn every_payment_opens_and_saves_as_it_was() {
    let (_dir, mut app, _) = imported();
    let everything = PaymentsQuery {
        side: None,
        contact: None,
        search: String::new(),
        unallocated: false,
        offset: 0,
        limit: None,
    };
    // What each settles is written anew as it is saved, so under another id.
    let listed = |app: &App| {
        let mut payments = app.payments_view(&everything).unwrap().payments;
        for settled in payments.iter_mut().flat_map(|payment| &mut payment.settled) {
            settled.allocation.clear();
        }
        payments
    };
    let payments = listed(&app);
    assert!(payments.len() > 5, "{}", payments.len());
    for payment in &payments {
        let paid = payment.transaction.as_str();
        let query = json!({
            "contact": payment.contact, "kind": payment.kind, "transaction": paid,
        });
        let opened = app
            .payment_draft(&serde_json::from_value(query).unwrap())
            .unwrap();
        assert!(opened.problem.is_none(), "{:?}", opened.problem);
        let shares: Vec<Value> = opened
            .items
            .iter()
            .filter(|item| !item.share.is_empty())
            .map(|item| {
                let discount = if item.take_discount {
                    item.discount.as_str()
                } else {
                    ""
                };
                json!({
                    "item": item.item.transaction, "amount": item.share, "discount": discount,
                })
            })
            .collect();
        // GnuCash puts what is owed in a split for each item, and here it is in one.
        let cents = |text: &str| text.replace('.', "").parse::<i64>().unwrap();
        let held = |app: &App| {
            let mut accounts: BTreeMap<String, (i64, i64)> = BTreeMap::new();
            for split in app.transaction_view(paid).unwrap().splits {
                let account = accounts.entry(split.account_path).or_default();
                account.0 += cents(&split.quantity);
                account.1 += cents(&split.value);
            }
            accounts
        };
        let before = held(&app);
        send(
            &mut app,
            json!({
                "type": "editPayment", "transaction": paid,
                "payment": {
                    "contact": payment.contact, "kind": opened.kind, "date": opened.date,
                    "account": opened.account.unwrap().id, "amount": opened.amount,
                    "owedAccount": opened.owed_account.unwrap().id, "shares": shares,
                    "writeOff": opened.write_off, "number": opened.number,
                    "description": opened.description,
                },
            }),
        )
        .unwrap();
        assert_eq!(held(&app), before, "{}", payment.description);
    }
    assert_eq!(listed(&app), payments);
    healthy(&app);
}

#[test]
fn a_document_s_page_says_what_gnucash_posted() {
    let (_dir, app, _) = imported();
    let first = page(&app, "invoice 000001");
    assert_eq!(
        (first.kind, first.state),
        (InvoiceKind::Invoice, InvoiceState::Issued)
    );
    assert_eq!(first.contact.name, BAKERY);
    assert_eq!(first.due_date.as_deref(), Some("2025-01-24"));
    assert_eq!(first.terms_name, "Net 14");
    assert_eq!(
        (
            first.net.as_str(),
            first.tax.as_str(),
            first.total.as_str(),
            first.open.as_str()
        ),
        ("989.99", "84.15", "1074.14", "174.14")
    );
    // At the rates of that day, not the county's of now.
    let taxes: Vec<(&str, &str, &str)> = first
        .taxes
        .iter()
        .map(|tax| {
            (
                tax.rate_name.as_str(),
                tax.rate.as_str(),
                tax.amount.as_str(),
            )
        })
        .collect();
    assert_eq!(
        taxes,
        [
            ("Sales tax, state", "6.5", "64.35"),
            ("Sales tax, county", "2", "19.80"),
        ]
    );
    let settled: Vec<(&str, &str)> = first
        .settled_by
        .iter()
        .map(|one| (one.date.as_str(), one.amount.as_str()))
        .collect();
    assert_eq!(
        settled,
        [("2025-01-24", "500.00"), ("2025-02-25", "400.00")]
    );
    assert_eq!(
        first.account.unwrap().path,
        "Assets:Accounts Receivable".to_owned()
    );

    // The fixed amount is named with no rate.
    let fifth = page(&app, "000005");
    assert_eq!(
        (fifth.taxes[0].rate.as_str(), fifth.taxes[0].amount.as_str()),
        ("", "0.50")
    );

    // The binding wire was bought for the job, and charged on to it.
    let bill = page(&app, "bill 000001");
    let wire = bill
        .lines
        .iter()
        .find(|line| line.description == "Binding wire")
        .unwrap();
    assert_eq!(wire.charge_to.as_ref().unwrap().name, "Quarry Hill Books");
    assert_eq!(wire.charged_by.as_ref().unwrap().number, "000004");
    // One still to charge on waits for its customer's next invoice.
    let waiting = app
        .costs_view(&CostsQuery {
            contact: None,
            job: None,
            currency: None,
        })
        .unwrap();
    assert_eq!(waiting.costs.len(), 1);
    assert_eq!(waiting.costs[0].description, "Ink cartridges");

    let jobs = app.jobs_view(&JobsQuery::default()).unwrap();
    assert_eq!(jobs.jobs.len(), 1);
    assert_eq!(jobs.jobs[0].number, "JOB-001");
}

#[test]
fn a_number_several_documents_have_needs_its_kind() {
    let (_dir, app, _) = imported();
    let error = app
        .invoice_view(&InvoiceRef {
            id: "000001".into(),
        })
        .unwrap_err();
    assert_eq!(error.code(), "invoice.ambiguous");
    assert_eq!(
        error.to_string(),
        "more than one document is numbered 000001: invoice 000001, Harbor Lane Bakery; bill \
         000001, Paper & Ink Supply; voucher 000001, Robin Avery. Say which, such as `invoice \
         000001`"
    );
    assert_eq!(page(&app, "Voucher 000001").contact.name, "Robin Avery");
    assert_eq!(page(&app, "credit note 000003").total, "54.38");
    let gone = app
        .invoice_view(&InvoiceRef {
            id: "quote 000001".into(),
        })
        .unwrap_err();
    assert_eq!(gone.code(), "invoice.not_found");
    // One number, one document: no need to say.
    assert_eq!(page(&app, "INV-00012").total, "500.00");
    // A supplier's own number finds their bill.
    assert_eq!(page(&app, "PI-20931").number, "000001");
}

#[test]
fn numbers_carry_on_from_gnucash_s_in_series_of_their_own() {
    let (_dir, mut app, _) = imported();
    let series = app.series_view().unwrap().series;
    let next = |kind: SeriesKind| {
        series
            .iter()
            .find(|one| one.series.kind == kind && one.series.active)
            .unwrap()
            .next
            .clone()
    };
    assert_eq!(next(SeriesKind::Invoice), "INV-00013");
    assert_eq!(next(SeriesKind::CreditNote), "CN-2027-0001");
    assert_eq!(next(SeriesKind::Bill), "000003");
    assert_eq!(next(SeriesKind::Voucher), "000002");
    assert_eq!(next(SeriesKind::Customer), "000005");
    assert_eq!(next(SeriesKind::Job), "JOB-002");
    // Those that hold GnuCash's numbers give no more.
    let closed: Vec<&str> = series
        .iter()
        .filter(|one| !one.series.active)
        .map(|one| {
            assert_eq!(one.next, "");
            one.series.name.as_str()
        })
        .collect();
    assert_eq!(
        closed,
        [
            "GnuCash invoices",
            "GnuCash credit notes",
            "GnuCash expense vouchers",
            "GnuCash bills",
        ]
    );

    // The next invoice takes the next number, at the rates of today, and goes where the last
    // ones went.
    let id = saved(send(
        &mut app,
        json!({
            "type": "saveInvoice", "kind": "invoice", "contact": BAKERY,
            "lines": [{"description": "Menu cards", "price": "100",
                       "account": "Income:Design", "taxCode": "SALES-TAX"}],
        }),
    ));
    send(&mut app, json!({"type": "issueInvoice", "id": id})).unwrap();
    let issued = page(&app, "INV-00013");
    assert_eq!(
        (issued.tax.as_str(), issued.total.as_str()),
        ("8.75", "108.75")
    );
    assert_eq!(issued.account.unwrap().path, "Assets:Accounts Receivable");
    assert_eq!(issued.due_date.as_deref(), Some("2027-01-29"));
    healthy(&app);
}

#[test]
fn a_series_of_gnucash_s_opened_again_repeats_none_of_its_numbers() {
    let (_dir, mut app, _) = imported();
    let held = |app: &App, name: &str| {
        app.series_view()
            .unwrap()
            .series
            .into_iter()
            .find(|one| one.series.name == name)
            .unwrap()
    };
    // Credit notes shared the invoices' counter, which had reached 12.
    for (name, next) in [
        ("GnuCash invoices", "INV-00013"),
        ("GnuCash credit notes", "INV-00013"),
        ("GnuCash bills", "000003"),
        ("GnuCash expense vouchers", "000002"),
    ] {
        let closed = held(&app, name);
        assert_eq!(closed.next, "");
        let mut series = serde_json::to_value(&closed.series).unwrap();
        series["active"] = json!(true);
        let open = json!({"type": "saveSeries", "id": closed.id, "series": series});
        send(&mut app, open).unwrap();
        assert_eq!(held(&app, name).next, next, "{name}");
    }
}

#[test]
fn what_gnucash_left_open_is_paid_as_anything_is() {
    let (_dir, mut app, _) = imported();
    let before = app.content_digest().unwrap();
    let invoice = page(&app, "invoice 000001");
    send(
        &mut app,
        json!({
            "type": "recordPayment", "contact": BAKERY, "kind": "received",
            "date": "2027-01-15", "account": "Assets:Checking", "amount": "174.14",
            "shares": [{"item": invoice.transaction, "amount": "174.14"}],
        }),
    )
    .unwrap();
    assert_eq!(page(&app, "invoice 000001").open, "0.00");
    healthy(&app);
    app.dispatch(Command::Undo).unwrap();
    assert_eq!(app.content_digest().unwrap(), before);

    // Its transaction is locked, as any posted document's is.
    assert_eq!(
        refused(send(
            &mut app,
            json!({"type": "deleteTransaction", "id": invoice.transaction}),
        )),
        "transaction.locked"
    );
}

#[test]
fn a_bill_reopened_keeps_the_number_gnucash_gave_it() {
    let (_dir, mut app, _) = imported();
    let voucher = page(&app, "voucher 000001");
    assert_eq!(
        refused(send(
            &mut app,
            json!({"type": "reopenBill", "id": voucher.id}),
        )),
        "bill.allocated"
    );
    let ids: Vec<&str> = voucher
        .settled_by
        .iter()
        .map(|one| one.allocation.as_str())
        .collect();
    send(&mut app, json!({"type": "unallocate", "ids": ids})).unwrap();
    send(&mut app, json!({"type": "reopenBill", "id": voucher.id})).unwrap();
    let draft = page(&app, &voucher.id);
    assert_eq!(
        (draft.state, draft.number.as_str()),
        (InvoiceState::Draft, "000001")
    );
    healthy(&app);

    send(&mut app, json!({"type": "postBill", "id": voucher.id})).unwrap();
    let entered = page(&app, &voucher.id);
    assert_eq!(
        (entered.state, entered.number.as_str()),
        (InvoiceState::Issued, "000001")
    );
    // The hotel is still owed to the card, and only the train to Robin.
    assert_eq!(
        (entered.total.as_str(), entered.open.as_str()),
        ("326.40", "86.40")
    );
    // Vouchers entered from now on are numbered as they would have been.
    let series = app.series_view().unwrap().series;
    let vouchers = series
        .iter()
        .find(|one| one.series.kind == SeriesKind::Voucher && one.series.active)
        .unwrap();
    assert_eq!(vouchers.next, "000002");
    healthy(&app);
}

#[test]
fn a_fixed_amount_is_kept_for_what_it_was_charged_on_and_never_charged_again() {
    let (_dir, mut app, _) = imported();
    let taxes = app.tax_codes_view(&TaxCodesQuery::default()).unwrap();
    let fixed: Vec<(&str, bool, Option<&str>)> = taxes
        .codes
        .iter()
        .map(|code| (code.code.code.as_str(), code.fixed, code.rate.as_deref()))
        .collect();
    assert_eq!(
        fixed,
        [
            ("INPUT-TAX", false, Some("10")),
            ("RECYCLING-FEE", true, None),
            ("SALES-TAX", false, Some("8.75")),
        ]
    );
    assert_eq!(
        taxes
            .rates
            .iter()
            .filter(|rate| rate.fixed)
            .map(|rate| rate.rate.code.as_str())
            .collect::<Vec<_>>(),
        ["RECYCLING-FEES-0.50"]
    );

    let id = saved(send(
        &mut app,
        json!({
            "type": "saveInvoice", "kind": "invoice", "contact": BAKERY,
            "lines": [{"description": "Stickers", "price": "20",
                       "account": "Income:Printing", "taxCode": "RECYCLING-FEE"}],
        }),
    ));
    let draft = page(&app, &id);
    assert_eq!(draft.problems[0].code, "tax.fixed_amount");
    assert_eq!(draft.taxes[0].rate, "");
    assert_eq!(
        refused(send(&mut app, json!({"type": "issueInvoice", "id": id}))),
        "tax.fixed_amount"
    );

    // It has no rate to give, and can be renamed or put away all the same.
    let fee = taxes.rates.iter().find(|rate| rate.fixed).unwrap();
    let mut rate = serde_json::to_value(&fee.rate).unwrap();
    rate["name"] = json!("Recycling levy");
    rate["active"] = json!(false);
    let rename = json!({"type": "saveTaxRate", "id": fee.id, "rate": rate});
    send(&mut app, rename).unwrap();
    let after = app.tax_codes_view(&TaxCodesQuery::default()).unwrap();
    let fee = after.rates.iter().find(|rate| rate.id == fee.id).unwrap();
    assert!(fee.fixed);
    assert_eq!(
        (fee.rate.name.as_str(), fee.rate.active),
        ("Recycling levy", false)
    );
    healthy(&app);
}

#[test]
fn cancelling_an_invoice_gnucash_taxed_undoes_it_to_the_cent() {
    let (_dir, mut app, _) = imported();
    // Its tax is a fixed amount, and a cent more than Books' rules would make of the rest.
    let invoice = page(&app, "000005");
    assert_eq!(invoice.tax, "1.86");
    let ids: Vec<&str> = invoice
        .settled_by
        .iter()
        .map(|one| one.allocation.as_str())
        .collect();
    send(&mut app, json!({"type": "unallocate", "ids": ids})).unwrap();
    send(
        &mut app,
        json!({"type": "cancelInvoice", "id": invoice.id, "date": "2027-01-15"}),
    )
    .unwrap();

    let cancelled = page(&app, "000005");
    assert_eq!(
        (cancelled.state, cancelled.open.as_str()),
        (InvoiceState::Cancelled, "0.00")
    );
    let credit = page(&app, "CN-2027-0001");
    assert_eq!(
        (
            credit.net.as_str(),
            credit.tax.as_str(),
            credit.total.as_str(),
            credit.open.as_str()
        ),
        ("135.46", "1.86", "137.32", "0.00")
    );
    let taxes = |page: &InvoicePage| -> Vec<(String, String)> {
        page.taxes
            .iter()
            .map(|tax| (tax.rate_code.clone(), tax.amount.clone()))
            .collect()
    };
    assert_eq!(taxes(&credit), taxes(&cancelled));
    healthy(&app);
}

#[test]
fn an_invoice_gnucash_taxed_by_two_copies_of_a_table_is_credited_and_cancelled() {
    // Unposted and posted again, an invoice of GnuCash's can have one line taxed by an older
    // copy of the table that taxes another: here at 2% where the other is at 2.25%.
    const FLYERS: &str = "66000000000000000000000000000009";
    let taxed_by = |xml: &str, copy: &str| -> String {
        let start = format!("<entry:guid type=\"guid\">{FLYERS}</entry:guid>");
        within(xml, &start, "</gnc:GncEntry>", |entry| {
            within(entry, "<entry:i-taxtable", "</entry:i-taxtable>", |_| {
                format!("<entry:i-taxtable type=\"guid\">{copy}")
            })
        })
    };
    let (_dir, mut app, _) = altered(|xml| taxed_by(&xml, "67000000000000000000000000000002"));
    let taxes = |page: &InvoicePage| -> Vec<(String, String)> {
        (page.taxes.iter())
            .map(|tax| (tax.rate.clone(), tax.amount.clone()))
            .collect()
    };
    let rows = |rows: &[(&str, &str)]| -> Vec<(String, String)> {
        (rows.iter())
            .map(|(rate, amount)| ((*rate).to_owned(), (*amount).to_owned()))
            .collect()
    };
    let invoice = page(&app, "invoice 000002");
    let posted = rows(&[("6.5", "27.63"), ("2.25", "5.67"), ("2", "3.89")]);
    assert_eq!(taxes(&invoice), posted);

    // Crediting it, what was kept cannot say which line had which rate, so its lines are taxed
    // as the table was that day: never at both.
    let credit = saved(send(
        &mut app,
        json!({
            "type": "saveInvoice", "kind": "credit_note", "contact": invoice.contact.id,
            "date": "2027-01-15", "credits": invoice.id,
        }),
    ));
    let drafted = page(&app, &credit);
    assert_eq!(taxes(&drafted), rows(&[("6.5", "26.00"), ("2.25", "9.00")]));

    // Cancelling it gives back each row as it was posted.
    let ids: Vec<&str> = (invoice.settled_by.iter())
        .map(|one| one.allocation.as_str())
        .collect();
    send(&mut app, json!({"type": "unallocate", "ids": ids})).unwrap();
    send(
        &mut app,
        json!({"type": "cancelInvoice", "id": invoice.id, "date": "2027-01-15"}),
    )
    .unwrap();
    let cancelled = page(&app, "CN-2027-0001");
    assert_eq!(taxes(&cancelled), posted);
    assert_eq!(cancelled.total, invoice.total);
    assert_eq!(page(&app, &invoice.id).open, "0.00");
    healthy(&app);
}

/// Notes what it was asked to set.
#[derive(Default)]
struct StandIn {
    asked: Mutex<Vec<InvoicePrint>>,
}

impl PrintReports for StandIn {
    fn print(
        &self,
        _report: &books_app::api::PrintedReport,
        _format: books_app::api::FileFormat,
    ) -> Result<Vec<u8>, PrintFailure> {
        Err(PrintFailure::new("reports are not printed here"))
    }

    fn document(
        &self,
        print: &InvoicePrint,
        _template: Option<&str>,
        _logo: Option<&Picture>,
    ) -> Result<Vec<u8>, PrintFailure> {
        self.asked.lock().unwrap().push(print.clone());
        Ok(b"%PDF-stand-in".to_vec())
    }

    fn template(&self, _kind: TemplateKind) -> Option<String> {
        None
    }
}

#[test]
fn an_invoice_from_gnucash_prints_with_its_taxes_by_name() {
    let (_dir, mut app, _) = imported();
    let printer = Arc::new(StandIn::default());
    app.set_printer(printer.clone());
    let printed = |reference: &str| -> InvoicePrint {
        app.invoice_file(&InvoiceFileQuery {
            id: page(&app, reference).id,
            format: InvoiceFormat::Pdf,
        })
        .unwrap();
        printer.asked.lock().unwrap().pop().unwrap()
    };

    let first = printed("invoice 000001");
    // With nothing kept of either side, they are as they are today.
    assert_eq!(first.seller.name, "Marlow & Finch Design");
    assert_eq!(first.buyer.name, BAKERY);
    let totals: Vec<(&str, &str)> = first
        .totals
        .iter()
        .map(|one| (one.label.as_str(), one.value.as_str()))
        .collect();
    assert_eq!(
        totals[..3],
        [
            ("Net", "989.99"),
            ("Sales tax, state 6.5% on 989.99", "64.35"),
            ("Sales tax, county 2% on 989.99", "19.80"),
        ]
    );
    assert_eq!(first.lines[0].tax, "8.5%");

    // A fixed amount is charged on nothing, at no rate; and a line for one day says the day.
    let fifth = printed("000005");
    let labels: Vec<&str> = fifth.totals.iter().map(|one| one.label.as_str()).collect();
    assert!(labels.contains(&"Recycling fees"), "{labels:?}");
    let voucher = printed("voucher 000001");
    let hotel = voucher
        .lines
        .iter()
        .find(|line| line.description.starts_with("Hotel"))
        .unwrap();
    assert_eq!(
        hotel.detail,
        ["For 12 February 2025", "paid by company card"]
    );
}

#[test]
fn an_invoice_in_another_currency_asks_for_what_is_open_in_it() {
    let (_dir, mut app, _) = imported();
    let printer = Arc::new(StandIn::default());
    app.set_printer(printer.clone());
    // 200 euros, owed in an account in euros, and earned in dollars at the day's price.
    let id = saved(send(
        &mut app,
        json!({
            "type": "saveInvoice", "kind": "invoice", "contact": ABROAD, "currency": "EUR",
            "date": "2027-01-10", "lines": [{"description": "Stand design", "price": "200.00",
                                             "account": "Income:Design"}],
        }),
    ));
    send(&mut app, json!({"type": "issueInvoice", "id": id})).unwrap();
    let item = page(&app, &id).transaction.unwrap();
    let earned = app.transaction_view(&item).unwrap().splits[1].clone();
    assert_eq!(earned.value, "-200.00");
    assert_ne!(earned.quantity, earned.value, "a euro is not a dollar here");

    // What is open on it, on paper and in the journal: in euros, never converted again.
    let printed = |app: &App| {
        app.invoice_file(&InvoiceFileQuery {
            id: id.clone(),
            format: InvoiceFormat::Pdf,
        })
        .unwrap();
        let print = printer.asked.lock().unwrap().pop().unwrap();
        let figures: Vec<(String, String)> = print
            .totals
            .into_iter()
            .map(|total| (total.label, total.value))
            .collect();
        (figures, print.payment[0].clone())
    };
    let journal = |app: &App| {
        let query = BusinessReportQuery {
            report: BusinessReportKind::InvoiceJournal,
            from: Some("2027-01-10".into()),
            to: Some("2027-01-15".into()),
            ..BusinessReportQuery::default()
        };
        match app.business_report_view(&query).unwrap().body {
            BusinessReportBody::Journal(journal) => {
                let row = &journal.groups[0].rows[0];
                [&row.total, &row.settled, &row.open].map(Clone::clone)
            }
            other => panic!("expected the journal, got {other:?}"),
        }
    };
    let pairs = |figures: &[(&str, &str)]| -> Vec<(String, String)> {
        figures
            .iter()
            .map(|(label, value)| ((*label).to_owned(), (*value).to_owned()))
            .collect()
    };
    let (figures, asks) = printed(&app);
    assert_eq!(figures, pairs(&[("Total", "EUR 200.00")]));
    assert!(asks.starts_with("Please pay EUR 200.00 "), "{asks}");
    assert_eq!(journal(&app), ["200.00", "0.00", "200.00"]);

    // Half of it paid, in dollars.
    send(
        &mut app,
        json!({
            "type": "recordPayment", "contact": ABROAD, "kind": "received",
            "date": "2027-01-12", "account": "Assets:Checking", "amount": "110",
            "rate": "0.9091", "shares": [{"item": item, "amount": "100"}],
        }),
    )
    .unwrap();
    assert_eq!(page(&app, &id).open, "100.00");
    let (figures, asks) = printed(&app);
    assert_eq!(
        figures,
        pairs(&[
            ("Total", "EUR 200.00"),
            ("Paid", "100.00"),
            ("Amount due", "EUR 100.00"),
        ])
    );
    assert!(asks.starts_with("Please pay EUR 100.00 "), "{asks}");
    assert_eq!(journal(&app), ["200.00", "100.00", "100.00"]);
}

/// The book written out with something in it changed, read back and brought across.
fn altered(change: impl Fn(String) -> String) -> (tempfile::TempDir, App, ImportReport) {
    let xml = std::fs::read_to_string(fixture()).unwrap();
    let changed = change(xml.clone());
    assert_ne!(xml, changed);
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("altered.gnucash");
    std::fs::write(&file, changed).unwrap();
    import(&file)
}

/// The part of the file from `start` up to `end`, changed.
fn within(xml: &str, start: &str, end: &str, change: impl Fn(&str) -> String) -> String {
    let from = xml.find(start).unwrap();
    let to = from + xml[from..].find(end).unwrap();
    format!("{}{}{}", &xml[..from], change(&xml[from..to]), &xml[to..])
}

#[test]
fn a_lot_books_cannot_settle_the_same_way_is_in_the_report() {
    // The link that set the credit note against the invoice: its piece in the credit note's lot
    // put in an empty one, as a damaged file might have it.
    let link = "e600000000000000000000000000000a";
    let (_dir, app, report) = altered(|xml| {
        let start = format!("<trn:id type=\"guid\">{link}</trn:id>");
        within(&xml, &start, "</gnc:transaction>", |link| {
            let lots: Vec<&str> = link
                .match_indices("<split:lot type=\"guid\">")
                .map(|(at, tag)| &link[at + tag.len()..at + tag.len() + 32])
                .collect();
            assert_eq!(lots.len(), 2, "{link}");
            link.replace(lots[0], "d6000000000000000000000000000fff")
        })
    });
    assert_eq!(note(&report, "import.allocation_capped").0, 1);
    assert_eq!(note(&report, "import.lots_differ").0, 2);
    healthy(&app);
}

#[test]
fn a_payment_sent_back_leaves_its_invoice_open() {
    // The bakery's first payment, 500.00, was sent back, and reversed as GnuCash does it: the
    // same splits the other way about, in the same lot.
    let payment = "e6000000000000000000000000000005";
    let (_dir, app, report) = altered(|xml| {
        let at = xml
            .find(&format!("<trn:id type=\"guid\">{payment}</trn:id>"))
            .unwrap();
        let from = xml[..at].rfind("<gnc:transaction ").unwrap();
        let end = "</gnc:transaction>\n";
        let to = at + xml[at..].find(end).unwrap() + end.len();
        let reversal = xml[from..to]
            .replace(payment, "e60000000000000000000000000000f5")
            .replace("<split:id type=\"guid\">f60", "<split:id type=\"guid\">f6f")
            .replace("2025-01-24", "2025-02-03")
            .replace(">-50000/", ">+50000/")
            .replace(">50000/", ">-50000/")
            .replace(">+50000/", ">50000/");
        format!("{}{reversal}{}", &xml[..to], &xml[to..])
    });
    assert_eq!(note(&report, "import.allocation_capped").0, 0);
    assert_eq!(note(&report, "import.lots_differ").0, 0);

    let invoice = page(&app, "invoice 000001");
    assert_eq!(
        (invoice.total.as_str(), invoice.open.as_str()),
        ("1074.14", "674.14")
    );
    // The payment and its reversal are settled by each other, and neither is left on account.
    assert_eq!(
        open_items(&app),
        strings([
            (BAKERY, "000001", "674.14"),
            (BAKERY, "", "-12.68"),
            ("Ostwind Möbel GmbH", "INV-00012", "500.00"),
            ("Quarry Hill Books", "", "-261.38"),
        ])
    );
    healthy(&app);
}

#[test]
fn saving_the_details_again_changes_nothing_and_no_account_can_take_the_place_of_one_in_use() {
    let (_dir, mut app, _) = imported();
    let view = app.business_view().unwrap();
    assert_eq!(view.details.receivable, "Assets:Accounts Receivable");
    assert_eq!(view.details.payable, "Liabilities:Accounts Payable");
    let mut details = serde_json::to_value(&view.details).unwrap();
    details["type"] = json!("setBusinessDetails");
    let outcome = app
        .dispatch(serde_json::from_value(details.clone()).unwrap())
        .unwrap();
    assert!(outcome.change_set.is_none());

    details["receivable"] = json!("Assets:Owed by customers");
    assert_eq!(refused(send(&mut app, details)), "business.account_in_use");
    assert_eq!(app.business_view().unwrap().receivable.len(), 2);
}

#[test]
fn contacts_from_gnucash_are_found_by_name_and_number() {
    let (_dir, app, _) = imported();
    let contacts = app
        .contacts_view(&ContactsQuery {
            search: "bakery".into(),
            ..ContactsQuery::default()
        })
        .unwrap()
        .contacts;
    assert_eq!(contacts.len(), 1);
    let bakery = app.contact_view(&contacts[0].id).unwrap().contact;
    assert_eq!(bakery.customer_number, "000001");
    assert_eq!(bakery.credit_limit, "5000.00");
    assert_eq!(bakery.address.lines, "14 Harbor Lane\nPort Ellis, WA 98000");
}
