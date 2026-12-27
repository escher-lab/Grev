//! Copies of a book, their second place, bringing a book back and checking one, driven the way
//! the desktop shell drives them.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, UNIX_EPOCH};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use grev_app::api::{
    AddDocuments, AddedDocuments, BackupAttentionKind, BackupReason, BookCheckView,
    BringBackRequest, Command, CommandResult, DocumentFile, DocumentIds, DocumentOrigin,
    MissingDocument, NewSplit, PostTransaction, Progress, RemoveOriginals, Session,
};
use grev_app::{
    App, AppError, Backups, BookCheck, Country, Environment, Identity, Moment, NewBook, OpenBook,
    SampleSpec, SpreadSpec, book_key, book_trouble, bring_back, find_backups, has_book_or_copies,
    is_second_place, paced, place_to_bring_back_to,
};
use grev_domain::{Date, ErrorCode};
use grev_store::{Copies, CopyReason, Originals, Store};
use jiff::Timestamp;
use jiff::tz::TimeZone;
use rusqlite::Connection;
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

fn identity(device: &str) -> Identity {
    Identity {
        device_id: device.into(),
        actor: "tester".into(),
    }
}

/// A moment by the clock on the wall, in a time zone where days end five hours after UTC's.
fn moment(text: &str) -> Moment {
    let zone = TimeZone::get("America/Toronto").unwrap();
    let at = text
        .parse::<jiff::civil::DateTime>()
        .unwrap()
        .to_zoned_datetime(zone.clone())
        .unwrap()
        .timestamp();
    Moment { at, zone }
}

/// A household's book in a folder of its own, open, with the settings of a computer beside it.
struct Home {
    work: tempfile::TempDir,
    app: App,
    backups: Backups,
}

impl Home {
    fn new() -> Self {
        let work = tempfile::tempdir().unwrap();
        let dir = work.path().join("Household");
        let app = App::create_with(
            &dir,
            &NewBook {
                name: "Household".into(),
                currency: "USD".into(),
                chart: Some("household".to_owned()),
            },
            identity("device-a"),
            Box::<TestEnvironment>::default(),
        )
        .unwrap();
        let backups = backups_of(&app, &dir, &work.path().join("settings"), "device-a");
        Self { work, app, backups }
    }

    fn dir(&self) -> PathBuf {
        self.work.path().join("Household")
    }

    fn settings(&self) -> PathBuf {
        self.work.path().join("settings")
    }

    /// A new folder beside the book's.
    fn folder(&self, name: &str) -> PathBuf {
        let folder = self.work.path().join(name);
        fs::create_dir_all(&folder).unwrap();
        folder
    }

    fn shop(&mut self, amount: &str) {
        let split = |account: &str, quantity: String| NewSplit {
            id: None,
            account: account.into(),
            quantity,
            value: None,
            memo: None,
            action: None,
        };
        self.app
            .dispatch(Command::PostTransaction(PostTransaction {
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
            }))
            .unwrap();
    }

    fn add(&mut self, name: &str) -> AddedDocuments {
        add(&mut self.app, name)
    }

    fn hash(&self, id: &str) -> String {
        self.app.document_view(id).unwrap().hash
    }

    fn remove_for_good(&mut self, id: &str) {
        let hash = self.hash(id);
        self.app
            .dispatch(Command::DeleteDocuments(DocumentIds {
                ids: vec![id.to_owned()],
            }))
            .unwrap();
        self.app
            .dispatch(Command::RemoveOriginals(RemoveOriginals {
                hashes: vec![hash],
            }))
            .unwrap();
    }
}

fn backups_of(app: &App, dir: &Path, settings: &Path, device: &str) -> Backups {
    let id = app.book_view().unwrap().id;
    let key = book_key(settings, &id, dir);
    Backups::new(dir, settings, &key, &identity(device))
}

fn add(app: &mut App, name: &str) -> AddedDocuments {
    let content = format!("%PDF-1.4\n% A made-up receipt: {name}\n");
    let outcome = app
        .dispatch(Command::AddDocuments(AddDocuments {
            files: vec![DocumentFile {
                file_name: name.into(),
                content: STANDARD.encode(content),
            }],
            origin: DocumentOrigin::Dropped,
            kind: None,
            link: None,
        }))
        .unwrap();
    match outcome.result {
        CommandResult::DocumentsAdded(added) => added,
        other => panic!("expected documents added, got {other:?}"),
    }
}

/// Where a document's file is, or would be, in a folder laid out as a book's is.
fn original_in(folder: &Path, hash: &str) -> PathBuf {
    Originals::in_book(folder)
        .path(hash, "application/pdf")
        .unwrap()
        .unwrap()
}

/// An original is kept read-only. Somebody who is set on it changes that first.
#[allow(clippy::permissions_set_readonly_false)]
fn let_be_written(file: &Path) {
    let mut permissions = fs::metadata(file).unwrap().permissions();
    permissions.set_readonly(false);
    fs::set_permissions(file, permissions).unwrap();
}

fn lose(file: &Path) {
    let_be_written(file);
    fs::remove_file(file).unwrap();
}

fn alter(file: &Path, content: impl AsRef<[u8]>) {
    let_be_written(file);
    fs::write(file, content).unwrap();
}

/// The copies in a folder laid out as a book's is, latest first.
fn names(folder: &Path) -> Vec<String> {
    Copies::of_book(folder)
        .look()
        .unwrap()
        .iter()
        .map(|copy| copy.name.to_string())
        .collect()
}

/// All that a book holds, whatever file it is packed in.
fn digest(dir: &Path) -> String {
    Store::open_to_read(dir).unwrap().content_digest().unwrap()
}

fn hashes(folder: &Path) -> Vec<String> {
    Originals::in_book(folder)
        .list()
        .unwrap()
        .into_iter()
        .map(|file| file.hash)
        .collect()
}

