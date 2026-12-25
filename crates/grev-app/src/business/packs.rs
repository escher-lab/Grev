//! Tax packs: a country's tax codes and rates, as data Grev comes with.
//!
//! A pack is a file in `packs/tax/`: the rates, each with its values from date to date and
//! where each value came from, and the codes that add them up. Installing a pack copies what is
//! chosen from it into the book, as ordinary rates and codes that can then be changed like any
//! other. What a pack offers to choose is grouped: the United States' pack offers each state,
//! and installs the state's code and its rate; the German pack offers each code.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

use grev_domain::{
    Account, AccountId, AccountKind, Date, Rate, TaxCodeId, TaxCodePartId, TaxRateId,
    TaxRateValueId,
};
use grev_store::{TaxCodeRow, TaxRateRow, TaxRateValueRow};
use serde::Deserialize;

use crate::accounts::AccountIndex;
use crate::api::{
    CommandResult, InstallTaxPack, TaxExemptionView, TaxPackChoice, TaxPackInstalled, TaxPackView,
    TaxPacksView,
};
use crate::app::{App, Done, commands};
use crate::business::NewAccounts;
use crate::error::AppError;

/// The packs Grev comes with.
const PACKS: &[&str] = &[
    include_str!("../../../../packs/tax/us.json"),
    include_str!("../../../../packs/tax/de.json"),
];

/// The version of the file format this build reads.
const FORMAT: u32 = 1;

static LOADED: LazyLock<Vec<Pack>> = LazyLock::new(|| {
    PACKS
        .iter()
        .map(|text| read(text).expect("the packs in packs/tax are checked by a test"))
        .collect()
});

fn yes() -> bool {
    true
}

#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub(crate) struct Pack {
    format: u32,
    pub(crate) id: String,
    pub(crate) name: String,
    /// When its rates were last checked against their sources.
    pub(crate) checked: String,
    /// Whether tax paid on purchases is reclaimed.
    pub(crate) reclaimed: bool,
    /// What the pack says about itself, for whoever reads the file.
    #[serde(default)]
    #[allow(dead_code)]
    note: String,
    #[serde(default)]
    pub(crate) exemptions: Vec<PackExemption>,
    /// Places the pack covers that charge no such tax.
    #[serde(default)]
    pub(crate) none: Vec<PackPlace>,
    pub(crate) rates: Vec<PackRate>,
    pub(crate) codes: Vec<PackCode>,
}

#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub(crate) struct PackExemption {
    pub(crate) code: String,
    pub(crate) name: String,
}

#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub(crate) struct PackPlace {
    pub(crate) code: String,
    pub(crate) name: String,
}

#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub(crate) struct PackRate {
    pub(crate) code: String,
    pub(crate) name: String,
    pub(crate) values: Vec<PackValue>,
}

#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub(crate) struct PackValue {
    pub(crate) from: String,
    /// A percentage, such as `6.5`.
    pub(crate) rate: String,
    pub(crate) source: String,
}

#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub(crate) struct PackCode {
    pub(crate) code: String,
    pub(crate) name: String,
    /// The rates it adds up, by their codes in the pack.
    #[serde(default)]
    pub(crate) rates: Vec<String>,
    /// What it is chosen as: a state's code. Leave out to choose it by its own code.
    #[serde(default)]
    pub(crate) choice: Option<String>,
    /// Installed with whatever else is chosen, such as a code for exempt sales.
    #[serde(default)]
    pub(crate) always: bool,
    #[serde(default = "yes")]
    pub(crate) sales: bool,
    #[serde(default = "yes")]
    pub(crate) purchases: bool,
    #[serde(default)]
    pub(crate) recoverable: bool,
    #[serde(default)]
    pub(crate) self_assessed: bool,
    #[serde(default)]
    pub(crate) category: String,
    #[serde(default)]
    pub(crate) exemption_code: String,
    #[serde(default)]
    pub(crate) exemption_reason: String,
    #[serde(default)]
    pub(crate) discount_lowers: bool,
    #[serde(default)]
    pub(crate) notes: BTreeMap<String, String>,
}

impl PackCode {
    fn choice(&self) -> &str {
        self.choice.as_deref().unwrap_or(&self.code)
    }
}

