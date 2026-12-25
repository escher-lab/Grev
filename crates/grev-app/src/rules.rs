//! Rules: the person's own say in where statement lines go.
//!
//! A rule names which lines it applies to, in the filter language the register uses, and
//! the account to file them under. Rules are tried in the person's order, and the first
//! that matches a line decides it, ahead of anything the inbox has learned.

use grev_domain::{AccountId, ReconcileState, RuleId, Scale};
use grev_store::{RuleRow, StoreError};

use crate::accounts::AccountIndex;
use crate::api::{
    CommandResult, Created, EditRule, MoveRule, RuleInput, RuleRef, RuleTestView, RuleView,
    RulesView, TestRule,
};
use crate::app::{App, Done, commands};
use crate::error::AppError;
use crate::filter::{Candidate, Filter};

/// How many of the waiting lines a condition matches are named when it is tried out.
const EXAMPLES: usize = 5;

/// A rule as the person gave it, checked.
struct Checked {
    name: String,
    condition: String,
    from_account: Option<AccountId>,
    account: AccountId,
    description: Option<String>,
}

/// The scale amounts in a condition are read in: that of the account it is limited to, or
/// the book's own currency.
fn scale_for(app: &App, index: &AccountIndex, from: Option<AccountId>) -> Result<Scale, AppError> {
    match from {
        Some(account) => Ok(index.commodity_of(account)?.scale),
        None => Ok(index.commodity(app.book()?.base_currency)?.scale),
    }
}

/// A condition, read, refused when it says nothing or something that cannot be understood.
fn condition(text: &str, scale: Scale) -> Result<Filter, AppError> {
    let text = text.trim();
    if text.is_empty() {
        return Err(AppError::RuleConditionRequired);
    }
    let filter = Filter::parse(text, scale);
    let mut unclear = filter.ignored.clone();
    unclear.extend(filter.account_terms());
    if !unclear.is_empty() {
        return Err(AppError::RuleConditionUnclear { terms: unclear });
    }
    if filter.is_empty() {
        return Err(AppError::RuleConditionRequired);
    }
    Ok(filter)
}

impl App {
    /// Checks a rule as given. A closed account that the rule being changed names already may
    /// stay in it, unless the rule is being switched on.
    fn checked_rule(
        &self,
        index: &AccountIndex,
        input: RuleInput,
        existing: Option<&RuleRow>,
    ) -> Result<Checked, AppError> {
        let kept: Vec<AccountId> = existing
            .filter(|rule| rule.enabled || !input.enabled)
            .map(|rule| {
                rule.from_account
                    .into_iter()
                    .chain([rule.account])
                    .collect()
            })
            .unwrap_or_default();
        let from_account = input
            .from_account
            .as_deref()
            .map(str::trim)
            .filter(|reference| !reference.is_empty())
            .map(|reference| {
                index
                    .resolve_open(reference, &kept)
                    .map(|row| row.account.id)
            })
            .transpose()?;
        condition(&input.condition, scale_for(self, index, from_account)?)?;
        let account = index.resolve_open(&input.account, &kept)?;
        if account.account.placeholder {
            return Err(grev_domain::TransactionError::PlaceholderAccount {
                account: account.account.id,
            }
            .into());
        }
        if from_account == Some(account.account.id) {
            return Err(AppError::SameAccount);
        }
        Ok(Checked {
            name: input.name.trim().to_owned(),
            condition: input.condition.trim().to_owned(),
            from_account,
            account: account.account.id,
            description: input
                .description
                .map(|text| text.trim().to_owned())
                .filter(|text| !text.is_empty()),
        })
    }

    fn stored_rule(&self, id: &str) -> Result<RuleRow, AppError> {
        let not_found = || AppError::RuleNotFound { id: id.to_owned() };
        let id: RuleId = id.trim().parse().map_err(|_| not_found())?;
        self.store.read().rule(id)?.ok_or_else(not_found)
    }

