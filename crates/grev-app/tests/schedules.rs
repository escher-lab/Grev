//! Schedules, driven the way the interface drives them.

use std::sync::atomic::{AtomicU64, Ordering};

use grev_app::api::{
    Command, CommandResult, EditSchedule, Frequency, RegisterQuery, RepeatView, ScheduleDatesQuery,
    ScheduleDay, ScheduleEntryKind, ScheduleInput, ScheduleRef, ScheduleSplitInput, ScheduledDate,
    ScheduledDates, SchedulesView, WeekendRule,
};
use grev_app::{App, AppError, Environment, Identity, NewBook};
use grev_domain::ErrorCode;
use jiff::Timestamp;
use uuid::Uuid;

/// The clock reads mid-January 2027.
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

fn monthly(day: Option<u8>) -> RepeatView {
    RepeatView {
        every: Frequency::Monthly,
        interval: 1,
        month_day: day,
        weekend: WeekendRule::Keep,
        times: None,
        ends_on: None,
    }
}

fn rent(repeat: RepeatView, entry: ScheduleEntryKind) -> ScheduleInput {
    ScheduleInput {
        description: "Rent".into(),
        number: None,
        notes: None,
        currency: None,
        splits: vec![
            ScheduleSplitInput {
                id: None,
                account: "Expenses:Housing".into(),
                amount: "1450.00".into(),
                memo: None,
            },
            ScheduleSplitInput {
                id: None,
                account: "Assets:Checking".into(),
                amount: "-1450.00".into(),
                memo: None,
            },
        ],
        starts_on: "2027-01-01".into(),
        repeat,
        entry,
        days_ahead: 0,
        enabled: true,
    }
}

fn create(app: &mut App, input: ScheduleInput) -> Result<String, AppError> {
    let outcome = app.dispatch(Command::CreateSchedule(input))?;
    match outcome.result {
        CommandResult::ScheduleCreated(created) => Ok(created.id),
        other => panic!("expected a schedule, got {other:?}"),
    }
}

fn view(app: &App, today: &str) -> SchedulesView {
    app.schedules_view(&ScheduleDay {
        today: Some(today.into()),
    })
    .unwrap()
}

fn dates(schedule: &str, dates: &[&str]) -> ScheduledDates {
    ScheduledDates {
        items: dates
            .iter()
            .map(|date| ScheduledDate {
                schedule: schedule.into(),
                date: (*date).into(),
                amounts: None,
            })
            .collect(),
    }
}

fn enter(app: &mut App, request: ScheduledDates) -> Result<u32, AppError> {
    match app.dispatch(Command::EnterScheduled(request))?.result {
        CommandResult::ScheduledEntered(counted) => Ok(counted.count),
        other => panic!("expected dates entered, got {other:?}"),
    }
}

/// Checking's transactions as (date, description, amount).
fn checking(app: &App) -> Vec<(String, String, String)> {
    app.register_view(&RegisterQuery {
        account: "Assets:Checking".into(),
        filter: String::new(),
        offset: 0,
        limit: 100,
        ..Default::default()
    })
    .unwrap()
    .rows
    .into_iter()
    .map(|row| (row.date, row.description, row.amount))
    .collect()
}

fn assert_healthy(app: &App) {
    let verified = app.verify_view().unwrap();
    assert!(verified.healthy, "{:?}", verified.problems);
}

#[test]
fn a_schedule_s_date_is_entered_as_a_transaction_and_the_schedule_moves_on() {
    let mut app = book();
    let id = create(&mut app, rent(monthly(Some(1)), ScheduleEntryKind::Ask)).unwrap();

    let before = view(&app, "2027-01-15");
    assert_eq!(before.due.len(), 1);
    assert_eq!(
        (before.due[0].date.as_str(), before.due[0].automatic),
        ("2027-01-01", false)
    );
    assert_eq!((before.active, before.upcoming), (1, 1));
    let schedule = &before.schedules[0];
    assert_eq!(
        (schedule.next.as_deref(), schedule.amount.as_str()),
        (Some("2027-01-01"), "1450.00")
    );
    // The bar counts what asks first, by the computer's clock: mid-January 2027.
    assert_eq!(app.book_view().unwrap().due_schedules, 1);

    let digest = app.content_digest().unwrap();
    assert_eq!(enter(&mut app, dates(&id, &["2027-01-01"])).unwrap(), 1);
    assert_eq!(
        checking(&app),
        [("2027-01-01".into(), "Rent".into(), "-1450.00".into())]
    );
    let after = view(&app, "2027-01-15");
    assert!(after.due.is_empty());
    assert_eq!(after.schedules[0].next.as_deref(), Some("2027-02-01"));
    assert_eq!(after.schedules[0].done, 1);
    assert_healthy(&app);

    // One undo takes the transaction back and the schedule with it.
    app.dispatch(Command::Undo).unwrap();
    assert_eq!(app.content_digest().unwrap(), digest);
    assert!(checking(&app).is_empty());
}

