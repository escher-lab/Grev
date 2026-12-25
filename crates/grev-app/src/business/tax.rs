//! Tax rates and tax codes.
//!
//! A rate is what one authority charges, with the values it has had from date to date. A code
//! is what a document's line is taxed under: the rates it adds up, and how its tax behaves.

use std::collections::{BTreeMap, HashMap};

use grev_domain::{
    AccountId, AccountKind, Date, Rate, TaxCodeId, TaxCodePartId, TaxRateId, TaxRateValueId,
};
use grev_store::{TaxCodeRow, TaxRateRow, TaxRateValueRow};

use crate::accounts::AccountIndex;
use crate::actions::parse_date;
use crate::api::{
    CommandResult, Created, SaveTaxCode, SaveTaxRate, TaxCodeInput, TaxCodeView, TaxCodesQuery,
    TaxCodesView, TaxRateInput, TaxRateRefView, TaxRateValueInput, TaxRateView, TaxRef,
};
use crate::app::{App, Done, commands};
use crate::business::{FROM_GNUCASH, NewAccounts, tidy};
use crate::error::AppError;

/// The categories an e-invoice gives VAT: standard, zero, exempt, reverse charge, an EU sale,
/// an export, outside VAT, and the Canary Islands' and Ceuta and Melilla's taxes.
pub(crate) const CATEGORIES: &[&str] = &["S", "Z", "E", "AE", "K", "G", "O", "L", "M"];

/// A rate's value on a day: the latest that took effect on or before it.
pub(crate) fn value_on(values: &[TaxRateValueRow], rate: TaxRateId, on: Date) -> Option<Rate> {
    values
        .iter()
        .filter(|value| value.rate == rate && value.from <= on)
        .max_by_key(|value| value.from)
        .map(|value| value.value)
}

/// Whether a rate is a fixed amount, or a percentage taken off, from one of GnuCash's tax
/// tables. Grev has no such rates of its own: it keeps these, with no values, for the documents
/// that charged them, and cannot work them out for another.
pub(crate) fn is_fixed(rate: &TaxRateRow, values: &[TaxRateValueRow]) -> bool {
    rate.pack == FROM_GNUCASH && !values.iter().any(|value| value.rate == rate.id)
}

/// What a code charges on a day: its rates added up, or `None` where one has no value yet.
pub(crate) fn code_rate_on(
    code: &TaxCodeRow,
    values: &[TaxRateValueRow],
    on: Date,
) -> Option<Rate> {
    let mut total = Rate::ZERO;
    for (_, rate) in &code.parts {
        total = total.plus(value_on(values, *rate, on)?).ok()?;
    }
    Some(total)
}

