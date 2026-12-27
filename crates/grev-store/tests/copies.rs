//! Copies of a book, and going back to one, tested from the outside. What a stop or a full disk
//! leaves behind is tested beside the code itself.

use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;

use grev_domain::{
    Account, AccountId, AccountKind, Amount, BookId, ChangeSetId, Commodity, CommodityId,
    CommodityKind, Date, DocumentId, ErrorCode, ReconcileState, Scale, Split, SplitId, Transaction,
    TransactionId,
};
use grev_store::{
    BookBefore, Copies, CopyName, CopyReason, DocumentKind, DocumentOrigin, DocumentRow,
    DocumentState, NewChangeSet, Originals, Problem, SCHEMA_VERSION, Stamp, Store, StoreError,
    book_from_copy, go_back, hash_of, make_copy,
};
use jiff::Timestamp;
use rusqlite::types::Value;
use uuid::Uuid;

/// A household's book on the disk, with ids and times handed out in order.
struct Book {
    store: Store,
    ticks: u128,
    usd: CommodityId,
    checking: AccountId,
    groceries: AccountId,
}

impl Book {
    fn new(dir: &Path) -> Self {
        Self::counting_from(dir, 100)
    }

    /// One whose ids, its own among them, are others than those of a book begun elsewhere.
    fn counting_from(dir: &Path, ticks: u128) -> Self {
        let mut book = Book {
            store: Store::create(dir).unwrap(),
            ticks,
            usd: CommodityId::from_uuid(Uuid::from_u128(1)),
            checking: AccountId::from_uuid(Uuid::from_u128(2)),
            groceries: AccountId::from_uuid(Uuid::from_u128(3)),
        };
        let usd = Commodity::new(
            book.usd,
            CommodityKind::Currency,
            "USD",
            "US dollar",
            Scale::new(2).unwrap(),
        )
        .unwrap();
        let account = |id, name: &str, kind| Account {
            id,
            parent: None,
            name: name.into(),
            code: None,
            kind,
            commodity: usd.id,
            placeholder: false,
            hidden: false,
            description: String::new(),
            notes: String::new(),
        };
        let checking = account(book.checking, "Checking", AccountKind::Asset);
        let groceries = account(book.groceries, "Groceries", AccountKind::Expense);
        let id = BookId::from_uuid(book.uuid());
        let at = book.now();
        let change = book.change("book.create");
        book.store
            .write(&change, |writer| {
                writer.insert_commodity(&usd)?;
                writer.insert_book(id, "Household", usd.id, at)?;
                writer.insert_account(&checking, 0)?;
                writer.insert_account(&groceries, 1)
            })
            .unwrap();
        book
    }

    fn uuid(&mut self) -> Uuid {
        self.ticks += 1;
        Uuid::from_u128(self.ticks)
    }

    fn now(&self) -> Timestamp {
        now(i64::try_from(self.ticks).unwrap())
    }

    fn change(&mut self, command: &str) -> NewChangeSet {
        let id = ChangeSetId::from_uuid(self.uuid());
        NewChangeSet {
            stamp: Stamp {
                id,
                at: self.now(),
                actor: "tester".into(),
                device_id: "device-a".into(),
            },
            command: command.into(),
            detail: String::new(),
        }
    }

    /// Enters one week's shopping.
    fn shop(&mut self, amount: i64) {
        let splits = [(self.groceries, amount), (self.checking, -amount)]
            .map(|(account, amount)| Split {
                id: SplitId::from_uuid(self.uuid()),
                account,
                value: Amount::from_minor(amount),
                quantity: Amount::from_minor(amount),
                memo: String::new(),
                action: String::new(),
                reconcile: ReconcileState::Unreconciled,
            })
            .to_vec();
        let transaction = Transaction {
            id: TransactionId::from_uuid(self.uuid()),
            post_date: Date::constant(2026, 11, 16),
            currency: self.usd,
            description: "Weekly shop".into(),
            number: None,
            notes: String::new(),
            splits,
        };
        let change = self.change("transaction.post");
        self.store
            .write(&change, |writer| {
                writer.insert_transaction(&transaction, change.stamp.at)
            })
            .unwrap();
    }

