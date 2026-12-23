//! A document's figures: each line's amount, the tax of each code and of each of its parts, and
//! the totals, as EN 16931 works them out, so that an e-invoice says exactly what the paper says.
//!
//! - A line's amount is its quantity times its unit price, less its discount, rounded half away
//!   from nought to the currency's unit ([`line_amount`]).
//! - Tax is worked out for each tax code and each of its parts (a state's rate, a city's) on the
//!   sum of the amounts of the lines taxed under the code, at the part's rate, rounded half away
//!   from nought.
//! - Where prices include tax, each code's lines add up to its gross, and its net is taken out
//!   of that gross; each line's net is its share of it, never a whole cent out. What is left
//!   between the gross and the net and tax worked out from it, a cent or so, is the document's
//!   rounding amount.

use std::cmp::Reverse;

use books_domain::{Rate, Rounding};

use crate::exact::Exact;

/// A line's amount, in the currency's smallest units: its quantity times its unit price, less
/// its discount, rounded half away from nought. `places` is how many decimal places the
/// currency has. `None` if the amount is too large to hold, or the discount is more than all.
pub fn line_amount(quantity: Exact, price: Exact, discount: Rate, places: u8) -> Option<i64> {
    let kept = discount.denominator().checked_sub(discount.numerator())?;
    if kept < 0 {
        return None;
    }
    let numerator = i128::from(quantity.numerator())
        .checked_mul(i128::from(price.numerator()))?
        .checked_mul(10_i128.checked_pow(u32::from(places))?)?
        .checked_mul(i128::from(kept))?;
    let denominator = i128::from(quantity.denominator())
        .checked_mul(i128::from(price.denominator()))?
        .checked_mul(i128::from(discount.denominator()))?;
    let rounded = Rounding::HalfAwayFromZero.divide(numerator, denominator)?;
    i64::try_from(rounded).ok()
}

/// One line of a document, as far as its figures go.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Line {
    /// The line's amount: without tax, or with it where the document's prices include tax.
    pub amount: i64,
    /// Which of the document's tax codes it is taxed under, by its place in the list of codes;
    /// `None` for a line no tax is charged on.
    pub code: Option<usize>,
}

/// The tax one part of a code charges: a state's share of a code, or a city's.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct TaxPart {
    /// The code, by its place in the list of codes.
    pub code: usize,
    /// The part, by its place in the code's list of rates.
    pub part: usize,
    pub rate: Rate,
    /// The sum of the nets of the lines taxed under the code.
    pub base: i64,
    pub amount: i64,
}

/// What a document's lines add up to.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Figures {
    /// Each line's amount without tax, in the lines' order. Where prices exclude tax, each is
    /// the line's own amount.
    pub nets: Vec<i64>,
    /// The tax of each part of each code a line is taxed under, codes in the order given and
    /// each code's parts in their order.
    pub taxes: Vec<TaxPart>,
    /// The sum of the nets.
    pub net: i64,
    /// The sum of the taxes.
    pub tax: i64,
    /// What is left between prices that include tax and the net and tax worked out from them.
    /// Always nought where prices exclude tax.
    pub rounding: i64,
    /// What the document comes to: its net, its tax and its rounding.
    pub total: i64,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, thiserror::Error)]
pub enum FiguresError {
    #[error("the document's figures are too large to add up")]
    TooLarge,
    #[error("a line is taxed under a code the document does not have")]
    NoSuchCode,
}

