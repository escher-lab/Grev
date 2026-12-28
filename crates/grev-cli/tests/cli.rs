//! The `grev` command, run as a person or a script would run it.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use jiff::Timestamp;
use jiff::tz::TimeZone;

/// A throwaway folder for one test: a place for a book, and a place for the settings the
/// command would otherwise keep in the real user's profile.
struct Sandbox {
    dir: tempfile::TempDir,
    /// The time zone its commands are run in, where that is not this computer's.
    zone: Option<&'static str>,
    /// A folder that a service says it keeps in the cloud.
    cloud: Option<String>,
}

impl Sandbox {
    fn new() -> Self {
        Self {
            dir: tempfile::tempdir().unwrap(),
            zone: None,
            cloud: None,
        }
    }

    fn book(&self) -> String {
        self.path("book")
    }

    fn path(&self, name: &str) -> String {
        let path: PathBuf = self.dir.path().join(name);
        path.to_str().unwrap().to_owned()
    }

    fn run(&self, arguments: &[&str]) -> Output {
        let mut command = Command::new(env!("CARGO_BIN_EXE_grev"));
        command
            .args(arguments)
            .env("GREV_CONFIG_DIR", self.dir.path().join("settings"));
        if let Some(zone) = self.zone {
            command.env("TZ", zone);
        }
        if let Some(cloud) = &self.cloud {
            command.env("OneDrive", cloud);
        }
        command.output().unwrap()
    }

    /// Runs a command that is expected to succeed and returns what it printed.
    fn ok(&self, arguments: &[&str]) -> String {
        let output = self.run(arguments);
        assert!(
            output.status.success(),
            "`grev {}` failed:\n{}",
            arguments.join(" "),
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout).unwrap()
    }

    /// A new book with one payment and one purchase in it.
    fn with_two_transactions() -> Self {
        let sandbox = Self::new();
        let book = sandbox.book();
        sandbox.ok(&["new", &book, "--name", "Household"]);
        sandbox.ok(&[
            "post",
            &book,
            "--date",
            "2026-11-01",
            "-d",
            "November pay",
            "-s",
            "Checking=2500.00",
            "-s",
            "Salary=-2500.00",
        ]);
        sandbox.ok(&[
            "post",
            &book,
            "--date",
            "2026-11-14",
            "-d",
            "Weekly shop",
            "-s",
            "Groceries=54.20",
            "-s",
            "Checking=-54.20",
        ]);
        sandbox
    }
}

fn line_for<'a>(text: &'a str, label: &str) -> &'a str {
    text.lines()
        .find(|line| line.trim_start().starts_with(label))
        .unwrap_or_else(|| panic!("no line for `{label}` in:\n{text}"))
}

#[test]
fn a_book_can_be_created_posted_to_and_read_back() {
    let sandbox = Sandbox::new();
    let book = sandbox.book();

    let created = sandbox.ok(&["new", &book, "--name", "Household", "--currency", "EUR"]);
    assert!(
        created.contains("Created the book `Household`") && created.contains("EUR, 21 accounts"),
        "{created}"
    );

    let posted = sandbox.ok(&[
        "post",
        &book,
        "--date",
        "2026-11-01",
        "-d",
        "November pay",
        "-s",
        "Checking=2500.00",
        "-s",
        "Salary=-2500.00",
    ]);
    assert_eq!(posted, "Posted `November pay`.\n");

    let accounts = sandbox.ok(&["accounts", &book]);
    assert!(
        line_for(&accounts, "Checking").ends_with("2500.00 EUR"),
        "{accounts}"
    );
    assert!(
        line_for(&accounts, "Salary").ends_with("2500.00 EUR"),
        "{accounts}"
    );
    assert!(
        line_for(&accounts, "Net worth").ends_with("2500.00 EUR"),
        "{accounts}"
    );

    let info = sandbox.ok(&["info", &book]);
    assert!(line_for(&info, "Transactions").ends_with('1'), "{info}");
}

#[test]
fn accounts_are_added_changed_moved_closed_and_deleted() {
    let sandbox = Sandbox::with_two_transactions();
    let book = sandbox.book();

    let added = sandbox.ok(&[
        "add-account",
        &book,
        "Emergency fund",
        "--parent",
        "Assets",
        "--description",
        "For the roof",
        "--place",
        "1",
        "--opening",
        "1200.50",
        "--opening-date",
        "2026-10-31",
    ]);
    assert_eq!(added, "Added the account `Assets:Emergency fund`.\n");
    let accounts = sandbox.ok(&["accounts", &book]);
    let order: Vec<&str> = accounts
        .lines()
        .skip(1)
        .take(3)
        .map(|line| line.split("  ").find(|word| !word.is_empty()).unwrap())
        .collect();
    assert_eq!(order, ["Assets", "Emergency fund", "Checking"]);
    assert!(line_for(&accounts, "Opening balances").ends_with("1200.50 USD"));

    assert_eq!(
        sandbox.ok(&[
            "edit-account",
            &book,
            "Emergency fund",
            "--name",
            "Rainy days",
            "--notes",
            "Ask first",
        ]),
        "Changed the account `Assets:Rainy days`.\n"
    );
    assert_eq!(
        sandbox.ok(&["edit-account", &book, "Rainy days", "--name", "Rainy days"]),
        "Nothing to change.\n"
    );
    assert_eq!(
        sandbox.ok(&["move-account", &book, "Rainy days", "--into", "Savings"]),
        "Moved the account `Assets:Savings:Rainy days`.\n"
    );
    assert_eq!(
        sandbox.ok(&["move-account", &book, "Rainy days", "--top"]),
        "Moved the account `Rainy days`.\n"
    );
    // Something has to be said of where it goes, and of what is changed.
    for nothing in ["move-account", "edit-account"] {
        assert!(
            !sandbox
                .run(&[nothing, &book, "Rainy days"])
                .status
                .success()
        );
    }

    // One that holds something stays open, and one that is used is not deleted.
    let output = sandbox.run(&["--json", "close-account", &book, "Checking"]);
    assert!(!output.status.success());
    let error: serde_json::Value = serde_json::from_slice(&output.stderr).unwrap();
    assert_eq!(error["error"]["code"], "account.not_empty");
    let output = sandbox.run(&["delete-account", &book, "Groceries"]);
    assert!(!output.status.success());
    let said = String::from_utf8(output.stderr).unwrap();
    assert!(said.contains("1 transaction"), "{said}");

    assert_eq!(
        sandbox.ok(&["close-account", &book, "Groceries"]),
        "Closed the account `Expenses:Groceries`.\n"
    );
    let accounts = sandbox.ok(&["accounts", &book]);
    assert!(!accounts.contains("Groceries"), "{accounts}");
    assert!(
        accounts.ends_with("\n1 closed account(s) are not shown; --closed shows them.\n"),
        "{accounts}"
    );
    let accounts = sandbox.ok(&["accounts", &book, "--closed"]);
    assert!(
        line_for(&accounts, "Groceries (closed)").ends_with("54.20 USD"),
        "{accounts}"
    );
    assert_eq!(
        sandbox.ok(&["reopen-account", &book, "Groceries"]),
        "Reopened the account `Expenses:Groceries`.\n"
    );
    assert_eq!(
        sandbox.ok(&["delete-account", &book, "Dining out"]),
        "Deleted the account `Expenses:Dining out`.\n"
    );
    assert_eq!(
        sandbox.ok(&["undo", &book]),
        "Undone: Delete account `Expenses:Dining out`.\n"
    );
    let verified = sandbox.ok(&["verify", &book]);
    assert!(verified.starts_with("The book is healthy"), "{verified}");
}

#[test]
fn a_new_book_starts_with_the_accounts_asked_for() {
    let sandbox = Sandbox::new();
    let studio = sandbox.path("studio");
    let created = sandbox.ok(&["new", &studio, "--accounts", "business"]);
    assert!(created.contains("USD, 40 accounts"), "{created}");
    let accounts = sandbox.ok(&["accounts", &studio]);
    line_for(&accounts, "Accounts receivable");
    line_for(&accounts, "Accounts payable");

    let bare = sandbox.path("bare");
    let created = sandbox.ok(&["new", &bare, "--empty"]);
    assert!(created.contains("USD, 0 accounts"), "{created}");

    let farm = sandbox.path("farm");
    let output = sandbox.run(&["--json", "new", &farm, "--accounts", "farm"]);
    assert!(!output.status.success());
    let error: serde_json::Value = serde_json::from_slice(&output.stderr).unwrap();
    assert_eq!(error["error"]["code"], "book.unknown_chart");
    assert!(!Path::new(&farm).join("book.db").exists());
}

/// A time zone where it is another day now than in UTC, and will be the same day for an hour at
/// least, with that day.
fn another_day() -> (&'static str, String) {
    let utc = Timestamp::now().to_zoned_datetime(TimeZone::UTC);
    // Twelve hours behind, where it is still yesterday, or fourteen ahead, where it is tomorrow.
    let zone = if utc.hour() < 11 {
        "Etc/GMT+12"
    } else {
        "Etc/GMT-14"
    };
    let there = utc.with_time_zone(TimeZone::get(zone).unwrap());
    (zone, there.date().to_string())
}

#[test]
fn what_was_done_has_the_day_it_was_where_the_person_is() {
    let (zone, today) = another_day();
    let sandbox = Sandbox {
        zone: Some(zone),
        ..Sandbox::new()
    };
    let book = sandbox.book();
    sandbox.ok(&["new", &book, "--name", "Studio"]);

    // A document with no date of its own goes by the day it was added.
    let paper = sandbox.path("paper.pdf");
    std::fs::write(&paper, "%PDF-1.4\n% A made-up paper\n").unwrap();
    sandbox.ok(&["add-document", &book, &paper]);
    let listed = sandbox.ok(&["documents", &book]);
    assert!(line_for(&listed, &today).contains("paper.pdf"), "{listed}");

    // The book's own template, by the day it was brought in.
    let template = sandbox.path("invoice.typ");
    sandbox.ok(&["template", &book, "--save-built-in", &template]);
    sandbox.ok(&["template", &book, "--use", &template]);
    let said = sandbox.ok(&["template", &book]);
    assert!(said.contains(&format!("kept since {today}.")), "{said}");

    // An invoice, by the day it went out.
    sandbox.ok(&[
        "business",
        &book,
        "--name",
        "Studio (made up)",
        "--country",
        "US",
        "--receivable",
        "Assets:Accounts receivable",
        "--payable",
        "Liabilities:Accounts payable",
    ]);
    let bakery = "Harbor Lane Bakery (made up)";
    sandbox.ok(&["contact", &book, "--add", bakery]);
    sandbox.ok(&[
        "invoice",
        &book,
        "--new",
        "--to",
        bakery,
        "--date",
        "2026-11-02",
        "--line",
        "Logo;1;400;Income:Other income",
        "--issue",
    ]);
    sandbox.ok(&[
        "invoice",
        &book,
        "--mark-sent",
        "INV-2026-0001",
        "--note",
        "by post",
    ]);
    let shown = sandbox.ok(&["invoice", &book, "--show", "INV-2026-0001"]);
    assert!(
        shown.contains(&format!("Sent {today}, marked as sent: by post.")),
        "{shown}"
    );
}

