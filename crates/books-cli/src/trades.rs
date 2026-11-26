//! Trades, lots, holdings and how cost is worked out, at a terminal.

use std::fmt::Write as _;
use std::path::Path;

use books_app::api::{
    AccountInvestingInput, AccountRole, AccountTax, Command, CommodityKind, CostBasis,
    HoldingsView, InvestmentSettingsInput, InvestmentSettingsView, LotChoiceInput, LotProblemView,
    LotsQuery, LotsView, MarkKind, MarkTrade, RegisterView, TaxRules, Term, TradeInput, TradeKind,
    TradePreviewQuery, TradePreviewView,
};

use crate::invest::{describe_method, describe_tax_rules};
use crate::{Failure, open, print, render_outcome, widest};

/// What `books trade` was given.
pub(crate) struct TradeArguments<'a> {
    pub kind: TradeKind,
    pub account: &'a str,
    pub date: Option<&'a str>,
    pub shares: Option<&'a str>,
    pub price: Option<&'a str>,
    pub total: Option<&'a str>,
    pub fees: Option<&'a str>,
    pub cash: Option<&'a str>,
    pub income: Option<&'a str>,
    pub withheld: Option<&'a str>,
    pub withheld_account: Option<&'a str>,
    pub to_account: Option<&'a str>,
    pub acquired: Option<&'a str>,
    pub ratio: Option<&'a str>,
    pub cost_share: Option<&'a str>,
    pub lots: &'a [String],
    pub description: Option<&'a str>,
    pub memo: Option<&'a str>,
    pub preview: bool,
}

pub(crate) fn trade(dir: &Path, json: bool, given: &TradeArguments<'_>) -> Result<(), Failure> {
    let mut app = open(dir)?;
    let lots = given
        .lots
        .iter()
        .map(|text| {
            let (lot, shares) = text
                .split_once('=')
                .ok_or_else(|| Failure::usage("give each lot as LOT=SHARES"))?;
            Ok(LotChoiceInput {
                lot: lot.trim().to_owned(),
                shares: shares.trim().to_owned(),
            })
        })
        .collect::<Result<Vec<_>, Failure>>()?;
    let owned = |text: Option<&str>| text.map(str::to_owned);
    let (ratio_new, ratio_old) = split_ratio(given.ratio)?;
    let input = TradeInput {
        kind: given.kind,
        date: given.date.map_or_else(
            || jiff::ZonedDateTime::now().date().to_string(),
            str::to_owned,
        ),
        account: given.account.to_owned(),
        shares: owned(given.shares),
        price: owned(given.price),
        total: owned(given.total),
        fees: owned(given.fees),
        cash: owned(given.cash),
        income: owned(given.income),
        withheld: owned(given.withheld),
        withheld_account: owned(given.withheld_account),
        to_account: owned(given.to_account),
        acquired: owned(given.acquired),
        ratio_new,
        ratio_old,
        cost_share: owned(given.cost_share),
        lots,
        description: owned(given.description),
        memo: owned(given.memo),
    };
    let preview = app.trade_preview(&TradePreviewQuery {
        trade: input.clone(),
        editing: None,
    })?;
    if given.preview {
        print(json, &preview, || render_preview(&preview));
        return Ok(());
    }
    let outcome = app.dispatch(Command::EnterTrade(Box::new(input)))?;
    print(json, &outcome, || {
        let mut text = render_outcome(&outcome);
        text.push_str(&render_sale(&preview));
        text
    });
    Ok(())
}

pub(crate) fn mark(
    dir: &Path,
    json: bool,
    transaction: &str,
    kind: MarkKind,
    ratio: Option<&str>,
    cost_share: Option<&str>,
) -> Result<(), Failure> {
    let mut app = open(dir)?;
    let (ratio_new, ratio_old) = split_ratio(ratio)?;
    let outcome = app.dispatch(Command::MarkTrade(MarkTrade {
        id: transaction.to_owned(),
        kind,
        ratio_new,
        ratio_old,
        cost_share: cost_share.map(str::to_owned),
    }))?;
    print(json, &outcome, || render_outcome(&outcome));
    Ok(())
}

