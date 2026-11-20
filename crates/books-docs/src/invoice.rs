//! E-invoices: invoices sent as data, read exactly rather than guessed from their text.
//!
//! Two syntaxes carry the European standard EN 16931 and the formats built on it: UN/CEFACT's
//! Cross Industry Invoice (CII), used by Factur-X, ZUGFeRD and XRechnung, and OASIS UBL 2.1,
//! used by XRechnung and Peppol BIS Billing 3. Both are read by the local names of their
//! elements, whatever prefix a file gives them. Amounts stay as the decimal text the invoice
//! gives, so that nothing is rounded on the way in.

use serde::{Deserialize, Serialize};

use crate::xml::{self, Element};

/// The syntax an e-invoice is written in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InvoiceSyntax {
    Cii,
    Ubl,
}

/// A party to an invoice: who sells, or who buys.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Party {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// The VAT identifier, such as DE123456789.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vat_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub country: Option<String>,
}

/// The tax charged at one rate.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TaxBreakdown {
    /// The VAT category code, such as S for the standard rate or Z for zero rated.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category: Option<String>,
    /// The rate as a percentage, such as 19.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rate: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub amount: Option<String>,
}

/// How to pay the invoice.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Payment {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub iban: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bic: Option<String>,
    /// The reference to give with the payment.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reference: Option<String>,
}

/// One line of the invoice.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct InvoiceLine {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quantity: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit_price: Option<String>,
    /// The line's amount before tax.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub net: Option<String>,
}

/// What an e-invoice says.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Invoice {
    pub syntax: InvoiceSyntax,
    /// The specification it follows, such as `urn:cen.eu:en16931:2017`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile: Option<String>,
    /// Whether it is a credit note rather than an invoice.
    pub credit_note: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub number: Option<String>,
    /// The date it was issued, as YYYY-MM-DD.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub issued_on: Option<String>,
    /// The date payment is due, as YYYY-MM-DD.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub due_on: Option<String>,
    /// The ISO 4217 code of the currency its amounts are in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub currency: Option<String>,
    pub seller: Party,
    pub buyer: Party,
    /// The total before tax.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub net: Option<String>,
    /// The tax in all.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tax: Option<String>,
    /// The total with tax.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gross: Option<String>,
    /// What is left to pay, after any amount already paid.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub due: Option<String>,
    pub taxes: Vec<TaxBreakdown>,
    pub payment: Payment,
    pub lines: Vec<InvoiceLine>,
}

/// UNCL 1001 document type codes that mean a credit note rather than an invoice.
const CREDIT_NOTE_CODES: [&str; 9] = ["81", "83", "261", "262", "296", "308", "381", "396", "532"];

/// The invoice an XML file holds, if it is a CII or UBL invoice or credit note.
pub fn read_invoice(bytes: &[u8]) -> Option<Invoice> {
    let root = xml::parse(bytes)?;
    match root.name.as_str() {
        "CrossIndustryInvoice" => Some(cii(&root)),
        "Invoice" | "CreditNote" => Some(ubl(&root)),
        _ => None,
    }
}

/// Text that is a plain decimal number, such as `-1234.50`, as e-invoices write amounts.
fn amount(text: Option<String>) -> Option<String> {
    let text = text?;
    let digits = text.strip_prefix('-').unwrap_or(&text);
    let (whole, fraction) = digits.split_once('.').unwrap_or((digits, ""));
    let plain = !whole.is_empty()
        && whole.bytes().all(|byte| byte.is_ascii_digit())
        && fraction.bytes().all(|byte| byte.is_ascii_digit())
        && !(digits.contains('.') && fraction.is_empty());
    plain.then_some(text)
}

/// A date given as YYYY-MM-DD, or as CII's YYYYMMDD, written as YYYY-MM-DD.
fn date(text: Option<String>) -> Option<String> {
    let text = text?;
    let digits: String = text.chars().filter(char::is_ascii_digit).collect();
    let shaped = match text.len() {
        8 => digits.len() == 8,
        10 => digits.len() == 8 && &text[4..5] == "-" && &text[7..8] == "-",
        _ => false,
    };
    if !shaped {
        return None;
    }
    let (year, month, day) = (&digits[..4], &digits[4..6], &digits[6..8]);
    let real = matches!(month.parse::<u8>(), Ok(1..=12)) && matches!(day.parse::<u8>(), Ok(1..=31));
    real.then(|| format!("{year}-{month}-{day}"))
}

fn is_credit_note(code: Option<&str>) -> bool {
    code.is_some_and(|code| CREDIT_NOTE_CODES.contains(&code))
}

