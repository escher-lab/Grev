//! The made-up book used to measure speed.

use std::sync::atomic::{AtomicU64, Ordering};

use grev_app::api::{
    AccountNamed, Command, CreateAccount, DeleteTransaction, EditAccount, EditTransaction,
    MoveAccount, NewSplit, PostTransaction, RegisterQuery, RegisterView, SetCleared,
};
use grev_app::{App, Environment, Identity, SampleSpec};
use jiff::Timestamp;
use jiff::civil::date;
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

fn identity() -> Identity {
    Identity {
        device_id: "device-a".into(),
        actor: "tester".into(),
    }
}

fn sample(transactions: u32, seed: u64) -> (tempfile::TempDir, App) {
    let dir = tempfile::tempdir().unwrap();
    let spec = SampleSpec {
        transactions,
        seed,
        until: date(2026, 11, 17),
    };
    let app = App::create_sample_with(
        &dir.path().join("sample"),
        &spec,
        identity(),
        Box::<TestEnvironment>::default(),
    )
    .unwrap();
    (dir, app)
}

fn checking(app: &App, limit: u32) -> RegisterView {
    app.register_view(&RegisterQuery {
        account: "Assets:Checking".into(),
        filter: String::new(),
        offset: 0,
        limit,
        ..Default::default()
    })
    .unwrap()
}

#[test]
fn every_transaction_runs_through_checking_and_the_book_is_sound() {
    let (_dir, app) = sample(2_000, 1);

    let register = checking(&app, 1_000);
    assert_eq!(register.total_count, 2_000);
    assert!(app.verify_view().unwrap().healthy);
    // Eight a day, so 250 days ending on the day asked for.
    assert_eq!(register.rows.first().unwrap().date, "2026-03-13");
    let latest = app
        .register_view(&RegisterQuery {
            account: "Assets:Checking".into(),
            filter: String::new(),
            offset: 1_999,
            limit: 1,
            ..Default::default()
        })
        .unwrap();
    assert_eq!(latest.rows[0].date, "2026-11-17");
    // Older transactions have been reconciled, as a real book's would be.
    assert_ne!(register.reconciled, "0.00");
}

#[test]
fn the_same_seed_makes_the_same_book() {
    let (_one, first) = sample(300, 7);
    let (_two, second) = sample(300, 7);
    let (_three, other) = sample(300, 8);

    let describe = |app: &App| -> Vec<(String, String)> {
        checking(app, 300)
            .rows
            .into_iter()
            .map(|row| (row.description, row.amount))
            .collect()
    };
    assert_eq!(describe(&first), describe(&second));
    assert_ne!(describe(&first), describe(&other));
}

/// A register kept in memory and caught up after each change must read exactly as one
/// worked out from nothing: same rows, same order, same running balances.
#[test]
fn a_register_caught_up_after_each_change_matches_one_worked_out_afresh() {
    let (dir, mut warm) = sample(400, 3);
    let whole = |app: &App| checking(app, 1_000);
    let fresh = || {
        App::open_with(
            &dir.path().join("sample"),
            identity(),
            Box::<TestEnvironment>::default(),
        )
        .unwrap()
    };
    let same = |warm: &App, step: &str| {
        assert_eq!(whole(warm), whole(&fresh()), "after {step}");
    };
    // Work the register out once, so that what follows is caught up, not rebuilt.
    let start = whole(&warm);
    let id_at = |view: &RegisterView, index: usize| view.rows[index].transaction_id.clone();

    // A new transaction dated in the middle of the history.
    warm.dispatch(Command::PostTransaction(PostTransaction {
        contact: None,
        date: "2026-08-01".into(),
        description: "Late receipt".into(),
        number: None,
        currency: None,
        notes: None,
        splits: vec![
            split("Assets:Checking", "-12.34"),
            split("Expenses:Groceries", "12.34"),
        ],
    }))
    .unwrap();
    same(&warm, "posting");

    // A transaction moved to the last day and given a new figure.
    let moved = id_at(&start, 10);
    let view = warm.transaction_view(&moved).unwrap();
    warm.dispatch(Command::EditTransaction(EditTransaction {
        contact: None,
        id: moved.clone(),
        date: "2026-11-17".into(),
        description: view.description.clone(),
        number: None,
        notes: None,
        currency: None,
        splits: view
            .splits
            .iter()
            .map(|existing| NewSplit {
                id: Some(existing.id.clone()),
                account: existing.account_id.clone(),
                quantity: if existing.quantity.starts_with('-') {
                    "-99.99".into()
                } else {
                    "99.99".into()
                },
                value: None,
                memo: None,
                action: None,
            })
            .collect(),
        confirm_reconciled: true,
    }))
    .unwrap();
    same(&warm, "moving one");

    warm.dispatch(Command::DeleteTransaction(DeleteTransaction {
        id: id_at(&start, 20),
        confirm_reconciled: true,
    }))
    .unwrap();
    same(&warm, "deleting one");

    let latest = whole(&warm);
    warm.dispatch(Command::SetCleared(SetCleared {
        transaction: id_at(&latest, latest.rows.len() - 1),
        account: "Assets:Checking".into(),
        cleared: true,
    }))
    .unwrap();
    same(&warm, "clearing one");

    warm.dispatch(Command::Undo).unwrap();
    warm.dispatch(Command::Undo).unwrap();
    same(&warm, "two undos");
    warm.dispatch(Command::Redo).unwrap();
    same(&warm, "a redo");
}

