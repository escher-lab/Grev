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
            job: None,
            quote: None,
            schedule: None,
            repeat_issues: false,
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
            job: None,
            charge_to: None,
            charges: None,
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

/// Makes the fixture's receivable account one, and adds a made-up bank account.
fn with_roles(book: &mut Book) -> AccountId {
    let checking = AccountId::from_uuid(book.uuid());
    let account = Account {
        id: checking,
        parent: None,
        name: "Checking".into(),
        code: None,
        kind: AccountKind::Asset,
        commodity: book.usd,
        placeholder: false,
        hidden: false,
        description: String::new(),
        notes: String::new(),
    };
    let receivable = book.receivable;
    let change = book.change("business.edit");
    book.store
        .write(&change, |writer| {
            writer.insert_account(&account, 2)?;
            writer.set_account_role(receivable, "receivable")
        })
        .unwrap();
    checking
}

/// A payment of `amount` cents into `checking`, out of what is owed.
fn paid(
    book: &mut Book,
    party: PartyId,
    checking: AccountId,
    amount: i64,
    on: &str,
) -> Transaction {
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
        id: TransactionId::from_uuid(book.uuid()),
        post_date: date(on),
        currency: book.usd,
        description: "Made-up payment".into(),
        number: None,
        notes: String::new(),
        splits: vec![
            split(SplitId::from_uuid(book.uuid()), checking, amount),
            split(SplitId::from_uuid(book.uuid()), book.receivable, -amount),
        ],
    };
    let at = book.now();
    let change = book.change("payment.record");
    book.store
        .write(&change, |writer| {
            writer.insert_transaction_with(&transaction, at, party)
        })
        .unwrap();
    transaction
}

fn allocate(
    book: &mut Book,
    party: PartyId,
    debit: TransactionId,
    credit: TransactionId,
    amount: i64,
    on: &str,
) {
    let row = AllocationRow {
        id: AllocationId::from_uuid(book.uuid()),
        party,
        account: book.receivable,
        debit,
        credit,
        amount,
        date: date(on),
    };
    let change = book.change("allocation.set");
    book.store
        .write(&change, |writer| writer.insert_allocation(&row))
        .unwrap();
}

#[test]
fn every_part_in_a_receivable_account_is_listed_with_its_contact_and_money_account() {
    let mut book = Book::new();
    let checking = with_roles(&mut book);
    let party = book.party("Harbor Lane Bakery (made up)");
    let invoice = book.owed(party.id, 10_000);
    let payment = paid(&mut book, party.id, checking, 4_000, "2027-01-20");

    let parts = book.store.read().role_parts(None).unwrap();
    assert_eq!(parts.len(), 2);
    assert_eq!(parts[0].txn, invoice.id);
    assert_eq!(parts[0].party, Some(party.id));
    assert_eq!(parts[0].quantity, 10_000);
    // The invoice's other side is income: no money moved.
    assert_eq!(parts[0].money, None);
    assert_eq!(parts[1].txn, payment.id);
    assert_eq!(parts[1].quantity, -4_000);
    assert_eq!(parts[1].money, Some(checking));

    let only = book.store.read().role_parts(Some(&[payment.id])).unwrap();
    assert_eq!(only, vec![parts[1].clone()]);
    assert_eq!(
        book.store.read().txn_party(payment.id).unwrap(),
        Some(party.id)
    );
}

#[test]
fn deleting_a_payment_frees_what_it_settled_and_undo_brings_it_back() {
    let mut book = Book::new();
    let checking = with_roles(&mut book);
    let party = book.party("Harbor Lane Bakery (made up)");
    let invoice = book.owed(party.id, 10_000);
    let payment = paid(&mut book, party.id, checking, 4_000, "2027-01-20");
    allocate(
        &mut book,
        party.id,
        invoice.id,
        payment.id,
        4_000,
        "2027-01-20",
    );
    let before = book.store.content_digest().unwrap();

    let change = book.change("transaction.delete");
    book.store
        .write(&change, |writer| writer.delete_transaction(payment.id))
        .unwrap();
    assert!(
        book.store
            .read()
            .allocations_of(invoice.id)
            .unwrap()
            .is_empty()
    );

    let stamp = book.change("undo").stamp;
    book.store.undo(&stamp).unwrap();
    assert_eq!(book.store.content_digest().unwrap(), before);
    assert_eq!(
        book.store.read().allocations_of(invoice.id).unwrap().len(),
        1
    );
}

