//! Reading GnuCash's business records from both kinds of file.
//!
//! The book is invented: see `business_fixture`.

mod business_fixture;

use books_domain::Date;
use books_import::gnucash::{
    self, DiscountKind, DiscountWhen, GcOwner, GnuCashBook, OwnerKind, Rational, TermKind,
};

use business_fixture::{ratio, write_sqlite_book, xml_book};
use jiff::tz::TimeZone;

fn owner(kind: OwnerKind, guid: &str) -> Option<GcOwner> {
    Some(GcOwner {
        kind,
        guid: guid.to_owned(),
    })
}

#[test]
fn an_xml_book_s_business_records_are_read_whole() {
    let book = xml_book();
    let business = &book.business;

    assert!(book.left_behind.business.is_empty());
    assert_eq!(business.orders, 1);
    assert_eq!(business.customers.len(), 4);
    let bakery = &business.customers[0];
    assert_eq!(bakery.id, "000001");
    assert_eq!(bakery.name, "Harbor Lane Bakery");
    assert_eq!(bakery.address.name, "Dana Whitfield");
    assert!(!bakery.ship_address.lines[0].is_empty());
    assert_eq!(bakery.notes, "Pays by bank transfer.");
    assert_eq!(bakery.credit_limit, ratio(5000, 1));
    assert_eq!(bakery.tax_included, "NO");
    assert_eq!(
        bakery.tax_table.as_deref(),
        Some("67000000000000000000000000000001")
    );
    assert!(bakery.terms.is_some());
    let quarry = &business.customers[1];
    assert_eq!(quarry.tax_included, "YES");
    assert_eq!(quarry.discount, ratio(5, 1));
    assert_eq!(quarry.address.fax, "555-0169");
    assert_eq!(quarry.tax_table, None, "its own table is not in use");
    assert_eq!(business.customers[2].currency.as_ref().unwrap().code, "EUR");
    assert_eq!(business.customers[2].name, "Ostwind Möbel GmbH");
    assert!(!business.customers[3].active);

    assert_eq!(business.vendors[0].notes, "Delivers on Tuesdays.");
    assert!(business.vendors[0].tax_table.is_some());
    let robin = &business.employees[0];
    assert_eq!(robin.username, "ravery");
    assert_eq!(robin.address.name, "Robin Avery");
    assert_eq!(robin.rate, ratio(45, 1));
    assert_eq!(
        robin.card_account.as_deref(),
        Some("a6000000000000000000000000000008")
    );
    let job = &business.jobs[0];
    assert_eq!(
        (job.id.as_str(), job.name.as_str()),
        ("JOB-001", "Spring catalogue")
    );
    assert_eq!(job.reference, "PO 4471");
    assert_eq!(job.rate, ratio(60, 1));
    assert_eq!(
        job.owner,
        owner(OwnerKind::Customer, "61000000000000000000000000000002")
    );

    let net_14 = business
        .terms
        .iter()
        .find(|terms| terms.name == "Net 14" && !terms.hidden)
        .unwrap();
    assert_eq!(net_14.kind, TermKind::Days);
    assert_eq!((net_14.due_days, net_14.discount_days), (14, 7));
    assert_eq!(net_14.discount, ratio(2, 1));
    let tenth = business
        .terms
        .iter()
        .find(|terms| terms.kind == TermKind::Proximo && !terms.hidden)
        .unwrap();
    assert_eq!((tenth.due_days, tenth.cutoff), (10, 25));
    assert!(
        business
            .terms
            .iter()
            .any(|terms| { terms.hidden && terms.parent.as_deref() == Some(tenth.guid.as_str()) })
    );

    let sales_tax = &business.tax_tables[0];
    assert_eq!(sales_tax.name, "Sales tax");
    assert_eq!(sales_tax.lines.len(), 2);
    assert!(sales_tax.lines.iter().all(|line| line.percent));
    assert!(business.tax_tables.iter().any(|table| {
        table.lines.len() == 1
            && !table.lines[0].percent
            && table.lines[0].amount.to_minor(2) == Some(50)
    }));

    assert_eq!(business.invoices.len(), 10);
    let first = &business.invoices[0];
    assert_eq!(first.id, "000001");
    assert_eq!(first.posted, Some(Date::constant(2025, 1, 10)));
    assert!(first.posted_txn.is_some() && first.posted_lot.is_some());
    assert!(!first.credit_note);
    assert_eq!(
        business
            .invoices
            .iter()
            .filter(|invoice| invoice.credit_note)
            .count(),
        2
    );
    let draft = business
        .invoices
        .iter()
        .find(|invoice| invoice.id == "INV-00007")
        .unwrap();
    assert_eq!((draft.posted, draft.posted_txn.as_ref()), (None, None));
    assert!(business.invoices.iter().any(|invoice| matches!(
        &invoice.owner,
        Some(GcOwner {
            kind: OwnerKind::Job,
            ..
        })
    )));

    assert_eq!(business.entries.len(), 18);
    let mut kinds: Vec<(DiscountKind, DiscountWhen)> = business
        .entries
        .iter()
        .filter(|entry| entry.sale.discount != Some(Rational::ZERO))
        .map(|entry| (entry.sale.discount_kind, entry.sale.discount_when))
        .collect();
    kinds.sort_by_key(|kind| format!("{kind:?}"));
    kinds.dedup();
    assert!(kinds.len() >= 4, "{kinds:?}");
    assert!(business.entries.iter().any(|entry| entry.card));
    let charged_on = business
        .entries
        .iter()
        .find(|entry| entry.invoice.is_some() && entry.bill.is_some())
        .unwrap();
    assert!(charged_on.billable);
    assert!(
        business
            .entries
            .iter()
            .any(|entry| entry.billable && entry.invoice.is_none())
    );

    assert_eq!(business.counters["gncInvoice"], 7);
    assert_eq!(business.counter_formats["gncInvoice"], "INV-%05li");
    assert_eq!(business.options["Company Name"], "Marlow & Finch Design");
    assert_eq!(
        business.options["Company Address"],
        "22 Kestrel Row\nPort Ellis, WA 98001"
    );
}

