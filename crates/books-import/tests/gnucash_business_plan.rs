//! What GnuCash's business records become: contacts, tax codes, documents and allocations.
//!
//! The book is invented: see `business_fixture`. The figures expected here are GnuCash's own,
//! as `tools/gnucash-crosscheck/make_business_fixture.py` works them out.

mod business_fixture;

use books_domain::{AccountId, Date, PartyId, Rate, TransactionId};
use books_import::gnucash::{self, GcLot, GcTaxLine, GcTaxTable, GnuCashBook, Rational};
use books_import::{ContactRole, ImportPlan, PlannedContact, PlannedDocument, PlannedLine, plan};
use jiff::ZonedDateTime;
use jiff::tz::TimeZone;
use uuid::Uuid;

use business_fixture::{ratio, write_sqlite_book, xml_book};

/// What a book becomes, with fresh ids that are the same each time.
fn planned(book: &GnuCashBook) -> ImportPlan {
    planned_at(book, "2026-12-14T12:00:00+00:00[UTC]")
}

/// What it becomes when it is brought across at a moment somewhere.
fn planned_at(book: &GnuCashBook, now: &str) -> ImportPlan {
    let mut next = 0_u128;
    let mut new_id = || {
        next += 1;
        Uuid::from_u128(0xFFFF_0000_0000 + next)
    };
    let now: ZonedDateTime = now.parse().unwrap();
    plan(book, "studio", &now, &mut new_id).unwrap()
}

/// A record's guid in the fixture: `61` and `2` are customer 61…02.
fn guid(prefix: &str, last: &str) -> String {
    format!("{prefix}{last:0>width$}", width = 32 - prefix.len())
}

fn account(last: &str) -> AccountId {
    AccountId::from_uuid(Uuid::parse_str(&guid("a6", last)).unwrap())
}

fn contact<'a>(plan: &'a ImportPlan, name: &str) -> &'a PlannedContact {
    plan.business
        .contacts
        .iter()
        .find(|contact| contact.name == name)
        .unwrap()
}

/// The document of a kind with a number. A draft has none.
fn document<'a>(plan: &'a ImportPlan, kind: &str, number: &str) -> &'a PlannedDocument {
    plan.business
        .documents
        .iter()
        .find(|document| document.kind == kind && document.number == number)
        .unwrap()
}

fn line<'a>(document: &'a PlannedDocument, description: &str) -> &'a PlannedLine {
    document
        .lines
        .iter()
        .find(|line| line.description == description)
        .unwrap()
}

/// How a line is written: its quantity, its price and the percentage off.
fn written(line: &PlannedLine) -> (String, String, String) {
    (
        line.quantity.to_decimal(),
        line.price.to_decimal(),
        line.discount.to_percent(4),
    )
}

fn text(quantity: &str, price: &str, off: &str) -> (String, String, String) {
    (quantity.to_owned(), price.to_owned(), off.to_owned())
}

fn note<'a>(plan: &'a ImportPlan, code: &str) -> (u64, &'a str) {
    plan.report
        .notes
        .iter()
        .find(|note| note.code == code)
        .map_or((0, ""), |note| (note.count, note.detail.as_str()))
}

/// What GnuCash leaves open, leaving out what is settled.
fn open(plan: &ImportPlan) -> Vec<(&str, i64)> {
    plan.business
        .expected_open
        .iter()
        .filter(|one| one.open != 0)
        .map(|one| (one.label.as_str(), one.open))
        .collect()
}

