//! Every calculation with the money of a card, in one place. The screen, the tools and the files all take it from here.
/// Lines one card can be divided into.
pub const LINES: std::ops::RangeInclusive<usize> = 1..=20;

/// What is left of a use after the refunds that are linked to it.
pub fn left(amount: i64, refunds: impl IntoIterator<Item = i64>) -> i64 {
    amount + refunds.into_iter().sum::<i64>()
}

fn part(of: i64, by: i64, whole: i64) -> i64 {
    // Two amounts below a trillion multiplied do not fit into 64 bits.
    i64::try_from(i128::from(of) * i128::from(by) / i128::from(whole)).unwrap_or(0)
}

/// The tax in what is left. `refunds` are the tax of each refund, when it says one.
pub fn left_vat(vat: Option<i64>, amount: i64, left: i64, refunds: &[Option<i64>]) -> Option<i64> {
    let vat = vat?;
    if refunds.is_empty() {
        return Some(vat);
    }
    if left <= 0 || amount == 0 {
        return Some(0);
    }
    match refunds.iter().copied().sum::<Option<i64>>() {
        Some(back) => Some(vat + back),
        None => Some(part(vat, left, amount)),
    }
}

/// Even shares. What does not divide goes to the first. `None` when there is less than one for each.
pub fn shares(left: i64, people: usize) -> Option<Vec<i64>> {
    let n = i64::try_from(people)
        .ok()
        .filter(|n| *n > 0 && left >= *n)?;
    let mut out = vec![left / n; people];
    out[0] += left % n;
    Some(out)
}

pub fn diff(left: i64, lines: impl IntoIterator<Item = i64>) -> i64 {
    left - lines.into_iter().sum::<i64>()
}

/// Supply and tax of each line, given as amount and whether its tax is not deducted.
pub fn taxes(
    vat: Option<i64>,
    left: i64,
    lines: &[(i64, bool)],
) -> Vec<(Option<i64>, Option<i64>)> {
    if left <= 0 {
        return vec![(None, None); lines.len()];
    }
    let fits = diff(left, lines.iter().map(|l| l.0)) == 0;
    let mut given = 0;
    let last = lines.len().saturating_sub(1);
    lines
        .iter()
        .enumerate()
        .map(|(n, (amount, nondeduct))| {
            let own = vat.map(|vat| {
                if n == last && fits {
                    vat - given
                } else {
                    part(vat, *amount, left)
                }
            });
            given += own.unwrap_or(0);
            if *nondeduct {
                (Some(*amount), Some(0))
            } else {
                (own.map(|v| amount - v), own)
            }
        })
        .collect()
}

/// What is asked back for a line: its amount, or less when a person said so.
pub fn claim(own: Option<i64>, amount: i64) -> i64 {
    own.map_or(amount, |c| c.min(amount.max(0)))
}

/// Shops are compared without spaces, case and the word for a company.
pub fn shop(name: &str) -> String {
    let low: String = name
        .to_lowercase()
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    ["(주)", "（주）", "㈜", "주식회사"]
        .iter()
        .fold(low, |s, w| s.replace(w, ""))
}

/// Two names of one shop: one holds the other, and the shorter has two characters or more. Both are made with [`shop`].
pub fn similar(a: &str, b: &str) -> bool {
    a.chars().count().min(b.chars().count()) >= 2 && (a.contains(b) || b.contains(a))
}

/// Keeps the first and the last four digits, as `2083-****-****-1234`. The rest is never stored.
pub fn mask(number: &str) -> String {
    let marks: String = number
        .chars()
        .filter_map(|c| {
            if c.is_ascii_digit() {
                Some(c)
            } else {
                matches!(c, '*' | 'x' | 'X' | '•' | '●' | '＊').then_some('*')
            }
        })
        .collect();
    let first = marks.chars().take_while(char::is_ascii_digit).count();
    let end: String = marks
        .chars()
        .skip(marks.chars().count().saturating_sub(4))
        .collect();
    if end.len() < 4 || !end.bytes().all(|b| b.is_ascii_digit()) {
        return String::new();
    }
    let known = first >= 4 && marks.len() >= 12;
    format!(
        "{}-****-****-{end}",
        if known { &marks[..4] } else { "****" }
    )
}

pub fn last4(number: &str) -> &str {
    number.rsplit('-').next().unwrap_or_default()
}

