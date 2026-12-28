//! An invoice's VAT in the currency of the country it is due in.
//!
//! An invoice may be in any currency, but its VAT must then be given in the country's own as
//! well: article 230 of the EU's VAT directive asks it in every member state, and paragraph
//! 16.3.1 of VAT Notice 700 in the United Kingdom, in sterling.
//!
//! The figure is never worked out here. It is what the document posted to the accounts its VAT
//! is kept in, so the paper, the e-invoice and the book say the same to the cent. Where the book
//! holds no such figure, as when a book kept in dollars charges German VAT, the document leaves
//! it out rather than say something wrong, and whoever is issuing it is told so.

use grev_domain::{AccountId, Commodity, CommodityKind, Price, Split};
use grev_store::{InvoiceRow, InvoiceTaxRow, TaxCodeRow};

use super::einvoice::side;
use super::invoices::{kind_of, money};
use super::issue::{IssuePlan, SideSnapshot};
use crate::accounts::AccountIndex;
use crate::api::{
    CommodityView, CountryVat, InvoiceKind, StatedRate, StatedVat, VatLeftOut, VatLeftOutWhy,
};
use crate::app::App;
use crate::error::AppError;

/// The most decimal places a rate is stated with.
const RATE_PLACES: u8 = 6;

/// The currency a country asks an invoice to give its VAT in, by the letters it goes by in an
/// address or at the front of a VAT number, where Greece is EL and Northern Ireland XI. None for
/// a country outside the EU and the United Kingdom, where Grev knows of no such rule.
fn currency_of(country: &str) -> Option<&'static str> {
    Some(match country {
        // Bulgaria's has been the euro since 1 January 2026.
        "AT" | "BE" | "BG" | "CY" | "DE" | "EE" | "EL" | "ES" | "FI" | "FR" | "GR" | "HR"
        | "IE" | "IT" | "LT" | "LU" | "LV" | "MT" | "NL" | "PT" | "SI" | "SK" => "EUR",
        "CZ" => "CZK",
        "DK" => "DKK",
        "HU" => "HUF",
        "PL" => "PLN",
        "RO" => "RON",
        "SE" => "SEK",
        "GB" | "XI" => "GBP",
        _ => return None,
    })
}

/// What the country a tax is due in asks of an invoice.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Asked {
    /// To give its VAT in this currency, by its code.
    In(&'static str),
    /// Nothing that Grev knows of.
    Nothing,
    /// Nobody has said which country it is.
    Unknown,
    /// There are several countries, each asking for its own.
    Several,
}

/// What is asked for VAT under a code. One from a country's tax pack is that country's. Any other
/// is taken to be due where the business is registered for VAT, or else where it is.
fn asked(code: &TaxCodeRow, seller: &SideSnapshot) -> Asked {
    let known = |country: &str| currency_of(&country.to_uppercase());
    let pack = code.pack.trim();
    if pack.len() == 2 {
        return known(pack).map_or(Asked::Nothing, Asked::In);
    }
    let registered = seller.vat_id.trim().get(..2).and_then(known);
    let country = seller.country.trim();
    match registered.or_else(|| known(country)) {
        Some(currency) => Asked::In(currency),
        None if country.is_empty() => Asked::Unknown,
        None => Asked::Nothing,
    }
}

/// Whether a tax code is for VAT, rather than an American sales tax or the like: only VAT has a
/// category in an e-invoice.
fn is_vat(code: &TaxCodeRow) -> bool {
    !code.category.trim().is_empty()
}

/// A rate the way round it is best said: whichever ends within six places, the document's own
/// currency first, or else whichever is one or more. So the European Central Bank's rate reads
/// as it was published, for one euro, and a rate typed when issuing as it was typed.
fn stated_rate(rate: Price, document: &str, country: &str) -> StatedRate {
    let turned = rate.inverse();
    let as_it_is = rate.is_exact_in(RATE_PLACES)
        || (!turned.is_exact_in(RATE_PLACES) && rate.numerator() >= rate.denominator());
    let (from, to, rate) = if as_it_is {
        (document, country, rate)
    } else {
        (country, document, turned)
    };
    StatedRate {
        from: from.to_owned(),
        to: to.to_owned(),
        rate: rate.to_decimal(0, RATE_PLACES),
    }
}

