//! A made-up book spread over many accounts and several years, for measuring reports and for
//! showing them.
//!
//! A household with a small business on the side: pay with tax taken off, a mortgage, two
//! cards paid off each month, savings that earn interest, a business that charges and pays
//! sales tax and hands the difference over each quarter, a few trips paid in euros, and
//! everyday spending across some fifty categories. Income roughly meets spending, so the
//! balances look like a real household's. Checking is reconciled against a statement each
//! month. Every name and figure is invented, and the same seed always makes the same book.
//!
//! With a business of its own beside it (see `sample_business`), the household keeps about two
//! fifths of the transactions, and the small business on the side gives way to the real one:
//! its own invoices, bills and payments take the place of the side business's few transactions.
//! A German household keeps its book in euros and travels in dollars.

use std::collections::{BTreeMap, HashMap};
use std::path::Path;

use books_domain::commodity::known_currency;
use books_domain::{
    Account, AccountId, AccountKind, Amount, Commodity, CommodityId, CommodityKind, Date,
    LotChoiceId, ReconcileState, ReconciliationId, Split, SplitId, Transaction, TransactionId,
};
use books_store::{BookInvesting, LotChoiceRow, ReconciliationRow, StoreError, TradeRow};
use jiff::ToSpan;

use crate::api::{BudgetInput, BudgetPeriodKind, Command};
use crate::app::{App, NewBook, commands, remove_half_made_book};
use crate::environment::{Environment, Identity, SystemEnvironment};
use crate::error::AppError;
use crate::sample::Random;
use crate::sample_business::{Country, HOUSEHOLD_SHARE, business_chart, shown_name};
use crate::sample_invest::Investing;

/// What to make.
#[derive(Clone, Copy, Debug)]
pub struct SpreadSpec {
    /// About how many transactions, all told.
    pub transactions: u32,
    /// Over how many years, ending on `until`.
    pub years: u16,
    pub seed: u64,
    pub until: Date,
    /// How many securities to invest in, with their trades and prices: none for a book
    /// without investments, otherwise at least four.
    pub securities: u16,
}

