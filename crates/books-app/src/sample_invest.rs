//! The investments of the spread sample.
//!
//! A brokerage holding invented companies, bought each month and now and then sold, some
//! oldest lots first and some by the lots chosen; dividends each quarter, some paid out and
//! some reinvested; a position held from before the book began; shares sold and bought back
//! within days; capital returned; shares moved to a second broker; an IRA holding two funds at
//! their average cost; and a share listed in euros, bought from the euro account.
//!
//! With three companies or more at the brokerage, they also meet the corporate actions: the
//! first splits two for one, and later spins off a company of its own; the second splits one
//! for five, paid in cash for what falls short of a whole share, and later merges into the
//! first, for its shares and cash. Each security's prices follow what was done to it.
//!
//! Every working day has a price for each security and for three currencies: a seeded random
//! walk in whole ten-thousandths, so the same seed makes the same prices on any computer. Most
//! are marked as fetched, one security's are typed once a month, and another's stop three weeks
//! before the end, to show an old price. Every name and figure is invented.

use std::collections::{HashMap, HashSet};

use books_domain::commodity::known_currency;
use books_domain::{
    Account, AccountId, AccountKind, Commodity, CommodityId, CommodityKind, Date, Price, PriceId,
    PriceSource, Rounding, Scale, SplitId,
};
use books_store::{AccountInvesting, PriceRow};
use jiff::ToSpan;
use jiff::civil::Weekday;
use serde_json::json;

use crate::environment::Environment;
use crate::error::AppError;
use crate::sample::Random;
use crate::sample_spread::{Mark, Planned, Planner};

/// The first word of an invented company's name, and the second, with what it does.
const FIRST: &[&str] = &[
    "Amberlow",
    "Brackenfold",
    "Cobblestone",
    "Duskwater",
    "Elmsworth",
    "Fernhollow",
    "Glimmerbrook",
    "Hollowmere",
    "Ivywick",
    "Jasperfield",
    "Larchmoor",
    "Mossbank",
    "Nettlecombe",
    "Pebblewick",
    "Quillbrook",
    "Rushmere",
    "Sorrelby",
    "Thistledown",
    "Umberfield",
    "Wrenwick",
    "Yewcastle",
    "Zinnford",
];
const SECOND: &[&str] = &[
    "Industries",
    "Foods",
    "Energy",
    "Systems",
    "Health",
    "Logistics",
    "Materials",
    "Software",
    "Mining",
    "Retail",
    "Telecom",
    "Utilities",
];

/// Where a security is held.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Place {
    Brokerage,
    Ira,
    Euro,
}

struct Security {
    commodity: Commodity,
    account: AccountId,
    place: Place,
    /// Its price on each day from the first, in ten-thousandths of its currency.
    prices: Vec<i64>,
    /// The days it is listed, from the first: a company spun off starts late, and one merged
    /// away stops.
    listed: std::ops::Range<usize>,
    /// What it pays each quarter for each share, in ten-thousandths; nought for nothing.
    dividend: i64,
    reinvest: bool,
    /// Whether its account sells the lots chosen rather than the oldest.
    chosen: bool,
}

/// A lot as the sample keeps it, to know what can be sold and what moved shares cost.
#[derive(Clone)]
struct HeldLot {
    split: SplitId,
    shares: i64,
    cost: i64,
}

/// When the corporate actions happen, and the company the spin-off makes.
#[derive(Clone, Copy)]
struct Actions {
    reverse_on: Date,
    split_on: Date,
    spin_on: Date,
    merge_on: Date,
    /// The company spun off, among the securities.
    spun: usize,
}

/// The part of the first company's cost that passes to the company it spins off, as the
/// person would type it, and as a fraction.
const SPUN_SHARE: &str = "12.5";
const SPUN_PART: (i64, i64) = (25, 200);

/// What the investments add to the book, and the state of their planning.
pub(crate) struct Investing<'a> {
    environment: &'a dyn Environment,
    random: Random,
    first: Date,
    until: Date,
    usd: CommodityId,
    eur: CommodityId,
    securities: Vec<Security>,
    /// The securities and the further currencies, to add to the book.
    pub(crate) commodities: Vec<Commodity>,
    /// The new accounts, each with its place among its siblings.
    pub(crate) accounts: Vec<(Account, i64)>,
    pub(crate) settings: Vec<(AccountId, AccountInvesting)>,
    pub(crate) prices: Vec<PriceRow>,
    brokerage_cash: AccountId,
    ira_cash: AccountId,
    euro_account: AccountId,
    dividends: AccountId,
    euro_dividends: AccountId,
    opening: AccountId,
    savings: AccountId,
    /// The account at the second broker, and the brokerage security moved there.
    second: AccountId,
    moved: usize,
    move_on: Date,
    lots: HashMap<AccountId, Vec<HeldLot>>,
    /// What each purchase this month may spend.
    allotment: i64,
    /// Shares sold to be bought back, by security.
    bought_back: HashMap<usize, i64>,
    actions: Option<Actions>,
}

