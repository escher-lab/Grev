//! Tax summaries: sales tax, VAT or GST by period, and the lines of a tax return, each a
//! statement whose figures open the register rows that add up to them.

use std::sync::atomic::{AtomicU64, Ordering};

use grev_app::api::{
    Command, CreateAccount, Drill, NewSplit, PostTransaction, RegisterQuery, ReportBy, ReportGroup,
    ReportLayout, ReportQuery, ReportRow, ReportRowKind, ReportView, TaxLineInput,
};
use grev_app::{App, Environment, Identity, NewBook};
use grev_domain::{Amount, ErrorCode, Scale};
use jiff::Timestamp;
use uuid::Uuid;

#[derive(Default)]
struct TestEnvironment {
    ticks: AtomicU64,
}

impl Environment for TestEnvironment {
    fn now(&self) -> Timestamp {
        let tick = self.ticks.fetch_add(1, Ordering::Relaxed) + 1;
        Timestamp::from_second(1_800_000_000 + tick as i64).unwrap()
    }

    fn new_uuid(&self) -> Uuid {
        Uuid::from_u128(u128::from(self.ticks.fetch_add(1, Ordering::Relaxed) + 1))
    }
}

fn split(account: &str, quantity: &str) -> NewSplit {
    NewSplit {
        id: None,
        account: account.into(),
        quantity: quantity.into(),
        value: None,
        memo: None,
        action: None,
    }
}

fn post(app: &mut App, date: &str, description: &str, splits: &[(&str, &str)]) {
    app.dispatch(Command::PostTransaction(PostTransaction {
        contact: None,
        date: date.into(),
        description: description.into(),
        number: None,
        currency: None,
        notes: None,
        splits: splits
            .iter()
            .map(|(account, quantity)| split(account, quantity))
            .collect(),
    }))
    .unwrap();
}

/// A shop that charges VAT on its sales and pays it on its stock, into one VAT account, and
/// hands the difference over after the quarter.
fn shop() -> App {
    let new = NewBook {
        name: "Shop".into(),
        currency: "GBP".into(),
        chart: Some("household".to_owned()),
    };
    let identity = Identity {
        device_id: "device-a".into(),
        actor: "tester".into(),
    };
    let mut app = App::in_memory(&new, identity, Box::<TestEnvironment>::default()).unwrap();
    for (name, parent) in [
        ("Sales", "Income"),
        ("Stock", "Expenses"),
        ("VAT", "Liabilities"),
    ] {
        app.dispatch(Command::CreateAccount(CreateAccount {
            name: name.into(),
            parent: Some(parent.into()),
            kind: None,
            commodity: None,
            code: None,
            placeholder: false,
            ..Default::default()
        }))
        .unwrap();
    }
    post(
        &mut app,
        "2026-01-10",
        "Invoice 1",
        &[
            ("Checking", "120.00"),
            ("Sales", "-100.00"),
            ("VAT", "-20.00"),
        ],
    );
    post(
        &mut app,
        "2026-01-20",
        "Wholesaler",
        &[("Stock", "50.00"), ("VAT", "10.00"), ("Checking", "-60.00")],
    );
    post(
        &mut app,
        "2026-02-10",
        "Invoice 2",
        &[
            ("Checking", "240.00"),
            ("Sales", "-200.00"),
            ("VAT", "-40.00"),
        ],
    );
    post(
        &mut app,
        "2026-03-05",
        "Zero-rated sale",
        &[("Checking", "30.00"), ("Sales", "-30.00")],
    );
    post(
        &mut app,
        "2026-03-31",
        "Pay",
        &[("Checking", "3000.00"), ("Salary", "-3000.00")],
    );
    post(
        &mut app,
        "2026-04-05",
        "VAT return",
        &[("VAT", "50.00"), ("Checking", "-50.00")],
    );
    app
}

fn query(report: &str) -> ReportQuery {
    ReportQuery {
        report: report.into(),
        from: Some("2026-01-01".into()),
        to: Some("2026-06-30".into()),
        today: Some("2026-11-21".into()),
        ..Default::default()
    }
}

