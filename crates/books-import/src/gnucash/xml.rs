//! GnuCash's XML file format, plain or compressed.
//!
//! The file is read as a stream. Each commodity, account, transaction, scheduled
//! transaction, template, budget and price is gathered into a small tree of its own, read,
//! and dropped. So a book of any size is read in little memory.
//!
//! GnuCash matches elements by their prefixed names, `trn:split` and the like, and always
//! writes the same prefixes. This reader does the same.

use std::io::BufRead;
use std::path::Path;

use quick_xml::Reader;
use quick_xml::XmlVersion;
use quick_xml::events::{BytesRef, BytesStart, Event};

use books_domain::Date;
use jiff::Timestamp;

use super::{
    CommodityRef, DiscountKind, DiscountWhen, Format, GcAccount, GcAddress, GcBillTerm, GcBudget,
    GcBudgetAmount, GcCommodity, GcCustomer, GcEmployee, GcEntry, GcEntrySide, GcInvoice, GcJob,
    GcLot, GcOwner, GcPrice, GcRecurrence, GcSchedule, GcSplit, GcTaxLine, GcTaxTable, GcTemplate,
    GcTemplateSplit, GcTransaction, GcVendor, GnuCashBook, OwnerKind, Rational, TermKind,
    calendar_date, written_time,
};
use crate::error::ImportError;

/// One element and everything inside it.
#[derive(Debug, Default)]
struct Node {
    name: String,
    /// The `type` attribute, which says what a slot's value holds.
    kind: Option<String>,
    text: String,
    children: Vec<Node>,
}

impl Node {
    fn new(start: &BytesStart<'_>) -> Self {
        let kind = start
            .attributes()
            .flatten()
            .find(|attribute| attribute.key.as_ref() == "type")
            .and_then(|attribute| {
                attribute
                    .normalized_value(XmlVersion::Implicit1_0)
                    .ok()
                    .map(|value| value.into_owned())
            });
        Self {
            name: name_of(start),
            kind,
            text: String::new(),
            children: Vec::new(),
        }
    }

    fn child(&self, name: &str) -> Option<&Node> {
        self.children.iter().find(|child| child.name == name)
    }

