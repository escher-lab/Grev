//! The chart of accounts held in memory for the length of one command or query:
//! finding an account by what a person typed, and laying the chart out for display.

use std::collections::HashMap;

use grev_domain::{Account, AccountFacts, AccountId, Amount, AmountError, Commodity, CommodityId};
use grev_store::{AccountRow, Queries, StoreError};

use crate::api::{AccountRef, AccountView, AccountsView, CommodityView, Totals};
use crate::error::AppError;

/// The most names a path has. Far deeper than any real chart: going past it means the parent
/// links form a loop.
pub(crate) const MAX_DEPTH: usize = 64;

pub(crate) struct AccountIndex {
    rows: Vec<AccountRow>,
    by_id: HashMap<AccountId, usize>,
    /// Each account's children, in display order. The top level is under `None`.
    children: HashMap<Option<AccountId>, Vec<usize>>,
    /// Each account's full path, such as `Assets:Checking`, in step with `rows`.
    paths: Vec<String>,
    commodities: HashMap<CommodityId, Commodity>,
    /// Accounts the command being worked out will make, which the book does not hold yet.
    planned: Vec<AccountId>,
}

impl AccountIndex {
    pub(crate) fn load(queries: Queries<'_>) -> Result<Self, AppError> {
        let rows = queries.accounts()?;
        let commodities = queries
            .commodities()?
            .into_iter()
            .map(|commodity| (commodity.id, commodity))
            .collect();
        Self::of(rows, commodities)
    }

    /// Accounts at the top of a chart, each with its name and what it holds: for tests that need
    /// no book.
    #[cfg(test)]
    pub(crate) fn for_tests(accounts: &[(&str, Commodity)]) -> Self {
        use grev_domain::AccountKind;
        let rows = accounts
            .iter()
            .enumerate()
            .map(|(position, (name, commodity))| AccountRow {
                account: Account {
                    id: AccountId::from_uuid(uuid::Uuid::from_u128(1_000 + position as u128)),
                    parent: None,
                    name: (*name).to_owned(),
                    code: None,
                    kind: AccountKind::Asset,
                    commodity: commodity.id,
                    placeholder: false,
                    hidden: false,
                    description: String::new(),
                    notes: String::new(),
                },
                position: position as i64,
                balance: Amount::ZERO,
            })
            .collect();
        let commodities = accounts
            .iter()
            .map(|(_, commodity)| (commodity.id, commodity.clone()))
            .collect();
        Self::of(rows, commodities).expect("a chart with no loops")
    }

    fn of(
        rows: Vec<AccountRow>,
        commodities: HashMap<CommodityId, Commodity>,
    ) -> Result<Self, AppError> {
        let by_id: HashMap<AccountId, usize> = rows
            .iter()
            .enumerate()
            .map(|(index, row)| (row.account.id, index))
            .collect();
        let mut children: HashMap<Option<AccountId>, Vec<usize>> = HashMap::new();
        for (index, row) in rows.iter().enumerate() {
            children.entry(row.account.parent).or_default().push(index);
        }

        let mut paths = Vec::with_capacity(rows.len());
        for row in &rows {
            let mut names = vec![row.account.name.as_str()];
            let mut parent = row.account.parent;
            while let Some(id) = parent {
                let index = *by_id
                    .get(&id)
                    .ok_or_else(|| corrupt(format!("account {id} is missing")))?;
                if names.len() >= MAX_DEPTH {
                    return Err(corrupt(format!(
                        "the parents of account {} form a loop",
                        row.account.id
                    )));
                }
                names.push(rows[index].account.name.as_str());
                parent = rows[index].account.parent;
            }
            names.reverse();
            paths.push(names.join(":"));
        }

        Ok(Self {
            rows,
            by_id,
            children,
            paths,
            commodities,
            planned: Vec::new(),
        })
    }

    /// Adds an account that is to be made, the last of its parent's children, so that what is
    /// to be posted to it can be worked out before it is written.
    pub(crate) fn plan(&mut self, account: Account) -> Result<(), AppError> {
        let id = account.id;
        let mut rows = std::mem::take(&mut self.rows);
        rows.push(AccountRow {
            account,
            position: i64::MAX,
            balance: Amount::ZERO,
        });
        let mut planned = std::mem::take(&mut self.planned);
        planned.push(id);
        *self = Self::of(rows, std::mem::take(&mut self.commodities))?;
        self.planned = planned;
        Ok(())
    }

    /// Adds a commodity that is to be made, for an account to be planned in.
    pub(crate) fn plan_commodity(&mut self, commodity: Commodity) {
        self.commodities.insert(commodity.id, commodity);
    }