fn statement(app: &App, query: &ReportQuery) -> ReportView {
    app.statement_view(query).unwrap()
}

/// A section's or a total's figures.
fn total<'a>(view: &'a ReportView, key: &str) -> &'a [Option<String>] {
    &view
        .rows
        .iter()
        .find(|row| row.kind == ReportRowKind::Total && row.key == key)
        .unwrap_or_else(|| panic!("no total {key}"))
        .figures
}

fn minor(text: &str) -> i128 {
    i128::from(
        Amount::parse_decimal(text, Scale::new(2).unwrap())
            .unwrap()
            .minor(),
    )
}

/// What the register rows a figure opens add up to, as the ledger keeps them.
fn rows_sum(app: &App, view: &ReportView, row: &ReportRow, column: usize) -> i128 {
    let Some(Drill::Register(drill)) = &row.drill else {
        panic!("{:?} opens no register", row.key);
    };
    let page = app
        .register_view(&RegisterQuery {
            account: drill.account.clone(),
            filter: format!("{} {}", view.columns[column].terms, view.filter),
            offset: 0,
            limit: 1_000,
            subaccounts: drill.subaccounts,
            with: drill.with.clone(),
            ..Default::default()
        })
        .unwrap();
    page.rows.iter().map(|row| minor(&row.amount)).sum()
}

#[test]
fn sales_tax_by_quarter_found_from_the_book() {
    let app = shop();
    let mut asked = query("sales-tax");
    asked.by = ReportBy::Quarter;
    let view = statement(&app, &asked);

    let found = view.tax_accounts.as_ref().expect("the accounts it counted");
    assert!(found.found);
    let paths = |accounts: &[grev_app::api::AccountRef]| -> Vec<String> {
        accounts
            .iter()
            .map(|account| account.path.clone())
            .collect()
    };
    assert_eq!(paths(&found.tax), ["Liabilities:VAT"]);
    assert_eq!(paths(&found.sales), ["Income:Sales"]);
    assert_eq!(paths(&found.purchases), ["Expenses:Stock"]);

    // Two quarters and their total. The zero-rated sale is a sale with no tax; the VAT paid
    // over touches neither sales nor purchases, so counts in neither.
    let figures = |key: &str| -> Vec<String> {
        total(&view, key)
            .iter()
            .map(|figure| figure.clone().unwrap_or_default())
            .collect()
    };
    assert_eq!(figures("sales"), ["330.00", "0.00", "330.00"]);
    assert_eq!(figures("tax-on-sales"), ["60.00", "0.00", "60.00"]);
    assert_eq!(figures("purchases"), ["50.00", "0.00", "50.00"]);
    assert_eq!(figures("tax-on-purchases"), ["10.00", "0.00", "10.00"]);
    assert_eq!(figures("tax-due"), ["50.00", "0.00", "50.00"]);
    let tiles: Vec<(&str, &str)> = view
        .tiles
        .iter()
        .map(|tile| (tile.key.as_str(), tile.figure.as_str()))
        .collect();
    assert_eq!(
        tiles,
        [
            ("sales", "330.00"),
            ("tax-on-sales", "60.00"),
            ("tax-on-purchases", "10.00"),
            ("tax-due", "50.00")
        ]
    );
}

#[test]
fn every_tax_figure_is_the_sum_of_the_register_rows_it_opens() {
    let app = shop();
    for by in [ReportBy::One, ReportBy::Month] {
        let mut asked = query("sales-tax");
        asked.by = by;
        let view = statement(&app, &asked);
        for row in view
            .rows
            .iter()
            .filter(|row| row.kind == ReportRowKind::Account)
        {
            let credit = matches!(row.key.as_str(), "sales" | "tax-on-sales");
            for (column, figure) in row.figures.iter().enumerate() {
                let Some(figure) = figure else { continue };
                if view.columns[column].terms.is_empty() {
                    continue;
                }
                let sum = rows_sum(&app, &view, row, column);
                let expected = if credit { -sum } else { sum };
                assert_eq!(minor(figure), expected, "{} {column}", row.key);
            }
        }
        // The tax on sales opens the VAT account's rows that also touch the sales.
        let on_sales = view
            .rows
            .iter()
            .find(|row| row.kind == ReportRowKind::Account && row.key == "tax-on-sales")
            .unwrap();
        let Some(Drill::Register(drill)) = &on_sales.drill else {
            panic!("tax on sales opens a register");
        };
        assert_eq!(drill.with.len(), 1);
    }
}

