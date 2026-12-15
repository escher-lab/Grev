//! What GnuCash makes of an entry, worked out exactly.
//!
//! GnuCash keeps an entry's quantity, price, discount and tax table, and works its value and
//! its tax out from them whenever it needs them. The value is rounded once, to the currency's
//! smallest unit; the tax is added up unrounded over a document's entries and rounded once for
//! each account it is kept in. These sums follow the same rules, so that a posted document's
//! lines can be set beside the transaction it posted.
//!
//! A discount is taken in one of three ways. Before tax, the tax is worked out on what is left.
//! Alongside tax, the tax is worked out on the whole. After tax, the discount is a part of the
//! value with its tax, and the tax is again worked out on the whole.

use books_business::{Exact, line_amount};
use books_domain::{Rate, Rounding};

use crate::gnucash::{DiscountKind, DiscountWhen, GcEntrySide, GcTaxLine, Rational};

/// An exact fraction, in its lowest terms, wide enough for a document's sums. Every sum says
/// when its answer no longer fits.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(super) struct Fraction {
    num: i128,
    den: i128,
}

impl Fraction {
    pub(super) const ZERO: Fraction = Fraction { num: 0, den: 1 };
    pub(super) const ONE: Fraction = Fraction { num: 1, den: 1 };

    pub(super) fn new(num: i128, den: i128) -> Option<Fraction> {
        if den == 0 {
            return None;
        }
        let (num, den) = if den < 0 {
            (num.checked_neg()?, den.checked_neg()?)
        } else {
            (num, den)
        };
        let divisor = i128::try_from(gcd(num.unsigned_abs(), den.unsigned_abs())).ok()?;
        Some(Fraction {
            num: num / divisor,
            den: den / divisor,
        })
    }

    pub(super) fn of(figure: Rational) -> Fraction {
        Fraction::new(i128::from(figure.num), i128::from(figure.den.max(1)))
            .unwrap_or(Fraction::ZERO)
    }

    /// An amount counted in a currency's smallest units.
    pub(super) fn of_minor(minor: i64, places: u8) -> Option<Fraction> {
        Fraction::new(i128::from(minor), 10_i128.checked_pow(u32::from(places))?)
    }

    pub(super) const fn is_zero(self) -> bool {
        self.num == 0
    }

    pub(super) const fn is_negative(self) -> bool {
        self.num < 0
    }

    pub(super) fn plus(self, other: Fraction) -> Option<Fraction> {
        Fraction::new(
            self.num
                .checked_mul(other.den)?
                .checked_add(other.num.checked_mul(self.den)?)?,
            self.den.checked_mul(other.den)?,
        )
    }

    pub(super) fn negated(self) -> Fraction {
        Fraction {
            num: -self.num,
            den: self.den,
        }
    }

    pub(super) fn minus(self, other: Fraction) -> Option<Fraction> {
        self.plus(other.negated())
    }

    pub(super) fn times(self, other: Fraction) -> Option<Fraction> {
        // Crosswise first, so that figures that cancel never grow large on the way.
        let left = Fraction::new(self.num, other.den)?;
        let right = Fraction::new(other.num, self.den)?;
        Fraction::new(
            left.num.checked_mul(right.num)?,
            left.den.checked_mul(right.den)?,
        )
    }

    pub(super) fn over(self, other: Fraction) -> Option<Fraction> {
        if other.num == 0 {
            return None;
        }
        self.times(Fraction::new(other.den, other.num)?)
    }

    /// This as a percentage of one: 6.5 is 13/200.
    pub(super) fn hundredth(self) -> Option<Fraction> {
        Fraction::new(self.num, self.den.checked_mul(100)?)
    }

    /// The nearest whole number of `10^-places` units, halves away from nought.
    pub(super) fn rounded(self, places: u8) -> Option<i64> {
        let scaled = self
            .num
            .checked_mul(10_i128.checked_pow(u32::from(places))?)?;
        i64::try_from(Rounding::HalfAwayFromZero.divide(scaled, self.den)?).ok()
    }

    /// The fraction as a rate, which is never below nought.
    pub(super) fn to_rate(self) -> Option<Rate> {
        Rate::new(i64::try_from(self.num).ok()?, i64::try_from(self.den).ok()?).ok()
    }

