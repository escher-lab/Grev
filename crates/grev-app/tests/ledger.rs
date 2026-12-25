//! The register and everything a person does in it: filtering, editing, deleting,
//! clearing, autocomplete and history. Driven the way the interface drives it.

use std::sync::atomic::{AtomicU64, Ordering};

use grev_app::api::{
    AccountKind, ChangeKind, Command, CommandResult, CreateAccount, DeleteTransaction,
    EditTransaction, NewSplit, OtherAccount, OtherSide, PostTransaction, ReconcileState,
    RegisterQuery, RegisterView, SetCleared, SuggestQuery, TransactionChange, TransactionView,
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

/// Posts a transfer and returns the new transaction's id.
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

fn register(app: &App, account: &str, filter: &str) -> RegisterView {
    app.register_view(&RegisterQuery {
        account: account.into(),
        filter: filter.into(),
        offset: 0,
        limit: 1_000,
        ..Default::default()
    })
    .unwrap()
}

fn descriptions(view: &RegisterView) -> Vec<&str> {
    view.rows
        .iter()
        .map(|row| row.description.as_str())
        .collect()
}

fn transaction(app: &App, id: &str) -> TransactionView {
    app.transaction_view(id).unwrap()
}

/// The transaction as an edit request, unchanged.
fn as_edit(view: &TransactionView) -> EditTransaction {
    EditTransaction {
        contact: None,
        id: view.id.clone(),
        date: view.date.clone(),
        description: view.description.clone(),
        number: None,
        notes: None,
        currency: None,
        splits: view
            .splits
            .iter()
            .map(|split| NewSplit {
                id: Some(split.id.clone()),
                account: split.account_id.clone(),
                quantity: split.quantity.clone(),
                value: None,
                memo: None,
                action: None,
            })
            .collect(),
        confirm_reconciled: false,
    }
}

fn code(result: Result<impl std::fmt::Debug, AppError>) -> &'static str {
    result
        .expect_err("the command should have been refused")
        .code()
}

/// Pay, then a shop, then dinner on the card.
fn month(app: &mut App) -> (String, String, String) {
    let pay = post(
        app,
        "2026-11-01",
        "November pay",
        "Salary",
        "Checking",
        "2500.00",
    );
    let shop = post(
        app,
        "2026-11-14",
        "Weekly shop",
        "Checking",
        "Groceries",
        "54.20",
    );
    let dinner = post(
        app,
        "2026-11-15",
        "Dinner out",
        "Credit card",
        "Dining out",
        "80.00",
    );
    (pay, shop, dinner)
}

// ---------------------------------------------------------------------------------------
// The register
// ---------------------------------------------------------------------------------------

#[test]
fn the_register_shows_each_transaction_with_the_balance_after_it() {
    let mut app = book();
    // Entered out of date order on purpose.
    post(
        &mut app,
        "2026-11-14",
        "Weekly shop",
        "Checking",
        "Groceries",
        "54.20",
    );
    post(
        &mut app,
        "2026-11-01",
        "November pay",
        "Salary",
        "Checking",
        "2500.00",
    );

    let view = register(&app, "Checking", "");

    assert_eq!(descriptions(&view), ["November pay", "Weekly shop"]);
    let amounts: Vec<(&str, &str)> = view
        .rows
        .iter()
        .map(|row| (row.amount.as_str(), row.balance.as_str()))
        .collect();
    assert_eq!(amounts, [("2500.00", "2500.00"), ("-54.20", "2445.80")]);
    assert_eq!(view.rows[0].date, "2026-11-01");
    assert_eq!(view.rows[1].index, 1);
    assert_eq!(
        view.rows[0].other,
        OtherSide::Account(OtherAccount {
            id: view.rows[0].other_id(),
            path: "Income:Salary".into()
        })
    );
    assert_eq!((view.total_count, view.match_count, view.offset), (2, 2, 0));
    assert_eq!(view.balance, "2445.80");
    assert_eq!(view.account.path, "Assets:Checking");
    assert_eq!(view.account.kind, AccountKind::Asset);
}

trait OtherId {
    fn other_id(&self) -> String;
}