/// A ratio given as NEW:OLD, in its two parts.
fn split_ratio(text: Option<&str>) -> Result<(Option<String>, Option<String>), Failure> {
    match text {
        None => Ok((None, None)),
        Some(text) => {
            let (new, old) = text
                .split_once(':')
                .ok_or_else(|| Failure::usage("give a ratio as NEW:OLD, such as 2:1"))?;
            Ok((Some(new.trim().to_owned()), Some(old.trim().to_owned())))
        }
    }
}

pub(crate) fn lots(dir: &Path, json: bool, account: Option<&str>) -> Result<(), Failure> {
    let app = open(dir)?;
    let view = app.lots_view(&LotsQuery {
        account: account.map(str::to_owned),
    })?;
    print(json, &view, || render_lots(&view));
    Ok(())
}

pub(crate) fn holdings(dir: &Path, json: bool) -> Result<(), Failure> {
    let app = open(dir)?;
    let view = app.holdings_view()?;
    print(json, &view, || render_holdings(&view));
    Ok(())
}

/// What `books investing` was given. With nothing to change, it shows the settings.
pub(crate) struct InvestingArguments<'a> {
    pub account: Option<&'a str>,
    pub cost_basis: Option<&'a str>,
    pub tax_rules: Option<&'a str>,
    pub tax: Option<&'a str>,
    pub role: Option<&'a str>,
}

pub(crate) fn investing(
    dir: &Path,
    json: bool,
    given: &InvestingArguments<'_>,
) -> Result<(), Failure> {
    let mut app = open(dir)?;
    let view = app.investment_settings_view()?;
    let command = match given.account {
        None if given.cost_basis.is_none() && given.tax_rules.is_none() => {
            if given.tax.is_some() || given.role.is_some() {
                return Err(Failure::usage(
                    "--tax and --role belong to an account: give --account too",
                ));
            }
            print(json, &view, || render_settings(&view));
            return Ok(());
        }
        None => {
            if given.tax.is_some() || given.role.is_some() {
                return Err(Failure::usage(
                    "--tax and --role belong to an account: give --account too",
                ));
            }
            Command::SetInvestmentSettings(InvestmentSettingsInput {
                cost_basis: match given.cost_basis {
                    Some(text) => method(text)?
                        .ok_or_else(|| Failure::usage("the book's own method cannot be `book`"))?,
                    None => view.cost_basis,
                },
                tax_rules: match given.tax_rules {
                    Some(text) => tax_rules(text)?,
                    None => view.tax_rules,
                },
                accounts: Vec::new(),
            })
        }
        Some(reference) => {
            if given.tax_rules.is_some() {
                return Err(Failure::usage(
                    "--tax-rules belong to the book: leave out --account",
                ));
            }
            // What is not given stays as the account has it.
            let current = app
                .accounts_view()?
                .accounts
                .into_iter()
                .find(|account| {
                    account.id == reference.trim()
                        || account.path.eq_ignore_ascii_case(reference.trim())
                })
                .and_then(|account| {
                    view.accounts
                        .iter()
                        .find(|setting| setting.account.id == account.id)
                        .cloned()
                });
            Command::SetAccountInvesting(AccountInvestingInput {
                account: reference.to_owned(),
                cost_basis: match given.cost_basis {
                    Some(text) => method(text)?,
                    None => current.as_ref().and_then(|setting| setting.cost_basis),
                },
                tax: match given.tax {
                    Some(text) => tax(text)?,
                    None => current
                        .as_ref()
                        .map_or(AccountTax::Taxable, |setting| setting.tax),
                },
                role: match given.role {
                    Some(text) => role(text)?,
                    None => current
                        .as_ref()
                        .map_or(AccountRole::None, |setting| setting.role),
                },
            })
        }
    };
    let outcome = app.dispatch(command)?;
    print(json, &outcome, || render_outcome(&outcome));
    Ok(())
}

/// A way of working out cost by its name; `book` takes the book's.
fn method(text: &str) -> Result<Option<CostBasis>, Failure> {
    Ok(Some(match text.trim().to_lowercase().as_str() {
        "fifo" => CostBasis::Fifo,
        "lifo" => CostBasis::Lifo,
        "average" => CostBasis::Average,
        "chosen" => CostBasis::Chosen,
        "book" => return Ok(None),
        other => {
            return Err(Failure::usage(&format!(
                "`{other}` is not fifo, lifo, average, chosen or book"
            )));
        }
    }))
}

