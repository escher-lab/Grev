//! Where books are: making one in a place that is chosen, moving the open one to another folder, and
//! the books opened lately, driven the way the desktop shell drives them.

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command as Process, Stdio, exit};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use std::{env, fs, thread};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use grev_app::api::{
    AddDocuments, Command, DocumentFile, DocumentOrigin, MovedBookView, NewBookRequest, NewSplit,
    OldFolderKind, PlaceKind, PostTransaction, Session,
};
use grev_app::{
    App, AppError, Chosen, CopyReason, Identity, Moment, MoveSteps, OpenBook, refuse_unsafe,
};
use grev_docs::cache::{Cache, CachePlace, Known};
use grev_docs::helper::{ReadFiles, Refusal, Request};
use grev_docs::reading::Reading;
use grev_domain::ErrorCode;
use grev_store::{Originals, Store, hash_of};

fn identity() -> Identity {
    Identity {
        device_id: "device-a".into(),
        actor: "tester".into(),
    }
}

fn wanted(name: &str) -> NewBookRequest {
    NewBookRequest {
        name: name.into(),
        currency: "USD".into(),
        chart: Some("household".into()),
    }
}

/// A made-up computer: a folder that a service keeps in the cloud, one for books, and the settings.
struct Computer {
    work: tempfile::TempDir,
    open: OpenBook,
}

impl Computer {
    fn new() -> Self {
        let work = tempfile::tempdir().unwrap();
        let open = OpenBook::new(work.path().join("settings"), identity());
        Self { work, open }
    }

    /// The same with a book in the cloud, which has two documents, a copy and a second place.
    fn with_book() -> Self {
        let computer = Self::new();
        let open = &computer.open;
        open.create(&wanted("Household"), &computer.folder("Cloud"), &|_| {})
            .unwrap();
        for name in ["Receipt", "Payslip"] {
            add_document(open, name);
        }
        shop(open, "54.20");
        let backups = open.backups().unwrap();
        backups.make(CopyReason::Asked, &Moment::now()).unwrap();
        fs::create_dir(computer.folder("Other disk")).unwrap();
        backups
            .choose_second_place(&computer.folder("Other disk"), &Moment::now())
            .unwrap();
        assert!(backups.bring_to_second_place(&Moment::now()).unwrap());
        computer
    }

    fn folder(&self, name: &str) -> PathBuf {
        self.work.path().join(name)
    }

    fn old(&self) -> PathBuf {
        self.folder("Cloud").join("Household")
    }

    fn new_place(&self) -> PathBuf {
        self.folder("Grev").join("Household")
    }

    /// The note of the book to open next time, as the desktop app keeps it.
    fn last_book(&self) -> PathBuf {
        PathBuf::from(fs::read_to_string(self.folder("last-book")).unwrap())
    }

    /// Moves the open book as the desktop app does.
    fn move_to(&self, parent: &Path) -> Result<Option<MovedBookView>, AppError> {
        self.move_with(parent, &mut |_, _| {})
    }

    fn move_with(
        &self,
        parent: &Path,
        went: &mut dyn FnMut(u32, u32),
    ) -> Result<Option<MovedBookView>, AppError> {
        let last = self.folder("last-book");
        let steps = MoveSteps {
            went,
            switch: &|dir| fs::write(&last, dir.to_str().unwrap()),
            prepare: &|_| {},
        };
        self.open.move_book(parent, steps)
    }
}

fn dispatch(open: &OpenBook, command: Command) {
    let mut app = open.app();
    app.as_mut().expect("a book").dispatch(command).unwrap();
}

fn add_document(open: &OpenBook, name: &str) {
    dispatch(
        open,
        Command::AddDocuments(AddDocuments {
            files: vec![DocumentFile {
                file_name: format!("{name}.pdf"),
                content: STANDARD.encode(content_of(name)),
            }],
            origin: DocumentOrigin::Dropped,
            kind: None,
            link: None,
        }),
    );
}

fn content_of(name: &str) -> String {
    format!("%PDF-1.4\n% A made-up {name}\n")
}