/// The chart: each account's path, kind, and whether it is a placeholder that only groups
/// others. The euro account holds euros; everything else dollars. A German book names some of
/// them otherwise (see [`shown_name`]): its euro account holds dollars, and the rest euros.
const CHART: &[(&str, AccountKind, bool)] = {
    use AccountKind::{Asset, Equity, Expense, Income, Liability};
    &[
        ("Assets", Asset, true),
        ("Assets:Current", Asset, true),
        ("Assets:Current:Checking", Asset, false),
        ("Assets:Current:Savings", Asset, false),
        ("Assets:Current:Cash", Asset, false),
        ("Assets:Current:Business checking", Asset, false),
        ("Assets:Current:Euro account", Asset, false),
        ("Assets:Investments", Asset, true),
        ("Assets:Investments:Brokerage cash", Asset, false),
        ("Assets:Fixed", Asset, true),
        ("Assets:Fixed:House", Asset, false),
        ("Assets:Fixed:Car", Asset, false),
        ("Assets:Sales tax paid", Asset, false),
        ("Liabilities", Liability, true),
        ("Liabilities:Credit cards", Liability, true),
        ("Liabilities:Credit cards:Visa", Liability, false),
        ("Liabilities:Credit cards:Mastercard", Liability, false),
        ("Liabilities:Loans", Liability, true),
        ("Liabilities:Loans:Mortgage", Liability, false),
        ("Liabilities:Loans:Car loan", Liability, false),
        ("Liabilities:Sales tax collected", Liability, false),
        ("Equity", Equity, true),
        ("Equity:Opening balances", Equity, false),
        ("Income", Income, true),
        ("Income:Salary", Income, false),
        ("Income:Bonus", Income, false),
        ("Income:Interest", Income, false),
        ("Income:Dividends", Income, false),
        ("Income:Freelance", Income, true),
        ("Income:Freelance:Client A", Income, false),
        ("Income:Freelance:Client B", Income, false),
        ("Income:Freelance:Client C", Income, false),
        ("Income:Freelance:Client D", Income, false),
        ("Income:Freelance:Client E", Income, false),
        ("Income:Other income", Income, false),
        ("Expenses", Expense, true),
        ("Expenses:Housing", Expense, true),
        ("Expenses:Housing:Mortgage interest", Expense, false),
        ("Expenses:Housing:Property tax", Expense, false),
        ("Expenses:Housing:Home insurance", Expense, false),
        ("Expenses:Housing:Repairs", Expense, false),
        ("Expenses:Housing:Utilities", Expense, true),
        ("Expenses:Housing:Utilities:Electricity", Expense, false),
        ("Expenses:Housing:Utilities:Water", Expense, false),
        ("Expenses:Housing:Utilities:Gas", Expense, false),
        ("Expenses:Housing:Utilities:Internet", Expense, false),
        ("Expenses:Housing:Utilities:Phone", Expense, false),
        ("Expenses:Food", Expense, true),
        ("Expenses:Food:Groceries", Expense, false),
        ("Expenses:Food:Dining out", Expense, false),
        ("Expenses:Food:Coffee", Expense, false),
        ("Expenses:Transport", Expense, true),
        ("Expenses:Transport:Fuel", Expense, false),
        ("Expenses:Transport:Transit", Expense, false),
        ("Expenses:Transport:Parking", Expense, false),
        ("Expenses:Transport:Car insurance", Expense, false),
        ("Expenses:Transport:Car repairs", Expense, false),
        ("Expenses:Health", Expense, true),
        ("Expenses:Health:Pharmacy", Expense, false),
        ("Expenses:Health:Dentist", Expense, false),
        ("Expenses:Health:Doctor", Expense, false),
        ("Expenses:Health:Optician", Expense, false),
        ("Expenses:Personal", Expense, true),
        ("Expenses:Personal:Clothing", Expense, false),
        ("Expenses:Personal:Haircuts", Expense, false),
        ("Expenses:Personal:Gifts", Expense, false),
        ("Expenses:Personal:Charity", Expense, false),
        ("Expenses:Leisure", Expense, true),
        ("Expenses:Leisure:Books", Expense, false),
        ("Expenses:Leisure:Cinema", Expense, false),
        ("Expenses:Leisure:Streaming", Expense, false),
        ("Expenses:Leisure:Concerts", Expense, false),
        ("Expenses:Leisure:Travel", Expense, true),
        ("Expenses:Leisure:Travel:Flights", Expense, false),
        ("Expenses:Leisure:Travel:Hotels", Expense, false),
        ("Expenses:Kids", Expense, true),
        ("Expenses:Kids:School", Expense, false),
        ("Expenses:Kids:Childcare", Expense, false),
        ("Expenses:Kids:Activities", Expense, false),
        ("Expenses:Business", Expense, true),
        ("Expenses:Business:Office supplies", Expense, false),
        ("Expenses:Business:Software", Expense, false),
        ("Expenses:Business:Business travel", Expense, false),
        ("Expenses:Business:Business meals", Expense, false),
        ("Expenses:Taxes", Expense, true),
        ("Expenses:Taxes:Federal", Expense, false),
        ("Expenses:Taxes:State", Expense, false),
        ("Expenses:Bank fees", Expense, false),
        ("Expenses:Other expenses", Expense, false),
    ]
};

/// Everyday spending: the category, the shops, and a typical amount's range in cents.
const EVERYDAY: &[(&str, &[&str], (i64, i64))] = &[
    (
        "Food:Groceries",
        &[
            "Corner grocer",
            "Hillside Foods",
            "Green Basket",
            "Village bakery",
        ],
        (1_800, 16_000),
    ),
    (
        "Food:Dining out",
        &[
            "Cafe on Main",
            "Noodle bar",
            "The Oak Tavern",
            "Pizza place",
        ],
        (1_200, 9_500),
    ),
    ("Food:Coffee", &["Bean there", "Corner cafe"], (300, 900)),
    (
        "Transport:Fuel",
        &["Fuel stop", "Highway fuel"],
        (3_000, 9_000),
    ),
    ("Transport:Transit", &["City transit"], (250, 1_200)),
    ("Transport:Parking", &["Parking"], (200, 2_500)),
    ("Health:Pharmacy", &["Pharmacy"], (600, 6_000)),
    (
        "Personal:Clothing",
        &["Outfitters", "Shoe shop"],
        (1_500, 15_000),
    ),
    ("Personal:Haircuts", &["Barber"], (1_800, 4_500)),
    ("Personal:Gifts", &["Gift shop"], (1_000, 10_000)),
    ("Leisure:Books", &["Bookshop"], (900, 4_500)),
    ("Leisure:Cinema", &["Cinema"], (1_200, 3_600)),
    ("Leisure:Concerts", &["Concert hall"], (3_000, 12_000)),
    (
        "Kids:Activities",
        &["Swim club", "Music lessons"],
        (1_500, 8_000),
    ),
    ("Business:Business meals", &["Lunch place"], (1_500, 9_000)),
    ("Housing:Repairs", &["Hardware store"], (800, 20_000)),
    (
        "Other expenses",
        &["Post office", "Dry cleaning"],
        (400, 6_000),
    ),
];