impl OtherId for grev_app::api::RegisterRow {
    fn other_id(&self) -> String {
        match &self.other {
            OtherSide::Account(other) => other.id.clone(),
            _ => String::new(),
        }
    }
}

#[test]
fn a_credit_account_s_balance_reads_as_what_is_owed() {
    let mut app = book();
    month(&mut app);

    let card = register(&app, "Credit card", "");

    assert_eq!(card.rows[0].amount, "-80.00");
    assert_eq!(card.rows[0].balance, "80.00");
    assert_eq!(card.balance, "80.00");
}

#[test]
fn the_register_is_read_a_window_at_a_time() {
    let mut app = book();
    for day in 1..=28 {
        post(
            &mut app,
            &format!("2026-02-{day:02}"),
            &format!("Coffee {day}"),
            "Checking",
            "Dining out",
            "3.00",
        );
    }

    let window = app
        .register_view(&RegisterQuery {
            account: "Checking".into(),
            filter: String::new(),
            offset: 10,
            limit: 5,
            ..Default::default()
        })
        .unwrap();

    assert_eq!(
        descriptions(&window),
        [
            "Coffee 11",
            "Coffee 12",
            "Coffee 13",
            "Coffee 14",
            "Coffee 15"
        ]
    );
    assert_eq!(window.rows[0].index, 10);
    assert_eq!(window.rows[0].balance, "-33.00");
    assert_eq!(
        (window.total_count, window.match_count, window.offset),
        (28, 28, 10)
    );

    let beyond = app
        .register_view(&RegisterQuery {
            account: "Checking".into(),
            filter: String::new(),
            offset: 500,
            limit: 5,
            ..Default::default()
        })
        .unwrap();
    assert!(beyond.rows.is_empty());
    assert_eq!(beyond.offset, 28);
}

#[test]
fn a_filter_keeps_matching_rows_but_balances_still_count_everything() {
    let mut app = book();
    month(&mut app);
    post(
        &mut app,
        "2026-11-20",
        "Weekly shop",
        "Checking",
        "Groceries",
        "61.10",
    );

    let shops = register(&app, "Checking", "shop");
    assert_eq!(descriptions(&shops), ["Weekly shop", "Weekly shop"]);
    // The first shop's balance is after the pay, which the filter hides.
    assert_eq!(shops.rows[0].balance, "2445.80");
    assert_eq!(shops.rows[0].index, 0);
    assert_eq!((shops.total_count, shops.match_count), (3, 2));

    assert_eq!(
        descriptions(&register(&app, "Checking", "account:groceries amount>60")),
        ["Weekly shop"]
    );
    assert_eq!(
        descriptions(&register(&app, "Checking", "from:2026-11-10 to:2026-11-15")),
        ["Weekly shop"]
    );

    let odd = register(&app, "Checking", "shop amount>lots");
    assert_eq!(odd.ignored, ["amount>lots"]);
    assert_eq!(odd.match_count, 2);
}

#[test]
fn a_transaction_with_several_other_accounts_is_shown_as_split() {
    let mut app = book();
    app.dispatch(Command::PostTransaction(PostTransaction {
        contact: None,
        date: "2026-11-02".into(),
        description: "Supermarket".into(),
        number: Some("101".into()),
        currency: None,
        notes: None,
        splits: vec![
            split("Checking", "-90.00"),
            split("Groceries", "70.00"),
            split("Health", "20.00"),
        ],
    }))
    .unwrap();

    let row = &register(&app, "Checking", "").rows[0];

    assert_eq!(
        row.other,
        OtherSide::Split(grev_app::api::SplitCount { count: 2 })
    );
    assert_eq!(row.number.as_deref(), Some("101"));
    assert!(row.simple);
    assert_eq!(
        descriptions(&register(&app, "Checking", "account:health")),
        ["Supermarket"]
    );
}