/// The element among several of one name that is in the invoice's currency, or failing that
/// the first: a total of tax may be given twice, once in the currency tax is accounted in.
fn in_currency<'a>(
    holder: &'a Element,
    name: &'a str,
    currency: Option<&str>,
) -> Option<&'a Element> {
    let matching = holder
        .children_named(name)
        .find(|element| currency.is_some() && element.attribute("currencyID") == currency);
    matching.or_else(|| holder.child(name))
}

fn cii(root: &Element) -> Invoice {
    let document = root.child("ExchangedDocument");
    let trade = root.child("SupplyChainTradeTransaction");
    let agreement = trade.and_then(|trade| trade.child("ApplicableHeaderTradeAgreement"));
    let settlement = trade.and_then(|trade| trade.child("ApplicableHeaderTradeSettlement"));
    let summation = settlement
        .and_then(|settlement| settlement.child("SpecifiedTradeSettlementHeaderMonetarySummation"));
    let currency = settlement.and_then(|settlement| settlement.text_at(&["InvoiceCurrencyCode"]));
    let means =
        settlement.and_then(|settlement| settlement.child("SpecifiedTradeSettlementPaymentMeans"));

    let party = |name: &str| -> Party {
        let Some(party) = agreement.and_then(|agreement| agreement.child(name)) else {
            return Party::default();
        };
        Party {
            name: party.text_at(&["Name"]),
            vat_id: party
                .children_named("SpecifiedTaxRegistration")
                .filter_map(|registration| registration.child("ID"))
                .find(|id| id.attribute("schemeID") == Some("VA"))
                .map(|id| id.text.trim().to_owned())
                .filter(|id| !id.is_empty()),
            country: party.text_at(&["PostalTradeAddress", "CountryID"]),
        }
    };

    Invoice {
        syntax: InvoiceSyntax::Cii,
        profile: root.text_at(&[
            "ExchangedDocumentContext",
            "GuidelineSpecifiedDocumentContextParameter",
            "ID",
        ]),
        credit_note: is_credit_note(
            document
                .and_then(|document| document.text_at(&["TypeCode"]))
                .as_deref(),
        ),
        number: document.and_then(|document| document.text_at(&["ID"])),
        issued_on: date(
            document.and_then(|document| document.text_at(&["IssueDateTime", "DateTimeString"])),
        ),
        due_on: date(settlement.and_then(|settlement| {
            settlement.text_at(&[
                "SpecifiedTradePaymentTerms",
                "DueDateDateTime",
                "DateTimeString",
            ])
        })),
        seller: party("SellerTradeParty"),
        buyer: party("BuyerTradeParty"),
        net: amount(summation.and_then(|sum| sum.text_at(&["TaxBasisTotalAmount"]))),
        tax: amount(
            summation
                .and_then(|sum| in_currency(sum, "TaxTotalAmount", currency.as_deref()))
                .map(|element| element.text.trim().to_owned()),
        ),
        gross: amount(summation.and_then(|sum| sum.text_at(&["GrandTotalAmount"]))),
        due: amount(summation.and_then(|sum| sum.text_at(&["DuePayableAmount"]))),
        taxes: settlement
            .map(|settlement| {
                settlement
                    .children_named("ApplicableTradeTax")
                    .map(|tax| TaxBreakdown {
                        category: tax.text_at(&["CategoryCode"]),
                        rate: amount(tax.text_at(&["RateApplicablePercent"])),
                        base: amount(tax.text_at(&["BasisAmount"])),
                        amount: amount(tax.text_at(&["CalculatedAmount"])),
                    })
                    .collect()
            })
            .unwrap_or_default(),
        payment: Payment {
            iban: means
                .and_then(|means| means.text_at(&["PayeePartyCreditorFinancialAccount", "IBANID"])),
            bic: means.and_then(|means| {
                means.text_at(&["PayeeSpecifiedCreditorFinancialInstitution", "BICID"])
            }),
            reference: settlement.and_then(|settlement| settlement.text_at(&["PaymentReference"])),
        },
        lines: trade
            .map(|trade| {
                trade
                    .children_named("IncludedSupplyChainTradeLineItem")
                    .map(|line| InvoiceLine {
                        name: line.text_at(&["SpecifiedTradeProduct", "Name"]),
                        quantity: amount(
                            line.text_at(&["SpecifiedLineTradeDelivery", "BilledQuantity"]),
                        ),
                        unit_price: amount(line.text_at(&[
                            "SpecifiedLineTradeAgreement",
                            "NetPriceProductTradePrice",
                            "ChargeAmount",
                        ])),
                        net: amount(line.text_at(&[
                            "SpecifiedLineTradeSettlement",
                            "SpecifiedTradeSettlementLineMonetarySummation",
                            "LineTotalAmount",
                        ])),
                    })
                    .collect()
            })
            .unwrap_or_default(),
        currency,
    }
}

