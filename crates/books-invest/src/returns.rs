//! Returns: how much an investment made over a time, worked out two ways.
//!
//! **Time-weighted:** what the investment itself did, whatever money came and went. The time
//! is cut wherever money came in or went out; each piece grew by its value at its end, less
//! the money that came in on that day, over its value at its start; and the pieces are linked
//! by multiplying their growths together.
//!
//! **Money-weighted:** what the person's own money did. It is the one rate a day at which the
//! value at the start, and each sum put in or taken out on its day, would grow to the value at
//! the end: the internal rate of return. It is found by halving the range it must lie in until
//! the range is as narrow as the figures can say.
//!
//! Every figure is a [`Fixed`] decimal of eighteen places, worked out with whole numbers only,
//! never floating point, so every computer gives the same answer to the last place. Each
//! product is rounded half away from nought. A rate over more than a year can also be given per
//! year: the rate that, compounded each year, gives the same growth.

use books_domain::{Date, Rounding};

/// How many decimal places a [`Fixed`] keeps.
pub const PLACES: u32 = 18;

/// One, as a [`Fixed`] counts it.
const UNIT: i128 = 1_000_000_000_000_000_000;

/// The most a growth may come to, a million times over; anything larger is taken as this. It
/// keeps every product inside what the arithmetic can hold, and no real return comes near it.
const MOST: i128 = UNIT * 1_000_000;

/// How many days a year has, for rates per year.
const YEAR: u32 = 365;

/// A decimal with [`PLACES`] places, kept as a whole number of its smallest units.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Default)]
pub struct Fixed(i128);

impl Fixed {
    pub const ZERO: Fixed = Fixed(0);
    pub const ONE: Fixed = Fixed(UNIT);

    /// `num` over `den`, rounded half away from nought. `None` where `den` is nought or the
    /// answer is too large.
    pub fn ratio(num: i128, den: i128) -> Option<Fixed> {
        Rounding::HalfAwayFromZero
            .divide(num.checked_mul(UNIT)?, den)
            .map(Fixed)
    }

    /// The whole number of smallest units: `ONE` is ten to the eighteenth.
    pub const fn raw(self) -> i128 {
        self.0
    }

    /// The product, rounded half away from nought. Each side is cut into its whole units and
    /// the rest, so that no part of the product outgrows the arithmetic before it is divided:
    /// exact but for the one rounding of the last part.
    fn times(self, other: Fixed) -> Option<Fixed> {
        let negative = (self.0 < 0) != (other.0 < 0);
        let (a, b) = (self.0.checked_abs()?, other.0.checked_abs()?);
        let (a_whole, a_rest) = (a / UNIT, a % UNIT);
        let (b_whole, b_rest) = (b / UNIT, b % UNIT);
        let rest = Rounding::HalfAwayFromZero.divide(a_rest.checked_mul(b_rest)?, UNIT)?;
        let product = a_whole
            .checked_mul(b_whole)?
            .checked_mul(UNIT)?
            .checked_add(a_whole.checked_mul(b_rest)?)?
            .checked_add(a_rest.checked_mul(b_whole)?)?
            .checked_add(rest)?;
        Some(Fixed(if negative { -product } else { product }))
    }

    /// The product, held to [`MOST`] above and nought below: for a growth, which is never
    /// below nought and never usefully above a million.
    fn grown(self, other: Fixed) -> Fixed {
        match self.times(other) {
            Some(product) => Fixed(product.0.clamp(0, MOST)),
            None => Fixed(MOST),
        }
    }

    /// This growth raised to a whole power, by squaring: at most twice as many products as the
    /// power has binary digits, each rounded, so the same on every computer.
    fn power(self, mut exponent: u32) -> Fixed {
        let mut result = Fixed::ONE;
        let mut base = Fixed(self.0.clamp(0, MOST));
        while exponent > 0 {
            if exponent & 1 == 1 {
                result = result.grown(base);
            }
            exponent >>= 1;
            if exponent > 0 {
                base = base.grown(base);
            }
        }
        result
    }