#[test]
fn a_book_is_copied_by_itself_once_a_day_if_it_has_changed() {
    let mut home = Home::new();
    let made = |home: &Home, at: &str| home.backups.make_if_due(&moment(at)).unwrap();
    assert!(made(&home, "2026-12-21T09:00").is_some());
    assert!(made(&home, "2026-12-21T18:00").is_none());
    home.shop("54.20");
    assert!(made(&home, "2026-12-21T23:50").is_none(), "one a day");
    assert!(made(&home, "2026-12-22T00:10").is_some());
    assert!(
        made(&home, "2026-12-23T09:00").is_none(),
        "nothing has changed"
    );

    // One that is asked for is made whatever has changed.
    let asked = home
        .backups
        .make(CopyReason::Asked, &moment("2026-12-23T10:00"))
        .unwrap();
    home.shop("12.00");
    let view = home.backups.view(&moment("2026-12-23T11:00")).unwrap();
    assert_eq!(view.copies.len(), 3);
    assert_eq!(view.copies[0].name, asked.name.to_string());
    assert_eq!(view.copies[0].reason, BackupReason::Asked);
    assert_eq!(view.copies[0].transactions, Some(1));
    assert_eq!(view.copies[2].transactions, Some(0));
    assert!(view.copies.iter().all(|copy| copy.readable && !copy.as_now));
    assert!(view.kilobytes > 0);
    assert_eq!(view.failing, None);
    assert_eq!(view.attention, None);
    assert_eq!(view.second_place, None);

    let last = home
        .backups
        .make(CopyReason::Asked, &moment("2026-12-23T12:00"))
        .unwrap();
    let view = home.backups.view(&moment("2026-12-23T12:00")).unwrap();
    assert_eq!(view.copies[0].name, last.name.to_string());
    assert!(view.copies[0].as_now && !view.copies[1].as_now);
}

#[test]
fn a_folder_that_nothing_can_be_copied_to_is_told_of_after_a_week() {
    let home = Home::new();
    // Something else has the name of the folder that copies go in.
    let folder = home.dir().join("backups");
    fs::write(&folder, "").unwrap();
    let failed = home
        .backups
        .make(CopyReason::Asked, &moment("2026-12-01T09:00"))
        .unwrap_err();
    assert_eq!(failed.code(), "backup.failed");
    fs::remove_file(&folder).unwrap();
    let at = |text: &str| home.backups.view(&moment(text)).unwrap();
    assert!(at("2026-12-01T09:00").failing.is_some());
    assert_eq!(at("2026-12-07T09:00").attention, None);
    let attention = at("2026-12-08T09:00").attention.unwrap();
    assert_eq!(attention.kind, BackupAttentionKind::NotCopied);
    assert_eq!(attention.since, None);

    // Once one is made, all is well again.
    home.backups
        .make(CopyReason::Asked, &moment("2026-12-08T10:00"))
        .unwrap();
    let view = at("2026-12-08T10:00");
    assert_eq!((view.failing, view.attention), (None, None));
}

#[test]
fn a_second_place_gets_the_copies_and_the_documents() {
    let mut home = Home::new();
    let day = moment("2026-12-01T09:00");
    home.add("Receipt.pdf");
    home.backups.make(CopyReason::Daily, &day).unwrap();
    assert!(
        !home.backups.bring_to_second_place(&day).unwrap(),
        "none yet"
    );

    let refused = |folder: &Path| {
        let error = home.backups.choose_second_place(folder, &day).unwrap_err();
        assert_eq!(error.code(), "backup.place");
        error.report().details["reason"].clone()
    };
    assert_eq!(refused(&home.work.path().join("nowhere")), "missing");
    assert_eq!(refused(&home.dir()), "inside");
    assert_eq!(refused(&home.dir().join("documents")), "inside");

    let place = home.folder("other disk");
    home.backups.choose_second_place(&place, &day).unwrap();
    assert!(home.backups.bring_to_second_place(&day).unwrap());
    let there = place.join("Household");
    assert!(is_second_place(&there) && !is_second_place(&home.dir()));
    assert_eq!(names(&there), names(&home.dir()));
    assert_eq!(names(&there).len(), 1);
    assert_eq!(hashes(&there), hashes(&home.dir()));
    assert_eq!(hashes(&there).len(), 1);
    assert!(!there.join("book.db").exists());
    let view = home.backups.view(&day).unwrap().second_place.unwrap();
    assert_eq!(view.reached_at, Some(day.at.to_string()));
    assert_eq!((view.trouble, view.busy), (None, false));

    // It is no book, and says what it is.
    let opened = App::open(&there, identity("device-a")).err().unwrap();
    assert_eq!(opened.code(), "backup.only_copies");

    // The disk is taken away. The folder is not made anew, as another disk may be there now.
    let away = home.work.path().join("in a drawer");
    fs::rename(&place, &away).unwrap();
    home.shop("5.00");
    let later = moment("2026-12-02T09:00");
    assert!(home.backups.tend(&later), "there is a new copy");
    assert!(!place.exists());
    let view = home.backups.view(&moment("2026-12-07T09:00")).unwrap();
    let there_now = view.second_place.unwrap();
    assert_eq!(there_now.trouble.as_deref(), Some("missing"));
    assert_eq!(there_now.reached_at, Some(day.at.to_string()));
    assert_eq!(view.attention, None);
    let view = home.backups.view(&moment("2026-12-08T09:00")).unwrap();
    let attention = view.attention.unwrap();
    assert_eq!(attention.kind, BackupAttentionKind::PlaceNotReached);
    assert_eq!(attention.since, Some(day.at.to_string()));
    assert_eq!(attention.reason, "missing");

    // Back again, it gets what it has missed.
    fs::rename(&away, &place).unwrap();
    // By now the first copy is from more than a week ago. That alone is no reason for it to go.
    let back = moment("2026-12-09T09:00");
    assert!(home.backups.bring_to_second_place(&back).unwrap());
    assert_eq!(names(&there), names(&home.dir()));
    assert_eq!(names(&there).len(), 2);
    let view = home.backups.view(&back).unwrap();
    assert_eq!(view.attention, None);
    assert_eq!(view.second_place.unwrap().trouble, None);

    // Left, it keeps what it has.
    home.backups.leave_second_place().unwrap();
    assert_eq!(home.backups.view(&back).unwrap().second_place, None);
    assert_eq!(names(&there).len(), 2);
}

#[test]
fn a_second_place_that_is_left_gets_nothing_more() {
    let mut home = Home::new();
    let files = (0..400)
        .map(|number| DocumentFile {
            file_name: format!("Receipt {number}.pdf"),
            content: STANDARD.encode(format!("%PDF-1.4\n% A made-up receipt, number {number}\n")),
        })
        .collect();
    home.app
        .dispatch(Command::AddDocuments(AddDocuments {
            files,
            origin: DocumentOrigin::Dropped,
            kind: None,
            link: None,
        }))
        .unwrap();
    let day = moment("2026-12-20T12:00");
    home.backups.make(CopyReason::Asked, &day).unwrap();
    let (first, second) = (home.folder("First"), home.folder("Second"));
    home.backups.choose_second_place(&first, &day).unwrap();

    // Another place is chosen while the documents are on their way to the first.
    let there = first.join("Household");
    let got_to_the_end = thread::scope(|scope| {
        let bringing = scope.spawn(|| home.backups.bring_to_second_place(&day).unwrap());
        while hashes(&there).is_empty() {
            thread::yield_now();
        }
        home.backups.choose_second_place(&second, &day).unwrap();
        bringing.join().unwrap()
    });
    assert!(!got_to_the_end);
    let brought = hashes(&there).len();
    assert!((1..400).contains(&brought), "{brought} of 400");

    assert!(home.backups.bring_to_second_place(&day).unwrap());
    assert_eq!(hashes(&second.join("Household")).len(), 400);
    assert_eq!(hashes(&there).len(), brought, "nothing more goes there");
}

