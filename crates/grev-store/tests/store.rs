//! The store's promises, tested from the outside.

use std::collections::HashMap;
use std::fs;

use grev_domain::{
    Account, AccountId, AccountKind, Amount, BookId, ChangeSetId, Commodity, CommodityId,
    CommodityKind, CsvLayoutId, Date, DocumentId, DocumentLinkId, ReconcileState, ReconciliationId,
    RemovedOriginalId, RetentionRuleId, RuleId, Scale, Split, SplitId, StatementId,
    StatementLineId, Transaction, TransactionId, YearStart,
};
use grev_store::{
    AccountUse, ChangeKind, ChangeOp, Committed, CountedFrom, CsvLayoutRow, Direction,
    DocumentKind, DocumentOrigin, DocumentRow, DocumentState, DocumentTarget, LineState,
    NewChangeSet, Problem, ReconciliationRow, RemovedOriginalRow, RetentionRule, RuleRow,
    SCHEMA_VERSION, Stamp, StatementLineRow, StatementRow, Store, StoreError, TRACKED_TABLES,
    hash_of,
};
use jiff::Timestamp;
use proptest::prelude::*;
use rusqlite::types::Value;
use uuid::Uuid;

/// Hands out ids and timestamps in a fixed order, so every run of a test is the same run.
struct Clock {
    ticks: u128,
}

impl Clock {
    fn new() -> Self {
        Self { ticks: 0 }
    }

    fn uuid(&mut self) -> Uuid {
        self.ticks += 1;
        Uuid::from_u128(self.ticks)
    }

    fn now(&self) -> Timestamp {
        Timestamp::from_second(1_800_000_000 + self.ticks as i64).unwrap()
    }

    fn stamp(&mut self) -> Stamp {
        let id = ChangeSetId::from_uuid(self.uuid());
        Stamp {
            id,
            at: self.now(),
            actor: "tester".into(),
            device_id: "device-a".into(),
        }
    }

    fn change(&mut self, command: &str, detail: &str) -> NewChangeSet {
        NewChangeSet {
            stamp: self.stamp(),
            command: command.into(),
            detail: detail.into(),
        }
    }
}

/// A book with a small chart of accounts: four that hold dollars, one that holds shares,
/// and a placeholder above the asset accounts.
struct Fixture {
    store: Store,
    clock: Clock,
    usd: CommodityId,
    assets: AccountId,
    checking: AccountId,
    savings: AccountId,
    brokerage: AccountId,
    groceries: AccountId,
    salary: AccountId,
}

fn fixture() -> Fixture {
    fixture_in(Store::in_memory().unwrap())
}

fn fixture_in(mut store: Store) -> Fixture {
    let mut clock = Clock::new();
    let scale = |places| Scale::new(places).unwrap();
    let usd = Commodity::new(
        CommodityId::from_uuid(clock.uuid()),
        CommodityKind::Currency,
        "USD",
        "US dollar",
        scale(2),
    )
    .unwrap();
    let shares = Commodity::new(
        CommodityId::from_uuid(clock.uuid()),
        CommodityKind::Security,
        "ACME",
        "Acme Corporation",
        scale(0),
    )
    .unwrap();

    let mut account = |name: &str, kind, parent, commodity, placeholder| Account {
        id: AccountId::from_uuid(clock.uuid()),
        parent,
        name: name.into(),
        code: None,
        kind,
        commodity,
        placeholder,
        hidden: false,
        description: String::new(),
        notes: String::new(),
    };
    let assets = account("Assets", AccountKind::Asset, None, usd.id, true);
    let checking = account(
        "Checking",
        AccountKind::Asset,
        Some(assets.id),
        usd.id,
        false,
    );
    let savings = account(
        "Savings",
        AccountKind::Asset,
        Some(assets.id),
        usd.id,
        false,
    );
    let brokerage = account(
        "Brokerage",
        AccountKind::Asset,
        Some(assets.id),
        shares.id,
        false,
    );
    let groceries = account("Groceries", AccountKind::Expense, None, usd.id, false);
    let salary = account("Salary", AccountKind::Income, None, usd.id, false);
    let accounts = [
        &assets, &checking, &savings, &brokerage, &groceries, &salary,
    ];

    let book = BookId::from_uuid(clock.uuid());
    let created_at = clock.now();
    store
        .write(&clock.change("book.create", "Test book"), |writer| {
            writer.insert_commodity(&usd)?;
            writer.insert_commodity(&shares)?;
            writer.insert_book(book, "Test book", usd.id, created_at)?;
            for (position, account) in accounts.iter().enumerate() {
                writer.insert_account(account, position as i64)?;
            }
            Ok::<_, StoreError>(())
        })
        .unwrap();

    Fixture {
        store,
        usd: usd.id,
        assets: assets.id,
        checking: checking.id,
        savings: savings.id,
        brokerage: brokerage.id,
        groceries: groceries.id,
        salary: salary.id,
        clock,
    }
}

impl Fixture {
    /// Builds a transaction in dollars from (account, value, quantity) triples.
    fn transaction(&mut self, description: &str, splits: &[(AccountId, i64, i64)]) -> Transaction {
        Transaction {
            id: TransactionId::from_uuid(self.clock.uuid()),
            post_date: Date::constant(2026, 11, 16),
            currency: self.usd,
            description: description.into(),
            number: None,
            notes: String::new(),
            splits: splits
                .iter()
                .map(|(account, value, quantity)| Split {
                    id: SplitId::from_uuid(self.clock.uuid()),
                    account: *account,
                    value: Amount::from_minor(*value),
                    quantity: Amount::from_minor(*quantity),
                    memo: String::new(),
                    action: String::new(),
                    reconcile: ReconcileState::Unreconciled,
                })
                .collect(),
        }
    }

    fn try_post(&mut self, transaction: &Transaction) -> Result<Committed<()>, StoreError> {
        let new = self
            .clock
            .change("transaction.post", &transaction.description);
        let entered_at = self.clock.now();
        self.store.write(&new, |writer| {
            writer.insert_transaction(transaction, entered_at)
        })
    }

    /// Moves `amount` from one dollar account to another.
    fn transfer(
        &mut self,
        description: &str,
        from: AccountId,
        to: AccountId,
        amount: i64,
    ) -> Transaction {
        let transaction = self.transaction(
            description,
            &[(to, amount, amount), (from, -amount, -amount)],
        );
        self.try_post(&transaction).unwrap();
        transaction
    }

    fn undo(&mut self) -> bool {
        let stamp = self.clock.stamp();
        self.store.undo(&stamp).unwrap().is_some()
    }

    fn redo(&mut self) -> bool {
        let stamp = self.clock.stamp();
        self.store.redo(&stamp).unwrap().is_some()
    }

    fn balance(&self, account: AccountId) -> i64 {
        self.balances()[&account]
    }

    fn balances(&self) -> HashMap<AccountId, i64> {
        self.store
            .read()
            .accounts()
            .unwrap()
            .into_iter()
            .map(|row| (row.account.id, row.balance.minor()))
            .collect()
    }

    fn digest(&self) -> String {
        self.store.content_digest().unwrap()
    }

    fn assert_healthy(&self) {
        assert_eq!(self.store.verify().unwrap(), Vec::<Problem>::new());
    }
}

// ---------------------------------------------------------------------------------------
// Books on disk
// ---------------------------------------------------------------------------------------

#[test]
fn a_book_created_on_disk_can_be_opened_again_with_everything_in_it() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("household");

    let (digest, checking) = {
        let mut book = fixture_in(Store::create(&path).unwrap());
        let (salary, checking) = (book.salary, book.checking);
        book.transfer("Pay", salary, checking, 250_000);
        (book.digest(), checking)
    };

    let reopened = Store::open(&path, Clock::new().now()).unwrap();
    assert_eq!(reopened.content_digest().unwrap(), digest);
    assert_eq!(reopened.verify().unwrap(), Vec::<Problem>::new());
    assert_eq!(reopened.read().book().unwrap().unwrap().name, "Test book");
    let balance = reopened
        .read()
        .accounts()
        .unwrap()
        .into_iter()
        .find(|row| row.account.id == checking)
        .unwrap()
        .balance;
    assert_eq!(balance, Amount::from_minor(250_000));
}

#[test]
fn a_book_is_never_created_on_top_of_another() {
    let dir = tempfile::tempdir().unwrap();
    drop(Store::create(dir.path()).unwrap());
    assert!(matches!(
        Store::create(dir.path()),
        Err(StoreError::AlreadyExists { .. })
    ));
}

#[test]
fn a_folder_or_database_that_is_not_a_book_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    assert!(matches!(
        Store::open(dir.path(), Clock::new().now()),
        Err(StoreError::NotABook { .. })
    ));

    // Some other application's SQLite file, sitting where a book's database would be.
    let other = rusqlite::Connection::open(dir.path().join(Store::DATABASE_FILE)).unwrap();
    other
        .execute_batch("CREATE TABLE notes (body TEXT);")
        .unwrap();
    drop(other);
    assert!(matches!(
        Store::open(dir.path(), Clock::new().now()),
        Err(StoreError::NotABook { .. })
    ));
}

// ---------------------------------------------------------------------------------------
// Accounts changed, moved and deleted
// ---------------------------------------------------------------------------------------

#[test]
fn an_account_is_changed_moved_and_deleted_and_each_is_undone_and_redone_exactly() {
    let mut book = fixture();
    let (checking, savings, groceries, salary) =
        (book.checking, book.savings, book.groceries, book.salary);
    book.transfer("Pay", salary, checking, 250_000);
    let stored = |book: &Fixture, id: AccountId| {
        book.store
            .read()
            .accounts()
            .unwrap()
            .into_iter()
            .find(|row| row.account.id == id)
            .map(|row| (row.account, row.position))
    };
    let mut digests = vec![book.digest()];

    // Everything an account says of itself, and which account it is in.
    let changed = Account {
        parent: None,
        name: "Rainy days".into(),
        code: Some("1200".into()),
        placeholder: true,
        hidden: true,
        description: "For the roof".into(),
        notes: "Two months' pay".into(),
        ..stored(&book, savings).unwrap().0
    };
    let new = book.clock.change("account.edit", "Savings");
    book.store
        .write(&new, |writer| writer.update_account(&changed))
        .unwrap();
    assert_eq!(stored(&book, savings).unwrap().0, changed);
    digests.push(book.digest());

    let new = book.clock.change("account.move", "Checking");
    book.store
        .write(&new, |writer| writer.set_account_position(checking, 40))
        .unwrap();
    assert_eq!(stored(&book, checking).unwrap().1, 40);
    assert_eq!(book.balance(checking), 250_000);
    digests.push(book.digest());

    let new = book.clock.change("account.delete", "Groceries");
    book.store
        .write(&new, |writer| writer.delete_account(groceries))
        .unwrap();
    assert_eq!(stored(&book, groceries), None);
    digests.push(book.digest());
    book.assert_healthy();

    for before in digests.iter().rev().skip(1) {
        assert!(book.undo());
        assert_eq!(book.digest(), *before);
    }
    for after in digests.iter().skip(1) {
        assert!(book.redo());
        assert_eq!(book.digest(), *after);
    }
    book.assert_healthy();

    // One that is not there is not changed, moved or deleted without a word.
    let gone = Account {
        id: groceries,
        ..changed
    };
    let new = book.clock.change("account.edit", "Groceries");
    assert!(matches!(
        book.store
            .write(&new, |writer| writer.update_account(&gone)),
        Err(StoreError::NotFound { .. })
    ));
    assert!(matches!(
        book.store
            .write(&new, |writer| writer.set_account_position(groceries, 1)),
        Err(StoreError::NotFound { .. })
    ));
    assert!(matches!(
        book.store
            .write(&new, |writer| writer.delete_account(groceries)),
        Err(StoreError::NotFound { .. })
    ));
}

#[test]
fn what_uses_an_account_is_counted_as_a_person_would_count_it() {
    let mut book = fixture();
    let (assets, checking, savings, brokerage) =
        (book.assets, book.checking, book.savings, book.brokerage);
    let (groceries, salary) = (book.groceries, book.salary);
    assert_eq!(book.store.read().account_uses(savings).unwrap(), []);

    book.transfer("Pay", salary, checking, 250_000);
    // Two splits in one account are one transaction that uses it.
    let shop = book.transaction(
        "Shop",
        &[
            (groceries, 5_000, 5_000),
            (groceries, 1_500, 1_500),
            (checking, -6_500, -6_500),
        ],
    );
    book.try_post(&shop).unwrap();

    let uses = |book: &Fixture, id: AccountId| book.store.read().account_uses(id).unwrap();
    assert_eq!(uses(&book, checking), [(AccountUse::Transactions, 2)]);
    assert_eq!(uses(&book, groceries), [(AccountUse::Transactions, 1)]);
    assert_eq!(uses(&book, assets), [(AccountUse::Accounts, 3)]);
    assert_eq!(uses(&book, brokerage), []);

    // Money in it, and what is over and done with, does not post to it by itself; an open
    // account inside it may.
    let pending = |book: &Fixture, id: AccountId| book.store.read().account_pending(id).unwrap();
    assert_eq!(pending(&book, checking), []);
    assert_eq!(pending(&book, assets), [(AccountUse::Accounts, 3)]);

    for id in [checking, groceries, assets] {
        let new = book.clock.change("account.delete", "Used");
        assert!(
            book.store
                .write(&new, |writer| writer.delete_account(id))
                .is_err()
        );
    }
    book.assert_healthy();
}

