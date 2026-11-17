//! The `books` command: the engine's commands and queries, from a terminal.
//!
//! It holds no accounting rules of its own. Every subcommand builds a command or a query,
//! hands it to the application service, and prints what comes back, as text for a person
//! or, with `--json`, exactly as the engine returned it.

use std::fmt::Write as _;
use std::io;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use books_app::api::{
    AccountKind, AccountsView, BookView, ChangeKind, Command, CommandResult, CreateAccount,
    HistoryView, ImportReport, NewSplit, OtherSide, Outcome, PostTransaction, ReconcileState,
    RegisterQuery, RegisterView, VerifyView,
};
use books_app::{App, AppError, Identity, NewBook, SampleSpec, typescript_bindings};
use books_domain::ErrorCode;
use clap::{Parser, Subcommand, ValueEnum};
use serde::Serialize;

#[cfg(feature = "dev-server")]
mod serve;

#[derive(Parser)]
#[command(
    name = "books",
    version,
    about = "Keep and inspect a book from the command line."
)]
struct Cli {
    /// Print results as JSON, exactly as the engine returns them.
    #[arg(long, global = true)]
    json: bool,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Create a new book in a folder.
    New {
        /// The folder to create the book in. It is made if it does not exist.
        dir: PathBuf,
        /// The book's name. Defaults to the folder's name.
        #[arg(long)]
        name: Option<String>,
        /// The ISO code of the currency the book is kept in.
        #[arg(long, default_value = "USD")]
        currency: String,
        /// Start with no accounts instead of the starter chart.
        #[arg(long)]
        empty: bool,
    },
    /// Show the book's name, currency and size.
    Info { dir: PathBuf },
    /// Show the chart of accounts with balances.
    Accounts { dir: PathBuf },
    /// Add an account.
    AddAccount {
        dir: PathBuf,
        name: String,
        /// The parent account, as a path such as `Assets` or `Expenses:Home`.
        #[arg(long)]
        parent: Option<String>,
        /// Required at the top level. Otherwise taken from the parent.
        #[arg(long, value_enum)]
        kind: Option<KindArgument>,
        /// The code of the commodity the account holds, such as EUR.
        #[arg(long)]
        commodity: Option<String>,
        /// A reference number, as in a numbered chart of accounts.
        #[arg(long)]
        code: Option<String>,
        /// Make it a group that cannot be posted to.
        #[arg(long)]
        placeholder: bool,
    },
    /// Post a transaction.
    Post {
        dir: PathBuf,
        /// The posting date, as YYYY-MM-DD. Defaults to today.
        #[arg(long)]
        date: Option<String>,
        #[arg(long, short)]
        description: String,
        /// A cheque number or other short reference.
        #[arg(long)]
        number: Option<String>,
        /// The currency the transaction balances in. Defaults to the book's.
        #[arg(long)]
        currency: Option<String>,
        /// One side of the transaction. Positive is a debit, negative a credit. Give the
        /// value after `@` when the account holds another commodity:
        /// `--split "Brokerage=10@1500.00"`.
        #[arg(long = "split", short = 's', required = true, value_name = "ACCOUNT=QUANTITY[@VALUE]", value_parser = parse_split)]
        splits: Vec<NewSplit>,
    },
    /// Reverse the latest action.
    Undo { dir: PathBuf },
    /// Reverse the latest undo.
    Redo { dir: PathBuf },
    /// List what has been done to the book, newest first.
    History {
        dir: PathBuf,
        #[arg(long, default_value_t = 20)]
        limit: u32,
    },
    /// Check the book for damage. Exits with status 2 if any is found.
    Verify { dir: PathBuf },
    /// Make a new book from a GnuCash file. The GnuCash file is only read.
    Import {
        /// The GnuCash file: XML, compressed XML or SQLite.
        file: PathBuf,
        /// The folder to create the new book in.
        dir: PathBuf,
    },
    /// Make a book of made-up household transactions, every one through Assets:Checking,
    /// for measuring speed and for showing the app. The same seed makes the same book.
    Sample {
        /// The folder to create the new book in.
        dir: PathBuf,
        /// How many transactions to make.
        #[arg(long, default_value_t = 100_000)]
        transactions: u32,
        #[arg(long, default_value_t = 1)]
        seed: u64,
    },
    /// List an account's transactions with the balance after each.
    Register {
        dir: PathBuf,
        /// The account, as a path such as `Assets:Checking`, or the end of one.
        account: String,
        /// Which transactions to list: words, and `account:`, `amount>`, `from:`, `to:`
        /// and `state:` terms.
        #[arg(long, default_value = "")]
        filter: String,
        /// The most rows to show, the latest last.
        #[arg(long, default_value_t = 50)]
        limit: u32,
    },
    /// Write the TypeScript definitions of the engine's commands and queries.
    Bindings {
        /// The file to write. Prints to the terminal if left out.
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Serve a book to the interface over a local port. For development and tests only.
    #[cfg(feature = "dev-server")]
    Serve {
        dir: PathBuf,
        #[arg(long, default_value_t = 4319)]
        port: u16,
    },
}

#[derive(Clone, Copy, ValueEnum)]
enum KindArgument {
    Asset,
    Liability,
    Equity,
    Income,
    Expense,
}

impl From<KindArgument> for AccountKind {
    fn from(kind: KindArgument) -> Self {
        match kind {
            KindArgument::Asset => AccountKind::Asset,
            KindArgument::Liability => AccountKind::Liability,
            KindArgument::Equity => AccountKind::Equity,
            KindArgument::Income => AccountKind::Income,
            KindArgument::Expense => AccountKind::Expense,
        }
    }
}

/// Reads `ACCOUNT=QUANTITY` or `ACCOUNT=QUANTITY@VALUE`.
fn parse_split(text: &str) -> Result<NewSplit, String> {
    let (account, amounts) = text
        .rsplit_once('=')
        .ok_or("write a split as ACCOUNT=QUANTITY, such as Groceries=54.20")?;
    let (quantity, value) = match amounts.split_once('@') {
        Some((quantity, value)) => (quantity, Some(value)),
        None => (amounts, None),
    };
    let (account, quantity) = (account.trim(), quantity.trim());
    if account.is_empty() || quantity.is_empty() {
        return Err("a split needs both an account and a quantity".into());
    }
    Ok(NewSplit {
        id: None,
        account: account.to_owned(),
        quantity: quantity.to_owned(),
        value: value.map(|value| value.trim().to_owned()),
        memo: None,
        action: None,
    })
}

/// Why a command did not succeed.
enum Failure {
    /// The engine refused the request.
    Engine(AppError),
    /// A file or folder could not be used.
    Io { what: String, source: io::Error },
}

impl From<AppError> for Failure {
    fn from(error: AppError) -> Self {
        Failure::Engine(error)
    }
}

impl Failure {
    fn io(what: impl Into<String>) -> impl FnOnce(io::Error) -> Failure {
        let what = what.into();
        move |source| Failure::Io { what, source }
    }