#[test]
fn two_attempts_at_a_second_place_at_once_do_not_get_in_each_other_s_way() {
    let mut home = Home::new();
    for number in 0..60 {
        home.add(&format!("Receipt {number}.pdf"));
    }
    let day = &moment("2026-12-20T12:00");
    for amount in ["5.00", "6.00"] {
        home.shop(amount);
        home.backups.make(CopyReason::Asked, day).unwrap();
    }
    // The book was closed while the first was at it, and is open again.
    let again = &backups_of(&home.app, &home.dir(), &home.settings(), "device-a");
    let ours = Copies::of_book(&home.dir());
    for round in 0..10 {
        let place = home.folder(&format!("Disk {round}"));
        home.backups.choose_second_place(&place, day).unwrap();
        thread::scope(|scope| {
            let attempts = [&home.backups, again]
                .map(|backups| scope.spawn(move || backups.bring_to_second_place(day)));
            for attempt in attempts {
                assert!(attempt.join().unwrap().unwrap(), "both get to the end");
            }
        });
        let there = place.join("Household");
        assert_eq!(names(&there), names(&home.dir()));
        for copy in ours.look().unwrap() {
            let [here, brought] = [&ours, &Copies::of_book(&there)]
                .map(|copies| fs::read(copies.path(copy.name)).unwrap());
            assert!(here == brought, "{} is the same", copy.name);
        }
        let brought = hashes(&there);
        assert_eq!(brought, hashes(&home.dir()));
        for hash in &brought {
            let whole = Originals::in_book(&there).rehash(hash, "application/pdf");
            assert_eq!(whole.unwrap(), Some(true));
        }
        let mut folders = vec![there];
        while let Some(folder) = folders.pop() {
            for entry in fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                assert!(path.extension().is_none_or(|end| end != "partial"));
                if path.is_dir() {
                    folders.push(path);
                }
            }
        }
    }
}

#[test]
fn what_a_stopped_program_left_half_written_goes_from_both_places_after_a_day() {
    let mut home = Home::new();
    home.add("Receipt.pdf");
    let day = moment("2026-12-20T12:00");
    let place = home.folder("other disk");
    let see_to_both = |home: &Home| {
        home.backups.make(CopyReason::Asked, &day).unwrap();
        assert!(home.backups.bring_to_second_place(&day).unwrap());
    };
    home.backups.choose_second_place(&place, &day).unwrap();
    see_to_both(&home);

    let hash = hashes(&home.dir()).remove(0);
    let left = |hours: u64| -> Vec<PathBuf> {
        let written = u64::try_from(day.at.as_second()).unwrap() - hours * 60 * 60;
        let names = [
            "backups/.2026-12-18T08-00-00Z-daily.db".to_owned(),
            "backups/.copies.json".to_owned(),
            format!("documents/{}/.{hash}", &hash[..2]),
        ];
        [home.dir(), place.join("Household")]
            .iter()
            .flat_map(|folder| {
                names.each_ref().map(|name| {
                    let file = folder.join(format!("{name}.4711-{hours}.partial"));
                    fs::write(&file, "half of it").unwrap();
                    let open = File::options().write(true).open(&file).unwrap();
                    let at = UNIX_EPOCH + Duration::from_secs(written);
                    open.set_modified(at).unwrap();
                    file
                })
            })
            .collect()
    };
    let (old, new) = (left(25), left(23));
    see_to_both(&home);
    assert!(old.iter().all(|file| !file.exists()));
    assert!(new.iter().all(|file| file.exists()), "another may be at it");
    assert_eq!(hashes(&place.join("Household")), [hash.as_str()]);
}

#[test]
fn copies_that_are_no_longer_needed_go_from_both_places() {
    let mut home = Home::new();
    let place = home.folder("other disk");
    let day = |day: i64| moment(&format!("2026-12-{day:02}T09:00"));
    home.backups.choose_second_place(&place, &day(1)).unwrap();
    for number in 1..=25 {
        home.shop("5.00");
        assert!(home.backups.make_if_due(&day(number)).unwrap().is_some());
        // The second place is out of reach for a while.
        if !(10..20).contains(&number) {
            assert!(home.backups.bring_to_second_place(&day(number)).unwrap());
        }
    }
    let kept: Vec<String> = names(&home.dir())
        .iter()
        .map(|name| name[..10].to_owned())
        .collect();
    // Seven days and today, and the Sundays of the weeks before.
    let expected = [25, 24, 23, 22, 21, 20, 19, 18, 13, 6].map(|day| format!("2026-12-{day:02}"));
    assert_eq!(kept, expected);
    assert_eq!(names(&place.join("Household")), names(&home.dir()));
}

#[test]
fn a_folder_in_a_second_place_is_one_book_s_on_one_computer() {
    let home = Home::new();
    let day = moment("2026-12-01T09:00");
    let place = home.folder("other disk");
    // Somebody's own folder has the name already.
    let theirs = home.folder("other disk/Household");
    fs::write(theirs.join("Letters.txt"), "mine").unwrap();
    let bring = |backups: &Backups, place: &Path| {
        backups.make(CopyReason::Asked, &day).unwrap();
        backups.choose_second_place(place, &day).unwrap();
        assert!(backups.bring_to_second_place(&day).unwrap());
        let view = backups.view(&day).unwrap().second_place.unwrap();
        assert_eq!(
            PathBuf::from(view.folder),
            home.work.path().join("other disk")
        );
        PathBuf::from(view.book_folder)
    };
    assert_eq!(bring(&home.backups, &place), place.join("Household 2"));
    // The same book on another computer goes its own way, and so does its twin on this one.
    let elsewhere = backups_of(&home.app, &home.dir(), &home.folder("laptop"), "device-b");
    assert_eq!(bring(&elsewhere, &place), place.join("Household 3"));
    let twin = home.folder("Twin");
    home.backups.make(CopyReason::Asked, &day).unwrap();
    let copy = &names(&home.dir())[0];
    bring_back(&home.dir(), copy, &twin, &mut |_, _| {}).unwrap();
    let other = backups_of(&home.app, &twin, &home.settings(), "device-a");
    assert_eq!(bring(&other, &place), place.join("Household 4"));
    // Chosen again, each finds its own, also where the book's own folder there is chosen.
    assert_eq!(bring(&home.backups, &place), place.join("Household 2"));
    assert_eq!(
        bring(&home.backups, &place.join("Household 2")),
        place.join("Household 2")
    );
    assert_eq!(fs::read_dir(&theirs).unwrap().count(), 1);
}

