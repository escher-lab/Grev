//! A made-up household book of any size, for measuring speed and for showing the app.
//!
//! Every name and figure is invented, and the same seed always makes the same book. Every
//! transaction passes through Checking, so that one register holds all of them: the case
//! the interface has to stay fast for. The transactions are written as one change set,
//! as an import is, so even 100,000 of them take seconds.

use std::path::Path;

use grev_domain::{
    AccountId, Amount, CommodityId, Date, ReconcileState, Split, SplitId, Transaction,
    TransactionId,
};
use grev_store::StoreError;
use jiff::ToSpan;

use crate::app::{App, NewBook, commands, remove_half_made_book};
use crate::environment::{Environment, Identity, SystemEnvironment};
use crate::error::AppError;

/// What to make.
#[derive(Clone, Copy, Debug)]
pub struct SampleSpec {
    /// How many transactions, all of them in Checking.
    pub transactions: u32,
    /// The same seed makes the same book.
    pub seed: u64,
    /// The date of the latest transaction, typically today.
    pub until: Date,
}

/// About eight transactions a day: a busy household, or a small shop.
const PER_DAY: u32 = 8;

/// Kinds of everyday spending: the account, what the shops are called, and the range of
/// a typical amount in cents.
const SPENDING: &[(&str, &[&str], (i64, i64))] = &[
    (
        "Groceries",
        &[
            "Corner grocer",
            "Hillside Foods",
            "Farmers’ market",
            "Green Basket",
            "Village bakery",
            "Weekly shop",
        ],
        (800, 18_000),
    ),
    (
        "Dining out",
        &[
            "Café on Main",
            "Noodle bar",
            "The Oak Tavern",
            "Pizza place",
            "Fish and chips",
            "Sushi counter",
        ],
        (1_200, 9_500),
    ),
    (
        "Transport",
        &[
            "City transit",
            "Fuel",
            "Parking",
            "Bike repair",
            "Rail tickets",
        ],
        (250, 8_500),
    ),
    (
        "Entertainment",
        &[
            "Cinema",
            "Bookshop",
            "Streaming",
            "Concert tickets",
            "Museum",
        ],
        (900, 12_000),
    ),
    (
        "Health",
        &["Pharmacy", "Dentist", "Optician"],
        (600, 24_000),
    ),
    (
        "Other expenses",
        &[
            "Hardware store",
            "Post office",
            "Gift",
            "Charity donation",
            "Dry cleaning",
        ],
        (400, 15_000),
    ),
];

/// Every shop a sample book's spending goes to.
pub(crate) fn shops() -> Vec<&'static str> {
    SPENDING
        .iter()
        .flat_map(|(_, shops, _)| shops.iter().copied())
        .collect()
}

impl App {
    /// Makes a book of made-up transactions in `dir`, and opens it.
    pub fn create_sample(
        dir: &Path,
        spec: &SampleSpec,
        identity: Identity,
    ) -> Result<App, AppError> {
        Self::create_sample_with(dir, spec, identity, Box::new(SystemEnvironment))
    }

    pub fn create_sample_with(
        dir: &Path,
        spec: &SampleSpec,
        identity: Identity,
        environment: Box<dyn Environment>,
    ) -> Result<App, AppError> {
        let book = NewBook {
            name: "Sample household".to_owned(),
            currency: "USD".to_owned(),
            chart: Some("household".to_owned()),
        };
        let mut app = App::create_with(dir, &book, identity, environment)?;
        if let Err(error) = app.write_sample(spec) {
            drop(app);
            remove_half_made_book(dir);
            return Err(error);
        }
        Ok(app)
    }

    fn write_sample(&mut self, spec: &SampleSpec) -> Result<(), AppError> {
        let rows = self.store.read().accounts()?;
        let named = |name: &str| -> Result<AccountId, AppError> {
            rows.iter()
                .find(|row| !row.account.placeholder && row.account.name == name)
                .map(|row| row.account.id)
                .ok_or_else(|| AppError::AccountNotFound {
                    reference: name.to_owned(),
                })
        };
        let accounts = SampleAccounts {
            checking: named("Checking")?,
            savings: named("Savings")?,
            cash: named("Cash")?,
            card: named("Credit card")?,
            salary: named("Salary")?,
            housing: named("Housing")?,
            utilities: named("Utilities")?,
            spending: SPENDING
                .iter()
                .map(|(name, shops, range)| Ok::<_, AppError>((named(name)?, *shops, *range)))
                .collect::<Result<_, _>>()?,
        };
        let currency = rows
            .iter()
            .find(|row| row.account.id == accounts.checking)
            .map(|row| row.account.commodity)
            .ok_or_else(|| AppError::AccountNotFound {
                reference: "Checking".to_owned(),
            })?;

        let mut new_id = || self.environment.new_uuid();
        let transactions = plan_sample(spec, &accounts, currency, &mut new_id);

        let new = self.change(commands::BOOK_SAMPLE, &spec.transactions.to_string());
        let entered = new.stamp.at;
        self.store.write(&new, |writer| {
            for transaction in &transactions {
                writer.insert_transaction(transaction, entered)?;
            }
            Ok::<_, StoreError>(())
        })?;
        Ok(())
    }
}

