//! Rates: a tax rate, a discount, any part of a whole.
//!
//! A rate is kept as an exact fraction of one: a sales tax of 6.5% is 13/200, a discount of
//! 2% is 1/50. Unlike a price it can be nought, since a zero rate is a rate like any other.
//! Applying a rate to an amount is the one place a figure can need rounding, so every
//! application names the rule it rounds by.

use std::fmt;

use crate::amount::Rounding;
use crate::error::ErrorCode;

/// A part of a whole: a fraction of one that is nought or more, kept in its lowest terms.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Rate {
    num: i64,
    den: i64,
}

impl Rate {
    /// Nothing.
    pub const ZERO: Rate = Rate { num: 0, den: 1 };

    /// The most decimal places a percentage is read with. A rate of 8.875% has three; ten
    /// is far more than any tax or discount needs.
    pub const MAX_PERCENT_PLACES: u8 = 10;

    /// A rate of `num` over `den`, put in its lowest terms. The numerator may be nought; the
    /// denominator must be more.
    pub fn new(num: i64, den: i64) -> Result<Rate, RateError> {
        Self::from_wide(i128::from(num), i128::from(den))
    }

    fn from_wide(num: i128, den: i128) -> Result<Rate, RateError> {
        if num < 0 || den <= 0 {
            return Err(RateError::Negative);
        }
        if num == 0 {
            return Ok(Rate::ZERO);
        }
        let divisor = gcd(num.unsigned_abs(), den.unsigned_abs()) as i128;
        let (num, den) = (num / divisor, den / divisor);
        match (i64::try_from(num), i64::try_from(den)) {
            (Ok(num), Ok(den)) => Ok(Rate { num, den }),
            _ => Err(RateError::TooPrecise),
        }
    }

    pub const fn numerator(self) -> i64 {
        self.num
    }

    pub const fn denominator(self) -> i64 {
        self.den
    }

    pub const fn is_zero(self) -> bool {
        self.num == 0
    }

    /// Reads a percentage written as canonical decimal text, such as `6.5` for 6.5%: digits
    /// and at most one full stop, with no sign, grouping or percent sign. It is read exactly,
    /// to at most [`Rate::MAX_PERCENT_PLACES`] decimal places.
    pub fn parse_percent(text: &str) -> Result<Rate, RateError> {
        let invalid = || RateError::Invalid {
            text: text.to_owned(),
        };
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return Err(invalid());
        }
        let (whole, fraction) = trimmed.split_once('.').unwrap_or((trimmed, ""));
        if whole.is_empty() && fraction.is_empty() {
            return Err(invalid());
        }
        if !whole
            .bytes()
            .chain(fraction.bytes())
            .all(|b| b.is_ascii_digit())
        {
            return Err(invalid());
        }
        let fraction = fraction.trim_end_matches('0');
        if fraction.len() > usize::from(Self::MAX_PERCENT_PLACES) || whole.len() > 12 {
            return Err(RateError::TooPrecise);
        }
        let mut num: i128 = 0;
        for digit in whole.bytes().chain(fraction.bytes()) {
            num = num * 10 + i128::from(digit - b'0');
        }
        // A percentage is a hundredth: 6.5% is 65 over 10 over 100.
        let den = 10_i128.pow(fraction.len() as u32) * 100;
        Self::from_wide(num, den)
    }

    /// Reads a rate written as a fraction of one, such as `0.065` for 6.5%, exactly.
    pub fn parse_fraction(text: &str) -> Result<Rate, RateError> {
        let percent = Self::parse_percent(text)?;
        Self::from_wide(i128::from(percent.num) * 100, i128::from(percent.den))
    }

    /// The rate as a percentage in decimal text, such as `6.5`: exact where it ends within
    /// `max_places` decimal places, and rounded half away from nought to them otherwise.
    /// Trailing zeros are left off.
    pub fn to_percent(self, max_places: u8) -> String {
        let max_places = max_places.min(Self::MAX_PERCENT_PLACES);
        let unit = 10_i128.pow(u32::from(max_places));
        let scaled = Rounding::HalfAwayFromZero
            .divide(i128::from(self.num) * 100 * unit, i128::from(self.den))
            .expect("a rate's denominator is never nought");
        let whole = scaled / unit;
        if max_places == 0 {
            return whole.to_string();
        }
        let digits = format!("{:0width$}", scaled % unit, width = usize::from(max_places));
        let kept = digits.trim_end_matches('0');
        if kept.is_empty() {
            whole.to_string()
        } else {
            format!("{whole}.{kept}")
        }
    }

    /// Whether the percentage can be written with at most `places` decimal places and
    /// nothing lost.
    pub fn is_exact_percent_in(self, places: u8) -> bool {
        let places = places.min(Self::MAX_PERCENT_PLACES);
        (i128::from(self.num) * 100 * 10_i128.pow(u32::from(places))) % i128::from(self.den) == 0
    }

    /// Two rates added together: a state's and a city's make the rate charged.
    pub fn plus(self, other: Rate) -> Result<Rate, RateError> {
        Self::from_wide(
            i128::from(self.num) * i128::from(other.den)
                + i128::from(other.num) * i128::from(self.den),
            i128::from(self.den) * i128::from(other.den),
        )
    }

    /// This rate of an amount counted in smallest units, rounded by `rounding`. `None` if the
    /// answer would not fit.
    pub fn of(self, amount: i64, rounding: Rounding) -> Option<i64> {
        let numerator = i128::from(amount).checked_mul(i128::from(self.num))?;
        let value = rounding.divide(numerator, i128::from(self.den))?;
        i64::try_from(value).ok()
    }
}