    /// Whether an account is one still to be made.
    pub(crate) fn is_planned(&self, id: AccountId) -> bool {
        self.planned.contains(&id)
    }

    /// Refuses a closed account, since nothing new goes into one.
    pub(crate) fn refuse_closed(&self, id: AccountId) -> Result<(), AppError> {
        if self.get(id).is_some_and(|row| row.account.hidden) {
            return Err(AppError::AccountClosed {
                account: self.path_of(id).unwrap_or_default().to_owned(),
            });
        }
        Ok(())
    }

    pub(crate) fn len(&self) -> usize {
        self.rows.len()
    }

    pub(crate) fn commodity(&self, id: CommodityId) -> Result<&Commodity, AppError> {
        self.commodities
            .get(&id)
            .ok_or_else(|| corrupt(format!("commodity {id} is missing")))
    }

    pub(crate) fn facts(&self, id: AccountId) -> Option<AccountFacts> {
        let row = &self.rows[*self.by_id.get(&id)?];
        Some(AccountFacts {
            commodity: row.account.commodity,
            placeholder: row.account.placeholder,
        })
    }

    pub(crate) fn get(&self, id: AccountId) -> Option<&AccountRow> {
        self.by_id.get(&id).map(|index| &self.rows[*index])
    }

    /// Every commodity the book keeps.
    pub(crate) fn commodities(&self) -> impl Iterator<Item = &Commodity> {
        self.commodities.values()
    }

    /// Whether an account holds `commodity`.
    pub(crate) fn holds(&self, id: AccountId, commodity: CommodityId) -> bool {
        self.get(id)
            .is_some_and(|row| row.account.commodity == commodity)
    }

    /// The currencies the book keeps: `first`, then the rest by code.
    pub(crate) fn currencies(&self, first: CommodityId) -> Vec<&Commodity> {
        let mut currencies: Vec<&Commodity> = self
            .commodities
            .values()
            .filter(|commodity| commodity.kind == grev_domain::CommodityKind::Currency)
            .collect();
        currencies.sort_by(|a, b| (a.id != first, &a.code).cmp(&(b.id != first, &b.code)));
        currencies
    }

    /// An account's full path, such as `Assets:Checking`.
    pub(crate) fn path_of(&self, id: AccountId) -> Option<&str> {
        self.by_id.get(&id).map(|index| self.paths[*index].as_str())
    }

    /// The commodity an account holds.
    pub(crate) fn commodity_of(&self, id: AccountId) -> Result<&Commodity, AppError> {
        let row = self
            .get(id)
            .ok_or_else(|| corrupt(format!("account {id} is missing")))?;
        self.commodity(row.account.commodity)
    }

    /// An account as the interface shows it beside something else: its path, kind and
    /// commodity. One still to be made has no id anyone could use yet, and is named by its path.
    pub(crate) fn account_ref(&self, id: AccountId) -> Result<AccountRef, AppError> {
        let row = self
            .get(id)
            .ok_or_else(|| corrupt(format!("account {id} is missing")))?;
        let path = self.path_of(id).unwrap_or_default().to_owned();
        Ok(AccountRef {
            id: if self.is_planned(id) {
                path.clone()
            } else {
                id.to_string()
            },
            path,
            kind: row.account.kind.into(),
            commodity: CommodityView::from(self.commodity(row.account.commodity)?),
        })
    }

    /// Whether an account is one money is spent on or earned from, rather than one that
    /// holds or owes it.
    pub(crate) fn is_category(&self, id: AccountId) -> bool {
        use grev_domain::AccountKind::{Expense, Income};
        self.get(id)
            .is_some_and(|row| matches!(row.account.kind, Income | Expense))
    }

    /// The path a new account would have under `parent`.
    pub(crate) fn path_under(&self, parent: Option<AccountId>, name: &str) -> String {
        match parent.and_then(|id| self.by_id.get(&id)) {
            Some(index) => format!("{}:{name}", self.paths[*index]),
            None => name.to_owned(),
        }
    }

    /// Whether `parent` already has a child with this name, ignoring case, so that a book
    /// cannot end up with both `Cash` and `cash` side by side.
    pub(crate) fn has_child_named(&self, parent: Option<AccountId>, name: &str) -> bool {
        self.child_named(parent, name, None)
    }

    /// As [`AccountIndex::has_child_named`], leaving out the account being renamed or moved,
    /// which is not in its own way.
    pub(crate) fn has_other_child_named(
        &self,
        parent: Option<AccountId>,
        name: &str,
        except: AccountId,
    ) -> bool {
        self.child_named(parent, name, Some(except))
    }

