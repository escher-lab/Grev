//! E-invoices: an invoice or credit note written as Factur-X or XRechnung, from what was kept
//! when it was issued, so that the data says exactly what the paper says.
//!
//! The figures are the document's own: each line's amount, and each tax code's tax as it was
//! kept, the codes that share a category and a rate added together as EN 16931 asks. The two
//! sides are as they were the day it was issued. Before a number is given to a document for a
//! contact who takes e-invoices, what their format needs is checked here too, so that no number
//! goes to an invoice that cannot be sent.
//!
//! Every file is read back by Grev's own reader before it is handed over, and must say all it
//! was given.

use grev_business::{Exact, ExactError, Line, work_out};
use grev_docs::einvoice::{self, Need, Profile};
use grev_docs::invoice::{
    Endpoint, Invoice, InvoiceLine, InvoiceSyntax, Party, Payment, TaxBreakdown,
};
use grev_domain::{Rate, Rounding, Scale, TaxCodeId};
use grev_store::{InvoiceLineRow, InvoiceRow, PartyRow, StoreError, TaxCodeRow};

use super::invoices::{kind_of, money, state_of};
use super::issue::SideSnapshot;
use super::print::part_of;
use super::terms::terms_of;
use crate::accounts::AccountIndex;
use crate::api::{CountryVat, InvoiceFormat, InvoiceKind, InvoicePrint, InvoiceState};
use crate::app::App;
use crate::error::AppError;

/// The format a contact asks for, where it is an e-invoice.
pub(crate) fn profile_of(document_format: &str) -> Option<Profile> {
    match document_format {
        "factur_x" => Some(Profile::FacturX),
        "xrechnung" => Some(Profile::Xrechnung),
        _ => None,
    }
}

/// The code a format goes by in the engine's words: `factur_x` or `xrechnung`.
pub(crate) const fn format_code(profile: Profile) -> &'static str {
    match profile {
        Profile::FacturX => InvoiceFormat::FacturX.code(),
        Profile::Xrechnung => InvoiceFormat::Xrechnung.code(),
    }
}

/// A tax code as a document's lines use it: its category on an e-invoice, and its rate on the
/// document, the sum of its parts'.
struct UsedCode {
    row: TaxCodeRow,
    rate: Rate,
    /// The tax it charges on the document.
    tax: i64,
}

