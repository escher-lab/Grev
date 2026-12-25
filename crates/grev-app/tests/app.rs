//! The application service, driven the way the interface and the command line drive it:
//! commands in, answers out.

use std::sync::atomic::{AtomicU64, Ordering};

use grev_app::api::{
    AccountKind, AccountView, AccountsView, Answer, ChangeKind, Command, CommandResult,
    CreateAccount, HistoryQuery, NewSplit, Outcome, PostTransaction, Query, Reversible,
};
use grev_app::{App, AppError, Environment, Identity, NewBook, commands};
use grev_domain::ErrorCode;
use jiff::Timestamp;
use uuid::Uuid;

/// A clock that ticks once per reading and ids that count up, so a test is repeatable.
#[derive(Default)]
struct TestEnvironment {
    ticks: AtomicU64,
}

impl TestEnvironment {
    fn tick(&self) -> u64 {
        self.ticks.fetch_add(1, Ordering::Relaxed) + 1
    }
}

impl Environment for TestEnvironment {
    fn now(&self) -> Timestamp {
        Timestamp::from_second(1_800_000_000 + self.tick() as i64).unwrap()
    }

    fn new_uuid(&self) -> Uuid {
        Uuid::from_u128(u128::from(self.tick()))
    }
}

fn identity() -> Identity {
    Identity {
        device_id: "device-a".into(),
        actor: "tester".into(),
    }
}

fn new_book() -> NewBook {
    NewBook {
        name: "Household".into(),
        currency: "USD".into(),
        chart: Some("household".to_owned()),
    }
}

fn book() -> App {
    App::in_memory(&new_book(), identity(), Box::<TestEnvironment>::default()).unwrap()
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

fn transaction(description: &str, splits: Vec<NewSplit>) -> Command {
    Command::PostTransaction(PostTransaction {
        contact: None,
        date: "2026-11-16".into(),
        description: description.into(),
        number: None,
        currency: None,
        notes: None,
        splits,
    })
}

/// Moves `amount` out of one account and into another.
fn transfer(app: &mut App, description: &str, from: &str, to: &str, amount: &str) -> Outcome {
    let splits = vec![split(to, amount), split(from, &format!("-{amount}"))];
    app.dispatch(transaction(description, splits)).unwrap()
}

fn account(name: &str, parent: Option<&str>) -> CreateAccount {
    CreateAccount {
        name: name.into(),
        parent: parent.map(str::to_owned),
        kind: None,
        commodity: None,
        code: None,
        placeholder: false,
        ..Default::default()
    }
}

fn accounts(app: &App) -> AccountsView {
    match app.query(Query::Accounts).unwrap() {
        Answer::Accounts(view) => view,
        other => panic!("expected accounts, got {other:?}"),
    }
}

fn find<'a>(view: &'a AccountsView, path: &str) -> &'a AccountView {
    view.accounts
        .iter()
        .find(|account| account.path == path)
        .unwrap_or_else(|| panic!("no account at `{path}`"))
}

fn code_of(result: Result<Outcome, AppError>) -> &'static str {
    result
        .expect_err("the command should have been refused")
        .code()
}

// ---------------------------------------------------------------------------------------
// A new book
// ---------------------------------------------------------------------------------------

#[test]
fn a_new_book_opens_with_a_chart_of_accounts_and_nothing_in_it() {
    let app = book();
    let view = accounts(&app);

    let top: Vec<&str> = view
        .accounts
        .iter()
        .filter(|a| a.depth == 0)
        .map(|a| a.name.as_str())
        .collect();
    assert_eq!(
        top,
        ["Assets", "Liabilities", "Equity", "Income", "Expenses"]
    );

    let assets = find(&view, "Assets");
    assert!(assets.placeholder && assets.has_children);
    assert_eq!(assets.kind, AccountKind::Asset);

    let checking = find(&view, "Assets:Checking");
    assert_eq!(
        (checking.depth, checking.has_children, checking.placeholder),
        (1, false, false)
    );
    assert_eq!(checking.parent_id.as_deref(), Some(assets.id.as_str()));
    assert_eq!(checking.balance, "0.00");
    assert_eq!(checking.commodity.code, "USD");

    assert_eq!(view.base_currency.code, "USD");
    assert_eq!(view.base_currency.scale, 2);
    assert_eq!(
        (
            view.totals.assets.as_str(),
            view.totals.liabilities.as_str(),
            view.totals.net_worth.as_str()
        ),
        ("0.00", "0.00", "0.00")
    );
}

