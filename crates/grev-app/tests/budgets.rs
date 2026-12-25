//! Budgets, driven the way the interface drives them.

use std::sync::atomic::{AtomicU64, Ordering};

use grev_app::api::{
    BudgetFlow, BudgetInput, BudgetPeriodKind, BudgetQuery, BudgetRef, BudgetRowView, BudgetSpan,
    BudgetView, Command, CommandResult, EditBudget, NewSplit, PostTransaction, SetBudgetAmounts,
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
        Timestamp::from_second(1_800_000_000 + tick as i64).unwrap()
    }

    fn new_uuid(&self) -> Uuid {
        Uuid::from_u128(u128::from(self.ticks.fetch_add(1, Ordering::Relaxed) + 1))
    }
}

fn book() -> App {
    let new = NewBook {
        name: "Household".into(),
        currency: "USD".into(),
        chart: Some("household".to_owned()),
    };
    let identity = Identity {
        device_id: "device-a".into(),
        actor: "tester".into(),
    };
    App::in_memory(&new, identity, Box::<TestEnvironment>::default()).unwrap()
}

fn post(app: &mut App, date: &str, description: &str, to: &str, from: &str, amount: &str) {
    let split = |account: &str, quantity: String| NewSplit {
        id: None,
        account: account.into(),
        quantity,
        value: None,
        memo: None,
        action: None,
    };
    app.dispatch(Command::PostTransaction(PostTransaction {
        contact: None,
        date: date.into(),
        description: description.into(),
        number: None,
        currency: None,
        notes: None,
        splits: vec![split(to, amount.into()), split(from, format!("-{amount}"))],
    }))
    .unwrap();
}

fn input(name: &str, starts_on: &str, from_last_year: bool) -> BudgetInput {
    BudgetInput {
        name: name.into(),
        notes: None,
        period: BudgetPeriodKind::Month,
        starts_on: starts_on.into(),
        periods: 12,
        from_last_year,
    }
}

fn create(app: &mut App, input: BudgetInput) -> Result<String, AppError> {
    match app.dispatch(Command::CreateBudget(input))?.result {
        CommandResult::BudgetCreated(created) => Ok(created.id),
        other => panic!("expected a budget, got {other:?}"),
    }
}

fn set(app: &mut App, budget: &str, account: &str, amounts: &[&str]) -> Result<(), AppError> {
    app.dispatch(Command::SetBudgetAmounts(SetBudgetAmounts {
        budget: budget.into(),
        account: account.into(),
        amounts: amounts.iter().map(|amount| (*amount).to_owned()).collect(),
    }))?;
    Ok(())
}

fn view(app: &App, id: &str, period: Option<u16>, span: BudgetSpan) -> BudgetView {
    app.budget_view(&BudgetQuery {
        id: id.into(),
        period,
        span,
        today: Some("2027-03-10".into()),
    })
    .unwrap()
}

fn row<'a>(view: &'a BudgetView, path: &str) -> &'a BudgetRowView {
    view.rows
        .iter()
        .find(|row| row.account.path == path)
        .unwrap_or_else(|| panic!("no row for {path}"))
}

fn figures(row: &BudgetRowView) -> (Option<&str>, Option<&str>, Option<&str>) {
    (
        row.budget.as_deref(),
        row.actual.as_deref(),
        row.left.as_deref(),
    )
}

fn every(amount: &str) -> Vec<&str> {
    vec![amount; 12]
}

/// A few months of 2027: pay, groceries and rent, with a dinner out in March.
fn lived_in() -> App {
    let mut app = book();
    for month in ["01", "02", "03"] {
        post(
            &mut app,
            &format!("2027-{month}-01"),
            "Pay",
            "Assets:Checking",
            "Income:Salary",
            "3850.00",
        );
        post(
            &mut app,
            &format!("2027-{month}-02"),
            "Rent",
            "Expenses:Housing",
            "Assets:Checking",
            "1450.00",
        );
        post(
            &mut app,
            &format!("2027-{month}-05"),
            "Weekly shop",
            "Expenses:Groceries",
            "Assets:Checking",
            "420.50",
        );
    }
    post(
        &mut app,
        "2027-03-06",
        "Dinner",
        "Expenses:Dining out",
        "Assets:Checking",
        "64.00",
    );
    app
}

