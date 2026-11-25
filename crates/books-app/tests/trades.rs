//! Trades, lots and holdings, driven the way the interface drives them. Every figure is made
//! up.

use std::sync::atomic::{AtomicU64, Ordering};

use books_app::api::{
    AccountInvestingInput, AccountRole, AccountTax, Command, CommandResult, CostBasis,
    CreateAccount, DeleteTransaction, EditTrade, EditTransaction, InvestmentSettingsInput,
    LotChoiceInput, LotsQuery, LotsView, NewSplit, PostTransaction, SecurityInput, SetPrice,
    TaxRules, TradeDraftQuery, TradeInput, TradeKind, TradePreviewQuery,
};
use books_app::{App, AppError, Environment, Identity, NewBook};
use books_domain::ErrorCode;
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

const SHARES: &str = "Assets:Brokerage:NWT";
const CASH: &str = "Assets:Brokerage:Cash";
const OTHER: &str = "Assets:Other broker:NWT";

fn account(app: &mut App, name: &str, parent: &str, commodity: Option<&str>, placeholder: bool) {
    app.dispatch(Command::CreateAccount(CreateAccount {
        name: name.into(),
        parent: Some(parent.into()),
        kind: None,
        commodity: commodity.map(Into::into),
        code: None,
        placeholder,
    }))
    .unwrap();
}

/// A household book with a brokerage holding a made-up company, NWT, in thousandths of a
/// share, and 10,000.00 in the brokerage's cash.
fn book() -> App {
    let new = NewBook {
        name: "Household".into(),
        currency: "USD".into(),
        starter_accounts: true,
    };
    let identity = Identity {
        device_id: "device-a".into(),
        actor: "tester".into(),
    };
    let mut app = App::in_memory(&new, identity, Box::<TestEnvironment>::default()).unwrap();
    app.dispatch(Command::CreateSecurity(SecurityInput {
        code: "NWT".into(),
        name: "Northwind Traders (made up)".into(),
        exchange: "NYSE".into(),
        places: 3,
        identifier: String::new(),
        quote_symbol: String::new(),
        fetch: false,
    }))
    .unwrap();
    account(&mut app, "Brokerage", "Assets", None, true);
    account(&mut app, "Cash", "Assets:Brokerage", None, false);
    account(&mut app, "NWT", "Assets:Brokerage", Some("NWT"), false);
    account(&mut app, "Other broker", "Assets", None, true);
    account(&mut app, "NWT", "Assets:Other broker", Some("NWT"), false);
    account(&mut app, "Dividends", "Income", None, false);
    account(&mut app, "Gains", "Income", None, false);
    account(&mut app, "Tax withheld", "Expenses", None, false);
    app.dispatch(Command::PostTransaction(PostTransaction {
        date: "2026-01-02".into(),
        description: "Fund the brokerage".into(),
        number: None,
        currency: None,
        notes: None,
        splits: vec![split(CASH, "10000"), split("Assets:Checking", "-10000")],
    }))
    .unwrap();
    app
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

fn trade(kind: TradeKind, date: &str) -> TradeInput {
    TradeInput {
        kind,
        date: date.into(),
        account: SHARES.into(),
        shares: None,
        price: None,
        total: None,
        fees: None,
        cash: None,
        income: None,
        withheld: None,
        withheld_account: None,
        to_account: None,
        acquired: None,
        lots: Vec::new(),
        description: None,
        memo: None,
    }
}

fn buy(date: &str, shares: &str, price: &str, fees: Option<&str>) -> TradeInput {
    TradeInput {
        shares: Some(shares.into()),
        price: Some(price.into()),
        fees: fees.map(Into::into),
        cash: Some(CASH.into()),
        ..trade(TradeKind::Buy, date)
    }
}

fn sell(date: &str, shares: &str, price: &str) -> TradeInput {
    TradeInput {
        kind: TradeKind::Sell,
        ..buy(date, shares, price, None)
    }
}

fn enter(app: &mut App, input: TradeInput) -> Result<String, AppError> {
    match app.dispatch(Command::EnterTrade(Box::new(input)))?.result {
        CommandResult::TradeEntered(created) => Ok(created.id),
        other => panic!("expected a trade, got {other:?}"),
    }
}

fn lots(app: &App) -> LotsView {
    app.lots_view(&LotsQuery { account: None }).unwrap()
}

/// Each sale's shares, proceeds, cost and gain.
fn sales(app: &App) -> Vec<(String, String, String, Option<String>)> {
    lots(app)
        .sales
        .into_iter()
        .map(|sale| (sale.shares, sale.proceeds, sale.cost, sale.gain))
        .collect()
}

/// Each lot still open in an account: when bought, shares left and their cost.
fn open_lots(app: &App, account: &str) -> Vec<(String, String, String)> {
    lots(app)
        .lots
        .into_iter()
        .filter(|lot| lot.account.path == account && lot.left != "0.000")
        .map(|lot| (lot.acquired, lot.left, lot.left_cost))
        .collect()
}

/// Each split of a transaction: account, quantity and value.
fn splits(app: &App, id: &str) -> Vec<(String, String, String)> {
    app.transaction_view(id)
        .unwrap()
        .splits
        .into_iter()
        .map(|split| (split.account_path, split.quantity, split.value))
        .collect()
}

fn code(error: AppError) -> &'static str {
    error.code()
}

