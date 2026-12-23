//! What a GnuCash file holds, read without interpretation.
//!
//! GnuCash saves a book in one of three ways: XML, the same XML compressed with gzip, or a
//! SQLite database. All three are read into the same [`GnuCashBook`]. Its fields follow
//! GnuCash's own names, so that they can be checked against its source; turning them into
//! this app's accounts and transactions is [`crate::plan`]'s job.

mod sqlite;
mod xml;

use std::collections::BTreeMap;
use std::fs::File;
use std::io::{BufReader, Read};
use std::path::Path;

use books_domain::Date;
use jiff::Timestamp;
use jiff::civil::DateTime;
use jiff::tz::TimeZone;

use crate::error::ImportError;

/// How the file was saved.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Format {
    Xml,
    CompressedXml,
    Sqlite,
}

impl Format {
    pub fn as_str(self) -> &'static str {
        match self {
            Format::Xml => "xml",
            Format::CompressedXml => "compressed_xml",
            Format::Sqlite => "sqlite",
        }
    }
}

/// A commodity as GnuCash names it: a namespace, such as `CURRENCY` or `NASDAQ`, and a
/// mnemonic within it.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct CommodityRef {
    pub space: String,
    pub code: String,
}

impl CommodityRef {
    /// Whether GnuCash treats it as a currency.
    pub fn is_currency(&self) -> bool {
        matches!(
            self.space.as_str(),
            "CURRENCY" | "ISO4217" | "GNC_LEGACY_CURRENCIES"
        )
    }

    /// The commodity GnuCash uses for scheduled transactions' templates.
    pub fn is_template(&self) -> bool {
        self.space == "template"
    }

