//! Securities and prices, at a terminal.

use std::fmt::Write as _;
use std::fs;
use std::path::Path;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use books_app::api::{
    Command, EditSecurity, PriceFileInput, PriceHistoryQuery, PriceHistoryView, PriceListView,
    PricePreview, PriceSourceView, SecuritiesView, SecurityInput, SecurityView, SetPrice,
};

use crate::{Failure, open, print, render_outcome, widest};

/// The details `books security` was given. Each left out keeps what the security has, or, for
/// a new one, takes a plain default.
pub(crate) struct SecurityArguments<'a> {
    pub add: Option<&'a str>,
    pub edit: Option<&'a str>,
    pub name: Option<&'a str>,
    pub exchange: Option<&'a str>,
    pub places: Option<u8>,
    pub identifier: Option<&'a str>,
    pub quote_symbol: Option<&'a str>,
    pub quote_currency: Option<&'a str>,
    pub fetch: Option<bool>,
}

pub(crate) fn securities(dir: &Path, json: bool) -> Result<(), Failure> {
    let app = open(dir)?;
    let view = app.securities_view()?;
    print(json, &view, || render_securities(&view));
    Ok(())
}

pub(crate) fn security(
    dir: &Path,
    json: bool,
    given: &SecurityArguments<'_>,
) -> Result<(), Failure> {
    let mut app = open(dir)?;
    let command = match (given.add, given.edit) {
        (Some(code), _) => Command::CreateSecurity(SecurityInput {
            code: code.to_owned(),
            name: given.name.unwrap_or(code).to_owned(),
            exchange: given.exchange.unwrap_or_default().to_owned(),
            // Most holdings today can be a part of a share or unit.
            places: given.places.unwrap_or(4),
            identifier: given.identifier.unwrap_or_default().to_owned(),
            quote_symbol: given.quote_symbol.unwrap_or_default().to_owned(),
            quote_currency: given.quote_currency.map(str::to_owned),
            fetch: given.fetch.unwrap_or(false),
        }),
        (None, Some(reference)) => {
            let listed = app.securities_view()?;
            let existing = find(&listed, reference)?;
            Command::EditSecurity(EditSecurity {
                id: existing.commodity.id.clone(),
                security: SecurityInput {
                    code: existing.commodity.code.clone(),
                    name: given
                        .name
                        .map_or_else(|| existing.commodity.name.clone(), str::to_owned),
                    exchange: given
                        .exchange
                        .map_or_else(|| existing.exchange.clone(), str::to_owned),
                    places: given.places.unwrap_or(existing.commodity.scale),
                    identifier: given
                        .identifier
                        .map_or_else(|| existing.identifier.clone(), str::to_owned),
                    quote_symbol: given
                        .quote_symbol
                        .map_or_else(|| existing.quote_symbol.clone(), str::to_owned),
                    quote_currency: given.quote_currency.map(str::to_owned),
                    fetch: given.fetch.unwrap_or(existing.fetch),
                },
            })
        }
        (None, None) => return Err(Failure::usage("give --add SYMBOL or --edit SYMBOL")),
    };
    let outcome = app.dispatch(command)?;
    print(json, &outcome, || render_outcome(&outcome));
    Ok(())
}

pub(crate) fn prices(
    dir: &Path,
    json: bool,
    commodity: Option<&str>,
    currency: Option<&str>,
    from: Option<&str>,
    to: Option<&str>,
) -> Result<(), Failure> {
    let app = open(dir)?;
    match commodity {
        None => {
            let view = app.price_list_view()?;
            print(json, &view, || render_price_list(&view));
        }
        Some(commodity) => {
            let view = app.price_history_view(&PriceHistoryQuery {
                commodity: commodity.to_owned(),
                currency: currency.map(str::to_owned),
                from: from.map(str::to_owned),
                to: to.map(str::to_owned),
            })?;
            print(json, &view, || render_price_history(&view));
        }
    }
    Ok(())
}

