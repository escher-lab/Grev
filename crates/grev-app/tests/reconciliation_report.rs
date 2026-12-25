//! The reconciliation report: what a reconciliation covered, what was not yet on the
//! statement on its date, and how the statement's balance comes to the book's.

use std::sync::atomic::{AtomicU64, Ordering};

use grev_app::api::{
    Command, CommandResult, EditTransaction, FinishReconciliation, NewSplit, PostTransaction,
    ReconcileQuery, ReconciliationReport, ReconciliationReportQuery, TransactionQuery,
};
use grev_app::{App, Environment, Identity, NewBook};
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

/// Moves `amount` from one account to another; returns the transaction's id.
fn post(
    app: &mut App,
    date: &str,
    description: &str,
    from: &str,
    to: &str,
    amount: &str,
) -> String {
    let outcome = app
        .dispatch(Command::PostTransaction(PostTransaction {
            contact: None,
            date: date.into(),
            description: description.into(),
            number: None,
            currency: None,
            notes: None,
            splits: vec![split(to, amount), split(from, &format!("-{amount}"))],
        }))
        .unwrap();
    match outcome.result {
        CommandResult::TransactionPosted(created) => created.id,
        other => panic!("expected a posting, got {other:?}"),
    }
}

/// Reconciles Checking to `date` and `closing`, covering the transactions named.
fn reconcile(app: &mut App, date: &str, closing: &str, transactions: &[&str]) -> String {
    let entries = app
        .reconcile_view(&ReconcileQuery {
            account: "Checking".into(),
            statement: None,
        })
        .unwrap()
        .entries;
    let splits = entries
        .iter()
        .filter(|entry| transactions.contains(&entry.transaction_id.as_str()))
        .map(|entry| entry.split_id.clone())
        .collect();
    let outcome = app
        .dispatch(Command::FinishReconciliation(FinishReconciliation {
            account: "Checking".into(),
            statement_date: date.into(),
            closing: closing.into(),
            splits,
            statement: None,
            adjustment: None,
        }))
        .unwrap();
    match outcome.result {
        CommandResult::ReconciliationFinished(created) => created.id,
        other => panic!("expected a reconciliation, got {other:?}"),
    }
}

fn report(app: &App, reconciliation: Option<&str>) -> ReconciliationReport {
    app.reconciliation_report(&ReconciliationReportQuery {
        account: Some("Checking".into()),
        reconciliation: reconciliation.map(Into::into),
    })
    .unwrap()
    .report
    .expect("Checking has been reconciled")
}

/// October and November: the rent and a deposit made at the end of October reach the bank in
/// November, and a payment at the end of November is still on its way.
struct Months {
    app: App,
    october: String,
    november: String,
    shop: String,
}

fn two_months() -> Months {
    let mut app = book();
    let pay = post(
        &mut app,
        "2026-10-01",
        "Pay",
        "Salary",
        "Checking",
        "2500.00",
    );
    let shop = post(
        &mut app,
        "2026-10-05",
        "Corner grocer",
        "Checking",
        "Groceries",
        "54.20",
    );
    let rent = post(
        &mut app,
        "2026-10-30",
        "Rent",
        "Checking",
        "Housing",
        "1200.00",
    );
    let deposit = post(
        &mut app,
        "2026-10-31",
        "Cash paid in",
        "Cash",
        "Checking",
        "100.00",
    );
    let october = reconcile(&mut app, "2026-10-31", "2445.80", &[&pay, &shop]);
    let market = post(
        &mut app,
        "2026-11-03",
        "Market",
        "Checking",
        "Groceries",
        "30.00",
    );
    post(
        &mut app,
        "2026-11-29",
        "Dinner",
        "Checking",
        "Dining out",
        "45.00",
    );
    let november = reconcile(
        &mut app,
        "2026-11-30",
        "1315.80",
        &[&rent, &deposit, &market],
    );
    Months {
        app,
        october,
        november,
        shop,
    }
}

