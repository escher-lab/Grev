//! E-invoices written: UN/CEFACT's Cross Industry Invoice (CII), as Factur-X and XRechnung
//! carry it at the level of EN 16931, and what each of the two needs before an invoice can be
//! written in it.
//!
//! An invoice is written from an [`Invoice`], the shape the reader gives back, so that what is
//! written can be read again and compared whole. Its elements go in the order the CII schema
//! (D16B) sets, and nothing is written that the invoice does not give: whoever builds the
//! invoice decides what it says, and [`needs`] says what is missing first.

use std::fmt::Write as _;

use quick_xml::escape::escape;

use crate::invoice::{Invoice, InvoiceLine, Party};

/// The e-invoice formats Grev writes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Profile {
    /// Factur-X, which Germany calls ZUGFeRD, at its EN 16931 level: a PDF/A-3 carrying the
    /// invoice as data.
    FacturX,
    /// XRechnung 3.0 in CII: the data alone, as German public bodies take it.
    Xrechnung,
}

impl Profile {
    /// The specification an invoice in it says it follows.
    pub const fn guideline(self) -> &'static str {
        match self {
            Profile::FacturX => "urn:cen.eu:en16931:2017",
            Profile::Xrechnung => {
                "urn:cen.eu:en16931:2017#compliant#urn:xeinkauf.de:kosit:xrechnung_3.0"
            }
        }
    }

    /// The business process it names, where it names one.
    pub const fn process(self) -> Option<&'static str> {
        match self {
            Profile::FacturX => None,
            Profile::Xrechnung => Some("urn:fdc:peppol.eu:2017:poacc:billing:01:1.0"),
        }
    }
}

/// Something an e-invoice needs that the invoice does not give.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Need {
    /// A currency whose amounts the standard can give: two decimal places at most.
    TwoDecimalCurrency,
    SellerName,
    SellerCountry,
    SellerCity,
    SellerPostcode,
    /// A person or department to ask.
    SellerContact,
    SellerPhone,
    SellerEmail,
    /// Something that names the seller to the buyer's systems: a VAT id or a company
    /// registration.
    SellerIdentifier,
    SellerVatId,
    SellerIban,
    BuyerName,
    BuyerCountry,
    BuyerCity,
    BuyerPostcode,
    BuyerVatId,
    /// The reference the buyer gave, such as a Leitweg-ID.
    BuyerReference,
    /// Where the buyer takes e-invoices.
    BuyerEndpoint,
    /// Why tax of a category, given by its code, is not charged.
    TaxReason(String),
    /// A line, counted from one, with no tax category.
    LineTax(usize),
    /// A line, counted from one, with no name.
    LineName(usize),
}

impl Need {
    /// A code for it, such as `seller_phone` or `line_tax:3`.
    pub fn code(&self) -> String {
        let plain = match self {
            Need::TwoDecimalCurrency => "two_decimal_currency",
            Need::SellerName => "seller_name",
            Need::SellerCountry => "seller_country",
            Need::SellerCity => "seller_city",
            Need::SellerPostcode => "seller_postcode",
            Need::SellerContact => "seller_contact",
            Need::SellerPhone => "seller_phone",
            Need::SellerEmail => "seller_email",
            Need::SellerIdentifier => "seller_identifier",
            Need::SellerVatId => "seller_vat_id",
            Need::SellerIban => "seller_iban",
            Need::BuyerName => "buyer_name",
            Need::BuyerCountry => "buyer_country",
            Need::BuyerCity => "buyer_city",
            Need::BuyerPostcode => "buyer_postcode",
            Need::BuyerVatId => "buyer_vat_id",
            Need::BuyerReference => "buyer_reference",
            Need::BuyerEndpoint => "buyer_endpoint",
            Need::TaxReason(category) => return format!("tax_reason:{category}"),
            Need::LineTax(line) => return format!("line_tax:{line}"),
            Need::LineName(line) => return format!("line_name:{line}"),
        };
        plain.to_owned()
    }
}

/// Categories whose tax is charged by the seller at a rate: standard, zero, and the Canary
/// Islands' and Ceuta's and Melilla's own.
const CHARGED: [&str; 4] = ["S", "Z", "L", "M"];

/// How a document that asks for no money is paid, as UNTDID 4461 has it: cleared between the
/// two, a credit set against what is owed.
pub const CLEARED: &str = "97";

