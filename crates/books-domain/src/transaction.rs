//! Transactions, and the rule that they balance.
//!
//! A transaction moves value between accounts through two or more splits. Each split
//! carries two figures, a model kept from GnuCash because it is the one that makes
//! multi-currency and investment bookkeeping fall out of ordinary bookkeeping:
//!
//! - `value`, counted in the transaction's currency. The values of a transaction's splits
//!   always sum to zero. This is double entry.
//! - `quantity`, counted in the commodity of the split's account. Buying ten shares for
//!   1,500.00 is a split of quantity 10 and value 1,500.00 in the share account, against a
//!   split of -1,500.00 in the bank account.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::Date;
use crate::amount::Amount;
use crate::error::ErrorCode;
use crate::id::{AccountId, CommodityId, SplitId, TransactionId};

/// How far a split has been checked against a statement.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReconcileState {
    #[default]
    Unreconciled,
    /// Seen on a statement or at the bank, but not yet part of a finished reconciliation.
    Cleared,
    Reconciled,
}

impl ReconcileState {
    /// The single letter stored in the database.
    pub const fn as_str(self) -> &'static str {
        match self {
            ReconcileState::Unreconciled => "n",
            ReconcileState::Cleared => "c",
            ReconcileState::Reconciled => "y",
        }
    }

    pub fn from_stored(text: &str) -> Option<Self> {
        match text {
            "n" => Some(ReconcileState::Unreconciled),
            "c" => Some(ReconcileState::Cleared),
            "y" => Some(ReconcileState::Reconciled),
            _ => None,
        }
    }
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Split {
    pub id: SplitId,
    pub account: AccountId,
    /// In the transaction's currency. Positive is a debit, negative a credit.
    pub value: Amount,
    /// In the account's commodity. Equal to `value` when the account holds the
    /// transaction's currency.
    pub quantity: Amount,
    pub memo: String,
    /// A short label for what the split does, such as Buy, Sell or Interest.
    pub action: String,
    pub reconcile: ReconcileState,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Transaction {
    pub id: TransactionId,
    pub post_date: Date,
    /// The currency every split's `value` is counted in.
    pub currency: CommodityId,
    pub description: String,
    /// A cheque number, reference or other short identifier.
    pub number: Option<String>,
    pub notes: String,
    pub splits: Vec<Split>,
}

/// What a transaction needs to know about an account it posts to.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct AccountFacts {
    pub commodity: CommodityId,
    pub placeholder: bool,
}

/// Answers questions about accounts. The domain does not care whether the answers come
/// from a database or a map built for a test.
pub trait AccountLookup {
    fn facts(&self, account: AccountId) -> Option<AccountFacts>;
}

impl AccountLookup for HashMap<AccountId, AccountFacts> {
    fn facts(&self, account: AccountId) -> Option<AccountFacts> {
        self.get(&account).copied()
    }
}

impl<F> AccountLookup for F
where
    F: Fn(AccountId) -> Option<AccountFacts>,
{
    fn facts(&self, account: AccountId) -> Option<AccountFacts> {
        self(account)
    }
}

impl Transaction {
    /// The sum of the splits' values. Zero for a balanced transaction; `None` if the sum
    /// does not fit in an amount.
    pub fn imbalance(&self) -> Option<Amount> {
        Amount::checked_sum(self.splits.iter().map(|split| split.value))
    }

