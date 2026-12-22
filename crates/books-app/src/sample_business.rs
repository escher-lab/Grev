//! A made-up business beside the household of the spread sample, as `books sample --spread
//! --business` makes it: a small design and print studio, with its customers, its suppliers and
//! two employees.
//!
//! Each month the studio invoices its customers, and enters its suppliers' bills and its
//! employees' expense vouchers, some with lines paid by the company card. Most invoices are paid
//! in full, some in parts, some late and a few not at all. Some customers take the discount for
//! paying early, pay ahead or pay too much; what one customer's bank keeps of each payment is
//! written off, and so is most of a bad debt. Credit notes put mistakes right, and an invoice is
//! cancelled. Jobs gather costs that are charged on with a markup, quotes are accepted or
//! declined, one invoice repeats each month, and one customer pays in the other currency. Wages,
//! the company card, the tax and the owner's draws are paid from the business's account, whose
//! latest statement waits in the inbox with lines that pay open invoices.
//!
//! In America the studio charges an invented state's sales tax, and its city's on top; in
//! Germany it charges VAT from the German tax pack, and sends one customer XRechnung and another
//! Factur-X. Every name and figure is invented. Each document is drafted and issued in one step,
//! as the engine issues it, so the history holds no drafts; and the same seed always makes the
//! same book.

use std::collections::{BTreeMap, HashMap};
use std::path::Path;

use base64::Engine as _;
use books_business::{Exact, Terms, TermsKind, early_discount, line_amount, share_out};
use books_domain::recurrence::End;
use books_domain::{
    AccountId, AccountKind, AllocationId, Amount, CommodityId, Date, InvoiceId, InvoiceLineId,
    InvoiceSentId, JobId, MonthDay, PartyId, Price, PriceId, PriceSource, Rate, ReconcileState,
    ReconciliationId, Recurrence, Repeat, ScheduleId, SeriesId, Split, SplitId, TaxCodeId,
    TaxCodePartId, TaxRateId, TaxRateValueId, TermsId, Transaction, TransactionId, Weekend,
};
use books_store::{
    Address, AllocationRow, BusinessRow, InvoiceLineRow, InvoiceRow, InvoiceSentRow, JobRow,
    PartyRow, PriceRow, ReconciliationRow, ScheduleEntry, ScheduleRow, SeriesRow, StoreError,
    TaxCodeRow, TaxRateRow, TaxRateValueRow, TermsRow,
};
use jiff::civil::Weekday;
use jiff::{Timestamp, ToSpan};

use crate::accounts::AccountIndex;
use crate::api::{
    Command, ImportStatement, InstallTaxPack, InvoiceKind, InvoiceState, StatementFile,
    StatementReading,
};
use crate::app::{App, commands};
use crate::business::{
    DEFAULT_SERIES, IssuePlan, QuotePlan, Taken, Told, plain_contact, write_issue,
};
use crate::environment::{Environment, Identity, SystemEnvironment};
use crate::error::AppError;
use crate::sample::Random;
use crate::sample_spread::{SpreadSpec, first_day};

/// Where the made-up business is. It decides the book's currency, the tax the business
/// charges, the other currency one customer pays in, and the words on its documents.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Country {
    /// A studio in an invented American state, charging the state's sales tax and its city's.
    #[default]
    Us,
    /// A studio in an invented German town, charging VAT from the German tax pack.
    De,
}

impl Country {
    /// The country by its code: `us` or `de`.
    pub fn from_code(code: &str) -> Option<Country> {
        match code.trim().to_ascii_lowercase().as_str() {
            "us" => Some(Country::Us),
            "de" => Some(Country::De),
            _ => None,
        }
    }

    /// The book's own currency.
    pub(crate) const fn currency(self) -> &'static str {
        match self {
            Country::Us => "USD",
            Country::De => "EUR",
        }
    }

    /// The other currency: what the household's trips are paid in, and one customer pays in.
    pub(crate) const fn foreign(self) -> &'static str {
        match self {
            Country::Us => "EUR",
            Country::De => "USD",
        }
    }

    const fn foreign_bank(self) -> &'static str {
        match self {
            Country::Us => "Assets:Current:Business euro account",
            Country::De => "Assets:Current:Business dollar account",
        }
    }

    const fn foreign_receivable(self) -> &'static str {
        match self {
            Country::Us => "Assets:Accounts receivable in euros",
            Country::De => "Assets:Accounts receivable in dollars",
        }
    }

    /// Whether an account of the business's chart is kept in the other currency.
    pub(crate) fn in_foreign(self, path: &str) -> bool {
        path == self.foreign_bank() || path == self.foreign_receivable()
    }

    /// The country's code, as an address gives it.
    const fn code(self) -> &'static str {
        match self {
            Country::Us => "US",
            Country::De => "DE",
        }
    }

    /// Of words in English and German, the studio's own.
    const fn say(self, words: Words) -> &'static str {
        match self {
            Country::Us => words[0],
            Country::De => words[1],
        }
    }
}

/// The share of a business book's transactions the household makes, in hundredths: the
/// business makes the rest.
pub(crate) const HOUSEHOLD_SHARE: i64 = 42;

const BANK: &str = "Assets:Current:Business checking";
const SAVINGS: &str = "Assets:Current:Savings";
const RECEIVABLE: &str = "Assets:Accounts receivable";
const PAYABLE: &str = "Liabilities:Accounts payable";
const CARD: &str = "Liabilities:Credit cards:Company card";
const PAYROLL: &str = "Liabilities:Payroll taxes";
const OPENING: &str = "Equity:Opening balances";
const STATE_TAX: &str = "Liabilities:Sales tax payable:Westmark";
const CITY_TAX: &str = "Liabilities:Sales tax payable:Harbor Point";
const OUTPUT_VAT: &str = "Liabilities:Output VAT";
const INPUT_VAT: &str = "Assets:Input VAT";
const DESIGN: &str = "Income:Business:Design";
const PRINTING: &str = "Income:Business:Printing";
const CONSULTING: &str = "Income:Business:Consulting";
const WORKSHOPS: &str = "Income:Business:Workshops";
const WEBSITE: &str = "Income:Business:Website care";
const CHARGED_ON: &str = "Income:Business:Costs charged on";
const DISCOUNTS_RECEIVED: &str = "Income:Business:Discounts received";
const RENT: &str = "Expenses:Business:Rent";
const UTILITIES: &str = "Expenses:Business:Utilities";
const PHONE: &str = "Expenses:Business:Phone and internet";
const PRINT_COSTS: &str = "Expenses:Business:Printing costs";
const SUBCONTRACTORS: &str = "Expenses:Business:Subcontractors";
const COURIER: &str = "Expenses:Business:Courier";
const ACCOUNTING: &str = "Expenses:Business:Accounting";
const EQUIPMENT: &str = "Expenses:Business:Equipment";
const INSURANCE: &str = "Expenses:Business:Insurance";
const ADVERTISING: &str = "Expenses:Business:Advertising";
const WAGES: &str = "Expenses:Business:Wages";
const BANK_CHARGES: &str = "Expenses:Business:Bank charges";
const DISCOUNTS_ALLOWED: &str = "Expenses:Business:Discounts allowed";
const WRITTEN_OFF: &str = "Expenses:Business:Written off";
const ROUNDING: &str = "Expenses:Business:Rounding";
const OFFICE: &str = "Expenses:Business:Office supplies";
const SOFTWARE: &str = "Expenses:Business:Software";
const TRAVEL: &str = "Expenses:Business:Business travel";
const MEALS: &str = "Expenses:Business:Business meals";

/// What the business adds to the household's chart: each account's path, kind, and whether it
/// is a placeholder. Two are kept in the other currency, and the American studio keeps each
/// jurisdiction's sales tax apart; the German one's VAT accounts come with its tax pack.
pub(crate) fn business_chart(country: Country) -> Vec<(&'static str, AccountKind, bool)> {
    use AccountKind::{Asset, Expense, Income, Liability};
    let mut chart = vec![
        (country.foreign_bank(), Asset, false),
        (RECEIVABLE, Asset, false),
        (country.foreign_receivable(), Asset, false),
        (PAYABLE, Liability, false),
        (CARD, Liability, false),
        (PAYROLL, Liability, false),
    ];
    if country == Country::Us {
        chart.extend([
            ("Liabilities:Sales tax payable", Liability, true),
            (STATE_TAX, Liability, false),
            (CITY_TAX, Liability, false),
        ]);
    }
    chart.push(("Income:Business", Income, true));
    for path in [
        DESIGN,
        PRINTING,
        CONSULTING,
        WORKSHOPS,
        WEBSITE,
        CHARGED_ON,
        DISCOUNTS_RECEIVED,
    ] {
        chart.push((path, Income, false));
    }
    for path in [
        RENT,
        UTILITIES,
        PHONE,
        PRINT_COSTS,
        SUBCONTRACTORS,
        COURIER,
        ACCOUNTING,
        EQUIPMENT,
        INSURANCE,
        ADVERTISING,
        WAGES,
        BANK_CHARGES,
        DISCOUNTS_ALLOWED,
        WRITTEN_OFF,
        ROUNDING,
    ] {
        chart.push((path, Expense, false));
    }
    chart
}

/// What an account of the household's chart is called: the last part of its path. A German
/// household pays taxes of its own, and its account in the other currency holds dollars.
pub(crate) fn shown_name<'a>(path: &str, business: Option<Country>, name: &'a str) -> &'a str {
    if business != Some(Country::De) {
        return name;
    }
    match path {
        "Assets:Current:Euro account" => "Dollar account",
        "Expenses:Taxes:Federal" => "Income tax",
        "Expenses:Taxes:State" => "Social insurance",
        _ => name,
    }
}

/// Words in English and in German: the American studio's, then the German one's.
type Words = [&'static str; 2];

/// An invented rate of sales tax: its code, its name, the account it is owed to, and each year
/// and month it changed with its value in hundredths of a percent.
type MadeRate = (
    &'static str,
    &'static str,
    &'static str,
    [(i16, i8, i64); 2],
);

/// Something the studio sells.
struct Service {
    /// Where it is income.
    account: &'static str,
    words: Words,
    unit: Words,
    /// Its price's range, in cents.
    price: (i64, i64),
    /// How many are usual.
    many: (i64, i64),
    /// Whether half of one is sold, as an hour and a half is.
    halves: bool,
    /// Whether German VAT charges the reduced rate on it.
    reduced: bool,
}

const SERVICES: &[Service] = &[
    Service {
        account: DESIGN,
        words: ["Logo and identity design", "Logo- und Markengestaltung"],
        unit: ["hour", "Std."],
        price: (9_500, 12_500),
        many: (2, 16),
        halves: true,
        reduced: false,
    },
    Service {
        account: DESIGN,
        words: ["Brochure layout", "Gestaltung einer Broschüre"],
        unit: ["page", "Seite"],
        price: (6_500, 9_500),
        many: (2, 12),
        halves: false,
        reduced: false,
    },
    Service {
        account: DESIGN,
        words: ["Photo retouching", "Bildbearbeitung"],
        unit: ["image", "Bild"],
        price: (1_500, 3_500),
        many: (3, 20),
        halves: false,
        reduced: false,
    },
    Service {
        account: DESIGN,
        words: ["Packaging design", "Verpackungsgestaltung"],
        unit: ["hour", "Std."],
        price: (9_500, 12_500),
        many: (4, 20),
        halves: true,
        reduced: false,
    },
    Service {
        account: PRINTING,
        words: ["Poster printing", "Plakatdruck"],
        unit: ["piece", "Stück"],
        price: (120, 450),
        many: (25, 200),
        halves: false,
        reduced: false,
    },
    Service {
        account: PRINTING,
        words: ["Business cards", "Visitenkarten"],
        unit: ["box", "Packung"],
        price: (2_800, 4_500),
        many: (1, 6),
        halves: false,
        reduced: false,
    },
    Service {
        account: PRINTING,
        words: ["Booklet printing", "Druck von Heften"],
        unit: ["copy", "Exemplar"],
        price: (220, 650),
        many: (50, 300),
        halves: false,
        reduced: true,
    },
    Service {
        account: CONSULTING,
        words: ["Brand consulting", "Markenberatung"],
        unit: ["hour", "Std."],
        price: (12_000, 16_000),
        many: (1, 8),
        halves: true,
        reduced: false,
    },
    Service {
        account: WORKSHOPS,
        words: ["Brand workshop", "Marken-Workshop"],
        unit: ["day", "Tag"],
        price: (120_000, 180_000),
        many: (1, 1),
        halves: false,
        reduced: false,
    },
    Service {
        account: WEBSITE,
        words: ["Website updates", "Website-Pflege"],
        unit: ["hour", "Std."],
        price: (8_500, 11_000),
        many: (1, 6),
        halves: true,
        reduced: false,
    },
];

/// What the repeating invoice charges each month: its words, its unit, and its price in cents
/// in each country.
const CARE: (Words, Words, [i64; 2]) = (
    ["Website care, monthly", "Website-Betreuung, monatlich"],
    ["month", "Monat"],
    [45_000, 39_000],
);

/// How a supplier's goods are taxed: in America whether sales tax is charged on them, in
/// Germany at which rate, or whether the studio owes the VAT itself.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Taxed {
    No,
    Standard,
    Reduced,
    /// Bought from another country of the EU: the buyer owes the VAT.
    Reverse,
}

/// When a supplier bills.
#[derive(Clone, Copy, PartialEq, Eq)]
enum When {
    /// Each month, on a day.
    Monthly(i8),
    /// In the first month of each quarter, on a day.
    Quarterly(i8),
    /// Once a year, in a month.
    Yearly(i8),
    /// Now and then: how often, against the others that bill now and then.
    Often(u64),
}

/// A kind of supplier the studio buys from.
struct Seller {
    names: Words,
    account: &'static str,
    words: Words,
    unit: Words,
    /// The price's range, in cents.
    price: (i64, i64),
    many: (i64, i64),
    when: When,
    /// How its goods are taxed in America, and in Germany.
    taxed: [Taxed; 2],
    /// Its bills are paid by the company card when they come.
    card: bool,
    /// Its work is often charged on to a customer's job.
    charged_on: bool,
}

