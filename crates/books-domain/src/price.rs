//! Prices and exchange rates.
//!
//! A price says what one whole unit of a commodity is worth in a currency: one share of NWT
//! is worth 187.45 dollars, one euro 1.0823 dollars. It is kept as an exact fraction, so a
//! rate read as `1.0823` stays 10823/10000, and a rate worked out through a third currency
//! loses nothing. Turning a price into an amount is the one place a figure can need
//! rounding, so every conversion names the rule it rounds by.

use std::fmt;

use crate::amount::{Amount, Rounding, Scale};
use crate::error::ErrorCode;

/// What one whole unit of a commodity is worth in a currency: a positive fraction, kept in
/// its lowest terms.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Price {
    num: i64,
    den: i64,
}

impl Price {
    /// One for one.
    pub const ONE: Price = Price { num: 1, den: 1 };

    /// The most decimal places a price is read with. Eighteen places of a fraction still
    /// fit beneath the 63 bits a whole number has.
    pub const MAX_PLACES: u8 = 18;

    /// A price of `num` over `den`, put in its lowest terms. Both must be above nought.
    pub fn new(num: i64, den: i64) -> Result<Price, PriceError> {
        if num <= 0 || den <= 0 {
            return Err(PriceError::NotPositive);
        }
        Self::from_wide(i128::from(num), i128::from(den))
    }

    /// A fraction worked out in wide arithmetic, put in its lowest terms. Refused if it does
    /// not then fit: never rounded away.
    fn from_wide(num: i128, den: i128) -> Result<Price, PriceError> {
        if num <= 0 || den <= 0 {
            return Err(PriceError::NotPositive);
        }
        let divisor = gcd(num.unsigned_abs(), den.unsigned_abs()) as i128;
        let (num, den) = (num / divisor, den / divisor);
        match (i64::try_from(num), i64::try_from(den)) {
            (Ok(num), Ok(den)) => Ok(Price { num, den }),
            _ => Err(PriceError::TooPrecise),
        }
    }

    pub const fn numerator(self) -> i64 {
        self.num
    }

    pub const fn denominator(self) -> i64 {
        self.den
    }

    /// Reads canonical decimal text such as `187.45`: digits and at most one full stop, with
    /// no sign, grouping or currency. It is read exactly, to at most
    /// [`Price::MAX_PLACES`] decimal places.
    pub fn parse_decimal(text: &str) -> Result<Price, PriceError> {
        let invalid = || PriceError::Invalid {
            text: text.to_owned(),
        };
        if text.is_empty() {
            return Err(PriceError::Empty);
        }
        let (whole, fraction) = text.split_once('.').unwrap_or((text, ""));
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
        if fraction.len() > usize::from(Self::MAX_PLACES) {
            return Err(PriceError::TooPrecise);
        }
        let mut num: i128 = 0;
        for digit in whole.bytes().chain(fraction.bytes()) {
            num = num * 10 + i128::from(digit - b'0');
            if num > i128::from(i64::MAX) * 10_i128.pow(u32::from(Self::MAX_PLACES)) {
                return Err(PriceError::TooPrecise);
            }
        }
        let den = 10_i128.pow(fraction.len() as u32);
        Self::from_wide(num, den)
    }

    /// The price as decimal text with at least `min_places` and at most `max_places` decimal
    /// places. It is exact when the fraction ends within `max_places`; otherwise it is
    /// rounded half away from nought to them. Trailing zeros beyond `min_places` are left off.
    pub fn to_decimal(self, min_places: u8, max_places: u8) -> String {
        let max_places = max_places.min(Self::MAX_PLACES);
        let min_places = min_places.min(max_places);
        let scaled = Rounding::HalfAwayFromZero
            .divide(
                i128::from(self.num) * 10_i128.pow(u32::from(max_places)),
                i128::from(self.den),
            )
            .expect("a price's denominator is never nought");
        let unit = 10_i128.pow(u32::from(max_places));
        let whole = scaled / unit;
        if max_places == 0 {
            return whole.to_string();
        }
        let digits = format!("{:0width$}", scaled % unit, width = usize::from(max_places));
        let keep = digits
            .trim_end_matches('0')
            .len()
            .max(usize::from(min_places));
        if keep == 0 {
            whole.to_string()
        } else {
            format!("{whole}.{}", &digits[..keep])
        }
    }

    /// Whether the price can be written with at most `places` decimal places and nothing
    /// lost.
    pub fn is_exact_in(self, places: u8) -> bool {
        let places = places.min(Self::MAX_PLACES);
        (i128::from(self.num) * 10_i128.pow(u32::from(places))) % i128::from(self.den) == 0
    }