/// How the money for everyday spending leaves: the account, and how often in twenty.
const PAYERS: &[(&str, u64)] = &[
    ("Assets:Current:Checking", 8),
    ("Liabilities:Credit cards:Visa", 7),
    ("Liabilities:Credit cards:Mastercard", 3),
    ("Assets:Current:Cash", 2),
];

/// The share of a business sale or purchase charged as sales tax, in hundredths.
const SALES_TAX: i64 = 10;

/// What is planned, as dollars or euros, with the transaction's currency.
pub(crate) struct Planned {
    pub(crate) date: Date,
    pub(crate) description: String,
    /// Whether it is in the other currency: euros in an American book, dollars in a German one.
    pub(crate) euros: bool,
    /// (account, value in the transaction's currency, quantity in the account's commodity).
    pub(crate) splits: Vec<(AccountId, i64, i64)>,
    /// The splits' ids, where a later transaction names one, as a sale names the lots it
    /// chose; empty for fresh ones.
    pub(crate) split_ids: Vec<SplitId>,
    /// For a trade: what kind it is.
    pub(crate) mark: Option<Mark>,
}

/// What a trade was entered as, and the lots a sale chose.
pub(crate) struct Mark {
    pub(crate) kind: &'static str,
    /// What it was entered with, as JSON, as the engine keeps it.
    pub(crate) details: String,
    /// The lots chosen for the first split's shares: each by the split that bought it.
    pub(crate) choices: Vec<(SplitId, i64)>,
}

pub(crate) struct Planner<'a> {
    random: Random,
    ids: &'a HashMap<&'static str, AccountId>,
    made: Vec<Planned>,
    /// What each card owes, to pay it off on the fifth.
    owed: HashMap<AccountId, i64>,
    /// The sales tax charged and paid since it was last handed over.
    collected: i64,
    paid: i64,
    /// What the mortgage still owes.
    mortgage: i64,
    /// Each account's balance so far, in its own commodity, so that money is only moved
    /// where there is some.
    balances: HashMap<AccountId, i64>,
}

impl Planner<'_> {
    fn id(&self, path: &str) -> AccountId {
        self.ids[path]
    }

    fn balance(&self, path: &str) -> i64 {
        self.balance_of(self.id(path))
    }

    pub(crate) fn balance_of(&self, account: AccountId) -> i64 {
        self.balances.get(&account).copied().unwrap_or(0)
    }

    /// Adds a planned transaction, counting what it moves.
    pub(crate) fn push(&mut self, planned: Planned) {
        for (account, _, quantity) in &planned.splits {
            *self.balances.entry(*account).or_default() += quantity;
        }
        self.made.push(planned);
    }

    fn post(&mut self, date: Date, description: &str, splits: &[(&str, i64)]) {
        let splits: Vec<(AccountId, i64, i64)> = splits
            .iter()
            .map(|(path, amount)| (self.id(path), *amount, *amount))
            .collect();
        self.push(Planned {
            date,
            description: description.to_owned(),
            euros: false,
            splits,
            split_ids: Vec::new(),
            mark: None,
        });
    }

    fn spend(&mut self, date: Date, category: &str, shop: &str, amount: i64) {
        let roll = self.random.below(20);
        let mut at = 0;
        let mut payer = PAYERS[0].0;
        for (path, weight) in PAYERS {
            at += weight;
            if roll < at {
                payer = path;
                break;
            }
        }
        let category = format!("Expenses:{category}");
        if payer.contains("Credit cards") {
            *self.owed.entry(self.id(payer)).or_default() += amount;
        }
        self.post(date, shop, &[(&category, amount), (payer, -amount)]);
    }
}

/// The first day of the book.
pub(crate) fn first_day(spec: &SpreadSpec) -> Date {
    let years = i64::from(spec.years.max(1));
    spec.until
        .checked_sub(years.years())
        .and_then(|date| date.checked_add(1.day()))
        .unwrap_or(spec.until)
}

