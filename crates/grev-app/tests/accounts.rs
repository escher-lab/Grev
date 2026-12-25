//! Accounts managed the way the interface manages them: added with what they hold already,
//! changed, moved, closed, reopened and deleted, what uses one, and what a new book starts with.
//! Every name and figure here is made up.

use std::sync::atomic::{AtomicU64, Ordering};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use grev_app::api::{
    AccountInvestingInput, AccountKind, AccountNamed, AccountRole, AccountTax, AccountUse,
    AccountUsesView, AccountView, BudgetInput, BudgetPeriodKind, BusinessDetailsInput,
    ChooseForLine, Command, CommandResult, ContactInput, CostBasis, CreateAccount, DayRateQuery,
    DocumentFormat, EditAccount, EditContact, EditRule, EditSchedule, EditTransaction,
    ExploreQuery, FinishReconciliation, Frequency, ImportStatement, InboxQuery, InboxShow,
    InvestmentSettingsInput, InvoiceKind, InvoiceLineInput, IssueInvoice, MoveAccount, NameTerm,
    NewSplit, OpeningBalance, PostTransaction, RegisterQuery, RepeatView, ReportQuery, RuleInput,
    SaveInvoice, SaveReport, SaveTaxRate, SavedDefinition, ScheduleEntryKind, ScheduleInput,
    ScheduleSplitInput, SecurityInput, SetBudgetAmounts, SetPrice, StatementFile, StatementReading,
    TaxRateInput, TaxRateValueInput, TaxRules, WeekendRule,
};
use grev_app::{App, AppError, Environment, Identity, NewBook, known_charts};
use grev_domain::ErrorCode;
use jiff::Timestamp;
use jiff::tz::TimeZone;
use uuid::Uuid;

const OPENING: &str = "Equity:Opening balances";

/// The clock reads mid-January 2027.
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

    fn time_zone(&self) -> TimeZone {
        TimeZone::UTC
    }
}

fn new_book(chart: Option<&str>) -> Result<App, AppError> {
    let new = NewBook {
        name: "Household".into(),
        currency: "USD".into(),
        chart: chart.map(Into::into),
    };
    let identity = Identity {
        device_id: "device-a".into(),
        actor: "tester".into(),
    };
    App::in_memory(&new, identity, Box::<TestEnvironment>::default())
}

fn book() -> App {
    new_book(Some("household")).unwrap()
}

/// Runs a command, and has it undone and done again to see that the book goes back and forth
/// exactly.
fn run(app: &mut App, command: Command) -> Result<CommandResult, AppError> {
    let before = app.content_digest().unwrap();
    let outcome = app.dispatch(command)?;
    let after = app.content_digest().unwrap();
    if outcome.change_set.is_none() {
        assert_eq!(
            before, after,
            "{:?} said it changed nothing",
            outcome.result
        );
        return Ok(outcome.result);
    }
    assert_ne!(before, after, "{:?}", outcome.result);
    app.dispatch(Command::Undo).unwrap();
    assert_eq!(
        app.content_digest().unwrap(),
        before,
        "undoing {:?}",
        outcome.result
    );
    app.dispatch(Command::Redo).unwrap();
    assert_eq!(
        app.content_digest().unwrap(),
        after,
        "redoing {:?}",
        outcome.result
    );
    Ok(outcome.result)
}

/// A command that is refused, and so changes nothing.
fn refused(app: &mut App, command: Command) -> AppError {
    let before = app.content_digest().unwrap();
    let error = match app.dispatch(command) {
        Ok(outcome) => panic!("expected a refusal, got {:?}", outcome.result),
        Err(error) => error,
    };
    assert_eq!(app.content_digest().unwrap(), before);
    error
}

fn code(app: &mut App, command: Command) -> &'static str {
    refused(app, command).code()
}

/// One of the particulars an error carries.
fn detail(error: &AppError, name: &str) -> String {
    error
        .report()
        .details
        .remove(name)
        .unwrap_or_else(|| panic!("{error:?} says nothing of {name}"))
}

fn adding(name: &str, parent: &str) -> CreateAccount {
    CreateAccount {
        name: name.into(),
        parent: (!parent.is_empty()).then(|| parent.into()),
        ..CreateAccount::default()
    }
}

fn add(app: &mut App, name: &str, parent: &str) {
    run(app, Command::CreateAccount(adding(name, parent))).unwrap();
}

fn opening(amount: &str, rate: Option<&str>) -> Option<OpeningBalance> {
    Some(OpeningBalance {
        amount: amount.into(),
        date: "2026-12-31".into(),
        rate: rate.map(Into::into),
    })
}

fn editing(account: &str) -> EditAccount {
    EditAccount {
        account: account.into(),
        ..EditAccount::default()
    }
}

fn renamed(account: &str, name: &str) -> Command {
    Command::EditAccount(EditAccount {
        name: Some(name.into()),
        ..editing(account)
    })
}

fn moved(account: &str, parent: Option<&str>, position: Option<u32>) -> Command {
    Command::MoveAccount(MoveAccount {
        account: account.into(),
        parent: parent.map(Into::into),
        position,
    })
}

fn named(account: &str) -> AccountNamed {
    AccountNamed {
        account: account.into(),
    }
}

fn close(account: &str) -> Command {
    Command::CloseAccount(named(account))
}

fn reopen(account: &str) -> Command {
    Command::ReopenAccount(named(account))
}

fn delete(account: &str) -> Command {
    Command::DeleteAccount(named(account))
}

fn found(app: &App, path: &str) -> Option<AccountView> {
    app.accounts_view()
        .unwrap()
        .accounts
        .into_iter()
        .find(|account| account.path == path)
}

fn account(app: &App, path: &str) -> AccountView {
    found(app, path).unwrap_or_else(|| panic!("no account at `{path}`"))
}

/// The accounts straight inside one, in their order.
fn inside(app: &App, parent: &str) -> Vec<String> {
    let parent = account(app, parent).id;
    app.accounts_view()
        .unwrap()
        .accounts
        .into_iter()
        .filter(|account| account.parent_id.as_deref() == Some(parent.as_str()))
        .map(|account| account.name)
        .collect()
}

fn uses(app: &App, account: &str) -> AccountUsesView {
    app.account_uses_view(&named(account)).unwrap()
}

/// Kinds of use, each with how many.
type Counted = Vec<(AccountUse, u32)>;

/// What uses an account, and what keeps it open.
fn used_and_kept(app: &App, account: &str) -> (Counted, Counted) {
    let view = uses(app, account);
    let counted = |uses: Vec<grev_app::api::AccountUseCount>| {
        uses.into_iter()
            .map(|counted| (counted.kind, counted.count))
            .collect()
    };
    (counted(view.uses), counted(view.blocks))
}

fn split(account: &str, quantity: &str) -> NewSplit {
    NewSplit {
        id: None,
        account: account.into(),
        quantity: quantity.into(),
        value: None,
        memo: None,
        action: None,
    }
}

fn transfer(from: &str, to: &str, amount: &str) -> Command {
    Command::PostTransaction(PostTransaction {
        contact: None,
        date: "2027-01-04".into(),
        description: "Moved".into(),
        number: None,
        currency: None,
        notes: None,
        splits: vec![split(to, amount), split(from, &format!("-{amount}"))],
    })
}

