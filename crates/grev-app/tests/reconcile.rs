//! Reconciling an account against a statement, driven the way the interface drives it.

use std::sync::atomic::{AtomicU64, Ordering};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use grev_app::api::{
    Command, CommandResult, EditTransaction, EnterLines, FinishReconciliation, ImportStatement,
    InboxQuery, InboxShow, NewSplit, PostTransaction, ReconcileAdjustment, ReconcileQuery,
    ReconcileState, ReconcileView, ReconciliationRef, RegisterQuery, SaveReconciliation,
    StatementFile, StatementReading, TransactionQuery,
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

/// A month's pay into Checking and a shop out of it.
fn month(app: &mut App) {
    post(
        app,
        "2026-11-01",
        "Pay",
        "Income:Salary",
        "Assets:Checking",
        "2500.00",
    );
    post(
        app,
        "2026-11-05",
        "Corner grocer",
        "Assets:Checking",
        "Expenses:Groceries",
        "54.20",
    );
}

fn view(app: &App) -> ReconcileView {
    app.reconcile_view(&ReconcileQuery {
        account: "Assets:Checking".into(),
        statement: None,
    })
    .unwrap()
}

/// Every split in Checking that is not reconciled.
fn all_splits(app: &App) -> Vec<String> {
    view(app)
        .entries
        .into_iter()
        .map(|entry| entry.split_id)
        .collect()
}

fn finish(
    app: &mut App,
    date: &str,
    closing: &str,
    splits: Vec<String>,
    adjustment: Option<ReconcileAdjustment>,
) -> Result<String, AppError> {
    let outcome = app.dispatch(Command::FinishReconciliation(FinishReconciliation {
        account: "Assets:Checking".into(),
        statement_date: date.into(),
        closing: closing.into(),
        splits,
        statement: None,
        adjustment,
    }))?;
    match outcome.result {
        CommandResult::ReconciliationFinished(created) => Ok(created.id),
        other => panic!("expected a reconciliation, got {other:?}"),
    }
}

/// Reconciles every split in Checking not yet reconciled.
fn finish_all(app: &mut App, date: &str, closing: &str) -> Result<String, AppError> {
    let splits = all_splits(app);
    finish(app, date, closing, splits, None)
}

fn reopen(app: &mut App, id: &str) -> Result<(), AppError> {
    app.dispatch(Command::ReopenReconciliation(ReconciliationRef {
        id: id.into(),
    }))?;
    Ok(())
}

fn undo(app: &mut App) {
    app.dispatch(Command::Undo).unwrap();
}

fn redo(app: &mut App) {
    app.dispatch(Command::Redo).unwrap();
}

fn assert_healthy(app: &App) {
    let verified = app.verify_view().unwrap();
    assert!(verified.healthy, "{:?}", verified.problems);
}

/// An invented statement for Checking: the month's two lines, closing at 2,445.80.
const STATEMENT: &str = "OFXHEADER:100
DATA:OFXSGML
VERSION:102
SECURITY:NONE
ENCODING:USASCII
CHARSET:1252
COMPRESSION:NONE
OLDFILEUID:NONE
NEWFILEUID:NONE

<OFX><BANKMSGSRSV1><STMTTRNRS><TRNUID>1<STMTRS><CURDEF>USD
<BANKACCTFROM><BANKID>999999999<ACCTID>RECONCILE-1<ACCTTYPE>CHECKING</BANKACCTFROM>
<BANKTRANLIST><DTSTART>20261101<DTEND>20261130
<STMTTRN><TRNTYPE>CREDIT<DTPOSTED>20261101<TRNAMT>2500.00<FITID>R-1<NAME>PAY</STMTTRN>
<STMTTRN><TRNTYPE>DEBIT<DTPOSTED>20261105<TRNAMT>-54.20<FITID>R-2<NAME>CORNER GROCER</STMTTRN>
</BANKTRANLIST>
<LEDGERBAL><BALAMT>2445.80<DTASOF>20261130</LEDGERBAL>
</STMTRS></STMTTRNRS></BANKMSGSRSV1></OFX>
";

#[test]
fn a_statement_whose_lines_are_all_in_is_offered_and_reconciled_against() {
    let mut app = book();
    month(&mut app);
    app.dispatch(Command::ImportStatement(ImportStatement {
        file: StatementFile {
            file_name: "november.ofx".into(),
            content: STANDARD.encode(STATEMENT),
        },
        reading: StatementReading::default(),
        account: "Assets:Checking".into(),
    }))
    .unwrap();
    let inbox = |app: &App| {
        app.inbox_view(&InboxQuery {
            account: None,
            show: InboxShow::All,
            filter: String::new(),
            offset: 0,
            limit: 0,
        })
        .unwrap()
    };
    // Lines still wait, so the statement is not offered yet.
    assert!(inbox(&app).reconcile.is_empty());

    // Both lines match what was typed in; entering them clears those transactions.
    app.dispatch(Command::EnterLines(EnterLines {
        lines: Vec::new(),
        ready: true,
        account: None,
    }))
    .unwrap();
    let offers = inbox(&app).reconcile;
    assert_eq!(offers.len(), 1);
    assert_eq!(
        (
            offers[0].file_name.as_str(),
            offers[0].closing.as_str(),
            offers[0].date.as_str()
        ),
        ("november.ofx", "2445.80", "2026-11-30")
    );

    let before = app.content_digest().unwrap();
    let ready = view(&app);
    assert_eq!(ready.opening, "0.00");
    assert_eq!(
        ready.statement.as_ref().map(|s| s.id.clone()),
        Some(offers[0].id.clone())
    );
    assert!(ready.entries.iter().all(|entry| entry.cleared));

    let statement = ready.statement.clone().unwrap();
    app.dispatch(Command::FinishReconciliation(FinishReconciliation {
        account: "Assets:Checking".into(),
        statement_date: statement.date.clone(),
        closing: statement.closing.clone(),
        splits: ready
            .entries
            .iter()
            .map(|entry| entry.split_id.clone())
            .collect(),
        statement: Some(statement.id.clone()),
        adjustment: None,
    }))
    .unwrap();
    let done = app.content_digest().unwrap();

    let after = view(&app);
    assert_eq!(after.opening, "2445.80");
    assert!(after.entries.is_empty());
    assert!(after.statement.is_none());
    assert_eq!(after.latest_date.as_deref(), Some("2026-11-30"));
    assert_eq!(after.reconciliations.len(), 1);
    let record = &after.reconciliations[0];
    assert_eq!(
        (
            record.opening.as_str(),
            record.closing.as_str(),
            record.splits
        ),
        ("0.00", "2445.80", 2)
    );
    assert_eq!(record.statement_file.as_deref(), Some("november.ofx"));
    assert!(record.latest && !record.changed);
    assert!(inbox(&app).reconcile.is_empty());
    let statements = app.statements_view().unwrap().statements;
    assert!(statements[0].reconciled && !statements[0].reconcilable);

    // The register shows them reconciled.
    let register = app
        .register_view(&RegisterQuery {
            account: "Assets:Checking".into(),
            filter: String::new(),
            offset: 0,
            limit: 10,
            ..Default::default()
        })
        .unwrap();
    assert_eq!(register.reconciled, "2445.80");
    assert!(
        register
            .rows
            .iter()
            .all(|row| row.state == ReconcileState::Reconciled)
    );
    assert_healthy(&app);

    undo(&mut app);
    assert_eq!(app.content_digest().unwrap(), before);
    redo(&mut app);
    assert_eq!(app.content_digest().unwrap(), done);
    assert_healthy(&app);
}

#[test]
fn finishing_needs_nothing_left_to_differ_or_an_adjustment_for_it() {
    let mut app = book();
    month(&mut app);
    let splits = all_splits(&app);

    // The statement shows 4.20 more than the two lines come to.
    let refused = finish(&mut app, "2026-11-30", "2450.00", splits.clone(), None).unwrap_err();
    assert_eq!(refused.code(), "reconcile.not_balanced");
    assert_eq!(refused.report().details["difference"], "4.20");

    let same = finish(
        &mut app,
        "2026-11-30",
        "2450.00",
        splits.clone(),
        Some(ReconcileAdjustment {
            account: "Assets:Checking".into(),
            description: None,
        }),
    )
    .unwrap_err();
    assert_eq!(same.code(), "reconcile.same_account");

    let before = app.content_digest().unwrap();
    finish(
        &mut app,
        "2026-11-30",
        "2450.00",
        splits,
        Some(ReconcileAdjustment {
            account: "Income:Other income".into(),
            description: Some("Interest the bank paid".into()),
        }),
    )
    .unwrap();
    let after = view(&app);
    assert_eq!(after.opening, "2450.00");
    assert_eq!(after.reconciliations[0].splits, 3);
    let register = app
        .register_view(&RegisterQuery {
            account: "Assets:Checking".into(),
            filter: "interest".into(),
            offset: 0,
            limit: 10,
            ..Default::default()
        })
        .unwrap();
    assert_eq!(register.rows.len(), 1);
    let adjustment = &register.rows[0];
    assert_eq!(
        (adjustment.date.as_str(), adjustment.amount.as_str()),
        ("2026-11-30", "4.20")
    );
    assert_eq!(adjustment.state, ReconcileState::Reconciled);
    assert_healthy(&app);

    // One undo takes the reconciliation and its adjustment back together.
    undo(&mut app);
    assert_eq!(app.content_digest().unwrap(), before);
    assert_healthy(&app);
}

#[test]
fn saving_for_later_clears_what_is_ticked_and_unclears_the_rest() {
    let mut app = book();
    month(&mut app);
    let entries = view(&app).entries;
    let (pay, shop) = (entries[0].split_id.clone(), entries[1].split_id.clone());

    let save = |app: &mut App, cleared: Vec<String>, uncleared: Vec<String>| {
        let outcome = app
            .dispatch(Command::SaveReconciliation(SaveReconciliation {
                account: "Assets:Checking".into(),
                cleared,
                uncleared,
            }))
            .unwrap();
        match outcome.result {
            CommandResult::ReconciliationSaved(counted) => counted.count,
            other => panic!("expected the ticks kept, got {other:?}"),
        }
    };
    assert_eq!(save(&mut app, vec![pay.clone()], vec![shop.clone()]), 1);
    let cleared: Vec<bool> = view(&app)
        .entries
        .iter()
        .map(|entry| entry.cleared)
        .collect();
    assert_eq!(cleared, [true, false]);

    assert_eq!(save(&mut app, vec![shop.clone()], vec![pay.clone()]), 2);
    let cleared: Vec<bool> = view(&app)
        .entries
        .iter()
        .map(|entry| entry.cleared)
        .collect();
    assert_eq!(cleared, [false, true]);

    // Nothing to change records nothing.
    assert_eq!(save(&mut app, vec![shop], vec![pay]), 0);
    assert_healthy(&app);
}

#[test]
fn only_the_latest_reconciliation_reopens_and_none_goes_back_before_it() {
    let mut app = book();
    month(&mut app);
    let november = finish_all(&mut app, "2026-11-30", "2445.80").unwrap();
    post(
        &mut app,
        "2026-12-01",
        "Pay",
        "Income:Salary",
        "Assets:Checking",
        "2500.00",
    );

    let early = finish_all(&mut app, "2026-11-15", "4945.80").unwrap_err();
    assert_eq!(early.code(), "reconcile.before_latest");
    assert_eq!(early.report().details["latest"], "2026-11-30");

    let december = finish_all(&mut app, "2026-12-31", "4945.80").unwrap();
    let refused = reopen(&mut app, &november).unwrap_err();
    assert_eq!(refused.code(), "reconcile.not_latest");
    assert_eq!(refused.report().details["latest"], "2026-12-31");

    let before = app.content_digest().unwrap();
    reopen(&mut app, &december).unwrap();
    let reopened = view(&app);
    assert_eq!(reopened.opening, "2445.80");
    assert_eq!(reopened.entries.len(), 1);
    assert!(reopened.entries[0].cleared);
    assert!(reopened.reconciliations[0].latest);
    // Now November's is the latest, and opens in turn.
    reopen(&mut app, &november).unwrap();
    assert_eq!(view(&app).opening, "0.00");
    assert_healthy(&app);
    undo(&mut app);
    undo(&mut app);
    assert_eq!(app.content_digest().unwrap(), before);
}

#[test]
fn a_reconciliation_shows_when_something_it_covered_has_changed_since() {
    let mut app = book();
    post(
        &mut app,
        "2026-11-01",
        "Pay",
        "Income:Salary",
        "Assets:Checking",
        "2500.00",
    );
    let shop = post(
        &mut app,
        "2026-11-05",
        "Corner grocer",
        "Assets:Checking",
        "Expenses:Groceries",
        "54.20",
    );
    finish_all(&mut app, "2026-11-30", "2445.80").unwrap();
    assert!(!view(&app).reconciliations[0].changed);

    // The shop's amount changes, with the confirmation the register asks for.
    let stored = app
        .transaction_view(&TransactionQuery { id: shop.clone() }.id)
        .unwrap();
    let splits = stored
        .splits
        .iter()
        .map(|split| NewSplit {
            id: Some(split.id.clone()),
            account: split.account_id.clone(),
            quantity: if split.quantity.starts_with('-') {
                "-60.00".into()
            } else {
                "60.00".into()
            },
            value: None,
            memo: None,
            action: None,
        })
        .collect();
    let refused = app
        .dispatch(Command::EditTransaction(EditTransaction {
            contact: None,
            id: shop.clone(),
            date: stored.date.clone(),
            description: stored.description.clone(),
            number: None,
            currency: None,
            notes: None,
            splits: Vec::clone(&splits),
            confirm_reconciled: false,
        }))
        .unwrap_err();
    assert_eq!(refused.code(), "transaction.reconciled");
    app.dispatch(Command::EditTransaction(EditTransaction {
        contact: None,
        id: shop,
        date: stored.date,
        description: stored.description,
        number: None,
        currency: None,
        notes: None,
        splits,
        confirm_reconciled: true,
    }))
    .unwrap();
    assert!(view(&app).reconciliations[0].changed);
    assert_healthy(&app);
}

#[test]
fn only_this_account_s_splits_not_yet_reconciled_can_be_ticked() {
    let mut app = book();
    month(&mut app);
    post(
        &mut app,
        "2026-11-07",
        "Cash",
        "Assets:Cash",
        "Expenses:Groceries",
        "10.00",
    );
    let cash = app
        .reconcile_view(&ReconcileQuery {
            account: "Assets:Cash".into(),
            statement: None,
        })
        .unwrap()
        .entries[0]
        .split_id
        .clone();

    let elsewhere = finish(&mut app, "2026-11-30", "-10.00", vec![cash], None).unwrap_err();
    assert_eq!(elsewhere.code(), "reconcile.split_elsewhere");

    let missing = finish(
        &mut app,
        "2026-11-30",
        "0.00",
        vec![Uuid::from_u128(7).to_string()],
        None,
    )
    .unwrap_err();
    assert_eq!(missing.code(), "reconcile.split_not_found");

    // Ticking the same split twice counts it once.
    let splits = all_splits(&app);
    let twice = [splits.clone(), splits.clone()].concat();
    finish(&mut app, "2026-11-30", "2445.80", twice, None).unwrap();
    let again = finish(&mut app, "2026-12-31", "2445.80", splits, None).unwrap_err();
    assert_eq!(again.code(), "reconcile.reconciled_already");
    assert_healthy(&app);
}