impl App {
    /// What a document says as an e-invoice in `profile`, from what it kept when it was issued,
    /// or for a draft what it would keep if issued now. Refuses a document that is not an
    /// invoice or a credit note, a tax code the format cannot carry, and anything the format
    /// needs that the document lacks. `party` is its contact where it is not yet written.
    pub(crate) fn einvoice_of(
        &self,
        invoice: &InvoiceRow,
        lines: &[InvoiceLineRow],
        party: Option<&PartyRow>,
        profile: Profile,
    ) -> Result<Invoice, AppError> {
        let kind = kind_of(invoice)?;
        if !matches!(kind, InvoiceKind::Invoice | InvoiceKind::CreditNote) {
            return Err(AppError::InvoiceKindWrong {
                wanted: "an invoice or a credit note",
                kind: kind.code(),
            });
        }
        let draft = state_of(invoice)? == InvoiceState::Draft;
        let read = self.store.read();
        let business = read.business()?.ok_or(AppError::BusinessNotSetUp)?;
        let party = match party {
            Some(party) => party.clone(),
            None => read
                .party(invoice.party)?
                .ok_or_else(|| AppError::ContactNotFound {
                    reference: invoice.party.to_string(),
                })?,
        };
        let index = AccountIndex::load(read)?;
        let currency = index.commodity(invoice.currency)?.clone();
        let scale = currency.scale;

        // Who the two sides were: as kept when it was issued, or as they are now for a draft.
        let kept = if draft {
            None
        } else {
            read.invoice_snapshot(invoice.id)?
        };
        let (ours, theirs) = match kept {
            Some(snapshot) => (side(&snapshot.seller)?, side(&snapshot.buyer)?),
            None => (
                SideSnapshot::of_business(&business),
                SideSnapshot::of_party(&party, kind.role(), &business),
            ),
        };

        // The codes the lines use, each with its rate and tax on the document: as kept once
        // issued, as worked out now for a draft. A code the buyer assesses charges nothing here.
        let all_codes = read.tax_codes()?;
        let mut used: Vec<UsedCode> = Vec::new();
        let mut line_codes: Vec<Option<usize>> = Vec::with_capacity(lines.len());
        for line in lines {
            let Some(code_id) = line.tax_code else {
                line_codes.push(None);
                continue;
            };
            if let Some(place) = used.iter().position(|code| code.row.id == code_id) {
                line_codes.push(Some(place));
                continue;
            }
            let row = all_codes
                .iter()
                .find(|code| code.id == code_id)
                .ok_or_else(|| corrupt(format!("tax code {code_id} is missing")))?
                .clone();
            line_codes.push(Some(used.len()));
            used.push(UsedCode {
                row,
                rate: Rate::ZERO,
                tax: 0,
            });
        }
        let (nets, net, tax, rounding, total) = if draft {
            let worked = self.work_out_document(invoice, lines)?;
            for part in &worked.figures.taxes {
                let code = &worked.taxed.codes[part.code];
                if code.self_assessed {
                    continue;
                }
                if let Some(used) = used.iter_mut().find(|used| used.row.id == code.id) {
                    used.rate = used.rate.plus(part.rate)?;
                    used.tax += part.amount;
                }
            }
            let figures = worked.figures;
            (
                figures.nets,
                figures.net,
                figures.tax,
                figures.rounding,
                figures.total,
            )
        } else {
            for row in read.invoice_taxes(invoice.id)? {
                if let Some(used) = used.iter_mut().find(|used| used.row.id == row.tax_code)
                    && !used.row.self_assessed
                {
                    used.rate = used.rate.plus(Rate::new(row.rate.0, row.rate.1)?)?;
                    used.tax += row.amount;
                }
            }
            // Each line's net as it was worked out when the document was issued: from its kept
            // amount and the rates kept with it.
            let figure_lines: Vec<Line> = lines
                .iter()
                .zip(&line_codes)
                .map(|(line, code)| Line {
                    amount: line.amount,
                    code: *code,
                })
                .collect();
            let rates: Vec<Vec<Rate>> = used.iter().map(|code| vec![code.rate]).collect();
            let figures = work_out(&figure_lines, &rates, invoice.prices_include_tax)?;
            if figures.net != invoice.net {
                return Err(corrupt(format!(
                    "the lines of {} no longer add up to its kept net",
                    invoice.number
                )));
            }
            (
                figures.nets,
                invoice.net,
                invoice.tax,
                invoice.rounding,
                invoice.total,
            )
        };

        // Each code must have a category an e-invoice knows, and a rate its category allows.
        for code in &used {
            let category = code.row.category.trim();
            let why = match category {
                "" => Some("category"),
                "S" if code.rate.is_zero() => Some("rate"),
                "Z" | "E" | "AE" | "K" | "G" | "O" if !code.rate.is_zero() => Some("rate"),
                "O" if used.iter().any(|other| other.row.category.trim() != "O") => Some("alone"),
                _ => None,
            };
            if let Some(why) = why {
                return Err(AppError::EinvoiceTaxCode {
                    code: code.row.code.clone(),
                    why,
                });
            }
        }
        let outside = used.iter().any(|code| code.row.category.trim() == "O");

        // The tax by category and rate, codes that share both added together.
        let rate_text = |code: &UsedCode| -> Option<String> {
            (code.row.category.trim() != "O")
                .then(|| code.rate.to_percent(Rate::MAX_PERCENT_PLACES))
        };
        let mut groups: Vec<(TaxBreakdown, i64, i64, Vec<TaxCodeId>)> = Vec::new();
        for (place, code) in line_codes.iter().enumerate() {
            let Some(code) = code else { continue };
            let used_code = &used[*code];
            let category = used_code.row.category.trim().to_owned();
            let rate = rate_text(used_code);
            let at = match groups.iter().position(|(group, ..)| {
                group.category.as_deref() == Some(category.as_str()) && group.rate == rate
            }) {
                Some(at) => at,
                None => {
                    groups.push((
                        TaxBreakdown {
                            category: Some(category.clone()),
                            rate: rate.clone(),
                            ..TaxBreakdown::default()
                        },
                        0,
                        0,
                        Vec::new(),
                    ));
                    groups.len() - 1
                }
            };
            let (group, base, amount, codes) = &mut groups[at];
            *base += nets[place];
            if !codes.contains(&used_code.row.id) {
                codes.push(used_code.row.id);
                *amount += used_code.tax;
                // Only what is not charged at a rate says why.
                if ["E", "AE", "K", "G", "O"].contains(&category.as_str()) {
                    let reason = used_code.row.exemption_reason.trim();
                    if !reason.is_empty() {
                        group.exemption_reason = Some(match group.exemption_reason.take() {
                            Some(before) if before.contains(reason) => before,
                            Some(before) => format!("{before}; {reason}"),
                            None => reason.to_owned(),
                        });
                    }
                    let code = used_code.row.exemption_code.trim();
                    if !code.is_empty() && group.exemption_code.is_none() {
                        group.exemption_code = Some(code.to_owned());
                    }
                }
            }
        }
        // What is outside the scope of VAT has no rate, and the standard lets it be left out.
        // XRechnung wants one for every tax all the same (BR-DE-14), so there it is nought.
        let no_rate = (profile == Profile::Xrechnung).then(|| Rate::ZERO.to_percent(0));
        let taxes: Vec<TaxBreakdown> = groups
            .iter()
            .map(|(group, base, amount, _)| TaxBreakdown {
                rate: group.rate.clone().or_else(|| no_rate.clone()),
                base: Some(money(*base, scale)),
                amount: Some(money(*amount, scale)),
                ..group.clone()
            })
            .collect();

        // The lines.
        let mut written = Vec::with_capacity(lines.len());
        for (place, line) in lines.iter().enumerate() {
            let code = line_codes[place].map(|code| &used[code]);
            let prices = line_prices(
                Exact::new(line.quantity.0, line.quantity.1)?,
                Exact::new(line.price.0, line.price.1)?,
                Rate::new(line.discount.0, line.discount.1)?,
                nets[place],
                scale,
                invoice.prices_include_tax,
                code.map_or(Rate::ZERO, |code| code.rate),
            )?;
            written.push(InvoiceLine {
                id: Some((place + 1).to_string()),
                name: given(&line.description),
                quantity: Some(prices.quantity.to_decimal()),
                unit: Some(einvoice::unit_code(&line.unit).to_owned()),
                unit_price: Some(prices.net),
                gross_price: prices.gross,
                price_discount: prices.discount,
                net: Some(money(nets[place], scale)),
                category: code.map(|code| code.row.category.trim().to_owned()),
                rate: code.and_then(rate_text),
                period_from: line.period_from.map(|date| date.to_string()),
                period_to: line.period_to.map(|date| date.to_string()),
            });
        }

        // What has been paid and what is due, as the paper says: an invoice is paid and
        // credited; a credit note's whole amount is the credit. What is due is always the total
        // less what is paid, as EN 16931 has it, and so is below nought where the total is.
        let paid = if kind == InvoiceKind::Invoice && !draft {
            part_of(total, total - self.open_on(invoice)?)
        } else {
            0
        };
        // A credit asks for no money, and neither does an invoice below nothing, which the
        // seller owes: there is no day to pay by and nowhere to pay.
        let asks = kind == InvoiceKind::Invoice && total >= 0;
        let due_on = if asks {
            Some(self.due_of(invoice)?.to_string())
        } else {
            None
        };
        let preceding = match invoice.credits {
            Some(id) => read.invoice(id)?,
            None => None,
        };
        let iban: String = ours
            .iban
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect::<String>()
            .to_uppercase();
        let payment = if asks {
            Payment {
                means: (!iban.is_empty()).then(|| "58".to_owned()),
                iban: given(&iban),
                bic: (!iban.is_empty()).then(|| given(&ours.bic)).flatten(),
                reference: given(&invoice.number),
                terms: None,
            }
        } else {
            Payment {
                reference: given(&invoice.number),
                means: Some(einvoice::CLEARED.to_owned()),
                ..Payment::default()
            }
        };

        let mut seller = party_of(&ours, email_endpoint(&ours.email));
        seller.tax_number = given(&ours.tax_number);
        let buyer_endpoint = match (theirs.endpoint_scheme.trim(), theirs.endpoint_id.trim()) {
            (scheme, id) if !scheme.is_empty() && !id.is_empty() => Some(Endpoint {
                scheme: scheme.to_owned(),
                id: id.to_owned(),
            }),
            _ => email_endpoint(&theirs.email),
        };
        let mut buyer = party_of(&theirs, buyer_endpoint);
        buyer.id = given(&theirs.number);
        // A supply outside VAT names no VAT ids.
        if outside {
            seller.vat_id = None;
            buyer.vat_id = None;
        }
        let shipped_abroad = used.iter().any(|code| code.row.category.trim() == "K");
        // In another currency than the country's, its VAT is given in that too, as the paper gives
        // it: once issued, since it is what was posted.
        let country_vat = if draft {
            None
        } else {
            self.posted_country_vat(&index, invoice)?
        };
        let (tax_currency, tax_in_tax_currency) = match country_vat {
            Some(CountryVat::Stated(vat)) => (Some(vat.currency.code), Some(vat.amount)),
            Some(CountryVat::LeftOut(_)) | None => (None, None),
        };

        let model = Invoice {
            syntax: InvoiceSyntax::Cii,
            profile: Some(profile.guideline().to_owned()),
            process: profile.process().map(str::to_owned),
            credit_note: kind == InvoiceKind::CreditNote,
            number: given(&invoice.number),
            issued_on: Some(invoice.date.to_string()),
            due_on,
            delivered_on: Some(self.supplied_on(invoice)?.to_string()),
            deliver_to: shipped_abroad.then(|| deliver_to(&theirs, &buyer)),
            currency: Some(currency.code.clone()),
            tax_currency,
            buyer_reference: given(&invoice.buyer_ref),
            order_reference: given(&invoice.order_ref),
            preceding: preceding.as_ref().and_then(|row| given(&row.number)),
            preceding_on: preceding.as_ref().map(|row| row.date.to_string()),
            notes: Vec::new(),
            seller,
            buyer,
            lines_total: Some(money(net, scale)),
            net: Some(money(net, scale)),
            tax: Some(money(tax, scale)),
            tax_in_tax_currency,
            gross: Some(money(net + tax, scale)),
            paid: (paid != 0).then(|| money(paid, scale)),
            rounding: (rounding != 0).then(|| money(rounding, scale)),
            due: Some(money(total - paid, scale)),
            taxes,
            payment,
            lines: written,
        };

        let needs = einvoice::needs(&model, profile);
        if !needs.is_empty() {
            // An issued document keeps its two sides, its lines and its references as it was
            // issued with them; only a tax code's reason is read as the code is now.
            let (mut fields, mut kept) = (Vec::new(), Vec::new());
            for need in &needs {
                match need {
                    // Named by the tax codes in Grev that lack it, not by the category.
                    Need::TaxReason(category) => {
                        let codes: Vec<&str> = used
                            .iter()
                            .filter(|code| code.row.category.trim() == category)
                            .map(|code| code.row.code.as_str())
                            .collect();
                        fields.push(format!("tax_reason:{}", codes.join(" ")));
                    }
                    other if draft => fields.push(other.code()),
                    other => kept.push(other.code()),
                }
            }
            return Err(AppError::EinvoiceMissing {
                format: format_code(profile),
                kind: kind.code(),
                fields,
                kept,
            });
        }
        Ok(model)
    }