    fn children_named<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Node> + 'a {
        self.children.iter().filter(move |child| child.name == name)
    }

    /// A child's text exactly as written.
    fn text_of(&self, name: &str) -> String {
        self.child(name)
            .map(|child| child.text.clone())
            .unwrap_or_default()
    }

    /// A child's text without surrounding space, for ids, codes and numbers.
    fn trimmed(&self, name: &str) -> String {
        self.child(name)
            .map(|child| child.text.trim().to_owned())
            .unwrap_or_default()
    }

    fn commodity_ref(&self, name: &str) -> Option<CommodityRef> {
        let reference = self.child(name)?;
        let space = reference.trimmed("cmdty:space");
        let code = reference.trimmed("cmdty:id");
        (!code.is_empty()).then_some(CommodityRef { space, code })
    }

    /// The value of a top-level slot that holds a frame of further slots.
    fn frame(&self, slots: &str, key: &str) -> Option<&Node> {
        let slots = self.child(slots)?;
        let slot = slots
            .children_named("slot")
            .find(|slot| slot.trimmed("slot:key") == key)?;
        let value = slot.child("slot:value")?;
        (value.kind.as_deref() == Some("frame")).then_some(value)
    }

    /// The value of a top-level slot, as text: a string or number as written, a calendar
    /// date's `YYYY-MM-DD`, or a moment as written.
    fn slot(&self, slots: &str, key: &str) -> Option<String> {
        let slots = self.child(slots)?;
        let slot = slots
            .children_named("slot")
            .find(|slot| slot.trimmed("slot:key") == key)?;
        value_text(slot.child("slot:value")?)
    }

    /// The value of a slot inside frames, by its path: `gncInvoice/invoice-guid` is the slot
    /// `invoice-guid` in the frame `gncInvoice`.
    fn slot_at(&self, slots: &str, path: &str) -> Option<String> {
        let mut level = self.child(slots)?;
        let mut keys = path.split('/').peekable();
        while let Some(key) = keys.next() {
            let value = level
                .children_named("slot")
                .find(|slot| slot.trimmed("slot:key") == key)?
                .child("slot:value")?;
            if keys.peek().is_none() {
                return value_text(value);
            }
            if value.kind.as_deref() != Some("frame") {
                return None;
            }
            level = value;
        }
        None
    }

    /// The slots in a frame, by key, as text.
    fn frame_texts(&self) -> impl Iterator<Item = (String, String)> + '_ {
        self.children_named("slot").filter_map(|slot| {
            Some((
                slot.trimmed("slot:key"),
                value_text(slot.child("slot:value")?)?,
            ))
        })
    }

    /// The frame a slot here holds, by key.
    fn frame_named(&self, key: &str) -> Option<&Node> {
        self.children_named("slot")
            .find(|slot| slot.trimmed("slot:key") == key)?
            .child("slot:value")
            .filter(|value| value.kind.as_deref() == Some("frame"))
    }

    /// A child that names another record by its guid.
    fn guid_of(&self, name: &str) -> Option<String> {
        Some(self.trimmed(name)).filter(|guid| !guid.is_empty())
    }

    /// A child that holds `1` or `0`.
    fn flag(&self, name: &str, otherwise: bool) -> bool {
        self.trimmed(name)
            .parse::<i64>()
            .map_or(otherwise, |number| number != 0)
    }

    /// An amount a child holds. GnuCash leaves out an amount of nought, so a missing one is
    /// nought; one that cannot be read is `None`.
    fn amount(&self, name: &str) -> Option<Rational> {
        match self.child(name) {
            Some(child) => Rational::parse(&child.text),
            None => Some(Rational::ZERO),
        }
    }

    /// The date of a child that holds a moment, as written.
    fn moment(&self, name: &str) -> Option<(Date, Timestamp)> {
        written_time(&self.child(name)?.trimmed("ts:date"))
    }

    /// A customer, job, vendor or employee a child names.
    fn owner(&self, name: &str) -> Option<GcOwner> {
        let owner = self.child(name)?;
        Some(GcOwner {
            kind: OwnerKind::from_name(&owner.trimmed("owner:type"))?,
            guid: owner.guid_of("owner:id")?,
        })
    }

    fn address(&self, name: &str) -> GcAddress {
        let Some(address) = self.child(name) else {
            return GcAddress::default();
        };
        GcAddress {
            name: address.text_of("addr:name"),
            lines: [
                address.text_of("addr:addr1"),
                address.text_of("addr:addr2"),
                address.text_of("addr:addr3"),
                address.text_of("addr:addr4"),
            ],
            phone: address.text_of("addr:phone"),
            fax: address.text_of("addr:fax"),
            email: address.text_of("addr:email"),
        }
    }
}

/// A slot's value as text: a string or number as written, a calendar date's `YYYY-MM-DD`, or
/// a moment as written. A frame or a list has none.
fn value_text(value: &Node) -> Option<String> {
    match value.kind.as_deref() {
        Some("gdate") => value.child("gdate").map(|date| date.text.trim().to_owned()),
        Some("timespec") => value
            .child("ts:date")
            .map(|date| date.text.trim().to_owned()),
        Some("frame") | Some("list") => None,
        _ => Some(value.text.clone()),
    }
}

/// The business records read as whole elements. Orders are only counted.
const BUSINESS_RECORDS: &[&str] = &[
    "gnc:GncCustomer",
    "gnc:GncVendor",
    "gnc:GncEmployee",
    "gnc:GncJob",
    "gnc:GncInvoice",
    "gnc:GncEntry",
    "gnc:GncTaxTable",
    "gnc:GncBillTerm",
];

