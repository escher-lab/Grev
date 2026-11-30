//! How long a fetch takes to store on a big made-up book. Run by hand, on a copy of the book
//! `books sample --spread --investments` makes, since it changes the book:
//!
//! ```text
//! BOOKS_SPEED_BOOK=<a copy> cargo test --release -p books-fetch --test speed -- --ignored --nocapture
//! ```
//!
//! The services are stood in for, as nothing here may reach them: every symbol has a price for
//! the last day asked, and the bank's history has made-up rates for every working day since
//! 1999.

use std::io::{Cursor, Write as _};
use std::path::Path;
use std::time::{Duration, Instant};

use books_app::api::{
    Command, EditSecurity, FetchSettings, PriceFetchPlan, PriceFetchQuery, SecurityInput,
};
use books_app::{App, Identity};
use books_fetch::{InMemory, Reply, Transport, TransportError};
use jiff::ToSpan;
use jiff::civil::{Date, Weekday};

/// EODHD and the bank, as far as a fetch asks them.
struct StandIn {
    day: String,
    history: Vec<u8>,
}

impl Transport for StandIn {
    fn get(&self, url: &str) -> Result<Reply, TransportError> {
        let answer = |body: Vec<u8>| {
            Ok(Reply {
                status: 200,
                retry_after: None,
                body,
            })
        };
        if url.ends_with("eurofxref-hist.zip") {
            return answer(self.history.clone());
        }
        if url.contains("/api/eod/") {
            let day = &self.day;
            return answer(
                format!(
                    r#"[{{"date":"{day}","open":101.5,"high":102.25,"low":100.75,"close":101.25,"adjusted_close":101.25,"volume":1000}}]"#
                )
                .into_bytes(),
            );
        }
        Ok(Reply {
            status: 404,
            retry_after: None,
            body: Vec::new(),
        })
    }
}

/// The bank's whole history, zipped, as it publishes it: newest first, a column for each
/// currency, and made-up rates for every working day from 4 January 1999 to `last`.
fn history(last: Date) -> Vec<u8> {
    let mut text = String::from("Date,USD,JPY,GBP,CAD,CHF,\n");
    let mut day = last;
    let first = Date::new(1999, 1, 4).unwrap();
    let mut n = 0u32;
    while day >= first {
        if !matches!(day.weekday(), Weekday::Saturday | Weekday::Sunday) {
            let wobble = f64::from(n % 200) / 10_000.0;
            text.push_str(&format!(
                "{day},{:.4},{:.2},{:.5},{:.4},{:.4},\n",
                1.05 + wobble,
                160.0 + wobble * 100.0,
                0.85 + wobble,
                1.45 + wobble,
                0.95 + wobble
            ));
            n += 1;
        }
        day = day.checked_sub(1.day()).unwrap();
    }
    let mut zipped = zip::ZipWriter::new(Cursor::new(Vec::new()));
    zipped
        .start_file(
            "eurofxref-hist.csv",
            zip::write::SimpleFileOptions::default(),
        )
        .unwrap();
    zipped.write_all(text.as_bytes()).unwrap();
    zipped.finish().unwrap().into_inner()
}

fn timed_fetch(app: &mut App, plan: PriceFetchPlan, rates: bool, stand_in: &StandIn) -> String {
    let settings = FetchSettings {
        on: true,
        rates,
        ..FetchSettings::default()
    };
    let mut stored = Duration::ZERO;
    let started = Instant::now();
    let report = books_fetch::fetch(
        &settings,
        &InMemory::holding("made-up-key"),
        stand_in,
        &|_| {},
        || Ok(plan),
        |command| {
            let at = Instant::now();
            app.dispatch(Command::AddFetchedPrices(command))
                .map_err(|error| error.report())?;
            stored = at.elapsed();
            Ok(())
        },
    )
    .unwrap();
    assert!(report.problems.is_empty(), "{:?}", report.problems);
    format!(
        "{} securities and {} currencies: {} prices and {} rates, stored in {stored:?}, \
         the whole fetch {:?}",
        report.securities,
        report.currencies,
        report.prices,
        report.rates,
        started.elapsed()
    )
}

#[test]
#[ignore = "measures a copy of a made-up book named by BOOKS_SPEED_BOOK, which it changes"]
fn storing_a_fetch_of_every_security_and_the_bank_s_history() {
    let dir = std::env::var_os("BOOKS_SPEED_BOOK")
        .expect("BOOKS_SPEED_BOOK names a copy of a made-up book");
    let identity = Identity {
        device_id: "speed".into(),
        actor: "tester".into(),
    };
    let mut app = App::open(Path::new(&dir), identity).unwrap();
    // Every security is set to be fetched.
    for security in app.securities_view().unwrap().securities {
        if security.fetch {
            continue;
        }
        app.dispatch(Command::EditSecurity(EditSecurity {
            id: security.commodity.id.clone(),
            security: SecurityInput {
                code: security.commodity.code.clone(),
                name: security.commodity.name.clone(),
                exchange: security.exchange.clone(),
                places: security.commodity.scale,
                identifier: security.identifier.clone(),
                quote_symbol: security.quote_symbol.clone(),
                quote_currency: None,
                fetch: true,
            },
        }))
        .unwrap();
    }
    let plan = app.price_fetch_plan(&PriceFetchQuery::default()).unwrap();
    let last: Date = plan.today.parse().unwrap();
    let stand_in = StandIn {
        day: plan.today.clone(),
        history: history(last),
    };

    let securities = PriceFetchPlan {
        rates: Vec::new(),
        ..plan.clone()
    };
    println!(
        "Prices: {}",
        timed_fetch(&mut app, securities, false, &stand_in)
    );
    let rates = PriceFetchPlan {
        securities: Vec::new(),
        ..plan
    };
    println!("Rates: {}", timed_fetch(&mut app, rates, true, &stand_in));
}
