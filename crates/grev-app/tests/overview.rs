//! The Overview, as the interface asks for it: a household's book at a glance on a fixed day.

use std::sync::atomic::{AtomicU64, Ordering};

use grev_app::api::{
    BudgetInput, BudgetPeriodKind, Command, CommandResult, CreateAccount, NewSplit, OverviewQuery,
    OverviewView, PostTransaction, ReportQuery, ReportRowKind, SetBudgetAmounts, SetYearStart,
};
use grev_app::{App, Environment, Identity, NewBook};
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

fn split(account: &str, quantity: &str, value: Option<&str>) -> NewSplit {
    NewSplit {
        id: None,
        account: account.into(),
        quantity: quantity.into(),
        value: value.map(Into::into),
        memo: None,
        action: None,
    }
}

fn post(app: &mut App, date: &str, description: &str, to: &str, from: &str, amount: &str) {
    app.dispatch(Command::PostTransaction(PostTransaction {
        contact: None,
        date: date.into(),
        description: description.into(),
        number: None,
        currency: None,
        notes: None,
        splits: vec![
            split(to, amount, None),
            split(from, &format!("-{amount}"), None),
        ],
    }))
    .unwrap();
}

fn create_account(app: &mut App, name: &str, parent: &str, commodity: Option<&str>) {
    app.dispatch(Command::CreateAccount(CreateAccount {
        name: name.into(),
        parent: Some(parent.into()),
        kind: None,
        commodity: commodity.map(Into::into),
        code: None,
        placeholder: false,
        ..Default::default()
    }))
    .unwrap();
}

/// Four months of a household from August 2026: an opening balance, then each month pay,
/// rent, a market paid from Checking and a corner shop on the card.
fn household() -> App {
    let new = NewBook {
        name: "Household".into(),
        currency: "USD".into(),
        chart: Some("household".to_owned()),
    };
    let identity = Identity {
        device_id: "device-a".into(),
        actor: "tester".into(),
    };
    let mut app = App::in_memory(&new, identity, Box::<TestEnvironment>::default()).unwrap();
    create_account(&mut app, "Fresh", "Groceries", None);
    create_account(&mut app, "Pantry", "Groceries", None);
    post(
        &mut app,
        "2026-08-01",
        "Opening",
        "Checking",
        "Opening balances",
        "1000.00",
    );
    for month in [9, 10, 11] {
        let day = |d: u8| format!("2026-{month:02}-{d:02}");
        post(&mut app, &day(1), "Pay", "Checking", "Salary", "3000.00");
        post(&mut app, &day(3), "Rent", "Housing", "Checking", "1200.00");
        post(&mut app, &day(9), "Market", "Fresh", "Checking", "150.25");
        post(
            &mut app,
            &day(16),
            "Corner shop",
            "Pantry",
            "Credit card",
            "60.00",
        );
    }
    app
}

fn overview(app: &App, today: &str) -> OverviewView {
    app.overview_view(&OverviewQuery {
        today: Some(today.into()),
    })
    .unwrap()
}

#[test]
fn net_worth_income_and_spending_go_back_twelve_calendar_months() {
    let mut app = household();
    let view = overview(&app, "2026-11-21");

    assert_eq!(view.months.len(), 12);
    // A household's book has no business to speak of.
    assert!(view.business.is_none());
    assert_eq!(
        (
            view.attention.overdue_invoices,
            view.attention.bills_due,
            view.attention.sales_drafts,
            view.attention.purchase_drafts,
            view.attention.unallocated_payments
        ),
        (0, 0, 0, 0, 0)
    );
    assert_eq!(
        (view.months[0].from.as_str(), view.months[0].to.as_str()),
        ("2025-12-01", "2025-12-31")
    );
    assert_eq!(
        (view.this_month.from.as_str(), view.this_month.to.as_str()),
        ("2026-11-01", "2026-11-21")
    );
    assert_eq!(view.this_month.income, "3000.00");
    assert_eq!(view.this_month.spending, "1410.25");
    assert_eq!(view.last_month.from, "2026-10-01");
    assert_eq!(view.last_month.spending, "1410.25");
    // The opening balance is equity, not income.
    assert_eq!(view.months[8].income, "0.00");

    // Checking, less what the card owes.
    let points: Vec<&str> = view
        .net_worth_by_month
        .iter()
        .map(|point| point.figure.as_str())
        .collect();
    assert_eq!(
        &points[7..],
        &["0.00", "1000.00", "2589.75", "4179.50", "5769.25"]
    );
    assert_eq!(view.net_worth_by_month[11].on, "2026-11-21");
    assert_eq!(view.net_worth, "5769.25");
    assert_eq!(view.year_began, "2026-01-01");
    assert_eq!(view.net_worth_before, "0.00");

    // A financial year from 1 October moves the comparison, not the calendar months.
    app.dispatch(Command::SetYearStart(SetYearStart {
        year_start: "10-01".into(),
    }))
    .unwrap();
    let view = overview(&app, "2026-11-21");
    assert_eq!(view.year_began, "2026-10-01");
    assert_eq!(view.net_worth_before, "2589.75");
    assert_eq!(view.this_month.from, "2026-11-01");
}