#[test]
fn accounts_come_out_parents_first_in_the_order_they_are_shown() {
    let app = book();
    let paths: Vec<String> = accounts(&app)
        .accounts
        .into_iter()
        .map(|a| a.path)
        .collect();
    assert_eq!(
        &paths[..6],
        [
            "Assets",
            "Assets:Checking",
            "Assets:Savings",
            "Assets:Cash",
            "Liabilities",
            "Liabilities:Credit card"
        ]
    );
}

#[test]
fn a_book_needs_a_name_and_a_currency_the_engine_knows() {
    let environment = || Box::<TestEnvironment>::default();
    let nameless = NewBook {
        name: "   ".into(),
        ..new_book()
    };
    assert_eq!(
        App::in_memory(&nameless, identity(), environment())
            .err()
            .map(|e| e.code()),
        Some("book.name_required")
    );
    let unknown = NewBook {
        currency: "ZZZ".into(),
        ..new_book()
    };
    assert_eq!(
        App::in_memory(&unknown, identity(), environment())
            .err()
            .map(|e| e.code()),
        Some("book.unknown_currency")
    );
}

// ---------------------------------------------------------------------------------------
// Posting
// ---------------------------------------------------------------------------------------

#[test]
fn balances_are_shown_the_way_a_person_reads_them() {
    let mut app = book();
    transfer(
        &mut app,
        "November pay",
        "Income:Salary",
        "Assets:Checking",
        "2500.00",
    );
    transfer(&mut app, "Weekly shop", "Checking", "Groceries", "54.20");
    transfer(&mut app, "Dinner", "Credit card", "Dining out", "80.00");

    let view = accounts(&app);
    // Income earned and money owed read as positive, though the ledger stores credits
    // as negative numbers.
    assert_eq!(find(&view, "Income:Salary").balance, "2500.00");
    assert_eq!(find(&view, "Liabilities:Credit card").balance, "80.00");
    assert_eq!(find(&view, "Assets:Checking").balance, "2445.80");
    assert_eq!(find(&view, "Expenses:Groceries").balance, "54.20");

    // A group totals its accounts.
    assert_eq!(find(&view, "Assets").balance, "0.00");
    assert_eq!(find(&view, "Assets").total.as_deref(), Some("2445.80"));
    assert_eq!(find(&view, "Expenses").total.as_deref(), Some("134.20"));
    assert_eq!(find(&view, "Income").total.as_deref(), Some("2500.00"));

    assert_eq!(view.totals.assets, "2445.80");
    assert_eq!(view.totals.liabilities, "80.00");
    assert_eq!(view.totals.net_worth, "2365.80");
    assert_eq!(view.totals.accounts_left_out, 0);
}

#[test]
fn posting_reports_what_it_did_and_what_a_screen_should_refresh() {
    let mut app = book();
    let outcome = transfer(&mut app, "November pay", "Salary", "Checking", "2500.00");

    assert!(matches!(
        outcome.result,
        CommandResult::TransactionPosted(_)
    ));
    let set = outcome.change_set.expect("a posting is recorded");
    assert_eq!(
        (set.kind, set.command.as_str(), set.detail.as_str()),
        (ChangeKind::Do, "transaction.post", "November pay")
    );
    assert_eq!(outcome.touched, ["txn", "split"]);
    assert_eq!(
        outcome.undo.undo,
        Some(Reversible {
            command: "transaction.post".into(),
            detail: "November pay".into(),
            asks: false,
        })
    );
    assert_eq!(outcome.undo.redo, None);
}

#[test]
fn a_transaction_that_does_not_balance_is_refused_with_a_reason() {
    let mut app = book();
    let lopsided = transaction(
        "Shop",
        vec![split("Groceries", "54.20"), split("Checking", "-54.00")],
    );

    assert_eq!(code_of(app.dispatch(lopsided)), "transaction.unbalanced");
    assert_eq!(find(&accounts(&app), "Expenses:Groceries").balance, "0.00");
}

#[test]
fn bad_input_is_refused_with_a_code_the_interface_can_translate() {
    let mut app = book();
    let post = |app: &mut App, date: &str, account: &str, amount: &str| {
        app.dispatch(Command::PostTransaction(PostTransaction {
            contact: None,
            date: date.into(),
            description: "Test".into(),
            number: None,
            currency: None,
            notes: None,
            splits: vec![split(account, amount), split("Checking", "-1.00")],
        }))
    };

    assert_eq!(
        code_of(post(&mut app, "16/11/2026", "Groceries", "1.00")),
        "transaction.invalid_date"
    );
    assert_eq!(
        code_of(post(&mut app, "2026-02-30", "Groceries", "1.00")),
        "transaction.invalid_date"
    );
    assert_eq!(
        code_of(post(&mut app, "2026-11-16", "Groceries", "1.005")),
        "amount.too_precise"
    );
    assert_eq!(
        code_of(post(&mut app, "2026-11-16", "Groceries", "one")),
        "amount.invalid"
    );
    assert_eq!(
        code_of(post(&mut app, "2026-11-16", "Gifts", "1.00")),
        "account.not_found"
    );
    assert_eq!(
        code_of(post(&mut app, "2026-11-16", "Expenses", "1.00")),
        "transaction.placeholder_account"
    );
    assert_eq!(
        code_of(app.dispatch(transaction("Empty", vec![]))),
        "transaction.no_splits"
    );
}