#[test]
fn a_document_goes_from_the_second_place_only_if_it_was_removed_for_good() {
    let mut home = Home::new();
    let day = moment("2026-12-01T09:00");
    let place = home.folder("other disk");
    let (dir, there) = (home.dir(), place.join("Household"));
    let [removed, lost, altered] =
        ["Removed.pdf", "Lost.pdf", "Altered.pdf"].map(|name| home.add(name).added.remove(0));
    let [removed_hash, lost_hash, altered_hash] =
        [&removed, &lost, &altered].map(|id| home.hash(id));
    alter(
        &original_in(&dir, &altered_hash),
        "something else altogether",
    );
    home.backups.make(CopyReason::Daily, &day).unwrap();
    home.backups.choose_second_place(&place, &day).unwrap();
    assert!(home.backups.bring_to_second_place(&day).unwrap());
    let is_there = |hash: &str| original_in(&there, hash).exists();
    assert!(is_there(&removed_hash) && is_there(&lost_hash));
    assert!(!is_there(&altered_hash), "damage does not travel");

    home.remove_for_good(&removed);
    lose(&original_in(&dir, &lost_hash));
    assert!(home.backups.bring_to_second_place(&day).unwrap());
    assert!(!is_there(&removed_hash));
    assert!(is_there(&lost_hash), "it is the only one left");
}

#[test]
fn a_damaged_copy_stays_where_it_is_and_keeps_back_no_other() {
    let mut home = Home::new();
    let place = home.folder("other disk");
    let (dir, there) = (home.dir(), place.join("Household"));
    let mut made = Vec::new();
    for number in 1..=3 {
        home.shop("5.00");
        let day = moment(&format!("2026-12-0{number}T09:00"));
        made.push(home.backups.make_if_due(&day).unwrap().unwrap().name);
    }
    // The middle one goes bad, at the size it had.
    let file = Copies::of_book(&dir).path(made[1]);
    let mut content = fs::read(&file).unwrap();
    let half = content.len() / 2;
    content[half..].fill(0);
    fs::write(&file, content).unwrap();

    let day = moment("2026-12-03T10:00");
    home.backups.choose_second_place(&place, &day).unwrap();
    assert!(home.backups.bring_to_second_place(&day).unwrap());
    let sound = [made[2].to_string(), made[0].to_string()];
    assert_eq!(names(&there), sound);
    assert_eq!(names(&dir).len(), 3);

    // One that went bad there is brought again, and one that is sound there is left alone.
    let (bad, good) = (
        Copies::of_book(&there).path(made[2]),
        Copies::of_book(&there).path(made[0]),
    );
    fs::write(&bad, "no longer a copy").unwrap();
    fs::write(Copies::of_book(&dir).path(made[0]), "no longer a copy").unwrap();
    let before = fs::read(&good).unwrap();
    assert!(home.backups.bring_to_second_place(&day).unwrap());
    assert_eq!(
        fs::read(&bad).unwrap(),
        fs::read(Copies::of_book(&dir).path(made[2])).unwrap()
    );
    assert_eq!(fs::read(&good).unwrap(), before);
}

#[test]
fn a_book_is_brought_back_from_its_second_place_alone() {
    let mut home = Home::new();
    let place = home.folder("other disk/Copies of books");
    home.add("Receipt.pdf");
    let letter = home.add("Letter.pdf").added.remove(0);
    let letter = home.hash(&letter);
    home.shop("54.20");
    let day = moment("2026-12-01T09:00");
    home.backups.make(CopyReason::Daily, &day).unwrap();
    let then = digest(&home.dir());
    home.backups.choose_second_place(&place, &day).unwrap();
    assert!(home.backups.bring_to_second_place(&day).unwrap());
    let there = place.join("Household");

    // The computer is gone, and with it the book and its settings.
    let Home { work, app, .. } = home;
    drop(app);
    for name in ["Household", "settings"] {
        let gone = work.path().join(name);
        for hash in hashes(&gone) {
            lose(&original_in(&gone, &hash));
        }
        fs::remove_dir_all(gone).unwrap();
    }

    // The person may choose the disk, the place on it, the book's folder there, or the copies'.
    let mut seen = Vec::new();
    for folder in [
        &work.path().join("other disk"),
        &place,
        &there,
        &there.join("backups"),
    ] {
        let found = find_backups(folder).unwrap();
        assert_eq!(found.books.len(), 1, "{}", folder.display());
        let book = found.books[0].clone();
        assert_eq!((book.name.as_str(), book.documents), ("Household", 2));
        assert_eq!(book.copies.len(), 1);
        assert_eq!(book.copies[0].transactions, Some(1));
        seen.push(book);
    }
    let folder = PathBuf::from(&seen[0].folder);
    let copy = &seen[0].copies[0].name;
    let new_home = work.path().join("new computer");
    fs::create_dir_all(&new_home).unwrap();
    let dir = place_to_bring_back_to(&folder, copy, &new_home).unwrap();
    assert_eq!(dir, new_home.join("Household"));
    let mut heard = Vec::new();
    let brought = bring_back(&folder, copy, &dir, &mut |done, all| {
        heard.push((done, all));
    })
    .unwrap();
    assert_eq!((brought.documents, brought.missing.len()), (2, 0));
    assert_eq!(heard, [(0, 2), (1, 2), (2, 2)]);
    assert_eq!(digest(&dir), then);
    let app = App::open(&dir, identity("device-b")).unwrap();
    assert!(app.verify_view().unwrap().healthy);
    assert!(app.verify_originals_view().unwrap().healthy);
    drop(app);

    // Once more, with a document's file gone there too. It goes beside the first.
    lose(&original_in(&there, &letter));
    let copies = there.join("backups");
    let dir = place_to_bring_back_to(&copies, copy, &new_home).unwrap();
    assert_eq!(dir, new_home.join("Household 2"));
    let brought = bring_back(&copies, copy, &dir, &mut |_, _| {}).unwrap();
    assert_eq!(brought.documents, 1);
    assert_eq!(
        brought.missing,
        [MissingDocument {
            title: String::new(),
            file_name: "Letter.pdf".into(),
        }]
    );
    assert_eq!(digest(&dir), then);
    // There is a book there now, and nothing is written over it.
    let again = bring_back(&copies, copy, &dir, &mut |_, _| {}).unwrap_err();
    assert_eq!(again.code(), "store.already_exists");

    // A copy lying loose somewhere is a book too, without its documents.
    let loose = work.path().join("loose");
    fs::create_dir_all(&loose).unwrap();
    let file = format!("{copy}.db");
    fs::copy(copies.join(&file), loose.join(&file)).unwrap();
    let found = find_backups(&loose).unwrap();
    assert_eq!(found.books.len(), 1);
    assert_eq!(found.books[0].documents, 0);
    // A folder with nothing of the kind in it has no books, and one that is not there says so.
    let nothing = find_backups(&new_home.join("Household/documents")).unwrap();
    assert_eq!(nothing.books, []);
    let nowhere = find_backups(&work.path().join("nowhere")).unwrap_err();
    assert_eq!(nowhere.code(), "store.io");
    let unknown = place_to_bring_back_to(&there, "yesterday's", &new_home).unwrap_err();
    assert_eq!(unknown.code(), "backup.not_found");
}