/// An account's register: each row's date, description and amount.
fn rows(app: &App, account: &str) -> Vec<(String, String, String)> {
    app.register_view(&RegisterQuery {
        account: account.into(),
        limit: 100,
        ..RegisterQuery::default()
    })
    .unwrap()
    .rows
    .into_iter()
    .map(|row| (row.date, row.description, row.amount))
    .collect()
}

fn healthy(app: &App) {
    let verified = app.verify_view().unwrap();
    assert!(verified.healthy, "{:?}", verified.problems);
}

fn rule(account: &str, from: Option<&str>, enabled: bool) -> RuleInput {
    RuleInput {
        name: String::new(),
        condition: "cafe".into(),
        from_account: from.map(Into::into),
        account: account.into(),
        description: None,
        enabled,
    }
}

fn schedule(to: &str, enabled: bool) -> ScheduleInput {
    let split = |account: &str, amount: &str| ScheduleSplitInput {
        id: None,
        account: account.into(),
        amount: amount.into(),
        memo: None,
    };
    ScheduleInput {
        description: "Every month".into(),
        number: None,
        notes: None,
        currency: None,
        splits: vec![split(to, "25.00"), split("Assets:Checking", "-25.00")],
        starts_on: "2027-02-01".into(),
        repeat: RepeatView {
            every: Frequency::Monthly,
            interval: 1,
            month_day: Some(1),
            weekend: WeekendRule::Keep,
            times: None,
            ends_on: None,
        },
        entry: ScheduleEntryKind::Ask,
        days_ahead: 0,
        enabled,
    }
}

fn contact(name: &str, income: &str, active: bool) -> ContactInput {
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
        currency: String::new(),
        terms: String::new(),
        tax_code: String::new(),
        exempt_reason: String::new(),
        exempt_certificate: String::new(),
        exempt_until: String::new(),
        income_account: income.into(),
        expense_account: String::new(),
        card_account: String::new(),
        prices_include_tax: false,
        discount: String::new(),
        credit_limit: String::new(),
        language: String::new(),
        document_format: DocumentFormat::Pdf,
        notes: String::new(),
        active,
    }
}

fn tax_rate(id: Option<String>, sales: &str, active: bool) -> Command {
    Command::SaveTaxRate(SaveTaxRate {
        id,
        rate: TaxRateInput {
            code: "TOWN".into(),
            name: "The town's (made up)".into(),
            sales_account: sales.into(),
            purchases_account: String::new(),
            active,
            values: vec![TaxRateValueInput {
                id: None,
                from: "2020-01-01".into(),
                rate: "5".into(),
                source: String::new(),
            }],
        },
    })
}

fn business() -> BusinessDetailsInput {
    BusinessDetailsInput {
        name: "Harbor Lane Studio (made up)".into(),
        receivable: "Assets:Accounts receivable".into(),
        payable: "Liabilities:Accounts payable".into(),
        ..BusinessDetailsInput::default()
    }
}

fn draft(kind: InvoiceKind, contact: &str, account: &str) -> Command {
    Command::SaveInvoice(Box::new(SaveInvoice {
        id: None,
        kind,
        contact: contact.into(),
        date: Some("2027-01-10".into()),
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
        lines: vec![InvoiceLineInput {
            description: "Design work".into(),
            price: "120.00".into(),
            account: account.into(),
            ..InvoiceLineInput::default()
        }],
        job: String::new(),
        costs: Vec::new(),
    }))
}

fn made(result: CommandResult) -> String {
    match result {
        CommandResult::AccountCreated(made)
        | CommandResult::AccountEdited(made)
        | CommandResult::AccountMoved(made)
        | CommandResult::TransactionPosted(made)
        | CommandResult::RuleCreated(made)
        | CommandResult::ScheduleCreated(made)
        | CommandResult::BudgetCreated(made)
        | CommandResult::ContactCreated(made)
        | CommandResult::TaxRateSaved(made)
        | CommandResult::InvoiceSaved(made) => made.id,
        other => panic!("nothing with an id was made: {other:?}"),
    }
}

// ---------------------------------------------------------------------------------------
// Adding an account
// ---------------------------------------------------------------------------------------

#[test]
fn an_account_is_added_with_everything_said_of_it_in_the_place_asked_for() {
    let mut app = book();
    run(
        &mut app,
        Command::CreateAccount(CreateAccount {
            code: Some(" 1150 ".into()),
            description: Some("  For the roof ".into()),
            notes: Some("Two months' pay\nis the aim".into()),
            position: Some(1),
            ..adding("Emergency fund", "Assets")
        }),
    )
    .unwrap();

    assert_eq!(
        inside(&app, "Assets"),
        ["Checking", "Emergency fund", "Savings", "Cash"]
    );
    let made = account(&app, "Assets:Emergency fund");
    assert_eq!(made.kind, AccountKind::Asset);
    assert_eq!(made.code.as_deref(), Some("1150"));
    assert!(made.listed && !made.hidden && !made.placeholder);
    let view = uses(&app, "Emergency fund");
    assert_eq!(view.path, "Assets:Emergency fund");
    assert_eq!(view.description, "For the roof");
    assert_eq!(view.notes, "Two months' pay\nis the aim");
    assert_eq!((view.fixed, view.can_group), (false, true));

    // Left out, its place is the last; past the last, it is the last too.
    add(&mut app, "Jar", "Assets");
    run(
        &mut app,
        Command::CreateAccount(CreateAccount {
            position: Some(99),
            ..adding("Drawer", "Assets")
        }),
    )
    .unwrap();
    assert_eq!(
        inside(&app, "Assets"),
        [
            "Checking",
            "Emergency fund",
            "Savings",
            "Cash",
            "Jar",
            "Drawer"
        ]
    );
    healthy(&app);
}

#[test]
fn what_an_account_holds_already_is_entered_with_it_and_undone_with_it() {
    let mut app = book();
    run(
        &mut app,
        Command::CreateAccount(CreateAccount {
            opening: opening("1200.50", None),
            ..adding("Emergency fund", "Assets")
        }),
    )
    .unwrap();
    assert_eq!(
        rows(&app, "Emergency fund"),
        [(
            "2026-12-31".to_owned(),
            "Opening balance".to_owned(),
            "1200.50".to_owned()
        )]
    );
    assert_eq!(account(&app, "Assets:Emergency fund").balance, "1200.50");
    assert_eq!(account(&app, OPENING).balance, "1200.50");

    // What is owed reads as positive too.
    run(
        &mut app,
        Command::CreateAccount(CreateAccount {
            opening: opening("8000", None),
            ..adding("Car loan", "Liabilities")
        }),
    )
    .unwrap();
    assert_eq!(account(&app, "Liabilities:Car loan").balance, "8000.00");
    assert_eq!(account(&app, OPENING).balance, "-6799.50");

    // One overdrawn, and two with nothing in them, which need no entry.
    for (name, amount, balance) in [
        ("Overdrawn", "-20.00", "-20.00"),
        ("Empty", "", "0.00"),
        ("Nought", " 0.00 ", "0.00"),
    ] {
        run(
            &mut app,
            Command::CreateAccount(CreateAccount {
                opening: opening(amount, None),
                ..adding(name, "Assets")
            }),
        )
        .unwrap();
        assert_eq!(account(&app, &format!("Assets:{name}")).balance, balance);
        assert_eq!(rows(&app, name).len(), usize::from(name == "Overdrawn"));
    }
    let history = app.history_view(10).unwrap();
    assert!(
        history
            .entries
            .iter()
            .all(|entry| entry.change_set.command == "account.create"),
        "each account and its entry are one change"
    );
    healthy(&app);
}