fn sale(
    text: &str,
    cost: &str,
    gain: &str,
    shares: &str,
) -> (String, String, String, Option<String>) {
    (shares.into(), text.into(), cost.into(), Some(gain.into()))
}

#[test]
fn a_sale_takes_the_oldest_lots_first_and_works_out_its_gain() {
    let mut app = book();
    let bought = enter(&mut app, buy("2026-01-05", "10", "100", Some("4.95"))).unwrap();
    assert_eq!(
        splits(&app, &bought),
        [
            (SHARES.into(), "10.000".into(), "1004.95".into()),
            (CASH.into(), "-1004.95".into(), "-1004.95".into()),
        ]
    );
    enter(&mut app, buy("2026-02-05", "10", "150", None)).unwrap();
    let sold = enter(
        &mut app,
        TradeInput {
            fees: Some("5".into()),
            ..sell("2026-03-05", "15", "200")
        },
    )
    .unwrap();
    assert_eq!(
        splits(&app, &sold),
        [
            (SHARES.into(), "-15.000".into(), "-2995.00".into()),
            (CASH.into(), "2995.00".into(), "2995.00".into()),
        ]
    );
    // The proceeds are shared by shares, the last part taking what is left.
    assert_eq!(
        sales(&app),
        [
            sale("1996.67", "1004.95", "991.72", "10.000"),
            sale("998.33", "750.00", "248.33", "5.000"),
        ]
    );

    let holdings = app.holdings_view().unwrap();
    let [holding] = &holdings.holdings[..] else {
        panic!("one holding, not {:?}", holdings.holdings)
    };
    assert_eq!(holding.shares, "5.000");
    assert_eq!(holding.cost.as_deref(), Some("750.00"));
    assert_eq!(holding.value, None, "no price yet");
    app.dispatch(Command::SetPrice(SetPrice {
        commodity: "NWT".into(),
        currency: None,
        date: "2026-03-31".into(),
        price: "210".into(),
        replaces: None,
    }))
    .unwrap();
    let holdings = app.holdings_view().unwrap();
    assert_eq!(holdings.holdings[0].value.as_deref(), Some("1050.00"));
    assert_eq!(holdings.holdings[0].gain.as_deref(), Some("300.00"));
    assert!(app.verify_view().unwrap().healthy);
}

#[test]
fn a_trade_that_gives_up_more_shares_than_are_held_is_refused_and_its_preview_says_so() {
    let mut app = book();
    enter(&mut app, buy("2026-01-05", "10", "100", None)).unwrap();
    let preview = app
        .trade_preview(&TradePreviewQuery {
            trade: sell("2026-03-05", "12", "200"),
            editing: None,
        })
        .unwrap();
    assert_eq!(preview.warnings, ["trade.more_than_held"]);
    assert_eq!(
        (preview.held_before.as_str(), preview.held_after.as_str()),
        ("10.000", "-2.000")
    );
    let error = enter(&mut app, sell("2026-03-05", "12", "200")).unwrap_err();
    assert_eq!(error.report().code, "trade.shares");
    assert_eq!(error.report().details["held"], "10.000");
    // Held on the day of the sale, not at the end: the shares come later.
    let error = enter(&mut app, sell("2026-01-04", "1", "200")).unwrap_err();
    assert_eq!(code(error), "trade.shares");
}

