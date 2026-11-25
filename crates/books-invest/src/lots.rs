//! Lots and sales, worked out from the transactions.

use std::collections::HashMap;

use books_domain::{AccountId, Amount, CommodityId, Date, Rounding, SplitId, TransactionId};

use crate::model::{Event, Holding, Inputs, Method};

/// Shares bought together, and what is left of them.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Lot {
    /// The split that bought it, which names it. A lot keeps its name when some or all of its
    /// shares move to another account; there it is a lot of that account.
    pub id: SplitId,
    pub account: AccountId,
    pub commodity: CommodityId,
    /// When its shares were acquired, for how long they have been held. A lot that moved
    /// keeps the date it was bought.
    pub acquired: Date,
    /// The transaction that brought it into this account, and when.
    pub opened: TransactionId,
    pub opened_on: Date,
    /// The currency its cost is counted in.
    pub currency: CommodityId,
    /// What came into this account, and what it cost.
    pub quantity: i64,
    pub cost: i64,
    /// What is left of it, and what that cost.
    pub left: i64,
    pub left_cost: i64,
    /// When the last of it went.
    pub closed: Option<Date>,
}

/// What one sale took from one lot, and what that part brought.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Disposal {
    pub sale: TransactionId,
    pub date: Date,
    pub account: AccountId,
    pub commodity: CommodityId,
    /// The lot the shares came from; `None` for shares sold beyond what the account held, and
    /// for capital returned beyond what the shares had cost.
    pub lot: Option<SplitId>,
    /// When those shares were acquired.
    pub acquired: Option<Date>,
    pub quantity: i64,
    /// What they brought, in `currency`.
    pub proceeds: i64,
    pub currency: CommodityId,
    /// What they had cost, in `cost_currency`.
    pub cost: i64,
    pub cost_currency: CommodityId,
}

impl Disposal {
    /// Proceeds less cost, where both are in one currency.
    pub fn gain(&self) -> Option<i64> {
        (self.currency == self.cost_currency).then(|| self.proceeds - self.cost)
    }
}

/// Something in the transactions that the lots could not follow exactly.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Problem {
    /// A sale or move took more shares than the account held. The rest came from no lot.
    Short {
        txn: TransactionId,
        account: AccountId,
        quantity: i64,
    },
    /// A sale chose a lot the account does not hold, or more of it than is left. The rest was
    /// taken oldest first.
    ChoiceUnmet {
        txn: TransactionId,
        account: AccountId,
        lot: SplitId,
    },
    /// A sale's proceeds are in another currency than what its shares cost, so its gain needs a
    /// rate to be worked out.
    Currencies {
        txn: TransactionId,
        account: AccountId,
    },
    /// A transaction posted a gain while selling from more than one account, so which sale it
    /// belongs to cannot be told. It was left out of their proceeds.
    GainsUnshared { txn: TransactionId },
    /// Shares came in with a value below nought. They were given no cost.
    NegativeCost {
        txn: TransactionId,
        account: AccountId,
    },
    /// Cost was added to an account that held no shares, so it was added to nothing.
    CostWithoutShares {
        txn: TransactionId,
        account: AccountId,
    },
}

/// Every lot and every sale, as the transactions give them.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Lots {
    /// Every lot, open or closed, in the order it came into its account.
    pub lots: Vec<Lot>,
    /// Every part of every sale, in the order the sales happened.
    pub disposals: Vec<Disposal>,
    pub problems: Vec<Problem>,
    /// For each account that sold more than it held, how many more.
    pub short: HashMap<AccountId, i64>,
}

impl Lots {
    /// The lots an account still holds, oldest first.
    pub fn open_in(&self, account: AccountId) -> impl Iterator<Item = &Lot> {
        self.lots
            .iter()
            .filter(move |lot| lot.account == account && lot.left > 0)
    }

    /// How many shares an account holds, as its lots and any shortfall say: the same as the
    /// sum of its splits, when everything is as it should be.
    pub fn held(&self, account: AccountId) -> i64 {
        let open: i64 = self.open_in(account).map(|lot| lot.left).sum();
        open - self.short.get(&account).copied().unwrap_or(0)
    }
}

