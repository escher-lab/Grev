//! Securities and their prices, as the store keeps them.

use books_domain::{
    BookId, ChangeSetId, Commodity, CommodityId, CommodityKind, Date, Listing, Price, PriceId,
    PriceSource, Scale,
};
use books_store::{NewChangeSet, PriceRow, Problem, Stamp, Store, StoreError};
use jiff::Timestamp;
use uuid::Uuid;

/// A book with dollars, euros and one security, and a clock that hands out ids in order.
struct Book {
    store: Store,
    ticks: u128,
    usd: CommodityId,
    eur: CommodityId,
    nwt: CommodityId,
}

impl Book {
    fn new(store: Store) -> Self {
        let mut book = Book {
            store,
            ticks: 0,
            usd: CommodityId::from_uuid(Uuid::from_u128(1)),
            eur: CommodityId::from_uuid(Uuid::from_u128(2)),
            nwt: CommodityId::from_uuid(Uuid::from_u128(3)),
        };
        book.ticks = 10;
        let scale = |places| Scale::new(places).unwrap();
        let usd = Commodity::new(
            book.usd,
            CommodityKind::Currency,
            "USD",
            "US dollar",
            scale(2),
        )
        .unwrap();
        let eur =
            Commodity::new(book.eur, CommodityKind::Currency, "EUR", "Euro", scale(2)).unwrap();
        let mut nwt = Commodity::new(
            book.nwt,
            CommodityKind::Security,
            "NWT",
            "Northwind Tools (made up)",
            scale(4),
        )
        .unwrap()
        .listed_on("NYSE")
        .unwrap();
        nwt.listing = Listing {
            identifier: "XX0000000001".into(),
            quote_symbol: "NWT.US".into(),
            quote_currency: String::new(),
            fetch: true,
        };
        let id = BookId::from_uuid(book.uuid());
        let at = book.now();
        let change = book.change("book.create");
        book.store
            .write(&change, |writer| {
                writer.insert_commodity(&usd)?;
                writer.insert_commodity(&eur)?;
                writer.insert_commodity(&nwt)?;
                writer.insert_book(id, "Prices", usd.id, at)
            })
            .unwrap();
        book
    }

    fn uuid(&mut self) -> Uuid {
        self.ticks += 1;
        Uuid::from_u128(self.ticks)
    }

    fn now(&self) -> Timestamp {
        Timestamp::from_second(1_800_000_000 + self.ticks as i64).unwrap()
    }

    fn stamp(&mut self) -> Stamp {
        Stamp {
            id: ChangeSetId::from_uuid(self.uuid()),
            at: self.now(),
            actor: "tester".into(),
            device_id: "device-a".into(),
        }
    }

    fn change(&mut self, command: &str) -> NewChangeSet {
        NewChangeSet {
            stamp: self.stamp(),
            command: command.into(),
            detail: String::new(),
        }
    }

    fn row(
        &mut self,
        commodity: CommodityId,
        currency: CommodityId,
        date: Date,
        price: &str,
        source: PriceSource,
    ) -> PriceRow {
        PriceRow {
            id: PriceId::from_uuid(self.uuid()),
            commodity,
            currency,
            date,
            price: Price::parse_decimal(price).unwrap(),
            source,
        }
    }

    fn put(&mut self, row: &PriceRow) -> Result<PriceId, StoreError> {
        let change = self.change("price.set");
        Ok(self
            .store
            .write(&change, |writer| writer.put_price(row))?
            .value)
    }

    fn price_on(&self, commodity: CommodityId, currency: CommodityId, on: Date) -> Option<String> {
        self.store
            .read()
            .price_on(commodity, currency, on)
            .unwrap()
            .map(|row| format!("{} {} {}", row.date, row.price, row.source.as_str()))
    }

    fn price_from(
        &self,
        commodity: CommodityId,
        currency: CommodityId,
        on: Date,
    ) -> Option<String> {
        self.store
            .read()
            .price_from(commodity, currency, on)
            .unwrap()
            .map(|row| format!("{} {} {}", row.date, row.price, row.source.as_str()))
    }
}

fn day(month: i8, day: i8) -> Date {
    Date::constant(2026, month, day)
}

#[test]
fn a_price_is_kept_exactly_and_found_on_or_before_a_date() {
    let mut book = Book::new(Store::in_memory().unwrap());
    let (nwt, usd) = (book.nwt, book.usd);
    let first = book.row(nwt, usd, day(11, 2), "187.45", PriceSource::Typed);
    let later = book.row(nwt, usd, day(11, 9), "190.1", PriceSource::Typed);
    book.put(&first).unwrap();
    book.put(&later).unwrap();

    assert_eq!(book.price_on(nwt, usd, day(11, 1)), None);
    assert_eq!(
        book.price_on(nwt, usd, day(11, 2)).as_deref(),
        Some("2026-11-02 187.45 typed")
    );
    assert_eq!(
        book.price_on(nwt, usd, day(11, 8)).as_deref(),
        Some("2026-11-02 187.45 typed")
    );
    assert_eq!(
        book.price_on(nwt, usd, day(12, 31)).as_deref(),
        Some("2026-11-09 190.1 typed")
    );
    let kept = book.store.read().price(first.id).unwrap().unwrap();
    assert_eq!(
        (kept.price.numerator(), kept.price.denominator()),
        (3749, 20)
    );
    assert_eq!(book.store.verify().unwrap(), Vec::<Problem>::new());
}