fn shop(open: &OpenBook, amount: &str) {
    let split = |account: &str, quantity: String| NewSplit {
        id: None,
        account: account.into(),
        quantity,
        value: None,
        memo: None,
        action: None,
    };
    dispatch(
        open,
        Command::PostTransaction(PostTransaction {
            contact: None,
            date: "2026-12-20".into(),
            description: "Corner Grocer".into(),
            number: None,
            currency: None,
            notes: None,
            splits: vec![
                split("Expenses:Groceries", amount.into()),
                split("Assets:Checking", format!("-{amount}")),
            ],
        }),
    );
}

/// All that a book holds, whatever file it is packed in.
fn digest(dir: &Path) -> String {
    Store::open_to_read(dir).unwrap().content_digest().unwrap()
}

fn hashes(dir: &Path) -> Vec<String> {
    let files = Originals::in_book(dir).list().unwrap();
    files.into_iter().map(|file| file.hash).collect()
}

fn path_of(session: &Session) -> PathBuf {
    let book = session.book.as_ref().expect("a book is open");
    PathBuf::from(book.path.as_ref().unwrap())
}

fn refused(error: &AppError) -> (String, String) {
    let report = error.report();
    let reason = report.details.get("reason").cloned();
    (report.code, reason.unwrap_or_default())
}

#[test]
fn a_new_book_goes_into_a_folder_of_its_own() {
    let computer = Computer::new();
    let open = &computer.open;
    let parent = computer.folder("Grev");
    let made = |name: &str| {
        let session = open.create(&wanted(name), &parent, &|_| {}).unwrap();
        assert_eq!(open.dir(), Some(path_of(&session)));
        path_of(&session)
    };
    assert_eq!(made("Household"), parent.join("Household"));
    // A name that is taken gets a number, and a folder that is empty is as good as none.
    assert_eq!(made("Household"), parent.join("Household 2"));
    fs::create_dir(parent.join("Shop")).unwrap();
    assert_eq!(made("Shop"), parent.join("Shop"));
    fs::create_dir(parent.join("Club")).unwrap();
    fs::write(parent.join("Club").join("letter.txt"), "Dear Sam").unwrap();
    assert_eq!(made("Club"), parent.join("Club 2"));

    let gnucash = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../grev-import/tests/fixtures/household.gnucash");
    let brought = open.import(&gnucash, &parent, &|_| {}).unwrap();
    // On Windows `household` is the folder that is there already. On Linux it is another one.
    let same = parent.join("HOUSEHOLD").exists();
    let free = if same { "household 3" } else { "household" };
    assert_eq!(path_of(&brought.session), parent.join(free));
    assert_eq!(brought.report.transactions, 11);

    let refusal = open.create(&wanted("  "), &parent, &|_| {}).unwrap_err();
    assert_eq!(refusal.code(), "book.name_required");
    assert!(!parent.join("Book").exists());
    // The one that is open stays so.
    assert!(open.session().unwrap().book.is_some());
}

/// A server that nobody has. No request goes out for a folder on it: its path is enough.
#[cfg(windows)]
const ON_A_NETWORK: &str = r"\\server.invalid\books";

#[cfg(windows)]
#[test]
fn a_book_is_neither_made_brought_nor_moved_where_none_can_be_kept() {
    use grev_app::api::BringBackRequest;

    let computer = Computer::with_book();
    let open = &computer.open;
    let app_data = PathBuf::from(env::var_os("LOCALAPPDATA").unwrap());
    let own = app_data.join(Identity::APP_ID).join("Books");
    for (folder, code) in [
        (Path::new(ON_A_NETWORK), "place.network"),
        (own.as_path(), "place.reserved"),
    ] {
        let copies = open.backups().unwrap().view(&Moment::now()).unwrap();
        let copy = BringBackRequest {
            folder: computer.old().display().to_string(),
            name: copies.copies[0].name.clone(),
        };
        let gnucash = computer.folder("none.gnucash");
        for error in [
            open.create(&wanted("Shop"), folder, &|_| {}).unwrap_err(),
            open.import(&gnucash, folder, &|_| {}).unwrap_err(),
            open.bring_back(&copy, folder, &mut |_, _| {}, &|_| {})
                .unwrap_err(),
            computer.move_to(folder).unwrap_err(),
        ] {
            assert_eq!(error.code(), code);
            let shown = &error.report().details["folder"];
            assert_eq!(shown, &folder.display().to_string());
        }
    }
    assert!(!own.exists());
    assert_eq!(open.dir(), Some(computer.old()));
}