    /// Keeps a receipt, and returns its hash.
    fn receipt(&mut self, title: &str) -> String {
        let content = format!("%PDF-1.4 {title}").into_bytes();
        let hash = hash_of(&content);
        self.store
            .originals()
            .keep(&hash, "application/pdf", &content)
            .unwrap();
        let change = self.change("document.add");
        let row = DocumentRow {
            id: DocumentId::from_uuid(self.uuid()),
            kind: DocumentKind::Receipt,
            state: DocumentState::Waiting,
            title: title.into(),
            file_name: format!("{title}.pdf"),
            media_type: "application/pdf".into(),
            size: content.len() as u64,
            hash: hash.clone(),
            issued_on: None,
            due_on: None,
            supplier: String::new(),
            number: None,
            currency: None,
            total: None,
            tax: None,
            notes: String::new(),
            origin: DocumentOrigin::Dropped,
            added_at: change.stamp.at,
            added_by: "tester".into(),
            superseded_by: None,
        };
        self.store
            .write(&change, |writer| writer.insert_document(&row))
            .unwrap();
        hash
    }

    fn digest(&self) -> String {
        self.store.content_digest().unwrap()
    }
}

fn now(second: i64) -> Timestamp {
    Timestamp::from_second(1_800_000_000 + second).unwrap()
}

/// Opens a copy as somebody would who has nothing else left: as the `book.db` of a new folder.
fn opened(copy: &Path) -> (tempfile::TempDir, Store) {
    let folder = tempfile::tempdir().unwrap();
    fs::copy(copy, folder.path().join(Store::DATABASE_FILE)).unwrap();
    let store = Store::open(folder.path(), now(0)).unwrap();
    (folder, store)
}

/// What a database's file says of itself in its first bytes: its mark, its version, and whether
/// it is one that needs a log beside it.
fn header(file: &Path) -> (u32, u32, bool) {
    let content = fs::read(file).unwrap();
    let number = |at: usize| u32::from_be_bytes(content[at..at + 4].try_into().unwrap());
    (number(68), number(60), content[18..20] != [1, 1])
}

/// The number that spells "BOOK".
const MARK: u32 = 0x424F_4F4B;

type Rows = Vec<Vec<Value>>;

/// Every table and index of a database as it was made, and every row of every table.
fn whole_content(file: &Path) -> (Rows, HashMap<String, Rows>) {
    let conn = rusqlite::Connection::open(file).unwrap();
    let rows = |sql: &str| -> Rows {
        let mut statement = conn.prepare(sql).unwrap();
        let width = statement.column_count();
        statement
            .query_map([], |row| (0..width).map(|index| row.get(index)).collect())
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap()
    };
    let schema = rows("SELECT type, name, tbl_name, sql FROM sqlite_schema ORDER BY type, name");
    let tables = schema
        .iter()
        .filter(|row| row[0] == Value::Text("table".into()))
        .map(|row| {
            let Value::Text(name) = &row[1] else {
                panic!("a table has a name");
            };
            let mut held = rows(&format!("SELECT * FROM \"{name}\""));
            held.sort_by_key(|row| format!("{row:?}"));
            (name.clone(), held)
        })
        .collect();
    (schema, tables)
}

/// A folder holding a small book that milestone 1's engine wrote, at schema version 3.
fn version_three_book() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let conn = rusqlite::Connection::open(dir.path().join(Store::DATABASE_FILE)).unwrap();
    conn.pragma_update(None, "foreign_keys", false).unwrap();
    conn.execute_batch(include_str!("fixtures/book-v3.sql"))
        .unwrap();
    dir
}