#[test]
fn the_business_s_options_become_its_details() {
    let plan = planned(&xml_book());
    let details = plan.business.details.as_ref().unwrap();
    assert_eq!(details.name, "Marlow & Finch Design");
    assert_eq!(details.address, "22 Kestrel Row\nPort Ellis, WA 98001");
    assert_eq!(details.contact, "Sam Finch");
    assert_eq!(details.website, "https://marlowfinch.example");
    // A US employer's number is no VAT id.
    assert_eq!(
        (details.vat_id.as_str(), details.tax_number.as_str()),
        ("", "12-3456789")
    );
    assert_eq!(
        note(&plan, "import.business_details"),
        (1, "the fax number, 555-0101, was left out")
    );
    assert_eq!(
        plan.business.roles,
        [
            (account("3"), "receivable"),
            (account("4"), "receivable"),
            (account("7"), "payable"),
        ]
    );
}

#[test]
fn customers_vendors_and_employees_become_contacts() {
    let plan = planned(&xml_book());
    assert_eq!(plan.business.contacts.len(), 6);
    assert_eq!(plan.report.contacts, 6);

    let bakery = contact(&plan, "Harbor Lane Bakery");
    assert_eq!(
        bakery.id,
        PartyId::from_uuid(Uuid::parse_str(&guid("61", "1")).unwrap())
    );
    assert_eq!(bakery.role, ContactRole::Customer);
    assert_eq!(bakery.number.as_deref(), Some("000001"));
    assert_eq!(bakery.contact, "Dana Whitfield");
    assert_eq!(bakery.address, "14 Harbor Lane\nPort Ellis, WA 98000");
    assert!(
        bakery
            .delivery
            .starts_with("Harbor Lane Bakery\nLoading dock")
    );
    assert_eq!(bakery.credit_limit, Some(500_000));
    assert!(!bakery.prices_include_tax);
    let net_14 = &plan.business.terms[0];
    assert_eq!((net_14.name.as_str(), net_14.terms.due), ("Net 14", 14));
    assert_eq!(bakery.terms, Some(net_14.id));

    let quarry = contact(&plan, "Quarry Hill Books");
    assert!(quarry.prices_include_tax);
    assert_eq!(quarry.discount, Rate::new(1, 20).unwrap());
    assert_eq!(quarry.notes, "Fax: 555-0169");
    // Taxed by the book's own table, as it has none of its own.
    assert_eq!(quarry.tax_code, bakery.tax_code);
    assert!(quarry.tax_code.is_some());

    let ostwind = contact(&plan, "Ostwind Möbel GmbH");
    // Taxed its own way with no table is not taxed.
    assert_eq!(ostwind.tax_code, None);
    let euro = plan
        .commodities
        .iter()
        .find(|commodity| commodity.code == "EUR")
        .unwrap();
    assert_eq!(ostwind.currency, Some(euro.id));
    assert_eq!(bakery.currency, None);

    // Its number is one a customer still in use has.
    let closed = contact(&plan, "Old Mill Café");
    assert_eq!((closed.active, closed.number.as_deref()), (false, None));
    assert_eq!(closed.notes, "Closed in 2024.\nNumber in GnuCash: 000002");
    assert_eq!(
        note(&plan, "import.contacts"),
        (1, "Old Mill Café: number 000002 was already another's")
    );

    let supplier = contact(&plan, "Paper & Ink Supply");
    assert_eq!(supplier.role, ContactRole::Supplier);
    assert_eq!(supplier.number.as_deref(), Some("000001"));
    let robin = contact(&plan, "Robin Avery");
    assert_eq!(robin.role, ContactRole::Employee);
    assert_eq!(robin.card_account, Some(account("8")));
    assert_eq!(robin.notes, "Username: ravery\nRate: 45 an hour");

    let job = &plan.business.jobs[0];
    assert_eq!(job.contact, quarry.id);
    assert_eq!(
        (job.number.as_deref(), job.name.as_str(), job.open),
        (Some("JOB-001"), "Spring catalogue", true)
    );
    assert_eq!(job.rate.unwrap().to_decimal(), "60");
}

