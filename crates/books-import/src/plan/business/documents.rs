//! GnuCash's invoices, bills, expense vouchers and credit notes as Books' documents.
//!
//! One that was posted becomes an issued document with the figures it was posted with. Its lines
//! come from its entries, and its tax and its total from the transaction it made, so that a
//! document always says what the ledger does. Where its entries come to something else, or Books
//! would charge another tax on them, the import's report says so. One that was not posted
//! becomes a draft, worked out as Books works out its own.
//!
//! GnuCash keeps a credit note's quantities below nought. In Books a credit note reads as whoever
//! gets it reads it, above nought, and its kind says which way it counts. An employee's credit
//! note is a voucher for less than nothing, since Books has no kind for it.

use std::collections::{HashMap, HashSet};

use books_business::{Exact, Line, share_out, work_out};
use books_domain::{
    AccountId, Date, InvoiceId, InvoiceLineId, InvoiceTaxId, PartyId, Rate, Rounding, SeriesId,
    TaxCodeId, TaxRateId, Transaction,
};
use jiff::Timestamp;
use jiff::tz::TimeZone;

use super::figures::{Fraction, Written, entry_figures, written};
use super::tax::{TableBecame, Taxes, rate_in};
use super::{
    Became, DEFAULT_FORMAT, Ledger, PlannedDocument, PlannedLine, PlannedPosting, PlannedSeries,
    PlannedTax, Whose, first_of, pattern_of,
};
use crate::gnucash::{
    DiscountWhen, GcBusiness, GcEntry, GcEntrySide, GcInvoice, GcTaxTable, OwnerKind, Rational,
};
use crate::plan::Planner;

/// What the book's documents become.
pub(super) struct Documents {
    pub(super) planned: Vec<PlannedDocument>,
    pub(super) closed: Vec<PlannedSeries>,
    /// What each became, by its guid in GnuCash.
    pub(super) by_guid: HashMap<String, Placed>,
}

/// What a lot needs to know of the document it holds.
pub(super) struct Placed {
    pub(super) contact: PartyId,
    /// The transaction that posts it, by its place among those planned, where it was issued.
    pub(super) posted: Option<usize>,
    /// What to call it: `Invoice 000004`.
    pub(super) label: String,
}

/// What kind of document GnuCash's is, from whose it is and whether it is a credit note.
#[derive(Clone, Copy)]
struct Kind {
    code: &'static str,
    word: &'static str,
    /// Whether what it comes to is a debit in its account, 1, or a credit, -1.
    owed: i64,
    /// Whether GnuCash's figures for it have the other sign than Books'.
    turned: bool,
    /// The kind of series its number belongs to, what the one that holds GnuCash's is called,
    /// and the counter that gave them.
    series: (&'static str, &'static str, &'static str),
}

fn kind_of(owner: OwnerKind, credit: bool) -> Kind {
    let (code, word, owed, turned, series) = match (owner, credit) {
        (OwnerKind::Customer | OwnerKind::Job, false) => (
            "invoice",
            "Invoice",
            1,
            false,
            ("invoice", "GnuCash invoices", "gncInvoice"),
        ),
        (OwnerKind::Customer | OwnerKind::Job, true) => (
            "credit_note",
            "Credit note",
            -1,
            true,
            ("credit_note", "GnuCash credit notes", "gncInvoice"),
        ),
        (OwnerKind::Vendor, false) => (
            "bill",
            "Bill",
            -1,
            false,
            ("bill", "GnuCash bills", "gncBill"),
        ),
        (OwnerKind::Vendor, true) => (
            "supplier_credit",
            "Supplier credit",
            1,
            true,
            ("bill", "GnuCash bills", "gncBill"),
        ),
        (OwnerKind::Employee, _) => (
            "voucher",
            "Voucher",
            -1,
            false,
            ("voucher", "GnuCash expense vouchers", "gncExpVoucher"),
        ),
    };
    Kind {
        code,
        word,
        owed,
        turned,
        series,
    }
}

/// Everything documents are planned from.
struct Work<'a> {
    ledger: &'a Ledger<'a>,
    /// When the document each transaction posts is due, by the transaction's guid.
    due: HashMap<&'a str, Date>,
    tables: HashMap<&'a str, &'a GcTaxTable>,
    /// Each document's entries, in the order GnuCash shows them.
    entries: HashMap<&'a str, Vec<&'a GcEntry>>,
    taxes: &'a Taxes,
    became: &'a Became,
}