#[test]
fn an_opening_balance_in_another_currency_takes_the_day_s_rate() {
    let mut app = book();
    let euros = |name: &str, rate: Option<&str>| {
        Command::CreateAccount(CreateAccount {
            commodity: Some("EUR".into()),
            opening: opening("100", rate),
            ..adding(name, "Assets")
        })
    };
    let day_rate = |app: &App| {
        let asked = DayRateQuery {
            currency: "EUR".into(),
            date: "2026-12-31".into(),
        };
        app.day_rate_view(&asked).unwrap().rate
    };
    // The book has no euros yet, nor a rate for them.
    assert_eq!(day_rate(&app), None);
    assert_eq!(code(&mut app, euros("Euros", None)), "invoice.rate");
    run(&mut app, euros("Euros", Some("1.10"))).unwrap();
    assert_eq!(day_rate(&app), None);
    assert_eq!(account(&app, "Assets:Euros").balance, "100.00");
    assert_eq!(account(&app, "Assets:Euros").commodity.code, "EUR");
    assert_eq!(account(&app, OPENING).balance, "110.00");

    run(
        &mut app,
        Command::SetPrice(SetPrice {
            commodity: "EUR".into(),
            currency: Some("USD".into()),
            date: "2026-12-30".into(),
            price: "1.08".into(),
            replaces: None,
        }),
    )
    .unwrap();
    assert_eq!(day_rate(&app).as_deref(), Some("1.08"));
    run(&mut app, euros("Travel", None)).unwrap();
    assert_eq!(account(&app, OPENING).balance, "218.00");
    healthy(&app);
}

#[test]
fn opening_balances_go_where_the_mark_is_whatever_it_is_called() {
    let mut app = book();
    let with_five = |name: &str| {
        Command::CreateAccount(CreateAccount {
            opening: opening("5.00", None),
            ..adding(name, "Assets")
        })
    };
    run(&mut app, renamed(OPENING, "Where it began")).unwrap();
    run(&mut app, with_five("One")).unwrap();
    assert_eq!(account(&app, "Equity:Where it began").balance, "5.00");
    assert_eq!(found(&app, OPENING), None);

    // Saving how investments are kept leaves the mark alone.
    run(
        &mut app,
        Command::SetInvestmentSettings(InvestmentSettingsInput {
            cost_basis: CostBasis::Average,
            tax_rules: TaxRules::Us,
            accounts: vec![AccountInvestingInput {
                account: "Equity:Where it began".into(),
                cost_basis: None,
                tax: AccountTax::Taxable,
                role: AccountRole::None,
            }],
        }),
    )
    .unwrap();
    run(&mut app, with_five("Two")).unwrap();
    assert_eq!(account(&app, "Equity:Where it began").balance, "10.00");

    // It holds something, so it stays open. Emptied and closed, it is not passed over for a
    // second one: the person is told.
    assert_eq!(
        code(&mut app, close("Equity:Where it began")),
        "account.not_empty"
    );
    run(
        &mut app,
        transfer("Checking", "Equity:Where it began", "10.00"),
    )
    .unwrap();
    run(&mut app, close("Equity:Where it began")).unwrap();
    let error = refused(&mut app, with_five("Three"));
    assert_eq!(error.code(), "account.closed");
    assert_eq!(detail(&error, "account"), "Equity:Where it began");
}

#[test]
fn a_book_without_an_account_for_opening_balances_is_given_one() {
    // Deleted from the household's accounts, it is made again among the equity accounts, and
    // marked, so that it is found under another name.
    let mut app = book();
    run(&mut app, delete(OPENING)).unwrap();
    let with_five = |name: &str, parent: &str| {
        Command::CreateAccount(CreateAccount {
            kind: Some(AccountKind::Asset),
            opening: opening("5.00", None),
            ..adding(name, parent)
        })
    };
    run(&mut app, with_five("One", "Assets")).unwrap();
    assert_eq!(account(&app, OPENING).balance, "5.00");
    run(&mut app, renamed(OPENING, "Before")).unwrap();
    run(&mut app, with_five("Two", "Assets")).unwrap();
    assert_eq!(account(&app, "Equity:Before").balance, "10.00");

    // In a book with no accounts at all, it stands at the top.
    let mut app = new_book(None).unwrap();
    assert!(app.accounts_view().unwrap().accounts.is_empty());
    run(&mut app, with_five("Checking", "")).unwrap();
    let made = account(&app, "Opening balances");
    assert_eq!(
        (made.kind, made.balance.as_str()),
        (AccountKind::Equity, "5.00")
    );
    healthy(&app);
}

#[test]
fn a_group_an_income_account_and_shares_cannot_open_with_an_amount() {
    let mut app = book();
    run(
        &mut app,
        Command::CreateSecurity(SecurityInput {
            code: "NWT".into(),
            name: "Northwind Traders (made up)".into(),
            exchange: String::new(),
            places: 0,
            identifier: String::new(),
            quote_symbol: String::new(),
            quote_currency: None,
            fetch: false,
        }),
    )
    .unwrap();
    for (parent, placeholder, commodity, why) in [
        ("Assets", true, None, "group"),
        ("Income", false, None, "kind"),
        ("Expenses", false, None, "kind"),
        ("Assets", false, Some("NWT"), "security"),
    ] {
        let error = refused(
            &mut app,
            Command::CreateAccount(CreateAccount {
                placeholder,
                commodity: commodity.map(Into::into),
                opening: opening("10", None),
                ..adding("New", parent)
            }),
        );
        assert_eq!(error.code(), "account.opening");
        assert_eq!(detail(&error, "why"), why);
    }
}

// ---------------------------------------------------------------------------------------
// Changing an account
// ---------------------------------------------------------------------------------------

#[test]
fn an_account_is_changed_and_what_is_left_out_stays() {
    let mut app = book();
    run(&mut app, transfer("Salary", "Savings", "300.00")).unwrap();
    let before = account(&app, "Assets:Savings");
    run(
        &mut app,
        Command::EditAccount(EditAccount {
            name: Some("Rainy days".into()),
            code: Some("1200".into()),
            description: Some("For the roof".into()),
            notes: Some("Ask before touching it".into()),
            ..editing("Savings")
        }),
    )
    .unwrap();
    let after = account(&app, "Assets:Rainy days");
    assert_eq!(after.id, before.id);
    assert_eq!(after.balance, "300.00");
    assert_eq!(after.code.as_deref(), Some("1200"));
    assert_eq!(inside(&app, "Assets"), ["Checking", "Rainy days", "Cash"]);
    // The other side of its transaction says so at once.
    let other = app
        .register_view(&RegisterQuery {
            account: "Salary".into(),
            limit: 10,
            ..RegisterQuery::default()
        })
        .unwrap();
    assert!(format!("{:?}", other.rows[0].other).contains("Assets:Rainy days"));

    // Only the number is taken off; the rest stays.
    run(
        &mut app,
        Command::EditAccount(EditAccount {
            code: Some(String::new()),
            ..editing("Rainy days")
        }),
    )
    .unwrap();
    assert_eq!(account(&app, "Assets:Rainy days").code, None);
    let view = uses(&app, "Rainy days");
    assert_eq!(view.description, "For the roof");
    assert_eq!(view.notes, "Ask before touching it");

    // The same again changes nothing, and is not recorded.
    let outcome = app.dispatch(renamed("Rainy days", "Rainy days")).unwrap();
    assert_eq!(outcome.change_set, None);
    assert!(outcome.touched.is_empty());
    healthy(&app);
}