// ---------------------------------------------------------------------------------------
// Every write is recorded
// ---------------------------------------------------------------------------------------

#[test]
fn posting_a_transaction_records_one_change_set_with_a_change_for_every_row() {
    let mut book = fixture();
    let (salary, checking) = (book.salary, book.checking);
    let transaction = book.transaction(
        "Pay",
        &[(checking, 250_000, 250_000), (salary, -250_000, -250_000)],
    );

    let committed = book.try_post(&transaction).unwrap();

    let set = committed
        .change_set
        .expect("a write that alters rows is recorded");
    assert_eq!(set.kind, ChangeKind::Do);
    assert_eq!(set.command, "transaction.post");
    assert_eq!(set.detail, "Pay");
    assert_eq!(set.actor, "tester");

    let changes = book.store.read().changes_of(set.id).unwrap();
    let summary: Vec<(&str, ChangeOp)> = changes.iter().map(|c| (c.table.as_str(), c.op)).collect();
    assert_eq!(
        summary,
        [
            ("txn", ChangeOp::Insert),
            ("split", ChangeOp::Insert),
            ("split", ChangeOp::Insert)
        ]
    );
    assert!(
        changes
            .iter()
            .all(|change| change.before.is_none() && change.after.is_some())
    );
    assert_eq!(committed.changes, 3);
    assert_eq!(committed.tables, ["txn", "split"]);

    assert_eq!(book.balance(checking), 250_000);
    assert_eq!(book.balance(salary), -250_000);
    book.assert_healthy();
}

#[test]
fn a_write_that_alters_nothing_leaves_no_change_set_behind() {
    let mut book = fixture();
    let before = book.store.read().history(100).unwrap().len();

    let new = book.clock.change("nothing", "");
    let committed = book.store.write(&new, |_| Ok::<_, StoreError>(42)).unwrap();

    assert_eq!(committed.value, 42);
    assert!(committed.change_set.is_none());
    assert_eq!(book.store.read().history(100).unwrap().len(), before);
    book.assert_healthy();
}

#[test]
fn a_write_that_fails_part_way_leaves_nothing_behind() {
    let mut book = fixture();
    let digest = book.digest();
    let history = book.store.read().history(100).unwrap().len();
    let (salary, checking) = (book.salary, book.checking);
    let transaction = book.transaction("Pay", &[(checking, 100, 100), (salary, -100, -100)]);

    let new = book.clock.change("transaction.post", "Pay");
    let entered_at = book.clock.now();
    let result: Result<Committed<()>, StoreError> = book.store.write(&new, |writer| {
        writer.insert_transaction(&transaction, entered_at)?;
        Err(StoreError::Corrupt {
            what: "something went wrong after the rows were written".into(),
        })
    });

    assert!(result.is_err());
    assert_eq!(book.digest(), digest);
    assert_eq!(book.store.read().history(100).unwrap().len(), history);
    book.assert_healthy();
}

#[test]
fn the_database_itself_refuses_a_write_made_outside_a_change_set() {
    let dir = tempfile::tempdir().unwrap();
    let mut book = fixture_in(Store::create(dir.path()).unwrap());
    let (salary, checking) = (book.salary, book.checking);
    book.transfer("Pay", salary, checking, 250_000);
    let digest = book.digest();

    // Another program opens the same file and tries to edit the ledger directly.
    let outsider = rusqlite::Connection::open(dir.path().join(Store::DATABASE_FILE)).unwrap();
    for sql in [
        "UPDATE split SET value = value + 1, quantity = quantity + 1",
        "DELETE FROM split",
        "UPDATE account SET name = 'Hidden'",
        "INSERT INTO commodity (id, kind, code, name, scale) VALUES ('x', 'other', 'X', 'X', 0)",
    ] {
        let error = outsider.execute(sql, []).unwrap_err().to_string();
        assert!(error.contains("outside a change set"), "{sql}: {error}");
    }
    drop(outsider);

    assert_eq!(book.digest(), digest);
    book.assert_healthy();
}

// ---------------------------------------------------------------------------------------
// Every write balances
// ---------------------------------------------------------------------------------------

#[test]
fn an_unbalanced_transaction_is_stopped_at_the_commit_and_nothing_is_stored() {
    let mut book = fixture();
    let digest = book.digest();
    let (groceries, checking) = (book.groceries, book.checking);
    let lopsided = book.transaction(
        "Shop",
        &[(groceries, 5_420, 5_420), (checking, -5_400, -5_400)],
    );

    let error = book.try_post(&lopsided).unwrap_err();

    assert!(
        matches!(&error, StoreError::Unbalanced { txn, imbalance: 20 } if *txn == lopsided.id.to_string()),
        "{error}"
    );
    assert_eq!(book.digest(), digest);
    assert_eq!(book.store.read().transaction_count().unwrap(), 0);
    book.assert_healthy();
}

#[test]
fn a_transaction_with_no_splits_is_stopped_at_the_commit() {
    let mut book = fixture();
    let empty = book.transaction("Nothing", &[]);
    assert!(matches!(
        book.try_post(&empty),
        Err(StoreError::NoSplits { .. })
    ));
    book.assert_healthy();
}

#[test]
fn a_split_cannot_be_posted_to_a_placeholder_account() {
    let mut book = fixture();
    let (assets, salary) = (book.assets, book.salary);
    let transaction = book.transaction("Pay", &[(assets, 100, 100), (salary, -100, -100)]);
    assert!(matches!(
        book.try_post(&transaction),
        Err(StoreError::BadSplit { .. })
    ));
    book.assert_healthy();
}

#[test]
fn a_split_in_the_transaction_currency_must_carry_the_same_quantity_as_value() {
    let mut book = fixture();
    let (checking, salary) = (book.checking, book.salary);
    let transaction = book.transaction("Pay", &[(checking, 100, 99), (salary, -100, -100)]);
    assert!(matches!(
        book.try_post(&transaction),
        Err(StoreError::BadSplit { .. })
    ));
}

#[test]
fn buying_shares_holds_a_quantity_of_shares_and_a_value_in_dollars() {
    let mut book = fixture();
    let (brokerage, checking) = (book.brokerage, book.checking);
    // Ten shares for 1,500.00.
    let purchase = book.transaction(
        "Buy ACME",
        &[(brokerage, 150_000, 10), (checking, -150_000, -150_000)],
    );

    book.try_post(&purchase).unwrap();

    assert_eq!(book.balance(brokerage), 10);
    assert_eq!(book.balance(checking), -150_000);
    book.assert_healthy();
}

#[test]
fn a_share_purchase_whose_value_and_quantity_disagree_in_sign_is_refused() {
    let mut book = fixture();
    let (brokerage, checking) = (book.brokerage, book.checking);
    let purchase = book.transaction(
        "Buy ACME",
        &[(brokerage, 150_000, -10), (checking, -150_000, -150_000)],
    );
    assert!(matches!(
        book.try_post(&purchase),
        Err(StoreError::BadSplit { .. })
    ));
}

// ---------------------------------------------------------------------------------------
// Every write is reversible
// ---------------------------------------------------------------------------------------

#[test]
fn undo_restores_the_book_exactly_and_redo_restores_it_again() {
    let mut book = fixture();
    let (salary, checking, groceries) = (book.salary, book.checking, book.groceries);
    book.transfer("Pay", salary, checking, 250_000);
    let after_pay = book.digest();
    book.transfer("Shop", checking, groceries, 5_420);
    let after_shop = book.digest();

    assert!(book.undo());
    assert_eq!(book.digest(), after_pay);
    assert_eq!(book.balance(groceries), 0);
    assert_eq!(book.balance(checking), 250_000);

    assert!(book.redo());
    assert_eq!(book.digest(), after_shop);
    assert_eq!(book.balance(groceries), 5_420);
    assert_eq!(book.balance(checking), 244_580);
    book.assert_healthy();
}

#[test]
fn undo_is_itself_recorded_and_history_is_never_rewritten() {
    let mut book = fixture();
    let (salary, checking) = (book.salary, book.checking);
    book.transfer("Pay", salary, checking, 250_000);
    book.undo();
    book.redo();

    let history = book.store.read().history(10).unwrap();
    let kinds: Vec<ChangeKind> = history.iter().map(|entry| entry.set.kind).collect();
    // Newest first: the redo, the undo, the payment, and the book's creation.
    assert_eq!(
        kinds,
        [
            ChangeKind::Redo,
            ChangeKind::Undo,
            ChangeKind::Do,
            ChangeKind::Do
        ]
    );

    let (redo, undo, pay) = (&history[0], &history[1], &history[2]);
    assert_eq!(undo.set.reverts, Some(pay.set.id));
    assert_eq!(redo.set.reverts, Some(undo.set.id));
    assert_eq!(
        (redo.reverted, undo.reverted, pay.reverted),
        (false, true, true)
    );
    // A reversal carries the description of what it reverses.
    assert_eq!(undo.set.detail, "Pay");
    assert_eq!(redo.set.command, "transaction.post");
    assert_eq!(pay.changes, 3);
    book.assert_healthy();
}

#[test]
fn undo_walks_back_one_action_at_a_time_then_stops() {
    let mut book = fixture();
    let (salary, checking, savings) = (book.salary, book.checking, book.savings);
    let empty = book.digest();
    book.transfer("Pay", salary, checking, 250_000);
    let one = book.digest();
    book.transfer("Save", checking, savings, 50_000);

    assert!(book.undo());
    assert_eq!(book.digest(), one);
    assert!(book.undo());
    assert_eq!(book.digest(), empty);

    // The next undo reverses the book's own creation, and after that there is nothing left.
    assert!(book.undo());
    assert!(book.store.read().book().unwrap().is_none());
    assert!(!book.undo());
    book.assert_healthy();
}

#[test]
fn a_new_action_empties_the_redo_stack() {
    let mut book = fixture();
    let (salary, checking, savings) = (book.salary, book.checking, book.savings);
    book.transfer("Pay", salary, checking, 250_000);
    book.undo();
    book.transfer("Bonus", salary, savings, 10_000);

    assert!(!book.redo(), "the undone payment can no longer be redone");
    assert_eq!(book.balance(checking), 0);
    assert_eq!(book.balance(savings), 10_000);

    // Undo now reverses the bonus, and redo brings back the bonus, not the payment.
    assert!(book.undo());
    assert!(book.redo());
    assert_eq!(book.balance(savings), 10_000);
    assert_eq!(book.balance(checking), 0);
    book.assert_healthy();
}

#[test]
fn redo_replays_undone_actions_in_their_original_order() {
    let mut book = fixture();
    let (salary, checking, savings) = (book.salary, book.checking, book.savings);
    book.transfer("Pay", salary, checking, 250_000);
    let one = book.digest();
    book.transfer("Save", checking, savings, 50_000);
    let two = book.digest();

    book.undo();
    book.undo();
    assert!(book.redo());
    assert_eq!(book.digest(), one);
    assert!(book.redo());
    assert_eq!(book.digest(), two);
    assert!(!book.redo());
    book.assert_healthy();
}

// ---------------------------------------------------------------------------------------
// The history is sealed
// ---------------------------------------------------------------------------------------

#[test]
fn each_change_set_is_chained_to_the_one_before_it() {
    let mut book = fixture();
    let (salary, checking) = (book.salary, book.checking);
    book.transfer("Pay", salary, checking, 250_000);
    book.transfer("Bonus", salary, checking, 10_000);

    let history = book.store.read().history(10).unwrap();
    let (bonus, pay, create) = (&history[0].set, &history[1].set, &history[2].set);
    assert_eq!(create.prev_hash, None);
    assert_eq!(pay.prev_hash.as_deref(), Some(create.hash.as_str()));
    assert_eq!(bonus.prev_hash.as_deref(), Some(pay.hash.as_str()));
    assert!(create.hlc < pay.hlc && pay.hlc < bonus.hlc);
}

#[test]
fn altering_recorded_history_is_detected() {
    let dir = tempfile::tempdir().unwrap();
    let mut book = fixture_in(Store::create(dir.path()).unwrap());
    let (salary, checking) = (book.salary, book.checking);
    book.transfer("Pay", salary, checking, 250_000);
    book.transfer("Bonus", salary, checking, 10_000);
    book.assert_healthy();

    // Someone edits the record of the payment after the fact.
    let outsider = rusqlite::Connection::open(dir.path().join(Store::DATABASE_FILE)).unwrap();
    let edited = outsider
        .execute(
            "UPDATE change SET after = replace(after, '250000', '150000') WHERE tbl = 'split'",
            [],
        )
        .unwrap();
    assert!(edited > 0);
    drop(outsider);

    let problems = book.store.verify().unwrap();
    assert!(
        problems
            .iter()
            .any(|problem| matches!(problem, Problem::HistoryAltered { .. })),
        "{problems:?}"
    );
}

