//! The business's own details, its contacts, terms of payment, tax codes and rates, and the
//! series numbers are given from.
//!
//! These are kept beside the ledger: none of them changes a transaction or an account's balance.
//! Their subjects (`business`, `party:`, `terms:`, `tax:`, `series:`) say so to everything that
//! works figures out from the ledger, so a new contact never sends the register or the lots back
//! to the start.

use books_domain::{
    AccountId, CommodityId, Date, DocumentId, PartyId, Rate, SeriesId, TaxCodeId, TaxCodePartId,
    TaxRateId, TaxRateValueId, TermsId,
};
use rusqlite::{OptionalExtension, Row, params, params_from_iter};

use crate::error::StoreError;
use crate::queries::{Queries, parse};
use crate::store::Writer;

/// A postal address: the street lines, one to a line, then the rest.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Address {
    pub lines: String,
    pub postcode: String,
    pub city: String,
    pub region: String,
    /// An ISO 3166 country code, such as US or DE.
    pub country: String,
}

/// The business's own details.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct BusinessRow {
    pub name: String,
    pub address: Address,
    pub contact: String,
    pub email: String,
    pub phone: String,
    pub website: String,
    pub vat_id: String,
    pub tax_number: String,
    pub registration: String,
    pub sales_tax_permit: String,
    /// Whether it charges no VAT under Germany's small-business exemption.
    pub small_business: bool,
    pub iban: String,
    pub bic: String,
    /// How to pay, in words.
    pub payment_words: String,
    pub logo: Option<DocumentId>,
    /// The language invoices are written in unless a contact says otherwise: `en` or `de`.
    pub language: String,
    pub terms: Option<TermsId>,
    pub charge_account: Option<AccountId>,
    pub discount_allowed_account: Option<AccountId>,
    pub discount_received_account: Option<AccountId>,
    pub write_off_account: Option<AccountId>,
    pub rounding_account: Option<AccountId>,
}

/// Anyone the business deals with.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct PartyRow {
    pub id: PartyId,
    pub name: String,
    pub customer: bool,
    pub supplier: bool,
    pub employee: bool,
    pub customer_number: Option<String>,
    pub supplier_number: Option<String>,
    pub employee_number: Option<String>,
    pub contact: String,
    pub email: String,
    pub phone: String,
    pub address: Address,
    /// Where goods go, where that differs.
    pub delivery: Address,
    pub vat_id: String,
    pub tax_number: String,
    pub registration: String,
    pub endpoint_scheme: String,
    pub endpoint_id: String,
    pub buyer_reference: String,
    pub iban: String,
    pub bic: String,
    pub currency: Option<CommodityId>,
    pub terms: Option<TermsId>,
    pub tax_code: Option<TaxCodeId>,
    pub exempt_reason: String,
    pub exempt_certificate: String,
    pub exempt_until: Option<Date>,
    pub income_account: Option<AccountId>,
    pub expense_account: Option<AccountId>,
    pub card_account: Option<AccountId>,
    pub prices_include_tax: bool,
    pub discount: Rate,
    /// The most they may owe, in their currency's smallest units.
    pub credit_limit: Option<i64>,
    pub language: String,
    /// `pdf`, `factur_x` or `xrechnung`.
    pub document_format: String,
    pub notes: String,
    pub active: bool,
}

/// When payment is due.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct TermsRow {
    pub id: TermsId,
    pub name: String,
    /// `days` or `next_month`.
    pub kind: String,
    pub due: i32,
    pub cutoff: i32,
    pub discount_days: i32,
    pub discount: Rate,
    pub active: bool,
}

/// One rate an authority charges.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct TaxRateRow {
    pub id: TaxRateId,
    pub code: String,
    pub name: String,
    pub pack: String,
    pub sales_account: Option<AccountId>,
    pub purchases_account: Option<AccountId>,
    pub active: bool,
}

/// What a rate is from one date until the next value's.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct TaxRateValueRow {
    pub id: TaxRateValueId,
    pub rate: TaxRateId,
    pub from: Date,
    pub value: Rate,
    pub source: String,
}

/// What a document's line is taxed under, with the rates it adds up, in order.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct TaxCodeRow {
    pub id: TaxCodeId,
    pub code: String,
    pub name: String,
    pub pack: String,
    pub sales: bool,
    pub purchases: bool,
    pub recoverable: bool,
    pub self_assessed: bool,
    pub category: String,
    pub exemption_code: String,
    pub exemption_reason: String,
    pub discount_lowers: bool,
    /// What an invoice taxed under it must say, by language, as a JSON object.
    pub notes: String,
    pub active: bool,
    /// The rates it adds up, each with the id of the link to it.
    pub parts: Vec<(TaxCodePartId, TaxRateId)>,
}

/// A series numbers are given from.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct SeriesRow {
    pub id: SeriesId,
    pub kind: String,
    pub name: String,
    pub pattern: String,
    pub yearly: bool,
    pub first: i64,
    pub active: bool,
}

fn id_or_none<T: std::str::FromStr>(
    text: Option<String>,
    what: &str,
) -> Result<Option<T>, StoreError> {
    text.map(|text| parse(&text, what)).transpose()
}

fn rate_of(num: i64, den: i64) -> Result<Rate, StoreError> {
    Rate::new(num, den).map_err(StoreError::corrupt)
}