#[test]
fn a_name_is_taken_only_by_another_account_beside_it() {
    let mut app = book();
    assert_eq!(
        code(&mut app, renamed("Savings", "checking")),
        "account.name_taken"
    );
    assert_eq!(
        code(&mut app, renamed("Savings", "Rainy:days")),
        "account.name_has_separator"
    );
    assert_eq!(code(&mut app, renamed("Savings", "")), "account.empty_name");
    // Its own name in other letters is not taken, nor is one that is taken elsewhere.
    run(&mut app, renamed("Savings", "SAVINGS")).unwrap();
    run(&mut app, renamed("SAVINGS", "Salary")).unwrap();
    assert_eq!(account(&app, "Assets:Salary").name, "Salary");
}

#[test]
fn the_type_and_the_currency_change_only_while_nothing_uses_the_account() {
    let mut app = book();
    let changed = |kind: Option<AccountKind>, commodity: Option<&str>| {
        Command::EditAccount(EditAccount {
            kind,
            commodity: commodity.map(Into::into),
            ..editing("Cash")
        })
    };
    // Euros are new to the book, and come with the change.
    run(&mut app, changed(Some(AccountKind::Liability), Some("EUR"))).unwrap();
    let cash = account(&app, "Assets:Cash");
    assert_eq!(cash.kind, AccountKind::Liability);
    assert_eq!(cash.commodity.code, "EUR");
    // An expense account does not go inside an asset account.
    assert_eq!(
        code(&mut app, changed(Some(AccountKind::Expense), None)),
        "account.cannot_nest"
    );
    run(&mut app, changed(Some(AccountKind::Asset), Some("USD"))).unwrap();

    run(&mut app, transfer("Checking", "Cash", "40.00")).unwrap();
    assert!(uses(&app, "Cash").fixed);
    for change in [
        changed(Some(AccountKind::Liability), None),
        changed(None, Some("EUR")),
    ] {
        let error = refused(&mut app, change);
        assert_eq!(error.code(), "account.fixed");
        assert_eq!(detail(&error, "account"), "Assets:Cash");
    }
    // Saying what it is already changes nothing.
    let same = app
        .dispatch(changed(Some(AccountKind::Asset), Some("USD")))
        .unwrap();
    assert_eq!(same.change_set, None);
}

#[test]
fn an_account_becomes_a_group_only_while_nothing_is_posted_to_it() {
    let mut app = book();
    let grouping = |account: &str, placeholder: bool| {
        Command::EditAccount(EditAccount {
            placeholder: Some(placeholder),
            ..editing(account)
        })
    };
    add(&mut app, "Rainy days", "Assets:Savings");
    assert!(uses(&app, "Savings").can_group);
    run(&mut app, grouping("Savings", true)).unwrap();
    assert_eq!(
        code(&mut app, transfer("Checking", "Assets:Savings", "5.00")),
        "transaction.placeholder_account"
    );
    run(&mut app, grouping("Assets:Savings", false)).unwrap();

    run(&mut app, transfer("Checking", "Assets:Savings", "5.00")).unwrap();
    assert!(!uses(&app, "Assets:Savings").can_group);
    let error = refused(&mut app, grouping("Assets:Savings", true));
    assert_eq!(error.code(), "account.in_use_group");
    assert_eq!(detail(&error, "transactions"), "1");
}

// ---------------------------------------------------------------------------------------
// Moving an account
// ---------------------------------------------------------------------------------------

#[test]
fn an_account_moves_with_what_is_in_it_but_never_into_that() {
    let mut app = book();
    run(&mut app, transfer("Salary", "Checking", "300.00")).unwrap();
    add(&mut app, "Bank", "Assets");
    run(&mut app, moved("Checking", Some("Assets:Bank"), None)).unwrap();
    let inner = account(&app, "Assets:Bank:Checking");
    assert_eq!((inner.depth, inner.balance.as_str()), (2, "300.00"));
    assert_eq!(rows(&app, "Assets:Bank:Checking").len(), 1);
    assert_eq!(inside(&app, "Assets"), ["Savings", "Cash", "Bank"]);

    for (account, into) in [
        ("Assets", "Assets:Bank:Checking"),
        ("Assets:Bank", "Assets:Bank"),
        ("Assets:Bank", "Assets:Bank:Checking"),
    ] {
        let error = refused(&mut app, moved(account, Some(into), None));
        assert_eq!(error.code(), "account.loop");
        assert_eq!(detail(&error, "account"), account);
    }
    assert_eq!(
        code(&mut app, moved("Assets:Bank", Some("Income"), None)),
        "account.cannot_nest"
    );
    add(&mut app, "Checking", "Assets");
    assert_eq!(
        code(
            &mut app,
            moved("Assets:Bank:Checking", Some("Assets"), None)
        ),
        "account.name_taken"
    );

    // To the top, with what is in it.
    run(&mut app, moved("Assets:Bank", Some(""), None)).unwrap();
    assert_eq!(account(&app, "Bank:Checking").balance, "300.00");
    // An edit moves it as well, in the one change.
    run(
        &mut app,
        Command::EditAccount(EditAccount {
            name: Some("Harbor Bank".into()),
            parent: Some("Assets".into()),
            position: Some(0),
            ..editing("Bank")
        }),
    )
    .unwrap();
    assert_eq!(
        inside(&app, "Assets"),
        ["Harbor Bank", "Savings", "Cash", "Checking"]
    );
    healthy(&app);
}

#[test]
fn accounts_go_no_deeper_than_reports_can_follow() {
    let mut app = book();
    let mut path = "Assets".to_owned();
    for level in 2..=64 {
        run(
            &mut app,
            Command::CreateAccount(adding(&format!("L{level}"), &path)),
        )
        .unwrap();
        path = format!("{path}:L{level}");
    }
    let too_deep = refused(&mut app, Command::CreateAccount(adding("One more", &path)));
    assert_eq!(too_deep.code(), "account.too_deep");
    assert_eq!(detail(&too_deep, "most"), "64");
    // Moving counts what is inside as well.
    add(&mut app, "Pocket", "Assets:Cash");
    let above = path.rsplit_once(':').unwrap().0.to_owned();
    assert_eq!(
        code(&mut app, moved("Assets:Cash", Some(&above), None)),
        "account.too_deep"
    );
    run(&mut app, moved("Assets:Cash:Pocket", Some(&above), None)).unwrap();
}