#[test]
fn no_path_is_taken_from_the_interface_but_one_that_was_chosen() {
    let work = tempfile::tempdir().unwrap();
    let (suggested, chosen) = (work.path().join("Grev"), work.path().join("Books"));
    let places = Chosen::new(Some(suggested.clone()));
    let shown = |path: &Path| path.display().to_string();
    let find = |path: &Path| places.find(&shown(path));
    assert_eq!(find(&chosen).unwrap_err().code(), "place.not_chosen");
    let place = places.suggested(refuse_unsafe).unwrap();
    assert_eq!(
        (place.folder, place.kind),
        (shown(&suggested), PlaceKind::Fine)
    );
    assert_eq!(find(&suggested).unwrap(), suggested);
    let place = places.place(&chosen, refuse_unsafe).unwrap();
    assert_eq!(place.folder, shown(&chosen));
    assert_eq!(find(&chosen).unwrap(), chosen);
    assert!(find(work.path()).is_err());
    // One that no book can go to is not taken note of.
    let refuse = |folder: &Path| {
        Err(AppError::PlaceNetwork {
            folder: folder.display().to_string(),
        })
    };
    let error = places.place(work.path(), refuse).unwrap_err();
    assert_eq!(error.code(), "place.network");
    assert!(find(work.path()).is_err());
    assert_eq!(places.suggested(refuse), None);
    assert_eq!(Chosen::new(None).suggested(refuse_unsafe), None);
}

#[test]
fn a_moved_book_is_open_in_its_new_place_with_all_that_was_known_of_it() {
    let computer = Computer::with_book();
    let open = &computer.open;
    let (key, now) = (open.key().unwrap(), digest(&computer.old()));
    let documents = hashes(&computer.old());
    open.have_stay().unwrap();
    assert!(open.whereabouts().unwrap().stays);
    let place = |open: &OpenBook| {
        let view = open.backups().unwrap().view(&Moment::now()).unwrap();
        (view.copies.len(), view.second_place.unwrap())
    };
    let before = place(open);

    let mut went = Vec::new();
    let moved = computer
        .move_with(&computer.folder("Grev"), &mut |done, all| {
            went.push((done, all));
        })
        .unwrap()
        .expect("nobody stopped it");
    assert_eq!(moved.folder, computer.new_place().display().to_string());
    assert_eq!((moved.documents, moved.missing, moved.damaged), (2, 0, 0));
    let renamed = computer.folder("Cloud").join("Household (moved to Grev)");
    assert_eq!(moved.old.kind, OldFolderKind::Renamed);
    assert_eq!(moved.old.path, renamed.display().to_string());
    // All is said to be done once nothing but the book itself is left.
    let (last, before_it) = went.split_last().unwrap();
    assert_eq!(last.0, last.1);
    assert!(
        went.is_sorted()
            && before_it
                .iter()
                .all(|(done, all)| done < all && *all == last.1)
    );

    assert_eq!(path_of(&moved.session), computer.new_place());
    assert_eq!(path_of(&open.session().unwrap()), computer.new_place());
    assert_eq!(open.dir(), Some(computer.new_place()));
    assert_eq!(computer.last_book(), computer.new_place());
    assert_eq!(digest(&computer.new_place()), now);
    assert_eq!(hashes(&computer.new_place()), documents);
    // The old one is whole, and is no longer where it was.
    assert_eq!((digest(&renamed), hashes(&renamed)), (now, documents));
    assert!(!computer.old().exists());

    // It has the settings it had, but for the one that was about its place.
    assert_eq!(open.key(), Some(key.clone()));
    let whereabouts = open.whereabouts().unwrap();
    assert_eq!(whereabouts.place.folder, moved.folder);
    assert!(!whereabouts.stays);
    assert_eq!(place(open), before);
    // The second place goes on as if nothing had been.
    shop(open, "12.00");
    let backups = open.backups().unwrap();
    backups.make(CopyReason::Asked, &Moment::now()).unwrap();
    assert!(backups.bring_to_second_place(&Moment::now()).unwrap());
    assert_eq!(place(open).0, before.0 + 1);
    let there: Vec<_> = fs::read_dir(computer.folder("Other disk"))
        .unwrap()
        .collect();
    assert_eq!(there.len(), 1, "one folder for one book");

    let recent = open.recent();
    assert_eq!(recent.len(), 1);
    assert_eq!((&recent[0].key, &recent[0].folder), (&key, &moved.folder));

    // And back again, to a folder that has its name again.
    let back = computer.move_to(&computer.folder("Cloud")).unwrap();
    assert_eq!(back.unwrap().folder, computer.old().display().to_string());
    assert_eq!(open.key(), Some(key));
}