#[test]
fn numbers_carry_on_from_the_highest_gnucash_gave() {
    let plan = planned(&xml_book());
    let numbering: Vec<(&str, &str, u32)> = plan
        .business
        .numbering
        .iter()
        .map(|series| (series.kind, series.pattern.as_str(), series.first))
        .collect();
    assert_eq!(
        numbering,
        [
            // Its counter gave 7, but someone typed INV-00012.
            ("invoice", "INV-{number:5}", 13),
            ("bill", "{number:6}", 3),
            ("voucher", "{number:6}", 2),
            ("customer", "{number:6}", 5),
            ("supplier", "{number:6}", 2),
            ("employee", "{number:6}", 2),
            ("job", "JOB-{number:3}", 2),
        ]
    );
    let closed: Vec<(&str, &str)> = plan
        .business
        .closed_series
        .iter()
        .map(|series| (series.kind, series.name))
        .collect();
    assert_eq!(
        closed,
        [
            ("bill", "GnuCash bills"),
            ("voucher", "GnuCash expense vouchers"),
            ("invoice", "GnuCash invoices"),
            ("credit_note", "GnuCash credit notes"),
        ]
    );
}

#[test]
fn a_number_typed_without_its_noughts_still_counts() {
    let mut book = xml_book();
    book.business.vendors[0].id = "41".to_owned();
    book.business.customers[0].id = "BAKERY".to_owned();
    let plan = planned(&book);
    let first = |kind: &str| {
        plan.business
            .numbering
            .iter()
            .find(|series| series.kind == kind)
            .unwrap()
            .first
    };
    assert_eq!((first("supplier"), first("customer")), (42, 5));
}

#[test]
fn a_tax_table_becomes_a_code_whose_rates_are_dated_by_what_was_charged() {
    let plan = planned(&xml_book());
    let codes: Vec<(&str, &str, usize, bool)> = plan
        .business
        .codes
        .iter()
        .map(|code| {
            (
                code.code.as_str(),
                code.name.as_str(),
                code.parts.len(),
                code.active,
            )
        })
        .collect();
    // The copies posting froze are the tables they were copied from.
    assert_eq!(
        codes,
        [
            ("SALES-TAX", "Sales tax", 2, true),
            ("RECYCLING-FEE", "Recycling fee", 1, true),
            ("INPUT-TAX", "Input tax", 1, true),
        ]
    );
    let rates: Vec<(&str, Option<AccountId>, String)> = plan
        .business
        .rates
        .iter()
        .map(|rate| {
            let values: Vec<String> = rate
                .values
                .iter()
                .map(|(_, from, value)| format!("{}% from {from}", value.to_percent(4)))
                .collect();
            (rate.code.as_str(), rate.account, values.join(", "))
        })
        .collect();
    let rate = |code, last: &str, values: &str| (code, Some(account(last)), values.to_owned());
    assert_eq!(
        rates,
        [
            rate("SALES-TAX-STATE", "9", "6.5% from 2025-01-01"),
            // The county charged 2% on the first invoice, and 2.25% from the second.
            rate(
                "SALES-TAX-COUNTY",
                "a",
                "2% from 2025-01-01, 2.25% from 2025-02-03"
            ),
            rate("RECYCLING-FEES-0.50", "b", ""),
            rate("TAX-PAID", "5", "10% from 2025-01-01"),
        ]
    );
    assert_eq!(
        note(&plan, "import.tax_tables_changed"),
        (1, "Sales tax (8.5%, now 8.75%)")
    );
    assert_eq!(
        note(&plan, "import.tax_fixed_amounts"),
        (1, "Recycling fees 0.50")
    );
}

