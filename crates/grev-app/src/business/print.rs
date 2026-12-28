//! Business documents on paper: what an invoice, a credit note or an expense claim says, every
//! word and figure written out in its language, for the printer to set as a PDF; the file of an
//! issued document saved to send, with a copy kept with the book; and a book's own template.
//!
//! An issued document says what was kept when it was issued: its figures, its tax and who the
//! two sides were that day. Nothing is worked out again, so a later change of rate, address or
//! terms never alters a document that has gone out. A draft says what it would say if issued
//! now, marked as a draft, with no number.
//!
//! The words come from the packs in `packs/invoices`, one for each language a document can be
//! written in. The screen's own words are the interface's; these are the customer's.

use std::sync::LazyLock;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use grev_docs::einvoice::Profile;
use grev_domain::{
    Date, DocumentId, DocumentLinkId, InvoiceSentId, Rate, Rounding, Scale, TemplateId,
};
use grev_store::{
    BusinessRow, DocumentKind as StoredKind, DocumentOrigin, DocumentRow, DocumentState,
    InvoiceRow, InvoiceSentRow, StoreError, TemplateRow, hash_of,
};
use serde::Deserialize;

use super::imported::FROM_GNUCASH;
use super::invoices::{kind_of, money, state_of, was_fixed};
use super::issue::SideSnapshot;
use super::terms::terms_of;
use crate::accounts::AccountIndex;
use crate::api::{
    CommandResult, CountryVat, InvoiceFileQuery, InvoiceFileView, InvoiceFormat, InvoiceKind,
    InvoicePrint, InvoiceRef, InvoiceSide, InvoiceState, OwnTemplate, PrintedFact, PrintedHeads,
    PrintedLine, PrintedParty, PrintedTotal, SaveInvoiceFile, SavedInvoiceFile, SetTemplate,
    StatedVat, TemplateKind, TemplateQuery, TemplateSet, TemplateView,
};
use crate::app::{App, Done, commands};
use crate::documents::display_title;
use crate::error::AppError;
use crate::print::{Picture, PrintFailure};

/// The word packs Grev comes with, English first: a document in a language with no pack is
/// written in English.
const PACKS: &[&str] = &[
    include_str!("../../../../packs/invoices/en.json"),
    include_str!("../../../../packs/invoices/de.json"),
];

/// The version of the packs' format this build reads.
const FORMAT: u32 = 1;

static LOADED: LazyLock<Vec<WordsPack>> = LazyLock::new(|| {
    PACKS
        .iter()
        .map(|text| read_pack(text).expect("the packs in packs/invoices are checked by a test"))
        .collect()
});

/// Countries whose businesses print on US Letter; everyone else uses A4.
pub(super) const LETTER: &[&str] = &[
    "US", "CA", "MX", "PH", "CL", "CO", "VE", "CR", "DO", "GT", "PA", "PR", "SV",
];

/// Countries that write a town as `Seattle, WA 98101`.
const TOWN_FIRST: &[&str] = &["US", "CA", "AU"];

/// The words a document is written in, for one language.
#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub(crate) struct WordsPack {
    format: u32,
    pub(crate) language: String,
    /// The language's own name, and what the pack says about itself, for whoever reads it.
    #[allow(dead_code)]
    name: String,
    #[allow(dead_code)]
    note: String,
    titles: ByKind,
    drafts: ByKind,
    numbers: ByKind,
    dates: ByKind,
    pub(super) words: Words,
    pub(super) sentences: Sentences,
    months: [String; 12],
    /// How a date is written, from `{day}`, `{dd}`, `{month}`, `{mm}` and `{year}`; and how a
    /// business in the United States writes it.
    date: String,
    date_us: String,
    decimal: String,
    group: String,
    /// How an amount is written with its currency's code, from `{amount}` and `{currency}`.
    money: String,
    /// How a percentage is written, from `{rate}`.
    percent: String,
    /// Whether the date of supply is always given, even where it is the document's own.
    always_supply_date: bool,
    /// Countries' names, by their ISO codes, for an address abroad.
    countries: std::collections::BTreeMap<String, String>,
    /// What statements of account and reminders say.
    pub(super) letters: Letters,
}

/// The words of a statement of account and of a reminder.
#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub(super) struct Letters {
    pub(super) statement: String,
    /// The title of a first reminder, a second one, and a final notice.
    pub(super) reminders: [String; 3],
    pub(super) letter_date: String,
    /// How a letter opens, to `{name}`, the person it is for; and to no one by name.
    pub(super) greeting: String,
    pub(super) greeting_none: String,
    pub(super) date: String,
    pub(super) item: String,
    pub(super) invoice: String,
    pub(super) due: String,
    pub(super) amount: String,
    pub(super) balance: String,
    pub(super) days_overdue: String,
    pub(super) open: String,
    pub(super) brought_forward: String,
    pub(super) balance_on: String,
    pub(super) overdue_total: String,
    /// The heading over a statement's ageing, what waits in each of its five buckets, and
    /// credit not yet used.
    pub(super) ageing_title: String,
    pub(super) ageing: [String; 5],
    pub(super) credit: String,
    pub(super) kinds: ItemKinds,
    pub(super) statement_sales: String,
    pub(super) statement_purchases: String,
    pub(super) statement_owed: String,
    pub(super) statement_overdue: String,
    pub(super) statement_settled: String,
    pub(super) statement_in_credit: String,
    pub(super) statement_we_owe: String,
    pub(super) statement_they_owe: String,
    /// What each level of reminder says first, and last: of several invoices, and of one.
    pub(super) reminder_opening: [String; 3],
    pub(super) reminder_opening_one: [String; 3],
    pub(super) reminder_last: String,
    pub(super) reminder_last_one: String,
    pub(super) reminder_pay: String,
    pub(super) reminder_closing: [String; 3],
    pub(super) reminder_closing_one: [String; 3],
    pub(super) sign_off: String,
}

/// A word for each kind of item a statement lists.
#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub(super) struct ItemKinds {
    invoice: String,
    credit_note: String,
    bill: String,
    supplier_credit: String,
    voucher: String,
    payment: String,
    refund: String,
    other: String,
}

impl ItemKinds {
    pub(super) fn of(&self, kind: crate::api::OpenItemKind) -> &str {
        use crate::api::OpenItemKind;
        match kind {
            OpenItemKind::Invoice => &self.invoice,
            OpenItemKind::CreditNote => &self.credit_note,
            OpenItemKind::Bill => &self.bill,
            OpenItemKind::SupplierCredit => &self.supplier_credit,
            OpenItemKind::Voucher => &self.voucher,
            OpenItemKind::Payment => &self.payment,
            OpenItemKind::Refund => &self.refund,
            OpenItemKind::Other => &self.other,
        }
    }
}

/// A word for each kind of document Grev prints.
#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
struct ByKind {
    invoice: String,
    credit_note: String,
    quote: String,
    voucher: String,
}

impl ByKind {
    fn of(&self, kind: InvoiceKind) -> &str {
        match kind {
            InvoiceKind::CreditNote => &self.credit_note,
            InvoiceKind::Quote => &self.quote,
            InvoiceKind::Voucher => &self.voucher,
            _ => &self.invoice,
        }
    }
}