#[test]
fn accounts_beside_each_other_take_the_places_they_are_given() {
    let mut app = book();
    run(&mut app, moved("Cash", None, Some(0))).unwrap();
    assert_eq!(inside(&app, "Assets"), ["Cash", "Checking", "Savings"]);
    run(&mut app, moved("Cash", None, Some(1))).unwrap();
    assert_eq!(inside(&app, "Assets"), ["Checking", "Cash", "Savings"]);
    run(&mut app, moved("Checking", None, Some(50))).unwrap();
    assert_eq!(inside(&app, "Assets"), ["Cash", "Savings", "Checking"]);
    let outcome = app.dispatch(moved("Checking", None, Some(2))).unwrap();
    assert_eq!(outcome.change_set, None, "it is there already");

    // At the top too.
    run(&mut app, moved("Expenses", None, Some(0))).unwrap();
    let top: Vec<String> = app
        .accounts_view()
        .unwrap()
        .accounts
        .into_iter()
        .filter(|account| account.depth == 0)
        .map(|account| account.name)
        .collect();
    assert_eq!(
        top,
        ["Expenses", "Assets", "Liabilities", "Equity", "Income"]
    );
}

// ---------------------------------------------------------------------------------------
// Closing and reopening an account
// ---------------------------------------------------------------------------------------

#[test]
fn an_account_closes_once_it_is_empty_and_takes_nothing_new() {
    let mut app = book();
    run(&mut app, transfer("Salary", "Savings", "300.00")).unwrap();
    let error = refused(&mut app, close("Savings"));
    assert_eq!(error.code(), "account.not_empty");
    assert_eq!(detail(&error, "account"), "Assets:Savings");
    assert_eq!(detail(&error, "balance"), "300.00");
    assert_eq!(detail(&error, "commodity"), "USD");
    assert_eq!(uses(&app, "Savings").holds.as_deref(), Some("300.00"));

    let out = made(run(&mut app, transfer("Savings", "Checking", "300.00")).unwrap());
    assert_eq!(uses(&app, "Savings").holds, None);
    run(&mut app, close("Savings")).unwrap();
    let closed = account(&app, "Assets:Savings");
    assert!(closed.hidden && !closed.listed);
    assert_eq!(rows(&app, "Savings").len(), 2, "its history stays");
    // Closing what is closed changes nothing.
    assert_eq!(app.dispatch(close("Savings")).unwrap().change_set, None);

    // Nothing new goes into it, nor any account.
    let error = refused(&mut app, transfer("Checking", "Savings", "5.00"));
    assert_eq!(error.code(), "account.closed");
    assert_eq!(detail(&error, "account"), "Assets:Savings");
    assert_eq!(
        code(
            &mut app,
            Command::CreateAccount(adding("Rainy days", "Assets:Savings"))
        ),
        "account.closed"
    );
    assert_eq!(
        code(&mut app, moved("Cash", Some("Assets:Savings"), None)),
        "account.closed"
    );

    // An old entry in it can still be put right. It then holds something, and so is listed: the
    // figures would not add up without it.
    let view = app.transaction_view(&out).unwrap();
    let put_right = |amounts: [&str; 2]| {
        Command::EditTransaction(EditTransaction {
            id: out.clone(),
            date: view.date.clone(),
            description: view.description.clone(),
            number: None,
            notes: None,
            currency: None,
            splits: view
                .splits
                .iter()
                .zip(amounts)
                .map(|(old, amount)| NewSplit {
                    id: Some(old.id.clone()),
                    ..split(&old.account_id, amount)
                })
                .collect(),
            confirm_reconciled: false,
            contact: None,
        })
    };
    run(&mut app, put_right(["290.00", "-290.00"])).unwrap();
    let closed = account(&app, "Assets:Savings");
    assert_eq!(closed.balance, "10.00");
    assert!(closed.hidden && closed.listed);
    run(&mut app, put_right(["300.00", "-300.00"])).unwrap();
    assert!(!account(&app, "Assets:Savings").listed);
    healthy(&app);
}

#[test]
fn undo_goes_back_past_a_closed_account() {
    let mut app = book();
    run(&mut app, transfer("Checking", "Groceries", "54.20")).unwrap();
    let posted = app.content_digest().unwrap();
    // What was spent does not keep an expense account open, and stays in the reports.
    run(&mut app, close("Groceries")).unwrap();
    let groceries = account(&app, "Expenses:Groceries");
    assert_eq!(groceries.balance, "54.20");
    assert!(groceries.hidden && !groceries.listed);
    assert_eq!(account(&app, "Expenses").total.as_deref(), Some("54.20"));

    app.dispatch(Command::Undo).unwrap();
    assert_eq!(app.content_digest().unwrap(), posted);
    app.dispatch(Command::Undo).unwrap();
    app.dispatch(Command::Redo).unwrap();
    assert_eq!(app.content_digest().unwrap(), posted);
    app.dispatch(Command::Redo).unwrap();
    assert!(account(&app, "Expenses:Groceries").hidden);
    healthy(&app);
}

#[test]
fn an_account_closes_after_those_inside_it_and_reopens_with_those_above_it() {
    let mut app = book();
    add(&mut app, "Rainy days", "Assets:Savings");
    let error = refused(&mut app, close("Assets:Savings"));
    assert_eq!(error.code(), "account.in_use_closing");
    assert_eq!(detail(&error, "accounts"), "1");
    run(&mut app, close("Rainy days")).unwrap();
    run(&mut app, close("Assets:Savings")).unwrap();

    // Reopening the inner one opens the outer: it could not be found otherwise.
    run(&mut app, reopen("Assets:Savings:Rainy days")).unwrap();
    assert!(!account(&app, "Assets:Savings").hidden);
    assert!(!account(&app, "Assets:Savings:Rainy days").hidden);
    let outcome = app.dispatch(reopen("Assets:Savings")).unwrap();
    assert_eq!(outcome.change_set, None, "it is open already");

    // Reopening the outer one leaves the inner as it is.
    run(&mut app, close("Assets:Savings:Rainy days")).unwrap();
    run(&mut app, close("Assets:Savings")).unwrap();
    run(&mut app, reopen("Assets:Savings")).unwrap();
    assert!(account(&app, "Assets:Savings:Rainy days").hidden);
}

// ---------------------------------------------------------------------------------------
// What uses an account
// ---------------------------------------------------------------------------------------

/// Uses `Trial` in one way, with `kept` saying whether that keeps it open.
struct Case {
    what: &'static str,
    /// Where the account on trial is.
    parent: &'static str,
    prepare: fn(&mut App),
    used: &'static [(AccountUse, u32)],
    kept: &'static [(AccountUse, u32)],
}

fn statement(app: &mut App, account: &str) {
    const OFX: &str = "OFXHEADER:100\n\n<OFX><BANKMSGSRSV1><STMTTRNRS><STMTRS><CURDEF>USD\
        <BANKACCTFROM><ACCTID>1</BANKACCTFROM><BANKTRANLIST><STMTTRN><TRNTYPE>DEBIT\
        <DTPOSTED>20270102<TRNAMT>-3.00<FITID>F1<NAME>CAFE</STMTTRN></BANKTRANLIST>\
        <LEDGERBAL><BALAMT>-3.00<DTASOF>20270105</LEDGERBAL>\
        </STMTRS></STMTTRNRS></BANKMSGSRSV1></OFX>";
    app.dispatch(Command::ImportStatement(ImportStatement {
        file: StatementFile {
            file_name: "january.ofx".into(),
            content: STANDARD.encode(OFX),
        },
        reading: StatementReading::default(),
        account: account.into(),
    }))
    .unwrap();
}

