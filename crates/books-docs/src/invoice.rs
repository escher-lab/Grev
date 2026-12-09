//! E-invoices: invoices sent as data, read exactly rather than guessed from their text.
//!
//! Two syntaxes carry the European standard EN 16931 and the formats built on it: UN/CEFACT's
//! Cross Industry Invoice (CII), used by Factur-X, ZUGFeRD and XRechnung, and OASIS UBL 2.1,
//! used by XRechnung and Peppol BIS Billing 3. Both are read by the local names of their
//! elements, whatever prefix a file gives them. Amounts stay as the decimal text the invoice
//! gives, so that nothing is rounded on the way in.
//!
//! What is read is what Books writes, in [`crate::einvoice`]: an invoice Books writes is read
//! back and must say all it was given.

use serde::{Deserialize, Serialize};

use crate::xml::{self, Element};

/// The syntax an e-invoice is written in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InvoiceSyntax {
    #[default]
    Cii,
    Ubl,
}

/// Where a party takes e-invoices: a scheme, such as `EM` for an email address or `0204` for a
/// German Leitweg-ID, and the address in it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Endpoint {
    /// Empty where an invoice gives none.
    #[serde(default)]
    pub scheme: String,
    pub id: String,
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
    /// What the party is known by on the invoice, such as the seller's number for its
    /// customer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// Its registration as a company, such as HRB 12345.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub legal_id: Option<String>,
    /// A tax number given beside or instead of a VAT identifier: a seller's only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tax_number: Option<String>,
    /// The lines of its postal address above the town, at most three.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub street: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub postcode: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub city: Option<String>,
    /// The region, state or county.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub region: Option<String>,
    /// The person or department to ask.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contact: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub phone: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub email: Option<String>,
    /// Where its e-invoices go.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub endpoint: Option<Endpoint>,
}

/// The tax charged at one rate.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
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
    /// Why no tax, or no tax from the seller, is charged: an exemption, a reverse charge.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exemption_reason: Option<String>,
    /// The same as a code from the VATEX list, such as VATEX-EU-AE.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exemption_code: Option<String>,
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
    /// How it is to be paid, as a UNTDID 4461 code: 58 for a SEPA credit transfer, 30 for any
    /// credit transfer, 97 for a credit set against what is owed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub means: Option<String>,
    /// The terms of payment, in words.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub terms: Option<String>,
}

/// One line of the invoice.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct InvoiceLine {
    /// The line's own number on the invoice.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quantity: Option<String>,
    /// What is counted, as a UN/ECE Recommendation 20 code: HUR for hours, C62 for one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
    /// The price of one without tax, after any discount on the price.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit_price: Option<String>,
    /// The price of one before that discount, where there is one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gross_price: Option<String>,
    /// The discount on the price of one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub price_discount: Option<String>,
    /// The line's amount before tax.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub net: Option<String>,
    /// The VAT category the line is taxed in, such as S.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category: Option<String>,
    /// Its rate as a percentage, such as 19.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rate: Option<String>,
    /// The period the line is for, as YYYY-MM-DD.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub period_from: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub period_to: Option<String>,
}

/// What an e-invoice says.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Invoice {
    pub syntax: InvoiceSyntax,
    /// The specification it follows, such as `urn:cen.eu:en16931:2017`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile: Option<String>,
    /// The business process it is part of, as Peppol and XRechnung name them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub process: Option<String>,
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
    /// The date the goods or services were supplied, as YYYY-MM-DD.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delivered_on: Option<String>,
    /// Where the goods or services went, where it says: a name and a postal address, the rest
    /// of the party left empty.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deliver_to: Option<Party>,
    /// The ISO 4217 code of the currency its amounts are in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub currency: Option<String>,
    /// The currency the seller accounts for VAT in, where it is another.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tax_currency: Option<String>,
    /// The reference the buyer asked for, such as a German public body's Leitweg-ID.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub buyer_reference: Option<String>,
    /// The buyer's order number.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub order_reference: Option<String>,
    /// The invoice a credit note corrects, and the date it was issued.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preceding: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preceding_on: Option<String>,
    /// What the invoice says in words, beside its figures.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
    pub seller: Party,
    pub buyer: Party,
    /// The sum of the lines' amounts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lines_total: Option<String>,
    /// The total before tax.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub net: Option<String>,
    /// The tax in all.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tax: Option<String>,
    /// The tax in all in the currency the seller accounts for VAT in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tax_in_tax_currency: Option<String>,
    /// The total with tax.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gross: Option<String>,
    /// What has been paid already.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paid: Option<String>,
    /// What is added to the total to round what is to be paid.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rounding: Option<String>,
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

