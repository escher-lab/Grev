//! What each statement is, as data: the files in `packs/reports/`.
//!
//! A statement is a table of accounts by period. Its file says what the figures measure (a
//! balance on a date, or what moved over some dates), which accounts each section takes and
//! how they are signed, the lines worked out rather than read from an account, the totals
//! made from sections, a figure that must come to nought, and which figures head the page.
//! A country's own layout is another file in the same shape, not code.
//!
//! A section can also take the accounts a person chooses for a role, such as where sales are
//! kept, and count only what moves in transactions that also touch the accounts of another
//! role: the tax charged on sales is what the tax accounts took in the sales' transactions.

use std::collections::HashSet;
use std::sync::LazyLock;

use books_domain::AccountKind;
use serde::Deserialize;

/// The statements Books comes with, in the order they are listed.
const PACKS: &[&str] = &[
    include_str!("../../../../packs/reports/balance-sheet.json"),
    include_str!("../../../../packs/reports/income-statement.json"),
    include_str!("../../../../packs/reports/cash-flow.json"),
    include_str!("../../../../packs/reports/trial-balance.json"),
    include_str!("../../../../packs/reports/budget.json"),
    include_str!("../../../../packs/reports/sales-tax.json"),
    include_str!("../../../../packs/reports/tax-lines.json"),
];

/// The version of the file format this build reads.
const FORMAT: u32 = 1;

static DEFINITIONS: LazyLock<Vec<Definition>> = LazyLock::new(|| {
    PACKS
        .iter()
        .map(|pack| read(pack).expect("the statements in packs/reports are checked by a test"))
        .collect()
});

/// Every statement, in the order they are listed.
pub(crate) fn definitions() -> &'static [Definition] {
    &DEFINITIONS
}

/// One statement, by its code.
pub(crate) fn definition(id: &str) -> Option<&'static Definition> {
    definitions().iter().find(|definition| definition.id == id)
}

#[derive(Clone, PartialEq, Eq, Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub(crate) struct Definition {
    pub(crate) format: u32,
    pub(crate) id: String,
    /// Where the Reports screen lists it.
    #[serde(default)]
    pub(crate) group: Group,
    pub(crate) measure: Measure,
    /// Whether closing entries count. A balance always counts them.
    #[serde(default)]
    pub(crate) closing: Closing,
    #[serde(default)]
    pub(crate) layout: Layout,
    #[serde(default)]
    pub(crate) scope: Scope,
    /// Lines worked out for the whole statement, before or after its sections.
    #[serde(default)]
    pub(crate) lines: Vec<Line>,
    pub(crate) sections: Vec<Section>,
    #[serde(default)]
    pub(crate) totals: Vec<Total>,
    /// A figure made like a total that must come to nought.
    #[serde(default)]
    pub(crate) check: Option<Total>,
    /// The sections, lines or totals whose figures head the page.
    #[serde(default)]
    pub(crate) tiles: Vec<String>,
}

/// Where the Reports screen lists a statement.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum Group {
    #[default]
    Statements,
    /// With the reconciliation report: what is filed with a bank or a tax office.
    Tax,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum Measure {
    /// Each account's balance at the end of the dates.
    Balance,
    /// What moved through each account over the dates.
    Flow,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum Closing {
    #[default]
    Include,
    Exclude,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum Layout {
    #[default]
    Tree,
    DebitCredit,
    Budget,
    /// Lines a person names, each adding up the accounts chosen for it, as a tax return asks.
    Lines,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum Scope {
    /// Every transaction.
    #[default]
    All,
    /// Only what moves money into or out of the cash accounts, by the other account.
    Cash,
}

#[derive(Clone, PartialEq, Eq, Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub(crate) struct Section {
    pub(crate) id: String,
    pub(crate) accounts: Selection,
    /// Count only what moves in transactions that also touch the accounts of this role. Such
    /// a section may take accounts another has taken.
    #[serde(default)]
    pub(crate) through: Option<Role>,
    pub(crate) sign: Sign,
    /// Lines worked out within the section, after its accounts.
    #[serde(default)]
    pub(crate) lines: Vec<Line>,
}

/// Which accounts a section takes: every condition given must hold. An account goes in the
/// first section that takes it.
#[derive(Clone, PartialEq, Eq, Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub(crate) struct Selection {
    #[serde(default)]
    pub(crate) kinds: Vec<Kind>,
    /// Account codes from one value to another, compared as text, both included.
    #[serde(default)]
    pub(crate) codes: Vec<CodeRange>,
    /// Accounts at these full paths, and every account below them.
    #[serde(default)]
    pub(crate) paths: Vec<String>,
    /// The accounts chosen for a role, and every account below them.
    #[serde(default)]
    pub(crate) role: Option<Role>,
}

/// What some accounts are for, as the person running a statement chooses them.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum Role {
    /// Where sales are kept.
    Sales,
    /// Where purchases are kept.
    Purchases,
    /// Where sales tax, VAT or GST charged and paid is kept.
    Tax,
}

#[derive(Clone, PartialEq, Eq, Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub(crate) struct CodeRange {
    pub(crate) from: String,
    pub(crate) to: String,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum Kind {
    Asset,
    Liability,
    Equity,
    Income,
    Expense,
}

impl From<Kind> for AccountKind {
    fn from(kind: Kind) -> Self {
        match kind {
            Kind::Asset => AccountKind::Asset,
            Kind::Liability => AccountKind::Liability,
            Kind::Equity => AccountKind::Equity,
            Kind::Income => AccountKind::Income,
            Kind::Expense => AccountKind::Expense,
        }
    }
}