#[test]
fn a_book_is_taken_back_to_a_copy_and_forward_again() {
    let mut home = Home::new();
    home.add("Before.pdf");
    let gone = home.add("Gone.pdf").added.remove(0);
    home.shop("54.20");
    let first = home
        .backups
        .make(CopyReason::Daily, &moment("2026-12-01T09:00"))
        .unwrap();
    // Since then one document was removed for good, and one was added.
    home.remove_for_good(&gone);
    home.add("After.pdf");
    home.shop("12.00");
    let Home { work, app, backups } = home;
    let dir = work.path().join("Household");

    let unknown = backups.go_back("yesterday's", identity("device-a"), &Moment::now(), || {
        panic!("the book stays open")
    });
    assert_eq!(unknown.err().unwrap().code(), "backup.not_found");

    let mut open = Some(app);
    let back = backups
        .go_back(
            &first.name.to_string(),
            identity("device-a"),
            &moment("2026-12-03T09:00"),
            || drop(open.take()),
        )
        .unwrap();
    assert_eq!(
        back.missing,
        [MissingDocument {
            title: String::new(),
            file_name: "Gone.pdf".into(),
        }]
    );
    assert_eq!((back.loose, back.aside.clone()), (1, None));
    let kept = back.kept.clone().unwrap();
    assert_eq!(kept.reason, BackupReason::GoingBack);
    assert_eq!(kept.transactions, Some(2));
    let (view, app) = back.into_view().unwrap();
    assert_eq!(view.session.book.unwrap().transaction_count, 1);
    assert_eq!(view.loose, 1);
    // Nothing has changed since the copy, so none is due.
    let next = backups.make_if_due(&moment("2026-12-04T09:00")).unwrap();
    assert!(next.is_none());

    // And forward again, to the book as it was.
    let mut open = Some(app);
    let forward = backups
        .go_back(
            &kept.name,
            identity("device-a"),
            &moment("2026-12-05T09:00"),
            || drop(open.take()),
        )
        .unwrap();
    assert_eq!((forward.loose, forward.missing.len()), (0, 0));
    assert!(forward.app.verify_originals_view().unwrap().healthy);
    assert_eq!(forward.app.book_view().unwrap().transaction_count, 2);
    assert_eq!(names(&dir).len(), 3);
}

#[test]
fn a_book_that_is_open_elsewhere_is_not_taken_back() {
    let mut home = Home::new();
    let day = moment("2026-12-01T09:00");
    let copy = home.backups.make(CopyReason::Daily, &day).unwrap();
    home.shop("54.20");
    let Home { work, app, backups } = home;
    let dir = work.path().join("Household");
    // Another program has it, and is not asked to let go.
    let other = App::open(&dir, identity("device-a")).unwrap();
    let refused = backups
        .go_back(&copy.name.to_string(), identity("device-a"), &day, || {
            drop(app);
        })
        .err()
        .unwrap();
    assert_eq!(refused.code(), "book.in_use");
    assert_eq!(other.book_view().unwrap().transaction_count, 1);
    let again = App::open(&dir, identity("device-a")).unwrap();
    assert!(again.verify_view().unwrap().healthy);
    assert_eq!(again.book_view().unwrap().transaction_count, 1);
}

#[test]
fn a_book_that_does_not_open_says_which_it_is_and_offers_its_copies() {
    let mut home = Home::new();
    let place = home.folder("other disk");
    home.shop("54.20");
    let day = moment("2026-12-01T09:00");
    let copy = home.backups.make(CopyReason::Daily, &day).unwrap();
    home.backups.choose_second_place(&place, &day).unwrap();
    home.backups.bring_to_second_place(&day).unwrap();
    let settings = home.settings();
    let Home { work, app, backups } = home;
    drop(app);
    let dir = work.path().join("Household");
    assert!(has_book_or_copies(&dir));

    fs::write(dir.join("book.db"), vec![7; 100_000]).unwrap();
    let error = App::open(&dir, identity("device-a")).err().unwrap();
    assert_eq!(error.code(), "book.damaged");
    let trouble = book_trouble(&dir, &settings, &error);
    assert_eq!((trouble.name.as_str(), trouble.gone), ("Household", false));
    assert_eq!(trouble.error.code, "book.damaged");
    assert_eq!(trouble.copies.len(), 1);
    let there = place.join("Household").display().to_string();
    assert_eq!(trouble.second_place, Some(there));

    let back = backups
        .go_back(&copy.name.to_string(), identity("device-a"), &day, || ())
        .unwrap();
    assert_eq!(back.app.book_view().unwrap().transaction_count, 1);
    let aside = back.aside.unwrap();
    assert_eq!(fs::read(aside.join("book.db")).unwrap(), vec![7; 100_000]);
    drop(back.app);

    // One that is not there at all, as when its disk is not.
    let away = work.path().join("Elsewhere");
    fs::rename(&dir, &away).unwrap();
    let error = App::open(&dir, identity("device-a")).err().unwrap();
    let trouble = book_trouble(&dir, &settings, &error);
    assert!(trouble.gone && trouble.copies.is_empty());
    assert_eq!(trouble.name, "Household");
    assert!(trouble.second_place.is_some());
    assert!(!has_book_or_copies(&dir));
}

// ---------------------------------------------------------------------------------------
// The book a program has open
// ---------------------------------------------------------------------------------------

fn transactions(session: &Session) -> u32 {
    session.book.as_ref().expect("a book").transaction_count
}