    /// The price the other way round: if a euro is 1.0823 dollars, a dollar is 10000/10823
    /// euros.
    pub const fn inverse(self) -> Price {
        Price {
            num: self.den,
            den: self.num,
        }
    }

    /// This price followed by another: a share's price in euros times the euro's rate in
    /// dollars is its price in dollars.
    pub fn times(self, other: Price) -> Result<Price, PriceError> {
        Self::from_wide(
            i128::from(self.num) * i128::from(other.num),
            i128::from(self.den) * i128::from(other.den),
        )
    }

    /// This price over another: two rates against the euro give the rate between their
    /// currencies.
    pub fn divided_by(self, other: Price) -> Result<Price, PriceError> {
        self.times(other.inverse())
    }

    /// What `quantity` of the commodity is worth in the currency.
    ///
    /// `quantity` counts the commodity's smallest units, `from` places to a whole one; the
    /// answer counts the currency's, `to` places to a whole one, rounded by `rounding`.
    pub fn value_of(
        self,
        quantity: Amount,
        from: Scale,
        to: Scale,
        rounding: Rounding,
    ) -> Result<Amount, PriceError> {
        let (up, down) = shift(from, to);
        let numerator = i128::from(quantity.minor())
            .checked_mul(i128::from(self.num))
            .and_then(|product| product.checked_mul(up))
            .ok_or(PriceError::Overflow)?;
        let denominator = i128::from(self.den)
            .checked_mul(down)
            .ok_or(PriceError::Overflow)?;
        let value = rounding
            .divide(numerator, denominator)
            .ok_or(PriceError::Overflow)?;
        i64::try_from(value)
            .map(Amount::from_minor)
            .map_err(|_| PriceError::Overflow)
    }

    /// The price a trade implies: `value` of the currency, `value_scale` places to a whole
    /// unit, paid for `quantity` of the commodity, `quantity_scale` places to a whole one.
    /// Ten shares for 1,500.00 is 150 a share. Both figures must be above nought, or both
    /// below.
    pub fn implied(
        value: Amount,
        value_scale: Scale,
        quantity: Amount,
        quantity_scale: Scale,
    ) -> Result<Price, PriceError> {
        if value.signum() * quantity.signum() <= 0 {
            return Err(PriceError::NotPositive);
        }
        // value / 10^v over quantity / 10^q is value * 10^q over quantity * 10^v.
        let (up, down) = shift(value_scale, quantity_scale);
        let num = i128::from(value.minor())
            .unsigned_abs()
            .checked_mul(up.unsigned_abs())
            .ok_or(PriceError::TooPrecise)?;
        let den = i128::from(quantity.minor())
            .unsigned_abs()
            .checked_mul(down.unsigned_abs())
            .ok_or(PriceError::TooPrecise)?;
        Self::from_wide(
            i128::try_from(num).map_err(|_| PriceError::TooPrecise)?,
            i128::try_from(den).map_err(|_| PriceError::TooPrecise)?,
        )
    }
}

impl fmt::Debug for Price {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Price({}/{})", self.num, self.den)
    }
}

impl fmt::Display for Price {
    /// As decimal text: exactly where it ends within eighteen places, rounded beyond.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_decimal(0, Self::MAX_PLACES))
    }
}

/// Where a price came from. A commodity has at most one price a day from each source; where
/// several sources give one for the same day, the earlier in this list is taken.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub enum PriceSource {
    /// Typed by a person, in Books or in GnuCash's price editor.
    Typed,
    /// Read from a file of prices.
    File,
    /// The European Central Bank's reference rates.
    Ecb,
    /// Fetched from EODHD.
    Eodhd,
    /// Brought across from a GnuCash book, where GnuCash had fetched it or taken it from a
    /// transaction.
    GnuCash,
}

impl PriceSource {
    pub const ALL: [PriceSource; 5] = [
        PriceSource::Typed,
        PriceSource::File,
        PriceSource::Ecb,
        PriceSource::Eodhd,
        PriceSource::GnuCash,
    ];

    /// The code stored in the book.
    pub const fn as_str(self) -> &'static str {
        match self {
            PriceSource::Typed => "typed",
            PriceSource::File => "file",
            PriceSource::Ecb => "ecb",
            PriceSource::Eodhd => "eodhd",
            PriceSource::GnuCash => "gnucash",
        }
    }

    pub fn from_stored(text: &str) -> Option<PriceSource> {
        Self::ALL.into_iter().find(|source| source.as_str() == text)
    }

    /// How strongly a price from this source is preferred, the strongest first: what a person
    /// typed, then a file they chose, then what was fetched, then what came from GnuCash.
    pub const fn rank(self) -> u8 {
        match self {
            PriceSource::Typed => 0,
            PriceSource::File => 1,
            PriceSource::Ecb | PriceSource::Eodhd => 2,
            PriceSource::GnuCash => 3,
        }
    }
}