impl App {
    pub(crate) fn save_tax_rate(&mut self, request: SaveTaxRate) -> Result<Done, AppError> {
        let input = &request.rate;
        let code = tidy(&input.code);
        if code.is_empty() {
            return Err(AppError::TaxCodeRequired);
        }
        let read = self.store.read();
        let existing = match request.id.as_deref() {
            Some(id) => Some(self.stored_tax_rate(id)?),
            None => None,
        };
        let id = existing.as_ref().map_or_else(
            || TaxRateId::from_uuid(self.environment.new_uuid()),
            |row| row.id,
        );
        if read
            .tax_rates()?
            .iter()
            .any(|other| other.id != id && other.code.eq_ignore_ascii_case(&code))
        {
            return Err(AppError::TaxRateCodeTaken { code });
        }
        let stored: Vec<TaxRateValueRow> = match &existing {
            Some(_) => read.tax_rate_values(Some(id))?,
            None => Vec::new(),
        };
        // A fixed amount from GnuCash has no values, and can still be renamed or put away.
        let fixed = existing
            .as_ref()
            .is_some_and(|rate| is_fixed(rate, &stored));
        if input.values.is_empty() && !fixed {
            return Err(AppError::TaxValueRequired { code });
        }
        let index = AccountIndex::load(read)?;
        let mut new = NewAccounts::default();
        // A closed account the rate has already may stay, unless it is being taken up again.
        let had = |account: fn(&TaxRateRow) -> Option<AccountId>| -> Vec<AccountId> {
            existing
                .as_ref()
                .filter(|rate| rate.active || !input.active)
                .and_then(account)
                .into_iter()
                .collect()
        };
        let sales_account = match input.sales_account.trim() {
            "" => None,
            reference => Some(self.account_or_new(
                &index,
                reference,
                AccountKind::Liability,
                &mut new,
                &had(|rate| rate.sales_account),
            )?),
        };
        let purchases_account = match input.purchases_account.trim() {
            "" => None,
            reference => Some(self.account_or_new(
                &index,
                reference,
                AccountKind::Asset,
                &mut new,
                &had(|rate| rate.purchases_account),
            )?),
        };
        let row = TaxRateRow {
            id,
            code: code.clone(),
            name: tidy(&input.name),
            pack: existing
                .as_ref()
                .map(|row| row.pack.clone())
                .unwrap_or_default(),
            sales_account,
            purchases_account,
            active: input.active,
        };

        let values = self.values_from(id, &code, &input.values, &stored)?;
        let unchanged = existing.as_ref() == Some(&row)
            && new.accounts.is_empty()
            && values.len() == stored.len()
            && values.iter().all(|value| stored.contains(value));
        let result = CommandResult::TaxRateSaved(Created { id: id.to_string() });
        if unchanged {
            return Ok((result, None, Vec::new()));
        }
        let change = self.change(commands::TAX_RATE_SAVE, &code);
        let committed = self.store.write(&change, |writer| {
            new.write(writer)?;
            match &existing {
                Some(_) => writer.update_tax_rate(&row)?,
                None => writer.insert_tax_rate(&row)?,
            }
            // Values gone go first, so that a value moved to another's date never meets it.
            for old in &stored {
                if !values.iter().any(|value| value.id == old.id) {
                    writer.delete_tax_rate_value(old.id)?;
                }
            }
            for value in &values {
                match stored.iter().find(|old| old.id == value.id) {
                    Some(old) if old == value => {}
                    Some(_) => writer.update_tax_rate_value(value)?,
                    None => writer.insert_tax_rate_value(value)?,
                }
            }
            Ok::<_, grev_store::StoreError>(())
        })?;
        Ok((result, committed.change_set, committed.tables))
    }

    /// A rate's values as typed, checked: one a day, each a percentage.
    fn values_from(
        &self,
        rate: TaxRateId,
        code: &str,
        typed: &[TaxRateValueInput],
        stored: &[TaxRateValueRow],
    ) -> Result<Vec<TaxRateValueRow>, AppError> {
        let mut values: Vec<TaxRateValueRow> = Vec::with_capacity(typed.len());
        for value in typed {
            let from = parse_date(&value.from)?;
            if values.iter().any(|other| other.from == from) {
                return Err(AppError::TaxValueDateTaken {
                    code: code.to_owned(),
                    date: from.to_string(),
                });
            }
            let id = value
                .id
                .as_deref()
                .and_then(|id| id.trim().parse::<TaxRateValueId>().ok())
                .filter(|id| stored.iter().any(|old| old.id == *id))
                .unwrap_or_else(|| TaxRateValueId::from_uuid(self.environment.new_uuid()));
            let source = match tidy(&value.source) {
                empty if empty.is_empty() => "typed".to_owned(),
                given => given,
            };
            values.push(TaxRateValueRow {
                id,
                rate,
                from,
                value: Rate::parse_percent(value.rate.trim().trim_end_matches('%'))?,
                source,
            });
        }
        values.sort_by_key(|value| value.from);
        Ok(values)
    }

    pub(crate) fn delete_tax_rate(&mut self, request: &TaxRef) -> Result<Done, AppError> {
        let existing = self.stored_tax_rate(&request.id)?;
        let uses = self.store.read().tax_rate_uses(existing.id)?;
        if uses > 0 {
            return Err(AppError::TaxInUse {
                code: existing.code,
                uses,
            });
        }
        let change = self.change(commands::TAX_RATE_DELETE, &existing.code);
        let committed = self
            .store
            .write(&change, |writer| writer.delete_tax_rate(existing.id))?;
        Ok((
            CommandResult::TaxRateDeleted(Created {
                id: existing.id.to_string(),
            }),
            committed.change_set,
            committed.tables,
        ))
    }