#[test]
fn nobody_finds_the_book_gone_while_it_is_taken_back() {
    let mut home = Home::new();
    let first = home
        .backups
        .make(CopyReason::Daily, &moment("2026-12-01T09:00"))
        .unwrap();
    home.shop("54.20");
    let settings = home.settings();
    let Home { work, app, .. } = home;
    drop(app);
    let dir = work.path().join("Household");

    let open = OpenBook::new(settings, identity("device-a"));
    assert_eq!(open.session().unwrap(), Session::with(None));
    let prepared = AtomicUsize::new(0);
    let prepare = |_: &mut App| {
        prepared.fetch_add(1, Ordering::Relaxed);
    };
    let refused = open.go_back(&first.name.to_string(), &Moment::now(), &prepare);
    assert_eq!(refused.unwrap_err().code(), "shell.no_book");
    assert_eq!(transactions(&open.open(&dir, &prepare).unwrap()), 1);

    let (done, asked) = (AtomicBool::new(false), AtomicUsize::new(0));
    thread::scope(|scope| {
        for _ in 0..3 {
            scope.spawn(|| {
                while !done.load(Ordering::Relaxed) {
                    let app = open.app();
                    let book = app.as_ref().expect("a book is open").book_view().unwrap();
                    assert!(book.transaction_count <= 1);
                    drop(app);
                    asked.fetch_add(1, Ordering::Relaxed);
                    thread::yield_now();
                }
            });
        }
        let mut name = first.name.to_string();
        for day in 2..8 {
            let now = moment(&format!("2026-12-0{day}T09:00"));
            let back = open.go_back(&name, &now, &prepare).unwrap();
            assert_eq!(transactions(&back.session), day % 2);
            name = back.kept.unwrap().name;
        }
        done.store(true, Ordering::Relaxed);
    });
    assert!(asked.load(Ordering::Relaxed) > 0);
    assert_eq!(prepared.load(Ordering::Relaxed), 1 + 6);
    assert_eq!(transactions(&open.session().unwrap()), 1);
    let view = open.backups().unwrap().view(&Moment::now()).unwrap();
    assert_eq!(view.copies.len(), 1 + 6);
}

#[test]
fn a_book_that_cannot_be_taken_back_is_open_as_it_was() {
    let mut home = Home::new();
    let day = moment("2026-12-01T09:00");
    let copy = home.backups.make(CopyReason::Daily, &day).unwrap();
    let name = copy.name.to_string();
    home.shop("54.20");
    let settings = home.settings();
    let Home { work, app, .. } = home;
    drop(app);
    let dir = work.path().join("Household");
    let open = OpenBook::new(settings, identity("device-a"));
    open.open(&dir, &|_| {}).unwrap();

    let failed = |name: &str, code: &str| {
        let error = open.go_back(name, &day, &|_| {}).unwrap_err();
        assert_eq!(error.code(), code);
        assert_eq!(transactions(&open.session().unwrap()), 1);
        let app = open.app();
        assert!(app.as_ref().unwrap().verify_view().unwrap().healthy);
    };
    failed("yesterday's", "backup.not_found");
    // Another program has it open.
    let other = App::open(&dir, identity("device-a")).unwrap();
    failed(&name, "book.in_use");
    drop(other);
    // The copy has gone bad.
    let file = Copies::of_book(&dir).path(copy.name);
    fs::write(&file, vec![7; 100_000]).unwrap();
    failed(&name, "backup.unreadable");
}

#[test]
fn a_book_that_did_not_open_is_tried_again_or_taken_back() {
    let mut home = Home::new();
    home.shop("54.20");
    let day = moment("2026-12-01T09:00");
    let copy = home.backups.make(CopyReason::Daily, &day).unwrap();
    let settings = home.settings();
    let Home { work, app, .. } = home;
    drop(app);
    let dir = work.path().join("Household");
    let file = dir.join("book.db");
    let then = digest(&dir);
    let open = OpenBook::new(settings, identity("device-a"));

    // A folder that somebody chose, and that is no book, is no book in trouble.
    let error = open.open(work.path(), &|_| {}).unwrap_err();
    assert_eq!(error.code(), "store.not_a_book");
    assert_eq!(open.session().unwrap(), Session::with(None));

    // The disk was not there.
    let away = work.path().join("in a drawer");
    fs::rename(&dir, &away).unwrap();
    let session = open.open_again(&dir, &|_| {}).unwrap();
    let trouble = session.trouble.unwrap();
    assert!(session.book.is_none() && trouble.gone);
    assert_eq!(trouble.error.code, "store.not_a_book");
    assert!(open.retry(&|_| {}).unwrap().trouble.is_some());
    fs::rename(&away, &dir).unwrap();
    let session = open.retry(&|_| {}).unwrap();
    assert_eq!((transactions(&session), session.trouble), (1, None));

    // One that is damaged, chosen while another is open, leaves that one open.
    let twin = work.path().join("Twin");
    bring_back(&dir, &copy.name.to_string(), &twin, &mut |_, _| {}).unwrap();
    open.open(&twin, &|_| {}).unwrap();
    assert_ne!(open.key().unwrap(), key_in(&work, &dir));
    fs::write(&file, vec![7; 100_000]).unwrap();
    let error = open.open(&dir, &|_| {}).unwrap_err();
    assert_eq!(error.code(), "book.damaged");
    assert_eq!(transactions(&open.session().unwrap()), 1);

    // With none open, it says what it is, and goes back.
    open.close();
    assert_eq!(open.session().unwrap(), Session::with(None));
    let trouble = open.open(&dir, &|_| {}).unwrap().trouble.unwrap();
    assert_eq!(trouble.error.code, "book.damaged");
    let back = open
        .go_back(&trouble.copies[0].name, &day, &|_| {})
        .unwrap();
    assert_eq!(transactions(&back.session), 1);
    assert!(back.aside.is_some() && back.kept.is_none());
    assert_eq!(open.session().unwrap().trouble, None);
    assert_eq!(open.key().unwrap(), key_in(&work, &dir));
    assert_eq!(digest(&dir), then);

    // What is said of one can be put away.
    open.close();
    fs::write(&file, vec![7; 100_000]).unwrap();
    assert!(open.open(&dir, &|_| {}).unwrap().trouble.is_some());
    open.close();
    assert_eq!(open.session().unwrap(), Session::with(None));
}

/// What the settings of the book in `dir` are kept under.
fn key_in(work: &tempfile::TempDir, dir: &Path) -> String {
    let settings = work.path().join("settings");
    grev_app::key_of_place(&settings, dir).unwrap()
}