    /// An amount of money, in its smallest units, times this, kept to all eighteen places (so
    /// counted in a [`Fixed`]'s smallest units) and held to what the arithmetic can hold,
    /// keeping its sign.
    fn of(self, amount: i64) -> i128 {
        match i128::from(amount).checked_mul(self.0) {
            Some(product) => product,
            None if (amount < 0) == (self.0 < 0) => i128::MAX / 4,
            None => i128::MIN / 4,
        }
    }

    /// As a percentage with `places` decimal places, rounded half away from nought: `0.1234`
    /// is `12.3` to one place.
    pub fn percent(self, places: u32) -> String {
        let unit = 10_i128.pow(places);
        // A hundredth of a unit, to `places` places: 10^(18 - 2 - places) of the smallest.
        let step = 10_i128.pow(PLACES - 2 - places);
        let shown = Rounding::HalfAwayFromZero.divide(self.0, step).unwrap_or(0);
        let sign = if shown < 0 { "-" } else { "" };
        let whole = shown.unsigned_abs() / unit.unsigned_abs();
        let part = shown.unsigned_abs() % unit.unsigned_abs();
        if places == 0 {
            format!("{sign}{whole}")
        } else {
            format!("{sign}{whole}.{part:0width$}", width = places as usize)
        }
    }
}

/// What the holdings were worth at the end of a day, and the money that came in that day,
/// taken out below nought, both in one currency's smallest units.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Point {
    pub date: Date,
    pub value: i64,
    pub flow: i64,
}

/// A rate over a time: the growth over the whole of it, and, for a time longer than a year,
/// the rate per year that compounds to the same.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Rate {
    pub whole: Fixed,
    pub per_year: Option<Fixed>,
}

/// The time-weighted return from a value at the end of the day before the first point to the
/// last point. Each point ends a piece of the time: the piece grew by the point's value, less
/// the money that came in on its day, over the value at the end of the piece before. A piece
/// that began with nothing held grew by nothing that can be counted, and is left out. `None`
/// where nothing was held at the start of any piece.
pub fn time_weighted(start_value: i64, points: &[Point]) -> Option<Fixed> {
    let mut before = start_value;
    let mut growth = Fixed::ONE;
    let mut counted = false;
    for point in points {
        if before > 0 {
            let grew = i128::from(point.value) - i128::from(point.flow);
            let piece = Fixed::ratio(grew.max(0), i128::from(before))?;
            growth = growth.grown(piece);
            counted = true;
        }
        before = point.value;
    }
    counted.then(|| Fixed(growth.0 - UNIT))
}

