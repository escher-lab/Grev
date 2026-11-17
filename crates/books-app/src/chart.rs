//! The chart of accounts a new book starts with.
//!
//! One small English chart for household books, enough to make a new book usable. Charts
//! for other countries and for businesses will arrive as data packs, not as code.

use books_domain::{Account, AccountId, AccountKind, CommodityId};

/// Each top-level group, its kind, and the accounts inside it. The groups themselves are
/// placeholders: they total their accounts and cannot be posted to.
const STARTER_CHART: &[(&str, AccountKind, &[&str])] = &[
    (
        "Assets",
        AccountKind::Asset,
        &["Checking", "Savings", "Cash"],
    ),
    ("Liabilities", AccountKind::Liability, &["Credit card"]),
    ("Equity", AccountKind::Equity, &["Opening balances"]),
    (
        "Income",
        AccountKind::Income,
        &["Salary", "Interest", "Other income"],
    ),
    (
        "Expenses",
        AccountKind::Expense,
        &[
            "Groceries",
            "Housing",
            "Utilities",
            "Transport",
            "Dining out",
            "Health",
            "Entertainment",
            "Other expenses",
        ],
    ),
];

/// The starter accounts, parents before children, each with its position among its
/// siblings. Every account holds `commodity`.
pub(crate) fn starter_accounts(
    commodity: CommodityId,
    mut new_id: impl FnMut() -> AccountId,
) -> Vec<(Account, i64)> {
    let mut accounts = Vec::new();
    for (group_position, (group, kind, names)) in STARTER_CHART.iter().enumerate() {
        let parent = Account {
            id: new_id(),
            parent: None,
            name: (*group).to_owned(),
            code: None,
            kind: *kind,
            commodity,
            placeholder: true,
            hidden: false,
            description: String::new(),
            notes: String::new(),
        };
        let parent_id = parent.id;
        accounts.push((parent, group_position as i64));
        for (position, name) in names.iter().enumerate() {
            let account = Account {
                id: new_id(),
                parent: Some(parent_id),
                name: (*name).to_owned(),
                code: None,
                kind: *kind,
                commodity,
                placeholder: false,
                hidden: false,
                description: String::new(),
                notes: String::new(),
            };
            accounts.push((account, position as i64));
        }
    }
    accounts
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use uuid::Uuid;

    use super::*;

    #[test]
    fn the_starter_chart_is_valid_and_covers_all_five_kinds() {
        let mut next = 0_u128;
        let accounts = starter_accounts(CommodityId::from_uuid(Uuid::from_u128(1)), || {
            next += 1;
            AccountId::from_uuid(Uuid::from_u128(next))
        });

        let mut seen = HashSet::new();
        for (account, _) in &accounts {
            assert_eq!(
                Account::validate_name(&account.name),
                Ok(()),
                "{}",
                account.name
            );
            assert!(
                seen.insert((account.parent, account.name.clone())),
                "{} repeats",
                account.name
            );
            if let Some(parent) = account.parent {
                let (parent, _) = accounts
                    .iter()
                    .find(|(candidate, _)| candidate.id == parent)
                    .unwrap();
                assert!(parent.placeholder);
                assert_eq!(Account::validate_nesting(account.kind, parent.kind), Ok(()));
            }
        }
        let kinds: HashSet<AccountKind> =
            accounts.iter().map(|(account, _)| account.kind).collect();
        assert_eq!(kinds.len(), AccountKind::ALL.len());
    }
}