#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub(super) struct Words {
    draft: String,
    supply_date: String,
    due_date: String,
    valid_until: String,
    pub(super) customer_number: String,
    employee_number: String,
    order: String,
    reference: String,
    description: String,
    quantity: String,
    price: String,
    discount: String,
    tax: String,
    amount: String,
    net: String,
    rounding: String,
    total: String,
    paid: String,
    credited: String,
    due: String,
    vat: String,
    sales_tax: String,
    card: String,
    from: String,
    vat_id: String,
    buyer_vat_id: String,
    tax_number: String,
    registration: String,
    sales_tax_permit: String,
    iban: String,
    bic: String,
    email: String,
    phone: String,
    website: String,
    payment: String,
}

#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub(super) struct Sentences {
    pub(super) page: String,
    /// The days a line was for, from one to another; then one day by itself, and a first or a
    /// last day given without the other.
    pub(super) period: String,
    period_day: String,
    period_from: String,
    period_until: String,
    tax_on: String,
    /// An invoice's VAT in the currency of the country it is due in, where the invoice is in
    /// another: at `{one}` of one currency for `{rate}` in the other, and with no rate, for a
    /// document from GnuCash.
    country_vat: String,
    country_vat_no_rate: String,
    pay_by: String,
    pay_now: String,
    pay_discount: String,
    pay_reference: String,
    paid_in_full: String,
    /// What an invoice that came to less than nothing says: that the business owes the
    /// customer, and once nothing is left of it, that it is settled.
    we_owe: String,
    settled: String,
    credits: String,
    credited: String,
    /// What a credit note for less than nothing does, where the rest credit.
    charged: String,
    prices_include_tax: String,
    reimburse: String,
    /// What an employee whose claim came to less than nothing owes.
    pay_back: String,
}

/// As much of `amount` as can have been taken from `whole`: from none of it to all of it,
/// whichever side of nothing the whole is on.
pub(super) fn part_of(whole: i64, amount: i64) -> i64 {
    amount.clamp(whole.min(0), whole.max(0))
}

fn read_pack(text: &str) -> Result<WordsPack, String> {
    let pack: WordsPack = serde_json::from_str(text).map_err(|error| error.to_string())?;
    if pack.format != FORMAT {
        return Err(format!(
            "pack {} is in format {}, and this build reads {FORMAT}",
            pack.language, pack.format
        ));
    }
    Ok(pack)
}

/// The pack for a language, or English's where there is none.
pub(crate) fn pack_for(language: &str) -> &'static WordsPack {
    LOADED
        .iter()
        .find(|pack| pack.language == language)
        .unwrap_or(&LOADED[0])
}

/// Fills a pack's `{name}` places.
pub(super) fn fill(text: &str, values: &[(&str, &str)]) -> String {
    let mut filled = text.to_owned();
    for (name, value) in values {
        filled = filled.replace(&format!("{{{name}}}"), value);
    }
    filled
}

impl WordsPack {
    /// Decimal text, such as `-1234.5`, written this language's way: its digits grouped in
    /// thousands, and its own decimal sign.
    pub(super) fn decimal(&self, text: &str) -> String {
        let (sign, digits) = match text.strip_prefix('-') {
            Some(rest) => ("-", rest),
            None => ("", text),
        };
        let (whole, fraction) = match digits.split_once('.') {
            Some((whole, fraction)) => (whole, Some(fraction)),
            None => (digits, None),
        };
        let count = whole.chars().count();
        let mut grouped = String::with_capacity(whole.len() + count / 3 * self.group.len());
        for (place, digit) in whole.chars().enumerate() {
            if place > 0 && (count - place) % 3 == 0 {
                grouped.push_str(&self.group);
            }
            grouped.push(digit);
        }
        match fraction {
            Some(fraction) => format!("{sign}{grouped}{}{fraction}", self.decimal),
            None => format!("{sign}{grouped}"),
        }
    }

    /// An amount in a currency's smallest units.
    pub(super) fn figure(&self, minor: i64, scale: Scale) -> String {
        self.decimal(&money(minor, scale))
    }

    /// An amount with its currency's code.
    pub(super) fn money(&self, minor: i64, scale: Scale, currency: &str) -> String {
        fill(
            &self.money,
            &[
                ("amount", &self.figure(minor, scale)),
                ("currency", currency),
            ],
        )
    }

    /// An invoice's VAT in the currency of the country it is due in, and the rate it was posted
    /// at.
    fn country_vat(&self, vat: &StatedVat) -> PrintedTotal {
        let currency = vat.currency.code.as_str();
        let money = |figure: &str, currency: &str| {
            fill(
                &self.money,
                &[("amount", &self.decimal(figure)), ("currency", currency)],
            )
        };
        PrintedTotal {
            label: match &vat.rate {
                Some(rate) => fill(
                    &self.sentences.country_vat,
                    &[
                        ("currency", currency),
                        ("one", &money("1", &rate.from)),
                        ("rate", &money(&rate.rate, &rate.to)),
                    ],
                ),
                None => fill(
                    &self.sentences.country_vat_no_rate,
                    &[("currency", currency)],
                ),
            },
            value: money(&vat.amount, currency),
            strong: false,
        }
    }

    /// A rate as a percentage, such as `19%` or `6,5 %`.
    fn percent(&self, rate: Rate) -> String {
        fill(
            &self.percent,
            &[(
                "rate",
                &self.decimal(&rate.to_percent(Rate::MAX_PERCENT_PLACES)),
            )],
        )
    }

    pub(super) fn date(&self, date: Date, us: bool) -> String {
        let month = usize::try_from(date.month() - 1).unwrap_or_default();
        fill(
            if us { &self.date_us } else { &self.date },
            &[
                ("day", &date.day().to_string()),
                ("dd", &format!("{:02}", date.day())),
                ("month", self.months.get(month).map_or("", String::as_str)),
                ("mm", &format!("{:02}", date.month())),
                ("year", &date.year().to_string()),
            ],
        )
    }

    /// The days a line was for: one day, from one day to another, or only its first or its
    /// last day, where the other was not given. Nothing where it has neither.
    fn days(&self, from: Option<Date>, to: Option<Date>, us: bool) -> Option<String> {
        let date = |date: Date| self.date(date, us);
        let said = &self.sentences;
        match (from, to) {
            (Some(from), Some(to)) if from != to => Some(fill(
                &said.period,
                &[("from", &date(from)), ("to", &date(to))],
            )),
            (Some(day), Some(_)) => Some(fill(&said.period_day, &[("date", &date(day))])),
            (Some(from), None) => Some(fill(&said.period_from, &[("date", &date(from))])),
            (None, Some(to)) => Some(fill(&said.period_until, &[("date", &date(to))])),
            (None, None) => None,
        }
    }
}

/// The business's ids and how to reach it, for the foot of each page.
pub(super) fn footer_of(ours: &SideSnapshot, pack: &WordsPack) -> Vec<PrintedFact> {
    let mut footer = Vec::new();
    for (label, value) in [
        (&pack.words.vat_id, &ours.vat_id),
        (&pack.words.tax_number, &ours.tax_number),
        (&pack.words.registration, &ours.registration),
        (&pack.words.sales_tax_permit, &ours.sales_tax_permit),
        (&pack.words.phone, &ours.phone),
        (&pack.words.email, &ours.email),
        (&pack.words.website, &ours.website),
    ] {
        if !value.trim().is_empty() {
            footer.push(PrintedFact {
                label: label.clone(),
                value: value.trim().to_owned(),
            });
        }
    }
    footer
}