    /// What an issued document says as an e-invoice, with its words: the notes the paper
    /// prints and its sentences on how to pay, and for XRechnung an early-payment discount as
    /// Germany's public bodies read one.
    pub(crate) fn einvoice_with_words(
        &self,
        invoice: &InvoiceRow,
        profile: Profile,
        print: &InvoicePrint,
    ) -> Result<Invoice, AppError> {
        let lines = self.store.read().invoice_lines(invoice.id)?;
        let mut model = self.einvoice_of(invoice, &lines, None, profile)?;
        model.notes = print
            .notes
            .iter()
            .map(|note| plain(note))
            .filter(|note| !note.is_empty())
            .collect();
        let mut terms: Vec<String> = Vec::new();
        if profile == Profile::Xrechnung
            && !model.credit_note
            && invoice.total > 0
            && model.paid.is_none()
            && let Some(skonto) = self.skonto(invoice)?
        {
            terms.push(skonto);
        }
        terms.extend(
            print
                .payment
                .iter()
                .map(|sentence| plain(sentence))
                .filter(|sentence| !sentence.is_empty()),
        );
        if !terms.is_empty() {
            model.payment.terms = Some(terms.join("\n"));
        }
        Ok(model)
    }

    /// The e-invoice written, and read back: refused unless what is read says all it was
    /// given.
    pub(crate) fn einvoice_file(
        &self,
        model: &Invoice,
        profile: Profile,
    ) -> Result<Vec<u8>, AppError> {
        let xml = einvoice::write(model);
        let read = grev_docs::read_invoice(&xml);
        match read {
            Some(read) if read == *model => Ok(xml),
            other => Err(AppError::EinvoiceReadBackDiffers {
                format: format_code(profile),
                field: other
                    .map(|read| difference(model, &read))
                    .unwrap_or_else(|| "the whole file".to_owned()),
            }),
        }
    }

