//! The business reports and letters, driven the way the Reports screen and the command line
//! drive them: ageing, a contact's statement, sales by customer and purchases by supplier,
//! sales tax by jurisdiction, tax by code, job profit and the invoice journal, each adding up to
//! the rows it opens; then statements and reminders as letters, and a reminder sent, recorded
//! with its letter kept, and undone only when asked twice. The printer is a stand-in that notes
//! what it was given. Every name and figure is made up, and worked out by hand below.

use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use grev_app::api::{
    AddressInput, BusinessDetailsInput, BusinessReportBody, BusinessReportKind,
    BusinessReportQuery, BusinessReportView, BusinessSort, ByContactReport, CancelInvoice, Command,
    CommandResult, ContactInput, CreateAccount, DocumentFormat, InvoiceKind, InvoiceLineInput,
    InvoiceSide, IssueInvoice, JournalReport, LetterPrint, OpenItemKind, OpenItemsQuery,
    PaymentKind, PaymentShare, RecordPayment, RemindersQuery, RemindersView, SaveInvoice, SaveJob,
    SaveTaxCode, SaveTaxRate, SendReminder, StatementLetterQuery, TaxCodeInput, TaxRateInput,
    TaxRateValueInput, UntaxedReason, UntaxedRef,
};
use grev_app::{
    App, AppError, Environment, Identity, NewBook, Picture, PrintFailure, PrintReports,
};
use grev_domain::ErrorCode;
use jiff::Timestamp;
use uuid::Uuid;

const BAKERY: &str = "Harbor Lane Bakery (made up)";
const FLORIST: &str = "Cedar Row Florist (made up)";
const PAPER: &str = "Northmill Paper (made up)";
const INCOME: &str = "Income:Other income";
const COSTS: &str = "Expenses:Other expenses";
const TODAY: &str = "2027-03-31";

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

/// Makes every letter a few bytes naming it, and notes what it was asked to set.
#[derive(Default)]
struct StandIn {
    letters: Mutex<Vec<LetterPrint>>,
}

impl PrintReports for StandIn {
    fn print(
        &self,
        _report: &grev_app::api::PrintedReport,
        _format: grev_app::api::FileFormat,
    ) -> Result<Vec<u8>, PrintFailure> {
        Err(PrintFailure::new("reports are not printed here"))
    }

    fn letter(
        &self,
        print: &LetterPrint,
        _logo: Option<&Picture>,
    ) -> Result<Vec<u8>, PrintFailure> {
        self.letters.lock().unwrap().push(print.clone());
        Ok(format!("%PDF-stand-in {} {}", print.kind, print.id).into_bytes())
    }
}

fn dispatch(app: &mut App, command: Command) -> Result<CommandResult, AppError> {
    Ok(app.dispatch(command)?.result)
}

fn code_of<T: std::fmt::Debug>(result: Result<T, AppError>) -> String {
    match result {
        Ok(result) => panic!("expected a refusal, got {result:?}"),
        Err(error) => error.code().to_owned(),
    }
}