/// Reads a pack and checks it holds together: every value a date and a percentage, every rate
/// a code adds up in the pack, every category one an e-invoice knows.
pub(crate) fn read(text: &str) -> Result<Pack, String> {
    let pack: Pack = serde_json::from_str(text).map_err(|error| error.to_string())?;
    if pack.format != FORMAT {
        return Err(format!(
            "{}: format {} is not {FORMAT}",
            pack.id, pack.format
        ));
    }
    pack.checked
        .parse::<Date>()
        .map_err(|_| format!("{}: `{}` is not a date", pack.id, pack.checked))?;
    let mut rate_codes = BTreeSet::new();
    for rate in &pack.rates {
        if !rate_codes.insert(rate.code.to_uppercase()) {
            return Err(format!("{}: rate {} is there twice", pack.id, rate.code));
        }
        if rate.values.is_empty() {
            return Err(format!("{}: rate {} has no values", pack.id, rate.code));
        }
        let mut dates = BTreeSet::new();
        for value in &rate.values {
            let date = value
                .from
                .parse::<Date>()
                .map_err(|_| format!("{}: `{}` is not a date", pack.id, value.from))?;
            if !dates.insert(date) {
                return Err(format!(
                    "{}: rate {} has two values from {date}",
                    pack.id, rate.code
                ));
            }
            Rate::parse_percent(&value.rate)
                .map_err(|_| format!("{}: `{}` is not a percentage", pack.id, value.rate))?;
            if value.source.trim().is_empty() {
                return Err(format!(
                    "{}: rate {} has a value with no source",
                    pack.id, rate.code
                ));
            }
        }
    }
    let mut codes = BTreeSet::new();
    for code in &pack.codes {
        if !codes.insert(code.code.to_uppercase()) {
            return Err(format!("{}: code {} is there twice", pack.id, code.code));
        }
        for rate in &code.rates {
            if !rate_codes.contains(&rate.to_uppercase()) {
                return Err(format!(
                    "{}: code {} adds up {rate}, which is not there",
                    pack.id, code.code
                ));
            }
        }
        if !code.category.is_empty() && !super::tax::CATEGORIES.contains(&code.category.as_str()) {
            return Err(format!(
                "{}: code {} has category {}",
                pack.id, code.code, code.category
            ));
        }
    }
    Ok(pack)
}

/// The packs Grev comes with.
pub(crate) fn packs() -> &'static [Pack] {
    &LOADED
}

fn pack_value_on(rate: &PackRate, on: Date) -> Option<Rate> {
    rate.values
        .iter()
        .filter_map(|value| Some((value.from.parse::<Date>().ok()?, value)))
        .filter(|(from, _)| *from <= on)
        .max_by_key(|(from, _)| *from)
        .and_then(|(_, value)| Rate::parse_percent(&value.rate).ok())
}

impl App {
    /// The packs Grev comes with, each with what it can install and whether the book has it.
    pub fn tax_packs_view(&self) -> Result<TaxPacksView, AppError> {
        let read = self.store.read();
        let have: BTreeSet<String> = read
            .tax_codes()?
            .iter()
            .map(|code| code.code.to_uppercase())
            .collect();
        let today = self.local_today();
        let mut views = Vec::new();
        for pack in packs() {
            let mut choices: Vec<TaxPackChoice> = Vec::new();
            for code in pack.codes.iter().filter(|code| !code.always) {
                let choice = code.choice();
                if choices.iter().any(|already| already.code == choice) {
                    continue;
                }
                let members: Vec<&PackCode> = pack
                    .codes
                    .iter()
                    .filter(|other| !other.always && other.choice() == choice)
                    .collect();
                let rate = members.first().and_then(|first| {
                    let mut total = Rate::ZERO;
                    for rate_code in &first.rates {
                        let rate = pack.rates.iter().find(|rate| rate.code == *rate_code)?;
                        total = total.plus(pack_value_on(rate, today)?).ok()?;
                    }
                    Some(total.to_percent(Rate::MAX_PERCENT_PLACES))
                });
                choices.push(TaxPackChoice {
                    code: choice.to_owned(),
                    name: code.name.clone(),
                    rate,
                    installed: members
                        .iter()
                        .all(|member| have.contains(&member.code.to_uppercase())),
                    none: false,
                });
            }
            for place in &pack.none {
                choices.push(TaxPackChoice {
                    code: place.code.clone(),
                    name: place.name.clone(),
                    rate: None,
                    installed: false,
                    none: true,
                });
            }
            choices.sort_by(|a, b| a.name.cmp(&b.name));
            views.push(TaxPackView {
                id: pack.id.clone(),
                name: pack.name.clone(),
                checked: pack.checked.clone(),
                reclaimed: pack.reclaimed,
                choices,
                exemptions: pack
                    .exemptions
                    .iter()
                    .map(|exemption| TaxExemptionView {
                        code: exemption.code.clone(),
                        name: exemption.name.clone(),
                    })
                    .collect(),
            });
        }
        Ok(TaxPacksView { packs: views })
    }