#[test]
fn this_month_s_spending_is_ranked_by_category_with_the_accounts_below_added_in() {
    let mut app = household();
    post(
        &mut app,
        "2026-11-18",
        "Bus pass",
        "Transport",
        "Checking",
        "40.00",
    );
    let view = overview(&app, "2026-11-21");
    let ranked: Vec<(&str, &str)> = view
        .categories
        .iter()
        .map(|category| (category.account.path.as_str(), category.figure.as_str()))
        .collect();
    assert_eq!(
        ranked,
        vec![
            ("Expenses:Housing", "1200.00"),
            ("Expenses:Groceries", "210.25"),
            ("Expenses:Transport", "40.00"),
        ]
    );
    // The figures agree with the income statement for the same days.
    let statement = app
        .statement_view(&ReportQuery {
            report: "income-statement".into(),
            from: Some("2026-11-01".into()),
            to: Some("2026-11-21".into()),
            today: Some("2026-11-21".into()),
            ..Default::default()
        })
        .unwrap();
    let total = statement
        .rows
        .iter()
        .find(|row| row.kind == ReportRowKind::Total && row.key == "expenses")
        .and_then(|row| row.figures[0].clone());
    assert_eq!(total.as_deref(), Some(view.this_month.spending.as_str()));
}

#[test]
fn a_budget_covering_today_says_what_is_left_and_which_accounts_are_over() {
    let mut app = household();
    let created = app
        .dispatch(Command::CreateBudget(BudgetInput {
            name: "Household 2026".into(),
            notes: None,
            period: BudgetPeriodKind::Month,
            starts_on: "2026-01".into(),
            periods: 12,
            from_last_year: false,
        }))
        .unwrap();
    let CommandResult::BudgetCreated(created) = created.result else {
        panic!("a budget");
    };
    for (account, amount) in [("Housing", "1100"), ("Groceries", "300")] {
        app.dispatch(Command::SetBudgetAmounts(SetBudgetAmounts {
            budget: created.id.clone(),
            account: account.into(),
            amounts: vec![amount.into(); 12],
        }))
        .unwrap();
    }

    let view = overview(&app, "2026-11-21");
    let budget = view.budget.expect("the budget covers today");
    assert_eq!(budget.name, "Household 2026");
    assert_eq!(
        (budget.from.as_str(), budget.to.as_str()),
        ("2026-11-01", "2026-11-30")
    );
    assert_eq!(budget.planned, "1400.00");
    assert_eq!(budget.spent, "1410.25");
    assert_eq!(budget.left, "-10.25");
    let over: Vec<(&str, &str, &str)> = view
        .attention
        .over_budget
        .iter()
        .map(|over| {
            (
                over.account.path.as_str(),
                over.planned.as_str(),
                over.spent.as_str(),
            )
        })
        .collect();
    assert_eq!(over, vec![("Expenses:Housing", "1100.00", "1200.00")]);

    // Out of the budget's dates, there is none.
    let view = overview(&app, "2027-02-01");
    assert!(view.budget.is_none());
    assert!(view.attention.over_budget.is_empty());
}

#[test]
fn an_account_in_another_currency_is_left_out_and_said_to_be() {
    let mut app = household();
    create_account(&mut app, "Euro account", "Assets", Some("EUR"));
    app.dispatch(Command::PostTransaction(PostTransaction {
        contact: None,
        date: "2026-11-10".into(),
        description: "Euros".into(),
        number: None,
        currency: None,
        notes: None,
        splits: vec![
            split("Euro account", "460.00", Some("500.00")),
            split("Checking", "-500.00", Some("-500.00")),
        ],
    }))
    .unwrap();
    let view = overview(&app, "2026-11-21");
    assert_eq!(view.left_out.len(), 1);
    assert_eq!(view.left_out[0].commodity.code, "EUR");
    assert_eq!(view.left_out[0].accounts, 1);
    // The euros left Checking, and are not counted until prices come.
    assert_eq!(view.net_worth, "5269.25");
    assert_eq!(view.attention.waiting_lines, 0);
    assert_eq!(view.attention.documents_to_review, 0);
    assert_eq!(view.attention.due_schedules, 0);
}