/// The account to pay the business into, each part with its label.
pub(super) fn bank_of(ours: &SideSnapshot, pack: &WordsPack) -> Vec<PrintedFact> {
    let mut bank = Vec::new();
    for (label, value) in [
        (&pack.words.iban, iban_text(&ours.iban)),
        (&pack.words.bic, ours.bic.trim().to_owned()),
    ] {
        if !value.is_empty() {
            bank.push(PrintedFact {
                label: label.clone(),
                value,
            });
        }
    }
    bank
}

/// DIN 5008's return line: the business's name and address on one line.
pub(super) fn return_address_of(ours: &SideSnapshot, address: &[String]) -> String {
    std::iter::once(ours.name.trim().to_owned())
        .chain(address.iter().cloned())
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" · ")
}

/// Exact decimal text with at least `places` after the point, so a price reads as money:
/// `85.5` as `85.50`, while `0.125` keeps its third place.
fn at_least(text: &str, places: usize) -> String {
    if places == 0 {
        return text.to_owned();
    }
    let (whole, fraction) = text.split_once('.').unwrap_or((text, ""));
    if fraction.len() >= places {
        return text.to_owned();
    }
    format!("{whole}.{fraction:0<places$}")
}

/// An IBAN as it is printed: in groups of four, as it is read out and typed.
fn iban_text(iban: &str) -> String {
    let compact: Vec<char> = iban
        .chars()
        .filter(|c| !c.is_whitespace())
        .map(|c| c.to_ascii_uppercase())
        .collect();
    compact
        .chunks(4)
        .map(|group| group.iter().collect::<String>())
        .collect::<Vec<_>>()
        .join(" ")
}

/// One side's address, line by line: its street lines, then its town written as its country
/// writes it, then its country where that is not `home`'s.
pub(super) fn address_of(side: &SideSnapshot, home: &str, pack: &WordsPack) -> Vec<String> {
    let mut lines: Vec<String> = side
        .lines
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_owned)
        .collect();
    let country = side.country.trim().to_uppercase();
    let (postcode, city, region) = (side.postcode.trim(), side.city.trim(), side.region.trim());
    if TOWN_FIRST.contains(&country.as_str()) {
        let place = [region, postcode]
            .iter()
            .filter(|part| !part.is_empty())
            .copied()
            .collect::<Vec<_>>()
            .join(" ");
        let town = match (city.is_empty(), place.is_empty()) {
            (false, false) => format!("{city}, {place}"),
            (false, true) => city.to_owned(),
            (true, _) => place,
        };
        if !town.is_empty() {
            lines.push(town);
        }
    } else if country == "GB" || country == "IE" {
        lines.extend(
            [city, region, postcode]
                .iter()
                .filter(|part| !part.is_empty())
                .map(|part| (*part).to_owned()),
        );
    } else {
        let town = format!("{postcode} {city}").trim().to_owned();
        if !town.is_empty() {
            lines.push(town);
        }
        if !region.is_empty() {
            lines.push(region.to_owned());
        }
    }
    if !country.is_empty() && !country.eq_ignore_ascii_case(home) {
        lines.push(pack.countries.get(&country).cloned().unwrap_or(country));
    }
    lines
}

/// What a picture of a document's media type is, as a file's extension Typst knows; none for a
/// kind it cannot show.
pub(crate) fn picture_extension(media_type: &str) -> Option<&'static str> {
    match media_type {
        "image/png" => Some("png"),
        "image/jpeg" => Some("jpg"),
        "image/gif" => Some("gif"),
        "image/webp" => Some("webp"),
        _ => None,
    }
}

impl App {
    /// The business's logo, as a document can show it: none where it has none, or where the
    /// document holding it has gone.
    pub(crate) fn logo_picture(&self, business: &BusinessRow) -> Result<Option<Picture>, AppError> {
        let Some(id) = business.logo else {
            return Ok(None);
        };
        let Some(row) = self.store.read().document(id)? else {
            return Ok(None);
        };
        let extension =
            picture_extension(&row.media_type).ok_or_else(|| AppError::BusinessLogo {
                title: display_title(&row),
            })?;
        let bytes = self
            .store
            .originals()
            .read(&row.hash, &row.media_type)
            .map_err(|_| AppError::OriginalMissing {
                title: display_title(&row),
            })?;
        Ok(Some(Picture { bytes, extension }))
    }

    /// Refuses a logo that is not a picture a document can show.
    pub(crate) fn check_logo(&self, logo: DocumentId) -> Result<(), AppError> {
        if let Some(row) = self.store.read().document(logo)?
            && picture_extension(&row.media_type).is_none()
        {
            return Err(AppError::BusinessLogo {
                title: display_title(&row),
            });
        }
        Ok(())
    }