#[test]
fn a_budget_sets_what_is_planned_against_what_actually_happened() {
    let mut app = lived_in();
    let before = app.content_digest().unwrap();
    let id = create(&mut app, input("2027", "2027-01", false)).unwrap();
    let created = app.content_digest().unwrap();
    set(&mut app, &id, "Groceries", &every("400")).unwrap();
    set(&mut app, &id, "Housing", &every("1450")).unwrap();
    set(&mut app, &id, "Income:Salary", &every("3850")).unwrap();

    // March, the month the day falls in.
    let march = view(&app, &id, None, BudgetSpan::Period);
    assert_eq!((march.first, march.last, march.current), (2, 2, Some(2)));
    assert_eq!(
        (march.from.as_str(), march.to.as_str()),
        ("2027-03-01", "2027-03-31")
    );
    // Spending and income both read as positive figures.
    assert_eq!(
        figures(row(&march, "Expenses:Groceries")),
        (Some("400.00"), Some("420.50"), Some("-20.50"))
    );
    assert_eq!(
        figures(row(&march, "Income:Salary")),
        (Some("3850.00"), Some("3850.00"), Some("0.00"))
    );
    assert_eq!(row(&march, "Income:Salary").flow, BudgetFlow::Income);
    // Dining out was not planned for, but money was spent on it, so it is shown.
    let dining = row(&march, "Expenses:Dining out");
    assert!(!dining.planned && dining.amounts.is_empty());
    assert_eq!(
        figures(dining),
        (Some("0.00"), Some("64.00"), Some("-64.00"))
    );
    // The accounts above add up the ones below them that are shown.
    let expenses = row(&march, "Expenses");
    assert!(expenses.has_children && !expenses.planned);
    assert_eq!(
        figures(expenses),
        (Some("1850.00"), Some("1934.50"), Some("-84.50"))
    );
    // Checking is neither planned for nor a category, so it is not shown.
    assert!(
        march
            .rows
            .iter()
            .all(|row| row.account.path != "Assets:Checking")
    );
    assert_eq!(
        (march.income.budget.as_str(), march.income.actual.as_str()),
        ("3850.00", "3850.00")
    );
    assert_eq!(
        (
            march.spending.budget.as_str(),
            march.spending.actual.as_str()
        ),
        ("1850.00", "1934.50")
    );

    // The year so far: twelve months planned, three lived.
    let year = view(&app, &id, Some(5), BudgetSpan::Year);
    assert_eq!((year.first, year.last), (0, 11));
    assert_eq!(
        figures(row(&year, "Expenses:Groceries")),
        (Some("4800.00"), Some("1261.50"), Some("3538.50"))
    );
    assert_eq!(row(&year, "Expenses:Groceries").amounts, every("400.00"));

    // A month with nothing in it yet shows only what is planned.
    let june = view(&app, &id, Some(5), BudgetSpan::Period);
    assert_eq!(
        figures(row(&june, "Expenses:Housing")),
        (Some("1450.00"), Some("0.00"), Some("1450.00"))
    );
    assert!(
        june.rows
            .iter()
            .all(|row| row.account.path != "Expenses:Dining out")
    );

    // Every step undoes exactly.
    for _ in 0..3 {
        app.dispatch(Command::Undo).unwrap();
    }
    assert_eq!(app.content_digest().unwrap(), created);
    app.dispatch(Command::Undo).unwrap();
    assert_eq!(app.content_digest().unwrap(), before);
    assert!(app.budgets_view().unwrap().budgets.is_empty());
    assert!(app.verify_view().unwrap().healthy);
}

#[test]
fn amounts_can_differ_by_period_and_an_account_can_be_taken_out() {
    let mut app = lived_in();
    let id = create(&mut app, input("2027", "2027-01", false)).unwrap();
    let mut december = every("");
    december[11] = "900";
    december[0] = "350";
    set(&mut app, &id, "Groceries", &december).unwrap();
    let groceries = view(&app, &id, Some(11), BudgetSpan::Period);
    let amounts = &row(&groceries, "Expenses:Groceries").amounts;
    assert_eq!(amounts[0], "350.00");
    assert_eq!(amounts[1], "0.00");
    assert_eq!(amounts[11], "900.00");
    assert_eq!(app.budgets_view().unwrap().budgets[0].lines, 1);

    // Changing one period keeps the rest as they were.
    december[11] = "1000";
    set(&mut app, &id, "Expenses:Groceries", &december).unwrap();
    let changed = view(&app, &id, Some(11), BudgetSpan::Period);
    assert_eq!(
        figures(row(&changed, "Expenses:Groceries")).0,
        Some("1000.00")
    );

    set(&mut app, &id, "Groceries", &[]).unwrap();
    assert_eq!(app.budgets_view().unwrap().budgets[0].lines, 0);
    let refused = set(&mut app, &id, "Groceries", &["1", "2"]).unwrap_err();
    assert_eq!(refused.code(), "budget.amounts");
    assert!(app.verify_view().unwrap().healthy);
}