    /// Checks every rule a transaction must satisfy before it may be stored.
    pub fn validate(&self, accounts: &impl AccountLookup) -> Result<(), TransactionError> {
        if self.splits.is_empty() {
            return Err(TransactionError::NoSplits);
        }

        let mut seen = HashSet::with_capacity(self.splits.len());
        for split in &self.splits {
            if !seen.insert(split.id) {
                return Err(TransactionError::DuplicateSplit { split: split.id });
            }
            let facts = accounts
                .facts(split.account)
                .ok_or(TransactionError::UnknownAccount {
                    account: split.account,
                })?;
            if facts.placeholder {
                return Err(TransactionError::PlaceholderAccount {
                    account: split.account,
                });
            }
            if facts.commodity == self.currency {
                if split.quantity != split.value {
                    return Err(TransactionError::QuantityMismatch { split: split.id });
                }
            } else if split.value.signum() * split.quantity.signum() < 0 {
                // Either figure may be zero (a share split has quantity but no value;
                // a return of capital has value but no quantity), but they cannot pull
                // in opposite directions.
                return Err(TransactionError::SignMismatch { split: split.id });
            }
        }

        match self.imbalance() {
            None => Err(TransactionError::Overflow),
            Some(imbalance) if imbalance.is_zero() => Ok(()),
            Some(imbalance) => Err(TransactionError::Unbalanced { imbalance }),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum TransactionError {
    #[error("a transaction needs at least one split")]
    NoSplits,
    #[error("the transaction does not balance: its splits are out by {} of the currency's smallest unit", imbalance.minor())]
    Unbalanced { imbalance: Amount },
    #[error("the transaction's total is too large to store")]
    Overflow,
    #[error("the account {account} does not exist")]
    UnknownAccount { account: AccountId },
    #[error("the account {account} is a placeholder and cannot be posted to")]
    PlaceholderAccount { account: AccountId },
    #[error(
        "split {split} is in the transaction's own currency, so its quantity must equal its value"
    )]
    QuantityMismatch { split: SplitId },
    #[error("split {split} has a value and a quantity with opposite signs")]
    SignMismatch { split: SplitId },
    #[error("split {split} appears more than once")]
    DuplicateSplit { split: SplitId },
}

impl ErrorCode for TransactionError {
    fn code(&self) -> &'static str {
        match self {
            TransactionError::NoSplits => "transaction.no_splits",
            TransactionError::Unbalanced { .. } => "transaction.unbalanced",
            TransactionError::Overflow => "transaction.overflow",
            TransactionError::UnknownAccount { .. } => "transaction.unknown_account",
            TransactionError::PlaceholderAccount { .. } => "transaction.placeholder_account",
            TransactionError::QuantityMismatch { .. } => "transaction.quantity_mismatch",
            TransactionError::SignMismatch { .. } => "transaction.sign_mismatch",
            TransactionError::DuplicateSplit { .. } => "transaction.duplicate_split",
        }
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;
    use uuid::Uuid;

    use super::*;

    fn account(n: u128) -> AccountId {
        AccountId::from_uuid(Uuid::from_u128(n))
    }

    fn commodity(n: u128) -> CommodityId {
        CommodityId::from_uuid(Uuid::from_u128(n))
    }

    const USD: u128 = 1;
    const SHARES: u128 = 2;

    const CHECKING: u128 = 10;
    const GROCERIES: u128 = 11;
    const BROKERAGE: u128 = 12;
    const ASSETS: u128 = 13;

    /// Checking and groceries hold dollars, the brokerage account holds shares, and
    /// "Assets" is a placeholder.
    fn chart() -> HashMap<AccountId, AccountFacts> {
        let facts = |c: u128, placeholder: bool| AccountFacts {
            commodity: commodity(c),
            placeholder,
        };
        HashMap::from([
            (account(CHECKING), facts(USD, false)),
            (account(GROCERIES), facts(USD, false)),
            (account(BROKERAGE), facts(SHARES, false)),
            (account(ASSETS), facts(USD, true)),
        ])
    }

    fn split(n: u128, to: u128, value: i64, quantity: i64) -> Split {
        Split {
            id: SplitId::from_uuid(Uuid::from_u128(n)),
            account: account(to),
            value: Amount::from_minor(value),
            quantity: Amount::from_minor(quantity),
            memo: String::new(),
            action: String::new(),
            reconcile: ReconcileState::default(),
        }
    }

    fn transaction(splits: Vec<Split>) -> Transaction {
        Transaction {
            id: TransactionId::from_uuid(Uuid::from_u128(100)),
            post_date: Date::constant(2026, 11, 16),
            currency: commodity(USD),
            description: "Test".into(),
            number: None,
            notes: String::new(),
            splits,
        }
    }

    #[test]
    fn an_everyday_purchase_balances() {
        let purchase = transaction(vec![
            split(1, GROCERIES, 5420, 5420),
            split(2, CHECKING, -5420, -5420),
        ]);
        assert_eq!(purchase.validate(&chart()), Ok(()));
    }

    #[test]
    fn buying_shares_balances_in_the_transaction_currency() {
        // Ten shares (quantity) for 1,500.00 (value), paid from checking.
        let purchase = transaction(vec![
            split(1, BROKERAGE, 150_000, 10),
            split(2, CHECKING, -150_000, -150_000),
        ]);
        assert_eq!(purchase.validate(&chart()), Ok(()));
    }

    #[test]
    fn a_share_split_has_quantity_but_no_value() {
        let share_split = transaction(vec![split(1, BROKERAGE, 0, 10)]);
        assert_eq!(share_split.validate(&chart()), Ok(()));
    }