impl<'a> Investing<'a> {
    /// The securities, accounts and prices, and the planning ready to start.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new(
        environment: &'a dyn Environment,
        seed: u64,
        count: u16,
        first: Date,
        until: Date,
        usd: CommodityId,
        eur: CommodityId,
        ids: &HashMap<&'static str, AccountId>,
    ) -> Result<Self, AppError> {
        let mut random = Random::new(seed ^ 0x5EED_1A7E);
        let new_account = |parent: AccountId, name: &str, commodity: CommodityId, kind| Account {
            id: AccountId::from_uuid(environment.new_uuid()),
            parent: Some(parent),
            name: name.to_owned(),
            code: None,
            kind,
            commodity,
            placeholder: false,
            hidden: false,
            description: String::new(),
            notes: String::new(),
        };
        let investments = ids["Assets:Investments"];
        let mut accounts: Vec<(Account, i64)> = Vec::new();
        let group = |name: &str, position: i64, accounts: &mut Vec<(Account, i64)>| {
            let account = Account {
                placeholder: true,
                ..new_account(investments, name, usd, AccountKind::Asset)
            };
            let id = account.id;
            accounts.push((account, position));
            id
        };
        // Brokerage cash comes first among the investments, as the chart has it.
        let brokerage = group("Brokerage", 1, &mut accounts);
        let second_broker = group("Second broker", 2, &mut accounts);
        let ira = group("IRA", 3, &mut accounts);
        let euro_broker = group("Euro broker", 4, &mut accounts);
        let ira_cash_account = new_account(ira, "IRA cash", usd, AccountKind::Asset);
        let ira_cash = ira_cash_account.id;
        accounts.push((ira_cash_account, 0));
        let euro_dividends_account =
            new_account(ids["Income"], "Foreign dividends", eur, AccountKind::Income);
        let euro_dividends = euro_dividends_account.id;
        accounts.push((euro_dividends_account, 100));

        let mut commodities = Vec::new();
        for code in ["GBP", "CAD"] {
            let known = known_currency(code).expect("a known currency");
            commodities.push(Commodity::new(
                CommodityId::from_uuid(environment.new_uuid()),
                CommodityKind::Currency,
                known.code,
                known.name,
                known.scale(),
            )?);
        }

        let days = usize::try_from((until - first).get_days().max(0) + 1).unwrap_or(0);
        let walk = |random: &mut Random, start: i64| {
            let mut price = start;
            let mut prices = Vec::with_capacity(days);
            for _ in 0..days {
                prices.push(price);
                // A step of up to 1.8% down or 1.9% up, rounded to the ten-thousandth.
                price = (price + price * random.between(-180, 190) / 10_000).max(10_000);
            }
            prices
        };

        // At least one of each place: the IRA's two funds, the euro share, the rest at the
        // brokerage.
        let at_brokerage = usize::from(count.max(4)) - 3;
        let mut securities = Vec::new();
        let mut settings = Vec::new();
        let mut codes = HashSet::new();
        let mut positions: HashMap<AccountId, i64> = HashMap::new();
        for index in 0..at_brokerage + 3 {
            let (name, code, exchange, places, place) = if index < at_brokerage {
                let first_word = FIRST[index % FIRST.len()];
                let second_word = SECOND[(index * 7 + index / FIRST.len()) % SECOND.len()];
                let mut code = format!(
                    "{}{}",
                    first_word[..2].to_uppercase(),
                    second_word[..2].to_uppercase()
                );
                let mut extra = 1;
                while !codes.insert(code.clone()) {
                    code = format!("{}{extra}", &code[..4]);
                    extra += 1;
                }
                let exchange = if index % 2 == 0 { "NYSE" } else { "NASDAQ" };
                (
                    format!("{first_word} {second_word}"),
                    code,
                    exchange,
                    3,
                    Place::Brokerage,
                )
            } else if index == at_brokerage {
                (
                    "Mossbank Total Market Index Fund".to_owned(),
                    "MBTMX".to_owned(),
                    "FUND",
                    4,
                    Place::Ira,
                )
            } else if index == at_brokerage + 1 {
                (
                    "Rushmere Bond Index Fund".to_owned(),
                    "RUBDX".to_owned(),
                    "FUND",
                    4,
                    Place::Ira,
                )
            } else {
                (
                    "Kettleby Optik AG".to_owned(),
                    "KTOP".to_owned(),
                    "XETRA",
                    3,
                    Place::Euro,
                )
            };
            let commodity = Commodity::new(
                CommodityId::from_uuid(environment.new_uuid()),
                CommodityKind::Security,
                &code,
                &name,
                Scale::new(places)?,
            )?
            .listed_on(exchange)?;
            let parent = match place {
                Place::Brokerage => brokerage,
                Place::Ira => ira,
                Place::Euro => euro_broker,
            };
            let account = new_account(parent, &code, commodity.id, AccountKind::Asset);
            let position = positions.entry(parent).or_insert(1);
            accounts.push((account.clone(), *position));
            *position += 1;
            let start = if place == Place::Ira {
                random.between(200_000, 900_000)
            } else {
                random.between(150_000, 2_500_000)
            };
            let prices = walk(&mut random, start);
            // Two in three pay a dividend: 0.4% to 0.9% of the first price each quarter.
            let dividend = if index % 3 == 1 && place == Place::Brokerage {
                0
            } else {
                start * random.between(40, 90) / 10_000
            };
            let chosen = place == Place::Brokerage && index % 5 == 2;
            let setting = match place {
                Place::Ira => Some(AccountInvesting {
                    cost_basis: Some("average".to_owned()),
                    tax: "deferred".to_owned(),
                    role: String::new(),
                }),
                _ if chosen => Some(AccountInvesting {
                    cost_basis: Some("chosen".to_owned()),
                    tax: "taxable".to_owned(),
                    role: String::new(),
                }),
                _ => None,
            };
            if let Some(setting) = setting {
                settings.push((account.id, setting));
            }
            securities.push(Security {
                commodity: commodity.clone(),
                account: account.id,
                place,
                prices,
                listed: 0..days,
                dividend,
                reinvest: place == Place::Ira || index % 4 == 0,
                chosen,
            });
            commodities.push(commodity);
        }

        // The corporate actions, where there are companies enough that none of them is the
        // one moved to the second broker.
        let on = |fraction: i32| {
            let day = (until - first).get_days() * fraction / 100;
            let month = first
                .checked_add(i64::from(day).days())
                .map(|date| date.first_of_month())
                .unwrap_or(first);
            // In November the second company is sold and bought back within days, holding
            // nothing between: its actions, and the others, fall in December instead.
            let month = if month.month() == 11 {
                month.checked_add(1.month()).unwrap_or(month)
            } else {
                month
            };
            month.checked_add(11.days()).unwrap_or(month)
        };
        let offset_of = |date: Date| usize::try_from((date - first).get_days().max(0)).unwrap_or(0);
        let actions = if at_brokerage >= 3 {
            let (reverse_on, split_on, spin_on, merge_on) = (on(25), on(40), on(60), on(80));
            // The prices follow: halved by the split, five times by the reverse split, less
            // what passed to the company spun off, and none once merged away.
            for (from, numerator, denominator, index) in [
                (offset_of(split_on), 1, 2, 0),
                (offset_of(reverse_on), 5, 1, 1),
            ] {
                for price in securities[index].prices.iter_mut().skip(from) {
                    *price = (*price * numerator / denominator).max(1);
                }
            }
            let spin_offset = offset_of(spin_on);
            let parent = securities[0]
                .prices
                .get(spin_offset)
                .copied()
                .unwrap_or(10_000);
            // One new share for four old, worth together an eighth of the old ones.
            let start = (parent / 2).max(10_000);
            for price in securities[0].prices.iter_mut().skip(spin_offset) {
                *price = (*price * 7 / 8).max(1);
            }
            securities[1].listed = 0..offset_of(merge_on);
            let mut code = "WEHO".to_owned();
            let mut extra = 1;
            while !codes.insert(code.clone()) {
                code = format!("WEH{extra}");
                extra += 1;
            }
            let commodity = Commodity::new(
                CommodityId::from_uuid(environment.new_uuid()),
                CommodityKind::Security,
                &code,
                "Westmarch Holdings",
                Scale::new(3)?,
            )?
            .listed_on("NYSE")?;
            let account = new_account(brokerage, &code, commodity.id, AccountKind::Asset);
            let position = positions.entry(brokerage).or_insert(1);
            accounts.push((account.clone(), *position));
            let walked = walk(&mut random, start);
            let mut prices = vec![start; spin_offset];
            prices.extend(walked.into_iter().take(days.saturating_sub(spin_offset)));
            securities.push(Security {
                commodity: commodity.clone(),
                account: account.id,
                place: Place::Brokerage,
                prices,
                listed: spin_offset..days,
                dividend: 0,
                reinvest: false,
                chosen: false,
            });
            commodities.push(commodity);
            Some(Actions {
                reverse_on,
                split_on,
                spin_on,
                merge_on,
                spun: securities.len() - 1,
            })
        } else {
            None
        };
        settings.push((
            ira_cash,
            AccountInvesting {
                cost_basis: None,
                tax: "deferred".to_owned(),
                role: String::new(),
            },
        ));

        // Half the shares of a brokerage security move to the second broker half way through.
        let moved = 3.min(at_brokerage - 1);
        let second_account = new_account(
            second_broker,
            &securities[moved].commodity.code,
            securities[moved].commodity.id,
            AccountKind::Asset,
        );
        let second = second_account.id;
        accounts.push((second_account, 1));
        let half = (until - first).get_days() / 2;
        let move_on = first
            .checked_add(i64::from(half).days())
            .map(|date| date.first_of_month())
            .unwrap_or(first);

        let mut investing = Investing {
            environment,
            random,
            first,
            until,
            usd,
            eur,
            securities,
            commodities,
            accounts,
            settings,
            prices: Vec::new(),
            brokerage_cash: ids["Assets:Investments:Brokerage cash"],
            ira_cash,
            euro_account: ids["Assets:Current:Euro account"],
            dividends: ids["Income:Dividends"],
            euro_dividends,
            opening: ids["Equity:Opening balances"],
            savings: ids["Assets:Current:Savings"],
            second,
            moved,
            move_on,
            lots: HashMap::new(),
            allotment: 0,
            bought_back: HashMap::new(),
            actions,
        };
        investing.write_prices()?;
        Ok(investing)
    }

    /// A price for each working day: each security's, and the euro's, pound's and Canadian
    /// dollar's in dollars.
    fn write_prices(&mut self) -> Result<(), AppError> {
        let days = self
            .securities
            .first()
            .map_or(0, |security| security.prices.len());
        let mut rates = Vec::new();
        for (code, start) in [("EUR", 10_800), ("GBP", 12_700), ("CAD", 7_400)] {
            let commodity = if code == "EUR" {
                self.eur
            } else {
                self.commodities
                    .iter()
                    .find(|commodity| commodity.code == code)
                    .map(|commodity| commodity.id)
                    .expect("added above")
            };
            let mut rate = start;
            let mut walk = Vec::with_capacity(days);
            for _ in 0..days {
                walk.push(rate);
                rate = (rate + rate * self.random.between(-30, 30) / 10_000).max(1_000);
            }
            rates.push((commodity, walk));
        }
        let stale_from = self.until.checked_sub(21.days()).unwrap_or(self.until);
        for offset in 0..days {
            let Ok(date) = self
                .first
                .checked_add(i64::try_from(offset).unwrap_or(0).days())
            else {
                break;
            };
            if matches!(date.weekday(), Weekday::Saturday | Weekday::Sunday) {
                continue;
            }
            let month_end = date
                .checked_add(1.day())
                .and_then(|next| {
                    let next = if next.weekday() == Weekday::Saturday {
                        next.checked_add(2.days())?
                    } else {
                        next
                    };
                    Ok(next.month() != date.month())
                })
                .unwrap_or(true);
            for (index, security) in self.securities.iter().enumerate() {
                if !security.listed.contains(&offset) {
                    continue;
                }
                let source = match index {
                    4 => PriceSource::Typed,
                    _ => PriceSource::Eodhd,
                };
                if index == 4 && !month_end {
                    continue;
                }
                if index == 5 && date >= stale_from {
                    continue;
                }
                let currency = if security.place == Place::Euro {
                    self.eur
                } else {
                    self.usd
                };
                self.prices.push(PriceRow {
                    id: PriceId::from_uuid(self.environment.new_uuid()),
                    commodity: security.commodity.id,
                    currency,
                    date,
                    price: Price::new(security.prices[offset], 10_000)?,
                    source,
                });
            }
            for (commodity, walk) in &rates {
                self.prices.push(PriceRow {
                    id: PriceId::from_uuid(self.environment.new_uuid()),
                    commodity: *commodity,
                    currency: self.usd,
                    date,
                    price: Price::new(walk[offset], 10_000)?,
                    source: PriceSource::Ecb,
                });
            }
        }
        Ok(())
    }

    fn new_split(&self) -> SplitId {
        SplitId::from_uuid(self.environment.new_uuid())
    }

    fn held(&self, account: AccountId) -> i64 {
        self.lots
            .get(&account)
            .map_or(0, |lots| lots.iter().map(|lot| lot.shares).sum())
    }

    /// What shares are worth at a price in ten-thousandths, in cents, rounded half away from
    /// nought, as the engine works out a trade's money from its price.
    fn value_of(&self, security: usize, shares: i64, price: i64) -> i64 {
        let places = u32::from(self.securities[security].commodity.scale.places());
        let denominator = 10_i128.pow(places) * 100;
        Rounding::HalfAwayFromZero
            .divide(i128::from(shares) * i128::from(price), denominator)
            .and_then(|value| i64::try_from(value).ok())
            .unwrap_or(0)
    }

    /// How many shares money buys at a price, rounded down.
    fn shares_for(&self, security: usize, money: i64, price: i64) -> i64 {
        let places = u32::from(self.securities[security].commodity.scale.places());
        let wide = i128::from(money) * 10_i128.pow(places) * 100 / i128::from(price.max(1));
        i64::try_from(wide).unwrap_or(0)
    }

    fn shares_text(&self, security: usize, shares: i64) -> String {
        books_domain::Amount::from_minor(shares)
            .to_decimal(self.securities[security].commodity.scale)
    }

    /// Takes shares from an account's lots: the ones chosen, then the oldest. Gives what they
    /// cost, worked out as the engine does.
    fn take(&mut self, account: AccountId, shares: i64, chosen: &[(SplitId, i64)]) -> i64 {
        let lots = self.lots.entry(account).or_default();
        let mut cost = 0;
        let mut wanted = shares;
        let cut = |lot: &mut HeldLot, take: i64| {
            let part = if take == lot.shares {
                lot.cost
            } else {
                Rounding::HalfAwayFromZero
                    .divide(
                        i128::from(lot.cost) * i128::from(take),
                        i128::from(lot.shares),
                    )
                    .and_then(|part| i64::try_from(part).ok())
                    .unwrap_or(0)
            };
            lot.shares -= take;
            lot.cost -= part;
            part
        };
        for (split, take) in chosen {
            if let Some(lot) = lots.iter_mut().find(|lot| lot.split == *split) {
                let take = (*take).min(lot.shares).min(wanted);
                cost += cut(lot, take);
                wanted -= take;
            }
        }
        for lot in lots.iter_mut() {
            if wanted == 0 {
                break;
            }
            let take = lot.shares.min(wanted);
            if take > 0 {
                cost += cut(lot, take);
                wanted -= take;
            }
        }
        lots.retain(|lot| lot.shares > 0);
        cost
    }

    /// Before the first day: money for the brokerage and the IRA, euros for the share listed
    /// in euros, and a position held from long before.
    pub(crate) fn open(&mut self, planner: &mut Planner<'_>, scaled: &dyn Fn(i64) -> i64) {
        let brokerage = scaled(3_000_000);
        let ira = scaled(1_500_000);
        let euros = 800_000;
        let dollars = euros * 108 / 100;
        planner.push(Planned {
            date: self.first,
            description: "Opening balances, investments".to_owned(),
            euros: false,
            splits: vec![
                (self.brokerage_cash, brokerage, brokerage),
                (self.ira_cash, ira, ira),
                (self.euro_account, dollars, euros),
                (
                    self.opening,
                    -(brokerage + ira + dollars),
                    -(brokerage + ira + dollars),
                ),
            ],
            split_ids: Vec::new(),
            mark: None,
        });

        // A hundred shares of the first security, bought five years before the book began
        // for half what they are worth.
        let shares = 100 * 1_000;
        let cost = self.value_of(0, shares, self.securities[0].prices[0]) / 2;
        let acquired = self.first.checked_sub(5.years()).unwrap_or(self.first);
        let split = self.new_split();
        let account = self.securities[0].account;
        self.lots.entry(account).or_default().push(HeldLot {
            split,
            shares,
            cost,
        });
        let code = self.securities[0].commodity.code.clone();
        planner.push(Planned {
            date: self.first,
            description: format!("Opening position {} {code}", shares / 1_000),
            euros: false,
            splits: vec![(account, cost, shares), (self.opening, -cost, -cost)],
            split_ids: vec![split, self.new_split()],
            mark: Some(Mark {
                kind: "opening",
                details: json!({
                    "account": account.to_string(),
                    "shares": self.shares_text(0, shares),
                    "total": cents(cost),
                    "cash": self.opening.to_string(),
                    "acquired": acquired.to_string(),
                })
                .to_string(),
                choices: Vec::new(),
            }),
        });
    }

    /// The day's trades.
    pub(crate) fn day(
        &mut self,
        planner: &mut Planner<'_>,
        date: Date,
        offset: usize,
        scaled: &dyn Fn(i64) -> i64,
    ) {
        let (month, day) = (date.month(), date.day());
        let brokers = self
            .securities
            .iter()
            .filter(|security| security.place == Place::Brokerage)
            .count();
        if day == 1 {
            // What the brokerage holds is spread over the month's purchases, about two for
            // each security, most of which happen.
            let cash = planner.balance_of(self.brokerage_cash);
            let purchases = i64::try_from(brokers * 2).unwrap_or(1).max(1);
            self.allotment = (cash * 85 / 100 / purchases).max(0);
        }
        if day == 2 {
            for (cash, amount) in [
                (self.brokerage_cash, scaled(80_000)),
                (self.ira_cash, scaled(25_000)),
            ] {
                if planner.balance_of(self.savings) > scaled(500_000) + amount {
                    planner.push(plain(
                        date,
                        "Transfer to investments",
                        &[(cash, amount), (self.savings, -amount)],
                    ));
                }
            }
        }
        if date == self.move_on {
            self.move_shares(planner, date);
        }
        if let Some(actions) = self.actions {
            if date == actions.reverse_on {
                self.reverse_split(planner, 1, date, offset);
            }
            if date == actions.split_on {
                self.split(planner, 0, date);
            }
            if date == actions.spin_on {
                self.spin_off(planner, 0, actions.spun, date);
            }
            if date == actions.merge_on {
                self.merge(planner, 1, 0, date, offset);
            }
        }
        for index in 0..self.securities.len() {
            if !self.securities[index].listed.contains(&offset) {
                continue;
            }
            let place = self.securities[index].place;
            let quarter_end = matches!(month, 3 | 6 | 9 | 12);
            match place {
                Place::Brokerage => {
                    let first_buy = 3 + (index % 9) as i8;
                    let second_buy = 16 + (index % 11) as i8;
                    if (day == first_buy || day == second_buy) && self.random.below(10) < 8 {
                        let money = self.allotment;
                        self.buy(planner, index, date, offset, money, self.brokerage_cash);
                    }
                    if day == 22 && (i64::from(month) + index as i64) % 6 == 0 {
                        let held = self.held(self.securities[index].account);
                        self.sell(planner, index, date, offset, held * 3 / 10);
                    }
                    if index == 1 && (month, day) == (11, 10) {
                        let held = self.held(self.securities[index].account);
                        if held > 0 {
                            self.sell(planner, index, date, offset, held);
                            self.bought_back.insert(index, held);
                        }
                    }
                    if index == 1
                        && (month, day) == (11, 20)
                        && let Some(shares) = self.bought_back.remove(&index)
                    {
                        let price = self.securities[index].prices[offset];
                        let money = self.value_of(index, shares, price);
                        self.buy(planner, index, date, offset, money, self.brokerage_cash);
                    }
                    if index == 2 && (month, day) == (6, 30) {
                        self.return_capital(planner, index, date);
                    }
                    if quarter_end && day == 15 {
                        self.dividend(planner, index, date, offset);
                    }
                }
                Place::Ira => {
                    if day == 10 {
                        let cash = planner.balance_of(self.ira_cash);
                        let share = if self.securities[index].commodity.code == "MBTMX" {
                            60
                        } else {
                            40
                        };
                        let money = cash * share / 100;
                        self.buy(planner, index, date, offset, money, self.ira_cash);
                    }
                    if quarter_end && day == 20 {
                        self.dividend(planner, index, date, offset);
                    }
                    if (month, day) == (1, 15) && self.securities[index].commodity.code == "RUBDX" {
                        let held = self.held(self.securities[index].account);
                        self.sell(planner, index, date, offset, held / 10);
                    }
                }
                Place::Euro => {
                    if matches!((month, day), (2, 10) | (8, 10)) {
                        let money = self.random.between(30_000, 60_000);
                        if planner.balance_of(self.euro_account) >= money {
                            self.buy(planner, index, date, offset, money, self.euro_account);
                        }
                    }
                    if (month, day) == (5, 20) {
                        self.dividend(planner, index, date, offset);
                    }
                }
            }
        }
    }

    /// Buys what `money` buys, fees included, paid from `cash`.
    fn buy(
        &mut self,
        planner: &mut Planner<'_>,
        index: usize,
        date: Date,
        offset: usize,
        money: i64,
        cash: AccountId,
    ) {
        if money < 2_000 || planner.balance_of(cash) < money {
            return;
        }
        let security = &self.securities[index];
        let price = security.prices[offset];
        let fees = if security.place == Place::Brokerage && self.random.below(10) < 3 {
            495
        } else {
            0
        };
        let shares = self.shares_for(index, money - fees, price);
        if shares <= 0 {
            return;
        }
        let gross = self.value_of(index, shares, price);
        let cost = gross + fees;
        let account = self.securities[index].account;
        let split = self.new_split();
        self.lots.entry(account).or_default().push(HeldLot {
            split,
            shares,
            cost,
        });
        let euros = self.securities[index].place == Place::Euro;
        let mut details = json!({
            "account": account.to_string(),
            "shares": self.shares_text(index, shares),
            "price": price_text(price),
            "cash": cash.to_string(),
        });
        if fees > 0 {
            details["fees"] = json!(cents(fees));
        }
        planner.push(Planned {
            date,
            description: format!(
                "Buy {} {}",
                trimmed(&self.shares_text(index, shares)),
                self.securities[index].commodity.code
            ),
            euros,
            splits: vec![(account, cost, shares), (cash, -cost, -cost)],
            split_ids: vec![split, self.new_split()],
            mark: Some(Mark {
                kind: "buy",
                details: details.to_string(),
                choices: Vec::new(),
            }),
        });
    }

    /// Sells shares into the account's cash: the newest lots where the account chooses them.
    fn sell(
        &mut self,
        planner: &mut Planner<'_>,
        index: usize,
        date: Date,
        offset: usize,
        shares: i64,
    ) {
        let account = self.securities[index].account;
        let shares = shares.min(self.held(account));
        if shares <= 0 {
            return;
        }
        let price = self.securities[index].prices[offset];
        let gross = self.value_of(index, shares, price);
        let fees = if self.securities[index].place == Place::Brokerage
            && self.random.below(10) < 3
            && gross > 495
        {
            495
        } else {
            0
        };
        let proceeds = gross - fees;
        let chosen: Vec<(SplitId, i64)> = if self.securities[index].chosen {
            let mut left = shares;
            let mut chosen = Vec::new();
            for lot in self.lots.get(&account).into_iter().flatten().rev() {
                if left == 0 {
                    break;
                }
                let take = lot.shares.min(left);
                chosen.push((lot.split, take));
                left -= take;
            }
            chosen
        } else {
            Vec::new()
        };
        self.take(account, shares, &chosen);
        let cash = if self.securities[index].place == Place::Ira {
            self.ira_cash
        } else {
            self.brokerage_cash
        };
        let mut details = json!({
            "account": account.to_string(),
            "shares": self.shares_text(index, shares),
            "price": price_text(price),
            "cash": cash.to_string(),
        });
        if fees > 0 {
            details["fees"] = json!(cents(fees));
        }
        planner.push(Planned {
            date,
            description: format!(
                "Sell {} {}",
                trimmed(&self.shares_text(index, shares)),
                self.securities[index].commodity.code
            ),
            euros: false,
            splits: vec![(account, -proceeds, -shares), (cash, proceeds, proceeds)],
            split_ids: vec![self.new_split(), self.new_split()],
            mark: Some(Mark {
                kind: "sell",
                details: details.to_string(),
                choices: chosen,
            }),
        });
    }

    /// A quarter's dividend on the shares held: reinvested, or paid into cash.
    fn dividend(&mut self, planner: &mut Planner<'_>, index: usize, date: Date, offset: usize) {
        let security = &self.securities[index];
        let account = security.account;
        let held = self.held(account);
        let per_share = security.dividend;
        if held <= 0 || per_share <= 0 {
            return;
        }
        let amount = self.value_of(index, held, per_share);
        if amount <= 0 {
            return;
        }
        let code = security.commodity.code.clone();
        let euros = security.place == Place::Euro;
        let (cash, income) = match security.place {
            Place::Brokerage => (self.brokerage_cash, self.dividends),
            Place::Ira => (self.ira_cash, self.dividends),
            Place::Euro => (self.euro_account, self.euro_dividends),
        };
        if security.reinvest {
            let shares = self.shares_for(index, amount, security.prices[offset]);
            if shares > 0 {
                let split = self.new_split();
                self.lots.entry(account).or_default().push(HeldLot {
                    split,
                    shares,
                    cost: amount,
                });
                planner.push(Planned {
                    date,
                    description: format!(
                        "Dividend reinvested in {} {code}",
                        trimmed(&self.shares_text(index, shares))
                    ),
                    euros,
                    splits: vec![(account, amount, shares), (income, -amount, -amount)],
                    split_ids: vec![split, self.new_split()],
                    mark: Some(Mark {
                        kind: "reinvest",
                        details: json!({
                            "account": account.to_string(),
                            "shares": self.shares_text(index, shares),
                            "total": cents(amount),
                            "income": income.to_string(),
                        })
                        .to_string(),
                        choices: Vec::new(),
                    }),
                });
                return;
            }
        }
        planner.push(Planned {
            date,
            description: format!("Dividend {code}"),
            euros,
            splits: vec![
                (account, 0, 0),
                (cash, amount, amount),
                (income, -amount, -amount),
            ],
            split_ids: Vec::new(),
            mark: Some(Mark {
                kind: "dividend",
                details: json!({
                    "account": account.to_string(),
                    "total": cents(amount),
                    "cash": cash.to_string(),
                    "income": income.to_string(),
                })
                .to_string(),
                choices: Vec::new(),
            }),
        });
    }

    /// Thirty cents a share paid back out of what the shares cost.
    fn return_capital(&mut self, planner: &mut Planner<'_>, index: usize, date: Date) {
        let account = self.securities[index].account;
        let held = self.held(account);
        let returned = self.value_of(index, held, 3_000);
        if returned <= 0 {
            return;
        }
        // The lots' cost goes down by their share of it, as the engine spreads it.
        let total: i64 = self.held(account);
        let lots = self.lots.entry(account).or_default();
        let count = lots.len();
        let mut given = 0;
        for (at, lot) in lots.iter_mut().enumerate() {
            let mut part = if at + 1 == count {
                returned - given
            } else {
                Rounding::HalfAwayFromZero
                    .divide(
                        i128::from(returned) * i128::from(lot.shares),
                        i128::from(total),
                    )
                    .and_then(|part| i64::try_from(part).ok())
                    .unwrap_or(0)
            };
            part = part.min(lot.cost);
            lot.cost -= part;
            given += part;
        }
        let code = self.securities[index].commodity.code.clone();
        planner.push(Planned {
            date,
            description: format!("Return of capital {code}"),
            euros: false,
            splits: vec![
                (account, -returned, 0),
                (self.brokerage_cash, returned, returned),
            ],
            split_ids: Vec::new(),
            mark: Some(Mark {
                kind: "return_of_capital",
                details: json!({
                    "account": account.to_string(),
                    "total": cents(returned),
                    "cash": self.brokerage_cash.to_string(),
                })
                .to_string(),
                choices: Vec::new(),
            }),
        });
    }

    /// Two new shares for each one held. Each lot's shares double, and its cost stays.
    fn split(&mut self, planner: &mut Planner<'_>, index: usize, date: Date) {
        let account = self.securities[index].account;
        let held = self.held(account);
        if held <= 0 {
            return;
        }
        self.scale_lots(account, held * 2, 2, 1);
        let code = self.securities[index].commodity.code.clone();
        planner.push(Planned {
            date,
            description: format!("Split 2 for 1 {code}"),
            euros: false,
            splits: vec![(account, 0, held)],
            split_ids: Vec::new(),
            mark: Some(Mark {
                kind: "split",
                details: json!({
                    "account": account.to_string(),
                    "ratioNew": "2",
                    "ratioOld": "1",
                })
                .to_string(),
                choices: Vec::new(),
            }),
        });
    }

    /// One new share for each five held, and cash for what falls short of a whole share: a
    /// small sale whose cost is its part of the whole, taken from the newest lots first.
    fn reverse_split(
        &mut self,
        planner: &mut Planner<'_>,
        index: usize,
        date: Date,
        offset: usize,
    ) {
        let account = self.securities[index].account;
        let held = self.held(account);
        let whole = self.securities[index].commodity.scale.units_per_whole();
        let exact = held / 5;
        let kept = exact - exact % whole;
        // The shares not kept, at the day's price for one new share.
        let fraction = held - kept * 5;
        let price = self.securities[index].prices[offset];
        let cash = Rounding::HalfAwayFromZero
            .divide(
                i128::from(fraction) * i128::from(price),
                i128::from(whole) * 100 * 5,
            )
            .and_then(|cash| i64::try_from(cash).ok())
            .unwrap_or(0);
        let paid = fraction > 0 && cash > 0;
        // Without cash, the shares keep the places the security has.
        let after = if paid { kept } else { exact };
        if after <= 0 {
            return;
        }
        if paid {
            let total: i64 = self
                .lots
                .get(&account)
                .into_iter()
                .flatten()
                .map(|lot| lot.cost)
                .sum();
            let fraction_cost = Rounding::HalfAwayFromZero
                .divide(i128::from(total) * i128::from(fraction), i128::from(held))
                .and_then(|cost| i64::try_from(cost).ok())
                .unwrap_or(0)
                .clamp(0, total);
            let mut owed = fraction_cost;
            for lot in self.lots.entry(account).or_default().iter_mut().rev() {
                let cut = lot.cost.min(owed);
                lot.cost -= cut;
                owed -= cut;
            }
        }
        self.scale_lots(account, after, 1, 5);
        let code = self.securities[index].commodity.code.clone();
        let mut splits = vec![(account, 0, after - held)];
        let mut details = json!({
            "account": account.to_string(),
            "ratioNew": "1",
            "ratioOld": "5",
        });
        if paid {
            splits.push((account, -cash, 0));
            splits.push((self.brokerage_cash, cash, cash));
            details["total"] = json!(cents(cash));
            details["cash"] = json!(self.brokerage_cash.to_string());
        }
        planner.push(Planned {
            date,
            description: format!("Split 1 for 5 {code}"),
            euros: false,
            splits,
            split_ids: Vec::new(),
            mark: Some(Mark {
                kind: "split",
                details: details.to_string(),
                choices: Vec::new(),
            }),
        });
    }

    /// The lots' shares scaled by a ratio, as the engine scales them: each rounds down, the
    /// newest takes what is left of `after`, and where fewer are kept than the rounding gives,
    /// the newest give them up first. A lot left with none passes its cost to the next older
    /// that kept some, or else to the oldest that did.
    fn scale_lots(&mut self, account: AccountId, after: i64, new: i64, old: i64) {
        let lots = self.lots.entry(account).or_default();
        let mut lefts: Vec<i64> = lots.iter().map(|lot| lot.shares * new / old).collect();
        let rounded: i64 = lefts.iter().sum();
        if after >= rounded {
            if let Some(left) = lefts.last_mut() {
                *left += after - rounded;
            }
        } else {
            let mut short = rounded - after;
            for left in lefts.iter_mut().rev() {
                let cut = (*left).min(short);
                *left -= cut;
                short -= cut;
            }
        }
        let mut carried = 0;
        for (lot, left) in lots.iter_mut().zip(lefts).rev() {
            lot.shares = left;
            if left == 0 {
                carried += std::mem::take(&mut lot.cost);
            } else {
                lot.cost += std::mem::take(&mut carried);
            }
        }
        // Where no older lot kept shares, the oldest that did takes what is left.
        if let Some(oldest) = lots.iter_mut().find(|lot| lot.shares > 0) {
            oldest.cost += carried;
        }
        lots.retain(|lot| lot.shares > 0);
    }

    /// A company spun off: one new share for each four held, an eighth of each lot's cost
    /// passing to the new shares, which keep the lot's date.
    fn spin_off(&mut self, planner: &mut Planner<'_>, index: usize, spun: usize, date: Date) {
        let account = self.securities[index].account;
        let into = self.securities[spun].account;
        let held = self.held(account);
        let received = held / 4;
        if received <= 0 {
            return;
        }
        let lots = self.lots.entry(account).or_default().clone();
        let cost: i64 = lots.iter().map(|lot| lot.cost).sum();
        let passing = Rounding::HalfAwayFromZero
            .divide(
                i128::from(cost) * i128::from(SPUN_PART.0),
                i128::from(SPUN_PART.1),
            )
            .and_then(|passing| i64::try_from(passing).ok())
            .unwrap_or(0)
            .clamp(0, cost);
        let mut placing = Placing::new(received, held);
        let mut passed = 0;
        let mut new_lots = Vec::new();
        for (at, lot) in lots.iter().enumerate() {
            let last = at + 1 == lots.len();
            let moving = if last {
                passing - passed
            } else {
                share(passing, lot.cost, cost)
            }
            .clamp(0, lot.cost);
            passed += moving;
            if let Some((shares, cost)) = placing.place(lot.shares, moving, last) {
                new_lots.push(HeldLot {
                    split: lot.split,
                    shares,
                    cost,
                });
            }
            if let Some(held_lot) = self
                .lots
                .entry(account)
                .or_default()
                .iter_mut()
                .find(|held_lot| held_lot.split == lot.split)
            {
                held_lot.cost -= moving;
            }
        }
        self.lots.entry(into).or_default().extend(new_lots);
        let (code, new_code) = (
            self.securities[index].commodity.code.clone(),
            self.securities[spun].commodity.code.clone(),
        );
        planner.push(Planned {
            date,
            description: format!("Spin-off of {new_code} from {code}"),
            euros: false,
            splits: vec![(account, -passing, 0), (into, passing, received)],
            split_ids: Vec::new(),
            mark: Some(Mark {
                kind: "spin_off",
                details: json!({
                    "account": account.to_string(),
                    "shares": self.shares_text(spun, received),
                    "toAccount": into.to_string(),
                    "costShare": SPUN_SHARE,
                })
                .to_string(),
                choices: Vec::new(),
            }),
        });
    }

    /// One company merged into another: for each old share, new shares worth nine tenths of
    /// its price and a fifth of it in cash. Each lot carries over with its date, less the part
    /// of its cost the cash takes, which is sold.
    fn merge(
        &mut self,
        planner: &mut Planner<'_>,
        index: usize,
        into_index: usize,
        date: Date,
        offset: usize,
    ) {
        let from = self.securities[index].account;
        let into = self.securities[into_index].account;
        let held = self.held(from);
        if held <= 0 {
            return;
        }
        let old_price = self.securities[index].prices[offset];
        let new_price = self.securities[into_index].prices[offset].max(1);
        // Both kept to the same places: new shares are old ones at nine tenths of the ratio.
        let received = i64::try_from(
            i128::from(held) * i128::from(old_price) * 9 / (i128::from(new_price) * 10),
        )
        .unwrap_or(0);
        let cash = self.value_of(index, held, old_price) / 5;
        if received <= 0 || cash <= 0 {
            return;
        }
        let new_value = self.value_of(into_index, received, new_price);
        let lots = self.lots.remove(&from).unwrap_or_default();
        let mut placing = Placing::new(received, held);
        let mut new_lots = Vec::new();
        for (at, lot) in lots.iter().enumerate() {
            let last = at + 1 == lots.len();
            let to_cash = share(lot.cost, cash, cash + new_value);
            if let Some((shares, cost)) = placing.place(lot.shares, lot.cost - to_cash, last) {
                new_lots.push(HeldLot {
                    split: lot.split,
                    shares,
                    cost,
                });
            }
        }
        self.lots.entry(into).or_default().extend(new_lots);
        let (code, new_code) = (
            self.securities[index].commodity.code.clone(),
            self.securities[into_index].commodity.code.clone(),
        );
        planner.push(Planned {
            date,
            description: format!("Merger of {code} into {new_code}"),
            euros: false,
            splits: vec![
                (from, -(new_value + cash), -held),
                (into, new_value, received),
                (self.brokerage_cash, cash, cash),
            ],
            split_ids: Vec::new(),
            mark: Some(Mark {
                kind: "merger",
                details: json!({
                    "account": from.to_string(),
                    "shares": self.shares_text(into_index, received),
                    "price": price_text(new_price),
                    "total": cents(cash),
                    "cash": self.brokerage_cash.to_string(),
                    "toAccount": into.to_string(),
                })
                .to_string(),
                choices: Vec::new(),
            }),
        });
    }

    /// Half the shares of one security move to the second broker, with what they cost.
    fn move_shares(&mut self, planner: &mut Planner<'_>, date: Date) {
        let index = self.moved;
        let from = self.securities[index].account;
        let shares = self.held(from) / 2;
        if shares <= 0 {
            return;
        }
        let cost = self.take(from, shares, &[]);
        let code = self.securities[index].commodity.code.clone();
        planner.push(Planned {
            date,
            description: format!("Move {} {code}", trimmed(&self.shares_text(index, shares))),
            euros: false,
            splits: vec![(from, -cost, -shares), (self.second, cost, shares)],
            split_ids: Vec::new(),
            mark: Some(Mark {
                kind: "move",
                details: json!({
                    "account": from.to_string(),
                    "shares": self.shares_text(index, shares),
                    "toAccount": self.second.to_string(),
                })
                .to_string(),
                choices: Vec::new(),
            }),
        });
    }
}