#[test]
fn a_new_budget_can_start_from_last_year_s_averages() {
    let mut app = lived_in();
    // Three months of 2027 make the twelve before April 2027: an average for a month of a
    // quarter of what three months came to.
    let id = create(&mut app, input("From April", "2027-04", true)).unwrap();
    let april = view(&app, &id, Some(0), BudgetSpan::Period);
    // 3 × 420.50 / 12 = 105.125, rounded to whole dollars.
    assert_eq!(figures(row(&april, "Expenses:Groceries")).0, Some("105.00"));
    // 3 × 1450 / 12 = 362.50, a half rounded up.
    assert_eq!(figures(row(&april, "Expenses:Housing")).0, Some("363.00"));
    assert_eq!(figures(row(&april, "Income:Salary")).0, Some("963.00"));
    // 64 / 12 = 5.33, rounded to 5.
    assert_eq!(figures(row(&april, "Expenses:Dining out")).0, Some("5.00"));
    assert_eq!(row(&april, "Expenses:Groceries").amounts.len(), 12);
    // Checking is not a category, so it is not planned for.
    assert!(
        april
            .rows
            .iter()
            .all(|row| row.account.path != "Assets:Checking")
    );

    // Quarters are three months' worth.
    let quarterly = create(
        &mut app,
        BudgetInput {
            period: BudgetPeriodKind::Quarter,
            periods: 4,
            ..input("By quarter", "2027-04", true)
        },
    )
    .unwrap();
    let first = view(&app, &quarterly, Some(0), BudgetSpan::Period);
    assert_eq!(figures(row(&first, "Expenses:Groceries")).0, Some("315.00"));
}

#[test]
fn a_budget_can_be_renamed_shortened_and_deleted() {
    let mut app = lived_in();
    let id = create(&mut app, input("2027", "2027-01", false)).unwrap();
    set(&mut app, &id, "Groceries", &every("400")).unwrap();

    app.dispatch(Command::EditBudget(EditBudget {
        id: id.clone(),
        budget: BudgetInput {
            periods: 3,
            ..input("First quarter", "2027-01-01", false)
        },
    }))
    .unwrap();
    let summary = &app.budgets_view().unwrap().budgets[0];
    assert_eq!(summary.name, "First quarter");
    assert_eq!(
        (summary.periods, summary.ends_on.as_str()),
        (3, "2027-03-31")
    );
    let shortened = view(&app, &id, None, BudgetSpan::Year);
    assert_eq!((shortened.first, shortened.last), (0, 2));
    assert_eq!(
        row(&shortened, "Expenses:Groceries").amounts,
        every("400.00")[..3]
    );

    app.dispatch(Command::DeleteBudget(BudgetRef { id: id.clone() }))
        .unwrap();
    assert!(app.budgets_view().unwrap().budgets.is_empty());
    // The transactions are untouched, and the budget comes back with undo.
    app.dispatch(Command::Undo).unwrap();
    assert_eq!(app.budgets_view().unwrap().budgets.len(), 1);
    assert!(app.verify_view().unwrap().healthy);
}

#[test]
fn a_budget_that_cannot_be_made_is_refused() {
    let mut app = book();
    let refused = |app: &mut App, change: &dyn Fn(&mut BudgetInput)| {
        let mut wanted = input("2027", "2027-01", false);
        change(&mut wanted);
        create(app, wanted).unwrap_err().code()
    };
    assert_eq!(
        refused(&mut app, &|wanted| wanted.name = " ".into()),
        "budget.name_required"
    );
    assert_eq!(
        refused(&mut app, &|wanted| wanted.starts_on = "January".into()),
        "budget.month"
    );
    assert_eq!(
        refused(&mut app, &|wanted| wanted.starts_on = "2027-01-15".into()),
        "budget.start"
    );
    assert_eq!(
        refused(&mut app, &|wanted| wanted.periods = 0),
        "budget.periods"
    );
    let missing = app
        .budget_view(&BudgetQuery {
            id: Uuid::from_u128(77).to_string(),
            period: None,
            span: BudgetSpan::Period,
            today: None,
        })
        .unwrap_err();
    assert_eq!(missing.code(), "budget.not_found");
}