fn tax_rules(text: &str) -> Result<TaxRules, Failure> {
    match text.trim().to_lowercase().as_str() {
        "none" => Ok(TaxRules::None),
        "us" => Ok(TaxRules::Us),
        other => Err(Failure::usage(&format!("`{other}` is not none or us"))),
    }
}

fn tax(text: &str) -> Result<AccountTax, Failure> {
    match text.trim().to_lowercase().as_str() {
        "taxable" => Ok(AccountTax::Taxable),
        "deferred" => Ok(AccountTax::Deferred),
        "exempt" => Ok(AccountTax::Exempt),
        other => Err(Failure::usage(&format!(
            "`{other}` is not taxable, deferred or exempt"
        ))),
    }
}

fn role(text: &str) -> Result<AccountRole, Failure> {
    match text.trim().to_lowercase().as_str() {
        "gains" => Ok(AccountRole::Gains),
        "none" => Ok(AccountRole::None),
        other => Err(Failure::usage(&format!("`{other}` is not gains or none"))),
    }
}

fn render_preview(preview: &TradePreviewView) -> String {
    let mut out = format!("{}, in {}\n", preview.description, preview.currency.code);
    let width = widest(
        preview
            .splits
            .iter()
            .map(|split| split.account.path.as_str()),
    );
    for split in &preview.splits {
        let shares = split
            .shares
            .as_ref()
            .map(|shares| format!("{shares} shares"))
            .unwrap_or_default();
        let _ = writeln!(
            out,
            "  {:<width$}  {shares:>18}  {:>14}",
            split.account.path, split.amount
        );
    }
    let _ = writeln!(
        out,
        "Shares held: {} before, {} after. Cost is worked out {}.",
        preview.held_before,
        preview.held_after,
        describe_method(preview.method)
    );
    out.push_str(&render_sale(preview));
    for warning in &preview.warnings {
        let _ = writeln!(out, "Warning: {}", describe_warning(warning));
    }
    out
}

/// The lots a sale or move takes from, and what the sale gains.
fn render_sale(preview: &TradePreviewView) -> String {
    let mut out = String::new();
    for part in &preview.parts {
        let from = match (&part.lot, &part.acquired) {
            (Some(lot), Some(acquired)) => format!("lot {lot}, bought {acquired}"),
            _ => "no lot: more than was held".to_owned(),
        };
        let _ = write!(
            out,
            "  {} shares from {from}, cost {}",
            part.shares, part.cost
        );
        if let Some(proceeds) = &part.proceeds {
            let _ = write!(out, ", bringing {proceeds}");
        }
        if let Some(gain) = &part.gain {
            let _ = write!(out, ", gain {gain}");
        }
        out.push('\n');
    }
    let into = preview
        .into
        .as_ref()
        .map_or("", |security| security.code.as_str());
    for lot in &preview.carried {
        let _ = writeln!(
            out,
            "  {} {into} shares into lot {}, bought {}, cost {}",
            lot.shares,
            lot.lot.as_deref().unwrap_or(""),
            lot.acquired.as_deref().unwrap_or(""),
            lot.cost
        );
    }
    if let Some(proceeds) = &preview.proceeds {
        let _ = write!(out, "Proceeds {proceeds} {}", preview.currency.code);
        if let (Some(cost), Some(gain)) = (&preview.cost, &preview.gain) {
            let _ = write!(out, ", cost {cost}, gain {gain}");
        }
        out.push_str(".\n");
    }
    out
}

fn describe_warning(code: &str) -> &str {
    match code {
        "trade.more_than_held" => "it gives up more shares than the account holds then",
        "trade.choices_unmet" => "a lot chosen is not held then, or holds fewer shares",
        "trade.lots_too_many" => "the lots chosen come to more shares than are being sold",
        "trade.currencies" => "the shares cost another currency, so the gain needs a rate",
        "trade.later_short" => "a later sale would then give up more shares than are held",
        "trade.wash_sale" => "a loss and a purchase within 30 days of it may make a wash sale",
        other => other,
    }
}