/// Works out every lot and sale from the transactions.
pub fn work_out(inputs: &Inputs) -> Lots {
    let mut state = State {
        inputs,
        lots: Lots::default(),
        open: HashMap::new(),
        sequence: 0,
    };
    for event in ordered(inputs) {
        state.apply(event);
    }
    state.lots
}

/// The events in order, and on each day, those that only bring shares in before the rest, so
/// that shares bought and sold on one day are there to be sold.
fn ordered(inputs: &Inputs) -> Vec<&Event> {
    let mut indexed: Vec<(usize, &Event)> = inputs.events.iter().enumerate().collect();
    indexed.sort_by_key(|(at, event)| {
        let mut shares = event
            .legs
            .iter()
            .filter(|leg| inputs.holdings.contains_key(&leg.account))
            .map(|leg| leg.quantity);
        let only_in = shares.clone().all(|quantity| quantity >= 0) && shares.any(|q| q > 0);
        (event.date, !only_in, *at)
    });
    indexed.into_iter().map(|(_, event)| event).collect()
}

/// What a transaction does to one account holding a security: its splits there, added up.
#[derive(Clone, Debug)]
struct Net {
    account: AccountId,
    commodity: CommodityId,
    quantity: i64,
    value: i64,
    /// The split that brought the most shares in: it names a lot bought here.
    buying: Option<SplitId>,
    /// The splits that took shares out: their chosen lots apply.
    selling: Vec<SplitId>,
}

struct State<'a> {
    inputs: &'a Inputs,
    lots: Lots,
    /// Each account's open lots, by their place in `lots.lots`, oldest acquired first.
    open: HashMap<AccountId, Vec<usize>>,
    /// Counts lots as they come in, to keep lots acquired on one day in the order they came.
    sequence: u64,
}