#[test]
fn an_allocation_counts_from_the_later_date_even_after_one_moves() {
    let mut book = Book::new();
    let checking = with_roles(&mut book);
    let party = book.party("Harbor Lane Bakery (made up)");
    let invoice = book.owed(party.id, 10_000);
    let payment = paid(&mut book, party.id, checking, 4_000, "2027-01-20");
    allocate(
        &mut book,
        party.id,
        invoice.id,
        payment.id,
        4_000,
        "2027-01-20",
    );

    let mut later = payment.clone();
    later.post_date = date("2027-02-03");
    let change = book.change("transaction.edit");
    book.store
        .write(&change, |writer| writer.update_transaction(&later))
        .unwrap();
    let allocations = book.store.read().allocations_of(invoice.id).unwrap();
    assert_eq!(allocations[0].date, date("2027-02-03"));
    assert!(book.store.verify().unwrap().is_empty());
}

#[test]
fn a_payment_keeps_its_contact_while_allocated_and_verify_finds_a_misdated_allocation() {
    let mut book = Book::new();
    let checking = with_roles(&mut book);
    let party = book.party("Harbor Lane Bakery (made up)");
    let other = book.party("Fjord Outfitters (made up)");
    let invoice = book.owed(party.id, 10_000);
    let payment = paid(&mut book, party.id, checking, 4_000, "2027-01-20");
    allocate(
        &mut book,
        party.id,
        invoice.id,
        payment.id,
        4_000,
        "2027-01-20",
    );

    // Saying the payment is from someone else would leave its allocation pairing two contacts.
    let change = book.change("transaction.edit");
    let error = book
        .store
        .write(&change, |writer| {
            writer.set_transaction_party(payment.id, Some(other.id))
        })
        .unwrap_err();
    assert!(
        matches!(error, StoreError::AllocationMismatch { .. }),
        "{error}"
    );
    // A payment nothing is allocated to can change hands, or be with no one.
    let loose = paid(&mut book, party.id, checking, 500, "2027-01-21");
    let change = book.change("transaction.edit");
    book.store
        .write(&change, |writer| {
            writer.set_transaction_party(loose.id, None)
        })
        .unwrap();
    assert_eq!(book.store.read().txn_party(loose.id).unwrap(), None);

    // Dated before either item: the store's commit check leaves dates to the engine, verify
    // does not.
    let second = book.owed(party.id, 2_000);
    let third = paid(&mut book, party.id, checking, 300, "2027-01-22");
    allocate(&mut book, party.id, second.id, third.id, 100, "2027-01-01");
    let problems = book.store.verify().unwrap();
    let codes: Vec<&str> = problems.iter().map(|problem| problem.code()).collect();
    assert_eq!(codes, vec!["verify.allocation_mismatch"]);
}

#[test]
fn a_list_reads_documents_newest_first_then_by_number_and_never_the_other_side() {
    let mut book = Book::new();
    let party = book.party("Harbor Lane Bakery (made up)");
    let made = |book: &mut Book, kind: &str, on: &str, number: &str| InvoiceRow {
        kind: kind.into(),
        date: date(on),
        number: number.into(),
        ..book.invoice(party.id)
    };
    // Written in an order unlike the list's, so the list's order is its own.
    let older = made(&mut book, "invoice", "2027-01-14", "INV-0002");
    let first_draft = made(&mut book, "invoice", "2027-01-15", "");
    let second_draft = made(&mut book, "invoice", "2027-01-15", "");
    let low = made(&mut book, "invoice", "2027-01-15", "INV-0003");
    let credit = made(&mut book, "credit_note", "2027-01-15", "CN-0001");
    let high = made(&mut book, "invoice", "2027-01-15", "INV-0010");
    let bill = made(&mut book, "bill", "2027-01-16", "B-0001");
    let change = book.change("invoice.save");
    book.store
        .write(&change, |writer| {
            for row in [
                &second_draft,
                &low,
                &bill,
                &older,
                &high,
                &first_draft,
                &credit,
            ] {
                writer.insert_invoice(row)?;
            }
            Ok::<(), StoreError>(())
        })
        .unwrap();

    let listed = book
        .store
        .read()
        .listed_invoices(&["invoice", "credit_note"])
        .unwrap();
    let order: Vec<InvoiceId> = listed.iter().map(|row| row.id).collect();
    // Among a day's, the highest number first, as text compares, so a credit note's CN comes
    // after an invoice's INV; drafts with no number come last, by id.
    assert_eq!(
        order,
        vec![
            high.id,
            low.id,
            credit.id,
            first_draft.id,
            second_draft.id,
            older.id
        ]
    );
    let bills = book.store.read().listed_invoices(&["bill"]).unwrap();
    assert_eq!(bills.len(), 1);
    assert_eq!((bills[0].id, bills[0].number.as_str()), (bill.id, "B-0001"));
}