    /// The same commodity under one name. GnuCash's namespace for currencies has been
    /// called `ISO4217`, `GNC_LEGACY_CURRENCIES` and now `CURRENCY`; all three mean the
    /// same currencies, and a book written across versions can use more than one.
    pub fn normalized(&self) -> CommodityRef {
        if self.is_currency() {
            CommodityRef {
                space: "CURRENCY".to_owned(),
                code: self.code.clone(),
            }
        } else {
            self.clone()
        }
    }
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct GcCommodity {
    pub reference: CommodityRef,
    pub name: String,
    /// How finely an amount of it can be divided: 100 for cents. GnuCash allows any
    /// whole number here, including ones such as 32 that are not powers of ten.
    pub fraction: Option<i64>,
    /// Another code it is known by, such as an ISIN or a CUSIP: GnuCash's `xcode`.
    pub identifier: String,
    /// Whether GnuCash fetched its prices.
    pub get_quotes: bool,
}

/// A price from GnuCash's price database: what one unit of a commodity was worth in a
/// currency at a moment.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct GcPrice {
    pub guid: String,
    pub commodity: Option<CommodityRef>,
    pub currency: Option<CommodityRef>,
    /// The day it is for, where it can be read.
    pub date: Option<Date>,
    /// The moment GnuCash gives it, to tell which of a day's prices is the latest.
    pub time: Option<Timestamp>,
    /// Where GnuCash had it from: `user:price-editor`, `Finance::Quote`, `user:xfer-dialog`
    /// and the like.
    pub source: String,
    pub value: Option<Rational>,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct GcAccount {
    pub guid: String,
    pub name: String,
    /// GnuCash's account type, such as `BANK` or `EXPENSE`.
    pub account_type: String,
    pub commodity: Option<CommodityRef>,
    pub code: String,
    pub description: String,
    pub notes: String,
    pub parent: Option<String>,
    pub placeholder: bool,
    pub hidden: bool,
}

impl GcAccount {
    /// Whether it holds what customers owe or what suppliers and employees are owed, so that
    /// its lots hold invoices and payments.
    pub(crate) fn holds_what_is_owed(&self) -> bool {
        matches!(self.account_type.as_str(), "RECEIVABLE" | "PAYABLE")
    }
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct GcTransaction {
    pub guid: String,
    pub currency: Option<CommodityRef>,
    pub number: String,
    /// `None` when the file holds no date that can be read.
    pub posted: Option<Date>,
    pub entered: Option<Timestamp>,
    pub description: String,
    pub notes: String,
    /// GnuCash keeps a voided transaction, with its amounts set to zero.
    pub voided: bool,
    /// Written by GnuCash's "close book": a year-end transaction that moves income and
    /// expense balances into equity. GnuCash marks it with the slot `book_closing`.
    pub closing: bool,
    /// The invoice, bill or voucher it posts, by its guid: the slot
    /// `gncInvoice/invoice-guid`.
    pub invoice: Option<String>,
    /// When the document it posts is due: the slot `trans-date-due`.
    pub due: Option<Date>,
    /// What GnuCash's business features made it: `I` for posting a document, `P` for a
    /// payment, `L` for a link between documents. The slot `trans-txn-type`, which GnuCash
    /// writes but never reads back.
    pub kind: Option<char>,
    pub splits: Vec<GcSplit>,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct GcSplit {
    pub guid: String,
    pub account: String,
    pub memo: String,
    pub action: String,
    /// `n`, `c`, `y`, `f` (frozen) or `v` (void).
    pub state: char,
    /// In the transaction's currency.
    pub value: Option<Rational>,
    /// In the account's commodity.
    pub quantity: Option<Rational>,
    /// The lot it belongs to, by the lot's guid.
    pub lot: Option<String>,
    /// For a split of no shares that posts a sale's gain: the sale's split, by its guid.
    /// GnuCash keeps it in the slot `gains-source`.
    pub gains_source: Option<String>,
}

/// A lot: some of one account's splits, grouped so that its sales take from its purchases,
/// or, in a receivable or payable account, so that payments meet what they pay.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct GcLot {
    pub guid: String,
    /// The account it belongs to, by its guid.
    pub account: String,
    /// Whether it has a title or notes, which are not brought across.
    pub titled: bool,
    /// The invoice, bill or voucher it holds, by its guid: the slot `gncInvoice/invoice-guid`.
    pub invoice: Option<String>,
    /// Whose it is, for a lot that holds no document, such as a payment made ahead: the
    /// slots `gncOwner/owner-type` and `gncOwner/owner-guid`.
    pub owner: Option<GcOwner>,
}

/// A scheduled transaction: when it repeats, how far it has got, and the template account
/// its template transaction posts to.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct GcSchedule {
    pub guid: String,
    pub name: String,
    pub enabled: bool,
    /// Made without asking when due.
    pub auto_create: bool,
    /// How many days before its date each is made.
    pub advance_days: i64,
    pub start: Option<Date>,
    /// The latest date one was made for.
    pub last: Option<Date>,
    pub end: Option<Date>,
    /// How many dates there are in all, and how many are left, where it ends after a count.
    pub occurrences: Option<i64>,
    pub remaining: Option<i64>,
    /// How it repeats. One is usual; GnuCash makes several for twice a month and the like.
    pub recurrences: Vec<GcRecurrence>,
    /// The account its template transaction's splits are posted to.
    pub template_account: String,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct GcRecurrence {
    pub multiplier: i64,
    /// `once`, `day`, `week`, `month`, `end of month`, `nth weekday`, `last weekday` or
    /// `year`.
    pub period: String,
    pub start: Option<Date>,
    /// `none`, `back` or `forward`.
    pub weekend: String,
}

/// A transaction scheduled transactions are made from.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct GcTemplate {
    pub guid: String,
    pub currency: Option<CommodityRef>,
    pub number: String,
    pub description: String,
    pub notes: String,
    pub splits: Vec<GcTemplateSplit>,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct GcTemplateSplit {
    pub guid: String,
    /// The template account it is posted to, which is its schedule's.
    pub template_account: String,
    /// The account it stands for.
    pub account: Option<String>,
    pub memo: String,
    /// What is written for each side: a figure, or a formula with variables.
    pub debit_formula: String,
    pub credit_formula: String,
    /// What each side came to, where GnuCash saved it.
    pub debit: Option<Rational>,
    pub credit: Option<Rational>,
}

/// A budget: how many periods it has, how they fall, and what it plans for each account.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct GcBudget {
    pub guid: String,
    pub name: String,
    pub description: String,
    pub periods: i64,
    /// How its periods fall: every so many months from a first date, and the like.
    pub recurrence: Option<GcRecurrence>,
    pub amounts: Vec<GcBudgetAmount>,
}

/// What a budget plans for one account in one period.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct GcBudgetAmount {
    /// The account's guid.
    pub account: String,
    /// Counting from 0.
    pub period: i64,
    pub amount: Rational,
}