#[test]
fn a_date_is_entered_with_other_amounts_or_skipped_and_only_in_turn() {
    let mut app = book();
    let id = create(&mut app, rent(monthly(Some(1)), ScheduleEntryKind::Ask)).unwrap();

    let early = enter(&mut app, dates(&id, &["2027-02-01"])).unwrap_err();
    assert_eq!(early.code(), "schedule.not_next");
    assert_eq!(early.report().details["next"], "2027-01-01");

    let mut changed = dates(&id, &["2027-01-01"]);
    changed.items[0].amounts = Some(vec!["1500.00".into()]);
    assert_eq!(
        enter(&mut app, changed.clone()).unwrap_err().code(),
        "schedule.amounts"
    );
    changed.items[0].amounts = Some(vec!["1500.00".into(), "-1490.00".into()]);
    assert_eq!(
        enter(&mut app, changed.clone()).unwrap_err().code(),
        "transaction.unbalanced"
    );
    changed.items[0].amounts = Some(vec!["1500.00".into(), "-1500.00".into()]);
    enter(&mut app, changed).unwrap();

    let skipped = app
        .dispatch(Command::SkipScheduled(dates(
            &id,
            &["2027-02-01", "2027-03-01"],
        )))
        .unwrap();
    assert!(matches!(
        skipped.result,
        CommandResult::ScheduledSkipped(ref counted) if counted.count == 2
    ));
    assert_eq!(
        checking(&app),
        [("2027-01-01".into(), "Rent".into(), "-1500.00".into())]
    );
    assert_eq!(
        view(&app, "2027-01-15").schedules[0].next.as_deref(),
        Some("2027-04-01")
    );
    assert_healthy(&app);
}

#[test]
fn automatic_schedules_are_entered_when_due_all_in_one_step() {
    let mut app = book();
    let weekly = RepeatView {
        every: Frequency::Weekly,
        interval: 1,
        month_day: None,
        weekend: WeekendRule::Keep,
        times: None,
        ends_on: None,
    };
    let mut groceries = rent(weekly, ScheduleEntryKind::Automatic);
    groceries.description = "Veg box".into();
    groceries.splits[0].account = "Expenses:Groceries".into();
    groceries.splits[0].amount = "25.00".into();
    groceries.splits[1].amount = "-25.00".into();
    create(&mut app, groceries).unwrap();
    create(&mut app, rent(monthly(Some(1)), ScheduleEntryKind::Ask)).unwrap();

    let digest = app.content_digest().unwrap();
    let day = ScheduleDay {
        today: Some("2027-01-22".into()),
    };
    let outcome = app
        .dispatch(Command::EnterDueSchedules(day.clone()))
        .unwrap();
    assert!(matches!(
        outcome.result,
        CommandResult::DueSchedulesEntered(ref counted) if counted.count == 4
    ));
    let dates: Vec<String> = checking(&app).into_iter().map(|row| row.0).collect();
    assert_eq!(
        dates,
        ["2027-01-01", "2027-01-08", "2027-01-15", "2027-01-22"]
    );
    // What asks first still waits.
    let waiting = view(&app, "2027-01-22");
    assert_eq!(waiting.due.len(), 1);
    assert!(!waiting.due[0].automatic);

    // Nothing more is due, and nothing is recorded for it.
    let again = app.dispatch(Command::EnterDueSchedules(day)).unwrap();
    assert!(again.change_set.is_none());
    assert_healthy(&app);

    app.dispatch(Command::Undo).unwrap();
    assert_eq!(app.content_digest().unwrap(), digest);
}

#[test]
fn dates_entered_because_they_fell_due_are_recorded_as_a_count_even_one() {
    let mut app = book();
    create(
        &mut app,
        rent(monthly(Some(1)), ScheduleEntryKind::Automatic),
    )
    .unwrap();
    let outcome = app
        .dispatch(Command::EnterDueSchedules(ScheduleDay {
            today: Some("2027-01-05".into()),
        }))
        .unwrap();
    let recorded = outcome.change_set.unwrap();
    assert_eq!(
        (recorded.command.as_str(), recorded.detail.as_str()),
        ("schedule.enter_due", "1")
    );
}

