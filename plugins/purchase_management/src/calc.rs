//! Every sum of the plugin, in whole numbers. Quantities are in thousandths, prices in ten-thousandths of the usual unit of the
//! currency, amounts in its smallest unit, rates in hundredths of a percent.
use plugin_kit::rpc::{Out, user};

pub const ONE: i64 = 1_000;
pub const PRICE: i64 = 10_000;
pub const WHOLE: i64 = 10_000;
/// The largest whole number the screen can hold exactly.
pub const MOST: i64 = 9_007_199_254_740_991;
/// Days of a month, 30.4375, as a fraction.
const MONTH: (i128, i128) = (487, 16);

/// Halves go away from zero.
fn round(n: i128, d: i128) -> i128 {
    let half = if n < 0 { -d / 2 } else { d / 2 };
    (n + half) / d
}

fn ceil(n: i128, d: i128) -> i128 {
    n.div_euclid(d) + i128::from(n.rem_euclid(d) != 0)
}

fn fits(n: i128) -> Out<i64> {
    i64::try_from(n).ok().filter(|n| n.abs() <= MOST).ok_or_else(|| user("error.amount_large"))
}

/// Digits after the point in amounts of a currency.
pub fn digits(currency: &str) -> u32 {
    if ["KRW", "JPY", "VND", "CLP"].contains(&currency) { 0 } else { 2 }
}

pub fn line(qty: i64, price: i64, discount: i64, digits: u32) -> Out<i64> {
    let n = i128::from(qty) * i128::from(price) * i128::from(WHOLE - discount) * 10_i128.pow(digits);
    fits(round(n, i128::from(ONE) * i128::from(PRICE) * i128::from(WHOLE)))
}

pub fn tax(net: i64, rate: i64) -> Out<i64> {
    fits(round(i128::from(net) * i128::from(rate), i128::from(WHOLE)))
}

/// The net amount and the tax of each rate, the lowest rate first.
pub fn by_rate(lines: &[(i64, i64)]) -> Out<Vec<(i64, i64, i64)>> {
    let mut nets = std::collections::BTreeMap::<i64, i128>::new();
    for (rate, amount) in lines {
        *nets.entry(*rate).or_default() += i128::from(*amount);
    }
    nets.into_iter().map(|(rate, net)| fits(net).and_then(|net| Ok((rate, net, tax(net, rate)?)))).collect()
}

pub fn add(amounts: impl IntoIterator<Item = i64>) -> Out<i64> {
    fits(amounts.into_iter().map(i128::from).sum())
}

/// An amount divided by a quantity, as a price. None without a quantity.
pub fn mean(amount: i64, qty: i64, digits: u32) -> Option<i64> {
    (qty != 0).then(|| round(i128::from(amount) * i128::from(ONE) * i128::from(PRICE), i128::from(qty) * 10_i128.pow(digits)) as i64)
}

/// What was used in a time of `months` (a fraction), as the need of one month.
pub fn monthly(used: i64, months: (i64, i64)) -> i64 {
    round(i128::from(used) * i128::from(months.1), i128::from(months.0)) as i64
}

/// How many whole units to order so that they last `days`.
pub fn suggest(used: i64, months: (i64, i64), days: i64, pct: i64, on_hand: i64, coming: i64) -> i64 {
    let have = i128::from(on_hand.max(0)) + i128::from(coming.max(0));
    let n = i128::from(used) * i128::from(months.1) * i128::from(days) * MONTH.1 * i128::from(pct);
    let d = i128::from(months.0) * MONTH.0 * 100;
    whole(ceil(n - have * d, d * i128::from(ONE)))
}

pub fn suggest_from_forecast(forecast: i64, pct: i64) -> i64 {
    whole(ceil(i128::from(-forecast.min(0)) * i128::from(pct), 100 * i128::from(ONE)))
}

fn whole(units: i128) -> i64 {
    (units.max(0) * i128::from(ONE)).min(i128::from(MOST)) as i64
}

/// Up to the highest stock once the forecast is under the lowest, in whole packs of `multiple`.
pub fn short(forecast: i64, min: i64, max: i64, multiple: i64) -> i64 {
    if forecast >= min {
        return 0;
    }
    let n = max.max(min) - forecast;
    if multiple > 0 { ceil(i128::from(n), i128::from(multiple)) as i64 * multiple } else { n }
}

/// The need of one day. `used` over `months` as in [`suggest`].
pub fn daily(used: i64, months: (i64, i64), pct: i64) -> i64 {
    round(i128::from(used) * i128::from(months.1) * MONTH.1 * i128::from(pct), i128::from(months.0) * MONTH.0 * 100) as i64
}