/// The money-weighted return over the days from `start` to `end`: the rate a day at which the
/// value at the end of `start`, and each flow at the end of its day, grow to `end_value` at the
/// end of `end`. [`compound`] gives the growth it makes over the days the money was at work.
/// `None` where no money was ever at work, or where no single rate gives the value at the end.
pub fn money_weighted(
    start: Date,
    start_value: i64,
    flows: &[(Date, i64)],
    end: Date,
    end_value: i64,
) -> Option<Fixed> {
    let days = days_between(start, end)?;
    if days == 0 || (start_value <= 0 && !flows.iter().any(|(_, flow)| *flow > 0)) {
        return None;
    }
    // Each sum with the days it has to grow, the value at the start with all of them.
    let mut sums: Vec<(u32, i64)> = Vec::with_capacity(flows.len() + 1);
    sums.push((days, start_value));
    for (date, flow) in flows {
        let growing = days_between(*date, end)?.min(days);
        sums.push((growing, *flow));
    }
    // What the sums come to at a rate a day, less the value at the end: rising with the rate.
    let short_by = |daily: Fixed| -> i128 {
        let growth = Fixed(UNIT + daily.0);
        let mut total: i128 = 0;
        for (growing, sum) in &sums {
            total = total.saturating_add(growth.power(*growing).of(*sum));
        }
        total.saturating_sub(i128::from(end_value).saturating_mul(UNIT))
    };
    // The search starts at nought and goes outward, so that it finds the rate nearest nought:
    // where nothing is left at the end, losing everything at once also fits, and means
    // nothing. Rates a day of a ten-thousandth of a percent, each half as much again as the
    // last, are tried in turn until the sums come out on the other side of the value at the
    // end. Upward, the trying stops at the first rate whose growth over the time passes what a
    // growth may come to. The sums are looked at there first, since over a long time one rate
    // may grow the money ten thousand times over and the next more than a million: if they
    // reach the value at the end, the rate lies between the two; if not, no growth that can be
    // counted reaches it. Downward, where every rate down to losing everything leaves the sums
    // above the value at the end, everything was lost.
    let at_nought = short_by(Fixed::ZERO);
    if at_nought == 0 {
        return Some(Fixed::ZERO);
    }
    let first = UNIT / 1_000_000;
    let (mut low, mut high) = if at_nought < 0 {
        let mut low = Fixed::ZERO;
        let mut found = None;
        let mut tried = Fixed(first);
        while tried.0 < MOST {
            if short_by(tried) >= 0 {
                found = Some(tried);
                break;
            }
            if Fixed(UNIT + tried.0).power(days).0 >= MOST {
                break;
            }
            low = tried;
            tried = Fixed(tried.0 + tried.0 / 2);
        }
        (low, found?)
    } else {
        let mut high = Fixed::ZERO;
        let mut found = None;
        let mut step = first;
        while step < UNIT {
            let tried = Fixed(-step);
            if short_by(tried) < 0 {
                found = Some(tried);
                break;
            }
            high = tried;
            step += step / 2;
        }
        match found {
            Some(low) => (low, high),
            None => return Some(Fixed(-UNIT)),
        }
    };
    while high.0 - low.0 > 1 {
        let middle = Fixed(low.0 + (high.0 - low.0) / 2);
        if short_by(middle) < 0 {
            low = middle;
        } else {
            high = middle;
        }
    }
    Some(if short_by(low).abs() <= short_by(high).abs() {
        low
    } else {
        high
    })
}

/// The growth a rate a day makes over so many days.
pub fn compound(daily: Fixed, days: u32) -> Fixed {
    Fixed(Fixed(UNIT + daily.0).power(days).0 - UNIT)
}

/// A growth over `days` days, and, where that is more than a year, the rate per year that
/// compounds to it: found, as the money-weighted rate is, by halving the range of a rate a day.
pub fn rate(whole: Fixed, days: u32) -> Rate {
    Rate {
        whole,
        per_year: (days > YEAR).then(|| per_year(whole, days)).flatten(),
    }
}

/// The rate per year that compounds over `days` days to the growth `whole`.
fn per_year(whole: Fixed, days: u32) -> Option<Fixed> {
    let target = Fixed(UNIT + whole.0);
    if target.0 <= 0 {
        return Some(Fixed(-UNIT));
    }
    let (mut low, mut high) = (Fixed(0), Fixed(2 * UNIT));
    if Fixed::ONE.power(days) > target {
        // A loss: the rate a day lies below one.
        high = Fixed::ONE;
    } else {
        low = Fixed::ONE;
    }
    while high.0 - low.0 > 1 {
        let middle = Fixed(low.0 + (high.0 - low.0) / 2);
        if middle.power(days) < target {
            low = middle;
        } else {
            high = middle;
        }
    }
    let daily = if (target.0 - low.power(days).0).abs() <= (high.power(days).0 - target.0).abs() {
        low
    } else {
        high
    };
    Some(Fixed(daily.power(YEAR).0 - UNIT))
}