/// The name GnuCash lists among a book's features once its budget amounts are kept with
/// the ledger's own signs, income negative. Books saved by GnuCash before 3.8 lack it; their
/// amounts are as GnuCash showed them, income positive.
pub const NATURAL_BUDGET_SIGNS: &str = "Use natural signs in budget amounts";

/// What the file held that this version does not bring across, counted.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct LeftBehind {
    /// Business records of a kind this version does not know, by GnuCash's name for each.
    pub business: BTreeMap<String, u64>,
    /// Anything else, by element or table name.
    pub other: BTreeMap<String, u64>,
}

// ---------------------------------------------------------------------------------------
// Business records
// ---------------------------------------------------------------------------------------

/// What a business record can belong to.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum OwnerKind {
    Customer,
    Job,
    Vendor,
    Employee,
}

impl OwnerKind {
    /// GnuCash's XML name for it: `gncCustomer`, `gncJob`, `gncVendor` or `gncEmployee`.
    pub(crate) fn from_name(name: &str) -> Option<OwnerKind> {
        match name.trim() {
            "gncCustomer" => Some(OwnerKind::Customer),
            "gncJob" => Some(OwnerKind::Job),
            "gncVendor" => Some(OwnerKind::Vendor),
            "gncEmployee" => Some(OwnerKind::Employee),
            _ => None,
        }
    }

    /// GnuCash's number for it, as its SQLite tables and a lot's slots keep it.
    pub(crate) fn from_number(number: i64) -> Option<OwnerKind> {
        match number {
            2 => Some(OwnerKind::Customer),
            3 => Some(OwnerKind::Job),
            4 => Some(OwnerKind::Vendor),
            5 => Some(OwnerKind::Employee),
            _ => None,
        }
    }
}

/// A customer, job, vendor or employee, by its guid.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct GcOwner {
    pub kind: OwnerKind,
    pub guid: String,
}