pub(crate) fn price(
    dir: &Path,
    json: bool,
    commodity: &str,
    date: &str,
    price: &str,
    currency: Option<&str>,
) -> Result<(), Failure> {
    let mut app = open(dir)?;
    let outcome = app.dispatch(Command::SetPrice(SetPrice {
        commodity: commodity.to_owned(),
        currency: currency.map(str::to_owned),
        date: date.to_owned(),
        price: price.to_owned(),
        replaces: None,
    }))?;
    print(json, &outcome, || render_outcome(&outcome));
    Ok(())
}

pub(crate) fn import_prices(
    dir: &Path,
    json: bool,
    file: &Path,
    security: Option<&str>,
    currency: Option<&str>,
    preview_only: bool,
) -> Result<(), Failure> {
    let mut app = open(dir)?;
    let bytes = fs::read(file).map_err(Failure::io(file.display().to_string()))?;
    let input = PriceFileInput {
        file_name: file
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default(),
        content: STANDARD.encode(bytes),
        layout: None,
        commodity: security.map(str::to_owned),
        currency: currency.map(str::to_owned),
        usual_date_order: None,
    };
    let preview = app.preview_prices(&input)?;
    if preview_only {
        print(json, &preview, || render_price_preview(&preview));
        return Ok(());
    }
    let outcome = app.dispatch(Command::ImportPrices(Box::new(input)))?;
    print(json, &outcome, || {
        let mut text = render_outcome(&outcome);
        text.push_str(&render_problems(&preview));
        text
    });
    Ok(())
}

/// A security by its id, its symbol, or `EXCHANGE:SYMBOL`, whatever the case.
fn find<'a>(view: &'a SecuritiesView, reference: &str) -> Result<&'a SecurityView, Failure> {
    let wanted = reference.trim().to_lowercase();
    let named = |security: &&SecurityView| {
        security.commodity.id == reference.trim()
            || security.commodity.code.to_lowercase() == wanted
            || format!("{}:{}", security.exchange, security.commodity.code).to_lowercase() == wanted
    };
    let found: Vec<&SecurityView> = view.securities.iter().filter(named).collect();
    match found.as_slice() {
        [only] => Ok(only),
        [] => Err(Failure::usage(&format!(
            "there is no security `{reference}`"
        ))),
        _ => Err(Failure::usage(&format!(
            "`{reference}` is listed on more than one exchange: give EXCHANGE:{reference}"
        ))),
    }
}

fn source(source: PriceSourceView) -> &'static str {
    match source {
        PriceSourceView::Typed => "typed",
        PriceSourceView::File => "from a file",
        PriceSourceView::Ecb => "European Central Bank",
        PriceSourceView::Eodhd => "EODHD",
        PriceSourceView::GnuCash => "from GnuCash",
    }
}

fn render_securities(view: &SecuritiesView) -> String {
    if view.securities.is_empty() {
        return "The book has no securities yet.\n".to_owned();
    }
    let mut out = String::new();
    for security in &view.securities {
        let listing = if security.exchange.is_empty() {
            security.commodity.code.clone()
        } else {
            format!("{}:{}", security.exchange, security.commodity.code)
        };
        let _ = writeln!(out, "{listing}  {}", security.commodity.name);
        if !security.identifier.is_empty() {
            let _ = writeln!(out, "  Known as      {}", security.identifier);
        }
        let _ = writeln!(
            out,
            "  Places        {} ({} prices{})",
            security.commodity.scale,
            security.prices,
            if security.fetch { ", fetched" } else { "" }
        );
        match &security.latest {
            Some(latest) => {
                let _ = writeln!(
                    out,
                    "  Latest price  {} {} on {}, {}",
                    latest.price,
                    latest.currency.code,
                    latest.date,
                    source(latest.source)
                );
            }
            None => out.push_str("  Latest price  none yet\n"),
        }
        for account in &security.accounts {
            let _ = writeln!(out, "  Held in       {}", account.path);
        }
    }
    out
}

