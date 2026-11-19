//! When something that repeats falls: every so many days, weeks, months or years from a
//! first date, kept off weekends where asked, until it ends.
//!
//! Every date is counted from the first, never from the one before it. So "monthly on the
//! 31st" falls on the 28th in February and on the 31st again in March, and moving one date
//! off a weekend never moves the next.

use jiff::ToSpan;
use jiff::civil::Weekday;

use crate::Date;
use crate::error::ErrorCode;

/// How often it repeats.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Repeat {
    /// Once only, on the first date.
    Once,
    /// Every `interval` days.
    Days { interval: u16 },
    /// Every `interval` weeks, on the first date's day of the week.
    Weeks { interval: u16 },
    /// Every `interval` months, on a day of the month.
    Months { interval: u16, day: MonthDay },
    /// Every `interval` years, on the first date's day and month: 28 February in a year
    /// without a 29th.
    Years { interval: u16 },
}

/// The day of the month something monthly falls on.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum MonthDay {
    /// This day, or the month's last where the month is shorter.
    Day(u8),
    /// Always the month's last day.
    Last,
}

/// What happens to a date that falls on a Saturday or a Sunday.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum Weekend {
    /// It stays.
    #[default]
    Keep,
    /// It moves to the Friday before.
    Before,
    /// It moves to the Monday after.
    After,
}

impl Weekend {
    pub const fn as_str(self) -> &'static str {
        match self {
            Weekend::Keep => "keep",
            Weekend::Before => "before",
            Weekend::After => "after",
        }
    }

    pub fn from_stored(text: &str) -> Option<Self> {
        match text {
            "keep" => Some(Weekend::Keep),
            "before" => Some(Weekend::Before),
            "after" => Some(Weekend::After),
            _ => None,
        }
    }

    /// The date this rule gives for one that falls as it falls.
    pub fn apply(self, date: Date) -> Date {
        let shift: i64 = match (self, date.weekday()) {
            (Weekend::Before, Weekday::Saturday) => -1,
            (Weekend::Before, Weekday::Sunday) => -2,
            (Weekend::After, Weekday::Saturday) => 2,
            (Weekend::After, Weekday::Sunday) => 1,
            _ => 0,
        };
        date.checked_add(shift.days()).unwrap_or(date)
    }
}

/// When it stops.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum End {
    Never,
    /// After this many dates in all.
    After(u32),
    /// With the last date on or before this one.
    On(Date),
}

/// Why a way of repeating was refused.
#[derive(Clone, PartialEq, Eq, Debug, thiserror::Error)]
pub enum RecurrenceError {
    #[error("something that repeats does so at least every 1 day, week, month or year")]
    Interval,
    #[error("there is no day {day} in any month")]
    MonthDay { day: u8 },
    #[error("it ends on {end}, before it begins on {start}")]
    EndsBeforeStart { start: Date, end: Date },
    #[error("it has to happen at least once")]
    NoTimes,
}

impl ErrorCode for RecurrenceError {
    fn code(&self) -> &'static str {
        match self {
            RecurrenceError::Interval => "schedule.interval",
            RecurrenceError::MonthDay { .. } => "schedule.month_day",
            RecurrenceError::EndsBeforeStart { .. } => "schedule.ends_before_start",
            RecurrenceError::NoTimes => "schedule.no_times",
        }
    }
}

/// The dates something falls on.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Recurrence {
    start: Date,
    repeat: Repeat,
    weekend: Weekend,
    end: End,
    /// For something monthly whose day comes before the first date's in that month, the
    /// dates begin a month later, so that none falls before the first date.
    month_offset: u8,
}

/// The most dates looked through to find one. Daily for 40 years is about 15,000.
const SEARCH_LIMIT: u32 = 1_000_000;