#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct GcAddress {
    /// Who at the address: GnuCash's address name.
    pub name: String,
    /// Its four lines, any of them empty.
    pub lines: [String; 4],
    pub phone: String,
    pub fax: String,
    pub email: String,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct GcCustomer {
    pub guid: String,
    /// Its number, as GnuCash gave it or someone typed it.
    pub id: String,
    pub name: String,
    pub address: GcAddress,
    pub ship_address: GcAddress,
    pub notes: String,
    pub active: bool,
    /// A percentage taken off its invoices by default.
    pub discount: Option<Rational>,
    pub credit_limit: Option<Rational>,
    pub currency: Option<CommodityRef>,
    /// Its terms, by guid.
    pub terms: Option<String>,
    /// `YES`, `NO` or `USEGLOBAL`: whether its prices include tax.
    pub tax_included: String,
    /// Whether it is taxed its own way rather than the book's: GnuCash's `use-tt`.
    pub own_tax: bool,
    /// Its own tax table, by guid. One taxed its own way with no table is not taxed.
    pub tax_table: Option<String>,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct GcVendor {
    pub guid: String,
    pub id: String,
    pub name: String,
    pub address: GcAddress,
    pub notes: String,
    pub active: bool,
    pub currency: Option<CommodityRef>,
    pub terms: Option<String>,
    pub tax_included: String,
    pub own_tax: bool,
    pub tax_table: Option<String>,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct GcEmployee {
    pub guid: String,
    pub id: String,
    pub username: String,
    pub address: GcAddress,
    pub active: bool,
    pub currency: Option<CommodityRef>,
    /// The company card account its vouchers' card lines are paid from, by guid.
    pub card_account: Option<String>,
    /// What an hour of its work is charged at.
    pub rate: Option<Rational>,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct GcJob {
    pub guid: String,
    pub id: String,
    pub name: String,
    /// The customer's or vendor's own reference for it.
    pub reference: String,
    pub active: bool,
    pub owner: Option<GcOwner>,
    /// What an hour on it is charged at: the slot `job-rate`.
    pub rate: Option<Rational>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TermKind {
    /// Due so many days after posting.
    Days,
    /// Due on a day of the next month, or the one after when posted after a cutoff day.
    Proximo,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct GcBillTerm {
    pub guid: String,
    pub name: String,
    pub description: String,
    /// A copy GnuCash froze when a document was posted with it.
    pub hidden: bool,
    /// For a frozen copy, the terms it was copied from, by guid.
    pub parent: Option<String>,
    pub kind: TermKind,
    /// Days after posting, or the day of the month, that payment is due.
    pub due_days: i64,
    /// Days after posting, or the day of the month, an early-payment discount runs to.
    pub discount_days: i64,
    /// The early-payment discount, as a percentage.
    pub discount: Option<Rational>,
    /// For terms by the next month: the last day of a month that counts as that month.
    pub cutoff: i64,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct GcTaxTable {
    pub guid: String,
    pub name: String,
    /// A copy GnuCash froze when a document was posted with it.
    pub hidden: bool,
    pub parent: Option<String>,
    pub lines: Vec<GcTaxLine>,
}

/// One line of a tax table: a percentage, or a fixed amount for each entry taxed, kept in an
/// account.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct GcTaxLine {
    /// The account its tax is kept in, by guid.
    pub account: String,
    pub amount: Rational,
    pub percent: bool,
}

/// An invoice, a bill, an expense voucher or a credit note for any of them. Which it is
/// follows from its owner, and whether it is a credit note.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct GcInvoice {
    pub guid: String,
    pub id: String,
    pub owner: Option<GcOwner>,
    pub opened: Option<Date>,
    /// `None` while it has not been posted.
    pub posted: Option<Date>,
    pub terms: Option<String>,
    /// The customer's order number, or the supplier's own number for a bill.
    pub billing_id: String,
    pub notes: String,
    pub active: bool,
    pub currency: Option<CommodityRef>,
    /// What posting it made: the transaction, the lot and the account, by their guids.
    pub posted_txn: Option<String>,
    pub posted_lot: Option<String>,
    pub posted_account: Option<String>,
    /// Who a bill's costs are to be charged on to.
    pub bill_to: Option<GcOwner>,
    /// What an expense voucher puts on the company card besides its card lines.
    pub charge_amount: Option<Rational>,
    /// The slot `credit-note`.
    pub credit_note: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DiscountKind {
    Percent,
    Value,
}

/// When a discount is taken.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DiscountWhen {
    /// Before tax, which is worked out on what is left (GnuCash's `PRETAX`).
    BeforeTax,
    /// Alongside tax, which is worked out on the value before the discount (`SAMETIME`).
    WithTax,
    /// After tax: a percentage of the value with its tax (`POSTTAX`).
    AfterTax,
}

/// An entry's figures on one side: as sold on an invoice, or as bought on a bill or voucher.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct GcEntrySide {
    pub account: Option<String>,
    pub price: Option<Rational>,
    pub taxable: bool,
    pub tax_included: bool,
    pub tax_table: Option<String>,
    /// Only an invoice's entries have discounts.
    pub discount: Option<Rational>,
    pub discount_kind: DiscountKind,
    pub discount_when: DiscountWhen,
}

impl Default for GcEntrySide {
    fn default() -> Self {
        Self {
            account: None,
            price: None,
            // GnuCash makes every entry taxable until it is told otherwise.
            taxable: true,
            tax_included: false,
            tax_table: None,
            discount: None,
            discount_kind: DiscountKind::Percent,
            discount_when: DiscountWhen::BeforeTax,
        }
    }
}

/// A line of an invoice, a bill or a voucher. One entry can be on a bill and on the invoice
/// that charges its cost on to a customer, with figures for each.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct GcEntry {
    pub guid: String,
    pub date: Option<Date>,
    pub entered: Option<Timestamp>,
    pub description: String,
    pub action: String,
    pub notes: String,
    /// Negative on a credit note, as GnuCash keeps them.
    pub quantity: Option<Rational>,
    /// The invoice it is on, by guid.
    pub invoice: Option<String>,
    pub sale: GcEntrySide,
    /// The bill or voucher it is on, by guid.
    pub bill: Option<String>,
    pub purchase: GcEntrySide,
    /// Paid by company card, on a voucher.
    pub card: bool,
    /// A cost to charge on to a customer or job.
    pub billable: bool,
    pub bill_to: Option<GcOwner>,
}

/// Everything GnuCash's business features keep.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct GcBusiness {
    pub customers: Vec<GcCustomer>,
    pub vendors: Vec<GcVendor>,
    pub employees: Vec<GcEmployee>,
    pub jobs: Vec<GcJob>,
    pub terms: Vec<GcBillTerm>,
    pub tax_tables: Vec<GcTaxTable>,
    pub invoices: Vec<GcInvoice>,
    pub entries: Vec<GcEntry>,
    /// Purchase orders, which GnuCash keeps but nothing uses: only counted.
    pub orders: u64,
    /// The last number given of each kind, by GnuCash's name for its counter: `gncInvoice`,
    /// `gncBill`, `gncCustomer` and the like.
    pub counters: BTreeMap<String, i64>,
    /// How each counter writes its numbers, as a `printf` format such as `INV-%05li`.
    pub counter_formats: BTreeMap<String, String>,
    /// The book's Business options, by name: `Company Name`, `Company Address` and the like.
    /// One that names another record, such as `Default Customer TaxTable`, holds its guid.
    pub options: BTreeMap<String, String>,
}

impl GcBusiness {
    /// Whether the book used GnuCash's business features at all.
    pub fn is_empty(&self) -> bool {
        self.customers.is_empty()
            && self.vendors.is_empty()
            && self.employees.is_empty()
            && self.jobs.is_empty()
            && self.invoices.is_empty()
            && self.tax_tables.is_empty()
            && self.terms.is_empty()
    }
}

/// Everything read from a GnuCash file.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct GnuCashBook {
    pub format: Format,
    pub commodities: Vec<GcCommodity>,
    /// Every account, including GnuCash's hidden root, but not the accounts that only
    /// hold scheduled transactions' templates.
    pub accounts: Vec<GcAccount>,
    /// Every real transaction, without templates.
    pub transactions: Vec<GcTransaction>,
    pub schedules: Vec<GcSchedule>,
    pub templates: Vec<GcTemplate>,
    pub budgets: Vec<GcBudget>,
    /// The price database: prices of securities and exchange rates.
    pub prices: Vec<GcPrice>,
    /// The lots of every account.
    pub lots: Vec<GcLot>,
    /// The features the book says it uses, by GnuCash's name for each.
    pub features: Vec<String>,
    pub business: GcBusiness,
    pub left_behind: LeftBehind,
}