#[test]
fn a_posted_document_keeps_the_figures_it_was_posted_with() {
    let plan = planned(&xml_book());
    assert_eq!(plan.report.invoices, 10);
    let found: Vec<(String, i64, i64, i64)> = plan
        .business
        .documents
        .iter()
        .filter_map(|document| {
            let posting = document.posting.as_ref()?;
            Some((
                format!(
                    "{} {}, {}, due {}",
                    document.kind, document.number, document.date, posting.due
                ),
                document.net,
                document.tax,
                document.total,
            ))
        })
        .collect();
    let row = |what: &str, net, tax, total| (what.to_owned(), net, tax, total);
    // Purchases first, so that a cost is there before the invoice that charges it on.
    assert_eq!(
        found,
        [
            row(
                "bill 000001, 2025-01-15, due 2025-01-29",
                52_940,
                3_750,
                56_690
            ),
            row(
                "supplier_credit 000002, 2025-01-20, due 2025-02-03",
                3_750,
                375,
                4_125
            ),
            row(
                "voucher 000001, 2025-02-14, due 2025-02-14",
                32_640,
                0,
                32_640
            ),
            row(
                "invoice 000001, 2025-01-10, due 2025-01-24",
                98_999,
                8_415,
                107_414
            ),
            row(
                "invoice 000002, 2025-02-03, due 2025-02-17",
                39_994,
                3_719,
                43_713
            ),
            row(
                "credit_note 000003, 2025-02-10, due 2025-02-24",
                5_000,
                438,
                5_438
            ),
            row(
                "invoice 000004, 2025-02-20, due 2025-03-10",
                86_310,
                7_552,
                93_862
            ),
            row(
                "invoice 000005, 2025-03-05, due 2025-03-19",
                13_546,
                186,
                13_732
            ),
            row(
                "invoice INV-00012, 2025-03-12, due 2025-03-12",
                50_000,
                0,
                50_000
            ),
        ]
    );
    for document in &plan.business.documents {
        let Some(posting) = &document.posting else {
            continue;
        };
        let lines: i64 = document.lines.iter().map(|line| line.amount).sum();
        let taxes: i64 = document.taxes.iter().map(|tax| tax.amount).sum();
        assert_eq!((document.net, document.tax), (lines, taxes));
        assert_eq!(document.rounding, 0);
        assert_eq!(document.total, document.net + document.tax);
        assert_eq!(plan.business.parties[&posting.txn], document.contact);
    }

    // The first invoice was charged the county's old rate, and still says so.
    let first = document(&plan, "invoice", "000001");
    let taxes: Vec<(String, i64, i64)> = first
        .taxes
        .iter()
        .map(|tax| (tax.rate.to_percent(4), tax.base, tax.amount))
        .collect();
    assert_eq!(
        taxes,
        [
            ("6.5".to_owned(), 98_999, 6_435),
            ("2".to_owned(), 98_999, 1_980),
        ]
    );
    // A fixed amount has no rate, only what it came to.
    let fifth = document(&plan, "invoice", "000005");
    assert_eq!(
        (fifth.taxes[0].rate, fifth.taxes[0].amount),
        (Rate::ZERO, 50)
    );
}

#[test]
fn a_line_says_what_its_entry_did() {
    let plan = planned(&xml_book());
    let first = document(&plan, "invoice", "000001");
    let logo = line(first, "Logo design");
    assert_eq!(written(logo), text("10", "85", "0"));
    assert_eq!(logo.unit, "Hours");
    assert_eq!(logo.account, Some(account("f")));
    let cards = line(first, "Business cards, 3 boxes");
    assert_eq!(
        (written(cards), cards.amount),
        (text("3", "33.33", "10"), 8_999)
    );
    // 10.00 off 60.00, which Books keeps as the part it is.
    let rush = line(first, "Rush fee");
    assert_eq!(rush.discount, Rate::new(1, 6).unwrap());
    // 12.00 with its tax is 11.0344... without, written with no more places than it takes.
    let fourth = document(&plan, "invoice", "000004");
    assert!(!fourth.prices_include_tax);
    let proofs = line(fourth, "Proof copies");
    assert_eq!(
        (written(proofs), proofs.amount),
        (text("3", "11.034", "0"), 3_310)
    );

    // A voucher's hotel went on the company card, so the employee was never owed it.
    let voucher = document(&plan, "voucher", "000001");
    let hotel = line(voucher, "Hotel, two nights");
    assert!(hotel.card && !line(voucher, "Train to trade fair").card);
    assert_eq!(hotel.served, Some(Date::constant(2025, 2, 12)));
    assert_eq!(voucher.notes, "Trade fair in Spokane");
}