/// The one line waiting in the inbox.
fn waiting(app: &App) -> String {
    let inbox = app
        .inbox_view(&InboxQuery {
            account: None,
            show: InboxShow::All,
            filter: String::new(),
            offset: 0,
            limit: 10,
        })
        .unwrap();
    inbox.rows[0].line_id.clone()
}

fn reconciled(app: &mut App) {
    app.dispatch(transfer("Checking", "Trial", "5.00")).unwrap();
    app.dispatch(transfer("Trial", "Checking", "5.00")).unwrap();
    let id = account(app, "Assets:Trial").id;
    let splits = app
        .register_view(&RegisterQuery {
            account: id.clone(),
            limit: 10,
            ..RegisterQuery::default()
        })
        .unwrap()
        .rows
        .into_iter()
        .flat_map(|row| {
            app.transaction_view(&row.transaction_id)
                .unwrap()
                .splits
                .into_iter()
                .filter(|split| split.account_id == id)
                .map(|split| split.id)
                .collect::<Vec<_>>()
        })
        .collect();
    app.dispatch(Command::FinishReconciliation(FinishReconciliation {
        account: id,
        statement_date: "2027-01-05".into(),
        closing: "0.00".into(),
        splits,
        statement: None,
        adjustment: None,
    }))
    .unwrap();
}

fn budgeted(app: &mut App) {
    let budget = made(
        app.dispatch(Command::CreateBudget(BudgetInput {
            name: "The year".into(),
            notes: None,
            period: BudgetPeriodKind::Quarter,
            starts_on: "2027-01".into(),
            periods: 4,
            from_last_year: false,
        }))
        .unwrap()
        .result,
    );
    app.dispatch(Command::SetBudgetAmounts(SetBudgetAmounts {
        budget,
        account: "Expenses:Trial".into(),
        amounts: vec!["10".into(), "20".into(), "30".into(), "40".into()],
    }))
    .unwrap();
}

fn in_business(app: &mut App, details: BusinessDetailsInput) {
    app.dispatch(Command::SetBusinessDetails(details)).unwrap();
}

fn drafted(app: &mut App, kind: InvoiceKind) {
    in_business(app, business());
    app.dispatch(Command::CreateContact(contact("Bakery", "", true)))
        .unwrap();
    app.dispatch(draft(kind, "Bakery", "Income:Trial")).unwrap();
}

/// A report that names the account outright.
fn reported(app: &mut App) {
    app.dispatch(Command::SaveReport(SaveReport {
        name: "On trial".into(),
        notes: String::new(),
        definition: SavedDefinition::Exploration(ExploreQuery {
            rows: vec!["account".into()],
            accounts: vec!["Expenses:Trial".into()],
            ..ExploreQuery::default()
        }),
    }))
    .unwrap();
}

const CASES: &[Case] = &[
    Case {
        what: "a transaction",
        parent: "Expenses",
        prepare: |app| {
            app.dispatch(transfer("Checking", "Trial", "5.00")).unwrap();
        },
        used: &[(AccountUse::Transactions, 1)],
        kept: &[],
    },
    Case {
        what: "an account inside it",
        parent: "Expenses",
        prepare: |app| add(app, "Inner", "Expenses:Trial"),
        used: &[(AccountUse::Accounts, 1)],
        kept: &[(AccountUse::Accounts, 1)],
    },
    Case {
        what: "a bank statement, with a line still waiting",
        parent: "Assets",
        prepare: |app| statement(app, "Assets:Trial"),
        used: &[(AccountUse::Statements, 1)],
        kept: &[(AccountUse::Lines, 1)],
    },
    Case {
        what: "a line given it as its other side",
        parent: "Expenses",
        prepare: |app| {
            statement(app, "Assets:Checking");
            let line = waiting(app);
            app.dispatch(Command::ChooseForLine(ChooseForLine {
                line,
                account: Some("Trial".into()),
                description: None,
            }))
            .unwrap();
        },
        used: &[(AccountUse::Lines, 1)],
        kept: &[(AccountUse::Lines, 1)],
    },
    Case {
        what: "a reconciliation",
        parent: "Assets",
        prepare: reconciled,
        used: &[
            (AccountUse::Transactions, 2),
            (AccountUse::Reconciliations, 1),
        ],
        kept: &[],
    },
    Case {
        what: "a rule that files there",
        parent: "Expenses",
        prepare: |app| {
            app.dispatch(Command::CreateRule(rule("Trial", None, true)))
                .unwrap();
        },
        used: &[(AccountUse::Rules, 1)],
        kept: &[(AccountUse::Rules, 1)],
    },
    Case {
        what: "a rule that is switched off",
        parent: "Expenses",
        prepare: |app| {
            app.dispatch(Command::CreateRule(rule("Trial", None, false)))
                .unwrap();
        },
        used: &[(AccountUse::Rules, 1)],
        kept: &[],
    },
    Case {
        what: "a rule for its own lines, which posts nothing to it",
        parent: "Assets",
        prepare: |app| {
            app.dispatch(Command::CreateRule(rule(
                "Groceries",
                Some("Assets:Trial"),
                true,
            )))
            .unwrap();
        },
        used: &[(AccountUse::Rules, 1)],
        kept: &[],
    },
    Case {
        what: "a schedule",
        parent: "Expenses",
        prepare: |app| {
            app.dispatch(Command::CreateSchedule(schedule("Trial", true)))
                .unwrap();
        },
        used: &[(AccountUse::Schedules, 1)],
        kept: &[(AccountUse::Schedules, 1)],
    },
    Case {
        what: "a budget",
        parent: "Expenses",
        prepare: budgeted,
        used: &[(AccountUse::Budgets, 1)],
        kept: &[],
    },
    Case {
        what: "a draft invoice",
        parent: "Income",
        prepare: |app| drafted(app, InvoiceKind::Invoice),
        used: &[(AccountUse::Documents, 1)],
        kept: &[(AccountUse::Documents, 1)],
    },
    Case {
        what: "a quote, which posts nothing",
        parent: "Income",
        prepare: |app| drafted(app, InvoiceKind::Quote),
        used: &[(AccountUse::Documents, 1)],
        kept: &[],
    },
    Case {
        what: "a contact",
        parent: "Income",
        prepare: |app| {
            app.dispatch(Command::CreateContact(contact("Bakery", "Trial", true)))
                .unwrap();
        },
        used: &[(AccountUse::Contacts, 1)],
        kept: &[(AccountUse::Contacts, 1)],
    },
    Case {
        what: "a contact no longer dealt with",
        parent: "Income",
        prepare: |app| {
            app.dispatch(Command::CreateContact(contact("Bakery", "Trial", false)))
                .unwrap();
        },
        used: &[(AccountUse::Contacts, 1)],
        kept: &[],
    },
    Case {
        what: "a tax rate",
        parent: "Liabilities",
        prepare: |app| {
            app.dispatch(tax_rate(None, "Trial", true)).unwrap();
        },
        used: &[(AccountUse::TaxRates, 1)],
        kept: &[(AccountUse::TaxRates, 1)],
    },
    Case {
        what: "the business's own details",
        parent: "Expenses",
        prepare: |app| {
            in_business(
                app,
                BusinessDetailsInput {
                    write_off: "Expenses:Trial".into(),
                    ..business()
                },
            );
        },
        used: &[(AccountUse::Business, 1)],
        kept: &[(AccountUse::Business, 1)],
    },
    Case {
        what: "the business, for what customers owe",
        parent: "Assets",
        prepare: |app| {
            in_business(
                app,
                BusinessDetailsInput {
                    receivable: "Assets:Trial".into(),
                    ..business()
                },
            );
        },
        used: &[(AccountUse::Business, 1)],
        kept: &[(AccountUse::Business, 1)],
    },
    Case {
        what: "a saved report",
        parent: "Expenses",
        prepare: reported,
        used: &[(AccountUse::Reports, 1)],
        kept: &[],
    },
];