/// The transactions, oldest first. Beside a business of its own, the household makes only its
/// share of them, and none of the side business's.
fn plan(
    spec: &SpreadSpec,
    ids: &HashMap<&'static str, AccountId>,
    mut investing: Option<&mut Investing<'_>>,
    business: Option<Country>,
) -> Vec<Planned> {
    let first = first_day(spec);
    let days = (spec.until - first).get_days().max(0) + 1;
    let months = (i64::from(days) / 30).max(1);
    let side_business = business.is_none();
    // About 28 regular transactions each month, or some 20 without the side business; the rest
    // are everyday spending.
    let (share, regular) = if side_business {
        (100, 28)
    } else {
        (HOUSEHOLD_SHARE, 20)
    };
    let everyday = (i64::from(spec.transactions) * share / 100)
        .saturating_sub(months * regular)
        .max(i64::from(days));
    let per_day = everyday as f64 / f64::from(days);
    // Everyday spending averages about $45; pay is set to cover it with a little over.
    let scale = (per_day / 3.7).max(1.0);
    let scaled = |cents: i64| (cents as f64 * scale) as i64;

    let mut planner = Planner {
        random: Random::new(spec.seed),
        ids,
        made: Vec::new(),
        owed: HashMap::new(),
        collected: 0,
        paid: 0,
        mortgage: 28_000_000,
        balances: HashMap::new(),
    };
    planner.post(
        first,
        "Opening balances",
        &[
            ("Assets:Current:Checking", 500_000),
            ("Assets:Current:Savings", 2_000_000),
            ("Assets:Fixed:House", 35_000_000),
            ("Assets:Fixed:Car", 2_000_000),
            ("Liabilities:Loans:Mortgage", -28_000_000),
            ("Liabilities:Loans:Car loan", -1_500_000),
            ("Equity:Opening balances", -10_000_000),
        ],
    );
    if let Some(investing) = investing.as_mut() {
        investing.open(&mut planner, &scaled);
    }

    let mut car_loan = 1_500_000_i64;
    let mut carried = 0.0_f64;
    for offset in 0..days {
        let Ok(date) = first.checked_add(i64::from(offset).days()) else {
            break;
        };
        let checking = "Assets:Current:Checking";
        match date.day() {
            1 | 15 => {
                let gross = scaled(planner.random.between(425_000, 435_000));
                let federal = gross / 6;
                let state = gross / 20;
                planner.post(
                    date,
                    "Salary",
                    &[
                        (checking, gross - federal - state),
                        ("Expenses:Taxes:Federal", federal),
                        ("Expenses:Taxes:State", state),
                        ("Income:Salary", -gross),
                    ],
                );
                if date.day() == 1 {
                    let interest = planner.mortgage * 4 / 1_200;
                    let principal = (200_000 - interest).max(0).min(planner.mortgage);
                    planner.mortgage -= principal;
                    planner.post(
                        date,
                        "Mortgage payment",
                        &[
                            ("Liabilities:Loans:Mortgage", principal),
                            ("Expenses:Housing:Mortgage interest", interest),
                            (checking, -(principal + interest)),
                        ],
                    );
                }
            }
            5 => {
                for card in [
                    "Liabilities:Credit cards:Visa",
                    "Liabilities:Credit cards:Mastercard",
                ] {
                    let id = planner.id(card);
                    let owed = planner.owed.remove(&id).unwrap_or(0);
                    if owed > 0 {
                        planner.post(date, "Card payment", &[(card, owed), (checking, -owed)]);
                    }
                }
                if car_loan > 0 {
                    let payment = 40_000.min(car_loan);
                    car_loan -= payment;
                    planner.post(
                        date,
                        "Car loan",
                        &[
                            ("Liabilities:Loans:Car loan", payment),
                            (checking, -payment),
                        ],
                    );
                }
            }
            12 => {
                for (bill, low, high) in [
                    ("Electricity", 6_000, 18_000),
                    ("Water", 3_000, 7_000),
                    ("Gas", 2_000, 14_000),
                    ("Internet", 6_000, 6_000),
                    ("Phone", 4_500, 7_500),
                ] {
                    let amount = planner.random.between(low, high);
                    planner.post(
                        date,
                        &format!("{bill} bill"),
                        &[
                            (&format!("Expenses:Housing:Utilities:{bill}"), amount),
                            (checking, -amount),
                        ],
                    );
                }
            }
            14 => {
                let visa = "Liabilities:Credit cards:Visa";
                *planner.owed.entry(planner.id(visa)).or_default() += 1_599;
                planner.post(
                    date,
                    "Streaming",
                    &[("Expenses:Leisure:Streaming", 1_599), (visa, -1_599)],
                );
            }
            20 => {
                // What Checking holds beyond a cushion goes to savings.
                let spare = planner.balance(checking) - scaled(600_000);
                if spare > 0 {
                    let saved = (spare / 2 / 10_000) * 10_000;
                    if saved > 0 {
                        planner.post(
                            date,
                            "Transfer to savings",
                            &[("Assets:Current:Savings", saved), (checking, -saved)],
                        );
                    }
                }
                let interest = planner.random.between(800, 2_400);
                planner.post(
                    date,
                    "Savings interest",
                    &[
                        ("Assets:Current:Savings", interest),
                        ("Income:Interest", -interest),
                    ],
                );
            }
            25 if side_business => {
                let client = ["A", "B", "C", "D", "E"][planner.random.below(5) as usize];
                let net = scaled(planner.random.between(80_000, 240_000));
                let tax = net * SALES_TAX / 100;
                planner.collected += tax;
                planner.post(
                    date,
                    &format!("Invoice paid, client {client}"),
                    &[
                        ("Assets:Current:Business checking", net + tax),
                        (&format!("Income:Freelance:Client {client}"), -net),
                        ("Liabilities:Sales tax collected", -tax),
                    ],
                );
                for (category, shop, low, high) in [
                    ("Office supplies", "Office depot", 1_500, 12_000),
                    ("Software", "Software subscription", 2_000, 6_000),
                ] {
                    let net = planner.random.between(low, high);
                    let tax = net * SALES_TAX / 100;
                    planner.paid += tax;
                    planner.post(
                        date,
                        shop,
                        &[
                            (&format!("Expenses:Business:{category}"), net),
                            ("Assets:Sales tax paid", tax),
                            ("Assets:Current:Business checking", -(net + tax)),
                        ],
                    );
                }
            }
            27 if side_business => {
                // What the business earned beyond what it keeps comes home.
                let business = "Assets:Current:Business checking";
                let spare = planner.balance(business) - scaled(300_000);
                if spare > 0 {
                    let drawn = (spare / 10_000) * 10_000;
                    planner.post(
                        date,
                        "Owner's draw",
                        &[(checking, drawn), (business, -drawn)],
                    );
                }
            }
            28 if side_business && matches!(date.month(), 1 | 4 | 7 | 10) => {
                let (collected, paid) = (planner.collected, planner.paid);
                if collected > 0 || paid > 0 {
                    planner.post(
                        date,
                        "Sales tax return",
                        &[
                            ("Liabilities:Sales tax collected", collected),
                            ("Assets:Sales tax paid", -paid),
                            ("Assets:Current:Business checking", -(collected - paid)),
                        ],
                    );
                    planner.collected = 0;
                    planner.paid = 0;
                }
            }
            _ => {}
        }
        // Once a year: property tax, insurance, a bonus.
        match (date.month(), date.day()) {
            (3, 10) => planner.post(
                date,
                "Property tax",
                &[
                    ("Expenses:Housing:Property tax", 320_000),
                    (checking, -320_000),
                ],
            ),
            (6, 10) => planner.post(
                date,
                "Home insurance",
                &[
                    ("Expenses:Housing:Home insurance", 110_000),
                    (checking, -110_000),
                ],
            ),
            (9, 10) => planner.post(
                date,
                "Car insurance",
                &[
                    ("Expenses:Transport:Car insurance", 85_000),
                    (checking, -85_000),
                ],
            ),
            (12, 15) => {
                let bonus = scaled(300_000);
                planner.post(
                    date,
                    "Bonus",
                    &[(checking, bonus), ("Income:Bonus", -bonus)],
                );
            }
            _ => {}
        }
        // Twice a year, a week away, paid in euros; from Germany, in dollars.
        if matches!((date.month(), date.day()), (5, 2) | (9, 20)) {
            plan_trip(&mut planner, date, business == Some(Country::De));
        }
        // Each Friday, cash from the bank.
        if date.weekday() == jiff::civil::Weekday::Friday {
            let amount = scaled(planner.random.between(4, 10) * 2_000);
            planner.post(
                date,
                "Cash withdrawal",
                &[("Assets:Current:Cash", amount), (checking, -amount)],
            );
        }

        if let Some(investing) = investing.as_mut() {
            investing.day(
                &mut planner,
                date,
                usize::try_from(offset).unwrap_or(0),
                &scaled,
            );
        }

        carried += per_day;
        let today = carried.floor() as i64;
        carried -= today as f64;
        for _ in 0..today {
            let (category, shops, (low, high)) =
                EVERYDAY[planner.random.below(EVERYDAY.len() as u64) as usize];
            // Beside a real business, which pays for its own meals, the household's lunches out
            // are its own.
            let category = match category {
                "Business:Business meals" if !side_business => "Food:Dining out",
                category => category,
            };
            let shop = shops[planner.random.below(shops.len() as u64) as usize];
            let amount = planner.random.between(low, high);
            planner.spend(date, category, shop, amount);
        }
    }
    planner.made
}