#[test]
fn what_was_wrong_with_the_documents_before_is_said_and_keeps_no_book_from_moving() {
    let computer = Computer::with_book();
    add_document(&computer.open, "Letter");
    let originals = Originals::in_book(&computer.old());
    let hash = |name: &str| hash_of(content_of(name).as_bytes());
    // One is gone and one has changed on the disk, without a word to the book. Another file is
    // there that no document of the book has, as after going back to an earlier copy.
    for name in ["Receipt", "Payslip"] {
        originals.remove(&hash(name)).unwrap();
    }
    let payslip = originals
        .path(&hash("Payslip"), "application/pdf")
        .unwrap()
        .unwrap();
    let changed = content_of("Payslip").replace("made-up", "mode-up");
    fs::create_dir_all(payslip.parent().unwrap()).unwrap();
    fs::write(&payslip, &changed).unwrap();
    let loose = content_of("Loose");
    originals
        .keep(&hash("Loose"), "application/pdf", loose.as_bytes())
        .unwrap();

    let moved = computer.move_to(&computer.folder("Grev")).unwrap().unwrap();

    assert_eq!((moved.documents, moved.missing, moved.damaged), (2, 1, 1));
    let there = hashes(&computer.new_place());
    let mut expected = ["Letter", "Loose", "Payslip"].map(hash);
    expected.sort();
    assert_eq!(there, expected);
    let payslip = payslip.strip_prefix(computer.old()).unwrap();
    let came = fs::read_to_string(computer.new_place().join(payslip)).unwrap();
    assert_eq!(came, changed);
}

#[test]
fn nobody_finds_the_book_gone_or_changes_the_old_one_while_it_is_moved() {
    let computer = Computer::with_book();
    let open = &computer.open;
    let old = open.backups().unwrap();
    let (done, asked) = (AtomicBool::new(false), AtomicUsize::new(0));
    let entered = Mutex::new(0);
    thread::scope(|scope| {
        scope.spawn(|| {
            while !done.load(Ordering::Relaxed) {
                // What is entered before the book itself goes, goes with it.
                shop(open, "1.00");
                *entered.lock().unwrap() += 1;
                thread::sleep(Duration::from_millis(5));
            }
        });
        scope.spawn(|| {
            while !done.load(Ordering::Relaxed) {
                assert!(open.session().unwrap().book.is_some());
                asked.fetch_add(1, Ordering::Relaxed);
                thread::yield_now();
            }
        });
        for parent in ["Grev", "Cloud", "Grev"] {
            let moved = computer.move_to(&computer.folder(parent)).unwrap();
            assert_eq!(moved.unwrap().old.kind, OldFolderKind::Renamed);
        }
        done.store(true, Ordering::Relaxed);
    });
    assert!(asked.load(Ordering::Relaxed) > 0);
    let entered: u32 = *entered.lock().unwrap();
    let book = open.session().unwrap().book.unwrap();
    assert_eq!(book.transaction_count, 1 + entered);
    let app = open.app();
    assert!(app.as_ref().unwrap().verify_view().unwrap().healthy);
    drop(app);

    // Whatever waited for the old folder finds that it is no longer the book's, and says nothing
    // against the second place.
    assert_eq!(old.make_if_due(&Moment::now()).unwrap(), None);
    assert!(!old.bring_to_second_place(&Moment::now()).unwrap());
    let error = old.make(CopyReason::Asked, &Moment::now()).unwrap_err();
    assert_eq!(error.code(), "shell.no_book");
    let view = open.backups().unwrap().view(&Moment::now()).unwrap();
    assert_eq!(
        (view.failing, view.second_place.unwrap().trouble),
        (None, None)
    );
}

