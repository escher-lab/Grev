//! The made-up business `books sample --spread --business` puts beside the household.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};

use books_app::api::OpenItemsQuery;
use books_app::{App, Country, Environment, Identity, SpreadSpec};
use books_domain::Date;
use jiff::Timestamp;
use rusqlite::{Connection, OpenFlags};
use uuid::Uuid;

#[derive(Default)]
struct TestEnvironment {
    ticks: AtomicU64,
}

impl Environment for TestEnvironment {
    fn now(&self) -> Timestamp {
        let tick = self.ticks.fetch_add(1, Ordering::Relaxed) + 1;
        Timestamp::from_second(1_800_000_000 + tick as i64).unwrap()
    }

    fn new_uuid(&self) -> Uuid {
        Uuid::from_u128(u128::from(self.ticks.fetch_add(1, Ordering::Relaxed) + 1))
    }
}

fn identity() -> Identity {
    Identity {
        device_id: "device-a".into(),
        actor: "tester".into(),
    }
}

fn business(country: Country, seed: u64) -> (tempfile::TempDir, App) {
    let dir = tempfile::tempdir().unwrap();
    let app = App::create_business_sample_with(
        &dir.path().join("book"),
        &SpreadSpec {
            transactions: 2_400,
            years: 2,
            seed,
            until: Date::constant(2026, 11, 20),
            securities: 0,
        },
        country,
        identity(),
        Box::<TestEnvironment>::default(),
    )
    .unwrap();
    (dir, app)
}

fn read_only(dir: &tempfile::TempDir) -> Connection {
    Connection::open_with_flags(
        dir.path().join("book").join("book.db"),
        OpenFlags::SQLITE_OPEN_READ_ONLY,
    )
    .unwrap()
}

fn count(connection: &Connection, sql: &str) -> i64 {
    connection
        .query_row(sql, [], |row| row.get(0))
        .unwrap_or_else(|error| panic!("{sql}: {error}"))
}