    /// The fraction as a figure that can be written in decimal places.
    pub(super) fn to_exact(self) -> Option<Exact> {
        Exact::new(i64::try_from(self.num).ok()?, i64::try_from(self.den).ok()?).ok()
    }

    /// The figure in decimals, to say in words: `8.75`.
    pub(super) fn to_text(self) -> String {
        self.to_exact()
            .or_else(|| self.to_exact_rounded(4))
            .map_or_else(|| format!("{}/{}", self.num, self.den), Exact::to_decimal)
    }

    /// The figure as an amount of money in a currency not known: `0.50`, with more than two
    /// places only where it has more.
    pub(super) fn to_money(self) -> String {
        let text = self.to_text();
        match text.split_once('.') {
            Some((_, part)) if part.len() >= 2 => text,
            Some(_) => format!("{text}0"),
            None if text.contains('/') => text,
            None => format!("{text}.00"),
        }
    }

    /// The figure rounded to so many decimal places.
    fn to_exact_rounded(self, places: u8) -> Option<Exact> {
        Exact::new(
            self.rounded(places)?,
            10_i64.checked_pow(u32::from(places))?,
        )
        .ok()
    }
}

fn gcd(mut a: u128, mut b: u128) -> u128 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a.max(1)
}

/// What an entry comes to on one side, by GnuCash's rules, unrounded and with the sign its
/// quantity gives it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(super) struct EntryFigures {
    /// Its quantity times its price, less any tax its price holds: what a discount is taken
    /// from.
    pub(super) whole: Fraction,
    /// What its discount takes off.
    pub(super) discount: Fraction,
    /// Its value: the whole less the discount.
    pub(super) net: Fraction,
    /// The tax of each line of its tax table, in the table's order.
    pub(super) taxes: Vec<Fraction>,
}

/// Works an entry out from its quantity and its figures on one side. `lines` are its tax
/// table's, or none where it is not taxed. `None` if the figures are too large to hold.
pub(super) fn entry_figures(
    quantity: Fraction,
    side: &GcEntrySide,
    lines: &[GcTaxLine],
) -> Option<EntryFigures> {
    let price = Fraction::of(side.price.unwrap_or(Rational::ZERO));
    let typed = Fraction::of(side.discount.unwrap_or(Rational::ZERO));
    let (mut fixed, mut percent) = (Fraction::ZERO, Fraction::ZERO);
    for line in lines {
        let amount = Fraction::of(line.amount);
        if line.percent {
            percent = percent.plus(amount.hundredth()?)?;
        } else {
            fixed = fixed.plus(amount)?;
        }
    }
    let aggregate = quantity.times(price)?;
    let whole = if side.tax_included && !lines.is_empty() {
        aggregate.minus(fixed)?.over(Fraction::ONE.plus(percent)?)?
    } else {
        aggregate
    };
    let discount = match (side.discount_kind, side.discount_when) {
        (DiscountKind::Value, _) => typed,
        (DiscountKind::Percent, DiscountWhen::AfterTax) => whole
            .plus(whole.times(percent)?)?
            .plus(fixed)?
            .times(typed.hundredth()?)?,
        (DiscountKind::Percent, _) => whole.times(typed.hundredth()?)?,
    };
    let net = whole.minus(discount)?;
    let taxed = match side.discount_when {
        DiscountWhen::BeforeTax => net,
        DiscountWhen::WithTax | DiscountWhen::AfterTax => whole,
    };
    let taxes = lines
        .iter()
        .map(|line| {
            let amount = Fraction::of(line.amount);
            if line.percent {
                taxed.times(amount.hundredth()?)
            } else {
                Some(amount)
            }
        })
        .collect::<Option<Vec<_>>>()?;
    Some(EntryFigures {
        whole,
        discount,
        net,
        taxes,
    })
}

/// How a line is written: so many, at a price, less a part off.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct Written {
    pub(super) quantity: Exact,
    pub(super) price: Exact,
    pub(super) discount: Rate,
}

impl Written {
    fn comes_to(&self, amount: i64, places: u8) -> bool {
        line_amount(self.quantity, self.price, self.discount, places) == Some(amount)
    }
}