    pub(crate) fn create_rule(&mut self, input: RuleInput) -> Result<Done, AppError> {
        let index = AccountIndex::load(self.store.read())?;
        let enabled = input.enabled;
        let checked = self.checked_rule(&index, input, None)?;
        // A new rule comes last, so it decides only what no earlier rule does.
        let position = self
            .store
            .read()
            .rules()?
            .iter()
            .map(|rule| rule.position + 1)
            .max()
            .unwrap_or(0);
        let rule = RuleRow {
            id: RuleId::from_uuid(self.environment.new_uuid()),
            position,
            name: checked.name,
            condition: checked.condition,
            from_account: checked.from_account,
            account: checked.account,
            description: checked.description,
            enabled,
        };
        let new = self.change(commands::RULE_CREATE, &label(&rule));
        let committed = self.store.write(&new, |writer| writer.insert_rule(&rule))?;
        Ok((
            CommandResult::RuleCreated(Created {
                id: rule.id.to_string(),
            }),
            committed.change_set,
            committed.tables,
        ))
    }

    pub(crate) fn edit_rule(&mut self, request: EditRule) -> Result<Done, AppError> {
        let index = AccountIndex::load(self.store.read())?;
        let existing = self.stored_rule(&request.id)?;
        let enabled = request.rule.enabled;
        let checked = self.checked_rule(&index, request.rule, Some(&existing))?;
        let rule = RuleRow {
            name: checked.name,
            condition: checked.condition,
            from_account: checked.from_account,
            account: checked.account,
            description: checked.description,
            enabled,
            ..existing
        };
        let new = self.change(commands::RULE_EDIT, &label(&rule));
        let committed = self.store.write(&new, |writer| writer.update_rule(&rule))?;
        Ok((
            CommandResult::RuleEdited(Created {
                id: rule.id.to_string(),
            }),
            committed.change_set,
            committed.tables,
        ))
    }

    pub(crate) fn move_rule(&mut self, request: &MoveRule) -> Result<Done, AppError> {
        let moving = self.stored_rule(&request.id)?;
        let mut rules = self.store.read().rules()?;
        let from = rules
            .iter()
            .position(|rule| rule.id == moving.id)
            .unwrap_or(0);
        let rule = rules.remove(from);
        let to = (request.position as usize).min(rules.len());
        rules.insert(to, rule);
        // Every rule takes its place in the new order; only those whose place changed are
        // written.
        let changed: Vec<RuleRow> = rules
            .into_iter()
            .enumerate()
            .filter_map(|(place, rule)| {
                let place = i64::try_from(place).unwrap_or(i64::MAX);
                (rule.position != place).then_some(RuleRow {
                    position: place,
                    ..rule
                })
            })
            .collect();
        let new = self.change(commands::RULE_MOVE, &label(&moving));
        let committed = self.store.write(&new, |writer| {
            for rule in &changed {
                writer.update_rule(rule)?;
            }
            Ok::<_, StoreError>(())
        })?;
        Ok((
            CommandResult::RuleMoved(Created {
                id: moving.id.to_string(),
            }),
            committed.change_set,
            committed.tables,
        ))
    }

    pub(crate) fn delete_rule(&mut self, request: &RuleRef) -> Result<Done, AppError> {
        let rule = self.stored_rule(&request.id)?;
        let new = self.change(commands::RULE_DELETE, &label(&rule));
        let committed = self
            .store
            .write(&new, |writer| writer.delete_rule(rule.id))?;
        Ok((
            CommandResult::RuleDeleted(Created {
                id: rule.id.to_string(),
            }),
            committed.change_set,
            committed.tables,
        ))
    }

    /// Every rule, in the order they are tried, with how many waiting lines each matches.
    pub fn rules_view(&self) -> Result<RulesView, AppError> {
        let index = AccountIndex::load(self.store.read())?;
        let rules = self.store.read().rules()?;
        let mut views = Vec::with_capacity(rules.len());
        for rule in rules {
            let scale = scale_for(self, &index, rule.from_account)?;
            let filter = Filter::parse(&rule.condition, scale);
            let waiting = self.waiting_matches(&index, &filter, rule.from_account, |_| {})?;
            views.push(RuleView {
                id: rule.id.to_string(),
                position: u32::try_from(rule.position).unwrap_or(0),
                name: rule.name.clone(),
                condition: rule.condition.clone(),
                from_account: rule
                    .from_account
                    .map(|account| index.account_ref(account))
                    .transpose()?,
                account: index.account_ref(rule.account)?,
                description: rule.description.clone(),
                enabled: rule.enabled,
                waiting,
            });
        }
        Ok(RulesView { rules: views })
    }