impl fmt::Debug for Rate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Rate({}/{})", self.num, self.den)
    }
}

impl fmt::Display for Rate {
    /// As a percentage, such as `6.5%`, to as many places as it has, up to ten.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}%", self.to_percent(Self::MAX_PERCENT_PLACES))
    }
}

fn gcd(mut a: u128, mut b: u128) -> u128 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a.max(1)
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum RateError {
    #[error("`{text}` is not a rate")]
    Invalid { text: String },
    #[error("a rate cannot be below nought")]
    Negative,
    #[error("the rate is too precise to keep exactly")]
    TooPrecise,
}

impl ErrorCode for RateError {
    fn code(&self) -> &'static str {
        match self {
            RateError::Invalid { .. } | RateError::Negative => "rate.invalid",
            RateError::TooPrecise => "rate.too_precise",
        }
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    #[test]
    fn reads_percentages_exactly() {
        let rate = Rate::parse_percent("6.5").unwrap();
        assert_eq!((rate.numerator(), rate.denominator()), (13, 200));
        assert_eq!(rate.to_percent(4), "6.5");
        let rate = Rate::parse_percent("8.875").unwrap();
        assert_eq!((rate.numerator(), rate.denominator()), (71, 800));
        assert_eq!(Rate::parse_percent("19").unwrap().to_percent(2), "19");
        assert_eq!(Rate::parse_percent("0").unwrap(), Rate::ZERO);
        assert_eq!(Rate::parse_percent("0.000").unwrap(), Rate::ZERO);
        assert_eq!(Rate::parse_percent(" 7 ").unwrap().to_percent(0), "7");
    }

    #[test]
    fn reads_fractions_of_one_exactly() {
        assert_eq!(
            Rate::parse_fraction("0.065").unwrap(),
            Rate::parse_percent("6.5").unwrap()
        );
        assert_eq!(Rate::parse_fraction("0").unwrap(), Rate::ZERO);
        assert_eq!(Rate::parse_fraction("1").unwrap().to_percent(0), "100");
    }

    #[test]
    fn refuses_what_is_not_a_percentage() {
        for text in ["", ".", "-1", "6,5", "6.5%", "1e2", "abc"] {
            assert!(Rate::parse_percent(text).is_err(), "{text} was read");
        }
        assert_eq!(
            Rate::parse_percent("1.12345678901"),
            Err(RateError::TooPrecise)
        );
        assert_eq!(Rate::new(-1, 2), Err(RateError::Negative));
        assert_eq!(Rate::new(1, 0), Err(RateError::Negative));
    }

    #[test]
    fn adds_parts_and_applies_to_amounts() {
        let state = Rate::parse_percent("6.5").unwrap();
        let city = Rate::parse_percent("3.85").unwrap();
        let both = state.plus(city).unwrap();
        assert_eq!(both.to_percent(4), "10.35");
        // 10.35% of 100.10 is 10.36035, which rounds to 10.36.
        assert_eq!(both.of(10_010, Rounding::HalfAwayFromZero), Some(1_036));
        // Half a cent goes away from nought, either way.
        let half = Rate::parse_percent("50").unwrap();
        assert_eq!(half.of(1, Rounding::HalfAwayFromZero), Some(1));
        assert_eq!(half.of(-1, Rounding::HalfAwayFromZero), Some(-1));
        assert_eq!(Rate::ZERO.of(12_345, Rounding::HalfAwayFromZero), Some(0));
    }

    #[test]
    fn writes_a_rate_that_does_not_end_rounded() {
        let third = Rate::new(1, 3).unwrap();
        assert_eq!(third.to_percent(2), "33.33");
        assert!(!third.is_exact_percent_in(10));
        assert!(Rate::parse_percent("8.875").unwrap().is_exact_percent_in(3));
        assert_eq!(third.to_string(), "33.3333333333%");
    }

    proptest! {
        #[test]
        fn a_percentage_reads_back_as_written(whole in 0u32..200, hundredths in 0u32..100_000) {
            let text = format!("{whole}.{hundredths:05}");
            let rate = Rate::parse_percent(&text).unwrap();
            let back = Rate::parse_percent(&rate.to_percent(5)).unwrap();
            prop_assert_eq!(rate, back);
        }

        #[test]
        fn applying_a_rate_never_moves_more_than_half_a_unit(
            amount in -1_000_000_000i64..1_000_000_000,
            num in 0i64..1_000,
            den in 1i64..1_000,
        ) {
            let rate = Rate::new(num, den).unwrap();
            let applied = rate.of(amount, Rounding::HalfAwayFromZero).unwrap();
            let exact = i128::from(amount) * i128::from(rate.numerator());
            let difference = (i128::from(applied) * i128::from(rate.denominator()) - exact).abs();
            prop_assert!(difference * 2 <= i128::from(rate.denominator()));
        }
    }
}
