//! Made-up invoices written as e-invoices: UN/CEFACT CII, as Factur-X and ZUGFeRD carry inside a
//! PDF and XRechnung sends alone, and OASIS UBL 2.1, as Peppol and XRechnung send it. Both
//! follow EN 16931's basic rules, enough for a reader to find what the invoice says.

use super::content::Billing;

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn decimal(cents: i64) -> String {
    format!("{}.{:02}", cents / 100, cents % 100)
}

/// The seller's VAT number as an identifier, without its spaces.
fn vat_id(billing: &Billing) -> Option<String> {
    billing
        .seller_vat
        .map(|vat| vat.chars().filter(|ch| !ch.is_whitespace()).collect())
}

pub fn cii(billing: &Billing) -> String {
    let mut lines = String::new();
    for (index, (name, quantity, unit)) in billing.lines.iter().enumerate() {
        lines.push_str(&format!(
            "
    <ram:IncludedSupplyChainTradeLineItem>
      <ram:AssociatedDocumentLineDocument><ram:LineID>{line}</ram:LineID></ram:AssociatedDocumentLineDocument>
      <ram:SpecifiedTradeProduct><ram:Name>{name}</ram:Name></ram:SpecifiedTradeProduct>
      <ram:SpecifiedLineTradeAgreement><ram:NetPriceProductTradePrice><ram:ChargeAmount>{unit}</ram:ChargeAmount></ram:NetPriceProductTradePrice></ram:SpecifiedLineTradeAgreement>
      <ram:SpecifiedLineTradeDelivery><ram:BilledQuantity unitCode=\"C62\">{quantity}</ram:BilledQuantity></ram:SpecifiedLineTradeDelivery>
      <ram:SpecifiedLineTradeSettlement>
        <ram:ApplicableTradeTax><ram:TypeCode>VAT</ram:TypeCode><ram:CategoryCode>S</ram:CategoryCode><ram:RateApplicablePercent>{rate}</ram:RateApplicablePercent></ram:ApplicableTradeTax>
        <ram:SpecifiedTradeSettlementLineMonetarySummation><ram:LineTotalAmount>{net}</ram:LineTotalAmount></ram:SpecifiedTradeSettlementLineMonetarySummation>
      </ram:SpecifiedLineTradeSettlement>
    </ram:IncludedSupplyChainTradeLineItem>",
            line = index + 1,
            name = escape(name),
            unit = decimal(*unit),
            rate = billing.rate,
            net = decimal(unit * quantity),
        ));
    }
    let vat = vat_id(billing)
        .map(|id| format!("<ram:SpecifiedTaxRegistration><ram:ID schemeID=\"VA\">{id}</ram:ID></ram:SpecifiedTaxRegistration>"))
        .unwrap_or_default();
    let means = billing
        .iban
        .as_ref()
        .map(|iban| format!("<ram:SpecifiedTradeSettlementPaymentMeans><ram:TypeCode>58</ram:TypeCode><ram:PayeePartyCreditorFinancialAccount><ram:IBANID>{iban}</ram:IBANID></ram:PayeePartyCreditorFinancialAccount></ram:SpecifiedTradeSettlementPaymentMeans>"))
        .unwrap_or_default();
    let day = |date: jiff::civil::Date| date.strftime("%Y%m%d").to_string();
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>
<rsm:CrossIndustryInvoice xmlns:rsm=\"urn:un:unece:uncefact:data:standard:CrossIndustryInvoice:100\" xmlns:ram=\"urn:un:unece:uncefact:data:standard:ReusableAggregateBusinessInformationEntity:100\" xmlns:udt=\"urn:un:unece:uncefact:data:standard:UnqualifiedDataType:100\">
  <rsm:ExchangedDocumentContext><ram:GuidelineSpecifiedDocumentContextParameter><ram:ID>urn:cen.eu:en16931:2017</ram:ID></ram:GuidelineSpecifiedDocumentContextParameter></rsm:ExchangedDocumentContext>
  <rsm:ExchangedDocument>
    <ram:ID>{number}</ram:ID>
    <ram:TypeCode>380</ram:TypeCode>
    <ram:IssueDateTime><udt:DateTimeString format=\"102\">{issued}</udt:DateTimeString></ram:IssueDateTime>
  </rsm:ExchangedDocument>
  <rsm:SupplyChainTradeTransaction>{lines}
    <ram:ApplicableHeaderTradeAgreement>
      <ram:SellerTradeParty>
        <ram:Name>{seller}</ram:Name>
        <ram:PostalTradeAddress><ram:LineOne>{street}</ram:LineOne><ram:CityName>{town}</ram:CityName><ram:CountryID>{country}</ram:CountryID></ram:PostalTradeAddress>
        {vat}
      </ram:SellerTradeParty>
      <ram:BuyerTradeParty><ram:Name>{buyer}</ram:Name></ram:BuyerTradeParty>
    </ram:ApplicableHeaderTradeAgreement>
    <ram:ApplicableHeaderTradeDelivery/>
    <ram:ApplicableHeaderTradeSettlement>
      <ram:PaymentReference>{number}</ram:PaymentReference>
      <ram:InvoiceCurrencyCode>{currency}</ram:InvoiceCurrencyCode>
      {means}
      <ram:ApplicableTradeTax><ram:CalculatedAmount>{tax}</ram:CalculatedAmount><ram:TypeCode>VAT</ram:TypeCode><ram:BasisAmount>{net}</ram:BasisAmount><ram:CategoryCode>S</ram:CategoryCode><ram:RateApplicablePercent>{rate}</ram:RateApplicablePercent></ram:ApplicableTradeTax>
      <ram:SpecifiedTradePaymentTerms><ram:DueDateDateTime><udt:DateTimeString format=\"102\">{due}</udt:DateTimeString></ram:DueDateDateTime></ram:SpecifiedTradePaymentTerms>
      <ram:SpecifiedTradeSettlementHeaderMonetarySummation>
        <ram:LineTotalAmount>{net}</ram:LineTotalAmount>
        <ram:TaxBasisTotalAmount>{net}</ram:TaxBasisTotalAmount>
        <ram:TaxTotalAmount currencyID=\"{currency}\">{tax}</ram:TaxTotalAmount>
        <ram:GrandTotalAmount>{total}</ram:GrandTotalAmount>
        <ram:DuePayableAmount>{total}</ram:DuePayableAmount>
      </ram:SpecifiedTradeSettlementHeaderMonetarySummation>
    </ram:ApplicableHeaderTradeSettlement>
  </rsm:SupplyChainTradeTransaction>
</rsm:CrossIndustryInvoice>
",
        number = escape(&billing.number),
        issued = day(billing.issued),
        due = day(billing.due),
        seller = escape(billing.seller),
        street = escape(billing.seller_street),
        town = escape(billing.seller_town),
        country = billing.country,
        buyer = escape(billing.buyer),
        currency = billing.currency,
        net = decimal(billing.net),
        tax = decimal(billing.tax),
        total = decimal(billing.total),
        rate = billing.rate,
    )
}