    pub(crate) fn install_tax_pack(&mut self, request: InstallTaxPack) -> Result<Done, AppError> {
        let pack = packs()
            .iter()
            .find(|pack| pack.id.eq_ignore_ascii_case(request.pack.trim()))
            .ok_or_else(|| AppError::TaxPackUnknown {
                pack: request.pack.trim().to_owned(),
            })?;
        // What is chosen: each a group of codes, or everything where nothing is named.
        let chosen: Vec<String> = if request.choices.is_empty() {
            pack.codes
                .iter()
                .filter(|code| !code.always)
                .map(|code| code.choice().to_uppercase())
                .collect()
        } else {
            let mut chosen = Vec::new();
            for choice in &request.choices {
                let choice = choice.trim().to_uppercase();
                let offered = pack
                    .codes
                    .iter()
                    .any(|code| !code.always && code.choice().eq_ignore_ascii_case(&choice));
                let without = pack
                    .none
                    .iter()
                    .any(|place| place.code.eq_ignore_ascii_case(&choice));
                if !offered && !without {
                    return Err(AppError::TaxPackChoice {
                        pack: pack.id.clone(),
                        choice,
                    });
                }
                chosen.push(choice);
            }
            chosen
        };
        let codes: Vec<&PackCode> = pack
            .codes
            .iter()
            .filter(|code| code.always || chosen.contains(&code.choice().to_uppercase()))
            .collect();

        let read = self.store.read();
        let existing_rates = read.tax_rates()?;
        let existing_codes = read.tax_codes()?;
        let index = AccountIndex::load(read)?;
        let mut new = NewAccounts::default();
        if request.sales_account.trim().is_empty() {
            return Err(AppError::TaxPackSalesAccount);
        }
        let sales = self.account_or_new(
            &index,
            &request.sales_account,
            AccountKind::Liability,
            &mut new,
            &[],
        )?;
        let purchases = if pack.reclaimed {
            if request.purchases_account.trim().is_empty() {
                return Err(AppError::TaxPackPurchasesAccount);
            }
            Some(self.account_or_new(
                &index,
                &request.purchases_account,
                AccountKind::Asset,
                &mut new,
                &[],
            )?)
        } else {
            None
        };

        // The rates the chosen codes add up that the book does not have, by their codes.
        let mut rate_ids: BTreeMap<String, TaxRateId> = existing_rates
            .iter()
            .map(|rate| (rate.code.to_uppercase(), rate.id))
            .collect();
        let mut rates: Vec<TaxRateRow> = Vec::new();
        let mut values: Vec<TaxRateValueRow> = Vec::new();
        for pack_rate in pack.rates.iter().filter(|rate| {
            codes.iter().any(|code| {
                code.rates
                    .iter()
                    .any(|wanted| wanted.eq_ignore_ascii_case(&rate.code))
            })
        }) {
            if rate_ids.contains_key(&pack_rate.code.to_uppercase()) {
                continue;
            }
            let id = TaxRateId::from_uuid(self.environment.new_uuid());
            let (sales_account, purchases_account) = if request.account_per_rate {
                (
                    self.child_account(
                        &index,
                        sales,
                        &pack_rate.code,
                        AccountKind::Liability,
                        &mut new,
                    )?,
                    match purchases {
                        Some(parent) => Some(self.child_account(
                            &index,
                            parent,
                            &pack_rate.code,
                            AccountKind::Asset,
                            &mut new,
                        )?),
                        None => None,
                    },
                )
            } else {
                (sales, purchases)
            };
            rates.push(TaxRateRow {
                id,
                code: pack_rate.code.clone(),
                name: pack_rate.name.clone(),
                pack: pack.id.clone(),
                sales_account: Some(sales_account),
                purchases_account,
                active: true,
            });
            for value in &pack_rate.values {
                values.push(TaxRateValueRow {
                    id: TaxRateValueId::from_uuid(self.environment.new_uuid()),
                    rate: id,
                    from: value
                        .from
                        .parse()
                        .expect("a pack's dates are checked when it is read"),
                    value: Rate::parse_percent(&value.rate)?,
                    source: value.source.clone(),
                });
            }
            rate_ids.insert(pack_rate.code.to_uppercase(), id);
        }

        let mut code_rows: Vec<TaxCodeRow> = Vec::new();
        for code in &codes {
            let taken = existing_codes
                .iter()
                .any(|existing| existing.code.eq_ignore_ascii_case(&code.code));
            if taken {
                continue;
            }
            let mut parts = Vec::new();
            for rate in &code.rates {
                parts.push((
                    TaxCodePartId::from_uuid(self.environment.new_uuid()),
                    rate_ids[&rate.to_uppercase()],
                ));
            }
            code_rows.push(TaxCodeRow {
                id: TaxCodeId::from_uuid(self.environment.new_uuid()),
                code: code.code.clone(),
                name: code.name.clone(),
                pack: pack.id.clone(),
                sales: code.sales,
                purchases: code.purchases,
                recoverable: code.recoverable,
                self_assessed: code.self_assessed,
                category: code.category.clone(),
                exemption_code: code.exemption_code.clone(),
                exemption_reason: code.exemption_reason.clone(),
                discount_lowers: code.discount_lowers,
                notes: serde_json::to_string(&code.notes).unwrap_or_else(|_| "{}".to_owned()),
                active: true,
                parts,
            });
        }

        let installed = TaxPackInstalled {
            codes: u32::try_from(code_rows.len()).unwrap_or(u32::MAX),
            rates: u32::try_from(rates.len()).unwrap_or(u32::MAX),
        };
        if code_rows.is_empty() && rates.is_empty() {
            return Ok((CommandResult::TaxPackInstalled(installed), None, Vec::new()));
        }
        let change = self.change(commands::TAX_INSTALL_PACK, &pack.name);
        let committed = self.store.write(&change, |writer| {
            new.write(writer)?;
            for rate in &rates {
                writer.insert_tax_rate(rate)?;
            }
            for value in &values {
                writer.insert_tax_rate_value(value)?;
            }
            for code in &code_rows {
                writer.insert_tax_code(code)?;
            }
            Ok::<_, grev_store::StoreError>(())
        })?;
        Ok((
            CommandResult::TaxPackInstalled(installed),
            committed.change_set,
            committed.tables,
        ))
    }