const SELLERS: &[Seller] = &[
    Seller {
        names: ["Harbor Point Properties", "Hafen Immobilien"],
        account: RENT,
        words: ["Studio rent", "Miete Atelier"],
        unit: ["month", "Monat"],
        price: (240_000, 240_000),
        many: (1, 1),
        when: When::Monthly(1),
        taxed: [Taxed::No, Taxed::Standard],
        card: false,
        charged_on: false,
    },
    Seller {
        names: ["Coastline Power and Light", "Stadtwerke Hafenstadt"],
        account: UTILITIES,
        words: ["Electricity", "Strom"],
        unit: ["", ""],
        price: (9_000, 26_000),
        many: (1, 1),
        when: When::Monthly(6),
        taxed: [Taxed::No, Taxed::Standard],
        card: false,
        charged_on: false,
    },
    Seller {
        names: ["Signal Telecom", "Nordnetz Telekom"],
        account: PHONE,
        words: ["Phone and internet", "Telefon und Internet"],
        unit: ["month", "Monat"],
        price: (11_900, 14_900),
        many: (1, 1),
        when: When::Monthly(11),
        taxed: [Taxed::Standard, Taxed::Standard],
        card: false,
        charged_on: false,
    },
    Seller {
        names: ["Pixel Forge Software", "Pixelwerk Software Ltd."],
        account: SOFTWARE,
        words: ["Design software subscription", "Software-Abonnement"],
        unit: ["month", "Monat"],
        price: (5_499, 5_499),
        many: (1, 1),
        when: When::Monthly(3),
        taxed: [Taxed::Standard, Taxed::Reverse],
        card: true,
        charged_on: false,
    },
    Seller {
        names: ["Ledger and Lane Accountants", "Steuerkanzlei Behrens"],
        account: ACCOUNTING,
        words: ["Bookkeeping and payroll", "Buchhaltung und Lohnabrechnung"],
        unit: ["quarter", "Quartal"],
        price: (85_000, 120_000),
        many: (1, 1),
        when: When::Quarterly(15),
        taxed: [Taxed::No, Taxed::Standard],
        card: false,
        charged_on: false,
    },
    Seller {
        names: ["Seaside Insurance Agency", "Hafenstadt Versicherungsdienst"],
        account: INSURANCE,
        words: ["Business insurance", "Betriebshaftpflicht"],
        unit: ["year", "Jahr"],
        price: (145_000, 145_000),
        many: (1, 1),
        when: When::Yearly(2),
        taxed: [Taxed::No, Taxed::No],
        card: false,
        charged_on: false,
    },
    Seller {
        names: ["Inkwell Print Supply", "Druckhaus Möwe"],
        account: PRINT_COSTS,
        words: ["Paper and ink", "Papier und Druckfarbe"],
        unit: ["", ""],
        price: (12_000, 95_000),
        many: (1, 1),
        when: When::Often(22),
        taxed: [Taxed::Standard, Taxed::Standard],
        card: false,
        charged_on: true,
    },
    Seller {
        names: ["Northwind Freelance Collective", "Freie Illustration Nord"],
        account: SUBCONTRACTORS,
        words: ["Illustration", "Illustration"],
        unit: ["hour", "Std."],
        price: (6_000, 8_500),
        many: (4, 30),
        when: When::Often(12),
        taxed: [Taxed::No, Taxed::Standard],
        card: false,
        charged_on: true,
    },
    Seller {
        names: ["Swift Courier", "Blitzkurier Hafenstadt"],
        account: COURIER,
        words: ["Courier delivery", "Kurierfahrt"],
        unit: ["", ""],
        price: (1_800, 6_500),
        many: (1, 1),
        when: When::Often(14),
        taxed: [Taxed::No, Taxed::Standard],
        card: false,
        charged_on: true,
    },
    Seller {
        names: ["Paper Trail Stationers", "Papeterie am Markt"],
        account: OFFICE,
        words: ["Office supplies", "Büromaterial"],
        unit: ["", ""],
        price: (2_500, 18_000),
        many: (1, 1),
        when: When::Often(16),
        taxed: [Taxed::Standard, Taxed::Standard],
        card: false,
        charged_on: false,
    },
    Seller {
        names: ["Dockside Books", "Fachbuchhandlung Lotse"],
        account: OFFICE,
        words: ["Reference books", "Fachbücher"],
        unit: ["", ""],
        price: (2_000, 9_000),
        many: (1, 1),
        when: When::Often(4),
        taxed: [Taxed::Standard, Taxed::Reduced],
        card: false,
        charged_on: false,
    },
    Seller {
        names: ["Brightline Equipment", "Lichtblick Technik"],
        account: EQUIPMENT,
        words: ["Monitor and accessories", "Monitor und Zubehör"],
        unit: ["", ""],
        price: (25_000, 180_000),
        many: (1, 1),
        when: When::Often(3),
        taxed: [Taxed::Standard, Taxed::Standard],
        card: false,
        charged_on: false,
    },
    Seller {
        names: ["Harbor Gazette", "Hafenstädter Anzeiger"],
        account: ADVERTISING,
        words: ["Advertisement", "Anzeige"],
        unit: ["", ""],
        price: (15_000, 60_000),
        many: (1, 1),
        when: When::Often(5),
        taxed: [Taxed::No, Taxed::Standard],
        card: false,
        charged_on: false,
    },
];

/// What an employee spends and claims back: where it is a cost, its words, its range in cents,
/// and in Germany whether VAT is at the reduced rate.
const CLAIMS: &[(&str, Words, (i64, i64), bool)] = &[
    (
        TRAVEL,
        ["Train tickets", "Bahnfahrkarten"],
        (2_400, 18_000),
        true,
    ),
    (TRAVEL, ["Taxi", "Taxi"], (1_200, 4_500), true),
    (TRAVEL, ["Hotel", "Hotel"], (9_000, 24_000), true),
    (MEALS, ["Client lunch", "Bewirtung"], (2_500, 12_000), false),
    (OFFICE, ["Stationery", "Schreibwaren"], (800, 4_500), false),
];

/// Places and kinds of business the customers' invented names are made from.
const CUSTOMER_PLACES: [&[&str]; 2] = [
    &[
        "Bluewater",
        "Cedar Lane",
        "Copperleaf",
        "Driftwood",
        "Elm Street",
        "Foxglove",
        "Granite Hill",
        "Harborview",
        "Ironbridge",
        "Juniper",
        "Kestrel",
        "Lighthouse",
        "Maplewood",
        "Northgate",
        "Oakridge",
        "Pinecone",
        "Quayside",
        "Riverbend",
        "Saltmarsh",
        "Tidewater",
        "Upland",
        "Valley Road",
        "Willowbrook",
        "Yarrow",
    ],
    &[
        "Seeblick",
        "Hafenkante",
        "Lindenhof",
        "Bergquell",
        "Rosengarten",
        "Eichenhain",
        "Mühlbach",
        "Sonnenhang",
        "Waldrand",
        "Kranich",
        "Möwe",
        "Leuchtturm",
        "Ankerplatz",
        "Fährhaus",
        "Deichblick",
        "Brückenhof",
        "Am Markt",
        "Altstadt",
        "Kornfeld",
        "Birkenweg",
        "Kastanienallee",
        "Uferweg",
        "Nordstern",
        "Lotsenhaus",
    ],
];
const CUSTOMER_KINDS: [&[&str]; 2] = [
    &[
        "Bakery",
        "Books",
        "Dental",
        "Fitness",
        "Florist",
        "Gallery",
        "Hardware",
        "Bistro",
        "Law Office",
        "Realty",
        "Brewing",
        "Clinic",
        "Outfitters",
        "Photo Studio",
        "Marina",
        "Coffee",
        "Garden Center",
        "Theater",
        "Music School",
        "Cycles",
    ],
    &[
        "Bäckerei",
        "Buchhandlung",
        "Zahnarztpraxis",
        "Fitnessstudio",
        "Blumenhaus",
        "Galerie",
        "Eisenwaren",
        "Bistro",
        "Kanzlei",
        "Immobilien",
        "Brauerei",
        "Praxis",
        "Outdoor",
        "Fotostudio",
        "Bootsverleih",
        "Kaffeerösterei",
        "Gärtnerei",
        "Theater",
        "Musikschule",
        "Radhaus",
    ],
];
/// The parts suppliers' invented names are made from.
const SUPPLIER_FIRST: [&[&str]; 2] = [
    &[
        "Atlas",
        "Beacon",
        "Compass",
        "Delta",
        "Evergreen",
        "Frontier",
        "Gateway",
        "Horizon",
        "Keystone",
        "Landmark",
        "Meridian",
        "Pioneer",
        "Summit",
        "Trident",
        "Vantage",
        "Anchor",
        "Bayside",
        "Clearwater",
    ],
    &[
        "Nord", "Hanse", "Küsten", "Elb", "Förde", "Deich", "Marsch", "Geest", "Watt", "Leucht",
        "Anker", "Kompass", "Lotsen", "Möwen", "Brücken", "Kran", "Hafen", "Mühlen",
    ],
];
const SUPPLIER_LAST: [&[&str]; 2] = [
    &[
        " Supply",
        " Services",
        " Traders",
        " Wholesale",
        " Logistics",
        " Paper Company",
        " Media",
        " Imaging",
        " Systems",
        " Packaging",
    ],
    &[
        "handel GmbH",
        "service GmbH",
        "papier GmbH",
        "druck GmbH",
        "logistik GmbH",
        "technik GmbH",
        "medien GmbH",
        "vertrieb GmbH",
        "werk GmbH",
        "bedarf GmbH",
    ],
];
const JOB_NAMES: [&[&str]; 2] = [
    &[
        "Spring catalogue",
        "Shopfront signs",
        "Annual report",
        "Website relaunch",
        "Menu redesign",
        "Trade fair stand",
        "Product packaging",
        "Anniversary campaign",
        "Wayfinding signs",
        "Season brochure",
    ],
    &[
        "Frühjahrskatalog",
        "Ladenschild",
        "Jahresbericht",
        "Website-Relaunch",
        "Neue Speisekarte",
        "Messestand",
        "Produktverpackung",
        "Jubiläumskampagne",
        "Leitsystem",
        "Saisonbroschüre",
    ],
];

/// How a customer pays.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Habit {
    /// In full, within a few days of the due date.
    Prompt,
    /// In full, weeks or months late.
    Slow,
    /// In two parts.
    InParts,
    /// Everything that fell due in a month, in one payment in the middle of the next.
    Monthly,
    /// In full, early enough to take the discount its terms give.
    Early,
}

/// Who a document is with, by place among the studio's contacts of each kind.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Who {
    Customer(usize),
    Supplier(usize),
    Employee(usize),
}

struct Customer {
    party: PartyRow,
    habit: Habit,
    /// How often it buys, against the others.
    weight: u64,
    /// What it buys, by place in [`SERVICES`].
    buys: Vec<usize>,
    /// The code its sales are taxed under, and the one for what has the reduced rate.
    tax: Option<TaxCodeId>,
    reduced: Option<TaxCodeId>,
    /// Whether it pays in the other currency.
    foreign: bool,
    /// What its bank keeps of each payment, in cents: written off.
    kept_by_bank: i64,
}

struct Supplier {
    party: PartyRow,
    /// What it sells, by place in [`SELLERS`].
    sells: usize,
    tax: Option<TaxCodeId>,
    /// Whether it is paid late, as a habit.
    late: bool,
}

struct Employee {
    party: PartyRow,
    /// Pay each month before tax, in cents.
    gross: i64,
}

struct Job {
    row: JobRow,
    customer: usize,
    start: Date,
    end: Date,
}

/// A document as planned, before it is issued: its draft and lines, and what is written beside
/// it.
struct Draft {
    invoice: InvoiceRow,
    lines: Vec<InvoiceLineRow>,
    who: Who,
    /// For a quote, the customer's answer.
    answer: Option<InvoiceState>,
    /// Whether it was sent, and so marked.
    sent: bool,
    /// For an invoice, the day the customer paid part of it ahead.
    deposit: Option<Date>,
    /// For a template, the schedule it repeats on, written before it; for an invoice it made,
    /// that schedule as it stands once the invoice is made.
    schedule: Option<ScheduleRow>,
}

/// A credit planned against a document issued earlier.
struct CreditPlan {
    date: Date,
    credits: InvoiceId,
    /// How much of the credited document's first line it takes back, in hundredths; `None` to
    /// cancel an invoice, crediting the whole of it.
    share: Option<i64>,
}

/// A document once issued, as payments see it.
struct Posted {
    kind: InvoiceKind,
    who: Who,
    party: PartyId,
    date: Date,
    due: Date,
    txn: TransactionId,
    account: AccountId,
    /// What is still owed on it, as a positive figure in its currency.
    open: i64,
    number: String,
    their_number: String,
    terms: Option<TermsId>,
    /// The tax on it a discount for paying early lowers: each tax account, and its tax.
    lowered: Vec<(AccountId, i64)>,
    /// Its total, without its sign.
    gross: i64,
    deposit: Option<Date>,
}

/// A payment received or made.
struct Payment {
    date: Date,
    who: Who,
    party: PartyId,
    received: bool,
    money: AccountId,
    owed: AccountId,
    /// What it settles: each item by its place among those posted, how much, and how much of
    /// that is a discount.
    shares: Vec<(usize, i64, i64)>,
    /// What it pays beyond what it settles, left on account.
    extra: i64,
    write_off: i64,
}

impl Payment {
    /// The money that moved.
    fn paid(&self) -> i64 {
        let settled: i64 = self.shares.iter().map(|(_, amount, _)| amount).sum();
        let discounts: i64 = self.shares.iter().map(|(_, _, discount)| discount).sum();
        settled - discounts - self.write_off + self.extra
    }
}

/// What a payment left on account and is set against later: the payment, by its place among
/// the payments, the item, and how much.
struct Later {
    payment: usize,
    item: usize,
    amount: i64,
}

/// A line of the business account's latest statement.
struct Line {
    date: Date,
    amount: i64,
    payee: String,
    memo: String,
}

/// Everything the business is set up with, before its first document.
struct Setup {
    business: BusinessRow,
    terms: Vec<TermsRow>,
    series: Vec<SeriesRow>,
    rates: Vec<TaxRateRow>,
    values: Vec<TaxRateValueRow>,
    codes: Vec<TaxCodeRow>,
    prices: Vec<PriceRow>,
}

/// The studio as it is planned.
struct Studio<'a> {
    environment: &'a dyn Environment,
    random: Random,
    country: Country,
    ids: HashMap<&'static str, AccountId>,
    home: CommodityId,
    foreign: CommodityId,
    first: Date,
    until: Date,
    /// Payments into the business account from this day on are on its latest statement, not
    /// yet in the book.
    statement_from: Date,
    /// Money accounts are reconciled before this day.
    reconciled_before: Date,
    /// The book's own currency's worth of one unit of the other, as a fraction of 10,000, for
    /// each day from a week before the first.
    rates: Vec<i64>,
    transactions: i64,
    terms: Vec<TermsRow>,
    codes: Vec<TaxCodeRow>,
    customers: Vec<Customer>,
    suppliers: Vec<Supplier>,
    employees: Vec<Employee>,
    jobs: Vec<Job>,
    credits: Vec<CreditPlan>,
}

/// A day at a time of day, in UTC.
fn at(date: Date, hour: i8, minute: i8) -> Timestamp {
    jiff::tz::TimeZone::UTC
        .to_timestamp(date.at(hour, minute, 0, 0))
        .unwrap_or(Timestamp::UNIX_EPOCH)
}

fn plus(date: Date, days: i64) -> Date {
    date.checked_add(days.days()).unwrap_or(date)
}

/// The day, or the Monday after it where it falls at a weekend.
fn working(date: Date) -> Date {
    match date.weekday() {
        Weekday::Saturday => plus(date, 2),
        Weekday::Sunday => plus(date, 1),
        _ => date,
    }
}

/// The day, or the Friday before it where it falls at a weekend.
fn working_before(date: Date) -> Date {
    match date.weekday() {
        Weekday::Saturday => plus(date, -1),
        Weekday::Sunday => plus(date, -2),
        _ => date,
    }
}

/// A day of a month, or its last where the month is shorter.
fn day_of(month: Date, day: i8) -> Date {
    let last = month.last_of_month();
    Date::new(month.year(), month.month(), day.min(last.day())).unwrap_or(last)
}

/// The two check digits ISO 7064's MOD 97-10 gives a text of digits and capital letters, as an
/// IBAN and a Leitweg-ID carry them.
fn check_digits(text: &str) -> u32 {
    let mut rest = 0_u32;
    for character in text.chars().chain("00".chars()) {
        let value = character.to_digit(36).unwrap_or(0);
        if value >= 10 {
            rest = (rest * 100 + value) % 97;
        } else {
            rest = (rest * 10 + value) % 97;
        }
    }
    98 - rest
}

/// An IBAN, its check digits worked out.
fn iban(country: &str, bban: &str) -> String {
    let check = check_digits(&format!("{bban}{country}"));
    format!("{country}{check:02}{bban}")
}

fn cents(amount: i64) -> Exact {
    Exact::new(amount, 100).unwrap_or(Exact::ZERO)
}

fn exact_of(value: Exact) -> (i64, i64) {
    (value.numerator(), value.denominator())
}

impl<'a> Studio<'a> {
    fn id(&self, path: &str) -> AccountId {
        self.ids[path]
    }

    fn new_uuid(&self) -> uuid::Uuid {
        self.environment.new_uuid()
    }

    /// A pick from `0..bound`.
    fn pick(&mut self, bound: usize) -> usize {
        usize::try_from(self.random.below(bound as u64)).unwrap_or(0)
    }

    fn chance(&mut self, in_a_thousand: u64) -> bool {
        self.random.below(1_000) < in_a_thousand
    }