/// The text of an element, without surrounding space, if there is any.
fn text_of(element: Option<&Element>) -> Option<String> {
    let text = element?.text.trim();
    (!text.is_empty()).then(|| text.to_owned())
}

/// An address an element gives with its scheme as an attribute.
fn endpoint(element: Option<&Element>) -> Option<Endpoint> {
    let element = element?;
    Some(Endpoint {
        scheme: element
            .attribute("schemeID")
            .unwrap_or_default()
            .trim()
            .to_owned(),
        id: text_of(Some(element))?,
    })
}

/// The texts of the children of one name, each without surrounding space, the empty left out.
fn texts(holder: Option<&Element>, name: &str) -> Vec<String> {
    holder
        .map(|holder| {
            holder
                .children_named(name)
                .filter_map(|element| text_of(Some(element)))
                .collect()
        })
        .unwrap_or_default()
}

/// A CII postal address as a party with only its address given.
fn cii_address(address: Option<&Element>) -> Party {
    let Some(address) = address else {
        return Party::default();
    };
    Party {
        street: ["LineOne", "LineTwo", "LineThree"]
            .iter()
            .filter_map(|line| address.text_at(&[line]))
            .collect(),
        postcode: address.text_at(&["PostcodeCode"]),
        city: address.text_at(&["CityName"]),
        region: address.text_at(&["CountrySubDivisionName"]),
        country: address.text_at(&["CountryID"]),
        ..Party::default()
    }
}

/// A UBL postal address as a party with only its address given.
fn ubl_address(address: Option<&Element>) -> Party {
    let Some(address) = address else {
        return Party::default();
    };
    let mut street: Vec<String> = Vec::new();
    street.extend(address.text_at(&["StreetName"]));
    street.extend(address.text_at(&["AdditionalStreetName"]));
    street.extend(address.text_at(&["AddressLine", "Line"]));
    Party {
        street,
        postcode: address.text_at(&["PostalZone"]),
        city: address.text_at(&["CityName"]),
        region: address.text_at(&["CountrySubentity"]),
        country: address.text_at(&["Country", "IdentificationCode"]),
        ..Party::default()
    }
}