fn describe_problem(problem: &LotProblemView) -> String {
    let account = problem
        .account
        .as_ref()
        .map(|account| account.path.as_str())
        .unwrap_or("more than one account");
    let what = match problem.code.as_str() {
        "lots.short" => format!(
            "gave up {} more shares than it held",
            problem.shares.as_deref().unwrap_or("some")
        ),
        "lots.choice_unmet" => "chose a lot it did not hold, or more of it than was left".into(),
        "lots.currencies" => "sold shares bought in another currency".into(),
        "lots.gains_unshared" => "posted a gain while selling from several accounts".into(),
        "lots.negative_cost" => "brought shares in at a value below nought".into(),
        "lots.cost_without_shares" => "added cost while holding no shares".into(),
        other => other.to_owned(),
    };
    format!("{account}: transaction {} {what}", problem.transaction)
}

fn render_lots(view: &LotsView) -> String {
    if view.lots.is_empty() && view.sales.is_empty() {
        return "No lots: nothing has been bought.\n".to_owned();
    }
    let mut out = String::new();
    let mut account = "";
    // Each account's lots together, in the order they came into it.
    let mut ordered: Vec<_> = view.lots.iter().collect();
    ordered.sort_by(|a, b| a.account.path.cmp(&b.account.path));
    for lot in ordered {
        if lot.account.path != account {
            account = &lot.account.path;
            let _ = writeln!(out, "{account} ({})", lot.security.code);
        }
        let _ = write!(
            out,
            "  Lot {}  bought {}  {} shares for {} {}; {} left, cost {}",
            lot.id, lot.acquired, lot.shares, lot.cost, lot.currency.code, lot.left, lot.left_cost
        );
        if let Some(closed) = &lot.closed {
            let _ = write!(out, "; all gone {closed}");
        }
        out.push('\n');
    }
    if !view.sales.is_empty() {
        out.push_str("Sales:\n");
        for sale in &view.sales {
            let from = match (&sale.lot, &sale.acquired) {
                (Some(lot), Some(acquired)) => format!("lot {lot} bought {acquired}"),
                _ => "no lot".to_owned(),
            };
            // A split's cash in lieu, or a merger's cash, sells a part of a lot and no shares.
            let what = if sale.shares.trim_start_matches(['-', '0', '.']).is_empty() {
                format!("cash for part of {from}")
            } else {
                format!("{} shares from {from}", sale.shares)
            };
            let _ = write!(
                out,
                "  {}  {}  {what}: brought {} {}, cost {} {}",
                sale.date,
                sale.account.path,
                sale.proceeds,
                sale.currency.code,
                sale.cost,
                sale.cost_currency.code
            );
            if let Some(gain) = &sale.gain {
                let _ = write!(out, ", gain {gain}");
            }
            match sale.term {
                Some(Term::Short) => out.push_str(", short term"),
                Some(Term::Long) => out.push_str(", long term"),
                None => {}
            }
            out.push('\n');
            if let Some(wash) = &sale.wash {
                let _ = writeln!(
                    out,
                    "    Possibly a wash sale: {} of the shares bought again within 30 days; {} of the loss may not be allowed. Nothing is adjusted.",
                    wash.replaced, wash.disallowed
                );
            }
        }
    }
    if !view.problems.is_empty() {
        out.push_str("What the lots could not follow:\n");
        for problem in &view.problems {
            let _ = writeln!(out, "  {}", describe_problem(problem));
        }
    }
    out
}

fn render_holdings(view: &HoldingsView) -> String {
    if view.holdings.is_empty() {
        return "No account holds a security.\n".to_owned();
    }
    let width = widest(
        view.holdings
            .iter()
            .map(|holding| holding.account.path.as_str()),
    );
    let mut out = String::new();
    for holding in &view.holdings {
        let money = |figure: &Option<String>| figure.clone().unwrap_or_else(|| "-".to_owned());
        let price = holding
            .price
            .as_ref()
            .map(|price| format!("{} {} on {}", price.price, price.currency.code, price.date))
            .unwrap_or_else(|| "no price".to_owned());
        let _ = writeln!(
            out,
            "{:<width$}  {:<8} {:>14} shares  cost {:>12}  value {:>12}  gain {:>12}  ({price}; {} lot(s), {})",
            holding.account.path,
            holding.security.code,
            holding.shares,
            money(&holding.cost),
            money(&holding.value),
            money(&holding.gain),
            holding.lots,
            describe_method(holding.method)
        );
    }
    if !view.problems.is_empty() {
        out.push_str("What the lots could not follow:\n");
        for problem in &view.problems {
            let _ = writeln!(out, "  {}", describe_problem(problem));
        }
    }
    out
}