#[test]
fn a_cost_charged_on_is_a_line_of_the_bill_and_of_the_invoice() {
    let plan = planned(&xml_book());
    let bill = document(&plan, "bill", "000001");
    let invoice = document(&plan, "invoice", "000004");
    let quarry = contact(&plan, "Quarry Hill Books");
    let bought = line(bill, "Binding wire");
    let sold = line(invoice, "Binding wire");
    assert_eq!((bought.charge_to, bought.job), (Some(quarry.id), None));
    assert_eq!(sold.charges, Some(bought.id));
    assert_ne!(sold.id, bought.id);
    assert_eq!(sold.served, Some(Date::constant(2025, 1, 15)));

    // One still to charge on, under its job.
    let ink = line(bill, "Ink cartridges");
    let job = &plan.business.jobs[0];
    assert_eq!((ink.charge_to, ink.job), (Some(quarry.id), Some(job.id)));
    assert_eq!(invoice.job, Some(job.id));
    assert_eq!(invoice.order_ref, "PO 4471");
    assert_eq!(bill.their_number, "PI-20931");
}

#[test]
fn what_was_not_posted_is_a_draft_worked_out_afresh() {
    let plan = planned(&xml_book());
    let draft = document(&plan, "invoice", "");
    assert_eq!(draft.posting, None);
    assert!(draft.taxes.is_empty());
    assert_eq!(draft.memo, "Invoice INV-00007 in GnuCash, not posted");
    // Fifty at 2.10 with their tax, at the rates of the day it is dated.
    assert!(draft.prices_include_tax);
    assert_eq!((draft.net, draft.tax, draft.total), (9_655, 845, 10_500));
    let posters = line(draft, "Poster run");
    assert_eq!(
        (written(posters), posters.amount),
        (text("50", "2.1", "0"), 10_500)
    );
}

#[test]
fn what_has_no_date_takes_the_day_it_is_where_the_person_is() {
    // Eight in the evening on 31 December, when it is 2027 in UTC.
    let evening = "2026-12-31T20:00:00-05:00[America/New_York]";
    let mut book = xml_book();
    for invoice in &mut book.business.invoices {
        if invoice.posted.is_none() {
            invoice.opened = None;
        }
    }
    let plan = planned_at(&book, evening);
    let draft = document(&plan, "invoice", "");
    assert_eq!(draft.date, Date::constant(2026, 12, 31));

    // With nothing in the book dated, its tax rates count from the start of this year.
    book.transactions.clear();
    book.business.invoices.clear();
    let plan = planned_at(&book, evening);
    let mut counted_from = plan
        .business
        .rates
        .iter()
        .flat_map(|rate| &rate.values)
        .map(|(_, from, _)| *from);
    assert!(counted_from.clone().next().is_some());
    assert!(counted_from.all(|from| from == Date::constant(2026, 1, 1)));
}