impl GnuCashBook {
    fn new(format: Format) -> Self {
        Self {
            format,
            commodities: Vec::new(),
            accounts: Vec::new(),
            transactions: Vec::new(),
            schedules: Vec::new(),
            templates: Vec::new(),
            budgets: Vec::new(),
            prices: Vec::new(),
            lots: Vec::new(),
            features: Vec::new(),
            business: GcBusiness::default(),
            left_behind: LeftBehind::default(),
        }
    }
}

/// An exact fraction, as GnuCash stores every amount: `5420/100`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Rational {
    pub num: i64,
    pub den: i64,
}

impl Rational {
    pub const ZERO: Rational = Rational { num: 0, den: 1 };

    /// Reads `num/den`. The denominator must be positive.
    pub fn parse(text: &str) -> Option<Rational> {
        let (num, den) = text.trim().split_once('/')?;
        let num: i64 = num.trim().parse().ok()?;
        let den: i64 = den.trim().parse().ok()?;
        (den > 0).then_some(Rational { num, den })
    }

    /// How many decimal places it takes to write exactly, or `None` if no number of
    /// places will do, as for a third.
    pub fn places(self) -> Option<u8> {
        if self.num == 0 {
            return Some(0);
        }
        let den = u128::from(self.den.unsigned_abs());
        let divisor = gcd(u128::from(self.num.unsigned_abs()), den);
        decimal_places(u64::try_from(den / divisor).ok()?)
    }

    /// This less `other`, exactly and in its lowest terms, or `None` if that does not fit.
    pub fn minus(self, other: Rational) -> Option<Rational> {
        // Products of 64-bit figures, and the difference of two, always fit in 128 bits.
        let num = i128::from(self.num) * i128::from(other.den)
            - i128::from(other.num) * i128::from(self.den);
        let den = i128::from(self.den) * i128::from(other.den);
        let divisor = i128::try_from(gcd(num.unsigned_abs(), den.unsigned_abs())).ok()?;
        Some(Rational {
            num: i64::try_from(num / divisor).ok()?,
            den: i64::try_from(den / divisor).ok()?,
        })
    }