#[test]
fn days_ahead_bring_a_date_due_early_and_a_count_ends_it() {
    let mut app = book();
    let mut input = rent(
        RepeatView {
            times: Some(2),
            ..monthly(Some(20))
        },
        ScheduleEntryKind::Ask,
    );
    input.days_ahead = 5;
    let id = create(&mut app, input).unwrap();

    assert!(view(&app, "2027-01-14").due.is_empty());
    assert_eq!(view(&app, "2027-01-15").due[0].date, "2027-01-20");

    enter(&mut app, dates(&id, &["2027-01-20", "2027-02-20"])).unwrap();
    let ended = &view(&app, "2027-03-15").schedules[0];
    assert_eq!((ended.next.as_deref(), ended.times_left), (None, Some(0)));
    assert_eq!(view(&app, "2027-03-15").active, 0);
    let refused = enter(&mut app, dates(&id, &["2027-03-20"])).unwrap_err();
    assert_eq!(refused.code(), "schedule.ended");
}

#[test]
fn changing_a_schedule_keeps_the_dates_it_has_done() {
    let mut app = book();
    let id = create(&mut app, rent(monthly(Some(1)), ScheduleEntryKind::Ask)).unwrap();
    enter(&mut app, dates(&id, &["2027-01-01", "2027-02-01"])).unwrap();

    // Moved to the 15th: January's 15th is before the last date done, so the next is
    // February's. Trying the change out says so before it is saved.
    let tried = app
        .schedule_dates(&ScheduleDatesQuery {
            starts_on: "2027-01-01".into(),
            repeat: monthly(Some(15)),
            count: 2,
            schedule: Some(id.clone()),
        })
        .unwrap();
    assert_eq!(tried.dates, ["2027-02-15", "2027-03-15"]);
    app.dispatch(Command::EditSchedule(EditSchedule {
        id: id.clone(),
        schedule: rent(monthly(Some(15)), ScheduleEntryKind::Ask),
    }))
    .unwrap();
    let changed = &view(&app, "2027-02-01").schedules[0];
    assert_eq!(changed.next.as_deref(), Some("2027-02-15"));
    assert_eq!(changed.repeat.month_day, Some(15));

    app.dispatch(Command::DeleteSchedule(ScheduleRef { id }))
        .unwrap();
    assert!(view(&app, "2027-02-01").schedules.is_empty());
    // The transactions it entered stay.
    assert_eq!(checking(&app).len(), 2);
    assert_healthy(&app);
}

#[test]
fn a_schedule_that_could_not_be_entered_is_refused() {
    let mut app = book();
    let refused = |app: &mut App, change: &dyn Fn(&mut ScheduleInput)| {
        let mut input = rent(monthly(Some(1)), ScheduleEntryKind::Ask);
        change(&mut input);
        create(app, input).unwrap_err().code()
    };
    assert_eq!(
        refused(&mut app, &|input| input.description = " ".into()),
        "schedule.description_required"
    );
    assert_eq!(
        refused(&mut app, &|input| {
            input.splits.pop();
        }),
        "schedule.splits_required"
    );
    assert_eq!(
        refused(&mut app, &|input| input.splits[1].amount =
            "-1400.00".into()),
        "transaction.unbalanced"
    );
    assert_eq!(
        refused(&mut app, &|input| input.repeat.interval = 0),
        "schedule.interval"
    );
    assert_eq!(
        refused(&mut app, &|input| input.repeat.ends_on =
            Some("2026-12-31".into())),
        "schedule.ends_before_start"
    );
    assert_eq!(
        refused(&mut app, &|input| input.splits[0].account =
            "Expenses".into()),
        "transaction.placeholder_account"
    );
}

#[test]
fn the_dates_a_way_of_repeating_gives_can_be_tried_out() {
    let app = book();
    let tried = app
        .schedule_dates(&ScheduleDatesQuery {
            starts_on: "2027-01-31".into(),
            repeat: monthly(Some(31)),
            count: 4,
            schedule: None,
        })
        .unwrap();
    assert_eq!(
        tried.dates,
        ["2027-01-31", "2027-02-28", "2027-03-31", "2027-04-30"]
    );
}
