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

use super::{
    CommodityRef, Format, GcAccount, GcBudget, GcBudgetAmount, GcCommodity, GcLot, GcPrice,
    GcRecurrence, GcSchedule, GcSplit, GcTemplate, GcTemplateSplit, GcTransaction, GnuCashBook,
    Rational, calendar_date, written_time,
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

    /// The value of a top-level slot, as text: a string or number as written, or a
    /// calendar date's `YYYY-MM-DD`.
    fn slot(&self, slots: &str, key: &str) -> Option<String> {
        let slots = self.child(slots)?;
        let slot = slots
            .children_named("slot")
            .find(|slot| slot.trimmed("slot:key") == key)?;
        let value = slot.child("slot:value")?;
        match value.kind.as_deref() {
            Some("gdate") => value.child("gdate").map(|date| date.text.trim().to_owned()),
            Some("frame") | Some("list") => None,
            _ => Some(value.text.clone()),
        }
    }
}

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
                    book.lots.push(GcLot {
                        guid: lot.trimmed("lot:id"),
                        account: node.trimmed("act:id"),
                        titled: said("title") || said("notes"),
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
                splits,
            });
        }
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
        }
        _ => {}
    }
    Ok(())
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