fn render_settings(view: &InvestmentSettingsView) -> String {
    let mut out = format!(
        "Cost is worked out {}. Tax rules: {}.\n",
        describe_method(view.cost_basis),
        describe_tax_rules(view.tax_rules)
    );
    if view.accounts.is_empty() {
        return out;
    }
    let width = widest(
        view.accounts
            .iter()
            .map(|account| account.account.path.as_str()),
    );
    for account in &view.accounts {
        let mut said = Vec::new();
        if account.account.commodity.kind != CommodityKind::Currency {
            said.push(match account.cost_basis {
                Some(method) => format!("cost worked out {}", describe_method(method)),
                None => "cost worked out as the book does".to_owned(),
            });
        }
        said.push(
            match account.tax {
                AccountTax::Taxable => "taxed",
                AccountTax::Deferred => "taxed later",
                AccountTax::Exempt => "never taxed",
            }
            .to_owned(),
        );
        if account.role == AccountRole::Gains {
            said.push("receives realized gains".to_owned());
        }
        let _ = writeln!(
            out,
            "  {:<width$}  {}",
            account.account.path,
            said.join(", ")
        );
    }
    out
}

/// The register of an account holding a security: each trade's kind, shares, price and value,
/// and the shares held after it.
pub(crate) fn render_security_register(view: &RegisterView) -> String {
    let code = &view.account.commodity.code;
    let mut out = format!(
        "{} ({})  {} of {} transactions\n\n",
        view.account.path, code, view.match_count, view.total_count
    );
    let rows: Vec<[String; 7]> = view
        .rows
        .iter()
        .map(|row| {
            let value = match (&row.value, &row.value_currency) {
                (Some(value), Some(currency)) => format!("{value} {}", currency.code),
                _ => String::new(),
            };
            [
                row.date.clone(),
                row.trade.map(trade_word).unwrap_or_default().to_owned(),
                row.description.clone(),
                row.amount.clone(),
                row.price.clone().unwrap_or_default(),
                value,
                row.balance.clone(),
            ]
        })
        .collect();
    let titles = [
        "Date",
        "Trade",
        "Description",
        "Shares",
        "Price",
        "Value",
        "Held",
    ];
    let widths: Vec<usize> = (0..titles.len())
        .map(|column| {
            widest(
                rows.iter()
                    .map(|row| row[column].as_str())
                    .chain([titles[column]]),
            )
        })
        .collect();
    let line = |cells: [&str; 7]| {
        let mut text = String::new();
        for (column, cell) in cells.iter().enumerate() {
            let width = widths[column];
            if column >= 3 {
                let _ = write!(text, "  {cell:>width$}");
            } else if column == 0 {
                let _ = write!(text, "{cell:<width$}");
            } else {
                let _ = write!(text, "  {cell:<width$}");
            }
        }
        text.trim_end().to_owned()
    };
    let _ = writeln!(out, "{}", line(titles));
    for row in &rows {
        let cells: [&str; 7] = std::array::from_fn(|column| row[column].as_str());
        let _ = writeln!(out, "{}", line(cells));
    }
    let _ = writeln!(out, "\nHeld {} {code}", view.balance);
    out
}

fn trade_word(kind: TradeKind) -> &'static str {
    match kind {
        TradeKind::Buy => "Buy",
        TradeKind::Sell => "Sell",
        TradeKind::Dividend => "Dividend",
        TradeKind::Reinvest => "Reinvested",
        TradeKind::ReturnOfCapital => "Capital back",
        TradeKind::Opening => "Opening",
        TradeKind::Move => "Move",
        TradeKind::Split => "Split",
        TradeKind::Merger => "Merger",
        TradeKind::SpinOff => "Spin-off",
    }
}