/// How to write a line so that it comes to exactly `amount`: its quantity, the price of one
/// and the part off, as near to GnuCash's as decimal figures allow. A price taken out of one
/// that includes tax seldom ends, so it is written with as few places as still give the
/// amount. `unit` is the price of one before the discount, and `off` the part taken off.
///
/// Where nothing nearer will do, the line is one at its amount, so that its amount is always
/// right. Books writes no price below nought, as GnuCash does for something taken off a bill,
/// so there the quantity takes the sign.
pub(super) fn written(
    quantity: Fraction,
    unit: Fraction,
    off: Option<Fraction>,
    amount: i64,
    places: u8,
) -> Written {
    let line = nearest(quantity, unit, off, amount, places);
    if line.price.is_negative() {
        Written {
            quantity: turned(line.quantity),
            price: turned(line.price),
            ..line
        }
    } else {
        line
    }
}

fn turned(figure: Exact) -> Exact {
    Exact::new(-figure.numerator(), figure.denominator()).unwrap_or(figure)
}

fn nearest(
    quantity: Fraction,
    unit: Fraction,
    off: Option<Fraction>,
    amount: i64,
    places: u8,
) -> Written {
    let part_off = match off {
        None => Some(Rate::ZERO),
        Some(off) if off.minus(Fraction::ONE).is_some_and(|over| over.num > 0) => None,
        Some(off) => off.to_rate(),
    };
    if let Some(counted) = quantity.to_exact() {
        if let Some(discount) = part_off
            && let Some(found) = priced(counted, unit, discount, amount, places)
        {
            return found;
        }
        // The discount cannot be kept as a part off, so the price is what is left after it.
        if let Some(each) =
            Fraction::of_minor(amount, places).and_then(|whole| whole.over(quantity))
            && let Some(found) = priced(counted, each, Rate::ZERO, amount, places)
        {
            return found;
        }
    }
    Written {
        quantity: Exact::ONE,
        price: Fraction::of_minor(amount, places)
            .and_then(Fraction::to_exact)
            .unwrap_or(Exact::ZERO),
        discount: Rate::ZERO,
    }
}