pub(super) fn read(
    source: impl BufRead,
    format: Format,
    path: &Path,
) -> Result<GnuCashBook, ImportError> {
    let mut reader = Reader::from_reader(source);
    reader.config_mut().expand_empty_elements = true;

    let mut book = GnuCashBook::new(format);
    let mut buffer = Vec::new();
    let mut path_names: Vec<String> = Vec::new();
    let mut building: Vec<Node> = Vec::new();
    // The depth of the price database's element, while inside it.
    let mut prices: Option<usize> = None;
    // The depth of the template transactions' element, while inside it.
    let mut templates: Option<usize> = None;
    let mut saw_root = false;

    loop {
        let event = reader.read_event_into(&mut buffer).map_err(|error| {
            ImportError::damaged(format!(
                "the XML could not be read near byte {}: {error}",
                reader.buffer_position()
            ))
        })?;
        match event {
            Event::Start(start) => {
                let name = name_of(&start);
                let depth = path_names.len();
                if depth == 0 {
                    match name.as_str() {
                        "gnc-v2" => saw_root = true,
                        "gnc" => return Err(ImportError::FirstFormat),
                        _ => {
                            return Err(ImportError::NotGnuCash {
                                path: path.to_owned(),
                            });
                        }
                    }
                } else if !building.is_empty() {
                    building.push(Node::new(&start));
                } else if templates.is_some_and(|at| depth == at + 1) {
                    // Template accounts are only where templates post. The transactions are
                    // what scheduled transactions are made from.
                    if name == "gnc:transaction" {
                        building.push(Node::new(&start));
                    }
                } else if let Some(at) = prices {
                    if depth == at + 1 && name == "price" {
                        building.push(Node::new(&start));
                    }
                } else if holds_records(&path_names) {
                    match name.as_str() {
                        "gnc:commodity" | "gnc:account" | "gnc:transaction"
                        | "gnc:schedxaction" | "gnc:budget" | "book:slots" => {
                            building.push(Node::new(&start));
                        }
                        record if BUSINESS_RECORDS.contains(&record) => {
                            building.push(Node::new(&start));
                        }
                        "gnc:GncOrder" => book.business.orders += 1,
                        "gnc:pricedb" => prices = Some(depth),
                        "gnc:template-transactions" => templates = Some(depth),
                        "gnc:book" | "gnc:count-data" | "book:id" => {}
                        other => {
                            let left = &mut book.left_behind;
                            match other.strip_prefix("gnc:Gnc") {
                                Some(business) => {
                                    *left.business.entry(business.to_owned()).or_default() += 1;
                                }
                                None => *left.other.entry(other.to_owned()).or_default() += 1,
                            }
                        }
                    }
                }
                path_names.push(name);
            }
            Event::End(_) => {
                path_names.pop();
                if let Some(node) = building.pop() {
                    match building.last_mut() {
                        Some(parent) => parent.children.push(node),
                        None if templates.is_some() => take_template(&mut book, &node),
                        None => take(&mut book, &node)?,
                    }
                } else if templates == Some(path_names.len()) {
                    templates = None;
                } else if prices == Some(path_names.len()) {
                    prices = None;
                }
            }
            Event::Text(text) => {
                if let Some(node) = building.last_mut() {
                    node.text.push_str(&text.xml10_content());
                }
            }
            Event::CData(data) => {
                if let Some(node) = building.last_mut() {
                    node.text.push_str(&data.into_inner());
                }
            }
            Event::GeneralRef(reference) => {
                if let Some(node) = building.last_mut() {
                    node.text.push(resolve(&reference)?);
                }
            }
            Event::Eof => break,
            _ => {}
        }
        buffer.clear();
    }

    if !saw_root {
        return Err(ImportError::NotGnuCash {
            path: path.to_owned(),
        });
    }
    if !path_names.is_empty() {
        return Err(ImportError::damaged("the file ends part way through"));
    }
    Ok(book)
}

/// Whether elements directly inside this path are records: commodities, accounts and so
/// on. They sit inside `gnc:book`, or, in files from before books existed, directly
/// inside the root.
fn holds_records(path: &[String]) -> bool {
    match path {
        [_root] => true,
        [_root, book] => book == "gnc:book",
        _ => false,
    }
}

fn name_of(start: &BytesStart<'_>) -> String {
    start.name().as_ref().to_owned()
}

/// The character an entity or character reference stands for.
fn resolve(reference: &BytesRef<'_>) -> Result<char, ImportError> {
    if reference.is_char_ref() {
        return reference.resolve_char_ref().ok().flatten().ok_or_else(|| {
            ImportError::damaged("the XML holds a character reference that stands for nothing")
        });
    }
    match reference.xml10_content().as_ref() {
        "amp" => Ok('&'),
        "lt" => Ok('<'),
        "gt" => Ok('>'),
        "quot" => Ok('"'),
        "apos" => Ok('\''),
        other => Err(ImportError::damaged(format!(
            "the XML refers to an entity `{other}` that it does not define"
        ))),
    }
}

