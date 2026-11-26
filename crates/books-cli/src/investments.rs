//! The Investments screen, a security's page, and returns, at a terminal.

use std::fmt::Write as _;
use std::path::Path;

use books_app::api::{
    InvestmentAttention, InvestmentsQuery, InvestmentsView, PerformanceQuery, PerformanceView,
    PeriodReturn, PriceStatus, ReturnPeriod, SecurityPageQuery, SecurityPageView,
};

use crate::{Failure, open, print, widest};

pub(crate) fn investments(
    dir: &Path,
    json: bool,
    as_of: Option<&str>,
    show_sold: bool,
) -> Result<(), Failure> {
    let app = open(dir)?;
    let view = app.investments_view(&InvestmentsQuery {
        as_of: as_of.map(str::to_owned),
        show_sold,
    })?;
    print(json, &view, || render_investments(&view));
    Ok(())
}

pub(crate) fn security_page(
    dir: &Path,
    json: bool,
    security: &str,
    as_of: Option<&str>,
) -> Result<(), Failure> {
    let app = open(dir)?;
    let view = app.security_page_view(&SecurityPageQuery {
        security: security.to_owned(),
        as_of: as_of.map(str::to_owned),
    })?;
    print(json, &view, || render_security_page(&view));
    Ok(())
}

pub(crate) fn performance(
    dir: &Path,
    json: bool,
    account: Option<&str>,
    security: Option<&str>,
    as_of: Option<&str>,
) -> Result<(), Failure> {
    let app = open(dir)?;
    let view = app.performance_view(&PerformanceQuery {
        account: account.map(str::to_owned),
        security: security.map(str::to_owned),
        as_of: as_of.map(str::to_owned),
    })?;
    print(json, &view, || render_performance(&view));
    Ok(())
}

fn or_dash(figure: Option<&String>) -> String {
    figure.cloned().unwrap_or_else(|| "-".to_owned())
}

fn percent(figure: Option<&String>) -> String {
    figure.map_or_else(|| "-".to_owned(), |figure| format!("{figure}%"))
}

fn render_investments(view: &InvestmentsView) -> String {
    let code = &view.currency.code;
    let tiles = &view.tiles;
    let mut out = format!(
        "Investments on {}, in {code}; the financial year began {}.\n\n",
        view.as_of, view.year_began
    );
    for (label, figure) in [
        ("Value", &tiles.value),
        ("Value the day before the year began", &tiles.value_before),
        ("Cost", &tiles.cost),
        ("Gain not yet taken", &tiles.unrealized),
        ("Gains taken this year", &tiles.realized),
        ("Income this year", &tiles.income),
    ] {
        let _ = writeln!(out, "  {label:<36} {figure:>16}");
    }
    let _ = writeln!(
        out,
        "  {:<36} {:>16} time-weighted, {} your own",
        "Return this year",
        percent(tiles.time_weighted.as_ref()),
        percent(tiles.money_weighted.as_ref())
    );
    if view.groups.is_empty() {
        out.push_str("\nNo account holds a security.\n");
        return out;
    }
    let width = widest(
        view.groups
            .iter()
            .flat_map(|group| &group.rows)
            .map(|row| row.security.code.as_str()),
    )
    .max(8);
    for group in &view.groups {
        let _ = writeln!(
            out,
            "\n{}",
            group
                .account
                .as_ref()
                .map_or("At the top of the chart", |account| account.path.as_str())
        );
        if let Some(cash) = &group.cash {
            let _ = writeln!(out, "  {:<width$}  cash {cash:>14}", "Cash");
        }
        for row in &group.rows {
            let price = match &row.price {
                Some(price) => format!("{} {} on {}", price.price, price.currency.code, price.date),
                None => "no price".to_owned(),
            };
            let status = match row.price_status {
                Some(PriceStatus::Missing) => " (no price)",
                Some(PriceStatus::Old) => " (old price)",
                None => "",
            };
            let _ = writeln!(
                out,
                "  {:<width$}  {:>14} shares at {price}{status}\n  {:<width$}  value {:>14}  cost {:>14}  gain {:>14} ({})  share of the whole {}",
                row.security.code,
                row.shares,
                "",
                or_dash(row.value.as_ref()),
                or_dash(row.cost.as_ref()),
                or_dash(row.gain.as_ref()),
                percent(row.gain_percent.as_ref()),
                percent(row.share.as_ref()),
            );
        }
        if let (Some(value), Some(cost), Some(gain)) = (&group.value, &group.cost, &group.gain) {
            let _ = writeln!(
                out,
                "  {:<width$}  value {value:>14}  cost {cost:>14}  gain {gain:>14}",
                "Total"
            );
        }
    }
    let _ = writeln!(
        out,
        "\nEvery holding: value {}  cost {}  gain {} ({}), in {code}",
        view.total.value,
        view.total.cost,
        view.total.gain,
        percent(view.total.gain_percent.as_ref())
    );
    if !view.left_out.is_empty() {
        let left: Vec<String> = view
            .left_out
            .iter()
            .map(|left| {
                format!(
                    "{} holding(s) valued in {}",
                    left.accounts, left.commodity.code
                )
            })
            .collect();
        let _ = writeln!(out, "Left out of the totals: {}.", left.join(", "));
    }
    if !view.attention.is_empty() {
        out.push_str("\nNeeds attention:\n");
        for item in &view.attention {
            let _ = writeln!(out, "  {}", describe_attention(item));
        }
    }
    out
}