fn cii(root: &Element) -> Invoice {
    let document = root.child("ExchangedDocument");
    let context = root.child("ExchangedDocumentContext");
    let trade = root.child("SupplyChainTradeTransaction");
    let agreement = trade.and_then(|trade| trade.child("ApplicableHeaderTradeAgreement"));
    let delivery = trade.and_then(|trade| trade.child("ApplicableHeaderTradeDelivery"));
    let settlement = trade.and_then(|trade| trade.child("ApplicableHeaderTradeSettlement"));
    let summation = settlement
        .and_then(|settlement| settlement.child("SpecifiedTradeSettlementHeaderMonetarySummation"));
    let currency = settlement.and_then(|settlement| settlement.text_at(&["InvoiceCurrencyCode"]));
    let tax_currency = settlement.and_then(|settlement| settlement.text_at(&["TaxCurrencyCode"]));
    let means =
        settlement.and_then(|settlement| settlement.child("SpecifiedTradeSettlementPaymentMeans"));
    let terms = settlement.and_then(|settlement| settlement.child("SpecifiedTradePaymentTerms"));
    let preceding = settlement.and_then(|settlement| settlement.child("InvoiceReferencedDocument"));

    let party = |name: &str| -> Party {
        let Some(party) = agreement.and_then(|agreement| agreement.child(name)) else {
            return Party::default();
        };
        let registration = |scheme: &str| {
            party
                .children_named("SpecifiedTaxRegistration")
                .filter_map(|registration| registration.child("ID"))
                .find(|id| id.attribute("schemeID") == Some(scheme))
                .and_then(|id| text_of(Some(id)))
        };
        let contact = party.child("DefinedTradeContact");
        Party {
            name: party.text_at(&["Name"]),
            vat_id: registration("VA"),
            id: party.text_at(&["ID"]),
            legal_id: party.text_at(&["SpecifiedLegalOrganization", "ID"]),
            tax_number: registration("FC"),
            contact: contact.and_then(|contact| {
                contact
                    .text_at(&["PersonName"])
                    .or_else(|| contact.text_at(&["DepartmentName"]))
            }),
            phone: contact.and_then(|contact| {
                contact.text_at(&["TelephoneUniversalCommunication", "CompleteNumber"])
            }),
            email: contact
                .and_then(|contact| contact.text_at(&["EmailURIUniversalCommunication", "URIID"])),
            endpoint: endpoint(party.at(&["URIUniversalCommunication", "URIID"])),
            ..cii_address(party.child("PostalTradeAddress"))
        }
    };

    Invoice {
        syntax: InvoiceSyntax::Cii,
        profile: context.and_then(|context| {
            context.text_at(&["GuidelineSpecifiedDocumentContextParameter", "ID"])
        }),
        process: context.and_then(|context| {
            context.text_at(&["BusinessProcessSpecifiedDocumentContextParameter", "ID"])
        }),
        credit_note: is_credit_note(
            document
                .and_then(|document| document.text_at(&["TypeCode"]))
                .as_deref(),
        ),
        number: document.and_then(|document| document.text_at(&["ID"])),
        issued_on: date(
            document.and_then(|document| document.text_at(&["IssueDateTime", "DateTimeString"])),
        ),
        due_on: date(terms.and_then(|terms| terms.text_at(&["DueDateDateTime", "DateTimeString"]))),
        delivered_on: date(delivery.and_then(|delivery| {
            delivery.text_at(&[
                "ActualDeliverySupplyChainEvent",
                "OccurrenceDateTime",
                "DateTimeString",
            ])
        })),
        deliver_to: delivery
            .and_then(|delivery| delivery.child("ShipToTradeParty"))
            .map(|place| Party {
                name: place.text_at(&["Name"]),
                id: place.text_at(&["ID"]),
                ..cii_address(place.child("PostalTradeAddress"))
            }),
        tax_currency: tax_currency.clone(),
        buyer_reference: agreement.and_then(|agreement| agreement.text_at(&["BuyerReference"])),
        order_reference: agreement.and_then(|agreement| {
            agreement.text_at(&["BuyerOrderReferencedDocument", "IssuerAssignedID"])
        }),
        preceding: preceding.and_then(|preceding| preceding.text_at(&["IssuerAssignedID"])),
        preceding_on: date(preceding.and_then(|preceding| {
            preceding.text_at(&["FormattedIssueDateTime", "DateTimeString"])
        })),
        notes: document
            .map(|document| {
                document
                    .children_named("IncludedNote")
                    .filter_map(|note| note.text_at(&["Content"]))
                    .collect()
            })
            .unwrap_or_default(),
        seller: party("SellerTradeParty"),
        buyer: party("BuyerTradeParty"),
        lines_total: amount(summation.and_then(|sum| sum.text_at(&["LineTotalAmount"]))),
        net: amount(summation.and_then(|sum| sum.text_at(&["TaxBasisTotalAmount"]))),
        tax: amount(text_of(summation.and_then(|sum| {
            in_currency(sum, "TaxTotalAmount", currency.as_deref())
        }))),
        tax_in_tax_currency: amount(text_of(summation.and_then(|sum| {
            sum.children_named("TaxTotalAmount").find(|element| {
                tax_currency.is_some()
                    && tax_currency != currency
                    && element.attribute("currencyID") == tax_currency.as_deref()
            })
        }))),
        gross: amount(summation.and_then(|sum| sum.text_at(&["GrandTotalAmount"]))),
        paid: amount(summation.and_then(|sum| sum.text_at(&["TotalPrepaidAmount"]))),
        rounding: amount(summation.and_then(|sum| sum.text_at(&["RoundingAmount"]))),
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
                        exemption_reason: tax.text_at(&["ExemptionReason"]),
                        exemption_code: tax.text_at(&["ExemptionReasonCode"]),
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
            means: means.and_then(|means| means.text_at(&["TypeCode"])),
            terms: terms.and_then(|terms| terms.text_at(&["Description"])),
        },
        lines: trade
            .map(|trade| {
                trade
                    .children_named("IncludedSupplyChainTradeLineItem")
                    .map(cii_line)
                    .collect()
            })
            .unwrap_or_default(),
        currency,
    }
}