/// How a section's figures read.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum Sign {
    /// As the ledger keeps them: debits positive.
    Debit,
    /// Turned, so that credits read positive, as income, debts and equity are read.
    Credit,
}

impl Sign {
    pub(crate) fn apply(self, ledger: i128) -> i128 {
        match self {
            Sign::Debit => ledger,
            Sign::Credit => -ledger,
        }
    }
}

#[derive(Clone, PartialEq, Eq, Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub(crate) struct Line {
    pub(crate) id: String,
    pub(crate) figure: Special,
    /// For a line of the whole statement: before its sections or after them.
    #[serde(default)]
    pub(crate) at: Place,
}

/// A figure worked out rather than read from an account. Each is as the ledger keeps it,
/// debits positive, until its section's sign turns it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum Special {
    /// Income less expenses up to the date: earnings not yet closed into equity.
    Earnings,
    /// The cash accounts' balance the day before the dates begin.
    OpeningCash,
    /// The cash accounts' balance on the last of the dates.
    ClosingCash,
    /// Gains on investments sold that no account was posted with, worked out from the lots:
    /// over the dates, or for a balance, up to its date.
    InvestmentGains,
    /// What the investments held have gained beyond what they cost, converted into the
    /// report's currency, less the gains taken when they were sold.
    UnrealizedInvestments,
    /// What money in other currencies gained or lost as rates moved, kept or spent: the
    /// accounts that hold or owe it, at the rate on the date, less what they came to as each
    /// transaction was converted on its own.
    CurrencyGains,
    /// What rates did to the cash accounts kept in other currencies over the dates.
    ExchangeEffect,
}

impl Special {
    /// Whether the line shows only where it has something, being about investments or other
    /// currencies a book may not hold.
    pub(crate) fn only_when_some(self) -> bool {
        matches!(
            self,
            Special::InvestmentGains
                | Special::UnrealizedInvestments
                | Special::CurrencyGains
                | Special::ExchangeEffect
        )
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum Place {
    Start,
    #[default]
    End,
}

/// A figure made from sections, lines and earlier totals, as each reads.
#[derive(Clone, PartialEq, Eq, Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub(crate) struct Total {
    pub(crate) id: String,
    #[serde(default)]
    pub(crate) add: Vec<String>,
    #[serde(default)]
    pub(crate) subtract: Vec<String>,
}

/// Reads one statement's file and checks that everything it names is there.
fn read(text: &str) -> Result<Definition, String> {
    let definition: Definition = serde_json::from_str(text).map_err(|error| error.to_string())?;
    let id = &definition.id;
    if definition.format != FORMAT {
        return Err(format!(
            "{id}: format {} is not {FORMAT}",
            definition.format
        ));
    }
    if definition.sections.is_empty() {
        return Err(format!("{id}: a statement needs a section"));
    }
    let mut names: HashSet<String> = HashSet::new();
    let name = |names: &mut HashSet<String>, new: &str| -> Result<(), String> {
        if names.insert(new.to_owned()) {
            Ok(())
        } else {
            Err(format!("{id}: `{new}` is named twice"))
        }
    };
    for line in &definition.lines {
        name(&mut names, &line.id)?;
    }
    for section in &definition.sections {
        name(&mut names, &section.id)?;
        for line in &section.lines {
            name(&mut names, &line.id)?;
        }
    }
    for total in definition.totals.iter().chain(&definition.check) {
        for part in total.add.iter().chain(&total.subtract) {
            if !names.contains(part) {
                return Err(format!(
                    "{id}: `{}` adds up `{part}`, which nothing before it names",
                    total.id
                ));
            }
        }
        name(&mut names, &total.id)?;
    }
    if definition.layout == Layout::DebitCredit {
        names.extend(["debits".to_owned(), "credits".to_owned()]);
    }
    for tile in &definition.tiles {
        if !names.contains(tile) {
            return Err(format!("{id}: the tile `{tile}` names nothing"));
        }
    }
    if definition.measure == Measure::Balance && definition.closing == Closing::Exclude {
        return Err(format!("{id}: a balance counts closing entries"));
    }
    Ok(definition)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_statement_reads_and_names_only_what_it_has() {
        for pack in PACKS {
            let definition = read(pack).unwrap_or_else(|error| panic!("{error}"));
            assert!(!definition.id.is_empty());
        }
        let ids: Vec<&str> = definitions().iter().map(|d| d.id.as_str()).collect();
        assert_eq!(
            ids,
            [
                "balance-sheet",
                "income-statement",
                "cash-flow",
                "trial-balance",
                "budget",
                "sales-tax",
                "tax-lines"
            ]
        );
    }

    #[test]
    fn a_statement_that_names_what_it_lacks_is_refused() {
        let wrong = r#"{"format": 1, "id": "x", "measure": "flow",
            "sections": [{"id": "a", "accounts": {"kinds": ["income"]}, "sign": "credit"}],
            "totals": [{"id": "t", "add": ["b"]}]}"#;
        assert!(read(wrong).unwrap_err().contains("`b`"));
        let twice = r#"{"format": 1, "id": "x", "measure": "flow",
            "sections": [{"id": "a", "accounts": {}, "sign": "credit"},
                         {"id": "a", "accounts": {}, "sign": "debit"}]}"#;
        assert!(read(twice).unwrap_err().contains("twice"));
        let later = r#"{"format": 2, "id": "x", "measure": "flow", "sections": []}"#;
        assert!(read(later).unwrap_err().contains("format 2"));
    }
}