fn describe_attention(item: &InvestmentAttention) -> String {
    let security = item
        .security
        .as_ref()
        .map_or("", |security| security.code.as_str());
    let account = item
        .account
        .as_ref()
        .map_or("", |account| account.path.as_str());
    let date = item.date.as_deref().unwrap_or("");
    match item.code.as_str() {
        "price.missing" => format!("{security} has no price, so {account} is not valued."),
        "price.old" => format!("The latest price of {security} is from {date}."),
        "lots.short" => format!("{account} gave up more shares than it held on {date}."),
        "tax.wash_sale" => format!(
            "{} sale(s) of {security} this year may be wash sales; they are listed, not adjusted.",
            item.count
        ),
        "gains.differ" => format!(
            "The gain GnuCash posted for the sale of {security} on {date} is {}; the lots give {}.",
            or_dash(item.posted.as_ref()),
            or_dash(item.worked.as_ref())
        ),
        other => other.to_owned(),
    }
}

fn period_name(period: ReturnPeriod) -> &'static str {
    match period {
        ReturnPeriod::Year => "This year",
        ReturnPeriod::OneYear => "One year",
        ReturnPeriod::ThreeYears => "Three years",
        ReturnPeriod::FiveYears => "Five years",
        ReturnPeriod::TenYears => "Ten years",
        ReturnPeriod::All => "Since the first",
    }
}

fn render_periods(out: &mut String, periods: &[PeriodReturn]) {
    if periods.is_empty() {
        out.push_str("No returns: nothing has been held.\n");
        return;
    }
    let _ = writeln!(
        out,
        "{:<16} {:<23}  {:>16}  {:>16}  {:>14}  {:>14}",
        "", "From and to", "Time-weighted", "Your own", "Value at start", "Value at end"
    );
    for period in periods {
        let rate = |whole: Option<&String>, per_year: Option<&String>| match per_year {
            Some(per_year) => format!("{} ({}/yr)", percent(whole), percent(Some(per_year))),
            None => percent(whole),
        };
        let _ = writeln!(
            out,
            "{:<16} {} to {}  {:>16}  {:>16}  {:>14}  {:>14}",
            period_name(period.period),
            period.from,
            period.to,
            rate(
                period.time_weighted.as_ref(),
                period.time_weighted_per_year.as_ref()
            ),
            rate(
                period.money_weighted.as_ref(),
                period.money_weighted_per_year.as_ref()
            ),
            period.start_value,
            period.end_value,
        );
    }
}

fn render_performance(view: &PerformanceView) -> String {
    let mut out = format!("Returns to {}, in {}:\n", view.as_of, view.currency.code);
    render_periods(&mut out, &view.periods);
    if !view.left_out.is_empty() {
        let left: Vec<String> = view
            .left_out
            .iter()
            .map(|left| format!("{} valued in {}", left.accounts, left.commodity.code))
            .collect();
        let _ = writeln!(out, "Left out: {}.", left.join(", "));
    }
    out
}

fn render_security_page(view: &SecurityPageView) -> String {
    let security = &view.security.commodity;
    let code = &view.currency.code;
    let mut out = format!(
        "{} ({}){} on {}, in {code}\n",
        security.name,
        security.code,
        if view.security.exchange.is_empty() {
            String::new()
        } else {
            format!(", {}", view.security.exchange)
        },
        view.as_of
    );
    let price = view.price.as_ref().map_or_else(
        || "no price".to_owned(),
        |price| format!("{} on {}", price.price, price.date),
    );
    let _ = writeln!(out, "  {} shares at {price}", view.shares);
    for (label, figure) in [
        ("Value", or_dash(view.value.as_ref())),
        ("Cost", or_dash(view.cost.as_ref())),
        ("Gain not yet taken", or_dash(view.unrealized.as_ref())),
        ("Gains taken", view.realized.clone()),
        ("Income", view.income.clone()),
    ] {
        let _ = writeln!(out, "  {label:<20} {figure:>16}");
    }
    out.push('\n');
    render_periods(&mut out, &view.returns);
    if !view.lots.is_empty() {
        out.push_str("\nLots held:\n");
        let width = widest(view.lots.iter().map(|lot| lot.account.path.as_str()));
        for lot in &view.lots {
            let _ = writeln!(
                out,
                "  {:<width$}  bought {}  {:>14} shares  cost {:>12} ({} a share)  value {:>12}  gain {:>12}{}",
                lot.account.path,
                lot.acquired,
                lot.shares,
                lot.cost,
                or_dash(lot.cost_per_share.as_ref()),
                or_dash(lot.value.as_ref()),
                or_dash(lot.gain.as_ref()),
                match lot.term {
                    Some(books_app::api::Term::Short) => ", short term",
                    Some(books_app::api::Term::Long) => ", long term",
                    None => "",
                }
            );
        }
    }
    let _ = writeln!(
        out,
        "\n{} sale part(s); {} trade(s) and payment(s), the newest {} below.",
        view.sales.len(),
        view.trade_count,
        view.trades.len()
    );
    for trade in &view.trades {
        let _ = writeln!(
            out,
            "  {}  {:<28}  {:>14} shares  {:>14} {}{}",
            trade.date,
            trade.description,
            trade.shares,
            trade.value,
            trade.currency.code,
            trade
                .income
                .as_ref()
                .map(|income| format!("  income {income}"))
                .unwrap_or_default()
        );
    }
    out
}
