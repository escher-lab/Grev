//! The periods a budget plans for: a run of whole months, quarters or years from the first
//! of a month.
//!
//! Which period a date falls in, and which dates a period covers, are calculations on dates
//! alone. A budget's periods are grouped into years of twelve months from its first, so a
//! budget that starts in April has years from April to March.

use jiff::ToSpan;

use crate::Date;
use crate::error::ErrorCode;

/// The most periods a budget can have: twenty years of months.
pub const MAX_PERIODS: u16 = 240;

/// How long each period of a budget is.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum BudgetPeriod {
    Month,
    Quarter,
    Year,
}

impl BudgetPeriod {
    /// How many months a period lasts.
    pub const fn months(self) -> u16 {
        match self {
            BudgetPeriod::Month => 1,
            BudgetPeriod::Quarter => 3,
            BudgetPeriod::Year => 12,
        }
    }

    /// How many periods make a year.
    pub const fn per_year(self) -> u16 {
        12 / self.months()
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            BudgetPeriod::Month => "month",
            BudgetPeriod::Quarter => "quarter",
            BudgetPeriod::Year => "year",
        }
    }

    pub fn from_stored(text: &str) -> Option<Self> {
        match text {
            "month" => Some(BudgetPeriod::Month),
            "quarter" => Some(BudgetPeriod::Quarter),
            "year" => Some(BudgetPeriod::Year),
            _ => None,
        }
    }
}

/// Why a run of periods cannot be made.
#[derive(Clone, PartialEq, Eq, Debug, thiserror::Error)]
pub enum BudgetError {
    #[error("a budget's first period begins on the first of a month, not on {start}")]
    Start { start: Date },
    #[error("a budget has from 1 to {MAX_PERIODS} periods, not {count}")]
    Periods { count: u32 },
}

impl ErrorCode for BudgetError {
    fn code(&self) -> &'static str {
        match self {
            BudgetError::Start { .. } => "budget.start",
            BudgetError::Periods { .. } => "budget.periods",
        }
    }
}

/// A budget's run of periods.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Periods {
    start: Date,
    period: BudgetPeriod,
    count: u16,
}

impl Periods {
    /// From `start`, which must be the first of a month, `count` periods of `period`.
    pub fn new(start: Date, period: BudgetPeriod, count: u32) -> Result<Self, BudgetError> {
        if start.day() != 1 {
            return Err(BudgetError::Start { start });
        }
        let count = u16::try_from(count)
            .ok()
            .filter(|count| (1..=MAX_PERIODS).contains(count))
            .ok_or(BudgetError::Periods { count })?;
        // The last day must be a date there can be.
        let periods = Self {
            start,
            period,
            count,
        };
        periods
            .month_start(u32::from(count) * u32::from(period.months()))
            .ok_or(BudgetError::Periods {
                count: u32::from(count),
            })?;
        Ok(periods)
    }

    pub const fn start(&self) -> Date {
        self.start
    }

    pub const fn period(&self) -> BudgetPeriod {
        self.period
    }

    pub const fn count(&self) -> u16 {
        self.count
    }

    /// The first day of a period, or `None` past the last.
    pub fn first_day(&self, index: u16) -> Option<Date> {
        (index < self.count)
            .then(|| self.month_start(u32::from(index) * u32::from(self.period.months())))
            .flatten()
    }

    /// The last day of a period, or `None` past the last.
    pub fn last_day(&self, index: u16) -> Option<Date> {
        if index >= self.count {
            return None;
        }
        let next = self.month_start((u32::from(index) + 1) * u32::from(self.period.months()))?;
        next.checked_sub(1.day()).ok()
    }

    /// The last day of the last period.
    pub fn end(&self) -> Date {
        self.last_day(self.count - 1)
            .expect("a run of periods is checked to end on a real date when it is made")
    }

    /// The period a date falls in, or `None` if it falls before the first or after the
    /// last.
    pub fn index_of(&self, date: Date) -> Option<u16> {
        if date < self.start {
            return None;
        }
        let months = (i32::from(date.year()) - i32::from(self.start.year())) * 12
            + i32::from(date.month())
            - i32::from(self.start.month());
        let index = u16::try_from(months / i32::from(self.period.months())).ok()?;
        (index < self.count).then_some(index)
    }

    /// The period a date falls in, or the nearest: the first for a date before them all,
    /// the last for one after.
    pub fn nearest(&self, date: Date) -> u16 {
        match self.index_of(date) {
            Some(index) => index,
            None if date < self.start => 0,
            None => self.count - 1,
        }
    }

    /// The periods of the year a period falls in: twelve months from the budget's first,
    /// or from twelve, twenty-four and so on months after it. The last year may be cut
    /// short where the budget ends.
    pub fn year_of(&self, index: u16) -> std::ops::Range<u16> {
        let per_year = self.period.per_year();
        let index = index.min(self.count - 1);
        let first = index - index % per_year;
        first..(first + per_year).min(self.count)
    }