#[test]
fn a_move_that_somebody_stops_leaves_the_book_where_it_was() {
    let computer = Computer::with_book();
    let open = &computer.open;
    let now = digest(&computer.old());
    let ended = computer.move_with(&computer.folder("Grev"), &mut |done, _| {
        if done > 0 {
            open.stop_move();
        }
    });
    assert_eq!(ended.unwrap(), None);
    assert!(!computer.new_place().exists());
    assert_eq!(open.dir(), Some(computer.old()));
    assert_eq!(digest(&computer.old()), now);
    shop(open, "12.00");
    // Nothing is under way now that could be stopped, and the next one goes through.
    open.stop_move();
    assert!(
        computer
            .move_to(&computer.folder("Grev"))
            .unwrap()
            .is_some()
    );
}

#[test]
fn a_book_that_cannot_be_moved_is_open_as_it_was() {
    let computer = Computer::with_book();
    let open = &computer.open;
    let to = computer.folder("Grev");
    let failed = |parent: &Path, reason: &str| {
        let error = computer.move_to(parent).unwrap_err();
        assert_eq!(refused(&error), ("move.failed".into(), reason.into()));
        assert_eq!(path_of(&open.session().unwrap()), computer.old());
        shop(open, "1.00");
        assert!(!computer.new_place().exists());
    };
    // These are refused as soon as they are chosen, and only for a move.
    for (parent, reason) in [
        (computer.old(), "inside"),
        (computer.old().join("documents"), "inside"),
        (computer.folder("Cloud"), "here"),
    ] {
        failed(&parent, reason);
        let error = open.judge_place(true, &parent).unwrap_err();
        assert_eq!(refused(&error).1, reason);
        assert!(open.judge_place(false, &parent).is_ok());
    }
    assert!(open.judge_place(true, &to).is_ok());
    // Another program has it open.
    let other = App::open(&computer.old(), identity()).unwrap();
    failed(&to, "in_use");
    drop(other);
    // Something else has the name of the folder it is to go in.
    fs::write(computer.folder("file"), "").unwrap();
    let error = computer.move_to(&computer.folder("file")).unwrap_err();
    assert_eq!(error.code(), "move.failed");
    // Which book to open next time cannot be noted. Until it is, the old one is the book.
    let now = digest(&computer.old());
    let steps = MoveSteps {
        went: &mut |_, _| {},
        switch: &|_| Err(io::ErrorKind::StorageFull.into()),
        prepare: &|_| {},
    };
    let error = open.move_book(&to, steps).unwrap_err();
    assert_eq!(refused(&error).1, "full");
    assert!(!computer.new_place().exists());
    assert_eq!(digest(&computer.old()), now);
    // A document that has gone is nothing new, and holds up nothing.
    let hash = hash_of(content_of("Receipt").as_bytes());
    let file = Originals::in_book(&computer.old())
        .path(&hash, "application/pdf")
        .unwrap()
        .unwrap();
    let mut permissions = fs::metadata(&file).unwrap().permissions();
    #[allow(clippy::permissions_set_readonly_false)]
    permissions.set_readonly(false);
    fs::set_permissions(&file, permissions).unwrap();
    fs::remove_file(&file).unwrap();
    let moved = computer.move_to(&to).unwrap().unwrap();
    assert_eq!((moved.documents, moved.missing), (1, 1));

    open.close();
    let error = computer.move_to(&computer.folder("Cloud")).unwrap_err();
    assert_eq!(error.code(), "shell.no_book");
}