#[test]
fn lots_and_transactions_name_the_documents_they_belong_to() {
    let book = xml_book();

    let invoice = &book.business.invoices[0];
    let posted = book
        .transactions
        .iter()
        .find(|txn| Some(&txn.guid) == invoice.posted_txn.as_ref())
        .unwrap();
    assert_eq!(posted.invoice.as_ref(), Some(&invoice.guid));
    assert_eq!(posted.due, Some(Date::constant(2025, 1, 24)));
    assert_eq!(posted.kind, Some('I'));
    let lot = book
        .lots
        .iter()
        .find(|lot| Some(&lot.guid) == invoice.posted_lot.as_ref())
        .unwrap();
    assert_eq!(lot.invoice.as_ref(), Some(&invoice.guid));
    assert_eq!(lot.owner, None);

    assert_eq!(
        book.transactions
            .iter()
            .filter(|txn| txn.kind == Some('P'))
            .count(),
        6
    );
    assert_eq!(
        book.transactions
            .iter()
            .filter(|txn| txn.kind == Some('L'))
            .count(),
        1
    );
    let ahead: Vec<&GcOwner> = book
        .lots
        .iter()
        .filter(|lot| lot.invoice.is_none())
        .map(|lot| lot.owner.as_ref().unwrap())
        .collect();
    assert_eq!(ahead.len(), 3);
    assert!(ahead.iter().all(|owner| owner.kind == OwnerKind::Customer));
}

#[test]
fn a_sqlite_book_s_business_records_read_exactly_as_the_xml_copy_s() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("business.sqlite.gnucash");
    write_sqlite_book(&path);

    let xml = xml_book();
    let sqlite = gnucash::read(&path, &TimeZone::UTC).unwrap();

    let (a, b) = (&xml.business, &sqlite.business);
    assert_eq!(a.customers, b.customers);
    assert_eq!(a.vendors, b.vendors);
    assert_eq!(a.employees, b.employees);
    assert_eq!(a.jobs, b.jobs);
    assert_eq!(a.terms, b.terms);
    assert_eq!(a.invoices, b.invoices);
    assert_eq!(a.counters, b.counters);
    assert_eq!(a.counter_formats, b.counter_formats);
    assert_eq!(a.options, b.options);
    assert_eq!(a.orders, b.orders);
    // Amounts are the same figure, though each kind of file writes its own fraction.
    let figure = |amount: Option<Rational>| amount.map(|amount| amount.to_minor(8).unwrap());
    let tables = |book: &GnuCashBook| {
        book.business
            .tax_tables
            .iter()
            .map(|table| {
                (
                    table.guid.clone(),
                    table.name.clone(),
                    table.hidden,
                    table.parent.clone(),
                    table
                        .lines
                        .iter()
                        .map(|line| {
                            (
                                line.account.clone(),
                                figure(Some(line.amount)),
                                line.percent,
                            )
                        })
                        .collect::<Vec<_>>(),
                )
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(tables(&xml), tables(&sqlite));
    assert_eq!(a.entries, b.entries);

    assert_eq!(xml.lots, sqlite.lots);
    let links = |book: &GnuCashBook| {
        let mut links: Vec<_> = book
            .transactions
            .iter()
            .map(|txn| (txn.guid.clone(), txn.invoice.clone(), txn.due, txn.kind))
            .collect();
        links.sort();
        links
    };
    assert_eq!(links(&xml), links(&sqlite));
}