impl Recurrence {
    pub fn new(
        start: Date,
        repeat: Repeat,
        weekend: Weekend,
        end: End,
    ) -> Result<Self, RecurrenceError> {
        let interval = match repeat {
            Repeat::Once => 1,
            Repeat::Days { interval }
            | Repeat::Weeks { interval }
            | Repeat::Months { interval, .. }
            | Repeat::Years { interval } => interval,
        };
        if interval == 0 {
            return Err(RecurrenceError::Interval);
        }
        if let Repeat::Months {
            day: MonthDay::Day(day),
            ..
        } = repeat
            && !(1..=31).contains(&day)
        {
            return Err(RecurrenceError::MonthDay { day });
        }
        match end {
            End::After(0) => return Err(RecurrenceError::NoTimes),
            End::On(last) if last < start => {
                return Err(RecurrenceError::EndsBeforeStart { start, end: last });
            }
            _ => {}
        }
        let month_offset = match repeat {
            Repeat::Months { day, .. } => {
                u8::from(month_from(start, 0, day).is_some_and(|first| first < start))
            }
            _ => 0,
        };
        Ok(Self {
            start,
            repeat,
            weekend,
            end,
            month_offset,
        })
    }

    pub fn start(&self) -> Date {
        self.start
    }

    pub fn repeat(&self) -> Repeat {
        self.repeat
    }

    pub fn weekend(&self) -> Weekend {
        self.weekend
    }

    pub fn end(&self) -> End {
        self.end
    }

    /// The date numbered `index`, counting from 0, or `None` once it has ended.
    pub fn occurrence(&self, index: u32) -> Option<Date> {
        if let End::After(times) = self.end
            && index >= times
        {
            return None;
        }
        let date = self.weekend.apply(self.nominal(index)?);
        match self.end {
            End::On(last) if date > last => None,
            _ => Some(date),
        }
    }

    /// The date as the pattern places it, before any weekend moves it.
    fn nominal(&self, index: u32) -> Option<Date> {
        let index = i64::from(index);
        match self.repeat {
            Repeat::Once => (index == 0).then_some(self.start),
            Repeat::Days { interval } => self
                .start
                .checked_add((index * i64::from(interval)).days())
                .ok(),
            Repeat::Weeks { interval } => self
                .start
                .checked_add((index * i64::from(interval) * 7).days())
                .ok(),
            Repeat::Months { interval, day } => month_from(
                self.start,
                i64::from(self.month_offset) + index * i64::from(interval),
                day,
            ),
            Repeat::Years { interval } => month_from(
                self.start,
                index * i64::from(interval) * 12,
                MonthDay::Day(self.start.day().unsigned_abs()),
            ),
        }
    }

    /// The first date on or after `date`, and its number. `None` if it ends before then.
    pub fn first_from(&self, date: Date) -> Option<(u32, Date)> {
        (0..SEARCH_LIMIT)
            .map_while(|index| self.occurrence(index).map(|found| (index, found)))
            .find(|(_, found)| *found >= date)
    }

    /// How many dates fall on or before `date`.
    pub fn count_through(&self, date: Date) -> u32 {
        (0..SEARCH_LIMIT)
            .map_while(|index| self.occurrence(index))
            .take_while(|found| *found <= date)
            .count() as u32
    }
}