/// Decimal text, as the views give amounts, in hundredths.
fn hundredths(text: &str) -> i64 {
    let negative = text.trim().starts_with('-');
    let text: String = text
        .chars()
        .filter(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    let (whole, part) = text.split_once('.').unwrap_or((&text, ""));
    let mut part = part.to_owned();
    while part.len() < 2 {
        part.push('0');
    }
    let value = whole.parse::<i64>().unwrap_or(0) * 100 + part[..2].parse::<i64>().unwrap();
    if negative { -value } else { value }
}

fn assert_healthy(app: &App) {
    let verify = app.verify_view().unwrap();
    assert!(verify.healthy, "{:#?}", verify.problems);
}

/// Everything the brief asks the business to hold is there.
fn assert_has_everything(dir: &tempfile::TempDir) {
    let book = read_only(dir);
    let has = |what: &str, sql: &str| {
        assert!(count(&book, sql) > 0, "the book has no {what}");
    };
    has(
        "issued invoices",
        "SELECT count(*) FROM invoice WHERE kind = 'invoice' AND state = 'issued'",
    );
    has(
        "credit notes",
        "SELECT count(*) FROM invoice WHERE kind = 'credit_note'",
    );
    has(
        "cancelled invoice",
        "SELECT count(*) FROM invoice WHERE state = 'cancelled'",
    );
    has(
        "cancellation counted on its own day",
        "SELECT count(*) FROM invoice c JOIN invoice i ON i.id = c.credits_id
          WHERE i.state = 'cancelled' AND c.supply_date IS NULL",
    );
    has("bills", "SELECT count(*) FROM invoice WHERE kind = 'bill'");
    has(
        "supplier credits",
        "SELECT count(*) FROM invoice WHERE kind = 'supplier_credit'",
    );
    has(
        "company card lines",
        "SELECT count(*) FROM invoice_line l JOIN invoice i ON i.id = l.invoice_id
          WHERE i.kind = 'voucher' AND l.card = 1",
    );
    has(
        "accepted quotes",
        "SELECT count(*) FROM invoice WHERE kind = 'quote' AND state = 'accepted'",
    );
    has(
        "declined quotes",
        "SELECT count(*) FROM invoice WHERE kind = 'quote' AND state = 'declined'",
    );
    has(
        "invoices made from quotes",
        "SELECT count(*) FROM invoice WHERE quote_id IS NOT NULL",
    );
    has(
        "repeating invoice",
        "SELECT count(*) FROM invoice WHERE kind = 'template' AND schedule_id IS NOT NULL",
    );
    has(
        "costs charged on",
        "SELECT count(*) FROM invoice_line WHERE charges_line_id IS NOT NULL",
    );
    has("jobs", "SELECT count(*) FROM job");
    has(
        "invoices in the other currency",
        "SELECT count(*) FROM invoice i JOIN book b ON 1 = 1
          WHERE i.kind = 'invoice' AND i.currency_id <> b.base_currency",
    );
    has(
        "payments set against invoices",
        "SELECT count(*) FROM allocation",
    );
    // How customers pay: several invoices at once, one invoice in parts, ahead of the
    // invoice, too much, early for the discount, and not at all.
    let payment = "NOT EXISTS (SELECT 1 FROM invoice i WHERE i.txn_id = a.credit_txn_id)";
    has(
        "payment settling several invoices",
        &format!(
            "SELECT count(*) FROM (SELECT a.credit_txn_id FROM allocation a
               JOIN account r ON r.id = a.account_id
              WHERE r.role = 'receivable' AND {payment}
              GROUP BY a.credit_txn_id HAVING count(DISTINCT a.debit_txn_id) > 1)"
        ),
    );
    has(
        "invoice paid in parts",
        &format!(
            "SELECT count(*) FROM (SELECT a.debit_txn_id FROM allocation a
               JOIN account r ON r.id = a.account_id
              WHERE r.role = 'receivable' AND {payment}
              GROUP BY a.debit_txn_id HAVING count(DISTINCT a.credit_txn_id) > 1)"
        ),
    );
    has(
        "payment made before its invoice",
        &format!(
            "SELECT count(*) FROM allocation a
               JOIN txn p ON p.id = a.credit_txn_id JOIN txn d ON d.id = a.debit_txn_id
              WHERE p.post_date < d.post_date AND {payment}"
        ),
    );
    has(
        "money left on account",
        "SELECT count(*) FROM (
           SELECT -sum(s.quantity) AS paid,
                  coalesce((SELECT sum(a.amount) FROM allocation a
                             WHERE a.credit_txn_id = s.txn_id AND a.account_id = s.account_id), 0)
                    AS used
             FROM split s JOIN account r ON r.id = s.account_id
            WHERE r.role = 'receivable'
              AND NOT EXISTS (SELECT 1 FROM invoice i WHERE i.txn_id = s.txn_id)
            GROUP BY s.txn_id, s.account_id)
          WHERE paid > used",
    );
    has(
        "invoice never paid",
        "SELECT count(*) FROM invoice i
          WHERE i.kind = 'invoice' AND i.state = 'issued'
            AND i.date < date((SELECT max(post_date) FROM txn), '-180 days')
            AND NOT EXISTS (SELECT 1 FROM allocation a WHERE a.debit_txn_id = i.txn_id)",
    );
    for (what, account) in [
        ("early-payment discount allowed", "Discounts allowed"),
        ("early-payment discount received", "Discounts received"),
        ("bad debt written off", "Written off"),
    ] {
        has(
            what,
            &format!(
                "SELECT count(*) FROM split s JOIN account a ON a.id = s.account_id
                  WHERE a.name = '{account}' AND s.quantity <> 0"
            ),
        );
    }
    has(
        "statement lines waiting in the inbox",
        "SELECT count(*) FROM statement_line WHERE state = 'waiting'",
    );
    has("employees", "SELECT count(*) FROM party WHERE employee = 1");
    // Each document is issued as it is drafted: the history holds no drafts.
    assert_eq!(
        count(
            &book,
            "SELECT count(*) FROM invoice WHERE state = 'draft' AND kind <> 'template'"
        ),
        0
    );
}

#[test]
fn an_american_business_book_is_healthy_and_has_everything() {
    let (dir, app) = business(Country::Us, 7);
    assert_healthy(&app);
    assert_has_everything(&dir);
    let book = read_only(&dir);
    assert!(
        count(
            &book,
            "SELECT count(*) FROM invoice_tax t JOIN tax_code c ON c.id = t.tax_code_id
              WHERE c.code = 'WM-HP'"
        ) > 0,
        "no sales charged the city's tax"
    );
}

#[test]
fn a_german_business_book_is_healthy_and_has_everything() {
    let (dir, app) = business(Country::De, 7);
    assert_healthy(&app);
    assert_has_everything(&dir);
    let book = read_only(&dir);
    for format in ["xrechnung", "factur_x"] {
        assert!(
            count(
                &book,
                &format!(
                    "SELECT count(*) FROM invoice i JOIN party p ON p.id = i.party_id
                      WHERE p.document_format = '{format}' AND i.state = 'issued'"
                )
            ) > 0,
            "no invoices for the customer sent {format}"
        );
    }
    assert!(
        count(
            &book,
            "SELECT count(*) FROM split s JOIN account a ON a.id = s.account_id
              WHERE a.name = 'Input VAT'"
        ) > 0
    );
}