/// Reads nothing in any file, and takes a while about it.
struct Slow {
    reading: Arc<AtomicUsize>,
}

impl ReadFiles for Slow {
    fn read(&mut self, _: &Request, _: &[u8]) -> Result<(Reading, Vec<Vec<u8>>), Refusal> {
        self.reading.fetch_add(1, Ordering::Relaxed);
        thread::sleep(Duration::from_millis(400));
        let reading = Reading {
            pages: Vec::new(),
            page_count: 1,
            engine: None,
            invoice: None,
            pictures: Vec::new(),
        };
        Ok((reading, Vec::new()))
    }
}

#[test]
fn what_was_read_of_the_documents_goes_with_the_book_and_reading_goes_on() {
    let computer = Computer::with_book();
    let open = &computer.open;
    let reading = Arc::new(AtomicUsize::new(0));
    let prepare = |app: &mut App| {
        let reading = Arc::clone(&reading);
        app.start_reading(Box::new(Slow { reading }), Box::new(|_| {}))
            .unwrap();
    };
    prepare(open.app().as_mut().unwrap());
    while reading.load(Ordering::Relaxed) == 0 {
        thread::yield_now();
    }
    // One is being read. It is waited for, and the other is read in the new place.
    let steps = MoveSteps {
        went: &mut |_, _| {},
        switch: &|_| Ok(()),
        prepare: &prepare,
    };
    let moved = open.move_book(&computer.folder("Grev"), steps).unwrap();
    assert!(moved.is_some());
    let hashes = hashes(&computer.new_place());
    let hashes: Vec<&str> = hashes.iter().map(String::as_str).collect();
    let read = || {
        let cache = Cache::open(&CachePlace::of_book(&computer.new_place())).unwrap();
        let known = cache.known(&hashes).unwrap();
        known
            .values()
            .filter(|known| matches!(known, Known::Read { .. }))
            .count()
    };
    assert!(read() >= 1);
    while read() < 2 {
        thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(reading.load(Ordering::Relaxed), 2, "each was read once");
}

#[test]
fn the_books_opened_last_are_opened_again_by_their_key() {
    let computer = Computer::new();
    let open = &computer.open;
    let parent = computer.folder("Grev");
    for name in ["Household", "Shop"] {
        open.create(&wanted(name), &parent, &|_| {}).unwrap();
    }
    open.close();
    let recent = open.recent();
    let names: Vec<_> = recent.iter().map(|book| book.name.as_str()).collect();
    assert_eq!(names, ["Shop", "Household"]);
    let session = open.open_recent(&recent[1].key, &|_| {}).unwrap();
    assert_eq!(path_of(&session), parent.join("Household"));
    assert_eq!(open.recent()[0].name, "Household");
    open.close();

    // One that has gone is not among them. One that goes afterwards is a book in trouble.
    fs::rename(parent.join("Shop"), parent.join("Away")).unwrap();
    assert_eq!(open.recent().len(), 1);
    let trouble = open.open_recent(&recent[0].key, &|_| {}).unwrap().trouble;
    assert!(trouble.unwrap().gone);
    let error = open.open_recent("nobody's", &|_| {}).unwrap_err();
    assert_eq!(error.code(), "shell.no_book");
}

// ---------------------------------------------------------------------------------------
// Stopped part way
// ---------------------------------------------------------------------------------------

const DIR: &str = "GREV_TEST_DIR";
const STOP: &str = "GREV_TEST_STOP";

/// Another process moves the book, and ends itself at the step that it is told.
#[test]
fn the_part_another_process_plays() {
    let (Some(work), Some(stop)) = (env::var_os(DIR), env::var_os(STOP)) else {
        return;
    };
    let (work, stop) = (PathBuf::from(work), stop.into_string().unwrap());
    let at = |step: &str| {
        if step == stop {
            exit(41);
        }
    };
    let open = OpenBook::new(work.join("settings"), identity());
    open.open(&work.join("Cloud").join("Household"), &|_| {})
        .unwrap();
    let last = work.join("last-book");
    let mut calls = 0;
    let steps = MoveSteps {
        went: &mut |_, _| {
            calls += 1;
            at(if calls == 1 { "begins" } else { "part way" });
        },
        switch: &|dir| {
            at("checked");
            fs::write(&last, dir.to_str().unwrap())?;
            at("noted");
            Ok(())
        },
        prepare: &|_| at("open"),
    };
    open.move_book(&work.join("Grev"), steps).unwrap().unwrap();
    at("done");
    exit(42);
}

#[test]
fn a_move_that_was_stopped_is_finished_or_forgotten_and_the_settings_stay_with_the_book() {
    for stop in ["begins", "part way", "checked", "noted", "open", "done"] {
        let computer = Computer::with_book();
        let open = &computer.open;
        let last = computer.folder("last-book");
        fs::write(&last, computer.old().to_str().unwrap()).unwrap();
        let (key, now) = (open.key().unwrap(), digest(&computer.old()));
        open.close();
        let status = Process::new(env::current_exe().unwrap())
            .args(["--exact", "the_part_another_process_plays"])
            .envs(BTreeMap::from([
                (DIR, computer.work.path().as_os_str()),
                (STOP, stop.as_ref()),
            ]))
            .stdout(Stdio::null())
            .status()
            .unwrap();
        assert_eq!(status.code(), Some(41), "{stop}");

        // What the desktop app does when it is started again.
        let session = open.open_again(&computer.last_book(), &|_| {}).unwrap();
        let moved = ["noted", "open", "done"].contains(&stop);
        let place = if moved {
            computer.new_place()
        } else {
            computer.old()
        };
        assert_eq!(path_of(&session), place, "{stop}");
        assert_eq!(digest(&place), now, "{stop}");
        assert_eq!(open.key().as_ref(), Some(&key), "{stop}");
        assert_eq!(open.recent().len(), 1, "{stop}");
        let backups = open.backups().unwrap();
        backups.tend(&Moment::now());
        let view = backups.view(&Moment::now()).unwrap();
        assert_eq!(view.second_place.unwrap().trouble, None, "{stop}");
        if !moved {
            let moved = computer.move_to(&computer.folder("Grev")).unwrap().unwrap();
            assert_eq!(moved.folder, computer.new_place().display().to_string());
        }
        assert!(!computer.old().exists(), "{stop}");
        let renamed = computer.folder("Cloud").join("Household (moved to Grev)");
        assert_eq!(digest(&renamed), now, "{stop}");
        assert_eq!(open.key().as_ref(), Some(&key), "{stop}");
        let names: Vec<_> = fs::read_dir(computer.new_place())
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        assert!(!names.iter().any(|name| name == "moving.json"), "{stop}");
    }
}

/// As a service that keeps the old folder in the cloud may do with it.
#[cfg(windows)]
#[test]
fn an_old_folder_that_something_holds_gets_its_new_name_later() {
    use std::os::windows::fs::OpenOptionsExt;

    let computer = Computer::with_book();
    let open = &computer.open;
    let key = open.key();
    let held = Mutex::new(None);
    let steps = MoveSteps {
        went: &mut |_, _| {},
        // The book's file in the old folder can be read by others, and not renamed.
        switch: &|_| {
            let file = fs::OpenOptions::new()
                .read(true)
                .share_mode(3)
                .open(computer.old().join("book.db"))?;
            *held.lock().unwrap() = Some(file);
            Ok(())
        },
        prepare: &|_| {},
    };
    let moved = open.move_book(&computer.folder("Grev"), steps).unwrap();
    let old = moved.unwrap().old;
    assert_eq!(old.kind, OldFolderKind::AsItWas);
    assert_eq!(old.path, computer.old().display().to_string());
    // The new one is good all the same, and is known for the book it was.
    shop(open, "12.00");
    assert_eq!(open.key(), key);
    open.close();
    open.open_again(&computer.new_place(), &|_| {}).unwrap();
    assert_eq!(open.key(), key);

    let tend = || open.backups().unwrap().tend(&Moment::now());
    tend();
    assert!(computer.old().exists());
    drop(held);
    tend();
    assert!(!computer.old().exists());
    let renamed = computer.folder("Cloud").join("Household (moved to Grev)");
    assert!(renamed.join("book.db").is_file());
}

#[test]
fn whoever_would_end_the_program_hears_what_goes_on_with_a_book() {
    let computer = Computer::with_book();
    let open = &computer.open;
    let seen = Mutex::new(Vec::new());
    let look = || {
        let with = open.nothing_goes_on().err().map(|error| {
            assert_eq!(error.code(), "update.busy");
            error.report().details["with"].clone()
        });
        seen.lock().unwrap().push(with);
    };
    let seen_now = || {
        look();
        let mut seen = std::mem::take(&mut *seen.lock().unwrap());
        seen.dedup();
        seen
    };
    assert_eq!(seen_now(), [None]);
    let while_it = |what: &str| [Some(what.to_owned()), None];

    open.check(&mut |_, _| look()).unwrap();
    assert_eq!(seen_now(), while_it("checking"));
    let copies = open.backups().unwrap().view(&Moment::now()).unwrap().copies;
    open.go_back(&copies[0].name, &Moment::now(), &|_| look())
        .unwrap();
    assert_eq!(seen_now(), while_it("making"));
    computer
        .move_with(&computer.folder("Grev"), &mut |_, _| look())
        .unwrap();
    assert_eq!(seen_now(), while_it("moving"));
    open.create(&wanted("Shop"), &computer.folder("Grev"), &|_| look())
        .unwrap();
    assert_eq!(seen_now(), while_it("making"));
    // What fails goes on no more either.
    open.create(&wanted(" "), &computer.folder("Grev"), &|_| look())
        .unwrap_err();
    assert_eq!(seen_now(), [None]);
}

#[test]
fn a_book_closed_because_the_program_ends_is_left_with_nothing_half_done() {
    let computer = Computer::with_book();
    let open = &computer.open;
    let backups = open.backups().unwrap();
    let make = || backups.make(CopyReason::Asked, &Moment::now());
    thread::scope(|threads| {
        let making = threads.spawn(make);
        open.close_to_end();
        // The copy was made before the book was closed, or none was begun.
        assert!(open.app().is_none());
        for file in fs::read_dir(computer.old().join("backups")).unwrap() {
            let name = file.unwrap().file_name().into_string().unwrap();
            assert!(!name.ends_with(".partial"), "{name}");
        }
        if let Err(error) = making.join().unwrap() {
            assert_eq!(error.code(), "shell.no_book");
        }
    });
    assert_eq!(make().unwrap_err().code(), "shell.no_book");

    // If the program goes on after all, so does the book.
    open.open_again(&computer.old(), &|_| {}).unwrap();
    shop(open, "12.00");
    let backups = open.backups().unwrap();
    backups.make(CopyReason::Asked, &Moment::now()).unwrap();
    assert!(backups.bring_to_second_place(&Moment::now()).unwrap());
}

#[test]
fn why_a_book_did_not_open_is_known_by_its_code_and_number_alone() {
    let computer = Computer::with_book();
    let open = &computer.open;
    assert_eq!(open.why_not_open(), None);
    open.close();
    fs::write(computer.old().join("book.db"), "a letter to Sam".repeat(80)).unwrap();
    assert!(open.open(&computer.old(), &|_| {}).unwrap().book.is_none());
    let why = open.why_not_open().unwrap();
    let why: Vec<String> = why.iter().map(ToString::to_string).collect();
    // SQLite's number for a file that is no database.
    assert_eq!(why, ["book.damaged", "26"]);
    open.close();
    assert_eq!(open.why_not_open(), None);
}