/// Whole days from one date to a later one; `None` where the later comes first.
pub fn days_between(from: Date, to: Date) -> Option<u32> {
    u32::try_from((to - from).get_days()).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::ToSpan;
    use proptest::prelude::*;

    fn day(n: i64) -> Date {
        Date::constant(2026, 1, 1).checked_add(n.days()).unwrap()
    }

    /// Whether two returns agree to within a ten-thousandth of a percentage point.
    fn close(a: Fixed, b: Fixed) -> bool {
        (a.0 - b.0).abs() <= UNIT / 1_000_000
    }

    #[test]
    fn products_keep_every_place_however_large() {
        let a = Fixed(170 * UNIT + 123_456_789);
        let b = Fixed(2 * UNIT + UNIT / 2);
        // 170.000000000123456789 x 2.5
        assert_eq!(a.times(b), Some(Fixed(425 * UNIT + 308_641_973)));
        assert_eq!(
            Fixed(-UNIT / 2).times(Fixed(UNIT / 3)),
            Some(Fixed(-UNIT / 6 - 1))
        );
        // A million times a million is still held; only what passes the arithmetic is not.
        assert_eq!(
            Fixed(MOST).times(Fixed(MOST)),
            Some(Fixed(MOST / UNIT * MOST))
        );
        assert_eq!(Fixed(i128::MAX / 2).times(Fixed(4 * UNIT)), None);
    }

    #[test]
    fn a_fixed_decimal_shows_as_a_percentage() {
        assert_eq!(Fixed::ratio(1234, 10_000).unwrap().percent(1), "12.3");
        assert_eq!(Fixed::ratio(-1235, 10_000).unwrap().percent(1), "-12.4");
        assert_eq!(Fixed::ratio(5, 10_000).unwrap().percent(1), "0.1");
        assert_eq!(Fixed::ratio(3, 1).unwrap().percent(0), "300");
        assert_eq!(Fixed::ZERO.percent(2), "0.00");
    }

    #[test]
    fn the_time_weighted_return_ignores_when_money_came() {
        // 1,000 grows 10%, then 1,000 more comes in and the 2,100 falls 10%.
        let points = [
            Point {
                date: day(10),
                value: 1_100,
                flow: 0,
            },
            Point {
                date: day(11),
                value: 2_100,
                flow: 1_000,
            },
            Point {
                date: day(20),
                value: 1_890,
                flow: 0,
            },
        ];
        let twr = time_weighted(1_000, &points).unwrap();
        // 1.1 x 0.9 = 0.99: a loss of 1%, though more money lost than was made.
        assert_eq!(twr.percent(2), "-1.00");
    }

    #[test]
    fn nothing_held_gives_no_time_weighted_return() {
        let points = [Point {
            date: day(1),
            value: 0,
            flow: 0,
        }];
        assert_eq!(time_weighted(0, &points), None);
    }

    #[test]
    fn the_money_weighted_return_counts_when_money_came() {
        // 1,000 at the start and 1,000 half way, worth 2,100 at the end: about 6.7% over the
        // time, since the second thousand had half as long to grow.
        let mwr = money_weighted(day(0), 1_000, &[(day(50), 1_000)], day(100), 2_100).unwrap();
        assert_eq!(compound(mwr, 100).percent(1), "6.7");
        // Money taken out counts the other way.
        let out = money_weighted(day(0), 1_000, &[(day(50), -500)], day(100), 600).unwrap();
        assert_eq!(compound(out, 100).percent(1), "13.2");
    }

    #[test]
    fn a_holding_sold_out_has_a_money_weighted_return() {
        // 1,000 in on the first day, sold for 1,210 two years on, nothing left at the end: 10%
        // a year, the rate the money earned while it was at work.
        let sold = money_weighted(
            day(0),
            0,
            &[(day(1), 1_000), (day(731), -1_210)],
            day(800),
            0,
        )
        .unwrap();
        // Over the 730 days it was at work: 21%, and 10% a year.
        assert_eq!(compound(sold, 730).percent(1), "21.0");
        let yearly = rate(compound(sold, 730), 730).per_year.unwrap();
        assert_eq!(yearly.percent(1), "10.0");
        // Held at the start and sold for 10% more half way: not everything lost, though
        // losing everything would also leave nothing at the end.
        let half = money_weighted(day(0), 1_000, &[(day(100), -1_100)], day(200), 0).unwrap();
        assert_eq!(compound(half, 100).percent(1), "10.0");
        // Bought, and worth nothing at the end: everything lost.
        let lost = money_weighted(day(0), 0, &[(day(1), 1_000)], day(10), 0).unwrap();
        assert_eq!(compound(lost, 9).percent(1), "-100.0");
    }

    #[test]
    fn a_growth_of_thousands_of_times_has_a_money_weighted_return() {
        // 1,000 grown to 14,873,382 over 2,777 days, about 0.35% a day. Of the rates tried, one
        // grows the money 10,086 times over and the next, 0.50% a day, more than a million: the
        // rate lies between them, and the time-weighted return agrees.
        let mwr = money_weighted(day(0), 1_000, &[], day(2_777), 14_873_382).unwrap();
        assert_eq!(compound(mwr, 2_777).percent(1), "1487238.2");
        let points = [Point {
            date: day(2_777),
            value: 14_873_382,
            flow: 0,
        }];
        assert_eq!(
            time_weighted(1_000, &points).unwrap().percent(1),
            "1487238.2"
        );
    }

    #[test]
    fn no_money_at_work_gives_no_money_weighted_return() {
        assert_eq!(money_weighted(day(0), 0, &[], day(10), 0), None);
        assert_eq!(money_weighted(day(5), 100, &[], day(5), 100), None);
    }

    #[test]
    fn a_rate_over_more_than_a_year_is_given_per_year_too() {
        // 21% over two years is 10% a year.
        let two_years = rate(Fixed::ratio(21, 100).unwrap(), 730);
        assert_eq!(two_years.per_year.unwrap().percent(1), "10.0");
        // Half lost over two years is about 29.3% lost a year.
        let lost = rate(Fixed::ratio(-1, 2).unwrap(), 730);
        assert_eq!(lost.per_year.unwrap().percent(1), "-29.3");
        // A year or less is given as it is.
        assert_eq!(rate(Fixed::ratio(1, 10).unwrap(), 365).per_year, None);
    }

    proptest! {
        /// A holding that grows by the same part each day, with no money in or out: both
        /// returns are that growth.
        #[test]
        fn returns_of_a_steady_growth_equal_the_growth(
            daily in -300_i64..300,
            days in 2_u32..800,
            start in 1_000_i64..10_000_000,
        ) {
            // A rate a day of daily ten-thousandths of a percent.
            let step = Fixed(UNIT + i128::from(daily) * UNIT / 1_000_000);
            let mut points = Vec::new();
            let mut grown = Fixed::ONE;
            for n in 1..=days {
                grown = grown.times(step).unwrap();
                points.push(Point {
                    date: day(i64::from(n)),
                    value: i64::try_from(i128::from(start) * grown.0 / UNIT).unwrap(),
                    flow: 0,
                });
            }
            let growth = Fixed(grown.0 - UNIT);
            let last = points.last().unwrap().value;
            let twr = time_weighted(start, &points).unwrap();
            let mwr = compound(
                money_weighted(day(0), start, &[], day(i64::from(days)), last).unwrap(),
                days,
            );
            // Values are whole units, so the growth is as exact as a unit of the start allows.
            let slack = UNIT / i128::from(start) * 2;
            prop_assert!((twr.0 - growth.0).abs() <= slack, "{twr:?} vs {growth:?}");
            prop_assert!((mwr.0 - growth.0).abs() <= slack, "{mwr:?} vs {growth:?}");
        }

        /// With no money moving in between, the two returns are one and the same.
        #[test]
        fn time_and_money_weighted_agree_when_no_money_moves(
            start in 1_000_i64..100_000_000,
            end in 0_i64..300_000_000,
            days in 1_u32..4_000,
        ) {
            let twr = time_weighted(start, &[Point { date: day(i64::from(days)), value: end, flow: 0 }]);
            let mwr = money_weighted(day(0), start, &[], day(i64::from(days)), end)
                .map(|daily| compound(daily, days));
            match (twr, mwr) {
                (Some(twr), Some(mwr)) => prop_assert!(close(twr, mwr), "{twr:?} vs {mwr:?}"),
                (twr, mwr) => prop_assert!(false, "{twr:?} and {mwr:?}"),
            }
        }
    }
}