    /// The account named `name` under `parent`, made where it is not there yet.
    fn child_account(
        &self,
        index: &AccountIndex,
        parent: AccountId,
        name: &str,
        kind: AccountKind,
        new: &mut NewAccounts,
    ) -> Result<AccountId, AppError> {
        if let Some(path) = index.path_of(parent) {
            return self.account_or_new(index, &format!("{path}:{name}"), kind, new, &[]);
        }
        // The parent is new itself, so its children are too.
        Account::validate_name(name)?;
        if let Some(found) = new.accounts.iter().find(|account| {
            account.parent == Some(parent) && account.name.eq_ignore_ascii_case(name)
        }) {
            return Ok(found.id);
        }
        let book = self.book()?;
        let account = Account {
            id: AccountId::from_uuid(self.environment.new_uuid()),
            parent: Some(parent),
            name: name.to_owned(),
            code: None,
            kind,
            commodity: book.base_currency,
            placeholder: false,
            hidden: false,
            description: String::new(),
            notes: String::new(),
        };
        let id = account.id;
        new.accounts.push(account);
        Ok(id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_pack_reads_and_holds_together() {
        for text in PACKS {
            let pack = read(text).unwrap();
            assert!(!pack.codes.is_empty(), "{} has no codes", pack.id);
        }
        assert_eq!(packs().len(), PACKS.len());
    }

    #[test]
    fn a_pack_that_does_not_hold_together_is_refused() {
        let missing_rate = r#"{"format": 1, "id": "x", "name": "X", "checked": "2026-12-01",
            "reclaimed": false, "rates": [],
            "codes": [{"code": "A", "name": "A", "rates": ["NOPE"]}]}"#;
        assert!(read(missing_rate).unwrap_err().contains("NOPE"));
        let no_source = r#"{"format": 1, "id": "x", "name": "X", "checked": "2026-12-01",
            "reclaimed": false,
            "rates": [{"code": "R", "name": "R", "values": [{"from": "2026-01-01", "rate": "5", "source": ""}]}],
            "codes": []}"#;
        assert!(read(no_source).unwrap_err().contains("no source"));
    }
}
