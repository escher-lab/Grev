//! Jobs, costs charged on to customers, quotes and repeating invoices, driven the way the
//! interface drives them, with what undo makes of each. Every name and figure here is made up.

use std::sync::atomic::{AtomicU64, Ordering};

use grev_app::api::{
    BusinessDetailsInput, Command, CommandResult, ContactInput, CostToCharge, CostsQuery,
    DocumentFormat, EditSchedule, Frequency, InvoiceKind, InvoiceLineInput, InvoicePage,
    InvoiceRef, InvoiceSide, InvoiceState, InvoicesQuery, IssueInvoice, JobRef, JobTiles,
    JobsQuery, RepeatInvoice, RepeatView, SaveInvoice, SaveJob, SaveTaxCode, SaveTaxRate,
    ScheduleDay, ScheduleEntryKind, ScheduleInput, ScheduleRef, ScheduledDate, ScheduledDates,
    TaxCodeInput, TaxRateInput, TaxRateValueInput, WeekendRule,
};
use grev_app::{App, AppError, Environment, Identity, NewBook};
use grev_domain::ErrorCode;
use jiff::Timestamp;
use uuid::Uuid;

const BAKERY: &str = "Harbor Lane Bakery (made up)";
const CAFE: &str = "Ferry Street Cafe (made up)";
const PAPER: &str = "Northmill Paper (made up)";
const INCOME: &str = "Income:Other income";
const COSTS: &str = "Expenses:Other expenses";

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

/// A made-up studio with two customers and a supplier, and a tax code whose only rate starts
/// in June 2027, so nothing dated before then can be issued with it.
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
    dispatch(
        &mut app,
        Command::SaveTaxRate(SaveTaxRate {
            id: None,
            rate: TaxRateInput {
                code: "LATER".into(),
                name: "A rate from June (made up)".into(),
                sales_account: "Liabilities:Accounts payable".into(),
                purchases_account: String::new(),
                active: true,
                values: vec![TaxRateValueInput {
                    id: None,
                    from: "2027-06-01".into(),
                    rate: "5".into(),
                    source: String::new(),
                }],
            },
        }),
    )
    .unwrap();
    dispatch(
        &mut app,
        Command::SaveTaxCode(SaveTaxCode {
            id: None,
            code: TaxCodeInput {
                code: "LATE".into(),
                name: "Taxed from June (made up)".into(),
                sales: true,
                purchases: true,
                recoverable: false,
                self_assessed: false,
                category: String::new(),
                exemption_code: String::new(),
                exemption_reason: String::new(),
                discount_lowers: false,
                notes: Default::default(),
                active: true,
                rates: vec!["LATER".into()],
            },
        }),
    )
    .unwrap();
    for (name, customer, supplier) in [
        (BAKERY, true, false),
        (CAFE, true, false),
        (PAPER, false, true),
    ] {
        dispatch(
            &mut app,
            Command::CreateContact(contact(name, customer, supplier)),
        )
        .unwrap();
    }
    app
}

