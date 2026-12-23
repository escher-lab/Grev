//! Making a new book from a GnuCash file.

use std::collections::HashSet;
use std::path::Path;

use books_domain::{Amount, BookId, TransactionId};
use books_import::ImportPlan;
use books_store::{
    AccountInvesting, BudgetAmountRow, BudgetLineRow, BudgetRow, LotChoiceRow, PriceRow,
    ScheduleEntry, ScheduleRow, ScheduleSplitRow, Store, StoreError, TradeRow,
};

use crate::api::{ImportNote, ImportReport};
use crate::app::{App, commands, remove_half_made_book};
use crate::business::{series_rows, write_documents, write_records};
use crate::environment::{Environment, Identity, SystemEnvironment};
use crate::error::AppError;

impl App {
    /// Creates a book in `dir` from the GnuCash file `file`, and opens it.
    ///
    /// The whole book is written as one change set, so it is one entry in the history.
    /// Once written, every account's balance is checked against the file; if any differs,
    /// the import is abandoned and nothing is left behind. The GnuCash file is only read.
    pub fn import_gnucash(
        dir: &Path,
        file: &Path,
        identity: Identity,
    ) -> Result<(App, ImportReport), AppError> {
        Self::import_gnucash_with(dir, file, identity, Box::new(SystemEnvironment))
    }

    pub fn import_gnucash_with(
        dir: &Path,
        file: &Path,
        identity: Identity,
        environment: Box<dyn Environment>,
    ) -> Result<(App, ImportReport), AppError> {
        let book = books_import::gnucash::read(file, &environment.time_zone())?;
        let name = file
            .file_stem()
            .map(|stem| stem.to_string_lossy().trim().to_owned())
            .filter(|stem| !stem.is_empty())
            .unwrap_or_else(|| "Imported book".to_owned());
        let plan = {
            let now = environment.now().to_zoned_datetime(environment.time_zone());
            let mut new_id = || environment.new_uuid();
            books_import::plan(&book, &name, &now, &mut new_id)?
        };

        let mut app = App::assemble(Store::create(dir)?, identity, environment);
        match app.write_import(&plan, file) {
            Ok(report) => Ok((app, report)),
            Err(error) => {
                drop(app);
                remove_half_made_book(dir);
                Err(error)
            }
        }
    }