    /// A working day between two days, both included.
    fn day_between(&mut self, from: Date, to: Date) -> Date {
        let span = i64::from((to - from).get_days().max(0));
        let day = plus(from, self.random.between(0, span));
        let moved = match day.weekday() {
            Weekday::Saturday => plus(day, -1),
            Weekday::Sunday => plus(day, 1),
            _ => day,
        };
        if moved < from || moved > to {
            day
        } else {
            moved
        }
    }

    /// Each month of the book, by its first day.
    fn months(&self) -> Vec<Date> {
        let mut months = Vec::new();
        let mut month = self.first.first_of_month();
        while month <= self.until {
            months.push(month);
            match month.checked_add(1.month()) {
                Ok(next) => month = next,
                Err(_) => break,
            }
        }
        months
    }

    /// The days of a month the book covers.
    fn covered(&self, month: Date) -> (Date, Date) {
        (month.max(self.first), month.last_of_month().min(self.until))
    }

    /// `total` shared out among the months, by the days of each the book covers, and more in
    /// later months, as a business grows.
    fn quotas(&self, total: i64) -> Vec<i64> {
        let months = self.months();
        let count = i64::try_from(months.len()).unwrap_or(1).max(1);
        let weights: Vec<i64> = months
            .iter()
            .enumerate()
            .map(|(place, month)| {
                let (from, to) = self.covered(*month);
                let days = i64::from((to - from).get_days()) + 1;
                let place = i64::try_from(place).unwrap_or(0);
                days * (100 + 60 * place / count)
            })
            .collect();
        let sum: i64 = weights.iter().sum::<i64>().max(1);
        let mut carried = 0_i64;
        weights
            .iter()
            .map(|weight| {
                carried += total * weight;
                let now = carried / sum;
                carried -= now * sum;
                now
            })
            .collect()
    }

    fn rate_on(&self, date: Date) -> i64 {
        let start = plus(self.first, -7);
        let offset = usize::try_from((date - start).get_days().max(0)).unwrap_or(0);
        self.rates
            .get(offset)
            .or(self.rates.last())
            .copied()
            .unwrap_or(10_000)
    }

    fn code_named(&self, code: &str) -> Option<TaxCodeId> {
        self.codes
            .iter()
            .find(|row| row.code == code)
            .map(|row| row.id)
    }

    fn terms_named(&self, name: &str) -> Option<TermsId> {
        self.terms
            .iter()
            .find(|row| row.name == name)
            .map(|row| row.id)
    }

    fn terms_of(&self, id: TermsId) -> Option<Terms> {
        self.terms.iter().find(|row| row.id == id).map(|row| Terms {
            kind: TermsKind::from_code(&row.kind).unwrap_or(TermsKind::Days),
            due: row.due,
            cutoff: row.cutoff,
            discount_days: row.discount_days,
            discount: row.discount,
        })
    }

    fn party(&self, who: Who) -> &PartyRow {
        match who {
            Who::Customer(place) => &self.customers[place].party,
            Who::Supplier(place) => &self.suppliers[place].party,
            Who::Employee(place) => &self.employees[place].party,
        }
    }

    // --- Setting up ---------------------------------------------------------------------------

    /// The business, its terms, series and tax, and the prices of the other currency.
    fn setup(&mut self, prices_kept: bool) -> Result<Setup, AppError> {
        let de = self.country == Country::De;
        let terms_named: [(Words, i32, i32, i64); 4] = [
            (["Net 30", "30 Tage netto"], 30, 0, 0),
            (["Net 14", "14 Tage netto"], 14, 0, 0),
            (
                [
                    "2% 10, net 30",
                    "2 % Skonto innerhalb 10 Tagen, 30 Tage netto",
                ],
                30,
                10,
                2,
            ),
            (["Due on receipt", "Sofort fällig"], 0, 0, 0),
        ];
        let mut terms = Vec::new();
        for (names, due, discount_days, discount) in terms_named {
            terms.push(TermsRow {
                id: TermsId::from_uuid(self.new_uuid()),
                name: self.country.say(names).to_owned(),
                kind: TermsKind::Days.code().to_owned(),
                due,
                cutoff: 0,
                discount_days,
                discount: Rate::new(discount, 100)?,
                active: true,
            });
        }
        self.terms = terms.clone();

        let series = DEFAULT_SERIES
            .iter()
            .map(|(kind, name, pattern, yearly)| SeriesRow {
                id: SeriesId::from_uuid(self.new_uuid()),
                kind: (*kind).to_owned(),
                name: (*name).to_owned(),
                pattern: (*pattern).to_owned(),
                yearly: *yearly,
                first: 1,
                active: true,
            })
            .collect();

        // America's tax is invented: a state's, and its harbour city's on top.
        let (mut rates, mut values, mut codes) = (Vec::new(), Vec::new(), Vec::new());
        if !de {
            let source = "Made up for the sample book";
            let made: [MadeRate; 2] = [
                (
                    "WM",
                    "Westmark",
                    STATE_TAX,
                    [(2000, 1, 550), (2023, 7, 600)],
                ),
                (
                    "HP",
                    "Harbor Point",
                    CITY_TAX,
                    [(2000, 1, 200), (2025, 1, 225)],
                ),
            ];
            for (code, name, account, changes) in made {
                let id = TaxRateId::from_uuid(self.new_uuid());
                rates.push(TaxRateRow {
                    id,
                    code: code.to_owned(),
                    name: name.to_owned(),
                    pack: String::new(),
                    sales_account: Some(self.id(account)),
                    purchases_account: None,
                    active: true,
                });
                for (year, month, hundredths) in changes {
                    values.push(TaxRateValueRow {
                        id: TaxRateValueId::from_uuid(self.new_uuid()),
                        rate: id,
                        from: Date::new(year, month, 1).unwrap_or(self.first),
                        value: Rate::new(hundredths, 10_000)?,
                        source: source.to_owned(),
                    });
                }
            }
            let state = rates[0].id;
            let city = rates[1].id;
            for (code, name, parts) in [
                ("WM", "Westmark sales tax", vec![state]),
                (
                    "WM-HP",
                    "Westmark and Harbor Point sales tax",
                    vec![state, city],
                ),
            ] {
                codes.push(TaxCodeRow {
                    id: TaxCodeId::from_uuid(self.new_uuid()),
                    code: code.to_owned(),
                    name: name.to_owned(),
                    pack: String::new(),
                    sales: true,
                    purchases: true,
                    recoverable: false,
                    self_assessed: false,
                    // Sales tax has no VAT category: the documents call it sales tax.
                    category: String::new(),
                    exemption_code: String::new(),
                    exemption_reason: String::new(),
                    discount_lowers: false,
                    notes: "{}".to_owned(),
                    active: true,
                    parts: parts
                        .into_iter()
                        .map(|rate| (TaxCodePartId::from_uuid(self.new_uuid()), rate))
                        .collect(),
                });
            }
            self.codes = codes.clone();
        }

        let business = if de {
            BusinessRow {
                name: "Hafenlicht Gestaltung".to_owned(),
                address: Address {
                    lines: "Kaistraße 12".to_owned(),
                    postcode: "00999".to_owned(),
                    city: "Hafenstadt".to_owned(),
                    region: String::new(),
                    country: "DE".to_owned(),
                },
                contact: "Mara Feldhaus".to_owned(),
                email: "post@hafenlicht.example".to_owned(),
                phone: "0000 4471 20".to_owned(),
                website: "hafenlicht.example".to_owned(),
                vat_id: "DE999999999".to_owned(),
                tax_number: "000/815/47110".to_owned(),
                registration: String::new(),
                sales_tax_permit: String::new(),
                small_business: false,
                iban: iban("DE", "000000000004471200"),
                bic: "HAFEDEX1XXX".to_owned(),
                payment_words: "Bitte überweisen Sie den Betrag unter Angabe der Rechnungsnummer."
                    .to_owned(),
                logo: None,
                language: "de".to_owned(),
                ..self.business_accounts()
            }
        } else {
            BusinessRow {
                name: "Harbor Point Design Co.".to_owned(),
                address: Address {
                    lines: "41 Wharf Street\nSuite 2".to_owned(),
                    postcode: "00417".to_owned(),
                    city: "Harbor Point".to_owned(),
                    region: "WM".to_owned(),
                    country: "US".to_owned(),
                },
                contact: "Morgan Hale".to_owned(),
                email: "studio@harborpoint.example".to_owned(),
                phone: "555-0142".to_owned(),
                website: "harborpoint.example".to_owned(),
                vat_id: String::new(),
                tax_number: "00-4172093".to_owned(),
                registration: String::new(),
                sales_tax_permit: "WM-ST-204817".to_owned(),
                small_business: false,
                iban: String::new(),
                bic: String::new(),
                payment_words: "Please pay by bank transfer, or by check made out to Harbor \
                                Point Design Co., quoting the invoice number."
                    .to_owned(),
                logo: None,
                language: "en".to_owned(),
                ..self.business_accounts()
            }
        };

        // A week of the other currency's worth before the first day, and each day after.
        let days =
            usize::try_from((self.until - plus(self.first, -7)).get_days().max(0)).unwrap_or(0) + 1;
        let mut rate = if de { 9_200 } else { 10_800 };
        let mut walk = Vec::with_capacity(days);
        for _ in 0..days {
            walk.push(rate);
            rate = (rate + rate * self.random.between(-25, 25) / 10_000).clamp(7_000, 14_000);
        }
        self.rates = walk;
        let mut prices = Vec::new();
        if !prices_kept {
            let start = plus(self.first, -7);
            for (offset, rate) in self.rates.iter().enumerate() {
                let date = plus(start, i64::try_from(offset).unwrap_or(0));
                if date.weekday() != Weekday::Monday && offset != 0 {
                    continue;
                }
                prices.push(PriceRow {
                    id: PriceId::from_uuid(self.environment.new_uuid()),
                    commodity: self.foreign,
                    currency: self.home,
                    date,
                    price: Price::new(*rate, 10_000)?,
                    source: PriceSource::Ecb,
                });
            }
        }
        Ok(Setup {
            business: BusinessRow {
                terms: self.terms_named(self.country.say(["Net 30", "30 Tage netto"])),
                ..business
            },
            terms,
            series,
            rates,
            values,
            codes,
            prices,
        })
    }

    fn business_accounts(&self) -> BusinessRow {
        BusinessRow {
            charge_account: Some(self.id(CHARGED_ON)),
            discount_allowed_account: Some(self.id(DISCOUNTS_ALLOWED)),
            discount_received_account: Some(self.id(DISCOUNTS_RECEIVED)),
            write_off_account: Some(self.id(WRITTEN_OFF)),
            rounding_account: Some(self.id(ROUNDING)),
            ..BusinessRow::default()
        }
    }

    /// The customers, suppliers and employees, and the customers' jobs.
    fn contacts(&mut self, invoices: i64, bills: i64) {
        let de = self.country == Country::De;
        let language = if de { "de" } else { "en" };
        let net_30 = self.terms_named(self.country.say(["Net 30", "30 Tage netto"]));
        let net_14 = self.terms_named(self.country.say(["Net 14", "14 Tage netto"]));
        let early = self.terms_named(self.country.say([
            "2% 10, net 30",
            "2 % Skonto innerhalb 10 Tagen, 30 Tage netto",
        ]));
        let on_receipt = self.terms_named(self.country.say(["Due on receipt", "Sofort fällig"]));
        let standard = self.code_named(if de { "DE19" } else { "WM" });
        let reduced = if de { self.code_named("DE7") } else { standard };
        let city = self.code_named("WM-HP");

        // Customers: a few of their own sort first, then invented local businesses.
        let count = usize::try_from((invoices / 25).clamp(24, 400)).unwrap_or(24);
        let lang = usize::from(de);
        let mut names: Vec<String> = Vec::new();
        for place in CUSTOMER_PLACES[lang] {
            for kind in CUSTOMER_KINDS[lang] {
                names.push(if de {
                    format!("{kind} {place}")
                } else {
                    format!("{place} {kind}")
                });
            }
        }
        for at in (1..names.len()).rev() {
            let other = self.pick(at + 1);
            names.swap(at, other);
        }
        let mut customers: Vec<Customer> = Vec::new();
        let new_customer = |studio: &mut Studio<'_>, name: &str, place: usize| {
            let mut party = plain_contact(PartyId::from_uuid(studio.new_uuid()), name);
            party.customer = true;
            party.customer_number = Some(format!("C-{:04}", place + 1));
            party.language = language.to_owned();
            party
        };
        let specials: Vec<(&str, &str)> = if de {
            vec![
                ("Lakeside Press Inc.", "foreign"),
                ("Stadt Hafenstadt, Kulturamt", "xrechnung"),
                ("Druckerei Kranich GmbH", "factur_x"),
                ("Kunstverein Hafenstadt e. V.", "gross"),
                ("Grafikbüro Donaublick GmbH", "austria"),
                ("Ontwerpbureau Duinzicht B.V.", "netherlands"),
            ]
        } else {
            vec![
                ("Kanaalhuis Studio B.V.", "foreign"),
                ("Harbor Point Arts Council", "exempt"),
            ]
        };
        for place in 0..count {
            let special = specials.get(place).copied();
            let name = match special {
                Some((name, _)) => name.to_owned(),
                None => names[(place - specials.len().min(place)) % names.len()].clone(),
            };
            let mut party = new_customer(self, &name, place);
            // How much it buys against the others, and so how it pays: the biggest mostly pay
            // a month's invoices together, in payment runs of their own, and the smallest never
            // have enough of them to.
            let weight = match self.random.below(10) {
                0 => 24,
                1..4 => 5,
                _ => 2,
            };
            let habit = match (weight, self.random.below(100)) {
                (24, 0..67) | (5, 0..28) => Habit::Monthly,
                (24, 67..85) | (5, 28..65) | (2, 0..50) => Habit::Prompt,
                (24, 85..95) | (5, 65..80) | (2, 50..75) => Habit::Slow,
                (24, _) | (5, 80..88) | (2, 75..83) => Habit::InParts,
                _ => Habit::Early,
            };
            party.terms = match habit {
                Habit::Early => early,
                _ => match self.random.below(10) {
                    0..6 => net_30,
                    6..9 => net_14,
                    _ => on_receipt,
                },
            };
            let street = self.random.between(1, 240);
            let mut tax = standard;
            let mut cut = reduced;
            let mut foreign = false;
            let mut kept_by_bank = 0;
            if de {
                party.address = Address {
                    lines: format!(
                        "{} {street}",
                        [
                            "Hafenstraße",
                            "Marktplatz",
                            "Lindenweg",
                            "Am Deich",
                            "Uferpromenade"
                        ][self.pick(5)]
                    ),
                    postcode: format!("00{:03}", 900 + self.random.between(0, 99)),
                    city: "Hafenstadt".to_owned(),
                    region: String::new(),
                    country: "DE".to_owned(),
                };
                party.email = format!("info@kunde{:04}.example", place + 1);
            } else {
                let (city_name, region) = match self.random.below(100) {
                    0..45 => ("Harbor Point", "WM"),
                    45..85 => ("Westbury", "WM"),
                    _ => ("Eastvale", "EV"),
                };
                if city_name == "Harbor Point" {
                    tax = city;
                    cut = city;
                } else if region == "EV" {
                    // Sold across the state line: no Westmark tax is charged.
                    tax = None;
                    cut = None;
                }
                party.address = Address {
                    lines: format!(
                        "{street} {}",
                        [
                            "Main Street",
                            "Harbor Road",
                            "Elm Avenue",
                            "Dock Street",
                            "Lantern Way"
                        ][self.pick(5)]
                    ),
                    postcode: format!("00{:03}", 400 + self.random.between(0, 99)),
                    city: city_name.to_owned(),
                    region: region.to_owned(),
                    country: "US".to_owned(),
                };
                party.email = format!("accounts@customer{:04}.example", place + 1);
            }
            match special.map(|(_, what)| what) {
                Some("foreign") if de => {
                    party.address = Address {
                        lines: "88 Shoreline Drive".to_owned(),
                        postcode: "00199".to_owned(),
                        city: "Lakeside".to_owned(),
                        region: "EV".to_owned(),
                        country: "US".to_owned(),
                    };
                    party.language = "en".to_owned();
                    party.currency = Some(self.foreign);
                    tax = self.code_named("DE-EXPORT");
                    cut = tax;
                    foreign = true;
                    kept_by_bank = 1_500;
                }
                Some("foreign") => {
                    party.address = Address {
                        lines: "Keizerskade 7".to_owned(),
                        postcode: "0000 AB".to_owned(),
                        city: "Havendam".to_owned(),
                        region: String::new(),
                        country: "NL".to_owned(),
                    };
                    party.vat_id = "NL999999999B01".to_owned();
                    party.currency = Some(self.foreign);
                    // Work for a business abroad: no American sales tax.
                    tax = None;
                    cut = None;
                    foreign = true;
                    kept_by_bank = 750;
                }
                Some("exempt") => {
                    tax = None;
                    cut = None;
                    party.exempt_reason = "Nonprofit arts organization".to_owned();
                    party.exempt_certificate = "WM-EX-0047213".to_owned();
                    party.exempt_until = Some(plus(self.until, 365));
                }
                Some("xrechnung") => {
                    party.document_format = "xrechnung".to_owned();
                    let routing = "0401100012345";
                    party.buyer_reference = format!("04011000-12345-{:02}", check_digits(routing));
                    party.endpoint_scheme = "EM".to_owned();
                    party.endpoint_id = "rechnungen@hafenstadt.example".to_owned();
                    party.email = "rechnungen@hafenstadt.example".to_owned();
                    party.contact = "Kulturamt, Frau Jansen".to_owned();
                }
                Some("factur_x") => {
                    party.document_format = "factur_x".to_owned();
                    party.vat_id = "DE999999998".to_owned();
                }
                Some("gross") => {
                    party.prices_include_tax = true;
                }
                Some("austria") => {
                    party.address = Address {
                        lines: "Donaulände 3".to_owned(),
                        postcode: "0000".to_owned(),
                        city: "Stromdorf".to_owned(),
                        region: String::new(),
                        country: "AT".to_owned(),
                    };
                    party.vat_id = "ATU99999999".to_owned();
                    tax = self.code_named("DE-RC");
                    cut = tax;
                }
                Some("netherlands") => {
                    party.address = Address {
                        lines: "Duinweg 21".to_owned(),
                        postcode: "0000 CD".to_owned(),
                        city: "Zandvoorde".to_owned(),
                        region: String::new(),
                        country: "NL".to_owned(),
                    };
                    party.vat_id = "NL999999997B01".to_owned();
                    party.language = "en".to_owned();
                    tax = self.code_named("DE-RC");
                    cut = tax;
                }
                _ => {}
            }
            party.tax_code = tax;
            if self.chance(150) {
                party.credit_limit = Some(self.random.between(5, 30) * 100_000);
            }
            let mut buys: Vec<usize> = Vec::new();
            for _ in 0..3 {
                let service = self.pick(SERVICES.len());
                if !buys.contains(&service) {
                    buys.push(service);
                }
            }
            party.income_account = Some(self.id(SERVICES[buys[0]].account));
            customers.push(Customer {
                party,
                habit,
                weight,
                buys,
                tax,
                reduced: cut,
                foreign,
                kept_by_bank,
            });
        }
        self.customers = customers;