#[test]
fn a_copy_holds_what_its_book_holds_with_its_mark_and_its_version() {
    let dir = tempfile::tempdir().unwrap();
    let mut book = Book::new(dir.path());
    book.shop(5_420);
    book.receipt("Corner Grocer");

    let copy = make_copy(dir.path(), now(900), CopyReason::Asked).unwrap();

    let file = dir.path().join("backups/2027-01-15T08-15-00Z-asked.db");
    let copies = Copies::of_book(dir.path());
    assert_eq!(copies.path(copy.name), file);
    assert_eq!(copy.size, fs::metadata(&file).unwrap().len());
    // One file, which needs no log beside it.
    let version = u32::try_from(SCHEMA_VERSION).unwrap();
    assert_eq!(header(&file), (MARK, version, false));
    let facts = copy.facts.clone().unwrap();
    assert_eq!((facts.name.as_str(), facts.transactions), ("Household", 1));
    assert_eq!(facts.schema, SCHEMA_VERSION);
    let last = facts.last_change.unwrap();
    assert_eq!(last.seq, book.store.read().latest_change().unwrap());
    assert_eq!(copies.list().unwrap(), [copy]);

    // The book is as it was, and what is entered now is not in the copy.
    let then = book.digest();
    book.shop(1_000);
    let (_folder, store) = opened(&file);
    assert_eq!(store.content_digest().unwrap(), then);
    // It names its document, whose file is beside the book and not in the copy.
    assert!(matches!(
        store.verify().unwrap()[..],
        [Problem::OriginalMissing { .. }]
    ));
}

#[test]
fn a_book_is_copied_as_it_stands_while_another_program_writes_to_it() {
    let dir = tempfile::tempdir().unwrap();
    let mut book = Book::new(dir.path());
    let done = AtomicBool::new(false);
    let (digests, copies) = thread::scope(|scope| {
        let writer = scope.spawn(|| {
            let mut digests = HashMap::new();
            while !done.load(Ordering::Relaxed) {
                book.shop(100);
                let seq = book.store.read().latest_change().unwrap();
                digests.insert(seq, book.digest());
            }
            digests
        });
        let copies: Vec<_> = (0..6)
            .map(|index| make_copy(dir.path(), now(index), CopyReason::Asked).unwrap())
            .collect();
        done.store(true, Ordering::Relaxed);
        (writer.join().unwrap(), copies)
    });

    // Each is the book as it stood after one of the changes, whole.
    let mut ends = Vec::new();
    for copy in copies {
        let (_folder, store) = opened(&Copies::of_book(dir.path()).path(copy.name));
        assert_eq!(store.verify().unwrap(), []);
        let last = copy.facts.unwrap().last_change.unwrap();
        if let Some(digest) = digests.get(&last.seq) {
            assert_eq!(&store.content_digest().unwrap(), digest);
        } else {
            assert_eq!(last.seq, 1, "only the book's making was not noted");
        }
        ends.push(last.seq);
    }
    assert!(ends.is_sorted() && ends[0] < ends[5], "{ends:?}");
}