impl State<'_> {
    fn apply(&mut self, event: &Event) {
        let mut nets = self.nets(event);
        let posted = self.posted_gains(event);

        // Moves: the same security out of one account and into another.
        let mut commodities: Vec<CommodityId> = nets.iter().map(|net| net.commodity).collect();
        commodities.sort();
        commodities.dedup();
        for commodity in commodities {
            let outs: Vec<usize> = (0..nets.len())
                .filter(|at| nets[*at].commodity == commodity && nets[*at].quantity < 0)
                .collect();
            let ins: Vec<usize> = (0..nets.len())
                .filter(|at| nets[*at].commodity == commodity && nets[*at].quantity > 0)
                .collect();
            for &into in &ins {
                for &from in &outs {
                    let moving = nets[into].quantity.min(-nets[from].quantity);
                    if moving <= 0 {
                        continue;
                    }
                    let (source, target) = (nets[from].clone(), nets[into].clone());
                    self.move_shares(event, &source, &target, moving);
                    nets[from].quantity += moving;
                    nets[into].quantity -= moving;
                    // The value that came with the moved shares is the value they carried.
                    nets[from].value = 0;
                    nets[into].value = 0;
                }
            }
        }

        let disposing = nets.iter().filter(|net| net.quantity < 0).count();
        if posted != 0 && disposing > 1 {
            self.lots
                .problems
                .push(Problem::GainsUnshared { txn: event.id });
        }
        for net in &nets {
            match net.quantity.signum() {
                1 => self.acquire(event, net),
                -1 => {
                    let gains = if disposing == 1 { posted } else { 0 };
                    self.dispose(event, net, -net.value + gains);
                }
                _ if net.value < 0 => self.return_capital(event, net, -net.value),
                _ if net.value > 0 => self.add_cost(event, net, net.value),
                _ => {}
            }
        }
    }

    /// The transaction's splits in each account holding a security, added up.
    fn nets(&self, event: &Event) -> Vec<Net> {
        let mut nets: Vec<Net> = Vec::new();
        for leg in &event.legs {
            let Some(holding) = self.inputs.holdings.get(&leg.account) else {
                continue;
            };
            let at = match nets.iter().position(|net| net.account == leg.account) {
                Some(at) => at,
                None => {
                    nets.push(Net {
                        account: leg.account,
                        commodity: holding.commodity,
                        quantity: 0,
                        value: 0,
                        buying: None,
                        selling: Vec::new(),
                    });
                    nets.len() - 1
                }
            };
            let net = &mut nets[at];
            net.quantity += leg.quantity;
            net.value += leg.value;
            if leg.quantity > 0 {
                let larger = match net.buying {
                    Some(buying) => event
                        .legs
                        .iter()
                        .find(|other| other.id == buying)
                        .is_some_and(|other| leg.quantity > other.quantity),
                    None => true,
                };
                if larger {
                    net.buying = Some(leg.id);
                }
            } else if leg.quantity < 0 {
                net.selling.push(leg.id);
            }
        }
        nets
    }

    /// What the transaction posted to gains accounts, as a gain: credits there are gains.
    fn posted_gains(&self, event: &Event) -> i64 {
        -event
            .legs
            .iter()
            .filter(|leg| self.inputs.gains_accounts.contains(&leg.account))
            .map(|leg| leg.value)
            .sum::<i64>()
    }

    fn method(&self, account: AccountId) -> Method {
        self.inputs
            .holdings
            .get(&account)
            .map_or(Method::Fifo, |holding: &Holding| holding.method)
    }

    fn acquire(&mut self, event: &Event, net: &Net) {
        let cost = if net.value < 0 {
            self.lots.problems.push(Problem::NegativeCost {
                txn: event.id,
                account: net.account,
            });
            0
        } else {
            net.value
        };
        let id = net.buying.expect("shares came in, so a split brought them");
        self.open_lot(Lot {
            id,
            account: net.account,
            commodity: net.commodity,
            acquired: self.inputs.acquired.get(&id).copied().unwrap_or(event.date),
            opened: event.id,
            opened_on: event.date,
            currency: event.currency,
            quantity: net.quantity,
            cost,
            left: net.quantity,
            left_cost: cost,
            closed: None,
        });
    }

    /// Adds a lot to its account's open lots, keeping them oldest acquired first.
    fn open_lot(&mut self, lot: Lot) {
        let account = lot.account;
        let acquired = lot.acquired;
        self.sequence += 1;
        self.lots.lots.push(lot);
        let index = self.lots.lots.len() - 1;
        let open = self.open.entry(account).or_default();
        let lots = &self.lots.lots;
        let at = open.partition_point(|other| lots[*other].acquired <= acquired);
        open.insert(at, index);
    }

    fn dispose(&mut self, event: &Event, net: &Net, proceeds: i64) {
        let quantity = -net.quantity;
        let parts = self.take(event, net.account, &net.selling, quantity);
        let currency = event.currency;
        let mut given = 0_i64;
        let mut currencies_differ = false;
        for (at, part) in parts.iter().enumerate() {
            // Each part brings its share of the proceeds; the last part what is left, so that
            // the parts add up exactly.
            let brought = if at + 1 == parts.len() {
                proceeds - given
            } else {
                share(proceeds, part.quantity, quantity)
            };
            given += brought;
            let (lot, acquired, cost_currency) = match part.lot {
                Some(index) => {
                    let lot = &self.lots.lots[index];
                    (Some(lot.id), Some(lot.acquired), lot.currency)
                }
                None => (None, None, currency),
            };
            currencies_differ |= cost_currency != currency;
            self.lots.disposals.push(Disposal {
                sale: event.id,
                date: event.date,
                account: net.account,
                commodity: net.commodity,
                lot,
                acquired,
                quantity: part.quantity,
                proceeds: brought,
                currency,
                cost: part.cost,
                cost_currency,
            });
        }
        if currencies_differ {
            self.lots.problems.push(Problem::Currencies {
                txn: event.id,
                account: net.account,
            });
        }
    }

    /// Moves shares from one account to another, lots and all.
    fn move_shares(&mut self, event: &Event, from: &Net, into: &Net, quantity: i64) {
        let parts = self.take(event, from.account, &from.selling, quantity);
        for part in parts {
            match part.lot {
                Some(index) => {
                    let source = self.lots.lots[index].clone();
                    self.open_lot(Lot {
                        id: source.id,
                        account: into.account,
                        commodity: into.commodity,
                        acquired: source.acquired,
                        opened: event.id,
                        opened_on: event.date,
                        currency: source.currency,
                        quantity: part.quantity,
                        cost: part.cost,
                        left: part.quantity,
                        left_cost: part.cost,
                        closed: None,
                    });
                }
                // Shares the source did not hold arrive with no cost.
                None => {
                    let id = into
                        .buying
                        .expect("shares came in, so a split brought them");
                    self.open_lot(Lot {
                        id,
                        account: into.account,
                        commodity: into.commodity,
                        acquired: event.date,
                        opened: event.id,
                        opened_on: event.date,
                        currency: event.currency,
                        quantity: part.quantity,
                        cost: 0,
                        left: part.quantity,
                        left_cost: 0,
                        closed: None,
                    });
                }
            }
        }
    }

    /// Takes shares out of an account's lots by its method, closing lots that are used up.
    fn take(
        &mut self,
        event: &Event,
        account: AccountId,
        selling: &[SplitId],
        quantity: i64,
    ) -> Vec<Part> {
        let method = self.method(account);
        let mut wanted = quantity;
        let mut taken: Vec<(usize, i64)> = Vec::new();
        let open = self.open.get(&account).cloned().unwrap_or_default();

        if method == Method::Chosen {
            for split in selling {
                for (lot_split, asked) in self.inputs.choices.get(split).into_iter().flatten() {
                    let found = open.iter().copied().find(|index| {
                        let lot = &self.lots.lots[*index];
                        lot.id == *lot_split && lot.left > 0
                    });
                    let already: i64 = found
                        .map(|index| {
                            taken
                                .iter()
                                .filter(|(at, _)| *at == index)
                                .map(|(_, q)| q)
                                .sum()
                        })
                        .unwrap_or(0);
                    let available = found.map_or(0, |index| self.lots.lots[index].left - already);
                    let take = (*asked).min(available).min(wanted);
                    if take < *asked {
                        self.lots.problems.push(Problem::ChoiceUnmet {
                            txn: event.id,
                            account,
                            lot: *lot_split,
                        });
                    }
                    if let (Some(index), true) = (found, take > 0) {
                        taken.push((index, take));
                        wanted -= take;
                    }
                }
            }
        }

        let order: Vec<usize> = if method == Method::Lifo {
            open.iter().rev().copied().collect()
        } else {
            open.clone()
        };
        for index in order {
            if wanted == 0 {
                break;
            }
            let already: i64 = taken
                .iter()
                .filter(|(at, _)| *at == index)
                .map(|(_, q)| q)
                .sum();
            let available = self.lots.lots[index].left - already;
            if available <= 0 {
                continue;
            }
            let take = available.min(wanted);
            taken.push((index, take));
            wanted -= take;
        }

        // Under average cost, every share costs the same: the account's cost over its shares.
        let (pool_shares, pool_cost) = open.iter().fold((0_i64, 0_i64), |(shares, cost), index| {
            let lot = &self.lots.lots[*index];
            (shares + lot.left, cost + lot.left_cost)
        });
        let average_cost = (method == Method::Average).then(|| {
            let out = quantity - wanted;
            if out == pool_shares {
                pool_cost
            } else {
                share(pool_cost, out, pool_shares)
            }
        });

        let mut parts = Vec::with_capacity(taken.len() + 1);
        let mut costed = 0_i64;
        let out: i64 = taken.iter().map(|(_, q)| q).sum();
        for (at, (index, take)) in taken.iter().enumerate() {
            let lot = &self.lots.lots[*index];
            let cost = match average_cost {
                Some(total) if at + 1 == taken.len() => total - costed,
                Some(total) => share(total, *take, out),
                None if *take == lot.left => lot.left_cost,
                None => share(lot.left_cost, *take, lot.left),
            };
            costed += cost;
            parts.push(Part {
                lot: Some(*index),
                quantity: *take,
                cost,
            });
        }
        for part in &parts {
            let index = part.lot.expect("taken from a lot");
            let lot = &mut self.lots.lots[index];
            lot.left -= part.quantity;
            // Under average cost, what each lot carries is set again from the pool below.
            if average_cost.is_none() {
                lot.left_cost -= part.cost;
            }
            if lot.left == 0 {
                lot.closed = Some(event.date);
                lot.left_cost = 0;
            }
        }
        if let Some(open) = self.open.get_mut(&account) {
            let lots = &self.lots.lots;
            open.retain(|index| lots[*index].left > 0);
        }
        if let Some(out) = average_cost {
            self.spread_evenly(account, pool_cost - out);
        }

        if wanted > 0 {
            *self.lots.short.entry(account).or_default() += wanted;
            self.lots.problems.push(Problem::Short {
                txn: event.id,
                account,
                quantity: wanted,
            });
            parts.push(Part {
                lot: None,
                quantity: wanted,
                cost: 0,
            });
        }
        parts
    }

    /// Under average cost, what the account's open lots cost, `cost`, is shared among them by
    /// their shares, so that each carries the average.
    fn spread_evenly(&mut self, account: AccountId, cost: i64) {
        let Some(open) = self.open.get(&account) else {
            return;
        };
        let shares: i64 = open.iter().map(|index| self.lots.lots[*index].left).sum();
        let mut given = 0_i64;
        for (at, index) in open.iter().enumerate() {
            let lot = &mut self.lots.lots[*index];
            lot.left_cost = if at + 1 == open.len() {
                cost - given
            } else {
                share(cost, lot.left, shares)
            };
            given += lot.left_cost;
        }
    }

    /// Capital returned: what the open lots cost is lowered, share by share, never below nought.
    /// What is returned beyond that is a gain.
    fn return_capital(&mut self, event: &Event, net: &Net, returned: i64) {
        let applied = self.spread(net.account, -returned);
        let beyond = returned + applied;
        if beyond > 0 {
            self.lots.disposals.push(Disposal {
                sale: event.id,
                date: event.date,
                account: net.account,
                commodity: net.commodity,
                lot: None,
                acquired: None,
                quantity: 0,
                proceeds: beyond,
                currency: event.currency,
                cost: 0,
                cost_currency: event.currency,
            });
        }
    }

    /// Cost added to what an account holds, share by share.
    fn add_cost(&mut self, event: &Event, net: &Net, added: i64) {
        if self.spread(net.account, added) == 0 {
            self.lots.problems.push(Problem::CostWithoutShares {
                txn: event.id,
                account: net.account,
            });
        }
    }

    /// Shares `amount` among an account's open lots by their shares, the last taking what is
    /// left; a lot's cost never goes below nought. Returns how much was shared out.
    fn spread(&mut self, account: AccountId, amount: i64) -> i64 {
        let open = self.open.get(&account).cloned().unwrap_or_default();
        let shares: i64 = open.iter().map(|index| self.lots.lots[*index].left).sum();
        if shares == 0 {
            return 0;
        }
        let mut given = 0_i64;
        for (at, index) in open.iter().enumerate() {
            let lot = &mut self.lots.lots[*index];
            let mut part = if at + 1 == open.len() {
                amount - given
            } else {
                share(amount, lot.left, shares)
            };
            if lot.left_cost + part < 0 {
                part = -lot.left_cost;
            }
            lot.left_cost += part;
            given += part;
        }
        given
    }
}

