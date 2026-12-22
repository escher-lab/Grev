//! Open items as the store keeps them: each transaction's part in a receivable or payable
//! account, in step with its splits through every post, edit, change of contact or of an
//! account's role, deletion, undo and redo, and held to the splits by verify.

use books_domain::{
    Account, AccountId, AccountKind, Amount, BookId, ChangeSetId, Commodity, CommodityId,
    CommodityKind, Date, PartyId, Rate, ReconcileState, Scale, Split, SplitId, Transaction,
    TransactionId,
};
use books_store::{
    Address, Direction, NewChangeSet, PartyRow, Problem, RolePart, Stamp, Store, StoreError,
};
use jiff::Timestamp;
use proptest::prelude::*;
use uuid::Uuid;

/// Where splits go: a bank account and a company card, what customers owe and what is owed to
/// suppliers, an asset account whose role the tests change, and income and costs.
const BANK: usize = 0;
const CARD: usize = 1;
const RECEIVABLE: usize = 2;
const PAYABLE: usize = 3;
const OTHER: usize = 4;
const SALES: usize = 5;
const COSTS: usize = 6;

const KINDS: [AccountKind; 7] = [
    AccountKind::Asset,
    AccountKind::Liability,
    AccountKind::Asset,
    AccountKind::Liability,
    AccountKind::Asset,
    AccountKind::Income,
    AccountKind::Expense,
];

const ROLES: [&str; 3] = ["", "receivable", "payable"];

struct Book {
    store: Store,
    ticks: u128,
    usd: CommodityId,
    accounts: [AccountId; 7],
    parties: [PartyId; 2],
    /// Every transaction posted, whether it still stands or not.
    posted: Vec<TransactionId>,
}

impl Book {
    fn new() -> Self {
        Self::in_store(Store::in_memory().unwrap())
    }

