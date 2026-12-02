//! When payment is due, and until when paying early earns a discount.
//!
//! Terms come in two kinds, as GnuCash's do. So many days after the document's date, such as
//! 30 days net. Or a day of the next month: the 10th of the month after, unless the document is
//! dated after the cutoff day, when it is the 10th of the month after that. A cutoff of nought
//! or less counts back from the month's last day, so -3 means three days before it ends.

use books_domain::{Date, Rate};
use jiff::ToSpan;

/// The two ways of saying when payment is due.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TermsKind {
    /// So many days after the document's date.
    Days,
    /// A day of the next month, or of the month after for a date past the cutoff.
    NextMonth,
}

impl TermsKind {
    pub const fn code(self) -> &'static str {
        match self {
            TermsKind::Days => "days",
            TermsKind::NextMonth => "next_month",
        }
    }

    pub fn from_code(code: &str) -> Option<TermsKind> {
        match code {
            "days" => Some(TermsKind::Days),
            "next_month" => Some(TermsKind::NextMonth),
            _ => None,
        }
    }
}

/// When payment is due, and an early-payment discount where there is one.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Terms {
    pub kind: TermsKind,
    /// How many days after the date, or which day of the month.
    pub due: i32,
    /// For [`TermsKind::NextMonth`]: the last day of a month whose documents fall due the next
    /// month. Nought or less counts back from the month's end.
    pub cutoff: i32,
    /// How many days the discount holds for, or the day of the month it holds until. Nought
    /// for no discount.
    pub discount_days: i32,
    /// The discount, as a fraction of the amount due.
    pub discount: Rate,
}

impl Terms {
    /// Terms checked for sense: a day of the month between 1 and 31, a number of days no more
    /// than ten years, a cutoff within a month, and a discount that ends by the due date.
    pub fn new(
        kind: TermsKind,
        due: i32,
        cutoff: i32,
        discount_days: i32,
        discount: Rate,
    ) -> Result<Terms, TermsError> {
        match kind {
            TermsKind::Days if !(0..=3660).contains(&due) => return Err(TermsError::Days),
            TermsKind::NextMonth if !(1..=31).contains(&due) => return Err(TermsError::Day),
            _ => {}
        }
        if !(-31..=31).contains(&cutoff) {
            return Err(TermsError::Cutoff);
        }
        let has_discount = !discount.is_zero();
        if has_discount {
            if discount_days <= 0 || discount_days > due {
                return Err(TermsError::DiscountDays);
            }
            if discount.numerator() >= discount.denominator() {
                return Err(TermsError::Discount);
            }
        } else if discount_days != 0 {
            return Err(TermsError::DiscountDays);
        }
        Ok(Terms {
            kind,
            due,
            cutoff,
            discount_days,
            discount,
        })
    }

    /// When a document dated `date` falls due.
    pub fn due_on(&self, date: Date) -> Date {
        self.day_after(date, self.due)
    }

    /// The last day paying earns the discount, or `None` where there is no discount.
    pub fn discount_until(&self, date: Date) -> Option<Date> {
        (!self.discount.is_zero()).then(|| self.day_after(date, self.discount_days))
    }