    /// A figure written in decimals, such as `1450` or `-12.5`, with grouping marks
    /// allowed: `1,450.00`. `None` for anything else, such as a formula.
    pub fn from_figure(text: &str) -> Option<Rational> {
        let cleaned: String = text
            .trim()
            .chars()
            .filter(|c| !matches!(c, ',' | ' ' | ' '))
            .collect();
        let (negative, digits) = match cleaned.strip_prefix('-') {
            Some(rest) => (true, rest),
            None => (false, cleaned.as_str()),
        };
        let (whole, fraction) = digits.split_once('.').unwrap_or((digits, ""));
        if whole.is_empty() && fraction.is_empty()
            || !whole.bytes().all(|b| b.is_ascii_digit())
            || !fraction.bytes().all(|b| b.is_ascii_digit())
            || fraction.len() > 12
        {
            return None;
        }
        let den = 10_i64.checked_pow(u32::try_from(fraction.len()).ok()?)?;
        let joined = format!("{whole}{fraction}");
        let significant = joined.trim_start_matches('0');
        let num: i64 = if significant.is_empty() {
            0
        } else {
            significant.parse().ok()?
        };
        Some(Rational {
            num: if negative { -num } else { num },
            den,
        })
    }

    /// The fraction as a whole number of `10^-places` units, or `None` if it is not an
    /// exact number of them or does not fit.
    pub fn to_minor(self, places: u8) -> Option<i64> {
        let scaled = i128::from(self.num).checked_mul(10_i128.checked_pow(u32::from(places))?)?;
        let den = i128::from(self.den);
        if scaled % den != 0 {
            return None;
        }
        i64::try_from(scaled / den).ok()
    }

    /// The fraction as the nearest whole number of `10^-places` units, halves away from
    /// nought, or `None` if that does not fit.
    pub fn to_minor_rounded(self, places: u8) -> Option<i64> {
        let scaled = i128::from(self.num).checked_mul(10_i128.checked_pow(u32::from(places))?)?;
        let den = i128::from(self.den);
        let half = den / 2;
        let rounded = if scaled >= 0 {
            (scaled + half) / den
        } else {
            -((-scaled + half) / den)
        };
        i64::try_from(rounded).ok()
    }
}

/// The decimal places a denominator needs: `max(a, b)` for `2^a · 5^b`, or `None` if it
/// has any other prime factor.
pub(crate) fn decimal_places(denominator: u64) -> Option<u8> {
    if denominator == 0 {
        return None;
    }
    let mut rest = denominator;
    let (mut twos, mut fives) = (0_u8, 0_u8);
    while rest.is_multiple_of(2) {
        rest /= 2;
        twos += 1;
    }
    while rest.is_multiple_of(5) {
        rest /= 5;
        fives += 1;
    }
    (rest == 1).then_some(twos.max(fives))
}

/// The largest number that divides both, and 1 where both are nought.
pub(crate) fn gcd(mut a: u128, mut b: u128) -> u128 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a.max(1)
}

/// Reads a GnuCash file, whichever way it was saved. `zone` is the time zone where the person is.
pub fn read(path: &Path, zone: &TimeZone) -> Result<GnuCashBook, ImportError> {
    let io = |source| ImportError::Io {
        path: path.to_owned(),
        source,
    };
    let mut file = File::open(path).map_err(io)?;
    let mut magic = [0_u8; 16];
    let read = read_up_to(&mut file, &mut magic).map_err(io)?;
    let magic = &magic[..read];

    if magic.starts_with(b"SQLite format 3\0") {
        drop(file);
        return sqlite::read(path, zone);
    }
    let file = File::open(path).map_err(io)?;
    if magic.starts_with(&[0x1f, 0x8b]) {
        let decoder = flate2::read::MultiGzDecoder::new(BufReader::new(file));
        xml::read(BufReader::new(decoder), Format::CompressedXml, path)
    } else {
        xml::read(BufReader::new(file), Format::Xml, path)
    }
}

fn read_up_to(file: &mut File, buffer: &mut [u8]) -> std::io::Result<usize> {
    let mut filled = 0;
    while filled < buffer.len() {
        match file.read(&mut buffer[filled..])? {
            0 => break,
            n => filled += n,
        }
    }
    Ok(filled)
}

// ---------------------------------------------------------------------------------------
// Dates
// ---------------------------------------------------------------------------------------