#[test]
fn a_sale_dated_before_a_later_one_warns_that_the_later_one_would_be_short() {
    let mut app = book();
    enter(&mut app, buy("2026-01-05", "10", "100", None)).unwrap();
    enter(&mut app, sell("2026-03-05", "10", "120")).unwrap();
    let preview = app
        .trade_preview(&TradePreviewQuery {
            trade: sell("2026-02-05", "5", "110"),
            editing: None,
        })
        .unwrap();
    assert_eq!(preview.warnings, ["trade.later_short"]);
}

#[test]
fn lots_can_be_chosen_in_an_account_that_chooses_them() {
    let mut app = book();
    enter(&mut app, buy("2026-01-05", "10", "100", None)).unwrap();
    enter(&mut app, buy("2026-02-05", "10", "150", None)).unwrap();
    let preview = app
        .trade_preview(&TradePreviewQuery {
            trade: sell("2026-03-05", "5", "200"),
            editing: None,
        })
        .unwrap();
    let second = preview.open_lots[1].lot.clone();
    assert_eq!(preview.open_lots[1].acquired, "2026-02-05");
    let choosing = TradeInput {
        lots: vec![LotChoiceInput {
            lot: second.clone(),
            shares: "5".into(),
        }],
        ..sell("2026-03-05", "5", "200")
    };

    // An account that takes its oldest lots first cannot choose.
    let error = enter(&mut app, choosing.clone()).unwrap_err();
    assert_eq!(code(error), "trade.lots_not_chosen");

    app.dispatch(Command::SetAccountInvesting(AccountInvestingInput {
        account: SHARES.into(),
        cost_basis: Some(CostBasis::Chosen),
        tax: AccountTax::Taxable,
        role: AccountRole::None,
    }))
    .unwrap();
    let too_many = TradeInput {
        lots: vec![LotChoiceInput {
            lot: second.clone(),
            shares: "6".into(),
        }],
        ..sell("2026-03-05", "5", "200")
    };
    let error = enter(&mut app, too_many).unwrap_err();
    assert_eq!(error.report().code, "trade.lots");
    assert_eq!(error.report().details["chosen"], "6.000");

    let preview = app
        .trade_preview(&TradePreviewQuery {
            trade: choosing.clone(),
            editing: None,
        })
        .unwrap();
    assert_eq!(preview.method, CostBasis::Chosen);
    assert_eq!(preview.cost.as_deref(), Some("750.00"));
    assert_eq!(preview.gain.as_deref(), Some("250.00"));
    enter(&mut app, choosing).unwrap();
    assert_eq!(sales(&app), [sale("1000.00", "750.00", "250.00", "5.000")]);

    // A lot cannot give more than it has left.
    let unmet = TradeInput {
        lots: vec![LotChoiceInput {
            lot: second,
            shares: "6".into(),
        }],
        ..sell("2026-04-05", "6", "200")
    };
    let error = enter(&mut app, unmet).unwrap_err();
    assert_eq!(code(error), "trade.lots_unmet");
}

