//! Exact amounts.
//!
//! An amount is a whole number of a commodity's smallest unit: cents for a dollar, yen for
//! the yen, a millionth of a share for a fund that trades in six decimal places. Whole
//! numbers add and compare exactly, and the database can sum them directly. Floating
//! point never touches a figure.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::error::ErrorCode;

/// How many decimal places a commodity's smallest unit has: 2 for the dollar, 0 for the yen.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Serialize, Deserialize)]
#[serde(try_from = "u8", into = "u8")]
pub struct Scale(u8);

impl Scale {
    /// At twelve places a 64-bit amount still holds about nine million whole units.
    pub const MAX_PLACES: u8 = 12;

    pub const ZERO: Scale = Scale(0);

    pub fn new(places: u8) -> Result<Self, AmountError> {
        if places > Self::MAX_PLACES {
            Err(AmountError::ScaleTooLarge { places })
        } else {
            Ok(Self(places))
        }
    }

    pub const fn places(self) -> u8 {
        self.0
    }

    /// How many smallest units make one whole unit: 100 at two places.
    pub const fn units_per_whole(self) -> i64 {
        10_i64.pow(self.0 as u32)
    }
}

impl TryFrom<u8> for Scale {
    type Error = AmountError;

    fn try_from(places: u8) -> Result<Self, Self::Error> {
        Self::new(places)
    }
}

impl From<Scale> for u8 {
    fn from(scale: Scale) -> Self {
        scale.0
    }
}

/// A whole number of a commodity's smallest unit.
///
/// An `Amount` does not know which commodity it counts or how many decimal places that
/// commodity has; the account or transaction it belongs to does. Pair it with a [`Scale`]
/// to read or write it as decimal text.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Amount(i64);

impl Amount {
    pub const ZERO: Amount = Amount(0);

    pub const fn from_minor(minor: i64) -> Self {
        Self(minor)
    }

    /// The count of smallest units.
    pub const fn minor(self) -> i64 {
        self.0
    }

    pub const fn is_zero(self) -> bool {
        self.0 == 0
    }

    pub const fn is_negative(self) -> bool {
        self.0 < 0
    }

    /// -1, 0 or 1.
    pub const fn signum(self) -> i64 {
        self.0.signum()
    }

    pub fn checked_add(self, other: Amount) -> Option<Amount> {
        self.0.checked_add(other.0).map(Amount)
    }

    pub fn checked_sub(self, other: Amount) -> Option<Amount> {
        self.0.checked_sub(other.0).map(Amount)
    }

    pub fn checked_neg(self) -> Option<Amount> {
        self.0.checked_neg().map(Amount)
    }

    /// Adds amounts exactly. `None` if the total does not fit, even when the running total
    /// would have wandered out of range and come back.
    pub fn checked_sum<I>(amounts: I) -> Option<Amount>
    where
        I: IntoIterator<Item = Amount>,
    {
        let total: i128 = amounts.into_iter().map(|amount| i128::from(amount.0)).sum();
        i64::try_from(total).ok().map(Amount)
    }

    /// Reads canonical decimal text such as `-54.20`.
    ///
    /// The text is an optional sign, digits, and at most one full stop. It carries no
    /// currency symbol, no grouping and no locale: turning what a person typed into this
    /// form is the interface's job. More decimal places than the commodity has is an
    /// error, never a silent rounding, though trailing zeros are accepted.
    pub fn parse_decimal(text: &str, scale: Scale) -> Result<Amount, AmountError> {
        let invalid = || AmountError::Invalid {
            text: text.to_owned(),
        };

        let (negative, unsigned) = match text.as_bytes().first() {
            None => return Err(AmountError::Empty),
            Some(b'-') => (true, &text[1..]),
            Some(b'+') => (false, &text[1..]),
            Some(_) => (false, text),
        };
        let (whole, fraction) = unsigned.split_once('.').unwrap_or((unsigned, ""));
        if whole.is_empty() && fraction.is_empty() {
            return Err(invalid());
        }
        let all_digits = |part: &str| part.bytes().all(|byte| byte.is_ascii_digit());
        if !all_digits(whole) || !all_digits(fraction) {
            return Err(invalid());
        }

        let places = usize::from(scale.places());
        let fraction = fraction.trim_end_matches('0');
        if fraction.len() > places {
            return Err(AmountError::TooPrecise {
                text: text.to_owned(),
                given: fraction.len(),
                allowed: scale.places(),
            });
        }

        // One past i64::MAX, so that the most negative amount can still be read.
        const LIMIT: i128 = i64::MAX as i128 + 1;
        let mut magnitude: i128 = 0;
        let padding = std::iter::repeat_n(b'0', places - fraction.len());
        for digit in whole.bytes().chain(fraction.bytes()).chain(padding) {
            magnitude = magnitude * 10 + i128::from(digit - b'0');
            if magnitude > LIMIT {
                return Err(AmountError::Overflow);
            }
        }
        let signed = if negative { -magnitude } else { magnitude };
        i64::try_from(signed)
            .map(Amount)
            .map_err(|_| AmountError::Overflow)
    }