/// Shares taken from one lot, with what they cost. `lot` is `None` for shares beyond what the
/// account held.
struct Part {
    lot: Option<usize>,
    quantity: i64,
    cost: i64,
}

/// `amount` times `part` over `whole`, rounded half away from nought.
fn share(amount: i64, part: i64, whole: i64) -> i64 {
    Amount::from_minor(amount)
        .share(part, whole, Rounding::HalfAwayFromZero)
        .map_or(0, Amount::minor)
}

#[cfg(test)]
mod tests {
    use std::collections::{HashMap, HashSet};

    use books_domain::{AccountId, CommodityId, Date, SplitId, TransactionId};
    use proptest::prelude::*;
    use uuid::Uuid;

    use super::*;
    use crate::model::{Event, Holding, Inputs, Leg, Method};

    const USD: u128 = 1;
    const NWT: u128 = 2;
    const BROKER: u128 = 10;
    const OTHER_BROKER: u128 = 11;
    const CASH: u128 = 20;
    const GAINS: u128 = 30;

    fn account(n: u128) -> AccountId {
        AccountId::from_uuid(Uuid::from_u128(n))
    }

    fn commodity(n: u128) -> CommodityId {
        CommodityId::from_uuid(Uuid::from_u128(n))
    }

    /// A small book of trades, each split given a fresh id.
    struct Trades {
        inputs: Inputs,
        next: u128,
    }