#[test]
fn whatever_uses_an_account_keeps_it_from_being_deleted_and_says_what_it_is() {
    for case in CASES {
        let mut app = book();
        add(&mut app, "Trial", case.parent);
        let path = format!("{}:Trial", case.parent);
        assert_eq!(used_and_kept(&app, &path), (Vec::new(), Vec::new()));
        (case.prepare)(&mut app);

        let (used, kept) = used_and_kept(&app, &path);
        assert_eq!(used, case.used, "what uses it: {}", case.what);
        assert_eq!(kept, case.kept, "what keeps it open: {}", case.what);

        let error = refused(&mut app, delete(&path));
        assert_eq!(error.code(), "account.in_use", "{}", case.what);
        assert_eq!(detail(&error, "account"), path);
        assert!(!error.to_string().is_empty());

        if case.kept.is_empty() {
            run(&mut app, close(&path)).unwrap_or_else(|error| panic!("{}: {error}", case.what));
            assert!(account(&app, &path).hidden);
            run(&mut app, reopen(&path)).unwrap();
        } else {
            let error = refused(&mut app, close(&path));
            assert_eq!(error.code(), "account.in_use_closing", "{}", case.what);
        }
        healthy(&app);
    }
}

#[test]
fn an_account_nothing_uses_is_deleted() {
    let mut app = book();
    add(&mut app, "Trial", "Assets");
    let before = app.content_digest().unwrap();
    run(&mut app, delete("Trial")).unwrap();
    assert_eq!(found(&app, "Assets:Trial"), None);
    app.dispatch(Command::Undo).unwrap();
    assert_eq!(app.content_digest().unwrap(), before);

    // Closed ones too, and one whose transaction was deleted.
    let id = made(run(&mut app, transfer("Checking", "Trial", "5.00")).unwrap());
    app.dispatch(Command::DeleteTransaction(
        grev_app::api::DeleteTransaction {
            id,
            confirm_reconciled: false,
        },
    ))
    .unwrap();
    run(&mut app, close("Trial")).unwrap();
    run(&mut app, delete("Trial")).unwrap();
    assert_eq!(
        code(&mut app, delete("Trial")),
        "account.not_found",
        "it is gone"
    );
    healthy(&app);
}

/// From a new business book to its first invoice: the accounts for what customers owe and what
/// suppliers are owed are there already, and setting the business up finds them.
#[test]
fn a_new_business_book_goes_from_its_first_account_to_its_first_invoice() {
    let mut app = new_book(Some("business")).unwrap();
    // The bank account the business has already, and one for what it earns.
    run(
        &mut app,
        Command::CreateAccount(CreateAccount {
            opening: opening("2500.00", None),
            ..adding("Harbor Bank (made up)", "Assets")
        }),
    )
    .unwrap();
    run(
        &mut app,
        Command::CreateAccount(adding("Design work", "Income")),
    )
    .unwrap();

    let found = app.business_view().unwrap();
    assert!(!found.set_up);
    assert_eq!(found.details.receivable, "Assets:Accounts receivable");
    assert_eq!(found.details.payable, "Liabilities:Accounts payable");
    let accounts = app.accounts_view().unwrap().accounts.len();
    run(
        &mut app,
        Command::SetBusinessDetails(BusinessDetailsInput {
            name: "Harbor Lane Studio (made up)".into(),
            discount_allowed: "Expenses:Discounts allowed".into(),
            discount_received: "Income:Discounts received".into(),
            write_off: "Expenses:Written off".into(),
            ..found.details
        }),
    )
    .unwrap();
    assert_eq!(
        app.accounts_view().unwrap().accounts.len(),
        accounts,
        "none had to be made"
    );

    run(
        &mut app,
        Command::CreateContact(contact("Bakery", "Income:Design work", true)),
    )
    .unwrap();
    let id = made(
        run(
            &mut app,
            draft(InvoiceKind::Invoice, "Bakery", "Income:Design work"),
        )
        .unwrap(),
    );
    match run(
        &mut app,
        Command::IssueInvoice(IssueInvoice { id, rate: None }),
    )
    .unwrap()
    {
        CommandResult::InvoiceIssued(issued) => assert_eq!(issued.number, "INV-2027-0001"),
        other => panic!("expected an issue, got {other:?}"),
    }

    let balance = |path: &str| account(&app, path).balance;
    assert_eq!(balance("Assets:Accounts receivable"), "120.00");
    assert_eq!(balance("Income:Design work"), "120.00");
    assert_eq!(balance("Assets:Harbor Bank (made up)"), "2500.00");
    healthy(&app);
}

#[test]
fn an_issued_invoice_uses_every_account_it_posted_to() {
    let mut app = book();
    in_business(&mut app, business());
    app.dispatch(Command::CreateContact(contact("Bakery", "", true)))
        .unwrap();
    let invoice = made(
        run(
            &mut app,
            draft(InvoiceKind::Invoice, "Bakery", "Income:Other income"),
        )
        .unwrap(),
    );
    app.dispatch(Command::IssueInvoice(IssueInvoice {
        id: invoice,
        rate: None,
    }))
    .unwrap();

    let (used, kept) = used_and_kept(&app, "Assets:Accounts receivable");
    assert_eq!(
        used,
        [
            (AccountUse::Transactions, 1),
            (AccountUse::Documents, 1),
            (AccountUse::Business, 1)
        ]
    );
    assert_eq!(kept, [(AccountUse::Business, 1)]);
    let (used, kept) = used_and_kept(&app, "Income:Other income");
    assert_eq!(
        used,
        [(AccountUse::Transactions, 1), (AccountUse::Documents, 1)]
    );
    assert_eq!(kept, []);
    healthy(&app);
}