fn render_price_list(view: &PriceListView) -> String {
    if view.entries.is_empty() {
        return "The book holds nothing to price besides its own currency.\n".to_owned();
    }
    let names: Vec<String> = view
        .entries
        .iter()
        .map(|entry| {
            if entry.exchange.is_empty() {
                entry.commodity.code.clone()
            } else {
                format!("{}:{}", entry.exchange, entry.commodity.code)
            }
        })
        .collect();
    let width = widest(names.iter().map(String::as_str));
    let mut out = String::new();
    for (entry, name) in view.entries.iter().zip(&names) {
        let latest = match &entry.latest {
            Some(latest) => format!(
                "{} {} on {}, {} ({} in all)",
                latest.price,
                latest.currency.code,
                latest.date,
                source(latest.source),
                entry.count
            ),
            None => "no price yet".to_owned(),
        };
        let _ = writeln!(out, "{name:<width$}  {latest}");
    }
    out
}

fn render_price_history(view: &PriceHistoryView) -> String {
    let mut out = format!("{} ({})\n", view.commodity.code, view.commodity.name);
    if view.prices.is_empty() {
        out.push_str("No prices.\n");
        return out;
    }
    let width = widest(view.prices.iter().map(|price| price.price.as_str()));
    for price in &view.prices {
        let _ = writeln!(
            out,
            "  {}  {:>width$} {}  {}{}",
            price.date,
            price.price,
            price.currency.code,
            source(price.source),
            if price.exact { "" } else { " (rounded)" }
        );
    }
    out
}

fn render_price_preview(preview: &PricePreview) -> String {
    let mut out = if preview.complete {
        format!("The file gives {} price(s).\n", preview.count)
    } else {
        "The file's dates and prices could not be found.\n".to_owned()
    };
    for line in &preview.prices {
        let _ = writeln!(
            out,
            "  line {:>5}  {}  {} {} {}",
            line.line, line.date, line.commodity.code, line.price, line.currency.code
        );
    }
    if preview.count as usize > preview.prices.len() {
        let _ = writeln!(
            out,
            "  and {} more",
            preview.count as usize - preview.prices.len()
        );
    }
    out.push_str(&render_problems(preview));
    out
}

fn render_problems(preview: &PricePreview) -> String {
    let mut out = String::new();
    if preview.problems.is_empty() {
        return out;
    }
    let _ = writeln!(out, "{} line(s) left out:", preview.problems.len());
    for problem in &preview.problems {
        let why = match problem.code.as_str() {
            "prices.line_date" => "no date that can be read",
            "prices.line_price" => "no price above nought that can be read",
            "prices.line_commodity" => "no security or currency in the book by that name",
            "prices.line_currency" => "not a currency",
            "prices.line_same" => "priced in itself",
            "prices.no_commodity" => "the file does not say what it prices: give --security",
            other => other,
        };
        let shown = if problem.text.is_empty() {
            String::new()
        } else {
            format!(" (`{}`)", problem.text)
        };
        let _ = writeln!(out, "  line {:>5}  {why}{shown}", problem.line);
    }
    out
}

/// Whether a value given on the command line means yes.
pub(crate) fn yes(text: &str) -> Result<bool, String> {
    match text.trim().to_lowercase().as_str() {
        "yes" | "y" | "true" | "1" | "on" => Ok(true),
        "no" | "n" | "false" | "0" | "off" => Ok(false),
        other => Err(format!("`{other}` is neither yes nor no")),
    }
}

/// How a way of working out cost reads in a sentence.
pub(crate) fn describe_method(method: books_app::api::CostBasis) -> &'static str {
    use books_app::api::CostBasis;
    match method {
        CostBasis::Fifo => "first in, first out",
        CostBasis::Lifo => "last in, first out",
        CostBasis::Average => "at the average cost",
        CostBasis::Chosen => "from the lots chosen",
    }
}

pub(crate) fn describe_tax_rules(rules: books_app::api::TaxRules) -> &'static str {
    use books_app::api::TaxRules;
    match rules {
        TaxRules::None => "none",
        TaxRules::Us => "the United States'",
    }
}