        // Suppliers: those it deals with regularly, then others it buys from now and then.
        let count = usize::try_from(
            (bills / 20).clamp(i64::try_from(SELLERS.len()).unwrap_or(13) + 2, 150),
        )
        .unwrap_or(SELLERS.len());
        let mut names: Vec<String> = Vec::new();
        for first in SUPPLIER_FIRST[lang] {
            for last in SUPPLIER_LAST[lang] {
                names.push(format!("{first}{last}"));
            }
        }
        for at in (1..names.len()).rev() {
            let other = self.pick(at + 1);
            names.swap(at, other);
        }
        let often: Vec<usize> = (0..SELLERS.len())
            .filter(|place| {
                matches!(SELLERS[*place].when, When::Often(_)) && !SELLERS[*place].charged_on
            })
            .collect();
        let mut suppliers = Vec::new();
        for place in 0..count {
            let (name, sells) = match SELLERS.get(place) {
                Some(seller) => (self.country.say(seller.names).to_owned(), place),
                None => {
                    let sells = often[self.pick(often.len())];
                    (names[(place - SELLERS.len()) % names.len()].clone(), sells)
                }
            };
            let seller = &SELLERS[sells];
            let mut party = plain_contact(PartyId::from_uuid(self.new_uuid()), &name);
            party.supplier = true;
            party.supplier_number = Some(format!("S-{:04}", place + 1));
            party.language = language.to_owned();
            party.expense_account = Some(self.id(seller.account));
            party.terms = match self.random.below(10) {
                0..6 => net_30,
                6..8 => net_14,
                8 => early,
                _ => on_receipt,
            };
            if matches!(seller.when, When::Monthly(_)) {
                party.terms = net_14;
            }
            // The print supply house gives a discount for paying early, taken whenever its bill
            // is paid in time.
            if seller.account == PRINT_COSTS && place < SELLERS.len() {
                party.terms = early;
            }
            let taxed = seller.taxed[lang];
            let tax = match (de, taxed) {
                (_, Taxed::No) => None,
                (true, Taxed::Standard) => standard,
                (true, Taxed::Reduced) => reduced,
                (true, Taxed::Reverse) => self.code_named("DE-RC-IN"),
                (false, Taxed::Reverse) => None,
                (false, _) => standard,
            };
            party.tax_code = tax;
            if taxed == Taxed::Reverse {
                party.vat_id = "IE9999999WA".to_owned();
                party.address.country = "IE".to_owned();
            }
            let late = self.chance(150);
            suppliers.push(Supplier {
                party,
                sells,
                tax,
                late,
            });
        }
        self.suppliers = suppliers;

        // Two employees, each with the company card.
        let card = self.id(CARD);
        let people: [(Words, i64); 2] = [
            (
                ["Jordan Ellis", "Lena Brandt"],
                if de { 410_000 } else { 520_000 },
            ),
            (
                ["Sam Rivera", "Jonas Keller"],
                if de { 300_000 } else { 360_000 },
            ),
        ];
        self.employees = people
            .iter()
            .enumerate()
            .map(|(place, (names, gross))| {
                let mut party = plain_contact(
                    PartyId::from_uuid(self.new_uuid()),
                    self.country.say(*names),
                );
                party.employee = true;
                party.employee_number = Some(format!("E-{:03}", place + 1));
                party.card_account = Some(card);
                party.language = language.to_owned();
                Employee {
                    party,
                    gross: *gross,
                }
            })
            .collect();

