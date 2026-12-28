//! The business: its own details, its contacts, its terms of payment, its tax codes and rates,
//! and the series numbers are given from.
//!
//! Everything here is kept beside the ledger. Nothing changes a transaction or a balance, so
//! these changes leave the register, the lots and the exchange rates as they were.

mod bills;
mod contacts;
mod country_vat;
mod details;
mod einvoice;
mod imported;
mod invoices;
mod issue;
mod jobs;
mod letters;
mod open_items;
mod packs;
mod payments;
mod print;
mod proposals;
mod quotes;
mod rate_files;
mod repeats;
mod reports;
mod series;
mod tax;
mod terms;

use grev_domain::{Account, AccountId, AccountKind, Rate};

use crate::accounts::AccountIndex;
use crate::app::App;
use crate::error::AppError;

pub(crate) use bills::ToldFigures;
pub(crate) use contacts::plain_contact;
pub(crate) use details::NewOwed;
pub(crate) use imported::{FROM_GNUCASH, series_rows, write_documents, write_records};
pub(crate) use invoices::{InvoiceList, link_of, summary_of};
pub(crate) use issue::{IssuePlan, QuotePlan, Taken, Told, write_issue};
pub(crate) use open_items::{AtAGlance, OpenItemsCache, names_of};
pub(crate) use payments::{PaymentPlan, write_payment};
pub(crate) use proposals::{PaymentFinder, ProposedPayment};
pub(crate) use series::DEFAULT_SERIES;

/// Text as typed, its ends tidied.
pub(crate) fn tidy(text: &str) -> String {
    text.trim().to_owned()
}

/// An IBAN as it is kept: in capitals, and without the spaces it is printed with.
pub(crate) fn compact_iban(text: &str) -> String {
    text.to_uppercase().split_whitespace().collect()
}

/// An IBAN as typed. One whose check digits do not fit is refused, unless it is the one already
/// `kept`: what a supplier's own e-invoice gave is no reason to refuse another change to them.
pub(crate) fn iban_from(typed: &str, kept: &str) -> Result<String, AppError> {
    let iban = compact_iban(typed);
    if iban.is_empty() || iban == kept || grev_business::iban_is_sound(&iban) {
        Ok(iban)
    } else {
        Err(AppError::IbanInvalid { iban: tidy(typed) })
    }
}

/// A percentage as typed, such as `2.5`, as a rate; nothing typed is nought.
pub(crate) fn percent_or_zero(text: &str) -> Result<Rate, AppError> {
    let text = text.trim().trim_end_matches('%').trim();
    if text.is_empty() {
        Ok(Rate::ZERO)
    } else {
        Ok(Rate::parse_percent(text)?)
    }
}

/// A rate as a percentage, as the interface shows it: empty for nought.
pub(crate) fn percent_text(rate: Rate) -> String {
    if rate.is_zero() {
        String::new()
    } else {
        rate.to_percent(Rate::MAX_PERCENT_PLACES)
    }
}

/// The languages documents can be written in.
pub(crate) const LANGUAGES: &[&str] = &["en", "de"];

/// A language code as typed, checked; empty stays empty.
pub(crate) fn language(text: &str) -> Result<String, AppError> {
    let language = text.trim().to_lowercase();
    if language.is_empty() || LANGUAGES.contains(&language.as_str()) {
        Ok(language)
    } else {
        Err(AppError::BusinessLanguage {
            language: text.trim().to_owned(),
        })
    }
}

/// Accounts a command makes as it goes, before they are written, in the order they are to be
/// written: an account above another always first.
#[derive(Default)]
pub(crate) struct NewAccounts {
    pub(crate) accounts: Vec<Account>,
}

impl NewAccounts {
    /// One already planned under this parent with this name, whatever its case.
    fn planned(&self, parent: Option<AccountId>, name: &str) -> Option<AccountId> {
        self.accounts
            .iter()
            .find(|account| account.parent == parent && account.name.eq_ignore_ascii_case(name))
            .map(|account| account.id)
    }

    /// The kind of an account, whether in the book or only planned.
    fn kind_of(&self, index: &AccountIndex, id: AccountId) -> Option<AccountKind> {
        index.get(id).map(|row| row.account.kind).or_else(|| {
            self.accounts
                .iter()
                .find(|account| account.id == id)
                .map(|account| account.kind)
        })
    }

