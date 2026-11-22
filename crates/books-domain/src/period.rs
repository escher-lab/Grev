//! The dates a report covers: the financial year, the months, quarters and years counted
//! from its start, and the runs of dates a report asks for by name, such as "last quarter".
//!
//! Every period is counted from the day the financial year starts on. A year that starts on
//! the first of a month has calendar months; one that starts on 6 April has months from the
//! 6th to the 5th, as the UK's tax months run, and quarters and years to match. The day a
//! year starts on is at most the 28th, so that every month has it.

use std::fmt;

use jiff::ToSpan;

use crate::Date;
use crate::error::ErrorCode;

/// The most periods a report shows side by side: two years of months.
pub const MAX_COLUMNS: usize = 24;

/// Why dates for a report cannot be had.
#[derive(Clone, PartialEq, Eq, Debug, thiserror::Error)]
pub enum PeriodError {
    #[error(
        "a financial year starts on a month and a day up to the 28th, written MM-DD, not `{text}`"
    )]
    YearStart { text: String },
    #[error("a report's dates run forwards, but {from} is after {to}")]
    Backwards { from: Date, to: Date },
    #[error("a report shows at most {most} periods side by side")]
    TooManyColumns { most: usize },
}

impl ErrorCode for PeriodError {
    fn code(&self) -> &'static str {
        match self {
            PeriodError::YearStart { .. } => "report.year_start",
            PeriodError::Backwards { .. } => "report.dates",
            PeriodError::TooManyColumns { .. } => "report.too_many_columns",
        }
    }
}

/// The month and day a financial year starts on.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct YearStart {
    month: i8,
    day: i8,
}

impl Default for YearStart {
    fn default() -> Self {
        Self::JANUARY
    }
}

impl YearStart {
    /// The calendar year.
    pub const JANUARY: YearStart = YearStart { month: 1, day: 1 };

    pub fn new(month: i8, day: i8) -> Result<Self, PeriodError> {
        if (1..=12).contains(&month) && (1..=28).contains(&day) {
            Ok(Self { month, day })
        } else {
            Err(PeriodError::YearStart {
                text: format!("{month:02}-{day:02}"),
            })
        }
    }

    /// Reads `MM-DD`.
    pub fn parse(text: &str) -> Result<Self, PeriodError> {
        let wrong = || PeriodError::YearStart {
            text: text.to_owned(),
        };
        let (month, day) = text.trim().split_once('-').ok_or_else(wrong)?;
        let number = |part: &str| -> Option<i8> {
            (part.len() == 2 && part.bytes().all(|b| b.is_ascii_digit()))
                .then(|| part.parse().ok())
                .flatten()
        };
        let (Some(month), Some(day)) = (number(month), number(day)) else {
            return Err(wrong());
        };
        Self::new(month, day).map_err(|_| wrong())
    }

    pub const fn month(&self) -> i8 {
        self.month
    }

    pub const fn day(&self) -> i8 {
        self.day
    }

    /// The financial year that `date` falls in.
    pub fn year_of(&self, date: Date) -> DateRange {
        period_containing(*self, Step::Year, date)
    }
}

impl fmt::Display for YearStart {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:02}-{:02}", self.month, self.day)
    }
}

/// A run of dates, both ends included.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct DateRange {
    pub from: Date,
    pub to: Date,
}

impl DateRange {
    pub fn new(from: Date, to: Date) -> Result<Self, PeriodError> {
        if from > to {
            return Err(PeriodError::Backwards { from, to });
        }
        Ok(Self { from, to })
    }

    /// How many days it covers.
    pub fn days(&self) -> i64 {
        i64::from((self.to - self.from).get_days()) + 1
    }

    pub fn contains(&self, date: Date) -> bool {
        self.from <= date && date <= self.to
    }
}

/// How long each period of a report is.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Step {
    Month,
    Quarter,
    Year,
}

impl Step {
    pub const fn months(self) -> i32 {
        match self {
            Step::Month => 1,
            Step::Quarter => 3,
            Step::Year => 12,
        }
    }
}

/// The first day of the month period `date` falls in: the year's starting day of this month,
/// or of the month before.
fn month_start(start: YearStart, date: Date) -> Date {
    let candidate = Date::new(date.year(), date.month(), start.day)
        .expect("every month has a day up to the 28th");
    if date.day() >= start.day {
        candidate
    } else {
        candidate
            .checked_sub(1.month())
            .expect("a month before a date there can be is a date there can be")
    }
}