    impl Trades {
        fn new(method: Method) -> Self {
            let mut holdings = HashMap::new();
            for broker in [BROKER, OTHER_BROKER] {
                holdings.insert(
                    account(broker),
                    Holding {
                        account: account(broker),
                        commodity: commodity(NWT),
                        method,
                    },
                );
            }
            Trades {
                inputs: Inputs {
                    holdings,
                    gains_accounts: HashSet::from([account(GAINS)]),
                    events: Vec::new(),
                    choices: HashMap::new(),
                    acquired: HashMap::new(),
                },
                next: 1_000,
            }
        }

        fn id(&mut self) -> u128 {
            self.next += 1;
            self.next
        }

        /// A transaction of (account, shares, value) legs, on a day of 2026.
        fn post(
            &mut self,
            month: i8,
            day: i8,
            legs: &[(u128, i64, i64)],
        ) -> (TransactionId, Vec<SplitId>) {
            let id = TransactionId::from_uuid(Uuid::from_u128(self.id()));
            let legs: Vec<Leg> = legs
                .iter()
                .map(|(to, quantity, value)| Leg {
                    id: SplitId::from_uuid(Uuid::from_u128(self.id())),
                    account: account(*to),
                    quantity: *quantity,
                    value: *value,
                })
                .collect();
            let splits = legs.iter().map(|leg| leg.id).collect();
            self.inputs.events.push(Event {
                id,
                date: Date::constant(2026, month, day),
                currency: commodity(USD),
                legs,
            });
            (id, splits)
        }

