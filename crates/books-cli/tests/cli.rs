//! The `books` command, run as a person or a script would run it.

use std::path::PathBuf;
use std::process::{Command, Output};

/// A throwaway folder for one test: a place for a book, and a place for the settings the
/// command would otherwise keep in the real user's profile.
struct Sandbox {
    dir: tempfile::TempDir,
}

impl Sandbox {
    fn new() -> Self {
        Self {
            dir: tempfile::tempdir().unwrap(),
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
        Command::new(env!("CARGO_BIN_EXE_books"))
            .args(arguments)
            .env("BOOKS_CONFIG_DIR", self.dir.path().join("settings"))
            .output()
            .unwrap()
    }

    /// Runs a command that is expected to succeed and returns what it printed.
    fn ok(&self, arguments: &[&str]) -> String {
        let output = self.run(arguments);
        assert!(
            output.status.success(),
            "`books {}` failed:\n{}",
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

#[test]
fn a_reader_that_stops_early_ends_the_command_quietly() {
    let sandbox = Sandbox::with_two_transactions();
    let book = sandbox.book();
    // The reader is gone before a word is written, as when `| head` has had all it wants.
    let unread = |arguments: &[&str]| {
        let (reader, writer) = std::io::pipe().unwrap();
        drop(reader);
        Command::new(env!("CARGO_BIN_EXE_books"))
            .args(arguments)
            .env("BOOKS_CONFIG_DIR", sandbox.path("settings"))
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
            "`books {}`: {said}",
            arguments.join(" ")
        );
        assert!(said.is_empty(), "`books {}`: {said}", arguments.join(" "));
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

    let output = Command::new(env!("CARGO_BIN_EXE_books"))
        .args(["accounts", &book])
        .env("BOOKS_CONFIG_DIR", sandbox.path("settings"))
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
        .join("../books-import/tests/fixtures")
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
        shown.contains("Kept beside it: Tax as GnuCash posted it: 1.86. Books' rules give 1.85.\n"),
        "{shown}"
    );
    assert!(shown.contains("Total 137.32 USD"), "{shown}");

    // One invoice in dollars is overdue, and one in euros, which the amount leaves out.
    let listed = sandbox.ok(&["invoices", &book]);
    assert!(
        line_for(&listed, "Owed to you")
            .contains("; overdue 174.14 on 1, not counting 1 in other currencies; "),
        "{listed}"
    );
    assert!(sandbox.ok(&["verify", &book]).contains("healthy"));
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
        .join("../books-fetch/tests/responses")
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
        "DE00 0000 0000 0000 0000 00",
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