    #[test]
    fn an_unbalanced_transaction_reports_by_how_much() {
        let lopsided = transaction(vec![
            split(1, GROCERIES, 5420, 5420),
            split(2, CHECKING, -5400, -5400),
        ]);
        assert_eq!(
            lopsided.validate(&chart()),
            Err(TransactionError::Unbalanced {
                imbalance: Amount::from_minor(20)
            })
        );
    }

    #[test]
    fn a_transaction_needs_a_split() {
        assert_eq!(
            transaction(vec![]).validate(&chart()),
            Err(TransactionError::NoSplits)
        );
    }

    #[test]
    fn a_split_cannot_post_to_an_unknown_or_placeholder_account() {
        let unknown = transaction(vec![
            split(1, 999, 100, 100),
            split(2, CHECKING, -100, -100),
        ]);
        assert_eq!(
            unknown.validate(&chart()),
            Err(TransactionError::UnknownAccount {
                account: account(999)
            })
        );

        let placeholder = transaction(vec![
            split(1, ASSETS, 100, 100),
            split(2, CHECKING, -100, -100),
        ]);
        assert_eq!(
            placeholder.validate(&chart()),
            Err(TransactionError::PlaceholderAccount {
                account: account(ASSETS)
            })
        );
    }

    #[test]
    fn quantity_must_equal_value_in_the_transaction_currency() {
        let mismatched = transaction(vec![
            split(1, GROCERIES, 100, 99),
            split(2, CHECKING, -100, -100),
        ]);
        assert!(matches!(
            mismatched.validate(&chart()),
            Err(TransactionError::QuantityMismatch { .. })
        ));
    }

    #[test]
    fn value_and_quantity_cannot_have_opposite_signs() {
        let opposed = transaction(vec![
            split(1, BROKERAGE, 150_000, -10),
            split(2, CHECKING, -150_000, -150_000),
        ]);
        assert!(matches!(
            opposed.validate(&chart()),
            Err(TransactionError::SignMismatch { .. })
        ));
    }

    #[test]
    fn a_split_id_cannot_repeat() {
        let repeated = transaction(vec![
            split(1, GROCERIES, 100, 100),
            split(1, CHECKING, -100, -100),
        ]);
        assert!(matches!(
            repeated.validate(&chart()),
            Err(TransactionError::DuplicateSplit { .. })
        ));
    }

    #[test]
    fn a_total_too_large_to_store_is_an_error_not_a_wraparound() {
        let huge = transaction(vec![
            split(1, GROCERIES, i64::MAX, i64::MAX),
            split(2, CHECKING, i64::MAX, i64::MAX),
        ]);
        assert_eq!(huge.validate(&chart()), Err(TransactionError::Overflow));
    }

    #[test]
    fn reconcile_states_round_trip_through_their_stored_letter() {
        for state in [
            ReconcileState::Unreconciled,
            ReconcileState::Cleared,
            ReconcileState::Reconciled,
        ] {
            assert_eq!(ReconcileState::from_stored(state.as_str()), Some(state));
        }
        assert_eq!(ReconcileState::from_stored("x"), None);
    }

    /// Any number of splits whose last one cancels the rest.
    fn balanced_values() -> impl Strategy<Value = Vec<i64>> {
        proptest::collection::vec(-1_000_000_000_i64..1_000_000_000, 1..8).prop_map(|mut values| {
            let total: i64 = values.iter().sum();
            values.push(-total);
            values
        })
    }

    fn dollar_transaction(values: &[i64]) -> Transaction {
        let splits = values
            .iter()
            .enumerate()
            .map(|(index, value)| {
                let to = if index % 2 == 0 { GROCERIES } else { CHECKING };
                split(index as u128 + 1, to, *value, *value)
            })
            .collect();
        transaction(splits)
    }

    proptest! {
        #[test]
        fn splits_that_cancel_always_validate(values in balanced_values()) {
            prop_assert_eq!(dollar_transaction(&values).validate(&chart()), Ok(()));
        }

        #[test]
        fn any_nudge_to_one_split_is_caught(
            values in balanced_values(),
            index in any::<proptest::sample::Index>(),
            nudge in prop_oneof![-1_000_i64..0, 1_i64..1_000],
        ) {
            let mut nudged = values.clone();
            let at = index.index(nudged.len());
            nudged[at] += nudge;
            prop_assert_eq!(
                dollar_transaction(&nudged).validate(&chart()),
                Err(TransactionError::Unbalanced { imbalance: Amount::from_minor(nudge) })
            );
        }
    }
}