        // Jobs for customers with bigger work: each runs from a few weeks to a few months.
        let jobs = usize::try_from((invoices / 60).clamp(4, 300)).unwrap_or(4);
        let span = i64::from((self.until - self.first).get_days().max(60));
        let mut planned = Vec::with_capacity(jobs);
        // Never for a customer abroad: a job's costs are billed in the book's own currency.
        let local: Vec<usize> = (0..self.customers.len().min(40))
            .filter(|place| {
                let customer = &self.customers[*place];
                !customer.foreign && customer.party.address.country == self.country.code()
            })
            .collect();
        for place in 0..jobs {
            let customer = local[self.pick(local.len())];
            // The last two are still under way.
            let start_offset = if place + 2 >= jobs {
                span - self.random.between(20, 60)
            } else {
                self.random.between(0, span - 30)
            };
            let start = working(plus(self.first, start_offset));
            let end = working(plus(start, self.random.between(25, 100)));
            let names = JOB_NAMES[lang];
            let name = names[self.pick(names.len())].to_owned();
            let rate = SERVICES[0].price.0 + self.random.between(0, 20) * 100;
            planned.push(Job {
                row: JobRow {
                    id: JobId::from_uuid(self.new_uuid()),
                    party: self.customers[customer].party.id,
                    number: Some(format!("J-{:04}", place + 1)),
                    name,
                    reference: format!("PO {}", self.random.between(1_000, 9_999)),
                    rate: Some(exact_of(cents(rate))),
                    notes: String::new(),
                    open: end > plus(self.until, -45),
                },
                customer,
                start,
                end,
            });
        }
        planned.sort_by_key(|job| job.start);
        self.jobs = planned;
    }

    // --- Documents ------------------------------------------------------------------------------

    fn draft(&self, kind: InvoiceKind, who: Who, date: Date) -> InvoiceRow {
        let party = self.party(who);
        InvoiceRow {
            id: InvoiceId::from_uuid(self.new_uuid()),
            kind: kind.code().to_owned(),
            state: InvoiceState::Draft.code().to_owned(),
            party: party.id,
            date,
            supply_date: None,
            due_date: None,
            currency: party.currency.unwrap_or(self.home),
            prices_include_tax: party.prices_include_tax
                || (kind == InvoiceKind::Voucher && self.country == Country::De),
            terms: party.terms,
            account: None,
            txn: None,
            series: None,
            year: None,
            seq: None,
            number: String::new(),
            their_number: String::new(),
            order_ref: String::new(),
            buyer_ref: party.buyer_reference.clone(),
            notes: String::new(),
            memo: String::new(),
            credits: None,
            document: None,
            net: 0,
            tax: 0,
            rounding: 0,
            total: 0,
            rate: None,
            created_at: at(date, 9, 0),
            issued_at: None,
            job: None,
            quote: None,
            schedule: None,
            repeat_issues: false,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn line(
        &self,
        place: usize,
        description: &str,
        quantity: Exact,
        price: Exact,
        unit: &str,
        account: &str,
        tax: Option<TaxCodeId>,
    ) -> InvoiceLineRow {
        let amount = line_amount(quantity, price, Rate::ZERO, 2).unwrap_or(0);
        InvoiceLineRow {
            id: InvoiceLineId::from_uuid(self.new_uuid()),
            position: i64::try_from(place).unwrap_or(0),
            description: description.to_owned(),
            quantity: exact_of(quantity),
            price: exact_of(price),
            unit: unit.to_owned(),
            discount: (0, 1),
            account: Some(self.id(account)),
            tax_code: tax,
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

    /// Up to `most` lines of what a customer buys.
    fn sales_lines(&mut self, customer: usize, most: usize) -> Vec<InvoiceLineRow> {
        let count = 1 + self.pick(most);
        let mut lines = Vec::with_capacity(count);
        for place in 0..count {
            let choice = self.pick(self.customers[customer].buys.len());
            let service = &SERVICES[self.customers[customer].buys[choice]];
            let many = self.random.between(service.many.0, service.many.1);
            let quantity = if service.halves && self.chance(300) {
                Exact::new(many * 2 + 1, 2).unwrap_or(Exact::ONE)
            } else {
                Exact::whole(many)
            };
            let price = cents(self.random.between(service.price.0, service.price.1) / 50 * 50);
            let customer = &self.customers[customer];
            let tax = if service.reduced {
                customer.reduced
            } else {
                customer.tax
            };
            let mut line = self.line(
                place,
                self.country.say(service.words),
                quantity,
                price,
                self.country.say(service.unit),
                service.account,
                tax,
            );
            // Now and then a loyal customer is given a tenth off.
            if self.chance(40) {
                let discount = Rate::new(10, 100).unwrap_or(Rate::ZERO);
                line.discount = (discount.numerator(), discount.denominator());
                line.amount = line_amount(quantity, price, discount, 2).unwrap_or(line.amount);
            }
            lines.push(line);
        }
        lines
    }

    fn sales_draft(&mut self, kind: InvoiceKind, customer: usize, date: Date) -> Draft {
        let invoice = self.draft(kind, Who::Customer(customer), date);
        let lines = self.sales_lines(customer, 3);
        Draft {
            invoice,
            lines,
            who: Who::Customer(customer),
            answer: None,
            sent: true,
            deposit: None,
            schedule: None,
        }
    }

    /// A supplier's bill, on a day, for what it sells; charged on to a customer's job, where
    /// one is given.
    fn bill(&mut self, supplier: usize, date: Date, job: Option<usize>) -> Draft {
        let who = Who::Supplier(supplier);
        let mut invoice = self.draft(InvoiceKind::Bill, who, date);
        let seller = &SELLERS[self.suppliers[supplier].sells];
        invoice.their_number = format!(
            "{}-{}",
            ["R", "INV", "A", "RE"][self.pick(4)],
            self.random.between(10_000, 99_999)
        );
        let lines_count = if seller.many.1 > 1 {
            1 + self.pick(2)
        } else {
            1
        };
        let mut lines = Vec::new();
        for place in 0..lines_count {
            let many = self.random.between(seller.many.0, seller.many.1);
            let price = cents(self.random.between(seller.price.0, seller.price.1));
            let mut line = self.line(
                place,
                self.country.say(seller.words),
                Exact::whole(many),
                price,
                self.country.say(seller.unit),
                seller.account,
                self.suppliers[supplier].tax,
            );
            if let Some(job) = job {
                line.job = Some(self.jobs[job].row.id);
                line.charge_to = Some(self.jobs[job].row.party);
            }
            lines.push(line);
        }
        Draft {
            invoice,
            lines,
            who,
            answer: None,
            sent: false,
            deposit: None,
            schedule: None,
        }
    }

    /// An employee's expense voucher: two to four claims, some paid by the company card.
    fn voucher(&mut self, employee: usize, date: Date) -> Draft {
        let who = Who::Employee(employee);
        let invoice = self.draft(InvoiceKind::Voucher, who, date);
        let de = self.country == Country::De;
        let count = 2 + self.pick(3);
        let mut lines = Vec::with_capacity(count);
        for place in 0..count {
            let (account, words, range, reduced) = CLAIMS[self.pick(CLAIMS.len())];
            let tax = match (de, reduced) {
                (false, _) => None,
                (true, true) => self.code_named("DE7"),
                (true, false) => self.code_named("DE19"),
            };
            let price = cents(self.random.between(range.0, range.1));
            let mut line = self.line(
                place,
                self.country.say(words),
                Exact::ONE,
                price,
                "",
                account,
                tax,
            );
            // The first claim is always the employee's own, paid back to them.
            line.card = place > 0 && self.chance(400);
            lines.push(line);
        }
        Draft {
            invoice,
            lines,
            who,
            answer: None,
            sent: false,
            deposit: None,
            schedule: None,
        }
    }

    /// Every document of the book, oldest first, with the credits planned against them.
    fn documents(&mut self, invoices: i64, bills: i64, vouchers: i64) -> Vec<Draft> {
        let mut drafts: Vec<Draft> = Vec::new();
        let months = self.months();
        let lang = usize::from(self.country == Country::De);

        // Each job: a quote accepted, a deposit for the larger, bills for its costs, and the
        // invoice that charges them on.
        let mut job_invoices: Vec<(usize, i64, Date, Date)> = Vec::new();
        for job in 0..self.jobs.len() {
            let customer = self.jobs[job].customer;
            let (start, end) = (self.jobs[job].start, self.jobs[job].end);
            if start > self.until {
                continue;
            }
            let mut quote = self.sales_draft(InvoiceKind::Quote, customer, start);
            quote.invoice.job = Some(self.jobs[job].row.id);
            quote.invoice.due_date = Some(plus(start, 30));
            quote.answer = Some(InvoiceState::Accepted);
            for line in &mut quote.lines {
                line.job = Some(self.jobs[job].row.id);
            }
            let charging: Vec<usize> = (0..self.suppliers.len().min(SELLERS.len()))
                .filter(|place| SELLERS[self.suppliers[*place].sells].charged_on)
                .collect();
            let mut costs: Vec<(InvoiceLineRow, Date)> = Vec::new();
            for _ in 0..(1 + self.pick(2)) {
                let date = self.day_between(plus(start, 7), plus(end, -3).max(plus(start, 8)));
                if date > self.until {
                    continue;
                }
                let supplier = charging[self.pick(charging.len())];
                let bill = self.bill(supplier, date, Some(job));
                costs.extend(bill.lines.iter().map(|line| (line.clone(), date)));
                drafts.push(bill);
            }
            if end <= self.until {
                let mut invoice = self.draft(InvoiceKind::Invoice, Who::Customer(customer), end);
                invoice.job = Some(self.jobs[job].row.id);
                invoice.quote = Some(quote.invoice.id);
                let mut lines: Vec<InvoiceLineRow> = quote
                    .lines
                    .iter()
                    .map(|line| InvoiceLineRow {
                        id: InvoiceLineId::from_uuid(self.new_uuid()),
                        ..line.clone()
                    })
                    .collect();
                // Each cost charged on with 15% more, the business's markup.
                let tax = self.customers[customer].tax;
                for (cost, _) in &costs {
                    let price =
                        Exact::new(cost.price.0 * 115, cost.price.1 * 100).unwrap_or(Exact::ZERO);
                    let quantity =
                        Exact::new(cost.quantity.0, cost.quantity.1).unwrap_or(Exact::ONE);
                    let mut line = self.line(
                        lines.len(),
                        &cost.description,
                        quantity,
                        price,
                        &cost.unit,
                        CHARGED_ON,
                        tax,
                    );
                    line.job = cost.job;
                    line.charges = Some(cost.id);
                    lines.push(line);
                }
                let quote_total: i64 = quote.lines.iter().map(|line| line.amount).sum();
                let deposit = (quote_total > 300_000).then(|| plus(start, 6));
                job_invoices.push((drafts.len(), quote_total, start, end));
                drafts.push(Draft {
                    invoice,
                    lines,
                    who: Who::Customer(customer),
                    answer: None,
                    sent: true,
                    deposit,
                    schedule: None,
                });
            }
            drafts.push(quote);
        }
        // At least one job is partly paid ahead: if none was big enough to be, the largest of
        // those done well before the book ends, so that its deposit is not on the statement
        // still waiting.
        if !job_invoices
            .iter()
            .any(|(at, _, _, _)| drafts[*at].deposit.is_some())
            && let Some(&(at, _, start, _)) = job_invoices
                .iter()
                .filter(|(_, _, _, end)| *end < plus(self.until, -90))
                .max_by_key(|(_, total, _, _)| *total)
        {
            drafts[at].deposit = Some(plus(start, 6));
        }

        // Quotes of their own: some accepted and invoiced, some declined, some never answered.
        let quotes = (invoices * 3 / 100).max(4);
        let span = i64::from((self.until - self.first).get_days().max(1));
        for _ in 0..quotes {
            let customer = self.pick_customer();
            let date = self.day_between(self.first, plus(self.first, span));
            let mut quote = self.sales_draft(InvoiceKind::Quote, customer, date);
            quote.invoice.due_date = Some(plus(date, 30));
            let roll = self.random.below(100);
            let answered = date < plus(self.until, -10);
            quote.answer = match roll {
                0..50 if answered => Some(InvoiceState::Accepted),
                50..75 if answered => Some(InvoiceState::Declined),
                _ => None,
            };
            if quote.answer == Some(InvoiceState::Accepted) {
                let on = working(plus(date, self.random.between(5, 20)));
                if on <= self.until {
                    let mut invoice = self.draft(InvoiceKind::Invoice, Who::Customer(customer), on);
                    invoice.quote = Some(quote.invoice.id);
                    let lines = quote
                        .lines
                        .iter()
                        .map(|line| InvoiceLineRow {
                            id: InvoiceLineId::from_uuid(self.new_uuid()),
                            ..line.clone()
                        })
                        .collect();
                    drafts.push(Draft {
                        invoice,
                        lines,
                        who: Who::Customer(customer),
                        answer: None,
                        sent: true,
                        deposit: None,
                        schedule: None,
                    });
                }
            }
            drafts.push(quote);
        }

        // One customer's website is cared for each month: the first invoice by hand, then the
        // rest from a template on a schedule.
        let cared = 2.min(self.customers.len() - 1);
        if months.len() > 2 {
            let first_month = day_of(months[1], 1);
            let (words, unit, price) = CARE;
            let care_line = |studio: &Studio<'_>| {
                studio.line(
                    0,
                    studio.country.say(words),
                    Exact::ONE,
                    cents(price[lang]),
                    studio.country.say(unit),
                    WEBSITE,
                    studio.customers[cared].tax,
                )
            };
            let invoice = self.draft(InvoiceKind::Invoice, Who::Customer(cared), first_month);
            let lines = vec![care_line(self)];
            drafts.push(Draft {
                invoice,
                lines,
                who: Who::Customer(cared),
                answer: None,
                sent: true,
                deposit: None,
                schedule: None,
            });
            let start = day_of(months[2], 1);
            if let Ok(recurrence) = Recurrence::new(
                start,
                Repeat::Months {
                    interval: 1,
                    day: MonthDay::Day(1),
                },
                Weekend::Keep,
                End::Never,
            ) {
                let schedule = ScheduleRow {
                    id: ScheduleId::from_uuid(self.new_uuid()),
                    description: self.customers[cared].party.name.clone(),
                    number: None,
                    notes: String::new(),
                    currency: self.home,
                    recurrence,
                    done: 0,
                    entry: ScheduleEntry::Automatic,
                    days_ahead: 0,
                    enabled: true,
                    splits: Vec::new(),
                };
                // Set up the day after the first invoice, to repeat from the next month on.
                let set_up = working(plus(first_month, 1));
                let mut template = self.draft(InvoiceKind::Template, Who::Customer(cared), set_up);
                template.schedule = Some(schedule.id);
                template.repeat_issues = true;
                let template_lines = vec![care_line(self)];
                let copies = template_lines.clone();
                drafts.push(Draft {
                    invoice: template,
                    lines: template_lines,
                    who: Who::Customer(cared),
                    answer: None,
                    sent: false,
                    deposit: None,
                    schedule: Some(schedule.clone()),
                });
                let mut done = 0_u32;
                while let Some(date) = recurrence.occurrence(done) {
                    if date > self.until {
                        break;
                    }
                    done += 1;
                    let mut invoice = self.draft(InvoiceKind::Invoice, Who::Customer(cared), date);
                    invoice.created_at = at(date, 6, 0);
                    let lines = copies
                        .iter()
                        .map(|line| InvoiceLineRow {
                            id: InvoiceLineId::from_uuid(self.new_uuid()),
                            ..line.clone()
                        })
                        .collect();
                    drafts.push(Draft {
                        invoice,
                        lines,
                        who: Who::Customer(cared),
                        answer: None,
                        sent: true,
                        deposit: None,
                        schedule: Some(ScheduleRow {
                            done,
                            ..schedule.clone()
                        }),
                    });
                }
            }
        }

        // The ordinary invoices fill each month up to its share.
        let quota = self.quotas(invoices);
        let mut made: Vec<i64> = vec![0; months.len()];
        let month_of = |date: Date| months.iter().rposition(|month| *month <= date).unwrap_or(0);
        for draft in &drafts {
            if draft.invoice.kind == InvoiceKind::Invoice.code() {
                made[month_of(draft.invoice.date)] += 1;
            }
        }
        for (place, month) in months.iter().enumerate() {
            let (from, to) = self.covered(*month);
            for _ in made[place]..quota[place] {
                let customer = self.pick_customer();
                let date = self.day_between(from, to);
                let draft = self.sales_draft(InvoiceKind::Invoice, customer, date);
                // Now and then a mistake put right with a credit note.
                if self.chance(12) {
                    self.credits.push(CreditPlan {
                        date: working(plus(date, self.random.between(3, 15))),
                        credits: draft.invoice.id,
                        share: Some(self.random.between(10, 30)),
                    });
                }
                drafts.push(draft);
            }
        }
        // One invoice, a few months before the end, cancelled.
        let cancel_month = months.len().saturating_sub(3);
        if let Some(draft) = drafts.iter().find(|draft| {
            draft.invoice.kind == InvoiceKind::Invoice.code()
                && draft.invoice.quote.is_none()
                && draft.schedule.is_none()
                && month_of(draft.invoice.date) == cancel_month
                && !self.customers[match draft.who {
                    Who::Customer(place) => place,
                    _ => 0,
                }]
                .foreign
        }) {
            let id = draft.invoice.id;
            let date = working(plus(draft.invoice.date, 2));
            self.credits.retain(|credit| credit.credits != id);
            self.credits.push(CreditPlan {
                date,
                credits: id,
                share: None,
            });
        }

        // Bills: the regular ones, then others now and then up to each month's share.
        let quota = self.quotas(bills);
        let mut regular_made: Vec<i64> = vec![0; months.len()];
        let often_weight: u64 = self
            .suppliers
            .iter()
            .map(|supplier| match SELLERS[supplier.sells].when {
                When::Often(weight) => weight,
                _ => 0,
            })
            .sum();
        for (place, month) in months.iter().enumerate() {
            let (from, to) = self.covered(*month);
            for supplier in 0..self.suppliers.len() {
                let when = SELLERS[self.suppliers[supplier].sells].when;
                let day = match when {
                    When::Monthly(day) => Some(day),
                    When::Quarterly(day) if matches!(month.month(), 1 | 4 | 7 | 10) => Some(day),
                    When::Yearly(in_month) if month.month() == in_month => Some(5),
                    _ => None,
                };
                let Some(day) = day else { continue };
                let date = working(day_of(*month, day));
                if date < from || date > to {
                    continue;
                }
                drafts.push(self.bill(supplier, date, None));
                regular_made[place] += 1;
            }
            for _ in regular_made[place]..quota[place] {
                let mut roll = self.random.below(often_weight.max(1));
                let mut chosen = 0;
                for (at, supplier) in self.suppliers.iter().enumerate() {
                    if let When::Often(weight) = SELLERS[supplier.sells].when {
                        if roll < weight {
                            chosen = at;
                            break;
                        }
                        roll -= weight;
                    }
                }
                let date = self.day_between(from, to);
                let draft = self.bill(chosen, date, None);
                if self.chance(12) {
                    self.credits.push(CreditPlan {
                        date: working(plus(date, self.random.between(3, 15))),
                        credits: draft.invoice.id,
                        share: Some(self.random.between(10, 40)),
                    });
                }
                drafts.push(draft);
            }
        }

        // However few documents there are, one of each kind of credit, half way through.
        for kind in [InvoiceKind::Invoice, InvoiceKind::Bill] {
            let credited: std::collections::HashSet<InvoiceId> = self
                .credits
                .iter()
                .filter(|credit| credit.share.is_some())
                .map(|credit| credit.credits)
                .collect();
            if drafts.iter().any(|draft| {
                draft.invoice.kind == kind.code() && credited.contains(&draft.invoice.id)
            }) {
                continue;
            }
            let middle = months.len() / 2;
            let found = drafts.iter().find(|draft| {
                draft.invoice.kind == kind.code()
                    && draft.schedule.is_none()
                    && draft.invoice.quote.is_none()
                    && draft.lines.iter().all(|line| line.job.is_none())
                    && month_of(draft.invoice.date) >= middle
                    && !self
                        .credits
                        .iter()
                        .any(|credit| credit.credits == draft.invoice.id)
            });
            if let Some(draft) = found {
                self.credits.push(CreditPlan {
                    date: working(plus(draft.invoice.date, 5)),
                    credits: draft.invoice.id,
                    share: Some(20),
                });
            }
        }

        // Vouchers, each employee in turn.
        let quota = self.quotas(vouchers);
        let mut turn = 0;
        for (place, month) in months.iter().enumerate() {
            let (from, to) = self.covered(*month);
            for _ in 0..quota[place] {
                let date = self.day_between(from, to);
                let draft = self.voucher(turn % self.employees.len(), date);
                drafts.push(draft);
                turn += 1;
            }
        }

        // The latest few invoices are not sent yet.
        drafts.retain(|draft| draft.invoice.date <= self.until);
        drafts.sort_by_key(|draft| draft.invoice.date);
        let mut unsent = 0;
        for draft in drafts.iter_mut().rev() {
            if draft.invoice.kind == InvoiceKind::Invoice.code() && draft.schedule.is_none() {
                draft.sent = false;
                unsent += 1;
                if unsent == 3 {
                    break;
                }
            }
        }
        self.credits.retain(|credit| credit.date <= self.until);
        self.credits.sort_by_key(|credit| credit.date);
        drafts
    }

    fn pick_customer(&mut self) -> usize {
        let total: u64 = self.customers.iter().map(|customer| customer.weight).sum();
        let mut roll = self.random.below(total.max(1));
        for (place, customer) in self.customers.iter().enumerate() {
            if roll < customer.weight {
                return place;
            }
            roll -= customer.weight;
        }
        0
    }

    // --- Payments -------------------------------------------------------------------------------

    /// Whether a payment on `date` through `money` is in the book: one into the business
    /// account in the last days is on its statement instead, waiting in the inbox.
    fn in_book(&self, date: Date, money: AccountId) -> bool {
        date <= self.until && !(money == self.id(BANK) && date >= self.statement_from)
    }

    /// The payments of everything posted, and what they leave on account and set against later.
    fn payments(&mut self, posted: &mut [Posted]) -> (Vec<Payment>, Vec<Later>, Vec<Line>) {
        let mut payments: Vec<Payment> = Vec::new();
        let mut later: Vec<Later> = Vec::new();
        let mut lines: Vec<Line> = Vec::new();
        // What each customer has left on account: the payment, how much is left, and when.
        let mut on_account: HashMap<usize, Vec<(usize, i64, Date)>> = HashMap::new();
        // Each customer's monthly payment, by customer and day.
        let mut monthly: HashMap<(usize, Date), usize> = HashMap::new();
        let bank = self.id(BANK);
        let foreign_bank = self.id(self.country.foreign_bank());
        let card = self.id(CARD);

        for (item, post) in posted.iter_mut().enumerate() {
            let kind = post.kind;
            if !matches!(
                kind,
                InvoiceKind::Invoice | InvoiceKind::Bill | InvoiceKind::Voucher
            ) || post.open <= 0
            {
                continue;
            }
            let (date, due) = (post.date, post.due);
            match post.who {
                Who::Customer(customer) => {
                    let (foreign, habit, kept) = {
                        let found = &self.customers[customer];
                        (found.foreign, found.habit, found.kept_by_bank)
                    };
                    let money = if foreign { foreign_bank } else { bank };
                    let party = post.party;
                    let owed = post.account;
                    let simple = |date: Date, amount: i64, discount: i64| Payment {
                        date,
                        who: Who::Customer(customer),
                        party,
                        received: true,
                        money,
                        owed,
                        shares: vec![(item, amount, discount)],
                        extra: 0,
                        write_off: 0,
                    };
                    // Part paid ahead, set against the invoice once it is issued.
                    if let Some(ahead) = post.deposit {
                        let amount = post.open * 30 / 100 / 10_000 * 10_000;
                        if amount > 0 && ahead < date && self.in_book(ahead, money) {
                            payments.push(Payment {
                                shares: Vec::new(),
                                extra: amount,
                                ..simple(ahead, 0, 0)
                            });
                            later.push(Later {
                                payment: payments.len() - 1,
                                item,
                                amount,
                            });
                            post.open -= amount;
                        }
                    }
                    // What an earlier payment left on account.
                    if let Some(credits) = on_account.get_mut(&customer) {
                        for (payment, left, when) in credits.iter_mut() {
                            if *left > 0 && *when <= date && post.open > 0 {
                                let amount = (*left).min(post.open);
                                later.push(Later {
                                    payment: *payment,
                                    item,
                                    amount,
                                });
                                *left -= amount;
                                post.open -= amount;
                            }
                        }
                    }
                    let open = post.open;
                    if open <= 0 {
                        continue;
                    }
                    let roll = self.random.below(1_000);
                    let mut planned: Vec<Payment> = Vec::new();
                    if roll < 12 {
                        // Never paid.
                    } else if roll < 14 {
                        // A bad debt: a little paid, the rest written off.
                        let on = working(plus(due, self.random.between(60, 120)));
                        let paid = open * 40 / 100;
                        planned.push(Payment {
                            write_off: open - paid,
                            ..simple(on, open, 0)
                        });
                    } else if roll < 18 && !foreign {
                        // Paid too much: the rest stays on account for the next invoice.
                        let on = working(plus(due, self.random.between(-5, 3)).max(plus(date, 1)));
                        let extra = self.random.between(10, 200) * 100;
                        planned.push(Payment {
                            extra,
                            ..simple(on, open, 0)
                        });
                    } else if roll < 23 {
                        // A little short, and the difference written off.
                        let on = working(plus(due, self.random.between(-3, 10)).max(plus(date, 1)));
                        let short = self.random.between(1, 900).min(open - 1);
                        planned.push(Payment {
                            write_off: short,
                            ..simple(on, open, 0)
                        });
                    } else {
                        let early_terms = post
                            .terms
                            .and_then(|terms| self.terms_of(terms))
                            .filter(|terms| terms.discount_days > 0);
                        match (habit, early_terms) {
                            (Habit::Early, Some(terms)) => {
                                let on = plus(
                                    date,
                                    self.random.between(1, i64::from(terms.discount_days)),
                                );
                                let on = working_before(on).max(plus(date, 1));
                                let discount = early_discount(&terms, date, open, on)
                                    .map_or(0, |early| early.amount);
                                planned.push(simple(on, open, discount));
                            }
                            (Habit::Prompt | Habit::Early, _) => {
                                let on = working(
                                    plus(due, self.random.between(-6, 3)).max(plus(date, 1)),
                                );
                                planned.push(simple(on, open, 0));
                            }
                            (Habit::Slow, _) => {
                                let on = working(plus(due, self.random.between(12, 75)));
                                planned.push(simple(on, open, 0));
                            }
                            (Habit::InParts, _) => {
                                let half = open / 2;
                                let first = working(
                                    plus(due, self.random.between(0, 10)).max(plus(date, 1)),
                                );
                                let second = working(plus(first, self.random.between(20, 40)));
                                planned.push(simple(first, half, 0));
                                planned.push(simple(second, open - half, 0));
                            }
                            (Habit::Monthly, _) => {
                                let month = due.first_of_month();
                                let next = month.checked_add(1.month()).unwrap_or(month);
                                let on = working(day_of(next, 15)).max(plus(date, 1));
                                planned.push(simple(on, open, 0));
                            }
                        }
                    }
                    for mut payment in planned {
                        if foreign && kept > 0 && payment.paid() > kept {
                            payment.write_off += kept;
                        }
                        let settled: i64 = payment.shares.iter().map(|(_, amount, _)| amount).sum();
                        if payment.date > self.until {
                            continue;
                        }
                        if !self.in_book(payment.date, money) {
                            let payee = &self.customers[customer].party.name;
                            // A monthly payer's invoices leave in one transfer: one line on the
                            // statement, naming each.
                            if habit == Habit::Monthly
                                && let Some(line) = lines.iter_mut().find(|line| {
                                    line.amount > 0
                                        && line.date == payment.date
                                        && line.payee == *payee
                                })
                            {
                                line.amount += payment.paid();
                                line.memo = format!("{} {}", line.memo, post.number);
                                continue;
                            }
                            lines.push(Line {
                                date: payment.date,
                                amount: payment.paid(),
                                payee: payee.clone(),
                                memo: post.number.clone(),
                            });
                            continue;
                        }
                        post.open -= settled;
                        // A monthly payer's invoices due in one month are paid together.
                        if habit == Habit::Monthly
                            && payment.extra == 0
                            && payment.write_off == 0
                            && let Some(at) = monthly.get(&(customer, payment.date)).copied()
                        {
                            payments[at].shares.extend(payment.shares);
                            continue;
                        }
                        if habit == Habit::Monthly {
                            monthly.insert((customer, payment.date), payments.len());
                        }
                        if payment.extra > 0 {
                            on_account.entry(customer).or_default().push((
                                payments.len(),
                                payment.extra,
                                payment.date,
                            ));
                        }
                        payments.push(payment);
                    }
                }
                Who::Supplier(supplier) => {
                    let seller = &SELLERS[self.suppliers[supplier].sells];
                    let money = if seller.card { card } else { bank };
                    let open = post.open;
                    let terms = post.terms.and_then(|terms| self.terms_of(terms));
                    let late = self.suppliers[supplier].late || self.chance(80);
                    let (on, discount) = if seller.card {
                        (date, 0)
                    } else if let Some(terms) =
                        terms.filter(|terms| terms.discount_days > 0 && !late)
                    {
                        let on = working_before(plus(date, i64::from(terms.discount_days) - 1))
                            .max(plus(date, 1));
                        let discount =
                            early_discount(&terms, date, open, on).map_or(0, |early| early.amount);
                        (on, discount)
                    } else if late {
                        (working(plus(due, self.random.between(5, 40))), 0)
                    } else {
                        (
                            working_before(plus(due, self.random.between(-4, 1))).max(date),
                            0,
                        )
                    };
                    let payment = Payment {
                        date: on,
                        who: Who::Supplier(supplier),
                        party: post.party,
                        received: false,
                        money,
                        owed: post.account,
                        shares: vec![(item, open, discount)],
                        extra: 0,
                        write_off: 0,
                    };
                    if on > self.until {
                        continue;
                    }
                    if !self.in_book(on, money) {
                        lines.push(Line {
                            date: on,
                            amount: -payment.paid(),
                            payee: self.suppliers[supplier].party.name.clone(),
                            memo: post.their_number.clone(),
                        });
                        continue;
                    }
                    post.open = 0;
                    payments.push(payment);
                }
                Who::Employee(employee) => {
                    let on = working(plus(date, self.random.between(3, 10)));
                    let open = post.open;
                    let payment = Payment {
                        date: on,
                        who: Who::Employee(employee),
                        party: post.party,
                        received: false,
                        money: bank,
                        owed: post.account,
                        shares: vec![(item, open, 0)],
                        extra: 0,
                        write_off: 0,
                    };
                    if on > self.until {
                        continue;
                    }
                    if !self.in_book(on, bank) {
                        lines.push(Line {
                            date: on,
                            amount: -open,
                            payee: self.employees[employee].party.name.clone(),
                            memo: post.number.clone(),
                        });
                        continue;
                    }
                    post.open = 0;
                    payments.push(payment);
                }
            }
        }
        // However few there are, one overpayment is still on account at the end: the latest
        // payment of a single invoice into the business account pays a little too much.
        let left = on_account.values().flatten().any(|(_, left, _)| *left > 0);
        if !left
            && let Some(payment) = payments.iter_mut().rev().find(|payment| {
                payment.received
                    && payment.money == bank
                    && payment.extra == 0
                    && payment.write_off == 0
                    && payment.shares.len() == 1
            })
        {
            payment.extra = 25_000;
        }
        // Payments merged into one are dated as the first was; each is sorted into the day's
        // order.
        let mut order: Vec<usize> = (0..payments.len()).collect();
        order.sort_by_key(|place| (payments[*place].date, *place));
        let mut place_of = vec![0; payments.len()];
        for (new, old) in order.iter().enumerate() {
            place_of[*old] = new;
        }
        let mut sorted: Vec<Option<Payment>> = payments.into_iter().map(Some).collect();
        let payments: Vec<Payment> = order.iter().filter_map(|old| sorted[*old].take()).collect();
        for one in &mut later {
            one.payment = place_of[one.payment];
        }
        (payments, later, lines)
    }

    /// A payment's transaction, and its allocations.
    fn payment_transaction(
        &self,
        payment: &Payment,
        posted: &[Posted],
    ) -> (Transaction, Vec<AllocationRow>) {
        let sign: i64 = if payment.received { -1 } else { 1 };
        let worth = payment.paid();
        let discounts: i64 = payment.shares.iter().map(|(_, _, discount)| discount).sum();
        let total = worth + discounts + payment.write_off;
        let mut postings: Vec<(AccountId, i64, String)> = vec![
            (payment.money, -sign * worth, String::new()),
            (payment.owed, sign * total, String::new()),
        ];
        let discount_account = self.id(if payment.received {
            DISCOUNTS_ALLOWED
        } else {
            DISCOUNTS_RECEIVED
        });
        for (item, _, discount) in &payment.shares {
            if *discount <= 0 {
                continue;
            }
            let item = &posted[*item];
            for (account, amount) in discount_parts(item, *discount, discount_account) {
                postings.push((account, -sign * amount, item.number.clone()));
            }
        }
        if payment.write_off > 0 {
            postings.push((
                self.id(WRITTEN_OFF),
                -sign * payment.write_off,
                String::new(),
            ));
        }
        let txn = TransactionId::from_uuid(self.new_uuid());
        // A payment in the other currency writes off and discounts in accounts kept in the
        // book's own: what it takes from them is worth its value at the day's rate.
        let foreign = payment.money == self.id(self.country.foreign_bank());
        let kept_in_other = [
            self.id(self.country.foreign_bank()),
            self.id(self.country.foreign_receivable()),
        ];
        let rate = self.rate_on(payment.date);
        let mut splits = Vec::with_capacity(postings.len());
        for (place, (account, value, memo)) in postings.into_iter().enumerate() {
            if value == 0 && place > 1 {
                continue;
            }
            let quantity = if foreign && !kept_in_other.contains(&account) {
                value.signum() * ((value.abs() * rate + 5_000) / 10_000)
            } else {
                value
            };
            splits.push(Split {
                id: SplitId::from_uuid(self.new_uuid()),
                account,
                value: Amount::from_minor(value),
                quantity: Amount::from_minor(quantity),
                memo,
                action: String::new(),
                reconcile: self.reconciled(account, payment.date),
            });
        }
        let transaction = Transaction {
            id: txn,
            post_date: payment.date,
            currency: if foreign { self.foreign } else { self.home },
            description: self.party(payment.who).name.clone(),
            number: None,
            notes: String::new(),
            splits,
        };
        let allocations = payment
            .shares
            .iter()
            .map(|(item, amount, _)| {
                let item = &posted[*item];
                let (debit, credit) = if payment.received {
                    (item.txn, txn)
                } else {
                    (txn, item.txn)
                };
                AllocationRow {
                    id: AllocationId::from_uuid(self.new_uuid()),
                    party: payment.party,
                    account: payment.owed,
                    debit,
                    credit,
                    amount: *amount,
                    date: payment.date.max(item.date),
                }
            })
            .collect();
        (transaction, allocations)
    }

    /// Whether a split is reconciled: money accounts are, before the month before last.
    fn reconciled(&self, account: AccountId, date: Date) -> ReconcileState {
        let money = [
            self.id(BANK),
            self.id(self.country.foreign_bank()),
            self.id(CARD),
            self.id(SAVINGS),
        ];
        if date < self.reconciled_before && money.contains(&account) {
            ReconcileState::Reconciled
        } else {
            ReconcileState::Unreconciled
        }
    }

    // --- Everything else the business account pays --------------------------------------------

    /// A transaction in the book's own currency between accounts of it.
    fn plain(&self, date: Date, description: &str, splits: &[(AccountId, i64)]) -> Transaction {
        Transaction {
            id: TransactionId::from_uuid(self.new_uuid()),
            post_date: date,
            currency: self.home,
            description: description.to_owned(),
            number: None,
            notes: String::new(),
            splits: splits
                .iter()
                .map(|(account, value)| Split {
                    id: SplitId::from_uuid(self.new_uuid()),
                    account: *account,
                    value: Amount::from_minor(*value),
                    quantity: Amount::from_minor(*value),
                    memo: String::new(),
                    action: String::new(),
                    reconcile: self.reconciled(*account, date),
                })
                .collect(),
        }
    }

    /// The opening balance, wages, the company card, the tax handed over, the other currency
    /// changed, the bank's fee and the owner's draws, each month in turn, from what everything
    /// else moved through the accounts they use.
    fn others(&mut self, flows: &mut Flows) -> Vec<Transaction> {
        let mut made: Vec<Transaction> = Vec::new();
        let bank = self.id(BANK);
        let card = self.id(CARD);
        let payroll = self.id(PAYROLL);
        let foreign_bank = self.id(self.country.foreign_bank());
        let de = self.country == Country::De;
        let add = |made: &mut Vec<Transaction>, flows: &mut Flows, transaction: Transaction| {
            for split in &transaction.splits {
                flows.add(split.account, transaction.post_date, split.quantity.minor());
            }
            made.push(transaction);
        };
        let opening = 1_500_000;
        let first = self.plain(
            self.first,
            "Opening balance",
            &[(bank, opening), (self.id(OPENING), -opening)],
        );
        add(&mut made, flows, first);
        let months = self.months();
        for (place, month) in months.iter().enumerate() {
            let in_book = |date: Date| date >= self.first && date <= self.until;
            let previous_end = plus(*month, -1);
            if place > 0 {
                // The company card, paid off for last month.
                let on = working(day_of(*month, 8));
                let owed = -flows.balance(card, previous_end);
                if owed > 0 && in_book(on) {
                    let paid = self.plain(
                        on,
                        if de {
                            "Firmenkarte"
                        } else {
                            "Company card payment"
                        },
                        &[(card, owed), (bank, -owed)],
                    );
                    add(&mut made, flows, paid);
                }
                // In Germany the VAT of last month, handed over or paid back.
                if de {
                    let on = working(day_of(*month, 10));
                    let output = self.id(OUTPUT_VAT);
                    let input = self.id(INPUT_VAT);
                    let owed = -flows.balance(output, previous_end);
                    let back = flows.balance(input, previous_end);
                    if (owed != 0 || back != 0) && in_book(on) {
                        let name = format!(
                            "Umsatzsteuer-Voranmeldung {:02}/{}",
                            previous_end.month(),
                            previous_end.year()
                        );
                        let mut splits = vec![(output, owed), (input, -back)];
                        if owed != back {
                            splits.push((bank, back - owed));
                        }
                        let paid = self.plain(on, &name, &splits);
                        add(&mut made, flows, paid);
                    }
                }
                // The tax taken off wages.
                let on = working(day_of(*month, 15));
                let owed = -flows.balance(payroll, previous_end);
                if owed > 0 && in_book(on) {
                    let paid = self.plain(
                        on,
                        if de {
                            "Lohnsteuer und Sozialabgaben"
                        } else {
                            "Payroll taxes"
                        },
                        &[(payroll, owed), (bank, -owed)],
                    );
                    add(&mut made, flows, paid);
                }
                // In America each jurisdiction's sales tax, each quarter.
                if !de && matches!(month.month(), 1 | 4 | 7 | 10) {
                    let on = working(day_of(*month, 20));
                    for (path, name) in [(STATE_TAX, "Westmark"), (CITY_TAX, "Harbor Point")] {
                        let account = self.id(path);
                        let owed = -flows.balance(account, previous_end);
                        if owed != 0 && in_book(on) {
                            let quarter = (previous_end.month() - 1) / 3 + 1;
                            let paid = self.plain(
                                on,
                                &format!("{name} sales tax, Q{quarter} {}", previous_end.year()),
                                &[(account, owed), (bank, -owed)],
                            );
                            add(&mut made, flows, paid);
                        }
                    }
                }
            }
            // Wages.
            let on = working_before(day_of(*month, 28));
            if in_book(on) {
                for employee in 0..self.employees.len() {
                    let gross = self.employees[employee].gross;
                    let withheld = gross * 25 / 100;
                    let name = format!(
                        "{} {}",
                        if de { "Gehalt" } else { "Wages," },
                        self.employees[employee].party.name
                    );
                    let paid = self.plain(
                        on,
                        &name,
                        &[
                            (self.id(WAGES), gross),
                            (payroll, -withheld),
                            (bank, withheld - gross),
                        ],
                    );
                    add(&mut made, flows, paid);
                }
            }
            let last = working_before(month.last_of_month());
            // At the end of each quarter, the other currency changed into the book's own.
            if matches!(month.month(), 3 | 6 | 9 | 12) && in_book(last) {
                let held = flows.balance(foreign_bank, last);
                if held > 0 {
                    let worth = held * self.rate_on(last) / 10_000 * 99 / 100;
                    let mut changed = self.plain(
                        last,
                        if de {
                            "Dollars changed into euros"
                        } else {
                            "Euros changed into dollars"
                        },
                        &[(bank, worth), (foreign_bank, -worth)],
                    );
                    changed.splits[1].quantity = Amount::from_minor(-held);
                    add(&mut made, flows, changed);
                }
            }
            if in_book(last) {
                let fee = if de { 990 } else { 1_200 };
                let charged = self.plain(
                    last,
                    if de {
                        "Kontoführungsgebühr"
                    } else {
                        "Account fee"
                    },
                    &[(self.id(BANK_CHARGES), fee), (bank, -fee)],
                );
                add(&mut made, flows, charged);
                // What the business holds beyond a cushion goes to the household's savings.
                let cushion = 1_500_000
                    + 2 * self
                        .employees
                        .iter()
                        .map(|employee| employee.gross)
                        .sum::<i64>();
                let spare = flows.balance(bank, last) - cushion;
                let drawn = spare / 50_000 * 50_000;
                if drawn > 0 {
                    let draw = self.plain(
                        last,
                        if de { "Privatentnahme" } else { "Owner's draw" },
                        &[(self.id(SAVINGS), drawn), (bank, -drawn)],
                    );
                    add(&mut made, flows, draw);
                }
            }
        }
        made
    }
}

/// How a discount on an item is posted, as the engine posts it: the tax it lowers, in the
/// document's own proportions, back to each tax account, and the rest to the discount account.
fn discount_parts(item: &Posted, discount: i64, account: AccountId) -> Vec<(AccountId, i64)> {
    let taxed: i64 = item.lowered.iter().map(|(_, amount)| amount).sum();
    if item.lowered.is_empty() || taxed >= item.gross {
        return vec![(account, discount)];
    }
    let mut weights: Vec<i64> = item.lowered.iter().map(|(_, amount)| *amount).collect();
    weights.push(item.gross - taxed);
    let Some(shares) = share_out(discount, &weights) else {
        return vec![(account, discount)];
    };
    let mut parts: Vec<(AccountId, i64)> = item
        .lowered
        .iter()
        .zip(&shares)
        .map(|((tax_account, _), share)| (*tax_account, *share))
        .collect();
    parts.push((account, shares[shares.len() - 1]));
    parts
}

/// What moved through the accounts the business pays from and hands tax over from, by day.
#[derive(Default)]
struct Flows {
    by_account: HashMap<AccountId, BTreeMap<Date, i64>>,
}

impl Flows {
    fn add(&mut self, account: AccountId, date: Date, quantity: i64) {
        *self
            .by_account
            .entry(account)
            .or_default()
            .entry(date)
            .or_default() += quantity;
    }

    /// What an account holds at the end of a day.
    fn balance(&self, account: AccountId, on: Date) -> i64 {
        self.by_account
            .get(&account)
            .map_or(0, |days| days.range(..=on).map(|(_, moved)| moved).sum())
    }
}

/// What issuing one document writes.
enum Issued {
    Posted(Box<IssuePlan>),
    Quote(Box<QuotePlan>),
    Template,
}

/// The latest statement's lines from customers, as banks give them: one customer pays two
/// invoices at once, and every fourth line says only who paid, not what for.
fn statement_lines(mut lines: Vec<Line>) -> Vec<Line> {
    lines.sort_by_key(|line| line.date);
    let paid_in = |line: &Line| line.amount > 0 && !line.memo.is_empty();
    let pair = (0..lines.len()).find_map(|first| {
        let second = (first + 1..lines.len()).find(|second| {
            paid_in(&lines[first])
                && paid_in(&lines[*second])
                && lines[*second].payee == lines[first].payee
        })?;
        Some((first, second))
    });
    if let Some((first, second)) = pair {
        let earlier = lines.remove(first);
        let later = &mut lines[second - 1];
        later.amount += earlier.amount;
        later.memo = format!("{} {}", earlier.memo, later.memo);
    }
    let mut seen = 0;
    for line in &mut lines {
        if paid_in(line) && !line.memo.contains(' ') {
            seen += 1;
            if seen % 4 == 0 {
                line.memo.clear();
            }
        }
    }
    lines
}

fn escaped(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn decimal(cents: i64) -> String {
    let sign = if cents < 0 { "-" } else { "" };
    format!("{sign}{}.{:02}", cents.abs() / 100, cents.abs() % 100)
}

/// The business account's statement as an American bank gives it: OFX, with each line's
/// reference in its memo.
fn ofx(lines: &[Line], first: Date, last: Date) -> String {
    let compact = |date: Date| date.strftime("%Y%m%d").to_string();
    let mut out = String::from(
        "OFXHEADER:100\nDATA:OFXSGML\nVERSION:102\nSECURITY:NONE\nENCODING:USASCII\nCHARSET:1252\n\
         COMPRESSION:NONE\nOLDFILEUID:NONE\nNEWFILEUID:NONE\n\n<OFX>\n<BANKMSGSRSV1>\n<STMTTRNRS>\n\
         <TRNUID>1\n<STMTRS>\n<CURDEF>USD\n<BANKACCTFROM>\n<BANKID>000000000\n\
         <ACCTID>SAMPLE-BUSINESS\n<ACCTTYPE>CHECKING\n</BANKACCTFROM>\n<BANKTRANLIST>\n",
    );
    out.push_str(&format!(
        "<DTSTART>{}\n<DTEND>{}\n",
        compact(first),
        compact(last)
    ));
    for (place, line) in lines.iter().enumerate() {
        let kind = if line.amount < 0 { "DEBIT" } else { "CREDIT" };
        let payee: String = line.payee.chars().take(32).collect();
        out.push_str(&format!(
            "<STMTTRN>\n<TRNTYPE>{kind}\n<DTPOSTED>{}\n<TRNAMT>{}\n\
             <FITID>BIZ{}{place:03}\n<NAME>{}\n",
            compact(line.date),
            decimal(line.amount),
            compact(line.date),
            escaped(&payee)
        ));
        if !line.memo.is_empty() {
            out.push_str(&format!("<MEMO>{}\n", escaped(&line.memo)));
        }
        out.push_str("</STMTTRN>\n");
    }
    out.push_str("</BANKTRANLIST>\n</STMTRS>\n</STMTTRNRS>\n</BANKMSGSRSV1>\n</OFX>\n");
    out
}

/// The business account's statement as a German bank gives it: CAMT.053, with each line's
/// reference as its remittance information.
fn camt(lines: &[Line], first: Date, last: Date, iban: &str) -> String {
    let mut out = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <Document xmlns=\"urn:iso:std:iso:20022:tech:xsd:camt.053.001.08\"><BkToCstmrStmt>\
         <GrpHdr><MsgId>SAMPLE-BUSINESS</MsgId></GrpHdr><Stmt><Id>SAMPLE-BUSINESS</Id>\
         <FrToDt><FrDtTm>{first}T00:00:00Z</FrDtTm><ToDtTm>{last}T23:59:59Z</ToDtTm></FrToDt>\
         <Acct><Id><IBAN>{iban}</IBAN></Id><Ccy>EUR</Ccy></Acct>\n"
    );
    for (place, line) in lines.iter().enumerate() {
        let (indicator, party) = if line.amount < 0 {
            ("DBIT", "Cdtr")
        } else {
            ("CRDT", "Dbtr")
        };
        let remittance = if line.memo.is_empty() {
            String::new()
        } else {
            format!("<RmtInf><Ustrd>{}</Ustrd></RmtInf>", escaped(&line.memo))
        };
        out.push_str(&format!(
            "<Ntry><Amt Ccy=\"EUR\">{}</Amt><CdtDbtInd>{indicator}</CdtDbtInd>\
             <Sts><Cd>BOOK</Cd></Sts><BookgDt><Dt>{}</Dt></BookgDt>\
             <AcctSvcrRef>BIZ{}{place:03}</AcctSvcrRef><NtryDtls><TxDtls>\
             <RltdPties><{party}><Pty><Nm>{}</Nm></Pty></{party}></RltdPties>{remittance}\
             </TxDtls></NtryDtls></Ntry>\n",
            decimal(line.amount.abs()),
            line.date,
            line.date.strftime("%Y%m%d"),
            escaped(&line.payee)
        ));
    }
    out.push_str("</Stmt></BkToCstmrStmt></Document>\n");
    out
}

impl App {
    /// Makes a sample book of a household with a small business beside it: the spread
    /// sample's household, and a made-up studio in `country` with its customers, suppliers
    /// and employees, its documents and payments, and its latest statement in the inbox.
    pub fn create_business_sample(
        dir: &Path,
        spec: &SpreadSpec,
        country: Country,
        identity: Identity,
    ) -> Result<App, AppError> {
        Self::create_business_sample_with(dir, spec, country, identity, Box::new(SystemEnvironment))
    }

    pub fn create_business_sample_with(
        dir: &Path,
        spec: &SpreadSpec,
        country: Country,
        identity: Identity,
        environment: Box<dyn Environment>,
    ) -> Result<App, AppError> {
        Self::create_spread(dir, spec, Some(country), identity, environment)
    }

    /// Writes the business beside the household: its setup, its documents month by month with
    /// the credits against them, its payments and everything else its accounts pay year by
    /// year, and its latest statement into the inbox.
    pub(crate) fn write_business(
        &mut self,
        spec: &SpreadSpec,
        country: Country,
        ids: &HashMap<&'static str, AccountId>,
        foreign: CommodityId,
        prices_kept: bool,
    ) -> Result<(), AppError> {
        if country == Country::De {
            self.dispatch(Command::InstallTaxPack(InstallTaxPack {
                pack: "de".to_owned(),
                choices: Vec::new(),
                sales_account: OUTPUT_VAT.to_owned(),
                purchases_account: INPUT_VAT.to_owned(),
                account_per_rate: false,
            }))?;
        }
        let home = self.book()?.base_currency;
        let mut accounts = ids.clone();
        let codes = {
            let read = self.store.read();
            if country == Country::De {
                let index = AccountIndex::load(read)?;
                for path in [OUTPUT_VAT, INPUT_VAT] {
                    accounts.insert(path, index.resolve(path)?.account.id);
                }
            }
            read.tax_codes()?
        };

        let first = first_day(spec);
        let months = i64::from(spec.until.year() - first.year()) * 12
            + i64::from(spec.until.month() - first.month())
            + 1;
        let total = i64::from(spec.transactions);
        let business = total - total * HOUSEHOLD_SHARE / 100;
        // Each invoice brings about 2.82 transactions with it: its own; its payment, though
        // some are paid together and some in parts; three eighths of a bill and of the bill's
        // payment; and now and then a voucher or a credit. Each month brings some seven more:
        // wages, the card, the tax, the bank's fee and the owner's draw.
        let invoices = ((business - 7 * months) * 100 / 282).max(months);
        let bills = invoices * 3 / 8;
        let vouchers = (invoices * 6 / 100).max(4);
        let this_month = spec.until.first_of_month();
        let mut studio = Studio {
            environment: self.environment.as_ref(),
            random: Random::new(spec.seed ^ 0xB0_0C5_B12),
            country,
            ids: accounts,
            home,
            foreign,
            first,
            until: spec.until,
            statement_from: plus(spec.until, -13).max(first),
            reconciled_before: this_month.checked_sub(1.month()).unwrap_or(this_month),
            rates: Vec::new(),
            transactions: 0,
            terms: Vec::new(),
            codes,
            customers: Vec::new(),
            suppliers: Vec::new(),
            employees: Vec::new(),
            jobs: Vec::new(),
            credits: Vec::new(),
        };
        let setup = studio.setup(prices_kept)?;
        studio.contacts(invoices, bills);
        let mut roles: Vec<(AccountId, &str)> = vec![
            (studio.id(RECEIVABLE), "receivable"),
            (studio.id(country.foreign_receivable()), "receivable"),
            (studio.id(PAYABLE), "payable"),
        ];
        roles.sort_by_key(|(account, _)| *account);
        let new = self.change(commands::BUSINESS_EDIT, &setup.business.name);
        self.store.write(&new, |writer| {
            for (account, role) in &roles {
                writer.set_account_role(*account, role)?;
            }
            for terms in &setup.terms {
                writer.insert_terms(terms)?;
            }
            for rate in &setup.rates {
                writer.insert_tax_rate(rate)?;
            }
            for value in &setup.values {
                writer.insert_tax_rate_value(value)?;
            }
            for code in &setup.codes {
                writer.insert_tax_code(code)?;
            }
            for customer in &studio.customers {
                writer.insert_party(&customer.party)?;
            }
            for supplier in &studio.suppliers {
                writer.insert_party(&supplier.party)?;
            }
            for employee in &studio.employees {
                writer.insert_party(&employee.party)?;
            }
            for job in &studio.jobs {
                writer.insert_job(&job.row)?;
            }
            for series in &setup.series {
                writer.insert_series(series)?;
            }
            writer.put_business(&setup.business)?;
            for price in &setup.prices {
                writer.insert_price(price)?;
            }
            Ok::<_, StoreError>(())
        })?;
        if country == Country::Us {
            studio.codes = self.store.read().tax_codes()?;
        }

        // What moves through the accounts the business pays from and hands tax over from. The
        // household never touches them, so what the business writes is all there is.
        let mut tracked = vec![
            studio.id(BANK),
            studio.id(CARD),
            studio.id(PAYROLL),
            studio.id(country.foreign_bank()),
        ];
        match country {
            Country::Us => tracked.extend([studio.id(STATE_TAX), studio.id(CITY_TAX)]),
            Country::De => tracked.extend([studio.id(OUTPUT_VAT), studio.id(INPUT_VAT)]),
        }
        let mut flows = Flows::default();
        let track = |flows: &mut Flows, transaction: &Transaction| {
            for split in &transaction.splits {
                if tracked.contains(&split.account) {
                    flows.add(split.account, transaction.post_date, split.quantity.minor());
                }
            }
        };

        // The documents, a month at a time, each issued as the engine issues it; then the
        // month's credits, which need what they credit already written.
        let drafts = studio.documents(invoices, bills, vouchers);
        let mut posted: Vec<Posted> = Vec::new();
        let mut place_of: HashMap<InvoiceId, usize> = HashMap::new();
        let mut issued_rows: HashMap<InvoiceId, InvoiceRow> = HashMap::new();
        let mut cursor = 0;
        let mut credit_cursor = 0;
        for month in studio.months() {
            let end = month.last_of_month();
            let mut batch: Vec<(Draft, Issued)> = Vec::new();
            let mut taken: Vec<Taken> = Vec::new();
            while cursor < drafts.len() && drafts[cursor].invoice.date <= end {
                let draft = &drafts[cursor];
                cursor += 1;
                let issued_at = at(draft.invoice.date, 9, 10);
                let kind =
                    InvoiceKind::from_code(&draft.invoice.kind).unwrap_or(InvoiceKind::Invoice);
                let issued = match kind {
                    InvoiceKind::Template => Issued::Template,
                    InvoiceKind::Quote => {
                        let plan =
                            self.plan_quote_told(&draft.invoice, &draft.lines, issued_at, &taken)?;
                        taken.extend(Taken::of(&plan.invoice));
                        Issued::Quote(Box::new(plan))
                    }
                    _ => {
                        let told = Told {
                            taken: &taken,
                            ..Told::default()
                        };
                        let plan =
                            self.plan_issue_told(&draft.invoice, &draft.lines, issued_at, &told)?;
                        taken.extend(Taken::of(&plan.invoice));
                        Issued::Posted(Box::new(plan))
                    }
                };
                batch.push((
                    Draft {
                        invoice: draft.invoice.clone(),
                        lines: draft.lines.clone(),
                        who: draft.who,
                        answer: draft.answer,
                        sent: draft.sent,
                        deposit: draft.deposit,
                        schedule: draft.schedule.clone(),
                    },
                    issued,
                ));
            }
            // A template's figures, as the engine keeps them.
            for (draft, issued) in &mut batch {
                if matches!(issued, Issued::Template) {
                    let figures = self
                        .work_out_document(&draft.invoice, &draft.lines)?
                        .figures;
                    draft.invoice.net = figures.net;
                    draft.invoice.tax = figures.tax;
                    draft.invoice.rounding = figures.rounding;
                    draft.invoice.total = figures.total;
                }
            }
            let sent: Vec<Option<InvoiceSentRow>> = batch
                .iter()
                .map(|(draft, issued)| {
                    let sales = !matches!(issued, Issued::Template)
                        && InvoiceKind::from_code(&draft.invoice.kind)
                            .is_some_and(|kind| kind.side() == crate::api::InvoiceSide::Sales);
                    (sales && draft.sent).then(|| InvoiceSentRow {
                        id: InvoiceSentId::from_uuid(studio.new_uuid()),
                        invoice: draft.invoice.id,
                        sent_at: at(draft.invoice.date, 9, 20),
                        how: "marked".to_owned(),
                        format: String::new(),
                        document: None,
                        note: if country == Country::De {
                            "Per E-Mail versandt".to_owned()
                        } else {
                            "Sent by email".to_owned()
                        },
                    })
                })
                .collect();
            let count = batch
                .iter()
                .filter(|(_, issued)| matches!(issued, Issued::Posted(_)))
                .count();
            if !batch.is_empty() {
                let new = self.change(commands::BOOK_SAMPLE, &count.to_string());
                let entered = new.stamp.at;
                self.store.write(&new, |writer| {
                    for ((draft, issued), sent) in batch.iter().zip(&sent) {
                        if let (Issued::Template, Some(schedule)) = (issued, &draft.schedule) {
                            writer.insert_schedule(schedule)?;
                        }
                        writer.insert_invoice(&draft.invoice)?;
                        writer.put_invoice_lines(draft.invoice.id, &draft.lines)?;
                        match issued {
                            Issued::Posted(plan) => write_issue(writer, plan, entered)?,
                            Issued::Quote(plan) => {
                                for tax in &plan.taxes {
                                    writer.insert_invoice_tax(plan.invoice.id, tax)?;
                                }
                                writer.insert_invoice_snapshot(&plan.snapshot)?;
                                writer.update_invoice(&plan.invoice)?;
                                if let Some(answer) = draft.answer {
                                    writer.update_invoice(&InvoiceRow {
                                        state: answer.code().to_owned(),
                                        ..plan.invoice.clone()
                                    })?;
                                }
                            }
                            Issued::Template => {}
                        }
                        if let (Issued::Posted(_), Some(schedule)) = (issued, &draft.schedule) {
                            writer.update_schedule(schedule)?;
                        }
                        if let Some(sent) = sent {
                            writer.insert_invoice_sent(sent)?;
                        }
                    }
                    Ok::<_, StoreError>(())
                })?;
                studio.transactions += i64::try_from(count).unwrap_or(0);
            }
            for (draft, issued) in batch {
                let Issued::Posted(plan) = issued else {
                    continue;
                };
                track(&mut flows, &plan.transaction);
                posted.push(posted_of(&studio, &draft, &plan));
                place_of.insert(plan.invoice.id, posted.len() - 1);
                issued_rows.insert(plan.invoice.id, plan.invoice.clone());
            }

            // The month's credits.
            let mut credits: Vec<(
                InvoiceRow,
                Vec<InvoiceLineRow>,
                IssuePlan,
                Option<InvoiceRow>,
            )> = Vec::new();
            let mut taken: Vec<Taken> = Vec::new();
            while credit_cursor < studio.credits.len() && studio.credits[credit_cursor].date <= end
            {
                let plan = &studio.credits[credit_cursor];
                credit_cursor += 1;
                let (Some(credited), Some(place)) =
                    (issued_rows.get(&plan.credits), place_of.get(&plan.credits))
                else {
                    continue;
                };
                if posted[*place].open <= 0 || plan.date < credited.date {
                    continue;
                }
                let kind = if credited.kind == InvoiceKind::Bill.code() {
                    InvoiceKind::SupplierCredit
                } else {
                    InvoiceKind::CreditNote
                };
                let stored = self.store.read().invoice_lines(credited.id)?;
                let lines: Vec<InvoiceLineRow> = match plan.share {
                    None => stored
                        .iter()
                        .map(|line| InvoiceLineRow {
                            id: InvoiceLineId::from_uuid(studio.new_uuid()),
                            charges: None,
                            charge_to: None,
                            ..line.clone()
                        })
                        .collect(),
                    Some(share) => {
                        let Some(first_line) = stored.first() else {
                            continue;
                        };
                        let words = match (kind, country) {
                            (InvoiceKind::SupplierCredit, Country::Us) => "Returned:",
                            (InvoiceKind::SupplierCredit, Country::De) => "Rücksendung:",
                            (_, Country::Us) => "Credit:",
                            (_, Country::De) => "Gutschrift:",
                        };
                        let amount = (first_line.amount * share / 100).max(1);
                        vec![InvoiceLineRow {
                            id: InvoiceLineId::from_uuid(studio.new_uuid()),
                            position: 0,
                            description: format!("{words} {}", first_line.description),
                            quantity: (1, 1),
                            price: exact_of(cents(amount)),
                            unit: String::new(),
                            discount: (0, 1),
                            amount,
                            card: false,
                            receipt: None,
                            charge_to: None,
                            charges: None,
                            ..first_line.clone()
                        }]
                    }
                };
                let credit = InvoiceRow {
                    id: InvoiceId::from_uuid(studio.new_uuid()),
                    kind: kind.code().to_owned(),
                    state: InvoiceState::Draft.code().to_owned(),
                    date: plan.date,
                    supply_date: plan
                        .share
                        .is_none()
                        .then_some(credited.supply_date.unwrap_or(credited.date)),
                    due_date: None,
                    account: None,
                    txn: None,
                    series: None,
                    year: None,
                    seq: None,
                    number: String::new(),
                    their_number: if kind == InvoiceKind::SupplierCredit {
                        format!("GS-{}", studio.random.between(1_000, 9_999))
                    } else {
                        String::new()
                    },
                    notes: String::new(),
                    memo: String::new(),
                    credits: Some(credited.id),
                    document: None,
                    created_at: at(plan.date, 9, 0),
                    issued_at: None,
                    quote: None,
                    schedule: None,
                    repeat_issues: false,
                    net: 0,
                    tax: 0,
                    rounding: 0,
                    total: 0,
                    rate: None,
                    ..credited.clone()
                };
                let told = Told {
                    taken: &taken,
                    whole_of: plan.share.is_none().then_some(credited),
                    ..Told::default()
                };
                let issue = self.plan_issue_told(&credit, &lines, at(plan.date, 9, 10), &told)?;
                taken.extend(Taken::of(&issue.invoice));
                if let Some(allocation) = &issue.allocation {
                    posted[*place].open -= allocation.amount;
                }
                let cancelled = plan.share.is_none().then(|| InvoiceRow {
                    state: InvoiceState::Cancelled.code().to_owned(),
                    ..credited.clone()
                });
                credits.push((credit, lines, issue, cancelled));
            }
            if !credits.is_empty() {
                let new = self.change(commands::BOOK_SAMPLE, &credits.len().to_string());
                let entered = new.stamp.at;
                let sent: Vec<Option<InvoiceSentRow>> = credits
                    .iter()
                    .map(|(credit, ..)| {
                        (credit.kind == InvoiceKind::CreditNote.code()).then(|| InvoiceSentRow {
                            id: InvoiceSentId::from_uuid(studio.new_uuid()),
                            invoice: credit.id,
                            sent_at: at(credit.date, 9, 20),
                            how: "marked".to_owned(),
                            format: String::new(),
                            document: None,
                            note: if country == Country::De {
                                "Per E-Mail versandt".to_owned()
                            } else {
                                "Sent by email".to_owned()
                            },
                        })
                    })
                    .collect();
                self.store.write(&new, |writer| {
                    for ((credit, lines, issue, cancelled), sent) in credits.iter().zip(&sent) {
                        writer.insert_invoice(credit)?;
                        writer.put_invoice_lines(credit.id, lines)?;
                        write_issue(writer, issue, entered)?;
                        if let Some(cancelled) = cancelled {
                            writer.update_invoice(cancelled)?;
                        }
                        if let Some(sent) = sent {
                            writer.insert_invoice_sent(sent)?;
                        }
                    }
                    Ok::<_, StoreError>(())
                })?;
                studio.transactions += i64::try_from(credits.len()).unwrap_or(0);
                for (_, _, issue, cancelled) in credits {
                    if let Some(cancelled) = cancelled
                        && let Some(place) = place_of.get(&cancelled.id)
                    {
                        posted[*place].open = 0;
                    }
                    track(&mut flows, &issue.transaction);
                }
            }
        }
        drop(issued_rows);

        // Payments, then everything else the accounts pay, from what moved through them.
        let (payments, later, mut lines) = studio.payments(&mut posted);
        let mut written: Vec<(Transaction, Vec<AllocationRow>)> =
            Vec::with_capacity(payments.len());
        for payment in &payments {
            let (transaction, allocations) = studio.payment_transaction(payment, &posted);
            track(&mut flows, &transaction);
            written.push((transaction, allocations));
        }
        let later_rows: Vec<AllocationRow> = later
            .iter()
            .filter(|one| one.amount > 0)
            .map(|one| {
                let payment = &written[one.payment].0;
                let item = &posted[one.item];
                AllocationRow {
                    id: AllocationId::from_uuid(studio.new_uuid()),
                    party: item.party,
                    account: item.account,
                    debit: item.txn,
                    credit: payment.id,
                    amount: one.amount,
                    date: payment.post_date.max(item.date),
                }
            })
            .collect();
        let others = studio.others(&mut flows);
        lines = statement_lines(lines);
        // What the business account paid in the statement's days is on the statement too.
        let bank = studio.id(BANK);
        for transaction in &others {
            if transaction.post_date < studio.statement_from {
                continue;
            }
            for split in &transaction.splits {
                if split.account == bank {
                    lines.push(Line {
                        date: transaction.post_date,
                        amount: split.quantity.minor(),
                        payee: transaction.description.clone(),
                        memo: String::new(),
                    });
                }
            }
        }
        lines.push(Line {
            date: working_before(studio.until),
            amount: 87,
            payee: if country == Country::De {
                "Habenzinsen".to_owned()
            } else {
                "Interest paid".to_owned()
            },
            memo: String::new(),
        });
        lines.sort_by_key(|line| line.date);

        // Written a year at a time, with the business account reconciled against each month's
        // statement to the end of the month before last, as the household's checking is.
        let reconciled_before = studio.reconciled_before;
        let mut reconciled = 0_i64;
        let mut years: Vec<i16> = written
            .iter()
            .map(|(transaction, _)| transaction.post_date.year())
            .chain(
                others
                    .iter()
                    .map(|transaction| transaction.post_date.year()),
            )
            .collect();
        years.sort_unstable();
        years.dedup();
        for year in years {
            let these: Vec<&(Transaction, Vec<AllocationRow>)> = written
                .iter()
                .filter(|(transaction, _)| transaction.post_date.year() == year)
                .collect();
            let plain: Vec<&Transaction> = others
                .iter()
                .filter(|transaction| transaction.post_date.year() == year)
                .collect();
            let set_against: Vec<&AllocationRow> = later_rows
                .iter()
                .filter(|row| row.date.year() == year)
                .collect();
            let count = these.len() + plain.len();
            let new = self.change(commands::BOOK_SAMPLE, &count.to_string());
            let entered = new.stamp.at;
            let mut statements: BTreeMap<Date, Vec<(SplitId, i64)>> = BTreeMap::new();
            for transaction in these
                .iter()
                .map(|(transaction, _)| transaction)
                .chain(plain.iter().copied())
            {
                if transaction.post_date >= reconciled_before {
                    continue;
                }
                for split in &transaction.splits {
                    if split.account == bank {
                        statements
                            .entry(transaction.post_date.last_of_month())
                            .or_default()
                            .push((split.id, split.quantity.minor()));
                    }
                }
            }
            let mut reconciliations = Vec::with_capacity(statements.len());
            for (statement_date, splits) in statements {
                let moved: i64 = splits.iter().map(|(_, quantity)| quantity).sum();
                reconciliations.push((
                    ReconciliationRow {
                        id: ReconciliationId::from_uuid(studio.new_uuid()),
                        account: bank,
                        statement_date,
                        opening_balance: Amount::from_minor(reconciled),
                        closing_balance: Amount::from_minor(reconciled + moved),
                        splits: i64::try_from(splits.len()).unwrap_or(i64::MAX),
                        statement: None,
                        document_id: None,
                        finished_by: new.stamp.actor.clone(),
                        finished_at: entered,
                    },
                    splits,
                ));
                reconciled += moved;
            }
            let party_of: HashMap<TransactionId, PartyId> = payments
                .iter()
                .zip(&written)
                .map(|(payment, (transaction, _))| (transaction.id, payment.party))
                .collect();
            self.store.write(&new, |writer| {
                for (transaction, allocations) in &these {
                    writer.insert_transaction_with(
                        transaction,
                        entered,
                        party_of[&transaction.id],
                    )?;
                    for allocation in allocations {
                        writer.insert_allocation(allocation)?;
                    }
                }
                for transaction in &plain {
                    writer.insert_transaction(transaction, entered)?;
                }
                for allocation in &set_against {
                    writer.insert_allocation(allocation)?;
                }
                for (reconciliation, splits) in &reconciliations {
                    writer.insert_reconciliation(reconciliation)?;
                    for (split, _) in splits {
                        writer.reconcile_split(*split, reconciliation.id)?;
                    }
                }
                Ok::<_, StoreError>(())
            })?;
        }

        // The business account's latest statement, waiting in the inbox.
        let statement_from = studio.statement_from;
        let until = studio.until;
        let iban_of = iban("DE", "000000000004471200");
        drop(studio);
        if !lines.is_empty() {
            let (file_name, text) = match country {
                Country::Us => ("business-checking.ofx", ofx(&lines, statement_from, until)),
                Country::De => (
                    "geschaeftskonto.xml",
                    camt(&lines, statement_from, until, &iban_of),
                ),
            };
            self.dispatch(Command::ImportStatement(ImportStatement {
                file: StatementFile {
                    file_name: file_name.to_owned(),
                    content: base64::engine::general_purpose::STANDARD.encode(text.as_bytes()),
                },
                reading: StatementReading::default(),
                account: BANK.to_owned(),
            }))?;
        }
        Ok(())
    }
}

/// A document once issued, as payments see it.
fn posted_of(studio: &Studio<'_>, draft: &Draft, plan: &IssuePlan) -> Posted {
    let account = plan.invoice.account.unwrap_or(studio.id(RECEIVABLE));
    let held: i64 = plan
        .transaction
        .splits
        .iter()
        .filter(|split| split.account == account)
        .map(|split| split.quantity.minor())
        .sum();
    let lowered = plan
        .taxes
        .iter()
        .filter_map(|tax| {
            let code = studio.codes.iter().find(|code| code.id == tax.tax_code)?;
            if !code.discount_lowers || code.self_assessed || tax.amount == 0 {
                return None;
            }
            tax.account.map(|account| (account, tax.amount.abs()))
        })
        .collect();
    Posted {
        kind: InvoiceKind::from_code(&plan.invoice.kind).unwrap_or(InvoiceKind::Invoice),
        who: draft.who,
        party: plan.invoice.party,
        date: plan.invoice.date,
        due: plan.invoice.due_date.unwrap_or(plan.invoice.date),
        txn: plan.transaction.id,
        account,
        open: held.abs(),
        number: plan.invoice.number.clone(),
        their_number: plan.invoice.their_number.clone(),
        terms: plan.invoice.terms,
        lowered,
        gross: plan.invoice.total.abs(),
        deposit: draft.deposit,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn check_digits_are_those_of_iso_7064() {
        // The example IBAN that banks and the standard's own documents give.
        assert_eq!(iban("DE", "370400440532013000"), "DE89370400440532013000");
        assert_eq!(Country::from_code(" DE "), Some(Country::De));
        assert_eq!(Country::from_code("fr"), None);
    }
}