#[test]
fn a_short_account_name_must_pick_out_exactly_one_account() {
    let mut app = book();
    app.dispatch(Command::CreateAccount(account("Other", Some("Income"))))
        .unwrap();
    app.dispatch(Command::CreateAccount(account("Other", Some("Expenses"))))
        .unwrap();

    let ambiguous = transaction(
        "Test",
        vec![split("Other", "1.00"), split("Checking", "-1.00")],
    );
    let error = app.dispatch(ambiguous).unwrap_err();
    assert_eq!(error.code(), "account.ambiguous");
    assert!(
        error.to_string().contains("Income:Other") && error.to_string().contains("Expenses:Other")
    );

    // The full path, in any case, settles it. So does the account's id.
    let exact = transaction(
        "Test",
        vec![split("expenses:other", "1.00"), split("Checking", "-1.00")],
    );
    app.dispatch(exact).unwrap();
    let id = find(&accounts(&app), "Income:Other").id.clone();
    let by_id = transaction("Test", vec![split("Checking", "1.00"), split(&id, "-1.00")]);
    app.dispatch(by_id).unwrap();
}

// ---------------------------------------------------------------------------------------
// Undo and redo
// ---------------------------------------------------------------------------------------

#[test]
fn undo_and_redo_reverse_the_latest_action_and_say_which() {
    let mut app = book();
    transfer(&mut app, "November pay", "Salary", "Checking", "2500.00");
    transfer(&mut app, "Weekly shop", "Checking", "Groceries", "54.20");
    let shop = Reversible {
        command: "transaction.post".into(),
        detail: "Weekly shop".into(),
        asks: false,
    };
    let pay = Reversible {
        command: "transaction.post".into(),
        detail: "November pay".into(),
        asks: false,
    };

    let undone = app.dispatch(Command::Undo).unwrap();
    assert_eq!(undone.result, CommandResult::Undone(shop.clone()));
    assert_eq!(
        undone.change_set.as_ref().map(|set| set.kind),
        Some(ChangeKind::Undo)
    );
    assert_eq!(undone.undo.undo, Some(pay));
    assert_eq!(undone.undo.redo, Some(shop.clone()));
    assert_eq!(find(&accounts(&app), "Assets:Checking").balance, "2500.00");

    let redone = app.dispatch(Command::Redo).unwrap();
    assert_eq!(redone.result, CommandResult::Redone(shop.clone()));
    assert_eq!(redone.undo.undo, Some(shop));
    assert_eq!(redone.undo.redo, None);
    assert_eq!(find(&accounts(&app), "Assets:Checking").balance, "2445.80");

    assert_eq!(
        app.dispatch(Command::Redo).unwrap().result,
        CommandResult::NothingToRedo
    );
}

#[test]
fn the_creation_of_the_book_itself_is_never_offered_for_undo() {
    let mut app = book();

    let outcome = app.dispatch(Command::Undo).unwrap();

    assert_eq!(outcome.result, CommandResult::NothingToUndo);
    assert_eq!(outcome.change_set, None);
    assert_eq!(outcome.undo.undo, None);
    assert!(!accounts(&app).accounts.is_empty());
}

#[test]
fn history_lists_every_change_set_newest_first() {
    let mut app = book();
    transfer(&mut app, "November pay", "Salary", "Checking", "2500.00");
    app.dispatch(Command::Undo).unwrap();

    let Answer::History(history) = app
        .query(Query::History(HistoryQuery { limit: 10 }))
        .unwrap()
    else {
        panic!("expected history");
    };

    let summary: Vec<(ChangeKind, &str, bool)> = history
        .entries
        .iter()
        .map(|entry| {
            (
                entry.change_set.kind,
                entry.change_set.command.as_str(),
                entry.reverted,
            )
        })
        .collect();
    assert_eq!(
        summary,
        [
            (ChangeKind::Undo, commands::TRANSACTION_POST, false),
            (ChangeKind::Do, commands::TRANSACTION_POST, true),
            (ChangeKind::Do, commands::BOOK_CREATE, false),
        ]
    );
    assert_eq!(history.entries[0].actor, "tester");
    assert_eq!(history.entries[1].changes, 3);
    assert_eq!(
        history.undo.redo.as_ref().map(|r| r.detail.as_str()),
        Some("November pay")
    );

    let Answer::Verify(report) = app.query(Query::Verify).unwrap() else {
        panic!("expected a verification report");
    };
    assert!(report.healthy, "{:?}", report.problems);
}