fn ubl(root: &Element) -> Invoice {
    let currency = root.text_at(&["DocumentCurrencyCode"]);
    let credit = root.name == "CreditNote";
    let party = |name: &str| -> Party {
        let Some(party) = root.at(&[name, "Party"]) else {
            return Party::default();
        };
        Party {
            name: party
                .text_at(&["PartyLegalEntity", "RegistrationName"])
                .or_else(|| party.text_at(&["PartyName", "Name"])),
            vat_id: party
                .children_named("PartyTaxScheme")
                .find(|scheme| scheme.text_at(&["TaxScheme", "ID"]).as_deref() == Some("VAT"))
                .and_then(|scheme| scheme.text_at(&["CompanyID"])),
            country: party.text_at(&["PostalAddress", "Country", "IdentificationCode"]),
        }
    };
    let means = root.child("PaymentMeans");
    let totals = root.child("LegalMonetaryTotal");
    // The tax total in the invoice's own currency: one in another currency has no breakdown.
    let tax_total = root
        .children_named("TaxTotal")
        .find(|total| {
            currency.is_none()
                || total
                    .child("TaxAmount")
                    .and_then(|amount| amount.attribute("currencyID"))
                    == currency.as_deref()
        })
        .or_else(|| root.child("TaxTotal"));
    let (line_name, quantity_name) = if credit {
        ("CreditNoteLine", "CreditedQuantity")
    } else {
        ("InvoiceLine", "InvoicedQuantity")
    };

    Invoice {
        syntax: InvoiceSyntax::Ubl,
        profile: root.text_at(&["CustomizationID"]),
        credit_note: credit
            || is_credit_note(
                root.text_at(&["InvoiceTypeCode"])
                    .or_else(|| root.text_at(&["CreditNoteTypeCode"]))
                    .as_deref(),
            ),
        number: root.text_at(&["ID"]),
        issued_on: date(root.text_at(&["IssueDate"])),
        due_on: date(
            root.text_at(&["DueDate"])
                .or_else(|| means.and_then(|means| means.text_at(&["PaymentDueDate"]))),
        ),
        seller: party("AccountingSupplierParty"),
        buyer: party("AccountingCustomerParty"),
        net: amount(totals.and_then(|totals| totals.text_at(&["TaxExclusiveAmount"]))),
        tax: amount(tax_total.and_then(|total| total.text_at(&["TaxAmount"]))),
        gross: amount(totals.and_then(|totals| totals.text_at(&["TaxInclusiveAmount"]))),
        due: amount(totals.and_then(|totals| totals.text_at(&["PayableAmount"]))),
        taxes: tax_total
            .map(|total| {
                total
                    .children_named("TaxSubtotal")
                    .map(|subtotal| TaxBreakdown {
                        category: subtotal.text_at(&["TaxCategory", "ID"]),
                        rate: amount(subtotal.text_at(&["TaxCategory", "Percent"])),
                        base: amount(subtotal.text_at(&["TaxableAmount"])),
                        amount: amount(subtotal.text_at(&["TaxAmount"])),
                    })
                    .collect()
            })
            .unwrap_or_default(),
        payment: Payment {
            iban: means.and_then(|means| means.text_at(&["PayeeFinancialAccount", "ID"])),
            bic: means.and_then(|means| {
                means.text_at(&["PayeeFinancialAccount", "FinancialInstitutionBranch", "ID"])
            }),
            reference: means.and_then(|means| means.text_at(&["PaymentID"])),
        },
        lines: root
            .children_named(line_name)
            .map(|line| InvoiceLine {
                name: line.text_at(&["Item", "Name"]),
                quantity: amount(line.text_at(&[quantity_name])),
                unit_price: amount(line.text_at(&["Price", "PriceAmount"])),
                net: amount(line.text_at(&["LineExtensionAmount"])),
            })
            .collect(),
        currency,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn amounts_must_be_plain_decimals() {
        let amount = |text: &str| super::amount(Some(text.to_owned()));
        assert_eq!(amount("1234.50").as_deref(), Some("1234.50"));
        assert_eq!(amount("-3").as_deref(), Some("-3"));
        assert_eq!(amount("1,234.50"), None);
        assert_eq!(amount("12."), None);
        assert_eq!(amount("EUR 5"), None);
    }

    #[test]
    fn dates_come_as_iso_or_as_cii_writes_them() {
        let date = |text: &str| super::date(Some(text.to_owned()));
        assert_eq!(date("20261108").as_deref(), Some("2026-11-08"));
        assert_eq!(date("2026-11-08").as_deref(), Some("2026-11-08"));
        assert_eq!(date("2026-13-08"), None);
        assert_eq!(date("08.11.2026"), None);
        assert_eq!(date("2026118"), None);
        assert_eq!(date("20261108ab"), None);
    }

    #[test]
    fn other_xml_is_not_an_invoice() {
        assert_eq!(read_invoice(b"<Document><Stmt/></Document>"), None);
        assert_eq!(read_invoice(b"not xml at all"), None);
    }
}