/// The period of `step`, counted from the financial year's start, that `date` falls in.
pub fn period_containing(start: YearStart, step: Step, date: Date) -> DateRange {
    let month = month_start(start, date);
    let offset = (i32::from(month.month()) - i32::from(start.month)).rem_euclid(step.months());
    let from = month
        .checked_sub(offset.months())
        .expect("months back from a real date are real dates");
    let to = from
        .checked_add(step.months().months())
        .and_then(|next| next.checked_sub(1.day()))
        .unwrap_or(Date::MAX);
    DateRange { from, to }
}

/// The periods of `step` that `range` covers, each cut to the range: the first and last may
/// be parts of periods. Refused past [`MAX_COLUMNS`].
pub fn periods(
    start: YearStart,
    step: Step,
    range: DateRange,
) -> Result<Vec<DateRange>, PeriodError> {
    let mut found = Vec::new();
    let mut period = period_containing(start, step, range.from);
    loop {
        if found.len() == MAX_COLUMNS {
            return Err(PeriodError::TooManyColumns { most: MAX_COLUMNS });
        }
        found.push(DateRange {
            from: period.from.max(range.from),
            to: period.to.min(range.to),
        });
        if period.to >= range.to {
            return Ok(found);
        }
        let Some(next) = period.to.checked_add(1.day()).ok() else {
            return Ok(found);
        };
        period = period_containing(start, step, next);
    }
}

/// A run of dates a report can ask for by name, worked out from today.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Preset {
    Today,
    ThisMonth,
    LastMonth,
    ThisQuarter,
    LastQuarter,
    ThisYear,
    LastYear,
    /// From the start of this financial year to today.
    YearToDate,
    /// This month and the eleven before it.
    Last12Months,
}

impl Preset {
    pub fn range(self, start: YearStart, today: Date) -> DateRange {
        let before = |step: Step| {
            let this = period_containing(start, step, today);
            let previous = this.from.checked_sub(1.day()).unwrap_or(this.from);
            period_containing(start, step, previous)
        };
        match self {
            Preset::Today => DateRange {
                from: today,
                to: today,
            },
            Preset::ThisMonth => period_containing(start, Step::Month, today),
            Preset::LastMonth => before(Step::Month),
            Preset::ThisQuarter => period_containing(start, Step::Quarter, today),
            Preset::LastQuarter => before(Step::Quarter),
            Preset::ThisYear => period_containing(start, Step::Year, today),
            Preset::LastYear => before(Step::Year),
            Preset::YearToDate => DateRange {
                from: period_containing(start, Step::Year, today).from,
                to: today,
            },
            Preset::Last12Months => {
                let this = period_containing(start, Step::Month, today);
                DateRange {
                    from: this.from.checked_sub(11.months()).unwrap_or(this.from),
                    to: this.to,
                }
            }
        }
    }
}

/// What a report's figures are set against.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Compare {
    /// The period before: the year, quarter or month before when the dates are one of those,
    /// else as many days just before.
    Previous,
    /// The same dates a year before.
    YearBefore,
}