#[test]
fn a_closed_account_may_stay_where_it_is_named_until_that_is_switched_on() {
    let mut app = book();
    for (name, parent) in [("Trial", "Expenses"), ("Town tax", "Liabilities")] {
        add(&mut app, name, parent);
    }
    let rule_id = made(run(&mut app, Command::CreateRule(rule("Trial", None, false))).unwrap());
    let mut quiet = contact("Bakery", "", false);
    quiet.expense_account = "Trial".into();
    let contact_id = made(run(&mut app, Command::CreateContact(quiet.clone())).unwrap());
    let rate_id = made(run(&mut app, tax_rate(None, "Town tax", false)).unwrap());
    run(&mut app, close("Trial")).unwrap();
    run(&mut app, close("Town tax")).unwrap();

    // Each is changed in some other way, and keeps the account.
    let rule_as = |name: &str, enabled: bool| {
        Command::EditRule(EditRule {
            id: rule_id.clone(),
            rule: RuleInput {
                name: name.into(),
                ..rule("Trial", None, enabled)
            },
        })
    };
    run(&mut app, rule_as("Cafés", false)).unwrap();
    assert_eq!(code(&mut app, rule_as("Cafés", true)), "account.closed");

    let contact_as = |notes: &str, active: bool| {
        Command::EditContact(EditContact {
            id: contact_id.clone(),
            contact: ContactInput {
                notes: notes.into(),
                active,
                ..quiet.clone()
            },
        })
    };
    run(&mut app, contact_as("Closed for good", false)).unwrap();
    assert_eq!(
        code(&mut app, contact_as("Open again", true)),
        "account.closed"
    );

    assert_eq!(
        code(&mut app, tax_rate(Some(rate_id.clone()), "Town tax", true)),
        "account.closed"
    );
    // Something new cannot name it at all.
    assert_eq!(
        code(&mut app, Command::CreateRule(rule("Trial", None, false))),
        "account.closed"
    );
    assert_eq!(
        code(&mut app, Command::CreateSchedule(schedule("Trial", true))),
        "account.closed"
    );
    // Reopened, all of it goes through.
    run(&mut app, reopen("Trial")).unwrap();
    run(&mut app, reopen("Town tax")).unwrap();
    run(&mut app, rule_as("Cafés", true)).unwrap();
    run(&mut app, contact_as("Open again", true)).unwrap();
    run(&mut app, tax_rate(Some(rate_id), "Town tax", true)).unwrap();
}

#[test]
fn a_schedule_that_has_ended_lets_its_account_close() {
    let mut app = book();
    add(&mut app, "Trial", "Expenses");
    let mut once = schedule("Trial", true);
    once.repeat = RepeatView {
        every: Frequency::Once,
        interval: 1,
        month_day: None,
        weekend: WeekendRule::Keep,
        times: None,
        ends_on: None,
    };
    let id = made(run(&mut app, Command::CreateSchedule(once.clone())).unwrap());
    assert_eq!(code(&mut app, close("Trial")), "account.in_use_closing");
    // Paused, it still has a date to come.
    once.enabled = false;
    run(
        &mut app,
        Command::EditSchedule(EditSchedule {
            id: id.clone(),
            schedule: once,
        }),
    )
    .unwrap();
    assert_eq!(code(&mut app, close("Trial")), "account.in_use_closing");
    app.dispatch(Command::SkipScheduled(grev_app::api::ScheduledDates {
        items: vec![grev_app::api::ScheduledDate {
            schedule: id,
            date: "2027-02-01".into(),
            amounts: None,
        }],
    }))
    .unwrap();
    run(&mut app, close("Trial")).unwrap();
}

#[test]
fn an_account_says_which_saved_reports_find_it_by_its_name() {
    let mut app = book();
    let groceries = account(&app, "Expenses:Groceries").id;
    let statement = |filter: &str| {
        SavedDefinition::Statement(ReportQuery {
            report: "income-statement".into(),
            filter: filter.into(),
            ..ReportQuery::default()
        })
    };
    let exploring = |account: &str| {
        SavedDefinition::Exploration(ExploreQuery {
            rows: vec!["month".into()],
            accounts: vec![account.into()],
            ..ExploreQuery::default()
        })
    };
    for (name, definition) in [
        ("By a word", statement("account:groc")),
        ("By its path", exploring("Expenses:Groceries")),
        ("By its id", exploring(&groceries)),
        ("By another's", statement("account:dining")),
        ("By the one it is in", statement("account:expenses")),
        ("By no account", statement("coffee")),
    ] {
        run(
            &mut app,
            Command::SaveReport(SaveReport {
                name: name.into(),
                notes: String::new(),
                definition,
            }),
        )
        .unwrap();
    }

    let naming = |app: &App, account: &str| -> Vec<(String, Vec<NameTerm>)> {
        uses(app, account)
            .reports
            .into_iter()
            .map(|report| (report.name, report.terms))
            .collect()
    };
    let word = NameTerm {
        text: "groc".into(),
        whole: false,
    };
    let path = NameTerm {
        text: "expenses:groceries".into(),
        whole: true,
    };
    assert_eq!(
        naming(&app, "Groceries"),
        [
            ("By a word".to_owned(), vec![word.clone()]),
            ("By its path".to_owned(), vec![path.clone()]),
        ]
    );
    // The name of the account they are in finds them too.
    let expenses = NameTerm {
        text: "expenses".into(),
        whole: false,
    };
    assert_eq!(
        naming(&app, "Expenses"),
        [
            ("By its path".to_owned(), vec![path]),
            ("By the one it is in".to_owned(), vec![expenses]),
        ]
    );
    // Once it is called something else, those that no longer find it are not told of.
    run(&mut app, renamed("Groceries", "Food")).unwrap();
    assert_eq!(naming(&app, "Food"), []);
}

// ---------------------------------------------------------------------------------------
// The history, and new books
// ---------------------------------------------------------------------------------------

#[test]
fn every_command_is_recorded_under_its_own_name() {
    let mut app = book();
    add(&mut app, "Trial", "Assets");
    run(&mut app, renamed("Trial", "Tried")).unwrap();
    run(&mut app, moved("Tried", Some("Liabilities"), None)).unwrap();
    run(&mut app, close("Tried")).unwrap();
    run(&mut app, reopen("Tried")).unwrap();
    run(&mut app, delete("Tried")).unwrap();
    let recorded: Vec<(String, String)> = app
        .history_view(100)
        .unwrap()
        .entries
        .into_iter()
        .filter(|entry| entry.change_set.kind == grev_app::api::ChangeKind::Do)
        .map(|entry| (entry.change_set.command, entry.change_set.detail))
        .take(6)
        .collect();
    let expected = [
        ("account.delete", "Liabilities:Tried"),
        ("account.reopen", "Liabilities:Tried"),
        ("account.close", "Liabilities:Tried"),
        ("account.move", "Liabilities:Tried"),
        ("account.edit", "Assets:Tried"),
        ("account.create", "Assets:Trial"),
    ]
    .map(|(command, detail)| (command.to_owned(), detail.to_owned()));
    assert_eq!(recorded, expected);
}

#[test]
fn a_new_book_starts_with_the_accounts_asked_for() {
    let charts = known_charts();
    let ids: Vec<&str> = charts.iter().map(|chart| chart.id.as_str()).collect();
    assert_eq!(ids, ["household", "business"]);
    for chart in &charts {
        let app = new_book(Some(&chart.id)).unwrap();
        let accounts = app.accounts_view().unwrap().accounts;
        let told: Vec<(&str, u32, bool)> = chart
            .accounts
            .iter()
            .map(|account| (account.name.as_str(), account.depth, account.placeholder))
            .collect();
        let opened: Vec<(&str, u32, bool)> = accounts
            .iter()
            .map(|account| (account.name.as_str(), account.depth, account.placeholder))
            .collect();
        assert_eq!(opened, told, "{}", chart.id);
        assert!(accounts.iter().all(|account| account.balance == "0.00"));
        healthy(&app);
    }
    assert!(
        new_book(Some("  "))
            .unwrap()
            .accounts_view()
            .unwrap()
            .accounts
            .is_empty()
    );
    let unknown = new_book(Some("farm")).err().unwrap();
    assert_eq!(unknown.code(), "book.unknown_chart");
    assert_eq!(detail(&unknown, "chart"), "farm");
}