/// The fourteen digits of a date and time, from text such as `2026-11-16 10:59:00` or
/// `20261116105900`, as a calendar date and time.
fn civil(text: &str) -> Option<DateTime> {
    let digits: Vec<u8> = text.bytes().filter(u8::is_ascii_digit).collect();
    if digits.len() < 14 {
        return None;
    }
    let number = |range: std::ops::Range<usize>| -> Option<i32> {
        std::str::from_utf8(&digits[range]).ok()?.parse().ok()
    };
    DateTime::new(
        i16::try_from(number(0..4)?).ok()?,
        i8::try_from(number(4..6)?).ok()?,
        i8::try_from(number(6..8)?).ok()?,
        i8::try_from(number(8..10)?).ok()?,
        i8::try_from(number(10..12)?).ok()?,
        i8::try_from(number(12..14)?).ok()?,
        0,
    )
    .ok()
}

/// A moment written as GnuCash's XML writes it: `2026-11-16 10:59:00 +0000`, or with
/// another offset. Returns the date as written and the moment in UTC.
pub(crate) fn written_time(text: &str) -> Option<(Date, Timestamp)> {
    let text = text.trim();
    let (local, offset_seconds) = match text.rsplit_once(' ') {
        Some((local, offset))
            if (offset.starts_with('+') || offset.starts_with('-'))
                && offset.len() == 5
                && offset[1..].bytes().all(|b| b.is_ascii_digit()) =>
        {
            let hours: i64 = offset[1..3].parse().ok()?;
            let minutes: i64 = offset[3..5].parse().ok()?;
            let seconds = hours * 3_600 + minutes * 60;
            (
                local,
                if offset.starts_with('-') {
                    -seconds
                } else {
                    seconds
                },
            )
        }
        _ => (text, 0),
    };
    let civil = civil(local)?;
    let as_if_utc = civil.to_zoned_datetime(TimeZone::UTC).ok()?.timestamp();
    let instant = Timestamp::from_second(as_if_utc.as_second() - offset_seconds).ok()?;
    Some((civil.date(), instant))
}

/// A moment as GnuCash's SQLite files store it: UTC, as `2026-11-16 10:59:00` or, in
/// older files, `20261116105900`.
pub(crate) fn stored_time(text: &str) -> Option<Timestamp> {
    civil(text)?
        .to_zoned_datetime(TimeZone::UTC)
        .ok()
        .map(|zoned| zoned.timestamp())
}

/// The calendar date GnuCash would show for a posting moment stored in UTC.
///
/// Since 2.6 GnuCash posts transactions at 10:59 UTC, a time chosen so that the date is
/// the same in nearly every time zone; that date is used as it is. Older entries hold the
/// local midnight of whoever entered them, so they are shown in the time zone where the person
/// is, as GnuCash itself would show them.
pub(crate) fn posting_date(moment: Timestamp, zone: &TimeZone) -> Date {
    let utc = moment.to_zoned_datetime(TimeZone::UTC);
    if (utc.hour(), utc.minute(), utc.second()) == (10, 59, 0) {
        utc.date()
    } else {
        moment.to_zoned_datetime(zone.clone()).date()
    }
}