#[test]
fn a_book_of_an_older_version_is_copied_before_it_is_upgraded() {
    let dir = version_three_book();
    let file = dir.path().join(Store::DATABASE_FILE);
    let before = whole_content(&file);

    let store = Store::open(dir.path(), now(0)).unwrap();
    let copy = store.before_upgrade().unwrap().clone();
    assert_eq!(copy.name, CopyName::new(now(0), CopyReason::Upgrade));
    let facts = copy.facts.as_ref().unwrap();
    assert_eq!((facts.schema, facts.name.as_str()), (3, "Household"));
    let upgraded = store.content_digest().unwrap();
    assert_eq!(store.verify().unwrap(), []);
    drop(store);

    // The copy is sound, at the version it was at, and holds the same to the last row.
    let copies = Copies::of_book(dir.path());
    let kept = copies.path(copy.name);
    assert_eq!(header(&kept), (MARK, 3, false));
    let check: String = rusqlite::Connection::open(&kept)
        .unwrap()
        .query_row("PRAGMA integrity_check", [], |row| row.get(0))
        .unwrap();
    assert_eq!(check, "ok");
    assert_eq!(whole_content(&kept), before);
    let version = u32::try_from(SCHEMA_VERSION).unwrap();
    assert_eq!(header(&file).1, version);

    // Opened again, there is nothing to upgrade and nothing to copy.
    let store = Store::open(dir.path(), now(1)).unwrap();
    assert_eq!(store.before_upgrade(), None);
    drop(store);
    assert_eq!(copies.list().unwrap(), std::slice::from_ref(&copy));

    // Taken back to the copy, it is a book of the older version again, and is upgraded as before.
    // The copy is of that very book, so it needs no other.
    go_back(dir.path(), copy.name, now(2)).unwrap();
    assert_eq!(header(&file).1, 3);
    let store = Store::open(dir.path(), now(3)).unwrap();
    assert_eq!(store.before_upgrade(), Some(&copy));
    assert_eq!(store.content_digest().unwrap(), upgraded);
    let reasons: Vec<_> = copies
        .list()
        .unwrap()
        .iter()
        .map(|copy| copy.name.reason)
        .collect();
    assert_eq!(reasons, [CopyReason::GoingBack, CopyReason::Upgrade]);
}

#[test]
fn a_book_that_cannot_be_copied_is_not_upgraded() {
    let dir = version_three_book();
    let file = dir.path().join(Store::DATABASE_FILE);
    let before = whole_content(&file);
    // Something else has the folder's name, so that no copy can be made there.
    let in_the_way = dir.path().join("backups");
    fs::write(&in_the_way, "not a folder").unwrap();

    for _ in 0..2 {
        let error = Store::open(dir.path(), now(0)).map(drop).unwrap_err();
        assert_eq!(error.code(), "backup.failed", "{error}");
        assert_eq!(whole_content(&file), before);
        assert_eq!(header(&file).1, 3);
    }

    fs::remove_file(&in_the_way).unwrap();
    let store = Store::open(dir.path(), now(0)).unwrap();
    assert!(store.before_upgrade().is_some());
}

#[test]
fn a_folder_s_list_saves_opening_its_copies_and_is_made_again_when_it_is_gone() {
    let dir = tempfile::tempdir().unwrap();
    let mut book = Book::new(dir.path());
    let first = make_copy(dir.path(), now(1), CopyReason::Daily).unwrap();
    book.shop(2_000);
    let second = make_copy(dir.path(), now(2), CopyReason::Asked).unwrap();
    let copies = Copies::of_book(dir.path());
    // Two in one second have a second each.
    let third = make_copy(dir.path(), now(2), CopyReason::Asked).unwrap();
    assert_eq!(third.name.at, now(3));
    copies.remove(third.name).unwrap();

    // What is not a copy by its name is no business of the list's, and stays.
    for other in ["notes.txt", "2026-12-25T14-03-22Z-daily.db.bak"] {
        fs::write(copies.folder().join(other), "mine").unwrap();
    }
    let both = [second.clone(), first.clone()];
    assert_eq!(copies.list().unwrap(), both);

    // A copy that has gone bad is still known by the list, which nothing opens to look.
    let path = copies.path(first.name);
    let size = fs::metadata(&path).unwrap().len();
    fs::write(&path, vec![0; usize::try_from(size).unwrap()]).unwrap();
    assert_eq!(copies.list().unwrap(), both);
    // Going back to it is refused, and the book is as it was.
    let held = book.digest();
    drop(book);
    let refused = go_back(dir.path(), first.name, now(9)).unwrap_err();
    assert_eq!(refused.code(), "backup.unreadable", "{refused}");
    let store = Store::open(dir.path(), now(9)).unwrap();
    assert_eq!(store.content_digest().unwrap(), held);

    // Without its list the folder is read again, and the bad copy is seen for what it is.
    fs::remove_file(copies.folder().join("copies.json")).unwrap();
    let read = copies.look().unwrap();
    assert!(!copies.folder().join("copies.json").exists());
    assert_eq!((read[0].clone(), read[1].facts.clone()), (second, None));
    assert_eq!(copies.list().unwrap(), read);
    assert!(copies.folder().join("copies.json").exists());
    assert_eq!(
        fs::read_to_string(copies.folder().join("notes.txt")).unwrap(),
        "mine"
    );
}