fn cii_line(line: &Element) -> InvoiceLine {
    let agreement = line.child("SpecifiedLineTradeAgreement");
    let gross = agreement.and_then(|agreement| agreement.child("GrossPriceProductTradePrice"));
    let quantity = line.at(&["SpecifiedLineTradeDelivery", "BilledQuantity"]);
    let settlement = line.child("SpecifiedLineTradeSettlement");
    let tax = settlement.and_then(|settlement| settlement.child("ApplicableTradeTax"));
    let period = settlement.and_then(|settlement| settlement.child("BillingSpecifiedPeriod"));
    InvoiceLine {
        id: line.text_at(&["AssociatedDocumentLineDocument", "LineID"]),
        name: line.text_at(&["SpecifiedTradeProduct", "Name"]),
        quantity: amount(text_of(quantity)),
        unit: quantity
            .and_then(|quantity| quantity.attribute("unitCode"))
            .map(|unit| unit.trim().to_owned())
            .filter(|unit| !unit.is_empty()),
        unit_price: amount(agreement.and_then(|agreement| {
            agreement.text_at(&["NetPriceProductTradePrice", "ChargeAmount"])
        })),
        gross_price: amount(gross.and_then(|gross| gross.text_at(&["ChargeAmount"]))),
        price_discount: amount(
            gross.and_then(|gross| gross.text_at(&["AppliedTradeAllowanceCharge", "ActualAmount"])),
        ),
        net: amount(settlement.and_then(|settlement| {
            settlement.text_at(&[
                "SpecifiedTradeSettlementLineMonetarySummation",
                "LineTotalAmount",
            ])
        })),
        category: tax.and_then(|tax| tax.text_at(&["CategoryCode"])),
        rate: amount(tax.and_then(|tax| tax.text_at(&["RateApplicablePercent"]))),
        period_from: date(
            period.and_then(|period| period.text_at(&["StartDateTime", "DateTimeString"])),
        ),
        period_to: date(
            period.and_then(|period| period.text_at(&["EndDateTime", "DateTimeString"])),
        ),
    }
}