    /// The first of the month so many months after the start.
    fn month_start(&self, months: u32) -> Option<Date> {
        let months = i64::from(months);
        self.start.checked_add(months.months()).ok()
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    fn date(year: i16, month: i8, day: i8) -> Date {
        Date::new(year, month, day).unwrap()
    }

    #[test]
    fn months_run_from_the_first_to_the_last_day_of_each() {
        let periods = Periods::new(date(2027, 1, 1), BudgetPeriod::Month, 12).unwrap();
        assert_eq!(periods.first_day(1), Some(date(2027, 2, 1)));
        assert_eq!(periods.last_day(1), Some(date(2027, 2, 28)));
        assert_eq!(periods.last_day(11), Some(date(2027, 12, 31)));
        assert_eq!(periods.end(), date(2027, 12, 31));
        assert_eq!(periods.first_day(12), None);
        assert_eq!(periods.index_of(date(2027, 2, 28)), Some(1));
        assert_eq!(periods.index_of(date(2026, 12, 31)), None);
        assert_eq!(periods.index_of(date(2028, 1, 1)), None);
        assert_eq!(periods.nearest(date(2026, 6, 1)), 0);
        assert_eq!(periods.nearest(date(2030, 6, 1)), 11);
    }

    #[test]
    fn quarters_and_years_are_three_and_twelve_months() {
        let quarters = Periods::new(date(2027, 4, 1), BudgetPeriod::Quarter, 4).unwrap();
        assert_eq!(quarters.last_day(0), Some(date(2027, 6, 30)));
        assert_eq!(quarters.index_of(date(2028, 3, 31)), Some(3));
        assert_eq!(quarters.end(), date(2028, 3, 31));

        let years = Periods::new(date(2027, 1, 1), BudgetPeriod::Year, 3).unwrap();
        assert_eq!(years.last_day(2), Some(date(2029, 12, 31)));
        assert_eq!(years.index_of(date(2028, 7, 4)), Some(1));
    }

    #[test]
    fn a_year_is_twelve_months_from_the_budget_s_first_and_the_last_may_be_short() {
        let periods = Periods::new(date(2027, 4, 1), BudgetPeriod::Month, 18).unwrap();
        assert_eq!(periods.year_of(0), 0..12);
        assert_eq!(periods.year_of(11), 0..12);
        assert_eq!(periods.year_of(12), 12..18);
        assert_eq!(periods.year_of(40), 12..18);

        let quarters = Periods::new(date(2027, 1, 1), BudgetPeriod::Quarter, 8).unwrap();
        assert_eq!(quarters.year_of(5), 4..8);
        let years = Periods::new(date(2027, 1, 1), BudgetPeriod::Year, 2).unwrap();
        assert_eq!(years.year_of(1), 1..2);
    }

    #[test]
    fn a_run_must_start_on_a_first_and_have_a_sensible_length() {
        assert_eq!(
            Periods::new(date(2027, 1, 15), BudgetPeriod::Month, 12).unwrap_err(),
            BudgetError::Start {
                start: date(2027, 1, 15)
            }
        );
        assert_eq!(
            Periods::new(date(2027, 1, 1), BudgetPeriod::Month, 0)
                .unwrap_err()
                .code(),
            "budget.periods"
        );
        assert!(Periods::new(date(2027, 1, 1), BudgetPeriod::Month, 241).is_err());
        assert!(Periods::new(date(9990, 1, 1), BudgetPeriod::Year, 20).is_err());
    }

    fn period() -> impl Strategy<Value = BudgetPeriod> {
        prop_oneof![
            Just(BudgetPeriod::Month),
            Just(BudgetPeriod::Quarter),
            Just(BudgetPeriod::Year)
        ]
    }

    proptest! {
        #[test]
        fn every_day_in_the_run_falls_in_exactly_the_period_that_covers_it(
            year in 1990_i16..2090,
            month in 1_i8..=12,
            period in period(),
            count in 1_u32..30,
            offset in 0_i64..4_000,
        ) {
            let periods = Periods::new(date(year, month, 1), period, count).unwrap();
            let day = periods.start().checked_add(offset.days()).unwrap();
            match periods.index_of(day) {
                Some(index) => {
                    prop_assert!(periods.first_day(index).unwrap() <= day);
                    prop_assert!(day <= periods.last_day(index).unwrap());
                }
                None => prop_assert!(day > periods.end()),
            }
            // Periods follow one another with no gap and no overlap.
            for index in 1..periods.count() {
                let before = periods.last_day(index - 1).unwrap();
                prop_assert_eq!(before.checked_add(1.day()).unwrap(), periods.first_day(index).unwrap());
            }
        }
    }
}