const BUSINESS_COLUMNS: &str = "name, address, postcode, city, region, country, contact, email,
    phone, website, vat_id, tax_number, registration, sales_tax_permit, small_business, iban, bic,
    payment_words, logo_document_id, language, terms_id, charge_account_id,
    discount_allowed_account_id, discount_received_account_id, write_off_account_id,
    rounding_account_id";

fn read_business(row: &Row<'_>) -> Result<BusinessRow, StoreError> {
    Ok(BusinessRow {
        name: row.get(0)?,
        address: Address {
            lines: row.get(1)?,
            postcode: row.get(2)?,
            city: row.get(3)?,
            region: row.get(4)?,
            country: row.get(5)?,
        },
        contact: row.get(6)?,
        email: row.get(7)?,
        phone: row.get(8)?,
        website: row.get(9)?,
        vat_id: row.get(10)?,
        tax_number: row.get(11)?,
        registration: row.get(12)?,
        sales_tax_permit: row.get(13)?,
        small_business: row.get(14)?,
        iban: row.get(15)?,
        bic: row.get(16)?,
        payment_words: row.get(17)?,
        logo: id_or_none(row.get(18)?, "document id")?,
        language: row.get(19)?,
        terms: id_or_none(row.get(20)?, "terms id")?,
        charge_account: id_or_none(row.get(21)?, "account id")?,
        discount_allowed_account: id_or_none(row.get(22)?, "account id")?,
        discount_received_account: id_or_none(row.get(23)?, "account id")?,
        write_off_account: id_or_none(row.get(24)?, "account id")?,
        rounding_account: id_or_none(row.get(25)?, "account id")?,
    })
}

const PARTY_COLUMNS: &str = "id, name, customer, supplier, employee, customer_number,
    supplier_number, employee_number, contact, email, phone, address, postcode, city, region,
    country, delivery_address, delivery_postcode, delivery_city, delivery_region,
    delivery_country, vat_id, tax_number, registration, endpoint_scheme, endpoint_id,
    buyer_reference, iban, bic, currency_id, terms_id, tax_code_id, exempt_reason,
    exempt_certificate, exempt_until, income_account_id, expense_account_id, card_account_id,
    prices_include_tax, discount_num, discount_den, credit_limit, language, document_format,
    notes, active";

fn read_party(row: &Row<'_>) -> Result<PartyRow, StoreError> {
    let id: String = row.get(0)?;
    let exempt_until: Option<String> = row.get(34)?;
    Ok(PartyRow {
        id: parse(&id, "contact id")?,
        name: row.get(1)?,
        customer: row.get(2)?,
        supplier: row.get(3)?,
        employee: row.get(4)?,
        customer_number: row.get(5)?,
        supplier_number: row.get(6)?,
        employee_number: row.get(7)?,
        contact: row.get(8)?,
        email: row.get(9)?,
        phone: row.get(10)?,
        address: Address {
            lines: row.get(11)?,
            postcode: row.get(12)?,
            city: row.get(13)?,
            region: row.get(14)?,
            country: row.get(15)?,
        },
        delivery: Address {
            lines: row.get(16)?,
            postcode: row.get(17)?,
            city: row.get(18)?,
            region: row.get(19)?,
            country: row.get(20)?,
        },
        vat_id: row.get(21)?,
        tax_number: row.get(22)?,
        registration: row.get(23)?,
        endpoint_scheme: row.get(24)?,
        endpoint_id: row.get(25)?,
        buyer_reference: row.get(26)?,
        iban: row.get(27)?,
        bic: row.get(28)?,
        currency: id_or_none(row.get(29)?, "commodity id")?,
        terms: id_or_none(row.get(30)?, "terms id")?,
        tax_code: id_or_none(row.get(31)?, "tax code id")?,
        exempt_reason: row.get(32)?,
        exempt_certificate: row.get(33)?,
        exempt_until: exempt_until.map(|text| parse(&text, "date")).transpose()?,
        income_account: id_or_none(row.get(35)?, "account id")?,
        expense_account: id_or_none(row.get(36)?, "account id")?,
        card_account: id_or_none(row.get(37)?, "account id")?,
        prices_include_tax: row.get(38)?,
        discount: rate_of(row.get(39)?, row.get(40)?)?,
        credit_limit: row.get(41)?,
        language: row.get(42)?,
        document_format: row.get(43)?,
        notes: row.get(44)?,
        active: row.get(45)?,
    })
}

const TERMS_COLUMNS: &str =
    "id, name, kind, due, cutoff, discount_days, discount_num, discount_den, active";

fn read_terms(row: &Row<'_>) -> Result<TermsRow, StoreError> {
    let id: String = row.get(0)?;
    Ok(TermsRow {
        id: parse(&id, "terms id")?,
        name: row.get(1)?,
        kind: row.get(2)?,
        due: row.get(3)?,
        cutoff: row.get(4)?,
        discount_days: row.get(5)?,
        discount: rate_of(row.get(6)?, row.get(7)?)?,
        active: row.get(8)?,
    })
}

const RATE_COLUMNS: &str = "id, code, name, pack, sales_account_id, purchases_account_id, active";