fn ubl(root: &Element) -> Invoice {
    let currency = root.text_at(&["DocumentCurrencyCode"]);
    let tax_currency = root.text_at(&["TaxCurrencyCode"]);
    let credit = root.name == "CreditNote";
    let party = |name: &str| -> Party {
        let Some(party) = root.at(&[name, "Party"]) else {
            return Party::default();
        };
        let contact = party.child("Contact");
        let scheme = |scheme: &Element| scheme.text_at(&["TaxScheme", "ID"]);
        Party {
            name: party
                .text_at(&["PartyLegalEntity", "RegistrationName"])
                .or_else(|| party.text_at(&["PartyName", "Name"])),
            vat_id: party
                .children_named("PartyTaxScheme")
                .find(|tax| scheme(tax).as_deref() == Some("VAT"))
                .and_then(|tax| tax.text_at(&["CompanyID"])),
            id: party.text_at(&["PartyIdentification", "ID"]),
            legal_id: party.text_at(&["PartyLegalEntity", "CompanyID"]),
            tax_number: party
                .children_named("PartyTaxScheme")
                .find(|tax| scheme(tax).is_some_and(|scheme| scheme != "VAT"))
                .and_then(|tax| tax.text_at(&["CompanyID"])),
            contact: contact.and_then(|contact| contact.text_at(&["Name"])),
            phone: contact.and_then(|contact| contact.text_at(&["Telephone"])),
            email: contact.and_then(|contact| contact.text_at(&["ElectronicMail"])),
            endpoint: endpoint(party.child("EndpointID")),
            ..ubl_address(party.child("PostalAddress"))
        }
    };
    let means = root.child("PaymentMeans");
    let totals = root.child("LegalMonetaryTotal");
    let reference = root.at(&["BillingReference", "InvoiceDocumentReference"]);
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
    let tax_in_tax_currency = root
        .children_named("TaxTotal")
        .filter_map(|total| total.child("TaxAmount"))
        .find(|amount| {
            tax_currency.is_some()
                && tax_currency != currency
                && amount.attribute("currencyID") == tax_currency.as_deref()
        });
    let (line_name, quantity_name) = if credit {
        ("CreditNoteLine", "CreditedQuantity")
    } else {
        ("InvoiceLine", "InvoicedQuantity")
    };

    Invoice {
        syntax: InvoiceSyntax::Ubl,
        profile: root.text_at(&["CustomizationID"]),
        process: root.text_at(&["ProfileID"]),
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
        delivered_on: date(root.text_at(&["Delivery", "ActualDeliveryDate"])),
        deliver_to: root.child("Delivery").and_then(|delivery| {
            let name = delivery.text_at(&["DeliveryParty", "PartyName", "Name"]);
            let address = delivery.at(&["DeliveryLocation", "Address"]);
            (name.is_some() || address.is_some()).then(|| Party {
                name,
                id: delivery.text_at(&["DeliveryLocation", "ID"]),
                ..ubl_address(address)
            })
        }),
        tax_currency: tax_currency.clone(),
        buyer_reference: root.text_at(&["BuyerReference"]),
        order_reference: root.text_at(&["OrderReference", "ID"]),
        preceding: reference.and_then(|reference| reference.text_at(&["ID"])),
        preceding_on: date(reference.and_then(|reference| reference.text_at(&["IssueDate"]))),
        notes: texts(Some(root), "Note"),
        seller: party("AccountingSupplierParty"),
        buyer: party("AccountingCustomerParty"),
        lines_total: amount(totals.and_then(|totals| totals.text_at(&["LineExtensionAmount"]))),
        net: amount(totals.and_then(|totals| totals.text_at(&["TaxExclusiveAmount"]))),
        tax: amount(tax_total.and_then(|total| total.text_at(&["TaxAmount"]))),
        tax_in_tax_currency: amount(text_of(tax_in_tax_currency)),
        gross: amount(totals.and_then(|totals| totals.text_at(&["TaxInclusiveAmount"]))),
        paid: amount(totals.and_then(|totals| totals.text_at(&["PrepaidAmount"]))),
        rounding: amount(totals.and_then(|totals| totals.text_at(&["PayableRoundingAmount"]))),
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
                        exemption_reason: subtotal.text_at(&["TaxCategory", "TaxExemptionReason"]),
                        exemption_code: subtotal
                            .text_at(&["TaxCategory", "TaxExemptionReasonCode"]),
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
            means: means.and_then(|means| means.text_at(&["PaymentMeansCode"])),
            terms: root.text_at(&["PaymentTerms", "Note"]),
        },
        lines: root
            .children_named(line_name)
            .map(|line| {
                let quantity = line.child(quantity_name);
                let price = line.child("Price");
                let category = line.at(&["Item", "ClassifiedTaxCategory"]);
                let period = line.child("InvoicePeriod");
                InvoiceLine {
                    id: line.text_at(&["ID"]),
                    name: line.text_at(&["Item", "Name"]),
                    quantity: amount(text_of(quantity)),
                    unit: quantity
                        .and_then(|quantity| quantity.attribute("unitCode"))
                        .map(|unit| unit.trim().to_owned())
                        .filter(|unit| !unit.is_empty()),
                    unit_price: amount(price.and_then(|price| price.text_at(&["PriceAmount"]))),
                    gross_price: amount(
                        price.and_then(|price| price.text_at(&["AllowanceCharge", "BaseAmount"])),
                    ),
                    price_discount: amount(
                        price.and_then(|price| price.text_at(&["AllowanceCharge", "Amount"])),
                    ),
                    net: amount(line.text_at(&["LineExtensionAmount"])),
                    category: category.and_then(|category| category.text_at(&["ID"])),
                    rate: amount(category.and_then(|category| category.text_at(&["Percent"]))),
                    period_from: date(period.and_then(|period| period.text_at(&["StartDate"]))),
                    period_to: date(period.and_then(|period| period.text_at(&["EndDate"]))),
                }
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