#[test]
fn only_a_whole_copy_of_the_same_book_and_of_a_version_known_here_is_gone_back_to() {
    let (dir, other) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let mut book = Book::new(dir.path());
    let copy = make_copy(dir.path(), now(1), CopyReason::Daily).unwrap();
    book.shop(2_000);
    let held = book.digest();
    drop(book);
    let copies = Copies::of_book(dir.path());

    // Another household's, put there by hand.
    drop(Book::counting_from(other.path(), 5_000));
    let theirs = make_copy(other.path(), now(2), CopyReason::Daily).unwrap();
    copies
        .bring(&Copies::of_book(other.path()), &theirs)
        .unwrap();
    // One that a version to come wrote.
    let newer = CopyName::new(now(3), CopyReason::Daily);
    fs::copy(copies.path(copy.name), copies.path(newer)).unwrap();
    rusqlite::Connection::open(copies.path(newer))
        .unwrap()
        .pragma_update(None, "user_version", SCHEMA_VERSION + 1)
        .unwrap();
    // One that is not there.
    let missing = CopyName::new(now(4), CopyReason::Daily);

    for (name, code) in [
        (theirs.name, "backup.unreadable"),
        (newer, "store.newer_schema"),
        (missing, "backup.unreadable"),
    ] {
        let refused = go_back(dir.path(), name, now(9)).unwrap_err();
        assert_eq!(refused.code(), code, "{refused}");
        let store = Store::open(dir.path(), now(9)).unwrap();
        assert_eq!(store.content_digest().unwrap(), held);
    }

    // The one that is right is gone back to, and from there forward again.
    let BookBefore::Copy(before) = go_back(dir.path(), copy.name, now(9)).unwrap() else {
        panic!("the book that was there is a copy now");
    };
    assert_eq!(before.name, CopyName::new(now(9), CopyReason::GoingBack));
    assert_eq!(before.facts.as_ref().unwrap().transactions, 1);
    assert!(copies.list().unwrap().contains(&before));
    go_back(dir.path(), before.name, now(10)).unwrap();
    let store = Store::open(dir.path(), now(11)).unwrap();
    assert_eq!(store.content_digest().unwrap(), held);
    assert_eq!(store.verify().unwrap(), []);
}