#[test]
fn a_transaction_across_currencies_is_not_edited_in_place() {
    let mut app = book();
    app.dispatch(Command::CreateAccount(CreateAccount {
        name: "Euro account".into(),
        parent: Some("Assets".into()),
        kind: None,
        commodity: Some("EUR".into()),
        code: None,
        placeholder: false,
        ..Default::default()
    }))
    .unwrap();
    app.dispatch(Command::PostTransaction(PostTransaction {
        contact: None,
        date: "2026-11-02".into(),
        description: "Buy euros".into(),
        number: None,
        currency: None,
        notes: None,
        splits: vec![
            NewSplit {
                value: Some("108.50".into()),
                ..split("Euro account", "100.00")
            },
            split("Checking", "-108.50"),
        ],
    }))
    .unwrap();

    assert!(!register(&app, "Checking", "").rows[0].simple);
    let euros = register(&app, "Euro account", "");
    assert_eq!(euros.rows[0].amount, "100.00");
    assert_eq!(euros.account.commodity.code, "EUR");
}

// ---------------------------------------------------------------------------------------
// Editing, deleting and clearing
// ---------------------------------------------------------------------------------------

#[test]
fn an_edit_changes_the_amount_and_the_other_account_and_undo_puts_it_back() {
    let mut app = book();
    let (_, shop, _) = month(&mut app);
    let before = transaction(&app, &shop);

    let mut edit = as_edit(&before);
    edit.description = "Weekly shop at the market".into();
    edit.splits[0].account = "Expenses:Dining out".into();
    edit.splits[0].quantity = "60.00".into();
    edit.splits[1].quantity = "-60.00".into();
    let outcome = app.dispatch(Command::EditTransaction(edit)).unwrap();

    assert!(matches!(
        outcome.result,
        CommandResult::TransactionEdited(_)
    ));
    assert_eq!(
        outcome.undo.undo.as_ref().unwrap().command,
        "transaction.edit"
    );
    let after = transaction(&app, &shop);
    assert_eq!(after.description, "Weekly shop at the market");
    assert_eq!(after.splits[0].account_path, "Expenses:Dining out");
    assert_eq!(after.splits[0].quantity, "60.00");
    // The splits kept their ids.
    assert_eq!(after.splits[0].id, before.splits[0].id);
    assert_eq!(register(&app, "Checking", "").balance, "2440.00");

    app.dispatch(Command::Undo).unwrap();
    assert_eq!(transaction(&app, &shop), before);
}

#[test]
fn an_edit_keeps_what_it_does_not_mention() {
    let mut app = book();
    let id = app
        .dispatch(Command::PostTransaction(PostTransaction {
            contact: None,
            date: "2026-11-02".into(),
            description: "Pharmacy".into(),
            number: Some("7".into()),
            currency: None,
            notes: Some("Prescription".into()),
            splits: vec![
                NewSplit {
                    memo: Some("Card".into()),
                    ..split("Checking", "-12.00")
                },
                split("Health", "12.00"),
            ],
        }))
        .map(|outcome| match outcome.result {
            CommandResult::TransactionPosted(created) => created.id,
            _ => unreachable!(),
        })
        .unwrap();

    let mut edit = as_edit(&transaction(&app, &id));
    edit.date = "2026-11-03".into();
    app.dispatch(Command::EditTransaction(edit)).unwrap();

    let after = transaction(&app, &id);
    assert_eq!(after.date, "2026-11-03");
    assert_eq!(after.number.as_deref(), Some("7"));
    assert_eq!(after.notes, "Prescription");
    assert_eq!(after.splits[0].memo, "Card");

    let mut clear_number = as_edit(&after);
    clear_number.number = Some(String::new());
    app.dispatch(Command::EditTransaction(clear_number))
        .unwrap();
    assert_eq!(transaction(&app, &id).number, None);
}

#[test]
fn an_edit_can_add_and_remove_splits_but_must_still_balance() {
    let mut app = book();
    let (_, shop, _) = month(&mut app);
    let view = transaction(&app, &shop);

    let mut lopsided = as_edit(&view);
    lopsided.splits[0].quantity = "50.00".into();
    assert_eq!(
        code(app.dispatch(Command::EditTransaction(lopsided))),
        "transaction.unbalanced"
    );

    let mut divided = as_edit(&view);
    divided.splits[0].quantity = "40.00".into();
    divided.splits.push(split("Health", "14.20"));
    app.dispatch(Command::EditTransaction(divided)).unwrap();
    assert_eq!(transaction(&app, &shop).splits.len(), 3);

    let mut back = as_edit(&transaction(&app, &shop));
    back.splits.pop();
    back.splits[0].quantity = "54.20".into();
    app.dispatch(Command::EditTransaction(back)).unwrap();
    assert_eq!(transaction(&app, &shop).splits.len(), 2);
}