/// Reads one finished record into the book.
fn take(book: &mut GnuCashBook, node: &Node) -> Result<(), ImportError> {
    match node.name.as_str() {
        "gnc:commodity" => {
            let space = node.trimmed("cmdty:space");
            let code = node.trimmed("cmdty:id");
            if code.is_empty() {
                return Ok(());
            }
            let name = node.text_of("cmdty:name");
            book.commodities.push(GcCommodity {
                reference: CommodityRef { space, code },
                name,
                fraction: node.trimmed("cmdty:fraction").parse().ok(),
                identifier: node.trimmed("cmdty:xcode"),
                // GnuCash writes the element, empty, when it fetches the commodity's prices.
                get_quotes: node.child("cmdty:get_quotes").is_some(),
            });
        }
        "price" => {
            let written = node
                .child("price:time")
                .and_then(|time| written_time(&time.trimmed("ts:date")));
            book.prices.push(GcPrice {
                guid: node.trimmed("price:id"),
                commodity: node.commodity_ref("price:commodity"),
                currency: node.commodity_ref("price:currency"),
                date: written.map(|(date, _)| date),
                time: written.map(|(_, moment)| moment),
                source: node.trimmed("price:source"),
                value: Rational::parse(&node.trimmed("price:value")),
            });
        }
        "gnc:account" => {
            let flag = |name: &str| {
                node.slot("act:slots", name)
                    .is_some_and(|value| value.trim() == "true")
                    || node.trimmed(&format!("act:{name}")) == "true"
            };
            if let Some(lots) = node.child("act:lots") {
                for lot in lots.children_named("gnc:lot") {
                    let said = |key: &str| {
                        lot.slot("lot:slots", key)
                            .is_some_and(|text| !text.trim().is_empty())
                    };
                    let owner = lot
                        .slot_at("lot:slots", "gncOwner/owner-type")
                        .and_then(|kind| kind.trim().parse::<i64>().ok())
                        .and_then(OwnerKind::from_number)
                        .zip(
                            lot.slot_at("lot:slots", "gncOwner/owner-guid")
                                .map(|guid| guid.trim().to_owned())
                                .filter(|guid| !guid.is_empty()),
                        )
                        .map(|(kind, guid)| GcOwner { kind, guid });
                    book.lots.push(GcLot {
                        guid: lot.trimmed("lot:id"),
                        account: node.trimmed("act:id"),
                        titled: said("title") || said("notes"),
                        invoice: lot
                            .slot_at("lot:slots", "gncInvoice/invoice-guid")
                            .map(|guid| guid.trim().to_owned())
                            .filter(|guid| !guid.is_empty()),
                        owner,
                    });
                }
            }
            book.accounts.push(GcAccount {
                guid: node.trimmed("act:id"),
                name: node.text_of("act:name"),
                account_type: node.trimmed("act:type"),
                commodity: node.commodity_ref("act:commodity"),
                code: node.text_of("act:code"),
                description: node.text_of("act:description"),
                notes: node.slot("act:slots", "notes").unwrap_or_default(),
                parent: Some(node.trimmed("act:parent")).filter(|parent| !parent.is_empty()),
                placeholder: flag("placeholder"),
                hidden: flag("hidden"),
            });
        }
        "gnc:transaction" => {
            let posted_text = node
                .child("trn:date-posted")
                .map(|date| date.trimmed("ts:date"))
                .unwrap_or_default();
            // GnuCash also keeps the calendar date of posting in a slot, which is exact
            // whatever the time zone. It is preferred when present.
            let posted = node
                .slot("trn:slots", "date-posted")
                .and_then(|date| calendar_date(&date))
                .or_else(|| written_time(&posted_text).map(|(date, _)| date));
            let entered = node
                .child("trn:date-entered")
                .and_then(|date| written_time(&date.trimmed("ts:date")))
                .map(|(_, moment)| moment);

            let splits: Vec<GcSplit> = node
                .child("trn:splits")
                .map(|splits| {
                    splits
                        .children_named("trn:split")
                        .map(|split| GcSplit {
                            guid: split.trimmed("split:id"),
                            account: split.trimmed("split:account"),
                            memo: split.text_of("split:memo"),
                            action: split.text_of("split:action"),
                            state: split
                                .trimmed("split:reconciled-state")
                                .chars()
                                .next()
                                .unwrap_or('n'),
                            value: Rational::parse(&split.trimmed("split:value")),
                            quantity: Rational::parse(&split.trimmed("split:quantity")),
                            lot: Some(split.trimmed("split:lot")).filter(|lot| !lot.is_empty()),
                            gains_source: split
                                .slot("split:slots", "gains-source")
                                .map(|guid| guid.trim().to_owned())
                                .filter(|guid| !guid.is_empty()),
                        })
                        .collect()
                })
                .unwrap_or_default();
            let voided = node.slot("trn:slots", "void-reason").is_some()
                || splits.iter().any(|split| split.state == 'v');

            book.transactions.push(GcTransaction {
                guid: node.trimmed("trn:id"),
                currency: node.commodity_ref("trn:currency"),
                number: node.text_of("trn:num"),
                posted,
                entered,
                description: node.text_of("trn:description"),
                notes: node.slot("trn:slots", "notes").unwrap_or_default(),
                voided,
                closing: node
                    .slot("trn:slots", "book_closing")
                    .is_some_and(|value| value.trim().parse::<i64>().is_ok_and(|n| n != 0)),
                invoice: node
                    .slot_at("trn:slots", "gncInvoice/invoice-guid")
                    .map(|guid| guid.trim().to_owned())
                    .filter(|guid| !guid.is_empty()),
                due: node
                    .slot("trn:slots", "trans-date-due")
                    .and_then(|due| written_time(&due))
                    .map(|(date, _)| date),
                kind: node
                    .slot("trn:slots", "trans-txn-type")
                    .and_then(|kind| kind.trim().chars().next()),
                splits,
            });
        }
        "gnc:GncCustomer" => book.business.customers.push(GcCustomer {
            guid: node.trimmed("cust:guid"),
            id: node.trimmed("cust:id"),
            name: node.text_of("cust:name"),
            address: node.address("cust:addr"),
            ship_address: node.address("cust:shipaddr"),
            notes: node.text_of("cust:notes"),
            active: node.flag("cust:active", true),
            discount: node.amount("cust:discount"),
            credit_limit: node.amount("cust:credit"),
            currency: node
                .commodity_ref("cust:currency")
                .or_else(|| node.commodity_ref("cust:commodity")),
            terms: node.guid_of("cust:terms"),
            tax_included: node.trimmed("cust:taxincluded"),
            own_tax: node.flag("cust:use-tt", false),
            tax_table: node
                .flag("cust:use-tt", false)
                .then(|| node.guid_of("cust:taxtable"))
                .flatten(),
        }),
        "gnc:GncVendor" => book.business.vendors.push(GcVendor {
            guid: node.trimmed("vendor:guid"),
            id: node.trimmed("vendor:id"),
            name: node.text_of("vendor:name"),
            address: node.address("vendor:addr"),
            notes: node.text_of("vendor:notes"),
            active: node.flag("vendor:active", true),
            currency: node
                .commodity_ref("vendor:currency")
                .or_else(|| node.commodity_ref("vendor:commodity")),
            terms: node.guid_of("vendor:terms"),
            tax_included: node.trimmed("vendor:taxincluded"),
            own_tax: node.flag("vendor:use-tt", false),
            tax_table: node
                .flag("vendor:use-tt", false)
                .then(|| node.guid_of("vendor:taxtable"))
                .flatten(),
        }),
        "gnc:GncEmployee" => book.business.employees.push(GcEmployee {
            guid: node.trimmed("employee:guid"),
            id: node.trimmed("employee:id"),
            username: node.text_of("employee:username"),
            address: node.address("employee:addr"),
            active: node.flag("employee:active", true),
            currency: node
                .commodity_ref("employee:currency")
                .or_else(|| node.commodity_ref("employee:commodity")),
            card_account: node.guid_of("employee:ccard"),
            rate: node.amount("employee:rate"),
        }),
        "gnc:GncJob" => book.business.jobs.push(GcJob {
            guid: node.trimmed("job:guid"),
            id: node.trimmed("job:id"),
            name: node.text_of("job:name"),
            reference: node.text_of("job:reference"),
            active: node.flag("job:active", true),
            owner: node.owner("job:owner"),
            rate: node
                .slot("job:slots", "job-rate")
                .and_then(|rate| Rational::parse(&rate)),
        }),
        "gnc:GncBillTerm" => {
            let (kind, figures) =
                match (node.child("billterm:days"), node.child("billterm:proximo")) {
                    (_, Some(proximo)) => (TermKind::Proximo, Some((proximo, "bt-prox"))),
                    (Some(days), None) => (TermKind::Days, Some((days, "bt-days"))),
                    (None, None) => (TermKind::Days, None),
                };
            let number = |name: &str| {
                figures
                    .and_then(|(node, prefix)| {
                        node.trimmed(&format!("{prefix}:{name}")).parse().ok()
                    })
                    .unwrap_or(0)
            };
            let (due, discount_days) = match kind {
                TermKind::Days => (number("due-days"), number("disc-days")),
                TermKind::Proximo => (number("due-day"), number("disc-day")),
            };
            book.business.terms.push(GcBillTerm {
                guid: node.trimmed("billterm:guid"),
                name: node.text_of("billterm:name"),
                description: node.text_of("billterm:desc"),
                hidden: node.flag("billterm:invisible", false),
                parent: node.guid_of("billterm:parent"),
                kind,
                due_days: due,
                discount_days,
                discount: match figures {
                    Some((node, prefix)) => node.amount(&format!("{prefix}:discount")),
                    None => Some(Rational::ZERO),
                },
                cutoff: number("cutoff-day"),
            });
        }
        "gnc:GncTaxTable" => book.business.tax_tables.push(GcTaxTable {
            guid: node.trimmed("taxtable:guid"),
            name: node.text_of("taxtable:name"),
            hidden: node.flag("taxtable:invisible", false),
            parent: node.guid_of("taxtable:parent"),
            lines: node
                .child("taxtable:entries")
                .map(|entries| {
                    entries
                        .children_named("gnc:GncTaxTableEntry")
                        .filter_map(|line| {
                            Some(GcTaxLine {
                                account: line.guid_of("tte:acct")?,
                                amount: line.amount("tte:amount")?,
                                percent: line.trimmed("tte:type") != "VALUE",
                            })
                        })
                        .collect()
                })
                .unwrap_or_default(),
        }),
        "gnc:GncInvoice" => book.business.invoices.push(GcInvoice {
            guid: node.trimmed("invoice:guid"),
            id: node.trimmed("invoice:id"),
            owner: node.owner("invoice:owner"),
            opened: node.moment("invoice:opened").map(|(date, _)| date),
            posted: node.moment("invoice:posted").map(|(date, _)| date),
            terms: node.guid_of("invoice:terms"),
            billing_id: node.text_of("invoice:billing_id"),
            notes: node.text_of("invoice:notes"),
            active: node.flag("invoice:active", true),
            currency: node
                .commodity_ref("invoice:currency")
                .or_else(|| node.commodity_ref("invoice:commodity")),
            posted_txn: node.guid_of("invoice:posttxn"),
            posted_lot: node.guid_of("invoice:postlot"),
            posted_account: node.guid_of("invoice:postacc"),
            bill_to: node.owner("invoice:billto"),
            charge_amount: node.amount("invoice:charge-amt"),
            credit_note: node
                .slot("invoice:slots", "credit-note")
                .is_some_and(|value| value.trim().parse::<i64>().is_ok_and(|n| n != 0)),
        }),
        "gnc:GncEntry" => book.business.entries.push(entry(node)),
        "gnc:schedxaction" => {
            let date = |name: &str| {
                node.child(name)
                    .and_then(|element| element.child("gdate"))
                    .and_then(|date| calendar_date(&date.text))
            };
            let recurrences = node
                .child("sx:schedule")
                .map(|schedule| {
                    schedule
                        .children_named("gnc:recurrence")
                        .map(recurrence)
                        .collect()
                })
                .unwrap_or_default();
            book.schedules.push(GcSchedule {
                guid: node.trimmed("sx:id"),
                name: node.text_of("sx:name"),
                enabled: node.trimmed("sx:enabled") != "n",
                auto_create: node.trimmed("sx:autoCreate") == "y",
                advance_days: node.trimmed("sx:advanceCreateDays").parse().unwrap_or(0),
                start: date("sx:start"),
                last: date("sx:last"),
                end: date("sx:end"),
                occurrences: node.trimmed("sx:num-occur").parse().ok(),
                remaining: node.trimmed("sx:rem-occur").parse().ok(),
                recurrences,
                template_account: node.trimmed("sx:templ-acct"),
            });
        }
        "gnc:budget" => {
            // The amounts are kept in a frame of slots for each account, by its guid, holding
            // a slot for each period, by its number. Notes on them sit apart, under `notes`.
            let mut amounts = Vec::new();
            if let Some(slots) = node.child("bgt:slots") {
                for slot in slots.children_named("slot") {
                    let account = slot.trimmed("slot:key");
                    let Some(frame) = slot
                        .child("slot:value")
                        .filter(|value| value.kind.as_deref() == Some("frame"))
                    else {
                        continue;
                    };
                    if account == "notes" {
                        continue;
                    }
                    for period in frame.children_named("slot") {
                        let (Ok(number), Some(amount)) = (
                            period.trimmed("slot:key").parse::<i64>(),
                            period
                                .child("slot:value")
                                .and_then(|value| Rational::parse(&value.text)),
                        ) else {
                            continue;
                        };
                        amounts.push(GcBudgetAmount {
                            account: account.clone(),
                            period: number,
                            amount,
                        });
                    }
                }
            }
            book.budgets.push(GcBudget {
                guid: node.trimmed("bgt:id"),
                name: node.text_of("bgt:name"),
                description: node.text_of("bgt:description"),
                periods: node.trimmed("bgt:num-periods").parse().unwrap_or(0),
                recurrence: node.child("bgt:recurrence").map(recurrence),
                amounts,
            });
        }
        "book:slots" => {
            // The features a book uses are listed in a frame of slots, each by its name.
            let features = node
                .children_named("slot")
                .find(|slot| slot.trimmed("slot:key") == "features")
                .and_then(|slot| slot.child("slot:value"));
            if let Some(features) = features {
                book.features.extend(
                    features
                        .children_named("slot")
                        .map(|feature| feature.trimmed("slot:key")),
                );
            }
            // The business features' counters, their formats, and the firm's own details.
            let business = &mut book.business;
            if let Some(counters) = node.frame_named("counters") {
                business.counters.extend(
                    counters
                        .frame_texts()
                        .filter_map(|(name, value)| Some((name, value.trim().parse().ok()?))),
                );
            }
            if let Some(formats) = node.frame_named("counter_formats") {
                business.counter_formats.extend(formats.frame_texts());
            }
            if let Some(options) = node
                .frame_named("options")
                .and_then(|options| options.frame_named("Business"))
            {
                business.options.extend(options.frame_texts());
            }
        }
        _ => {}
    }
    Ok(())
}

