//! A transaction's history: every change set that touched it, and what each one changed,
//! in terms a person recognises rather than as rows. Documents linked to it and taken off it
//! are part of it.

use books_domain::{
    AccountId, Amount, CommodityId, DocumentId, PartyId, ReconcileState, Scale, TransactionId,
};
use books_store::{ChangeOp, ChangeRecord, Queries};
use serde_json::{Map, Value};

use crate::accounts::AccountIndex;
use crate::api::{
    ChangeSetView, DocumentChangeRef, FieldChange, SplitChange, SplitFieldChange,
    TransactionChange, TransactionHistoryEntry, TransactionHistoryView,
};
use crate::app::App;
use crate::error::AppError;

/// The transaction's own details, as (what the interface calls it, the column).
const TRANSACTION_FIELDS: &[(&str, &str)] = &[
    ("date", "post_date"),
    ("number", "number"),
    ("description", "description"),
    ("notes", "notes"),
    ("currency", "currency_id"),
    ("contact", "party_id"),
];

impl App {
    /// Everything ever done to one transaction, oldest first.
    pub fn transaction_history_view(&self, id: &str) -> Result<TransactionHistoryView, AppError> {
        let id: TransactionId = id.trim().parse()?;
        let history = self.store.read().transaction_history(id)?;
        if history.is_empty() {
            return Err(AppError::TransactionNotFound { id: id.to_string() });
        }
        let index = AccountIndex::load(self.store.read())?;
        let mut describer = Describer {
            index: &index,
            currency_scale: None,
            read: self.store.read(),
        };

        let entries = history
            .iter()
            .map(|entry| {
                let mut changes: Vec<TransactionChange> = Vec::new();
                for change in &entry.changes {
                    describer.describe(change, &mut changes);
                }
                // The transaction's own creation or deletion first, then its details,
                // then its splits. The sort is stable, so each group keeps its order.
                changes.sort_by_key(|change| match change {
                    TransactionChange::Created | TransactionChange::Deleted => 0,
                    TransactionChange::Field(_) => 1,
                    _ => 2,
                });
                TransactionHistoryEntry {
                    change_set: ChangeSetView::from(&entry.set),
                    actor: entry.set.actor.clone(),
                    changes,
                }
            })
            .collect();
        Ok(TransactionHistoryView { entries })
    }
}

struct Describer<'a> {
    index: &'a AccountIndex,
    /// The transaction's currency as of the change being described, for its values.
    currency_scale: Option<Scale>,
    /// The book as it is now, for the titles of documents linked and unlinked.
    read: Queries<'a>,
}