    /// What a document says on paper, and the business's logo for it. Only what the business
    /// issues, quotes among them, and its employees' expense claims, are printed: a supplier's
    /// bill is their paper, not the business's.
    pub(crate) fn invoice_print(
        &self,
        invoice: &InvoiceRow,
    ) -> Result<(InvoicePrint, Option<Picture>), AppError> {
        let kind = kind_of(invoice)?;
        if !matches!(
            kind,
            InvoiceKind::Invoice
                | InvoiceKind::CreditNote
                | InvoiceKind::Quote
                | InvoiceKind::Voucher
        ) {
            return Err(AppError::InvoiceKindWrong {
                wanted: "an invoice, a credit note, a quote or an expense voucher",
                kind: kind.code(),
            });
        }
        let state = state_of(invoice)?;
        let draft = state == InvoiceState::Draft;
        let read = self.store.read();
        let business = read.business()?.ok_or(AppError::BusinessNotSetUp)?;
        let party = read
            .party(invoice.party)?
            .ok_or_else(|| AppError::ContactNotFound {
                reference: invoice.party.to_string(),
            })?;
        let index = AccountIndex::load(read)?;
        let currency = index.commodity(invoice.currency)?.clone();
        let scale = currency.scale;
        let code = currency.code.clone();

        // Who the two sides were: as kept when it was issued, or as they are now for a draft.
        // The business always heads the page; the other side is the customer, or for an
        // expense claim the employee.
        let kept = if draft {
            None
        } else {
            read.invoice_snapshot(invoice.id)?
        };
        let (ours, theirs) = match kept {
            Some(snapshot) => {
                let side = |json: &str| -> Result<SideSnapshot, AppError> {
                    serde_json::from_str(json).map_err(|error| {
                        AppError::Store(StoreError::Corrupt {
                            what: format!("a document's snapshot could not be read: {error}"),
                        })
                    })
                };
                let (seller, buyer) = (side(&snapshot.seller)?, side(&snapshot.buyer)?);
                match kind.side() {
                    InvoiceSide::Sales => (seller, buyer),
                    InvoiceSide::Purchases => (buyer, seller),
                }
            }
            None => (
                SideSnapshot::of_business(&business),
                SideSnapshot::of_party(&party, kind.role(), &business),
            ),
        };
        let language = if theirs.language.is_empty() {
            business.language.clone()
        } else {
            theirs.language.clone()
        };
        let pack = pack_for(&language);
        let home = ours.country.trim().to_uppercase();
        let us = home == "US";
        let date = |date: Date| pack.date(date, us);

        let page = self.invoice_view(&InvoiceRef {
            id: invoice.id.to_string(),
        })?;
        let lines = read.invoice_lines(invoice.id)?;
        let worked = self.work_out_document(invoice, &lines)?;

        // Each code's rate on the document: the sum of its parts', as kept once issued. A part
        // that is a fixed amount has none, and neither has a code of nothing else.
        let mut code_rates: Vec<(grev_domain::TaxCodeId, Rate)> = Vec::new();
        let mut add_rate = |code, rate: Rate| -> Result<(), AppError> {
            match code_rates.iter_mut().find(|(seen, _)| *seen == code) {
                Some((_, sum)) => *sum = sum.plus(rate)?,
                None => code_rates.push((code, rate)),
            }
            Ok(())
        };
        if draft {
            for (code, parts) in worked.taxed.codes.iter().zip(&worked.taxed.parts) {
                for value in parts.iter().filter_map(|(_, value)| *value) {
                    add_rate(
                        code.id,
                        if code.self_assessed {
                            Rate::ZERO
                        } else {
                            value
                        },
                    )?;
                }
            }
        } else {
            for tax in read.invoice_taxes(invoice.id)? {
                if !was_fixed(&tax) {
                    add_rate(tax.tax_code, Rate::new(tax.rate.0, tax.rate.1)?)?;
                }
            }
        }

        // The figures, with their signs. A credit note's read as credits under its title, not
        // below nought, so a total below nought is always of a document that came to less than
        // nothing.
        let (net, tax, rounding, total) = if draft {
            (
                worked.figures.net,
                worked.figures.tax,
                worked.figures.rounding,
                worked.figures.total,
            )
        } else {
            (invoice.net, invoice.tax, invoice.rounding, invoice.total)
        };

        let mut facts = Vec::new();
        let mut fact = |label: &str, value: String| {
            if !value.trim().is_empty() {
                facts.push(PrintedFact {
                    label: label.to_owned(),
                    value,
                });
            }
        };
        if !draft {
            fact(pack.numbers.of(kind), invoice.number.clone());
        }
        fact(pack.dates.of(kind), date(invoice.date));
        // A credit note gives the date of supply where the paper of what it credits does.
        let supplying = self.supplying(invoice)?;
        match supplying.supply_date {
            Some(supplied) => fact(&pack.words.supply_date, date(supplied)),
            None if pack.always_supply_date && kind != InvoiceKind::Voucher => {
                fact(&pack.words.supply_date, date(supplying.date));
            }
            None => {}
        }
        // A due date that is the document's own date goes without saying: the payment
        // sentence asks for payment on receipt. There is nothing to pay by any day where the
        // business owes the customer.
        if kind == InvoiceKind::Invoice
            && total >= 0
            && let Some(due) = page.due_date.as_deref()
            && let Ok(due) = due.parse::<Date>()
            && due > invoice.date
        {
            fact(&pack.words.due_date, date(due));
        }
        // A quote is good until the date it names.
        if kind == InvoiceKind::Quote
            && let Some(until) = invoice.due_date
        {
            fact(&pack.words.valid_until, date(until));
        }
        fact(
            if kind == InvoiceKind::Voucher {
                &pack.words.employee_number
            } else {
                &pack.words.customer_number
            },
            theirs.number.clone(),
        );
        fact(&pack.words.order, invoice.order_ref.clone());
        fact(&pack.words.reference, invoice.buyer_ref.clone());
        // The customer's VAT id, which a supply across a border, or a reverse charge, must
        // name beside the seller's.
        if kind != InvoiceKind::Voucher {
            fact(&pack.words.buyer_vat_id, theirs.vat_id.trim().to_owned());
        }

        let mut printed_lines = Vec::with_capacity(page.lines.len());
        for (place, line) in page.lines.iter().enumerate() {
            let day = |text: Option<&str>| text.and_then(|text| text.parse::<Date>().ok());
            let (from, to) = (
                day(line.period_from.as_deref()),
                day(line.period_to.as_deref()),
            );
            let mut detail = Vec::from_iter(pack.days(from, to, us));
            if line.card {
                detail.push(pack.words.card.clone());
            }
            let quantity = pack.decimal(&line.quantity);
            let tax = lines
                .get(place)
                .and_then(|row| row.tax_code)
                .and_then(|code| code_rates.iter().find(|(id, _)| *id == code))
                .map(|(_, rate)| pack.percent(*rate))
                .unwrap_or_default();
            printed_lines.push(PrintedLine {
                description: line.description.clone(),
                detail,
                quantity: if line.unit.is_empty() {
                    quantity
                } else {
                    format!("{quantity} {}", line.unit)
                },
                price: pack.decimal(&at_least(&line.price, usize::from(scale.places()))),
                discount: if line.discount.is_empty() {
                    String::new()
                } else {
                    pack.percent(Rate::parse_percent(&line.discount)?)
                },
                tax,
                amount: pack.decimal(&line.amount),
            });
        }

        let mut totals = vec![PrintedTotal {
            label: pack.words.net.clone(),
            value: pack.figure(net, scale),
            strong: false,
        }];
        // Tax by rate: a VAT rate under its word, a sales tax under each authority's name, and
        // one from GnuCash under its own, each with what it was charged on. A fixed amount was
        // charged on nothing.
        let codes = read.tax_codes()?;
        let rates = read.tax_rates()?;
        let mut by_rate: Vec<(String, Option<i64>, i64)> = Vec::new();
        let mut add_tax = |label: String, base: Option<i64>, amount: i64| match by_rate
            .iter_mut()
            .find(|(seen, _, _)| *seen == label)
        {
            Some((_, sum_base, sum_amount)) => {
                *sum_base = sum_base.zip(base).map(|(sum, base)| sum + base);
                *sum_amount += amount;
            }
            None => by_rate.push((label, base, amount)),
        };
        let label_of = |code: Option<&grev_store::TaxCodeRow>,
                        row: Option<&grev_store::TaxRateRow>,
                        rate: Option<Rate>|
         -> String {
            let name = row.map_or("", |row| row.name.as_str());
            let words = match code {
                Some(code) if !code.category.is_empty() => pack.words.vat.clone(),
                _ if name.is_empty() => pack.words.sales_tax.clone(),
                // Named after its account in GnuCash, it says what tax it is.
                _ if row.is_some_and(|row| row.pack == FROM_GNUCASH) => name.to_owned(),
                _ => format!("{}, {name}", pack.words.sales_tax),
            };
            match rate {
                Some(rate) => format!("{words} {}", pack.percent(rate)),
                None => words,
            }
        };
        if draft {
            for part in &worked.figures.taxes {
                let code = &worked.taxed.codes[part.code];
                let (rate_row, value) = &worked.taxed.parts[part.code][part.part];
                if code.self_assessed || value.is_none() {
                    continue;
                }
                add_tax(
                    label_of(Some(code), Some(rate_row), Some(part.rate)),
                    Some(part.base),
                    part.amount,
                );
            }
        } else {
            for row in read.invoice_taxes(invoice.id)? {
                let code = codes.iter().find(|code| code.id == row.tax_code);
                if code.is_some_and(|code| code.self_assessed) {
                    continue;
                }
                let rate = rates.iter().find(|rate| rate.id == row.tax_rate);
                if was_fixed(&row) {
                    add_tax(label_of(code, rate, None), None, row.amount);
                } else {
                    let value = Rate::new(row.rate.0, row.rate.1)?;
                    add_tax(
                        label_of(code, rate, Some(value)),
                        Some(row.base),
                        row.amount,
                    );
                }
            }
        }
        for (label, base, amount) in by_rate {
            totals.push(PrintedTotal {
                label: match base {
                    Some(base) => fill(
                        &pack.sentences.tax_on,
                        &[("tax", &label), ("base", &pack.figure(base, scale))],
                    ),
                    None => label,
                },
                value: pack.figure(amount, scale),
                strong: false,
            });
        }
        if rounding != 0 {
            totals.push(PrintedTotal {
                label: pack.words.rounding.clone(),
                value: pack.figure(rounding, scale),
                strong: false,
            });
        }
        if tax == 0 && rounding == 0 && totals.len() == 1 {
            // With no tax the net is the total: one figure says it.
            totals.clear();
        }
        // The total, and what is due, carry their currency; the figures above them do not.
        totals.push(PrintedTotal {
            label: pack.words.total.clone(),
            value: pack.money(total, scale, &code),
            strong: true,
        });

        // What is still open: below nought where it is owed the other way. A quote asks for
        // nothing yet.
        let open = if draft || kind == InvoiceKind::Quote {
            total
        } else {
            self.open_on(invoice)?
        };
        let mut payment = Vec::new();
        let mut bank = Vec::new();
        match kind {
            InvoiceKind::Invoice => {
                if !draft {
                    let credited: i64 = read
                        .invoices_crediting(invoice.id)?
                        .iter()
                        .filter(|credit| credit.state != InvoiceState::Draft.code())
                        .map(|credit| credit.total)
                        .sum();
                    let credited = part_of(total, credited);
                    let paid = part_of(total, total - open - credited);
                    if credited != 0 {
                        totals.push(PrintedTotal {
                            label: pack.words.credited.clone(),
                            value: pack.figure(credited, scale),
                            strong: false,
                        });
                    }
                    if paid != 0 {
                        totals.push(PrintedTotal {
                            label: pack.words.paid.clone(),
                            value: pack.figure(paid, scale),
                            strong: false,
                        });
                    }
                    if credited != 0 || paid != 0 {
                        totals.push(PrintedTotal {
                            label: pack.words.due.clone(),
                            value: pack.money(open, scale, &code),
                            strong: true,
                        });
                    }
                }
                if open == 0 && !draft {
                    payment.push(if total < 0 {
                        pack.sentences.settled.clone()
                    } else {
                        pack.sentences.paid_in_full.clone()
                    });
                } else if open < 0 {
                    payment.push(fill(
                        &pack.sentences.we_owe,
                        &[("amount", &pack.money(-open, scale, &code))],
                    ));
                } else {
                    let due = page
                        .due_date
                        .as_deref()
                        .and_then(|due| due.parse::<Date>().ok())
                        .unwrap_or(invoice.date);
                    let amount = pack.money(open, scale, &code);
                    payment.push(if due > invoice.date {
                        fill(
                            &pack.sentences.pay_by,
                            &[("amount", &amount), ("date", &date(due))],
                        )
                    } else {
                        fill(&pack.sentences.pay_now, &[("amount", &amount)])
                    });
                    // An early-payment discount, offered on the whole while nothing is paid.
                    if open == total
                        && let Some(terms_id) = invoice.terms
                        && let Some(row) = read.terms(terms_id)?
                    {
                        let terms = terms_of(&row);
                        if let Some(until) = terms.discount_until(invoice.date)
                            && !row.discount.is_zero()
                            && let Some(off) = row.discount.of(open, Rounding::HalfAwayFromZero)
                        {
                            payment.push(fill(
                                &pack.sentences.pay_discount,
                                &[
                                    ("date", &date(until)),
                                    ("percent", &pack.percent(row.discount)),
                                    ("amount", &pack.money(open - off, scale, &code)),
                                ],
                            ));
                        }
                    }
                    if !draft {
                        payment.push(fill(
                            &pack.sentences.pay_reference,
                            &[("number", &invoice.number)],
                        ));
                    }
                    if !ours.payment_words.trim().is_empty() {
                        payment.push(ours.payment_words.trim().to_owned());
                    }
                    bank = bank_of(&ours, pack);
                }
            }
            InvoiceKind::CreditNote => {
                if let Some(credits) = &page.credits
                    && let Ok(on) = credits.date.parse::<Date>()
                {
                    payment.push(fill(
                        &pack.sentences.credits,
                        &[("number", &credits.number), ("date", &date(on))],
                    ));
                }
                payment.push(if total < 0 {
                    pack.sentences.charged.clone()
                } else {
                    pack.sentences.credited.clone()
                });
            }
            InvoiceKind::Quote => {}
            _ => {
                if !draft && open != 0 {
                    let sentence = if open > 0 {
                        &pack.sentences.reimburse
                    } else {
                        &pack.sentences.pay_back
                    };
                    payment.push(fill(
                        sentence,
                        &[
                            ("name", &theirs.name),
                            ("amount", &pack.money(open.abs(), scale, &code)),
                        ],
                    ));
                }
            }
        }
        // Last, apart from the figures in the document's own currency that add up above it.
        if let Some(CountryVat::Stated(vat)) = &page.country_vat {
            totals.push(pack.country_vat(vat));
        }

        let mut notes = Vec::new();
        if invoice.prices_include_tax && tax != 0 {
            notes.push(pack.sentences.prices_include_tax.clone());
        }
        for (code_id, _) in &code_rates {
            if let Some(code) = codes.iter().find(|code| code.id == *code_id)
                && let Some(note) = note_in(&code.notes, &pack.language)
                && !notes.contains(&note)
            {
                notes.push(note);
            }
        }
        // A code with no rates, such as an exemption, has no tax kept: its note is still due.
        for row in &lines {
            if let Some(code_id) = row.tax_code
                && !code_rates.iter().any(|(id, _)| *id == code_id)
                && let Some(code) = codes.iter().find(|code| code.id == code_id)
                && let Some(note) = note_in(&code.notes, &pack.language)
                && !notes.contains(&note)
            {
                notes.push(note);
            }
        }
        if !invoice.notes.trim().is_empty() {
            notes.push(invoice.notes.trim().to_owned());
        }

        let footer = footer_of(&ours, pack);
        let seller_address = address_of(&ours, &home, pack);
        let return_address = return_address_of(&ours, &seller_address);
        let logo = self.logo_picture(&business)?;
        let print = InvoicePrint {
            id: invoice.id.to_string(),
            date: invoice.date.to_string(),
            language: pack.language.clone(),
            kind,
            draft,
            paper: if LETTER.contains(&home.as_str()) {
                "us-letter"
            } else {
                "a4"
            }
            .to_owned(),
            title: if draft {
                pack.drafts.of(kind)
            } else {
                pack.titles.of(kind)
            }
            .to_owned(),
            number: if draft {
                String::new()
            } else {
                invoice.number.clone()
            },
            logo: logo
                .as_ref()
                .map(|picture| format!("/logo.{}", picture.extension)),
            seller: PrintedParty {
                name: ours.name.trim().to_owned(),
                contact: ours.contact.trim().to_owned(),
                address: seller_address,
            },
            buyer: PrintedParty {
                name: theirs.name.trim().to_owned(),
                contact: theirs.contact.trim().to_owned(),
                address: address_of(&theirs, &home, pack),
            },
            buyer_label: if kind == InvoiceKind::Voucher {
                pack.words.from.clone()
            } else {
                String::new()
            },
            return_address,
            facts,
            heads: PrintedHeads {
                description: pack.words.description.clone(),
                quantity: pack.words.quantity.clone(),
                price: pack.words.price.clone(),
                discount: pack.words.discount.clone(),
                tax: pack.words.tax.clone(),
                amount: pack.words.amount.clone(),
            },
            discounts: printed_lines.iter().any(|line| !line.discount.is_empty()),
            taxes: printed_lines.iter().any(|line| !line.tax.is_empty()),
            lines: printed_lines,
            totals,
            payment,
            bank,
            notes,
            footer,
            page: pack.sentences.page.clone(),
            draft_mark: pack.words.draft.clone(),
        };
        // The bank's heading is kept for a template that wants it.
        let _ = &pack.words.payment;
        Ok((print, logo))
    }