    /// Writes canonical decimal text, always with the commodity's full number of places.
    pub fn to_decimal(self, scale: Scale) -> String {
        let unit = scale.units_per_whole().unsigned_abs();
        let magnitude = self.0.unsigned_abs();
        let sign = if self.0 < 0 { "-" } else { "" };
        let whole = magnitude / unit;
        if scale.places() == 0 {
            format!("{sign}{whole}")
        } else {
            let fraction = magnitude % unit;
            let width = usize::from(scale.places());
            format!("{sign}{whole}.{fraction:0width$}")
        }
    }
}

impl Amount {
    /// This amount times `part` over `whole`, rounded by `rounding`: the cost of three shares
    /// of a lot of seven, say. `None` if `whole` is nought or the answer does not fit.
    pub fn share(self, part: i64, whole: i64, rounding: Rounding) -> Option<Amount> {
        if whole == 0 {
            return None;
        }
        let product = i128::from(self.0).checked_mul(i128::from(part))?;
        let divided = rounding.divide(product, i128::from(whole))?;
        i64::try_from(divided).ok().map(Amount)
    }
}

/// How a figure that falls between two smallest units is rounded.
///
/// An exact amount needs rounding only when it is divided: when a price turns shares into
/// money, or a part of a lot's cost is worked out. Each place that rounds names its rule, so
/// the same figures always give the same answer.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Rounding {
    /// To the nearer unit, and exactly halfway away from nought: 0.125 becomes 0.13 and
    /// -0.125 becomes -0.13. The rule for converting amounts, as the interface's own sums
    /// round.
    HalfAwayFromZero,
    /// Toward nought: 0.129 becomes 0.12 and -0.129 becomes -0.12. For share counts after a
    /// split, where a part of a share is not to be made up.
    TowardZero,
}

impl Rounding {
    /// `numerator` over `denominator`, rounded by this rule. `None` if the denominator is
    /// nought.
    pub fn divide(self, numerator: i128, denominator: i128) -> Option<i128> {
        if denominator == 0 {
            return None;
        }
        let (numerator, denominator) = if denominator < 0 {
            (numerator.checked_neg()?, denominator.checked_neg()?)
        } else {
            (numerator, denominator)
        };
        let quotient = numerator / denominator;
        let remainder = numerator % denominator;
        Some(match self {
            Rounding::TowardZero => quotient,
            Rounding::HalfAwayFromZero => {
                // Twice the remainder against the divisor says which side of halfway it is.
                if remainder.unsigned_abs() * 2 >= denominator.unsigned_abs() {
                    quotient + remainder.signum()
                } else {
                    quotient
                }
            }
        })
    }
}

impl fmt::Debug for Amount {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Amount({})", self.0)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum AmountError {
    #[error("an amount is required")]
    Empty,
    #[error("`{text}` is not a number")]
    Invalid { text: String },
    #[error("`{text}` has {given} decimal places, but this commodity allows {allowed}")]
    TooPrecise {
        text: String,
        given: usize,
        allowed: u8,
    },
    #[error("the amount is too large to store")]
    Overflow,
    #[error(
        "a commodity can have at most {} decimal places, not {places}",
        Scale::MAX_PLACES
    )]
    ScaleTooLarge { places: u8 },
}