fn read_rate(row: &Row<'_>) -> Result<TaxRateRow, StoreError> {
    let id: String = row.get(0)?;
    Ok(TaxRateRow {
        id: parse(&id, "tax rate id")?,
        code: row.get(1)?,
        name: row.get(2)?,
        pack: row.get(3)?,
        sales_account: id_or_none(row.get(4)?, "account id")?,
        purchases_account: id_or_none(row.get(5)?, "account id")?,
        active: row.get(6)?,
    })
}

const VALUE_COLUMNS: &str = "id, tax_rate_id, from_date, num, den, source";

fn read_value(row: &Row<'_>) -> Result<TaxRateValueRow, StoreError> {
    let id: String = row.get(0)?;
    let rate: String = row.get(1)?;
    let from: String = row.get(2)?;
    Ok(TaxRateValueRow {
        id: parse(&id, "tax rate value id")?,
        rate: parse(&rate, "tax rate id")?,
        from: parse(&from, "date")?,
        value: rate_of(row.get(3)?, row.get(4)?)?,
        source: row.get(5)?,
    })
}

const CODE_COLUMNS: &str = "id, code, name, pack, sales, purchases, recoverable, self_assessed,
    category, exemption_code, exemption_reason, discount_lowers, notes, active";

fn read_code(row: &Row<'_>) -> Result<TaxCodeRow, StoreError> {
    let id: String = row.get(0)?;
    Ok(TaxCodeRow {
        id: parse(&id, "tax code id")?,
        code: row.get(1)?,
        name: row.get(2)?,
        pack: row.get(3)?,
        sales: row.get(4)?,
        purchases: row.get(5)?,
        recoverable: row.get(6)?,
        self_assessed: row.get(7)?,
        category: row.get(8)?,
        exemption_code: row.get(9)?,
        exemption_reason: row.get(10)?,
        discount_lowers: row.get(11)?,
        notes: row.get(12)?,
        active: row.get(13)?,
        parts: Vec::new(),
    })
}

const SERIES_COLUMNS: &str = "id, kind, name, pattern, yearly, first, active";

fn read_series(row: &Row<'_>) -> Result<SeriesRow, StoreError> {
    let id: String = row.get(0)?;
    Ok(SeriesRow {
        id: parse(&id, "series id")?,
        kind: row.get(1)?,
        name: row.get(2)?,
        pattern: row.get(3)?,
        yearly: row.get(4)?,
        first: row.get(5)?,
        active: row.get(6)?,
    })
}

fn text_of<T: ToString>(id: Option<T>) -> Option<String> {
    id.map(|id| id.to_string())
}

fn not_found(what: &'static str, id: impl ToString) -> StoreError {
    StoreError::NotFound {
        what,
        id: id.to_string(),
    }
}