#[test]
fn kept_balances_follow_every_edit_and_undo_and_a_wrong_one_is_detected() {
    let dir = tempfile::tempdir().unwrap();
    let mut book = fixture_in(Store::create(dir.path()).unwrap());
    let (salary, checking, groceries, savings) =
        (book.salary, book.checking, book.groceries, book.savings);
    book.transfer("Pay", salary, checking, 250_000);
    let shop = book.transaction(
        "Shop",
        &[(checking, -5_420, -5_420), (groceries, 5_420, 5_420)],
    );
    book.try_post(&shop).unwrap();

    // Move the shop's money to another account and change the figure: both accounts'
    // kept balances move with it, and undo moves them back.
    let mut edited = shop.clone();
    edited.splits[0].account = savings;
    edited.splits[0].value = Amount::from_minor(-6_000);
    edited.splits[0].quantity = Amount::from_minor(-6_000);
    edited.splits[1].value = Amount::from_minor(6_000);
    edited.splits[1].quantity = Amount::from_minor(6_000);
    book.try_edit(&edited).unwrap();
    assert_eq!(
        (
            book.balance(checking),
            book.balance(savings),
            book.balance(groceries)
        ),
        (250_000, -6_000, 6_000)
    );
    book.assert_healthy();
    assert!(book.undo());
    assert_eq!(
        (
            book.balance(checking),
            book.balance(savings),
            book.balance(groceries)
        ),
        (244_580, 0, 5_420)
    );
    book.assert_healthy();

    // Someone changes a kept balance behind the store's back.
    let outsider = rusqlite::Connection::open(dir.path().join(Store::DATABASE_FILE)).unwrap();
    outsider
        .execute("UPDATE account_balance SET quantity = quantity + 1", [])
        .unwrap();
    drop(outsider);

    let problems = book.store.verify().unwrap();
    assert!(
        problems
            .iter()
            .any(|problem| matches!(problem, Problem::BalanceOutOfStep { .. })),
        "{problems:?}"
    );
}

#[test]
fn monthly_totals_follow_dates_accounts_and_closing_marks_and_a_wrong_one_is_detected() {
    let dir = tempfile::tempdir().unwrap();
    let mut book = fixture_in(Store::create(dir.path()).unwrap());
    let (checking, groceries, salary) = (book.checking, book.groceries, book.salary);
    let mut shop = book.transaction(
        "Shop",
        &[(checking, -5_420, -5_420), (groceries, 5_420, 5_420)],
    );
    shop.post_date = Date::constant(2026, 1, 31);
    book.try_post(&shop).unwrap();
    book.transfer("Pay", salary, checking, 250_000);
    let month = |book: &Fixture, account: AccountId, year: i16, month: i8| {
        book.store
            .read()
            .month_totals(
                Date::constant(year, month, 1),
                Date::constant(year, month, 1),
            )
            .unwrap()
            .into_iter()
            .filter(|total| total.account == account)
            .map(|total| (total.quantity, total.closing))
            .next()
            .unwrap_or_default()
    };
    assert_eq!(month(&book, groceries, 2026, 1), (5_420, 0));
    assert_eq!(month(&book, checking, 2026, 11), (250_000, 0));

    // Moved into February: January empties and February takes it.
    let mut moved = shop.clone();
    moved.post_date = Date::constant(2026, 2, 1);
    book.try_edit(&moved).unwrap();
    assert_eq!(month(&book, groceries, 2026, 1), (0, 0));
    assert_eq!(month(&book, groceries, 2026, 2), (5_420, 0));
    book.assert_healthy();

    // Marked as a closing entry: its part is kept apart, and undo takes the mark back.
    let new = book.clock.change("transaction.closing", "Shop");
    book.store
        .write(&new, |writer| writer.set_closing(shop.id, true))
        .unwrap();
    assert_eq!(month(&book, groceries, 2026, 2), (5_420, 5_420));
    assert!(
        book.store
            .read()
            .transaction(shop.id)
            .unwrap()
            .unwrap()
            .closing
    );
    book.assert_healthy();
    assert!(book.undo());
    assert_eq!(month(&book, groceries, 2026, 2), (5_420, 0));
    assert!(book.undo());
    assert_eq!(month(&book, groceries, 2026, 1), (5_420, 0));
    book.assert_healthy();

    // Someone changes a kept total behind the store's back.
    let outsider = rusqlite::Connection::open(dir.path().join(Store::DATABASE_FILE)).unwrap();
    outsider
        .execute(
            "UPDATE account_month SET quantity = quantity + 1 WHERE month = '2026-01'",
            [],
        )
        .unwrap();
    drop(outsider);
    let problems = book.store.verify().unwrap();
    assert!(
        problems
            .iter()
            .any(|problem| matches!(problem, Problem::MonthOutOfStep { .. })),
        "{problems:?}"
    );
}

#[test]
fn the_financial_year_is_kept_with_the_book_and_undone_like_anything_else() {
    let mut book = fixture();
    let read = |book: &Fixture| book.store.read().book().unwrap().unwrap().year_start;
    assert_eq!(read(&book), YearStart::JANUARY);
    let april = YearStart::parse("04-06").unwrap();
    let new = book.clock.change("book.year_start", "04-06");
    book.store
        .write(&new, |writer| writer.set_year_start(april))
        .unwrap();
    assert_eq!(read(&book), april);
    assert!(book.undo());
    assert_eq!(read(&book), YearStart::JANUARY);
}

#[derive(Clone, Debug)]
enum MonthAction {
    Post {
        month: i8,
        day: i8,
        from: usize,
        to: usize,
        amount: i64,
    },
    Move {
        which: usize,
        month: i8,
    },
    Retarget {
        which: usize,
        to: usize,
        amount: i64,
    },
    Delete {
        which: usize,
    },
    Closing {
        which: usize,
        closing: bool,
    },
    Undo,
    Redo,
}

fn month_action() -> impl Strategy<Value = MonthAction> {
    prop_oneof![
        4 => (1..=12_i8, 1..=28_i8, 0..4_usize, 0..4_usize, 1..1_000_000_i64).prop_map(
            |(month, day, from, to, amount)| MonthAction::Post { month, day, from, to, amount }
        ),
        2 => (0..8_usize, 1..=12_i8).prop_map(|(which, month)| MonthAction::Move { which, month }),
        2 => (0..8_usize, 0..4_usize, 1..1_000_000_i64)
            .prop_map(|(which, to, amount)| MonthAction::Retarget { which, to, amount }),
        1 => (0..8_usize).prop_map(|which| MonthAction::Delete { which }),
        1 => (0..8_usize, any::<bool>())
            .prop_map(|(which, closing)| MonthAction::Closing { which, closing }),
        2 => Just(MonthAction::Undo),
        1 => Just(MonthAction::Redo),
    ]
}

impl Fixture {
    /// A transaction posted earlier, as it now stands, if it still exists.
    fn still(&self, posted: &[TransactionId], which: usize) -> Option<Transaction> {
        let id = posted.get(which).copied()?;
        Some(self.store.read().transaction(id).unwrap()?.transaction)
    }

    fn act(&mut self, action: &MonthAction, posted: &mut Vec<TransactionId>) {
        let accounts = [self.checking, self.savings, self.groceries, self.salary];
        match action {
            MonthAction::Post {
                month,
                day,
                from,
                to,
                amount,
            } => {
                let mut transaction = self.transaction(
                    "Move",
                    &[
                        (accounts[*to], *amount, *amount),
                        (accounts[*from], -amount, -amount),
                    ],
                );
                transaction.post_date = Date::constant(2025, *month, *day);
                self.try_post(&transaction).unwrap();
                posted.push(transaction.id);
            }
            MonthAction::Move { which, month } => {
                if let Some(mut moved) = self.still(posted, *which) {
                    moved.post_date = Date::constant(2025, *month, 15);
                    self.try_edit(&moved).unwrap();
                }
            }
            MonthAction::Retarget { which, to, amount } => {
                if let Some(mut changed) = self.still(posted, *which) {
                    changed.splits[0].account = accounts[*to];
                    changed.splits[0].value = Amount::from_minor(*amount);
                    changed.splits[0].quantity = Amount::from_minor(*amount);
                    changed.splits[1].value = Amount::from_minor(-amount);
                    changed.splits[1].quantity = Amount::from_minor(-amount);
                    self.try_edit(&changed).unwrap();
                }
            }
            MonthAction::Delete { which } => {
                if let Some(gone) = self.still(posted, *which) {
                    let new = self.clock.change("transaction.delete", "Move");
                    self.store
                        .write(&new, |writer| writer.delete_transaction(gone.id))
                        .unwrap();
                }
            }
            MonthAction::Closing { which, closing } => {
                if let Some(marked) = self.still(posted, *which) {
                    let new = self.clock.change("transaction.closing", "Move");
                    self.store
                        .write(&new, |writer| writer.set_closing(marked.id, *closing))
                        .unwrap();
                }
            }
            // Undo stops short of the book's creation, which is not what this is about.
            MonthAction::Undo => {
                let target = self.store.read().undo_target().unwrap();
                if target.is_some_and(|set| set.command != "book.create") {
                    self.undo();
                }
            }
            MonthAction::Redo => {
                self.redo();
            }
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]

    /// Whatever is posted, moved between months, changed, deleted, marked as a closing entry,
    /// undone or redone, every kept monthly total is what the splits add up to.
    #[test]
    fn monthly_totals_always_equal_the_splits(
        actions in proptest::collection::vec(month_action(), 1..30),
    ) {
        let mut book = fixture();
        let mut posted = Vec::new();
        for action in &actions {
            book.act(action, &mut posted);
            prop_assert_eq!(
                book.store.verify().unwrap(),
                Vec::<Problem>::new(),
                "after {:?}",
                action
            );
        }
    }
}

#[test]
fn removing_a_change_set_from_the_middle_of_history_is_detected() {
    let dir = tempfile::tempdir().unwrap();
    let mut book = fixture_in(Store::create(dir.path()).unwrap());
    let (salary, checking) = (book.salary, book.checking);
    book.transfer("Pay", salary, checking, 250_000);
    book.transfer("Bonus", salary, checking, 10_000);

    let outsider = rusqlite::Connection::open(dir.path().join(Store::DATABASE_FILE)).unwrap();
    outsider
        .execute_batch(
            "DELETE FROM change WHERE change_set_seq = (SELECT seq FROM change_set WHERE detail = 'Pay');
             DELETE FROM change_set WHERE detail = 'Pay';",
        )
        .unwrap();
    drop(outsider);

    let problems = book.store.verify().unwrap();
    assert!(
        problems
            .iter()
            .any(|problem| matches!(problem, Problem::HistoryUnlinked { .. })),
        "{problems:?}"
    );
}

// ---------------------------------------------------------------------------------------
// Properties: the promises hold for any sequence of actions
// ---------------------------------------------------------------------------------------

#[derive(Clone, Debug)]
enum Action {
    Transfer { from: usize, to: usize, amount: i64 },
    Undo,
    Redo,
}

fn action() -> impl Strategy<Value = Action> {
    prop_oneof![
        4 => (0..4_usize, 0..4_usize, 1..10_000_000_i64)
            .prop_map(|(from, to, amount)| Action::Transfer { from, to, amount }),
        2 => Just(Action::Undo),
        1 => Just(Action::Redo),
    ]
}

/// What the balances should be, worked out without a database: a stack of transfers in
/// effect and a stack of transfers undone.
#[derive(Default)]
struct Model {
    done: Vec<(usize, usize, i64)>,
    undone: Vec<(usize, usize, i64)>,
}

impl Model {
    fn balances(&self) -> [i64; 4] {
        let mut balances = [0; 4];
        for (from, to, amount) in &self.done {
            balances[*to] += amount;
            balances[*from] -= amount;
        }
        balances
    }
}

/// Runs a sequence of actions against a real store and the model side by side.
fn run(book: &mut Fixture, actions: &[Action]) -> Result<Model, TestCaseError> {
    let accounts = [book.checking, book.savings, book.groceries, book.salary];
    let mut model = Model::default();
    for action in actions {
        match action {
            Action::Transfer { from, to, amount } => {
                book.transfer("Transfer", accounts[*from], accounts[*to], *amount);
                model.done.push((*from, *to, *amount));
                model.undone.clear();
            }
            // The model stops at the first transfer; the store could go on to undo the
            // book's creation, which is not what this property is about.
            Action::Undo => {
                if let Some(transfer) = model.done.pop() {
                    prop_assert!(book.undo());
                    model.undone.push(transfer);
                }
            }
            Action::Redo => {
                let redone = book.redo();
                match model.undone.pop() {
                    Some(transfer) => {
                        prop_assert!(redone);
                        model.done.push(transfer);
                    }
                    None => prop_assert!(!redone),
                }
            }
        }
        let expected = model.balances();
        let actual = book.balances();
        for (index, account) in accounts.iter().enumerate() {
            prop_assert_eq!(
                actual[account],
                expected[index],
                "account {} after {:?}",
                index,
                action
            );
        }
    }
    Ok(model)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn balances_always_equal_the_sum_of_the_transfers_in_effect(
        actions in proptest::collection::vec(action(), 0..30),
    ) {
        let mut book = fixture();
        run(&mut book, &actions)?;
        prop_assert_eq!(book.store.verify().unwrap(), Vec::<Problem>::new());
    }

    #[test]
    fn undoing_everything_and_redoing_everything_returns_each_earlier_state_exactly(
        transfers in proptest::collection::vec((0..4_usize, 0..4_usize, 1..10_000_000_i64), 1..12),
    ) {
        let mut book = fixture();
        let accounts = [book.checking, book.savings, book.groceries, book.salary];
        let mut digests = vec![book.digest()];
        for (from, to, amount) in &transfers {
            book.transfer("Transfer", accounts[*from], accounts[*to], *amount);
            digests.push(book.digest());
        }

        for expected in digests.iter().rev().skip(1) {
            prop_assert!(book.undo());
            prop_assert_eq!(&book.digest(), expected);
        }
        for expected in digests.iter().skip(1) {
            prop_assert!(book.redo());
            prop_assert_eq!(&book.digest(), expected);
        }
        prop_assert!(!book.redo());
        prop_assert_eq!(book.store.verify().unwrap(), Vec::<Problem>::new());
    }

    /// The proof that the history is complete: a second, empty book fed nothing but the
    /// first book's recorded changes ends up holding exactly the same data. This is the
    /// property that sync between devices will rest on.
    #[test]
    fn replaying_the_recorded_changes_onto_an_empty_book_rebuilds_it_exactly(
        actions in proptest::collection::vec(action(), 0..30),
    ) {
        let mut original = fixture();
        run(&mut original, &actions)?;
        let changes = original.store.read().changes_since(0).unwrap();

        let mut copy = Store::in_memory().unwrap();
        let mut clock = Clock::new();
        copy.write(&clock.change("history.replay", ""), |writer| {
            for change in &changes {
                writer.apply(change, Direction::Forward)?;
            }
            Ok::<_, StoreError>(())
        })
        .unwrap();

        prop_assert_eq!(copy.content_digest().unwrap(), original.digest());
        prop_assert_eq!(copy.verify().unwrap(), Vec::<Problem>::new());
    }
}

// ---------------------------------------------------------------------------------------
// Editing, deleting and clearing
// ---------------------------------------------------------------------------------------

impl Fixture {
    fn try_edit(&mut self, transaction: &Transaction) -> Result<Committed<()>, StoreError> {
        let new = self
            .clock
            .change("transaction.edit", &transaction.description);
        self.store
            .write(&new, |writer| writer.update_transaction(transaction))
    }