/// What `invoice` lacks to be written in `profile`, its currency first, then seller, buyer, tax
/// and the lines: the rules of EN 16931 on amounts, parties and VAT, and for XRechnung
/// Germany's own. An invoice not yet given its number is not faulted for that.
///
/// A credit note asks for no money, and neither does an invoice settled between the two, as one
/// below nothing is: no account is wanted to pay into.
pub fn needs(invoice: &Invoice, profile: Profile) -> Vec<Need> {
    let given = |text: &Option<String>| text.as_deref().is_some_and(|text| !text.trim().is_empty());
    let categories: Vec<&str> = invoice
        .lines
        .iter()
        .filter_map(|line| line.category.as_deref())
        .collect();
    let has = |wanted: &[&str]| categories.iter().any(|category| wanted.contains(category));
    let (seller, buyer) = (&invoice.seller, &invoice.buyer);
    let xrechnung = profile == Profile::Xrechnung;
    let mut needs = Vec::new();
    let mut need = |wanted: bool, what: Need| {
        if wanted && !needs.contains(&what) {
            needs.push(what);
        }
    };

    // The standard's amounts have two decimal places at most (its rules BR-DEC), which leaves no
    // room for a dinar's three, not even where the third is nought. A document's amounts all
    // have its currency's places, so its totals speak for them.
    let too_fine = |amount: &Option<String>| {
        amount
            .as_deref()
            .and_then(|amount| amount.split_once('.'))
            .is_some_and(|(_, places)| places.len() > 2)
    };
    need(
        [&invoice.net, &invoice.tax, &invoice.gross, &invoice.due]
            .into_iter()
            .any(too_fine),
        Need::TwoDecimalCurrency,
    );

    need(!given(&seller.name), Need::SellerName);
    need(!given(&seller.country), Need::SellerCountry);
    need(xrechnung && !given(&seller.city), Need::SellerCity);
    need(xrechnung && !given(&seller.postcode), Need::SellerPostcode);
    need(xrechnung && !given(&seller.contact), Need::SellerContact);
    need(xrechnung && !given(&seller.phone), Need::SellerPhone);
    need(
        xrechnung && (!given(&seller.email) || seller.endpoint.is_none()),
        Need::SellerEmail,
    );
    need(
        !given(&seller.vat_id) && !given(&seller.legal_id) && !given(&seller.id),
        Need::SellerIdentifier,
    );
    // Tax charged, exempt or reversed needs the seller's VAT id or tax number; a supply to
    // another EU country or an export needs the VAT id itself.
    let vat_or_number = given(&seller.vat_id) || given(&seller.tax_number);
    need(
        (has(&CHARGED) || has(&["E", "AE"])) && !vat_or_number,
        Need::SellerVatId,
    );
    need(
        has(&["K", "G"]) && !given(&seller.vat_id),
        Need::SellerVatId,
    );
    let between_the_two = invoice.payment.means.as_deref() == Some(CLEARED);
    need(
        xrechnung && !invoice.credit_note && !between_the_two && !given(&invoice.payment.iban),
        Need::SellerIban,
    );

    need(!given(&buyer.name), Need::BuyerName);
    need(!given(&buyer.country), Need::BuyerCountry);
    need(xrechnung && !given(&buyer.city), Need::BuyerCity);
    need(xrechnung && !given(&buyer.postcode), Need::BuyerPostcode);
    // A reverse charge needs the buyer named for VAT, by its VAT id or registration; a supply
    // to another EU country, by its VAT id.
    need(
        has(&["AE"]) && !given(&buyer.vat_id) && !given(&buyer.legal_id),
        Need::BuyerVatId,
    );
    need(has(&["K"]) && !given(&buyer.vat_id), Need::BuyerVatId);
    need(
        xrechnung && !given(&invoice.buyer_reference),
        Need::BuyerReference,
    );
    need(xrechnung && buyer.endpoint.is_none(), Need::BuyerEndpoint);

    for tax in &invoice.taxes {
        if let Some(category) = tax.category.as_deref()
            && ["E", "AE", "K", "G", "O"].contains(&category)
            && !given(&tax.exemption_reason)
            && !given(&tax.exemption_code)
        {
            need(true, Need::TaxReason(category.to_owned()));
        }
    }
    for (place, line) in invoice.lines.iter().enumerate() {
        need(line.category.is_none(), Need::LineTax(place + 1));
        need(!given(&line.name), Need::LineName(place + 1));
    }
    needs
}