impl Writer<'_> {
    /// Records the business's details, in place of what was there.
    pub fn put_business(&self, row: &BusinessRow) -> Result<(), StoreError> {
        let sql = format!(
            "INSERT INTO business (id, {BUSINESS_COLUMNS})
             VALUES (1, ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16,
                     ?17, ?18, ?19, ?20, ?21, ?22, ?23, ?24, ?25, ?26)
             ON CONFLICT (id) DO UPDATE SET
                 name = excluded.name, address = excluded.address,
                 postcode = excluded.postcode, city = excluded.city, region = excluded.region,
                 country = excluded.country, contact = excluded.contact, email = excluded.email,
                 phone = excluded.phone, website = excluded.website, vat_id = excluded.vat_id,
                 tax_number = excluded.tax_number, registration = excluded.registration,
                 sales_tax_permit = excluded.sales_tax_permit,
                 small_business = excluded.small_business, iban = excluded.iban,
                 bic = excluded.bic, payment_words = excluded.payment_words,
                 logo_document_id = excluded.logo_document_id, language = excluded.language,
                 terms_id = excluded.terms_id, charge_account_id = excluded.charge_account_id,
                 discount_allowed_account_id = excluded.discount_allowed_account_id,
                 discount_received_account_id = excluded.discount_received_account_id,
                 write_off_account_id = excluded.write_off_account_id,
                 rounding_account_id = excluded.rounding_account_id"
        );
        self.conn.prepare_cached(&sql)?.execute(params![
            row.name,
            row.address.lines,
            row.address.postcode,
            row.address.city,
            row.address.region,
            row.address.country,
            row.contact,
            row.email,
            row.phone,
            row.website,
            row.vat_id,
            row.tax_number,
            row.registration,
            row.sales_tax_permit,
            row.small_business,
            row.iban,
            row.bic,
            row.payment_words,
            text_of(row.logo),
            row.language,
            text_of(row.terms),
            text_of(row.charge_account),
            text_of(row.discount_allowed_account),
            text_of(row.discount_received_account),
            text_of(row.write_off_account),
            text_of(row.rounding_account),
        ])?;
        Ok(())
    }

    pub fn insert_party(&self, row: &PartyRow) -> Result<(), StoreError> {
        let sql = format!(
            "INSERT INTO party ({PARTY_COLUMNS})
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17,
                     ?18, ?19, ?20, ?21, ?22, ?23, ?24, ?25, ?26, ?27, ?28, ?29, ?30, ?31, ?32,
                     ?33, ?34, ?35, ?36, ?37, ?38, ?39, ?40, ?41, ?42, ?43, ?44, ?45, ?46)"
        );
        self.conn
            .prepare_cached(&sql)?
            .execute(params_from_iter(party_params(row).iter()))?;
        Ok(())
    }

    /// Changes every detail of a contact. Its id stays.
    pub fn update_party(&self, row: &PartyRow) -> Result<(), StoreError> {
        let assignments: Vec<String> = PARTY_COLUMNS
            .split(',')
            .map(str::trim)
            .enumerate()
            .skip(1)
            .map(|(index, column)| format!("{column} = ?{}", index + 1))
            .collect();
        let sql = format!("UPDATE party SET {} WHERE id = ?1", assignments.join(", "));
        let updated = self
            .conn
            .prepare_cached(&sql)?
            .execute(params_from_iter(party_params(row).iter()))?;
        if updated != 1 {
            return Err(not_found("contact", row.id));
        }
        Ok(())
    }

    pub fn delete_party(&self, id: PartyId) -> Result<(), StoreError> {
        let deleted = self
            .conn
            .prepare_cached("DELETE FROM party WHERE id = ?1")?
            .execute([id.to_string()])?;
        if deleted != 1 {
            return Err(not_found("contact", id));
        }
        Ok(())
    }

    pub fn insert_terms(&self, row: &TermsRow) -> Result<(), StoreError> {
        self.conn
            .prepare_cached(
                "INSERT INTO terms (id, name, kind, due, cutoff, discount_days, discount_num,
                                    discount_den, active)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            )?
            .execute(params![
                row.id.to_string(),
                row.name,
                row.kind,
                row.due,
                row.cutoff,
                row.discount_days,
                row.discount.numerator(),
                row.discount.denominator(),
                row.active,
            ])?;
        Ok(())
    }

    pub fn update_terms(&self, row: &TermsRow) -> Result<(), StoreError> {
        let updated = self
            .conn
            .prepare_cached(
                "UPDATE terms SET name = ?2, kind = ?3, due = ?4, cutoff = ?5, discount_days = ?6,
                                  discount_num = ?7, discount_den = ?8, active = ?9
                  WHERE id = ?1",
            )?
            .execute(params![
                row.id.to_string(),
                row.name,
                row.kind,
                row.due,
                row.cutoff,
                row.discount_days,
                row.discount.numerator(),
                row.discount.denominator(),
                row.active,
            ])?;
        if updated != 1 {
            return Err(not_found("terms", row.id));
        }
        Ok(())
    }

    pub fn delete_terms(&self, id: TermsId) -> Result<(), StoreError> {
        let deleted = self
            .conn
            .prepare_cached("DELETE FROM terms WHERE id = ?1")?
            .execute([id.to_string()])?;
        if deleted != 1 {
            return Err(not_found("terms", id));
        }
        Ok(())
    }

    pub fn insert_tax_rate(&self, row: &TaxRateRow) -> Result<(), StoreError> {
        self.conn
            .prepare_cached(
                "INSERT INTO tax_rate (id, code, name, pack, sales_account_id, purchases_account_id,
                                       active)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            )?
            .execute(params![
                row.id.to_string(),
                row.code,
                row.name,
                row.pack,
                text_of(row.sales_account),
                text_of(row.purchases_account),
                row.active,
            ])?;
        Ok(())
    }

    pub fn update_tax_rate(&self, row: &TaxRateRow) -> Result<(), StoreError> {
        let updated = self
            .conn
            .prepare_cached(
                "UPDATE tax_rate SET code = ?2, name = ?3, pack = ?4, sales_account_id = ?5,
                                     purchases_account_id = ?6, active = ?7
                  WHERE id = ?1",
            )?
            .execute(params![
                row.id.to_string(),
                row.code,
                row.name,
                row.pack,
                text_of(row.sales_account),
                text_of(row.purchases_account),
                row.active,
            ])?;
        if updated != 1 {
            return Err(not_found("tax rate", row.id));
        }
        Ok(())
    }

    /// Removes a rate and its values. No code may still add it up.
    pub fn delete_tax_rate(&self, id: TaxRateId) -> Result<(), StoreError> {
        self.conn
            .prepare_cached("DELETE FROM tax_rate_value WHERE tax_rate_id = ?1")?
            .execute([id.to_string()])?;
        let deleted = self
            .conn
            .prepare_cached("DELETE FROM tax_rate WHERE id = ?1")?
            .execute([id.to_string()])?;
        if deleted != 1 {
            return Err(not_found("tax rate", id));
        }
        Ok(())
    }

    pub fn insert_tax_rate_value(&self, row: &TaxRateValueRow) -> Result<(), StoreError> {
        self.conn
            .prepare_cached(
                "INSERT INTO tax_rate_value (id, tax_rate_id, from_date, num, den, source)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            )?
            .execute(params![
                row.id.to_string(),
                row.rate.to_string(),
                row.from.to_string(),
                row.value.numerator(),
                row.value.denominator(),
                row.source,
            ])?;
        Ok(())
    }

    /// Changes a value's date, figure and source. The rate it is a value of stays.
    pub fn update_tax_rate_value(&self, row: &TaxRateValueRow) -> Result<(), StoreError> {
        let updated = self
            .conn
            .prepare_cached(
                "UPDATE tax_rate_value SET from_date = ?2, num = ?3, den = ?4, source = ?5
                  WHERE id = ?1",
            )?
            .execute(params![
                row.id.to_string(),
                row.from.to_string(),
                row.value.numerator(),
                row.value.denominator(),
                row.source,
            ])?;
        if updated != 1 {
            return Err(not_found("tax rate value", row.id));
        }
        Ok(())
    }

    pub fn delete_tax_rate_value(&self, id: TaxRateValueId) -> Result<(), StoreError> {
        let deleted = self
            .conn
            .prepare_cached("DELETE FROM tax_rate_value WHERE id = ?1")?
            .execute([id.to_string()])?;
        if deleted != 1 {
            return Err(not_found("tax rate value", id));
        }
        Ok(())
    }

    /// Records a new tax code with its parts.
    pub fn insert_tax_code(&self, row: &TaxCodeRow) -> Result<(), StoreError> {
        self.conn
            .prepare_cached(
                "INSERT INTO tax_code (id, code, name, pack, sales, purchases, recoverable,
                                       self_assessed, category, exemption_code, exemption_reason,
                                       discount_lowers, notes, active)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
            )?
            .execute(params_from_iter(code_params(row).iter()))?;
        self.put_code_parts(row)
    }

    /// Changes a tax code and the rates it adds up: parts kept stay, parts gone go, new ones
    /// are added, and all take their new order.
    pub fn update_tax_code(&self, row: &TaxCodeRow) -> Result<(), StoreError> {
        let updated = self
            .conn
            .prepare_cached(
                "UPDATE tax_code SET code = ?2, name = ?3, pack = ?4, sales = ?5, purchases = ?6,
                                     recoverable = ?7, self_assessed = ?8, category = ?9,
                                     exemption_code = ?10, exemption_reason = ?11,
                                     discount_lowers = ?12, notes = ?13, active = ?14
                  WHERE id = ?1",
            )?
            .execute(params_from_iter(code_params(row).iter()))?;
        if updated != 1 {
            return Err(not_found("tax code", row.id));
        }
        self.put_code_parts(row)
    }

    fn put_code_parts(&self, row: &TaxCodeRow) -> Result<(), StoreError> {
        let existing: Vec<(String, String)> = self
            .conn
            .prepare_cached("SELECT id, tax_rate_id FROM tax_code_part WHERE tax_code_id = ?1")?
            .query_map([row.id.to_string()], |found| {
                Ok((found.get(0)?, found.get(1)?))
            })?
            .collect::<Result<_, _>>()?;
        let kept: Vec<String> = row.parts.iter().map(|(id, _)| id.to_string()).collect();
        for (id, _) in &existing {
            if !kept.contains(id) {
                self.conn
                    .prepare_cached("DELETE FROM tax_code_part WHERE id = ?1")?
                    .execute([id])?;
            }
        }
        for (position, (part, rate)) in row.parts.iter().enumerate() {
            let id = part.to_string();
            if existing.iter().any(|(found, _)| *found == id) {
                self.conn
                    .prepare_cached("UPDATE tax_code_part SET position = ?2 WHERE id = ?1")?
                    .execute(params![id, position as i64])?;
            } else {
                self.conn
                    .prepare_cached(
                        "INSERT INTO tax_code_part (id, tax_code_id, tax_rate_id, position)
                         VALUES (?1, ?2, ?3, ?4)",
                    )?
                    .execute(params![
                        id,
                        row.id.to_string(),
                        rate.to_string(),
                        position as i64
                    ])?;
            }
        }
        Ok(())
    }

    /// Removes a tax code and its parts. Nothing may still name it.
    pub fn delete_tax_code(&self, id: TaxCodeId) -> Result<(), StoreError> {
        self.conn
            .prepare_cached("DELETE FROM tax_code_part WHERE tax_code_id = ?1")?
            .execute([id.to_string()])?;
        let deleted = self
            .conn
            .prepare_cached("DELETE FROM tax_code WHERE id = ?1")?
            .execute([id.to_string()])?;
        if deleted != 1 {
            return Err(not_found("tax code", id));
        }
        Ok(())
    }

    pub fn insert_series(&self, row: &SeriesRow) -> Result<(), StoreError> {
        if row.active {
            self.close_series_of(&row.kind, row.id)?;
        }
        self.conn
            .prepare_cached(
                "INSERT INTO series (id, kind, name, pattern, yearly, first, active)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            )?
            .execute(params![
                row.id.to_string(),
                row.kind,
                row.name,
                row.pattern,
                row.yearly,
                row.first,
                row.active,
            ])?;
        Ok(())
    }

    /// Changes a series' name, pattern and start. Made active, it takes the place of the
    /// series of its kind that was.
    pub fn update_series(&self, row: &SeriesRow) -> Result<(), StoreError> {
        if row.active {
            self.close_series_of(&row.kind, row.id)?;
        }
        let updated = self
            .conn
            .prepare_cached(
                "UPDATE series SET name = ?2, pattern = ?3, yearly = ?4, first = ?5, active = ?6
                  WHERE id = ?1",
            )?
            .execute(params![
                row.id.to_string(),
                row.name,
                row.pattern,
                row.yearly,
                row.first,
                row.active,
            ])?;
        if updated != 1 {
            return Err(not_found("series", row.id));
        }
        Ok(())
    }

    /// Closes the other active series of a kind, so another can take its place.
    fn close_series_of(&self, kind: &str, except: SeriesId) -> Result<(), StoreError> {
        self.conn
            .prepare_cached(
                "UPDATE series SET active = 0 WHERE kind = ?1 AND active = 1 AND id <> ?2",
            )?
            .execute(params![kind, except.to_string()])?;
        Ok(())
    }

    /// Sets what an account is for: `''`, `gains`, `receivable` or `payable`.
    pub fn set_account_role(&self, account: AccountId, role: &str) -> Result<(), StoreError> {
        let updated = self
            .conn
            .prepare_cached("UPDATE account SET role = ?2 WHERE id = ?1")?
            .execute(params![account.to_string(), role])?;
        if updated != 1 {
            return Err(not_found("account", account));
        }
        Ok(())
    }

    /// Sets the tax code lines posted to an account take unless they say otherwise.
    pub fn set_account_tax_code(
        &self,
        account: AccountId,
        code: Option<TaxCodeId>,
    ) -> Result<(), StoreError> {
        let updated = self
            .conn
            .prepare_cached("UPDATE account SET tax_code_id = ?2 WHERE id = ?1")?
            .execute(params![account.to_string(), text_of(code)])?;
        if updated != 1 {
            return Err(not_found("account", account));
        }
        Ok(())
    }
}