/// Works out a document's figures from its lines and the rates of its codes' parts, each code
/// a list of its parts' rates on the document's tax point.
pub fn work_out(
    lines: &[Line],
    codes: &[Vec<Rate>],
    prices_include_tax: bool,
) -> Result<Figures, FiguresError> {
    let too_large = || FiguresError::TooLarge;
    if lines
        .iter()
        .any(|line| line.code.is_some_and(|code| code >= codes.len()))
    {
        return Err(FiguresError::NoSuchCode);
    }
    let mut nets: Vec<i64> = lines.iter().map(|line| line.amount).collect();
    let mut taxes = Vec::new();
    for (code, parts) in codes.iter().enumerate() {
        let members: Vec<usize> = (0..lines.len())
            .filter(|&index| lines[index].code == Some(code))
            .collect();
        if members.is_empty() {
            continue;
        }
        if prices_include_tax {
            let whole = parts
                .iter()
                .try_fold(Rate::ZERO, |sum, part| sum.plus(*part))
                .map_err(|_| too_large())?;
            let gross: i128 = members
                .iter()
                .map(|&index| i128::from(lines[index].amount))
                .sum();
            // A gross amount's net is the gross over one and the rate.
            let denominator = i128::from(whole.denominator());
            let with_tax = denominator + i128::from(whole.numerator());
            let net_of = |gross: i128| gross.checked_mul(denominator).ok_or_else(too_large);
            let base = Rounding::HalfAwayFromZero
                .divide(net_of(gross)?, with_tax)
                .ok_or_else(too_large)?;
            // Each line's net is taken out of its own gross, and together they are the code's.
            let exact = members
                .iter()
                .map(|&index| net_of(i128::from(lines[index].amount)))
                .collect::<Result<Vec<_>, _>>()?;
            let shares = add_up(&exact, with_tax, base).ok_or_else(too_large)?;
            for (&index, share) in members.iter().zip(shares) {
                nets[index] = share;
            }
        }
        let base: i128 = members.iter().map(|&index| i128::from(nets[index])).sum();
        let base = i64::try_from(base).map_err(|_| too_large())?;
        for (part, rate) in parts.iter().enumerate() {
            let amount = rate
                .of(base, Rounding::HalfAwayFromZero)
                .ok_or_else(too_large)?;
            taxes.push(TaxPart {
                code,
                part,
                rate: *rate,
                base,
                amount,
            });
        }
    }
    let net: i128 = nets.iter().copied().map(i128::from).sum();
    let tax: i128 = taxes.iter().map(|part| i128::from(part.amount)).sum();
    let total: i128 = if prices_include_tax {
        lines.iter().map(|line| i128::from(line.amount)).sum()
    } else {
        net + tax
    };
    let rounding = total - net - tax;
    Ok(Figures {
        nets,
        taxes,
        net: i64::try_from(net).map_err(|_| too_large())?,
        tax: i64::try_from(tax).map_err(|_| too_large())?,
        rounding: i64::try_from(rounding).map_err(|_| too_large())?,
        total: i64::try_from(total).map_err(|_| too_large())?,
    })
}

/// `total` shared out in proportion to `weights`, each share within a cent of its exact part, so
/// that the shares add up to the total. Where the weights add up to nought, the largest takes it
/// all. `None` if the figures are too large, or there are no weights.
pub fn share_out(total: i64, weights: &[i64]) -> Option<Vec<i64>> {
    // The first of the largest, should two be as large.
    let largest = (0..weights.len())
        .rev()
        .max_by_key(|&index| weights[index].unsigned_abs())?;
    let whole: i128 = weights.iter().copied().map(i128::from).sum();
    if whole == 0 {
        let mut shares = vec![0_i64; weights.len()];
        shares[largest] = total;
        return Some(shares);
    }
    let total = i128::from(total);
    let exact = weights
        .iter()
        .map(|&weight| total.checked_mul(i128::from(weight) * whole.signum()))
        .collect::<Option<Vec<_>>>()?;
    add_up(&exact, whole.abs(), total)
}