/// A week away: euros bought, then spent on hotels, meals and getting about. From a German
/// book, dollars are bought and spent in America, and the euro account holds them.
fn plan_trip(planner: &mut Planner<'_>, date: Date, from_germany: bool) {
    // The book's currency to the cent for each of the other's, as a fraction of 10,000.
    let rate = if from_germany {
        planner.random.between(8_700, 9_500)
    } else {
        planner.random.between(10_500, 11_200)
    };
    let euros = 100_000_i64;
    let dollars = euros * rate / 10_000;
    planner.post(
        date,
        if from_germany {
            "Dollars for the trip"
        } else {
            "Euros for the trip"
        },
        &[("Assets:Current:Checking", -dollars)],
    );
    // The dollars leave Checking and the euros arrive: one transaction in dollars, whose
    // euro side holds euros.
    let last = planner.made.pop().expect("just planned");
    let euro = planner.id("Assets:Current:Euro account");
    let splits = vec![last.splits[0], (euro, dollars, euros)];
    *planner.balances.entry(euro).or_default() += euros;
    planner.made.push(Planned { splits, ..last });
    let mut left = euros;
    let shops = if from_germany {
        [
            ("Leisure:Travel:Hotels", "Bayside Motor Inn"),
            ("Food:Dining out", "Lakeshore Diner"),
            ("Transport:Transit", "City subway"),
            ("Food:Dining out", "Corner coffee house"),
            ("Leisure:Travel:Hotels", "Bayside Motor Inn"),
        ]
    } else {
        [
            ("Leisure:Travel:Hotels", "Hotel du Port"),
            ("Food:Dining out", "Brasserie"),
            ("Transport:Transit", "Metro"),
            ("Food:Dining out", "Cafe"),
            ("Leisure:Travel:Hotels", "Hotel du Port"),
        ]
    };
    for (offset, (category, shop)) in shops.iter().enumerate() {
        let Ok(day) = date.checked_add((offset as i64 + 1).days()) else {
            continue;
        };
        let spent = (planner.random.between(2_000, 20_000)).min(left);
        if spent <= 0 {
            break;
        }
        left -= spent;
        let expense = planner.id(&format!("Expenses:{category}"));
        // In euros: the euro account gives what was spent; the expense, kept in dollars,
        // takes it at the rate the euros were bought at. From Germany the other way round.
        planner.push(Planned {
            date: day,
            description: (*shop).to_owned(),
            euros: true,
            splits: vec![
                (expense, spent, spent * rate / 10_000),
                (euro, -spent, -spent),
            ],
            split_ids: Vec::new(),
            mark: None,
        });
    }
}