fn party_params(row: &PartyRow) -> Vec<Box<dyn rusqlite::ToSql>> {
    vec![
        Box::new(row.id.to_string()),
        Box::new(row.name.clone()),
        Box::new(row.customer),
        Box::new(row.supplier),
        Box::new(row.employee),
        Box::new(row.customer_number.clone()),
        Box::new(row.supplier_number.clone()),
        Box::new(row.employee_number.clone()),
        Box::new(row.contact.clone()),
        Box::new(row.email.clone()),
        Box::new(row.phone.clone()),
        Box::new(row.address.lines.clone()),
        Box::new(row.address.postcode.clone()),
        Box::new(row.address.city.clone()),
        Box::new(row.address.region.clone()),
        Box::new(row.address.country.clone()),
        Box::new(row.delivery.lines.clone()),
        Box::new(row.delivery.postcode.clone()),
        Box::new(row.delivery.city.clone()),
        Box::new(row.delivery.region.clone()),
        Box::new(row.delivery.country.clone()),
        Box::new(row.vat_id.clone()),
        Box::new(row.tax_number.clone()),
        Box::new(row.registration.clone()),
        Box::new(row.endpoint_scheme.clone()),
        Box::new(row.endpoint_id.clone()),
        Box::new(row.buyer_reference.clone()),
        Box::new(row.iban.clone()),
        Box::new(row.bic.clone()),
        Box::new(text_of(row.currency)),
        Box::new(text_of(row.terms)),
        Box::new(text_of(row.tax_code)),
        Box::new(row.exempt_reason.clone()),
        Box::new(row.exempt_certificate.clone()),
        Box::new(text_of(row.exempt_until)),
        Box::new(text_of(row.income_account)),
        Box::new(text_of(row.expense_account)),
        Box::new(text_of(row.card_account)),
        Box::new(row.prices_include_tax),
        Box::new(row.discount.numerator()),
        Box::new(row.discount.denominator()),
        Box::new(row.credit_limit),
        Box::new(row.language.clone()),
        Box::new(row.document_format.clone()),
        Box::new(row.notes.clone()),
        Box::new(row.active),
    ]
}