    fn child_named(
        &self,
        parent: Option<AccountId>,
        name: &str,
        except: Option<AccountId>,
    ) -> bool {
        let wanted = name.to_lowercase();
        self.children_of(parent)
            .iter()
            .map(|index| &self.rows[*index].account)
            .any(|account| Some(account.id) != except && account.name.to_lowercase() == wanted)
    }

    /// Finds the account a reference names.
    ///
    /// A reference is an id, a full path, or the tail of a path that still picks out
    /// exactly one account: `Groceries` or `Expenses:Groceries`. Case is ignored.
    pub(crate) fn resolve(&self, reference: &str) -> Result<&AccountRow, AppError> {
        let not_found = || AppError::AccountNotFound {
            reference: reference.to_owned(),
        };
        if let Ok(id) = reference.parse::<AccountId>() {
            return self
                .by_id
                .get(&id)
                .map(|index| &self.rows[*index])
                .ok_or_else(not_found);
        }

        let wanted = reference.trim().to_lowercase();
        if wanted.is_empty() {
            return Err(not_found());
        }
        let lowered: Vec<String> = self.paths.iter().map(|path| path.to_lowercase()).collect();
        if let Some(index) = lowered.iter().position(|path| *path == wanted) {
            return Ok(&self.rows[index]);
        }

        let tail = format!(":{wanted}");
        let matches: Vec<usize> = (0..lowered.len())
            .filter(|index| lowered[*index].ends_with(&tail))
            .collect();
        match matches.as_slice() {
            [] => Err(not_found()),
            [index] => Ok(&self.rows[*index]),
            several => Err(AppError::AccountAmbiguous {
                reference: reference.to_owned(),
                candidates: several
                    .iter()
                    .map(|index| self.paths[*index].clone())
                    .collect(),
            }),
        }
    }

    /// The account a reference names, for something new that will post to it. A closed one is
    /// refused, unless it is among those `kept`: chosen while it was open, by what is now being
    /// changed.
    pub(crate) fn resolve_open(
        &self,
        reference: &str,
        kept: &[AccountId],
    ) -> Result<&AccountRow, AppError> {
        let row = self.resolve(reference)?;
        if !kept.contains(&row.account.id) {
            self.refuse_closed(row.account.id)?;
        }
        Ok(row)
    }

    fn children_of(&self, parent: Option<AccountId>) -> &[usize] {
        self.children
            .get(&parent)
            .map(Vec::as_slice)
            .unwrap_or_default()
    }

    /// The accounts directly inside another, or at the top, in display order.
    pub(crate) fn children(&self, parent: Option<AccountId>) -> Vec<AccountId> {
        self.children_of(parent)
            .iter()
            .map(|index| self.rows[*index].account.id)
            .collect()
    }

    /// How many names an account's path has: 1 at the top.
    pub(crate) fn depth_of(&self, id: AccountId) -> usize {
        std::iter::successors(self.get(id), |row| {
            row.account.parent.and_then(|parent| self.get(parent))
        })
        .count()
    }

    /// How many levels an account and those inside it take up: 1 where nothing is inside it.
    pub(crate) fn height_of(&self, id: AccountId) -> usize {
        let above = self.depth_of(id).saturating_sub(1);
        self.subtree(id)
            .into_iter()
            .map(|below| self.depth_of(below) - above)
            .max()
            .unwrap_or(1)
    }

    /// An account and every account below it, in display order.
    pub(crate) fn subtree(&self, id: AccountId) -> Vec<AccountId> {
        let order = self.preorder();
        let Some(start) = order
            .iter()
            .position(|(index, _)| self.rows[*index].account.id == id)
        else {
            return Vec::new();
        };
        let depth = order[start].1;
        std::iter::once(id)
            .chain(
                order[start + 1..]
                    .iter()
                    .take_while(|(_, below)| *below > depth)
                    .map(|(index, _)| self.rows[*index].account.id),
            )
            .collect()
    }

    /// Every account with its depth, parents before their children, siblings in display
    /// order.
    pub(crate) fn in_order(&self) -> Vec<(&AccountRow, u32)> {
        self.preorder()
            .into_iter()
            .map(|(index, depth)| (&self.rows[index], depth))
            .collect()
    }