#[test]
fn the_first_price_on_or_after_a_date_is_found_the_strongest_source_first() {
    let mut book = Book::new(Store::in_memory().unwrap());
    let (nwt, usd) = (book.nwt, book.usd);
    for (date, price, source) in [
        (day(11, 2), "180", PriceSource::GnuCash),
        (day(11, 2), "181", PriceSource::Typed),
        (day(11, 9), "190.1", PriceSource::Typed),
    ] {
        let row = book.row(nwt, usd, date, price, source);
        book.put(&row).unwrap();
    }

    assert_eq!(
        book.price_from(nwt, usd, day(10, 1)).as_deref(),
        Some("2026-11-02 181 typed")
    );
    assert_eq!(
        book.price_from(nwt, usd, day(11, 2)).as_deref(),
        Some("2026-11-02 181 typed")
    );
    assert_eq!(
        book.price_from(nwt, usd, day(11, 3)).as_deref(),
        Some("2026-11-09 190.1 typed")
    );
    assert_eq!(book.price_from(nwt, usd, day(11, 10)), None);
}

#[test]
fn the_strongest_source_wins_on_a_day_and_each_source_keeps_one_price_a_day() {
    let mut book = Book::new(Store::in_memory().unwrap());
    let (nwt, usd) = (book.nwt, book.usd);
    for (price, source) in [
        ("180", PriceSource::GnuCash),
        ("181", PriceSource::Eodhd),
        ("182", PriceSource::File),
    ] {
        let row = book.row(nwt, usd, day(11, 2), price, source);
        book.put(&row).unwrap();
    }
    assert_eq!(
        book.price_on(nwt, usd, day(11, 2)).as_deref(),
        Some("2026-11-02 182 file")
    );
    let typed = book.row(nwt, usd, day(11, 2), "183", PriceSource::Typed);
    book.put(&typed).unwrap();
    assert_eq!(
        book.price_on(nwt, usd, day(11, 2)).as_deref(),
        Some("2026-11-02 183 typed")
    );
    // Every source's price for the day is still there, strongest first.
    let all: Vec<&str> = book
        .store
        .read()
        .prices_of(nwt, Some(usd), None, None)
        .unwrap()
        .iter()
        .map(|row| row.source.as_str())
        .collect();
    assert_eq!(all, ["typed", "file", "eodhd", "gnucash"]);
}

#[test]
fn typing_a_price_again_for_the_same_day_replaces_it_and_undo_brings_the_old_one_back() {
    let mut book = Book::new(Store::in_memory().unwrap());
    let (nwt, usd) = (book.nwt, book.usd);
    let first = book.row(nwt, usd, day(11, 2), "187.45", PriceSource::Typed);
    book.put(&first).unwrap();
    let digest = book.store.content_digest().unwrap();

    let again = book.row(nwt, usd, day(11, 2), "188", PriceSource::Typed);
    let kept_as = book.put(&again).unwrap();
    assert_eq!(
        kept_as, first.id,
        "the day's typed price is replaced, not doubled"
    );
    assert_eq!(
        book.store
            .read()
            .prices_of(nwt, None, None, None)
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        book.price_on(nwt, usd, day(11, 2)).as_deref(),
        Some("2026-11-02 188 typed")
    );

    let stamp = book.stamp();
    assert!(book.store.undo(&stamp).unwrap().is_some());
    assert_eq!(book.store.content_digest().unwrap(), digest);
    assert_eq!(
        book.price_on(nwt, usd, day(11, 2)).as_deref(),
        Some("2026-11-02 187.45 typed")
    );
}

#[test]
fn the_latest_price_of_each_commodity_and_currency_comes_with_how_many_there_are() {
    let mut book = Book::new(Store::in_memory().unwrap());
    let (nwt, usd, eur) = (book.nwt, book.usd, book.eur);
    for (commodity, currency, date, price) in [
        (nwt, usd, day(11, 2), "187.45"),
        (nwt, usd, day(11, 9), "190.1"),
        (eur, usd, day(11, 9), "1.0823"),
        (nwt, eur, day(11, 3), "173"),
    ] {
        let row = book.row(commodity, currency, date, price, PriceSource::Typed);
        book.put(&row).unwrap();
    }
    let mut latest: Vec<(String, String, u64)> = book
        .store
        .read()
        .latest_prices()
        .unwrap()
        .into_iter()
        .map(|found| {
            let pair = if found.row.commodity == nwt {
                "NWT"
            } else {
                "EUR"
            };
            let currency = if found.row.currency == usd {
                "USD"
            } else {
                "EUR"
            };
            (
                format!("{pair} in {currency}"),
                found.row.price.to_string(),
                found.count,
            )
        })
        .collect();
    latest.sort();
    assert_eq!(
        latest,
        [
            ("EUR in USD".to_owned(), "1.0823".to_owned(), 1),
            ("NWT in EUR".to_owned(), "173".to_owned(), 1),
            ("NWT in USD".to_owned(), "190.1".to_owned(), 2),
        ]
    );
}