        /// Buys shares for a cost, from cash.
        fn buy(&mut self, month: i8, day: i8, shares: i64, cost: i64) -> SplitId {
            self.post(month, day, &[(BROKER, shares, cost), (CASH, -cost, -cost)])
                .1[0]
        }

        /// Sells shares for proceeds, into cash.
        fn sell(&mut self, month: i8, day: i8, shares: i64, proceeds: i64) -> SplitId {
            self.post(
                month,
                day,
                &[(BROKER, -shares, -proceeds), (CASH, proceeds, proceeds)],
            )
            .1[0]
        }

        fn lots(&self) -> Lots {
            work_out(&self.inputs)
        }
    }

    fn gains(lots: &Lots) -> Vec<(i64, i64, i64)> {
        lots.disposals
            .iter()
            .map(|disposal| (disposal.quantity, disposal.proceeds, disposal.cost))
            .collect()
    }

    #[test]
    fn first_in_first_out_sells_the_oldest_shares_first() {
        let mut book = Trades::new(Method::Fifo);
        book.buy(1, 5, 10, 1_000);
        book.buy(2, 5, 10, 1_500);
        book.sell(3, 5, 15, 3_000);
        let lots = book.lots();
        assert_eq!(gains(&lots), [(10, 2_000, 1_000), (5, 1_000, 750)]);
        let open: Vec<(i64, i64)> = lots
            .open_in(account(BROKER))
            .map(|lot| (lot.left, lot.left_cost))
            .collect();
        assert_eq!(open, [(5, 750)]);
        assert_eq!(lots.held(account(BROKER)), 5);
        assert_eq!(lots.lots[0].closed, Some(Date::constant(2026, 3, 5)));
    }

    #[test]
    fn last_in_first_out_sells_the_newest_shares_first() {
        let mut book = Trades::new(Method::Lifo);
        book.buy(1, 5, 10, 1_000);
        book.buy(2, 5, 10, 1_500);
        book.sell(3, 5, 15, 3_000);
        assert_eq!(gains(&book.lots()), [(10, 2_000, 1_500), (5, 1_000, 500)]);
    }

    #[test]
    fn average_cost_charges_every_share_the_same_and_keeps_the_dates_oldest_first() {
        let mut book = Trades::new(Method::Average);
        book.buy(1, 5, 10, 1_000);
        book.buy(2, 5, 20, 2_500);
        // 30 shares cost 3,500: 116.67 each. Ten sold cost 1,166.67.
        book.sell(3, 5, 10, 2_000);
        let lots = book.lots();
        assert_eq!(gains(&lots), [(10, 2_000, 1_167)]);
        assert_eq!(lots.disposals[0].acquired, Some(Date::constant(2026, 1, 5)));
        let open: Vec<(i64, i64)> = lots
            .open_in(account(BROKER))
            .map(|lot| (lot.left, lot.left_cost))
            .collect();
        assert_eq!(open, [(20, 2_333)]);
        // The rest is sold for what is left of the cost, exactly.
        book.sell(4, 5, 20, 5_000);
        let lots = book.lots();
        assert_eq!(gains(&lots)[1], (20, 5_000, 2_333));
    }