    fn write_import(&mut self, plan: &ImportPlan, file: &Path) -> Result<ImportReport, AppError> {
        let source = file
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        let book_id = BookId::from_uuid(self.environment.new_uuid());
        let business = &plan.business;
        let series = series_rows(business, || self.environment.new_uuid());
        let new = self.change(commands::BOOK_IMPORT, &source);
        let created_at = new.stamp.at;
        self.store.write(&new, |writer| {
            for commodity in &plan.commodities {
                writer.insert_commodity(commodity)?;
            }
            writer.insert_book(book_id, &plan.book_name, plan.base_currency, created_at)?;
            for (account, position) in &plan.accounts {
                writer.insert_account(account, *position)?;
            }
            for price in &plan.prices {
                writer.insert_price(&PriceRow {
                    id: price.id,
                    commodity: price.commodity,
                    currency: price.currency,
                    date: price.date,
                    price: price.price,
                    source: price.source,
                })?;
            }
            write_records(writer, business, &series)?;
            let closing: HashSet<TransactionId> = plan.closing.iter().copied().collect();
            for (transaction, entered_at) in &plan.transactions {
                writer.insert_transaction_marked(
                    transaction,
                    *entered_at,
                    closing.contains(&transaction.id),
                    business.parties.get(&transaction.id).copied(),
                )?;
            }
            for mark in &plan.marks {
                writer.put_trade(&TradeRow {
                    id: mark.txn,
                    kind: mark.kind.to_owned(),
                    details: mark.details.clone(),
                })?;
            }
            for choice in &plan.lot_choices {
                writer.insert_lot_choice(&LotChoiceRow {
                    id: choice.id,
                    txn: choice.txn,
                    split: choice.split,
                    lot_split: choice.lot_split,
                    quantity: choice.quantity,
                })?;
            }
            for setting in &plan.investing {
                writer.set_account_investing(
                    setting.account,
                    &AccountInvesting {
                        cost_basis: setting.cost_basis.map(str::to_owned),
                        tax: "taxable".to_owned(),
                        role: setting.role.to_owned(),
                    },
                )?;
            }
            for schedule in &plan.schedules {
                writer.insert_schedule(&ScheduleRow {
                    id: schedule.id,
                    description: schedule.description.clone(),
                    number: schedule.number.clone(),
                    notes: schedule.notes.clone(),
                    currency: schedule.currency,
                    recurrence: schedule.recurrence,
                    done: schedule.done,
                    entry: if schedule.automatic {
                        ScheduleEntry::Automatic
                    } else {
                        ScheduleEntry::Ask
                    },
                    days_ahead: schedule.days_ahead,
                    enabled: schedule.enabled,
                    splits: schedule
                        .splits
                        .iter()
                        .map(|split| ScheduleSplitRow {
                            id: split.id,
                            account: split.account,
                            amount: split.amount,
                            memo: split.memo.clone(),
                        })
                        .collect(),
                })?;
            }
            for budget in &plan.budgets {
                writer.insert_budget(&BudgetRow {
                    id: budget.id,
                    name: budget.name.clone(),
                    notes: budget.notes.clone(),
                    periods: budget.periods,
                    lines: budget
                        .lines
                        .iter()
                        .map(|line| BudgetLineRow {
                            id: line.id,
                            account: line.account,
                            amounts: line
                                .amounts
                                .iter()
                                .map(|amount| BudgetAmountRow {
                                    id: amount.id,
                                    period: amount.period,
                                    amount: amount.amount,
                                })
                                .collect(),
                        })
                        .collect(),
                })?;
            }
            write_documents(writer, business)?;
            Ok::<_, StoreError>(())
        })?;

        // The plan worked out every account's balance from the file. The book, as now
        // written, must hold exactly those.
        let accounts = self.store.read().accounts()?;
        for row in &accounts {
            let expected = plan
                .expected_balances
                .get(&row.account.id)
                .copied()
                .unwrap_or(0);
            if row.balance.minor() != expected {
                return Err(AppError::ImportMismatch {
                    account: row.account.name.clone(),
                });
            }
        }

        let report = &plan.report;
        let mut notes: Vec<ImportNote> = report
            .notes
            .iter()
            .map(|note| ImportNote {
                code: note.code.to_owned(),
                count: count(note.count),
                detail: note.detail.clone(),
            })
            .collect();
        for (code, differ) in [
            ("import.gains_differ", self.gains_that_differ()?),
            (
                "import.lots_differ",
                self.open_amounts_that_differ(business)?,
            ),
        ] {
            if !differ.is_empty() {
                notes.push(ImportNote {
                    code: code.to_owned(),
                    count: count(differ.len() as u64),
                    detail: differ[..differ.len().min(3)].join("; "),
                });
            }
        }
        notes.sort_by(|a, b| a.code.cmp(&b.code));
        Ok(ImportReport {
            source,
            format: report.format.as_str().to_owned(),
            commodities: count(report.commodities),
            accounts: count(report.accounts),
            transactions: count(report.transactions),
            splits: count(report.splits),
            schedules: count(report.schedules),
            budgets: count(report.budgets),
            prices: count(report.prices),
            lots: count(report.lots),
            contacts: count(report.contacts),
            invoices: count(report.invoices),
            balances_checked: count(accounts.len() as u64),
            notes,
        })
    }

    /// The sales whose gain GnuCash posted differs from the gain the lots work out, each in
    /// words: what it was, when, and both figures. A gain posted on its own counts for the sale
    /// it was joined to, and one posted inside a sale for that sale.
    fn gains_that_differ(&self) -> Result<Vec<String>, AppError> {
        let worked = self.worked_out()?;
        let read = self.store.read();
        let mut differ = Vec::new();
        for differs in self.gains_differing(&worked)? {
            let scale = read
                .commodity(differs.currency)?
                .map_or(books_domain::Scale::ZERO, |found| found.scale);
            differ.push(format!(
                "{} on {}: posted {}, worked out {}",
                differs.description,
                differs.date,
                Amount::from_minor(differs.posted).to_decimal(scale),
                Amount::from_minor(differs.worked).to_decimal(scale),
            ));
        }
        Ok(differ)
    }
}

fn count(value: u64) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}