/// `amount` times `part` over `whole`, rounded half away from nought, as the engine shares cost.
fn share(amount: i64, part: i64, whole: i64) -> i64 {
    if whole == 0 {
        return 0;
    }
    Rounding::HalfAwayFromZero
        .divide(i128::from(amount) * i128::from(part), i128::from(whole))
        .and_then(|shared| i64::try_from(shared).ok())
        .unwrap_or(0)
}

/// New shares placed among the lots they come from, as the engine places them: in proportion
/// to each lot's shares, rounded down, the last taking the rest; a lot given none passes its
/// cost to the next.
struct Placing {
    new: i64,
    old: i64,
    placed: i64,
    pending: i64,
}

impl Placing {
    fn new(new: i64, old: i64) -> Self {
        Placing {
            new,
            old,
            placed: 0,
            pending: 0,
        }
    }

    fn place(&mut self, shares: i64, cost: i64, last: bool) -> Option<(i64, i64)> {
        let placing = if last {
            self.new - self.placed
        } else if self.old > 0 {
            i64::try_from(i128::from(self.new) * i128::from(shares) / i128::from(self.old))
                .unwrap_or(0)
        } else {
            0
        };
        self.placed += placing;
        let cost = cost + std::mem::take(&mut self.pending);
        if placing > 0 {
            Some((placing, cost))
        } else {
            self.pending = cost;
            None
        }
    }
}

/// A transaction of money between accounts that hold dollars.
fn plain(date: Date, description: &str, splits: &[(AccountId, i64)]) -> Planned {
    Planned {
        date,
        description: description.to_owned(),
        euros: false,
        splits: splits
            .iter()
            .map(|(account, amount)| (*account, *amount, *amount))
            .collect(),
        split_ids: Vec::new(),
        mark: None,
    }
}

/// Cents as decimal text.
fn cents(amount: i64) -> String {
    books_domain::Amount::from_minor(amount).to_decimal(Scale::new(2).expect("two places"))
}

/// A price in ten-thousandths as decimal text.
fn price_text(price: i64) -> String {
    Price::new(price, 10_000)
        .map(|price| price.to_decimal(0, 4))
        .unwrap_or_default()
}

/// Decimal text without the zeros that end it.
fn trimmed(text: &str) -> String {
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        text.to_owned()
    }
}