/// What planning one document leaves for those after it.
#[derive(Default)]
struct Done<'a> {
    planned: Vec<PlannedDocument>,
    closed: Vec<PlannedSeries>,
    by_guid: HashMap<String, Placed>,
    /// The transactions documents have taken: no two can be posted by the same one.
    taken: HashSet<usize>,
    /// The line each entry of a bill or voucher became, where that was posted.
    billed: HashMap<&'a str, InvoiceLineId>,
    /// The entries whose own guid a line has.
    lines: HashSet<&'a str>,
}

/// The document being planned: GnuCash's record of it, and what it is.
struct Paper<'a> {
    source: &'a GcInvoice,
    whose: Whose,
    kind: Kind,
    label: String,
    currency: usize,
    entries: Vec<Worked<'a>>,
}

/// An entry as its document has it, worked out by GnuCash's rules, with Books' signs.
struct Worked<'a> {
    entry: &'a GcEntry,
    side: &'a GcEntrySide,
    table: Option<(&'a GcTaxTable, &'a TableBecame)>,
    quantity: Fraction,
    whole: Fraction,
    discount: Fraction,
    net: Fraction,
    /// The tax of each of its table's lines.
    taxes: Vec<Fraction>,
}

impl Worked<'_> {
    fn price(&self) -> Fraction {
        Fraction::of(self.side.price.unwrap_or(Rational::ZERO))
    }

    /// The price of one without its tax, before any discount.
    fn unit(&self) -> Fraction {
        self.whole
            .over(self.quantity)
            .unwrap_or_else(|| self.price())
    }

    /// The part its discount takes off, where it has one.
    fn off(&self) -> Option<Fraction> {
        if self.discount.is_zero() {
            None
        } else {
            self.discount.over(self.whole)
        }
    }

    /// Its value with its tax, where its price has it.
    fn with_tax(&self) -> Option<Fraction> {
        let Some((table, _)) = self.table else {
            return Some(self.net);
        };
        let rate = table.lines.iter().try_fold(Fraction::ONE, |sum, line| {
            sum.plus(Fraction::of(line.amount).hundredth()?)
        })?;
        self.net.times(rate)
    }

    /// Whether a discount was taken alongside its tax or after it, as Books never does.
    fn discounted_past_tax(&self) -> bool {
        !self.discount.is_zero()
            && self.table.is_some()
            && self.side.discount_when != DiscountWhen::BeforeTax
    }
}

/// One rate's part of a document's tax, gathered from its lines.
struct Part {
    code: TaxCodeId,
    rate_id: TaxRateId,
    /// The account it is kept in, by its guid, and as it is here.
    guid: String,
    account: Option<AccountId>,
    /// Its percentage; `None` for a fixed amount, or a percentage below nought.
    rate: Option<Rate>,
    base: i64,
    /// What GnuCash makes of it, before rounding.
    exact: Fraction,
    amount: i64,
}

impl Part {
    /// What Books would charge at its rate, or what was charged where it is none of Books'
    /// rates.
    fn by_books(&self) -> i64 {
        self.rate
            .and_then(|rate| rate.of(self.base, Rounding::HalfAwayFromZero))
            .unwrap_or(self.amount)
    }
}

/// What posting a document made, found among the transactions planned.
struct Posting<'a> {
    place: usize,
    transaction: &'a Transaction,
    entered: Timestamp,
    account: AccountId,
    date: Date,
    due: Date,
}