#[test]
fn a_reconciliation_s_statement_comes_to_the_book_s_balance() {
    let months = two_months();
    let october = report(&months.app, Some(&months.october));

    assert_eq!(october.statement_date, "2026-10-31");
    assert_eq!(
        (october.opening.as_str(), october.closing.as_str()),
        ("0.00", "2445.80")
    );
    let covered: Vec<&str> = october
        .covered
        .iter()
        .map(|line| line.description.as_str())
        .collect();
    assert_eq!(covered, ["Pay", "Corner grocer"]);
    assert_eq!(
        (october.added.as_str(), october.taken_off.as_str()),
        ("2500.00", "-54.20")
    );

    // The rent and the deposit were not yet on October's statement; November's covered them.
    let outstanding: Vec<(&str, &str, Option<&str>)> = october
        .outstanding
        .iter()
        .map(|line| {
            (
                line.description.as_str(),
                line.amount.as_str(),
                line.reconciled_on.as_deref(),
            )
        })
        .collect();
    assert_eq!(
        outstanding,
        [
            ("Rent", "-1200.00", Some("2026-11-30")),
            ("Cash paid in", "100.00", Some("2026-11-30")),
        ]
    );
    assert_eq!(october.outstanding_added, "100.00");
    assert_eq!(october.outstanding_taken_off, "-1200.00");
    assert_eq!(october.booked_later, "0.00");
    // 2,445.80 on the statement, with 100.00 in and 1,200.00 out still to come.
    assert_eq!(october.book_balance, "1345.80");
    assert_eq!(october.difference, "0.00");
    assert!(!october.changed);
}

#[test]
fn the_latest_is_shown_unless_another_is_chosen() {
    let months = two_months();
    let view = months
        .app
        .reconciliation_report(&ReconciliationReportQuery::default())
        .unwrap();
    assert_eq!(
        view.account.as_ref().map(|account| account.path.as_str()),
        Some("Assets:Checking")
    );
    assert_eq!(view.accounts.len(), 1);
    let dates: Vec<&str> = view
        .reconciliations
        .iter()
        .map(|choice| choice.statement_date.as_str())
        .collect();
    assert_eq!(dates, ["2026-11-30", "2026-10-31"]);
    let november = view.report.expect("the latest");
    assert_eq!(november.id, months.november);
    assert_eq!(november.covered.len(), 3);
    assert_eq!(
        (november.added.as_str(), november.taken_off.as_str()),
        ("100.00", "-1230.00")
    );
    // The dinner is still on its way, not covered since.
    assert_eq!(november.outstanding.len(), 1);
    assert_eq!(november.outstanding[0].reconciled_on, None);
    assert_eq!(november.book_balance, "1270.80");
    assert_eq!(november.difference, "0.00");
}

#[test]
fn a_reconciliation_changed_since_no_longer_adds_up_and_says_so() {
    let mut months = two_months();
    let app = &mut months.app;
    let stored = app
        .transaction_view(
            &TransactionQuery {
                id: months.shop.clone(),
            }
            .id,
        )
        .unwrap();
    let splits = stored
        .splits
        .iter()
        .map(|split| NewSplit {
            id: Some(split.id.clone()),
            account: split.account_id.clone(),
            quantity: if split.quantity.starts_with('-') {
                "-64.20".into()
            } else {
                "64.20".into()
            },
            value: None,
            memo: None,
            action: None,
        })
        .collect();
    app.dispatch(Command::EditTransaction(EditTransaction {
        contact: None,
        id: months.shop.clone(),
        date: stored.date,
        description: stored.description,
        number: None,
        currency: None,
        notes: None,
        splits,
        confirm_reconciled: true,
    }))
    .unwrap();
    let october = report(app, Some(&months.october));
    assert!(october.changed);
    // The book now has 10.00 less than the statement said.
    assert_eq!(october.difference, "10.00");
}