#[test]
fn a_commodity_keeps_its_exchange_and_listing() {
    let book = Book::new(Store::in_memory().unwrap());
    let nwt = book.store.read().commodity(book.nwt).unwrap().unwrap();
    assert_eq!(nwt.exchange, "NYSE");
    assert_eq!(nwt.listing.identifier, "XX0000000001");
    assert_eq!(nwt.listing.quote_symbol, "NWT.US");
    assert!(nwt.listing.fetch);
}

#[test]
fn two_exchanges_may_list_the_same_symbol_but_one_exchange_may_not_list_it_twice() {
    let mut book = Book::new(Store::in_memory().unwrap());
    let scale = Scale::new(4).unwrap();
    let on_lse = Commodity::new(
        CommodityId::from_uuid(book.uuid()),
        CommodityKind::Security,
        "NWT",
        "Northwind Tools, London (made up)",
        scale,
    )
    .unwrap()
    .listed_on("LSE")
    .unwrap();
    let change = book.change("security.create");
    book.store
        .write(&change, |writer| writer.insert_commodity(&on_lse))
        .unwrap();

    let again = Commodity::new(
        CommodityId::from_uuid(book.uuid()),
        CommodityKind::Security,
        "NWT",
        "Northwind Tools again",
        scale,
    )
    .unwrap()
    .listed_on("NYSE")
    .unwrap();
    let change = book.change("security.create");
    let refused = book
        .store
        .write(&change, |writer| writer.insert_commodity(&again));
    assert!(refused.is_err());
}

#[test]
fn a_commodity_with_prices_cannot_be_deleted_until_they_are() {
    let mut book = Book::new(Store::in_memory().unwrap());
    let (nwt, usd) = (book.nwt, book.usd);
    let row = book.row(nwt, usd, day(11, 2), "187.45", PriceSource::Typed);
    book.put(&row).unwrap();
    assert_eq!(book.store.read().prices_naming(nwt).unwrap(), 1);
    assert_eq!(book.store.read().prices_naming(usd).unwrap(), 1);

    let change = book.change("security.delete");
    let refused = book
        .store
        .write(&change, |writer| writer.delete_commodity(nwt));
    assert!(refused.is_err(), "a price still names it");

    let change = book.change("security.delete");
    book.store
        .write(&change, |writer| {
            writer.delete_price(row.id)?;
            writer.delete_commodity(nwt)
        })
        .unwrap();
    assert_eq!(book.store.read().commodity(nwt).unwrap(), None);
}

#[test]
fn verify_finds_a_price_out_of_its_lowest_terms_from_an_unknown_source_or_not_in_a_currency() {
    let dir = tempfile::tempdir().unwrap();
    let mut book = Book::new(Store::create(dir.path()).unwrap());
    let (nwt, usd) = (book.nwt, book.usd);
    let row = book.row(nwt, usd, day(11, 2), "187.45", PriceSource::Typed);
    book.put(&row).unwrap();
    assert_eq!(book.store.verify().unwrap(), Vec::<Problem>::new());

    // Someone changes the book behind the store's back.
    let outsider = rusqlite::Connection::open(dir.path().join(Store::DATABASE_FILE)).unwrap();
    outsider
        .execute_batch(&format!(
            // Another program, writing without the store's triggers.
            "DROP TRIGGER price_change_insert;
             DROP TRIGGER price_change_update;
             UPDATE price SET num = num * 2, den = den * 2, source = 'oracle';
             INSERT INTO price (id, commodity_id, currency_id, date, num, den, source)
             VALUES ('{}', '{usd}', '{nwt}', '2026-11-02', 1, 187, 'typed');",
            PriceId::from_uuid(Uuid::from_u128(999))
        ))
        .unwrap();
    drop(outsider);

    let codes: Vec<&str> = book
        .store
        .verify()
        .unwrap()
        .iter()
        .map(Problem::code)
        .collect();
    assert!(codes.contains(&"verify.price_not_reduced"), "{codes:?}");
    assert!(codes.contains(&"verify.price_source_unknown"), "{codes:?}");
    assert!(codes.contains(&"verify.price_not_in_currency"), "{codes:?}");
}