    pub(crate) fn save_tax_code(&mut self, request: SaveTaxCode) -> Result<Done, AppError> {
        let input = &request.code;
        let code = tidy(&input.code);
        if code.is_empty() {
            return Err(AppError::TaxCodeRequired);
        }
        let read = self.store.read();
        let existing = match request.id.as_deref() {
            Some(id) => Some(self.stored_tax_code(id)?),
            None => None,
        };
        let id = existing.as_ref().map_or_else(
            || TaxCodeId::from_uuid(self.environment.new_uuid()),
            |row| row.id,
        );
        if read
            .tax_codes()?
            .iter()
            .any(|other| other.id != id && other.code.eq_ignore_ascii_case(&code))
        {
            return Err(AppError::TaxCodeTaken { code });
        }
        let category = input.category.trim().to_uppercase();
        if !category.is_empty() && !CATEGORIES.contains(&category.as_str()) {
            return Err(AppError::TaxCategory {
                category: input.category.trim().to_owned(),
            });
        }
        let mut parts: Vec<(TaxCodePartId, TaxRateId)> = Vec::with_capacity(input.rates.len());
        for reference in &input.rates {
            let rate = self.stored_tax_rate(reference)?.id;
            if parts.iter().any(|(_, already)| *already == rate) {
                continue;
            }
            let part = existing
                .as_ref()
                .and_then(|row| row.parts.iter().find(|(_, linked)| *linked == rate))
                .map_or_else(
                    || TaxCodePartId::from_uuid(self.environment.new_uuid()),
                    |(part, _)| *part,
                );
            parts.push((part, rate));
        }
        let notes: BTreeMap<String, String> = input
            .notes
            .iter()
            .map(|(language, words)| (language.trim().to_lowercase(), words.trim().to_owned()))
            .filter(|(language, words)| !language.is_empty() && !words.is_empty())
            .collect();
        let row = TaxCodeRow {
            id,
            code: code.clone(),
            name: tidy(&input.name),
            pack: existing
                .as_ref()
                .map(|row| row.pack.clone())
                .unwrap_or_default(),
            sales: input.sales,
            purchases: input.purchases,
            recoverable: input.recoverable,
            self_assessed: input.self_assessed,
            category,
            exemption_code: tidy(&input.exemption_code).to_uppercase(),
            exemption_reason: tidy(&input.exemption_reason),
            discount_lowers: input.discount_lowers,
            notes: serde_json::to_string(&notes).unwrap_or_else(|_| "{}".to_owned()),
            active: input.active,
            parts,
        };
        let result = CommandResult::TaxCodeSaved(Created { id: id.to_string() });
        if existing.as_ref() == Some(&row) {
            return Ok((result, None, Vec::new()));
        }
        let change = self.change(commands::TAX_CODE_SAVE, &code);
        let committed = self.store.write(&change, |writer| match &existing {
            Some(_) => writer.update_tax_code(&row),
            None => writer.insert_tax_code(&row),
        })?;
        Ok((result, committed.change_set, committed.tables))
    }

    pub(crate) fn delete_tax_code(&mut self, request: &TaxRef) -> Result<Done, AppError> {
        let existing = self.stored_tax_code(&request.id)?;
        let uses = self.store.read().tax_code_uses(existing.id)?;
        if uses > 0 {
            return Err(AppError::TaxInUse {
                code: existing.code,
                uses,
            });
        }
        let change = self.change(commands::TAX_CODE_DELETE, &existing.code);
        let committed = self
            .store
            .write(&change, |writer| writer.delete_tax_code(existing.id))?;
        Ok((
            CommandResult::TaxCodeDeleted(Created {
                id: existing.id.to_string(),
            }),
            committed.change_set,
            committed.tables,
        ))
    }

