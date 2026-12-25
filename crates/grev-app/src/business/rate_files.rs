//! Tax rates from a file, such as a state's published table of its local rates.
//!
//! Each line gives a rate's code and value, and perhaps its name and the day it takes effect.
//! A code the book has no rate for becomes a new rate; a code it has gains a value from that
//! day, or changes the value it had from that day. Lines that would change nothing are shown
//! as such and left out. Codes that add the new rates up are made by hand, as any code is.

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use grev_domain::{AccountKind, Date, Rate, TaxRateId, TaxRateValueId};
use grev_import::tax_rates::{self as rate_file, TaxRateFile, TaxRateLayout, Written};
use grev_store::{TaxRateRow, TaxRateValueRow};

use crate::accounts::AccountIndex;
use crate::actions::parse_date;
use crate::api::{
    CommandResult, Counted, PriceFileProblem, RateWritten, TaxRateChange, TaxRateFileInput,
    TaxRateLayoutView, TaxRatePreview, TaxRatePreviewLine,
};
use crate::app::{App, Done, commands};
use crate::business::NewAccounts;
use crate::error::AppError;

/// How many lines the preview lists.
const PREVIEWED: usize = 200;

impl From<&TaxRateLayout> for TaxRateLayoutView {
    fn from(layout: &TaxRateLayout) -> Self {
        TaxRateLayoutView {
            encoding: layout.encoding.clone(),
            delimiter: layout.delimiter.to_string(),
            skip: layout.skip,
            header: layout.header,
            code: layout.code,
            name: layout.name,
            rate: layout.rate,
            written: match layout.written {
                Written::Percent => RateWritten::Percent,
                Written::Fraction => RateWritten::Fraction,
            },
            decimal: layout.decimal.into(),
            from: layout.from,
            date_order: layout.date_order.into(),
        }
    }
}

impl From<&TaxRateLayoutView> for TaxRateLayout {
    fn from(view: &TaxRateLayoutView) -> Self {
        TaxRateLayout {
            encoding: view.encoding.clone(),
            // Anything but one character falls back to a comma.
            delimiter: {
                let mut chars = view.delimiter.chars();
                match (chars.next(), chars.next()) {
                    (Some(only), None) => only,
                    _ => ',',
                }
            },
            skip: view.skip,
            header: view.header,
            code: view.code,
            name: view.name,
            rate: view.rate,
            written: match view.written {
                RateWritten::Percent => Written::Percent,
                RateWritten::Fraction => Written::Fraction,
            },
            decimal: view.decimal.into(),
            from: view.from,
            date_order: view.date_order.into(),
        }
    }
}

/// One line of the file, as it would come in.
struct PlannedValue {
    line: u64,
    code: String,
    name: String,
    value: Rate,
    from: Date,
    change: TaxRateChange,
}

/// What a file of rates says, and what it would bring in.
struct ReadRates {
    file: TaxRateFile,
    /// Whether every line says when its rate takes effect.
    dated: bool,
    lines: Vec<PlannedValue>,
    problems: Vec<PriceFileProblem>,
}

fn line_number(line: u64) -> u32 {
    u32::try_from(line).unwrap_or(u32::MAX)
}

impl App {
    /// What a file of tax rates holds, and what importing it would bring in.
    pub fn preview_tax_rates(&self, input: &TaxRateFileInput) -> Result<TaxRatePreview, AppError> {
        let read = self.read_rate_file(input)?;
        let lines = read
            .lines
            .iter()
            .take(PREVIEWED)
            .map(|planned| TaxRatePreviewLine {
                line: line_number(planned.line),
                code: planned.code.clone(),
                name: planned.name.clone(),
                rate: planned.value.to_percent(Rate::MAX_PERCENT_PLACES),
                from: planned.from.to_string(),
                change: planned.change,
            })
            .collect();
        Ok(TaxRatePreview {
            layout: TaxRateLayoutView::from(&read.file.layout),
            complete: read.file.complete && read.dated,
            header: read.file.header.clone(),
            rows: read.file.rows.clone(),
            columns: read.file.columns,
            lines,
            count: u32::try_from(read.lines.len()).unwrap_or(u32::MAX),
            problems: read.problems,
        })
    }