#[test]
fn undo_and_redo_round_trip_and_the_history_shows_all_of_it() {
    let sandbox = Sandbox::with_two_transactions();
    let book = sandbox.book();

    assert_eq!(
        sandbox.ok(&["undo", &book]),
        "Undone: Post transaction `Weekly shop`.\n"
    );
    assert!(line_for(&sandbox.ok(&["accounts", &book]), "Checking").ends_with("2500.00 USD"));

    assert_eq!(
        sandbox.ok(&["redo", &book]),
        "Redone: Post transaction `Weekly shop`.\n"
    );
    assert!(line_for(&sandbox.ok(&["accounts", &book]), "Checking").ends_with("2445.80 USD"));
    assert_eq!(sandbox.ok(&["redo", &book]), "There is nothing to redo.\n");

    let history = sandbox.ok(&["history", &book]);
    let actions: Vec<&str> = history
        .lines()
        .map(|line| line.split("UTC  ").nth(1).unwrap())
        .collect();
    assert_eq!(
        actions,
        [
            "Redo: Post transaction `Weekly shop`",
            "Undo: Post transaction `Weekly shop`  (redone)",
            "Post transaction `Weekly shop`  (undone)",
            "Post transaction `November pay`",
            "Create book `Household`",
        ]
    );

    let verified = sandbox.ok(&["verify", &book]);
    assert!(verified.starts_with("The book is healthy"), "{verified}");
}

#[test]
fn a_refused_command_exits_with_an_error_that_names_its_code() {
    let sandbox = Sandbox::with_two_transactions();
    let book = sandbox.book();

    let refused = sandbox.run(&[
        "post",
        &book,
        "-d",
        "Lopsided",
        "-s",
        "Groceries=10.00",
        "-s",
        "Checking=-9.00",
    ]);

    assert_eq!(refused.status.code(), Some(1));
    assert!(refused.stdout.is_empty());
    let message = String::from_utf8_lossy(&refused.stderr);
    assert!(
        message.starts_with("error[transaction.unbalanced]:"),
        "{message}"
    );
    assert!(
        message.contains("debits exceed credits by 1.00 USD"),
        "{message}"
    );
    // Nothing was posted.
    assert!(line_for(&sandbox.ok(&["accounts", &book]), "Groceries").ends_with("54.20 USD"));
}

#[test]
fn a_folder_that_is_not_a_book_is_reported_as_such() {
    let sandbox = Sandbox::new();
    let empty = sandbox.path("empty");
    std::fs::create_dir(&empty).unwrap();

    let output = sandbox.run(&["accounts", &empty]);

    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).starts_with("error[store.not_a_book]:"));
}

/// The names of a book's copies, latest first.
fn copies(sandbox: &Sandbox, book: &str) -> Vec<String> {
    let view: serde_json::Value =
        serde_json::from_str(&sandbox.ok(&["--json", "backups", book])).unwrap();
    let copies = view["copies"].as_array().unwrap();
    copies
        .iter()
        .map(|copy| copy["name"].as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn a_book_is_copied_and_taken_back_to_a_copy() {
    let sandbox = Sandbox::with_two_transactions();
    let book = sandbox.book();
    let none = sandbox.ok(&["backups", &book]);
    assert!(none.starts_with("There are no copies in "), "{none}");
    let output = sandbox.run(&["restore", &book, "yesterday"]);
    assert!(
        String::from_utf8_lossy(&output.stderr)
            .starts_with("error[backup.not_found]: there is no copy called `yesterday`")
    );

    let made = sandbox.ok(&["backup", &book]);
    let name = copies(&sandbox, &book).remove(0);
    assert!(name.ends_with("-asked"), "{name}");
    assert!(
        made.starts_with(&format!("Made the copy {name} in ")),
        "{made}"
    );
    let listed = sandbox.ok(&["backups", &book]);
    let line = line_for(&listed, &name);
    assert!(
        line.ends_with("2 transactions, asked for, as the book is now"),
        "{listed}"
    );

    sandbox.ok(&["undo", &book]);
    sandbox.ok(&["verify", &book]);
    let listed = sandbox.ok(&["backups", &book]);
    assert!(
        line_for(&listed, &name).ends_with("2 transactions, asked for"),
        "{listed}"
    );

    let back = sandbox.ok(&["restore", &book, &name]);
    assert!(
        back.starts_with(&format!(
            "`Household` is as the copy {name} has it: 2 transactions.\nAs it was until now, it \
             is the copy "
        )),
        "{back}"
    );
    assert!(line_for(&sandbox.ok(&["accounts", &book]), "Groceries").ends_with("54.20 USD"));
    let names = copies(&sandbox, &book);
    assert_eq!(names.len(), 2);
    assert!(names[0].ends_with("-going-back"), "{names:?}");
    let view: serde_json::Value =
        serde_json::from_str(&sandbox.ok(&["--json", "restore", &book, &names[0]])).unwrap();
    assert_eq!(view["session"]["book"]["transactionCount"], 1);
    assert!(sandbox.ok(&["verify", &book]).contains("healthy"));
}

#[test]
fn a_book_is_brought_back_from_its_second_place_and_a_damaged_one_from_its_own() {
    let sandbox = Sandbox::with_two_transactions();
    let book = sandbox.book();
    let place = sandbox.path("other disk");
    std::fs::create_dir(&place).unwrap();
    let made = sandbox.ok(&["backup", &book, "--to", &place]);
    let there = Path::new(&place).join("Household");
    assert!(
        made.ends_with(&format!(
            "The second place, {}, has every copy and document.\n",
            there.display()
        )),
        "{made}"
    );

    // The computer is lost. The second place is all there is.
    std::fs::rename(&book, sandbox.path("lost")).unwrap();
    let output = sandbox.run(&["backups", &book]);
    assert!(String::from_utf8_lossy(&output.stderr).starts_with("error[store.not_a_book]:"));
    let brought = sandbox.ok(&["restore", &book, "--from", &place]);
    assert!(
        brought.starts_with("Brought back `Household` in ")
            && brought.contains(": 2 transactions, with 0 document(s)."),
        "{brought}"
    );
    assert!(
        sandbox
            .ok(&["verify", &book, "--originals"])
            .contains("healthy")
    );
    let again = sandbox.run(&["restore", &book, "--from", &place]);
    assert!(String::from_utf8_lossy(&again.stderr).starts_with("error[store.already_exists]:"));
    let nothing = sandbox.run(&[
        "restore",
        &sandbox.path("new"),
        "--from",
        &sandbox.path("lost/documents"),
    ]);
    assert!(!nothing.status.success());

    // The second place goes away. The copy is made, and the command says what is wrong.
    sandbox.ok(&["backup", &book, "--to", &place]);
    std::fs::rename(&place, sandbox.path("in a drawer")).unwrap();
    let output = sandbox.run(&["backup", &book]);
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stdout).starts_with("Made the copy "));
    assert!(String::from_utf8_lossy(&output.stderr).starts_with("error[backup.place]:"));
    let listed = sandbox.ok(&["backups", &book]);
    assert!(
        listed.contains("The last try failed: the folder is not there."),
        "{listed}"
    );

    // A book that cannot be read still lists its copies, and is taken back to one.
    std::fs::write(Path::new(&book).join("book.db"), vec![7; 50_000]).unwrap();
    let output = sandbox.run(&["accounts", &book]);
    assert!(String::from_utf8_lossy(&output.stderr).starts_with("error[book.damaged]:"));
    let name = copies(&sandbox, &book).remove(0);
    let back = sandbox.ok(&["restore", &book, &name]);
    assert!(back.contains("The damaged book is kept in "), "{back}");
    assert!(sandbox.ok(&["verify", &book]).contains("healthy"));
}

#[test]
fn everything_in_a_book_is_taken_out_into_a_new_folder() {
    let sandbox = Sandbox::with_two_transactions();
    let book = sandbox.book();
    let receipt = sandbox.path("receipt.pdf");
    std::fs::write(&receipt, "%PDF-1.4 made up").unwrap();
    sandbox.ok(&["add-document", &book, &receipt]);
    let out = sandbox.path("out");
    let refused = |into: &str| {
        let output = sandbox.run(&["export", &book, into]);
        assert_eq!(output.status.code(), Some(1));
        String::from_utf8(output.stderr).unwrap()
    };
    assert!(refused(&out).starts_with("error[export.failed]:"));
    std::fs::create_dir(&out).unwrap();

    let view: serde_json::Value =
        serde_json::from_str(&sandbox.ok(&["--json", "export", &book, &out])).unwrap();
    assert_eq!(
        (&view["transactions"], &view["documents"]),
        (&2.into(), &1.into())
    );
    let folder = Path::new(view["folder"].as_str().unwrap());
    assert_eq!(folder.parent(), Some(Path::new(&out)));
    let mut names: Vec<_> = std::fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    assert_eq!(
        names,
        [
            "Household.xlsx",
            "Read me.txt",
            "documents",
            "ledger.journal",
            "lists"
        ]
    );
    let ledger = std::fs::read_to_string(folder.join("ledger.journal")).unwrap();
    assert!(ledger.contains("2026-11-14 Weekly shop"), "{ledger}");

    // The next one goes beside it, and says what is missing by then.
    std::fs::remove_dir_all(Path::new(&book).join("documents")).unwrap();
    let said = sandbox.ok(&["export", &book, &out]);
    assert!(
        said.starts_with(&format!("Took everything out into {out}"))
            && said.contains(" 2: 2 transactions, with 0 document(s).\n")
            && said.contains("\n1 document(s) had no file in the book's folder"),
        "{said}"
    );
    assert_eq!(std::fs::read_dir(&out).unwrap().count(), 2);
    assert!(refused(&book).ends_with(": inside\n"));
}