/// One line of a document. Files from before GnuCash kept a bill's figures apart wrote one
/// set of elements; their account belongs to whichever document the entry is on.
fn entry(node: &Node) -> GcEntry {
    let discount_kind = |name: &str| match node.trimmed(name).as_str() {
        "VALUE" => DiscountKind::Value,
        _ => DiscountKind::Percent,
    };
    let discount_when = |name: &str| match node.trimmed(name).as_str() {
        "SAMETIME" => DiscountWhen::WithTax,
        "POSTTAX" => DiscountWhen::AfterTax,
        _ => DiscountWhen::BeforeTax,
    };
    let invoice = node.guid_of("entry:invoice");
    let bill = node.guid_of("entry:bill");
    let older = node.child("entry:price").is_some() || node.child("entry:acct").is_some();
    let mut sale = GcEntrySide {
        account: node.guid_of("entry:i-acct"),
        price: node.amount("entry:i-price"),
        taxable: node.flag("entry:i-taxable", true),
        tax_included: node.flag("entry:i-taxincluded", false),
        tax_table: node.guid_of("entry:i-taxtable"),
        discount: node.amount("entry:i-discount"),
        discount_kind: discount_kind("entry:i-disc-type"),
        discount_when: discount_when("entry:i-disc-how"),
    };
    let mut purchase = GcEntrySide {
        account: node.guid_of("entry:b-acct"),
        price: node.amount("entry:b-price"),
        taxable: node.flag("entry:b-taxable", true),
        tax_included: node.flag("entry:b-taxincluded", false),
        tax_table: node.guid_of("entry:b-taxtable"),
        ..GcEntrySide::default()
    };
    if older {
        // GnuCash reads an older file's one price as both sides', and its other figures as the
        // sale's.
        if node.child("entry:price").is_some() {
            let price = node.amount("entry:price");
            if node.child("entry:i-price").is_none() {
                sale.price = price;
            }
            if node.child("entry:b-price").is_none() {
                purchase.price = price;
            }
        }
        if let Some(account) = node.guid_of("entry:acct") {
            if bill.is_some() && invoice.is_none() {
                purchase.account.get_or_insert(account);
            } else {
                sale.account.get_or_insert(account);
            }
        }
        if node.child("entry:discount").is_some() && node.child("entry:i-discount").is_none() {
            sale.discount = node.amount("entry:discount");
        }
        if node.child("entry:disc-type").is_some() {
            sale.discount_kind = discount_kind("entry:disc-type");
        }
        if node.child("entry:disc-how").is_some() {
            sale.discount_when = discount_when("entry:disc-how");
        }
        sale.taxable = node.flag("entry:taxable", sale.taxable);
        sale.tax_included = node.flag("entry:taxincluded", sale.tax_included);
        sale.tax_table = sale.tax_table.or(node.guid_of("entry:taxtable"));
    }
    GcEntry {
        guid: node.trimmed("entry:guid"),
        date: node.moment("entry:date").map(|(date, _)| date),
        entered: node.moment("entry:entered").map(|(_, moment)| moment),
        description: node.text_of("entry:description"),
        action: node.text_of("entry:action"),
        notes: node.text_of("entry:notes"),
        quantity: node.amount("entry:qty"),
        invoice,
        sale,
        bill,
        purchase,
        card: node.trimmed("entry:b-pay") == "CARD",
        billable: node.flag("entry:billable", false),
        bill_to: node.owner("entry:billto"),
    }
}