    pub(crate) fn import_tax_rates(&mut self, input: &TaxRateFileInput) -> Result<Done, AppError> {
        let read = self.read_rate_file(input)?;
        if !read.file.complete || !read.dated {
            return Err(AppError::TaxRatesUnreadable);
        }
        let changing: Vec<&PlannedValue> = read
            .lines
            .iter()
            .filter(|planned| planned.change != TaxRateChange::Same)
            .collect();
        let counted = CommandResult::TaxRatesImported(Counted {
            count: u32::try_from(changing.len()).unwrap_or(u32::MAX),
        });
        if changing.is_empty() {
            return Ok((counted, None, Vec::new()));
        }
        let store = self.store.read();
        let index = AccountIndex::load(store)?;
        let mut new_accounts = NewAccounts::default();
        let sales_account = match input.sales_account.trim() {
            "" => None,
            reference => Some(self.account_or_new(
                &index,
                reference,
                AccountKind::Liability,
                &mut new_accounts,
                &[],
            )?),
        };
        let existing = store.tax_rates()?;
        let stored_values = store.tax_rate_values(None)?;

        let mut rates: Vec<TaxRateRow> = Vec::new();
        let mut inserts: Vec<TaxRateValueRow> = Vec::new();
        let mut updates: Vec<TaxRateValueRow> = Vec::new();
        for planned in changing {
            let rate = match existing
                .iter()
                .find(|rate| rate.code.eq_ignore_ascii_case(&planned.code))
                .map(|rate| rate.id)
                .or_else(|| {
                    rates
                        .iter()
                        .find(|rate| rate.code.eq_ignore_ascii_case(&planned.code))
                        .map(|rate| rate.id)
                }) {
                Some(id) => id,
                None => {
                    let id = TaxRateId::from_uuid(self.environment.new_uuid());
                    rates.push(TaxRateRow {
                        id,
                        code: planned.code.clone(),
                        name: if planned.name.is_empty() {
                            planned.code.clone()
                        } else {
                            planned.name.clone()
                        },
                        pack: String::new(),
                        sales_account,
                        purchases_account: None,
                        active: true,
                    });
                    id
                }
            };
            match stored_values
                .iter()
                .find(|value| value.rate == rate && value.from == planned.from)
            {
                Some(old) => updates.push(TaxRateValueRow {
                    value: planned.value,
                    source: input.file_name.clone(),
                    ..old.clone()
                }),
                None => inserts.push(TaxRateValueRow {
                    id: TaxRateValueId::from_uuid(self.environment.new_uuid()),
                    rate,
                    from: planned.from,
                    value: planned.value,
                    source: input.file_name.clone(),
                }),
            }
        }
        let change = self.change(commands::TAX_IMPORT_RATES, &input.file_name);
        let committed = self.store.write(&change, |writer| {
            new_accounts.write(writer)?;
            for rate in &rates {
                writer.insert_tax_rate(rate)?;
            }
            for value in &updates {
                writer.update_tax_rate_value(value)?;
            }
            for value in &inserts {
                writer.insert_tax_rate_value(value)?;
            }
            Ok::<_, grev_store::StoreError>(())
        })?;
        Ok((counted, committed.change_set, committed.tables))
    }

    /// Reads a file of rates and works out what each line would do to the book's rates.
    fn read_rate_file(&self, input: &TaxRateFileInput) -> Result<ReadRates, AppError> {
        let bytes = STANDARD
            .decode(input.content.trim())
            .map_err(|_| AppError::FileRefused {
                code: "document.not_base64",
                file_name: input.file_name.clone(),
            })?;
        let layout = input.layout.as_ref().map(TaxRateLayout::from);
        let file = rate_file::read(
            &bytes,
            layout.as_ref(),
            input.usual_date_order.map(Into::into),
        );
        let given_from = match input.from.as_deref().map(str::trim) {
            Some(text) if !text.is_empty() => Some(parse_date(text)?),
            _ => None,
        };
        let only: Vec<String> = input
            .only
            .iter()
            .map(|code| code.trim().to_uppercase())
            .filter(|code| !code.is_empty())
            .collect();
        let read = self.store.read();
        let rates = read.tax_rates()?;
        let values = read.tax_rate_values(None)?;

        let mut problems: Vec<PriceFileProblem> = file
            .problems
            .iter()
            .map(|problem| PriceFileProblem {
                line: line_number(problem.line),
                code: problem.code.to_owned(),
                text: problem.text.clone(),
            })
            .collect();
        let mut lines: Vec<PlannedValue> = Vec::new();
        let mut dated = true;
        for line in &file.lines {
            if !only.is_empty() && !only.contains(&line.code.to_uppercase()) {
                continue;
            }
            let value = match file.layout.written {
                Written::Percent => Rate::parse_percent(&line.rate),
                Written::Fraction => Rate::parse_fraction(&line.rate),
            };
            let Ok(value) = value else {
                problems.push(PriceFileProblem {
                    line: line_number(line.line),
                    code: "tax.line_rate".to_owned(),
                    text: line.rate.clone(),
                });
                continue;
            };
            let Some(from) = line.from.or(given_from) else {
                dated = false;
                continue;
            };
            if lines
                .iter()
                .any(|other| other.code.eq_ignore_ascii_case(&line.code) && other.from == from)
            {
                problems.push(PriceFileProblem {
                    line: line_number(line.line),
                    code: "tax.line_twice".to_owned(),
                    text: line.code.clone(),
                });
                continue;
            }
            let change = match rates
                .iter()
                .find(|rate| rate.code.eq_ignore_ascii_case(&line.code))
            {
                None => TaxRateChange::New,
                Some(rate) => {
                    let same = values.iter().any(|stored| {
                        stored.rate == rate.id && stored.from == from && stored.value == value
                    });
                    if same {
                        TaxRateChange::Same
                    } else {
                        TaxRateChange::Value
                    }
                }
            };
            lines.push(PlannedValue {
                line: line.line,
                code: line.code.clone(),
                name: line.name.clone(),
                value,
                from,
                change,
            });
        }
        Ok(ReadRates {
            file,
            dated,
            lines,
            problems,
        })
    }
}