/// The powers of ten that take a count at `from` places to one at `to` places: multiply by
/// the first, divide by the second. One of them is always 1.
fn shift(from: Scale, to: Scale) -> (i128, i128) {
    let (from, to) = (u32::from(from.places()), u32::from(to.places()));
    if to >= from {
        (10_i128.pow(to - from), 1)
    } else {
        (1, 10_i128.pow(from - to))
    }
}

fn gcd(mut a: u128, mut b: u128) -> u128 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a.max(1)
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PriceError {
    #[error("a price is required")]
    Empty,
    #[error("`{text}` is not a price")]
    Invalid { text: String },
    #[error("a price must be more than nought")]
    NotPositive,
    #[error("the price is too precise to keep exactly")]
    TooPrecise,
    #[error("the amount is too large to convert")]
    Overflow,
}

impl ErrorCode for PriceError {
    fn code(&self) -> &'static str {
        match self {
            PriceError::Empty | PriceError::Invalid { .. } | PriceError::NotPositive => {
                "price.invalid"
            }
            PriceError::TooPrecise => "price.too_precise",
            PriceError::Overflow => "price.overflow",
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

    fn price(text: &str) -> Price {
        Price::parse_decimal(text).unwrap()
    }

    #[test]
    fn reads_decimal_text_exactly_and_in_lowest_terms() {
        assert_eq!(price("187.45"), Price::new(3749, 20).unwrap());
        assert_eq!(price("1.0823"), Price::new(10823, 10000).unwrap());
        assert_eq!(price("2"), Price::new(2, 1).unwrap());
        assert_eq!(price("0.000001"), Price::new(1, 1_000_000).unwrap());
        assert_eq!(price("1.500"), Price::new(3, 2).unwrap());
        assert_eq!(price(".5"), Price::new(1, 2).unwrap());
    }

    #[test]
    fn refuses_what_is_not_a_price() {
        assert_eq!(Price::parse_decimal(""), Err(PriceError::Empty));
        assert_eq!(Price::parse_decimal("0"), Err(PriceError::NotPositive));
        assert_eq!(Price::parse_decimal("0.000"), Err(PriceError::NotPositive));
        for text in ["-1", "1,5", "1.2.3", " 1", "1e3", ".", "$3"] {
            assert!(
                matches!(Price::parse_decimal(text), Err(PriceError::Invalid { .. })),
                "{text:?}"
            );
        }
        assert_eq!(
            Price::parse_decimal("0.0000000000000000001"),
            Err(PriceError::TooPrecise)
        );
        assert_eq!(Price::new(0, 1), Err(PriceError::NotPositive));
        assert_eq!(Price::new(1, -1), Err(PriceError::NotPositive));
    }

    #[test]
    fn writes_decimal_text_exactly_or_rounded_to_the_places_allowed() {
        assert_eq!(price("187.45").to_decimal(2, 8), "187.45");
        assert_eq!(price("187.4").to_decimal(2, 8), "187.40");
        assert_eq!(price("187").to_decimal(0, 8), "187");
        assert_eq!(Price::new(1, 3).unwrap().to_decimal(0, 4), "0.3333");
        assert_eq!(Price::new(2, 3).unwrap().to_decimal(0, 4), "0.6667");
        assert_eq!(
            Price::new(1, 3).unwrap().to_string(),
            "0.333333333333333333"
        );
        assert!(price("1.0823").is_exact_in(4));
        assert!(!price("1.0823").is_exact_in(3));
        assert!(!Price::new(1, 3).unwrap().is_exact_in(18));
    }

    #[test]
    fn rates_chain_and_invert_without_loss() {
        let euro_in_dollars = price("1.0823");
        let euro_in_pounds = price("0.8592");
        let pound_in_dollars = euro_in_dollars.divided_by(euro_in_pounds).unwrap();
        assert_eq!(pound_in_dollars, Price::new(10823, 8592).unwrap());
        assert_eq!(
            pound_in_dollars.times(euro_in_pounds).unwrap(),
            euro_in_dollars
        );
        assert_eq!(euro_in_dollars.inverse().inverse(), euro_in_dollars);
    }

    #[test]
    fn a_chain_too_precise_to_keep_is_refused_rather_than_rounded() {
        let awkward = Price::new(i64::MAX - 1, i64::MAX - 2).unwrap();
        let other = Price::new(i64::MAX - 4, i64::MAX - 6).unwrap();
        assert_eq!(awkward.times(other), Err(PriceError::TooPrecise));
    }

    #[test]
    fn values_shares_in_the_currency_rounding_by_the_rule_given() {
        let nwt = price("187.45");
        // 10.5 shares at four places, valued in cents.
        let value = nwt
            .value_of(
                Amount::from_minor(105_000),
                scale(4),
                scale(2),
                Rounding::HalfAwayFromZero,
            )
            .unwrap();
        assert_eq!(value, Amount::from_minor(196_823)); // 1,968.225 rounds up to 1,968.23.
        let down = nwt
            .value_of(
                Amount::from_minor(105_000),
                scale(4),
                scale(2),
                Rounding::TowardZero,
            )
            .unwrap();
        assert_eq!(down, Amount::from_minor(196_822));
        // A sale is valued as a negative amount, rounded away from nought just the same.
        assert_eq!(
            nwt.value_of(
                Amount::from_minor(-105_000),
                scale(4),
                scale(2),
                Rounding::HalfAwayFromZero
            ),
            Ok(Amount::from_minor(-196_823))
        );
        // Yen have no smaller unit.
        assert_eq!(
            price("155.3").value_of(
                Amount::from_minor(1_000),
                scale(2),
                scale(0),
                Rounding::HalfAwayFromZero
            ),
            Ok(Amount::from_minor(1_553))
        );
    }

    #[test]
    fn a_trade_implies_its_price() {
        let implied = Price::implied(
            Amount::from_minor(150_000),
            scale(2),
            Amount::from_minor(100_000),
            scale(4),
        )
        .unwrap();
        assert_eq!(implied, price("150"));
        let sale = Price::implied(
            Amount::from_minor(-150_000),
            scale(2),
            Amount::from_minor(-100_000),
            scale(4),
        )
        .unwrap();
        assert_eq!(sale, price("150"));
        assert_eq!(
            Price::implied(Amount::ZERO, scale(2), Amount::from_minor(1), scale(0)),
            Err(PriceError::NotPositive)
        );
    }

    #[test]
    fn a_conversion_too_large_to_hold_fails_safe() {
        assert_eq!(
            Price::new(i64::MAX, 1).unwrap().value_of(
                Amount::from_minor(i64::MAX),
                scale(0),
                scale(12),
                Rounding::TowardZero
            ),
            Err(PriceError::Overflow)
        );
    }

    #[test]
    fn sources_round_trip_and_rank_typed_first() {
        for source in PriceSource::ALL {
            assert_eq!(PriceSource::from_stored(source.as_str()), Some(source));
        }
        assert_eq!(PriceSource::from_stored("yahoo"), None);
        assert!(PriceSource::Typed.rank() < PriceSource::File.rank());
        assert!(PriceSource::File.rank() < PriceSource::Eodhd.rank());
        assert_eq!(PriceSource::Ecb.rank(), PriceSource::Eodhd.rank());
        assert!(PriceSource::Eodhd.rank() < PriceSource::GnuCash.rank());
    }

    proptest! {
        #[test]
        fn decimal_text_round_trips(whole in 0u64..10_000_000, fraction in 0u32..1_000_000) {
            prop_assume!(whole > 0 || fraction > 0);
            let text = format!("{whole}.{fraction:06}");
            let read = Price::parse_decimal(&text).unwrap();
            let written = read.to_decimal(6, 6);
            prop_assert_eq!(&written, &text);
        }

        #[test]
        fn a_price_and_its_inverse_cancel(num in 1i64..1_000_000_000, den in 1i64..1_000_000_000) {
            let p = Price::new(num, den).unwrap();
            prop_assert_eq!(p.times(p.inverse()), Ok(Price::ONE));
        }

        #[test]
        fn converting_at_one_for_one_keeps_the_amount(minor in -1_000_000_000_000i64..1_000_000_000_000) {
            let amount = Amount::from_minor(minor);
            prop_assert_eq!(
                Price::ONE.value_of(amount, scale(2), scale(2), Rounding::HalfAwayFromZero),
                Ok(amount)
            );
        }

        #[test]
        fn a_conversion_is_never_more_than_half_a_unit_out(
            shares in -10_000_000i64..10_000_000,
            cents in 1i64..10_000_000,
        ) {
            // Shares at four places, a price in cents: the exact value in hundredths of a cent.
            let p = Price::new(cents, 100).unwrap();
            let value = p.value_of(Amount::from_minor(shares), scale(4), scale(2), Rounding::HalfAwayFromZero).unwrap();
            let exact_times_10000 = i128::from(shares) * i128::from(cents);
            let error = i128::from(value.minor()) * 10_000 - exact_times_10000;
            prop_assert!(error.abs() <= 5_000);
        }

        #[test]
        fn arbitrary_text_is_a_price_or_an_error_but_never_a_panic(text in "\\PC{0,40}") {
            let _ = Price::parse_decimal(&text);
        }
    }
}