/// Both are masked. What one of them does not say is not compared.
pub fn same_card(a: &str, b: &str) -> bool {
    let first = |n: &str| {
        n.split('-')
            .next()
            .map(str::to_string)
            .filter(|f| f != "****")
    };
    !a.is_empty() && last4(a) == last4(b) && first(a).zip(first(b)).is_none_or(|(a, b)| a == b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_left_and_its_tax() {
        assert_eq!(left(120_000, [-20_000]), 100_000);
        assert_eq!(left(41_900, [-41_900]), 0);
        assert_eq!(left(10_000, [-12_000]), -2_000);
        assert_eq!(
            left_vat(Some(10_909), 120_000, 100_000, &[None]),
            Some(9_090)
        );
        assert_eq!(100_000 - 9_090, 90_910);
        assert_eq!(
            left_vat(Some(10_909), 120_000, 100_000, &[Some(-1_818)]),
            Some(9_091)
        );
        assert_eq!(left_vat(Some(10_909), 120_000, 100_000, &[]), Some(10_909));
        assert_eq!(left_vat(None, 120_000, 100_000, &[Some(-1)]), None);
        assert_eq!(left_vat(Some(10), 100, 0, &[None]), Some(0));
        assert_eq!(left_vat(Some(10), 100, -5, &[Some(-20)]), Some(0));
        assert_eq!(
            left_vat(
                Some(900_000_000_000),
                999_999_999_999,
                999_999_999_998,
                &[None]
            ),
            Some(899_999_999_999)
        );
    }

    #[test]
    fn even_shares() {
        assert_eq!(shares(8_640, 4), Some(vec![2_160; 4]));
        assert_eq!(shares(10_000, 3), Some(vec![3_334, 3_333, 3_333]));
        assert_eq!(
            shares(10_000, 7),
            Some(vec![1_432, 1_428, 1_428, 1_428, 1_428, 1_428, 1_428])
        );
        assert_eq!(shares(3, 3), Some(vec![1, 1, 1]));
        assert_eq!(
            (shares(2, 3), shares(0, 1), shares(-5, 2), shares(5, 0)),
            (None, None, None, None)
        );
    }

    #[test]
    fn differences() {
        assert_eq!(diff(100_000, [60_000, 40_000]), 0);
        assert_eq!(diff(100_000, [60_000, 50_000]), -10_000);
    }

    #[test]
    fn tax_of_each_line() {
        let some = |all: &[(i64, i64)]| {
            all.iter()
                .map(|(s, v)| (Some(*s), Some(*v)))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            taxes(Some(9_090), 100_000, &[(60_000, false), (40_000, false)]),
            some(&[(54_546, 5_454), (36_364, 3_636)])
        );
        assert_eq!(
            taxes(Some(87_518), 962_700, &[(320_900, false); 3]),
            some(&[(291_728, 29_172), (291_728, 29_172), (291_726, 29_174)])
        );
        assert_eq!(
            taxes(Some(9_090), 100_000, &[(60_000, true), (40_000, false)]),
            some(&[(60_000, 0), (36_364, 3_636)])
        );
        // The last line takes what is left over only when the lines add up.
        assert_eq!(
            taxes(Some(9_090), 100_000, &[(60_000, false), (50_000, false)]),
            some(&[(54_546, 5_454), (45_455, 4_545)])
        );
        assert_eq!(taxes(Some(0), 0, &[(5, false)]), vec![(None, None)]);
        assert_eq!(
            taxes(None, 100, &[(60, true), (40, false)]),
            vec![(Some(60), Some(0)), (None, None)]
        );
    }

    #[test]
    fn claims_never_pass_the_line() {
        assert_eq!(
            (
                claim(Some(8_000), 10_000),
                claim(None, 10_000),
                claim(Some(8_000), 5_000),
                claim(Some(0), 5)
            ),
            (8_000, 10_000, 5_000, 0)
        );
    }

    #[test]
    fn compares_shops_and_cards() {
        assert_eq!(shop("(주) Happy Mart"), shop("happymart 주식회사"));
        assert!(
            similar("푸른렌터카", "푸른렌터카본점")
                && !similar("a", "abc")
                && !similar("", "가나")
                && !similar("가나", "다라")
        );
        assert_eq!(mask("2083-1111-2222-1234"), "2083-****-****-1234");
        assert_eq!(mask("2083********1234"), "2083-****-****-1234");
        assert_eq!(
            (
                mask("1234").as_str(),
                mask("들꽃 1234").as_str(),
                mask("").as_str(),
                mask("12").as_str()
            ),
            ("****-****-****-1234", "****-****-****-1234", "", "")
        );
        assert_eq!(mask("3782 822463 10005"), "3782-****-****-0005");
        assert!(
            same_card("2083-****-****-1234", "****-****-****-1234")
                && !same_card("2083-****-****-1234", "2084-****-****-1234")
                && !same_card("", "")
        );
        assert_eq!(mask(&mask("2083-1111-2222-1234")), "2083-****-****-1234");
    }
}
