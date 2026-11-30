//! One fetch: asking each service for what the plan names, and gathering what comes back.
//!
//! EODHD is asked once for each security, with the key; the European Central Bank once, for
//! the smallest of its files that covers the days wanted. A security whose answer fails gives
//! nothing, so nothing is half stored; the rest is stored together, in one change.

use std::collections::BTreeMap;
use std::time::Duration;

use books_app::api::{
    AddFetchedPrices, FetchProblem, FetchReport, FetchedPrice, PriceFetchPlan, PriceSourceView,
};
use books_domain::{Date, Price};

use crate::transport::{Reply, Transport, TransportError};
use crate::{ecb, eodhd};

/// The euro, which the European Central Bank gives its rates against.
const EURO: &str = "EUR";

/// The longest wait EODHD may ask for before a symbol is asked for again.
const LONGEST_WAIT: u64 = 60;

/// What a fetch gathered, to be stored in one change, and what went wrong.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Gathered {
    pub prices: Vec<FetchedPrice>,
    pub problems: Vec<FetchProblem>,
}

impl Gathered {
    /// The command that stores what came, where anything did.
    pub fn command(&self) -> Option<AddFetchedPrices> {
        (!self.prices.is_empty()).then(|| AddFetchedPrices {
            prices: self.prices.clone(),
        })
    }

    /// What the fetch did, as the screens say it.
    pub fn report(&self, plan: &PriceFetchPlan, rates: bool) -> FetchReport {
        let count = |source: PriceSourceView| {
            u32::try_from(
                self.prices
                    .iter()
                    .filter(|price| price.source == source)
                    .count(),
            )
            .unwrap_or(u32::MAX)
        };
        FetchReport {
            day: plan.today.clone(),
            securities: u32::try_from(plan.securities.len()).unwrap_or(u32::MAX),
            currencies: if rates {
                u32::try_from(plan.rates.len()).unwrap_or(u32::MAX)
            } else {
                0
            },
            prices: count(PriceSourceView::Eodhd),
            rates: count(PriceSourceView::Ecb),
            problems: self.problems.clone(),
        }
    }

    fn problem(&mut self, about: &str, code: &str, details: &[(&str, String)]) {
        self.problems.push(problem(about, code, details));
    }
}

/// A problem with what it was about, its code and its particulars.
pub fn problem(about: &str, code: &str, details: &[(&str, String)]) -> FetchProblem {
    FetchProblem {
        about: about.to_owned(),
        code: code.to_owned(),
        details: details
            .iter()
            .map(|(name, value)| ((*name).to_owned(), value.clone()))
            .collect::<BTreeMap<_, _>>(),
    }
}

/// Asks for what `plan` names: EODHD for each security's prices, with `key`, and where `rates`
/// says so, the European Central Bank for the rates. `wait` waits as long as a service asks
/// before it is asked again.
pub fn gather(
    plan: &PriceFetchPlan,
    rates: bool,
    key: Option<&str>,
    transport: &dyn Transport,
    wait: &dyn Fn(Duration),
) -> Gathered {
    let mut gathered = Gathered::default();
    let Ok(today) = plan.today.parse::<Date>() else {
        gathered.problem(
            "Books",
            "fetch.unreadable",
            &[("why", "the last day to fetch is not a date".to_owned())],
        );
        return gathered;
    };
    if !plan.securities.is_empty() {
        match key {
            None => gathered.problem("EODHD", "fetch.no_key", &[]),
            Some(key) => securities(plan, today, key, transport, wait, &mut gathered),
        }
    }
    if rates && !plan.rates.is_empty() {
        exchange_rates(plan, today, transport, &mut gathered);
    }
    gathered
}

