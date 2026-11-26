//! The account tree a statement lays its figures out in.
//!
//! The accounts a section takes are listed in the chart's order, parents before children,
//! each with its own figures and those of the accounts below it added in. Figures are added
//! only where they are in the same commodity: the report's currency, for an account kept in it
//! or converted into it, or else the account's own. An account whose figures are in another is
//! left out of the figures above it, and counted, so the page can say so.

use std::collections::{HashMap, HashSet};

use books_domain::{AccountId, CommodityId};

use crate::accounts::AccountIndex;

pub(crate) struct TreeRow {
    pub(crate) account: AccountId,
    /// How many of the section's accounts are above it.
    pub(crate) depth: u32,
    /// Whether any of the section's accounts is below it.
    pub(crate) has_children: bool,
    /// Its own figures, one for each column, as the ledger keeps them.
    pub(crate) own: Vec<i128>,
    /// Its own figures with those of the accounts below it whose figures are in the same
    /// commodity.
    pub(crate) totals: Vec<i128>,
    /// How many accounts below it have something in another commodity, and so are left out of
    /// `totals`.
    pub(crate) left_out: u32,
    /// Whether it, or any account below it, has anything in any column.
    pub(crate) anything: bool,
}

/// `members` laid out as a tree, in the chart's order. `own` gives each account's figures;
/// one missing has nothing in any column. `unit` gives the commodity each account's figures
/// are in.
pub(crate) fn tree(
    index: &AccountIndex,
    members: &HashSet<AccountId>,
    own: &HashMap<AccountId, Vec<i128>>,
    columns: usize,
    unit: impl Fn(AccountId) -> Option<CommodityId>,
) -> Vec<TreeRow> {
    let nearest = |id: AccountId| -> Option<AccountId> {
        let mut parent = index.get(id)?.account.parent;
        while let Some(above) = parent {
            if members.contains(&above) {
                return Some(above);
            }
            parent = index.get(above)?.account.parent;
        }
        None
    };

    let mut rows: Vec<TreeRow> = Vec::new();
    let mut position: HashMap<AccountId, usize> = HashMap::new();
    for (row, _) in index.in_order() {
        let id = row.account.id;
        if !members.contains(&id) {
            continue;
        }
        let mut depth = 0;
        let mut above = nearest(id);
        while let Some(parent) = above {
            depth += 1;
            above = nearest(parent);
        }
        let figures = own.get(&id).cloned().unwrap_or_else(|| vec![0; columns]);
        let anything = figures.iter().any(|figure| *figure != 0);
        position.insert(id, rows.len());
        rows.push(TreeRow {
            account: id,
            depth,
            has_children: false,
            totals: figures.clone(),
            own: figures,
            left_out: 0,
            anything,
        });
    }

    // How many accounts in each one's subtree have something. Walking the order backwards
    // reaches every child before its parent.
    let mut with_something: Vec<u32> = rows.iter().map(|row| u32::from(row.anything)).collect();
    for at in (0..rows.len()).rev() {
        let id = rows[at].account;
        let Some(parent) = nearest(id) else {
            continue;
        };
        let above = position[&parent];
        with_something[above] += with_something[at];
        let (child, parent_row) = if at > above {
            let (head, tail) = rows.split_at_mut(at);
            (&tail[0], &mut head[above])
        } else {
            unreachable!("a parent comes before its children in the chart's order")
        };
        parent_row.has_children = true;
        parent_row.anything |= child.anything;
        if unit(id) == unit(parent) {
            for (sum, part) in parent_row.totals.iter_mut().zip(&child.totals) {
                *sum += part;
            }
            parent_row.left_out += child.left_out;
        } else {
            parent_row.left_out += with_something[at];
        }
    }
    rows
}