#[test]
fn a_book_made_in_a_folder_kept_in_the_cloud_comes_with_a_warning() {
    let mut sandbox = Sandbox::new();
    sandbox.cloud = Some(sandbox.path("cloud"));
    let made_in = |folder: &str| {
        let output = sandbox.run(&["new", &sandbox.path(folder), "--name", "Household"]);
        assert!(output.status.success(), "{output:?}");
        String::from_utf8(output.stderr).unwrap()
    };

    let told = made_in("cloud/Household");
    assert!(
        told.starts_with("Note: OneDrive keeps ")
            && told.contains("in the cloud. A book in use can be damaged there."),
        "{told}"
    );
    assert_eq!(made_in("Household"), "");
    // It is said as the book is made, and not each time it is used.
    let used = sandbox.run(&["accounts", &sandbox.path("cloud/Household")]);
    assert!(used.status.success() && used.stderr.is_empty(), "{used:?}");
}

/// Nothing is asked of the server, so that none is needed here.
#[cfg(windows)]
#[test]
fn no_book_is_made_on_a_network() {
    let sandbox = Sandbox::with_two_transactions();
    let copies = sandbox.path("other disk");
    std::fs::create_dir(&copies).unwrap();
    sandbox.ok(&["backup", &sandbox.book(), "--to", &copies]);

    let there = r"\\no-such-server.invalid\books\Household";
    let file = gnucash_fixture();
    for arguments in [
        ["new", there, "--name", "Household"].as_slice(),
        &["import", &file, there],
        &["restore", there, "--from", &copies],
    ] {
        let refused = sandbox.run(arguments);
        assert_eq!(refused.status.code(), Some(1), "{arguments:?}");
        let message = String::from_utf8_lossy(&refused.stderr);
        assert!(message.starts_with("error[place.network]:"), "{message}");
    }
}

#[test]
fn a_reader_that_stops_early_ends_the_command_quietly() {
    let sandbox = Sandbox::with_two_transactions();
    let book = sandbox.book();
    // The reader is gone before a word is written, as when `| head` has had all it wants.
    let unread = |arguments: &[&str]| {
        let (reader, writer) = std::io::pipe().unwrap();
        drop(reader);
        Command::new(env!("CARGO_BIN_EXE_grev"))
            .args(arguments)
            .env("GREV_CONFIG_DIR", sandbox.path("settings"))
            .stdout(writer)
            .output()
            .unwrap()
    };

    let commands: [&[&str]; 4] = [
        &["--json", "reconcile", &book, "--account", "Checking"],
        &["reconcile", &book, "--account", "Checking"],
        &["--json", "accounts", &book],
        &["accounts", &book],
    ];
    for arguments in commands {
        let output = unread(arguments);
        let said = String::from_utf8_lossy(&output.stderr);
        assert!(
            output.status.success(),
            "`grev {}`: {said}",
            arguments.join(" ")
        );
        assert!(said.is_empty(), "`grev {}`: {said}", arguments.join(" "));
    }

    // A command that changes the book still does all of it.
    let posted = unread(&[
        "post",
        &book,
        "--date",
        "2026-11-20",
        "-d",
        "Bus fare",
        "-s",
        "Groceries=3.10",
        "-s",
        "Checking=-3.10",
    ]);
    assert!(posted.status.success());
    assert!(posted.stderr.is_empty());
    assert!(line_for(&sandbox.ok(&["accounts", &book]), "Groceries").ends_with("57.30 USD"));
}

/// Output that cannot be written at all is not a reader stopping early: the command fails,
/// and says why. Windows refuses to write to a file opened only for reading; Linux has a
/// device that is always full.
#[cfg(any(windows, target_os = "linux"))]
#[test]
fn output_that_cannot_be_written_is_a_failure() {
    let sandbox = Sandbox::with_two_transactions();
    let book = sandbox.book();
    #[cfg(windows)]
    let refusing = {
        let path = sandbox.path("read-only.txt");
        std::fs::write(&path, "").unwrap();
        std::fs::File::open(&path).unwrap()
    };
    #[cfg(target_os = "linux")]
    let refusing = std::fs::OpenOptions::new()
        .write(true)
        .open("/dev/full")
        .unwrap();

    let output = Command::new(env!("CARGO_BIN_EXE_grev"))
        .args(["accounts", &book])
        .env("GREV_CONFIG_DIR", sandbox.path("settings"))
        .stdout(refusing)
        .output()
        .unwrap();

    assert_eq!(output.status.code(), Some(1));
    let said = String::from_utf8_lossy(&output.stderr);
    assert!(
        said.starts_with("error[cli.io]: could not write the output:"),
        "{said}"
    );
}

#[test]
fn json_output_is_the_engine_s_own_answer() {
    let sandbox = Sandbox::with_two_transactions();
    let book = sandbox.book();

    let accounts: serde_json::Value =
        serde_json::from_str(&sandbox.ok(&["accounts", &book, "--json"])).unwrap();
    assert_eq!(accounts["totals"]["netWorth"], "2445.80");
    assert_eq!(accounts["accounts"][1]["path"], "Assets:Checking");

    let undone: serde_json::Value =
        serde_json::from_str(&sandbox.ok(&["--json", "undo", &book])).unwrap();
    assert_eq!(undone["result"]["type"], "undone");
    assert_eq!(undone["result"]["detail"], "Weekly shop");

    let refused = sandbox.run(&[
        "--json",
        "post",
        &book,
        "-d",
        "Bad",
        "-s",
        "Nowhere=1.00",
        "-s",
        "Checking=-1.00",
    ]);
    let error: serde_json::Value = serde_json::from_slice(&refused.stderr).unwrap();
    assert_eq!(error["error"]["code"], "account.not_found");
}

#[test]
fn a_share_purchase_gives_a_quantity_and_what_it_cost() {
    let sandbox = Sandbox::with_two_transactions();
    let book = sandbox.book();
    sandbox.ok(&[
        "add-account",
        &book,
        "Euro account",
        "--parent",
        "Assets",
        "--commodity",
        "EUR",
    ]);

    let posted = sandbox.ok(&[
        "post",
        &book,
        "-d",
        "Buy euros",
        "-s",
        "Euro account=100.00@108.50",
        "-s",
        "Checking=-108.50",
    ]);
    assert_eq!(posted, "Posted `Buy euros`.\n");

    let accounts = sandbox.ok(&["accounts", &book]);
    assert!(
        line_for(&accounts, "Euro account").ends_with("100.00 EUR"),
        "{accounts}"
    );
    assert!(
        line_for(&accounts, "Assets").ends_with("mixed currencies"),
        "{accounts}"
    );
    assert!(
        accounts.contains("1 account(s) in other currencies are left out"),
        "{accounts}"
    );
}

#[test]
fn the_typescript_bindings_can_be_printed_or_written() {
    let sandbox = Sandbox::new();
    let printed = sandbox.ok(&["bindings"]);
    assert!(printed.contains("export type Command ="));

    let file = sandbox.path("generated/bindings.ts");
    sandbox.ok(&["bindings", "--out", &file]);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), printed);
}

fn gnucash_fixture() -> String {
    fixture("household.gnucash")
}

fn fixture(name: &str) -> String {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../grev-import/tests/fixtures")
        .join(name)
        .to_str()
        .unwrap()
        .to_owned()
}

#[test]
fn a_gnucash_book_s_schedules_are_listed_and_entered_when_due() {
    let sandbox = Sandbox::new();
    let book = sandbox.book();

    let imported = sandbox.ok(&["import", &fixture("scheduled.gnucash"), &book]);
    assert!(
        imported.contains("3 scheduled transactions came across, ready to go on."),
        "{imported}"
    );

    let listed = sandbox.ok(&["schedules", &book, "--today", "2026-11-18"]);
    assert!(
        line_for(&listed, "Rent").ends_with("every month on day 1"),
        "{listed}"
    );
    assert!(
        listed.starts_with("3 schedule(s), 3 going; 2 date(s) due"),
        "{listed}"
    );

    // Two days before the month's end the salary, entered without asking, falls due.
    let entered = sandbox.ok(&["schedules", &book, "--today", "2026-11-28", "--enter-due"]);
    assert!(
        entered.starts_with("Entered 1 scheduled date(s) that were due."),
        "{entered}"
    );
    let register = sandbox.ok(&["register", &book, "Checking"]);
    assert!(
        line_for(&register, "2026-11-30").contains("Salary"),
        "{register}"
    );
}

#[test]
fn a_gnucash_book_is_imported_and_its_register_can_be_read() {
    let sandbox = Sandbox::new();
    let book = sandbox.book();

    let imported = sandbox.ok(&["import", &gnucash_fixture(), &book]);
    assert!(
        imported.contains("Imported household.gnucash"),
        "{imported}"
    );
    assert!(imported.contains("All 20 accounts hold exactly the balances the file gives them."));
    assert!(
        imported.contains("2 prices and exchange rates came across."),
        "{imported}"
    );

    let register = sandbox.ok(&["register", &book, "Checking", "--limit", "2"]);
    assert!(
        register.starts_with("Assets:Checking (USD)  10 of 10 transactions"),
        "{register}"
    );
    assert!(register.contains("Old loan payment"), "{register}");
    assert!(
        line_for(&register, "2026-02-19").ends_with("1695.30"),
        "{register}"
    );
    assert!(
        !register.contains("Opening balance"),
        "only the latest two rows: {register}"
    );

    let filtered = sandbox.ok(&[
        "register",
        &book,
        "Checking",
        "--filter",
        "state:reconciled",
    ]);
    assert!(filtered.contains("2 of 10 transactions"), "{filtered}");
}