    fn report(&self, json: bool) {
        let (code, message) = match self {
            Failure::Engine(error) => (error.code(), error.to_string()),
            Failure::Io { what, source } => ("cli.io", format!("{what}: {source}")),
        };
        if json {
            let body = serde_json::json!({ "error": { "code": code, "message": message } });
            eprintln!("{body:#}");
        } else {
            eprintln!("error[{code}]: {message}");
        }
    }
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(&cli) {
        Ok(code) => code,
        Err(failure) => {
            failure.report(cli.json);
            ExitCode::FAILURE
        }
    }
}

fn run(cli: &Cli) -> Result<ExitCode, Failure> {
    let json = cli.json;
    match &cli.command {
        Commands::New {
            dir,
            name,
            currency,
            empty,
        } => {
            let name = name.clone().unwrap_or_else(|| folder_name(dir));
            let book = NewBook {
                name,
                currency: currency.clone(),
                starter_accounts: !*empty,
            };
            let app = App::create(dir, &book, identity()?)?;
            let info = app.book_view()?;
            print(json, &info, || {
                format!(
                    "Created the book `{}` in {} ({}, {} accounts).\n",
                    info.name,
                    dir.display(),
                    info.base_currency.code,
                    info.account_count
                )
            });
        }
        Commands::Info { dir } => {
            let info = open(dir)?.book_view()?;
            print(json, &info, || render_info(&info));
        }
        Commands::Accounts { dir } => {
            let view = open(dir)?.accounts_view()?;
            print(json, &view, || render_accounts(&view));
        }
        Commands::AddAccount {
            dir,
            name,
            parent,
            kind,
            commodity,
            code,
            placeholder,
        } => {
            let command = Command::CreateAccount(CreateAccount {
                name: name.clone(),
                parent: parent.clone(),
                kind: kind.map(AccountKind::from),
                commodity: commodity.clone(),
                code: code.clone(),
                placeholder: *placeholder,
            });
            let outcome = open(dir)?.dispatch(command)?;
            print(json, &outcome, || render_outcome(&outcome));
        }
        Commands::Post {
            dir,
            date,
            description,
            number,
            currency,
            splits,
        } => {
            // Today, by this machine's own calendar and time zone.
            let date = date
                .clone()
                .unwrap_or_else(|| jiff::ZonedDateTime::now().date().to_string());
            let command = Command::PostTransaction(PostTransaction {
                date,
                description: description.clone(),
                number: number.clone(),
                currency: currency.clone(),
                notes: None,
                splits: splits.clone(),
            });
            let outcome = open(dir)?.dispatch(command)?;
            print(json, &outcome, || render_outcome(&outcome));
        }
        Commands::Undo { dir } => {
            let outcome = open(dir)?.dispatch(Command::Undo)?;
            print(json, &outcome, || render_outcome(&outcome));
        }
        Commands::Redo { dir } => {
            let outcome = open(dir)?.dispatch(Command::Redo)?;
            print(json, &outcome, || render_outcome(&outcome));
        }
        Commands::History { dir, limit } => {
            let history = open(dir)?.history_view(*limit)?;
            print(json, &history, || render_history(&history));
        }
        Commands::Verify { dir } => {
            let report = open(dir)?.verify_view()?;
            print(json, &report, || render_verify(&report));
            if !report.healthy {
                return Ok(ExitCode::from(2));
            }
        }
        Commands::Import { file, dir } => {
            let (_app, report) = App::import_gnucash(dir, file, identity()?)?;
            print(json, &report, || render_import(&report, dir));
        }
        Commands::Sample {
            dir,
            transactions,
            seed,
        } => {
            let spec = SampleSpec {
                transactions: *transactions,
                seed: *seed,
                until: jiff::ZonedDateTime::now().date(),
            };
            let started = std::time::Instant::now();
            App::create_sample(dir, &spec, identity()?)?;
            let report = SampleReport {
                transactions: *transactions,
                account: "Assets:Checking",
                seconds: started.elapsed().as_secs_f64(),
            };
            print(json, &report, || {
                format!(
                    "Made a sample book in {} with {} transactions, every one through {}, in {:.1} s.\n",
                    dir.display(),
                    report.transactions,
                    report.account,
                    report.seconds
                )
            });
        }
        Commands::Register {
            dir,
            account,
            filter,
            limit,
        } => {
            let app = open(dir)?;
            let query = |offset| RegisterQuery {
                account: account.clone(),
                filter: filter.clone(),
                offset,
                limit: *limit,
            };
            // The latest rows: find how many there are, then read the last of them.
            let count = app.register_view(&query(0))?.match_count;
            let view = app.register_view(&query(count.saturating_sub(*limit)))?;
            print(json, &view, || render_register(&view));
        }
        Commands::Bindings { out } => match out {
            Some(file) => {
                if let Some(parent) = file
                    .parent()
                    .filter(|parent| !parent.as_os_str().is_empty())
                {
                    std::fs::create_dir_all(parent).map_err(Failure::io(format!(
                        "could not create {}",
                        parent.display()
                    )))?;
                }
                std::fs::write(file, typescript_bindings())
                    .map_err(Failure::io(format!("could not write {}", file.display())))?;
                println!("Wrote {}.", file.display());
            }
            None => print!("{}", typescript_bindings()),
        },
        #[cfg(feature = "dev-server")]
        Commands::Serve { dir, port } => {
            serve::serve(open(dir)?, *port)
                .map_err(Failure::io(format!("could not serve on port {port}")))?;
        }
    }
    Ok(ExitCode::SUCCESS)
}

fn identity() -> Result<Identity, Failure> {
    Identity::for_this_device().map_err(Failure::io("could not read this installation's settings"))
}

fn open(dir: &Path) -> Result<App, Failure> {
    Ok(App::open(dir, identity()?)?)
}

fn folder_name(dir: &Path) -> String {
    dir.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "Books".to_owned())
}

