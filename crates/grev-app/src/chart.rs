//! The charts of accounts a new book can start with, as data: the files in `packs/accounts/`.
//!
//! Each is a small chart, enough to make a new book usable, which the person then makes their
//! own. An account is of its parent's type unless it says otherwise. One can be marked with what
//! it is for, so that what looks for it finds it under any name: where opening balances come from,
//! and what customers owe and suppliers are owed. A country's own chart is another file in the
//! same shape, not code.

use std::collections::HashSet;
use std::sync::LazyLock;

use grev_domain::{Account, AccountId, AccountKind, CommodityId};
use serde::Deserialize;

use crate::account_changes::OPENING_ROLE;
use crate::api::{ChartAccountView, ChartChoice};

/// The charts Grev comes with, in the order they are offered.
const PACKS: &[&str] = &[
    include_str!("../../../packs/accounts/household.json"),
    include_str!("../../../packs/accounts/business.json"),
];

/// The version of the file format this build reads.
const FORMAT: u32 = 1;

static CHARTS: LazyLock<Vec<Chart>> = LazyLock::new(|| {
    PACKS
        .iter()
        .map(|pack| read(pack).expect("the charts in packs/accounts are checked by a test"))
        .collect()
});

/// A chart by its id, such as `household`.
pub(crate) fn chart(id: &str) -> Option<&'static Chart> {
    CHARTS.iter().find(|chart| chart.id == id)
}

/// The charts of accounts a new book can begin with, in the order they are offered.
pub fn known_charts() -> Vec<ChartChoice> {
    CHARTS
        .iter()
        .map(|chart| ChartChoice {
            id: chart.id.clone(),
            accounts: chart
                .accounts
                .iter()
                .map(|account| ChartAccountView {
                    name: account.name.clone(),
                    kind: account.kind.into(),
                    depth: account.depth,
                    placeholder: account.group,
                })
                .collect(),
        })
        .collect()
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
struct Pack {
    format: u32,
    id: String,
    accounts: Vec<Entry>,
}

/// An account as a file gives it, with those inside it.
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
struct Entry {
    name: String,
    /// Left out, its parent's.
    #[serde(default)]
    kind: Option<AccountKind>,
    /// Whether it only groups others.
    #[serde(default)]
    group: bool,
    #[serde(default)]
    role: Option<Role>,
    /// A line about what it is for.
    #[serde(default)]
    description: String,
    #[serde(default)]
    accounts: Vec<Entry>,
}

/// What an account is for.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum Role {
    /// Where opening balances come from.
    Opening,
    /// What customers owe.
    Receivable,
    /// What suppliers are owed.
    Payable,
}

impl Role {
    /// The mark kept on the account.
    const fn code(self) -> &'static str {
        match self {
            Role::Opening => OPENING_ROLE,
            Role::Receivable => "receivable",
            Role::Payable => "payable",
        }
    }

    const fn kind(self) -> AccountKind {
        match self {
            Role::Opening => AccountKind::Equity,
            Role::Receivable => AccountKind::Asset,
            Role::Payable => AccountKind::Liability,
        }
    }
}

#[derive(Debug)]
pub(crate) struct Chart {
    id: String,
    /// Each account before those inside it.
    accounts: Vec<ChartAccount>,
}

#[derive(Debug)]
struct ChartAccount {
    name: String,
    kind: AccountKind,
    group: bool,
    role: Option<Role>,
    description: String,
    /// 0 at the top.
    depth: u32,
    /// The account it is in, by its place in the chart.
    parent: Option<usize>,
    /// Its place among those beside it.
    position: i64,
}

/// An account a new book starts with.
pub(crate) struct Starting {
    pub(crate) account: Account,
    pub(crate) position: i64,
    /// The mark of what it is for, where it has one.
    pub(crate) role: Option<&'static str>,
}

impl Chart {
    /// The accounts for a new book, each before those inside it. Every one holds `commodity`.
    pub(crate) fn starting(
        &self,
        commodity: CommodityId,
        mut new_id: impl FnMut() -> AccountId,
    ) -> Vec<Starting> {
        let mut made: Vec<Starting> = Vec::with_capacity(self.accounts.len());
        for account in &self.accounts {
            made.push(Starting {
                account: Account {
                    id: new_id(),
                    parent: account.parent.map(|parent| made[parent].account.id),
                    name: account.name.clone(),
                    code: None,
                    kind: account.kind,
                    commodity,
                    placeholder: account.group,
                    hidden: false,
                    description: account.description.clone(),
                    notes: String::new(),
                },
                position: account.position,
                role: account.role.map(Role::code),
            });
        }
        made
    }
}

/// Reads one chart's file, and checks that a book could hold it.
fn read(text: &str) -> Result<Chart, String> {
    let pack: Pack = serde_json::from_str(text).map_err(|error| error.to_string())?;
    if pack.format != FORMAT {
        return Err(format!(
            "{}: format {} is not {FORMAT}",
            pack.id, pack.format
        ));
    }
    let mut chart = Chart {
        id: pack.id,
        accounts: Vec::new(),
    };
    let mut roles = HashSet::new();
    chart.add(pack.accounts, None, &mut roles)?;
    if chart.accounts.is_empty() {
        return Err(format!("{}: a chart needs an account", chart.id));
    }
    Ok(chart)
}