#[test]
fn a_gnucash_book_s_documents_come_across_saying_where_their_tax_is_gnucash_s() {
    let sandbox = Sandbox::new();
    let book = sandbox.book();

    let imported = sandbox.ok(&["import", &fixture("business.gnucash"), &book]);
    assert!(imported.contains("Imported business.gnucash"), "{imported}");

    let shown = sandbox.ok(&["invoice", &book, "--show", "invoice 000005"]);
    assert!(
        shown.contains("Kept beside it: Tax as GnuCash posted it: 1.86. Grev's rules give 1.85.\n"),
        "{shown}"
    );
    assert!(shown.contains("Total 137.32 USD"), "{shown}");

    // One invoice in dollars is overdue, and one in euros, which the amounts leave out.
    let listed = sandbox.ok(&["invoices", &book]);
    let owed = line_for(&listed, "Owed to you");
    assert!(
        owed.starts_with("Owed to you 174.14 USD (not counting 1 in other currencies); "),
        "{listed}"
    );
    assert!(
        owed.contains("; overdue 174.14 on 1, not counting 1 in other currencies; "),
        "{listed}"
    );
    // Each document says which currency it is in.
    assert!(
        line_for(&listed, "000001").ends_with("  1074.14  174.14 USD  Issued, overdue"),
        "{listed}"
    );
    assert!(
        line_for(&listed, "INV-00012").ends_with("   500.00  500.00 EUR  Issued, overdue"),
        "{listed}"
    );
    assert!(sandbox.ok(&["verify", &book]).contains("healthy"));
}

#[test]
fn a_narrowed_list_of_documents_keeps_the_figures_over_it() {
    let sandbox = Sandbox::new();
    let book = sandbox.book();
    sandbox.ok(&["import", &fixture("business.gnucash"), &book]);
    let whole = sandbox.ok(&["invoices", &book]);

    // The figures, an empty line, the heads, and the one draft under them.
    let drafts = sandbox.ok(&["invoices", &book, "--state", "draft"]);
    assert_eq!(drafts.lines().next(), whole.lines().next());
    assert_eq!(drafts.lines().count(), 4, "{drafts}");
    assert_eq!(
        line_for(&drafts, "(draft)").find("Draft"),
        line_for(&drafts, "Number").find("State"),
        "{drafts}"
    );

    // With nothing to list, it does not say the book has no documents.
    let none = sandbox.ok(&["invoices", &book, "--state", "cancelled"]);
    assert_eq!(none.lines().next(), whole.lines().next());
    assert!(none.ends_with("\nNo document matches.\n"), "{none}");

    // Only what is overdue: an invoice in dollars and one in euros.
    let overdue = sandbox.ok(&["invoices", &book, "--overdue"]);
    assert_eq!(overdue.lines().next(), whole.lines().next());
    assert_eq!(overdue.lines().count(), 5, "{overdue}");
    for number in ["000001", "INV-00012"] {
        assert!(
            line_for(&overdue, number).ends_with("Issued, overdue"),
            "{overdue}"
        );
    }

    // What falls due within seven days is listed with what is overdue, and nothing else is.
    let due = sandbox.ok(&["invoices", &book, "--due"]);
    assert_eq!(due, overdue);
    // Neither says that there are no documents, where there are none of these.
    for narrowed in ["--overdue", "--due"] {
        let none = sandbox.ok(&["invoices", &book, "--kind", "credit-note", narrowed]);
        assert!(none.ends_with("\nNo document matches.\n"), "{none}");
    }
}

#[test]
fn a_list_of_jobs_says_what_its_figures_and_the_list_itself_leave_out() {
    let sandbox = Sandbox::new();
    let book = sandbox.book();
    sandbox.ok(&["import", &fixture("business.gnucash"), &book]);
    let listed = sandbox.ok(&["jobs", &book]);
    assert!(
        line_for(&listed, "JOB-001")
            .ends_with("  863.10  124.40             738.70        1  Open"),
        "{listed}"
    );
    assert!(!listed.contains("not counted"), "{listed}");

    // An invoice for the job in euros, where the figures are in dollars.
    sandbox.ok(&[
        "invoice",
        &book,
        "--new",
        "--to",
        "Quarry Hill Books",
        "--currency",
        "EUR",
        "--job",
        "JOB-001",
        "--line",
        "Poster for abroad;1;90;Income:Design",
        "--rate",
        "1.1",
        "--issue",
    ]);
    let listed = sandbox.ok(&["jobs", &book]);
    assert!(
        listed.ends_with("  Open\n\nJOB-001: 1 document(s) in other currencies are not counted.\n"),
        "{listed}"
    );

    // With nothing to list, it does not say the book has no jobs.
    for narrowed in [
        ["--search", "nothing of that name"],
        ["--for", "Harbor Lane Bakery"],
    ] {
        let none = sandbox.ok(&[&["jobs", &book], &narrowed[..]].concat());
        assert_eq!(none, "No job matches.\n", "{narrowed:?}");
    }
    sandbox.ok(&["job", &book, "--close", "JOB-001"]);
    assert_eq!(
        sandbox.ok(&["jobs", &book]),
        "No open job matches. Add --closed to look among closed ones too.\n"
    );
    assert!(line_for(&sandbox.ok(&["jobs", &book, "--closed"]), "JOB-001").ends_with("  Closed"));
}

#[test]
fn quotes_in_other_currencies_are_said_beside_the_amounts_that_leave_them_out() {
    let sandbox = Sandbox::new();
    let book = sandbox.book();
    sandbox.ok(&["import", &fixture("business.gnucash"), &book]);

    // Two quotes in euros, in a book kept in dollars, and one of them accepted.
    for _ in 0..2 {
        sandbox.ok(&[
            "quote",
            &book,
            "--new",
            "--to",
            "Ostwind Möbel GmbH",
            "--currency",
            "EUR",
            "--date",
            "2026-12-01",
            "--valid-until",
            "2099-12-31",
            "--line",
            "Stand design;1;500;Income:Design",
            "--issue",
        ]);
    }
    sandbox.ok(&["quote", &book, "--accept", "Q-2026-0001"]);
    let listed = sandbox.ok(&["invoices", &book, "--kind", "quote"]);
    assert_eq!(
        listed.lines().next(),
        Some(
            "Waiting for an answer 0.00 USD on 0, not counting 1 in other currencies; accepted, \
             not yet invoiced 0.00 on 0, not counting 1 in other currencies; expired 0; drafts 0."
        ),
        "{listed}"
    );
}

#[test]
fn importing_into_a_folder_that_already_holds_a_book_is_refused() {
    let sandbox = Sandbox::with_two_transactions();

    let refused = sandbox.run(&["--json", "import", &gnucash_fixture(), &sandbox.book()]);

    assert_eq!(refused.status.code(), Some(1));
    let error: serde_json::Value = serde_json::from_slice(&refused.stderr).unwrap();
    assert_eq!(error["error"]["code"], "store.already_exists");
    // The book that was there is untouched.
    assert!(
        line_for(&sandbox.ok(&["accounts", &sandbox.book()]), "Checking").ends_with("2445.80 USD")
    );
}

#[test]
fn a_budget_is_made_from_last_year_and_set_against_what_happened() {
    let sandbox = Sandbox::with_two_transactions();
    let book = sandbox.book();

    // The twelve months before December hold one pay of 2500 and one shop of 54.20.
    let made = sandbox.ok(&[
        "budgets",
        &book,
        "--create",
        "Next year",
        "--start",
        "2026-12",
        "--from-last-year",
        "--today",
        "2026-12-05",
    ]);
    assert!(made.starts_with("Added the budget `Next year`."), "{made}");
    assert!(line_for(&made, "Salary").contains("208.00"), "{made}");
    assert!(line_for(&made, "Groceries").contains("5.00"), "{made}");

    let listed = sandbox.ok(&["budgets", &book]);
    assert!(
        line_for(&listed, "Next year").contains("12 month(s) from 2026-12-01 to 2027-11-30"),
        "{listed}"
    );
    let year = sandbox.ok(&[
        "budgets",
        &book,
        "--budget",
        "next year",
        "--year",
        "--today",
        "2026-12-05",
    ]);
    assert!(line_for(&year, "Groceries").contains("60.00"), "{year}");
}

#[test]
fn a_statement_is_written_as_a_csv_file_a_workbook_or_a_pdf() {
    let sandbox = Sandbox::with_two_transactions();
    let book = sandbox.book();
    let november = ["--from", "2026-11-01", "--to", "2026-11-30"];

    let csv = sandbox.path("income.csv");
    let mut arguments = vec!["report", &book, "income-statement"];
    arguments.extend(november);
    arguments.extend(["--format", "csv", "--out", &csv]);
    let said = sandbox.ok(&arguments);
    assert!(said.starts_with("Wrote "), "{said}");
    let text = std::fs::read_to_string(&csv).unwrap();
    assert_eq!(text.lines().next(), Some("Account,Nov 2026"), "{text}");
    for line in [
        "Income,\r\n",
        "Income:Salary,2500.00\r\n",
        "Total income,2500.00\r\n",
        "Expenses:Groceries,54.20\r\n",
        "Net income,2445.80\r\n",
    ] {
        assert!(text.contains(line), "{line:?} is missing from {text}");
    }

    let workbook = sandbox.path("income.xlsx");
    let mut arguments = vec!["report", &book, "income-statement"];
    arguments.extend(november);
    arguments.extend(["--format", "xlsx", "--out", &workbook]);
    sandbox.ok(&arguments);
    assert!(std::fs::read(&workbook).unwrap().starts_with(b"PK"));

    let pdf = sandbox.path("balance.pdf");
    let said = sandbox.ok(&[
        "report",
        &book,
        "balance-sheet",
        "--on",
        "2026-11-30",
        "--format",
        "pdf",
        "--out",
        &pdf,
        "--paper",
        "letter",
        "--time",
    ]);
    assert!(said.contains("made into the file in"), "{said}");
    assert!(std::fs::read(&pdf).unwrap().starts_with(b"%PDF-"));

    // A file needs somewhere to go.
    let output = sandbox.run(&["report", &book, "balance-sheet", "--format", "pdf"]);
    assert!(!output.status.success());
}