    /// How many waiting lines and earlier transactions a condition would match.
    pub fn test_rule(&self, request: &TestRule) -> Result<RuleTestView, AppError> {
        let index = AccountIndex::load(self.store.read())?;
        let from = request
            .from_account
            .as_deref()
            .map(str::trim)
            .filter(|reference| !reference.is_empty())
            .map(|reference| index.resolve(reference).map(|row| row.account.id))
            .transpose()?;
        let filter = Filter::parse(request.condition.trim(), scale_for(self, &index, from)?);
        let mut ignored = filter.ignored.clone();
        ignored.extend(filter.account_terms());
        if filter.is_empty() {
            return Ok(RuleTestView {
                waiting: 0,
                earlier: 0,
                examples: Vec::new(),
                ignored,
            });
        }

        let mut examples = Vec::new();
        let waiting = self.waiting_matches(&index, &filter, from, |payee| {
            if examples.len() < EXAMPLES && !examples.contains(&payee) {
                examples.push(payee);
            }
        })?;
        let earlier = self.with_learner(|learner| {
            let mut found = 0_u32;
            for earlier in learner.earlier() {
                // The side of the transaction a statement would show: the account the rule
                // is limited to, or else one that holds or owes money.
                let side = earlier.postings.iter().find(|(account, _)| match from {
                    Some(from) => *account == from,
                    None => !index.is_category(*account),
                });
                let Some((_, amount)) = side else {
                    continue;
                };
                let text = earlier.text.to_lowercase();
                let candidate = Candidate {
                    text: &text,
                    accounts: &[],
                    magnitude: amount.saturating_abs(),
                    direction: amount.signum(),
                    date: earlier.date,
                    state: ReconcileState::Unreconciled,
                    links: 0,
                    closing: false,
                    description: "",
                    others: 0,
                    contact: "",
                    document: None,
                    found: 0,
                };
                if filter.matches(&candidate) {
                    found += 1;
                }
            }
            Ok(found)
        })?;
        Ok(RuleTestView {
            waiting,
            earlier,
            examples,
            ignored,
        })
    }

    /// How many waiting lines a condition matches, telling `each` the payee of every one.
    fn waiting_matches(
        &self,
        index: &AccountIndex,
        filter: &Filter,
        from: Option<AccountId>,
        mut each: impl FnMut(String),
    ) -> Result<u32, AppError> {
        if filter.is_empty() {
            return Ok(0);
        }
        self.with_inbox(index, |cache| {
            let mut found = 0_u32;
            for item in &cache.waiting {
                let line = &item.line;
                if from.is_some_and(|from| from != line.account) {
                    continue;
                }
                let text = format!(
                    "{}\u{1f}{}\u{1f}{}",
                    line.payee,
                    line.memo,
                    line.number.as_deref().unwrap_or_default()
                )
                .to_lowercase();
                let candidate = Candidate {
                    text: &text,
                    accounts: &[],
                    magnitude: line.amount.minor().saturating_abs(),
                    direction: line.amount.signum(),
                    date: line.post_date,
                    state: ReconcileState::Unreconciled,
                    links: 0,
                    closing: false,
                    description: "",
                    others: 0,
                    contact: "",
                    document: None,
                    found: 0,
                };
                if filter.matches(&candidate) {
                    found += 1;
                    each(line.payee.clone());
                }
            }
            Ok(found)
        })
    }
}

/// What a rule is called in the history: its name, or its condition.
fn label(rule: &RuleRow) -> String {
    if rule.name.trim().is_empty() {
        rule.condition.clone()
    } else {
        rule.name.clone()
    }
}