    /// An invoice's early-payment discount as XRechnung writes one in its terms: the days it
    /// holds for and its percentage, ended by a new line.
    fn skonto(&self, invoice: &InvoiceRow) -> Result<Option<String>, AppError> {
        let Some(terms_id) = invoice.terms else {
            return Ok(None);
        };
        let Some(row) = self.store.read().terms(terms_id)? else {
            return Ok(None);
        };
        let terms = terms_of(&row);
        let Some(until) = terms.discount_until(invoice.date) else {
            return Ok(None);
        };
        let days = (until - invoice.date).get_days();
        if days <= 0 {
            return Ok(None);
        }
        // Percent with two places: 2.00.
        let hundredths = Rounding::HalfAwayFromZero
            .divide(
                i128::from(row.discount.numerator()) * 10_000,
                i128::from(row.discount.denominator()),
            )
            .unwrap_or(0);
        Ok(Some(format!(
            "#SKONTO#TAGE={days}#PROZENT={}.{:02}#",
            hundredths / 100,
            hundredths % 100
        )))
    }
}

/// An email address as where e-invoices go.
fn email_endpoint(email: &str) -> Option<Endpoint> {
    let email = email.trim();
    (!email.is_empty()).then(|| Endpoint {
        scheme: "EM".to_owned(),
        id: email.to_owned(),
    })
}