/// Prints a result as JSON, or as the text `render` produces.
fn print<T: Serialize>(json: bool, value: &T, render: impl FnOnce() -> String) {
    if json {
        match serde_json::to_string_pretty(value) {
            Ok(text) => println!("{text}"),
            Err(error) => eprintln!("error[cli.json]: {error}"),
        }
    } else {
        print!("{}", render());
    }
}

// ---------------------------------------------------------------------------------------
// Text for people
// ---------------------------------------------------------------------------------------

/// The engine names actions by code. These are the words for them at a terminal.
/// What `books sample` made, for `--json`.
#[derive(Serialize)]
struct SampleReport {
    transactions: u32,
    account: &'static str,
    seconds: f64,
}

fn describe(command: &str) -> &str {
    match command {
        "book.create" => "Create book",
        "book.import" => "Import",
        "book.sample" => "Add made-up transactions",
        "account.create" => "Add account",
        "transaction.post" => "Post transaction",
        "transaction.edit" => "Change transaction",
        "transaction.delete" => "Delete transaction",
        "transaction.clear" => "Mark cleared",
        "transaction.unclear" => "Mark not cleared",
        other => other,
    }
}

fn render_info(info: &BookView) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "Name          {}", info.name);
    let _ = writeln!(
        out,
        "Currency      {} ({})",
        info.base_currency.code, info.base_currency.name
    );
    let _ = writeln!(out, "Accounts      {}", info.account_count);
    let _ = writeln!(out, "Transactions  {}", info.transaction_count);
    if let Some(path) = &info.path {
        let _ = writeln!(out, "Folder        {path}");
    }
    let _ = writeln!(out, "Created       {}", moment(&info.created_at));
    out
}