    #[test]
    fn chosen_lots_are_taken_and_the_rest_oldest_first() {
        let mut book = Trades::new(Method::Chosen);
        book.buy(1, 5, 10, 1_000);
        let second = book.buy(2, 5, 10, 1_500);
        let sale = book.sell(3, 5, 15, 3_000);
        book.inputs.choices.insert(sale, vec![(second, 10)]);
        let lots = book.lots();
        assert_eq!(gains(&lots), [(10, 2_000, 1_500), (5, 1_000, 500)]);
        assert!(lots.problems.is_empty());
    }

    #[test]
    fn a_position_held_from_before_the_book_keeps_the_date_it_was_bought() {
        let mut book = Trades::new(Method::Fifo);
        book.buy(2, 5, 10, 1_500);
        let opening = book.buy(3, 5, 10, 1_000);
        book.inputs
            .acquired
            .insert(opening, Date::constant(2015, 6, 3));
        book.sell(4, 5, 10, 2_000);
        let lots = book.lots();
        // The older shares go first, though they came into the book later.
        assert_eq!(gains(&lots), [(10, 2_000, 1_000)]);
        assert_eq!(lots.disposals[0].acquired, Some(Date::constant(2015, 6, 3)));
    }

    #[test]
    fn a_choice_that_cannot_be_met_is_said_and_the_rest_taken_oldest_first() {
        let mut book = Trades::new(Method::Chosen);
        let first = book.buy(1, 5, 10, 1_000);
        let sale = book.sell(3, 5, 5, 1_000);
        book.inputs.choices.insert(sale, vec![(first, 8)]);
        let lots = book.lots();
        assert_eq!(gains(&lots), [(5, 1_000, 500)]);
        assert!(matches!(lots.problems[..], [Problem::ChoiceUnmet { .. }]));
    }

    #[test]
    fn selling_more_than_is_held_is_said_and_the_rest_comes_from_no_lot() {
        let mut book = Trades::new(Method::Fifo);
        book.buy(1, 5, 10, 1_000);
        book.sell(3, 5, 12, 2_400);
        let lots = book.lots();
        assert_eq!(gains(&lots), [(10, 2_000, 1_000), (2, 400, 0)]);
        assert_eq!(lots.disposals[1].lot, None);
        assert_eq!(lots.held(account(BROKER)), -2);
        assert!(matches!(
            lots.problems[..],
            [Problem::Short { quantity: 2, .. }]
        ));
    }

    #[test]
    fn a_gain_posted_beside_a_sale_is_part_of_its_proceeds() {
        // GnuCash's way: shares out at the price, and a split of no shares bringing the value
        // back to what they cost, against a gains account.
        let mut book = Trades::new(Method::Fifo);
        book.buy(1, 5, 10, 1_000);
        book.post(
            3,
            5,
            &[
                (BROKER, -10, -1_500),
                (BROKER, 0, 500),
                (GAINS, -500, -500),
                (CASH, 1_500, 1_500),
            ],
        );
        // Typed at cost: shares out at what they cost, the gain posted beside them.
        book.buy(4, 5, 10, 1_000);
        book.post(
            5,
            5,
            &[
                (BROKER, -10, -1_000),
                (GAINS, -500, -500),
                (CASH, 1_500, 1_500),
            ],
        );
        let lots = book.lots();
        assert_eq!(gains(&lots), [(10, 1_500, 1_000), (10, 1_500, 1_000)]);
    }

    #[test]
    fn moved_shares_keep_their_lots_dates_and_cost() {
        let mut book = Trades::new(Method::Fifo);
        let bought = book.buy(1, 5, 10, 1_000);
        book.post(2, 5, &[(BROKER, -4, -400), (OTHER_BROKER, 4, 400)]);
        let lots = book.lots();
        assert!(lots.disposals.is_empty(), "a move is not a sale");
        let moved: Vec<(SplitId, Date, i64, i64)> = lots
            .open_in(account(OTHER_BROKER))
            .map(|lot| (lot.id, lot.acquired, lot.left, lot.left_cost))
            .collect();
        assert_eq!(moved, [(bought, Date::constant(2026, 1, 5), 4, 400)]);
        assert_eq!(lots.held(account(BROKER)), 6);
    }