struct SampleAccounts {
    checking: AccountId,
    savings: AccountId,
    cash: AccountId,
    card: AccountId,
    salary: AccountId,
    housing: AccountId,
    utilities: AccountId,
    spending: Vec<(AccountId, &'static [&'static str], (i64, i64))>,
}

/// The transactions, oldest first. Spread evenly over as many days as they need, ending
/// on `spec.until`, with the regular ones (pay, rent, bills) on their days of the month.
fn plan_sample(
    spec: &SampleSpec,
    accounts: &SampleAccounts,
    currency: CommodityId,
    new_id: &mut impl FnMut() -> uuid::Uuid,
) -> Vec<Transaction> {
    let total = u64::from(spec.transactions);
    let days = total.div_ceil(u64::from(PER_DAY)).max(1);
    let first = spec
        .until
        .checked_sub(i64::try_from(days - 1).unwrap_or(0).days())
        .unwrap_or(spec.until);
    let mut random = Random::new(spec.seed);
    let mut cheque = 1000_u32;
    let mut made = Vec::with_capacity(spec.transactions as usize);

    for day in 0..days {
        // This day's share, so that the days add up to exactly the total asked for.
        let quota = (day + 1) * total / days - day * total / days;
        let Ok(date) = first.checked_add(i64::try_from(day).unwrap_or(0).days()) else {
            break;
        };
        let age = days - 1 - day;
        let state = if age > 45 {
            ReconcileState::Reconciled
        } else if age > 10 && random.below(5) > 0 {
            ReconcileState::Cleared
        } else {
            ReconcileState::Unreconciled
        };

        let mut regular: Vec<(&str, Option<String>, AccountId, i64)> = Vec::new();
        match date.day() {
            1 => {
                regular.push((
                    "Salary",
                    None,
                    accounts.salary,
                    random.between(1_180_000, 1_220_000),
                ));
                cheque += 1;
                regular.push(("Rent", Some(cheque.to_string()), accounts.housing, -245_000));
            }
            15 => regular.push((
                "Salary",
                None,
                accounts.salary,
                random.between(1_180_000, 1_220_000),
            )),
            5 => regular.push((
                "Credit card payment",
                None,
                accounts.card,
                -random.between(30_000, 150_000),
            )),
            12 => regular.push((
                "Electricity and water",
                None,
                accounts.utilities,
                -random.between(12_000, 42_000),
            )),
            20 => regular.push(("Transfer to savings", None, accounts.savings, -50_000)),
            _ => {}
        }

        for index in 0..quota {
            let (description, number, other, amount) = match regular.get(index as usize) {
                Some((description, number, other, amount)) => {
                    ((*description).to_owned(), number.clone(), *other, *amount)
                }
                None if random.below(20) == 0 => (
                    "Cash withdrawal".to_owned(),
                    None,
                    accounts.cash,
                    -random.between(1, 10) * 2_000,
                ),
                None => {
                    let (account, shops, (low, high)) =
                        &accounts.spending[random.below(accounts.spending.len() as u64) as usize];
                    let shop = shops[random.below(shops.len() as u64) as usize];
                    (
                        shop.to_owned(),
                        None,
                        *account,
                        -random.between(*low, *high),
                    )
                }
            };
            made.push(Transaction {
                id: TransactionId::from_uuid(new_id()),
                post_date: date,
                currency,
                description,
                number,
                notes: String::new(),
                splits: vec![
                    Split {
                        id: SplitId::from_uuid(new_id()),
                        account: accounts.checking,
                        value: Amount::from_minor(amount),
                        quantity: Amount::from_minor(amount),
                        memo: String::new(),
                        action: String::new(),
                        reconcile: state,
                    },
                    Split {
                        id: SplitId::from_uuid(new_id()),
                        account: other,
                        value: Amount::from_minor(-amount),
                        quantity: Amount::from_minor(-amount),
                        memo: String::new(),
                        action: String::new(),
                        reconcile: ReconcileState::Unreconciled,
                    },
                ],
            });
        }
    }
    made
}

/// SplitMix64: small, fast and the same everywhere, which is all a made-up book needs.
/// Not for anything that must be unpredictable.
pub(crate) struct Random(u64);

impl Random {
    pub(crate) fn new(seed: u64) -> Self {
        Self(seed)
    }

    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// A whole number from 0 up to, but not including, `bound`.
    pub(crate) fn below(&mut self, bound: u64) -> u64 {
        self.next() % bound.max(1)
    }

    /// A whole number from `low` to `high`, both included.
    pub(crate) fn between(&mut self, low: i64, high: i64) -> i64 {
        let span = u64::try_from(high - low).unwrap_or(0) + 1;
        low + i64::try_from(self.below(span)).unwrap_or(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_same_seed_makes_the_same_numbers() {
        let mut first = Random::new(7);
        let mut second = Random::new(7);
        let a: Vec<u64> = (0..5).map(|_| first.next()).collect();
        let b: Vec<u64> = (0..5).map(|_| second.next()).collect();
        assert_eq!(a, b);
        assert_ne!(Random::new(8).next(), a[0]);
        for _ in 0..1000 {
            let value = first.between(-3, 3);
            assert!((-3..=3).contains(&value));
        }
    }
}