impl Chart {
    /// Adds the accounts inside another, or at the top, each followed by those inside it.
    fn add(
        &mut self,
        entries: Vec<Entry>,
        parent: Option<usize>,
        roles: &mut HashSet<Role>,
    ) -> Result<(), String> {
        let above = parent.map(|parent| (self.accounts[parent].kind, self.accounts[parent].depth));
        let mut names = HashSet::new();
        for (entry, position) in entries.into_iter().zip(0_i64..) {
            let wrong = |what: &str| Err(format!("{}: `{}` {what}", self.id, entry.name));
            if let Err(error) = Account::validate_name(&entry.name) {
                return wrong(&error.to_string());
            }
            if !names.insert(entry.name.to_lowercase()) {
                return wrong("is named twice in one place");
            }
            let Some(kind) = entry.kind.or(above.map(|(kind, _)| kind)) else {
                return wrong("does not say its type");
            };
            if above.is_some_and(|(above, _)| !kind.can_nest_under(above)) {
                return wrong("cannot be inside an account of that type");
            }
            if let Some(role) = entry.role {
                if role.kind() != kind || entry.group {
                    return wrong("cannot be what it is marked as");
                }
                if !roles.insert(role) {
                    return wrong("is marked as another already is");
                }
            }
            let place = self.accounts.len();
            self.accounts.push(ChartAccount {
                name: entry.name,
                kind,
                group: entry.group,
                role: entry.role,
                description: entry.description,
                depth: above.map_or(0, |(_, depth)| depth + 1),
                parent,
                position,
            });
            self.add(entry.accounts, Some(place), roles)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;

    fn starting(id: &str) -> Vec<Starting> {
        let mut next = 0_u128;
        chart(id)
            .unwrap()
            .starting(CommodityId::from_uuid(Uuid::from_u128(1)), || {
                next += 1;
                AccountId::from_uuid(Uuid::from_u128(next))
            })
    }

    fn marked(accounts: &[Starting]) -> Vec<(&str, &str)> {
        accounts
            .iter()
            .filter_map(|starting| Some((starting.account.name.as_str(), starting.role?)))
            .collect()
    }

    #[test]
    fn every_chart_reads_and_covers_all_five_types() {
        for pack in PACKS {
            let chart = read(pack).unwrap_or_else(|error| panic!("{error}"));
            let kinds: HashSet<AccountKind> =
                chart.accounts.iter().map(|account| account.kind).collect();
            assert_eq!(kinds.len(), AccountKind::ALL.len(), "{}", chart.id);
        }
        let ids: Vec<String> = known_charts().into_iter().map(|chart| chart.id).collect();
        assert_eq!(ids, ["household", "business"]);
    }

    #[test]
    fn accounts_come_after_the_one_they_are_in() {
        for chart in known_charts() {
            let accounts = starting(&chart.id);
            assert_eq!(accounts.len(), chart.accounts.len());
            for (place, starting) in accounts.iter().enumerate() {
                let Some(parent) = starting.account.parent else {
                    continue;
                };
                let before = accounts[..place]
                    .iter()
                    .find(|other| other.account.id == parent)
                    .unwrap_or_else(|| panic!("{} is before its parent", starting.account.name));
                assert!(before.account.placeholder);
            }
        }
    }

    #[test]
    fn what_a_book_looks_for_is_marked() {
        assert_eq!(
            marked(&starting("household")),
            [("Opening balances", "opening")]
        );
        assert_eq!(
            marked(&starting("business")),
            [
                ("Accounts receivable", "receivable"),
                ("Accounts payable", "payable"),
                ("Opening balances", "opening"),
            ]
        );
    }

    #[test]
    fn a_chart_no_book_could_hold_is_refused() {
        let refused = |accounts: &str| {
            read(&format!(
                r#"{{"format": 1, "id": "x", "accounts": {accounts}}}"#
            ))
            .unwrap_err()
        };
        assert!(refused("[]").contains("needs an account"));
        assert!(refused(r#"[{"name": "Cash"}]"#).contains("does not say its type"));
        assert!(
            refused(
                r#"[{"name": "Assets", "kind": "asset", "accounts": [{"name": "Cash"}, {"name": "cash"}]}]"#
            )
            .contains("twice")
        );
        assert!(
            refused(
                r#"[{"name": "Assets", "kind": "asset", "accounts": [{"name": "Rent", "kind": "expense"}]}]"#
            )
            .contains("inside")
        );
        assert!(refused(r#"[{"name": "A:B", "kind": "asset"}]"#).contains("`:`"));
        assert!(
            refused(r#"[{"name": "Owed", "kind": "asset", "role": "payable"}]"#)
                .contains("marked as")
        );
        assert!(
            refused(
                r#"[{"name": "Owed", "kind": "asset", "role": "receivable"},
                    {"name": "Due", "kind": "asset", "role": "receivable"}]"#
            )
            .contains("another")
        );
        assert!(
            refused(r#"[{"name": "Cash", "kind": "asset", "colour": "red"}]"#).contains("colour")
        );
        let later = r#"{"format": 2, "id": "x", "accounts": []}"#;
        assert!(read(later).unwrap_err().contains("format 2"));
    }
}