pub fn ubl(billing: &Billing) -> String {
    let mut lines = String::new();
    for (index, (name, quantity, unit)) in billing.lines.iter().enumerate() {
        lines.push_str(&format!(
            "
  <cac:InvoiceLine>
    <cbc:ID>{line}</cbc:ID>
    <cbc:InvoicedQuantity unitCode=\"C62\">{quantity}</cbc:InvoicedQuantity>
    <cbc:LineExtensionAmount currencyID=\"{currency}\">{net}</cbc:LineExtensionAmount>
    <cac:Item><cbc:Name>{name}</cbc:Name><cac:ClassifiedTaxCategory><cbc:ID>S</cbc:ID><cbc:Percent>{rate}</cbc:Percent><cac:TaxScheme><cbc:ID>VAT</cbc:ID></cac:TaxScheme></cac:ClassifiedTaxCategory></cac:Item>
    <cac:Price><cbc:PriceAmount currencyID=\"{currency}\">{unit}</cbc:PriceAmount></cac:Price>
  </cac:InvoiceLine>",
            line = index + 1,
            name = escape(name),
            currency = billing.currency,
            unit = decimal(*unit),
            rate = billing.rate,
            net = decimal(unit * quantity),
        ));
    }
    let vat = vat_id(billing)
        .map(|id| format!("<cac:PartyTaxScheme><cbc:CompanyID>{id}</cbc:CompanyID><cac:TaxScheme><cbc:ID>VAT</cbc:ID></cac:TaxScheme></cac:PartyTaxScheme>"))
        .unwrap_or_default();
    let account = billing
        .iban
        .as_ref()
        .map(|iban| {
            format!(
                "<cac:PayeeFinancialAccount><cbc:ID>{iban}</cbc:ID></cac:PayeeFinancialAccount>"
            )
        })
        .unwrap_or_default();
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>
<Invoice xmlns=\"urn:oasis:names:specification:ubl:schema:xsd:Invoice-2\" xmlns:cac=\"urn:oasis:names:specification:ubl:schema:xsd:CommonAggregateComponents-2\" xmlns:cbc=\"urn:oasis:names:specification:ubl:schema:xsd:CommonBasicComponents-2\">
  <cbc:CustomizationID>urn:cen.eu:en16931:2017</cbc:CustomizationID>
  <cbc:ID>{number}</cbc:ID>
  <cbc:IssueDate>{issued}</cbc:IssueDate>
  <cbc:DueDate>{due}</cbc:DueDate>
  <cbc:InvoiceTypeCode>380</cbc:InvoiceTypeCode>
  <cbc:DocumentCurrencyCode>{currency}</cbc:DocumentCurrencyCode>
  <cac:AccountingSupplierParty><cac:Party>
    <cac:PostalAddress><cbc:StreetName>{street}</cbc:StreetName><cbc:CityName>{town}</cbc:CityName><cac:Country><cbc:IdentificationCode>{country}</cbc:IdentificationCode></cac:Country></cac:PostalAddress>
    {vat}
    <cac:PartyLegalEntity><cbc:RegistrationName>{seller}</cbc:RegistrationName></cac:PartyLegalEntity>
  </cac:Party></cac:AccountingSupplierParty>
  <cac:AccountingCustomerParty><cac:Party><cac:PartyLegalEntity><cbc:RegistrationName>{buyer}</cbc:RegistrationName></cac:PartyLegalEntity></cac:Party></cac:AccountingCustomerParty>
  <cac:PaymentMeans><cbc:PaymentMeansCode>58</cbc:PaymentMeansCode><cbc:PaymentID>{number}</cbc:PaymentID>{account}</cac:PaymentMeans>
  <cac:TaxTotal>
    <cbc:TaxAmount currencyID=\"{currency}\">{tax}</cbc:TaxAmount>
    <cac:TaxSubtotal><cbc:TaxableAmount currencyID=\"{currency}\">{net}</cbc:TaxableAmount><cbc:TaxAmount currencyID=\"{currency}\">{tax}</cbc:TaxAmount><cac:TaxCategory><cbc:ID>S</cbc:ID><cbc:Percent>{rate}</cbc:Percent><cac:TaxScheme><cbc:ID>VAT</cbc:ID></cac:TaxScheme></cac:TaxCategory></cac:TaxSubtotal>
  </cac:TaxTotal>
  <cac:LegalMonetaryTotal>
    <cbc:LineExtensionAmount currencyID=\"{currency}\">{net}</cbc:LineExtensionAmount>
    <cbc:TaxExclusiveAmount currencyID=\"{currency}\">{net}</cbc:TaxExclusiveAmount>
    <cbc:TaxInclusiveAmount currencyID=\"{currency}\">{total}</cbc:TaxInclusiveAmount>
    <cbc:PayableAmount currencyID=\"{currency}\">{total}</cbc:PayableAmount>
  </cac:LegalMonetaryTotal>{lines}
</Invoice>
",
        number = escape(&billing.number),
        issued = billing.issued,
        due = billing.due,
        seller = escape(billing.seller),
        street = escape(billing.seller_street),
        town = escape(billing.seller_town),
        country = billing.country,
        buyer = escape(billing.buyer),
        currency = billing.currency,
        net = decimal(billing.net),
        tax = decimal(billing.tax),
        total = decimal(billing.total),
        rate = billing.rate,
    )
}

#[cfg(test)]
mod tests {
    use super::super::{Random, content};
    use super::*;
    use books_docs::read_invoice;

    #[test]
    fn a_made_up_invoice_reads_back_the_same_in_either_syntax() {
        for locale in content::Locale::ALL {
            let (_, facts, billing) = content::invoice(locale, &mut Random::new(5));
            for xml in [cii(&billing), ubl(&billing)] {
                let invoice = read_invoice(xml.as_bytes()).expect("an invoice");
                assert_eq!(invoice.number, facts.number);
                assert_eq!(invoice.issued_on.as_deref(), Some(facts.date.as_str()));
                assert_eq!(invoice.gross.as_deref(), Some(facts.total.as_str()));
                assert_eq!(
                    invoice.seller.name.as_deref(),
                    Some(facts.supplier.as_str())
                );
                assert_eq!(invoice.lines.len(), billing.lines.len());
                assert_eq!(invoice.payment.iban, billing.iban);
            }
        }
    }
}