/// A side of a document as an e-invoice's party.
/// Where goods supplied to another EU country went, by name and postal address: the contact's
/// delivery address where it gives a town, postcode and country, or else their own address.
fn deliver_to(theirs: &SideSnapshot, buyer: &Party) -> Party {
    let delivery = party_of(
        &SideSnapshot {
            name: theirs.name.clone(),
            lines: theirs.delivery_lines.clone(),
            postcode: theirs.delivery_postcode.clone(),
            city: theirs.delivery_city.clone(),
            region: theirs.delivery_region.clone(),
            country: theirs.delivery_country.clone(),
            ..SideSnapshot::default()
        },
        None,
    );
    let complete =
        delivery.country.is_some() && delivery.city.is_some() && delivery.postcode.is_some();
    let place = if complete { &delivery } else { buyer };
    Party {
        name: place.name.clone(),
        street: place.street.clone(),
        postcode: place.postcode.clone(),
        city: place.city.clone(),
        region: place.region.clone(),
        country: place.country.clone(),
        ..Party::default()
    }
}

fn party_of(side: &SideSnapshot, endpoint: Option<Endpoint>) -> Party {
    // At most three lines above the town: what there is beyond goes on the third.
    let mut street: Vec<String> = side
        .lines
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_owned)
        .collect();
    if street.len() > 3 {
        let rest = street.split_off(2).join(", ");
        street.push(rest);
    }
    let country = side.country.trim().to_uppercase();
    Party {
        name: given(&side.name),
        vat_id: given(&side.vat_id),
        country: (country.len() == 2 && country.bytes().all(|byte| byte.is_ascii_uppercase()))
            .then_some(country),
        id: None,
        legal_id: given(&side.registration),
        tax_number: None,
        street,
        postcode: given(&side.postcode),
        city: given(&side.city),
        region: given(&side.region),
        contact: given(&side.contact),
        phone: given(&side.phone),
        email: given(&side.email),
        endpoint,
    }
}

/// What a line gives an e-invoice: how many, the price of one without tax, after any discount
/// on it, and where prices exclude tax and there is a discount, the price before it and the
/// discount.
struct Prices {
    quantity: Exact,
    net: String,
    gross: Option<String>,
    discount: Option<String>,
}

