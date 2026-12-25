//! Bank statements, the inbox and rules, driven the way the interface drives them, with
//! the invented statements the readers are tested on.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use grev_app::api::{
    AmountColumns, ChooseForLine, Command, CommandResult, DeleteTransaction, EditRule, EnterLines,
    ImportStatement, ImportedStatement, InboxQuery, InboxRow, InboxShow, InboxView, LineIds,
    LineState, MatchLine, MoveRule, NewSplit, PostTransaction, PreviewStatement, PreviewStatus,
    Proposal, ProposalLevel, ProposalSource, ReconcileState, RegisterQuery, RuleInput, RuleRef,
    SaveCsvLayout, StatementFile, StatementReading, TestRule,
};
use grev_app::{App, AppError, Environment, Identity, NewBook};
use grev_domain::ErrorCode;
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

fn book() -> App {
    let new = NewBook {
        name: "Household".into(),
        currency: "USD".into(),
        chart: Some("household".to_owned()),
    };
    let identity = Identity {
        device_id: "device-a".into(),
        actor: "tester".into(),
    };
    App::in_memory(&new, identity, Box::<TestEnvironment>::default()).unwrap()
}

fn fixture(name: &str) -> Vec<u8> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../grev-import/tests/fixtures/statements")
        .join(name);
    std::fs::read(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

fn file(name: &str, bytes: &[u8]) -> StatementFile {
    StatementFile {
        file_name: name.into(),
        content: STANDARD.encode(bytes),
    }
}

fn import_bytes(app: &mut App, name: &str, bytes: &[u8], account: &str) -> ImportedStatement {
    let outcome = app
        .dispatch(Command::ImportStatement(ImportStatement {
            file: file(name, bytes),
            reading: StatementReading::default(),
            account: account.into(),
        }))
        .unwrap();
    match outcome.result {
        CommandResult::StatementImported(imported) => imported,
        other => panic!("expected an import, got {other:?}"),
    }
}

fn import(app: &mut App, name: &str, account: &str) -> ImportedStatement {
    import_bytes(app, name, &fixture(name), account)
}

fn inbox(app: &App, show: InboxShow) -> InboxView {
    app.inbox_view(&InboxQuery {
        account: None,
        show,
        filter: String::new(),
        offset: 0,
        limit: 1_000,
    })
    .unwrap()
}

/// The waiting line whose payee is this.
fn line(app: &App, payee: &str) -> InboxRow {
    inbox(app, InboxShow::All)
        .rows
        .into_iter()
        .find(|row| row.payee == payee)
        .unwrap_or_else(|| panic!("no waiting line from {payee}"))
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

fn post(
    app: &mut App,
    date: &str,
    description: &str,
    from: &str,
    to: &str,
    amount: &str,
) -> String {
    let outcome = app
        .dispatch(Command::PostTransaction(PostTransaction {
            contact: None,
            date: date.into(),
            description: description.into(),
            number: None,
            currency: None,
            notes: None,
            splits: vec![split(to, amount), split(from, &format!("-{amount}"))],
        }))
        .unwrap();
    match outcome.result {
        CommandResult::TransactionPosted(created) => created.id,
        other => panic!("expected a posting, got {other:?}"),
    }
}

fn enter(app: &mut App, lines: &[&str]) -> u32 {
    let outcome = app
        .dispatch(Command::EnterLines(EnterLines {
            lines: lines.iter().map(|id| (*id).to_owned()).collect(),
            ready: false,
            account: None,
        }))
        .unwrap();
    match outcome.result {
        CommandResult::LinesEntered(counted) => counted.count,
        other => panic!("expected lines entered, got {other:?}"),
    }
}

fn code(result: Result<impl std::fmt::Debug, AppError>) -> &'static str {
    result
        .expect_err("the command should have been refused")
        .code()
}

fn healthy(app: &App) {
    let verified = app.verify_view().unwrap();
    assert!(verified.healthy, "{:?}", verified.problems);
}

fn rule(condition: &str, account: &str) -> RuleInput {
    RuleInput {
        name: String::new(),
        condition: condition.into(),
        from_account: None,
        account: account.into(),
        description: None,
        enabled: true,
    }
}

// ---------------------------------------------------------------------------------------
// Bringing statements in
// ---------------------------------------------------------------------------------------

#[test]
fn a_statement_comes_into_the_inbox_once_however_often_it_is_imported() {
    let mut app = book();
    let before = app.content_digest().unwrap();
    let bytes = fixture("checking.ofx");

    let preview = app
        .preview_statement(&PreviewStatement {
            file: file("checking.ofx", &bytes),
            reading: StatementReading::default(),
            account: None,
        })
        .unwrap();
    assert_eq!(preview.bank_account.as_deref(), Some("000123456789"));
    assert_eq!(preview.account, None, "nothing to go on the first time");
    assert_eq!(preview.lines.len(), 6);
    assert_eq!(
        preview
            .closing
            .as_ref()
            .map(|balance| balance.amount.as_str()),
        Some("3483.05")
    );

    let imported = import(&mut app, "checking.ofx", "Checking");
    assert_eq!(
        (
            imported.added,
            imported.already_imported,
            imported.unreadable
        ),
        (6, 0, 0)
    );
    assert_eq!(inbox(&app, InboxShow::All).total_count, 6);

    // The same file again: nothing new, nothing written.
    let again = import(&mut app, "checking.ofx", "Checking");
    assert_eq!((again.id, again.added), (None, 0));

    // The same lines in a file that differs, as a second download would: the bank's ids
    // say they are already in.
    let crlf = String::from_utf8(bytes.clone())
        .unwrap()
        .replace('\n', "\r\n");
    let second = import_bytes(&mut app, "checking-again.ofx", crlf.as_bytes(), "Checking");
    assert_eq!((second.added, second.already_imported), (0, 6));
    assert_eq!(inbox(&app, InboxShow::All).total_count, 6);

    // The next file naming this bank account is proposed for the same account.
    let next = app
        .preview_statement(&PreviewStatement {
            file: file(
                "december.ofx",
                crlf.replace("20261130", "20261231").as_bytes(),
            ),
            reading: StatementReading::default(),
            account: None,
        })
        .unwrap();
    assert_eq!(
        next.account.map(|account| account.path).as_deref(),
        Some("Assets:Checking")
    );
    assert!(
        next.lines
            .iter()
            .all(|line| line.status == PreviewStatus::AlreadyImported)
    );

    // Undo takes the imports back, the first one included.
    for _ in 0..2 {
        app.dispatch(Command::Undo).unwrap();
    }
    assert_eq!(inbox(&app, InboxShow::All).total_count, 0);
    assert_eq!(app.content_digest().unwrap(), before);
    healthy(&app);
}

#[test]
fn a_statement_in_another_currency_or_into_a_group_is_refused() {
    let mut app = book();
    let refused = app.dispatch(Command::ImportStatement(ImportStatement {
        file: file("camt053-v02.xml", &fixture("camt053-v02.xml")),
        reading: StatementReading::default(),
        account: "Checking".into(),
    }));
    assert_eq!(code(refused), "statement.currency_mismatch");
    let refused = app.dispatch(Command::ImportStatement(ImportStatement {
        file: file("checking.ofx", &fixture("checking.ofx")),
        reading: StatementReading::default(),
        account: "Assets".into(),
    }));
    assert_eq!(code(refused), "statement.placeholder_account");
    let refused = app.dispatch(Command::ImportStatement(ImportStatement {
        file: StatementFile {
            file_name: "x.ofx".into(),
            content: "not base64 at all!".into(),
        },
        reading: StatementReading::default(),
        account: "Checking".into(),
    }));
    assert_eq!(code(refused), "statement.not_base64");
}

// ---------------------------------------------------------------------------------------
// Proposals
// ---------------------------------------------------------------------------------------

#[test]
fn a_line_matches_the_transaction_already_typed_in_and_entering_it_clears_that() {
    let mut app = book();
    let typed = post(
        &mut app,
        "2026-11-03",
        "Corner grocer",
        "Checking",
        "Groceries",
        "54.20",
    );
    import(&mut app, "checking.ofx", "Checking");

    let grocer = line(&app, "CORNER GROCER");
    match &grocer.proposal {
        Proposal::Match(found) => {
            assert_eq!(found.transaction_id, typed);
            assert!(found.confidence >= 75, "{found:?}");
        }
        other => panic!("expected a match, got {other:?}"),
    }
    assert_eq!(grocer.level, ProposalLevel::Ready);
    assert_eq!(grocer.description, "Corner grocer");

    let transactions = app.book_view().unwrap().transaction_count;
    assert_eq!(enter(&mut app, &[&grocer.line_id]), 1);
    assert_eq!(app.book_view().unwrap().transaction_count, transactions);
    let state = app.transaction_view(&typed).unwrap().splits[1].state;
    assert_eq!(state, ReconcileState::Cleared);
    let detail = app.inbox_line_view(&grocer.line_id).unwrap();
    assert_eq!(detail.row.state, LineState::Matched);
    healthy(&app);

    // A match can also be chosen by hand.
    let mut other = book();
    let lunch = post(
        &mut other,
        "2026-11-20",
        "Lunch",
        "Checking",
        "Dining out",
        "12.75",
    );
    import(&mut other, "checking.ofx", "Checking");
    let cafe = line(&other, "SMITH & SONS CAFE");
    assert!(
        !matches!(cafe.proposal, Proposal::Match(_)),
        "eight days apart"
    );
    other
        .dispatch(Command::MatchLine(MatchLine {
            line: cafe.line_id.clone(),
            transaction: lunch.clone(),
        }))
        .unwrap();
    assert_eq!(
        other.inbox_line_view(&cafe.line_id).unwrap().row.state,
        LineState::Matched
    );
    let taken = other.dispatch(Command::MatchLine(MatchLine {
        line: line(&other, "CHECK 1042").line_id,
        transaction: lunch,
    }));
    assert_eq!(code(taken), "inbox.match_amount");
}

#[test]
fn rules_come_first_and_earlier_transactions_teach_the_rest() {
    let mut app = book();
    for day in ["01", "02", "03"] {
        post(
            &mut app,
            &format!("2026-10-{day}"),
            "Payroll Harbour Tools",
            "Salary",
            "Checking",
            "2400.00",
        );
    }
    app.dispatch(Command::CreateRule(rule("\"atm withdrawal\"", "Cash")))
        .unwrap();
    import(&mut app, "checking.ofx", "Checking");

    let atm = line(&app, "ATM WITHDRAWAL");
    match &atm.proposal {
        Proposal::Account(proposed) => {
            assert_eq!(proposed.source, ProposalSource::Rule);
            assert_eq!(proposed.account.path, "Assets:Cash");
            assert_eq!(proposed.rule.as_deref(), Some("\"atm withdrawal\""));
        }
        other => panic!("expected a rule's account, got {other:?}"),
    }
    assert_eq!(atm.level, ProposalLevel::Ready);

    let pay = line(&app, "PAYROLL HARBOUR TOOLS");
    match &pay.proposal {
        Proposal::Account(proposed) => {
            assert_eq!(proposed.source, ProposalSource::Learned);
            assert_eq!(proposed.account.path, "Income:Salary");
            assert_eq!(proposed.examples, 3);
        }
        other => panic!("expected a learned account, got {other:?}"),
    }
    let detail = app.inbox_line_view(&pay.line_id).unwrap();
    assert_eq!(detail.examples[0].description, "Payroll Harbour Tools");

    let cafe = line(&app, "SMITH & SONS CAFE");
    assert!(matches!(cafe.proposal, Proposal::Nothing));
    assert_eq!(cafe.level, ProposalLevel::Choose);
    assert_eq!(
        code(app.dispatch(Command::EnterLines(EnterLines {
            lines: vec![cafe.line_id.clone()],
            ready: false,
            account: None,
        }))),
        "inbox.needs_account"
    );

    // Enter everything ready: the ATM line goes to cash.
    let view = inbox(&app, InboxShow::Ready);
    assert!(view.rows.iter().any(|row| row.payee == "ATM WITHDRAWAL"));
    app.dispatch(Command::EnterLines(EnterLines {
        lines: Vec::new(),
        ready: true,
        account: None,
    }))
    .unwrap();
    let cash = app
        .register_view(&RegisterQuery {
            account: "Cash".into(),
            filter: String::new(),
            offset: 0,
            limit: 10,
            ..Default::default()
        })
        .unwrap();
    assert_eq!(cash.rows.len(), 1);
    assert_eq!(cash.rows[0].description, "ATM WITHDRAWAL");
    assert_eq!(cash.balance, "100.00");
    healthy(&app);
}

#[test]
fn a_transfer_seen_on_both_statements_is_entered_once() {
    let mut app = book();
    import(&mut app, "checking.ofx", "Checking");
    import(&mut app, "savings.ofx", "Savings");
    let out = line(&app, "TRANSFER TO SAVINGS");
    let into = line(&app, "TRANSFER FROM CHECKING");
    match &out.proposal {
        Proposal::Transfer(transfer) => {
            assert_eq!(transfer.line_id, into.line_id);
            assert_eq!(transfer.account.path, "Assets:Savings");
            assert!(transfer.confidence >= 75);
        }
        other => panic!("expected a transfer, got {other:?}"),
    }
    let before = app.book_view().unwrap().transaction_count;
    assert_eq!(enter(&mut app, &[&out.line_id]), 2);
    assert_eq!(app.book_view().unwrap().transaction_count, before + 1);
    let waiting = inbox(&app, InboxShow::All);
    assert!(
        waiting
            .rows
            .iter()
            .all(|row| row.payee != "TRANSFER FROM CHECKING")
    );
    let savings = app
        .register_view(&RegisterQuery {
            account: "Savings".into(),
            filter: String::new(),
            offset: 0,
            limit: 10,
            ..Default::default()
        })
        .unwrap();
    assert_eq!(savings.balance, "500.00");
    assert_eq!(savings.cleared, "500.00");
    healthy(&app);
}

#[test]
fn a_bank_that_changes_its_ids_has_its_lines_marked_as_possible_duplicates() {
    let mut app = book();
    import(&mut app, "checking.ofx", "Checking");
    let renumbered = String::from_utf8(fixture("checking.ofx"))
        .unwrap()
        .replace("<FITID>2026", "<FITID>X2026");
    let second = import_bytes(
        &mut app,
        "renumbered.ofx",
        renumbered.as_bytes(),
        "Checking",
    );
    assert_eq!(second.added, 6);
    let view = inbox(&app, InboxShow::Duplicates);
    assert_eq!(view.duplicates, 6);
    assert_eq!(view.rows.len(), 6);
    match &view.rows[0].proposal {
        Proposal::Duplicate(duplicate) => assert_eq!(duplicate.file_name, "checking.ofx"),
        other => panic!("expected a duplicate, got {other:?}"),
    }
    // Entering all that is ready leaves possible duplicates alone.
    app.dispatch(Command::EnterLines(EnterLines {
        lines: Vec::new(),
        ready: true,
        account: None,
    }))
    .unwrap();
    assert_eq!(inbox(&app, InboxShow::Duplicates).rows.len(), 6);
}

// ---------------------------------------------------------------------------------------
// What the person does with lines
// ---------------------------------------------------------------------------------------

#[test]
fn choosing_dismissing_and_putting_back_each_undo_exactly() {
    let mut app = book();
    import(&mut app, "checking.ofx", "Checking");
    let imported = app.content_digest().unwrap();
    let cafe = line(&app, "SMITH & SONS CAFE");

    app.dispatch(Command::ChooseForLine(ChooseForLine {
        line: cafe.line_id.clone(),
        account: Some("Dining out".into()),
        description: Some("Smith and Sons".into()),
    }))
    .unwrap();
    let chosen = line(&app, "SMITH & SONS CAFE");
    assert_eq!(chosen.level, ProposalLevel::Ready);
    assert_eq!(chosen.description, "Smith and Sons");
    match &chosen.proposal {
        Proposal::Account(proposed) => assert_eq!(proposed.source, ProposalSource::Chosen),
        other => panic!("expected the chosen account, got {other:?}"),
    }
    app.dispatch(Command::Undo).unwrap();
    assert_eq!(app.content_digest().unwrap(), imported);

    let refused = app.dispatch(Command::ChooseForLine(ChooseForLine {
        line: cafe.line_id.clone(),
        account: Some("Checking".into()),
        description: None,
    }));
    assert_eq!(code(refused), "inbox.same_account");
    let refused = app.dispatch(Command::ChooseForLine(ChooseForLine {
        line: cafe.line_id.clone(),
        account: Some("Expenses".into()),
        description: None,
    }));
    assert_eq!(code(refused), "transaction.placeholder_account");

    app.dispatch(Command::DismissLines(LineIds {
        lines: vec![cafe.line_id.clone()],
    }))
    .unwrap();
    assert_eq!(inbox(&app, InboxShow::All).total_count, 5);
    let put_aside = inbox(&app, InboxShow::Dismissed);
    assert_eq!(put_aside.dismissed, 1);
    assert_eq!(put_aside.rows[0].state, LineState::Dismissed);
    let refused = app.dispatch(Command::DismissLines(LineIds {
        lines: vec![cafe.line_id.clone()],
    }));
    assert_eq!(code(refused), "inbox.not_waiting");
    app.dispatch(Command::RestoreLines(LineIds {
        lines: vec![cafe.line_id.clone()],
    }))
    .unwrap();
    assert_eq!(inbox(&app, InboxShow::All).total_count, 6);
    app.dispatch(Command::Undo).unwrap();
    app.dispatch(Command::Undo).unwrap();
    assert_eq!(app.content_digest().unwrap(), imported);
    healthy(&app);
}

#[test]
fn deleting_an_entered_transaction_puts_its_line_back_and_undo_relinks_it() {
    let mut app = book();
    import(&mut app, "checking.ofx", "Checking");
    let cafe = line(&app, "SMITH & SONS CAFE");
    app.dispatch(Command::ChooseForLine(ChooseForLine {
        line: cafe.line_id.clone(),
        account: Some("Dining out".into()),
        description: None,
    }))
    .unwrap();
    enter(&mut app, &[&cafe.line_id]);
    let entered = app.content_digest().unwrap();
    let detail = app.inbox_line_view(&cafe.line_id).unwrap();
    assert_eq!(detail.row.state, LineState::Entered);

    let dining = app
        .register_view(&RegisterQuery {
            account: "Dining out".into(),
            filter: String::new(),
            offset: 0,
            limit: 10,
            ..Default::default()
        })
        .unwrap();
    let id = dining.rows[0].transaction_id.clone();
    app.dispatch(Command::DeleteTransaction(DeleteTransaction {
        id,
        confirm_reconciled: false,
    }))
    .unwrap();
    assert_eq!(line(&app, "SMITH & SONS CAFE").line_id, cafe.line_id);

    app.dispatch(Command::Undo).unwrap();
    assert_eq!(app.content_digest().unwrap(), entered);
    healthy(&app);
}

// ---------------------------------------------------------------------------------------
// CSV layouts
// ---------------------------------------------------------------------------------------

#[test]
fn a_saved_csv_layout_recognises_the_bank_s_next_file() {
    let mut app = book();
    let bytes = fixture("girokonto.csv");
    let preview = app
        .preview_statement(&PreviewStatement {
            file: file("girokonto.csv", &bytes),
            reading: StatementReading::default(),
            account: Some("Checking".into()),
        })
        .unwrap();
    let csv = preview.csv.clone().unwrap();
    assert!(csv.complete);
    assert_eq!(csv.saved, None);
    assert!(matches!(csv.layout.amount, AmountColumns::Signed(_)));
    assert_eq!(preview.new_lines, 3);

    let outcome = app
        .dispatch(Command::SaveCsvLayout(SaveCsvLayout {
            id: None,
            name: "Beispielbank".into(),
            signature: csv.signature.clone(),
            layout: csv.layout.clone(),
        }))
        .unwrap();
    let saved = match outcome.result {
        CommandResult::LayoutSaved(created) => created.id,
        other => panic!("expected a saved layout, got {other:?}"),
    };

    let mut next = String::from_utf8(bytes).unwrap();
    next.push_str("28.11.2026;28.11.2026;Bäckerei Holm;Brot;-4,80;EUR\n");
    let preview = app
        .preview_statement(&PreviewStatement {
            file: file("girokonto-2.csv", next.as_bytes()),
            reading: StatementReading::default(),
            account: Some("Checking".into()),
        })
        .unwrap();
    assert_eq!(
        preview
            .csv
            .unwrap()
            .saved
            .map(|layout| layout.name)
            .as_deref(),
        Some("Beispielbank")
    );
    let imported = import_bytes(&mut app, "girokonto-2.csv", next.as_bytes(), "Checking");
    assert_eq!(imported.added, 4);
    let statements = app.statements_view().unwrap();
    assert_eq!(statements.layouts.len(), 1);
    assert_eq!(statements.layouts[0].id, saved);
    assert_eq!(statements.layouts[0].used, 1);
    assert_eq!(statements.statements[0].waiting, 4);

    // A file read without its layout's amounts cannot be imported.
    let mut layout = statements.layouts[0].layout.clone();
    layout.amount = AmountColumns::Missing;
    let refused = app.dispatch(Command::ImportStatement(ImportStatement {
        file: file("girokonto-3.csv", b"Buchungstag;Betrag\n01.12.2026;-1,00\n"),
        reading: StatementReading {
            layout: Some(layout),
            ..StatementReading::default()
        },
        account: "Checking".into(),
    }));
    assert_eq!(code(refused), "statement.layout_incomplete");
}

// ---------------------------------------------------------------------------------------
// Rules
// ---------------------------------------------------------------------------------------

#[test]
fn rules_are_kept_in_order_tried_out_and_refused_when_unclear() {
    let mut app = book();
    post(
        &mut app,
        "2026-10-12",
        "Corner grocer",
        "Checking",
        "Groceries",
        "20.00",
    );
    import(&mut app, "checking.ofx", "Checking");

    let tried = app
        .test_rule(&TestRule {
            condition: "grocer money:out".into(),
            from_account: Some("Checking".into()),
        })
        .unwrap();
    assert_eq!((tried.waiting, tried.earlier), (1, 1));
    assert_eq!(tried.examples, ["CORNER GROCER"]);

    for (condition, account) in [
        ("grocer", "Groceries"),
        ("cafe", "Dining out"),
        ("atm", "Cash"),
    ] {
        app.dispatch(Command::CreateRule(rule(condition, account)))
            .unwrap();
    }
    let view = app.rules_view().unwrap();
    let order: Vec<&str> = view
        .rules
        .iter()
        .map(|rule| rule.condition.as_str())
        .collect();
    assert_eq!(order, ["grocer", "cafe", "atm"]);
    assert_eq!(view.rules[1].waiting, 1);

    let last = view.rules[2].id.clone();
    app.dispatch(Command::MoveRule(MoveRule {
        id: last.clone(),
        position: 0,
    }))
    .unwrap();
    let order: Vec<String> = app
        .rules_view()
        .unwrap()
        .rules
        .into_iter()
        .map(|rule| rule.condition)
        .collect();
    assert_eq!(order, ["atm", "grocer", "cafe"]);

    app.dispatch(Command::EditRule(EditRule {
        id: last.clone(),
        rule: RuleInput {
            enabled: false,
            ..rule("atm", "Cash")
        },
    }))
    .unwrap();
    assert!(matches!(
        line(&app, "ATM WITHDRAWAL").proposal,
        Proposal::Nothing
    ));
    app.dispatch(Command::DeleteRule(RuleRef { id: last }))
        .unwrap();
    assert_eq!(app.rules_view().unwrap().rules.len(), 2);

    let unclear = app.dispatch(Command::CreateRule(rule("amount>lots", "Groceries")));
    assert_eq!(code(unclear), "rule.condition_unclear");
    let unclear = app.dispatch(Command::CreateRule(rule("account:food", "Groceries")));
    assert_eq!(code(unclear), "rule.condition_unclear");
    let empty = app.dispatch(Command::CreateRule(rule("  ", "Groceries")));
    assert_eq!(code(empty), "rule.condition_required");
    healthy(&app);
}

#[test]
fn the_inbox_filter_looks_at_the_words_and_the_proposed_account() {
    let mut app = book();
    app.dispatch(Command::CreateRule(rule("grocer", "Groceries")))
        .unwrap();
    import(&mut app, "checking.ofx", "Checking");
    let view = app
        .inbox_view(&InboxQuery {
            account: Some("Checking".into()),
            show: InboxShow::All,
            filter: "account:groceries".into(),
            offset: 0,
            limit: 100,
        })
        .unwrap();
    assert_eq!(view.match_count, 1);
    assert_eq!(view.rows[0].payee, "CORNER GROCER");
    let view = app
        .inbox_view(&InboxQuery {
            account: None,
            show: InboxShow::All,
            filter: "amount>500 money:in".into(),
            offset: 0,
            limit: 100,
        })
        .unwrap();
    let payees: Vec<&str> = view.rows.iter().map(|row| row.payee.as_str()).collect();
    assert_eq!(payees, ["PAYROLL HARBOUR TOOLS"]);
    assert_eq!(view.accounts.len(), 1);
    assert_eq!(view.accounts[0].waiting, 6);
}