/// The date `months` months on from `start`'s month, on `day`: the day itself, or the
/// month's last where the month is shorter.
fn month_from(start: Date, months: i64, day: MonthDay) -> Option<Date> {
    let total = i64::from(start.year()) * 12 + i64::from(start.month() - 1) + months;
    let year = i16::try_from(total.div_euclid(12)).ok()?;
    let month = i8::try_from(total.rem_euclid(12) + 1).ok()?;
    let last = Date::new(year, month, 1).ok()?.days_in_month();
    let wanted = match day {
        MonthDay::Day(day) => i8::try_from(day).ok()?.min(last),
        MonthDay::Last => last,
    };
    Date::new(year, month, wanted).ok()
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    fn date(year: i16, month: i8, day: i8) -> Date {
        Date::new(year, month, day).unwrap()
    }

    fn dates(recurrence: &Recurrence, count: u32) -> Vec<Date> {
        (0..count)
            .map_while(|index| recurrence.occurrence(index))
            .collect()
    }

    #[test]
    fn monthly_on_the_31st_keeps_to_each_month_and_comes_back_to_the_31st() {
        let monthly = Recurrence::new(
            date(2027, 1, 31),
            Repeat::Months {
                interval: 1,
                day: MonthDay::Day(31),
            },
            Weekend::Keep,
            End::Never,
        )
        .unwrap();
        assert_eq!(
            dates(&monthly, 4),
            [
                date(2027, 1, 31),
                date(2027, 2, 28),
                date(2027, 3, 31),
                date(2027, 4, 30)
            ]
        );
    }

    #[test]
    fn a_day_before_the_first_date_s_starts_the_month_after() {
        let monthly = Recurrence::new(
            date(2027, 1, 20),
            Repeat::Months {
                interval: 1,
                day: MonthDay::Day(15),
            },
            Weekend::Keep,
            End::Never,
        )
        .unwrap();
        assert_eq!(dates(&monthly, 2), [date(2027, 2, 15), date(2027, 3, 15)]);
    }

    #[test]
    fn weekends_move_to_the_friday_before_or_the_monday_after() {
        // 6 March 2027 is a Saturday, 7 March a Sunday.
        assert_eq!(Weekend::Before.apply(date(2027, 3, 6)), date(2027, 3, 5));
        assert_eq!(Weekend::Before.apply(date(2027, 3, 7)), date(2027, 3, 5));
        assert_eq!(Weekend::After.apply(date(2027, 3, 6)), date(2027, 3, 8));
        assert_eq!(Weekend::After.apply(date(2027, 3, 7)), date(2027, 3, 8));
        assert_eq!(Weekend::Keep.apply(date(2027, 3, 6)), date(2027, 3, 6));
        assert_eq!(Weekend::After.apply(date(2027, 3, 8)), date(2027, 3, 8));
    }

    #[test]
    fn a_leap_day_falls_on_the_28th_in_other_years() {
        let yearly = Recurrence::new(
            date(2028, 2, 29),
            Repeat::Years { interval: 1 },
            Weekend::Keep,
            End::Never,
        )
        .unwrap();
        assert_eq!(
            dates(&yearly, 5),
            [
                date(2028, 2, 29),
                date(2029, 2, 28),
                date(2030, 2, 28),
                date(2031, 2, 28),
                date(2032, 2, 29)
            ]
        );
    }

    #[test]
    fn once_is_once_and_ends_are_kept() {
        let once =
            Recurrence::new(date(2027, 5, 1), Repeat::Once, Weekend::Keep, End::Never).unwrap();
        assert_eq!(dates(&once, 3), [date(2027, 5, 1)]);

        let weekly = Recurrence::new(
            date(2027, 5, 3),
            Repeat::Weeks { interval: 2 },
            Weekend::Keep,
            End::On(date(2027, 6, 1)),
        )
        .unwrap();
        assert_eq!(
            dates(&weekly, 10),
            [date(2027, 5, 3), date(2027, 5, 17), date(2027, 5, 31)]
        );
        assert_eq!(
            weekly.first_from(date(2027, 5, 4)),
            Some((1, date(2027, 5, 17)))
        );
        assert_eq!(weekly.first_from(date(2027, 6, 2)), None);
        assert_eq!(weekly.count_through(date(2027, 5, 17)), 2);
    }

    #[test]
    fn impossible_ways_of_repeating_are_refused() {
        let start = date(2027, 1, 1);
        let refused = |repeat, end| Recurrence::new(start, repeat, Weekend::Keep, end).unwrap_err();
        assert_eq!(
            refused(Repeat::Days { interval: 0 }, End::Never),
            RecurrenceError::Interval
        );
        assert_eq!(
            refused(
                Repeat::Months {
                    interval: 1,
                    day: MonthDay::Day(32)
                },
                End::Never
            ),
            RecurrenceError::MonthDay { day: 32 }
        );
        assert_eq!(
            refused(Repeat::Once, End::After(0)),
            RecurrenceError::NoTimes
        );
        assert_eq!(
            refused(Repeat::Once, End::On(date(2026, 12, 31))).code(),
            "schedule.ends_before_start"
        );
    }

    fn repeat() -> impl Strategy<Value = Repeat> {
        prop_oneof![
            Just(Repeat::Once),
            (1_u16..40).prop_map(|interval| Repeat::Days { interval }),
            (1_u16..10).prop_map(|interval| Repeat::Weeks { interval }),
            (
                1_u16..13,
                prop_oneof![(1_u8..=31).prop_map(MonthDay::Day), Just(MonthDay::Last)]
            )
                .prop_map(|(interval, day)| Repeat::Months { interval, day }),
            (1_u16..4).prop_map(|interval| Repeat::Years { interval }),
        ]
    }

    fn weekend() -> impl Strategy<Value = Weekend> {
        prop_oneof![
            Just(Weekend::Keep),
            Just(Weekend::Before),
            Just(Weekend::After)
        ]
    }

    fn start() -> impl Strategy<Value = Date> {
        (2000_i16..2090, 1_i8..=12, 1_i8..=31).prop_map(|(year, month, day)| {
            let last = Date::new(year, month, 1).unwrap().days_in_month();
            Date::new(year, month, day.min(last)).unwrap()
        })
    }

    proptest! {
        #[test]
        fn dates_never_go_back_and_rise_when_left_where_they_fall(
            start in start(),
            repeat in repeat(),
            weekend in weekend(),
        ) {
            let recurrence = Recurrence::new(start, repeat, weekend, End::Never).unwrap();
            let found = dates(&recurrence, 60);
            for pair in found.windows(2) {
                prop_assert!(pair[0] <= pair[1], "{pair:?}");
                if weekend == Weekend::Keep {
                    prop_assert!(pair[0] < pair[1], "{pair:?}");
                }
            }
            if weekend == Weekend::Keep {
                prop_assert!(found.iter().all(|date| *date >= start));
            }
        }

        #[test]
        fn monthly_dates_stay_in_their_month_on_their_day_or_its_last(
            start in start(),
            interval in 1_u16..13,
            day in 1_u8..=31,
        ) {
            let repeat = Repeat::Months { interval, day: MonthDay::Day(day) };
            let recurrence = Recurrence::new(start, repeat, Weekend::Keep, End::Never).unwrap();
            let found = dates(&recurrence, 30);
            for pair in found.windows(2) {
                let months = (i64::from(pair[1].year()) * 12 + i64::from(pair[1].month()))
                    - (i64::from(pair[0].year()) * 12 + i64::from(pair[0].month()));
                prop_assert_eq!(months, i64::from(interval));
            }
            for date in found {
                let wanted = i8::try_from(day).unwrap().min(date.days_in_month());
                prop_assert_eq!(date.day(), wanted);
            }
        }

        #[test]
        fn dates_kept_off_weekends_are_never_on_one(
            start in start(),
            repeat in repeat(),
            weekend in prop_oneof![Just(Weekend::Before), Just(Weekend::After)],
        ) {
            let recurrence = Recurrence::new(start, repeat, weekend, End::Never).unwrap();
            for date in dates(&recurrence, 60) {
                prop_assert!(
                    !matches!(date.weekday(), Weekday::Saturday | Weekday::Sunday),
                    "{date}"
                );
            }
        }

        #[test]
        fn a_count_or_an_end_date_ends_it(
            start in start(),
            repeat in repeat(),
            weekend in weekend(),
            times in 1_u32..30,
            days in 0_i64..2_000,
        ) {
            let counted = Recurrence::new(start, repeat, weekend, End::After(times)).unwrap();
            let found = dates(&counted, times + 10);
            let expected = if repeat == Repeat::Once { 1 } else { times as usize };
            prop_assert_eq!(found.len(), expected);

            let last = start.checked_add(days.days()).unwrap();
            let ending = Recurrence::new(start, repeat, weekend, End::On(last)).unwrap();
            let found = dates(&ending, 3_000);
            prop_assert!(found.iter().all(|date| *date <= last));
            prop_assert!(ending.occurrence(found.len() as u32).is_none());
        }

        #[test]
        fn the_first_date_from_any_day_is_the_one_a_count_would_reach(
            start in start(),
            repeat in repeat(),
            weekend in weekend(),
            days in 0_i64..800,
        ) {
            let recurrence = Recurrence::new(start, repeat, weekend, End::Never).unwrap();
            let from = start.checked_add(days.days()).unwrap();
            if let Some((index, date)) = recurrence.first_from(from) {
                prop_assert!(date >= from);
                prop_assert_eq!(recurrence.occurrence(index), Some(date));
                if index > 0 {
                    prop_assert!(recurrence.occurrence(index - 1).unwrap() < from);
                }
            }
        }
    }
}