    /// Writes the planned accounts, each at the end of its parent's children.
    pub(crate) fn write(
        &self,
        writer: &grev_store::Writer<'_>,
    ) -> Result<(), grev_store::StoreError> {
        for account in &self.accounts {
            let position = writer.read().next_account_position(account.parent)?;
            writer.insert_account(account, position)?;
        }
        Ok(())
    }
}

impl App {
    /// The account a reference names, by id or path. Where it is a path no account has yet,
    /// a new one of `kind` is planned in the book's currency, under the account its path puts
    /// above it, which must be there (or planned already). An account that is there must be of
    /// `kind`, where a kind is required. A closed one is refused, and so is a new one inside it,
    /// unless it is among `kept`: those that what is being changed names already.
    pub(crate) fn account_or_new(
        &self,
        index: &AccountIndex,
        reference: &str,
        kind: AccountKind,
        new: &mut NewAccounts,
        kept: &[AccountId],
    ) -> Result<AccountId, AppError> {
        let reference = reference.trim();
        match index.resolve_open(reference, kept) {
            Ok(row) => return Ok(row.account.id),
            Err(AppError::AccountNotFound { .. }) => {}
            Err(other) => return Err(other),
        }
        let (parent_path, name) = match reference.rsplit_once(':') {
            Some((parent, name)) => (Some(parent.trim()), name.trim()),
            None => (None, reference),
        };
        Account::validate_name(name)?;
        let parent = match parent_path {
            None => None,
            Some(path) => Some(self.account_or_planned(index, path, new)?),
        };
        if let Some(found) = new.planned(parent, name) {
            return Ok(found);
        }
        if let Some(parent) = parent
            && let Some(parent_kind) = new.kind_of(index, parent)
        {
            Account::validate_nesting(kind, parent_kind)?;
        }
        let book = self.book()?;
        let account = Account {
            id: AccountId::from_uuid(self.environment.new_uuid()),
            parent,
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

    /// An open account in the book by id or path, or one already planned by its path.
    fn account_or_planned(
        &self,
        index: &AccountIndex,
        path: &str,
        new: &NewAccounts,
    ) -> Result<AccountId, AppError> {
        match index.resolve_open(path, &[]) {
            Ok(row) => Ok(row.account.id),
            Err(AppError::AccountNotFound { reference }) => {
                // A parent planned in this same command, named by its own path.
                let (parent_path, name) = match path.rsplit_once(':') {
                    Some((parent, name)) => (Some(parent.trim()), name.trim()),
                    None => (None, path.trim()),
                };
                let parent = match parent_path {
                    None => None,
                    Some(parent) => Some(self.account_or_planned(index, parent, new)?),
                };
                new.planned(parent, name)
                    .ok_or(AppError::AccountNotFound { reference })
            }
            Err(other) => Err(other),
        }
    }

    /// An account a reference names, which must be in the book: by id or path. Empty is none. A
    /// closed one is refused, unless it is the one `kept`: the one named there already.
    pub(crate) fn account_or_none(
        &self,
        index: &AccountIndex,
        reference: &str,
        kept: Option<AccountId>,
    ) -> Result<Option<AccountId>, AppError> {
        let reference = reference.trim();
        if reference.is_empty() {
            return Ok(None);
        }
        let row = index.resolve_open(reference, kept.as_slice())?;
        Ok(Some(row.account.id))
    }

    /// The account's reference for an answer, where there is one.
    pub(crate) fn account_ref_or_none(
        index: &AccountIndex,
        account: Option<AccountId>,
    ) -> Option<crate::api::AccountRef> {
        account.and_then(|id| index.account_ref(id).ok())
    }
}

#[cfg(test)]
mod tests {
    use crate::app::Subject;

    #[test]
    fn business_changes_sit_beside_the_ledger() {
        for subject in [
            "business",
            "party:1",
            "terms:1",
            "tax:1",
            "series:1",
            "invoice:1",
            "template:invoice",
        ] {
            assert!(matches!(Subject::of(subject), Subject::Aside), "{subject}");
        }
    }
}