#[test]
fn an_account_never_reconciled_has_nothing_to_set_out() {
    let app = book();
    let view = app
        .reconciliation_report(&ReconciliationReportQuery::default())
        .unwrap();
    assert!(view.accounts.is_empty());
    assert!(view.account.is_none());
    let savings = app
        .reconciliation_report(&ReconciliationReportQuery {
            account: Some("Savings".into()),
            reconciliation: None,
        })
        .unwrap();
    assert!(savings.reconciliations.is_empty());
    assert!(savings.report.is_none());
    let missing = app
        .reconciliation_report(&ReconciliationReportQuery {
            account: Some("Savings".into()),
            reconciliation: Some("not-an-id".into()),
        })
        .unwrap_err();
    assert_eq!(missing.code(), "reconcile.not_found");
}

#[test]
fn the_spread_sample_reconciles_checking_month_by_month_and_each_adds_up() {
    let dir = tempfile::tempdir().unwrap();
    let identity = Identity {
        device_id: "device-a".into(),
        actor: "tester".into(),
    };
    let app = App::create_spread_sample_with(
        &dir.path().join("book"),
        &grev_app::SpreadSpec {
            transactions: 1_500,
            years: 1,
            seed: 7,
            until: grev_domain::Date::constant(2026, 11, 20),
            securities: 0,
        },
        identity,
        Box::<TestEnvironment>::default(),
    )
    .unwrap();
    let view = app
        .reconciliation_report(&ReconciliationReportQuery {
            account: Some("Assets:Current:Checking".into()),
            reconciliation: None,
        })
        .unwrap();
    // Reconciled to the end of the month before last.
    assert_eq!(view.reconciliations[0].statement_date, "2026-09-30");
    assert!(view.reconciliations.len() >= 10);
    let mut carried = 0;
    for choice in &view.reconciliations {
        let report = report_of(&app, &choice.id);
        assert_eq!(report.difference, "0.00", "{}", choice.statement_date);
        assert!(!report.changed);
        carried += report
            .outstanding
            .iter()
            .filter(|line| line.reconciled_on.is_some())
            .count();
    }
    // Lines at the end of a month reach the next month's statement.
    assert!(carried > 0);
    assert!(app.verify_view().unwrap().healthy);
}

fn report_of(app: &App, id: &str) -> ReconciliationReport {
    app.reconciliation_report(&ReconciliationReportQuery {
        account: Some("Assets:Current:Checking".into()),
        reconciliation: Some(id.into()),
    })
    .unwrap()
    .report
    .unwrap()
}

#[test]
fn a_card_reads_as_its_statement_does_charges_adding_and_payments_taking_off() {
    let mut app = book();
    let bookshop = post(
        &mut app,
        "2026-10-03",
        "Bookshop",
        "Credit card",
        "Dining out",
        "40.00",
    );
    let cafe = post(
        &mut app,
        "2026-10-15",
        "Cafe",
        "Credit card",
        "Dining out",
        "25.00",
    );
    post(
        &mut app,
        "2026-10-20",
        "Card payment",
        "Checking",
        "Credit card",
        "40.00",
    );
    let entries = app
        .reconcile_view(&ReconcileQuery {
            account: "Credit card".into(),
            statement: None,
        })
        .unwrap()
        .entries;
    let splits = entries
        .iter()
        .filter(|entry| [&bookshop, &cafe].contains(&&entry.transaction_id))
        .map(|entry| entry.split_id.clone())
        .collect();
    app.dispatch(Command::FinishReconciliation(FinishReconciliation {
        account: "Credit card".into(),
        statement_date: "2026-10-31".into(),
        closing: "65.00".into(),
        splits,
        statement: None,
        adjustment: None,
    }))
    .unwrap();

    let card = app
        .reconciliation_report(&ReconciliationReportQuery {
            account: Some("Credit card".into()),
            reconciliation: None,
        })
        .unwrap()
        .report
        .unwrap();
    assert_eq!(card.closing, "65.00");
    assert_eq!(
        (card.added.as_str(), card.taken_off.as_str()),
        ("65.00", "0.00")
    );
    assert_eq!(card.covered[0].amount, "40.00");
    // The payment had not reached the card's statement.
    assert_eq!(card.outstanding.len(), 1);
    assert_eq!(card.outstanding[0].amount, "-40.00");
    assert_eq!(card.outstanding_taken_off, "-40.00");
    assert_eq!(card.book_balance, "25.00");
    assert_eq!(card.difference, "0.00");
}