impl ErrorCode for AmountError {
    fn code(&self) -> &'static str {
        match self {
            AmountError::Empty => "amount.empty",
            AmountError::Invalid { .. } => "amount.invalid",
            AmountError::TooPrecise { .. } => "amount.too_precise",
            AmountError::Overflow => "amount.overflow",
            AmountError::ScaleTooLarge { .. } => "amount.scale_too_large",
        }
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    fn scale(places: u8) -> Scale {
        Scale::new(places).unwrap()
    }

    fn parse(text: &str, places: u8) -> Result<Amount, AmountError> {
        Amount::parse_decimal(text, scale(places))
    }

    #[test]
    fn reads_ordinary_amounts() {
        assert_eq!(parse("54.20", 2), Ok(Amount::from_minor(5420)));
        assert_eq!(parse("-54.2", 2), Ok(Amount::from_minor(-5420)));
        assert_eq!(parse("+7", 2), Ok(Amount::from_minor(700)));
        assert_eq!(parse("1200", 0), Ok(Amount::from_minor(1200)));
        assert_eq!(parse(".5", 2), Ok(Amount::from_minor(50)));
        assert_eq!(parse("3.", 2), Ok(Amount::from_minor(300)));
        assert_eq!(parse("-0", 2), Ok(Amount::ZERO));
        assert_eq!(parse("0.000001", 6), Ok(Amount::from_minor(1)));
    }

    #[test]
    fn accepts_trailing_zeros_beyond_the_scale_because_nothing_is_lost() {
        assert_eq!(parse("1.500", 2), Ok(Amount::from_minor(150)));
        assert_eq!(parse("12.0", 0), Ok(Amount::from_minor(12)));
    }

    #[test]
    fn refuses_to_round() {
        assert_eq!(
            parse("1.005", 2),
            Err(AmountError::TooPrecise {
                text: "1.005".into(),
                given: 3,
                allowed: 2
            })
        );
        assert_eq!(
            parse("0.5", 0),
            Err(AmountError::TooPrecise {
                text: "0.5".into(),
                given: 1,
                allowed: 0
            })
        );
    }

    #[test]
    fn refuses_text_that_is_not_canonical() {
        assert_eq!(parse("", 2), Err(AmountError::Empty));
        for text in [
            "-", ".", "+", "1,000.00", "1.2.3", " 5", "5 ", "1e3", "$5", "--5", "５",
        ] {
            assert_eq!(
                parse(text, 2),
                Err(AmountError::Invalid { text: text.into() }),
                "{text:?}"
            );
        }
    }

    #[test]
    fn reads_the_extremes_and_refuses_what_lies_beyond() {
        assert_eq!(
            parse("92233720368547758.07", 2),
            Ok(Amount::from_minor(i64::MAX))
        );
        assert_eq!(
            parse("-92233720368547758.08", 2),
            Ok(Amount::from_minor(i64::MIN))
        );
        assert_eq!(parse("92233720368547758.08", 2), Err(AmountError::Overflow));
        assert_eq!(
            parse("-92233720368547758.09", 2),
            Err(AmountError::Overflow)
        );
        assert_eq!(parse(&"9".repeat(400), 2), Err(AmountError::Overflow));
    }

    #[test]
    fn writes_every_decimal_place() {
        assert_eq!(Amount::from_minor(5420).to_decimal(scale(2)), "54.20");
        assert_eq!(Amount::from_minor(-5).to_decimal(scale(2)), "-0.05");
        assert_eq!(Amount::from_minor(1200).to_decimal(scale(0)), "1200");
        assert_eq!(Amount::ZERO.to_decimal(scale(3)), "0.000");
        assert_eq!(
            Amount::from_minor(i64::MIN).to_decimal(scale(2)),
            "-92233720368547758.08"
        );
    }