fn render_accounts(view: &AccountsView) -> String {
    let rows: Vec<(String, String)> = view
        .accounts
        .iter()
        .filter(|account| !account.hidden)
        .map(|account| {
            let name = format!("{}{}", "  ".repeat(account.depth as usize), account.name);
            // A group shows its total; an account with nothing under it shows its balance.
            let figure = match (&account.total, account.has_children) {
                (Some(total), true) => format!("{total} {}", account.commodity.code),
                (None, true) => "mixed currencies".to_owned(),
                (_, false) => format!("{} {}", account.balance, account.commodity.code),
            };
            (name, figure)
        })
        .collect();

    let code = &view.base_currency.code;
    let totals = [
        ("Assets", format!("{} {code}", view.totals.assets)),
        ("Liabilities", format!("{} {code}", view.totals.liabilities)),
        ("Net worth", format!("{} {code}", view.totals.net_worth)),
    ];

    let name_width = widest(
        rows.iter()
            .map(|row| row.0.as_str())
            .chain(["Account", "Liabilities"]),
    );
    let figure_width = widest(
        rows.iter()
            .map(|row| row.1.as_str())
            .chain(totals.iter().map(|total| total.1.as_str()))
            .chain(["Balance"]),
    );

    let mut out = String::new();
    let _ = writeln!(
        out,
        "{:<name_width$}  {:>figure_width$}",
        "Account", "Balance"
    );
    for (name, figure) in &rows {
        let _ = writeln!(out, "{name:<name_width$}  {figure:>figure_width$}");
    }
    let _ = writeln!(out);
    for (label, figure) in &totals {
        let _ = writeln!(out, "{label:<name_width$}  {figure:>figure_width$}");
    }
    if view.totals.accounts_left_out > 0 {
        let _ = writeln!(
            out,
            "\n{} account(s) in other currencies are left out of these totals.",
            view.totals.accounts_left_out
        );
    }
    out
}

fn render_outcome(outcome: &Outcome) -> String {
    let detail = outcome
        .change_set
        .as_ref()
        .map(|set| set.detail.as_str())
        .unwrap_or_default();
    match &outcome.result {
        CommandResult::AccountCreated(_) => format!("Added the account `{detail}`.\n"),
        CommandResult::TransactionPosted(_) => format!("Posted `{detail}`.\n"),
        CommandResult::TransactionEdited(_) => format!("Changed `{detail}`.\n"),
        CommandResult::TransactionDeleted(_) => format!("Deleted `{detail}`.\n"),
        CommandResult::ClearedChanged(_) => format!("Marked `{detail}`.\n"),
        CommandResult::Undone(action) => {
            format!(
                "Undone: {} `{}`.\n",
                describe(&action.command),
                action.detail
            )
        }
        CommandResult::Redone(action) => {
            format!(
                "Redone: {} `{}`.\n",
                describe(&action.command),
                action.detail
            )
        }
        CommandResult::NothingToUndo => "There is nothing to undo.\n".to_owned(),
        CommandResult::NothingToRedo => "There is nothing to redo.\n".to_owned(),
    }
}