#[test]
fn lots_become_allocations_between_whole_transactions() {
    let plan = planned(&xml_book());
    let when = |txn: TransactionId| {
        let (transaction, _) = plan
            .transactions
            .iter()
            .find(|(transaction, _)| transaction.id == txn)
            .unwrap();
        transaction.post_date.to_string()[5..].to_owned()
    };
    let pairs: Vec<(String, i64)> = plan
        .business
        .allocations
        .iter()
        .map(|one| {
            let what = format!(
                "{} with {} on {}",
                when(one.debit),
                when(one.credit),
                one.date
            );
            (what, one.amount)
        })
        .collect();
    let pair = |what: &str, amount| (what.to_owned(), amount);
    assert_eq!(
        pairs,
        [
            pair("01-10 with 01-24 on 2025-01-24", 50_000),
            // The credit note itself, not the link that set it against the invoice.
            pair("02-03 with 02-10 on 2025-02-10", 5_438),
            // Paid ahead, so it counts from the invoice.
            pair("02-20 with 02-05 on 2025-02-20", 93_862),
            pair("01-10 with 02-25 on 2025-02-25", 40_000),
            pair("02-03 with 02-25 on 2025-02-25", 38_275),
            pair("03-05 with 03-20 on 2025-03-20", 13_732),
            // The supplier's credit came off what was paid for the bill.
            pair("01-20 with 01-15 on 2025-01-20", 4_125),
            pair("01-29 with 01-15 on 2025-01-29", 52_565),
            pair("02-28 with 02-14 on 2025-02-28", 8_640),
        ]
    );
    assert_eq!(
        open(&plan),
        [
            ("Invoice 000001", 17_414),
            ("Quarry Hill Books, 2025-02-05", -26_138),
            ("Harbor Lane Bakery, 2025-03-20", -1_268),
            ("Invoice INV-00012", 50_000),
        ]
    );
    // Every one of them is with somebody: what paid, as well as what was paid.
    assert_eq!(plan.business.parties.len(), 16);
    assert_eq!(note(&plan, "import.allocation_capped"), (0, ""));

    // These lots are no investments, so they choose nothing.
    assert!(plan.lot_choices.is_empty() && plan.investing.is_empty());
    assert_eq!(plan.report.lots, 0);
    assert_eq!(note(&plan, "import.lot_titles"), (0, ""));
}

#[test]
fn what_differs_is_in_the_report() {
    let plan = planned(&xml_book());
    assert_eq!(note(&plan, "import.invoice_totals_differ"), (0, ""));
    assert_eq!(
        note(&plan, "import.invoice_tax"),
        (
            2,
            "Invoice 000002: 37.19 in GnuCash, 35.00 by Books' rules, as a discount was not \
             taken before tax; Invoice 000005: 1.86 in GnuCash, 1.85 by Books' rules"
        )
    );
    // Each document whose tax is GnuCash's says so beside it, for its page to show long after.
    assert_eq!(
        document(&plan, "invoice", "000002").memo,
        "Tax as GnuCash posted it: 37.19. Books' rules give 35.00, as a discount was not taken \
         before tax."
    );
    assert_eq!(
        document(&plan, "invoice", "000005").memo,
        "Tax as GnuCash posted it: 1.86. Books' rules give 1.85."
    );
    assert_eq!(document(&plan, "invoice", "000004").memo, "");
    assert_eq!(note(&plan, "import.business_repairs"), (1, "1 empty lot"));
    assert_eq!(note(&plan, "import.orders").0, 1);
}

#[test]
fn a_sqlite_book_plans_the_same_business() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("business.sqlite.gnucash");
    write_sqlite_book(&path);
    let (xml, sqlite) = (
        planned(&xml_book()),
        planned(&gnucash::read(&path, &TimeZone::UTC).unwrap()),
    );
    assert_eq!(xml.business.documents, sqlite.business.documents);
    assert_eq!(xml.business.allocations, sqlite.business.allocations);
    assert_eq!(xml.business, sqlite.business);
    assert_eq!(xml.report.notes, sqlite.report.notes);
}