/// Checking's monthly statements up to `before`, each by its date with the splits it covers
/// and what they move. A statement covers what reached the bank in its month: a line in a
/// month's last three days reaches it in the next, unless that month's statement is not yet in.
fn statements(
    transactions: &[Transaction],
    checking: AccountId,
    before: Date,
) -> Vec<(Date, Vec<(SplitId, i64)>)> {
    let mut by_date: BTreeMap<Date, Vec<(SplitId, i64)>> = BTreeMap::new();
    for transaction in transactions {
        let date = transaction.post_date;
        if date >= before {
            continue;
        }
        let month_end = date.last_of_month();
        let late = date.day() > month_end.day() - 3;
        let next_end = month_end
            .checked_add(1.day())
            .map(|next| next.last_of_month());
        let statement = match next_end {
            Ok(next) if late && next < before => next,
            _ => month_end,
        };
        for split in &transaction.splits {
            if split.account == checking {
                by_date
                    .entry(statement)
                    .or_default()
                    .push((split.id, split.quantity.minor()));
            }
        }
    }
    by_date.into_iter().collect()
}

impl App {
    /// Makes a book of made-up transactions spread over many accounts in `dir`, and opens it.
    pub fn create_spread_sample(
        dir: &Path,
        spec: &SpreadSpec,
        identity: Identity,
    ) -> Result<App, AppError> {
        Self::create_spread_sample_with(dir, spec, identity, Box::new(SystemEnvironment))
    }

    pub fn create_spread_sample_with(
        dir: &Path,
        spec: &SpreadSpec,
        identity: Identity,
        environment: Box<dyn Environment>,
    ) -> Result<App, AppError> {
        Self::create_spread(dir, spec, None, identity, environment)
    }

    /// Makes the spread sample's book, with a business of its own beside the household where
    /// one is asked for.
    pub(crate) fn create_spread(
        dir: &Path,
        spec: &SpreadSpec,
        business: Option<Country>,
        identity: Identity,
        environment: Box<dyn Environment>,
    ) -> Result<App, AppError> {
        let book = NewBook {
            name: "Sample household and business".to_owned(),
            currency: business.map_or("USD", Country::currency).to_owned(),
            starter_accounts: false,
        };
        let mut app = App::create_with(dir, &book, identity, environment)?;
        if let Err(error) = app.write_spread(spec, business) {
            drop(app);
            remove_half_made_book(dir);
            return Err(error);
        }
        Ok(app)
    }