impl App {
    /// The VAT of an invoice or credit note already issued, as it was posted.
    pub(crate) fn posted_country_vat(
        &self,
        index: &AccountIndex,
        invoice: &InvoiceRow,
    ) -> Result<Option<CountryVat>, AppError> {
        let read = self.store.read();
        let taxes = read.invoice_taxes(invoice.id)?;
        let seller = match read.invoice_snapshot(invoice.id)? {
            Some(snapshot) => side(&snapshot.seller)?,
            None => SideSnapshot::default(),
        };
        self.country_vat(index, invoice, &taxes, &seller, || {
            let stored = match invoice.txn {
                Some(txn) => read.transaction(txn)?,
                None => None,
            };
            Ok(stored.map_or_else(Vec::new, |stored| stored.transaction.splits))
        })
    }

    /// The VAT of a draft, as issuing it would post it.
    pub(crate) fn planned_country_vat(
        &self,
        index: &AccountIndex,
        plan: &IssuePlan,
    ) -> Result<Option<CountryVat>, AppError> {
        let seller = side(&plan.snapshot.seller)?;
        self.country_vat(index, &plan.invoice, &plan.taxes, &seller, || {
            Ok(plan.transaction.splits.clone())
        })
    }

    /// The VAT an invoice or credit note charges, in the currency of the country it is due in.
    /// None where the document is in that currency already, where it charges no VAT, or where the
    /// country asks for nothing. Tax the buyer works out is no part of it, and neither is a tax
    /// that is not VAT. The document's splits are read only where they are needed.
    fn country_vat(
        &self,
        index: &AccountIndex,
        invoice: &InvoiceRow,
        taxes: &[InvoiceTaxRow],
        seller: &SideSnapshot,
        splits: impl FnOnce() -> Result<Vec<Split>, AppError>,
    ) -> Result<Option<CountryVat>, AppError> {
        let kind = kind_of(invoice)?;
        if !matches!(kind, InvoiceKind::Invoice | InvoiceKind::CreditNote) {
            return Ok(None);
        }
        let codes = self.store.read().tax_codes()?;
        let charged: Vec<(&InvoiceTaxRow, &TaxCodeRow)> = taxes
            .iter()
            .filter(|row| row.amount != 0)
            .filter_map(|row| Some((row, codes.iter().find(|code| code.id == row.tax_code)?)))
            .filter(|(_, code)| !code.self_assessed)
            .collect();
        let mut asking: Option<Asked> = None;
        let mut accounts: Vec<Option<AccountId>> = Vec::new();
        for (row, code) in charged.iter().filter(|(_, code)| is_vat(code)) {
            let one = asked(code, seller);
            asking = Some(match asking {
                Some(before) if before != one => Asked::Several,
                _ => one,
            });
            if !accounts.contains(&row.account) {
                accounts.push(row.account);
            }
        }
        let kept: Vec<&Commodity> = accounts
            .iter()
            .flatten()
            .map(|account| index.commodity_of(*account))
            .collect::<Result<_, _>>()?;
        let document = index.commodity(invoice.currency)?;
        let wanted = match asking {
            None | Some(Asked::Nothing) => return Ok(None),
            Some(Asked::In(wanted)) if document.code == wanted => return Ok(None),
            Some(Asked::In(wanted)) => Some(wanted),
            // With no country to go by, a document in the currency its VAT is kept in is taken to
            // be at home.
            Some(Asked::Unknown) if kept.iter().all(|kept| kept.id == document.id) => {
                return Ok(None);
            }
            Some(Asked::Unknown | Asked::Several) => None,
        };
        let elsewhere = kept.iter().find(|kept| {
            kept.kind != CommodityKind::Currency || Some(kept.code.as_str()) != wanted
        });
        let left_out = |why| {
            Ok(Some(CountryVat::LeftOut(VatLeftOut {
                currency: wanted.unwrap_or_default().to_owned(),
                kept_in: elsewhere
                    .or(kept.first())
                    .map_or_else(String::new, |kept| kept.code.clone()),
                why,
            })))
        };
        let Some(wanted) = wanted else {
            return left_out(VatLeftOutWhy::CountryUnknown);
        };
        if elsewhere.is_some() {
            return left_out(VatLeftOutWhy::KeptInAnother);
        }
        let Some(currency) = kept.first() else {
            return left_out(VatLeftOutWhy::PostedTogether);
        };
        // All the tax an account takes is posted as one split. Its value is what the document
        // charged, and its quantity is that in the account's own currency. Where no split has
        // that value, or some of the tax is not VAT, the book has no figure for the VAT alone.
        let sign = i128::from(kind.owed_sign());
        let splits = splits()?;
        let mut minor = 0_i128;
        for account in accounts {
            let parts = || charged.iter().filter(|(row, _)| row.account == account);
            if !parts().all(|(_, code)| is_vat(code)) {
                return left_out(VatLeftOutWhy::PostedTogether);
            }
            let value = -sign * parts().map(|(row, _)| i128::from(row.amount)).sum::<i128>();
            let posted = splits.iter().find(|split| {
                Some(split.account) == account && i128::from(split.value.minor()) == value
            });
            match posted {
                Some(split) => minor += -sign * i128::from(split.quantity.minor()),
                // What comes to nothing is not posted at all.
                None if value == 0 => {}
                None => return left_out(VatLeftOutWhy::PostedTogether),
            }
        }
        let minor = i64::try_from(minor).map_err(|_| grev_business::FiguresError::TooLarge)?;
        let rate = match invoice.rate {
            Some((num, den)) => Some(stated_rate(Price::new(num, den)?, &document.code, wanted)),
            None => None,
        };
        Ok(Some(CountryVat::Stated(StatedVat {
            currency: CommodityView::from(*currency),
            amount: money(minor, currency.scale),
            rate,
        })))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(rate: Price, document: &str, country: &str) -> String {
        let said = stated_rate(rate, document, country);
        format!("{} 1 = {} {}", said.from, said.to, said.rate)
    }

    #[test]
    fn a_rate_is_said_the_way_round_it_was_given() {
        let price = |text| Price::parse_decimal(text).unwrap();
        // One typed is for one of the document's own currency.
        assert_eq!(said(price("0.9224"), "USD", "EUR"), "USD 1 = EUR 0.9224");
        assert_eq!(said(price("25.125"), "EUR", "CZK"), "EUR 1 = CZK 25.125");
        // The European Central Bank's is for one euro, and reaches the document turned round.
        assert_eq!(
            said(price("1.0841").inverse(), "USD", "EUR"),
            "EUR 1 = USD 1.0841"
        );
        // One that ends neither way is rounded, said the way that keeps more of it.
        let through = Price::new(10_841, 8_563).unwrap();
        assert_eq!(said(through, "GBP", "USD"), "GBP 1 = USD 1.266028");
        assert_eq!(
            said(through.inverse(), "USD", "GBP"),
            "GBP 1 = USD 1.266028"
        );
    }

    #[test]
    fn a_country_is_known_by_its_letters() {
        for (country, currency) in [
            ("DE", Some("EUR")),
            ("GR", Some("EUR")),
            ("EL", Some("EUR")),
            ("BG", Some("EUR")),
            ("CZ", Some("CZK")),
            ("DK", Some("DKK")),
            ("HU", Some("HUF")),
            ("PL", Some("PLN")),
            ("RO", Some("RON")),
            ("SE", Some("SEK")),
            ("GB", Some("GBP")),
            ("XI", Some("GBP")),
            ("US", None),
            ("CH", None),
            ("", None),
        ] {
            assert_eq!(currency_of(country), currency, "{country}");
        }
    }
}