    /// Every account with its depth, parents before their children.
    fn preorder(&self) -> Vec<(usize, u32)> {
        let mut order = Vec::with_capacity(self.rows.len());
        let mut pending: Vec<(usize, u32)> = self
            .children_of(None)
            .iter()
            .rev()
            .map(|index| (*index, 0))
            .collect();
        while let Some((index, depth)) = pending.pop() {
            order.push((index, depth));
            let id = self.rows[index].account.id;
            pending.extend(
                self.children_of(Some(id))
                    .iter()
                    .rev()
                    .map(|child| (*child, depth + 1)),
            );
        }
        order
    }

    /// The chart laid out for display, with balances, subtotals and headline figures.
    pub(crate) fn view(&self, base: &Commodity) -> Result<AccountsView, AppError> {
        let order = self.preorder();

        // Each account's balance including its sub-accounts, or None where a sub-account
        // holds a different commodity and the figures cannot simply be added. Walking
        // the preorder backwards reaches every child before its parent.
        let mut subtotals: Vec<Option<i128>> = self
            .rows
            .iter()
            .map(|row| Some(i128::from(row.balance.minor())))
            .collect();
        // A closed account that still holds something stays in the list, and so does each one it
        // is in: the figures would not add up without it.
        let mut listed: Vec<bool> = self
            .rows
            .iter()
            .map(|row| !row.account.hidden || holds_something(row))
            .collect();
        for (index, _) in order.iter().rev() {
            let row = &self.rows[*index];
            let Some(parent) = row.account.parent.and_then(|id| self.by_id.get(&id)) else {
                continue;
            };
            if listed[*index] {
                listed[*parent] = true;
            }
            let same_commodity = self.rows[*parent].account.commodity == row.account.commodity;
            subtotals[*parent] = match (subtotals[*parent], subtotals[*index]) {
                (Some(parent_total), Some(child_total)) if same_commodity => {
                    Some(parent_total + child_total)
                }
                _ => None,
            };
        }

        let mut accounts = Vec::with_capacity(order.len());
        for (index, depth) in &order {
            let row = &self.rows[*index];
            let account = &row.account;
            let commodity = self.commodity(account.commodity)?;
            // The ledger stores debits as positive. People read income and debts as
            // positive too, so credit-natured accounts are shown with the sign turned.
            let sign = i128::from(account.kind.natural_sign());
            let shown = |raw: i128| -> Result<String, AppError> {
                Ok(amount(raw * sign)?.to_decimal(commodity.scale))
            };
            accounts.push(AccountView {
                id: account.id.to_string(),
                parent_id: account.parent.map(|parent| parent.to_string()),
                name: account.name.clone(),
                path: self.paths[*index].clone(),
                code: account.code.clone(),
                kind: account.kind.into(),
                commodity: CommodityView::from(commodity),
                placeholder: account.placeholder,
                hidden: account.hidden,
                listed: listed[*index],
                depth: *depth,
                has_children: !self.children_of(Some(account.id)).is_empty(),
                balance: shown(i128::from(row.balance.minor()))?,
                total: subtotals[*index].map(shown).transpose()?,
                worth: None,
            });
        }

        Ok(AccountsView {
            accounts,
            base_currency: CommodityView::from(base),
            totals: self.totals(base)?,
        })
    }

    fn totals(&self, base: &Commodity) -> Result<Totals, AppError> {
        use grev_domain::AccountKind::{Asset, Liability};

        let mut assets = 0_i128;
        let mut liabilities = 0_i128;
        let mut left_out = 0_u32;
        for row in &self.rows {
            let balance = i128::from(row.balance.minor());
            match row.account.kind {
                Asset | Liability if row.account.commodity != base.id => {
                    if balance != 0 {
                        left_out += 1;
                    }
                }
                Asset => assets += balance,
                // A debt is stored as a credit, a negative number. Shown, it is positive.
                Liability => liabilities -= balance,
                _ => {}
            }
        }
        let text =
            |raw: i128| -> Result<String, AppError> { Ok(amount(raw)?.to_decimal(base.scale)) };
        Ok(Totals {
            assets: text(assets)?,
            liabilities: text(liabilities)?,
            net_worth: text(assets - liabilities)?,
            accounts_left_out: left_out,
        })
    }
}

/// Whether an account holds something that closing it would put out of sight. What was earned or
/// spent is not held in its account: it stays in the reports.
pub(crate) fn holds_something(row: &AccountRow) -> bool {
    use grev_domain::AccountKind::{Expense, Income};

    !row.balance.is_zero() && !matches!(row.account.kind, Income | Expense)
}

fn amount(raw: i128) -> Result<Amount, AppError> {
    i64::try_from(raw)
        .map(Amount::from_minor)
        .map_err(|_| AmountError::Overflow.into())
}

fn corrupt(what: String) -> AppError {
    StoreError::Corrupt { what }.into()
}