/// What is counted, as UN/ECE Recommendation 20 has it, for the words a line is typed with in
/// English or German. Words it does not know count as one.
pub fn unit_code(unit: &str) -> &'static str {
    let unit = unit.trim().to_lowercase();
    let unit = unit.trim_end_matches('.');
    UNITS
        .iter()
        .find(|(code, words)| code.eq_ignore_ascii_case(unit) || words.contains(&unit))
        .map_or(ONE, |(code, _)| code)
}

/// The word Grev types for a Recommendation 20 code, where it knows the code: empty for one.
pub fn unit_word(code: &str) -> Option<&'static str> {
    if code.trim() == ONE {
        return Some("");
    }
    UNITS
        .iter()
        .find(|(known, _)| known.eq_ignore_ascii_case(code.trim()))
        .map(|(_, words)| words[0])
}

/// One, where nothing in particular is counted.
const ONE: &str = "C62";

/// Recommendation 20's codes for what invoices count, each with the words that mean it; the
/// first is the one Grev writes.
const UNITS: &[(&str, &[&str])] = &[
    (
        "HUR",
        &[
            "hour", "hours", "hr", "hrs", "h", "std", "stunde", "stunden",
        ],
    ),
    ("MIN", &["minute", "minutes", "min", "minuten"]),
    ("DAY", &["day", "days", "tag", "tage"]),
    ("WEE", &["week", "weeks", "woche", "wochen"]),
    ("MON", &["month", "months", "monat", "monate"]),
    ("ANN", &["year", "years", "jahr", "jahre"]),
    (
        "H87",
        &["piece", "pieces", "pc", "pcs", "stück", "stk", "st"],
    ),
    ("SET", &["set", "sets", "satz"]),
    (
        "LS",
        &["lump sum", "flat rate", "pauschale", "pauschal", "psch"],
    ),
    ("KGM", &["kg", "kilogram", "kilograms", "kilogramm"]),
    ("GRM", &["g", "gram", "grams", "gramm"]),
    ("TNE", &["t", "tonne", "tonnes", "tonnen"]),
    ("KMT", &["km", "kilometre", "kilometres", "kilometer"]),
    ("MTR", &["m", "metre", "metres", "meter"]),
    ("MTK", &["m2", "m²", "square metre", "square metres", "qm"]),
    ("MTQ", &["m3", "m³", "cubic metre", "cubic metres", "cbm"]),
    ("LTR", &["l", "litre", "litres", "liter"]),
    ("KWH", &["kwh"]),
];

/// The invoice as CII, at the level of EN 16931.
pub fn write(invoice: &Invoice) -> Vec<u8> {
    let mut out = Out::default();
    out.xml
        .push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    out.xml.push_str(concat!(
        "<rsm:CrossIndustryInvoice",
        " xmlns:rsm=\"urn:un:unece:uncefact:data:standard:CrossIndustryInvoice:100\"",
        " xmlns:ram=\"urn:un:unece:uncefact:data:standard:",
        "ReusableAggregateBusinessInformationEntity:100\"",
        " xmlns:qdt=\"urn:un:unece:uncefact:data:standard:QualifiedDataType:100\"",
        " xmlns:udt=\"urn:un:unece:uncefact:data:standard:UnqualifiedDataType:100\">\n",
    ));
    out.depth = 1;

    out.open("rsm:ExchangedDocumentContext");
    if let Some(process) = &invoice.process {
        out.path(
            &[
                "ram:BusinessProcessSpecifiedDocumentContextParameter",
                "ram:ID",
            ],
            process,
        );
    }
    if let Some(profile) = &invoice.profile {
        out.path(
            &["ram:GuidelineSpecifiedDocumentContextParameter", "ram:ID"],
            profile,
        );
    }
    out.close("rsm:ExchangedDocumentContext");

    out.open("rsm:ExchangedDocument");
    out.maybe("ram:ID", invoice.number.as_deref());
    out.leaf(
        "ram:TypeCode",
        if invoice.credit_note { "381" } else { "380" },
    );
    if let Some(issued) = &invoice.issued_on {
        out.date("ram:IssueDateTime", "udt", issued);
    }
    for note in &invoice.notes {
        out.path(&["ram:IncludedNote", "ram:Content"], note);
    }
    out.close("rsm:ExchangedDocument");

    out.open("rsm:SupplyChainTradeTransaction");
    for line in &invoice.lines {
        write_line(&mut out, line);
    }

    out.open("ram:ApplicableHeaderTradeAgreement");
    out.maybe("ram:BuyerReference", invoice.buyer_reference.as_deref());
    write_party(&mut out, "ram:SellerTradeParty", &invoice.seller);
    write_party(&mut out, "ram:BuyerTradeParty", &invoice.buyer);
    if let Some(order) = &invoice.order_reference {
        out.path(
            &["ram:BuyerOrderReferencedDocument", "ram:IssuerAssignedID"],
            order,
        );
    }
    out.close("ram:ApplicableHeaderTradeAgreement");

    out.open("ram:ApplicableHeaderTradeDelivery");
    if let Some(place) = &invoice.deliver_to {
        write_party(&mut out, "ram:ShipToTradeParty", place);
    }
    if let Some(delivered) = &invoice.delivered_on {
        out.open("ram:ActualDeliverySupplyChainEvent");
        out.date("ram:OccurrenceDateTime", "udt", delivered);
        out.close("ram:ActualDeliverySupplyChainEvent");
    }
    out.close("ram:ApplicableHeaderTradeDelivery");

    write_settlement(&mut out, invoice);
    out.close("rsm:SupplyChainTradeTransaction");
    out.depth = 0;
    out.xml.push_str("</rsm:CrossIndustryInvoice>\n");
    out.xml.into_bytes()
}

