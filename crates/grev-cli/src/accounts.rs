//! Accounts at a terminal: the chart, and adding, changing, moving, closing and deleting one.

use std::fmt::Write as _;
use std::path::Path;

use clap::ValueEnum;
use grev_app::api::{
    AccountKind, AccountNamed, AccountsView, Command, CreateAccount, EditAccount, MoveAccount,
    OpeningBalance,
};

use crate::{Failure, open, print, render_outcome, widest};

#[derive(Clone, Copy, ValueEnum)]
pub(crate) enum KindArgument {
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

/// What `grev add-account` was given.
#[derive(clap::Args)]
pub(crate) struct AddArguments {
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
    /// A line about what it is for.
    #[arg(long)]
    description: Option<String>,
    #[arg(long)]
    notes: Option<String>,
    /// Its place among the accounts beside it, closed ones counted too, from 1. Last if left
    /// out.
    #[arg(long, value_parser = clap::value_parser!(u32).range(1..))]
    place: Option<u32>,
    /// What it holds or owes already, entered against the account opening balances come from.
    #[arg(long, value_name = "AMOUNT", allow_hyphen_values = true)]
    opening: Option<String>,
    /// The day it stood at that, as YYYY-MM-DD. Defaults to today.
    #[arg(long, requires = "opening")]
    opening_date: Option<String>,
    /// What one unit of the account's currency was worth that day in the book's, where they
    /// differ. The book's own rate if left out.
    #[arg(long, requires = "opening")]
    rate: Option<String>,
}

/// What `grev edit-account` was given; anything left out stays as it is.
#[derive(clap::Args)]
#[group(required = true, multiple = true)]
pub(crate) struct EditArguments {
    #[arg(long)]
    name: Option<String>,
    /// A reference number, as in a numbered chart of accounts. Empty takes it off.
    #[arg(long)]
    code: Option<String>,
    /// A line about what it is for. Empty takes it off.
    #[arg(long)]
    description: Option<String>,
    /// Empty takes them off.
    #[arg(long)]
    notes: Option<String>,
    /// Whether it is a group that cannot be posted to: yes or no.
    #[arg(long, value_parser = crate::invest::yes)]
    placeholder: Option<bool>,
    /// Its type, which can change only while nothing uses it.
    #[arg(long, value_enum)]
    kind: Option<KindArgument>,
    /// The code of the commodity it holds, which can change only while nothing uses it.
    #[arg(long)]
    commodity: Option<String>,
}

/// Where `grev move-account` is to put an account.
#[derive(clap::Args)]
#[group(required = true, multiple = true)]
pub(crate) struct MoveArguments {
    /// The account to put it in, as a path.
    #[arg(long)]
    into: Option<String>,
    /// Put it at the top, in no other account.
    #[arg(long, conflicts_with = "into")]
    top: bool,
    /// Its place among the accounts beside it, closed ones counted too, from 1. Where it is, or
    /// last in another account, if left out.
    #[arg(long, value_parser = clap::value_parser!(u32).range(1..))]
    place: Option<u32>,
}

/// People count places from 1, and the engine from 0.
fn position(place: Option<u32>) -> Option<u32> {
    place.map(|place| place.saturating_sub(1))
}

/// Shows the chart of accounts, with those that are closed too where they are asked for.
pub(crate) fn accounts(dir: &Path, json: bool, closed: bool) -> Result<(), Failure> {
    let view = open(dir)?.accounts_view()?;
    print(json, &view, || render(&view, closed));
    Ok(())
}

pub(crate) fn add(dir: &Path, json: bool, given: &AddArguments) -> Result<(), Failure> {
    let opening = given.opening.as_ref().map(|amount| OpeningBalance {
        amount: amount.clone(),
        // Today, by this machine's own calendar and time zone.
        date: given
            .opening_date
            .clone()
            .unwrap_or_else(|| jiff::ZonedDateTime::now().date().to_string()),
        rate: given.rate.clone(),
    });
    tell(
        dir,
        json,
        Command::CreateAccount(CreateAccount {
            name: given.name.clone(),
            parent: given.parent.clone(),
            kind: given.kind.map(AccountKind::from),
            commodity: given.commodity.clone(),
            code: given.code.clone(),
            placeholder: given.placeholder,
            description: given.description.clone(),
            notes: given.notes.clone(),
            position: position(given.place),
            opening,
        }),
    )
}

pub(crate) fn edit(
    dir: &Path,
    json: bool,
    account: &str,
    given: &EditArguments,
) -> Result<(), Failure> {
    tell(
        dir,
        json,
        Command::EditAccount(EditAccount {
            account: account.to_owned(),
            name: given.name.clone(),
            code: given.code.clone(),
            description: given.description.clone(),
            notes: given.notes.clone(),
            placeholder: given.placeholder,
            kind: given.kind.map(AccountKind::from),
            commodity: given.commodity.clone(),
            ..EditAccount::default()
        }),
    )
}

pub(crate) fn move_to(
    dir: &Path,
    json: bool,
    account: &str,
    given: &MoveArguments,
) -> Result<(), Failure> {
    tell(
        dir,
        json,
        Command::MoveAccount(MoveAccount {
            account: account.to_owned(),
            parent: if given.top {
                Some(String::new())
            } else {
                given.into.clone()
            },
            position: position(given.place),
        }),
    )
}

/// Closes, reopens or deletes an account.
pub(crate) fn act(
    dir: &Path,
    json: bool,
    account: &str,
    command: fn(AccountNamed) -> Command,
) -> Result<(), Failure> {
    let account = account.to_owned();
    tell(dir, json, command(AccountNamed { account }))
}

fn tell(dir: &Path, json: bool, command: Command) -> Result<(), Failure> {
    let outcome = open(dir)?.dispatch(command)?;
    print(json, &outcome, || render_outcome(&outcome));
    Ok(())
}

fn render(view: &AccountsView, closed: bool) -> String {
    let rows: Vec<(String, String)> = view
        .accounts
        .iter()
        .filter(|account| closed || account.listed)
        .map(|account| {
            let name = format!(
                "{}{}{}",
                "  ".repeat(account.depth as usize),
                account.name,
                if account.hidden { " (closed)" } else { "" }
            );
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
    let left_out = view.accounts.len() - rows.len();
    if left_out > 0 {
        let _ = writeln!(
            out,
            "\n{left_out} closed account(s) are not shown; --closed shows them."
        );
    }
    out
}
