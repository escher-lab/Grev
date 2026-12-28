//! The business's own details, and the accounts that hold what is owed to it and by it.

use std::cmp::Reverse;

use grev_domain::{
    Account, AccountId, AccountKind, Commodity, DocumentId, PartyId, SeriesId, TermsId,
};
use grev_store::{
    AccountRow, Address, BusinessRow, DocumentKind as StoredKind, DocumentOrigin, DocumentRow,
    DocumentState, SeriesRow, StoreError, Writer,
};

use crate::accounts::AccountIndex;
use crate::api::{AddressInput, BusinessDetailsInput, BusinessView, CommandResult};
use crate::app::{App, Done, commands};
use crate::business::print::picture_extension;
use crate::business::{LANGUAGES, NewAccounts, iban_from, language, tidy};
use crate::documents::accept;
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

/// An account for what is owed in a currency, made with the first document or payment that needs
/// one.
#[derive(Clone, Debug)]
pub(crate) struct NewOwed {
    pub(crate) account: Account,
    role: &'static str,
}

impl NewOwed {
    /// Writes it, the last of its parent's children. It is given its part before anything is
    /// posted to it, so that what is posted counts as owed.
    pub(crate) fn write(&self, writer: &Writer<'_>) -> Result<(), StoreError> {
        let position = writer.read().next_account_position(self.account.parent)?;
        writer.insert_account(&self.account, position)?;
        writer.set_account_role(self.account.id, self.role)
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
        // A picture given as a file is kept as a filed document, or found among those kept.
        let mut new_logo: Option<DocumentRow> = None;
        let logo = match (&input.logo_file, input.logo.trim()) {
            (Some(file), _) => {
                let file_name = file.file_name.trim().to_owned();
                let refused = || AppError::BusinessLogo {
                    title: file_name.clone(),
                };
                let accepted = accept(&file_name, &file.content).map_err(|_| refused())?;
                if picture_extension(accepted.media_type).is_none() {
                    return Err(refused());
                }
                if let Some(kept) = read.document_with_hash(&accepted.hash)? {
                    Some(kept.id)
                } else {
                    self.store.originals().keep(
                        &accepted.hash,
                        accepted.media_type,
                        &accepted.bytes,
                    )?;
                    let row = DocumentRow {
                        id: DocumentId::from_uuid(self.environment.new_uuid()),
                        kind: StoredKind::Other,
                        state: DocumentState::Filed,
                        title: String::new(),
                        file_name,
                        media_type: accepted.media_type.to_owned(),
                        size: accepted.bytes.len() as u64,
                        hash: accepted.hash,
                        issued_on: None,
                        due_on: None,
                        supplier: String::new(),
                        number: None,
                        currency: None,
                        total: None,
                        tax: None,
                        notes: String::new(),
                        origin: DocumentOrigin::Added,
                        // Set from the change set's own moment below.
                        added_at: jiff::Timestamp::UNIX_EPOCH,
                        added_by: self.identity.actor.clone(),
                        superseded_by: None,
                    };
                    let id = row.id;
                    new_logo = Some(row);
                    Some(id)
                }
            }
            (None, "") => None,
            (None, id) => {
                let found = id
                    .parse::<DocumentId>()
                    .ok()
                    .and_then(|id| read.document(id).ok().flatten());
                let logo = found
                    .ok_or_else(|| AppError::DocumentNotFound { id: id.to_owned() })?
                    .id;
                // A logo chosen now must be a picture a document can show. One chosen before
                // documents were printed is left alone until it is changed.
                if existing.as_ref().and_then(|business| business.logo) != Some(logo) {
                    self.check_logo(logo)?;
                }
                Some(logo)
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
            let account = self.account_or_new(
                &index,
                reference,
                kind,
                &mut new,
                &read.accounts_with_role(role)?,
            )?;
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
        // An account given a role takes it from any other in the book's currency, but never from
        // one with contacts' transactions in it, since what they owe would no longer count. One
        // that has the role already takes it from none: a book can have several, as one from
        // GnuCash may.
        let mut unset: Vec<AccountId> = Vec::new();
        for (account, role) in &roles {
            let having = read.accounts_with_role(role)?;
            if having.contains(account) {
                continue;
            }
            for other in having {
                let same_currency = index
                    .get(other)
                    .is_some_and(|row| row.account.commodity == book.base_currency);
                if !same_currency {
                    continue;
                }
                if read.has_contacts_in(other)? {
                    return Err(AppError::BusinessAccountInUse {
                        role,
                        account: index.path_of(other).unwrap_or_default().to_owned(),
                    });
                }
                unset.push(other);
            }
        }

        // Where discounts and write-offs go: accounts in the book, of the right kind.
        let mut kept: Vec<Option<AccountId>> = Vec::new();
        let had = existing.as_ref();
        for (reference, had, role, kinds, words) in [
            (
                &input.discount_allowed,
                had.and_then(|business| business.discount_allowed_account),
                "discount_allowed",
                &[AccountKind::Expense][..],
                "an expense",
            ),
            (
                &input.discount_received,
                had.and_then(|business| business.discount_received_account),
                "discount_received",
                &[AccountKind::Income][..],
                "an income",
            ),
            (
                &input.write_off,
                had.and_then(|business| business.write_off_account),
                "write_off",
                &[AccountKind::Expense, AccountKind::Income][..],
                "an income or expense",
            ),
        ] {
            let account = self.account_or_none(&index, reference, had)?;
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
            iban: iban_from(
                &input.iban,
                existing.as_ref().map_or("", |business| &business.iban),
            )?,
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
        if let Some(logo) = &mut new_logo {
            logo.added_at = change.stamp.at;
        }
        let committed = self.store.write(&change, |writer| {
            new.write(writer)?;
            // The picture first, so that undo, which goes backwards, frees it before it goes.
            if let Some(logo) = &new_logo {
                writer.insert_document(logo)?;
            }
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
            Ok::<_, StoreError>(())
        })?;
        if let Some(logo) = &new_logo {
            self.queue_unread(std::slice::from_ref(logo));
        }
        Ok((
            CommandResult::BusinessSet,
            committed.change_set,
            committed.tables,
        ))
    }

    /// The account something new with a contact goes to: of the receivable or payable ones in a
    /// currency, the one their latest document is in, or else the one most documents are in, or
    /// else the first by its path. One put out of sight comes after those that are not, and one
    /// that only groups others is never it.
    pub(crate) fn owed_account(
        &self,
        index: &AccountIndex,
        role: &'static str,
        currency: &Commodity,
        party: Option<PartyId>,
    ) -> Result<AccountId, AppError> {
        let read = self.store.read();
        let mut candidates: Vec<&AccountRow> = read
            .accounts_with_role(role)?
            .into_iter()
            .filter_map(|id| index.get(id))
            .filter(|row| row.account.commodity == currency.id && !row.account.placeholder)
            .collect();
        if candidates.len() > 1 {
            let documents = read.documents_by_account(party)?;
            candidates.sort_by_cached_key(|row| {
                let (count, latest) = documents.get(&row.account.id).copied().unwrap_or_default();
                (
                    row.account.hidden,
                    Reverse(latest),
                    Reverse(count),
                    index.path_of(row.account.id).unwrap_or_default().to_owned(),
                )
            });
        }
        candidates
            .first()
            .map(|row| row.account.id)
            .ok_or_else(|| AppError::InvoiceAccount {
                role,
                currency: currency.code.clone(),
            })
    }

    /// The account something new with a contact goes to, as [`App::owed_account`] finds it, and
    /// the account to make for that where the book has none in the currency yet: beside the one
    /// in the book's own currency and named after it, such as `Accounts receivable (EUR)`. The
    /// chart then holds it as planned. `planned` are those already to be made in the same change
    /// set, which are not made twice.
    pub(crate) fn owed_account_or_new(
        &self,
        index: &mut AccountIndex,
        role: &'static str,
        currency: &Commodity,
        party: Option<PartyId>,
        planned: &[NewOwed],
    ) -> Result<(AccountId, Option<NewOwed>), AppError> {
        match self.owed_account(index, role, currency, party) {
            Err(AppError::InvoiceAccount { .. }) => {}
            found => return Ok((found?, None)),
        }
        if let Some(already) = planned
            .iter()
            .find(|new| new.role == role && new.account.commodity == currency.id)
        {
            index.plan(already.account.clone())?;
            return Ok((already.account.id, None));
        }
        // Without one in the book's own currency either, the business has still to name it.
        let base = index.commodity(self.book()?.base_currency)?.clone();
        let own = self.owed_account(index, role, &base, None)?;
        let own = index
            .get(own)
            .expect("an account found in the chart")
            .account
            .clone();
        let named = format!("{} ({})", own.name, currency.code);
        let mut name = named.clone();
        let mut next = 2;
        while index.has_child_named(own.parent, &name) {
            name = format!("{named} {next}");
            next += 1;
        }
        let new = NewOwed {
            account: Account {
                id: AccountId::from_uuid(self.environment.new_uuid()),
                name,
                code: None,
                commodity: currency.id,
                hidden: false,
                description: String::new(),
                notes: String::new(),
                ..own
            },
            role,
        };
        index.plan(new.account.clone())?;
        Ok((new.account.id, Some(new)))
    }

    /// The account for what is owed that something new with a contact would make, where the book
    /// has none in the currency yet. None too where nothing can be made, since the business has
    /// still to name the one in the book's own currency.
    pub(crate) fn owed_account_to_make(
        &self,
        index: &AccountIndex,
        role: &'static str,
        currency: &Commodity,
        party: PartyId,
    ) -> Result<Option<crate::api::AccountRef>, AppError> {
        match self.owed_account(index, role, currency, Some(party)) {
            Err(AppError::InvoiceAccount { .. }) => {}
            found => return found.map(|_| None),
        }
        let mut planned = AccountIndex::load(self.store.read())?;
        match self.owed_account_or_new(&mut planned, role, currency, Some(party), &[]) {
            Ok((account, _)) => planned.account_ref(account).map(Some),
            Err(AppError::InvoiceAccount { .. }) => Ok(None),
            Err(error) => Err(error),
        }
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
        let base = index.commodity(self.book()?.base_currency)?;
        let usual = |role: &'static str| match self.owed_account(&index, role, base, None) {
            Ok(account) => Ok(index.path_of(account).unwrap_or_default().to_owned()),
            Err(AppError::InvoiceAccount { .. }) => Ok(String::new()),
            Err(error) => Err(error),
        };
        let (receivable, payable) = (usual("receivable")?, usual("payable")?);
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
                logo_file: None,
                language: row.language.clone(),
                terms: row.terms.map(|id| id.to_string()).unwrap_or_default(),
                receivable: receivable.clone(),
                payable: payable.clone(),
                discount_allowed: path_or_empty(row.discount_allowed_account),
                discount_received: path_or_empty(row.discount_received_account),
                write_off: path_or_empty(row.write_off_account),
            })
            .unwrap_or_else(|| BusinessDetailsInput {
                language: "en".to_owned(),
                receivable: receivable.clone(),
                payable: payable.clone(),
                ..BusinessDetailsInput::default()
            });
        let count = |test: fn(&grev_store::PartyRow) -> bool| {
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
    pub(crate) fn stored_terms(&self, id: &str) -> Result<grev_store::TermsRow, AppError> {
        let not_found = || AppError::TermsNotFound {
            reference: id.to_owned(),
        };
        let id: TermsId = id.trim().parse().map_err(|_| not_found())?;
        self.store.read().terms(id)?.ok_or_else(not_found)
    }
}