#[test]
fn a_dividend_pays_the_cash_less_tax_withheld_and_counts_as_income() {
    let mut app = book();
    enter(&mut app, buy("2026-01-05", "10", "100", None)).unwrap();
    let paid = enter(
        &mut app,
        TradeInput {
            total: Some("20".into()),
            withheld: Some("3".into()),
            withheld_account: Some("Expenses:Tax withheld".into()),
            cash: Some(CASH.into()),
            income: Some("Income:Dividends".into()),
            ..trade(TradeKind::Dividend, "2026-03-20")
        },
    )
    .unwrap();
    assert_eq!(
        splits(&app, &paid),
        [
            (SHARES.into(), "0.000".into(), "0.00".into()),
            (CASH.into(), "17.00".into(), "17.00".into()),
            ("Expenses:Tax withheld".into(), "3.00".into(), "3.00".into()),
            ("Income:Dividends".into(), "-20.00".into(), "-20.00".into()),
        ]
    );
    assert_eq!(
        app.transaction_view(&paid).unwrap().description,
        "Dividend NWT"
    );
    // A dividend changes no lot.
    assert_eq!(
        open_lots(&app, SHARES),
        [("2026-01-05".into(), "10.000".into(), "1000.00".into())]
    );

    let without_income = TradeInput {
        total: Some("20".into()),
        cash: Some(CASH.into()),
        ..trade(TradeKind::Dividend, "2026-03-20")
    };
    let error = enter(&mut app, without_income).unwrap_err();
    assert_eq!(error.report().code, "trade.needs");
    assert_eq!(error.report().details["field"], "income");
}

#[test]
fn a_reinvested_dividend_opens_a_lot_at_what_it_bought() {
    let mut app = book();
    enter(&mut app, buy("2026-01-05", "10", "100", None)).unwrap();
    let reinvested = enter(
        &mut app,
        TradeInput {
            shares: Some("0.5".into()),
            price: Some("120".into()),
            income: Some("Income:Dividends".into()),
            ..trade(TradeKind::Reinvest, "2026-03-20")
        },
    )
    .unwrap();
    assert_eq!(
        splits(&app, &reinvested),
        [
            (SHARES.into(), "0.500".into(), "60.00".into()),
            ("Income:Dividends".into(), "-60.00".into(), "-60.00".into()),
        ]
    );
    assert_eq!(
        open_lots(&app, SHARES),
        [
            ("2026-01-05".into(), "10.000".into(), "1000.00".into()),
            ("2026-03-20".into(), "0.500".into(), "60.00".into()),
        ]
    );
}

#[test]
fn capital_returned_lowers_what_the_shares_cost() {
    let mut app = book();
    enter(&mut app, buy("2026-01-05", "10", "100", None)).unwrap();
    enter(
        &mut app,
        TradeInput {
            total: Some("100".into()),
            cash: Some(CASH.into()),
            ..trade(TradeKind::ReturnOfCapital, "2026-03-20")
        },
    )
    .unwrap();
    assert_eq!(
        open_lots(&app, SHARES),
        [("2026-01-05".into(), "10.000".into(), "900.00".into())]
    );
}

#[test]
fn a_position_held_from_before_the_book_keeps_the_date_it_was_bought() {
    let mut app = book();
    let opened = enter(
        &mut app,
        TradeInput {
            shares: Some("10".into()),
            total: Some("500".into()),
            cash: Some("Equity:Opening balances".into()),
            acquired: Some("2015-06-03".into()),
            ..trade(TradeKind::Opening, "2026-01-01")
        },
    )
    .unwrap();
    assert_eq!(
        splits(&app, &opened),
        [
            (SHARES.into(), "10.000".into(), "500.00".into()),
            (
                "Equity:Opening balances".into(),
                "-500.00".into(),
                "-500.00".into()
            ),
        ]
    );
    assert_eq!(
        open_lots(&app, SHARES),
        [("2015-06-03".into(), "10.000".into(), "500.00".into())]
    );
    let draft = app.trade_draft(&TradeDraftQuery { id: opened }).unwrap();
    assert_eq!(draft.trade.acquired.as_deref(), Some("2015-06-03"));
    assert!(!draft.edited);
    // What a trade did not use is left out, as the interface's types say, never sent as null.
    let sent = serde_json::to_string(&draft).unwrap();
    assert!(!sent.contains("null"), "{sent}");
    assert!(!sent.contains("\"price\""), "{sent}");

    let later = TradeInput {
        shares: Some("1".into()),
        total: Some("50".into()),
        cash: Some("Equity:Opening balances".into()),
        acquired: Some("2026-02-01".into()),
        ..trade(TradeKind::Opening, "2026-01-01")
    };
    assert_eq!(code(enter(&mut app, later).unwrap_err()), "trade.acquired");
}