#[test]
fn prices_are_fetched_from_recorded_responses_only_once_turned_on() {
    let sandbox = Sandbox::new();
    let book = sandbox.book();
    sandbox.ok(&["new", &book, "--name", "Household"]);
    sandbox.ok(&[
        "security",
        &book,
        "--add",
        "NWT",
        "--name",
        "Northwind Tools (made up)",
        "--exchange",
        "NYSE",
        "--fetch",
        "yes",
    ]);
    sandbox.ok(&["price", &book, "NWT", "2026-11-20", "100"]);
    let responses = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../grev-fetch/tests/responses")
        .to_str()
        .unwrap()
        .to_owned();
    let today = ["--today", "2026-11-27"];

    // What would be sent, and to whom, is said before anything is.
    let what = sandbox.ok(&[&["fetch-prices", &book, "--what"][..], &today].concat());
    assert!(what.contains("To eodhd.com"), "{what}");
    assert!(what.contains("NWT.US"), "{what}");
    assert!(what.contains("2026-11-21 to 2026-11-27"), "{what}");
    assert!(what.contains("Fetching is off for this book"), "{what}");

    let fetch = [
        &["fetch-prices", &book, "--fixtures", &responses][..],
        &today,
    ]
    .concat();
    let refused = sandbox.run(&fetch);
    assert!(!refused.status.success());
    assert!(String::from_utf8_lossy(&refused.stderr).contains("error[fetch.off]"));

    let settings = sandbox.ok(&["fetch-prices", &book, "--on", "--rates", "no"]);
    assert!(
        settings.contains("Fetching prices from the internet: on."),
        "{settings}"
    );
    assert!(
        settings.contains("Rates from the European Central Bank: off."),
        "{settings}"
    );
    let stored = sandbox.ok(&fetch);
    assert!(
        stored.starts_with("Stored 5 price(s) and 0 rate(s), up to 2026-11-27."),
        "{stored}"
    );
    let securities = sandbox.ok(&["securities", &book]);
    assert!(securities.contains("on 2026-11-27, EODHD"), "{securities}");
    let again = sandbox.ok(&[&["fetch-prices", &book, "--what"][..], &today].concat());
    assert!(again.contains("Nothing would be asked for"), "{again}");

    let found = sandbox.ok(&[
        "fetch-prices",
        &book,
        "--fixtures",
        &responses,
        "--search",
        "Northwind",
    ]);
    assert!(found.starts_with("NWT.US"), "{found}");
    // The made-up key the recorded responses take is kept nowhere.
    let kept =
        std::fs::read_to_string(sandbox.dir.path().join("settings/price-fetching.json")).unwrap();
    assert!(kept.contains("\"last\": \"2026-11-27\""), "{kept}");
    assert!(!kept.contains("recorded"), "{kept}");
}

#[test]
fn investment_reports_are_shown_and_written_from_the_command_line() {
    let sandbox = Sandbox::new();
    let book = sandbox.book();
    sandbox.ok(&[
        "sample",
        &book,
        "--spread",
        "--years",
        "1",
        "--transactions",
        "1500",
        "--investments",
        "--securities",
        "6",
    ]);
    let portfolio = sandbox.ok(&["report", &book, "portfolio"]);
    assert!(portfolio.starts_with("Portfolio\n"), "{portfolio}");
    assert!(portfolio.contains("Holding"), "{portfolio}");
    assert!(portfolio.contains("\nTotal "), "{portfolio}");
    let gains = sandbox.ok(&["report", &book, "realized-gains"]);
    assert!(gains.contains("Part I · Short term"), "{gains}");
    assert!(gains.contains("Part II · Long term"), "{gains}");
    let performance = sandbox.ok(&["report", &book, "performance"]);
    assert!(performance.contains("Year by year"), "{performance}");
    let lots = sandbox.path("lots.csv");
    sandbox.ok(&["report", &book, "lots", "--format", "csv", "--out", &lots]);
    let written = std::fs::read_to_string(&lots).unwrap();
    assert!(written.contains("Lot or sale"), "{written}");
    let listed = sandbox.ok(&["reports", &book]);
    assert!(listed.contains("realized-gains"), "{listed}");
    assert!(listed.contains("Cost basis history"), "{listed}");
}