fn render_history(history: &HistoryView) -> String {
    let mut out = String::new();
    for entry in &history.entries {
        let set = &entry.change_set;
        let prefix = match set.kind {
            ChangeKind::Do => "",
            ChangeKind::Undo => "Undo: ",
            ChangeKind::Redo => "Redo: ",
        };
        let state = match (entry.reverted, set.kind) {
            (false, _) => "",
            (true, ChangeKind::Undo) => "  (redone)",
            (true, _) => "  (undone)",
        };
        let _ = writeln!(
            out,
            "{:>4}  {}  {prefix}{} `{}`{state}",
            set.seq,
            moment(&set.at),
            describe(&set.command),
            set.detail
        );
    }
    if out.is_empty() {
        out.push_str("Nothing has been recorded yet.\n");
    }
    out
}

fn render_import(report: &ImportReport, dir: &Path) -> String {
    let mut out = format!(
        "Imported {} into {}: {} accounts, {} transactions, {} splits, {} commodities.\n",
        report.source,
        dir.display(),
        report.accounts,
        report.transactions,
        report.splits,
        report.commodities
    );
    let _ = writeln!(
        out,
        "All {} accounts hold exactly the balances the file gives them.",
        report.balances_checked
    );
    if !report.notes.is_empty() {
        let _ = writeln!(out, "\nAdjusted or left behind:");
        let width = widest(
            report
                .notes
                .iter()
                .map(|note| note.count.to_string())
                .collect::<Vec<_>>()
                .iter()
                .map(String::as_str),
        );
        for note in &report.notes {
            let detail = if note.detail.is_empty() {
                String::new()
            } else {
                format!(" ({})", note.detail)
            };
            let _ = writeln!(
                out,
                "  {:>width$}  {}{detail}",
                note.count,
                describe_note(&note.code)
            );
        }
    }
    out
}

/// What each import note means, at a terminal.
fn describe_note(code: &str) -> &str {
    match code {
        "import.prices" => "prices, not imported yet",
        "import.scheduled" => "scheduled transactions, not imported yet",
        "import.templates" => "templates of scheduled transactions, not imported yet",
        "import.budgets" => "budgets, not imported yet",
        "import.lots" => "lots, not imported yet; gains will be worked out from trades",
        "import.business" => "business records, not imported yet",
        "import.other" => "other records, not imported",
        "import.voided" => "voided transactions, kept with zero amounts as GnuCash keeps them",
        "import.imbalance" => "transactions that did not balance, balanced into Imbalance accounts",
        "import.quantity_aligned" => "quantities set to their value, as GnuCash does on loading",
        "import.renamed_account" => "accounts renamed, for a `:` or a name shared with a sibling",
        "import.commodity_renamed" => "commodity symbols changed to be usable",
        "import.orphan_account" => "accounts whose parent was missing, placed at the top",
        "import.placeholder_cleared" => "placeholder accounts with postings, made postable",
        "import.unusual_nesting" => "accounts nested under a different kind of account",
        "import.extra_precision" => "commodities given more decimal places, to keep amounts exact",
        "import.unknown_account" => "transactions skipped: a split's account is not in the file",
        "import.inexact_amount" => "transactions skipped: an amount cannot be written exactly",
        "import.missing_currency" => "transactions skipped: no currency",
        "import.bad_date" => "transactions skipped: no readable date",
        "import.no_splits" => "transactions skipped: no splits",
        "import.opposite_signs" => "transactions skipped: a value and quantity with opposite signs",
        "import.account_without_commodity" => {
            "accounts with no commodity, given the book's currency"
        }
        "import.unknown_account_type" => {
            "accounts of a type this version does not know, made assets"
        }
        "import.new_ids" => "records given new ids, because theirs could not be used",
        other => other,
    }
}