    fn in_store(store: Store) -> Self {
        let mut book = Book {
            store,
            ticks: 0,
            usd: CommodityId::from_uuid(Uuid::from_u128(1)),
            accounts: [AccountId::from_uuid(Uuid::nil()); 7],
            parties: [PartyId::from_uuid(Uuid::nil()); 2],
            posted: Vec::new(),
        };
        book.ticks = 100;
        let usd = Commodity::new(
            book.usd,
            CommodityKind::Currency,
            "USD",
            "US dollar",
            Scale::new(2).unwrap(),
        )
        .unwrap();
        let names = [
            "Bank",
            "Card",
            "Owed to us",
            "We owe",
            "Other",
            "Sales",
            "Costs",
        ];
        let accounts: Vec<Account> = names
            .iter()
            .zip(KINDS)
            .map(|(name, kind)| Account {
                id: AccountId::from_uuid(book.uuid()),
                parent: None,
                name: (*name).into(),
                code: None,
                kind,
                commodity: usd.id,
                placeholder: false,
                hidden: false,
                description: String::new(),
                notes: String::new(),
            })
            .collect();
        for (index, account) in accounts.iter().enumerate() {
            book.accounts[index] = account.id;
        }
        let parties = [book.party("Made-up Studio"), book.party("Made-up Mill")];
        book.parties = [parties[0].id, parties[1].id];
        let id = BookId::from_uuid(book.uuid());
        let at = book.now();
        let change = book.change("book.create");
        let (receivable, payable) = (book.accounts[RECEIVABLE], book.accounts[PAYABLE]);
        book.store
            .write(&change, |writer| {
                writer.insert_commodity(&usd)?;
                writer.insert_book(id, "Business", usd.id, at)?;
                for (position, account) in accounts.iter().enumerate() {
                    writer.insert_account(account, position as i64)?;
                }
                writer.set_account_role(receivable, "receivable")?;
                writer.set_account_role(payable, "payable")?;
                for party in &parties {
                    writer.insert_party(party)?;
                }
                Ok::<_, StoreError>(())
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
            stamp: self.stamp(),
            command: command.into(),
            detail: String::new(),
        }
    }

    fn stamp(&mut self) -> Stamp {
        Stamp {
            id: ChangeSetId::from_uuid(self.uuid()),
            at: self.now(),
            actor: "tester".into(),
            device_id: "device-a".into(),
        }
    }

    fn party(&mut self, name: &str) -> PartyRow {
        PartyRow {
            id: PartyId::from_uuid(self.uuid()),
            name: name.into(),
            customer: true,
            supplier: true,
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

    fn split(&mut self, account: usize, amount: i64) -> Split {
        Split {
            id: SplitId::from_uuid(self.uuid()),
            account: self.accounts[account],
            value: Amount::from_minor(amount),
            quantity: Amount::from_minor(amount),
            memo: String::new(),
            action: String::new(),
            reconcile: ReconcileState::Unreconciled,
        }
    }

    /// Posts a transaction with a split for each (account, amount), then one more in `rest`
    /// that balances them.
    fn post(
        &mut self,
        date: Date,
        lines: &[(usize, i64)],
        rest: usize,
        party: Option<usize>,
        number: Option<&str>,
    ) -> TransactionId {
        let mut splits: Vec<Split> = lines
            .iter()
            .map(|(account, amount)| self.split(*account, *amount))
            .collect();
        let total: i64 = lines.iter().map(|(_, amount)| amount).sum();
        splits.push(self.split(rest, -total));
        let transaction = Transaction {
            id: TransactionId::from_uuid(self.uuid()),
            post_date: date,
            currency: self.usd,
            description: format!("Made-up work {}", self.ticks),
            number: number.map(str::to_owned),
            notes: String::new(),
            splits,
        };
        let party = party.map(|index| self.parties[index]);
        let at = self.now();
        let change = self.change("transaction.post");
        self.store
            .write(&change, |writer| {
                writer.insert_transaction_marked(&transaction, at, false, party)
            })
            .unwrap();
        self.posted.push(transaction.id);
        transaction.id
    }

    /// A transaction posted earlier, as it now stands, if it still does.
    fn still(&self, which: usize) -> Option<Transaction> {
        if self.posted.is_empty() {
            return None;
        }
        let id = self.posted[which % self.posted.len()];
        Some(self.store.read().transaction(id).unwrap()?.transaction)
    }

    fn edit(&mut self, transaction: &Transaction) {
        let change = self.change("transaction.edit");
        self.store
            .write(&change, |writer| writer.update_transaction(transaction))
            .unwrap();
    }

    fn set_party(&mut self, txn: TransactionId, party: Option<usize>) {
        let party = party.map(|index| self.parties[index]);
        let change = self.change("transaction.contact");
        self.store
            .write(&change, |writer| writer.set_transaction_party(txn, party))
            .unwrap();
    }

    fn set_role(&mut self, account: usize, role: &str) {
        let account = self.accounts[account];
        let change = self.change("account.role");
        self.store
            .write(&change, |writer| writer.set_account_role(account, role))
            .unwrap();
    }

    fn delete(&mut self, txn: TransactionId) {
        let change = self.change("transaction.delete");
        self.store
            .write(&change, |writer| writer.delete_transaction(txn))
            .unwrap();
    }

    /// Undoes the last action, stopping short of the book's creation.
    fn undo(&mut self) -> bool {
        let target = self.store.read().undo_target().unwrap();
        if !target.is_some_and(|set| set.command != "book.create") {
            return false;
        }
        let stamp = self.stamp();
        self.store.undo(&stamp).unwrap().is_some()
    }

    fn redo(&mut self) -> bool {
        let stamp = self.stamp();
        self.store.redo(&stamp).unwrap().is_some()
    }

    fn kept(&self) -> Vec<RolePart> {
        self.store.read().role_parts(None).unwrap()
    }

    /// The parts worked out here from the transactions as they stand, not by the store: for
    /// each transaction, what its splits put in each receivable or payable account, with the
    /// first of its splits in a bank or card account (an asset or a liability that is neither).
    fn expected(&self) -> Vec<RolePart> {
        let read = self.store.read();
        let mut roles = read.accounts_with_role("receivable").unwrap();
        roles.extend(read.accounts_with_role("payable").unwrap());
        let kind_of = |account: AccountId| {
            let index = self.accounts.iter().position(|id| *id == account).unwrap();
            KINDS[index]
        };
        let mut parts = Vec::new();
        for id in &self.posted {
            let Some(stored) = read.transaction(*id).unwrap() else {
                continue;
            };
            let transaction = stored.transaction;
            let party = read.txn_party(*id).unwrap();
            let money = transaction
                .splits
                .iter()
                .map(|split| split.account)
                .find(|account| {
                    matches!(
                        kind_of(*account),
                        AccountKind::Asset | AccountKind::Liability
                    ) && !roles.contains(account)
                });
            let mut sums: Vec<(AccountId, i64)> = Vec::new();
            for split in &transaction.splits {
                if !roles.contains(&split.account) {
                    continue;
                }
                match sums
                    .iter_mut()
                    .find(|(account, _)| *account == split.account)
                {
                    Some((_, sum)) => *sum += split.quantity.minor(),
                    None => sums.push((split.account, split.quantity.minor())),
                }
            }
            for (account, quantity) in sums {
                parts.push(RolePart {
                    txn: *id,
                    account,
                    party,
                    date: transaction.post_date,
                    entered_at: stored.entered_at.to_string(),
                    quantity,
                    number: transaction.number.clone(),
                    description: transaction.description.clone(),
                    money,
                });
            }
        }
        parts.sort_by_key(|part| {
            (
                part.date,
                part.entered_at.clone(),
                part.txn.to_string(),
                part.account.to_string(),
            )
        });
        parts
    }

    /// The kept parts are what the transactions make them, every way they are read, and
    /// verify finds nothing wrong.
    fn assert_in_step(&self, after: &str) {
        assert_eq!(
            self.store.verify().unwrap(),
            Vec::<Problem>::new(),
            "after {after}"
        );
        let expected = self.expected();
        assert_eq!(self.kept(), expected, "after {after}");
        let read = self.store.read();
        for (index, party) in self.parties.iter().enumerate() {
            let theirs: Vec<RolePart> = expected
                .iter()
                .filter(|part| part.party == Some(*party))
                .cloned()
                .collect();
            assert_eq!(
                read.role_parts_of_party(*party).unwrap(),
                theirs,
                "contact {index} after {after}"
            );
        }
        for id in &self.posted {
            let its: Vec<RolePart> = expected
                .iter()
                .filter(|part| part.txn == *id)
                .cloned()
                .collect();
            assert_eq!(
                read.role_parts(Some(std::slice::from_ref(id))).unwrap(),
                its,
                "transaction {id} after {after}"
            );
        }
    }

    /// What undo and redo must bring back: the book's digest, and the parts kept with it.
    fn state(&self) -> (String, Vec<RolePart>) {
        (self.store.content_digest().unwrap(), self.kept())
    }
}

fn day(month: i8, day: i8) -> Date {
    Date::constant(2027, month, day)
}

#[test]
fn an_invoice_and_its_payment_are_kept_as_parts_with_the_account_money_moved_through() {
    let mut book = Book::new();
    let invoice = book.post(
        day(1, 15),
        &[(RECEIVABLE, 12_000)],
        SALES,
        Some(0),
        Some("INV-1"),
    );
    let payment = book.post(
        day(2, 1),
        &[(BANK, 6_000), (CARD, 6_000)],
        RECEIVABLE,
        Some(0),
        None,
    );
    let kept = book.kept();
    assert_eq!(kept.len(), 2);
    assert_eq!(
        (kept[0].txn, kept[0].quantity, kept[0].money),
        (invoice, 12_000, None)
    );
    assert_eq!(kept[0].number.as_deref(), Some("INV-1"));
    assert_eq!(
        (kept[1].txn, kept[1].quantity, kept[1].money),
        (payment, -12_000, Some(book.accounts[BANK]))
    );
    assert_eq!(kept[1].party, Some(book.parties[0]));
    book.assert_in_step("an invoice and its payment");

    // Paid half by bank and half by card: the first of the two, in order, is where it moved.
    let mut paid = book.still(1).unwrap();
    paid.splits.reverse();
    book.edit(&paid);
    assert_eq!(book.kept()[1].money, Some(book.accounts[CARD]));
    book.assert_in_step("its splits in the other order");

    // A bill with two lines in what is owed to suppliers keeps one part for both.
    book.post(
        day(3, 1),
        &[(PAYABLE, -500), (PAYABLE, -700)],
        COSTS,
        Some(1),
        None,
    );
    let bill = book.kept().pop().unwrap();
    assert_eq!((bill.quantity, bill.party), (-1_200, Some(book.parties[1])));
    book.assert_in_step("a bill of two lines");
}

#[test]
fn an_account_given_a_role_gains_its_parts_and_loses_them_when_the_role_goes() {
    let mut book = Book::new();
    book.post(day(1, 10), &[(OTHER, 3_000)], SALES, Some(0), None);
    book.post(day(1, 11), &[(BANK, 3_000)], OTHER, Some(0), None);
    assert!(book.kept().is_empty());

    book.set_role(OTHER, "receivable");
    let kept = book.kept();
    assert_eq!(kept.len(), 2);
    assert_eq!(kept[1].money, Some(book.accounts[BANK]));
    book.assert_in_step("an account made receivable");

    // The bank account made payable is no longer where money moved.
    book.set_role(BANK, "payable");
    assert!(book.kept().iter().all(|part| part.money.is_none()));
    book.assert_in_step("the bank made payable");

    book.set_role(OTHER, "");
    book.set_role(BANK, "");
    assert!(book.kept().is_empty());
    book.assert_in_step("both roles taken away");

    while book.undo() {}
    assert!(book.kept().is_empty());
    book.assert_in_step("everything undone");
}

#[test]
fn undo_and_redo_bring_back_each_earlier_set_of_open_items_and_the_same_digest() {
    let mut book = Book::new();
    let mut states = vec![book.state()];

    let invoice = book.post(
        day(1, 5),
        &[(RECEIVABLE, 9_900)],
        SALES,
        Some(0),
        Some("INV-7"),
    );
    states.push(book.state());
    let payment = book.post(day(1, 20), &[(BANK, 4_000)], RECEIVABLE, Some(0), None);
    states.push(book.state());
    book.set_party(invoice, Some(1));
    states.push(book.state());
    let mut moved = book.still(1).unwrap();
    moved.post_date = day(3, 2);
    moved.description = "Paid at last".into();
    book.edit(&moved);
    states.push(book.state());
    book.set_role(OTHER, "payable");
    states.push(book.state());
    let mut retargeted = book.still(0).unwrap();
    retargeted.splits[1].account = book.accounts[OTHER];
    book.edit(&retargeted);
    states.push(book.state());
    book.delete(payment);
    states.push(book.state());
    book.assert_in_step("seven steps");

    for expected in states.iter().rev().skip(1) {
        assert!(book.undo());
        assert_eq!(&book.state(), expected);
        book.assert_in_step("an undo");
    }
    assert!(!book.undo());
    for expected in states.iter().skip(1) {
        assert!(book.redo());
        assert_eq!(&book.state(), expected);
        book.assert_in_step("a redo");
    }
    assert!(!book.redo());
}

#[test]
fn replaying_the_recorded_changes_onto_an_empty_book_keeps_the_same_open_items() {
    let mut book = Book::new();
    let invoice = book.post(
        day(1, 5),
        &[(RECEIVABLE, 9_900)],
        SALES,
        Some(0),
        Some("INV-7"),
    );
    book.post(day(1, 20), &[(CARD, -4_000)], RECEIVABLE, Some(0), None);
    book.post(day(2, 1), &[(PAYABLE, -2_500)], COSTS, Some(1), None);
    book.set_party(invoice, Some(1));
    book.set_role(OTHER, "receivable");
    book.post(day(2, 3), &[(OTHER, 700), (BANK, 300)], SALES, None, None);
    assert!(book.undo());
    assert!(book.redo());

    let changes = book.store.read().changes_since(0).unwrap();
    let mut copy = Store::in_memory().unwrap();
    let change = book.change("history.replay");
    copy.write(&change, |writer| {
        for change in &changes {
            writer.apply(change, Direction::Forward)?;
        }
        Ok::<_, StoreError>(())
    })
    .unwrap();

    assert_eq!(
        copy.content_digest().unwrap(),
        book.store.content_digest().unwrap()
    );
    assert_eq!(copy.read().role_parts(None).unwrap(), book.kept());
    assert_eq!(copy.verify().unwrap(), Vec::<Problem>::new());
}

#[test]
fn a_kept_open_item_put_wrong_behind_the_stores_back_is_found_by_verify() {
    let folder = tempfile::tempdir().unwrap();
    let mut book = Book::in_store(Store::create(folder.path()).unwrap());
    let invoice = book.post(day(1, 5), &[(RECEIVABLE, 9_900)], SALES, Some(0), None);
    let payment = book.post(day(1, 20), &[(BANK, 4_000)], RECEIVABLE, Some(0), None);
    let bill = book.post(day(2, 1), &[(PAYABLE, -2_500)], COSTS, Some(1), None);
    book.assert_in_step("three items");

    // The kept parts are worked out, not recorded, so nothing stops a write to them: verify
    // is what notices one.
    let outsider = rusqlite::Connection::open(folder.path().join(Store::DATABASE_FILE)).unwrap();
    outsider
        .execute_batch(&format!(
            "UPDATE open_item SET quantity = quantity + 1 WHERE txn_id = '{invoice}';
             UPDATE open_item SET money_id = NULL WHERE txn_id = '{payment}';
             DELETE FROM open_item WHERE txn_id = '{bill}';"
        ))
        .unwrap();
    drop(outsider);

    let found: Vec<(String, String)> = book
        .store
        .verify()
        .unwrap()
        .into_iter()
        .filter_map(|problem| match problem {
            Problem::OpenItemOutOfStep { txn, account } => Some((txn, account)),
            _ => None,
        })
        .collect();
    let mut expected = vec![
        (invoice.to_string(), book.accounts[RECEIVABLE].to_string()),
        (payment.to_string(), book.accounts[RECEIVABLE].to_string()),
        (bill.to_string(), book.accounts[PAYABLE].to_string()),
    ];
    expected.sort();
    assert_eq!(found, expected);
}

#[derive(Clone, Debug)]
enum Action {
    Post {
        month: i8,
        day: i8,
        lines: Vec<(usize, i64)>,
        rest: usize,
        party: Option<usize>,
        numbered: bool,
    },
    Move {
        which: usize,
        month: i8,
    },
    Retarget {
        which: usize,
        split: usize,
        to: usize,
    },
    Reverse {
        which: usize,
    },
    Resize {
        which: usize,
        by: i64,
    },
    AddSplit {
        which: usize,
        to: usize,
        amount: i64,
    },
    DropSplit {
        which: usize,
    },
    Describe {
        which: usize,
    },
    Party {
        which: usize,
        party: Option<usize>,
    },
    Role {
        account: usize,
        role: usize,
    },
    Delete {
        which: usize,
    },
    Undo,
    Redo,
}

fn amount() -> impl Strategy<Value = i64> {
    (1..1_000_000_i64, any::<bool>()).prop_map(
        |(amount, credit)| {
            if credit { -amount } else { amount }
        },
    )
}

fn action() -> impl Strategy<Value = Action> {
    prop_oneof![
        5 => (
            1..=12_i8,
            1..=28_i8,
            proptest::collection::vec((0..7_usize, amount()), 1..=3),
            0..7_usize,
            proptest::option::of(0..2_usize),
            any::<bool>(),
        )
            .prop_map(|(month, day, lines, rest, party, numbered)| Action::Post {
                month,
                day,
                lines,
                rest,
                party,
                numbered,
            }),
        1 => (0..16_usize, 1..=12_i8).prop_map(|(which, month)| Action::Move { which, month }),
        2 => (0..16_usize, 0..4_usize, 0..7_usize)
            .prop_map(|(which, split, to)| Action::Retarget { which, split, to }),
        1 => (0..16_usize).prop_map(|which| Action::Reverse { which }),
        1 => (0..16_usize, amount()).prop_map(|(which, by)| Action::Resize { which, by }),
        1 => (0..16_usize, 0..7_usize, amount())
            .prop_map(|(which, to, amount)| Action::AddSplit { which, to, amount }),
        1 => (0..16_usize).prop_map(|which| Action::DropSplit { which }),
        1 => (0..16_usize).prop_map(|which| Action::Describe { which }),
        1 => (0..16_usize, proptest::option::of(0..2_usize))
            .prop_map(|(which, party)| Action::Party { which, party }),
        1 => (0..3_usize, 0..3_usize).prop_map(|(account, role)| Action::Role { account, role }),
        1 => (0..16_usize).prop_map(|which| Action::Delete { which }),
        2 => Just(Action::Undo),
        1 => Just(Action::Redo),
    ]
}

impl Book {
    fn act(&mut self, action: &Action) {
        match action {
            Action::Post {
                month,
                day: on,
                lines,
                rest,
                party,
                numbered,
            } => {
                let number = numbered.then(|| format!("N-{}", self.ticks));
                self.post(day(*month, *on), lines, *rest, *party, number.as_deref());
            }
            Action::Move { which, month } => {
                if let Some(mut moved) = self.still(*which) {
                    moved.post_date = day(*month, 15);
                    self.edit(&moved);
                }
            }
            Action::Retarget { which, split, to } => {
                if let Some(mut changed) = self.still(*which) {
                    let index = split % changed.splits.len();
                    changed.splits[index].account = self.accounts[*to];
                    self.edit(&changed);
                }
            }
            Action::Reverse { which } => {
                if let Some(mut changed) = self.still(*which) {
                    changed.splits.reverse();
                    self.edit(&changed);
                }
            }
            Action::Resize { which, by } => {
                if let Some(mut changed) = self.still(*which) {
                    let last = changed.splits.len() - 1;
                    let first = changed.splits[0].quantity.minor() + by;
                    let other = changed.splits[last].quantity.minor() - by;
                    for (index, amount) in [(0, first), (last, other)] {
                        changed.splits[index].value = Amount::from_minor(amount);
                        changed.splits[index].quantity = Amount::from_minor(amount);
                    }
                    self.edit(&changed);
                }
            }
            Action::AddSplit { which, to, amount } => {
                if let Some(mut changed) = self.still(*which) {
                    let first = changed.splits[0].quantity.minor() - amount;
                    changed.splits[0].value = Amount::from_minor(first);
                    changed.splits[0].quantity = Amount::from_minor(first);
                    changed.splits.push(self.split(*to, *amount));
                    self.edit(&changed);
                }
            }
            Action::DropSplit { which } => {
                if let Some(mut changed) = self.still(*which)
                    && changed.splits.len() > 2
                {
                    let gone = changed.splits.pop().unwrap();
                    let first = changed.splits[0].quantity.minor() + gone.quantity.minor();
                    changed.splits[0].value = Amount::from_minor(first);
                    changed.splits[0].quantity = Amount::from_minor(first);
                    self.edit(&changed);
                }
            }
            Action::Describe { which } => {
                if let Some(mut changed) = self.still(*which) {
                    changed.description = format!("Described again {}", self.ticks);
                    changed.number = match changed.number {
                        Some(_) => None,
                        None => Some(format!("R-{}", self.ticks)),
                    };
                    self.edit(&changed);
                }
            }
            Action::Party { which, party } => {
                if let Some(changed) = self.still(*which) {
                    self.set_party(changed.id, *party);
                }
            }
            Action::Role { account, role } => {
                let account = [OTHER, RECEIVABLE, BANK][*account];
                self.set_role(account, ROLES[*role]);
            }
            Action::Delete { which } => {
                if let Some(gone) = self.still(*which) {
                    self.delete(gone.id);
                }
            }
            Action::Undo => {
                self.undo();
            }
            Action::Redo => {
                self.redo();
            }
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]

    /// Whatever is posted, edited, given a contact, deleted, undone or redone, and whichever
    /// accounts are receivable or payable, every kept part is what the transactions make it.
    #[test]
    fn the_kept_open_items_always_equal_what_the_transactions_make_them(
        actions in proptest::collection::vec(action(), 1..40),
    ) {
        let mut book = Book::new();
        for action in &actions {
            book.act(action);
            book.assert_in_step(&format!("{action:?}"));
        }
    }
}