#[test]
fn the_same_seed_makes_the_same_book() {
    let (_first_dir, first) = business(Country::Us, 3);
    let (_again_dir, again) = business(Country::Us, 3);
    let (_other_dir, other) = business(Country::Us, 4);
    let digest = first.content_digest().unwrap();
    assert_eq!(digest, again.content_digest().unwrap());
    assert_ne!(digest, other.content_digest().unwrap());
}

/// What each transaction put in each receivable and payable account, and what is allocated
/// against it, read from the book's own rows: each open item must be the one less the other,
/// and what is open with each contact what their documents put there less their payments.
fn assert_open_items_add_up(country: Country) {
    let (dir, app) = business(country, 11);
    let book = read_only(&dir);
    let mut held: BTreeMap<(String, String), (i64, Option<String>, i64)> = BTreeMap::new();
    let mut statement = book
        .prepare(
            "SELECT s.txn_id, s.account_id, sum(s.quantity), t.party_id,
                    CASE a.role WHEN 'receivable' THEN 1 ELSE -1 END
               FROM split s JOIN account a ON a.id = s.account_id JOIN txn t ON t.id = s.txn_id
              WHERE a.role IN ('receivable', 'payable')
              GROUP BY s.txn_id, s.account_id",
        )
        .unwrap();
    let rows = statement
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, i64>(2)?,
                row.get::<_, Option<String>>(3)?,
                row.get::<_, i64>(4)?,
            ))
        })
        .unwrap();
    for row in rows {
        let (txn, account, quantity, party, sign) = row.unwrap();
        held.insert((txn, account), (quantity, party, sign));
    }
    let mut allocated: BTreeMap<(String, String), i64> = BTreeMap::new();
    let mut statement = book
        .prepare("SELECT debit_txn_id, credit_txn_id, account_id, amount FROM allocation")
        .unwrap();
    let rows = statement
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, i64>(3)?,
            ))
        })
        .unwrap();
    for row in rows {
        let (debit, credit, account, amount) = row.unwrap();
        // The debit side's part is lowered by what is set against it, the credit side's
        // raised.
        *allocated.entry((debit, account.clone())).or_default() -= amount;
        *allocated.entry((credit, account)).or_default() += amount;
    }
    let documents: BTreeMap<String, String> = {
        let mut statement = book
            .prepare("SELECT txn_id, kind FROM invoice WHERE txn_id IS NOT NULL")
            .unwrap();
        let rows = statement
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
            .unwrap();
        rows.map(Result::unwrap).collect()
    };

    let view = app
        .open_items_view(&OpenItemsQuery {
            contact: None,
            side: None,
            on: None,
            settled: true,
        })
        .unwrap();
    assert!(view.items.len() > 100, "only {} items", view.items.len());
    let mut seen = 0;
    // Each contact's open items, and what their documents and their payments put in the
    // account.
    let mut by_contact: BTreeMap<(String, String), (i64, i64, i64)> = BTreeMap::new();
    for item in &view.items {
        let key = (item.transaction.clone(), item.account.id.clone());
        let (quantity, party, sign) = held
            .get(&key)
            .unwrap_or_else(|| panic!("{} is not in the book's splits", item.number))
            .clone();
        let against = allocated.get(&key).copied().unwrap_or(0);
        assert_eq!(hundredths(&item.amount), sign * quantity, "{}", item.number);
        assert_eq!(
            hundredths(&item.open),
            sign * (quantity + against),
            "what is open on {} is not what it holds less what is set against it",
            item.number
        );
        assert_eq!(item.contact, party, "{}", item.number);
        if let Some(contact) = &item.contact {
            let entry = by_contact
                .entry((contact.clone(), item.account.id.clone()))
                .or_default();
            entry.0 += hundredths(&item.open);
            if documents.contains_key(&item.transaction) {
                entry.1 += sign * quantity;
            } else {
                entry.2 += sign * quantity;
            }
        }
        seen += 1;
    }
    // Every part the book's splits put in those accounts is an item of the view.
    assert_eq!(seen, held.len());
    assert!(by_contact.len() > 20, "only {} contacts", by_contact.len());
    for ((contact, account), (open, documents, payments)) in by_contact {
        assert_eq!(
            open,
            documents + payments,
            "what is open with {contact} in {account} is not what their documents put there \
             less what they paid"
        );
    }
}

#[test]
fn each_contacts_open_items_are_their_documents_less_their_payments() {
    assert_open_items_add_up(Country::Us);
    assert_open_items_add_up(Country::De);
}