/// The same must hold through every change to an account, whether the register is kept through it
/// or not, with a filter that looks at accounts' names and with the accounts below one shown too.
#[test]
fn a_register_kept_through_changes_to_accounts_matches_one_worked_out_afresh() {
    let edited = |account: &str, name: &str| {
        Command::EditAccount(EditAccount {
            account: account.into(),
            name: Some(name.into()),
            ..Default::default()
        })
    };
    let moved = |account: &str, parent: Option<&str>, position: u32| {
        Command::MoveAccount(MoveAccount {
            account: account.into(),
            parent: parent.map(Into::into),
            position: Some(position),
        })
    };
    let added = |name: &str, position: Option<u32>| {
        Command::CreateAccount(CreateAccount {
            name: name.into(),
            parent: Some("Expenses".into()),
            position,
            ..Default::default()
        })
    };
    let named = |account: &str| AccountNamed {
        account: account.into(),
    };
    let steps = [
        ("adding an account", added("Pets", Some(0))),
        (
            "posting to it",
            Command::PostTransaction(PostTransaction {
                contact: None,
                date: "2026-08-01".into(),
                description: "Vet".into(),
                number: None,
                currency: None,
                notes: None,
                splits: vec![
                    split("Assets:Checking", "-40.00"),
                    split("Expenses:Pets", "40.00"),
                ],
            }),
        ),
        ("another name for it", edited("Expenses:Pets", "Animals")),
        (
            "another name for one used often",
            edited("Expenses:Groceries", "Food"),
        ),
        (
            "moving one into another",
            moved("Expenses:Dining out", Some("Expenses:Food"), 0),
        ),
        (
            "another place in the list",
            moved("Expenses:Animals", None, 3),
        ),
        (
            "closing one",
            Command::CloseAccount(named("Expenses:Animals")),
        ),
        ("adding a second", added("Unused", None)),
        (
            "deleting it",
            Command::DeleteAccount(named("Expenses:Unused")),
        ),
        (
            "reopening the first",
            Command::ReopenAccount(named("Expenses:Animals")),
        ),
        (
            "another name for what holds them",
            edited("Expenses", "Spending"),
        ),
        (
            "another name for its own",
            edited("Assets:Checking", "Current account"),
        ),
    ];

    for (account, filter, subaccounts) in [
        ("Assets:Checking", "", false),
        ("Assets:Checking", "account:groceries", false),
        ("Assets:Checking", "food", false),
        ("Expenses", "", true),
        ("Expenses", "account:current", true),
    ] {
        let (dir, mut warm) = sample(120, 3);
        // By its id, which it keeps under another name.
        let id = warm
            .accounts_view()
            .unwrap()
            .accounts
            .into_iter()
            .find(|found| found.path == account)
            .unwrap()
            .id;
        let query = RegisterQuery {
            account: id,
            filter: filter.into(),
            limit: 1_000,
            subaccounts,
            ..Default::default()
        };
        let same = |warm: &App, step: &str| {
            let fresh = App::open_with(
                &dir.path().join("sample"),
                identity(),
                Box::<TestEnvironment>::default(),
            )
            .unwrap();
            assert_eq!(
                warm.register_view(&query).unwrap(),
                fresh.register_view(&query).unwrap(),
                "`{account}` with `{filter}`, after {step}"
            );
        };
        same(&warm, "nothing yet");
        for (step, command) in steps.clone() {
            warm.dispatch(command).unwrap();
            same(&warm, step);
        }
        for (step, _) in steps.iter().rev() {
            warm.dispatch(Command::Undo).unwrap();
            same(&warm, &format!("undoing {step}"));
        }
        for (step, _) in &steps {
            warm.dispatch(Command::Redo).unwrap();
            same(&warm, &format!("redoing {step}"));
        }
    }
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

#[test]
fn the_made_up_transactions_are_one_action_that_can_be_undone() {
    let (_dir, mut app) = sample(500, 1);

    let history = app.history_view(10).unwrap();
    assert_eq!(history.entries.len(), 2);
    assert_eq!(history.entries[0].change_set.command, "book.sample");
    assert_eq!(history.entries[0].change_set.detail, "500");

    app.dispatch(Command::Undo).unwrap();
    assert_eq!(checking(&app, 10).total_count, 0);
    assert!(app.verify_view().unwrap().healthy);
}