/// The price of one with the fewest places that gives the amount: exactly, where it ends.
fn priced(
    quantity: Exact,
    unit: Fraction,
    discount: Rate,
    amount: i64,
    places: u8,
) -> Option<Written> {
    let write = |price: Exact| Written {
        quantity,
        price,
        discount,
    };
    let ends = unit.to_exact().map(write);
    let rounded = (places..=Exact::MAX_PLACES)
        .filter_map(|places| unit.to_exact_rounded(places))
        .map(write);
    ends.into_iter()
        .chain(rounded)
        .find(|line| line.comes_to(amount, places))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn figure(text: &str) -> Fraction {
        Fraction::of(Rational::from_figure(text).unwrap())
    }

    fn side(price: &str) -> GcEntrySide {
        GcEntrySide {
            price: Rational::from_figure(price),
            ..GcEntrySide::default()
        }
    }

    fn percent(text: &str) -> GcTaxLine {
        GcTaxLine {
            account: String::new(),
            amount: Rational::from_figure(text).unwrap(),
            percent: true,
        }
    }

    fn fixed(text: &str) -> GcTaxLine {
        GcTaxLine {
            percent: false,
            ..percent(text)
        }
    }

    fn cents(figures: &EntryFigures) -> (i64, Vec<i64>) {
        (
            figures.net.rounded(2).unwrap(),
            figures
                .taxes
                .iter()
                .map(|tax| tax.rounded(2).unwrap())
                .collect(),
        )
    }

    #[test]
    fn a_discount_before_tax_lowers_the_tax() {
        // 3 at 33.33, 10% off: 89.991, and 6.5% of that.
        let entry = GcEntrySide {
            discount: Rational::from_figure("10"),
            ..side("33.33")
        };
        let found = entry_figures(figure("3"), &entry, &[percent("6.5")]).unwrap();
        assert_eq!(found.whole, figure("99.99"));
        assert_eq!(found.net, figure("89.991"));
        assert_eq!(cents(&found), (8_999, vec![585]));
    }

    #[test]
    fn a_discount_alongside_tax_leaves_the_tax_on_the_whole() {
        let entry = GcEntrySide {
            discount: Rational::from_figure("15"),
            discount_kind: DiscountKind::Value,
            discount_when: DiscountWhen::WithTax,
            ..side("240")
        };
        let lines = [percent("6.5"), percent("2.25")];
        let found = entry_figures(figure("1"), &entry, &lines).unwrap();
        assert_eq!(cents(&found), (22_500, vec![1_560, 540]));
    }

    #[test]
    fn a_discount_after_tax_is_a_part_of_the_value_with_its_tax() {
        // 185.00 with 8.75% tax is 201.1875, and 5% of that is 10.059375.
        let entry = GcEntrySide {
            discount: Rational::from_figure("5"),
            discount_when: DiscountWhen::AfterTax,
            ..side("0.37")
        };
        let lines = [percent("6.5"), percent("2.25")];
        let found = entry_figures(figure("500"), &entry, &lines).unwrap();
        assert_eq!(found.discount, figure("10.059375"));
        assert_eq!(cents(&found), (17_494, vec![1_203, 416]));
    }

    #[test]
    fn a_price_that_includes_tax_has_its_tax_taken_out_first() {
        let entry = GcEntrySide {
            tax_included: true,
            ..side("12")
        };
        let found = entry_figures(figure("3"), &entry, &[percent("8.75")]).unwrap();
        // 36.00 less its tax is 33.1034.
        assert_eq!(cents(&found), (3_310, vec![290]));

        // A fixed amount comes off before the percentage does: 10.50 less 0.50 is 10.00.
        let entry = GcEntrySide {
            tax_included: true,
            ..side("10.50")
        };
        let lines = [fixed("0.50"), percent("25")];
        let found = entry_figures(figure("1"), &entry, &lines).unwrap();
        assert_eq!(cents(&found), (800, vec![50, 200]));
    }

    #[test]
    fn a_fixed_amount_is_charged_once_whatever_the_quantity() {
        let found = entry_figures(figure("100"), &side("1.20"), &[fixed("0.50")]).unwrap();
        assert_eq!(cents(&found), (12_000, vec![50]));
        // As GnuCash does it, a credit's fixed amount does not turn round with its quantity.
        let found = entry_figures(figure("-100"), &side("1.20"), &[fixed("0.50")]).unwrap();
        assert_eq!(cents(&found), (-12_000, vec![50]));
    }

    #[test]
    fn an_amount_of_money_shows_its_cents() {
        for (amount, text) in [("0.5", "0.50"), ("12", "12.00"), ("1.125", "1.125")] {
            assert_eq!(figure(amount).to_money(), text);
        }
    }

    #[test]
    fn a_line_is_written_so_that_it_comes_to_its_amount() {
        let of = |quantity: &str, unit: Fraction, off: Option<Fraction>, amount: i64| {
            let line = written(figure(quantity), unit, off, amount, 2);
            assert!(line.comes_to(amount, 2), "{line:?}");
            (
                line.quantity.to_decimal(),
                line.price.to_decimal(),
                line.discount.to_percent(4),
            )
        };
        let text = |quantity: &str, price: &str, off: &str| {
            (quantity.to_owned(), price.to_owned(), off.to_owned())
        };
        assert_eq!(of("10", figure("85"), None, 85_000), text("10", "85", "0"));
        // 33.1034... for three: three places are the fewest that give 33.10.
        let unit = figure("36")
            .over(figure("1.0875"))
            .unwrap()
            .over(figure("3"))
            .unwrap();
        assert_eq!(of("3", unit, None, 3_310), text("3", "11.034", "0"));
        // 10.00 off 60.00 is a sixth, which no percentage writes but a fraction keeps.
        let sixth = Fraction::new(1, 6);
        assert_eq!(
            of("1", figure("60"), sixth, 5_000),
            text("1", "60", "16.6667")
        );
        // A discount below nought adds to the price, so it goes into the price.
        assert_eq!(
            of("2", figure("50"), Some(figure("-0.1")), 11_000),
            text("2", "55", "0")
        );
        // A third of an hour cannot be written, so the line is one at its amount.
        let third = written(Fraction::new(1, 3).unwrap(), figure("90"), None, 3_000, 2);
        assert_eq!(
            (third.quantity, third.price),
            (Exact::ONE, Exact::whole(30))
        );
        // Nothing of something is nothing.
        assert_eq!(of("0", figure("5"), None, 0), text("0", "5", "0"));
        // Something taken off: GnuCash has one at a price below nought, Books less one.
        assert_eq!(of("1", figure("-25"), None, -2_500), text("-1", "25", "0"));
    }
}