// ---------------------------------------------------------------------------------------
// Accounts
// ---------------------------------------------------------------------------------------

#[test]
fn a_new_account_takes_its_kind_and_commodity_from_its_parent() {
    let mut app = book();
    let outcome = app
        .dispatch(Command::CreateAccount(account("Pets", Some("Expenses"))))
        .unwrap();

    assert!(matches!(outcome.result, CommandResult::AccountCreated(_)));
    assert_eq!(outcome.change_set.unwrap().detail, "Expenses:Pets");
    let view = accounts(&app);
    let pets = find(&view, "Expenses:Pets");
    assert_eq!(pets.kind, AccountKind::Expense);
    assert_eq!(pets.commodity.code, "USD");
    // It comes last among its siblings.
    let last_expense = view
        .accounts
        .iter()
        .rfind(|a| a.depth == 1 && a.kind == AccountKind::Expense)
        .unwrap();
    assert_eq!(last_expense.name, "Pets");
}

#[test]
fn account_rules_are_enforced_with_reasons() {
    let mut app = book();
    let create =
        |app: &mut App, request: CreateAccount| app.dispatch(Command::CreateAccount(request));

    assert_eq!(
        code_of(create(&mut app, account("Investments", None))),
        "account.kind_required"
    );
    assert_eq!(
        code_of(create(&mut app, account("checking", Some("Assets")))),
        "account.name_taken"
    );
    assert_eq!(
        code_of(create(&mut app, account("", Some("Assets")))),
        "account.empty_name"
    );
    assert_eq!(
        code_of(create(&mut app, account("A:B", Some("Assets")))),
        "account.name_has_separator"
    );
    assert_eq!(
        code_of(create(&mut app, account("Pets", Some("Nowhere")))),
        "account.not_found"
    );

    let misplaced = CreateAccount {
        kind: Some(AccountKind::Expense),
        ..account("Pets", Some("Assets"))
    };
    assert_eq!(code_of(create(&mut app, misplaced)), "account.cannot_nest");

    let unknown = CreateAccount {
        commodity: Some("NOPE".into()),
        ..account("Odd", Some("Assets"))
    };
    assert_eq!(code_of(create(&mut app, unknown)), "commodity.not_found");

    let top = CreateAccount {
        kind: Some(AccountKind::Asset),
        ..account("Investments", None)
    };
    create(&mut app, top).unwrap();
    assert_eq!(find(&accounts(&app), "Investments").depth, 0);
}

#[test]
fn an_account_in_a_new_currency_adds_the_currency_and_one_undo_removes_both() {
    let mut app = book();
    let euro = CreateAccount {
        commodity: Some("eur".into()),
        ..account("Euro account", Some("Assets"))
    };

    let outcome = app.dispatch(Command::CreateAccount(euro)).unwrap();

    assert_eq!(outcome.touched, ["commodity", "account"]);
    let created = find(&accounts(&app), "Assets:Euro account")
        .commodity
        .clone();
    assert_eq!((created.code.as_str(), created.scale), ("EUR", 2));

    app.dispatch(Command::Undo).unwrap();
    assert!(
        accounts(&app)
            .accounts
            .iter()
            .all(|a| a.commodity.code == "USD")
    );
}

#[test]
fn an_account_in_another_currency_keeps_its_own_balance_and_is_left_out_of_the_totals() {
    let mut app = book();
    let euro = CreateAccount {
        commodity: Some("EUR".into()),
        ..account("Euro account", Some("Assets"))
    };
    app.dispatch(Command::CreateAccount(euro)).unwrap();
    transfer(&mut app, "November pay", "Salary", "Checking", "2500.00");

    // 100.00 euros bought for 108.50 dollars.
    let exchange = transaction(
        "Buy euros",
        vec![
            NewSplit {
                value: Some("108.50".into()),
                ..split("Euro account", "100.00")
            },
            split("Checking", "-108.50"),
        ],
    );
    app.dispatch(exchange).unwrap();

    let view = accounts(&app);
    assert_eq!(find(&view, "Assets:Euro account").balance, "100.00");
    assert_eq!(find(&view, "Assets:Checking").balance, "2391.50");
    // Euros and dollars cannot simply be added, so the group has no total to show.
    assert_eq!(find(&view, "Assets").total, None);
    assert_eq!(view.totals.assets, "2391.50");
    assert_eq!(view.totals.accounts_left_out, 1);

    // Without a value there is no way to know what the euros cost.
    let no_value = transaction(
        "Buy euros",
        vec![
            split("Euro account", "100.00"),
            split("Checking", "-108.50"),
        ],
    );
    assert_eq!(
        code_of(app.dispatch(no_value)),
        "transaction.value_required"
    );
}