/// A calendar date written `YYYY-MM-DD` or `YYYYMMDD`.
pub(crate) fn calendar_date(text: &str) -> Option<Date> {
    let text = text.trim();
    if text.len() == 8 && text.bytes().all(|b| b.is_ascii_digit()) {
        let year: i16 = text[0..4].parse().ok()?;
        let month: i8 = text[4..6].parse().ok()?;
        let day: i8 = text[6..8].parse().ok()?;
        return Date::new(year, month, day).ok();
    }
    text.get(..10)?.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rationals_read_and_convert_exactly_or_not_at_all() {
        let shop = Rational::parse("-5420/100").unwrap();
        assert_eq!(shop.places(), Some(1));
        assert_eq!(shop.to_minor(2), Some(-5420));
        assert_eq!(shop.to_minor(4), Some(-542_000));
        assert_eq!(shop.to_minor(0), None);

        let eighth = Rational::parse("1/8").unwrap();
        assert_eq!(eighth.places(), Some(3));
        assert_eq!(eighth.to_minor(3), Some(125));

        let third = Rational::parse("1/3").unwrap();
        assert_eq!(third.places(), None);
        assert_eq!(third.to_minor(12), None);

        assert_eq!(Rational::parse("0/1").unwrap().places(), Some(0));
        for bad in ["", "5", "5/0", "5/-2", "a/b", "1/2/3"] {
            assert_eq!(Rational::parse(bad), None, "{bad:?}");
        }
        assert_eq!(
            Rational {
                num: i64::MAX,
                den: 1
            }
            .to_minor(2),
            None
        );
    }

    #[test]
    fn a_difference_is_exact_however_large_its_figures_or_is_refused() {
        let figure = |text: &str| Rational::parse(text).unwrap();
        let minus = |one: &str, other: &str| figure(one).minus(figure(other));
        assert_eq!(minus("5420/100", "20/100"), Some(figure("54/1")));
        assert_eq!(minus("1/3", "1/2"), Some(figure("-1/6")));
        assert_eq!(minus("5420/100", "5420/100"), Some(Rational::ZERO));

        // Two figures with ten decimal places each multiply to more than 64 bits hold.
        assert_eq!(
            minus("20000000000/10000000000", "0/10000000000"),
            Some(figure("2/1"))
        );
        // The largest amounts a file can hold, in hundredths.
        assert_eq!(
            minus("9223372036854775807/100", "0/100"),
            Some(figure("9223372036854775807/100"))
        );
        assert_eq!(
            minus("9223372036854775807/100", "1/100"),
            Some(figure("4611686018427387903/50"))
        );
        assert_eq!(
            minus("-9223372036854775808/100", "-9223372036854775807/100"),
            Some(figure("-1/100"))
        );

        // What does not fit is refused, never cut short.
        for (one, other) in [
            ("9223372036854775807/1", "-1/1"),
            ("-9223372036854775808/1", "1/1"),
            ("1/9223372036854775807", "1/9223372036854775806"),
            (
                "-9223372036854775808/9223372036854775807",
                "9223372036854775807/9223372036854775807",
            ),
        ] {
            assert_eq!(minus(one, other), None, "{one} less {other}");
        }
    }

    #[test]
    fn a_fraction_of_thirty_two_needs_five_places() {
        assert_eq!(decimal_places(32), Some(5));
        assert_eq!(decimal_places(100), Some(2));
        assert_eq!(decimal_places(1), Some(0));
        assert_eq!(decimal_places(3), None);
        assert_eq!(decimal_places(0), None);
    }

    #[test]
    fn xml_times_keep_the_date_as_written_and_find_the_moment() {
        let (date, moment) = written_time("2004-01-01 00:00:00 -0500").unwrap();
        assert_eq!(date, Date::constant(2004, 1, 1));
        assert_eq!(moment.to_string(), "2004-01-01T05:00:00Z");

        let (date, moment) = written_time("2026-11-16 10:59:00 +0000").unwrap();
        assert_eq!(date, Date::constant(2026, 11, 16));
        assert_eq!(moment.to_string(), "2026-11-16T10:59:00Z");

        assert!(written_time("yesterday").is_none());
    }

    #[test]
    fn stored_times_read_both_of_gnucash_s_sqlite_layouts() {
        assert_eq!(
            stored_time("2026-11-16 10:59:00").unwrap().to_string(),
            "2026-11-16T10:59:00Z"
        );
        assert_eq!(
            stored_time("20261116105900").unwrap().to_string(),
            "2026-11-16T10:59:00Z"
        );
        assert!(stored_time("2026-11-16").is_none());
    }

    #[test]
    fn a_neutral_posting_time_keeps_its_date_in_any_time_zone() {
        let moment = stored_time("2026-11-16 10:59:00").unwrap();
        for zone in ["Pacific/Honolulu", "UTC", "Pacific/Kiritimati"] {
            let zone = TimeZone::get(zone).unwrap();
            assert_eq!(posting_date(moment, &zone), Date::constant(2026, 11, 16));
        }
    }

    #[test]
    fn an_older_posting_time_is_midnight_where_the_person_is() {
        for (midnight, zone) in [
            ("2009-03-02 05:00:00", "America/New_York"),
            ("2009-03-01 23:00:00", "Europe/Berlin"),
        ] {
            let zone = TimeZone::get(zone).unwrap();
            assert_eq!(
                posting_date(stored_time(midnight).unwrap(), &zone),
                Date::constant(2009, 3, 2)
            );
        }
    }

    #[test]
    fn calendar_dates_read_with_or_without_separators() {
        assert_eq!(
            calendar_date("20261116"),
            Some(Date::constant(2026, 11, 16))
        );
        assert_eq!(
            calendar_date("2026-11-16"),
            Some(Date::constant(2026, 11, 16))
        );
        assert_eq!(calendar_date("2026-02-30"), None);
    }
}