#[test]
fn accounts_chosen_are_counted_and_the_rest_found() {
    let app = shop();
    let mut asked = query("sales-tax");
    asked.sales = vec!["Sales".into(), "Salary".into()];
    asked.tax = vec!["VAT".into()];
    let view = statement(&app, &asked);
    let accounts = view.tax_accounts.clone().unwrap();
    assert!(!accounts.found);
    assert_eq!(accounts.sales.len(), 2);
    assert_eq!(accounts.purchases[0].path, "Expenses:Stock");
    // The pay is income chosen as a sale, though no tax was charged on it.
    assert_eq!(total(&view, "sales")[0].as_deref(), Some("3330.00"));
    assert_eq!(total(&view, "tax-on-sales")[0].as_deref(), Some("60.00"));
}

#[test]
fn tax_lines_add_up_the_accounts_chosen_for_each() {
    let app = shop();
    let mut asked = query("tax-lines");
    asked.from = Some("2026-01-01".into());
    asked.to = Some("2026-12-31".into());
    asked.lines = vec![
        TaxLineInput {
            name: "Wages".into(),
            accounts: vec!["Salary".into()],
        },
        TaxLineInput {
            name: "Trading profit".into(),
            accounts: vec!["Sales".into(), "Stock".into()],
        },
        TaxLineInput {
            name: "Stock bought".into(),
            accounts: vec!["Stock".into()],
        },
    ];
    let view = statement(&app, &asked);
    assert_eq!(view.layout, ReportLayout::Lines);
    let shown: Vec<(ReportRowKind, String, String)> = view
        .rows
        .iter()
        .map(|row| {
            (
                row.kind,
                row.account
                    .as_ref()
                    .map_or_else(|| row.key.clone(), |account| account.path.clone()),
                row.figures[0].clone().unwrap_or_default(),
            )
        })
        .collect();
    assert_eq!(
        shown,
        [
            (ReportRowKind::Line, "Wages".into(), "3000.00".into()),
            (
                ReportRowKind::Account,
                "Income:Salary".into(),
                "3000.00".into()
            ),
            (
                ReportRowKind::Line,
                "Trading profit".into(),
                "280.00".into()
            ),
            (
                ReportRowKind::Account,
                "Income:Sales".into(),
                "330.00".into()
            ),
            (
                ReportRowKind::Account,
                "Expenses:Stock".into(),
                "-50.00".into()
            ),
            (ReportRowKind::Line, "Stock bought".into(), "50.00".into()),
            (
                ReportRowKind::Account,
                "Expenses:Stock".into(),
                "50.00".into()
            ),
        ]
    );
    // A line of one account opens its rows; one of several, each account's own.
    assert!(view.rows[0].drill.is_some());
    assert!(view.rows[2].drill.is_none());
    for row in view.rows.iter().filter(|row| row.drill.is_some()) {
        let sum = rows_sum(&app, &view, row, 0);
        let figure = minor(row.figures[0].as_deref().unwrap());
        assert!(figure == sum || figure == -sum, "{}", row.key);
    }
    assert_eq!(view.tax_lines.len(), 3);
    assert_eq!(view.tax_lines[1].accounts.len(), 2);

    asked.lines[0].name = "  ".into();
    let refused = app.statement_view(&asked).unwrap_err();
    assert_eq!(refused.code(), "report.line_name_required");
}

#[test]
fn the_tax_summaries_are_listed_apart_from_the_statements() {
    let app = shop();
    let listed = app.reports_view().unwrap().statements;
    let tax: Vec<&str> = listed
        .iter()
        .filter(|entry| entry.group == ReportGroup::Tax)
        .map(|entry| entry.id.as_str())
        .collect();
    assert_eq!(tax, ["sales-tax", "tax-lines"]);
}