fn code_params(row: &TaxCodeRow) -> Vec<Box<dyn rusqlite::ToSql>> {
    vec![
        Box::new(row.id.to_string()),
        Box::new(row.code.clone()),
        Box::new(row.name.clone()),
        Box::new(row.pack.clone()),
        Box::new(row.sales),
        Box::new(row.purchases),
        Box::new(row.recoverable),
        Box::new(row.self_assessed),
        Box::new(row.category.clone()),
        Box::new(row.exemption_code.clone()),
        Box::new(row.exemption_reason.clone()),
        Box::new(row.discount_lowers),
        Box::new(row.notes.clone()),
        Box::new(row.active),
    ]
}

impl Queries<'_> {
    /// The business's details, once they have been given.
    pub fn business(&self) -> Result<Option<BusinessRow>, StoreError> {
        let sql = format!("SELECT {BUSINESS_COLUMNS} FROM business WHERE id = 1");
        self.conn
            .query_row(&sql, [], |row| Ok(read_business(row)))
            .optional()?
            .transpose()
    }

    /// Every contact, by name.
    pub fn parties(&self) -> Result<Vec<PartyRow>, StoreError> {
        let sql = format!("SELECT {PARTY_COLUMNS} FROM party ORDER BY name COLLATE NOCASE, id");
        let mut statement = self.conn.prepare_cached(&sql)?;
        let mut rows = statement.query([])?;
        let mut found = Vec::new();
        while let Some(row) = rows.next()? {
            found.push(read_party(row)?);
        }
        Ok(found)
    }

    pub fn party(&self, id: PartyId) -> Result<Option<PartyRow>, StoreError> {
        let sql = format!("SELECT {PARTY_COLUMNS} FROM party WHERE id = ?1");
        self.conn
            .query_row(&sql, [id.to_string()], |row| Ok(read_party(row)))
            .optional()?
            .transpose()
    }

    /// The numbers contacts already have for a role: `customer`, `supplier` or `employee`; or,
    /// for `job`, the numbers jobs have.
    pub fn party_numbers(&self, role: &str) -> Result<Vec<String>, StoreError> {
        let column = match role {
            "customer" => "customer_number",
            "supplier" => "supplier_number",
            "employee" => "employee_number",
            "job" => return self.job_numbers(),
            _ => return Ok(Vec::new()),
        };
        let sql = format!("SELECT {column} FROM party WHERE {column} IS NOT NULL");
        let numbers = self
            .conn
            .prepare_cached(&sql)?
            .query_map([], |row| row.get(0))?
            .collect::<Result<_, _>>()?;
        Ok(numbers)
    }

    /// How many records name a contact: its documents, and the transactions and files that
    /// say they are with it.
    pub fn party_uses(&self, id: PartyId) -> Result<u64, StoreError> {
        self.invoice_uses_of_party(id)
    }

    /// Every way of saying when payment is due, by name.
    pub fn terms_list(&self) -> Result<Vec<TermsRow>, StoreError> {
        let sql = format!("SELECT {TERMS_COLUMNS} FROM terms ORDER BY name COLLATE NOCASE, id");
        let mut statement = self.conn.prepare_cached(&sql)?;
        let mut rows = statement.query([])?;
        let mut found = Vec::new();
        while let Some(row) = rows.next()? {
            found.push(read_terms(row)?);
        }
        Ok(found)
    }

    pub fn terms(&self, id: TermsId) -> Result<Option<TermsRow>, StoreError> {
        let sql = format!("SELECT {TERMS_COLUMNS} FROM terms WHERE id = ?1");
        self.conn
            .query_row(&sql, [id.to_string()], |row| Ok(read_terms(row)))
            .optional()?
            .transpose()
    }

    /// How many contacts, and whether the business, name a set of terms.
    pub fn terms_uses(&self, id: TermsId) -> Result<u64, StoreError> {
        let count: i64 = self.conn.query_row(
            "SELECT (SELECT COUNT(*) FROM party WHERE terms_id = ?1)
                  + (SELECT COUNT(*) FROM business WHERE terms_id = ?1)
                  + (SELECT COUNT(*) FROM invoice WHERE terms_id = ?1)",
            [id.to_string()],
            |row| row.get(0),
        )?;
        Ok(count.unsigned_abs())
    }

    /// Every tax rate, by code.
    pub fn tax_rates(&self) -> Result<Vec<TaxRateRow>, StoreError> {
        let sql = format!("SELECT {RATE_COLUMNS} FROM tax_rate ORDER BY code COLLATE NOCASE, id");
        let mut statement = self.conn.prepare_cached(&sql)?;
        let mut rows = statement.query([])?;
        let mut found = Vec::new();
        while let Some(row) = rows.next()? {
            found.push(read_rate(row)?);
        }
        Ok(found)
    }

    pub fn tax_rate(&self, id: TaxRateId) -> Result<Option<TaxRateRow>, StoreError> {
        let sql = format!("SELECT {RATE_COLUMNS} FROM tax_rate WHERE id = ?1");
        self.conn
            .query_row(&sql, [id.to_string()], |row| Ok(read_rate(row)))
            .optional()?
            .transpose()
    }

    /// The values of one rate, or of every rate, each rate's oldest first.
    pub fn tax_rate_values(
        &self,
        rate: Option<TaxRateId>,
    ) -> Result<Vec<TaxRateValueRow>, StoreError> {
        let sql = format!(
            "SELECT {VALUE_COLUMNS} FROM tax_rate_value
              WHERE (?1 IS NULL OR tax_rate_id = ?1)
              ORDER BY tax_rate_id, from_date"
        );
        let mut statement = self.conn.prepare_cached(&sql)?;
        let mut rows = statement.query([text_of(rate)])?;
        let mut found = Vec::new();
        while let Some(row) = rows.next()? {
            found.push(read_value(row)?);
        }
        Ok(found)
    }

    pub fn tax_rate_value(
        &self,
        id: TaxRateValueId,
    ) -> Result<Option<TaxRateValueRow>, StoreError> {
        let sql = format!("SELECT {VALUE_COLUMNS} FROM tax_rate_value WHERE id = ?1");
        self.conn
            .query_row(&sql, [id.to_string()], |row| Ok(read_value(row)))
            .optional()?
            .transpose()
    }

    /// Every tax code, by code, each with the rates it adds up in order.
    pub fn tax_codes(&self) -> Result<Vec<TaxCodeRow>, StoreError> {
        let sql = format!("SELECT {CODE_COLUMNS} FROM tax_code ORDER BY code COLLATE NOCASE, id");
        let mut statement = self.conn.prepare_cached(&sql)?;
        let mut rows = statement.query([])?;
        let mut codes = Vec::new();
        while let Some(row) = rows.next()? {
            codes.push(read_code(row)?);
        }
        let parts: Vec<(String, String, String)> = self
            .conn
            .prepare_cached(
                "SELECT tax_code_id, id, tax_rate_id FROM tax_code_part
                  ORDER BY tax_code_id, position, id",
            )?
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?
            .collect::<Result<_, _>>()?;
        for (code, part, rate) in parts {
            let code: TaxCodeId = parse(&code, "tax code id")?;
            if let Some(found) = codes.iter_mut().find(|found| found.id == code) {
                found.parts.push((
                    parse(&part, "tax code part id")?,
                    parse(&rate, "tax rate id")?,
                ));
            }
        }
        Ok(codes)
    }

    pub fn tax_code(&self, id: TaxCodeId) -> Result<Option<TaxCodeRow>, StoreError> {
        let sql = format!("SELECT {CODE_COLUMNS} FROM tax_code WHERE id = ?1");
        let Some(mut code) = self
            .conn
            .query_row(&sql, [id.to_string()], |row| Ok(read_code(row)))
            .optional()?
            .transpose()?
        else {
            return Ok(None);
        };
        let parts: Vec<(String, String)> = self
            .conn
            .prepare_cached(
                "SELECT id, tax_rate_id FROM tax_code_part WHERE tax_code_id = ?1
                  ORDER BY position, id",
            )?
            .query_map([id.to_string()], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect::<Result<_, _>>()?;
        for (part, rate) in parts {
            code.parts.push((
                parse(&part, "tax code part id")?,
                parse(&rate, "tax rate id")?,
            ));
        }
        Ok(Some(code))
    }

    /// How many contacts and accounts name a tax code.
    pub fn tax_code_uses(&self, id: TaxCodeId) -> Result<u64, StoreError> {
        let count: i64 = self.conn.query_row(
            "SELECT (SELECT COUNT(*) FROM party WHERE tax_code_id = ?1)
                  + (SELECT COUNT(*) FROM account WHERE tax_code_id = ?1)
                  + (SELECT COUNT(*) FROM invoice_line WHERE tax_code_id = ?1)
                  + (SELECT COUNT(*) FROM invoice_tax WHERE tax_code_id = ?1)",
            [id.to_string()],
            |row| row.get(0),
        )?;
        Ok(count.unsigned_abs())
    }

    /// How many tax codes add a rate up.
    pub fn tax_rate_uses(&self, id: TaxRateId) -> Result<u64, StoreError> {
        let count: i64 = self.conn.query_row(
            "SELECT (SELECT COUNT(*) FROM tax_code_part WHERE tax_rate_id = ?1)
                  + (SELECT COUNT(*) FROM invoice_tax WHERE tax_rate_id = ?1)",
            [id.to_string()],
            |row| row.get(0),
        )?;
        Ok(count.unsigned_abs())
    }

    /// Every series, by kind, the active one of each kind first.
    pub fn series_list(&self) -> Result<Vec<SeriesRow>, StoreError> {
        let sql = format!(
            "SELECT {SERIES_COLUMNS} FROM series ORDER BY kind, active DESC, name COLLATE NOCASE, id"
        );
        let mut statement = self.conn.prepare_cached(&sql)?;
        let mut rows = statement.query([])?;
        let mut found = Vec::new();
        while let Some(row) = rows.next()? {
            found.push(read_series(row)?);
        }
        Ok(found)
    }

    pub fn series(&self, id: SeriesId) -> Result<Option<SeriesRow>, StoreError> {
        let sql = format!("SELECT {SERIES_COLUMNS} FROM series WHERE id = ?1");
        self.conn
            .query_row(&sql, [id.to_string()], |row| Ok(read_series(row)))
            .optional()?
            .transpose()
    }

    /// The series new numbers of a kind come from, if one is active.
    pub fn active_series(&self, kind: &str) -> Result<Option<SeriesRow>, StoreError> {
        let sql = format!("SELECT {SERIES_COLUMNS} FROM series WHERE kind = ?1 AND active = 1");
        self.conn
            .query_row(&sql, [kind], |row| Ok(read_series(row)))
            .optional()?
            .transpose()
    }

    /// The accounts given a role, such as `receivable`, in no particular order.
    pub fn accounts_with_role(&self, role: &str) -> Result<Vec<AccountId>, StoreError> {
        let ids: Vec<String> = self
            .conn
            .prepare_cached("SELECT id FROM account WHERE role = ?1")?
            .query_map([role], |row| row.get(0))?
            .collect::<Result<_, _>>()?;
        ids.iter().map(|id| parse(id, "account id")).collect()
    }

    /// Whether any transaction with a contact has a part in an account.
    pub fn has_contacts_in(&self, account: AccountId) -> Result<bool, StoreError> {
        Ok(self
            .conn
            .prepare_cached(
                "SELECT EXISTS (
                     SELECT 1 FROM split s JOIN txn x ON x.id = s.txn_id
                      WHERE s.account_id = ?1 AND x.party_id IS NOT NULL
                 )",
            )?
            .query_row([account.to_string()], |row| row.get(0))?)
    }

    /// Each account's default tax code, where it has one.
    pub fn account_tax_codes(&self) -> Result<Vec<(AccountId, TaxCodeId)>, StoreError> {
        let pairs: Vec<(String, String)> = self
            .conn
            .prepare_cached("SELECT id, tax_code_id FROM account WHERE tax_code_id IS NOT NULL")?
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect::<Result<_, _>>()?;
        pairs
            .iter()
            .map(|(account, code)| Ok((parse(account, "account id")?, parse(code, "tax code id")?)))
            .collect()
    }
}