    /// Every tax code and rate, by code, with what each is on the day asked about.
    pub fn tax_codes_view(&self, query: &TaxCodesQuery) -> Result<TaxCodesView, AppError> {
        let on = match query.on.as_deref().map(str::trim) {
            Some(text) if !text.is_empty() => parse_date(text)?,
            _ => self.local_today(),
        };
        let read = self.store.read();
        let index = AccountIndex::load(read)?;
        let rates = read.tax_rates()?;
        let values = read.tax_rate_values(None)?;
        let codes = read.tax_codes()?;
        let rate_by_id: HashMap<TaxRateId, &TaxRateRow> =
            rates.iter().map(|rate| (rate.id, rate)).collect();

        let mut code_views = Vec::with_capacity(codes.len());
        for code in &codes {
            let rate_refs: Vec<TaxRateRefView> = code
                .parts
                .iter()
                .filter_map(|(_, rate)| rate_by_id.get(rate))
                .map(|rate| TaxRateRefView {
                    id: rate.id.to_string(),
                    code: rate.code.clone(),
                    name: rate.name.clone(),
                })
                .collect();
            let fixed = code
                .parts
                .iter()
                .filter_map(|(_, rate)| rate_by_id.get(rate))
                .any(|rate| is_fixed(rate, &values));
            code_views.push(TaxCodeView {
                id: code.id.to_string(),
                code: code_input(code),
                rates: rate_refs,
                pack: code.pack.clone(),
                rate: code_rate_on(code, &values, on)
                    .map(|rate| rate.to_percent(Rate::MAX_PERCENT_PLACES)),
                fixed,
                in_use: read.tax_code_uses(code.id)? > 0,
            });
        }

        let mut rate_views = Vec::with_capacity(rates.len());
        for rate in &rates {
            let own: Vec<&TaxRateValueRow> = values
                .iter()
                .filter(|value| value.rate == rate.id)
                .collect();
            rate_views.push(TaxRateView {
                id: rate.id.to_string(),
                rate: TaxRateInput {
                    code: rate.code.clone(),
                    name: rate.name.clone(),
                    sales_account: rate
                        .sales_account
                        .map(|id| id.to_string())
                        .unwrap_or_default(),
                    purchases_account: rate
                        .purchases_account
                        .map(|id| id.to_string())
                        .unwrap_or_default(),
                    active: rate.active,
                    values: own
                        .iter()
                        .map(|value| TaxRateValueInput {
                            id: Some(value.id.to_string()),
                            from: value.from.to_string(),
                            rate: value.value.to_percent(Rate::MAX_PERCENT_PLACES),
                            source: value.source.clone(),
                        })
                        .collect(),
                },
                pack: rate.pack.clone(),
                sales_account: Self::account_ref_or_none(&index, rate.sales_account),
                purchases_account: Self::account_ref_or_none(&index, rate.purchases_account),
                today: value_on(&values, rate.id, on)
                    .map(|value| value.to_percent(Rate::MAX_PERCENT_PLACES)),
                fixed: is_fixed(rate, &values),
                used_by: codes
                    .iter()
                    .filter(|code| code.parts.iter().any(|(_, linked)| *linked == rate.id))
                    .map(|code| code.code.clone())
                    .collect(),
            });
        }
        Ok(TaxCodesView {
            on: on.to_string(),
            codes: code_views,
            rates: rate_views,
        })
    }

    /// A tax code by id or by its code, whatever its case.
    pub(crate) fn stored_tax_code(&self, reference: &str) -> Result<TaxCodeRow, AppError> {
        let reference = reference.trim();
        let read = self.store.read();
        if let Ok(id) = reference.parse::<TaxCodeId>()
            && let Some(found) = read.tax_code(id)?
        {
            return Ok(found);
        }
        read.tax_codes()?
            .into_iter()
            .find(|code| code.code.eq_ignore_ascii_case(reference))
            .ok_or_else(|| AppError::TaxNotFound {
                reference: reference.to_owned(),
            })
    }

    /// A tax rate by id or by its code, whatever its case.
    pub(crate) fn stored_tax_rate(&self, reference: &str) -> Result<TaxRateRow, AppError> {
        let reference = reference.trim();
        let read = self.store.read();
        if let Ok(id) = reference.parse::<TaxRateId>()
            && let Some(found) = read.tax_rate(id)?
        {
            return Ok(found);
        }
        read.tax_rates()?
            .into_iter()
            .find(|rate| rate.code.eq_ignore_ascii_case(reference))
            .ok_or_else(|| AppError::TaxNotFound {
                reference: reference.to_owned(),
            })
    }
}

/// A stored code as the interface types it, its rates by id.
pub(crate) fn code_input(code: &TaxCodeRow) -> TaxCodeInput {
    TaxCodeInput {
        code: code.code.clone(),
        name: code.name.clone(),
        sales: code.sales,
        purchases: code.purchases,
        recoverable: code.recoverable,
        self_assessed: code.self_assessed,
        category: code.category.clone(),
        exemption_code: code.exemption_code.clone(),
        exemption_reason: code.exemption_reason.clone(),
        discount_lowers: code.discount_lowers,
        notes: serde_json::from_str(&code.notes).unwrap_or_default(),
        active: code.active,
        rates: code
            .parts
            .iter()
            .map(|(_, rate)| rate.to_string())
            .collect(),
    }
}