    fn stored(&self, id: TransactionId) -> Transaction {
        self.store
            .read()
            .transaction(id)
            .unwrap()
            .expect("the transaction exists")
            .transaction
    }

    fn new_split(&mut self, account: AccountId, amount: i64) -> Split {
        Split {
            id: SplitId::from_uuid(self.clock.uuid()),
            account,
            value: Amount::from_minor(amount),
            quantity: Amount::from_minor(amount),
            memo: String::new(),
            action: String::new(),
            reconcile: ReconcileState::Unreconciled,
        }
    }
}

#[test]
fn a_posted_transaction_reads_back_exactly_as_written() {
    let mut book = fixture();
    let (salary, checking) = (book.salary, book.checking);
    let mut pay = book.transaction(
        "Pay",
        &[(checking, 250_000, 250_000), (salary, -250_000, -250_000)],
    );
    pay.number = Some("1001".into());
    pay.notes = "November".into();
    pay.splits[0].memo = "Net pay".into();
    pay.splits[1].action = "Salary".into();
    book.try_post(&pay).unwrap();

    let stored = book.store.read().transaction(pay.id).unwrap().unwrap();
    assert_eq!(stored.transaction, pay);
    let missing = TransactionId::from_uuid(Uuid::from_u128(999_999));
    assert!(book.store.read().transaction(missing).unwrap().is_none());
}

#[test]
fn editing_a_transaction_updates_adds_and_removes_splits_and_one_undo_restores_it() {
    let mut book = fixture();
    let (checking, groceries, savings) = (book.checking, book.groceries, book.savings);
    let shop = book.transfer("Shop", checking, groceries, 5_420);
    let before = book.digest();

    // The shop was 60.00, and 10.00 of it went to savings rather than groceries.
    let mut edited = book.stored(shop.id);
    edited.description = "Weekly shop".into();
    edited.splits[0].value = Amount::from_minor(5_000);
    edited.splits[0].quantity = Amount::from_minor(5_000);
    edited.splits[1].value = Amount::from_minor(-6_000);
    edited.splits[1].quantity = Amount::from_minor(-6_000);
    let extra = book.new_split(savings, 1_000);
    edited.splits.push(extra);
    let committed = book.try_edit(&edited).unwrap();

    assert_eq!(committed.tables, ["txn", "split"]);
    assert_eq!(book.stored(shop.id), edited);
    assert_eq!(book.balance(groceries), 5_000);
    assert_eq!(book.balance(savings), 1_000);
    assert_eq!(book.balance(checking), -6_000);

    // Now drop the savings split again, and put it all back on groceries.
    let mut trimmed = edited.clone();
    trimmed.splits.pop();
    trimmed.splits[0].value = Amount::from_minor(6_000);
    trimmed.splits[0].quantity = Amount::from_minor(6_000);
    book.try_edit(&trimmed).unwrap();
    assert_eq!(book.stored(shop.id).splits.len(), 2);
    assert_eq!(book.balance(savings), 0);

    assert!(book.undo());
    assert!(book.undo());
    assert_eq!(book.digest(), before);
    book.assert_healthy();
}

#[test]
fn an_edit_that_changes_nothing_records_nothing() {
    let mut book = fixture();
    let (checking, groceries) = (book.checking, book.groceries);
    let shop = book.transfer("Shop", checking, groceries, 5_420);
    let unchanged = book.stored(shop.id);

    let committed = book.try_edit(&unchanged).unwrap();

    assert!(committed.change_set.is_none());
    assert_eq!(committed.changes, 0);
}

#[test]
fn an_edit_that_would_unbalance_a_transaction_is_refused_and_leaves_it_as_it_was() {
    let mut book = fixture();
    let (checking, groceries) = (book.checking, book.groceries);
    let shop = book.transfer("Shop", checking, groceries, 5_420);
    let before = book.digest();

    let mut lopsided = book.stored(shop.id);
    lopsided.splits[0].value = Amount::from_minor(9_999);
    lopsided.splits[0].quantity = Amount::from_minor(9_999);

    assert!(matches!(
        book.try_edit(&lopsided),
        Err(StoreError::Unbalanced { .. })
    ));
    assert_eq!(book.digest(), before);
}

#[test]
fn editing_a_transaction_that_does_not_exist_is_an_error() {
    let mut book = fixture();
    let (checking, groceries) = (book.checking, book.groceries);
    let ghost = book.transaction("Ghost", &[(groceries, 100, 100), (checking, -100, -100)]);
    assert!(matches!(
        book.try_edit(&ghost),
        Err(StoreError::NotFound { .. })
    ));
}

#[test]
fn deleting_a_transaction_removes_it_and_undo_brings_it_back() {
    let mut book = fixture();
    let (checking, groceries) = (book.checking, book.groceries);
    let shop = book.transfer("Shop", checking, groceries, 5_420);
    let before = book.digest();

    let new = book.clock.change("transaction.delete", "Shop");
    let committed = book
        .store
        .write(&new, |writer| writer.delete_transaction(shop.id))
        .unwrap();

    assert_eq!(committed.tables, ["split", "txn"]);
    assert!(book.store.read().transaction(shop.id).unwrap().is_none());
    assert_eq!(book.balance(groceries), 0);

    assert!(book.undo());
    assert_eq!(book.digest(), before);
    book.assert_healthy();
}

#[test]
fn clearing_marks_only_the_splits_in_that_account() {
    let mut book = fixture();
    let (checking, groceries) = (book.checking, book.groceries);
    let shop = book.transfer("Shop", checking, groceries, 5_420);

    let new = book.clock.change("transaction.clear", "Shop");
    let marked = book
        .store
        .write(&new, |writer| {
            writer.set_reconcile_state(shop.id, checking, ReconcileState::Cleared)
        })
        .unwrap();

    assert_eq!(marked.value, 1);
    let stored = book.stored(shop.id);
    let state_in = |account: AccountId| {
        stored
            .splits
            .iter()
            .find(|split| split.account == account)
            .unwrap()
            .reconcile
    };
    assert_eq!(state_in(checking), ReconcileState::Cleared);
    assert_eq!(state_in(groceries), ReconcileState::Unreconciled);
}

// ---------------------------------------------------------------------------------------
// The register, autocomplete and a transaction's history
// ---------------------------------------------------------------------------------------

#[test]
fn the_register_lists_an_account_s_transactions_by_date_with_what_is_on_the_other_side() {
    let mut book = fixture();
    let (checking, groceries, savings, salary) =
        (book.checking, book.groceries, book.savings, book.salary);

    let mut shop = book.transaction(
        "Shop",
        &[(groceries, 5_420, 5_420), (checking, -5_420, -5_420)],
    );
    shop.post_date = Date::constant(2026, 11, 14);
    shop.splits[1].memo = "Card".into();
    let mut pay = book.transaction(
        "Pay",
        &[(checking, 250_000, 250_000), (salary, -250_000, -250_000)],
    );
    pay.post_date = Date::constant(2026, 11, 1);
    let mut split_up = book.transaction(
        "Split up",
        &[
            (checking, -3_000, -3_000),
            (groceries, 1_000, 1_000),
            (savings, 2_000, 2_000),
        ],
    );
    split_up.post_date = Date::constant(2026, 11, 20);
    // Entered out of date order on purpose.
    for transaction in [&shop, &split_up, &pay] {
        book.try_post(transaction).unwrap();
    }

    let entries = book.store.read().register(checking).unwrap();

    let order: Vec<&str> = entries
        .iter()
        .map(|entry| entry.description.as_str())
        .collect();
    assert_eq!(order, ["Pay", "Shop", "Split up"]);
    let shop_entry = &entries[1];
    assert_eq!(shop_entry.quantity, Amount::from_minor(-5_420));
    assert_eq!(shop_entry.memo, "Card");
    assert_eq!(shop_entry.state, ReconcileState::Unreconciled);
    assert_eq!(shop_entry.others.len(), 1);
    assert_eq!(shop_entry.others[0].account, groceries);
    assert_eq!(shop_entry.others[0].value, Amount::from_minor(5_420));
    let other_accounts: Vec<AccountId> = entries[2]
        .others
        .iter()
        .map(|other| other.account)
        .collect();
    assert_eq!(other_accounts, [groceries, savings]);

    assert!(
        book.store
            .read()
            .register(book.brokerage)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn autocomplete_offers_the_latest_transaction_for_each_matching_description() {
    let mut book = fixture();
    let (checking, groceries, savings) = (book.checking, book.groceries, book.savings);

    let mut old_coffee =
        book.transaction("Coffee", &[(groceries, 300, 300), (checking, -300, -300)]);
    old_coffee.post_date = Date::constant(2026, 1, 1);
    let mut new_coffee =
        book.transaction("coffee", &[(groceries, 450, 450), (checking, -450, -450)]);
    new_coffee.post_date = Date::constant(2026, 6, 1);
    let coop = book.transaction(
        "Co-op groceries",
        &[(groceries, 8_000, 8_000), (checking, -8_000, -8_000)],
    );
    let saving = book.transaction("Cocoa fund", &[(savings, 500, 500), (checking, -500, -500)]);
    let cash = book.transaction("Cash", &[(groceries, 100, 100), (checking, -100, -100)]);
    for transaction in [&old_coffee, &new_coffee, &coop, &saving, &cash] {
        book.try_post(transaction).unwrap();
    }

    let read = book.store.read();
    assert_eq!(
        read.latest_by_description("co", None, 10).unwrap(),
        [coop.id, saving.id, new_coffee.id]
    );
    assert_eq!(
        read.latest_by_description("co", Some(groceries), 10)
            .unwrap(),
        [coop.id, new_coffee.id]
    );
    assert_eq!(read.latest_by_description("c", None, 2).unwrap().len(), 2);
    assert!(
        read.latest_by_description("%", None, 10)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn a_transaction_s_history_follows_it_through_edits_undo_and_deletion() {
    let mut book = fixture();
    let (checking, groceries) = (book.checking, book.groceries);
    let shop = book.transfer("Shop", checking, groceries, 5_420);
    let mut edited = book.stored(shop.id);
    edited.description = "Weekly shop".into();
    book.try_edit(&edited).unwrap();
    book.undo();
    let new = book.clock.change("transaction.delete", "Shop");
    book.store
        .write(&new, |writer| writer.delete_transaction(shop.id))
        .unwrap();
    // Another transaction's history does not leak in.
    book.transfer("Other", checking, groceries, 100);

    let history = book.store.read().transaction_history(shop.id).unwrap();

    let summary: Vec<(ChangeKind, &str, usize)> = history
        .iter()
        .map(|entry| {
            (
                entry.set.kind,
                entry.set.command.as_str(),
                entry.changes.len(),
            )
        })
        .collect();
    assert_eq!(
        summary,
        [
            (ChangeKind::Do, "transaction.post", 3),
            (ChangeKind::Do, "transaction.edit", 1),
            (ChangeKind::Undo, "transaction.edit", 1),
            (ChangeKind::Do, "transaction.delete", 3),
        ]
    );
    let edit = &history[1].changes[0];
    assert_eq!(edit.op, ChangeOp::Update);
    assert!(edit.after.as_deref().unwrap().contains("Weekly shop"));
}

#[test]
fn a_change_recorded_before_a_column_existed_can_still_be_undone() {
    let dir = tempfile::tempdir().unwrap();
    let mut book = fixture_in(Store::create(dir.path()).unwrap());
    let (checking, groceries) = (book.checking, book.groceries);
    let shop = book.transfer("Shop", checking, groceries, 5_420);
    let mut edited = book.stored(shop.id);
    edited.description = "Weekly shop".into();
    book.try_edit(&edited).unwrap();

    // Make the edit's record look as it would have before transactions had notes.
    let outsider = rusqlite::Connection::open(dir.path().join(Store::DATABASE_FILE)).unwrap();
    let stripped = outsider
        .execute(
            "UPDATE change SET before = json_remove(before, '$.notes'),
                               after = json_remove(after, '$.notes')
              WHERE tbl = 'txn' AND op = 'update'",
            [],
        )
        .unwrap();
    assert_eq!(stripped, 1);
    drop(outsider);

    assert!(book.undo());
    assert_eq!(book.stored(shop.id).description, "Shop");
}

// ---------------------------------------------------------------------------------------
// Books written by earlier versions
// ---------------------------------------------------------------------------------------

/// A folder holding a small book that milestone 1's engine wrote, at schema version 3.
/// `damage` runs on it first, as another program might, with foreign keys off.
fn version_three_book(damage: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let conn = rusqlite::Connection::open(dir.path().join(Store::DATABASE_FILE)).unwrap();
    // The dump lists the history before the change sets it refers to.
    conn.pragma_update(None, "foreign_keys", false).unwrap();
    conn.execute_batch(include_str!("fixtures/book-v3.sql"))
        .unwrap();
    conn.execute_batch(damage).unwrap();
    dir
}

/// Every row a query returns, each value as stored.
fn rows(conn: &rusqlite::Connection, sql: &str) -> Vec<Vec<Value>> {
    let mut statement = conn.prepare(sql).unwrap();
    let width = statement.column_count();
    statement
        .query_map([], |row| (0..width).map(|index| row.get(index)).collect())
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
}

/// The columns each table that makes up the book has, in order; none for a table it does
/// not have yet.
fn book_columns(conn: &rusqlite::Connection) -> Vec<Vec<String>> {
    TRACKED_TABLES
        .iter()
        .map(|table| {
            conn.prepare("SELECT name FROM pragma_table_info(?1) ORDER BY cid")
                .unwrap()
                .query_map([table], |row| row.get(0))
                .unwrap()
                .collect::<Result<_, _>>()
                .unwrap()
        })
        .collect()
}

/// Every row of every table that makes up the book, each with the columns given for its
/// table, so that a book upgraded since can be compared with what it held before. A table
/// with no columns given reads as empty, as it is just after the upgrade makes it.
fn book_rows(conn: &rusqlite::Connection, columns: &[Vec<String>]) -> Vec<Vec<Vec<Value>>> {
    TRACKED_TABLES
        .iter()
        .zip(columns)
        .map(|(table, columns)| {
            if columns.is_empty() {
                return Vec::new();
            }
            let list: Vec<String> = columns
                .iter()
                .map(|column| format!("\"{column}\""))
                .collect();
            rows(
                conn,
                &format!("SELECT {} FROM \"{table}\" ORDER BY id", list.join(", ")),
            )
        })
        .collect()
}

#[test]
fn a_book_from_schema_version_three_upgrades_with_its_history_and_seals_intact() {
    let dir = version_three_book("");
    let file = dir.path().join(Store::DATABASE_FILE);
    let (columns, book, sets, changes) = {
        let old = rusqlite::Connection::open(&file).unwrap();
        let columns = book_columns(&old);
        (
            columns.clone(),
            book_rows(&old, &columns),
            rows(&old, "SELECT * FROM change_set ORDER BY seq"),
            rows(
                &old,
                "SELECT seq, change_set_id, tbl, row_id, op, before, after, subject
                   FROM change ORDER BY seq",
            ),
        )
    };
    assert_eq!((sets.len(), changes.len()), (11, 52));

    let mut store = Store::open(dir.path(), Clock::new().now()).unwrap();

    // Every seal still checks, and each device's chain still links up.
    assert_eq!(store.verify().unwrap(), Vec::<Problem>::new());
    let new = rusqlite::Connection::open(&file).unwrap();
    let version: i32 = new
        .pragma_query_value(None, "user_version", |row| row.get(0))
        .unwrap();
    assert_eq!(version, SCHEMA_VERSION);
    // The book and its change sets are untouched, and every change is where it was, in
    // the same change set, now named by its position. Columns added since hold their
    // defaults: no closing entries, and a financial year from 1 January.
    assert_eq!(book_rows(&new, &columns), book);
    assert_eq!(
        rows(&new, "SELECT DISTINCT closing FROM txn"),
        [[Value::Integer(0)]]
    );
    assert_eq!(
        rows(&new, "SELECT year_start FROM book"),
        [[Value::Text("01-01".into())]]
    );
    assert_eq!(rows(&new, "SELECT * FROM change_set ORDER BY seq"), sets);
    assert_eq!(
        rows(
            &new,
            "SELECT c.seq, s.id, c.tbl, c.row_id, c.op, c.before, c.after, c.subject
               FROM change c JOIN change_set s ON s.seq = c.change_set_seq
              ORDER BY c.seq",
        ),
        changes
    );
    assert_eq!(
        rows(
            &new,
            "SELECT name FROM sqlite_schema WHERE type = 'index' AND tbl_name = 'change'
              ORDER BY name"
        ),
        [
            [Value::Text("change_by_set".into())],
            [Value::Text("change_by_subject".into())]
        ]
    );

    // A transaction's history still groups its changes by the change set that made them.
    let shop = store
        .read()
        .latest_by_description("Weekly shop", None, 1)
        .unwrap()[0];
    let commands: Vec<String> = store
        .read()
        .transaction_history(shop)
        .unwrap()
        .into_iter()
        .map(|entry| entry.set.command)
        .collect();
    assert_eq!(
        commands,
        ["transaction.post", "transaction.edit", "transaction.clear"]
    );

    // What was recorded before the upgrade can be undone and redone after it: first the
    // second device's posting, then the clearing before it.
    let mut clock = Clock::new();
    let upgraded = store.content_digest().unwrap();
    let undone = store.undo(&clock.stamp()).unwrap().unwrap();
    assert_eq!(undone.target.detail, "Cinema");
    let undone = store.undo(&clock.stamp()).unwrap().unwrap();
    assert_eq!(undone.target.command, "transaction.clear");
    assert_ne!(store.content_digest().unwrap(), upgraded);
    assert!(store.redo(&clock.stamp()).unwrap().is_some());
    assert!(store.redo(&clock.stamp()).unwrap().is_some());
    assert_eq!(store.content_digest().unwrap(), upgraded);
    assert_eq!(store.verify().unwrap(), Vec::<Problem>::new());

    // New changes carry on the numbering rather than reusing any.
    let first_new: i64 = new
        .query_row(
            "SELECT MIN(seq) FROM change WHERE change_set_seq > 11",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(first_new, 53);
}

/// Damage done to a book by another program, as SQL, and how verify should report it.
type Damage = (&'static str, fn(&Problem) -> bool);

#[test]
fn damage_done_before_the_upgrade_is_still_reported_after_it() {
    let reported_as: [Damage; 4] = [
        // A recorded change, edited after the fact.
        (
            "UPDATE change SET after = replace(after, 'November pay', 'October pay')
              WHERE tbl = 'txn' AND op = 'insert'",
            |problem| matches!(problem, Problem::HistoryAltered { seq: 2 }),
        ),
        // A change set taken out of the middle of the history, with its changes.
        (
            "DELETE FROM change WHERE change_set_id =
                 (SELECT id FROM change_set WHERE command = 'transaction.post' AND detail = 'Dinner');
             DELETE FROM change_set WHERE command = 'transaction.post' AND detail = 'Dinner';",
            |problem| matches!(problem, Problem::HistoryUnlinked { seq: 5 }),
        ),
        // The same, but leaving its changes behind with nothing to belong to.
        (
            "DELETE FROM change_set WHERE command = 'transaction.post' AND detail = 'Dinner';",
            |problem| {
                matches!(problem, Problem::BrokenReference { table, refers_to }
                    if table == "change" && refers_to == "change_set")
            },
        ),
        // A change set left open, naming one that does not exist.
        (
            "UPDATE change_context SET change_set_id = 'no such change set';",
            |problem| matches!(problem, Problem::OpenChangeSet),
        ),
    ];
    for (damage, expected) in reported_as {
        let dir = version_three_book(damage);
        let store = Store::open(dir.path(), Clock::new().now()).unwrap();
        let problems = store.verify().unwrap();
        assert!(problems.iter().any(expected), "{damage}\n{problems:?}");
    }
}

#[test]
fn an_upgrade_that_frees_much_of_the_file_gives_the_space_back_to_the_disk() {
    // A long history, as far as the size of the file goes: the book's first three changes
    // recorded two thousand times over.
    let dir = version_three_book(
        "WITH RECURSIVE n (i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 2000)
         INSERT INTO change (change_set_id, tbl, row_id, op, before, after, subject)
         SELECT c.change_set_id, c.tbl, c.row_id, c.op, c.before, c.after, c.subject
           FROM change c, n
          WHERE c.seq <= 3;",
    );
    let file = dir.path().join(Store::DATABASE_FILE);
    let before = fs::metadata(&file).unwrap().len();

    let store = Store::open(dir.path(), Clock::new().now()).unwrap();

    let conn = rusqlite::Connection::open(&file).unwrap();
    let free: i64 = conn
        .pragma_query_value(None, "freelist_count", |row| row.get(0))
        .unwrap();
    assert_eq!(free, 0);
    assert!(fs::metadata(&file).unwrap().len() < before);
    // The rewritten file passed through the write-ahead log, which is left empty.
    let log = fs::metadata(dir.path().join("book.db-wal")).map_or(0, |log| log.len());
    assert_eq!(log, 0);
    drop(store);
}

#[test]
fn positions_of_changes_lost_before_the_upgrade_are_never_used_again() {
    // The last change set taken away, changes and all, so the highest position in use
    // falls from 52 to 49.
    let dir = version_three_book(
        "DELETE FROM change WHERE change_set_id = (SELECT id FROM change_set WHERE seq = 11);
         DELETE FROM change_set WHERE seq = 11;",
    );
    let mut store = Store::open(dir.path(), Clock::new().now()).unwrap();
    let mut clock = Clock::new();
    let shares = Commodity::new(
        CommodityId::from_uuid(clock.uuid()),
        CommodityKind::Security,
        "ACME",
        "Acme Corporation",
        Scale::new(0).unwrap(),
    )
    .unwrap();
    store
        .write(&clock.change("commodity.create", "ACME"), |writer| {
            writer.insert_commodity(&shares)
        })
        .unwrap();

    let positions: Vec<i64> = store
        .read()
        .changes_since(49)
        .unwrap()
        .iter()
        .map(|change| change.seq)
        .collect();
    assert_eq!(positions, [53]);
}

// ---------------------------------------------------------------------------------------
// Statements, the inbox and rules
// ---------------------------------------------------------------------------------------

impl Fixture {
    /// Imports a statement for an account: one change set holding the statement and a
    /// line for each (amount, payee).
    fn import(&mut self, account: AccountId, lines: &[(i64, &str)]) -> Vec<StatementLineRow> {
        let statement = StatementRow {
            id: StatementId::from_uuid(self.clock.uuid()),
            account,
            format: "ofx".into(),
            file_name: "november.ofx".into(),
            file_hash: "hash".into(),
            bank_account: Some("000123".into()),
            layout: None,
            starts_on: Some(Date::constant(2026, 11, 1)),
            ends_on: Some(Date::constant(2026, 11, 30)),
            opening_balance: None,
            closing_balance: Some(Amount::from_minor(1_000)),
            closing_date: Some(Date::constant(2026, 11, 30)),
            imported_at: self.clock.now(),
            document_id: None,
        };
        let rows: Vec<StatementLineRow> = lines
            .iter()
            .enumerate()
            .map(|(index, (amount, payee))| StatementLineRow {
                id: StatementLineId::from_uuid(self.clock.uuid()),
                statement: statement.id,
                account,
                position: index as i64 + 1,
                bank_id: Some(format!("FIT{index}")),
                fingerprint: format!("print{index}"),
                post_date: Date::constant(2026, 11, 16),
                value_date: None,
                amount: Amount::from_minor(*amount),
                payee: (*payee).into(),
                memo: String::new(),
                number: None,
                kind: None,
                hint: None,
                chosen_account: None,
                description: None,
                state: LineState::Waiting,
                transaction: None,
            })
            .collect();
        let new = self.clock.change("statement.import", "november.ofx");
        self.store
            .write(&new, |writer| {
                writer.insert_statement(&statement)?;
                for row in &rows {
                    writer.insert_statement_line(row)?;
                }
                Ok::<_, StoreError>(())
            })
            .unwrap();
        rows
    }

    fn line(&self, id: StatementLineId) -> StatementLineRow {
        self.store.read().statement_line(id).unwrap().unwrap()
    }
}

#[test]
fn importing_entering_and_deleting_each_undo_exactly_and_in_a_safe_order() {
    let mut book = fixture();
    let (checking, groceries) = (book.checking, book.groceries);
    let before = book.digest();
    let lines = book.import(checking, &[(-5_420, "CORNER GROCER"), (-1_275, "CAFE")]);
    let imported = book.digest();
    let waiting = book
        .store
        .read()
        .lines_in_state(LineState::Waiting, Some(checking))
        .unwrap();
    assert_eq!(waiting.len(), 2);

    // Entering the first line: a transaction, and the line pointing at it.
    let shop = book.transaction(
        "Corner grocer",
        &[(groceries, 5_420, 5_420), (checking, -5_420, -5_420)],
    );
    let new = book.clock.change("inbox.enter", "Corner grocer");
    let entered_at = book.clock.now();
    book.store
        .write(&new, |writer| {
            writer.insert_transaction(&shop, entered_at)?;
            writer.settle_line(lines[0].id, LineState::Entered, Some(shop.id))
        })
        .unwrap();
    let entered = book.digest();
    assert_eq!(book.line(lines[0].id).transaction, Some(shop.id));
    assert_eq!(
        book.store.read().linked_transactions(checking).unwrap(),
        [shop.id].into_iter().collect()
    );

    // Deleting the transaction puts the line back in the inbox, in the same change set.
    let new = book.clock.change("transaction.delete", "Corner grocer");
    book.store
        .write(&new, |writer| writer.delete_transaction(shop.id))
        .unwrap();
    let line = book.line(lines[0].id);
    assert_eq!((line.state, line.transaction), (LineState::Waiting, None));
    book.assert_healthy();

    // Undoing the delete brings the transaction back before the line points at it again.
    assert!(book.undo());
    assert_eq!(book.digest(), entered);
    assert!(book.undo());
    assert_eq!(book.digest(), imported);
    assert!(book.undo());
    assert_eq!(book.digest(), before);
    assert!(book.redo());
    assert!(book.redo());
    assert_eq!(book.digest(), entered);
    book.assert_healthy();
}

#[test]
fn a_line_points_at_a_transaction_exactly_when_it_was_entered_or_matched() {
    let mut book = fixture();
    let checking = book.checking;
    let lines = book.import(checking, &[(-100, "A")]);
    let new = book.clock.change("inbox.enter", "A");
    let refused = book.store.write(&new, |writer| {
        writer.settle_line(lines[0].id, LineState::Entered, None)
    });
    assert!(matches!(refused, Err(StoreError::Sqlite(_))), "{refused:?}");
}

#[test]
fn open_entries_are_the_unreconciled_transactions_dated_in_range() {
    let mut book = fixture();
    let (checking, groceries, salary) = (book.checking, book.groceries, book.salary);
    let shop = book.transfer("Shop", checking, groceries, 5_420);
    let pay = book.transfer("Pay", salary, checking, 250_000);
    let new = book.clock.change("transaction.clear", "Pay");
    book.store
        .write(&new, |writer| {
            writer.set_reconcile_state(pay.id, checking, ReconcileState::Reconciled)
        })
        .unwrap();

    let november = (Date::constant(2026, 11, 1), Date::constant(2026, 11, 30));
    let open = book
        .store
        .read()
        .open_entries(checking, november.0, november.1)
        .unwrap();
    assert_eq!(open.len(), 1);
    assert_eq!(open[0].transaction, shop.id);
    assert_eq!(open[0].quantity, Amount::from_minor(-5_420));
    assert_eq!(open[0].description, "Shop");

    let december = (Date::constant(2026, 12, 1), Date::constant(2026, 12, 31));
    let later = book
        .store
        .read()
        .open_entries(checking, december.0, december.1)
        .unwrap();
    assert!(later.is_empty());
    assert_eq!(
        book.store.read().balance_on(checking, november.1).unwrap(),
        Amount::from_minor(250_000 - 5_420)
    );
}

#[test]
fn open_entries_found_through_their_dates_are_those_found_through_the_splits() {
    // A purchase from checking each month for three years, and checking seldom reconciled. A
    // month's dates hold far fewer transactions than checking has unreconciled splits, so a
    // month is read through the transactions in its dates; all three years, through checking's
    // unreconciled splits. Each must find what the other does.
    let mut book = fixture();
    let (checking, groceries, salary) = (book.checking, book.groceries, book.salary);
    let mut months = Vec::new();
    for month in 0..36_i8 {
        let (year, of_year) = (2024 + i16::from(month / 12), 1 + month % 12);
        let amount = 1_000 + i64::from(month);
        // Every third purchase is paid partly by card and partly in cash.
        let mut shop = if month % 3 == 0 {
            book.transaction(
                "Shop",
                &[
                    (groceries, amount, amount),
                    (checking, -400, -400),
                    (checking, 400 - amount, 400 - amount),
                ],
            )
        } else {
            book.transaction(
                "Shop",
                &[(groceries, amount, amount), (checking, -amount, -amount)],
            )
        };
        shop.post_date = Date::new(year, of_year, 15).unwrap();
        for (at, split) in shop.splits.iter_mut().enumerate().skip(1) {
            split.memo = format!("card {at}");
        }
        book.try_post(&shop).unwrap();
        let state = match month % 5 {
            0 => Some(ReconcileState::Reconciled),
            1 => Some(ReconcileState::Cleared),
            _ => None,
        };
        if let Some(state) = state {
            let new = book.clock.change("transaction.clear", "Shop");
            book.store
                .write(&new, |writer| {
                    writer.set_reconcile_state(shop.id, checking, state)
                })
                .unwrap();
        }
        // The pay, which checking has no part in.
        let mut pay = book.transaction(
            "Pay",
            &[(groceries, 50_000, 50_000), (salary, -50_000, -50_000)],
        );
        let first = Date::new(year, of_year, 1).unwrap();
        pay.post_date = first.last_of_month();
        book.try_post(&pay).unwrap();
        months.push((first, first.last_of_month()));
    }

    let read = book.store.read();
    let all = read
        .open_entries(
            checking,
            Date::constant(2024, 1, 1),
            Date::constant(2026, 12, 31),
        )
        .unwrap();
    assert_eq!(all.len(), 36 - 8, "a fifth are reconciled");
    let april = all
        .iter()
        .find(|entry| entry.post_date == Date::constant(2024, 4, 15))
        .unwrap();
    assert_eq!(april.quantity, Amount::from_minor(-1_003));
    assert_eq!(april.memo, "card 1 · card 2");
    assert_eq!(
        all.iter()
            .filter(|entry| entry.state == ReconcileState::Cleared)
            .count(),
        7
    );
    for (first, last) in months {
        let month = read.open_entries(checking, first, last).unwrap();
        let expected: Vec<_> = all
            .iter()
            .filter(|entry| entry.post_date >= first && entry.post_date <= last)
            .cloned()
            .collect();
        assert_eq!(month, expected, "{first}");
    }
}

#[test]
fn every_transactions_words_are_what_it_has_when_read_alone() {
    // The inbox learns from every transaction at once, read table by table, and from one that
    // changes later read alone: both must say the same of it.
    let mut book = fixture();
    let (checking, groceries, salary) = (book.checking, book.groceries, book.salary);
    let shop = book.transfer("Shop", checking, groceries, 5_420);
    let mut both = book.transaction(
        "Card and cash",
        &[
            (groceries, 3_000, 3_000),
            (checking, -1_000, -1_000),
            (checking, -2_000, -2_000),
        ],
    );
    both.splits[1].memo = "card".into();
    both.splits[2].memo = "cash".into();
    book.try_post(&both).unwrap();
    let mut pay = book.transaction(
        "Pay",
        &[
            (checking, 200_000, 200_000),
            (groceries, 50_000, 50_000),
            (salary, -250_000, -250_000),
        ],
    );
    pay.splits[2].memo = "November".into();
    book.try_post(&pay).unwrap();

    let read = book.store.read();
    let all = read.transaction_words().unwrap();
    assert_eq!(all.len(), 3);
    for words in &all {
        assert_eq!(
            read.transaction_words_of(words.transaction)
                .unwrap()
                .as_ref(),
            Some(words)
        );
    }
    let both = all
        .iter()
        .find(|words| words.transaction == both.id)
        .unwrap();
    assert_eq!(both.memo, "card cash");
    assert_eq!(
        both.postings,
        vec![
            (groceries, Amount::from_minor(3_000)),
            (checking, Amount::from_minor(-3_000))
        ]
    );
    assert!(all.iter().any(|words| words.transaction == shop.id));
}

#[test]
fn rules_and_csv_layouts_are_part_of_the_book() {
    let mut book = fixture();
    let (checking, groceries) = (book.checking, book.groceries);
    let before = book.digest();
    let rule = RuleRow {
        id: RuleId::from_uuid(book.clock.uuid()),
        position: 0,
        name: "Corner grocer".into(),
        condition: "\"corner grocer\"".into(),
        from_account: Some(checking),
        account: groceries,
        description: Some("Corner grocer".into()),
        enabled: true,
    };
    let layout = CsvLayoutRow {
        id: CsvLayoutId::from_uuid(book.clock.uuid()),
        name: "Fjordline".into(),
        header: "date\u{1f}amount".into(),
        layout: "{}".into(),
    };
    let new = book.clock.change("rule.create", "Corner grocer");
    book.store
        .write(&new, |writer| {
            writer.insert_rule(&rule)?;
            writer.insert_csv_layout(&layout)
        })
        .unwrap();
    assert_eq!(
        book.store.read().rules().unwrap(),
        std::slice::from_ref(&rule)
    );
    assert_eq!(
        book.store.read().csv_layouts().unwrap(),
        std::slice::from_ref(&layout)
    );

    let changed = RuleRow {
        enabled: false,
        ..rule.clone()
    };
    let new = book.clock.change("rule.edit", "Corner grocer");
    book.store
        .write(&new, |writer| writer.update_rule(&changed))
        .unwrap();
    assert!(!book.store.read().rule(rule.id).unwrap().unwrap().enabled);

    assert!(book.undo());
    assert!(book.undo());
    assert_eq!(book.digest(), before);
    book.assert_healthy();
}

// ---------------------------------------------------------------------------------------
// Reconciliation
// ---------------------------------------------------------------------------------------

impl Fixture {
    /// Reconciles `splits` of `account` against a statement closing at `closing`.
    fn reconcile(
        &mut self,
        account: AccountId,
        closing: i64,
        splits: &[SplitId],
    ) -> ReconciliationId {
        let id = ReconciliationId::from_uuid(self.clock.uuid());
        let opening = self.store.read().reconciled_balance(account).unwrap();
        let row = ReconciliationRow {
            id,
            account,
            statement_date: Date::constant(2026, 11, 30),
            opening_balance: opening,
            closing_balance: Amount::from_minor(closing),
            splits: splits.len() as i64,
            statement: None,
            document_id: None,
            finished_by: "tester".into(),
            finished_at: self.clock.now(),
        };
        let new = self.clock.change("reconcile.finish", "Checking");
        self.store
            .write(&new, |writer| {
                writer.insert_reconciliation(&row)?;
                for split in splits {
                    writer.reconcile_split(*split, id)?;
                }
                Ok::<_, StoreError>(())
            })
            .unwrap();
        id
    }

    fn split_in(transaction: &Transaction, account: AccountId) -> SplitId {
        transaction
            .splits
            .iter()
            .find(|split| split.account == account)
            .expect("a split in the account")
            .id
    }

    /// Whether the account's latest reconciliation no longer adds up.
    fn reconciliation_changed(&self, account: AccountId) -> bool {
        self.store.read().reconciliations(account).unwrap()[0].changed()
    }
}

#[test]
fn finishing_and_reopening_a_reconciliation_each_undo_exactly() {
    let mut book = fixture();
    let (checking, groceries, salary) = (book.checking, book.groceries, book.salary);
    let pay = book.transfer("Pay", salary, checking, 250_000);
    let shop = book.transfer("Shop", checking, groceries, 5_420);
    let before = book.digest();

    let covered = [
        Fixture::split_in(&pay, checking),
        Fixture::split_in(&shop, checking),
    ];
    let id = book.reconcile(checking, 244_580, &covered);
    let finished = book.digest();
    {
        let read = book.store.read();
        assert_eq!(
            read.reconciled_balance(checking).unwrap(),
            Amount::from_minor(244_580)
        );
        assert!(read.unreconciled_splits(checking).unwrap().is_empty());
        let summaries = read.reconciliations(checking).unwrap();
        assert_eq!(summaries.len(), 1);
        assert_eq!(summaries[0].covered, 2);
        assert!(!summaries[0].changed());
        assert_eq!(
            read.latest_reconciliation(checking)
                .unwrap()
                .map(|row| row.id),
            Some(id)
        );
    }
    book.assert_healthy();

    // Reopening sends its splits back to cleared and takes the record away.
    let new = book.clock.change("reconcile.reopen", "Checking");
    let reopened = book
        .store
        .write(&new, |writer| writer.delete_reconciliation(id))
        .unwrap();
    assert_eq!(reopened.value, 2);
    {
        let read = book.store.read();
        assert_eq!(
            read.reconciled_balance(checking).unwrap(),
            Amount::from_minor(0)
        );
        let states: Vec<ReconcileState> = read
            .unreconciled_splits(checking)
            .unwrap()
            .iter()
            .map(|split| split.state)
            .collect();
        assert_eq!(states, [ReconcileState::Cleared, ReconcileState::Cleared]);
        assert!(read.reconciliations(checking).unwrap().is_empty());
    }
    book.assert_healthy();

    assert!(book.undo());
    assert_eq!(book.digest(), finished);
    assert!(book.undo());
    assert_eq!(book.digest(), before);
    assert!(book.redo());
    assert_eq!(book.digest(), finished);
    book.assert_healthy();
}

#[test]
fn a_reconciled_split_deleted_or_unreconciled_leaves_its_reconciliation_and_undo_restores_it() {
    let mut book = fixture();
    let (checking, groceries, salary) = (book.checking, book.groceries, book.salary);
    let pay = book.transfer("Pay", salary, checking, 250_000);
    let shop = book.transfer("Shop", checking, groceries, 5_420);
    let covered = [
        Fixture::split_in(&pay, checking),
        Fixture::split_in(&shop, checking),
    ];
    book.reconcile(checking, 244_580, &covered);
    let reconciled = book.digest();
    assert!(!book.reconciliation_changed(checking));

    // Deleting a transaction it covered takes the split out of it first.
    let new = book.clock.change("transaction.delete", "Shop");
    book.store
        .write(&new, |writer| writer.delete_transaction(shop.id))
        .unwrap();
    book.assert_healthy();
    assert!(book.reconciliation_changed(checking));
    assert_eq!(
        book.store.read().reconciliations(checking).unwrap()[0].covered,
        1
    );
    assert!(book.undo());
    assert_eq!(book.digest(), reconciled);
    assert!(!book.reconciliation_changed(checking));

    // So does editing a split back to not reconciled.
    let mut edited = book.stored(pay.id);
    for split in &mut edited.splits {
        if split.account == checking {
            split.reconcile = ReconcileState::Unreconciled;
        }
    }
    book.try_edit(&edited).unwrap();
    book.assert_healthy();
    assert!(book.reconciliation_changed(checking));
    assert!(book.undo());
    assert_eq!(book.digest(), reconciled);

    // And clearing it from a register row.
    let new = book.clock.change("transaction.clear", "Pay");
    book.store
        .write(&new, |writer| {
            writer.set_reconcile_state(pay.id, checking, ReconcileState::Cleared)
        })
        .unwrap();
    book.assert_healthy();
    assert!(book.reconciliation_changed(checking));
    assert!(book.undo());
    assert_eq!(book.digest(), reconciled);

    // Changing a covered amount keeps the split in, and shows the reconciliation changed.
    let mut edited = book.stored(shop.id);
    for split in &mut edited.splits {
        split.value = Amount::from_minor(split.value.minor() * 2);
        split.quantity = Amount::from_minor(split.quantity.minor() * 2);
    }
    book.try_edit(&edited).unwrap();
    book.assert_healthy();
    assert!(book.reconciliation_changed(checking));
    assert!(book.undo());
    assert_eq!(book.digest(), reconciled);
    book.assert_healthy();
}

#[test]
fn a_reconciliation_that_counts_a_split_not_reconciled_is_found_by_verify() {
    let dir = tempfile::tempdir().unwrap();
    let mut book = fixture_in(Store::create(dir.path()).unwrap());
    let (checking, salary) = (book.checking, book.salary);
    let pay = book.transfer("Pay", salary, checking, 250_000);
    let split = Fixture::split_in(&pay, checking);
    book.reconcile(checking, 250_000, &[split]);
    book.assert_healthy();

    // Someone unmarks the split behind the store's back.
    let outsider = rusqlite::Connection::open(dir.path().join(Store::DATABASE_FILE)).unwrap();
    outsider
        .execute("DROP TRIGGER split_change_update", [])
        .unwrap();
    outsider
        .execute(
            "UPDATE split SET reconcile = 'n' WHERE id = ?1",
            [split.to_string()],
        )
        .unwrap();
    drop(outsider);

    let problems = book.store.verify().unwrap();
    assert!(
        problems.contains(&Problem::ReconciledSplitAstray {
            split: split.to_string()
        }),
        "{problems:?}"
    );
}

// ---------------------------------------------------------------------------------------
// Schedules
// ---------------------------------------------------------------------------------------

#[test]
fn a_schedule_reads_back_as_written_and_each_change_to_it_undoes_exactly() {
    use grev_domain::recurrence::End;
    use grev_domain::{MonthDay, Recurrence, Repeat, ScheduleId, ScheduleSplitId, Weekend};
    use grev_store::{ScheduleEntry, ScheduleRow, ScheduleSplitRow};

    let mut book = fixture();
    let (checking, groceries, savings) = (book.checking, book.groceries, book.savings);
    let before = book.digest();
    let recurrence = Recurrence::new(
        Date::constant(2027, 1, 31),
        Repeat::Months {
            interval: 1,
            day: MonthDay::Day(31),
        },
        Weekend::Before,
        End::After(12),
    )
    .unwrap();
    let mut split = |account, amount| ScheduleSplitRow {
        id: ScheduleSplitId::from_uuid(book.clock.uuid()),
        account,
        amount: Amount::from_minor(amount),
        memo: String::new(),
    };
    let first = split(groceries, 12_000);
    let second = split(checking, -12_000);
    let schedule = ScheduleRow {
        id: ScheduleId::from_uuid(book.clock.uuid()),
        description: "Veg box".into(),
        number: None,
        notes: String::new(),
        currency: book.usd,
        recurrence,
        done: 0,
        entry: ScheduleEntry::Ask,
        days_ahead: 3,
        enabled: true,
        splits: vec![first.clone(), second.clone()],
    };
    let new = book.clock.change("schedule.create", "Veg box");
    book.store
        .write(&new, |writer| writer.insert_schedule(&schedule))
        .unwrap();
    let created = book.digest();
    assert_eq!(
        book.store.read().schedule(schedule.id).unwrap().as_ref(),
        Some(&schedule)
    );
    assert_eq!(schedule.next(), Some(Date::constant(2027, 1, 29)));

    // Moved on twice: the 31st of January was a Sunday, moved to the Friday before.
    let advanced = ScheduleRow {
        done: 2,
        ..schedule.clone()
    };
    let new = book.clock.change("schedule.skip", "Veg box");
    book.store
        .write(&new, |writer| {
            writer.advance_schedule(schedule.id, &advanced)
        })
        .unwrap();
    assert_eq!(
        book.store
            .read()
            .schedule(schedule.id)
            .unwrap()
            .unwrap()
            .next(),
        Some(Date::constant(2027, 3, 31))
    );

    // Edited: one split changed, one gone, one new.
    let third = ScheduleSplitRow {
        id: ScheduleSplitId::from_uuid(book.clock.uuid()),
        account: savings,
        amount: Amount::from_minor(-12_500),
        memo: "From savings".into(),
    };
    let edited = ScheduleRow {
        description: "Bigger veg box".into(),
        splits: vec![
            ScheduleSplitRow {
                amount: Amount::from_minor(12_500),
                ..first.clone()
            },
            third,
        ],
        ..advanced.clone()
    };
    let new = book.clock.change("schedule.edit", "Bigger veg box");
    book.store
        .write(&new, |writer| writer.update_schedule(&edited))
        .unwrap();
    assert_eq!(
        book.store.read().schedule(schedule.id).unwrap().as_ref(),
        Some(&edited)
    );
    assert_eq!(
        book.store.read().schedules().unwrap(),
        std::slice::from_ref(&edited)
    );

    let new = book.clock.change("schedule.delete", "Bigger veg box");
    book.store
        .write(&new, |writer| writer.delete_schedule(schedule.id))
        .unwrap();
    assert!(book.store.read().schedules().unwrap().is_empty());
    book.assert_healthy();

    assert!(book.undo());
    assert!(book.undo());
    assert!(book.undo());
    assert_eq!(book.digest(), created);
    assert!(book.undo());
    assert_eq!(book.digest(), before);
    book.assert_healthy();
}

// ---------------------------------------------------------------------------------------
// Budgets
// ---------------------------------------------------------------------------------------

#[test]
fn a_budget_reads_back_as_written_and_each_change_to_it_undoes_exactly() {
    use grev_domain::{BudgetAmountId, BudgetId, BudgetLineId, BudgetPeriod, Periods};
    use grev_store::{BudgetAmountRow, BudgetLineRow, BudgetRow};

    let mut book = fixture();
    let (groceries, salary) = (book.groceries, book.salary);
    let before = book.digest();
    let periods = Periods::new(Date::constant(2027, 1, 1), BudgetPeriod::Month, 12).unwrap();
    let mut amount = |period, minor| BudgetAmountRow {
        id: BudgetAmountId::from_uuid(book.clock.uuid()),
        period,
        amount: Amount::from_minor(minor),
    };
    let food = BudgetLineRow {
        id: BudgetLineId::from_uuid(Uuid::from_u128(900)),
        account: groceries,
        amounts: vec![amount(0, 60_000), amount(1, 55_000)],
    };
    let pay = BudgetLineRow {
        id: BudgetLineId::from_uuid(Uuid::from_u128(901)),
        account: salary,
        amounts: vec![amount(0, -385_000)],
    };
    let budget = BudgetRow {
        id: BudgetId::from_uuid(book.clock.uuid()),
        name: "2027".into(),
        notes: String::new(),
        periods,
        lines: vec![food.clone(), pay.clone()],
    };
    let new = book.clock.change("budget.create", "2027");
    book.store
        .write(&new, |writer| writer.insert_budget(&budget))
        .unwrap();
    let created = book.digest();
    assert_eq!(
        book.store.read().budget(budget.id).unwrap().as_ref(),
        Some(&budget)
    );
    assert_eq!(budget.line_for(groceries).unwrap().amount_for(1), 55_000);
    assert_eq!(budget.line_for(groceries).unwrap().amount_for(2), 0);

    // One amount changed, one gone, one new; the salary line taken out.
    let changed = BudgetLineRow {
        amounts: vec![
            BudgetAmountRow {
                amount: Amount::from_minor(65_000),
                ..food.amounts[0].clone()
            },
            BudgetAmountRow {
                id: BudgetAmountId::from_uuid(book.clock.uuid()),
                period: 5,
                amount: Amount::from_minor(70_000),
            },
        ],
        ..food.clone()
    };
    let new = book.clock.change("budget.set", "Groceries");
    book.store
        .write(&new, |writer| {
            writer.save_budget_line(budget.id, &changed)?;
            writer.delete_budget_line(pay.id)
        })
        .unwrap();
    let stored = book.store.read().budget(budget.id).unwrap().unwrap();
    assert_eq!(stored.lines, vec![changed.clone()]);

    // Shortened to three months: what was planned for June goes.
    let shorter = BudgetRow {
        name: "Early 2027".into(),
        periods: Periods::new(Date::constant(2027, 1, 1), BudgetPeriod::Month, 3).unwrap(),
        lines: vec![BudgetLineRow {
            amounts: vec![changed.amounts[0].clone()],
            ..changed.clone()
        }],
        ..budget.clone()
    };
    let new = book.clock.change("budget.edit", "Early 2027");
    book.store
        .write(&new, |writer| writer.update_budget(&shorter))
        .unwrap();
    assert_eq!(
        book.store.read().budgets().unwrap(),
        std::slice::from_ref(&shorter)
    );

    let new = book.clock.change("budget.delete", "Early 2027");
    book.store
        .write(&new, |writer| writer.delete_budget(budget.id))
        .unwrap();
    assert!(book.store.read().budgets().unwrap().is_empty());
    book.assert_healthy();

    assert!(book.undo());
    assert!(book.undo());
    assert!(book.undo());
    assert_eq!(book.digest(), created);
    assert!(book.undo());
    assert_eq!(book.digest(), before);
    book.assert_healthy();
}

#[test]
fn what_accounts_did_is_added_up_between_two_dates() {
    let mut book = fixture();
    let (checking, groceries, salary) = (book.checking, book.groceries, book.salary);
    let on = |book: &mut Fixture, date: Date, splits: &[(AccountId, i64, i64)]| {
        let mut transaction = book.transaction("Shop", splits);
        transaction.post_date = date;
        book.try_post(&transaction).unwrap();
    };
    on(
        &mut book,
        Date::constant(2027, 1, 31),
        &[(groceries, 4_000, 4_000), (checking, -4_000, -4_000)],
    );
    on(
        &mut book,
        Date::constant(2027, 2, 1),
        &[(groceries, 2_500, 2_500), (checking, -2_500, -2_500)],
    );
    on(
        &mut book,
        Date::constant(2027, 2, 28),
        &[(checking, 385_000, 385_000), (salary, -385_000, -385_000)],
    );

    let quantity = |totals: &HashMap<AccountId, grev_store::Total>, account: AccountId| {
        totals.get(&account).map(|total| total.quantity)
    };
    let february = book
        .store
        .read()
        .day_totals(Date::constant(2027, 2, 1), Date::constant(2027, 2, 28))
        .unwrap();
    assert_eq!(quantity(&february, groceries), Some(2_500));
    assert_eq!(quantity(&february, salary), Some(-385_000));
    assert_eq!(quantity(&february, checking), Some(382_500));
    let january = book
        .store
        .read()
        .day_totals(Date::constant(2027, 1, 1), Date::constant(2027, 1, 31))
        .unwrap();
    assert_eq!(january.len(), 2);
    assert_eq!(quantity(&january, groceries), Some(4_000));
    // The kept monthly totals say the same.
    let months = book
        .store
        .read()
        .month_totals(Date::constant(2027, 1, 1), Date::constant(2027, 2, 1))
        .unwrap();
    let kept = |month: i8, account: AccountId| {
        months
            .iter()
            .find(|total| total.month == Date::constant(2027, month, 1) && total.account == account)
            .map(|total| total.quantity)
    };
    assert_eq!(kept(1, groceries), Some(4_000));
    assert_eq!(kept(2, checking), Some(382_500));
}

// ---------------------------------------------------------------------------------------
// Documents
// ---------------------------------------------------------------------------------------

impl Fixture {
    /// Keeps `content` as an original and records it as a waiting document.
    fn add_document(&mut self, content: &[u8], title: &str) -> DocumentRow {
        let hash = hash_of(content);
        self.store
            .originals()
            .keep(&hash, "application/pdf", content)
            .unwrap();
        let row = DocumentRow {
            id: DocumentId::from_uuid(self.clock.uuid()),
            kind: DocumentKind::Receipt,
            state: DocumentState::Waiting,
            title: title.into(),
            file_name: format!("{title}.pdf"),
            media_type: "application/pdf".into(),
            size: content.len() as u64,
            hash,
            issued_on: Some(Date::constant(2026, 11, 16)),
            due_on: None,
            supplier: "Corner Grocer".into(),
            number: None,
            currency: Some(self.usd),
            total: Some(Amount::from_minor(5_420)),
            tax: None,
            notes: String::new(),
            origin: DocumentOrigin::Dropped,
            added_at: self.clock.now(),
            added_by: "tester".into(),
            superseded_by: None,
        };
        let new = self.clock.change("document.add", title);
        self.store
            .write(&new, |writer| writer.insert_document(&row))
            .unwrap();
        row
    }

    /// Links a document to a transaction and files it, as confirming a receipt does.
    fn attach(&mut self, document: DocumentId, transaction: TransactionId) {
        let link = DocumentLinkId::from_uuid(self.clock.uuid());
        let new = self.clock.change("document.link", "Receipt");
        self.store
            .write(&new, |writer| {
                writer.link_document(link, document, transaction)?;
                writer.set_document_state(document, DocumentState::Filed)
            })
            .unwrap();
    }
}

#[test]
fn a_document_is_recorded_with_its_hash_and_undone_as_one_step() {
    let mut book = fixture();
    let before = book.digest();
    let row = book.add_document(b"%PDF-1.4 receipt", "Receipt");

    let read = book.store.read();
    assert_eq!(read.document(row.id).unwrap(), Some(row.clone()));
    assert_eq!(
        read.document_with_hash(&row.hash).unwrap(),
        Some(row.clone())
    );
    // The history keeps the hash that ties the record to its file.
    let history = read
        .subject_history(&format!("document:{}", row.id))
        .unwrap();
    let after = history[0].changes[0].after.as_deref().unwrap();
    assert!(after.contains(&row.hash), "{after}");
    book.assert_healthy();

    assert!(book.undo());
    assert_eq!(book.digest(), before);
    // The original stays, so that redo finds it.
    assert_eq!(
        book.store
            .originals()
            .read(&row.hash, "application/pdf")
            .unwrap(),
        b"%PDF-1.4 receipt"
    );
    assert!(book.redo());
    book.assert_healthy();
}

#[test]
fn what_a_record_says_about_its_file_can_never_change() {
    let mut book = fixture();
    let row = book.add_document(b"%PDF-1.4 receipt", "Receipt");
    let other_hash = format!("\"{}\"", "b".repeat(64));
    for (column, value) in [
        ("hash", other_hash.as_str()),
        ("size", "1"),
        ("media_type", "\"image/png\""),
        ("file_name", "\"other.pdf\""),
    ] {
        let new = book.clock.change("test", "");
        let change = grev_store::ChangeRecord {
            seq: 0,
            table: "document".into(),
            row_id: row.id.to_string(),
            op: ChangeOp::Update,
            before: None,
            after: Some(format!("{{\"id\":\"{}\",\"{column}\":{value}}}", row.id)),
        };
        let refused = book
            .store
            .write(&new, |writer| writer.apply(&change, Direction::Forward));
        let message = refused.unwrap_err().to_string();
        assert!(message.contains("cannot change"), "{column}: {message}");
    }
}

#[test]
fn a_document_links_to_a_transaction_in_the_transaction_s_history() {
    let mut book = fixture();
    let (checking, groceries) = (book.checking, book.groceries);
    let shop = book.transfer("Shop", checking, groceries, 5_420);
    let receipt = book.add_document(b"%PDF-1.4 receipt", "Receipt");
    let before = book.digest();

    book.attach(receipt.id, shop.id);

    let read = book.store.read();
    assert_eq!(
        read.document_targets(receipt.id).unwrap(),
        [DocumentTarget::Transaction(shop.id)]
    );
    assert_eq!(
        read.transaction_documents(shop.id).unwrap()[0].id,
        receipt.id
    );
    assert_eq!(read.register(checking).unwrap()[0].documents, 1);
    let history = read.transaction_history(shop.id).unwrap();
    assert!(
        history.iter().any(|entry| entry
            .changes
            .iter()
            .any(|change| change.table == "txn_document")),
        "linking shows in the transaction's history"
    );

    assert!(book.undo());
    assert_eq!(book.digest(), before);
    book.assert_healthy();
}

#[test]
fn deleting_a_transaction_sends_its_receipt_back_to_review_and_undo_relinks_it() {
    let mut book = fixture();
    let (checking, groceries) = (book.checking, book.groceries);
    let shop = book.transfer("Shop", checking, groceries, 5_420);
    let other = book.transfer("Other shop", checking, groceries, 1_000);
    let receipt = book.add_document(b"%PDF-1.4 receipt", "Receipt");
    let shared = book.add_document(b"%PDF-1.4 invoice", "Invoice");
    book.attach(receipt.id, shop.id);
    book.attach(shared.id, shop.id);
    book.attach(shared.id, other.id);
    let before = book.digest();

    let new = book.clock.change("transaction.delete", "Shop");
    book.store
        .write(&new, |writer| writer.delete_transaction(shop.id))
        .unwrap();

    let read = book.store.read();
    let state = |id| read.document(id).unwrap().unwrap().state;
    assert_eq!(state(receipt.id), DocumentState::Waiting);
    assert_eq!(
        state(shared.id),
        DocumentState::Filed,
        "still linked to the other transaction"
    );
    assert!(read.document_targets(receipt.id).unwrap().is_empty());

    assert!(book.undo());
    assert_eq!(book.digest(), before);
    book.assert_healthy();
}

#[test]
fn deleting_a_document_lets_go_of_everything_and_undo_puts_it_all_back() {
    let mut book = fixture();
    let (checking, groceries, salary) = (book.checking, book.groceries, book.salary);
    let shop = book.transfer("Shop", checking, groceries, 5_420);
    let pay = book.transfer("Pay", salary, checking, 250_000);
    let statement = book.add_document(b"%PDF-1.4 statement", "Statement");
    book.attach(statement.id, shop.id);
    let covered = [
        Fixture::split_in(&pay, checking),
        Fixture::split_in(&shop, checking),
    ];
    let reconciliation = book.reconcile(checking, 250_000 - 5_420, &covered);
    let new = book.clock.change("document.link", "Statement");
    book.store
        .write(&new, |writer| {
            writer.set_reconciliation_document(reconciliation, Some(statement.id))
        })
        .unwrap();
    assert_eq!(
        book.store
            .read()
            .document_targets(statement.id)
            .unwrap()
            .len(),
        2
    );
    let before = book.digest();

    let new = book.clock.change("document.delete", "Statement");
    book.store
        .write(&new, |writer| writer.delete_document(statement.id))
        .unwrap();

    assert!(book.store.read().document(statement.id).unwrap().is_none());
    assert_eq!(
        book.store.read().reconciliations(checking).unwrap()[0]
            .row
            .document_id,
        None
    );
    book.assert_healthy();
    assert!(book.undo());
    assert_eq!(book.digest(), before);
    book.assert_healthy();
}

#[test]
fn verify_notices_an_original_that_is_missing_altered_or_of_another_size() {
    let dir = tempfile::tempdir().unwrap();
    let mut book = fixture_in(Store::create(dir.path()).unwrap());
    let receipt = book.add_document(b"%PDF-1.4 receipt", "Receipt");
    book.assert_healthy();
    assert_eq!(
        book.store.verify_originals_fully().unwrap(),
        Vec::<Problem>::new()
    );

    let path = book
        .store
        .originals()
        .path(&receipt.hash, "application/pdf")
        .unwrap()
        .unwrap();
    let mut permissions = fs::metadata(&path).unwrap().permissions();
    #[allow(clippy::permissions_set_readonly_false)]
    permissions.set_readonly(false);
    fs::set_permissions(&path, permissions).unwrap();

    fs::write(&path, b"%PDF-1.4 altered!").unwrap();
    assert_eq!(
        book.store.verify().unwrap(),
        [Problem::OriginalWrongSize {
            document: receipt.id.to_string(),
            expected: 16,
            found: 17,
        }]
    );

    fs::write(&path, b"%PDF-1.4 receipT").unwrap();
    assert_eq!(book.store.verify().unwrap(), Vec::<Problem>::new());
    assert_eq!(
        book.store.verify_originals_fully().unwrap(),
        [Problem::OriginalAltered {
            document: receipt.id.to_string(),
        }]
    );

    fs::remove_file(&path).unwrap();
    assert_eq!(
        book.store.verify().unwrap(),
        [Problem::OriginalMissing {
            document: receipt.id.to_string(),
        }]
    );
}

#[test]
fn a_reconciliation_keeping_a_document_that_is_not_in_the_book_is_reported() {
    let mut book = fixture();
    let checking = book.checking;
    let reconciliation = book.reconcile(checking, 0, &[]);
    let ghost = DocumentId::from_uuid(book.clock.uuid());
    let new = book.clock.change("test", "");
    book.store
        .write(&new, |writer| {
            writer.set_reconciliation_document(reconciliation, Some(ghost))
        })
        .unwrap();
    assert_eq!(
        book.store.verify().unwrap(),
        [Problem::DocumentAstray {
            table: "reconciliation".into(),
            row: reconciliation.to_string(),
        }]
    );
}

// ---------------------------------------------------------------------------------------
// Keeping documents
// ---------------------------------------------------------------------------------------

#[test]
fn a_keeping_period_is_set_changed_and_taken_away_each_as_a_step_undo_takes_back() {
    let mut book = fixture();
    let none = book.digest();
    let first = RetentionRule {
        id: RetentionRuleId::from_uuid(book.clock.uuid()),
        kind: DocumentKind::Invoice,
        years: 10,
        counted_from: CountedFrom::YearEnd,
    };
    let new = book.clock.change("retention.set", "invoice");
    book.store
        .write(&new, |writer| writer.set_retention_rule(&first))
        .unwrap();
    assert_eq!(book.store.read().retention_rules().unwrap(), [first]);
    let ten = book.digest();

    // Setting it again changes the period it has, under the same id.
    let again = RetentionRule {
        id: RetentionRuleId::from_uuid(book.clock.uuid()),
        years: 6,
        counted_from: CountedFrom::Date,
        ..first
    };
    let new = book.clock.change("retention.set", "invoice");
    book.store
        .write(&new, |writer| writer.set_retention_rule(&again))
        .unwrap();
    assert_eq!(
        book.store.read().retention_rules().unwrap(),
        [RetentionRule {
            id: first.id,
            ..again
        }]
    );

    let new = book.clock.change("retention.set", "invoice");
    let taken = book
        .store
        .write(&new, |writer| {
            writer.delete_retention_rule(DocumentKind::Invoice)
        })
        .unwrap();
    assert!(taken.value);
    assert!(book.store.read().retention_rules().unwrap().is_empty());
    let subjects: Vec<String> = book
        .store
        .read()
        .subject_history(&format!("retention:{}", first.id))
        .unwrap()
        .iter()
        .map(|entry| entry.set.command.clone())
        .collect();
    assert_eq!(subjects.len(), 3);

    assert!(book.undo());
    assert!(book.undo());
    assert_eq!(book.digest(), ten);
    assert!(book.undo());
    assert_eq!(book.digest(), none);
}

#[test]
fn the_history_remembers_what_held_an_original_after_its_record_has_gone() {
    let mut book = fixture();
    let kept = book.add_document(b"%PDF-1.4 kept", "Kept");
    let gone = book.add_document(b"%PDF-1.4 gone", "Gone");
    let new = book.clock.change("document.delete", "Gone");
    book.store
        .write(&new, |writer| writer.delete_document(gone.id))
        .unwrap();
    let stray = hash_of(b"never in the book");

    let wanted = [gone.hash.clone(), kept.hash.clone(), stray.clone()]
        .into_iter()
        .collect();
    let known = book.store.read().last_known_documents(&wanted).unwrap();
    assert!(known[&gone.hash].gone);
    assert!(known[&gone.hash].image.contains("Gone.pdf"));
    assert!(!known[&kept.hash].gone);
    assert!(!known.contains_key(&stray));

    let removed = RemovedOriginalRow {
        id: RemovedOriginalId::from_uuid(book.clock.uuid()),
        hash: gone.hash.clone(),
        media_type: "application/pdf".into(),
        size: 13,
        file_name: "Gone.pdf".into(),
        removed_at: book.clock.now(),
        removed_by: "tester".into(),
    };
    let new = book.clock.change("document.remove_originals", "1");
    book.store
        .write(&new, |writer| writer.insert_removed_original(&removed))
        .unwrap();
    assert_eq!(book.store.read().removed_originals().unwrap(), [removed]);
    let ever = book.store.read().hashes_ever_known().unwrap();
    assert!(ever.contains(&kept.hash));
    assert!(ever.contains(&gone.hash));
    assert!(!ever.contains(&stray));
    book.assert_healthy();
}