fn contact(name: &str, customer: bool, supplier: bool) -> ContactInput {
    ContactInput {
        name: name.into(),
        customer,
        supplier,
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

fn rate(app: &mut App, code: &str, percent: &str, purchases: &str) {
    dispatch(
        app,
        Command::SaveTaxRate(SaveTaxRate {
            id: None,
            rate: TaxRateInput {
                code: code.into(),
                name: format!("{code} (made up)"),
                sales_account: "Liabilities:Sales tax payable".into(),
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

fn tax_code(app: &mut App, code: &str, rates: &[&str], recoverable: bool) {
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

/// A document saved, then issued or entered: the document and its transaction.
fn posted(
    app: &mut App,
    kind: InvoiceKind,
    contact: &str,
    date: &str,
    due: Option<&str>,
    credits: Option<&str>,
    lines: Vec<InvoiceLineInput>,
) -> (String, String) {
    let saved = dispatch(
        app,
        Command::SaveInvoice(Box::new(SaveInvoice {
            id: None,
            kind,
            contact: contact.into(),
            date: Some(date.into()),
            supply_date: None,
            due_date: due.map(Into::into),
            currency: None,
            prices_include_tax: None,
            terms: None,
            their_number: if kind == InvoiceKind::Bill {
                "NP-4471".into()
            } else {
                String::new()
            },
            order_ref: String::new(),
            buyer_ref: String::new(),
            notes: String::new(),
            memo: String::new(),
            credits: credits.map(Into::into),
            lines,
            job: String::new(),
            costs: Vec::new(),
        })),
    )
    .unwrap();
    let CommandResult::InvoiceSaved(made) = saved else {
        panic!("expected a draft, got {saved:?}");
    };
    let issue = IssueInvoice {
        id: made.id.clone(),
        rate: None,
    };
    let done = if kind == InvoiceKind::Bill {
        dispatch(app, Command::PostBill(issue))
    } else {
        dispatch(app, Command::IssueInvoice(issue))
    };
    match done.unwrap() {
        CommandResult::InvoiceIssued(issued) | CommandResult::BillPosted(issued) => {
            (made.id, issued.transaction)
        }
        other => panic!("expected it posted, got {other:?}"),
    }
}

fn payment(app: &mut App, contact: &str, kind: PaymentKind, date: &str, amount: &str, item: &str) {
    dispatch(
        app,
        Command::RecordPayment(Box::new(RecordPayment {
            contact: contact.into(),
            kind,
            date: date.into(),
            account: "Assets:Checking".into(),
            amount: amount.into(),
            owed_account: None,
            shares: vec![PaymentShare {
                item: item.into(),
                amount: amount.into(),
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
}

/// What the studio did in its first quarter, and what the figures below are worked out from.
struct Studio {
    app: App,
    printer: Arc<StandIn>,
    /// The bakery's first invoice and its transaction, and invoice C's transaction.
    first: String,
    first_txn: String,
    third_txn: String,
}

/// The studio below, in memory.
fn studio() -> Studio {
    studio_at(None)
}

fn tester() -> Identity {
    Identity {
        device_id: "device-a".into(),
        actor: "tester".into(),
    }
}

/// A made-up studio in its first quarter of 2027, kept in `dir` where one is given, so that it
/// can be opened afresh:
///
/// - Invoice A to the bakery, 10 January, due 9 February: design work 10 × 100 under SEA (6.5%
///   for the state and 3.85% for a made-up town: 65.00 and 38.50) for the shop fit-out job, and
///   delivery of 5 under no code. 1,005 before tax, 1,108.50 in all.
/// - A bill from the paper mill, 20 January, due 19 February: card stock 200 under VAT19 (38.00
///   reclaimed), charged on to the bakery, for the job. 238 in all, paid on 25 February.
/// - Invoice B to the florist, 1 February, due 3 March: 400 under EXEMPT, which charges nothing;
///   the florist buys for resale.
/// - A credit note to the bakery against invoice A, 5 February: 100 under SEA (6.50 and 3.85),
///   110.35 in all.
/// - 500 from the bakery against invoice A, 20 February: 498.15 is left open on it.
/// - Invoice C to the bakery, 1 March, due 31 March: 2 × 50 under VAT19, 119.00 in all.
fn studio_at(dir: Option<&Path>) -> Studio {
    let new = NewBook {
        name: "Studio".into(),
        currency: "USD".into(),
        chart: Some("household".to_owned()),
    };
    let environment = Box::<TestEnvironment>::default();
    let mut app = match dir {
        Some(dir) => App::create_with(dir, &new, tester(), environment),
        None => App::in_memory(&new, tester(), environment),
    }
    .unwrap();
    let printer = Arc::new(StandIn::default());
    app.set_printer(printer.clone());
    dispatch(
        &mut app,
        Command::SetBusinessDetails(BusinessDetailsInput {
            name: "Harbor Lane Studio (made up)".into(),
            address: AddressInput {
                lines: "1 Example Road".into(),
                postcode: "98101".into(),
                city: "Seattle".into(),
                region: "WA".into(),
                country: "US".into(),
            },
            receivable: "Assets:Accounts receivable".into(),
            payable: "Liabilities:Accounts payable".into(),
            ..BusinessDetailsInput::default()
        }),
    )
    .unwrap();
    account(&mut app, "Sales tax payable", "Liabilities");
    account(&mut app, "Input tax", "Assets");
    rate(&mut app, "WA", "6.5", "");
    rate(&mut app, "ZZ-TOWN", "3.85", "");
    rate(&mut app, "VAT", "19", "Assets:Input tax");
    tax_code(&mut app, "SEA", &["WA", "ZZ-TOWN"], false);
    tax_code(&mut app, "VAT19", &["VAT"], true);
    tax_code(&mut app, "EXEMPT", &[], false);
    dispatch(
        &mut app,
        Command::CreateContact(contact(BAKERY, true, false)),
    )
    .unwrap();
    let mut florist = contact(FLORIST, true, false);
    florist.exempt_reason = "resale".into();
    dispatch(&mut app, Command::CreateContact(florist)).unwrap();
    dispatch(
        &mut app,
        Command::CreateContact(contact(PAPER, false, true)),
    )
    .unwrap();
    let job = match dispatch(
        &mut app,
        Command::SaveJob(SaveJob {
            id: None,
            contact: BAKERY.into(),
            number: String::new(),
            name: "Shop fit-out".into(),
            reference: String::new(),
            rate: String::new(),
            notes: String::new(),
            open: true,
        }),
    )
    .unwrap()
    {
        CommandResult::JobSaved(made) => made.id,
        other => panic!("expected a job, got {other:?}"),
    };

    let mut design = line("Design work", "10", "100", INCOME, "SEA");
    design.job = job.clone();
    let (first, first_txn) = posted(
        &mut app,
        InvoiceKind::Invoice,
        BAKERY,
        "2027-01-10",
        Some("2027-02-09"),
        None,
        vec![design, line("Delivery", "1", "5", INCOME, "")],
    );
    let mut stock = line("Card stock", "1", "200", COSTS, "VAT19");
    stock.charge_to = BAKERY.into();
    stock.job = job;
    let (_, bill_txn) = posted(
        &mut app,
        InvoiceKind::Bill,
        PAPER,
        "2027-01-20",
        Some("2027-02-19"),
        None,
        vec![stock],
    );
    posted(
        &mut app,
        InvoiceKind::Invoice,
        FLORIST,
        "2027-02-01",
        Some("2027-03-03"),
        None,
        vec![line("Arrangement design", "1", "400", INCOME, "EXEMPT")],
    );
    posted(
        &mut app,
        InvoiceKind::CreditNote,
        BAKERY,
        "2027-02-05",
        None,
        Some(&first),
        vec![line("Design work", "1", "100", INCOME, "SEA")],
    );
    payment(
        &mut app,
        BAKERY,
        PaymentKind::Received,
        "2027-02-20",
        "500",
        &first_txn,
    );
    payment(
        &mut app,
        PAPER,
        PaymentKind::Paid,
        "2027-02-25",
        "238",
        &bill_txn,
    );
    let (_, third_txn) = posted(
        &mut app,
        InvoiceKind::Invoice,
        BAKERY,
        "2027-03-01",
        Some("2027-03-31"),
        None,
        vec![line("Logo", "2", "50", INCOME, "VAT19")],
    );
    Studio {
        app,
        printer,
        first,
        first_txn,
        third_txn,
    }
}

fn query(report: BusinessReportKind) -> BusinessReportQuery {
    BusinessReportQuery {
        report,
        from: Some("2027-01-01".into()),
        to: Some(TODAY.into()),
        today: Some(TODAY.into()),
        ..BusinessReportQuery::default()
    }
}

fn report(app: &App, query: &BusinessReportQuery) -> BusinessReportView {
    app.business_report_view(query).unwrap()
}

fn by_contact(app: &App, query: &BusinessReportQuery) -> ByContactReport {
    match report(app, query).body {
        BusinessReportBody::ByContact(by) => by,
        other => panic!("expected a report by contact, got {other:?}"),
    }
}

fn journal(app: &App, query: &BusinessReportQuery) -> JournalReport {
    match report(app, query).body {
        BusinessReportBody::Journal(journal) => journal,
        other => panic!("expected the journal, got {other:?}"),
    }
}

#[test]
fn what_is_owed_ages_by_due_date_and_sorts_three_ways() {
    let studio = studio();
    let ageing = |sort| {
        let view = report(
            &studio.app,
            &BusinessReportQuery {
                report: BusinessReportKind::ReceivablesAgeing,
                to: Some(TODAY.into()),
                today: Some(TODAY.into()),
                sort,
                ..BusinessReportQuery::default()
            },
        );
        assert_eq!((view.from.as_deref(), view.to.as_str()), (None, TODAY));
        match view.body {
            BusinessReportBody::Ageing(ageing) => ageing,
            other => panic!("expected ageing, got {other:?}"),
        }
    };
    let by_name = ageing(BusinessSort::Name);
    assert_eq!(by_name.groups.len(), 1);
    let group = &by_name.groups[0];
    let names: Vec<&str> = group
        .rows
        .iter()
        .map(|row| row.contact_name.as_str())
        .collect();
    assert_eq!(names, [FLORIST, BAKERY]);
    // Invoice C falls due today; what is left of invoice A has waited 50 days, invoice B 28.
    assert_eq!(
        group.rows[1].buckets,
        ["119.00", "0.00", "498.15", "0.00", "0.00"]
    );
    assert_eq!(group.rows[1].total, "617.15");
    assert_eq!(group.rows[1].oldest.as_deref(), Some("2027-02-09"));
    assert_eq!(
        group.rows[0].buckets,
        ["0.00", "400.00", "0.00", "0.00", "0.00"]
    );
    assert_eq!(group.total.total, "1017.15");

    let first = |sort| ageing(sort).groups[0].rows[0].contact_name.clone();
    assert_eq!(first(BusinessSort::Total), BAKERY);
    assert_eq!(first(BusinessSort::Oldest), BAKERY);

    // The paper mill is paid: nothing is owed to anyone.
    let payables = report(
        &studio.app,
        &BusinessReportQuery {
            report: BusinessReportKind::PayablesAgeing,
            today: Some(TODAY.into()),
            ..BusinessReportQuery::default()
        },
    );
    assert_eq!(payables.side, Some(InvoiceSide::Purchases));
    match payables.body {
        BusinessReportBody::Ageing(ageing) => {
            assert!(ageing.groups.iter().all(|group| group.rows.is_empty()));
        }
        other => panic!("expected ageing, got {other:?}"),
    }
}

#[test]
fn a_statement_carries_the_balance_forward_and_ages_what_is_left() {
    let studio = studio();
    let mut asked = query(BusinessReportKind::ContactStatement);
    asked.from = Some("2027-02-01".into());
    // Without a contact, it waits for one.
    assert_eq!(
        report(&studio.app, &asked).body,
        BusinessReportBody::ChooseContact
    );
    asked.contact = Some(BAKERY.into());
    let view = report(&studio.app, &asked);
    assert_eq!(
        (view.from.as_deref(), view.to.as_str(), view.side),
        (Some("2027-02-01"), TODAY, Some(InvoiceSide::Sales))
    );
    let BusinessReportBody::Statement(statement) = view.body else {
        panic!("expected a statement");
    };
    assert_eq!(statement.accounts.len(), 1);
    let account = &statement.accounts[0];
    assert_eq!(account.before, "1108.50");
    let lines: Vec<(OpenItemKind, &str, &str)> = account
        .lines
        .iter()
        .map(|line| (line.kind, line.amount.as_str(), line.balance.as_str()))
        .collect();
    assert_eq!(
        lines,
        [
            (OpenItemKind::CreditNote, "-110.35", "998.15"),
            (OpenItemKind::Payment, "-500.00", "498.15"),
            (OpenItemKind::Invoice, "119.00", "617.15"),
        ]
    );
    assert_eq!(account.after, "617.15");
    assert_eq!(
        account.buckets,
        ["119.00", "0.00", "498.15", "0.00", "0.00"]
    );
    assert_eq!(account.credit, "0.00");
}

#[test]
fn a_statement_asked_for_as_the_book_opens_says_what_it_says_once_everything_is_kept() {
    let dir = tempfile::tempdir().unwrap();
    let place = dir.path().join("book");
    let studio = studio_at(Some(&place));
    let everyone = OpenItemsQuery {
        contact: None,
        side: None,
        on: None,
        settled: false,
    };
    let asked = |contact: &str| BusinessReportQuery {
        from: Some("2027-02-01".into()),
        contact: Some(contact.into()),
        ..query(BusinessReportKind::ContactStatement)
    };
    // The paper mill's is on the purchases side, and everything on it is paid.
    let contacts = [BAKERY, FLORIST, PAPER];
    studio.app.open_items_view(&everyone).unwrap();
    let kept: Vec<BusinessReportView> = contacts
        .iter()
        .map(|contact| report(&studio.app, &asked(contact)))
        .collect();
    drop(studio);

    // Opened afresh, each statement reads only its contact's items, and keeps nothing; once
    // every contact's open items are worked out and kept, each is read from those.
    let afresh = App::open_with(&place, tester(), Box::<TestEnvironment>::default()).unwrap();
    let first: Vec<BusinessReportView> = contacts
        .iter()
        .map(|contact| report(&afresh, &asked(contact)))
        .collect();
    afresh.open_items_view(&everyone).unwrap();
    let again: Vec<BusinessReportView> = contacts
        .iter()
        .map(|contact| report(&afresh, &asked(contact)))
        .collect();
    assert_eq!(first, kept);
    assert_eq!(again, kept);
    let BusinessReportBody::Statement(paper) = &first[2].body else {
        panic!("expected a statement");
    };
    assert_eq!(first[2].side, Some(InvoiceSide::Purchases));
    assert_eq!(paper.accounts.len(), 1);
    assert_eq!(paper.accounts[0].after, "0.00");
}

/// A row of sales by customer: the name, how many documents, net, tax, total, costs charged on
/// and the margin.
type ContactFigures<'a> = (
    String,
    u32,
    &'a str,
    &'a str,
    &'a str,
    Option<&'a str>,
    Option<&'a str>,
);

/// A row of tax by code: the code, sales' net and tax, purchases' net and tax, and what of it
/// is reclaimed.
type CodeFigures<'a> = (Option<&'a str>, &'a str, &'a str, &'a str, &'a str, &'a str);

#[test]
fn sales_by_customer_takes_credits_off_and_charged_costs_from_the_margin() {
    let studio = studio();
    let mut asked = query(BusinessReportKind::SalesByCustomer);
    let sales = by_contact(&studio.app, &asked);
    assert_eq!(sales.groups.len(), 1);
    let group = &sales.groups[0];
    let rows: Vec<ContactFigures> = group
        .rows
        .iter()
        .map(|row| {
            (
                row.contact.as_ref().unwrap().name.clone(),
                row.documents,
                row.net.as_str(),
                row.tax.as_str(),
                row.total.as_str(),
                row.costs.as_deref(),
                row.margin.as_deref(),
            )
        })
        .collect();
    assert_eq!(
        rows,
        [
            (
                FLORIST.to_owned(),
                1,
                "400.00",
                "0.00",
                "400.00",
                Some("0.00"),
                Some("400.00")
            ),
            (
                BAKERY.to_owned(),
                3,
                "1005.00",
                "112.15",
                "1117.15",
                Some("200.00"),
                Some("805.00")
            ),
        ]
    );
    assert_eq!(
        (group.total.net.as_str(), group.total.total.as_str()),
        ("1405.00", "1517.15")
    );
    asked.sort = BusinessSort::Total;
    let first = &by_contact(&studio.app, &asked).groups[0].rows[0];
    assert_eq!(first.contact.as_ref().unwrap().name, BAKERY);

    // The bakery's row is the journal of its sales.
    let mut theirs = query(BusinessReportKind::InvoiceJournal);
    theirs.contact = Some(BAKERY.into());
    theirs.side = Some(InvoiceSide::Sales);
    let journal = journal(&studio.app, &theirs);
    let total = &journal.groups[0].total;
    assert_eq!(
        (total.documents, total.net.as_str(), total.total.as_str()),
        (3, "1005.00", "1117.15")
    );

    let purchases = by_contact(&studio.app, &query(BusinessReportKind::PurchasesBySupplier));
    let row = &purchases.groups[0].rows[0];
    assert_eq!(
        (
            row.contact.as_ref().unwrap().name.as_str(),
            row.net.as_str(),
            row.tax.as_str(),
            row.total.as_str(),
            row.costs.as_deref()
        ),
        (PAPER, "200.00", "38.00", "238.00", None)
    );
}

#[test]
fn sales_tax_is_added_up_by_jurisdiction_with_what_was_not_taxed_by_why() {
    let studio = studio();
    let BusinessReportBody::SalesTax(tax) = report(
        &studio.app,
        &query(BusinessReportKind::SalesTaxByJurisdiction),
    )
    .body
    else {
        panic!("expected sales tax");
    };
    let group = &tax.groups[0];
    let rows: Vec<(&str, Vec<&str>, &str, &str, u32)> = group
        .jurisdictions
        .iter()
        .map(|row| {
            (
                row.rate.code.as_str(),
                row.percents.iter().map(String::as_str).collect(),
                row.taxable.as_str(),
                row.tax.as_str(),
                row.documents,
            )
        })
        .collect();
    assert_eq!(
        rows,
        [
            ("VAT", vec!["19"], "100.00", "19.00", 1),
            ("WA", vec!["6.5"], "900.00", "58.50", 2),
            ("ZZ-TOWN", vec!["3.85"], "900.00", "34.65", 2),
        ]
    );
    let untaxed: Vec<(UntaxedReason, &str, u32)> = group
        .untaxed
        .iter()
        .map(|row| (row.reason.clone(), row.amount.as_str(), row.documents))
        .collect();
    assert_eq!(
        untaxed,
        [
            (
                UntaxedReason::Exemption {
                    reason: "resale".into()
                },
                "400.00",
                1
            ),
            (UntaxedReason::NoCode, "5.00", 1),
        ]
    );
    // Each line once, however many jurisdictions taxed it: everything sold, as sales by
    // customer has it, and all the tax.
    assert_eq!(
        (
            group.taxable.as_str(),
            group.untaxed_total.as_str(),
            group.sales.as_str(),
            group.tax.as_str()
        ),
        ("1000.00", "405.00", "1405.00", "112.15")
    );

    // A jurisdiction's row is the journal of what it taxed.
    let mut taxed = query(BusinessReportKind::InvoiceJournal);
    taxed.jurisdiction = Some("WA".into());
    let journal = journal(&studio.app, &taxed);
    assert!(journal.by_tax);
    let total = &journal.groups[0].total;
    assert_eq!(
        (total.documents, total.net.as_str(), total.tax.as_str()),
        (2, "900.00", "58.50")
    );
}

#[test]
fn what_was_not_taxed_opens_the_sales_it_adds_up() {
    let mut studio = studio();
    // The bakery is not exempt, so what it buys under EXEMPT is untaxed for the code's sake, and
    // what the florist does for the florist's. Some of each is taxed, or under no code.
    let (sale, _) = posted(
        &mut studio.app,
        InvoiceKind::Invoice,
        BAKERY,
        "2027-03-10",
        None,
        None,
        vec![
            line("Gift card", "1", "70", INCOME, "EXEMPT"),
            line("Poster", "1", "30", INCOME, "SEA"),
            line("Delivery", "1", "8", INCOME, ""),
        ],
    );
    posted(
        &mut studio.app,
        InvoiceKind::Invoice,
        FLORIST,
        "2027-03-11",
        None,
        None,
        vec![
            line("Ribbon", "1", "20", INCOME, "EXEMPT"),
            line("Delivery", "1", "10", INCOME, ""),
        ],
    );
    posted(
        &mut studio.app,
        InvoiceKind::CreditNote,
        BAKERY,
        "2027-03-12",
        None,
        Some(&sale),
        vec![line("Gift card", "1", "15", INCOME, "EXEMPT")],
    );
    let BusinessReportBody::SalesTax(tax) = report(
        &studio.app,
        &query(BusinessReportKind::SalesTaxByJurisdiction),
    )
    .body
    else {
        panic!("expected sales tax");
    };
    let opened: Vec<(UntaxedReason, String, u32)> = tax.groups[0]
        .untaxed
        .iter()
        .map(|row| {
            let mut asked = query(BusinessReportKind::InvoiceJournal);
            asked.untaxed = Some(match &row.reason {
                UntaxedReason::Exemption { reason } => UntaxedRef::Exemption {
                    reason: reason.clone(),
                },
                UntaxedReason::Code { code } => UntaxedRef::Code {
                    code: code.id.clone(),
                },
                UntaxedReason::NoCode => UntaxedRef::NoCode,
            });
            let view = report(&studio.app, &asked);
            assert_eq!(view.untaxed.as_ref(), Some(&row.reason));
            let BusinessReportBody::Journal(journal) = view.body else {
                panic!("expected the journal");
            };
            assert!(journal.by_tax);
            let total = &journal.groups[0].total;
            assert_eq!(total.tax, "0.00");
            // It comes to what the row it was opened from says.
            assert_eq!(
                (&total.net, total.documents),
                (&row.amount, row.documents),
                "{:?}",
                row.reason
            );
            (row.reason.clone(), total.net.clone(), total.documents)
        })
        .collect();
    let figures: Vec<(&str, u32)> = opened
        .iter()
        .map(|(_, net, documents)| (net.as_str(), *documents))
        .collect();
    // For resale, under a code that charges nothing, and under none.
    assert_eq!(figures, [("430.00", 2), ("55.00", 2), ("13.00", 2)]);
    assert!(matches!(
        &opened[1].0,
        UntaxedReason::Code { code } if code.code == "EXEMPT"
    ));

    // The code's own journal has everything under it, whoever it was sold to.
    let mut under = query(BusinessReportKind::InvoiceJournal);
    under.tax_code = Some("EXEMPT".into());
    let all = journal(&studio.app, &under);
    assert_eq!(all.groups[0].total.net, "475.00");

    // A code the book has not got is refused, as elsewhere.
    let mut unknown = query(BusinessReportKind::InvoiceJournal);
    unknown.untaxed = Some(UntaxedRef::Code {
        code: "NOPE".into(),
    });
    let refused = studio.app.business_report_view(&unknown).unwrap_err();
    assert_eq!(refused.code(), "tax.not_found");
}

#[test]
fn tax_by_code_counts_each_codes_lines_once_and_what_is_reclaimed() {
    let studio = studio();
    let BusinessReportBody::TaxByCode(by_code) =
        report(&studio.app, &query(BusinessReportKind::TaxByCode)).body
    else {
        panic!("expected tax by code");
    };
    let group = &by_code.groups[0];
    let rows: Vec<CodeFigures> = group
        .rows
        .iter()
        .map(|row| {
            (
                row.code.as_ref().map(|code| code.code.as_str()),
                row.sales_net.as_str(),
                row.sales_tax.as_str(),
                row.purchases_net.as_str(),
                row.purchases_tax.as_str(),
                row.reclaimed.as_str(),
            )
        })
        .collect();
    assert_eq!(
        rows,
        [
            (Some("EXEMPT"), "400.00", "0.00", "0.00", "0.00", "0.00"),
            (Some("SEA"), "900.00", "93.15", "0.00", "0.00", "0.00"),
            (Some("VAT19"), "100.00", "19.00", "200.00", "38.00", "38.00"),
            (None, "5.00", "0.00", "0.00", "0.00", "0.00"),
        ]
    );
    assert!(group.total.total);
    assert_eq!(
        (
            group.total.sales_net.as_str(),
            group.total.sales_tax.as_str()
        ),
        ("1405.00", "112.15")
    );

    // A code's row is the journal of what was taxed under it.
    let mut under = query(BusinessReportKind::InvoiceJournal);
    under.tax_code = Some("VAT19".into());
    let journal = journal(&studio.app, &under);
    let total = &journal.groups[0].total;
    assert_eq!(
        (total.documents, total.net.as_str(), total.tax.as_str()),
        (2, "300.00", "57.00")
    );
}

#[test]
fn what_is_under_no_tax_code_opens_the_documents_it_adds_up() {
    let mut studio = studio();
    // Bought and sold, given back, and sold to someone exempt: all of it under no code.
    let under_none = |what: &str, amount: &str, account: &str| {
        vec![
            line(what, "1", amount, account, ""),
            line("Poster", "1", "30", account, "VAT19"),
        ]
    };
    let (sale, _) = posted(
        &mut studio.app,
        InvoiceKind::Invoice,
        FLORIST,
        "2027-03-10",
        None,
        None,
        under_none("Delivery", "12", INCOME),
    );
    posted(
        &mut studio.app,
        InvoiceKind::CreditNote,
        FLORIST,
        "2027-03-11",
        None,
        Some(&sale),
        vec![line("Delivery", "1", "4", INCOME, "")],
    );
    posted(
        &mut studio.app,
        InvoiceKind::Bill,
        PAPER,
        "2027-03-12",
        None,
        None,
        under_none("Stamps", "25", COSTS),
    );
    let BusinessReportBody::TaxByCode(by_code) =
        report(&studio.app, &query(BusinessReportKind::TaxByCode)).body
    else {
        panic!("expected tax by code");
    };
    let row = by_code.groups[0]
        .rows
        .iter()
        .find(|row| row.code.is_none())
        .unwrap();
    assert_eq!(
        (row.sales_net.as_str(), row.purchases_net.as_str()),
        ("13.00", "25.00")
    );

    // Its journal, of both sides and of each, comes to what the row says.
    let mut asked = query(BusinessReportKind::InvoiceJournal);
    asked.no_tax_code = true;
    for (side, net, documents) in [
        (None, "38.00", 4),
        (Some(InvoiceSide::Sales), row.sales_net.as_str(), 3),
        (Some(InvoiceSide::Purchases), row.purchases_net.as_str(), 1),
    ] {
        asked.side = side;
        assert!(report(&studio.app, &asked).no_tax_code);
        let listed = journal(&studio.app, &asked);
        assert!(listed.by_tax);
        let total = &listed.groups[0].total;
        assert_eq!(
            (total.net.as_str(), total.tax.as_str(), total.documents),
            (net, "0.00", documents),
            "{side:?}"
        );
    }
    // The sales no tax was charged on leave out what was sold to someone exempt.
    asked.side = None;
    asked.no_tax_code = false;
    asked.untaxed = Some(UntaxedRef::NoCode);
    assert_eq!(journal(&studio.app, &asked).groups[0].total.net, "5.00");
}

#[test]
fn tax_given_back_comes_off_in_its_own_month_at_the_rate_it_was_charged() {
    let mut studio = studio();
    // A town whose rate goes up in February.
    dispatch(
        &mut studio.app,
        Command::SaveTaxRate(SaveTaxRate {
            id: None,
            rate: TaxRateInput {
                code: "ZZ-BAY".into(),
                name: "Bay town (made up)".into(),
                sales_account: "Liabilities:Sales tax payable".into(),
                purchases_account: String::new(),
                active: true,
                values: [("2020-01-01", "10"), ("2027-02-01", "12")]
                    .map(|(from, rate)| TaxRateValueInput {
                        id: None,
                        from: from.into(),
                        rate: rate.into(),
                        source: String::new(),
                    })
                    .into(),
            },
        }),
    )
    .unwrap();
    tax_code(&mut studio.app, "BAY", &["ZZ-BAY"], false);
    let month = |app: &App, from: &str, to: &str| {
        let asked = |report| BusinessReportQuery {
            from: Some(from.into()),
            to: Some(to.into()),
            ..query(report)
        };
        let BusinessReportBody::SalesTax(tax) =
            report(app, &asked(BusinessReportKind::SalesTaxByJurisdiction)).body
        else {
            panic!("expected sales tax");
        };
        let by_place: Vec<(Vec<String>, String, String)> = (tax.groups.into_iter())
            .flat_map(|group| group.jurisdictions)
            .filter(|row| row.rate.code == "ZZ-BAY")
            .map(|row| (row.percents, row.taxable, row.tax))
            .collect();
        let BusinessReportBody::TaxByCode(by_code) =
            report(app, &asked(BusinessReportKind::TaxByCode)).body
        else {
            panic!("expected tax by code");
        };
        let by_code: Vec<(String, String)> = (by_code.groups.into_iter())
            .flat_map(|group| group.rows)
            .filter(|row| row.code.as_ref().is_some_and(|code| code.code == "BAY"))
            .map(|row| (row.sales_net, row.sales_tax))
            .collect();
        (by_place, by_code)
    };
    let january = |app: &App| month(app, "2027-01-01", "2027-01-31");
    let february = |app: &App| month(app, "2027-02-01", "2027-02-28");
    let counted = |net: &str, tax: &str| {
        (
            vec![(vec!["10".to_owned()], net.to_owned(), tax.to_owned())],
            vec![(net.to_owned(), tax.to_owned())],
        )
    };

    let [credited, cancelled] =
        [("2027-01-10", "200"), ("2027-01-12", "300")].map(|(date, price)| {
            posted(
                &mut studio.app,
                InvoiceKind::Invoice,
                BAKERY,
                date,
                None,
                None,
                vec![line("Signs", "1", price, INCOME, "BAY")],
            )
            .0
        });
    let sold = counted("500.00", "50.00");
    assert_eq!(january(&studio.app), sold);
    // One credited and one cancelled in February, after January's tax was filed and the rate had
    // gone up: January stays as it was filed, and February takes off just what January charged.
    posted(
        &mut studio.app,
        InvoiceKind::CreditNote,
        BAKERY,
        "2027-02-05",
        None,
        Some(&credited),
        Vec::new(),
    );
    assert_eq!(january(&studio.app), sold);
    assert_eq!(february(&studio.app), counted("-200.00", "-20.00"));
    dispatch(
        &mut studio.app,
        Command::CancelInvoice(CancelInvoice {
            id: cancelled,
            date: Some("2027-02-08".into()),
        }),
    )
    .unwrap();
    assert_eq!(january(&studio.app), sold);
    assert_eq!(february(&studio.app), counted("-500.00", "-50.00"));
}

#[test]
fn a_jobs_profit_is_what_it_earned_less_what_it_cost() {
    let studio = studio();
    let view = report(
        &studio.app,
        &BusinessReportQuery {
            report: BusinessReportKind::JobProfit,
            today: Some(TODAY.into()),
            ..BusinessReportQuery::default()
        },
    );
    // Every job, whatever it is dated, up to today.
    assert_eq!((view.from.as_deref(), view.to.as_str()), (None, TODAY));
    let BusinessReportBody::JobProfit(profit) = view.body else {
        panic!("expected job profit");
    };
    assert_eq!(profit.rows.len(), 1);
    let row = &profit.rows[0];
    assert_eq!(row.job.as_ref().unwrap().name, "Shop fit-out");
    assert_eq!(
        (row.income.as_str(), row.costs.as_str(), row.margin.as_str()),
        ("1000.00", "200.00", "800.00")
    );
    assert_eq!(profit.other_currencies, 0);

    // The job's row is the journal of its documents.
    let mut for_job = query(BusinessReportKind::InvoiceJournal);
    for_job.job = Some("Shop fit-out".into());
    let journal = journal(&studio.app, &for_job);
    assert_eq!(journal.groups[0].total.documents, 2);
}

#[test]
fn the_journal_lists_every_document_with_what_is_settled_and_open() {
    let studio = studio();
    let journal = journal(&studio.app, &query(BusinessReportKind::InvoiceJournal));
    assert!(!journal.by_tax);
    let group = &journal.groups[0];
    let rows: Vec<(&str, &str, &str, &str)> = group
        .rows
        .iter()
        .map(|row| {
            (
                row.contact.name.as_str(),
                row.total.as_str(),
                row.settled.as_str(),
                row.open.as_str(),
            )
        })
        .collect();
    assert_eq!(
        rows,
        [
            (BAKERY, "1108.50", "610.35", "498.15"),
            (PAPER, "238.00", "238.00", "0.00"),
            (FLORIST, "400.00", "0.00", "400.00"),
            (BAKERY, "-110.35", "-110.35", "0.00"),
            (BAKERY, "119.00", "0.00", "119.00"),
        ]
    );
    let total = &group.total;
    assert_eq!(
        (
            total.documents,
            total.net.as_str(),
            total.tax.as_str(),
            total.total.as_str(),
            total.settled.as_str(),
            total.open.as_str()
        ),
        (5, "1605.00", "150.15", "1755.15", "738.00", "1017.15")
    );
    // As things stood at the end of February, invoice C was not yet issued and the bill paid.
    let mut earlier = query(BusinessReportKind::InvoiceJournal);
    earlier.to = Some("2027-02-28".into());
    let journal = self::journal(&studio.app, &earlier);
    assert_eq!(journal.groups[0].total.documents, 4);
    assert_eq!(journal.groups[0].total.open, "898.15");
}

fn reminders(app: &App, on: &str) -> RemindersView {
    app.reminders_view(&RemindersQuery {
        on: Some(on.into()),
    })
    .unwrap()
}

fn remind(contact: &str, on: &str) -> SendReminder {
    SendReminder {
        contact: contact.into(),
        currency: None,
        on: Some(on.into()),
    }
}

fn last_letter(printer: &StandIn) -> LetterPrint {
    printer.letters.lock().unwrap().last().unwrap().clone()
}

#[test]
fn each_reminder_sent_raises_the_next_one_to_a_final_notice() {
    let mut studio = studio();
    let app = &mut studio.app;

    // Before anything falls due, no one needs reminding.
    assert!(reminders(app, "2027-01-31").due.is_empty());
    assert_eq!(
        code_of(dispatch(
            app,
            Command::SendReminder(remind(BAKERY, "2027-01-31"))
        )),
        "reminder.nothing_overdue"
    );
    // A supplier is never reminded.
    assert_eq!(
        code_of(dispatch(app, Command::SendReminder(remind(PAPER, TODAY)))),
        "reminder.nothing_overdue"
    );

    // Invoice C falls due today, so is not yet overdue; the longest overdue come first.
    let view = reminders(app, TODAY);
    let due: Vec<(&str, u8, Vec<u32>, &str)> = view
        .due
        .iter()
        .map(|due| {
            (
                due.contact.name.as_str(),
                due.level,
                due.items.iter().map(|item| item.days).collect(),
                due.total.as_str(),
            )
        })
        .collect();
    assert_eq!(
        due,
        [
            (BAKERY, 1, vec![50], "498.15"),
            (FLORIST, 1, vec![28], "400.00")
        ]
    );
    assert_eq!(view.due[0].items[0].invoice.id, studio.first);
    assert!(view.sent.is_empty());

    // Seen first, nothing recorded.
    let before = app.content_digest().unwrap();
    let file = app.reminder_letter(&remind(BAKERY, TODAY)).unwrap();
    assert_eq!(file.media_type, "application/pdf");
    assert!(
        file.file_name.ends_with(" 2027-03-31.pdf"),
        "{}",
        file.file_name
    );
    assert_eq!(app.content_digest().unwrap(), before);
    let letter = last_letter(&studio.printer);
    assert_eq!(
        (letter.kind.as_str(), letter.title.as_str()),
        ("reminder", "Payment reminder")
    );
    assert_eq!(letter.paper, "us-letter");
    assert_eq!(letter.rows.len(), 1);
    assert_eq!(letter.rows[0].cells[3], "50");
    assert_eq!(letter.rows[0].cells[4], "498.15");
    assert!(letter.totals[0].value.contains("498.15"));
    // Paid within two weeks of the letter.
    assert!(
        letter.closing[0].contains("498.15") && letter.closing[0].contains("April 14"),
        "{:?}",
        letter.closing
    );

    // Sent: recorded with its letter kept, and the next one due is a second reminder.
    let sent = match dispatch(app, Command::SendReminder(remind(BAKERY, TODAY))).unwrap() {
        CommandResult::ReminderSent(sent) => sent,
        other => panic!("expected a reminder sent, got {other:?}"),
    };
    assert_eq!(sent.level, 1);
    let view = reminders(app, TODAY);
    assert_eq!(view.sent.len(), 1);
    assert_eq!(view.sent[0].letter.as_deref(), Some(sent.copy.as_str()));
    assert_eq!(view.sent[0].items, 1);
    let bakery = &view.due[0];
    assert_eq!(
        (
            bakery.level,
            bakery.last.as_ref().map(|last| last.id.clone())
        ),
        (2, Some(sent.id.clone()))
    );

    // Undoing it asks first, since it has gone out.
    let undo = app.dispatch(Command::Undo);
    assert_eq!(code_of(undo.map(|done| done.result)), "undo.sent");
    app.dispatch(Command::UndoConfirmed).unwrap();
    assert_eq!(app.content_digest().unwrap(), before);
    assert_eq!(reminders(app, TODAY).due[0].level, 1);
    app.dispatch(Command::Redo).unwrap();
    assert_eq!(reminders(app, TODAY).due[0].level, 2);

    // The second says when they were last written to, and a third is the final notice; after
    // it, the final notice is sent again.
    dispatch(app, Command::SendReminder(remind(BAKERY, "2027-04-14"))).unwrap();
    let second = last_letter(&studio.printer);
    assert_eq!(second.kind, "second_reminder");
    assert!(
        second
            .opening
            .iter()
            .any(|paragraph| paragraph.contains("2027") && paragraph.contains("March")),
        "{:?}",
        second.opening
    );
    dispatch(app, Command::SendReminder(remind(BAKERY, "2027-04-28"))).unwrap();
    assert_eq!(last_letter(&studio.printer).kind, "final_notice");
    let view = reminders(app, "2027-05-12");
    let bakery = view
        .due
        .iter()
        .find(|due| due.contact.name == BAKERY)
        .unwrap();
    assert_eq!(bakery.level, 3);
    assert_eq!(view.sent.len(), 3);
    assert_eq!(view.sent[0].level, 3);

    // Once all that was listed is paid, an invoice overdue since starts again at a first
    // reminder.
    payment(
        app,
        BAKERY,
        PaymentKind::Received,
        "2027-05-13",
        "498.15",
        &studio.first_txn,
    );
    payment(
        app,
        BAKERY,
        PaymentKind::Received,
        "2027-05-13",
        "119",
        &studio.third_txn,
    );
    posted(
        app,
        InvoiceKind::Invoice,
        BAKERY,
        "2027-05-01",
        Some("2027-05-05"),
        None,
        vec![line("Menu boards", "1", "100", INCOME, "")],
    );
    let view = reminders(app, "2027-05-14");
    let bakery = view
        .due
        .iter()
        .find(|due| due.contact.name == BAKERY)
        .unwrap();
    assert_eq!((bakery.level, bakery.items.len()), (1, 1));
    assert_eq!((bakery.total.as_str(), bakery.items[0].days), ("100.00", 9));
    assert!(bakery.last.is_none());
}

#[test]
fn a_statement_letter_says_what_the_statement_says() {
    let studio = studio();
    let file = studio
        .app
        .statement_letter(&StatementLetterQuery {
            contact: BAKERY.into(),
            from: Some("2027-02-01".into()),
            to: Some(TODAY.into()),
            today: Some(TODAY.into()),
            ..StatementLetterQuery::default()
        })
        .unwrap();
    assert!(
        file.file_name.ends_with(" 2027-03-31.pdf"),
        "{}",
        file.file_name
    );
    let letter = last_letter(&studio.printer);
    assert_eq!(letter.kind, "statement");
    assert_eq!(letter.title, "Statement of account");
    // The balance brought forward, then each item with the balance after it.
    let rows: Vec<(bool, &str)> = letter
        .rows
        .iter()
        .map(|row| (row.strong, row.cells[4].as_str()))
        .collect();
    assert_eq!(
        rows,
        [
            (true, "1,108.50"),
            (false, "998.15"),
            (false, "498.15"),
            (false, "617.15")
        ]
    );
    assert!(letter.rows[3].cells[1].contains("Invoice"));
    assert!(letter.totals[0].value.contains("617.15"));
    let ageing: Vec<&str> = letter
        .ageing
        .iter()
        .map(|fact| fact.value.as_str())
        .collect();
    assert_eq!(ageing, ["119.00", "0.00", "498.15", "0.00", "0.00"]);
    assert!(
        letter
            .closing
            .iter()
            .any(|paragraph| paragraph.contains("498.15")),
        "{:?}",
        letter.closing
    );

    // A supplier's account this year, paid: the bill and the payment, and nothing owed.
    studio
        .app
        .statement_letter(&StatementLetterQuery {
            contact: PAPER.into(),
            today: Some(TODAY.into()),
            ..StatementLetterQuery::default()
        })
        .unwrap();
    let settled = last_letter(&studio.printer);
    let balances: Vec<&str> = settled
        .rows
        .iter()
        .map(|row| row.cells[4].as_str())
        .collect();
    assert_eq!(balances, ["0.00", "238.00", "0.00"]);
    assert_eq!(
        settled.closing,
        ["Nothing is owed on your account. Thank you."]
    );
    assert!(settled.bank.is_empty());
}

#[test]
fn a_statement_letter_never_calls_more_than_the_balance_past_due() {
    let mut studio = studio();
    // 498.15 of invoice A is past due. An invoice that gives a deposit back has the bakery owe
    // less than that in all, though nothing has been set against anything yet.
    posted(
        &mut studio.app,
        InvoiceKind::Invoice,
        BAKERY,
        "2027-03-20",
        None,
        None,
        vec![line("Deposit given back", "-1", "300", INCOME, "")],
    );
    studio
        .app
        .statement_letter(&StatementLetterQuery {
            contact: BAKERY.into(),
            today: Some(TODAY.into()),
            ..StatementLetterQuery::default()
        })
        .unwrap();
    let letter = last_letter(&studio.printer);
    let last = letter.rows.last().unwrap();
    assert_eq!(
        (last.cells[3].as_str(), last.cells[4].as_str()),
        ("-300.00", "317.15")
    );
    assert_eq!(
        letter.closing[..2],
        [
            "Please pay the balance of USD 317.15.",
            "Of this, USD 317.15 is past due."
        ]
    );
    // How long each part has waited is as it is, with what they can set against it apart.
    let ageing: Vec<&str> = letter
        .ageing
        .iter()
        .map(|fact| fact.value.as_str())
        .collect();
    assert_eq!(
        ageing,
        ["119.00", "0.00", "498.15", "0.00", "0.00", "-300.00"]
    );
}

#[test]
fn a_statement_letter_names_no_day_to_pay_what_comes_to_less_than_nothing() {
    let mut studio = studio();
    // A deposit given back is for the studio to pay, and paper sent back for the mill to. Each
    // document has a due date all the same, but it asks for nothing, so the letter names no day.
    posted(
        &mut studio.app,
        InvoiceKind::Invoice,
        BAKERY,
        "2027-03-20",
        Some("2027-04-19"),
        None,
        vec![line("Deposit given back", "-1", "300", INCOME, "")],
    );
    posted(
        &mut studio.app,
        InvoiceKind::Bill,
        PAPER,
        "2027-03-21",
        Some("2027-04-20"),
        None,
        vec![line("Paper sent back", "-1", "40", COSTS, "")],
    );
    let amounts_and_days = |contact: &str| -> Vec<(String, String)> {
        studio
            .app
            .statement_letter(&StatementLetterQuery {
                contact: contact.into(),
                from: Some("2027-01-01".into()),
                today: Some(TODAY.into()),
                ..StatementLetterQuery::default()
            })
            .unwrap();
        last_letter(&studio.printer).rows[1..]
            .iter()
            .map(|row| (row.cells[3].clone(), row.cells[2].clone()))
            .collect()
    };
    let told = |rows: &[(&str, &str)]| -> Vec<(String, String)> {
        rows.iter()
            .map(|(amount, day)| (amount.to_string(), day.to_string()))
            .collect()
    };
    assert_eq!(
        amounts_and_days(BAKERY),
        told(&[
            ("1,108.50", "February 9, 2027"),
            ("-110.35", ""),
            ("-500.00", ""),
            ("119.00", "March 31, 2027"),
            ("-300.00", ""),
        ])
    );
    assert_eq!(
        amounts_and_days(PAPER),
        told(&[
            ("238.00", "February 19, 2027"),
            ("-238.00", ""),
            ("-40.00", ""),
        ])
    );
}