impl Describer<'_> {
    fn describe(&mut self, change: &ChangeRecord, out: &mut Vec<TransactionChange>) {
        let before = image(change.before.as_deref());
        let after = image(change.after.as_deref());
        match (change.table.as_str(), change.op) {
            ("txn", ChangeOp::Insert) => {
                self.note_currency(&after);
                out.push(TransactionChange::Created);
            }
            ("txn", ChangeOp::Delete) => {
                self.note_currency(&before);
                out.push(TransactionChange::Deleted);
            }
            ("txn", ChangeOp::Update) => {
                self.note_currency(&after);
                for (field, column) in TRANSACTION_FIELDS {
                    let (old, new) = (text(&before, column), text(&after, column));
                    if old != new {
                        let (old, new) = match *field {
                            "currency" => (self.currency_code(&old), self.currency_code(&new)),
                            "contact" => (self.contact_name(&old), self.contact_name(&new)),
                            _ => (old, new),
                        };
                        out.push(TransactionChange::Field(FieldChange {
                            field: (*field).to_owned(),
                            before: old,
                            after: new,
                        }));
                    }
                }
            }
            ("split", ChangeOp::Insert) => {
                out.push(TransactionChange::SplitAdded(self.split(&after)))
            }
            ("split", ChangeOp::Delete) => {
                out.push(TransactionChange::SplitRemoved(self.split(&before)));
            }
            ("split", ChangeOp::Update) => self.split_update(&before, &after, out),
            ("txn_document", ChangeOp::Insert) => {
                out.push(TransactionChange::DocumentLinked(self.document(&after)));
            }
            ("txn_document", ChangeOp::Delete) => {
                out.push(TransactionChange::DocumentUnlinked(self.document(&before)));
            }
            _ => {}
        }
    }

    /// The document a link was to, with its title if it is still in the book.
    fn document(&self, row: &Map<String, Value>) -> DocumentChangeRef {
        let id = text(row, "document_id");
        let title = id
            .parse::<DocumentId>()
            .ok()
            .and_then(|id| self.read.document(id).ok().flatten())
            .map(|row| crate::documents::display_title(&row))
            .unwrap_or_default();
        DocumentChangeRef { id, title }
    }

    fn split(&self, row: &Map<String, Value>) -> SplitChange {
        let account = text(row, "account_id");
        let (path, scale, code) = self.account(&account);
        SplitChange {
            account: path,
            amount: decimal(row, "quantity", scale),
            commodity: code,
        }
    }

    fn split_update(
        &self,
        before: &Map<String, Value>,
        after: &Map<String, Value>,
        out: &mut Vec<TransactionChange>,
    ) {
        let (old_path, old_scale, _) = self.account(&text(before, "account_id"));
        let (new_path, new_scale, _) = self.account(&text(after, "account_id"));
        let value_scale = self.currency_scale.unwrap_or(new_scale);
        let mut push = |field: &str, old: String, new: String| {
            if old != new {
                out.push(TransactionChange::SplitChanged(SplitFieldChange {
                    account: new_path.clone(),
                    field: field.to_owned(),
                    before: old,
                    after: new,
                }));
            }
        };
        push("account", old_path.clone(), new_path.clone());
        let old_quantity = decimal(before, "quantity", old_scale);
        let new_quantity = decimal(after, "quantity", new_scale);
        let quantity_changed = old_quantity != new_quantity;
        push("amount", old_quantity, new_quantity);
        // Where the account holds the transaction's currency, the value moves with the
        // amount and saying so again adds nothing.
        if !quantity_changed {
            push(
                "value",
                decimal(before, "value", value_scale),
                decimal(after, "value", value_scale),
            );
        }
        push("memo", text(before, "memo"), text(after, "memo"));
        push("action", text(before, "action"), text(after, "action"));
        push("state", state(before), state(after));
    }

    /// An account's path, scale and commodity code, from its id as text.
    fn account(&self, id: &str) -> (String, Scale, String) {
        let parsed: Option<AccountId> = id.parse().ok();
        let path = parsed
            .and_then(|id| self.index.path_of(id))
            .map_or_else(|| id.to_owned(), str::to_owned);
        match parsed.and_then(|id| self.index.commodity_of(id).ok()) {
            Some(commodity) => (path, commodity.scale, commodity.code.clone()),
            None => (path, Scale::ZERO, String::new()),
        }
    }

    fn note_currency(&mut self, row: &Map<String, Value>) {
        let id: Option<CommodityId> = text(row, "currency_id").parse().ok();
        if let Some(commodity) = id.and_then(|id| self.index.commodity(id).ok()) {
            self.currency_scale = Some(commodity.scale);
        }
    }

    /// A contact's name as the book has it now, by id; nothing for no one.
    fn contact_name(&self, id: &str) -> String {
        match id.parse::<PartyId>() {
            Ok(party) => self
                .read
                .party(party)
                .ok()
                .flatten()
                .map_or_else(|| id.to_owned(), |row| row.name),
            Err(_) => id.to_owned(),
        }
    }

    fn currency_code(&self, id: &str) -> String {
        id.parse::<CommodityId>()
            .ok()
            .and_then(|id| self.index.commodity(id).ok())
            .map_or_else(|| id.to_owned(), |commodity| commodity.code.clone())
    }
}

pub(crate) fn image(json: Option<&str>) -> Map<String, Value> {
    match json.and_then(|text| serde_json::from_str::<Value>(text).ok()) {
        Some(Value::Object(fields)) => fields,
        _ => Map::new(),
    }
}

/// A column's value as text: empty for a missing column or a null, as a column added by a
/// later schema version reads in an older record.
pub(crate) fn text(row: &Map<String, Value>, column: &str) -> String {
    match row.get(column) {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(text)) => text.clone(),
        Some(other) => other.to_string(),
    }
}

fn decimal(row: &Map<String, Value>, column: &str, scale: Scale) -> String {
    match row.get(column).and_then(Value::as_i64) {
        Some(minor) => Amount::from_minor(minor).to_decimal(scale),
        None => String::new(),
    }
}

fn state(row: &Map<String, Value>) -> String {
    match ReconcileState::from_stored(&text(row, "reconcile")) {
        Some(ReconcileState::Unreconciled) => "unreconciled".to_owned(),
        Some(ReconcileState::Cleared) => "cleared".to_owned(),
        Some(ReconcileState::Reconciled) => "reconciled".to_owned(),
        None => String::new(),
    }
}