    fn day_after(&self, date: Date, days: i32) -> Date {
        match self.kind {
            TermsKind::Days => date.saturating_add(i64::from(days).days()),
            TermsKind::NextMonth => {
                let last = i32::from(date.days_in_month());
                let cutoff = if self.cutoff <= 0 {
                    last + self.cutoff
                } else {
                    self.cutoff.min(last)
                };
                let months_on = if i32::from(date.day()) <= cutoff {
                    1
                } else {
                    2
                };
                let month = date
                    .first_of_month()
                    .saturating_add(i64::from(months_on).months());
                let day = days.clamp(1, i32::from(month.days_in_month()));
                month.saturating_add(i64::from(day - 1).days())
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum TermsError {
    #[error("the number of days must be between 0 and 3,660")]
    Days,
    #[error("the day of the month must be between 1 and 31")]
    Day,
    #[error("the cutoff must be a day of the month, or a number of days back from its end")]
    Cutoff,
    #[error("an early-payment discount needs a number of days, no more than the days to pay")]
    DiscountDays,
    #[error("an early-payment discount must be less than the whole amount")]
    Discount,
}

impl books_domain::ErrorCode for TermsError {
    fn code(&self) -> &'static str {
        "terms.invalid"
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    fn date(text: &str) -> Date {
        text.parse().unwrap()
    }

    fn days(due: i32) -> Terms {
        Terms::new(TermsKind::Days, due, 0, 0, Rate::ZERO).unwrap()
    }

    fn next_month(due: i32, cutoff: i32) -> Terms {
        Terms::new(TermsKind::NextMonth, due, cutoff, 0, Rate::ZERO).unwrap()
    }

    #[test]
    fn days_after_the_date() {
        assert_eq!(days(30).due_on(date("2027-01-15")), date("2027-02-14"));
        assert_eq!(days(0).due_on(date("2027-01-15")), date("2027-01-15"));
        assert_eq!(days(14).due_on(date("2027-12-25")), date("2028-01-08"));
    }

    #[test]
    fn a_day_of_the_next_month_or_the_one_after_past_the_cutoff() {
        // Due on the 10th of next month for anything dated up to the 25th.
        let terms = next_month(10, 25);
        assert_eq!(terms.due_on(date("2027-01-25")), date("2027-02-10"));
        assert_eq!(terms.due_on(date("2027-01-26")), date("2027-03-10"));
        // The month's last day, whatever the month: the cutoff counts back from its end.
        let terms = next_month(31, 0);
        assert_eq!(terms.due_on(date("2027-01-31")), date("2027-02-28"));
        assert_eq!(terms.due_on(date("2028-01-15")), date("2028-02-29"));
        // Three days before the month ends.
        let terms = next_month(15, -3);
        assert_eq!(terms.due_on(date("2027-02-25")), date("2027-03-15"));
        assert_eq!(terms.due_on(date("2027-02-26")), date("2027-04-15"));
        // December rolls into the next year.
        assert_eq!(
            next_month(5, 31).due_on(date("2027-12-20")),
            date("2028-01-05")
        );
    }

    #[test]
    fn an_early_payment_discount_holds_until_its_day() {
        let terms = Terms::new(
            TermsKind::Days,
            30,
            0,
            10,
            Rate::parse_percent("2").unwrap(),
        )
        .unwrap();
        assert_eq!(
            terms.discount_until(date("2027-01-15")),
            Some(date("2027-01-25"))
        );
        assert_eq!(days(30).discount_until(date("2027-01-15")), None);
    }

    #[test]
    fn terms_that_make_no_sense_are_refused() {
        let two = Rate::parse_percent("2").unwrap();
        assert_eq!(
            Terms::new(TermsKind::NextMonth, 0, 0, 0, Rate::ZERO),
            Err(TermsError::Day)
        );
        assert_eq!(
            Terms::new(TermsKind::Days, -1, 0, 0, Rate::ZERO),
            Err(TermsError::Days)
        );
        assert_eq!(
            Terms::new(TermsKind::Days, 30, 0, 40, two),
            Err(TermsError::DiscountDays)
        );
        assert_eq!(
            Terms::new(
                TermsKind::Days,
                30,
                0,
                10,
                Rate::parse_percent("100").unwrap()
            ),
            Err(TermsError::Discount)
        );
        assert_eq!(
            Terms::new(TermsKind::Days, 30, 0, 10, Rate::ZERO),
            Err(TermsError::DiscountDays)
        );
    }

    proptest! {
        #[test]
        fn next_month_is_always_one_or_two_months_on_on_a_real_day(
            year in 2000i16..2100,
            month in 1i8..=12,
            day in 1i8..=28,
            due in 1i32..=31,
            cutoff in -31i32..=31,
        ) {
            let date = Date::new(year, month, day).unwrap();
            let due_on = next_month(due, cutoff).due_on(date);
            let months = (i32::from(due_on.year()) - i32::from(year)) * 12
                + i32::from(due_on.month()) - i32::from(month);
            prop_assert!(months == 1 || months == 2);
            prop_assert!(i32::from(due_on.day()) <= due);
            prop_assert!(due_on > date);
        }
    }
}