    fn write_spread(
        &mut self,
        spec: &SpreadSpec,
        business: Option<Country>,
    ) -> Result<(), AppError> {
        let usd = self.book()?.base_currency;
        // The other currency: euros, or for a German book dollars.
        let other = business.map_or("EUR", Country::foreign);
        let euro = known_currency(other).expect("the other currency is a known one");
        let eur = Commodity::new(
            CommodityId::from_uuid(self.environment.new_uuid()),
            CommodityKind::Currency,
            euro.code,
            euro.name,
            euro.scale(),
        )?;

        // The household's chart, less the side business where a real one takes its place,
        // and the business's own accounts after it.
        let side_business = |path: &&str| {
            business.is_none()
                || !(path.starts_with("Income:Freelance")
                    || matches!(
                        *path,
                        "Liabilities:Sales tax collected" | "Assets:Sales tax paid"
                    ))
        };
        let chart: Vec<(&'static str, AccountKind, bool)> = CHART
            .iter()
            .copied()
            .filter(|(path, _, _)| side_business(path))
            .chain(business.map(business_chart).unwrap_or_default())
            .collect();
        let mut ids: HashMap<&'static str, AccountId> = HashMap::new();
        let mut accounts: Vec<(Account, i64)> = Vec::new();
        let mut positions: HashMap<Option<AccountId>, i64> = HashMap::new();
        for (path, kind, placeholder) in chart {
            let (parent_path, name) = match path.rsplit_once(':') {
                Some((parent, name)) => (Some(parent), name),
                None => (None, path),
            };
            let parent = parent_path.map(|parent| ids[parent]);
            let id = AccountId::from_uuid(self.environment.new_uuid());
            ids.insert(path, id);
            let position = positions.entry(parent).or_default();
            let foreign = path.ends_with("Euro account")
                || business.is_some_and(|country| country.in_foreign(path));
            accounts.push((
                Account {
                    id,
                    parent,
                    name: shown_name(path, business, name).to_owned(),
                    code: None,
                    kind,
                    commodity: if foreign { eur.id } else { usd },
                    placeholder,
                    hidden: false,
                    description: String::new(),
                    notes: String::new(),
                },
                *position,
            ));
            *position += 1;
        }

        // A German household has no investments: the securities are American, and so are the
        // rules they are taxed by.
        let securities = if business == Some(Country::De) {
            0
        } else {
            spec.securities
        };
        let mut investing = if securities > 0 {
            Some(Investing::new(
                self.environment.as_ref(),
                spec.seed,
                securities,
                first_day(spec),
                spec.until,
                usd,
                eur.id,
                &ids,
            )?)
        } else {
            None
        };
        let planned = plan(spec, &ids, investing.as_mut(), business);
        // Everything is reconciled to the end of the month before last: Checking against a
        // statement each month, the other accounts marked reconciled without a record of each,
        // as a GnuCash book's are.
        let this_month = spec.until.first_of_month();
        let reconciled_before = this_month.checked_sub(1.month()).unwrap_or(this_month);
        let mut transactions = Vec::with_capacity(planned.len());
        let mut marks = Vec::new();
        let mut choices = Vec::new();
        for planned in planned {
            // Trades are left unreconciled, so that they can be opened and changed as trades.
            let state = if planned.date < reconciled_before && planned.mark.is_none() {
                ReconcileState::Reconciled
            } else {
                ReconcileState::Unreconciled
            };
            let id = TransactionId::from_uuid(self.environment.new_uuid());
            let splits: Vec<Split> = planned
                .splits
                .into_iter()
                .enumerate()
                .map(|(at, (account, value, quantity))| Split {
                    id: planned
                        .split_ids
                        .get(at)
                        .copied()
                        .unwrap_or_else(|| SplitId::from_uuid(self.environment.new_uuid())),
                    account,
                    value: Amount::from_minor(value),
                    quantity: Amount::from_minor(quantity),
                    memo: String::new(),
                    action: String::new(),
                    reconcile: state,
                })
                .collect();
            if let Some(mark) = planned.mark {
                for (lot, quantity) in mark.choices {
                    choices.push(LotChoiceRow {
                        id: LotChoiceId::from_uuid(self.environment.new_uuid()),
                        txn: id,
                        split: splits[0].id,
                        lot_split: lot,
                        quantity,
                    });
                }
                marks.push(TradeRow {
                    id,
                    kind: mark.kind.to_owned(),
                    details: mark.details,
                });
            }
            transactions.push(Transaction {
                id,
                post_date: planned.date,
                currency: if planned.euros { eur.id } else { usd },
                description: planned.description,
                number: None,
                notes: String::new(),
                splits,
            });
        }

        let new = self.change(commands::BOOK_SAMPLE, &transactions.len().to_string());
        let entered = new.stamp.at;
        let mut reconciliations = Vec::new();
        let mut balance = 0_i64;
        for (statement_date, splits) in statements(
            &transactions,
            ids["Assets:Current:Checking"],
            reconciled_before,
        ) {
            let moved: i64 = splits.iter().map(|(_, quantity)| quantity).sum();
            reconciliations.push((
                ReconciliationRow {
                    id: ReconciliationId::from_uuid(self.environment.new_uuid()),
                    account: ids["Assets:Current:Checking"],
                    statement_date,
                    opening_balance: Amount::from_minor(balance),
                    closing_balance: Amount::from_minor(balance + moved),
                    splits: i64::try_from(splits.len()).unwrap_or(i64::MAX),
                    statement: None,
                    document_id: None,
                    finished_by: new.stamp.actor.clone(),
                    finished_at: entered,
                },
                splits,
            ));
            balance += moved;
        }
        self.store.write(&new, |writer| {
            writer.insert_commodity(&eur)?;
            if let Some(investing) = &investing {
                for commodity in &investing.commodities {
                    writer.insert_commodity(commodity)?;
                }
            }
            for (account, position) in &accounts {
                writer.insert_account(account, *position)?;
            }
            if let Some(investing) = &investing {
                for (account, position) in &investing.accounts {
                    writer.insert_account(account, *position)?;
                }
                for (account, setting) in &investing.settings {
                    writer.set_account_investing(*account, setting)?;
                }
                writer.set_book_investing(&BookInvesting {
                    cost_basis: "fifo".to_owned(),
                    tax_rules: "us".to_owned(),
                })?;
                for price in &investing.prices {
                    writer.insert_price(price)?;
                }
            }
            for transaction in &transactions {
                writer.insert_transaction(transaction, entered)?;
            }
            for mark in &marks {
                writer.put_trade(mark)?;
            }
            for choice in &choices {
                writer.insert_lot_choice(choice)?;
            }
            for (reconciliation, splits) in &reconciliations {
                writer.insert_reconciliation(reconciliation)?;
                for (split, _) in splits {
                    writer.reconcile_split(*split, reconciliation.id)?;
                }
            }
            Ok::<_, StoreError>(())
        })?;

        let prices_kept = investing.is_some();
        drop(investing);
        if let Some(country) = business {
            self.write_business(spec, country, &ids, eur.id, prices_kept)?;
        }
        // A budget for this year and the one before, each from the twelve months before it.
        for year in [spec.until.year() - 1, spec.until.year()] {
            self.dispatch(Command::CreateBudget(BudgetInput {
                name: year.to_string(),
                notes: None,
                period: BudgetPeriodKind::Month,
                starts_on: format!("{year:04}-01"),
                periods: 12,
                from_last_year: true,
            }))?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_planned_transaction_balances_and_the_same_seed_plans_the_same() {
        let ids: HashMap<&'static str, AccountId> = CHART
            .iter()
            .enumerate()
            .map(|(index, (path, _, _))| {
                (
                    *path,
                    AccountId::from_uuid(uuid::Uuid::from_u128(index as u128 + 1)),
                )
            })
            .collect();
        let spec = SpreadSpec {
            transactions: 2_000,
            years: 2,
            seed: 3,
            until: Date::constant(2026, 11, 20),
            securities: 0,
        };
        let first = plan(&spec, &ids, None, None);
        let again = plan(&spec, &ids, None, None);
        assert_eq!(first.len(), again.len());
        assert!((1_800..=2_400).contains(&first.len()), "{}", first.len());
        for planned in &first {
            let total: i64 = planned.splits.iter().map(|(_, value, _)| value).sum();
            assert_eq!(total, 0, "{}", planned.description);
        }
        // Nothing posts to a placeholder.
        let placeholders: Vec<AccountId> = CHART
            .iter()
            .filter(|(_, _, placeholder)| *placeholder)
            .map(|(path, _, _)| ids[path])
            .collect();
        assert!(first.iter().all(|planned| {
            planned
                .splits
                .iter()
                .all(|(account, _, _)| !placeholders.contains(account))
        }));
    }
}