#[test]
fn an_invoice_whose_transaction_is_gone_comes_back_as_a_draft() {
    let mut book = xml_book();
    let posted = book.business.invoices[0].posted_txn.clone().unwrap();
    book.transactions.retain(|txn| txn.guid != posted);
    let plan = planned(&book);
    let drafts: Vec<&PlannedDocument> = plan
        .business
        .documents
        .iter()
        .filter(|document| document.posting.is_none())
        .collect();
    assert_eq!(drafts.len(), 2);
    assert_eq!(drafts[0].memo, "Invoice 000001 in GnuCash");
    assert_eq!(
        note(&plan, "import.invoices_unposted"),
        (
            1,
            "Invoice 000001: its transaction could not be brought across"
        )
    );
    // What paid it is now all open.
    let open = open(&plan);
    assert!(open.contains(&("Harbor Lane Bakery, 2025-01-24", -50_000)));
    assert!(open.contains(&("Harbor Lane Bakery, 2025-02-25", -40_000)));
}

#[test]
fn what_belongs_to_nobody_is_left_out_and_said() {
    let mut book = xml_book();
    let quarry = guid("61", "2");
    book.business
        .customers
        .retain(|customer| customer.guid != quarry);
    let plan = planned(&book);
    // Its invoice, through its job, and its draft.
    assert_eq!(plan.business.documents.len(), 8);
    assert_eq!(
        note(&plan, "import.invoices_left_out"),
        (2, "invoice 000004; invoice INV-00007")
    );
    assert!(plan.business.jobs.is_empty());
    assert!(
        note(&plan, "import.contacts")
            .1
            .contains("job Spring catalogue")
    );
    // The bill's costs were for that customer, so nobody is left to charge them to.
    let bill = document(&plan, "bill", "000001");
    assert!(bill.lines.iter().all(|line| line.charge_to.is_none()));
    // Its invoice and what it paid are still in the book, with nobody, and still settle what
    // they settled there.
    let open = open(&plan);
    assert!(open.contains(&("Quarry Hill Books, 2025-02-05", -26_138)));
    // Its number is free now, so the closed café has it back.
    let closed = contact(&plan, "Old Mill Café");
    assert_eq!(closed.number.as_deref(), Some("000002"));
}

#[test]
fn a_total_its_lines_do_not_come_to_is_kept_and_said() {
    // As a file mended by hand might be: the entry says more than was posted.
    let mut book = xml_book();
    let entry = book
        .business
        .entries
        .iter_mut()
        .find(|entry| entry.description == "Logo design")
        .unwrap();
    entry.sale.price = ratio(90, 1);
    let plan = planned(&book);
    let first = document(&plan, "invoice", "000001");
    // Its lines are as GnuCash has them, its tax and its total as they were posted, and the
    // difference is its rounding.
    assert_eq!(
        (first.net, first.tax, first.rounding, first.total),
        (103_999, 8_415, -5_000, 107_414)
    );
    assert_eq!(
        note(&plan, "import.invoice_totals_differ"),
        (
            1,
            "Invoice 000001: posted 1074.14, its lines come to 1128.39"
        )
    );
}