/// Exact amounts, each a numerator over the one `denominator`, which is more than nought, as
/// whole ones that add up to `total`, their sum rounded. Each is rounded half away from nought,
/// and the cents by which that misses the total are taken or given one at a time, to those
/// nearest to being rounded the other way, so that none is ever a whole cent out. Where two are
/// as near, the larger comes first; and of amounts all alike, the earlier end up with more.
/// `None` if the figures are too large.
fn add_up(exact: &[i128], denominator: i128, total: i128) -> Option<Vec<i64>> {
    let mut nearest = exact
        .iter()
        .map(|&numerator| Rounding::HalfAwayFromZero.divide(numerator, denominator))
        .collect::<Option<Vec<_>>>()?;
    let missing = total - nearest.iter().sum::<i128>();
    if missing != 0 {
        let step = missing.signum();
        let mut order: Vec<usize> = (0..exact.len()).collect();
        order.sort_by_key(|&index| {
            // How far it was rounded away from where the missing cents would take it.
            let owed = (exact[index] - nearest[index] * denominator) * step;
            let taken_from = nearest[index].signum() == -step;
            let place = if taken_from {
                index
            } else {
                exact.len() - index
            };
            Reverse((owed, exact[index].unsigned_abs(), place))
        });
        let each = usize::try_from(missing.unsigned_abs()).ok()?;
        for &index in order.iter().cycle().take(each) {
            nearest[index] += step;
        }
    }
    nearest
        .into_iter()
        .map(|amount| i64::try_from(amount).ok())
        .collect()
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    fn percent(text: &str) -> Rate {
        Rate::parse_percent(text).unwrap()
    }

    fn exact(text: &str) -> Exact {
        Exact::parse(text).unwrap()
    }

    #[test]
    fn a_line_is_its_quantity_times_its_price_less_its_discount() {
        // 10 hours at 85.00.
        assert_eq!(
            line_amount(exact("10"), exact("85"), Rate::ZERO, 2),
            Some(85_000)
        );
        // 3 at 19.99, 10% off: 53.973 rounds to 53.97.
        assert_eq!(
            line_amount(exact("3"), exact("19.99"), percent("10"), 2),
            Some(5_397)
        );
        // Halfway goes away from nought, either way.
        assert_eq!(
            line_amount(exact("1"), exact("0.125"), Rate::ZERO, 2),
            Some(13)
        );
        assert_eq!(
            line_amount(exact("-1"), exact("0.125"), Rate::ZERO, 2),
            Some(-13)
        );
        // A quarter of an hour at a third of a hundred.
        assert_eq!(
            line_amount(exact("0.25"), exact("33.333"), Rate::ZERO, 2),
            Some(833)
        );
        // Yen have no smaller unit.
        assert_eq!(
            line_amount(exact("3"), exact("333.5"), Rate::ZERO, 0),
            Some(1_001)
        );
        // All of it off is nothing; more than all of it is refused.
        assert_eq!(
            line_amount(exact("2"), exact("50"), percent("100"), 2),
            Some(0)
        );
        assert_eq!(
            line_amount(exact("2"), exact("50"), Rate::new(3, 2).unwrap(), 2),
            None
        );
    }

    #[test]
    fn tax_is_worked_out_for_each_part_on_the_sum_of_a_codes_lines() {
        // Seattle: Washington's 6.5% and a made-up city rate of 3.85%; one line untaxed.
        let codes = vec![vec![percent("6.5"), percent("3.85")]];
        let lines = [
            Line {
                amount: 8_500,
                code: Some(0),
            },
            Line {
                amount: 1_999,
                code: Some(0),
            },
            Line {
                amount: 500,
                code: None,
            },
        ];
        let figures = work_out(&lines, &codes, false).unwrap();
        assert_eq!(figures.nets, [8_500, 1_999, 500]);
        // 104.99 at 6.5% is 6.82435, at 3.85% 4.042115: each rounded once, on the sum.
        assert_eq!(
            figures.taxes,
            [
                TaxPart {
                    code: 0,
                    part: 0,
                    rate: percent("6.5"),
                    base: 10_499,
                    amount: 682
                },
                TaxPart {
                    code: 0,
                    part: 1,
                    rate: percent("3.85"),
                    base: 10_499,
                    amount: 404
                },
            ]
        );
        assert_eq!(
            (figures.net, figures.tax, figures.rounding),
            (10_999, 1_086, 0)
        );
        assert_eq!(figures.total, 12_085);
    }

    #[test]
    fn prices_that_include_tax_have_their_net_taken_out_of_them() {
        // German VAT at 19%, prices with it: 119.00 and 10.00.
        let codes = vec![vec![percent("19")]];
        let lines = [
            Line {
                amount: 11_900,
                code: Some(0),
            },
            Line {
                amount: 1_000,
                code: Some(0),
            },
        ];
        let figures = work_out(&lines, &codes, true).unwrap();
        // 129.00 gross is 108.40 net (108.4034); the lines' own nets, 100.00 and 8.40, add up.
        assert_eq!(figures.nets, [10_000, 840]);
        assert_eq!(figures.net, 10_840);
        // 19% of 108.40 is 20.596, so 20.60; and 108.40 + 20.60 is exactly 129.00.
        assert_eq!(figures.tax, 2_060);
        assert_eq!((figures.rounding, figures.total), (0, 12_900));

        // Mostly the net and the tax worked out from it come back to the gross: 0.99 is 0.83
        // net (0.8319) and 0.16 tax (0.1577); 1.07 is 0.90 (0.8992) and 0.17 (0.171).
        let figures = work_out(
            &[Line {
                amount: 99,
                code: Some(0),
            }],
            &codes,
            true,
        )
        .unwrap();
        assert_eq!(
            (figures.net, figures.tax, figures.rounding, figures.total),
            (83, 16, 0, 99)
        );
        let figures = work_out(
            &[Line {
                amount: 107,
                code: Some(0),
            }],
            &codes,
            true,
        )
        .unwrap();
        assert_eq!((figures.net, figures.tax, figures.rounding), (90, 17, 0));
        // Where they miss it, the cent is the rounding amount: 0.03 is 0.03 net (0.0252) and
        // 0.01 tax (0.0057), a cent over, so the rounding takes a cent off.
        let figures = work_out(
            &[Line {
                amount: 3,
                code: Some(0),
            }],
            &codes,
            true,
        )
        .unwrap();
        assert_eq!(
            (figures.net, figures.tax, figures.rounding, figures.total),
            (3, 1, -1, 3)
        );
    }

    #[test]
    fn a_cent_left_over_where_prices_include_tax_is_the_rounding_amount() {
        // Two parts, each rounded on its own: 10.00 gross at 6.5% and 3.85% together (10.35%)
        // is 9.0620 net, so 9.06; 6.5% of it is 0.5889 (0.59) and 3.85% 0.3488 (0.35), which
        // with 9.06 make 10.00. 2.00 gross is 1.8124 (1.81) net, 0.1177 (0.12) and 0.0697 (0.07)
        // tax: 2.00 again. 3.00 gross: 2.7187 (2.72), 0.1768 (0.18), 0.1047 (0.10): 3.00.
        // 7.00 gross: 6.3434 (6.34), 0.4121 (0.41), 0.2441 (0.24): 6.99, a cent short.
        let codes = vec![vec![percent("6.5"), percent("3.85")]];
        let figures = work_out(
            &[Line {
                amount: 700,
                code: Some(0),
            }],
            &codes,
            true,
        )
        .unwrap();
        assert_eq!((figures.net, figures.tax), (634, 65));
        assert_eq!((figures.rounding, figures.total), (1, 700));
    }

    #[test]
    fn credit_lines_and_lines_that_cancel_out_still_add_up() {
        let codes = vec![vec![percent("19")]];
        let lines = [
            Line {
                amount: 11_900,
                code: Some(0),
            },
            Line {
                amount: -11_900,
                code: Some(0),
            },
            Line {
                amount: 595,
                code: Some(0),
            },
        ];
        let figures = work_out(&lines, &codes, true).unwrap();
        assert_eq!(figures.nets.iter().sum::<i64>(), figures.net);
        assert_eq!(figures.net + figures.tax + figures.rounding, figures.total);
        assert_eq!(figures.total, 595);
    }

    #[test]
    fn cents_left_over_are_shared_among_the_lines_that_include_tax() {
        // Ten things at 0.03 with 19% in it, and one at 5.00. The ten are 0.0252 net each, so
        // 0.03; all eleven are 5.30 gross and 4.45 net (4.4538), five cents under their sum.
        // No line gives up more than one of them, and none comes out less than nothing.
        let codes = vec![vec![percent("19")]];
        let mut lines = vec![
            Line {
                amount: 3,
                code: Some(0),
            };
            10
        ];
        lines.push(Line {
            amount: 500,
            code: Some(0),
        });
        let figures = work_out(&lines, &codes, true).unwrap();
        assert_eq!(figures.nets, [3, 3, 3, 3, 3, 2, 2, 2, 2, 2, 420]);
        assert_eq!(
            (figures.net, figures.tax, figures.rounding, figures.total),
            (445, 85, 0, 530)
        );

        // The same as credits.
        for line in &mut lines {
            line.amount = -line.amount;
        }
        let figures = work_out(&lines, &codes, true).unwrap();
        assert_eq!(figures.nets, [-3, -3, -3, -3, -3, -2, -2, -2, -2, -2, -420]);

        // A cent goes where it is nearest right: 0.05, 0.05 and 0.16 are 0.0420, 0.0420 and
        // 0.1345 net, which is 0.04, 0.04 and 0.13, but together 0.22 (0.2185).
        let lines = [5, 5, 16].map(|amount| Line {
            amount,
            code: Some(0),
        });
        assert_eq!(work_out(&lines, &codes, true).unwrap().nets, [4, 4, 14]);
    }

    #[test]
    fn a_line_under_a_code_the_document_lacks_is_refused() {
        let lines = [Line {
            amount: 100,
            code: Some(1),
        }];
        assert_eq!(
            work_out(&lines, &[vec![percent("19")]], false),
            Err(FiguresError::NoSuchCode)
        );
    }

    #[test]
    fn shares_add_up_to_the_whole() {
        assert_eq!(share_out(100, &[1, 1, 1]), Some(vec![34, 33, 33]));
        assert_eq!(share_out(-7, &[3, 1]), Some(vec![-5, -2]));
        assert_eq!(share_out(10, &[5, -5]), Some(vec![10, 0]));
        assert_eq!(share_out(10, &[]), None);
        // Seven cents over ten alike: none gets two of them.
        assert_eq!(
            share_out(7, &[1; 10]),
            Some(vec![1, 1, 1, 1, 1, 1, 1, 0, 0, 0])
        );
        assert_eq!(share_out(-3, &[1; 5]), Some(vec![-1, -1, -1, 0, 0]));
        // Nor does one with no part in it get any.
        assert_eq!(share_out(2, &[0, 1, 1, 1]), Some(vec![0, 1, 1, 0]));
    }

    fn rates() -> impl Strategy<Value = Rate> {
        prop_oneof![
            Just(Rate::ZERO),
            Just(Rate::parse_percent("5").unwrap()),
            Just(Rate::parse_percent("7").unwrap()),
            Just(Rate::parse_percent("19").unwrap()),
            Just(Rate::parse_percent("6.5").unwrap()),
            Just(Rate::parse_percent("3.85").unwrap()),
            Just(Rate::parse_percent("8.875").unwrap()),
        ]
    }

    fn documents() -> impl Strategy<Value = (Vec<Line>, Vec<Vec<Rate>>)> {
        prop::collection::vec(prop::collection::vec(rates(), 1..4), 1..4).prop_flat_map(|codes| {
            let count = codes.len();
            let lines = prop::collection::vec(
                (-10_000_000_i64..10_000_000, prop::option::of(0..count))
                    .prop_map(|(amount, code)| Line { amount, code }),
                0..12,
            );
            (lines, Just(codes))
        })
    }

    proptest! {
        #[test]
        fn the_figures_always_add_up((lines, codes) in documents(), include in any::<bool>()) {
            let figures = work_out(&lines, &codes, include).unwrap();
            prop_assert_eq!(figures.nets.iter().sum::<i64>(), figures.net);
            prop_assert_eq!(figures.taxes.iter().map(|part| part.amount).sum::<i64>(), figures.tax);
            prop_assert_eq!(figures.net + figures.tax + figures.rounding, figures.total);
            if include {
                prop_assert_eq!(figures.total, lines.iter().map(|line| line.amount).sum::<i64>());
                // Rounding never drifts: at most a cent for each part of each code, and one more
                // for each code's own net.
                let bound: usize = codes.iter().map(|parts| parts.len() + 1).sum();
                prop_assert!(figures.rounding.unsigned_abs() as usize <= bound);
            } else {
                prop_assert_eq!(figures.rounding, 0);
                prop_assert_eq!(&figures.nets, &lines.iter().map(|line| line.amount).collect::<Vec<_>>());
            }
            // Each line's net is within a cent of its own share, however many lines there are.
            if include {
                for (line, &net) in lines.iter().zip(&figures.nets) {
                    let whole = line.code.map_or(Rate::ZERO, |code| {
                        codes[code].iter().fold(Rate::ZERO, |sum, part| sum.plus(*part).unwrap())
                    });
                    let (num, den) = (i128::from(whole.numerator()), i128::from(whole.denominator()));
                    let off = i128::from(net) * (den + num) - i128::from(line.amount) * den;
                    prop_assert!(off.abs() < den + num, "{} is not {} net", line.amount, net);
                }
            }
            // Each part's base is the sum of its code's nets, and its tax that base at its rate.
            for part in &figures.taxes {
                let base: i64 = lines
                    .iter()
                    .zip(&figures.nets)
                    .filter(|(line, _)| line.code == Some(part.code))
                    .map(|(_, net)| *net)
                    .sum();
                prop_assert_eq!(part.base, base);
                prop_assert_eq!(Some(part.amount), part.rate.of(base, Rounding::HalfAwayFromZero));
            }
        }

        #[test]
        fn shares_always_add_up(total in -1_000_000_i64..1_000_000, weights in prop::collection::vec(-100_000_i64..100_000, 1..8)) {
            let shares = share_out(total, &weights).unwrap();
            prop_assert_eq!(shares.iter().sum::<i64>(), total);
        }
    }
}