#[test]
fn moved_shares_carry_their_lots_dates_and_cost() {
    let mut app = book();
    enter(&mut app, buy("2026-01-05", "10", "100", None)).unwrap();
    let moved = enter(
        &mut app,
        TradeInput {
            shares: Some("4".into()),
            to_account: Some(OTHER.into()),
            ..trade(TradeKind::Move, "2026-02-01")
        },
    )
    .unwrap();
    assert_eq!(
        splits(&app, &moved),
        [
            (SHARES.into(), "-4.000".into(), "-400.00".into()),
            (OTHER.into(), "4.000".into(), "400.00".into()),
        ]
    );
    assert!(sales(&app).is_empty(), "a move is not a sale");
    assert_eq!(
        open_lots(&app, OTHER),
        [("2026-01-05".into(), "4.000".into(), "400.00".into())]
    );
    assert_eq!(
        open_lots(&app, SHARES),
        [("2026-01-05".into(), "6.000".into(), "600.00".into())]
    );
    let nowhere = TradeInput {
        shares: Some("1".into()),
        to_account: Some(CASH.into()),
        ..trade(TradeKind::Move, "2026-02-01")
    };
    assert_eq!(
        code(enter(&mut app, nowhere).unwrap_err()),
        "trade.move_account"
    );
    assert!(app.verify_view().unwrap().healthy);
}