    #[test]
    fn a_scale_has_a_ceiling() {
        assert!(Scale::new(Scale::MAX_PLACES).is_ok());
        assert_eq!(
            Scale::new(Scale::MAX_PLACES + 1),
            Err(AmountError::ScaleTooLarge {
                places: Scale::MAX_PLACES + 1
            })
        );
        assert_eq!(scale(2).units_per_whole(), 100);
        assert_eq!(scale(0).units_per_whole(), 1);
    }

    #[test]
    fn rounding_names_its_rule() {
        let half = Rounding::HalfAwayFromZero;
        let down = Rounding::TowardZero;
        assert_eq!(half.divide(125, 10), Some(13));
        assert_eq!(half.divide(-125, 10), Some(-13));
        assert_eq!(half.divide(124, 10), Some(12));
        assert_eq!(half.divide(125, -10), Some(-13));
        assert_eq!(down.divide(129, 10), Some(12));
        assert_eq!(down.divide(-129, 10), Some(-12));
        assert_eq!(half.divide(1, 0), None);
    }

    #[test]
    fn a_share_of_an_amount_rounds_by_the_rule_given() {
        let cost = Amount::from_minor(1_000);
        assert_eq!(
            cost.share(1, 3, Rounding::HalfAwayFromZero),
            Some(Amount::from_minor(333))
        );
        assert_eq!(
            cost.share(2, 3, Rounding::HalfAwayFromZero),
            Some(Amount::from_minor(667))
        );
        assert_eq!(cost.share(1, 0, Rounding::TowardZero), None);
        assert_eq!(
            Amount::from_minor(i64::MAX).share(2, 1, Rounding::TowardZero),
            None
        );
    }

    #[test]
    fn a_sum_that_leaves_the_range_and_returns_still_fails_safe_or_succeeds_exactly() {
        let max = Amount::from_minor(i64::MAX);
        let one = Amount::from_minor(1);
        let minus_one = Amount::from_minor(-1);
        assert_eq!(Amount::checked_sum([max, one, minus_one]), Some(max));
        assert_eq!(Amount::checked_sum([max, one]), None);
        assert_eq!(Amount::checked_sum(std::iter::empty()), Some(Amount::ZERO));
    }

    proptest! {
        #[test]
        fn decimal_text_round_trips(minor in any::<i64>(), places in 0..=Scale::MAX_PLACES) {
            let amount = Amount::from_minor(minor);
            let text = amount.to_decimal(scale(places));
            prop_assert_eq!(Amount::parse_decimal(&text, scale(places)), Ok(amount));
        }

        #[test]
        fn text_order_never_disagrees_with_numeric_order(
            a in any::<i64>(),
            b in any::<i64>(),
            places in 0..=Scale::MAX_PLACES,
        ) {
            let parsed_a = Amount::parse_decimal(&Amount::from_minor(a).to_decimal(scale(places)), scale(places));
            let parsed_b = Amount::parse_decimal(&Amount::from_minor(b).to_decimal(scale(places)), scale(places));
            prop_assert_eq!(parsed_a.unwrap().cmp(&parsed_b.unwrap()), a.cmp(&b));
        }

        #[test]
        fn arbitrary_text_is_an_answer_or_an_error_but_never_a_panic(
            text in "\\PC{0,40}",
            places in 0..=Scale::MAX_PLACES,
        ) {
            let _ = Amount::parse_decimal(&text, scale(places));
        }

        #[test]
        fn digits_and_a_point_always_read_back_to_the_same_value(
            whole in 0u32..1_000_000,
            fraction in 0u32..100,
        ) {
            let text = format!("{whole}.{fraction:02}");
            let expected = i64::from(whole) * 100 + i64::from(fraction);
            prop_assert_eq!(Amount::parse_decimal(&text, scale(2)), Ok(Amount::from_minor(expected)));
        }

        #[test]
        fn a_sum_agrees_with_wide_arithmetic(values in proptest::collection::vec(any::<i64>(), 0..12)) {
            let wide: i128 = values.iter().map(|value| i128::from(*value)).sum();
            let summed = Amount::checked_sum(values.iter().copied().map(Amount::from_minor));
            prop_assert_eq!(summed.map(Amount::minor), i64::try_from(wide).ok());
        }
    }
}
