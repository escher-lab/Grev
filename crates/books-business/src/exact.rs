//! Figures typed on a document, kept exactly: a quantity of 0.25 hours, a unit price of 33.333.
//!
//! A document's quantities and prices are never rounded as they are kept. Only a line's amount
//! is, once, when quantity, price and discount are multiplied out, and that rounding names its
//! rule.

use std::fmt;

use books_domain::ErrorCode;

/// A number read from decimal text and kept exactly, as a fraction in its lowest terms. Its
/// denominator always divides a power of ten, so it can always be written back as it was read.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Exact {
    num: i64,
    den: i64,
}

impl Exact {
    pub const ZERO: Exact = Exact { num: 0, den: 1 };
    pub const ONE: Exact = Exact { num: 1, den: 1 };

    /// The most decimal places a figure is read with. A price of 0.0125 has four; ten is far
    /// more than any document needs.
    pub const MAX_PLACES: u8 = 10;

    /// `num` over `den`, put in its lowest terms. The denominator must be more than nought and
    /// divide ten to the power of [`Exact::MAX_PLACES`], as one read from decimal text does.
    pub fn new(num: i64, den: i64) -> Result<Exact, ExactError> {
        if den <= 0 {
            return Err(ExactError::TooPrecise);
        }
        if num == 0 {
            return Ok(Exact::ZERO);
        }
        let divisor = gcd(num.unsigned_abs(), den.unsigned_abs());
        let divisor = i64::try_from(divisor).map_err(|_| ExactError::TooPrecise)?;
        let (num, den) = (num / divisor, den / divisor);
        if 10_000_000_000_i64 % den != 0 {
            return Err(ExactError::TooPrecise);
        }
        Ok(Exact { num, den })
    }

    /// A whole number.
    pub const fn whole(value: i64) -> Exact {
        Exact { num: value, den: 1 }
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

    pub const fn is_negative(self) -> bool {
        self.num < 0
    }

    /// Reads canonical decimal text, such as `12`, `-0.25` or `85.5`: an optional minus sign,
    /// digits and at most one full stop, with at most [`Exact::MAX_PLACES`] decimal places. No
    /// grouping, no currency sign.
    pub fn parse(text: &str) -> Result<Exact, ExactError> {
        let invalid = || ExactError::Invalid {
            text: text.to_owned(),
        };
        let trimmed = text.trim();
        let (negative, digits) = match trimmed.strip_prefix('-') {
            Some(rest) => (true, rest),
            None => (false, trimmed),
        };
        let (whole, fraction) = digits.split_once('.').unwrap_or((digits, ""));
        if whole.is_empty() && fraction.is_empty() {
            return Err(invalid());
        }
        if !whole
            .bytes()
            .chain(fraction.bytes())
            .all(|byte| byte.is_ascii_digit())
        {
            return Err(invalid());
        }
        if fraction.len() > usize::from(Self::MAX_PLACES) {
            return Err(ExactError::TooPrecise);
        }
        let places = u32::try_from(fraction.len()).map_err(|_| ExactError::TooPrecise)?;
        let den = 10_i64.pow(places);
        let joined = format!("{whole}{fraction}");
        let magnitude: i64 = if joined.is_empty() {
            0
        } else {
            joined.parse().map_err(|_| ExactError::TooLarge)?
        };
        Exact::new(if negative { -magnitude } else { magnitude }, den)
    }

    /// The figure as decimal text, exactly, with no more places than it needs: `0.25`, `12`,
    /// `-85.5`.
    pub fn to_decimal(self) -> String {
        // The fewest places whose power of ten the denominator divides: there always is one,
        // within ten, since every figure was made that way.
        let mut places = 0_u32;
        while places < u32::from(Self::MAX_PLACES) && 10_i64.pow(places) % self.den != 0 {
            places += 1;
        }
        let scale = 10_i128.pow(places);
        let value = i128::from(self.num) * (scale / i128::from(self.den));
        let magnitude = value.unsigned_abs();
        let sign = if value < 0 { "-" } else { "" };
        let scale = scale.unsigned_abs();
        if places == 0 {
            return format!("{sign}{magnitude}");
        }
        format!(
            "{sign}{}.{:0width$}",
            magnitude / scale,
            magnitude % scale,
            width = places as usize
        )
    }
}

impl fmt::Display for Exact {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_decimal())
    }
}

#[derive(Clone, PartialEq, Eq, Debug, thiserror::Error)]
pub enum ExactError {
    #[error("`{text}` is not a number")]
    Invalid { text: String },
    #[error("a figure can have at most ten decimal places")]
    TooPrecise,
    #[error("the figure is too large")]
    TooLarge,
}

impl ErrorCode for ExactError {
    fn code(&self) -> &'static str {
        match self {
            ExactError::Invalid { .. } | ExactError::TooPrecise => "invoice.figure",
            ExactError::TooLarge => "invoice.too_large",
        }
    }
}

fn gcd(mut a: u64, mut b: u64) -> u64 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    #[test]
    fn reads_and_writes_figures_exactly() {
        assert_eq!(Exact::parse("85.50").unwrap(), Exact::new(171, 2).unwrap());
        assert_eq!(Exact::parse("85.50").unwrap().to_decimal(), "85.5");
        assert_eq!(Exact::parse("-0.25").unwrap().to_decimal(), "-0.25");
        assert_eq!(Exact::parse("12").unwrap().to_decimal(), "12");
        assert_eq!(Exact::parse(".5").unwrap().to_decimal(), "0.5");
        assert_eq!(
            Exact::parse("0.0000000001").unwrap().to_decimal(),
            "0.0000000001"
        );
        assert_eq!(Exact::parse("-0").unwrap(), Exact::ZERO);
    }

    #[test]
    fn refuses_what_is_not_a_plain_number() {
        for text in ["", ".", "-", "1,5", "1.2.3", "+1", "1e3", "12 hours"] {
            assert!(
                matches!(Exact::parse(text), Err(ExactError::Invalid { .. })),
                "{text}"
            );
        }
        assert_eq!(Exact::parse("0.00000000001"), Err(ExactError::TooPrecise));
        assert_eq!(Exact::new(1, 3), Err(ExactError::TooPrecise));
    }

    proptest! {
        #[test]
        fn any_figure_reads_back_as_it_was_written(num in -1_000_000_000_000_i64..1_000_000_000_000, places in 0_u32..=10) {
            let figure = Exact::new(num, 10_i64.pow(places)).unwrap();
            prop_assert_eq!(Exact::parse(&figure.to_decimal()).unwrap(), figure);
        }
    }
}