impl Compare {
    pub fn range(self, start: YearStart, range: DateRange) -> DateRange {
        match self {
            Compare::YearBefore => DateRange {
                from: range.from.checked_sub(1.year()).unwrap_or(range.from),
                to: range.to.checked_sub(1.year()).unwrap_or(range.to),
            },
            Compare::Previous => {
                for step in [Step::Year, Step::Quarter, Step::Month] {
                    if period_containing(start, step, range.from) == range {
                        let previous = range.from.checked_sub(1.day()).unwrap_or(range.from);
                        return period_containing(start, step, previous);
                    }
                }
                let days = range.days();
                DateRange {
                    from: range.from.checked_sub(days.days()).unwrap_or(range.from),
                    to: range.from.checked_sub(1.day()).unwrap_or(range.from),
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    fn day(year: i16, month: i8, day: i8) -> Date {
        Date::new(year, month, day).unwrap()
    }

    fn range(from: Date, to: Date) -> DateRange {
        DateRange::new(from, to).unwrap()
    }

    #[test]
    fn a_year_start_is_read_and_written_as_month_and_day() {
        let april = YearStart::parse("04-06").unwrap();
        assert_eq!((april.month(), april.day()), (4, 6));
        assert_eq!(april.to_string(), "04-06");
        for wrong in ["4-6", "13-01", "02-29", "01-31", "", "04/06", "ab-cd"] {
            assert!(YearStart::parse(wrong).is_err(), "{wrong}");
        }
    }

    #[test]
    fn a_calendar_year_has_calendar_months_quarters_and_years() {
        let year = YearStart::JANUARY;
        let date = day(2026, 5, 17);
        assert_eq!(
            period_containing(year, Step::Month, date),
            range(day(2026, 5, 1), day(2026, 5, 31))
        );
        assert_eq!(
            period_containing(year, Step::Quarter, date),
            range(day(2026, 4, 1), day(2026, 6, 30))
        );
        assert_eq!(
            year.year_of(date),
            range(day(2026, 1, 1), day(2026, 12, 31))
        );
    }

    #[test]
    fn a_tax_year_from_6_april_has_months_from_the_6th() {
        let year = YearStart::parse("04-06").unwrap();
        let date = day(2026, 1, 3);
        assert_eq!(
            period_containing(year, Step::Month, date),
            range(day(2025, 12, 6), day(2026, 1, 5))
        );
        assert_eq!(
            period_containing(year, Step::Quarter, date),
            range(day(2025, 10, 6), day(2026, 1, 5))
        );
        assert_eq!(year.year_of(date), range(day(2025, 4, 6), day(2026, 4, 5)));
    }

    #[test]
    fn periods_are_cut_to_the_dates_asked_for() {
        let found = periods(
            YearStart::JANUARY,
            Step::Month,
            range(day(2026, 1, 15), day(2026, 3, 10)),
        )
        .unwrap();
        assert_eq!(
            found,
            [
                range(day(2026, 1, 15), day(2026, 1, 31)),
                range(day(2026, 2, 1), day(2026, 2, 28)),
                range(day(2026, 3, 1), day(2026, 3, 10)),
            ]
        );
        assert_eq!(
            periods(
                YearStart::JANUARY,
                Step::Month,
                range(day(2020, 1, 1), day(2026, 1, 1))
            ),
            Err(PeriodError::TooManyColumns { most: MAX_COLUMNS })
        );
    }

    #[test]
    fn presets_follow_the_financial_year() {
        let year = YearStart::parse("07-01").unwrap();
        let today = day(2026, 11, 21);
        assert_eq!(
            Preset::ThisYear.range(year, today),
            range(day(2026, 7, 1), day(2027, 6, 30))
        );
        assert_eq!(
            Preset::LastYear.range(year, today),
            range(day(2025, 7, 1), day(2026, 6, 30))
        );
        assert_eq!(
            Preset::YearToDate.range(year, today),
            range(day(2026, 7, 1), today)
        );
        assert_eq!(
            Preset::LastQuarter.range(year, today),
            range(day(2026, 7, 1), day(2026, 9, 30))
        );
        assert_eq!(
            Preset::LastMonth.range(YearStart::JANUARY, day(2026, 1, 9)),
            range(day(2025, 12, 1), day(2025, 12, 31))
        );
        assert_eq!(
            Preset::Last12Months.range(YearStart::JANUARY, today),
            range(day(2025, 12, 1), day(2026, 11, 30))
        );
    }

    #[test]
    fn the_previous_period_is_the_one_before_or_as_many_days_before() {
        let year = YearStart::JANUARY;
        assert_eq!(
            Compare::Previous.range(year, range(day(2026, 1, 1), day(2026, 12, 31))),
            range(day(2025, 1, 1), day(2025, 12, 31))
        );
        assert_eq!(
            Compare::Previous.range(year, range(day(2026, 3, 1), day(2026, 3, 31))),
            range(day(2026, 2, 1), day(2026, 2, 28))
        );
        assert_eq!(
            Compare::Previous.range(year, range(day(2026, 3, 10), day(2026, 3, 19))),
            range(day(2026, 2, 28), day(2026, 3, 9))
        );
        assert_eq!(
            Compare::YearBefore.range(year, range(day(2024, 2, 1), day(2024, 2, 29))),
            range(day(2023, 2, 1), day(2023, 2, 28))
        );
    }

    proptest! {
        #[test]
        fn every_date_falls_in_exactly_one_period_of_each_kind(
            month in 1_i8..=12, start_day in 1_i8..=28, offset in 0_i64..20_000
        ) {
            let year = YearStart::new(month, start_day).unwrap();
            let date = day(2000, 1, 1).checked_add(offset.days()).unwrap();
            for step in [Step::Month, Step::Quarter, Step::Year] {
                let period = period_containing(year, step, date);
                prop_assert!(period.contains(date));
                // The next period starts the day after this one ends.
                let next = period_containing(year, step, period.to.checked_add(1.day()).unwrap());
                prop_assert_eq!(next.from, period.to.checked_add(1.day()).unwrap());
                prop_assert_eq!(next.from.day(), start_day);
            }
        }
    }
}