#[test]
fn a_trade_opens_again_as_it_was_entered_and_changes_in_place() {
    let mut app = book();
    app.dispatch(Command::SetAccountInvesting(AccountInvestingInput {
        account: SHARES.into(),
        cost_basis: Some(CostBasis::Chosen),
        tax: AccountTax::Taxable,
        role: AccountRole::None,
    }))
    .unwrap();
    enter(&mut app, buy("2026-01-05", "10", "100", None)).unwrap();
    enter(&mut app, buy("2026-02-05", "10", "150", None)).unwrap();
    let second = lots(&app).lots[1].id.clone();
    let sold = enter(
        &mut app,
        TradeInput {
            lots: vec![LotChoiceInput {
                lot: second.clone(),
                shares: "5".into(),
            }],
            memo: Some("Rebalancing".into()),
            ..sell("2026-03-05", "5", "200")
        },
    )
    .unwrap();
    let before = app.transaction_view(&sold).unwrap();

    let draft = app
        .trade_draft(&TradeDraftQuery { id: sold.clone() })
        .unwrap();
    assert!(!draft.edited);
    assert_eq!(draft.trade.kind, TradeKind::Sell);
    assert_eq!(draft.trade.shares.as_deref(), Some("5.000"));
    assert_eq!(draft.trade.price.as_deref(), Some("200"));
    assert_eq!(draft.trade.memo.as_deref(), Some("Rebalancing"));
    assert_eq!(
        draft.trade.lots,
        [LotChoiceInput {
            lot: second,
            shares: "5.000".into()
        }]
    );

    let changed = TradeInput {
        price: Some("210".into()),
        ..draft.trade
    };
    app.dispatch(Command::EditTrade(Box::new(EditTrade {
        id: sold.clone(),
        trade: changed,
    })))
    .unwrap();
    let after = app.transaction_view(&sold).unwrap();
    let ids = |view: &books_app::api::TransactionView| {
        view.splits
            .iter()
            .map(|split| split.id.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(ids(&before), ids(&after), "the splits keep their ids");
    // The choice held: the second lot's shares were sold.
    assert_eq!(sales(&app), [sale("1050.00", "750.00", "300.00", "5.000")]);

    // Changed by hand in the register, the trade no longer says what the transaction is.
    let edited = EditTransaction {
        id: sold.clone(),
        date: after.date.clone(),
        description: after.description.clone(),
        number: None,
        notes: None,
        currency: None,
        splits: vec![
            NewSplit {
                id: Some(after.splits[0].id.clone()),
                value: Some("-1040.00".into()),
                ..split(SHARES, "-5")
            },
            NewSplit {
                id: Some(after.splits[1].id.clone()),
                ..split(CASH, "1040")
            },
        ],
        confirm_reconciled: false,
    };
    app.dispatch(Command::EditTransaction(edited)).unwrap();
    assert!(
        app.trade_draft(&TradeDraftQuery { id: sold.clone() })
            .unwrap()
            .edited
    );

    // A transaction typed by hand is not a trade.
    let typed = app
        .dispatch(Command::PostTransaction(PostTransaction {
            date: "2026-04-01".into(),
            description: "Typed".into(),
            number: None,
            currency: None,
            notes: None,
            splits: vec![split(CASH, "1"), split("Assets:Checking", "-1")],
        }))
        .unwrap();
    let CommandResult::TransactionPosted(typed) = typed.result else {
        panic!("posted")
    };
    let error = app
        .trade_draft(&TradeDraftQuery { id: typed.id })
        .unwrap_err();
    assert_eq!(code(error), "trade.not_a_trade");

    // Deleting the sale takes its mark and its choices with it.
    app.dispatch(Command::DeleteTransaction(DeleteTransaction {
        id: sold,
        confirm_reconciled: false,
    }))
    .unwrap();
    assert!(sales(&app).is_empty());
    assert!(app.verify_view().unwrap().healthy);
}

#[test]
fn every_trade_and_setting_is_undone_and_redone_whole() {
    let mut app = book();
    let steps: Vec<Command> = vec![
        Command::EnterTrade(Box::new(buy("2026-01-05", "10", "100", Some("1")))),
        Command::SetAccountInvesting(AccountInvestingInput {
            account: SHARES.into(),
            cost_basis: Some(CostBasis::Lifo),
            tax: AccountTax::Deferred,
            role: AccountRole::None,
        }),
        Command::SetInvestmentSettings(InvestmentSettingsInput {
            cost_basis: CostBasis::Average,
            tax_rules: TaxRules::Us,
            accounts: vec![AccountInvestingInput {
                account: OTHER.into(),
                cost_basis: Some(CostBasis::Chosen),
                tax: AccountTax::Exempt,
                role: AccountRole::None,
            }],
        }),
        Command::EnterTrade(Box::new(sell("2026-02-05", "4", "120"))),
    ];
    for step in steps {
        let before = app.content_digest().unwrap();
        let sales_before = sales(&app);
        let outcome = app.dispatch(step).unwrap();
        assert!(outcome.change_set.is_some());
        let after = app.content_digest().unwrap();
        let sales_after = sales(&app);
        app.dispatch(Command::Undo).unwrap();
        assert_eq!(app.content_digest().unwrap(), before);
        assert_eq!(sales(&app), sales_before, "the lots follow the undo");
        app.dispatch(Command::Redo).unwrap();
        assert_eq!(app.content_digest().unwrap(), after);
        assert_eq!(sales(&app), sales_after);
    }
    // Last in, first out in the account outranks the book's average.
    assert_eq!(sales(&app), [sale("480.00", "400.40", "79.60", "4.000")]);
}

#[test]
fn settings_say_how_cost_is_worked_out_and_which_accounts_receive_gains() {
    let mut app = book();
    let settings = app.investment_settings_view().unwrap();
    assert_eq!(
        (settings.cost_basis, settings.tax_rules),
        (CostBasis::Fifo, TaxRules::None)
    );
    let held: Vec<&str> = settings
        .accounts
        .iter()
        .map(|account| account.account.path.as_str())
        .collect();
    assert_eq!(held, [SHARES, OTHER]);

    app.dispatch(Command::SetAccountInvesting(AccountInvestingInput {
        account: "Income:Gains".into(),
        cost_basis: None,
        tax: AccountTax::Taxable,
        role: AccountRole::Gains,
    }))
    .unwrap();
    let settings = app.investment_settings_view().unwrap();
    let gains = settings
        .accounts
        .iter()
        .find(|account| account.account.path == "Income:Gains")
        .unwrap();
    assert_eq!(gains.role, AccountRole::Gains);

    // Saying again what is already so changes nothing.
    let again = app
        .dispatch(Command::SetAccountInvesting(AccountInvestingInput {
            account: "Income:Gains".into(),
            cost_basis: None,
            tax: AccountTax::Taxable,
            role: AccountRole::Gains,
        }))
        .unwrap();
    assert!(again.change_set.is_none());

    let error = app
        .dispatch(Command::SetAccountInvesting(AccountInvestingInput {
            account: "Assets:Checking".into(),
            cost_basis: None,
            tax: AccountTax::Taxable,
            role: AccountRole::Gains,
        }))
        .unwrap_err();
    assert_eq!(code(error), "investments.gains_account");
    let error = app
        .dispatch(Command::SetAccountInvesting(AccountInvestingInput {
            account: "Income:Dividends".into(),
            cost_basis: Some(CostBasis::Lifo),
            tax: AccountTax::Taxable,
            role: AccountRole::None,
        }))
        .unwrap_err();
    assert_eq!(code(error), "investments.method");
}

#[test]
fn a_gain_posted_beside_a_sale_typed_at_cost_is_part_of_its_proceeds() {
    let mut app = book();
    app.dispatch(Command::SetAccountInvesting(AccountInvestingInput {
        account: "Income:Gains".into(),
        cost_basis: None,
        tax: AccountTax::Taxable,
        role: AccountRole::Gains,
    }))
    .unwrap();
    enter(&mut app, buy("2026-01-05", "10", "100", None)).unwrap();
    app.dispatch(Command::PostTransaction(PostTransaction {
        date: "2026-03-05".into(),
        description: "Sold NWT, typed".into(),
        number: None,
        currency: None,
        notes: None,
        splits: vec![
            NewSplit {
                value: Some("-1000".into()),
                ..split(SHARES, "-10")
            },
            split("Income:Gains", "-500"),
            split(CASH, "1500"),
        ],
    }))
    .unwrap();
    assert_eq!(
        sales(&app),
        [sale("1500.00", "1000.00", "500.00", "10.000")]
    );
    assert!(app.verify_view().unwrap().healthy);
}

#[test]
fn every_trade_in_the_sample_opens_again_as_it_was_entered() {
    let dir = tempfile::tempdir().unwrap();
    let identity = Identity {
        device_id: "device-a".into(),
        actor: "tester".into(),
    };
    let app = App::create_spread_sample_with(
        &dir.path().join("book"),
        &books_app::SpreadSpec {
            transactions: 1_500,
            years: 2,
            seed: 11,
            until: books_domain::Date::constant(2026, 11, 20),
            securities: 6,
        },
        identity,
        Box::<TestEnvironment>::default(),
    )
    .unwrap();
    assert!(app.verify_view().unwrap().healthy);
    let holdings = app.holdings_view().unwrap();
    assert!(holdings.problems.is_empty(), "{:?}", holdings.problems);
    assert!(holdings.holdings.len() >= 6, "{:?}", holdings.holdings);

    let mut kinds = std::collections::BTreeSet::new();
    let mut trades = 0;
    for holding in &holdings.holdings {
        let register = app
            .register_view(&books_app::api::RegisterQuery {
                account: holding.account.id.clone(),
                filter: String::new(),
                offset: 0,
                limit: 1_000,
                subaccounts: false,
                with: Vec::new(),
            })
            .unwrap();
        for row in &register.rows {
            let Some(kind) = row.trade else { continue };
            kinds.insert(format!("{kind:?}"));
            trades += 1;
            let draft = app
                .trade_draft(&TradeDraftQuery {
                    id: row.transaction_id.clone(),
                })
                .unwrap();
            assert!(
                !draft.edited,
                "{} on {} does not open as it was entered",
                row.description, row.date
            );
        }
    }
    assert!(trades > 100, "{trades} trades");
    for kind in [
        "Buy",
        "Sell",
        "Dividend",
        "Reinvest",
        "ReturnOfCapital",
        "Opening",
        "Move",
    ] {
        assert!(kinds.contains(kind), "no {kind} in {kinds:?}");
    }
    // Some sales chose their lots.
    let lots = app.lots_view(&LotsQuery { account: None }).unwrap();
    assert!(!lots.sales.is_empty());
}