#[test]
fn an_edit_cannot_borrow_a_split_from_another_transaction() {
    let mut app = book();
    let (pay, shop, _) = month(&mut app);
    let pay_split = transaction(&app, &pay).splits[0].id.clone();

    let mut edit = as_edit(&transaction(&app, &shop));
    edit.splits[0].id = Some(pay_split);
    assert_eq!(
        code(app.dispatch(Command::EditTransaction(edit))),
        "transaction.unknown_split"
    );

    let mut missing = as_edit(&transaction(&app, &shop));
    missing.id = Uuid::from_u128(77).to_string();
    assert_eq!(
        code(app.dispatch(Command::EditTransaction(missing))),
        "transaction.not_found"
    );
}

#[test]
fn deleting_a_transaction_takes_it_out_of_the_register_and_undo_brings_it_back() {
    let mut app = book();
    let (_, shop, _) = month(&mut app);

    let outcome = app
        .dispatch(Command::DeleteTransaction(DeleteTransaction {
            id: shop.clone(),
            confirm_reconciled: false,
        }))
        .unwrap();

    assert!(matches!(
        outcome.result,
        CommandResult::TransactionDeleted(_)
    ));
    assert_eq!(outcome.undo.undo.as_ref().unwrap().detail, "Weekly shop");
    assert_eq!(
        descriptions(&register(&app, "Checking", "")),
        ["November pay"]
    );

    app.dispatch(Command::Undo).unwrap();
    assert_eq!(
        descriptions(&register(&app, "Checking", "")),
        ["November pay", "Weekly shop"]
    );
}

#[test]
fn clearing_marks_the_row_and_adds_to_the_cleared_balance() {
    let mut app = book();
    let (pay, shop, _) = month(&mut app);

    for id in [&pay, &shop] {
        app.dispatch(Command::SetCleared(SetCleared {
            transaction: id.clone(),
            account: "Checking".into(),
            cleared: true,
        }))
        .unwrap();
    }
    app.dispatch(Command::SetCleared(SetCleared {
        transaction: shop.clone(),
        account: "Checking".into(),
        cleared: false,
    }))
    .unwrap();

    let view = register(&app, "Checking", "");
    let states: Vec<ReconcileState> = view.rows.iter().map(|row| row.state).collect();
    assert_eq!(
        states,
        [ReconcileState::Cleared, ReconcileState::Unreconciled]
    );
    assert_eq!(view.cleared, "2500.00");
    assert_eq!(view.reconciled, "0.00");
    assert_eq!(
        descriptions(&register(&app, "Checking", "state:cleared")),
        ["November pay"]
    );
    // The other side of the transaction is untouched.
    assert_eq!(
        transaction(&app, &pay).splits[1].state,
        ReconcileState::Unreconciled
    );

    assert_eq!(
        code(app.dispatch(Command::SetCleared(SetCleared {
            transaction: shop,
            account: "Savings".into(),
            cleared: true,
        }))),
        "transaction.account_not_involved"
    );
}

// ---------------------------------------------------------------------------------------
// Autocomplete and history
// ---------------------------------------------------------------------------------------

#[test]
fn autocomplete_offers_the_latest_transaction_for_each_matching_description() {
    let mut app = book();
    post(
        &mut app,
        "2026-10-01",
        "Weekly shop",
        "Checking",
        "Groceries",
        "40.00",
    );
    post(
        &mut app,
        "2026-11-01",
        "Weekly shop",
        "Checking",
        "Groceries",
        "54.20",
    );
    post(
        &mut app,
        "2026-11-02",
        "Water bill",
        "Checking",
        "Utilities",
        "31.00",
    );
    post(
        &mut app,
        "2026-11-03",
        "Wages",
        "Salary",
        "Savings",
        "100.00",
    );

    let offered = app
        .suggest(&SuggestQuery {
            text: "w".into(),
            account: Some("Checking".into()),
            limit: 10,
        })
        .unwrap();

    let found: Vec<(&str, &str)> = offered
        .transactions
        .iter()
        .map(|view| (view.description.as_str(), view.splits[0].quantity.as_str()))
        .collect();
    assert_eq!(found, [("Water bill", "31.00"), ("Weekly shop", "54.20")]);

    let empty = app
        .suggest(&SuggestQuery {
            text: "  ".into(),
            account: None,
            limit: 10,
        })
        .unwrap();
    assert!(empty.transactions.is_empty());
}