/// EN 16931 has no price below nought, so a line at one has its quantity turned below nought
/// instead. No price is typed below nought. But an invoice issued when all the cents that prices
/// including tax leave over went to one line can have one whose net they took there.
fn line_prices(
    quantity: Exact,
    price: Exact,
    discount: Rate,
    net: i64,
    scale: Scale,
    include_tax: bool,
    rate: Rate,
) -> Result<Prices, ExactError> {
    let below = if include_tax && !quantity.is_zero() {
        net != 0 && (net < 0) != quantity.is_negative()
    } else {
        price.is_negative()
    };
    let turned = |figure: Exact| Exact::new(-figure.numerator(), figure.denominator());
    let (quantity, price) = if below {
        (turned(quantity)?, turned(price)?)
    } else {
        (quantity, price)
    };
    let price_num = i128::from(price.numerator());
    let price_den = i128::from(price.denominator());
    // The price after its discount: price × (1 − discount).
    let kept = i128::from(discount.denominator()) - i128::from(discount.numerator());
    let after = (
        price_num * kept,
        price_den * i128::from(discount.denominator()),
    );
    if !include_tax {
        let net_price = decimal(after.0, after.1);
        if discount.is_zero() {
            return Ok(Prices {
                quantity,
                net: net_price,
                gross: None,
                discount: None,
            });
        }
        // The discount on one: the price times the discount.
        let off = (
            price_num * i128::from(discount.numerator()),
            price_den * i128::from(discount.denominator()),
        );
        return Ok(Prices {
            quantity,
            net: net_price,
            gross: Some(decimal(price_num, price_den)),
            discount: Some(decimal(off.0, off.1)),
        });
    }
    // Where prices include tax, the price of one is the line's net shared over its quantity;
    // with no quantity, the price after its discount less its tax.
    let unit = 10_i128.pow(u32::from(scale.places()));
    let net_price = if quantity.is_zero() {
        decimal(
            after.0 * i128::from(rate.denominator()),
            after.1 * (i128::from(rate.denominator()) + i128::from(rate.numerator())),
        )
    } else {
        decimal(
            i128::from(net) * i128::from(quantity.denominator()),
            unit * i128::from(quantity.numerator()),
        )
    };
    Ok(Prices {
        quantity,
        net: net_price,
        gross: None,
        discount: None,
    })
}

/// A fraction as decimal text: exactly where it ends within ten places, and otherwise rounded
/// half away from nought to six, with no places it does not need.
fn decimal(num: i128, den: i128) -> String {
    if den == 0 {
        return "0".to_owned();
    }
    let (num, den) = if den < 0 { (-num, -den) } else { (num, den) };
    let exact = (0..=10_u32).find(|places| (num * 10_i128.pow(*places)) % den == 0);
    let places = exact.unwrap_or(6);
    let scaled = Rounding::HalfAwayFromZero
        .divide(num * 10_i128.pow(places), den)
        .unwrap_or(0);
    let unit = 10_i128.pow(places);
    let sign = if scaled < 0 { "-" } else { "" };
    let magnitude = scaled.unsigned_abs();
    let unit = unit.unsigned_abs();
    if places == 0 {
        return format!("{sign}{magnitude}");
    }
    let fraction = format!("{:0width$}", magnitude % unit, width = places as usize);
    let fraction = fraction.trim_end_matches('0');
    if fraction.is_empty() {
        format!("{sign}{}", magnitude / unit)
    } else {
        format!("{sign}{}.{fraction}", magnitude / unit)
    }
}

/// Text that is something, its ends tidied; none for nothing.
fn given(text: &str) -> Option<String> {
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_owned())
}

/// Text as an e-invoice carries it: its line ends plain, its ends tidied.
fn plain(text: &str) -> String {
    text.replace("\r\n", "\n")
        .replace('\r', "\n")
        .trim()
        .to_owned()
}

/// A side kept with a document.
pub(super) fn side(json: &str) -> Result<SideSnapshot, AppError> {
    serde_json::from_str(json).map_err(|error| {
        AppError::Store(StoreError::Corrupt {
            what: format!("a document's snapshot could not be read: {error}"),
        })
    })
}