#[test]
fn a_book_is_brought_back_from_a_second_place_alone_and_names_what_is_missing() {
    let place = tempfile::tempdir().unwrap();
    let (held, hashes) = {
        // The first computer, which is lost.
        let dir = tempfile::tempdir().unwrap();
        let mut book = Book::new(dir.path());
        book.shop(5_420);
        let hashes = ["Rent", "Insurance", "Roof"].map(|title| book.receipt(title));
        let copy = make_copy(dir.path(), now(900), CopyReason::Daily).unwrap();
        Copies::of_book(place.path())
            .bring(&Copies::of_book(dir.path()), &copy)
            .unwrap();
        for hash in &hashes {
            let kept = Originals::in_book(place.path());
            assert!(kept.bring(book.store.originals(), hash).unwrap());
        }
        (book.digest(), hashes)
    };

    let copies = Copies::of_book(place.path());
    let listed = copies.look().unwrap();
    let [copy] = &listed[..] else {
        panic!("one copy came to the second place: {listed:?}");
    };
    let originals = Originals::in_book(place.path());
    let home = tempfile::tempdir().unwrap();
    let dir = home.path().join("Household");
    let mut went = Vec::new();
    let brought = book_from_copy(
        &copies.path(copy.name),
        &originals,
        &dir,
        &mut |done, all| {
            went.push((done, all));
        },
    )
    .unwrap();
    assert_eq!((brought.documents, brought.missing.len()), (3, 0));
    assert_eq!(went, [(0, 3), (1, 3), (2, 3), (3, 3)]);
    let store = Store::open(&dir, now(1_000)).unwrap();
    assert_eq!(store.content_digest().unwrap(), held);
    assert_eq!(store.verify().unwrap(), []);
    assert_eq!(store.verify_originals_fully().unwrap(), []);
    drop(store);

    // There is a book there now, so nothing else is brought to the same folder.
    let again = book_from_copy(&copies.path(copy.name), &originals, &dir, &mut |_, _| ());
    assert!(matches!(again, Err(StoreError::AlreadyExists { .. })));

    // One file has gone from the second place, and one is not what it was.
    originals.remove(&hashes[0]).unwrap();
    let path = originals
        .path(&hashes[2], "application/pdf")
        .unwrap()
        .unwrap();
    let mut permissions = fs::metadata(&path).unwrap().permissions();
    #[allow(clippy::permissions_set_readonly_false)]
    permissions.set_readonly(false);
    fs::set_permissions(&path, permissions).unwrap();
    fs::write(&path, "%PDF-1.4 Rook").unwrap();
    let dir = home.path().join("Household 2");
    let brought =
        book_from_copy(&copies.path(copy.name), &originals, &dir, &mut |_, _| ()).unwrap();
    assert_eq!(brought.documents, 1);
    let missing: Vec<_> = brought
        .missing
        .iter()
        .map(|document| (document.title.as_str(), document.file_name.as_str()))
        .collect();
    assert_eq!(missing, [("Rent", "Rent.pdf"), ("Roof", "Roof.pdf")]);
    let store = Store::open(&dir, now(1_000)).unwrap();
    assert_eq!(store.content_digest().unwrap(), held);
    let named: Vec<_> = store
        .verify()
        .unwrap()
        .into_iter()
        .map(|problem| match problem {
            Problem::OriginalMissing { document } => document,
            other => panic!("nothing else is wrong: {other}"),
        })
        .collect();
    let told: Vec<_> = brought.missing.into_iter().map(|one| one.id).collect();
    assert_eq!(named, told);
}

#[test]
fn a_book_is_read_beside_its_owner_as_it_stood_when_it_was_opened() {
    let dir = tempfile::tempdir().unwrap();
    let mut book = Book::new(dir.path());
    book.shop(100);
    let then = book.digest();

    let beside = Store::open_to_read(dir.path()).unwrap();
    book.shop(200);
    book.receipt("Entered meanwhile");
    assert_eq!(beside.content_digest().unwrap(), then);
    assert_eq!(beside.verify().unwrap(), []);
    drop(beside);

    // It can change nothing.
    let mut beside = Store::open_to_read(dir.path()).unwrap();
    assert_eq!(beside.content_digest().unwrap(), book.digest());
    let change = book.change("book.rename");
    let refused = beside.write(&change, |writer| {
        writer.insert_removed_original(&grev_store::RemovedOriginalRow {
            id: grev_domain::RemovedOriginalId::from_uuid(Uuid::from_u128(77)),
            hash: hash_of(b"x"),
            media_type: "application/pdf".into(),
            size: 1,
            file_name: "x.pdf".into(),
            removed_at: change.stamp.at,
            removed_by: "tester".into(),
        })
    });
    assert!(refused.is_err());
    // A book of another version is not read this way.
    let old = version_three_book();
    assert!(Store::open_to_read(old.path()).is_err());
}