#[test]
fn a_percentage_below_nought_is_kept_only_for_what_charged_it() {
    // As income tax held back is written in some countries: 500.00 earned, 10% of it held
    // back, and 450.00 owed.
    let mut book = xml_book();
    let withheld = guid("67", "ff");
    book.business.tax_tables.push(GcTaxTable {
        guid: withheld.clone(),
        name: "Withheld 10%".to_owned(),
        hidden: false,
        parent: None,
        lines: vec![GcTaxLine {
            account: guid("a6", "5"),
            amount: Rational { num: -10, den: 1 },
            percent: true,
        }],
    });
    let invoice = book
        .business
        .invoices
        .iter()
        .find(|invoice| invoice.id == "000005")
        .unwrap()
        .clone();
    let mut entries = book
        .business
        .entries
        .iter_mut()
        .filter(|entry| entry.invoice.as_ref() == Some(&invoice.guid));
    let only = entries.next().unwrap();
    only.quantity = ratio(1, 1);
    only.sale.price = ratio(500, 1);
    only.sale.discount = None;
    only.sale.tax_table = Some(withheld);
    for other in entries {
        other.invoice = None;
        other.bill = None;
    }
    let posted = book
        .transactions
        .iter_mut()
        .find(|txn| Some(&txn.guid) == invoice.posted_txn.as_ref())
        .unwrap();
    posted.splits.truncate(3);
    for (split, (last, cents)) in
        posted
            .splits
            .iter_mut()
            .zip([("3", 45_000), ("5", 5_000), ("10", -50_000)])
    {
        split.account = guid("a6", last);
        split.value = ratio(cents, 100);
        split.quantity = ratio(cents, 100);
    }

    let plan = planned(&book);
    let found = document(&plan, "invoice", "000005");
    assert_eq!(
        (found.net, found.tax, found.rounding, found.total),
        (50_000, -5_000, 0, 45_000)
    );
    assert_eq!(
        (found.taxes[0].rate, found.taxes[0].amount),
        (Rate::ZERO, -5_000)
    );
    let rate = plan
        .business
        .rates
        .iter()
        .find(|rate| rate.id == found.taxes[0].tax_rate)
        .unwrap();
    assert!(rate.values.is_empty());
    assert!(
        note(&plan, "import.tax_fixed_amounts")
            .1
            .contains("Tax paid -10%")
    );
    assert_eq!(note(&plan, "import.invoice_totals_differ"), (0, ""));
    // The line that was taken off it is on no invoice now.
    assert_eq!(
        note(&plan, "import.invoices_left_out"),
        (1, "a line on no invoice, “Sticker sheets”")
    );
}

#[test]
fn what_gnucash_would_repair_is_counted() {
    let mut book = xml_book();
    // A second posting of the first invoice, and a lot that says it holds it.
    let first = book.business.invoices[0].clone();
    let payment = book
        .transactions
        .iter_mut()
        .find(|txn| txn.kind == Some('P'))
        .unwrap();
    payment.invoice = Some(first.guid.clone());
    let spare = guid("d6", "fff");
    book.lots.push(GcLot {
        guid: spare.clone(),
        account: first.posted_account.clone().unwrap(),
        titled: true,
        invoice: Some(first.guid),
        owner: None,
    });
    // A link that puts one of its pieces where nothing answers it.
    let credited = book
        .business
        .invoices
        .iter()
        .find(|invoice| invoice.credit_note && invoice.id == "000003")
        .unwrap()
        .posted_lot
        .clone();
    let link = book
        .transactions
        .iter_mut()
        .find(|txn| txn.kind == Some('L'))
        .unwrap();
    for split in &mut link.splits {
        if split.lot == credited {
            split.lot = Some(spare.clone());
        }
    }
    let plan = planned(&book);
    assert_eq!(
        note(&plan, "import.business_repairs"),
        (
            4,
            "1 empty lot; 1 lot tied to an invoice it does not hold; 1 link between lots that \
             links nothing; 1 invoice posted a second time"
        )
    );
    // The link put nothing in the account altogether, so it can settle nothing.
    assert_eq!(
        note(&plan, "import.allocation_capped"),
        (
            1,
            "Invoice 000002 with Harbor Lane Bakery, 2025-02-10: 54.38"
        )
    );
}

#[test]
fn a_book_with_no_business_records_has_no_business() {
    let mut book = xml_book();
    book.business = gnucash::GcBusiness::default();
    let plan = planned(&book);
    assert_eq!(plan.business, books_import::PlannedBusiness::default());
    assert_eq!((plan.report.contacts, plan.report.invoices), (0, 0));
    // Its receivable lots are still no investments.
    assert!(plan.lot_choices.is_empty() && plan.investing.is_empty());

    // A company's name alone is enough to set it up.
    book.business
        .options
        .insert("Company Name".to_owned(), "Marlow & Finch".to_owned());
    let plan = planned(&book);
    assert_eq!(
        plan.business.details.as_ref().unwrap().name,
        "Marlow & Finch"
    );
    assert_eq!(plan.business.roles.len(), 3);
}