#[test]
fn a_book_brought_back_is_open_and_has_settings_of_its_own() {
    let mut home = Home::new();
    home.add("Receipt.pdf");
    home.shop("54.20");
    let day = moment("2026-12-01T09:00");
    let place = home.folder("other disk");
    home.backups.make(CopyReason::Daily, &day).unwrap();
    home.backups.choose_second_place(&place, &day).unwrap();
    home.backups.bring_to_second_place(&day).unwrap();
    let settings = home.settings();

    let open = OpenBook::new(settings, identity("device-a"));
    let found = find_backups(&place).unwrap().books.remove(0);
    let wanted = BringBackRequest {
        folder: found.folder.clone(),
        name: found.copies[0].name.clone(),
    };
    let mut went = Vec::new();
    let mut paced = paced(|progress| went.push(progress));
    let brought = open
        .bring_back(&wanted, home.work.path(), &mut paced, &|_| {})
        .unwrap();
    drop(paced);
    let beside = home.work.path().join("Household 2");
    assert_eq!(brought.folder, Some(beside.display().to_string()));
    assert_eq!((brought.documents, brought.missing.len()), (1, 0));
    assert_eq!(transactions(&brought.session), 1);
    assert_eq!(went.last(), Some(&Progress { done: 1, all: 1 }));
    // It has the id of the first, whose second place stays its own.
    assert_ne!(open.key().unwrap(), key_in(&home.work, &home.dir()));
    let view = open.backups().unwrap().view(&day).unwrap();
    assert_eq!((view.second_place, view.copies.len()), (None, 0));
    assert!(home.backups.view(&day).unwrap().second_place.is_some());

    // The folder in the second place holds copies, and is not opened as a book.
    let error = open.open(Path::new(&found.folder), &|_| {}).unwrap_err();
    assert_eq!(error.code(), "backup.only_copies");
}

#[test]
fn closing_a_book_ends_its_check() {
    let mut home = Home::new();
    home.add("One.pdf");
    home.add("Two.pdf");
    let (settings, dir) = (home.settings(), home.dir());
    let open = OpenBook::new(settings, identity("device-a"));
    assert_eq!(
        open.check(&mut |_, _| {}).unwrap_err().code(),
        "shell.no_book"
    );
    open.open(&dir, &|_| {}).unwrap();
    assert!(open.check(&mut |_, _| {}).unwrap().healthy);

    // It is closed as the check comes to the first of the documents, by another thread.
    let (reached, waits) = std::sync::mpsc::channel();
    thread::scope(|scope| {
        let check = scope.spawn(|| {
            open.check(&mut |done, _| {
                if done == 0 {
                    reached.send(()).unwrap();
                    thread::sleep(Duration::from_millis(100));
                }
            })
        });
        waits.recv().unwrap();
        open.close();
        let stopped = check.join().unwrap().unwrap_err();
        assert_eq!(stopped.code(), "check.stopped");
    });
    assert_eq!(open.session().unwrap(), Session::with(None));
}

#[test]
fn adding_a_file_again_puts_back_a_document_s_missing_one() {
    let mut home = Home::new();
    let id = home.add("Receipt.pdf").added.remove(0);
    let again = home.add("Receipt.pdf");
    assert_eq!((again.added.len(), again.duplicates.len()), (0, 1));
    assert!(!again.duplicates[0].put_back);

    let file = original_in(&home.dir(), &home.hash(&id));
    lose(&file);
    assert!(!home.app.verify_view().unwrap().healthy);
    let again = home.add("Receipt.pdf");
    assert_eq!(again.duplicates[0].id, id);
    assert!(again.duplicates[0].put_back);
    assert!(home.app.verify_originals_view().unwrap().healthy);

    alter(&file, "something else");
    assert!(home.add("Receipt.pdf").duplicates[0].put_back);
    assert!(home.app.verify_originals_view().unwrap().healthy);
}

// ---------------------------------------------------------------------------------------
// Checking a book
// ---------------------------------------------------------------------------------------

fn check(dir: &Path) -> BookCheckView {
    BookCheck::default()
        .run(dir, &identity("device-a"), &mut |_, _| {})
        .unwrap()
}

#[test]
fn a_sound_book_is_checked_while_the_app_goes_on_with_it() {
    let mut home = Home::new();
    home.add("One.pdf");
    home.add("Two.pdf");
    home.shop("54.20");
    let dir = home.dir();
    let mut heard = Vec::new();
    let view = BookCheck::default()
        .run(&dir, &identity("device-a"), &mut |done, all| {
            heard.push((done, all));
            home.shop("1.00");
        })
        .unwrap();
    assert!(view.healthy, "{view:?}");
    assert_eq!((view.transactions, view.documents), (1, 2));
    assert_eq!(heard, [(0, 2), (1, 2), (2, 2)]);
    assert_eq!(home.app.book_view().unwrap().transaction_count, 4);
}

#[test]
fn a_check_is_stopped_wherever_it_is() {
    let mut home = Home::new();
    home.add("One.pdf");
    home.add("Two.pdf");
    let dir = home.dir();
    let stopped = |check: &BookCheck, went: &mut dyn FnMut(u32, u32)| {
        let error = check.run(&dir, &identity("device-a"), went).unwrap_err();
        assert_eq!(error.code(), "check.stopped");
        assert!(matches!(error, AppError::Stopped));
    };
    // Before it began.
    let first = BookCheck::default();
    first.stop();
    stopped(&first, &mut |_, _| panic!("there is nothing to hear"));
    // While files are read.
    let second = Arc::new(BookCheck::default());
    let stop = Arc::clone(&second);
    stopped(&second, &mut |_, _| stop.stop());

    // In the middle of a statement, on a book that takes a good while.
    let work = tempfile::tempdir().unwrap();
    let large = work.path().join("large");
    let spec = SampleSpec {
        transactions: 4_000,
        seed: 1,
        until: Date::constant(2026, 11, 17),
    };
    App::create_sample_with(
        &large,
        &spec,
        identity("device-a"),
        Box::<TestEnvironment>::default(),
    )
    .unwrap();
    let third = BookCheck::default();
    thread::scope(|scope| {
        scope.spawn(|| {
            thread::sleep(Duration::from_millis(15));
            third.stop_and_wait();
        });
        let error = third
            .run(&large, &identity("device-a"), &mut |_, _| {})
            .unwrap_err();
        assert_eq!(error.code(), "check.stopped");
    });
}

/// Every kind of problem there is, but the lots': they are worked out from a sound book only.
/// With each, what the interface needs to know to say what it is about.
const KINDS: &[(&str, &[&str])] = &[
    ("verify.damaged", &["detail"]),
    ("verify.broken_reference", &["table", "refers_to"]),
    (
        "verify.unbalanced",
        &["date", "description", "imbalance", "code"],
    ),
    ("verify.no_splits", &["date", "description"]),
    ("verify.history_altered", &["seq", "at", "command"]),
    ("verify.history_unlinked", &["seq", "at", "command"]),
    ("verify.history_unsealed", &["seq", "at", "command"]),
    ("verify.open_change_set", &[]),
    (
        "verify.balance_out_of_step",
        &["account", "kept", "actual", "code"],
    ),
    (
        "verify.month_out_of_step",
        &["account", "month", "kept", "actual", "code"],
    ),
    (
        "verify.open_item_out_of_step",
        &["date", "description", "account"],
    ),
    (
        "verify.reconciled_split_astray",
        &["date", "description", "account"],
    ),
    ("verify.original_missing", &["file_name", "at"]),
    ("verify.original_wrong_size", &["file_name", "at"]),
    ("verify.original_altered", &["file_name", "at"]),
    ("verify.document_astray", &["table", "account", "date"]),
    ("verify.price_not_reduced", &["of", "date", "currency"]),
    (
        "verify.price_source_unknown",
        &["of", "date", "currency", "source"],
    ),
    ("verify.price_not_in_currency", &["of", "date", "currency"]),
    ("verify.rate_not_reduced", &["table", "name"]),
    ("verify.document_figures", &["number"]),
    ("verify.number_missing", &["number", "series"]),
    ("verify.allocation_mismatch", &["name", "date"]),
    (
        "verify.allocation_exceeds",
        &["date", "description", "account"],
    ),
];