fn corrupt(what: String) -> AppError {
    AppError::Store(StoreError::Corrupt { what })
}

/// Where what was read differs from what was written first, as a path such as
/// `lines.2.unit_price`.
fn difference(written: &Invoice, read: &Invoice) -> String {
    let (Ok(written), Ok(read)) = (serde_json::to_value(written), serde_json::to_value(read))
    else {
        return "the whole file".to_owned();
    };
    first_difference(&written, &read).unwrap_or_else(|| "the whole file".to_owned())
}

fn first_difference(written: &serde_json::Value, read: &serde_json::Value) -> Option<String> {
    use serde_json::Value;
    if written == read {
        return None;
    }
    match (written, read) {
        (Value::Object(written), Value::Object(read)) => {
            let mut keys: Vec<&String> = written.keys().chain(read.keys()).collect();
            keys.sort();
            keys.dedup();
            for key in keys {
                let (one, other) = (
                    written.get(key).unwrap_or(&Value::Null),
                    read.get(key).unwrap_or(&Value::Null),
                );
                if one != other {
                    return Some(match first_difference(one, other) {
                        Some(below) if !below.is_empty() => format!("{key}.{below}"),
                        _ => key.clone(),
                    });
                }
            }
            None
        }
        (Value::Array(written), Value::Array(read)) => {
            for place in 0..written.len().max(read.len()) {
                let (one, other) = (
                    written.get(place).unwrap_or(&Value::Null),
                    read.get(place).unwrap_or(&Value::Null),
                );
                if one != other {
                    return Some(match first_difference(one, other) {
                        Some(below) if !below.is_empty() => format!("{}.{below}", place + 1),
                        _ => (place + 1).to_string(),
                    });
                }
            }
            None
        }
        _ => Some(String::new()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fractions_are_written_exactly_where_they_end() {
        assert_eq!(decimal(153, 2), "76.5");
        assert_eq!(decimal(85, 1), "85");
        assert_eq!(decimal(-1, 4), "-0.25");
        assert_eq!(decimal(100, 3), "33.333333");
        assert_eq!(decimal(0, 7), "0");
    }

    #[test]
    fn no_price_is_below_nought() {
        let said = |quantity: &str, price: &str, discount: &str, net, include_tax| {
            let prices = line_prices(
                Exact::parse(quantity).unwrap(),
                Exact::parse(price).unwrap(),
                Rate::parse_percent(discount).unwrap(),
                net,
                Scale::new(2).unwrap(),
                include_tax,
                Rate::parse_percent("19").unwrap(),
            )
            .unwrap();
            [
                prices.quantity.to_decimal(),
                prices.net,
                prices.gross.unwrap_or_default(),
                prices.discount.unwrap_or_default(),
            ]
        };
        // So many fewer at the price are as they were typed.
        assert_eq!(said("-2", "50", "0", -10_000, false), ["-2", "50", "", ""]);
        assert_eq!(said("-2", "119", "0", -20_000, true), ["-2", "100", "", ""]);
        // One kept at a price below nought is one fewer at that price, and what it was before
        // its discount and what came off it are turned with it.
        assert_eq!(
            said("1", "-100", "0", -10_000, false),
            ["-1", "100", "", ""]
        );
        assert_eq!(
            said("2", "-50", "10", -9_000, false),
            ["-2", "45", "50", "5"]
        );
        assert_eq!(said("1", "-119", "0", -10_000, true), ["-1", "100", "", ""]);
        // So is one whose net the cents left over once took below nought, either way round.
        assert_eq!(said("1", "0.03", "0", -2, true), ["-1", "0.02", "", ""]);
        assert_eq!(said("-1", "0.03", "0", 2, true), ["1", "0.02", "", ""]);
        // None of something still has its price.
        assert_eq!(said("0", "119", "0", 0, true), ["0", "100", "", ""]);
        assert_eq!(said("3", "0", "0", 0, true), ["3", "0", "", ""]);
    }

    #[test]
    fn a_difference_is_named_by_its_path() {
        let written = Invoice {
            lines: vec![InvoiceLine::default(), InvoiceLine::default()],
            ..Invoice::default()
        };
        let mut read = written.clone();
        read.lines[1].unit_price = Some("1".to_owned());
        assert_eq!(difference(&written, &read), "lines.2.unit_price");
    }
}