// ---------------------------------------------------------------------------------------
// Books on disk
// ---------------------------------------------------------------------------------------

#[test]
fn a_book_on_disk_keeps_everything_between_sessions() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("household");
    {
        let mut app = App::create(&path, &new_book(), identity()).unwrap();
        transfer(&mut app, "November pay", "Salary", "Checking", "2500.00");
    }

    let mut app = App::open(&path, identity()).unwrap();

    assert_eq!(find(&accounts(&app), "Assets:Checking").balance, "2500.00");
    let Answer::Book(info) = app.query(Query::Book).unwrap() else {
        panic!("expected the book")
    };
    assert_eq!(
        (info.name.as_str(), info.base_currency.code.as_str()),
        ("Household", "USD")
    );
    assert_eq!((info.account_count, info.transaction_count), (21, 1));
    assert_eq!(info.path.as_deref(), Some(path.to_str().unwrap()));
    // Undo still works on what an earlier session did.
    assert!(matches!(
        app.dispatch(Command::Undo).unwrap().result,
        CommandResult::Undone(_)
    ));
}

#[test]
fn a_book_that_cannot_be_created_leaves_nothing_behind() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("household");
    let unknown = NewBook {
        currency: "ZZZ".into(),
        ..new_book()
    };

    assert!(App::create(&path, &unknown, identity()).is_err());

    assert!(!path.exists());
    assert_eq!(
        App::open(dir.path(), identity()).err().map(|e| e.code()),
        Some("store.not_a_book")
    );
}

// ---------------------------------------------------------------------------------------
// The wire format
// ---------------------------------------------------------------------------------------

#[test]
fn commands_and_answers_have_a_stable_json_shape() {
    // What the interface sends. Optional fields may simply be left out.
    let sent = serde_json::json!({
        "type": "postTransaction",
        "date": "2026-11-16",
        "description": "Weekly shop",
        "splits": [
            { "account": "Groceries", "quantity": "54.20", "memo": "Market" },
            { "account": "Checking", "quantity": "-54.20" }
        ]
    });
    let command: Command = serde_json::from_value(sent).unwrap();
    assert_eq!(
        command,
        Command::PostTransaction(PostTransaction {
            contact: None,
            date: "2026-11-16".into(),
            description: "Weekly shop".into(),
            number: None,
            currency: None,
            notes: None,
            splits: vec![
                NewSplit {
                    memo: Some("Market".into()),
                    ..split("Groceries", "54.20")
                },
                split("Checking", "-54.20"),
            ],
        })
    );
    assert_eq!(
        serde_json::from_value::<Command>(serde_json::json!({ "type": "undo" })).unwrap(),
        Command::Undo
    );
    assert_eq!(
        serde_json::from_value::<Query>(serde_json::json!({ "type": "history", "limit": 5 }))
            .unwrap(),
        Query::History(HistoryQuery { limit: 5 })
    );

    // What the interface receives.
    let mut app = book();
    let outcome = serde_json::to_value(app.dispatch(command).unwrap()).unwrap();
    assert_eq!(outcome["result"]["type"], "transactionPosted");
    assert_eq!(outcome["changeSet"]["kind"], "do");
    assert_eq!(outcome["undo"]["undo"]["command"], "transaction.post");
    assert_eq!(outcome["undo"]["redo"], serde_json::Value::Null);

    let answer = serde_json::to_value(app.query(Query::Accounts).unwrap()).unwrap();
    assert_eq!(answer["type"], "accounts");
    assert_eq!(answer["baseCurrency"]["code"], "USD");
    assert_eq!(answer["totals"]["netWorth"], "-54.20");
    let first = &answer["accounts"][0];
    assert_eq!(first["kind"], "asset");
    assert_eq!(first["hasChildren"], true);
    assert_eq!(first["parentId"], serde_json::Value::Null);
    // Amounts are text, never JSON numbers.
    assert!(first["balance"].is_string() && first["total"].is_string());
}