#[test]
fn every_kind_of_problem_is_found_with_what_it_is_about() {
    let work = tempfile::tempdir().unwrap();
    let dir = work.path().join("book");
    let mut app = App::create_business_sample_with(
        &dir,
        &SpreadSpec {
            transactions: 900,
            years: 1,
            seed: 7,
            until: Date::constant(2026, 11, 20),
            securities: 4,
        },
        Country::Us,
        identity("device-a"),
        Box::<TestEnvironment>::default(),
    )
    .unwrap();
    let kept = ["Missing.pdf", "Longer.pdf", "Altered.pdf"].map(|name| {
        let id = add(&mut app, name).added.remove(0);
        original_in(&dir, &app.document_view(&id).unwrap().hash)
    });
    drop(app);
    let sound = check(&dir);
    assert!(sound.healthy, "{:?}", sound.problems);

    // Everything is broken that can be, behind the book's back.
    lose(&kept[0]);
    alter(
        &kept[1],
        "longer than it was, and of no sense at all; much longer than any receipt",
    );
    let mut content = fs::read(&kept[2]).unwrap();
    content[12] ^= 1;
    alter(&kept[2], content);

    let outsider = Connection::open(dir.join(Store::DATABASE_FILE)).unwrap();
    outsider
        .execute_batch("PRAGMA foreign_keys = OFF; PRAGMA ignore_check_constraints = ON;")
        .unwrap();
    let triggers: Vec<String> = outsider
        .prepare("SELECT name FROM sqlite_schema WHERE type = 'trigger'")
        .unwrap()
        .query_map([], |row| row.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    for trigger in triggers {
        outsider
            .execute(&format!("DROP TRIGGER \"{trigger}\""), [])
            .unwrap();
    }
    for broken in [
        "INSERT INTO txn_document (id, txn_id, document_id)
         SELECT 'astray', 'nowhere', id FROM document LIMIT 1",
        "UPDATE split SET value = value + 100
          WHERE id = (SELECT id FROM split ORDER BY id LIMIT 1)",
        "INSERT INTO txn (id, post_date, currency_id, description, entered_at)
         SELECT 'empty', '2026-05-05', currency_id, 'Nothing in it', entered_at FROM txn LIMIT 1",
        "UPDATE change_set SET detail = 'something else' WHERE seq = 3",
        "UPDATE change_set SET prev_hash = hash WHERE seq = 5",
        "UPDATE change_set SET hash = NULL WHERE seq = (SELECT MAX(seq) FROM change_set)",
        "UPDATE change_context SET change_set_seq = 1",
        "UPDATE account_balance SET quantity = quantity + 1
          WHERE account_id = (SELECT account_id FROM split LIMIT 1)",
        "UPDATE account_month SET quantity = quantity + 1
          WHERE account_id = (SELECT account_id FROM split LIMIT 1)",
        "UPDATE open_item SET quantity = quantity + 1
          WHERE txn_id = (SELECT txn_id FROM open_item LIMIT 1)",
        "UPDATE split SET reconcile = 'n'
          WHERE id = (SELECT id FROM reconciled_split LIMIT 1)",
        "UPDATE statement SET document_id = 'nowhere'",
        "UPDATE price SET num = num * 2, den = den * 2
          WHERE id = (SELECT MIN(id) FROM price)",
        "UPDATE price SET source = 'oracle' WHERE id = (SELECT MAX(id) FROM price)",
        "INSERT INTO price (id, commodity_id, currency_id, date, num, den, source)
         SELECT 'odd', currency_id, commodity_id, '1999-05-05', 1, 187, 'typed' FROM price
          WHERE commodity_id IN (SELECT id FROM commodity WHERE kind = 'security') LIMIT 1",
        "UPDATE tax_rate_value SET num = num * 2, den = den * 2",
        "UPDATE invoice SET total = total + 1
          WHERE id = (SELECT id FROM invoice
                       WHERE state <> 'draft' AND kind = 'invoice' LIMIT 1)",
        "UPDATE invoice SET seq = seq + 2
          WHERE id = (SELECT id FROM invoice WHERE seq IS NOT NULL AND kind = 'invoice'
                       ORDER BY year DESC, seq DESC LIMIT 1)",
        "UPDATE allocation SET date = '1999-05-05' WHERE id = (SELECT MIN(id) FROM allocation)",
        "UPDATE allocation SET amount = amount * 1000
          WHERE id = (SELECT MAX(id) FROM allocation)",
        // The file itself, last: an index that no longer holds what it should.
        "PRAGMA writable_schema = ON;
         UPDATE sqlite_schema SET sql = 'CREATE INDEX ' || name || ' ON document(title)'
          WHERE type = 'index' AND tbl_name = 'document' AND sql IS NOT NULL
            AND name = (SELECT MIN(name) FROM sqlite_schema
                         WHERE type = 'index' AND tbl_name = 'document' AND sql IS NOT NULL);
         PRAGMA writable_schema = OFF",
    ] {
        outsider
            .execute_batch(&format!("{broken};"))
            .unwrap_or_else(|error| panic!("{broken}: {error}"));
    }
    drop(outsider);

    let view = check(&dir);
    assert!(!view.healthy);
    let found: BTreeMap<&str, _> = view
        .problems
        .iter()
        .map(|group| (group.code.as_str(), group))
        .collect();
    assert_eq!(found.len(), view.problems.len(), "each kind once");
    let expected: BTreeSet<&str> = KINDS.iter().map(|(code, _)| *code).collect();
    assert_eq!(
        found.keys().copied().collect::<BTreeSet<_>>(),
        expected,
        "{:#?}",
        view.problems
    );
    for (code, needed) in KINDS {
        let group = found[code];
        assert!(group.count as usize >= group.examples.len() && !group.examples.is_empty());
        assert!(group.examples.len() <= 20);
        assert!(
            group.examples.iter().any(|example| needed
                .iter()
                .all(|name| example.details.contains_key(*name))),
            "{code} needs {needed:?}: {:?}",
            group.examples
        );
    }
}