/// Lowest and highest stock, in whole units, for a need of `used` over `months`. The highest is counted from the rounded lowest.
pub fn min_max(used: i64, months: (i64, i64), pct: i64, min_days: i64, gap_days: i64) -> (i64, i64) {
    let one = i128::from(ONE);
    let n = i128::from(used) * i128::from(months.1) * MONTH.1 * i128::from(pct);
    let d = i128::from(months.0) * MONTH.0 * 100;
    let min = round(n * i128::from(min_days), d * one) * one;
    let max = round(min * d + n * i128::from(gap_days), d * one) * one;
    (min as i64, max as i64)
}

/// `part` of `all` in hundredths of a percent. None without a whole.
pub fn share(part: i64, all: i64) -> Option<i64> {
    (all != 0).then(|| round(i128::from(part) * i128::from(WHOLE), i128::from(all)) as i64)
}

#[cfg(test)]
mod tests {
    use super::*;
    const DAYS30: (i64, i64) = (1, 1);
    const YEAR: (i64, i64) = (12, 1);

    #[test]
    fn lines_round_halves_away_from_zero() {
        assert_eq!(line(3_000, 12_505_000, 1_000, 0).unwrap(), 3_376);
        assert_eq!(line(2_500, 33_330, 0, 2).unwrap(), 833);
        assert_eq!(line(-1_000, 5_025_000, 0, 0).unwrap(), -503);
        assert_eq!(line(0, 5_000, 0, 0).unwrap(), 0);
        assert_eq!(line(5_000, 5_000, WHOLE, 2).unwrap(), 0);
        assert_eq!(line(999_999_999_000, 9_007_199_254_740_991, 0, 2).unwrap_err().1, "error.amount_large");
    }

    #[test]
    fn tax_is_counted_once_for_each_rate() {
        assert_eq!(by_rate(&[(1_500, 401_800), (1_500, 409_200), (1_500, 350_000)]).unwrap(), [(1_500, 1_161_000, 174_150)]);
        assert_eq!(by_rate(&[(1_000, 3_376), (0, 50)]).unwrap(), [(0, 50, 0), (1_000, 3_376, 338)]);
        assert_eq!(by_rate(&[(1_000, 5), (1_000, 5)]).unwrap(), [(1_000, 10, 1)]);
    }

    #[test]
    fn suggests_whole_units_for_the_days_to_come() {
        assert_eq!(suggest(114_000, YEAR, 90, 150, 0, 35_000), 8_000);
        assert_eq!(suggest(203_000, YEAR, 90, 150, 20_000, 0), 56_000);
        assert_eq!(suggest(40_000, DAYS30, 14, 100, 0, 0), 19_000);
        assert_eq!(suggest(40_000, DAYS30, 14, 100, -5_000, 0), 19_000);
        assert_eq!(suggest(114_000, YEAR, 30, 100, 0, 35_000), 0);
        assert_eq!(suggest(40_000, DAYS30, 0, 100, 0, 0), 0);
        assert_eq!([-14_000, -62_000, -183_000, 0, 5_000].map(|f| suggest_from_forecast(f, 120)), [17_000, 75_000, 220_000, 0, 0]);
    }

    #[test]
    fn orders_up_to_the_highest_stock() {
        assert_eq!(short(5_000, 9_000, 24_000, 0), 19_000);
        assert_eq!(short(-2_000, 75_000, 225_000, 0), 227_000);
        assert_eq!(short(5_000, 9_000, 24_000, 12_000), 24_000);
        assert_eq!(short(9_000, 9_000, 24_000, 0), 0);
        assert_eq!(short(5_000, 9_000, 0, 0), 4_000);
    }

    #[test]
    fn lowest_and_highest_follow_the_daily_need() {
        assert_eq!(min_max(40_000, DAYS30, 100, 9, 15), (12_000, 32_000));
        assert_eq!(min_max(0, DAYS30, 100, 9, 15), (0, 0));
        assert_eq!(daily(40_000, DAYS30, 100), 1_314);
        assert_eq!(monthly(114_000, YEAR), 9_500);
    }

    #[test]
    fn means_and_shares() {
        assert_eq!(mean(11_154, 39_000, 0), Some(2_860_000));
        assert_eq!((mean(5, 0, 0), share(1, 0), share(60, 100), share(3, 4)), (None, None, Some(6_000), Some(7_500)));
    }
}