    /// A document made into a file: its words, the book's own template or the built-in one,
    /// and the logo, handed to the printer; or, as an e-invoice, its data written and read
    /// back first. Answers the file and the name to offer it under.
    fn make_invoice_file(
        &self,
        invoice: &InvoiceRow,
        format: InvoiceFormat,
    ) -> Result<(Vec<u8>, String), AppError> {
        let (print, logo) = self.invoice_print(invoice)?;
        let template = self
            .store
            .read()
            .template(TemplateKind::Invoice.code())?
            .map(|row| row.content);
        let printer = || self.printer.as_ref().ok_or(AppError::PrinterMissing);
        let failed = |failure: PrintFailure| AppError::PrintTemplate {
            detail: failure.detail,
        };
        let bytes = match format {
            InvoiceFormat::Pdf => printer()?
                .document(&print, template.as_deref(), logo.as_ref())
                .map_err(failed)?,
            InvoiceFormat::FacturX | InvoiceFormat::Xrechnung => {
                // An e-invoice is the issued document's: a draft has no number to send, and a
                // quote asks for no payment.
                if state_of(invoice)? == InvoiceState::Draft {
                    return Err(AppError::InvoiceNotIssued);
                }
                if kind_of(invoice)? == InvoiceKind::Quote {
                    return Err(AppError::InvoiceKindWrong {
                        wanted: "an invoice or credit note",
                        kind: InvoiceKind::Quote.code(),
                    });
                }
                let profile = if format == InvoiceFormat::FacturX {
                    Profile::FacturX
                } else {
                    Profile::Xrechnung
                };
                let model = self.einvoice_with_words(invoice, profile, &print)?;
                let xml = self.einvoice_file(&model, profile)?;
                match profile {
                    Profile::FacturX => printer()?
                        .factur_x(&print, template.as_deref(), logo.as_ref(), &xml)
                        .map_err(failed)?,
                    Profile::Xrechnung => xml,
                }
            }
        };
        let stem = if print.number.is_empty() {
            format!("{} {}", print.title, print.buyer.name)
        } else {
            print.number.clone()
        };
        // A name any system can save a file under.
        let stem: String = stem
            .trim()
            .chars()
            .map(|c| {
                if c.is_control() || r#"<>:"/\|?*"#.contains(c) {
                    '-'
                } else {
                    c
                }
            })
            .collect();
        Ok((bytes, format!("{stem}.{}", format.extension())))
    }

    /// A document made into a file, with nothing recorded: the name to offer it under, and the
    /// file itself.
    pub fn invoice_file_bytes(
        &self,
        query: &InvoiceFileQuery,
    ) -> Result<(String, Vec<u8>), AppError> {
        let invoice = self.find_invoice(&query.id)?;
        let (bytes, file_name) = self.make_invoice_file(&invoice, query.format)?;
        Ok((file_name, bytes))
    }

    /// A document made into a file, with nothing recorded.
    pub fn invoice_file(&self, query: &InvoiceFileQuery) -> Result<InvoiceFileView, AppError> {
        let (file_name, bytes) = self.invoice_file_bytes(query)?;
        Ok(InvoiceFileView {
            file_name,
            media_type: query.format.media_type().to_owned(),
            content: STANDARD.encode(bytes),
        })
    }

    /// An issued invoice or credit note made into a file to send. The file is kept with the
    /// book as a filed document, tied to the document's transaction, unless the very same file
    /// was kept before; and the send is recorded, so that undoing it asks first.
    pub(crate) fn save_invoice_file(
        &mut self,
        request: &SaveInvoiceFile,
    ) -> Result<Done, AppError> {
        let invoice = self.find_invoice(&request.id)?;
        let kind = kind_of(&invoice)?;
        if kind.side() != InvoiceSide::Sales || kind == InvoiceKind::Template {
            return Err(AppError::InvoiceKindWrong {
                wanted: "an invoice, a credit note or a quote",
                kind: kind.code(),
            });
        }
        if state_of(&invoice)? == InvoiceState::Draft {
            return Err(AppError::InvoiceNotIssued);
        }
        let (bytes, file_name) = self.make_invoice_file(&invoice, request.format)?;
        let media_type = request.format.media_type();
        let hash = hash_of(&bytes);
        let read = self.store.read();
        let earlier = read.document_with_hash(&hash)?;
        let new_copy = match &earlier {
            Some(_) => None,
            None => {
                self.store.originals().keep(&hash, media_type, &bytes)?;
                Some(DocumentRow {
                    id: DocumentId::from_uuid(self.environment.new_uuid()),
                    kind: match kind {
                        InvoiceKind::CreditNote => StoredKind::CreditNote,
                        // A quote sent is kept as what it is: no invoice yet.
                        InvoiceKind::Quote => StoredKind::Other,
                        _ => StoredKind::Invoice,
                    },
                    state: DocumentState::Filed,
                    title: String::new(),
                    file_name: file_name.clone(),
                    media_type: media_type.to_owned(),
                    size: bytes.len() as u64,
                    hash,
                    issued_on: Some(invoice.date),
                    due_on: if kind == InvoiceKind::Invoice && invoice.total >= 0 {
                        invoice.due_date
                    } else {
                        None
                    },
                    supplier: read
                        .business()?
                        .map(|business| business.name)
                        .unwrap_or_default(),
                    number: Some(invoice.number.clone()),
                    currency: Some(invoice.currency),
                    total: Some(grev_domain::Amount::from_minor(invoice.total)),
                    tax: Some(grev_domain::Amount::from_minor(invoice.tax)),
                    notes: String::new(),
                    origin: DocumentOrigin::Added,
                    // Set from the change set's own moment below.
                    added_at: jiff::Timestamp::UNIX_EPOCH,
                    added_by: self.identity.actor.clone(),
                    superseded_by: None,
                })
            }
        };
        let copy = match (&earlier, &new_copy) {
            (Some(row), _) | (None, Some(row)) => row.id,
            (None, None) => unreachable!("a copy is either kept already or made"),
        };
        let link = DocumentLinkId::from_uuid(self.environment.new_uuid());
        let sent = InvoiceSentRow {
            id: InvoiceSentId::from_uuid(self.environment.new_uuid()),
            invoice: invoice.id,
            sent_at: self.environment.now(),
            how: "saved".to_owned(),
            format: request.format.code().to_owned(),
            document: Some(copy),
            note: String::new(),
        };
        let detail = self.document_detail(&invoice)?;
        let new = self.change(commands::INVOICE_SAVE_FILE, &detail);
        let added_at = new.stamp.at;
        let committed = self.store.write(&new, |writer| {
            if let Some(row) = &new_copy {
                writer.insert_document(&DocumentRow {
                    added_at,
                    ..row.clone()
                })?;
            }
            if let Some(txn) = invoice.txn {
                writer.link_document(link, copy, txn)?;
            }
            writer.insert_invoice_sent(&sent)
        })?;
        if let Some(row) = &new_copy {
            self.queue_unread(std::slice::from_ref(row));
        }
        Ok((
            CommandResult::InvoiceFileSaved(SavedInvoiceFile {
                id: invoice.id.to_string(),
                copy: copy.to_string(),
                file_name,
                media_type: media_type.to_owned(),
            }),
            committed.change_set,
            committed.tables,
        ))
    }

    /// Uses a template of the book's own, once it has set a sample document, or goes back to
    /// the one Grev comes with.
    pub(crate) fn set_template(&mut self, request: &SetTemplate) -> Result<Done, AppError> {
        let kind = request.kind;
        match &request.template {
            Some(file) => {
                let content = file.content.trim_start_matches('\u{feff}').to_owned();
                if content.trim().is_empty() {
                    return Err(AppError::PrintTemplate {
                        detail: "the file is empty".to_owned(),
                    });
                }
                if let Some(printer) = &self.printer {
                    printer
                        .document(&sample_print(), Some(&content), None)
                        .map_err(|failure| AppError::PrintTemplate {
                            detail: failure.detail,
                        })?;
                }
                let file_name = file.file_name.trim().to_owned();
                let new = self.change(commands::TEMPLATE_SET, &file_name);
                let row = TemplateRow {
                    id: TemplateId::from_uuid(self.environment.new_uuid()),
                    kind: kind.code().to_owned(),
                    file_name: file_name.clone(),
                    content,
                    added_at: new.stamp.at,
                };
                let committed = self.store.write(&new, |writer| writer.put_template(&row))?;
                Ok((
                    CommandResult::TemplateSet(TemplateSet {
                        kind,
                        file_name: Some(file_name),
                    }),
                    committed.change_set,
                    committed.tables,
                ))
            }
            None => {
                let result = CommandResult::TemplateSet(TemplateSet {
                    kind,
                    file_name: None,
                });
                if self.store.read().template(kind.code())?.is_none() {
                    return Ok((result, None, Vec::new()));
                }
                let new = self.change(commands::TEMPLATE_BUILT_IN, kind.code());
                let committed = self.store.write(&new, |writer| {
                    writer.delete_template(kind.code())?;
                    Ok::<_, StoreError>(())
                })?;
                Ok((result, committed.change_set, committed.tables))
            }
        }
    }

    /// The templates a kind of document can be set with: the book's own, and the built-in one.
    pub fn template_view(&self, query: &TemplateQuery) -> Result<TemplateView, AppError> {
        let own = self
            .store
            .read()
            .template(query.kind.code())?
            .map(|row| OwnTemplate {
                file_name: row.file_name,
                added_at: row.added_at.to_string(),
                content: row.content,
            });
        Ok(TemplateView {
            kind: query.kind,
            own,
            built_in: self
                .printer
                .as_ref()
                .and_then(|printer| printer.template(query.kind))
                .unwrap_or_default(),
        })
    }
}