    #[test]
    fn capital_returned_lowers_cost_and_beyond_cost_is_a_gain() {
        let mut book = Trades::new(Method::Fifo);
        book.buy(1, 5, 10, 1_000);
        book.post(2, 5, &[(BROKER, 0, -300), (CASH, 300, 300)]);
        let lots = book.lots();
        assert_eq!(lots.open_in(account(BROKER)).next().unwrap().left_cost, 700);
        book.post(3, 5, &[(BROKER, 0, -900), (CASH, 900, 900)]);
        let lots = book.lots();
        assert_eq!(lots.open_in(account(BROKER)).next().unwrap().left_cost, 0);
        assert_eq!(gains(&lots), [(0, 200, 0)]);
    }

    #[test]
    fn a_dividend_s_mark_changes_no_lot() {
        let mut book = Trades::new(Method::Fifo);
        book.buy(1, 5, 10, 1_000);
        book.post(
            2,
            5,
            &[(BROKER, 0, 0), (CASH, 25, 25), (GAINS + 1, -25, -25)],
        );
        let lots = book.lots();
        assert!(lots.disposals.is_empty() && lots.problems.is_empty());
        assert_eq!(
            lots.open_in(account(BROKER)).next().unwrap().left_cost,
            1_000
        );
    }

    #[test]
    fn shares_bought_and_sold_on_one_day_are_there_to_be_sold() {
        let mut book = Trades::new(Method::Fifo);
        book.sell(1, 5, 5, 600);
        book.buy(1, 5, 10, 1_000);
        let lots = book.lots();
        assert!(lots.problems.is_empty(), "{:?}", lots.problems);
        assert_eq!(gains(&lots), [(5, 600, 500)]);
    }

    /// A random run of trades in one account, never selling more than is held.
    fn trades() -> impl Strategy<Value = Vec<(bool, i64, i64)>> {
        proptest::collection::vec((any::<bool>(), 1i64..500, 1i64..100_000), 1..40)
    }

    proptest! {
        #[test]
        fn whatever_the_method_cost_is_neither_made_nor_lost(
            steps in trades(),
            method in prop_oneof![
                Just(Method::Fifo),
                Just(Method::Lifo),
                Just(Method::Average),
                Just(Method::Chosen),
            ],
        ) {
            let mut book = Trades::new(method);
            let (mut held, mut bought_cost) = (0_i64, 0_i64);
            for (at, (buying, shares, money)) in steps.iter().enumerate() {
                let day = (at % 28) as i8 + 1;
                let month = (at / 28) as i8 + 1;
                if *buying || held == 0 {
                    book.buy(month, day, *shares, *money);
                    held += shares;
                    bought_cost += money;
                } else {
                    let selling = (*shares).min(held);
                    book.sell(month, day, selling, *money);
                    held -= selling;
                }
            }
            let lots = book.lots();
            prop_assert!(lots.problems.is_empty(), "{:?}", lots.problems);
            let sold: i64 = lots.disposals.iter().map(|disposal| disposal.cost).sum();
            let left: i64 = lots.open_in(account(BROKER)).map(|lot| lot.left_cost).sum();
            prop_assert_eq!(sold + left, bought_cost);
            prop_assert_eq!(lots.held(account(BROKER)), held);
            for lot in &lots.lots {
                prop_assert!(lot.left >= 0 && lot.left_cost >= 0, "{:?}", lot);
            }
        }

        #[test]
        fn first_in_first_out_never_sells_a_newer_lot_before_an_older_one(steps in trades()) {
            let mut book = Trades::new(Method::Fifo);
            let mut held = 0_i64;
            for (at, (buying, shares, money)) in steps.iter().enumerate() {
                let day = (at % 28) as i8 + 1;
                let month = (at / 28) as i8 + 1;
                if *buying || held == 0 {
                    book.buy(month, day, *shares, *money);
                    held += shares;
                } else {
                    let selling = (*shares).min(held);
                    book.sell(month, day, selling, *money);
                    held -= selling;
                }
            }
            let lots = book.lots();
            let acquired: Vec<Date> = lots.disposals.iter().filter_map(|disposal| disposal.acquired).collect();
            prop_assert!(acquired.windows(2).all(|pair| pair[0] <= pair[1]));
        }
    }
}