#[test]
fn a_payment_settles_an_invoice_and_what_is_left_is_listed_aged_and_set_against_it() {
    let sandbox = Sandbox::new();
    let book = sandbox.book();
    let bakery = "Harbor Lane Bakery (made up)";
    sandbox.ok(&["new", &book, "--name", "Studio"]);
    sandbox.ok(&[
        "business",
        &book,
        "--name",
        "Studio (made up)",
        "--country",
        "US",
        "--receivable",
        "Assets:Accounts receivable",
        "--payable",
        "Liabilities:Accounts payable",
    ]);
    sandbox.ok(&["contact", &book, "--add", bakery]);
    for (date, due, line) in [
        (
            "2027-01-05",
            "2027-02-04",
            "Design work;10;85;Income:Other income",
        ),
        ("2026-11-02", "2026-12-02", "Logo;1;400;Income:Other income"),
    ] {
        sandbox.ok(&[
            "invoice", &book, "--new", "--to", bakery, "--date", date, "--due", due, "--line",
            line, "--issue",
        ]);
    }

    // Paying one invoice leaves what is over on account.
    let paid = sandbox.ok(&[
        "pay",
        &book,
        "--from",
        bakery,
        "--amount",
        "935",
        "--account",
        "Checking",
        "--date",
        "2027-01-10",
        "--for",
        "INV-2027-0001",
    ]);
    assert!(paid.contains("Settles INV-2027-0001: 850.00"), "{paid}");
    let open = sandbox.ok(&["open-items", &book, "--on", "2027-01-15"]);
    assert!(open.contains("400.00 USD  44 days overdue"), "{open}");
    assert!(open.contains("-85.00 USD"), "{open}");
    assert!(!open.contains("INV-2027-0001"), "{open}");
    let refused = sandbox.run(&[
        "pay",
        &book,
        "--from",
        bakery,
        "--amount",
        "10",
        "--account",
        "Checking",
        "--for",
        "INV-9999",
    ]);
    assert!(!refused.status.success());

    let aged = sandbox.ok(&["ageing", &book, "--on", "2027-01-15"]);
    let total = line_for(&aged, "Total");
    assert!(
        total.contains("400.00") && total.contains("-85.00"),
        "{aged}"
    );

    // What waits on account is set against the late invoice, and taken apart again.
    let payment = sandbox.ok(&["open-items", &book, "--json"]);
    let items: serde_json::Value = serde_json::from_str(&payment).unwrap();
    let on_account = items["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["kind"] == "payment")
        .map(|item| item["transaction"].as_str().unwrap().to_owned())
        .unwrap();
    sandbox.ok(&["allocate", &book, &on_account, "--to", "INV-2026-0001"]);
    let shown = sandbox.ok(&["invoice", &book, "--show", "INV-2026-0001"]);
    assert!(shown.contains("Still open 315.00 USD"), "{shown}");
    let allocation = line_for(&shown, "Payment of 2027-01-10")
        .rsplit("allocation ")
        .next()
        .unwrap()
        .trim_end_matches(')')
        .to_owned();
    sandbox.ok(&["allocate", &book, "--release", &allocation]);
    let shown = sandbox.ok(&["invoice", &book, "--show", "INV-2026-0001"]);
    assert!(shown.contains("Still open 400.00 USD"), "{shown}");
    assert!(sandbox.ok(&["verify", &book]).contains("healthy"));
}

#[test]
fn business_reports_and_letters_are_shown_and_written_from_the_command_line() {
    let sandbox = Sandbox::new();
    let book = sandbox.book();
    let bakery = "Harbor Lane Bakery (made up)";
    sandbox.ok(&["new", &book, "--name", "Studio"]);
    sandbox.ok(&[
        "business",
        &book,
        "--name",
        "Studio (made up)",
        "--country",
        "US",
        "--receivable",
        "Assets:Accounts receivable",
        "--payable",
        "Liabilities:Accounts payable",
    ]);
    sandbox.ok(&["contact", &book, "--add", bakery]);
    for (date, due, line) in [
        ("2026-11-02", "2026-12-02", "Logo;1;400;Income:Other income"),
        (
            "2027-01-05",
            "2027-02-04",
            "Design work;10;85;Income:Other income",
        ),
    ] {
        sandbox.ok(&[
            "invoice", &book, "--new", "--to", bakery, "--date", date, "--due", due, "--line",
            line, "--issue",
        ]);
    }
    sandbox.ok(&[
        "pay",
        &book,
        "--from",
        bakery,
        "--amount",
        "500",
        "--account",
        "Checking",
        "--date",
        "2027-01-10",
        "--for",
        "INV-2027-0001",
    ]);

    // The logo, due on 2 December, has waited 44 days; what is left of the design work is not
    // yet due.
    let aged = sandbox.ok(&["report", &book, "receivables-ageing", "--on", "2027-01-15"]);
    assert!(
        aged.starts_with("Receivables ageing\nOn 2027-01-15\n"),
        "{aged}"
    );
    let row = line_for(&aged, bakery);
    assert!(
        row.contains("350.00") && row.contains("400.00") && row.contains("750.00"),
        "{aged}"
    );
    let sales = sandbox.ok(&[
        "report",
        &book,
        "sales-by-customer",
        "--from",
        "2026-11-01",
        "--to",
        "2027-01-31",
    ]);
    assert!(line_for(&sales, bakery).contains("1,250.00"), "{sales}");
    let journal = sandbox.ok(&[
        "report",
        &book,
        "invoice-journal",
        "--from",
        "2026-11-01",
        "--to",
        "2027-01-31",
        "--contact",
        bakery,
    ]);
    let total = line_for(&journal, "Total");
    assert!(
        total.contains("2 documents") && total.contains("500.00") && total.contains("750.00"),
        "{journal}"
    );

    // A statement needs its contact; with one, it carries the balance through the dates.
    let refused = sandbox.run(&["report", &book, "contact-statement"]);
    assert!(!refused.status.success());
    assert!(
        String::from_utf8_lossy(&refused.stderr).contains("--contact"),
        "{}",
        String::from_utf8_lossy(&refused.stderr)
    );
    let statement = sandbox.ok(&[
        "report",
        &book,
        "contact-statement",
        "--contact",
        bakery,
        "--from",
        "2027-01-01",
        "--to",
        "2027-01-31",
    ]);
    assert!(
        line_for(&statement, "Owed before 2027-01-01").contains("400.00"),
        "{statement}"
    );
    assert!(
        line_for(&statement, "Owed on 2027-01-31").contains("750.00"),
        "{statement}"
    );
    let pdf = sandbox.path("statement.pdf");
    sandbox.ok(&[
        "report",
        &book,
        "contact-statement",
        "--contact",
        bakery,
        "--format",
        "pdf",
        "--out",
        &pdf,
        "--paper",
        "letter",
    ]);
    assert!(std::fs::read(&pdf).unwrap().starts_with(b"%PDF"));
    let listed = sandbox.ok(&["reports", &book]);
    assert!(listed.contains("sales-tax-by-jurisdiction"), "{listed}");

    // Reminders: the first is recorded with its letter kept, so a second is due next; a
    // letter only looked at records nothing.
    let due = sandbox.ok(&["reminders", &book, "--on", "2027-01-15"]);
    assert!(due.contains("a first reminder is due next"), "{due}");
    assert!(
        line_for(&due, "INV-2026-0001").contains("44 days overdue"),
        "{due}"
    );
    let letter = sandbox.path("reminder.pdf");
    let sent = sandbox.ok(&[
        "remind",
        &book,
        "--contact",
        bakery,
        "--on",
        "2027-01-15",
        "--out",
        &letter,
    ]);
    assert!(
        sent.contains("The first reminder is recorded as sent"),
        "{sent}"
    );
    assert!(std::fs::read(&letter).unwrap().starts_with(b"%PDF"));
    let preview = sandbox.path("preview.pdf");
    let looked = sandbox.ok(&[
        "remind",
        &book,
        "--contact",
        bakery,
        "--on",
        "2027-01-29",
        "--out",
        &preview,
        "--preview",
    ]);
    assert!(looked.contains("Nothing was recorded"), "{looked}");
    let due: serde_json::Value =
        serde_json::from_str(&sandbox.ok(&["reminders", &book, "--on", "2027-01-29", "--json"]))
            .unwrap();
    assert_eq!(due["due"][0]["level"], 2);
    assert_eq!(due["sent"].as_array().unwrap().len(), 1);

    // Undoing a reminder sent asks first.
    let asked = sandbox.run(&["undo", &book]);
    assert!(!asked.status.success());
    assert!(
        String::from_utf8_lossy(&asked.stderr).contains("undo.sent"),
        "{}",
        String::from_utf8_lossy(&asked.stderr)
    );
    sandbox.ok(&["undo", &book, "--confirm"]);
    let due = sandbox.ok(&["reminders", &book, "--on", "2027-01-15"]);
    assert!(due.contains("a first reminder is due next"), "{due}");

    let statement = sandbox.path("statement-letter.pdf");
    sandbox.ok(&[
        "statement-letter",
        &book,
        "--contact",
        bakery,
        "--from",
        "2026-11-01",
        "--to",
        "2027-01-31",
        "--today",
        "2027-01-31",
        "--out",
        &statement,
    ]);
    assert!(std::fs::read(&statement).unwrap().starts_with(b"%PDF"));
    assert!(sandbox.ok(&["verify", &book]).contains("healthy"));
}

#[test]
fn money_paid_back_says_which_payment_it_is_set_against() {
    let sandbox = Sandbox::new();
    let book = sandbox.book();
    let bakery = "Harbor Lane Bakery (made up)";
    sandbox.ok(&["new", &book, "--name", "Studio"]);
    sandbox.ok(&[
        "business",
        &book,
        "--name",
        "Studio (made up)",
        "--country",
        "US",
        "--receivable",
        "Assets:Accounts receivable",
        "--payable",
        "Liabilities:Accounts payable",
    ]);
    sandbox.ok(&["contact", &book, "--add", bakery]);
    // Two payments wait on account: one with no number, and one by a cheque.
    let pay = |given: &[&str]| {
        let mut arguments = vec!["pay", &book, "--account", "Checking"];
        arguments.extend_from_slice(given);
        sandbox.run(&arguments)
    };
    for given in [
        ["--amount", "85", "--date", "2027-01-10", "--number", ""],
        ["--amount", "40", "--date", "2027-01-11", "--number", "1042"],
    ] {
        let paid = pay(&[&["--from", bakery], given.as_slice()].concat());
        assert!(
            paid.status.success(),
            "{}",
            String::from_utf8_lossy(&paid.stderr)
        );
    }

    // The inbox says so of a line from the bank that pays one back.
    let statement = sandbox.path("back.qif");
    std::fs::write(
        &statement,
        "!Type:Bank\nD01/13/2027\nT-85.00\nPHARBOR LANE BAKERY\nMPaid back\n^\n",
    )
    .unwrap();
    sandbox.ok(&[
        "import-statement",
        &book,
        &statement,
        "--account",
        "Assets:Checking",
    ]);
    let waiting = sandbox.ok(&["inbox", &book]);
    assert!(
        line_for(&waiting, "2027-01-13")
            .ends_with("refund to Harbor Lane Bakery (made up) for the payment of 2027-01-10"),
        "{waiting}"
    );

    // More than there is of one cannot be set against it, whichever it is.
    let back = ["--to", bakery, "--refund", "--date", "2027-01-12"];
    let open: serde_json::Value =
        serde_json::from_str(&sandbox.ok(&["open-items", &book, "--json"])).unwrap();
    let unnumbered = open["items"][0]["transaction"].as_str().unwrap();
    for (item, named, left) in [
        (unnumbered, "the payment of 2027-01-10", "85.00"),
        ("1042", "payment 1042", "40.00"),
    ] {
        let more = format!("{item}:86");
        let refused = pay(&[&back, ["--amount", "90", "--for", &more].as_slice()].concat());
        let message = String::from_utf8_lossy(&refused.stderr);
        assert!(
            message.contains(&format!(
                "more would be set against {named} than the {left} still open on it"
            )),
            "{message}"
        );
    }

    let refunded = pay(&[&back, ["--amount", "130"].as_slice()].concat());
    let said = String::from_utf8_lossy(&refunded.stdout);
    assert!(
        said.contains(
            "  Settles the payment of 2027-01-10: 85.00 USD\n  Settles payment 1042: 40.00 USD\n"
        ),
        "{said}"
    );
    assert!(sandbox.ok(&["verify", &book]).contains("healthy"));
}

#[test]
fn a_payment_settles_what_is_named_in_any_currency_one_at_a_time() {
    let sandbox = Sandbox::new();
    let book = sandbox.book();
    sandbox.ok(&["import", &fixture("business.gnucash"), &book]);
    // A customer who owes an invoice in euros, their own currency, is sent one in dollars.
    let customer = "Ostwind Möbel GmbH";
    sandbox.ok(&[
        "invoice",
        &book,
        "--new",
        "--to",
        customer,
        "--currency",
        "USD",
        "--line",
        "Price cards;1;45;Income:Design",
        "--issue",
    ]);
    let pay = |amount: &str, settles: &[&str]| {
        let mut arguments = vec![
            "pay",
            &book,
            "--from",
            customer,
            "--amount",
            amount,
            "--account",
            "Checking",
        ];
        for item in settles {
            arguments.extend(["--for", *item]);
        }
        sandbox.run(&arguments)
    };

    let recorded = |amount: &str, settles: &[&str]| {
        let paid = pay(amount, settles);
        assert!(
            paid.status.success(),
            "{}",
            String::from_utf8_lossy(&paid.stderr)
        );
        String::from_utf8_lossy(&paid.stdout).into_owned()
    };

    // Told nothing, it settles what is open in their own currency, and says what else is.
    sandbox.ok(&["price", &book, "EUR", "2026-01-01", "1.10"]);
    let said = recorded("11", &[]);
    let settled = line_for(&said, "Settles INV-00012:");
    assert!(settled.ends_with(" EUR"), "{said}");
    assert!(
        said.contains(
            "Also open with them: 1 item in USD. Say with --for what a payment is for.\n"
        ),
        "{said}"
    );

    // One payment is in one currency.
    let refused = pay("600", &["INV-00012", "INV-00013"]);
    assert!(!refused.status.success());
    let message = String::from_utf8_lossy(&refused.stderr);
    assert!(
        message.contains(
            "one payment cannot settle both `INV-00012`, in EUR, and `INV-00013`, in USD: \
             record a payment for each"
        ),
        "{message}"
    );

    let said = recorded("45", &["INV-00013"]);
    assert!(said.contains("  Settles INV-00013: 45.00 USD\n"), "{said}");
    assert!(!said.contains("Also open"), "{said}");
    let open = sandbox.ok(&["open-items", &book, "--contact", customer]);
    assert!(
        open.contains("INV-00012") && !open.contains("INV-00013"),
        "{open}"
    );

    // What is open with somebody else is still not theirs to pay.
    let refused = pay("10", &["000001"]);
    let message = String::from_utf8_lossy(&refused.stderr);
    assert!(
        message.contains("nothing open with Ostwind Möbel GmbH is numbered `000001`"),
        "{message}"
    );
    assert!(sandbox.ok(&["verify", &book]).contains("healthy"));
}

#[test]
fn a_part_payment_settles_what_it_is_for_though_another_is_open_for_as_much() {
    let sandbox = Sandbox::new();
    let book = sandbox.book();
    sandbox.ok(&["import", &fixture("business.gnucash"), &book]);
    let customer = "Ostwind Möbel GmbH";
    // Two more invoices in dollars: INV-00013 for 90.00, and INV-00014 for 500.00.
    for price in ["90", "500"] {
        let line = format!("Price cards;1;{price};Income:Design");
        sandbox.ok(&[
            "invoice",
            &book,
            "--new",
            "--to",
            customer,
            "--currency",
            "USD",
            "--line",
            &line,
            "--issue",
        ]);
    }
    let pay = |amount: &str| {
        sandbox.run(&[
            "pay",
            &book,
            "--from",
            customer,
            "--amount",
            amount,
            "--account",
            "Checking",
            "--for",
            "INV-00014",
        ])
    };

    let paid = pay("90");
    assert!(
        paid.status.success(),
        "{}",
        String::from_utf8_lossy(&paid.stderr)
    );
    let said = String::from_utf8_lossy(&paid.stdout).into_owned();
    assert!(said.contains("  Settles INV-00014: 90.00 USD\n"), "{said}");
    let open = sandbox.ok(&["open-items", &book, "--contact", customer]);
    for (number, left) in [("INV-00013", " 90.00 USD"), ("INV-00014", " 410.00 USD")] {
        let item = open.lines().find(|line| line.contains(number));
        assert!(item.is_some_and(|item| item.ends_with(left)), "{open}");
    }

    // An amount that cannot be taken is said to be, and nothing is recorded.
    for (amount, wrong) in [
        ("99999999999999999999", "error[amount.overflow]"),
        ("1.234", "error[amount.too_precise]"),
    ] {
        let refused = pay(amount);
        assert!(!refused.status.success());
        let message = String::from_utf8_lossy(&refused.stderr);
        assert!(message.contains(wrong), "{message}");
    }
    assert_eq!(
        sandbox.ok(&["open-items", &book, "--contact", customer]),
        open
    );
    assert!(sandbox.ok(&["verify", &book]).contains("healthy"));
}

#[test]
fn a_rate_and_a_write_off_given_count_in_what_a_payment_settles() {
    let sandbox = Sandbox::new();
    let book = sandbox.book();
    sandbox.ok(&["import", &fixture("business.gnucash"), &book]);
    // Where differences go is said on screen only.
    let identity = grev_app::Identity {
        device_id: "a test".into(),
        actor: "owner".into(),
    };
    let details = serde_json::json!({
        "type": "setBusinessDetails", "name": "Studio (made up)", "writeOff": "Expenses:Supplies",
    });
    grev_app::App::open(Path::new(&book), identity)
        .unwrap()
        .dispatch(serde_json::from_value(details).unwrap())
        .unwrap();

    // A customer who owes 500 euros pays in dollars.
    let customer = "Ostwind Möbel GmbH";
    let pay = |amount: &str, more: &[&str]| {
        let mut arguments = vec![
            "pay",
            &book,
            "--from",
            customer,
            "--amount",
            amount,
            "--account",
            "Checking",
            "--for",
            "INV-00012",
        ];
        arguments.extend(more);
        sandbox.run(&arguments)
    };
    let settles = |amount: &str, more: &[&str]| {
        let paid = pay(amount, more);
        assert!(
            paid.status.success(),
            "{}",
            String::from_utf8_lossy(&paid.stderr)
        );
        let said = String::from_utf8_lossy(&paid.stdout).into_owned();
        line_for(&said, "Settles INV-00012:").trim().to_owned()
    };

    // On a day before the price list's first rate there is only the one given.
    let refused = pay("100", &["--date", "2025-03-01"]);
    assert!(!refused.status.success());
    let message = String::from_utf8_lossy(&refused.stderr);
    assert!(message.contains("error[invoice.rate]"), "{message}");
    assert_eq!(
        settles("100", &["--date", "2025-03-01", "--rate", "0.95"]),
        "Settles INV-00012: 95.00 EUR"
    );
    // On any other it comes before the price list's: 0.80, with the euro at 1.25.
    sandbox.ok(&["price", &book, "EUR", "2026-01-01", "1.25"]);
    let later = ["--date", "2026-01-10"];
    assert_eq!(settles("100", &later), "Settles INV-00012: 80.00 EUR");
    assert_eq!(
        settles("100", &[&later[..], &["--rate", "0.75"]].concat()),
        "Settles INV-00012: 75.00 EUR"
    );
    // What is written off settles with the money, which here is the last of it.
    assert_eq!(
        settles(
            "250",
            &[&later[..], &["--rate", "0.99", "--write-off", "2.50"]].concat()
        ),
        "Settles INV-00012: 250.00 EUR"
    );
    let open = sandbox.ok(&["open-items", &book]);
    assert!(!open.contains("Ostwind"), "{open}");

    // A rate that is none is said to be.
    let refused = sandbox.run(&[
        "pay",
        &book,
        "--from",
        customer,
        "--amount",
        "1",
        "--account",
        "Checking",
        "--rate",
        "0",
    ]);
    let message = String::from_utf8_lossy(&refused.stderr);
    assert!(message.contains("error[price.invalid]"), "{message}");
    assert!(sandbox.ok(&["verify", &book]).contains("healthy"));
}

#[test]
fn the_first_bill_and_payment_in_a_currency_say_which_account_they_make() {
    let sandbox = Sandbox::new();
    let book = sandbox.book();
    let bindery = "Rhine Bindery (made up)";
    sandbox.ok(&["new", &book, "--name", "Studio"]);
    sandbox.ok(&[
        "business",
        &book,
        "--name",
        "Harbor Lane Studio (made up)",
        "--receivable",
        "Assets:Accounts receivable",
        "--payable",
        "Liabilities:Accounts payable",
    ]);
    sandbox.ok(&[
        "contact",
        &book,
        "--add",
        bindery,
        "--roles",
        "customer,supplier",
        "--currency",
        "EUR",
    ]);

    // Entered at the rate given, since the price list has none.
    let written = sandbox.ok(&[
        "bill",
        &book,
        "--new",
        "--from",
        bindery,
        "--date",
        "2027-01-05",
        "--line",
        "Binding;1;250;Expenses:Other expenses",
    ]);
    let id = written
        .split("Its id is ")
        .nth(1)
        .and_then(|rest| rest.split(';').next())
        .unwrap_or_else(|| panic!("no id in {written}"));
    let previewed = sandbox.ok(&["bill", &book, "--preview", id, "--rate", "1.1"]);
    assert!(
        previewed.ends_with(
            "It would make the account Liabilities:Accounts payable (EUR) for what is owed in EUR.\n"
        ),
        "{previewed}"
    );
    let entered = sandbox.ok(&["bill", &book, "--enter", id, "--rate", "1.1"]);
    assert_eq!(
        line_for(&entered, "Made the account"),
        "Made the account Liabilities:Accounts payable (EUR) for what is owed in EUR."
    );

    // Money from them on account, before they are sent anything.
    let paid = |amount: &str| {
        sandbox.ok(&[
            "pay",
            &book,
            "--from",
            bindery,
            "--amount",
            amount,
            "--account",
            "Checking",
            "--date",
            "2027-01-06",
            "--rate",
            "0.9",
        ])
    };
    let first = paid("100");
    assert_eq!(
        line_for(&first, "Made the account"),
        "Made the account Assets:Accounts receivable (EUR) for what is owed in EUR."
    );
    // The next finds it there.
    let next = paid("50");
    assert!(!next.contains("Made the account"), "{next}");
    let another = sandbox.ok(&[
        "invoice",
        &book,
        "--new",
        "--to",
        bindery,
        "--date",
        "2027-01-07",
        "--line",
        "Poster;1;90;Income:Other income",
        "--rate",
        "1.1",
        "--issue",
    ]);
    assert!(another.contains("Issued `"), "{another}");
    assert!(!another.contains("Made the account"), "{another}");
    assert!(sandbox.ok(&["verify", &book]).contains("healthy"));
}

/// A German studio's work for a customer who pays in dollars, from the draft to the reports.
#[test]
fn an_invoice_in_another_currency_gives_its_vat_in_the_country_s() {
    let sandbox = Sandbox::new();
    let book = sandbox.book();
    let customer = "Kunde am Hafen GmbH (erfunden)";
    sandbox.ok(&["new", &book, "--name", "Studio", "--currency", "EUR"]);
    sandbox.ok(&[
        "business",
        &book,
        "--name",
        "Lindenhof Gestaltung GmbH (erfunden)",
        "--country",
        "DE",
        "--vat-id",
        "DE000000001",
        "--receivable",
        "Assets:Forderungen",
        "--payable",
        "Liabilities:Verbindlichkeiten",
    ]);
    sandbox.ok(&[
        "tax-pack",
        &book,
        "de",
        "--sales-account",
        "Liabilities:Umsatzsteuer",
        "--purchases-account",
        "Assets:Vorsteuer",
    ]);
    sandbox.ok(&["contact", &book, "--add", customer]);
    let written = sandbox.ok(&[
        "invoice",
        &book,
        "--new",
        "--to",
        customer,
        "--date",
        "2026-11-20",
        "--currency",
        "USD",
        "--line",
        "Gestaltung;1;1000;Income:Other income;DE19",
        "--line",
        "Porto;1;8.50;Income:Other income",
    ]);
    let id = written
        .split("Its id is ")
        .nth(1)
        .and_then(|rest| rest.split(';').next())
        .unwrap_or_else(|| panic!("no id in {written}"));

    // 19% of 1,000 dollars, at the rate given.
    let said = "VAT in EUR 175.26, at 1 USD = 0.9224 EUR";
    let previewed = sandbox.ok(&["invoice", &book, "--preview", id, "--rate", "0.9224"]);
    assert_eq!(line_for(&previewed, "VAT in"), said, "{previewed}");
    sandbox.ok(&["invoice", &book, "--issue", id, "--rate", "0.9224"]);
    let shown = sandbox.ok(&["invoice", &book, "--show", "INV-2026-0001"]);
    assert_eq!(line_for(&shown, "VAT in"), said, "{shown}");
    assert!(shown.contains("Total 1198.50 USD"), "{shown}");

    // The postage has no tax code, and the journal of that lists its part of the invoice.
    let journal = sandbox.ok(&[
        "report",
        &book,
        "invoice-journal",
        "--no-tax-code",
        "--from",
        "2026-01-01",
        "--to",
        "2026-12-31",
    ]);
    assert!(journal.contains("Under no tax code"), "{journal}");
    // That part is not taxed, so there is no tax to show.
    let heads: Vec<&str> = line_for(&journal, "Tax point")
        .split("  ")
        .map(str::trim)
        .filter(|head| !head.is_empty())
        .collect();
    assert_eq!(
        heads,
        [
            "Tax point",
            "Number",
            "What",
            "Contact",
            "Not taxed",
            "Document total"
        ],
        "{journal}"
    );
    assert!(
        journal.contains("Not taxed is the part of each document that has no tax code"),
        "{journal}"
    );
    assert!(
        line_for(&journal, "2026-11-20").contains("8.50"),
        "{journal}"
    );

    // One that repeats in francs, in which nothing has been owed, says what its first will make;
    // each left as a draft says so only when it is issued.
    let repeats = |customer: &str, more: &[&str]| {
        sandbox.ok(&["contact", &book, "--add", customer]);
        let asked = [
            "invoice",
            &book,
            "--new",
            "--to",
            customer,
            "--date",
            "2026-11-21",
            "--currency",
            "CHF",
            "--line",
            "Pflege;1;40;Income:Other income",
            "--repeat",
            "--starts",
            "2027-02-01",
        ];
        sandbox.ok(&[&asked[..], more].concat());
        sandbox.ok(&["schedules", &book, "--today", "2026-11-22"])
    };
    let makes = "The first invoice makes the account";
    let listed = repeats("Werkhaus Muster GmbH (erfunden)", &["--draft-each"]);
    assert!(!listed.contains(makes), "{listed}");
    let listed = repeats("Seeblick Verlag AG (erfunden)", &[]);
    assert_eq!(
        line_for(&listed, makes).trim_start(),
        "The first invoice makes the account Assets:Forderungen (CHF) for what is owed in CHF."
    );
    assert_eq!(listed.matches(makes).count(), 1, "{listed}");
    assert!(sandbox.ok(&["verify", &book]).contains("healthy"));
}

#[test]
fn an_issued_invoice_is_written_as_factur_x_and_xrechnung_says_what_it_still_needs() {
    let sandbox = Sandbox::new();
    let book = sandbox.book();
    let customer = "Kunde am Hafen GmbH (erfunden)";
    sandbox.ok(&["new", &book, "--name", "Studio", "--currency", "EUR"]);
    sandbox.ok(&[
        "business",
        &book,
        "--name",
        "Lindenhof Gestaltung GmbH (erfunden)",
        "--address",
        "Lindenweg 1",
        "--postcode",
        "20095",
        "--city",
        "Hamburg",
        "--country",
        "DE",
        "--email",
        "rechnung@example.com",
        "--vat-id",
        "DE000000001",
        "--iban",
        "DE36 0000 0000 0000 0000 00",
        "--language",
        "de",
        "--receivable",
        "Assets:Forderungen",
        "--payable",
        "Liabilities:Verbindlichkeiten",
    ]);
    sandbox.ok(&[
        "tax-pack",
        &book,
        "de",
        "--states",
        "DE19",
        "--sales-account",
        "Liabilities:Umsatzsteuer",
        "--purchases-account",
        "Assets:Vorsteuer",
    ]);
    sandbox.ok(&[
        "contact",
        &book,
        "--add",
        customer,
        "--address",
        "Kai 5",
        "--postcode",
        "28195",
        "--city",
        "Bremen",
        "--country",
        "DE",
        "--vat-id",
        "DE000000002",
        "--format",
        "factur-x",
    ]);
    // The customer takes Factur-X, so issuing checks it can be written first.
    sandbox.ok(&[
        "invoice",
        &book,
        "--new",
        "--to",
        customer,
        "--date",
        "2027-01-05",
        "--line",
        "Gestaltung;10;120;Income:Other income;DE19",
        "--issue",
    ]);

    let pdf = sandbox.path("rechnung.pdf");
    let said = sandbox.ok(&[
        "invoice-file",
        &book,
        "INV-2027-0001",
        "--format",
        "factur-x",
        "--out",
        &pdf,
    ]);
    assert!(
        said.contains("kept with the book as the copy sent"),
        "{said}"
    );
    let written = std::fs::read(&pdf).unwrap();
    assert!(written.starts_with(b"%PDF-"));
    let holds = |wanted: &[u8]| written.windows(wanted.len()).any(|part| part == wanted);
    assert!(holds(b"factur-x.xml"));
    assert!(holds(
        b"urn:factur-x:pdfa:CrossIndustryDocument:invoice:1p0#"
    ));

    // The same file again under Factur-X's other names, only written this time.
    for name in ["facturx", "zugferd"] {
        let again = sandbox.path(&format!("{name}.pdf"));
        let said = sandbox.ok(&[
            "invoice-file",
            &book,
            "INV-2027-0001",
            "--format",
            name,
            "--preview",
            "--out",
            &again,
        ]);
        assert!(said.contains("Nothing was recorded"), "{said}");
        assert_eq!(std::fs::read(&again).unwrap(), written);
    }

    // XRechnung needs more than this book and contact give, and says what, writing nothing.
    let xml = sandbox.path("rechnung.xml");
    let refused = sandbox.run(&[
        "invoice-file",
        &book,
        "INV-2027-0001",
        "--format",
        "xrechnung",
        "--out",
        &xml,
    ]);
    assert_eq!(refused.status.code(), Some(1));
    let message = String::from_utf8_lossy(&refused.stderr);
    assert!(message.starts_with("error[einvoice.missing]:"), "{message}");
    assert!(
        message.contains("seller_contact, seller_phone, buyer_reference, buyer_endpoint"),
        "{message}"
    );
    // An issued invoice keeps the details it went out with, so only a new one can carry them.
    assert!(
        message.contains("cancel it and issue a new one"),
        "{message}"
    );
    assert!(!std::path::Path::new(&xml).exists());
    assert!(sandbox.ok(&["verify", &book]).contains("healthy"));
}

#[test]
fn a_business_and_its_contacts_are_given_every_detail_and_keep_what_is_left_out() {
    let sandbox = Sandbox::new();
    let book = sandbox.book();
    sandbox.ok(&["new", &book, "--name", "Studio"]);
    let terms = "10th of next month";
    sandbox.ok(&["terms", &book, "--add", terms, "--day-of-next-month", "10"]);
    let changed = |arguments: &[&str]| {
        let (command, rest) = arguments.split_first().unwrap();
        sandbox.ok(&[&[*command, book.as_str()], rest].concat());
    };
    // What is shown, a detail to a line, without the room between its name and what it is.
    let shown = |arguments: &[&str]| -> Vec<String> {
        let (command, rest) = arguments.split_first().unwrap();
        sandbox
            .ok(&[&[*command, book.as_str()], rest].concat())
            .lines()
            .map(|line| line.split_whitespace().collect::<Vec<_>>().join(" "))
            .collect()
    };

    changed(&[
        "business",
        "--name",
        "Atelier Nordwind (made up)",
        "--contact",
        "Robin Vale",
        "--address",
        r"Kontorweg 12\nHinterhaus",
        "--postcode",
        "20095",
        "--city",
        "Hamburg",
        "--region",
        "HH",
        "--country",
        "DE",
        "--email",
        "rechnung@example.com",
        "--phone",
        "+49 40 0000000",
        "--website",
        "https://example.com",
        "--vat-id",
        "DE000000001",
        "--tax-number",
        "00/000/00000",
        "--registration",
        "HRB 000000, Amtsgericht Hamburg",
        "--sales-tax-permit",
        "000-000-000",
        "--iban",
        "DE36 0000 0000 0000 0000 00",
        "--bic",
        "XXXXDEXXXXX",
        "--payment-words",
        r"By bank transfer.\nPlease give the invoice's number.",
        "--terms",
        terms,
        "--receivable",
        "Assets:Accounts receivable",
        "--payable",
        "Liabilities:Accounts payable",
        "--write-off",
        "Expenses:Other expenses",
    ]);
    let mut business = vec![
        "Atelier Nordwind (made up)",
        "Kontorweg 12",
        "Hinterhaus",
        "20095 Hamburg HH DE",
        "Contact Robin Vale",
        "Email rechnung@example.com",
        "Phone +49 40 0000000",
        "Website https://example.com",
        "VAT id DE000000001",
        "Tax number 00/000/00000",
        "Registration HRB 000000, Amtsgericht Hamburg",
        "Sales tax permit 000-000-000",
        "IBAN DE36000000000000000000",
        "BIC XXXXDEXXXXX",
        "Terms 10th of next month",
        "Language en",
        "Written off Expenses:Other expenses",
        "How to pay By bank transfer.",
        "Please give the invoice's number.",
        "Receivable Assets:Accounts receivable",
        "Payable Liabilities:Accounts payable",
        "0 customer(s), 0 supplier(s), 0 employee(s), 0 tax code(s).",
    ];
    assert_eq!(shown(&["business"]), business);
    // One detail changed, or cleared, leaves the others as they were.
    changed(&["business", "--website", "https://studio.example.com"]);
    business[7] = "Website https://studio.example.com";
    changed(&["business", "--sales-tax-permit", ""]);
    business.remove(11);
    assert_eq!(shown(&["business"]), business);

    let bakery = "Harbor Lane Bakery (made up)";
    changed(&[
        "contact",
        "--add",
        bakery,
        "--roles",
        "customer,supplier",
        "--contact",
        "Kit Moreno",
        "--address",
        r"4 Harbor Lane\nUnit 2",
        "--city",
        "Seattle",
        "--region",
        "WA",
        "--postcode",
        "98101",
        "--country",
        "US",
        "--delivery-address",
        r"Dock 9\nGate C",
        "--delivery-postcode",
        "98421",
        "--delivery-city",
        "Tacoma",
        "--delivery-region",
        "WA",
        "--delivery-country",
        "US",
        "--email",
        "orders@example.com",
        "--phone",
        "+1 206 555 0100",
        "--vat-id",
        "DE000000002",
        "--tax-number",
        "00-0000000",
        "--registration",
        "UBI 000 000 000",
        "--iban",
        "DE36 0000 0000 0000 0000 00",
        "--bic",
        "XXXXDEXXXXX",
        "--terms",
        terms,
        "--prices-include-tax",
        "yes",
        "--exempt",
        "resale",
        "--certificate",
        "R-0000",
        "--exempt-until",
        "2028-12-31",
        "--income-account",
        "Income:Other income",
        "--expense-account",
        "Expenses:Other expenses",
        "--discount",
        "2.5",
        "--credit-limit",
        "5000",
        "--language",
        "en",
        "--notes",
        r"Ring first.\nClosed on Mondays.",
    ]);
    let mut contact = vec![
        bakery,
        "Customer C-0001",
        "Supplier S-0001",
        "4 Harbor Lane",
        "Unit 2",
        "98101 Seattle WA US",
        "Delivered to Dock 9",
        "Gate C",
        "98421 Tacoma WA US",
        "Contact Kit Moreno",
        "Email orders@example.com",
        "Phone +1 206 555 0100",
        "VAT id DE000000002",
        "Tax number 00-0000000",
        "Registration UBI 000 000 000",
        "IBAN DE36000000000000000000",
        "BIC XXXXDEXXXXX",
        "Terms 10th of next month",
        "Prices include tax",
        "Exempt resale",
        "Certificate R-0000",
        "Exempt until 2028-12-31",
        "Income Income:Other income",
        "Expense Expenses:Other expenses",
        "Discount 2.5",
        "Credit limit 5000.00",
        "Language en",
        "Notes Ring first.",
        "Closed on Mondays.",
    ];
    assert_eq!(shown(&["contact", "--show", bakery]), contact);
    changed(&["contact", "--edit", "C-0001", "--prices-include-tax", "no"]);
    changed(&[
        "contact",
        "--edit",
        "C-0001",
        "--delivery-address",
        "Dock 11",
    ]);
    contact.remove(18);
    contact.splice(6..8, ["Delivered to Dock 11"]);
    assert_eq!(shown(&["contact", "--show", bakery]), contact);
}