fn render_register(view: &RegisterView) -> String {
    let code = &view.account.commodity.code;
    let mut out = format!(
        "{} ({})  {} of {} transactions\n\n",
        view.account.path, code, view.match_count, view.total_count
    );
    if !view.ignored.is_empty() {
        let _ = writeln!(
            out,
            "Not understood, so left out: {}\n",
            view.ignored.join(", ")
        );
    }
    let rows: Vec<[String; 6]> = view
        .rows
        .iter()
        .map(|row| {
            let other = match &row.other {
                OtherSide::Account(other) => other.path.clone(),
                OtherSide::Split(split) => format!("Split across {} accounts", split.count),
                OtherSide::None => String::new(),
            };
            let state = match row.state {
                ReconcileState::Unreconciled => "",
                ReconcileState::Cleared => "c",
                ReconcileState::Reconciled => "R",
            };
            [
                row.date.clone(),
                row.description.clone(),
                other,
                state.to_owned(),
                row.amount.clone(),
                row.balance.clone(),
            ]
        })
        .collect();
    let width = |column: usize, title: &str| {
        widest(rows.iter().map(|row| row[column].as_str()).chain([title]))
    };
    let widths = [
        width(0, "Date"),
        width(1, "Description"),
        width(2, "Account"),
        1,
        width(4, "Amount"),
        width(5, "Balance"),
    ];
    let _ = writeln!(
        out,
        "{:<w0$}  {:<w1$}  {:<w2$}  {:<1}  {:>w4$}  {:>w5$}",
        "Date",
        "Description",
        "Account",
        "",
        "Amount",
        "Balance",
        w0 = widths[0],
        w1 = widths[1],
        w2 = widths[2],
        w4 = widths[4],
        w5 = widths[5]
    );
    for row in &rows {
        let _ = writeln!(
            out,
            "{:<w0$}  {:<w1$}  {:<w2$}  {:<1}  {:>w4$}  {:>w5$}",
            row[0],
            row[1],
            row[2],
            row[3],
            row[4],
            row[5],
            w0 = widths[0],
            w1 = widths[1],
            w2 = widths[2],
            w4 = widths[4],
            w5 = widths[5]
        );
    }
    let _ = writeln!(
        out,
        "\nBalance {} {code}   Cleared {} {code}   Reconciled {} {code}",
        view.balance, view.cleared, view.reconciled
    );
    out
}

fn render_verify(report: &VerifyView) -> String {
    if report.healthy {
        return "The book is healthy: the file is sound, every transaction balances, and the history is intact.\n"
            .to_owned();
    }
    let mut out = format!("Found {} problem(s):\n", report.problems.len());
    for problem in &report.problems {
        let _ = writeln!(out, "  [{}] {}", problem.code, problem.message);
    }
    out
}

/// The length in characters of the longest of some texts.
fn widest<'a>(texts: impl IntoIterator<Item = &'a str>) -> usize {
    texts
        .into_iter()
        .map(|text| text.chars().count())
        .max()
        .unwrap_or(0)
}

/// An RFC 3339 timestamp cut to the second, for a terminal.
fn moment(timestamp: &str) -> String {
    let second: String = timestamp.chars().take(19).collect();
    format!("{} UTC", second.replace('T', " "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_split_is_an_account_and_a_quantity_with_an_optional_value() {
        let plain = parse_split("Expenses:Groceries=54.20").unwrap();
        assert_eq!(
            (plain.account.as_str(), plain.quantity.as_str(), plain.value),
            ("Expenses:Groceries", "54.20", None)
        );

        let credit = parse_split(" Checking = -54.20 ").unwrap();
        assert_eq!(
            (credit.account.as_str(), credit.quantity.as_str()),
            ("Checking", "-54.20")
        );

        let priced = parse_split("Brokerage=10@1500.00").unwrap();
        assert_eq!(
            (priced.quantity.as_str(), priced.value.as_deref()),
            ("10", Some("1500.00"))
        );
    }

    #[test]
    fn a_split_without_both_parts_is_refused() {
        for text in ["Groceries", "=54.20", "Groceries=", "   =  "] {
            assert!(parse_split(text).is_err(), "{text:?}");
        }
    }

    #[test]
    fn a_timestamp_is_shown_to_the_second() {
        assert_eq!(
            moment("2026-11-16T10:01:22.123456789Z"),
            "2026-11-16 10:01:22 UTC"
        );
    }

    #[test]
    fn the_command_line_definition_is_consistent() {
        use clap::CommandFactory;
        Cli::command().debug_assert();
    }
}