fn line(description: &str, quantity: &str, price: &str, account: &str) -> InvoiceLineInput {
    InvoiceLineInput {
        description: description.into(),
        quantity: quantity.into(),
        price: price.into(),
        account: account.into(),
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

fn issue(app: &mut App, id: &str) -> String {
    match dispatch(
        app,
        Command::IssueInvoice(IssueInvoice {
            id: id.into(),
            rate: None,
        }),
    )
    .unwrap()
    {
        CommandResult::InvoiceIssued(issued) => issued.number,
        other => panic!("expected an issue, got {other:?}"),
    }
}

fn enter(app: &mut App, id: &str) -> String {
    match dispatch(
        app,
        Command::PostBill(IssueInvoice {
            id: id.into(),
            rate: None,
        }),
    )
    .unwrap()
    {
        CommandResult::BillPosted(entered) => entered.number,
        other => panic!("expected a bill entered, got {other:?}"),
    }
}

fn page(app: &App, id: &str) -> InvoicePage {
    app.invoice_view(&InvoiceRef { id: id.into() }).unwrap()
}

fn job_input(contact: &str, name: &str, rate: &str) -> SaveJob {
    SaveJob {
        id: None,
        contact: contact.into(),
        number: String::new(),
        name: name.into(),
        reference: String::new(),
        rate: rate.into(),
        notes: String::new(),
        open: true,
    }
}

fn job(app: &mut App, contact: &str, name: &str, rate: &str) -> String {
    match dispatch(app, Command::SaveJob(job_input(contact, name, rate))).unwrap() {
        CommandResult::JobSaved(made) => made.id,
        other => panic!("expected a job, got {other:?}"),
    }
}

fn list(
    app: &App,
    side: InvoiceSide,
    kind: Option<InvoiceKind>,
) -> Vec<(String, String, InvoiceState, bool)> {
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
    .invoices
    .into_iter()
    .map(|invoice| (invoice.number, invoice.date, invoice.state, invoice.overdue))
    .collect()
}

fn monthly(day: u8) -> RepeatView {
    RepeatView {
        every: Frequency::Monthly,
        interval: 1,
        month_day: Some(day),
        weekend: WeekendRule::Keep,
        times: None,
        ends_on: None,
    }
}

fn repeat(app: &mut App, id: &str, issue: bool) -> (String, String) {
    match dispatch(
        app,
        Command::RepeatInvoice(RepeatInvoice {
            id: id.into(),
            starts_on: String::new(),
            repeat: monthly(15),
            issue,
            entry: ScheduleEntryKind::Automatic,
            days_ahead: 0,
            enabled: true,
        }),
    )
    .unwrap()
    {
        CommandResult::InvoiceRepeated(made) => (made.schedule, made.template),
        other => panic!("expected a repeating invoice, got {other:?}"),
    }
}

fn today() -> ScheduleDay {
    ScheduleDay {
        today: Some("2027-01-15".into()),
    }
}

#[test]
fn a_job_is_numbered_and_adds_up_what_it_earned_less_what_it_cost() {
    let mut app = studio();
    let fit_out = job(&mut app, BAKERY, "Shop fit-out", "85");
    let view = app
        .job_view(&JobRef {
            id: fit_out.clone(),
        })
        .unwrap();
    assert_eq!(view.number, "J-0001");
    assert_eq!(view.rate, "85");

    // A line for the job typed with no price takes its rate.
    let mut invoice = draft(
        InvoiceKind::Invoice,
        BAKERY,
        "2027-01-10",
        vec![line("Design work", "10", "", INCOME)],
    );
    invoice.job = "J-0001".into();
    let invoice = save(&mut app, invoice);
    assert_eq!(page(&app, &invoice).lines[0].amount, "850.00");
    assert_eq!(
        page(&app, &invoice).job.map(|link| link.number),
        Some("J-0001".to_owned())
    );
    issue(&mut app, &invoice);

    // A supplier's bill whose line is the job's cost, not charged on.
    let mut materials = line("Shelving", "1", "200", COSTS);
    materials.job = "Shop fit-out".into();
    let bill = save(
        &mut app,
        draft(InvoiceKind::Bill, PAPER, "2027-01-11", vec![materials]),
    );
    enter(&mut app, &bill);

    let view = app
        .job_view(&JobRef {
            id: fit_out.clone(),
        })
        .unwrap();
    assert_eq!(
        (
            view.figures.income.as_str(),
            view.figures.costs.as_str(),
            view.figures.margin.as_str()
        ),
        ("850.00", "200.00", "650.00")
    );
    assert_eq!(view.documents.len(), 2);
    let listed = app
        .jobs_view(&JobsQuery {
            contact: Some(BAKERY.into()),
            closed: false,
            search: String::new(),
        })
        .unwrap();
    assert_eq!(listed.jobs.len(), 1);
    assert_eq!(listed.jobs[0].figures.margin, "650.00");
    // The documents list finds them by the job.
    let of_job = app
        .invoices_view(&InvoicesQuery {
            side: InvoiceSide::Purchases,
            kind: None,
            state: None,
            overdue: false,
            due: false,
            contact: None,
            job: Some("J-0001".into()),
            search: String::new(),
            offset: 0,
            limit: None,
        })
        .unwrap();
    assert_eq!(of_job.invoices.len(), 1);

    // A credit note for the invoice is for its job, even once the job is closed, and comes off
    // what the job earned. Saved again, it keeps the closed job it names.
    let mut closed = job_input(BAKERY, "Shop fit-out", "85");
    closed.id = Some(fit_out.clone());
    closed.open = false;
    dispatch(&mut app, Command::SaveJob(closed)).unwrap();
    let mut credit = draft(InvoiceKind::CreditNote, BAKERY, "2027-01-20", Vec::new());
    credit.credits = Some(invoice.clone());
    let credit = save(&mut app, credit);
    assert_eq!(
        page(&app, &credit).job.map(|link| link.number),
        Some("J-0001".to_owned())
    );
    let mut again = draft(
        InvoiceKind::CreditNote,
        BAKERY,
        "2027-01-20",
        vec![line("Design work", "10", "85", INCOME)],
    );
    again.id = Some(credit.clone());
    again.credits = Some(invoice.clone());
    again.job = "J-0001".into();
    save(&mut app, again);
    issue(&mut app, &credit);
    let view = app.job_view(&JobRef { id: fit_out }).unwrap();
    assert_eq!(
        (view.figures.income.as_str(), view.figures.margin.as_str()),
        ("0.00", "-200.00")
    );
}

#[test]
fn a_closed_job_takes_nothing_new_and_one_in_use_is_not_deleted() {
    let mut app = studio();
    let fit_out = job(&mut app, BAKERY, "Shop fit-out", "");
    let spare = job(&mut app, BAKERY, "Spare", "");
    let cafe = job(&mut app, CAFE, "Cafe menu boards", "");

    assert_eq!(
        code_of(dispatch(
            &mut app,
            Command::SaveJob(job_input(BAKERY, "  ", ""))
        )),
        "job.name_required"
    );
    let mut taken = job_input(BAKERY, "Another", "");
    taken.number = "j-0001".into();
    assert_eq!(
        code_of(dispatch(&mut app, Command::SaveJob(taken))),
        "job.number_taken"
    );
    // A job is for one contact for life.
    let mut moved = job_input(CAFE, "Shop fit-out", "");
    moved.id = Some(fit_out.clone());
    assert_eq!(
        code_of(dispatch(&mut app, Command::SaveJob(moved))),
        "job.contact"
    );
    // An invoice names only its own customer's jobs.
    let mut wrong = draft(
        InvoiceKind::Invoice,
        BAKERY,
        "2027-01-10",
        vec![line("Boards", "1", "40", INCOME)],
    );
    wrong.job = cafe.clone();
    assert_eq!(
        code_of(dispatch(&mut app, Command::SaveInvoice(Box::new(wrong)))),
        "job.contact"
    );

    let mut named = draft(
        InvoiceKind::Invoice,
        BAKERY,
        "2027-01-10",
        vec![line("Measuring up", "1", "60", INCOME)],
    );
    named.job = fit_out.clone();
    let invoice = save(&mut app, named.clone());

    let mut closed = job_input(BAKERY, "Shop fit-out", "");
    closed.id = Some(fit_out.clone());
    closed.open = false;
    dispatch(&mut app, Command::SaveJob(closed)).unwrap();
    // The draft that named it keeps it; nothing new may name it.
    save(
        &mut app,
        SaveInvoice {
            id: Some(invoice.clone()),
            ..named.clone()
        },
    );
    assert_eq!(
        code_of(dispatch(&mut app, Command::SaveInvoice(Box::new(named)))),
        "job.closed"
    );
    assert_eq!(
        code_of(dispatch(
            &mut app,
            Command::DeleteJob(JobRef {
                id: fit_out.clone()
            })
        )),
        "job.in_use"
    );
    assert!(matches!(
        dispatch(&mut app, Command::DeleteJob(JobRef { id: spare })),
        Ok(CommandResult::JobDeleted(_))
    ));
    let open_only = app.jobs_view(&JobsQuery::default()).unwrap();
    assert_eq!(open_only.jobs.len(), 1);
    let every = app
        .jobs_view(&JobsQuery {
            closed: true,
            ..JobsQuery::default()
        })
        .unwrap();
    assert_eq!(every.jobs.len(), 2);
}

#[test]
fn the_jobs_figures_are_of_every_job_however_its_list_is_narrowed() {
    let mut app = studio();
    let fit_out = job(&mut app, BAKERY, "Shop fit-out", "");
    let boards = job(&mut app, CAFE, "Menu boards", "");
    // A cost for each job waits to be charged on, and one for no job.
    for (customer, of_job) in [
        (BAKERY, fit_out.as_str()),
        (CAFE, boards.as_str()),
        (CAFE, ""),
    ] {
        let mut cost = line("Card stock", "1", "20", COSTS);
        cost.charge_to = customer.into();
        cost.job = of_job.into();
        let bill = save(
            &mut app,
            draft(InvoiceKind::Bill, PAPER, "2027-01-05", vec![cost]),
        );
        enter(&mut app, &bill);
    }
    // The cafe's job is closed while its cost still waits.
    let mut closing = job_input(CAFE, "Menu boards", "");
    closing.id = Some(boards);
    closing.open = false;
    dispatch(&mut app, Command::SaveJob(closing)).unwrap();

    // How many are listed, under which figures.
    let shown = |contact: Option<&str>, closed: bool, search: &str| {
        let view = app
            .jobs_view(&JobsQuery {
                contact: contact.map(Into::into),
                closed,
                search: search.into(),
            })
            .unwrap();
        (view.jobs.len(), view.tiles)
    };
    let every = |open: u32, closed: u32, costs_waiting: u32, costs_without_job: u32| JobTiles {
        open,
        closed,
        costs_waiting,
        costs_without_job,
    };
    for (closed, search, found) in [
        (true, "", 2),
        (false, "", 1),
        (true, "boards", 1),
        (false, "boards", 0),
        (true, "nothing of that name", 0),
    ] {
        assert_eq!(
            shown(None, closed, search),
            (found, every(1, 1, 3, 1)),
            "{closed}, {search:?}"
        );
    }
    // A contact says whose jobs these are, so it narrows the figures too, but words do not.
    assert_eq!(shown(Some(CAFE), true, ""), (1, every(0, 1, 2, 1)));
    assert_eq!(shown(Some(CAFE), false, "fit-out"), (0, every(0, 1, 2, 1)));
    assert_eq!(shown(Some(BAKERY), false, ""), (1, every(1, 0, 1, 0)));
}

#[test]
fn a_cost_waits_until_one_invoice_charges_it_on() {
    let mut app = studio();
    let fit_out = job(&mut app, BAKERY, "Shop fit-out", "");
    let mut paper = line("Card stock", "2", "120", COSTS);
    paper.charge_to = BAKERY.into();
    paper.job = fit_out.clone();
    let bill = save(
        &mut app,
        draft(InvoiceKind::Bill, PAPER, "2027-01-05", vec![paper]),
    );
    // Only an entered bill's costs wait.
    let waiting = |app: &App| {
        app.costs_view(&CostsQuery {
            contact: Some(BAKERY.into()),
            job: None,
            currency: None,
        })
        .unwrap()
        .costs
    };
    assert!(waiting(&app).is_empty());
    enter(&mut app, &bill);
    let costs = waiting(&app);
    assert_eq!(costs.len(), 1);
    assert_eq!(costs[0].net, "240.00");
    let cost = costs[0].line.clone();

    // Charged on with a markup, at the bill's quantity, onto the job.
    let mut first = draft(
        InvoiceKind::Invoice,
        BAKERY,
        "2027-01-12",
        vec![line("Design work", "1", "100", INCOME)],
    );
    first.costs = vec![CostToCharge {
        line: cost.clone(),
        markup: "10".into(),
    }];
    let before = app.content_digest().unwrap();
    let invoice = save(&mut app, first.clone());
    let charged = page(&app, &invoice);
    assert_eq!(charged.lines.len(), 2);
    let on = &charged.lines[1];
    assert_eq!(
        (on.quantity.as_str(), on.price.as_str(), on.amount.as_str()),
        ("2", "132", "264.00")
    );
    assert_eq!(
        on.charges.as_ref().map(|link| link.line.clone()),
        Some(cost.clone())
    );
    assert_eq!(
        on.job.as_ref().map(|link| link.id.clone()),
        Some(fit_out.clone())
    );
    assert!(waiting(&app).is_empty());
    assert_eq!(
        page(&app, &bill).lines[0]
            .charged_by
            .as_ref()
            .map(|link| link.id.clone()),
        Some(invoice.clone())
    );
    // Nothing is charged twice.
    assert_eq!(
        code_of(dispatch(
            &mut app,
            Command::SaveInvoice(Box::new(first.clone()))
        )),
        "cost.charged"
    );
    // Undone, the cost waits again; redone, it is charged.
    app.dispatch(Command::Undo).unwrap();
    assert_eq!(app.content_digest().unwrap(), before);
    assert_eq!(waiting(&app).len(), 1);
    app.dispatch(Command::Redo).unwrap();
    assert!(waiting(&app).is_empty());

    // Deleting the draft frees it.
    dispatch(
        &mut app,
        Command::DeleteInvoice(InvoiceRef {
            id: invoice.clone(),
        }),
    )
    .unwrap();
    assert_eq!(waiting(&app).len(), 1);
    let invoice = save(&mut app, first);
    issue(&mut app, &invoice);
    // The bill cannot be taken back while an invoice charges its cost on.
    assert_eq!(
        code_of(dispatch(
            &mut app,
            Command::ReopenBill(InvoiceRef { id: bill.clone() })
        )),
        "bill.charged"
    );

    // Only a bill's or voucher's line is charged on, and only to a customer.
    let mut sales_line = line("Boards", "1", "40", INCOME);
    sales_line.charge_to = BAKERY.into();
    assert_eq!(
        code_of(dispatch(
            &mut app,
            Command::SaveInvoice(Box::new(draft(
                InvoiceKind::Invoice,
                CAFE,
                "2027-01-12",
                vec![sales_line]
            )))
        )),
        "invoice.line"
    );
    let mut to_supplier = line("Ink", "1", "15", COSTS);
    to_supplier.charge_to = PAPER.into();
    assert_eq!(
        code_of(dispatch(
            &mut app,
            Command::SaveInvoice(Box::new(draft(
                InvoiceKind::Bill,
                PAPER,
                "2027-01-12",
                vec![to_supplier]
            )))
        )),
        "invoice.line"
    );
    // Another customer's invoice cannot charge a cost waiting for the bakery.
    let mut other = line("Ink", "1", "15", COSTS);
    other.charge_to = BAKERY.into();
    let second = save(
        &mut app,
        draft(InvoiceKind::Bill, PAPER, "2027-01-13", vec![other]),
    );
    enter(&mut app, &second);
    let ink = waiting(&app)[0].line.clone();
    let mut cafe = draft(InvoiceKind::Invoice, CAFE, "2027-01-14", Vec::new());
    cafe.costs = vec![CostToCharge {
        line: ink,
        markup: String::new(),
    }];
    assert_eq!(
        code_of(dispatch(&mut app, Command::SaveInvoice(Box::new(cafe)))),
        "invoice.line"
    );
}

#[test]
fn a_cost_given_back_is_charged_on_as_one_fewer_never_at_a_price_below_nothing() {
    let mut app = studio();
    // Frames bought at prices with their tax of 5% in them, and one sent back.
    let to_charge = |description: &str, quantity: &str| InvoiceLineInput {
        tax_code: "LATE".into(),
        charge_to: BAKERY.into(),
        ..line(description, quantity, "105", COSTS)
    };
    let mut bought = draft(
        InvoiceKind::Bill,
        PAPER,
        "2027-06-05",
        vec![to_charge("Frames", "3"), to_charge("Frame sent back", "-1")],
    );
    bought.prices_include_tax = Some(true);
    let bill = save(&mut app, bought);
    enter(&mut app, &bill);
    let costs = app
        .costs_view(&CostsQuery {
            contact: Some(BAKERY.into()),
            job: None,
            currency: None,
        })
        .unwrap()
        .costs;
    assert_eq!(
        costs
            .iter()
            .map(|cost| cost.net.as_str())
            .collect::<Vec<_>>(),
        ["300.00", "-100.00"]
    );

    let mut request = draft(InvoiceKind::Invoice, BAKERY, "2027-06-12", Vec::new());
    request.costs = costs
        .into_iter()
        .map(|cost| CostToCharge {
            line: cost.line,
            markup: "10".into(),
        })
        .collect();
    let invoice = save(&mut app, request);
    let charged = page(&app, &invoice).lines;
    assert_eq!(
        charged
            .iter()
            .map(|line| [&line.quantity, &line.price, &line.amount].map(String::as_str))
            .collect::<Vec<_>>(),
        [["1", "330", "330.00"], ["-1", "110", "-110.00"]]
    );

    // So the draft can be saved again as the editor sends it back, which takes no price below
    // nothing, and neither does an e-invoice.
    let mut again = draft(
        InvoiceKind::Invoice,
        BAKERY,
        "2027-06-12",
        charged
            .iter()
            .map(|one| InvoiceLineInput {
                id: Some(one.id.clone()),
                charges: one.charges.as_ref().map(|link| link.line.clone()),
                ..line(&one.description, &one.quantity, &one.price, COSTS)
            })
            .collect(),
    );
    again.id = Some(invoice.clone());
    save(&mut app, again);
    assert_eq!(page(&app, &invoice).lines, charged);
}

#[test]
fn a_quote_is_numbered_posts_nothing_and_becomes_one_invoice_once_accepted() {
    let mut app = studio();
    let mut quoted = draft(
        InvoiceKind::Quote,
        BAKERY,
        "2027-01-10",
        vec![line("Shop sign", "1", "500", INCOME)],
    );
    quoted.due_date = Some("2027-02-15".into());
    let quote = save(&mut app, quoted.clone());
    assert_eq!(
        code_of(dispatch(
            &mut app,
            Command::AcceptQuote(InvoiceRef { id: quote.clone() })
        )),
        "quote.not_open"
    );
    let before = app.content_digest().unwrap();
    let number = match dispatch(
        &mut app,
        Command::IssueQuote(InvoiceRef { id: quote.clone() }),
    )
    .unwrap()
    {
        CommandResult::QuoteIssued(issued) => issued.number,
        other => panic!("expected a quote issued, got {other:?}"),
    };
    assert_eq!(number, "Q-2027-0001");
    let issued = page(&app, &quote);
    assert_eq!(issued.state, InvoiceState::Issued);
    assert_eq!(issued.transaction, None);
    assert_eq!(issued.total, "500.00");
    assert_eq!(issued.due_date.as_deref(), Some("2027-02-15"));
    assert!(!issued.expired);
    app.dispatch(Command::Undo).unwrap();
    assert_eq!(app.content_digest().unwrap(), before);
    app.dispatch(Command::Redo).unwrap();

    // Only an accepted quote becomes an invoice.
    assert_eq!(
        code_of(dispatch(
            &mut app,
            Command::QuoteToInvoice(InvoiceRef { id: quote.clone() })
        )),
        "quote.not_open"
    );
    dispatch(
        &mut app,
        Command::AcceptQuote(InvoiceRef { id: quote.clone() }),
    )
    .unwrap();
    assert_eq!(page(&app, &quote).state, InvoiceState::Accepted);
    let invoice = match dispatch(
        &mut app,
        Command::QuoteToInvoice(InvoiceRef { id: quote.clone() }),
    )
    .unwrap()
    {
        CommandResult::QuoteConverted(made) => made.id,
        other => panic!("expected an invoice, got {other:?}"),
    };
    let made = page(&app, &invoice);
    assert_eq!(
        (made.kind, made.state),
        (InvoiceKind::Invoice, InvoiceState::Draft)
    );
    assert_eq!(made.quote.map(|link| link.number), Some(number.clone()));
    assert_eq!(made.total, "500.00");
    assert_eq!(page(&app, &quote).invoiced_by.len(), 1);
    // One invoice at a time: deleting the draft lets another be made.
    assert_eq!(
        code_of(dispatch(
            &mut app,
            Command::QuoteToInvoice(InvoiceRef { id: quote.clone() })
        )),
        "quote.not_open"
    );
    dispatch(&mut app, Command::DeleteInvoice(InvoiceRef { id: invoice })).unwrap();
    assert!(matches!(
        dispatch(
            &mut app,
            Command::QuoteToInvoice(InvoiceRef { id: quote.clone() })
        ),
        Ok(CommandResult::QuoteConverted(_))
    ));

    // A declined quote is done with; one past its date has expired.
    let mut lapsed = quoted.clone();
    lapsed.due_date = Some("2027-01-12".into());
    let lapsed = save(&mut app, lapsed);
    dispatch(
        &mut app,
        Command::IssueInvoice(IssueInvoice {
            id: lapsed.clone(),
            rate: None,
        }),
    )
    .unwrap();
    assert!(page(&app, &lapsed).expired);
    let declined = save(&mut app, quoted.clone());
    dispatch(
        &mut app,
        Command::IssueQuote(InvoiceRef {
            id: declined.clone(),
        }),
    )
    .unwrap();
    dispatch(
        &mut app,
        Command::DeclineQuote(InvoiceRef {
            id: declined.clone(),
        }),
    )
    .unwrap();
    assert_eq!(
        code_of(dispatch(
            &mut app,
            Command::QuoteToInvoice(InvoiceRef { id: declined })
        )),
        "quote.not_open"
    );
    let quotes = list(&app, InvoiceSide::Sales, Some(InvoiceKind::Quote));
    assert_eq!(quotes.len(), 3);
    assert!(
        quotes
            .iter()
            .any(|(number, _, _, expired)| number == "Q-2027-0002" && *expired)
    );
    // A quote owes nothing: the sales tiles count only invoices.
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
    assert_eq!(sales.tiles.open, "0.00");

    // The quotes' own figures: the accepted one is already invoiced, the lapsed one expired,
    // and the declined one is done with.
    let quote_tiles = |app: &App| {
        app.invoices_view(&InvoicesQuery {
            side: InvoiceSide::Sales,
            kind: Some(InvoiceKind::Quote),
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
    let tiles = quote_tiles(&app);
    assert_eq!((tiles.waiting.as_str(), tiles.waiting_count), ("0.00", 0));
    assert_eq!(
        (tiles.to_invoice.as_str(), tiles.to_invoice_count),
        ("0.00", 0)
    );
    assert_eq!((tiles.expired_count, tiles.drafts), (1, 0));
    // A new one waits for its answer as a draft, then once issued, then once accepted waits to
    // be invoiced.
    let open = save(&mut app, quoted);
    assert_eq!(quote_tiles(&app).drafts, 1);
    dispatch(
        &mut app,
        Command::IssueQuote(InvoiceRef { id: open.clone() }),
    )
    .unwrap();
    let tiles = quote_tiles(&app);
    assert_eq!((tiles.waiting.as_str(), tiles.waiting_count), ("500.00", 1));
    dispatch(&mut app, Command::AcceptQuote(InvoiceRef { id: open })).unwrap();
    let tiles = quote_tiles(&app);
    assert_eq!((tiles.waiting.as_str(), tiles.waiting_count), ("0.00", 0));
    assert_eq!(
        (tiles.to_invoice.as_str(), tiles.to_invoice_count),
        ("500.00", 1)
    );
}

#[test]
fn an_invoice_repeats_from_a_template_that_its_schedule_issues() {
    let mut app = studio();
    let first = save(
        &mut app,
        draft(
            InvoiceKind::Invoice,
            BAKERY,
            "2026-11-15",
            vec![line("Monthly retainer", "1", "300", INCOME)],
        ),
    );
    assert_eq!(issue(&mut app, &first), "INV-2026-0001");
    let (schedule, template) = repeat(&mut app, &first, true);
    let kept = page(&app, &template);
    assert_eq!(
        (kept.kind, kept.state),
        (InvoiceKind::Template, InvoiceState::Draft)
    );
    assert!(kept.repeat_issues);
    let view = kept.schedule.expect("a template shows its schedule");
    assert_eq!(view.id, schedule);
    assert_eq!(view.starts_on, "2026-12-15");
    assert_eq!(view.amount, "300.00");
    assert_eq!(
        view.invoice
            .map(|invoice| (invoice.contact_name, invoice.issues)),
        Some((BAKERY.to_owned(), true))
    );
    // A template is not among the documents.
    assert_eq!(list(&app, InvoiceSide::Sales, None).len(), 1);

    let before = app.content_digest().unwrap();
    let entered = dispatch(&mut app, Command::EnterDueSchedules(today())).unwrap();
    let CommandResult::DueSchedulesEntered(entered) = entered else {
        panic!("expected dates entered, got {entered:?}");
    };
    assert_eq!((entered.count, entered.invoices, entered.drafts), (2, 2, 0));
    let mut numbers: Vec<(String, String)> = list(&app, InvoiceSide::Sales, None)
        .into_iter()
        .map(|(number, date, _, _)| (number, date))
        .collect();
    numbers.sort();
    assert_eq!(
        numbers,
        vec![
            ("INV-2026-0001".to_owned(), "2026-11-15".to_owned()),
            ("INV-2026-0002".to_owned(), "2026-12-15".to_owned()),
            ("INV-2027-0001".to_owned(), "2027-01-15".to_owned()),
        ]
    );
    // One undo takes back both invoices and moves the schedule back.
    app.dispatch(Command::Undo).unwrap();
    assert_eq!(app.content_digest().unwrap(), before);
    app.dispatch(Command::Redo).unwrap();
    assert_eq!(list(&app, InvoiceSide::Sales, None).len(), 3);

    // Its amounts come from the template, never typed.
    assert_eq!(
        code_of(dispatch(
            &mut app,
            Command::EnterScheduled(ScheduledDates {
                items: vec![ScheduledDate {
                    schedule: schedule.clone(),
                    date: "2027-02-15".into(),
                    amounts: Some(vec!["300".into(), "-300".into()]),
                }],
            })
        )),
        "schedule.amounts"
    );
    // The template's lines can change: the next invoice takes the new price.
    let mut changed = draft(
        InvoiceKind::Template,
        BAKERY,
        "2026-12-15",
        vec![line("Monthly retainer", "1", "320", INCOME)],
    );
    changed.id = Some(template.clone());
    save(&mut app, changed);
    let entered = dispatch(
        &mut app,
        Command::EnterScheduled(ScheduledDates {
            items: vec![ScheduledDate {
                schedule: schedule.clone(),
                date: "2027-02-15".into(),
                amounts: None,
            }],
        }),
    )
    .unwrap();
    assert!(matches!(
        entered,
        CommandResult::ScheduledEntered(ref entered) if entered.invoices == 1
    ));
    let february = app
        .invoices_view(&InvoicesQuery {
            side: InvoiceSide::Sales,
            kind: None,
            state: None,
            overdue: false,
            due: false,
            contact: None,
            job: None,
            search: "INV-2027-0002".into(),
            offset: 0,
            limit: None,
        })
        .unwrap();
    assert_eq!(february.invoices[0].total, "320.00");

    // Its timing changes as any schedule's does, with no splits.
    dispatch(
        &mut app,
        Command::EditSchedule(EditSchedule {
            id: schedule.clone(),
            schedule: ScheduleInput {
                description: String::new(),
                number: None,
                notes: None,
                currency: None,
                splits: Vec::new(),
                starts_on: "2026-12-15".into(),
                repeat: monthly(15),
                entry: ScheduleEntryKind::Ask,
                days_ahead: 3,
                enabled: true,
            },
        }),
    )
    .unwrap();
    let schedules = app.schedules_view(&today()).unwrap();
    let edited = schedules
        .schedules
        .iter()
        .find(|one| one.id == schedule)
        .unwrap();
    assert_eq!((edited.days_ahead, edited.done), (3, 3));

    // Deleted, the schedule takes its template with it; the invoices it made stay.
    dispatch(
        &mut app,
        Command::DeleteSchedule(ScheduleRef {
            id: schedule.clone(),
        }),
    )
    .unwrap();
    assert!(app.invoice_view(&InvoiceRef { id: template }).is_err());
    assert_eq!(list(&app, InvoiceSide::Sales, None).len(), 4);
}

#[test]
fn a_repeating_invoice_that_cannot_be_issued_is_left_as_a_draft() {
    let mut app = studio();
    // Taxed under a code with no rate until June: it cannot be issued in January.
    let mut taxed = line("Window cleaning", "1", "80", INCOME);
    taxed.tax_code = "LATE".into();
    let source = save(
        &mut app,
        draft(InvoiceKind::Invoice, CAFE, "2026-12-15", vec![taxed]),
    );
    repeat(&mut app, &source, true);
    // And one asked to be left as a draft each time.
    let plain = save(
        &mut app,
        draft(
            InvoiceKind::Invoice,
            BAKERY,
            "2026-12-15",
            vec![line("Bread delivery", "1", "45", INCOME)],
        ),
    );
    repeat(&mut app, &plain, false);
    let entered = dispatch(&mut app, Command::EnterDueSchedules(today())).unwrap();
    let CommandResult::DueSchedulesEntered(entered) = entered else {
        panic!("expected dates entered, got {entered:?}");
    };
    assert_eq!((entered.count, entered.invoices, entered.drafts), (2, 0, 2));
    let drafts: Vec<String> = list(&app, InvoiceSide::Sales, Some(InvoiceKind::Invoice))
        .into_iter()
        .filter(|(_, date, state, _)| date == "2027-01-15" && *state == InvoiceState::Draft)
        .map(|(_, date, _, _)| date)
        .collect();
    assert_eq!(drafts.len(), 2);

    // Only an invoice repeats.
    let bill = save(
        &mut app,
        draft(
            InvoiceKind::Bill,
            PAPER,
            "2027-01-02",
            vec![line("Paper", "1", "10", COSTS)],
        ),
    );
    assert_eq!(
        code_of(dispatch(
            &mut app,
            Command::RepeatInvoice(RepeatInvoice {
                id: bill,
                starts_on: String::new(),
                repeat: monthly(2),
                issue: true,
                entry: ScheduleEntryKind::Automatic,
                days_ahead: 0,
                enabled: true,
            })
        )),
        "invoice.kind"
    );
    // A template is made only by repeating an invoice.
    assert_eq!(
        code_of(dispatch(
            &mut app,
            Command::SaveInvoice(Box::new(draft(
                InvoiceKind::Template,
                BAKERY,
                "2027-01-02",
                vec![line("Bread", "1", "10", INCOME)]
            )))
        )),
        "invoice.kind"
    );
}

/// Runs a command, then undoes and redoes it: each step must give back exactly the book it
/// should, and the book must stay healthy.
fn round_trip(app: &mut App, command: Command) -> CommandResult {
    let before = app.content_digest().unwrap();
    let result = dispatch(app, command).unwrap();
    let after = app.content_digest().unwrap();
    assert_ne!(before, after, "{result:?} changed nothing");
    app.dispatch(Command::Undo).unwrap();
    assert_eq!(app.content_digest().unwrap(), before, "undoing {result:?}");
    app.dispatch(Command::Redo).unwrap();
    assert_eq!(app.content_digest().unwrap(), after, "redoing {result:?}");
    let report = app.verify_view().unwrap();
    assert!(report.healthy, "after {result:?}: {:?}", report.problems);
    result
}

#[test]
fn every_new_command_is_undone_and_redone_exactly() {
    let mut app = studio();
    let CommandResult::JobSaved(made) = round_trip(
        &mut app,
        Command::SaveJob(job_input(BAKERY, "Shop fit-out", "85")),
    ) else {
        panic!("expected a job");
    };
    let mut closed = job_input(BAKERY, "Shop fit-out", "90");
    closed.id = Some(made.id.clone());
    closed.open = false;
    round_trip(&mut app, Command::SaveJob(closed));
    let spare = job(&mut app, BAKERY, "Spare", "");
    round_trip(&mut app, Command::DeleteJob(JobRef { id: spare }));

    let quote = save(
        &mut app,
        draft(
            InvoiceKind::Quote,
            BAKERY,
            "2027-01-10",
            vec![line("Shop sign", "1", "500", INCOME)],
        ),
    );
    round_trip(
        &mut app,
        Command::IssueQuote(InvoiceRef { id: quote.clone() }),
    );
    round_trip(
        &mut app,
        Command::AcceptQuote(InvoiceRef { id: quote.clone() }),
    );
    let CommandResult::QuoteConverted(invoice) = round_trip(
        &mut app,
        Command::QuoteToInvoice(InvoiceRef { id: quote.clone() }),
    ) else {
        panic!("expected an invoice");
    };
    round_trip(
        &mut app,
        Command::IssueInvoice(IssueInvoice {
            id: invoice.id.clone(),
            rate: None,
        }),
    );
    let other = save(
        &mut app,
        draft(
            InvoiceKind::Quote,
            CAFE,
            "2027-01-11",
            vec![line("Menu boards", "2", "75", INCOME)],
        ),
    );
    dispatch(
        &mut app,
        Command::IssueQuote(InvoiceRef { id: other.clone() }),
    )
    .unwrap();
    round_trip(&mut app, Command::DeclineQuote(InvoiceRef { id: other }));

    let CommandResult::InvoiceRepeated(repeated) = round_trip(
        &mut app,
        Command::RepeatInvoice(RepeatInvoice {
            id: invoice.id,
            starts_on: String::new(),
            repeat: monthly(10),
            issue: true,
            entry: ScheduleEntryKind::Automatic,
            days_ahead: 0,
            enabled: true,
        }),
    ) else {
        panic!("expected a repeating invoice");
    };
    // Changing how the template repeats, then its dates entered, then the schedule deleted.
    round_trip(
        &mut app,
        Command::RepeatInvoice(RepeatInvoice {
            id: repeated.template.clone(),
            starts_on: "2026-12-10".into(),
            repeat: monthly(10),
            issue: false,
            entry: ScheduleEntryKind::Automatic,
            days_ahead: 0,
            enabled: true,
        }),
    );
    round_trip(&mut app, Command::EnterDueSchedules(today()));
    round_trip(
        &mut app,
        Command::DeleteSchedule(ScheduleRef {
            id: repeated.schedule,
        }),
    );
}