/// How something repeats: a scheduled transaction, or a budget's periods.
fn recurrence(node: &Node) -> GcRecurrence {
    GcRecurrence {
        multiplier: node.trimmed("recurrence:mult").parse().unwrap_or(1),
        period: node.trimmed("recurrence:period_type"),
        start: node
            .child("recurrence:start")
            .and_then(|start| start.child("gdate"))
            .and_then(|date| calendar_date(&date.text)),
        weekend: node.trimmed("recurrence:weekend_adj"),
    }
}

/// Reads one template transaction into the book. Each split names, in a frame of slots,
/// the account it stands for and what each side comes to.
fn take_template(book: &mut GnuCashBook, node: &Node) {
    if node.name != "gnc:transaction" {
        return;
    }
    let splits = node
        .child("trn:splits")
        .map(|splits| {
            splits
                .children_named("trn:split")
                .map(|split| {
                    let frame = split.frame("split:slots", "sched-xaction");
                    let value = |key: &str| {
                        frame
                            .and_then(|frame| {
                                frame
                                    .children_named("slot")
                                    .find(|slot| slot.trimmed("slot:key") == key)
                            })
                            .and_then(|slot| slot.child("slot:value"))
                            .map(|value| value.text.clone())
                            .unwrap_or_default()
                    };
                    GcTemplateSplit {
                        guid: split.trimmed("split:id"),
                        template_account: split.trimmed("split:account"),
                        account: Some(value("account").trim().to_owned())
                            .filter(|account| !account.is_empty()),
                        memo: split.text_of("split:memo"),
                        debit_formula: value("debit-formula"),
                        credit_formula: value("credit-formula"),
                        debit: Rational::parse(&value("debit-numeric")),
                        credit: Rational::parse(&value("credit-numeric")),
                    }
                })
                .collect()
        })
        .unwrap_or_default();
    book.templates.push(GcTemplate {
        guid: node.trimmed("trn:id"),
        currency: node.commodity_ref("trn:currency"),
        number: node.text_of("trn:num"),
        description: node.text_of("trn:description"),
        notes: node.slot("trn:slots", "notes").unwrap_or_default(),
        splits,
    });
}
