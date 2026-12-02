//! The business's details, contacts, terms, tax codes and series, as the store keeps them.

use books_domain::{
    Account, AccountId, AccountKind, BookId, ChangeSetId, Commodity, CommodityId, CommodityKind,
    Date, PartyId, Rate, Scale, SeriesId, TaxCodeId, TaxCodePartId, TaxRateId, TaxRateValueId,
    TermsId,
};
use books_store::{
    Address, BusinessRow, NewChangeSet, PartyRow, Problem, SeriesRow, Stamp, Store, TaxCodeRow,
    TaxRateRow, TaxRateValueRow, TermsRow,
};
use jiff::Timestamp;
use uuid::Uuid;

/// A book with dollars, a receivable account and a liability for sales tax, and a clock that
/// hands out ids in order.
struct Book {
    store: Store,
    ticks: u128,
    usd: CommodityId,
    receivable: AccountId,
    sales_tax: AccountId,
}

impl Book {
    fn new() -> Self {
        let mut book = Book {
            store: Store::in_memory().unwrap(),
            ticks: 100,
            usd: CommodityId::from_uuid(Uuid::from_u128(1)),
            receivable: AccountId::from_uuid(Uuid::from_u128(2)),
            sales_tax: AccountId::from_uuid(Uuid::from_u128(3)),
        };
        let usd = Commodity::new(
            book.usd,
            CommodityKind::Currency,
            "USD",
            "US dollar",
            Scale::new(2).unwrap(),
        )
        .unwrap();
        let account = |id, name: &str, kind| Account {
            id,
            parent: None,
            name: name.into(),
            code: None,
            kind,
            commodity: usd.id,
            placeholder: false,
            hidden: false,
            description: String::new(),
            notes: String::new(),
        };
        let receivable = account(book.receivable, "Accounts receivable", AccountKind::Asset);
        let sales_tax = account(book.sales_tax, "Sales tax payable", AccountKind::Liability);
        let id = BookId::from_uuid(book.uuid());
        let at = book.now();
        let change = book.change("book.create");
        book.store
            .write(&change, |writer| {
                writer.insert_commodity(&usd)?;
                writer.insert_book(id, "Business", usd.id, at)?;
                writer.insert_account(&receivable, 0)?;
                writer.insert_account(&sales_tax, 1)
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

    fn undo(&mut self) {
        let stamp = self.stamp();
        assert!(self.store.undo(&stamp).unwrap().is_some());
    }

    fn redo(&mut self) {
        let stamp = self.stamp();
        assert!(self.store.redo(&stamp).unwrap().is_some());
    }

    fn digest(&self) -> String {
        self.store.content_digest().unwrap()
    }

    fn assert_healthy(&self) {
        assert_eq!(self.store.verify().unwrap(), Vec::<Problem>::new());
    }

    /// What the latest change set was about.
    fn subjects_of_latest(&self) -> Vec<String> {
        let read = self.store.read();
        let latest = read.latest_change().unwrap();
        let mut subjects = read.subjects_since(latest - 1, 50).unwrap().unwrap();
        subjects.sort();
        subjects
    }

    fn party(&mut self, name: &str) -> PartyRow {
        PartyRow {
            id: PartyId::from_uuid(self.uuid()),
            name: name.into(),
            customer: true,
            supplier: false,
            employee: false,
            customer_number: None,
            supplier_number: None,
            employee_number: None,
            contact: String::new(),
            email: String::new(),
            phone: String::new(),
            address: Address::default(),
            delivery: Address::default(),
            vat_id: String::new(),
            tax_number: String::new(),
            registration: String::new(),
            endpoint_scheme: String::new(),
            endpoint_id: String::new(),
            buyer_reference: String::new(),
            iban: String::new(),
            bic: String::new(),
            currency: None,
            terms: None,
            tax_code: None,
            exempt_reason: String::new(),
            exempt_certificate: String::new(),
            exempt_until: None,
            income_account: None,
            expense_account: None,
            card_account: None,
            prices_include_tax: false,
            discount: Rate::ZERO,
            credit_limit: None,
            language: String::new(),
            document_format: "pdf".into(),
            notes: String::new(),
            active: true,
        }
    }
}

fn date(text: &str) -> Date {
    text.parse().unwrap()
}

fn percent(text: &str) -> Rate {
    Rate::parse_percent(text).unwrap()
}

#[test]
fn the_business_details_are_kept_replaced_and_undone() {
    let mut book = Book::new();
    let before = book.digest();
    let mut details = BusinessRow {
        name: "Harbor Lane Studio (made up)".into(),
        address: Address {
            lines: "1 Example Street".into(),
            postcode: "98101".into(),
            city: "Seattle".into(),
            region: "WA".into(),
            country: "US".into(),
        },
        language: "en".into(),
        ..BusinessRow::default()
    };
    let change = book.change("business.edit");
    book.store
        .write(&change, |writer| writer.put_business(&details))
        .unwrap();
    assert_eq!(book.store.read().business().unwrap(), Some(details.clone()));
    assert_eq!(book.subjects_of_latest(), vec!["business".to_owned()]);
    let first = book.digest();

    details.email = "office@example.com".into();
    let change = book.change("business.edit");
    book.store
        .write(&change, |writer| writer.put_business(&details))
        .unwrap();
    assert_eq!(
        book.store.read().business().unwrap().unwrap().email,
        "office@example.com"
    );

    book.undo();
    assert_eq!(book.digest(), first);
    book.undo();
    assert_eq!(book.digest(), before);
    assert_eq!(book.store.read().business().unwrap(), None);
    book.redo();
    assert_eq!(book.digest(), first);
    book.assert_healthy();
}

#[test]
fn a_contact_is_added_changed_and_deleted_each_undone_exactly() {
    let mut book = Book::new();
    let before = book.digest();
    let mut contact = book.party("Harbor Lane Bakery (made up)");
    contact.customer_number = Some("C-0001".into());
    let change = book.change("contact.create");
    book.store
        .write(&change, |writer| writer.insert_party(&contact))
        .unwrap();
    assert_eq!(
        book.subjects_of_latest(),
        vec![format!("party:{}", contact.id)]
    );
    let added = book.digest();

    contact.supplier = true;
    contact.supplier_number = Some("S-0001".into());
    contact.discount = percent("2.5");
    contact.exempt_until = Some(date("2027-12-31"));
    contact.credit_limit = Some(500_000);
    let change = book.change("contact.edit");
    book.store
        .write(&change, |writer| writer.update_party(&contact))
        .unwrap();
    assert_eq!(
        book.store.read().party(contact.id).unwrap(),
        Some(contact.clone())
    );
    let changed = book.digest();

    let change = book.change("contact.delete");
    book.store
        .write(&change, |writer| writer.delete_party(contact.id))
        .unwrap();
    assert_eq!(book.store.read().parties().unwrap(), Vec::new());

    book.undo();
    assert_eq!(book.digest(), changed);
    book.undo();
    assert_eq!(book.digest(), added);
    book.undo();
    assert_eq!(book.digest(), before);
    book.redo();
    book.redo();
    assert_eq!(book.digest(), changed);
    book.assert_healthy();
}

#[test]
fn two_contacts_cannot_share_a_number_for_one_role() {
    let mut book = Book::new();
    let mut first = book.party("First (made up)");
    first.customer_number = Some("C-0001".into());
    let mut second = book.party("Second (made up)");
    second.customer_number = Some("C-0001".into());
    let change = book.change("contact.create");
    book.store
        .write(&change, |writer| writer.insert_party(&first))
        .unwrap();
    let change = book.change("contact.create");
    assert!(
        book.store
            .write(&change, |writer| writer.insert_party(&second))
            .is_err()
    );
    // The same number for another role is another number.
    second.customer_number = None;
    second.customer = false;
    second.supplier = true;
    second.supplier_number = Some("C-0001".into());
    let change = book.change("contact.create");
    book.store
        .write(&change, |writer| writer.insert_party(&second))
        .unwrap();
    assert_eq!(
        book.store.read().party_numbers("customer").unwrap(),
        vec!["C-0001".to_owned()]
    );
}

#[test]
fn a_tax_code_adds_up_its_rates_in_order_and_each_rate_has_one_value_a_day() {
    let mut book = Book::new();
    let state = TaxRateRow {
        id: TaxRateId::from_uuid(book.uuid()),
        code: "WA".into(),
        name: "Washington (made-up rates)".into(),
        pack: String::new(),
        sales_account: Some(book.sales_tax),
        purchases_account: None,
        active: true,
    };
    let city = TaxRateRow {
        id: TaxRateId::from_uuid(book.uuid()),
        code: "WA-SEA".into(),
        name: "Seattle (made-up rates)".into(),
        ..state.clone()
    };
    let values = [
        TaxRateValueRow {
            id: TaxRateValueId::from_uuid(book.uuid()),
            rate: state.id,
            from: date("2020-01-01"),
            value: percent("6.5"),
            source: "typed".into(),
        },
        TaxRateValueRow {
            id: TaxRateValueId::from_uuid(book.uuid()),
            rate: city.id,
            from: date("2020-01-01"),
            value: percent("3.6"),
            source: "typed".into(),
        },
        TaxRateValueRow {
            id: TaxRateValueId::from_uuid(book.uuid()),
            rate: city.id,
            from: date("2025-04-01"),
            value: percent("3.85"),
            source: "typed".into(),
        },
    ];
    let mut code = TaxCodeRow {
        id: TaxCodeId::from_uuid(book.uuid()),
        code: "SEA".into(),
        name: "Seattle".into(),
        pack: String::new(),
        sales: true,
        purchases: true,
        recoverable: false,
        self_assessed: false,
        category: String::new(),
        exemption_code: String::new(),
        exemption_reason: String::new(),
        discount_lowers: false,
        notes: "{}".into(),
        active: true,
        parts: vec![
            (TaxCodePartId::from_uuid(book.uuid()), state.id),
            (TaxCodePartId::from_uuid(book.uuid()), city.id),
        ],
    };
    let before = book.digest();
    let change = book.change("tax.code_save");
    book.store
        .write(&change, |writer| {
            writer.insert_tax_rate(&state)?;
            writer.insert_tax_rate(&city)?;
            for value in &values {
                writer.insert_tax_rate_value(value)?;
            }
            writer.insert_tax_code(&code)
        })
        .unwrap();
    let saved = book.digest();
    let read = book.store.read();
    assert_eq!(read.tax_codes().unwrap(), vec![code.clone()]);
    assert_eq!(read.tax_rate_values(Some(city.id)).unwrap().len(), 2);
    assert_eq!(read.tax_rate_uses(state.id).unwrap(), 1);
    assert_eq!(book.subjects_of_latest(), {
        let mut expected = vec![
            format!("tax:{}", code.id),
            format!("tax:{}", state.id),
            format!("tax:{}", city.id),
        ];
        expected.sort();
        expected
    });

    // A second value for the same day is refused.
    let twice = TaxRateValueRow {
        id: TaxRateValueId::from_uuid(book.uuid()),
        ..values[2].clone()
    };
    let change = book.change("tax.rate_set");
    assert!(
        book.store
            .write(&change, |writer| writer.insert_tax_rate_value(&twice))
            .is_err()
    );

    // The city's part goes first now, and the state's is replaced by itself under a new link.
    code.parts = vec![
        (code.parts[1].0, city.id),
        (TaxCodePartId::from_uuid(book.uuid()), state.id),
    ];
    let change = book.change("tax.code_save");
    book.store
        .write(&change, |writer| writer.update_tax_code(&code))
        .unwrap();
    assert_eq!(
        book.store.read().tax_code(code.id).unwrap(),
        Some(code.clone())
    );

    book.undo();
    assert_eq!(book.digest(), saved);
    book.undo();
    assert_eq!(book.digest(), before);
    book.assert_healthy();
}

#[test]
fn one_series_of_a_kind_is_active_and_another_takes_its_place() {
    let mut book = Book::new();
    let imported = SeriesRow {
        id: SeriesId::from_uuid(book.uuid()),
        kind: "invoice".into(),
        name: "Invoices from GnuCash".into(),
        pattern: "{number:6}".into(),
        yearly: false,
        first: 1,
        active: true,
    };
    let change = book.change("series.save");
    book.store
        .write(&change, |writer| writer.insert_series(&imported))
        .unwrap();
    let one = book.digest();
    let current = SeriesRow {
        id: SeriesId::from_uuid(book.uuid()),
        name: "Invoices".into(),
        pattern: "INV-{year}-{number:4}".into(),
        yearly: true,
        ..imported.clone()
    };
    let change = book.change("series.save");
    book.store
        .write(&change, |writer| writer.insert_series(&current))
        .unwrap();
    let read = book.store.read();
    assert_eq!(
        read.active_series("invoice").unwrap(),
        Some(current.clone())
    );
    assert!(!read.series(imported.id).unwrap().unwrap().active);
    book.undo();
    assert_eq!(book.digest(), one);
    assert_eq!(
        book.store.read().active_series("invoice").unwrap(),
        Some(imported)
    );
    book.assert_healthy();
}

#[test]
fn terms_and_roles_are_kept_and_counted_where_named() {
    let mut book = Book::new();
    let terms = TermsRow {
        id: TermsId::from_uuid(book.uuid()),
        name: "Net 30".into(),
        kind: "days".into(),
        due: 30,
        cutoff: 0,
        discount_days: 10,
        discount: percent("2"),
        active: true,
    };
    let mut contact = book.party("Harbor Lane Bakery (made up)");
    contact.terms = Some(terms.id);
    let receivable = book.receivable;
    let change = book.change("contact.create");
    book.store
        .write(&change, |writer| {
            writer.insert_terms(&terms)?;
            writer.insert_party(&contact)?;
            writer.set_account_role(receivable, "receivable")
        })
        .unwrap();
    let read = book.store.read();
    assert_eq!(read.terms_list().unwrap(), vec![terms.clone()]);
    assert_eq!(read.terms_uses(terms.id).unwrap(), 1);
    assert_eq!(
        read.accounts_with_role("receivable").unwrap(),
        vec![book.receivable]
    );
    book.assert_healthy();
}