impl Posting<'_> {
    /// What the transaction put in an account, in its own currency.
    fn in_account(&self, account: AccountId) -> i64 {
        self.transaction
            .splits
            .iter()
            .filter(|split| split.account == account)
            .map(|split| split.value.minor())
            .sum()
    }
}

impl Planner<'_> {
    /// Every invoice, bill, voucher and credit note as a document, purchases first. One that
    /// belongs to nobody in the file is left out, and said.
    pub(super) fn plan_documents(
        &mut self,
        ledger: &Ledger<'_>,
        taxes: &Taxes,
        became: &Became,
    ) -> Documents {
        let source = &ledger.book.business;
        let work = Work {
            ledger,
            due: ledger
                .book
                .transactions
                .iter()
                .filter_map(|transaction| Some((transaction.guid.as_str(), transaction.due?)))
                .collect(),
            tables: source
                .tax_tables
                .iter()
                .map(|table| (table.guid.as_str(), table))
                .collect(),
            entries: entries_of(source),
            taxes,
            became,
        };
        let mut sources: Vec<(&GcInvoice, Whose)> = Vec::with_capacity(source.invoices.len());
        for invoice in &source.invoices {
            match invoice.owner.as_ref().and_then(|owner| became.whose(owner)) {
                Some(whose) => sources.push((invoice, whose)),
                None => {
                    let word = if invoice.credit_note {
                        "credit note"
                    } else {
                        "invoice"
                    };
                    self.notes.add(
                        "import.invoices_left_out",
                        &format!("{word} {}", invoice.id),
                    );
                }
            }
        }
        self.note_stray_entries(source);
        sources.sort_by_key(|(invoice, whose)| {
            (
                whose.kind == OwnerKind::Customer,
                invoice.posted.or(invoice.opened),
                invoice.id.clone(),
            )
        });

        let mut done = Done::default();
        for (invoice, whose) in sources {
            self.plan_document(&work, invoice, whose, &mut done);
        }
        Documents {
            planned: done.planned,
            closed: done.closed,
            by_guid: done.by_guid,
        }
    }

    /// The entries on no document, which GnuCash keeps but never shows.
    fn note_stray_entries(&mut self, source: &GcBusiness) {
        let known: HashSet<&str> = source
            .invoices
            .iter()
            .map(|invoice| invoice.guid.as_str())
            .collect();
        for entry in &source.entries {
            let placed = [&entry.invoice, &entry.bill]
                .into_iter()
                .flatten()
                .any(|guid| known.contains(guid.as_str()));
            if !placed {
                self.notes.add(
                    "import.invoices_left_out",
                    &format!("a line on no invoice, “{}”", entry.description.trim()),
                );
            }
        }
    }

    fn plan_document<'a>(
        &mut self,
        work: &Work<'a>,
        source: &'a GcInvoice,
        whose: Whose,
        done: &mut Done<'a>,
    ) {
        let kind = kind_of(whose.kind, source.credit_note);
        let currency = source
            .currency
            .as_ref()
            .filter(|currency| currency.is_currency())
            .map(|currency| self.commodity(currency))
            .or_else(|| {
                let (_, commodity) = self.account_ids.get(source.posted_account.as_ref()?)?;
                Some(*commodity)
            })
            .unwrap_or(work.ledger.base);
        let paper = Paper {
            source,
            whose,
            kind,
            label: first_of(&[&source.id]).map_or_else(
                || format!("{} with no number", kind.word),
                |number| format!("{} {number}", kind.word),
            ),
            currency,
            entries: work
                .entries
                .get(source.guid.as_str())
                .into_iter()
                .flatten()
                .map(|entry| {
                    worked_out(work, entry, whose.kind == OwnerKind::Customer, kind.turned)
                })
                .collect(),
        };
        let posting = match self.posting_of(work, &paper, &done.taken) {
            Ok(posting) => posting,
            Err(why) => {
                self.notes.add(
                    "import.invoices_unposted",
                    &format!("{}: {why}", paper.label),
                );
                None
            }
        };

        let billing = source.billing_id.trim().to_owned();
        let (their_number, order_ref) = if whose.kind == OwnerKind::Customer {
            (String::new(), billing)
        } else {
            (billing, String::new())
        };
        let mut document = PlannedDocument {
            id: InvoiceId::from_uuid(self.ids.for_guid(&source.guid)),
            kind: kind.code,
            contact: whose.contact,
            job: whose.job,
            date: posting
                .as_ref()
                .map(|posting| posting.date)
                .or(source.opened)
                .unwrap_or_else(|| work.ledger.now.to_zoned_datetime(TimeZone::UTC).date()),
            currency: self.commodities[currency].id,
            prices_include_tax: false,
            terms: source
                .terms
                .as_ref()
                .and_then(|terms| work.became.terms.get(terms))
                .copied(),
            number: String::new(),
            their_number,
            order_ref,
            notes: source.notes.trim().to_owned(),
            memo: String::new(),
            net: 0,
            tax: 0,
            rounding: 0,
            total: 0,
            created_at: source
                .opened
                .and_then(middle_of)
                .or(posting.as_ref().map(|posting| posting.entered))
                .unwrap_or(work.ledger.now),
            posting: None,
            lines: Vec::with_capacity(paper.entries.len()),
            taxes: Vec::new(),
        };
        for one in &paper.entries {
            let line = self.plan_line(work, &paper, one, done);
            document.lines.push(line);
        }
        match &posting {
            Some(posting) => {
                self.issue(&paper, posting, &mut document);
                source.id.trim().clone_into(&mut document.number);
                document.posting = Some(PlannedPosting {
                    txn: posting.transaction.id,
                    account: posting.account,
                    series: self.closed_series(&work.ledger.book.business, kind, &mut done.closed),
                    due: posting.due,
                    at: posting.entered,
                });
                done.taken.insert(posting.place);
                if whose.kind != OwnerKind::Customer {
                    for (one, line) in paper.entries.iter().zip(&document.lines) {
                        done.billed.insert(one.entry.guid.as_str(), line.id);
                    }
                }
            }
            None => self.draft(work, &paper, &mut document),
        }
        done.by_guid.insert(
            source.guid.clone(),
            Placed {
                contact: whose.contact,
                posted: posting.map(|posting| posting.place),
                label: paper.label,
            },
        );
        done.planned.push(document);
    }

    /// The transaction that posts a document, or `None` for one that was never posted. Says why
    /// where one was, but not in a way Books can keep.
    fn posting_of<'a>(
        &self,
        work: &Work<'a>,
        paper: &Paper<'_>,
        taken: &HashSet<usize>,
    ) -> Result<Option<Posting<'a>>, &'static str> {
        let source = paper.source;
        let Some(guid) = &source.posted_txn else {
            return if source.posted.is_some() {
                Err("the file does not say which transaction posts it")
            } else {
                Ok(None)
            };
        };
        let place = *self
            .placed
            .get(guid)
            .ok_or("its transaction could not be brought across")?;
        if taken.contains(&place) {
            return Err("its transaction posts another document too");
        }
        let (transaction, entered) = &work.ledger.transactions[place];
        let (account, commodity) = source
            .posted_account
            .as_ref()
            .and_then(|account| self.account_ids.get(account))
            .copied()
            .ok_or("the account it was posted to is not in the file")?;
        if !work.ledger.is_owed(account) {
            return Err("the account it was posted to is not one for what is owed");
        }
        if commodity != paper.currency
            || transaction.currency != self.commodities[paper.currency].id
        {
            return Err("the account it was posted to is in another currency");
        }
        if !transaction
            .splits
            .iter()
            .any(|split| split.account == account)
        {
            return Err("its transaction has nothing in the account it was posted to");
        }
        let date = source.posted.unwrap_or(transaction.post_date);
        Ok(Some(Posting {
            place,
            transaction,
            entered: *entered,
            account,
            date,
            // GnuCash writes when a document is due on the transaction that posts it.
            due: work.due.get(guid.as_str()).copied().unwrap_or(date),
        }))
    }

    /// A line with everything but its figures.
    fn plan_line<'a>(
        &mut self,
        work: &Work<'a>,
        paper: &Paper<'a>,
        one: &Worked<'a>,
        done: &mut Done<'a>,
    ) -> PlannedLine {
        let entry = one.entry;
        let sale = paper.whose.kind == OwnerKind::Customer;
        // An entry on a bill and on the invoice that charges it on is a line of each.
        let id = InvoiceLineId::from_uuid(if done.lines.insert(entry.guid.as_str()) {
            self.ids.for_guid(&entry.guid)
        } else {
            self.ids.fresh()
        });
        // A cost with nobody to charge it to is charged on to nobody, as in GnuCash.
        let charged_to = [&entry.bill_to, &paper.source.bill_to]
            .into_iter()
            .flatten()
            .next()
            .filter(|_| entry.billable && !sale)
            .and_then(|owner| work.became.whose(owner))
            .filter(|whose| whose.kind == OwnerKind::Customer);
        PlannedLine {
            id,
            description: match (entry.description.trim(), entry.notes.trim()) {
                (description, "") => description.to_owned(),
                ("", notes) => notes.to_owned(),
                (description, notes) => format!("{description} ({notes})"),
            },
            quantity: Exact::ONE,
            unit: entry.action.trim().to_owned(),
            price: Exact::ZERO,
            discount: Rate::ZERO,
            amount: 0,
            account: one
                .side
                .account
                .as_ref()
                .and_then(|account| self.account_ids.get(account))
                .map(|(account, _)| *account),
            tax_code: one.table.map(|(_, became)| became.code),
            served: entry.date.filter(|date| {
                Some(*date) != paper.source.opened && Some(*date) != paper.source.posted
            }),
            card: paper.whose.kind == OwnerKind::Employee && entry.card,
            charge_to: charged_to.map(|whose| whose.contact),
            job: charged_to.and_then(|whose| whose.job),
            charges: done
                .billed
                .get(entry.guid.as_str())
                .copied()
                .filter(|_| sale),
        }
    }

    /// The figures of a document that was posted: each line as its entry comes to, and the tax
    /// and the total as its transaction has them. What these leave over is its rounding.
    fn issue(&mut self, paper: &Paper<'_>, posting: &Posting<'_>, document: &mut PlannedDocument) {
        let (kind, currency) = (paper.kind, paper.currency);
        let places = self.commodities[currency].places();
        for (one, line) in paper.entries.iter().zip(&mut document.lines) {
            line.amount = self.rounded(one.net, currency);
            line.write(&written(
                one.quantity,
                one.unit(),
                one.off(),
                line.amount,
                places,
            ));
        }
        let mut parts = self.parts_of(&paper.entries, &document.lines);
        let mut by_rule = 0;
        for (guid, expected) in self.tax_by_account(&parts, currency) {
            by_rule += expected;
            let members: Vec<usize> = (0..parts.len())
                .filter(|place| parts[*place].guid == guid)
                .collect();
            // A line can be posted to the same account as the tax on another.
            let posted = parts[members[0]].account.map_or(expected, |account| {
                let lines: i64 = document
                    .lines
                    .iter()
                    .filter(|line| line.account == Some(account))
                    .map(|line| line.amount)
                    .sum();
                -kind.owed * posting.in_account(account) - lines
            });
            let each: Vec<i64> = members
                .iter()
                .map(|place| self.rounded(parts[*place].exact, currency))
                .collect();
            let shares = if each.iter().sum::<i64>() == posted {
                each
            } else {
                share_out(posted, &each).unwrap_or(each)
            };
            for (place, share) in members.into_iter().zip(shares) {
                parts[place].amount = share;
            }
        }

        // What a voucher put on the company card was never owed to the employee.
        let card: i64 = document
            .lines
            .iter()
            .filter(|line| line.card)
            .map(|line| line.amount)
            .sum();
        let besides = paper
            .source
            .charge_amount
            .filter(|_| paper.whose.kind == OwnerKind::Employee)
            .map_or(0, |amount| self.rounded(Fraction::of(amount), currency));
        if besides != 0 {
            document.memo = format!(
                "Put on the company card besides its lines: {}",
                self.money(besides, currency)
            );
        }
        document.net = document.lines.iter().map(|line| line.amount).sum();
        document.tax = parts.iter().map(|part| part.amount).sum();
        document.total = kind.owed * posting.in_account(posting.account) + card + besides;
        document.rounding = document.total - document.net - document.tax;

        let worked_out = document.net + by_rule;
        if document.rounding != 0 || worked_out != document.total {
            let note = format!(
                "{}: posted {}, its lines come to {}",
                paper.label,
                self.money(document.total, currency),
                self.money(worked_out, currency)
            );
            self.notes.add("import.invoice_totals_differ", &note);
        }
        if parts.iter().any(|part| part.by_books() != part.amount) {
            let by_books = parts.iter().map(Part::by_books).sum();
            self.note_tax(paper, document.tax, by_books);
            // Each part keeps what GnuCash posted, which its rate on its base need not give, so
            // the document says why beside it, long after the import's report is closed.
            let kept = format!(
                "Tax as GnuCash posted it: {}. Books' rules give {}{}.",
                self.money(document.tax, currency),
                self.money(by_books, currency),
                Self::why_tax_differs(paper)
            );
            document.memo = if document.memo.is_empty() {
                kept
            } else {
                format!("{}\n{kept}", document.memo)
            };
        }
        document.taxes = parts
            .into_iter()
            .map(|part| PlannedTax {
                id: InvoiceTaxId::from_uuid(self.ids.fresh()),
                tax_code: part.code,
                tax_rate: part.rate_id,
                rate: part.rate.unwrap_or(Rate::ZERO),
                base: part.base,
                amount: part.amount,
                account: part.account,
            })
            .collect();
    }

    /// The figures of a document that was not posted, as Books works out a draft of its own.
    /// Its prices go on including tax only where every taxed line's do.
    fn draft(&mut self, work: &Work<'_>, paper: &Paper<'_>, document: &mut PlannedDocument) {
        let currency = paper.currency;
        let places = self.commodities[currency].places();
        let taxed: Vec<_> = paper
            .entries
            .iter()
            .filter_map(|one| Some((one.side, one.table?.0)))
            .collect();
        let gross = !taxed.is_empty()
            && taxed.iter().all(|(side, table)| {
                side.tax_included && table.lines.iter().all(|line| rate_in(line).is_some())
            });
        document.prices_include_tax = gross;

        let mut codes: Vec<TaxCodeId> = Vec::new();
        let mut lines: Vec<Line> = Vec::with_capacity(paper.entries.len());
        for (one, line) in paper.entries.iter().zip(&mut document.lines) {
            if gross {
                let with_tax = one.with_tax().unwrap_or(one.net);
                let before = one.quantity.times(one.price());
                let off = before
                    .filter(|_| !one.discount.is_zero())
                    .and_then(|before| before.minus(with_tax)?.over(before));
                line.amount = with_tax.rounded(places).unwrap_or(0);
                line.write(&written(
                    one.quantity,
                    one.price(),
                    off,
                    line.amount,
                    places,
                ));
            } else {
                line.amount = self.rounded(one.net, currency);
                line.write(&written(
                    one.quantity,
                    one.unit(),
                    one.off(),
                    line.amount,
                    places,
                ));
            }
            lines.push(Line {
                amount: line.amount,
                code: line.tax_code.map(|code| {
                    codes
                        .iter()
                        .position(|one| *one == code)
                        .unwrap_or_else(|| {
                            codes.push(code);
                            codes.len() - 1
                        })
                }),
            });
        }
        let rates: Vec<Vec<Rate>> = codes
            .iter()
            .map(|code| work.taxes.rates_on(*code, document.date))
            .collect();
        if let Ok(figures) = work_out(&lines, &rates, gross) {
            document.net = figures.net;
            document.tax = figures.tax;
            document.rounding = figures.rounding;
            document.total = figures.total;
        }
        // A draft's number is given when it is issued, so GnuCash's is kept beside it.
        if let Some(number) = first_of(&[&paper.source.id]) {
            let posted = paper.source.posted.is_some() || paper.source.posted_txn.is_some();
            document.memo = format!(
                "{} {number} in GnuCash{}",
                paper.kind.word,
                if posted { "" } else { ", not posted" }
            );
        }
        let parts = self.parts_of(&paper.entries, &document.lines);
        let by_rule: i64 = self
            .tax_by_account(&parts, currency)
            .into_iter()
            .map(|(_, tax)| tax)
            .sum();
        if by_rule != document.tax {
            self.note_tax(paper, by_rule, document.tax);
        }
    }

    /// Says that Books would charge another tax than GnuCash did, and why where that is plain.
    fn note_tax(&mut self, paper: &Paper<'_>, theirs: i64, ours: i64) {
        let note = format!(
            "{}: {} in GnuCash, {} by Books' rules{}",
            paper.label,
            self.money(theirs, paper.currency),
            self.money(ours, paper.currency),
            Self::why_tax_differs(paper)
        );
        self.notes.add("import.invoice_tax", &note);
    }

    /// Why GnuCash's tax on a document is not what Books' rules give, where that is plain.
    fn why_tax_differs(paper: &Paper<'_>) -> &'static str {
        if paper.entries.iter().any(Worked::discounted_past_tax) {
            ", as a discount was not taken before tax"
        } else {
            ""
        }
    }

    /// A document's tax, one part for each rate its lines are charged at, in the order they come
    /// up, with what GnuCash makes of each but not yet what it came to.
    fn parts_of(&self, entries: &[Worked<'_>], lines: &[PlannedLine]) -> Vec<Part> {
        let mut parts: Vec<Part> = Vec::new();
        for (one, line) in entries.iter().zip(lines) {
            let Some((table, became)) = one.table else {
                continue;
            };
            for ((charge, rate_id), tax) in table.lines.iter().zip(&became.rates).zip(&one.taxes) {
                let rate = rate_in(charge);
                let found = parts.iter().position(|part| {
                    part.code == became.code
                        && part.rate_id == *rate_id
                        && part.rate == rate
                        && part.guid == charge.account
                });
                let place = found.unwrap_or_else(|| {
                    parts.push(Part {
                        code: became.code,
                        rate_id: *rate_id,
                        guid: charge.account.clone(),
                        account: self
                            .account_ids
                            .get(&charge.account)
                            .map(|(account, _)| *account),
                        rate,
                        base: 0,
                        exact: Fraction::ZERO,
                        amount: 0,
                    });
                    parts.len() - 1
                });
                let part = &mut parts[place];
                part.base += line.amount;
                part.exact = part.exact.plus(*tax).unwrap_or(part.exact);
            }
        }
        parts
    }

    /// What GnuCash makes of a document's tax in each account, by the account's guid: added up
    /// unrounded over its entries, and rounded once.
    fn tax_by_account(&self, parts: &[Part], currency: usize) -> Vec<(String, i64)> {
        let mut accounts: Vec<(String, Fraction)> = Vec::new();
        for part in parts {
            match accounts.iter_mut().find(|(guid, _)| *guid == part.guid) {
                Some((_, sum)) => *sum = sum.plus(part.exact).unwrap_or(*sum),
                None => accounts.push((part.guid.clone(), part.exact)),
            }
        }
        accounts
            .into_iter()
            .map(|(guid, sum)| (guid, self.rounded(sum, currency)))
            .collect()
    }

    /// The series GnuCash's own numbers of a kind are kept in, made when first needed.
    fn closed_series(
        &mut self,
        source: &GcBusiness,
        kind: Kind,
        closed: &mut Vec<PlannedSeries>,
    ) -> SeriesId {
        let (code, name, counter) = kind.series;
        if let Some(found) = closed.iter().find(|series| series.kind == code) {
            return found.id;
        }
        let id = SeriesId::from_uuid(self.ids.fresh());
        closed.push(PlannedSeries {
            id,
            kind: code,
            name,
            pattern: pattern_of(
                source
                    .counter_formats
                    .get(counter)
                    .map_or(DEFAULT_FORMAT, String::as_str),
            ),
        });
        id
    }

    /// An amount as GnuCash rounds it, to the currency's own smallest unit, counted in Books'.
    /// The two differ where some of the book's amounts are finer.
    fn rounded(&self, amount: Fraction, currency: usize) -> i64 {
        let draft = &self.commodities[currency];
        let places = draft.places();
        let theirs = draft.fraction_places.unwrap_or(places).min(places);
        amount
            .rounded(theirs)
            .and_then(|minor| minor.checked_mul(10_i64.checked_pow(u32::from(places - theirs))?))
            .unwrap_or(0)
    }
}

impl PlannedLine {
    fn write(&mut self, as_written: &Written) {
        self.quantity = as_written.quantity;
        self.price = as_written.price;
        self.discount = as_written.discount;
    }
}

/// Each document's entries, in the order GnuCash shows them.
fn entries_of(source: &GcBusiness) -> HashMap<&str, Vec<&GcEntry>> {
    let mut entries: HashMap<&str, Vec<&GcEntry>> = HashMap::new();
    for entry in &source.entries {
        for document in [&entry.invoice, &entry.bill].into_iter().flatten() {
            entries.entry(document.as_str()).or_default().push(entry);
        }
    }
    for lines in entries.values_mut() {
        lines.sort_by(|a, b| {
            (a.date, a.entered, &a.description, &a.action, &a.guid).cmp(&(
                b.date,
                b.entered,
                &b.description,
                &b.action,
                &b.guid,
            ))
        });
    }
    entries
}

/// An entry worked out as one side of a document has it, with Books' signs. Figures too large
/// to hold count as nothing, and the document's total then says that they are missed.
fn worked_out<'a>(work: &Work<'a>, entry: &'a GcEntry, sale: bool, turned: bool) -> Worked<'a> {
    let side = if sale { &entry.sale } else { &entry.purchase };
    let table = side
        .tax_table
        .as_deref()
        .filter(|_| side.taxable)
        .and_then(|guid| Some((*work.tables.get(guid)?, work.became.tables.get(guid)?)));
    let quantity = Fraction::of(entry.quantity.unwrap_or(Rational::ZERO));
    let lines = table.map_or(&[][..], |(table, _)| &table.lines);
    let figures = entry_figures(quantity, side, lines);
    let turn = |figure: Fraction| if turned { figure.negated() } else { figure };
    let found = |of: fn(&super::figures::EntryFigures) -> Fraction| {
        turn(figures.as_ref().map_or(Fraction::ZERO, of))
    };
    Worked {
        entry,
        side,
        table,
        quantity: turn(quantity),
        whole: found(|figures| figures.whole),
        discount: found(|figures| figures.discount),
        net: found(|figures| figures.net),
        taxes: (0..lines.len())
            .map(|at| {
                turn(
                    figures
                        .as_ref()
                        .map_or(Fraction::ZERO, |figures| figures.taxes[at]),
                )
            })
            .collect(),
    }
}

/// The middle of a day, as GnuCash keeps a day with no time, so that it is the same day nearly
/// everywhere.
fn middle_of(date: Date) -> Option<Timestamp> {
    date.at(10, 59, 0, 0)
        .to_zoned_datetime(TimeZone::UTC)
        .ok()
        .map(|moment| moment.timestamp())
}
