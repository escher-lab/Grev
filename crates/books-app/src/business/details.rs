//! The business's own details, and the accounts that hold what is owed to it and by it.

use books_domain::{AccountId, AccountKind, DocumentId, SeriesId, TermsId};
use books_store::{Address, BusinessRow, SeriesRow};

use crate::accounts::AccountIndex;
use crate::api::{AddressInput, BusinessDetailsInput, BusinessView, CommandResult};
use crate::app::{App, Done, commands};
use crate::business::{LANGUAGES, NewAccounts, language, tidy};
use crate::error::AppError;

pub(crate) fn address_of(input: &AddressInput) -> Address {
    Address {
        lines: input
            .lines
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .collect::<Vec<_>>()
            .join("\n"),
        postcode: tidy(&input.postcode),
        city: tidy(&input.city),
        region: tidy(&input.region),
        country: input.country.trim().to_uppercase(),
    }
}

pub(crate) fn address_input(address: &Address) -> AddressInput {
    AddressInput {
        lines: address.lines.clone(),
        postcode: address.postcode.clone(),
        city: address.city.clone(),
        region: address.region.clone(),
        country: address.country.clone(),
    }
}

impl App {
    pub(crate) fn set_business_details(
        &mut self,
        input: BusinessDetailsInput,
    ) -> Result<Done, AppError> {
        let name = tidy(&input.name);
        if name.is_empty() {
            return Err(AppError::BusinessNameRequired);
        }
        let index = AccountIndex::load(self.store.read())?;
        let book = self.book()?;
        let read = self.store.read();
        let existing = read.business()?;
        let language = match language(&input.language)? {
            empty if empty.is_empty() => "en".to_owned(),
            chosen => chosen,
        };
        let terms = match input.terms.trim() {
            "" => None,
            id => Some(self.stored_terms(id)?.id),
        };
        let logo = match input.logo.trim() {
            "" => None,
            id => {
                let found = id
                    .parse::<DocumentId>()
                    .ok()
                    .and_then(|id| read.document(id).ok().flatten());
                Some(
                    found
                        .ok_or_else(|| AppError::DocumentNotFound { id: id.to_owned() })?
                        .id,
                )
            }
        };

        let mut new = NewAccounts::default();
        let mut roles: Vec<(AccountId, &'static str)> = Vec::new();
        for (reference, role, kind, words) in [
            (
                &input.receivable,
                "receivable",
                AccountKind::Asset,
                "an asset",
            ),
            (
                &input.payable,
                "payable",
                AccountKind::Liability,
                "a liability",
            ),
        ] {
            if reference.trim().is_empty() {
                continue;
            }
            let account = self.account_or_new(&index, reference, kind, &mut new)?;
            if let Some(row) = index.get(account) {
                if row.account.kind != kind {
                    return Err(AppError::BusinessAccountKind {
                        role,
                        kind: words,
                        account: index.path_of(account).unwrap_or_default().to_owned(),
                    });
                }
                if row.account.commodity != book.base_currency {
                    return Err(AppError::BusinessAccountCurrency {
                        role,
                        account: index.path_of(account).unwrap_or_default().to_owned(),
                    });
                }
            }
            roles.push((account, role));
        }
        // An account given a role takes it from any other in the book's currency.
        let mut unset: Vec<AccountId> = Vec::new();
        for (account, role) in &roles {
            for other in read.accounts_with_role(role)? {
                let same_currency = index
                    .get(other)
                    .is_some_and(|row| row.account.commodity == book.base_currency);
                if other != *account && same_currency {
                    unset.push(other);
                }
            }
        }

        // Where discounts and write-offs go: accounts in the book, of the right kind.
        let mut kept: Vec<Option<AccountId>> = Vec::new();
        for (reference, role, kinds, words) in [
            (
                &input.discount_allowed,
                "discount_allowed",
                &[AccountKind::Expense][..],
                "an expense",
            ),
            (
                &input.discount_received,
                "discount_received",
                &[AccountKind::Income][..],
                "an income",
            ),
            (
                &input.write_off,
                "write_off",
                &[AccountKind::Expense, AccountKind::Income][..],
                "an income or expense",
            ),
        ] {
            let account = self.account_or_none(&index, reference)?;
            if let Some(account) = account
                && let Some(row) = index.get(account)
                && (!kinds.contains(&row.account.kind) || row.account.placeholder)
            {
                return Err(AppError::BusinessAccountKind {
                    role,
                    kind: words,
                    account: index.path_of(account).unwrap_or_default().to_owned(),
                });
            }
            kept.push(account);
        }

        let row = BusinessRow {
            name: name.clone(),
            address: super::details::address_of(&input.address),
            contact: tidy(&input.contact),
            email: tidy(&input.email),
            phone: tidy(&input.phone),
            website: tidy(&input.website),
            vat_id: tidy(&input.vat_id).to_uppercase().replace(' ', ""),
            tax_number: tidy(&input.tax_number),
            registration: tidy(&input.registration),
            sales_tax_permit: tidy(&input.sales_tax_permit),
            small_business: input.small_business,
            iban: tidy(&input.iban).to_uppercase().replace(' ', ""),
            bic: tidy(&input.bic).to_uppercase().replace(' ', ""),
            payment_words: tidy(&input.payment_words),
            logo,
            language,
            terms,
            discount_allowed_account: kept[0],
            discount_received_account: kept[1],
            write_off_account: kept[2],
            ..existing.clone().unwrap_or_default()
        };
        let mut roles_change = !unset.is_empty();
        for (account, role) in &roles {
            if !read.accounts_with_role(role)?.contains(account) {
                roles_change = true;
            }
        }
        if existing.as_ref() == Some(&row) && new.accounts.is_empty() && !roles_change {
            return Ok((CommandResult::BusinessSet, None, Vec::new()));
        }

        // The first time, the series numbers come from are made, unless some already are.
        let series: Vec<SeriesRow> = if existing.is_none() && read.series_list()?.is_empty() {
            super::DEFAULT_SERIES
                .iter()
                .map(|(kind, name, pattern, yearly)| SeriesRow {
                    id: SeriesId::from_uuid(self.environment.new_uuid()),
                    kind: (*kind).to_owned(),
                    name: (*name).to_owned(),
                    pattern: (*pattern).to_owned(),
                    yearly: *yearly,
                    first: 1,
                    active: true,
                })
                .collect()
        } else {
            Vec::new()
        };

        let change = self.change(commands::BUSINESS_EDIT, &name);
        let committed = self.store.write(&change, |writer| {
            new.write(writer)?;
            writer.put_business(&row)?;
            for account in &unset {
                writer.set_account_role(*account, "")?;
            }
            for (account, role) in &roles {
                writer.set_account_role(*account, role)?;
            }
            for one in &series {
                writer.insert_series(one)?;
            }
            Ok::<_, books_store::StoreError>(())
        })?;
        Ok((
            CommandResult::BusinessSet,
            committed.change_set,
            committed.tables,
        ))
    }

    /// The business's details, and what it has set up.
    pub fn business_view(&self) -> Result<BusinessView, AppError> {
        let read = self.store.read();
        let index = AccountIndex::load(read)?;
        let stored = read.business()?;
        let parties = read.parties()?;
        let refs = |role: &str| -> Result<Vec<crate::api::AccountRef>, AppError> {
            let mut accounts = Vec::new();
            for id in read.accounts_with_role(role)? {
                accounts.push(index.account_ref(id)?);
            }
            accounts.sort_by(|a, b| a.path.cmp(&b.path));
            Ok(accounts)
        };
        let path_or_empty = |account: Option<AccountId>| {
            account
                .and_then(|id| index.path_of(id))
                .unwrap_or_default()
                .to_owned()
        };
        let details = stored
            .as_ref()
            .map(|row| BusinessDetailsInput {
                name: row.name.clone(),
                address: address_input(&row.address),
                contact: row.contact.clone(),
                email: row.email.clone(),
                phone: row.phone.clone(),
                website: row.website.clone(),
                vat_id: row.vat_id.clone(),
                tax_number: row.tax_number.clone(),
                registration: row.registration.clone(),
                sales_tax_permit: row.sales_tax_permit.clone(),
                small_business: row.small_business,
                iban: row.iban.clone(),
                bic: row.bic.clone(),
                payment_words: row.payment_words.clone(),
                logo: row.logo.map(|id| id.to_string()).unwrap_or_default(),
                language: row.language.clone(),
                terms: row.terms.map(|id| id.to_string()).unwrap_or_default(),
                receivable: String::new(),
                payable: String::new(),
                discount_allowed: path_or_empty(row.discount_allowed_account),
                discount_received: path_or_empty(row.discount_received_account),
                write_off: path_or_empty(row.write_off_account),
            })
            .unwrap_or_else(|| BusinessDetailsInput {
                language: "en".to_owned(),
                ..BusinessDetailsInput::default()
            });
        let count = |test: fn(&books_store::PartyRow) -> bool| {
            u32::try_from(parties.iter().filter(|party| test(party)).count()).unwrap_or(u32::MAX)
        };
        Ok(BusinessView {
            set_up: stored.is_some(),
            details,
            receivable: refs("receivable")?,
            payable: refs("payable")?,
            customers: count(|party| party.customer),
            suppliers: count(|party| party.supplier),
            employees: count(|party| party.employee),
            tax_codes: u32::try_from(read.tax_codes()?.len()).unwrap_or(u32::MAX),
            languages: LANGUAGES.iter().map(|code| (*code).to_owned()).collect(),
        })
    }

    /// Terms by id.
    pub(crate) fn stored_terms(&self, id: &str) -> Result<books_store::TermsRow, AppError> {
        let not_found = || AppError::TermsNotFound {
            reference: id.to_owned(),
        };
        let id: TermsId = id.trim().parse().map_err(|_| not_found())?;
        self.store.read().terms(id)?.ok_or_else(not_found)
    }
}
