//! Business documents as the store keeps them: the hold a posted document has on its
//! transaction, an issued document's lines, and the allocations that pair a contact's items.

use books_domain::{
    Account, AccountId, AccountKind, AllocationId, Amount, BookId, ChangeSetId, Commodity,
    CommodityId, CommodityKind, Date, InvoiceId, InvoiceLineId, PartyId, Rate, ReconcileState,
    Scale, Split, SplitId, Transaction, TransactionId,
};
use books_store::{
    Address, AllocationRow, InvoiceLineRow, InvoiceRow, NewChangeSet, PartyRow, Stamp, Store,
    StoreError,
};
use jiff::Timestamp;
use uuid::Uuid;

struct Book {
    store: Store,
    ticks: u128,
    usd: CommodityId,
    receivable: AccountId,
    income: AccountId,
}

impl Book {
    fn new() -> Self {
        let mut book = Book {
            store: Store::in_memory().unwrap(),
            ticks: 100,
            usd: CommodityId::from_uuid(Uuid::from_u128(1)),
            receivable: AccountId::from_uuid(Uuid::from_u128(2)),
            income: AccountId::from_uuid(Uuid::from_u128(3)),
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
        let income = account(book.income, "Sales", AccountKind::Income);
        let id = BookId::from_uuid(book.uuid());
        let at = book.now();
        let change = book.change("book.create");
        book.store
            .write(&change, |writer| {
                writer.insert_commodity(&usd)?;
                writer.insert_book(id, "Business", usd.id, at)?;
                writer.insert_account(&receivable, 0)?;
                writer.insert_account(&income, 1)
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

    fn change(&mut self, command: &str) -> NewChangeSet {
        NewChangeSet {
            stamp: Stamp {
                id: ChangeSetId::from_uuid(self.uuid()),
                at: self.now(),
                actor: "tester".into(),
                device_id: "device-a".into(),
            },
            command: command.into(),
            detail: String::new(),
        }
    }

    fn party(&mut self, name: &str) -> PartyRow {
        let party = PartyRow {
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
        };
        let change = self.change("contact.create");
        self.store
            .write(&change, |writer| writer.insert_party(&party))
            .unwrap();
        party
    }

    /// A transaction moving `amount` (in cents) into what is owed, from income.
    fn owed(&mut self, party: PartyId, amount: i64) -> Transaction {
        let split = |id, account, value: i64| Split {
            id,
            account,
            value: Amount::from_minor(value),
            quantity: Amount::from_minor(value),
            memo: String::new(),
            action: String::new(),
            reconcile: ReconcileState::Unreconciled,
        };
        let transaction = Transaction {
            id: TransactionId::from_uuid(self.uuid()),
            post_date: date("2027-01-15"),
            currency: self.usd,
            description: "Made-up customer".into(),
            number: None,
            notes: String::new(),
            splits: vec![
                split(SplitId::from_uuid(self.uuid()), self.receivable, amount),
                split(SplitId::from_uuid(self.uuid()), self.income, -amount),
            ],
        };
        let at = self.now();
        let change = self.change("transaction.post");
        self.store
            .write(&change, |writer| {
                writer.insert_transaction_with(&transaction, at, party)
            })
            .unwrap();
        transaction
    }

    fn invoice(&mut self, party: PartyId) -> InvoiceRow {
        InvoiceRow {
            id: InvoiceId::from_uuid(self.uuid()),
            kind: "invoice".into(),
            state: "draft".into(),
            party,
            date: date("2027-01-15"),
            supply_date: None,
            due_date: None,
            currency: self.usd,
            prices_include_tax: false,
            terms: None,
            account: None,
            txn: None,
            series: None,
            year: None,
            seq: None,
            number: String::new(),
            their_number: String::new(),
            order_ref: String::new(),
            buyer_ref: String::new(),
            notes: String::new(),
            memo: String::new(),
            credits: None,
            document: None,
            net: 0,
            tax: 0,
            rounding: 0,
            total: 0,
            rate: None,
            created_at: self.now(),
            issued_at: None,
        }
    }

    fn line(&mut self, amount: i64) -> InvoiceLineRow {
        InvoiceLineRow {
            id: InvoiceLineId::from_uuid(self.uuid()),
            position: 0,
            description: "Made-up work".into(),
            quantity: (1, 1),
            price: (amount, 100),
            unit: String::new(),
            discount: (0, 1),
            account: Some(self.income),
            tax_code: None,
            period_from: None,
            period_to: None,
            amount,
            card: false,
            receipt: None,
        }
    }
}

fn date(text: &str) -> Date {
    text.parse().unwrap()
}

fn refused<T>(result: Result<T, StoreError>, words: &str) {
    match result {
        Ok(_) => panic!("expected a refusal: {words}"),
        Err(error) => assert!(error.to_string().contains(words), "{error}"),
    }
}

#[test]
fn a_posted_document_holds_its_transaction_and_its_lines() {
    let mut book = Book::new();
    let party = book.party("Harbor Lane Bakery (made up)");
    let transaction = book.owed(party.id, 10_000);
    let draft = book.invoice(party.id);
    let line = book.line(10_000);
    let change = book.change("invoice.save");
    book.store
        .write(&change, |writer| {
            writer.insert_invoice(&draft)?;
            writer.put_invoice_lines(draft.id, std::slice::from_ref(&line))
        })
        .unwrap();
    // Issued: the document takes hold of the transaction, last.
    let issued = InvoiceRow {
        state: "issued".into(),
        txn: Some(transaction.id),
        account: Some(book.receivable),
        number: "INV-2027-0001".into(),
        ..draft.clone()
    };
    let change = book.change("invoice.issue");
    book.store
        .write(&change, |writer| writer.update_invoice(&issued))
        .unwrap();

    // Nothing the transaction says can change, nor can it go, nor its lines.
    let mut changed = transaction.clone();
    changed.splits[0].value = Amount::from_minor(1);
    changed.splits[0].quantity = Amount::from_minor(1);
    changed.splits[1].value = Amount::from_minor(-1);
    changed.splits[1].quantity = Amount::from_minor(-1);
    let change = book.change("transaction.edit");
    refused(
        book.store
            .write(&change, |writer| writer.update_transaction(&changed)),
        "a posted document holds this transaction",
    );
    let change = book.change("transaction.delete");
    refused(
        book.store
            .write(&change, |writer| writer.delete_transaction(transaction.id)),
        "a posted document holds this transaction",
    );
    let other = book.line(5_000);
    let change = book.change("invoice.save");
    refused(
        book.store.write(&change, |writer| {
            writer.put_invoice_lines(draft.id, &[other])
        }),
        "lines cannot change",
    );
    // Its cleared state still changes.
    let change = book.change("transaction.clear");
    let cleared = book.store.write(&change, |writer| {
        writer.set_reconcile_state(transaction.id, book.receivable, ReconcileState::Cleared)
    });
    assert_eq!(cleared.unwrap().value, 1);

    // Undone, the issue lets the transaction go first, so then it can.
    let stamp = Stamp {
        id: ChangeSetId::from_uuid(book.uuid()),
        at: book.now(),
        actor: "tester".into(),
        device_id: "device-a".into(),
    };
    book.store.undo(&stamp).unwrap();
    let stamp = Stamp {
        id: ChangeSetId::from_uuid(book.uuid()),
        at: book.now(),
        actor: "tester".into(),
        device_id: "device-a".into(),
    };
    book.store.undo(&stamp).unwrap();
    let change = book.change("transaction.delete");
    book.store
        .write(&change, |writer| writer.delete_transaction(transaction.id))
        .unwrap();
}

#[test]
fn verify_finds_figures_that_do_not_add_up_and_numbers_missing() {
    let mut book = Book::new();
    let party = book.party("Harbor Lane Bakery (made up)");
    let series = books_domain::SeriesId::from_uuid(book.uuid());
    let change = book.change("series.save");
    book.store
        .write(&change, |writer| {
            writer.insert_series(&books_store::SeriesRow {
                id: series,
                kind: "invoice".into(),
                name: "Invoices".into(),
                pattern: "INV-{year}-{number:4}".into(),
                yearly: true,
                first: 1,
                active: true,
            })
        })
        .unwrap();
    // Numbers 1 and 3 given, 2 never: and 3's kept total says more than it posted.
    for (seq, amount, total) in [(1, 10_000, 10_000), (3, 5_000, 6_000)] {
        let transaction = book.owed(party.id, amount);
        let invoice = InvoiceRow {
            state: "issued".into(),
            txn: Some(transaction.id),
            account: Some(book.receivable),
            series: Some(series),
            year: Some(2027),
            seq: Some(seq),
            number: format!("INV-2027-{seq:04}"),
            net: total,
            total,
            ..book.invoice(party.id)
        };
        let change = book.change("invoice.issue");
        book.store
            .write(&change, |writer| writer.insert_invoice(&invoice))
            .unwrap();
    }
    let problems = book.store.verify().unwrap();
    let codes: Vec<(&str, String)> = problems
        .iter()
        .map(|problem| (problem.code(), problem.to_string()))
        .collect();
    assert_eq!(codes.len(), 2, "{codes:?}");
    assert_eq!(codes[0].0, "verify.document_figures");
    assert!(codes[0].1.contains("INV-2027-0003"), "{codes:?}");
    assert_eq!(codes[1].0, "verify.number_missing");
    assert!(codes[1].1.contains("not number 2"), "{codes:?}");
}

#[test]
fn allocations_pair_opposite_items_of_one_contact_and_never_exceed_them() {
    let mut book = Book::new();
    let party = book.party("Harbor Lane Bakery (made up)");
    let other = book.party("Fjord Outfitters (made up)");
    let invoice = book.owed(party.id, 10_000);
    let credit = book.owed(party.id, -3_000);
    let elsewhere = book.owed(other.id, -1_000);
    let allocation = |book: &mut Book, party: PartyId, debit, credit, amount| AllocationRow {
        id: AllocationId::from_uuid(book.uuid()),
        party,
        account: book.receivable,
        debit,
        credit,
        amount,
        date: date("2027-01-15"),
    };

    let first = allocation(&mut book, party.id, invoice.id, credit.id, 3_000);
    let change = book.change("invoice.issue");
    book.store
        .write(&change, |writer| writer.insert_allocation(&first))
        .unwrap();
    assert_eq!(
        book.store
            .read()
            .allocated_to(invoice.id, book.receivable)
            .unwrap(),
        3_000
    );

    // A credit can settle no more than it holds.
    let again = allocation(&mut book, party.id, invoice.id, credit.id, 1);
    let change = book.change("invoice.issue");
    let error = book
        .store
        .write(&change, |writer| writer.insert_allocation(&again))
        .unwrap_err();
    assert!(
        matches!(error, StoreError::AllocationExceeds { .. }),
        "{error}"
    );
    // The sides must be a debit and a credit, of the same contact.
    let swapped = allocation(&mut book, party.id, credit.id, invoice.id, 100);
    let change = book.change("invoice.issue");
    let error = book
        .store
        .write(&change, |writer| writer.insert_allocation(&swapped))
        .unwrap_err();
    assert!(
        matches!(error, StoreError::AllocationMismatch { .. }),
        "{error}"
    );
    let mixed = allocation(&mut book, party.id, invoice.id, elsewhere.id, 100);
    let change = book.change("invoice.issue");
    let error = book
        .store
        .write(&change, |writer| writer.insert_allocation(&mixed))
        .unwrap_err();
    assert!(
        matches!(error, StoreError::AllocationMismatch { .. }),
        "{error}"
    );
}