fn write_line(out: &mut Out, line: &InvoiceLine) {
    out.open("ram:IncludedSupplyChainTradeLineItem");
    if let Some(id) = &line.id {
        out.path(&["ram:AssociatedDocumentLineDocument", "ram:LineID"], id);
    }
    if let Some(name) = &line.name {
        out.path(&["ram:SpecifiedTradeProduct", "ram:Name"], name);
    }
    out.open("ram:SpecifiedLineTradeAgreement");
    if let Some(gross) = &line.gross_price {
        out.open("ram:GrossPriceProductTradePrice");
        out.leaf("ram:ChargeAmount", gross);
        if let Some(discount) = &line.price_discount {
            out.open("ram:AppliedTradeAllowanceCharge");
            out.path(&["ram:ChargeIndicator", "udt:Indicator"], "false");
            out.leaf("ram:ActualAmount", discount);
            out.close("ram:AppliedTradeAllowanceCharge");
        }
        out.close("ram:GrossPriceProductTradePrice");
    }
    if let Some(price) = &line.unit_price {
        out.path(
            &["ram:NetPriceProductTradePrice", "ram:ChargeAmount"],
            price,
        );
    }
    out.close("ram:SpecifiedLineTradeAgreement");
    if let Some(quantity) = &line.quantity {
        out.open("ram:SpecifiedLineTradeDelivery");
        match &line.unit {
            Some(unit) => out.leaf_with("ram:BilledQuantity", &[("unitCode", unit)], quantity),
            None => out.leaf("ram:BilledQuantity", quantity),
        }
        out.close("ram:SpecifiedLineTradeDelivery");
    }
    out.open("ram:SpecifiedLineTradeSettlement");
    if line.category.is_some() || line.rate.is_some() {
        out.open("ram:ApplicableTradeTax");
        out.leaf("ram:TypeCode", "VAT");
        out.maybe("ram:CategoryCode", line.category.as_deref());
        out.maybe("ram:RateApplicablePercent", line.rate.as_deref());
        out.close("ram:ApplicableTradeTax");
    }
    if line.period_from.is_some() || line.period_to.is_some() {
        out.open("ram:BillingSpecifiedPeriod");
        if let Some(from) = &line.period_from {
            out.date("ram:StartDateTime", "udt", from);
        }
        if let Some(to) = &line.period_to {
            out.date("ram:EndDateTime", "udt", to);
        }
        out.close("ram:BillingSpecifiedPeriod");
    }
    if let Some(net) = &line.net {
        out.path(
            &[
                "ram:SpecifiedTradeSettlementLineMonetarySummation",
                "ram:LineTotalAmount",
            ],
            net,
        );
    }
    out.close("ram:SpecifiedLineTradeSettlement");
    out.close("ram:IncludedSupplyChainTradeLineItem");
}