fn securities(
    plan: &PriceFetchPlan,
    today: Date,
    key: &str,
    transport: &dyn Transport,
    wait: &dyn Fn(Duration),
    gathered: &mut Gathered,
) {
    let hundredth = Price::new(1, 100).expect("a hundredth is a price");
    for security in &plan.securities {
        let symbol = security.symbol.as_str();
        let Ok(from) = security.from.parse::<Date>() else {
            continue;
        };
        let url = eodhd::prices_url(symbol, key, from, today);
        let mut reply = transport.get(&url);
        // Too many at once: wait as told, and ask once more.
        if let Ok(Reply {
            status: 429,
            retry_after,
            ..
        }) = &reply
        {
            wait(Duration::from_secs(
                retry_after.unwrap_or(1).min(LONGEST_WAIT),
            ));
            reply = transport.get(&url);
        }
        let reply = match reply {
            Ok(reply) => reply,
            Err(TransportError::Connection(why)) => {
                // No connection for one is none for the rest.
                gathered.problem("eodhd.com", "fetch.network", &[("why", why.to_owned())]);
                return;
            }
            Err(TransportError::Unreadable(why)) => {
                gathered.problem(symbol, "fetch.unreadable", &[("why", why.to_owned())]);
                continue;
            }
        };
        match reply.status {
            200 => match eodhd::read_prices(&reply.body, from, today) {
                Ok(prices) => {
                    // Prices quoted in hundredths, such as pence, are kept in the whole unit.
                    let hundredths = security.quoted_in != security.currency;
                    for (date, price) in prices {
                        let price = if hundredths {
                            match price.times(hundredth) {
                                Ok(whole) => whole,
                                Err(_) => continue,
                            }
                        } else {
                            price
                        };
                        gathered.prices.push(FetchedPrice {
                            commodity: security.security.id.clone(),
                            currency: security.currency.clone(),
                            date: date.to_string(),
                            price: price.to_string(),
                            source: PriceSourceView::Eodhd,
                        });
                    }
                }
                Err(eodhd::Unreadable(why)) => {
                    gathered.problem(symbol, "fetch.unreadable", &[("why", why)]);
                }
            },
            // The key refused, or the day's calls used: no other symbol would fare better.
            401 | 402 => {
                gathered.problem("EODHD", eodhd::problem_of(reply.status), &[]);
                return;
            }
            429 => gathered.problem(
                symbol,
                "fetch.too_fast",
                &[(
                    "seconds",
                    reply.retry_after.unwrap_or(1).min(LONGEST_WAIT).to_string(),
                )],
            ),
            status => gathered.problem(
                symbol,
                eodhd::problem_of(status),
                &[("status", status.to_string())],
            ),
        }
    }
}

fn exchange_rates(
    plan: &PriceFetchPlan,
    today: Date,
    transport: &dyn Transport,
    gathered: &mut Gathered,
) {
    const BANK: &str = "European Central Bank";
    let earliest = plan
        .rates
        .iter()
        .filter_map(|rate| rate.from.parse::<Date>().ok())
        .min()
        .unwrap_or(today);
    let file = ecb::file_for(earliest, today);
    let reply = match transport.get(file) {
        Ok(reply) => reply,
        Err(TransportError::Connection(why)) => {
            gathered.problem(
                "www.ecb.europa.eu",
                "fetch.network",
                &[("why", why.to_owned())],
            );
            return;
        }
        Err(TransportError::Unreadable(why)) => {
            gathered.problem(BANK, "fetch.unreadable", &[("why", why.to_owned())]);
            return;
        }
    };
    if reply.status != 200 {
        gathered.problem(
            BANK,
            "fetch.service",
            &[("status", reply.status.to_string())],
        );
        return;
    }
    let days = if file == ecb::HISTORY {
        ecb::read_history(&reply.body)
    } else {
        ecb::read_xml(&reply.body)
    };
    let days = match days {
        Ok(days) => days,
        Err(ecb::Unreadable(why)) => {
            gathered.problem(BANK, "fetch.unreadable", &[("why", why)]);
            return;
        }
    };
    for rate in &plan.rates {
        let Ok(from) = rate.from.parse::<Date>() else {
            continue;
        };
        let code = rate.currency.code.as_str();
        // A currency the bank gives no rate for at all.
        if !days
            .iter()
            .any(|(_, rates)| rates.iter().any(|(given, _)| given == code))
        {
            gathered.problem(code, "fetch.no_rate", &[]);
            continue;
        }
        for (date, rates) in &days {
            if *date < from || *date > today {
                continue;
            }
            if let Some((_, price)) = rates.iter().find(|(given, _)| given == code) {
                gathered.prices.push(FetchedPrice {
                    commodity: EURO.to_owned(),
                    currency: rate.currency.id.clone(),
                    date: date.to_string(),
                    price: price.to_string(),
                    source: PriceSourceView::Ecb,
                });
            }
        }
    }
}

/// The securities EODHD finds by `words`: a name, a symbol or an ISIN.
pub fn search(
    words: &str,
    key: &str,
    transport: &dyn Transport,
) -> Result<Vec<books_app::api::SymbolFound>, FetchProblem> {
    let reply = transport
        .get(&eodhd::search_url(words.trim(), key))
        .map_err(|error| match error {
            TransportError::Connection(why) => {
                problem("eodhd.com", "fetch.network", &[("why", why.to_owned())])
            }
            TransportError::Unreadable(why) => {
                problem("EODHD", "fetch.unreadable", &[("why", why.to_owned())])
            }
        })?;
    match reply.status {
        200 => eodhd::read_search(&reply.body).map_err(|eodhd::Unreadable(why)| {
            problem("EODHD", "fetch.unreadable", &[("why", why)])
        }),
        status => Err(problem(
            "EODHD",
            eodhd::problem_of(status),
            &[("status", status.to_string())],
        )),
    }
}
