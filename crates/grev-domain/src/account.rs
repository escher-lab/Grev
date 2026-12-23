//! Accounts and the chart they form.

use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::error::ErrorCode;
use crate::id::{AccountId, CommodityId};

/// The five fundamental kinds of account in double-entry bookkeeping.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AccountKind {
    Asset,
    Liability,
    Equity,
    Income,
    Expense,
}

impl AccountKind {
    /// In the order a balance sheet and then an income statement list them.
    pub const ALL: [AccountKind; 5] = [
        AccountKind::Asset,
        AccountKind::Liability,
        AccountKind::Equity,
        AccountKind::Income,
        AccountKind::Expense,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            AccountKind::Asset => "asset",
            AccountKind::Liability => "liability",
            AccountKind::Equity => "equity",
            AccountKind::Income => "income",
            AccountKind::Expense => "expense",
        }
    }

    /// `1` where a healthy balance is a debit (assets, expenses) and `-1` where it is a
    /// credit (liabilities, equity, income).
    ///
    /// The ledger stores debits as positive and credits as negative, so a salary account
    /// holds a negative number. Multiplying by this sign gives the figure a person
    /// expects to read: income earned, money owed.
    pub const fn natural_sign(self) -> i64 {
        match self {
            AccountKind::Asset | AccountKind::Expense => 1,
            AccountKind::Liability | AccountKind::Equity | AccountKind::Income => -1,
        }
    }

    /// Whether an account of this kind may sit under a parent of that kind.
    ///
    /// Assets and liabilities may nest in each other, as may income and expenses; equity
    /// keeps to itself. These are the groupings GnuCash allows, so any chart it accepts
    /// can be imported unchanged.
    pub const fn can_nest_under(self, parent: AccountKind) -> bool {
        self.family() == parent.family()
    }

    const fn family(self) -> u8 {
        match self {
            AccountKind::Asset | AccountKind::Liability => 0,
            AccountKind::Income | AccountKind::Expense => 1,
            AccountKind::Equity => 2,
        }
    }
}

impl FromStr for AccountKind {
    type Err = AccountError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        AccountKind::ALL
            .into_iter()
            .find(|kind| kind.as_str() == text)
            .ok_or_else(|| AccountError::UnknownKind {
                text: text.to_owned(),
            })
    }
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Account {
    pub id: AccountId,
    /// `None` for an account at the top of the chart.
    pub parent: Option<AccountId>,
    pub name: String,
    /// An optional reference number, as in a numbered chart of accounts.
    pub code: Option<String>,
    pub kind: AccountKind,
    /// What the account holds. Its balance is counted in this commodity's smallest unit.
    pub commodity: CommodityId,
    /// A placeholder only groups other accounts and cannot be posted to.
    pub placeholder: bool,
    pub hidden: bool,
    /// A line about what the account is for.
    pub description: String,
    pub notes: String,
}

impl Account {
    /// Separates the names in a full account path such as `Assets:Bank:Checking`.
    pub const PATH_SEPARATOR: char = ':';

    pub const MAX_NAME_LENGTH: usize = 200;

    pub fn validate_name(name: &str) -> Result<(), AccountError> {
        if name.trim().is_empty() {
            return Err(AccountError::EmptyName);
        }
        if name != name.trim() || name.chars().any(char::is_control) {
            return Err(AccountError::UntidyName {
                name: name.to_owned(),
            });
        }
        if name.contains(Self::PATH_SEPARATOR) {
            return Err(AccountError::NameHasSeparator {
                name: name.to_owned(),
            });
        }
        if name.chars().count() > Self::MAX_NAME_LENGTH {
            return Err(AccountError::NameTooLong {
                length: name.chars().count(),
            });
        }
        Ok(())
    }

    /// Checks a kind against the kind of the parent it is about to be placed under.
    pub fn validate_nesting(kind: AccountKind, parent: AccountKind) -> Result<(), AccountError> {
        if kind.can_nest_under(parent) {
            Ok(())
        } else {
            Err(AccountError::CannotNest { kind, parent })
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum AccountError {
    #[error("an account needs a name")]
    EmptyName,
    #[error("the account name `{name}` has leading or trailing spaces, or control characters")]
    UntidyName { name: String },
    #[error("the account name `{name}` contains `:`, which separates names in an account path")]
    NameHasSeparator { name: String },
    #[error(
        "an account name can have at most {} characters, not {length}",
        Account::MAX_NAME_LENGTH
    )]
    NameTooLong { length: usize },
    #[error("{} accounts cannot be placed under {} accounts", kind.as_str(), parent.as_str())]
    CannotNest {
        kind: AccountKind,
        parent: AccountKind,
    },
    #[error("`{text}` is not a kind of account")]
    UnknownKind { text: String },
}

impl ErrorCode for AccountError {
    fn code(&self) -> &'static str {
        match self {
            AccountError::EmptyName => "account.empty_name",
            AccountError::UntidyName { .. } => "account.untidy_name",
            AccountError::NameHasSeparator { .. } => "account.name_has_separator",
            AccountError::NameTooLong { .. } => "account.name_too_long",
            AccountError::CannotNest { .. } => "account.cannot_nest",
            AccountError::UnknownKind { .. } => "account.unknown_kind",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debit_kinds_are_positive_and_credit_kinds_negative() {
        assert_eq!(AccountKind::Asset.natural_sign(), 1);
        assert_eq!(AccountKind::Expense.natural_sign(), 1);
        assert_eq!(AccountKind::Liability.natural_sign(), -1);
        assert_eq!(AccountKind::Equity.natural_sign(), -1);
        assert_eq!(AccountKind::Income.natural_sign(), -1);
    }

    #[test]
    fn nesting_follows_the_three_families() {
        use AccountKind::*;
        let allowed = [
            (Asset, Asset),
            (Asset, Liability),
            (Liability, Asset),
            (Liability, Liability),
            (Income, Income),
            (Income, Expense),
            (Expense, Income),
            (Expense, Expense),
            (Equity, Equity),
        ];
        for child in AccountKind::ALL {
            for parent in AccountKind::ALL {
                assert_eq!(
                    child.can_nest_under(parent),
                    allowed.contains(&(child, parent)),
                    "{child:?} under {parent:?}"
                );
            }
        }
        assert_eq!(
            Account::validate_nesting(Expense, Asset),
            Err(AccountError::CannotNest {
                kind: Expense,
                parent: Asset
            })
        );
    }

    #[test]
    fn kind_names_round_trip() {
        for kind in AccountKind::ALL {
            assert_eq!(kind.as_str().parse::<AccountKind>(), Ok(kind));
        }
        assert!("bank".parse::<AccountKind>().is_err());
    }

    #[test]
    fn names_must_be_present_tidy_and_free_of_the_path_separator() {
        assert_eq!(Account::validate_name("Checking"), Ok(()));
        assert_eq!(Account::validate_name("Food & drink"), Ok(()));
        assert_eq!(Account::validate_name(""), Err(AccountError::EmptyName));
        assert_eq!(Account::validate_name("   "), Err(AccountError::EmptyName));
        assert!(matches!(
            Account::validate_name(" Cash"),
            Err(AccountError::UntidyName { .. })
        ));
        assert!(matches!(
            Account::validate_name("Cash\t"),
            Err(AccountError::UntidyName { .. })
        ));
        assert!(matches!(
            Account::validate_name("Assets:Cash"),
            Err(AccountError::NameHasSeparator { .. })
        ));
        assert_eq!(
            Account::validate_name(&"n".repeat(201)),
            Err(AccountError::NameTooLong { length: 201 })
        );
    }
}