fn write_party(out: &mut Out, element: &str, party: &Party) {
    out.open(element);
    out.maybe("ram:ID", party.id.as_deref());
    out.maybe("ram:Name", party.name.as_deref());
    if let Some(legal) = &party.legal_id {
        out.path(&["ram:SpecifiedLegalOrganization", "ram:ID"], legal);
    }
    if party.contact.is_some() || party.phone.is_some() || party.email.is_some() {
        out.open("ram:DefinedTradeContact");
        out.maybe("ram:PersonName", party.contact.as_deref());
        if let Some(phone) = &party.phone {
            out.path(
                &["ram:TelephoneUniversalCommunication", "ram:CompleteNumber"],
                phone,
            );
        }
        if let Some(email) = &party.email {
            out.path(&["ram:EmailURIUniversalCommunication", "ram:URIID"], email);
        }
        out.close("ram:DefinedTradeContact");
    }
    let addressed = !party.street.is_empty()
        || party.postcode.is_some()
        || party.city.is_some()
        || party.region.is_some()
        || party.country.is_some();
    if addressed {
        out.open("ram:PostalTradeAddress");
        out.maybe("ram:PostcodeCode", party.postcode.as_deref());
        for (line, element) in
            party
                .street
                .iter()
                .zip(["ram:LineOne", "ram:LineTwo", "ram:LineThree"])
        {
            out.leaf(element, line);
        }
        out.maybe("ram:CityName", party.city.as_deref());
        out.maybe("ram:CountryID", party.country.as_deref());
        out.maybe("ram:CountrySubDivisionName", party.region.as_deref());
        out.close("ram:PostalTradeAddress");
    }
    if let Some(endpoint) = &party.endpoint {
        out.open("ram:URIUniversalCommunication");
        out.leaf_with("ram:URIID", &[("schemeID", &endpoint.scheme)], &endpoint.id);
        out.close("ram:URIUniversalCommunication");
    }
    for (scheme, id) in [("VA", &party.vat_id), ("FC", &party.tax_number)] {
        if let Some(id) = id {
            out.open("ram:SpecifiedTaxRegistration");
            out.leaf_with("ram:ID", &[("schemeID", scheme)], id);
            out.close("ram:SpecifiedTaxRegistration");
        }
    }
    out.close(element);
}

fn write_settlement(out: &mut Out, invoice: &Invoice) {
    let payment = &invoice.payment;
    out.open("ram:ApplicableHeaderTradeSettlement");
    out.maybe("ram:PaymentReference", payment.reference.as_deref());
    out.maybe("ram:TaxCurrencyCode", invoice.tax_currency.as_deref());
    out.maybe("ram:InvoiceCurrencyCode", invoice.currency.as_deref());
    if let Some(means) = &payment.means {
        out.open("ram:SpecifiedTradeSettlementPaymentMeans");
        out.leaf("ram:TypeCode", means);
        if let Some(iban) = &payment.iban {
            out.path(
                &["ram:PayeePartyCreditorFinancialAccount", "ram:IBANID"],
                iban,
            );
        }
        if let Some(bic) = &payment.bic {
            out.path(
                &[
                    "ram:PayeeSpecifiedCreditorFinancialInstitution",
                    "ram:BICID",
                ],
                bic,
            );
        }
        out.close("ram:SpecifiedTradeSettlementPaymentMeans");
    }
    for tax in &invoice.taxes {
        out.open("ram:ApplicableTradeTax");
        out.maybe("ram:CalculatedAmount", tax.amount.as_deref());
        out.leaf("ram:TypeCode", "VAT");
        out.maybe("ram:ExemptionReason", tax.exemption_reason.as_deref());
        out.maybe("ram:BasisAmount", tax.base.as_deref());
        out.maybe("ram:CategoryCode", tax.category.as_deref());
        out.maybe("ram:ExemptionReasonCode", tax.exemption_code.as_deref());
        out.maybe("ram:RateApplicablePercent", tax.rate.as_deref());
        out.close("ram:ApplicableTradeTax");
    }
    if payment.terms.is_some() || invoice.due_on.is_some() {
        out.open("ram:SpecifiedTradePaymentTerms");
        out.maybe("ram:Description", payment.terms.as_deref());
        if let Some(due) = &invoice.due_on {
            out.date("ram:DueDateDateTime", "udt", due);
        }
        out.close("ram:SpecifiedTradePaymentTerms");
    }
    out.open("ram:SpecifiedTradeSettlementHeaderMonetarySummation");
    out.maybe("ram:LineTotalAmount", invoice.lines_total.as_deref());
    out.maybe("ram:TaxBasisTotalAmount", invoice.net.as_deref());
    for (amount, currency) in [
        (&invoice.tax, &invoice.currency),
        (&invoice.tax_in_tax_currency, &invoice.tax_currency),
    ] {
        if let Some(amount) = amount {
            match currency {
                Some(currency) => {
                    out.leaf_with("ram:TaxTotalAmount", &[("currencyID", currency)], amount);
                }
                None => out.leaf("ram:TaxTotalAmount", amount),
            }
        }
    }
    out.maybe("ram:RoundingAmount", invoice.rounding.as_deref());
    out.maybe("ram:GrandTotalAmount", invoice.gross.as_deref());
    out.maybe("ram:TotalPrepaidAmount", invoice.paid.as_deref());
    out.maybe("ram:DuePayableAmount", invoice.due.as_deref());
    out.close("ram:SpecifiedTradeSettlementHeaderMonetarySummation");
    if let Some(preceding) = &invoice.preceding {
        out.open("ram:InvoiceReferencedDocument");
        out.leaf("ram:IssuerAssignedID", preceding);
        if let Some(on) = &invoice.preceding_on {
            out.date("ram:FormattedIssueDateTime", "qdt", on);
        }
        out.close("ram:InvoiceReferencedDocument");
    }
    out.close("ram:ApplicableHeaderTradeSettlement");
}