/// What a tax code asks a document in `language` to say: its words in that language, or else
/// in English, or else in any.
fn note_in(notes: &str, language: &str) -> Option<String> {
    let notes: std::collections::BTreeMap<String, String> = serde_json::from_str(notes).ok()?;
    notes
        .get(language)
        .or_else(|| notes.get("en"))
        .or_else(|| notes.values().next())
        .map(|note| note.trim().to_owned())
        .filter(|note| !note.is_empty())
}

/// A made-up invoice a template is tried on before the book keeps it, with something in every
/// place a template reads.
pub(crate) fn sample_print() -> InvoicePrint {
    let fact = |label: &str, value: &str| PrintedFact {
        label: label.to_owned(),
        value: value.to_owned(),
    };
    InvoicePrint {
        id: "sample".to_owned(),
        date: "2027-01-15".to_owned(),
        language: "en".to_owned(),
        kind: InvoiceKind::Invoice,
        draft: false,
        paper: "a4".to_owned(),
        title: "Invoice".to_owned(),
        number: "INV-2027-0001".to_owned(),
        logo: None,
        seller: PrintedParty {
            name: "Sample Studio".to_owned(),
            contact: "Ana Example".to_owned(),
            address: vec!["1 Sample Street".to_owned(), "10115 Berlin".to_owned()],
        },
        buyer: PrintedParty {
            name: "Sample Customer".to_owned(),
            contact: String::new(),
            address: vec!["2 Example Road".to_owned(), "20095 Hamburg".to_owned()],
        },
        buyer_label: String::new(),
        return_address: "Sample Studio · 1 Sample Street · 10115 Berlin".to_owned(),
        facts: vec![
            fact("Invoice number", "INV-2027-0001"),
            fact("Invoice date", "15 January 2027"),
        ],
        heads: PrintedHeads {
            description: "Description".to_owned(),
            quantity: "Quantity".to_owned(),
            price: "Unit price".to_owned(),
            discount: "Discount".to_owned(),
            tax: "Tax".to_owned(),
            amount: "Amount".to_owned(),
        },
        discounts: true,
        taxes: true,
        lines: vec![PrintedLine {
            description: "Design work".to_owned(),
            detail: vec!["1 January 2027 to 15 January 2027".to_owned()],
            quantity: "10 hours".to_owned(),
            price: "85.00".to_owned(),
            discount: "10%".to_owned(),
            tax: "19%".to_owned(),
            amount: "765.00".to_owned(),
        }],
        totals: vec![
            PrintedTotal {
                label: "Net".to_owned(),
                value: "765.00".to_owned(),
                strong: false,
            },
            PrintedTotal {
                label: "VAT 19% on 765.00".to_owned(),
                value: "145.35".to_owned(),
                strong: false,
            },
            PrintedTotal {
                label: "Total".to_owned(),
                value: "910.35".to_owned(),
                strong: true,
            },
        ],
        payment: vec!["Please pay EUR 910.35 by 14 February 2027.".to_owned()],
        bank: vec![fact("IBAN", "DE00 0000 0000 0000 0000 00")],
        notes: vec!["Thank you.".to_owned()],
        footer: vec![fact("VAT ID", "DE000000000")],
        page: "Page {page} of {pages}".to_owned(),
        draft_mark: "Draft".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_pack_reads_and_says_the_same_things() {
        assert_eq!(LOADED.len(), PACKS.len());
        let languages: Vec<&str> = LOADED.iter().map(|pack| pack.language.as_str()).collect();
        assert_eq!(languages, ["en", "de"]);
        for pack in LOADED.iter() {
            assert!(pack.page_places_are_kept(), "{}", pack.language);
            assert!(pack.days_are_kept(), "{}", pack.language);
            assert!(pack.who_owes_is_said(), "{}", pack.language);
            assert!(pack.country_vat_is_said(), "{}", pack.language);
            assert_eq!(
                pack.countries.keys().collect::<Vec<_>>(),
                LOADED[0].countries.keys().collect::<Vec<_>>(),
                "{} names other countries than English",
                pack.language
            );
        }
    }

    impl WordsPack {
        fn page_places_are_kept(&self) -> bool {
            self.sentences.page.contains("{page}") && self.sentences.page.contains("{pages}")
        }

        fn days_are_kept(&self) -> bool {
            let said = &self.sentences;
            let open = [&said.period_day, &said.period_from, &said.period_until];
            said.period.contains("{from}")
                && said.period.contains("{to}")
                && open.iter().all(|sentence| sentence.contains("{date}"))
        }

        fn who_owes_is_said(&self) -> bool {
            let said = &self.sentences;
            let of_an_employee = [&said.reimburse, &said.pay_back];
            said.we_owe.contains("{amount}")
                && of_an_employee
                    .iter()
                    .all(|sentence| sentence.contains("{name}") && sentence.contains("{amount}"))
        }

        fn country_vat_is_said(&self) -> bool {
            let said = &self.sentences;
            ["{currency}", "{one}", "{rate}"]
                .iter()
                .all(|place| said.country_vat.contains(place))
                && said.country_vat_no_rate.contains("{currency}")
        }
    }

    #[test]
    fn vat_in_the_country_s_currency_is_said_with_its_rate() {
        let mut vat = StatedVat {
            currency: crate::api::CommodityView {
                id: String::new(),
                kind: crate::api::CommodityKind::Currency,
                code: "EUR".to_owned(),
                name: "Euro".to_owned(),
                scale: 2,
            },
            amount: "1752.60".to_owned(),
            rate: Some(crate::api::StatedRate {
                from: "EUR".to_owned(),
                to: "USD".to_owned(),
                rate: "1.0841".to_owned(),
            }),
        };
        let said = |vat: &StatedVat| {
            ["en", "de"].map(|language| {
                let line = pack_for(language).country_vat(vat);
                format!("{}: {}", line.label, line.value)
            })
        };
        assert_eq!(
            said(&vat),
            [
                "VAT in EUR, at EUR 1 = USD 1.0841: EUR 1,752.60",
                "USt. in EUR, Kurs 1 EUR = 1,0841 USD: 1.752,60 EUR",
            ]
        );
        // A document from GnuCash kept no rate.
        vat.rate = None;
        assert_eq!(
            said(&vat),
            ["VAT in EUR: EUR 1,752.60", "USt. in EUR: 1.752,60 EUR",]
        );
    }

    #[test]
    fn the_days_a_line_was_for_are_said_whichever_of_them_it_has() {
        let (en, de) = (pack_for("en"), pack_for("de"));
        let first = Some(Date::constant(2026, 12, 18));
        let last = Some(Date::constant(2027, 1, 8));
        let said = |from, to| {
            [
                en.days(from, to, true),
                en.days(from, to, false),
                de.days(from, to, false),
            ]
            .map(Option::unwrap_or_default)
        };
        assert_eq!(
            said(first, last),
            [
                "December 18, 2026 to January 8, 2027",
                "18 December 2026 to 8 January 2027",
                "18.12.2026 bis 08.01.2027",
            ]
        );
        assert_eq!(
            said(last, last),
            ["For January 8, 2027", "For 8 January 2027", "Am 08.01.2027"]
        );
        assert_eq!(
            said(first, None),
            [
                "From December 18, 2026",
                "From 18 December 2026",
                "Ab 18.12.2026"
            ]
        );
        assert_eq!(
            said(None, last),
            [
                "Until January 8, 2027",
                "Until 8 January 2027",
                "Bis 08.01.2027"
            ]
        );
        assert_eq!(en.days(None, None, true), None);
    }

    #[test]
    fn figures_and_dates_are_written_each_language_s_way() {
        let (en, de) = (pack_for("en"), pack_for("de"));
        let cents = Scale::new(2).unwrap();
        assert_eq!(en.figure(123_456_789, cents), "1,234,567.89");
        assert_eq!(de.figure(123_456_789, cents), "1.234.567,89");
        assert_eq!(en.figure(-50, cents), "-0.50");
        assert_eq!(en.money(91_035, cents, "EUR"), "EUR 910.35");
        assert_eq!(de.money(91_035, cents, "EUR"), "910,35 EUR");
        let rate = Rate::new(13, 200).unwrap();
        assert_eq!(en.percent(rate), "6.5%");
        assert_eq!(de.percent(rate), "6,5 %");
        let day = Date::constant(2027, 1, 5);
        assert_eq!(en.date(day, false), "5 January 2027");
        assert_eq!(en.date(day, true), "January 5, 2027");
        assert_eq!(de.date(day, false), "05.01.2027");
        assert_eq!(pack_for("fr").language, "en");
    }

    #[test]
    fn an_iban_is_printed_in_groups_of_four() {
        assert_eq!(
            iban_text("de00000000000000000000"),
            "DE00 0000 0000 0000 0000 00"
        );
        assert_eq!(
            iban_text(" DE00 0000 0000 0000 0000 00 "),
            "DE00 0000 0000 0000 0000 00"
        );
        assert_eq!(iban_text(""), "");
    }

    #[test]
    fn a_price_reads_as_money_without_losing_places() {
        assert_eq!(at_least("85.5", 2), "85.50");
        assert_eq!(at_least("85", 2), "85.00");
        assert_eq!(at_least("0.125", 2), "0.125");
        assert_eq!(at_least("12", 0), "12");
    }

    #[test]
    fn an_address_is_written_as_its_country_writes_it() {
        let en = pack_for("en");
        let side = |country: &str, region: &str| SideSnapshot {
            name: "Harbor Lane Bakery".to_owned(),
            lines: "12 Harbor Lane\nUnit 3".to_owned(),
            postcode: "98101".to_owned(),
            city: "Seattle".to_owned(),
            region: region.to_owned(),
            country: country.to_owned(),
            ..SideSnapshot::default()
        };
        assert_eq!(
            address_of(&side("US", "WA"), "US", en),
            ["12 Harbor Lane", "Unit 3", "Seattle, WA 98101"]
        );
        assert_eq!(
            address_of(&side("DE", ""), "DE", en),
            ["12 Harbor Lane", "Unit 3", "98101 Seattle"]
        );
        assert_eq!(
            address_of(&side("DE", ""), "US", en),
            ["12 Harbor Lane", "Unit 3", "98101 Seattle", "Germany"]
        );
        assert_eq!(
            address_of(&side("DE", ""), "US", pack_for("de"))
                .last()
                .unwrap(),
            "Deutschland"
        );
    }

    #[test]
    fn a_tax_code_s_words_come_in_the_document_s_language() {
        let notes = r#"{"de": "Steuerfrei.", "en": "Exempt."}"#;
        assert_eq!(note_in(notes, "de").as_deref(), Some("Steuerfrei."));
        assert_eq!(note_in(notes, "fr").as_deref(), Some("Exempt."));
        assert_eq!(note_in("{}", "en"), None);
        assert_eq!(note_in("", "en"), None);
    }
}