#[test]
fn a_transaction_s_history_says_what_changed_and_how() {
    let mut app = book();
    let (_, shop, _) = month(&mut app);
    let mut edit = as_edit(&transaction(&app, &shop));
    edit.description = "Weekly shop at the market".into();
    edit.splits[0].quantity = "60.00".into();
    edit.splits[1].quantity = "-60.00".into();
    app.dispatch(Command::EditTransaction(edit)).unwrap();
    app.dispatch(Command::SetCleared(SetCleared {
        transaction: shop.clone(),
        account: "Checking".into(),
        cleared: true,
    }))
    .unwrap();

    let history = app.transaction_history_view(&shop).unwrap();

    let kinds: Vec<(ChangeKind, &str)> = history
        .entries
        .iter()
        .map(|entry| (entry.change_set.kind, entry.change_set.command.as_str()))
        .collect();
    assert_eq!(
        kinds,
        [
            (ChangeKind::Do, "transaction.post"),
            (ChangeKind::Do, "transaction.edit"),
            (ChangeKind::Do, "transaction.clear"),
        ]
    );

    let created = &history.entries[0].changes;
    assert_eq!(created[0], TransactionChange::Created);
    assert!(
        matches!(&created[1], TransactionChange::SplitAdded(added) if added.account == "Expenses:Groceries" && added.amount == "54.20" && added.commodity == "USD")
    );

    let edited = &history.entries[1].changes;
    assert!(
        matches!(&edited[0], TransactionChange::Field(field) if field.field == "description" && field.before == "Weekly shop" && field.after == "Weekly shop at the market")
    );
    let amounts: Vec<(&str, &str)> = edited[1..]
        .iter()
        .map(|change| match change {
            TransactionChange::SplitChanged(split) => {
                assert_eq!(split.field, "amount");
                (split.before.as_str(), split.after.as_str())
            }
            other => panic!("expected a split change, got {other:?}"),
        })
        .collect();
    assert_eq!(amounts, [("54.20", "60.00"), ("-54.20", "-60.00")]);

    let cleared = &history.entries[2].changes;
    assert!(
        matches!(&cleared[0], TransactionChange::SplitChanged(split) if split.field == "state" && split.after == "cleared" && split.account == "Assets:Checking")
    );

    assert_eq!(
        code(app.transaction_history_view(&Uuid::from_u128(5).to_string())),
        "transaction.not_found"
    );
}

#[test]
fn register_queries_and_answers_have_a_stable_json_shape() {
    let mut app = book();
    month(&mut app);

    let query: grev_app::api::Query = serde_json::from_value(serde_json::json!({
        "type": "register",
        "account": "Checking",
        "filter": "shop",
        "offset": 0,
        "limit": 50
    }))
    .unwrap();
    let answer = serde_json::to_value(app.query(query).unwrap()).unwrap();

    assert_eq!(answer["type"], "register");
    assert_eq!(answer["matchCount"], 1);
    let row = &answer["rows"][0];
    assert_eq!(row["description"], "Weekly shop");
    assert_eq!(row["amount"], "-54.20");
    assert_eq!(row["state"], "unreconciled");
    assert_eq!(row["other"]["type"], "account");
    assert_eq!(row["other"]["path"], "Expenses:Groceries");
    assert_eq!(row["simple"], true);

    let edit: Command = serde_json::from_value(serde_json::json!({
        "type": "editTransaction",
        "id": row["transactionId"],
        "date": "2026-11-14",
        "description": "Weekly shop",
        "splits": [
            { "account": "Groceries", "quantity": "54.20" },
            { "account": "Checking", "quantity": "-54.20" }
        ]
    }))
    .unwrap();
    assert!(matches!(
        edit,
        Command::EditTransaction(EditTransaction {
            confirm_reconciled: false,
            ..
        })
    ));
}