/// XML as it is written: one element to a line, indented two spaces a level.
#[derive(Default)]
struct Out {
    xml: String,
    depth: usize,
}

impl Out {
    fn indent(&mut self) {
        for _ in 0..self.depth {
            self.xml.push_str("  ");
        }
    }

    fn open(&mut self, name: &str) {
        self.indent();
        let _ = writeln!(self.xml, "<{name}>");
        self.depth += 1;
    }

    fn close(&mut self, name: &str) {
        self.depth -= 1;
        self.indent();
        let _ = writeln!(self.xml, "</{name}>");
    }

    fn leaf(&mut self, name: &str, text: &str) {
        self.leaf_with(name, &[], text);
    }

    fn leaf_with(&mut self, name: &str, attributes: &[(&str, &str)], text: &str) {
        self.indent();
        let _ = write!(self.xml, "<{name}");
        for (key, value) in attributes {
            let _ = write!(self.xml, " {key}=\"{}\"", escape(*value));
        }
        let _ = writeln!(self.xml, ">{}</{name}>", escape(text));
    }

    fn maybe(&mut self, name: &str, text: Option<&str>) {
        if let Some(text) = text {
            self.leaf(name, text);
        }
    }

    /// Elements each holding the next, the last holding the text.
    fn path(&mut self, names: &[&str], text: &str) {
        let Some((last, holders)) = names.split_last() else {
            return;
        };
        for holder in holders {
            self.open(holder);
        }
        self.leaf(last, text);
        for holder in holders.iter().rev() {
            self.close(holder);
        }
    }

    /// A date, given as YYYY-MM-DD, as CII writes one: YYYYMMDD, in format 102.
    fn date(&mut self, name: &str, prefix: &str, date: &str) {
        let digits: String = date.chars().filter(char::is_ascii_digit).collect();
        self.open(name);
        self.leaf_with(
            &format!("{prefix}:DateTimeString"),
            &[("format", "102")],
            &digits,
        );
        self.close(name);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn units_are_written_as_recommendation_20_has_them() {
        assert_eq!(unit_code("hours"), "HUR");
        assert_eq!(unit_code("Std."), "HUR");
        assert_eq!(unit_code("Tag"), "DAY");
        assert_eq!(unit_code("Stück"), "H87");
        assert_eq!(unit_code("HUR"), "HUR");
        assert_eq!(unit_code(""), "C62");
        assert_eq!(unit_code("licence"), "C62");
        assert_eq!(unit_word("HUR"), Some("hour"));
        assert_eq!(unit_word("C62"), Some(""));
        assert_eq!(unit_word("XYZ"), None);
    }
}
