//! The income tax withheld from a month's pay, by the simplified tax table of Korea. The table is made by a formula, so the
//! formula is here and not the table. Whole numbers only: money is counted in hundred-millionths of a won until the last line.
const S: i128 = 100_000_000;

/// The tax of the table at 10,000,000 won for a family of 1 to 11.
const TOP: [i64; 11] = [1_507_400, 1_431_570, 1_200_840, 1_170_840, 1_140_840, 1_110_840, 1_080_840, 1_050_840, 1_020_840, 990_840, 960_840];

pub fn floor10(n: i64) -> i64 {
    n.div_euclid(10) * 10
}

/// Won times hundredths of a percent.
fn pct(won: i64, hundredths: i64) -> i128 {
    i128::from(won) * i128::from(hundredths) * (S / 10_000)
}

fn table(m: i64, family: i64) -> i64 {
    let n = family.clamp(1, 11);
    if m >= 10_000_000 {
        let over = |from: i64, by: i128| i128::from(m - from) * by;
        let more = match m {
            10_000_000 => 0,
            10_000_001..=14_000_000 => over(10_000_000, 3430) + 250_000_000,
            14_000_001..=28_000_000 => over(14_000_000, 3724) + 13_970_000_000,
            28_000_001..=30_000_000 => over(28_000_000, 3920) + 66_106_000_000,
            30_000_001..=45_000_000 => over(30_000_000, 4000) + 73_946_000_000,
            45_000_001..=87_000_000 => over(45_000_000, 4200) + 133_946_000_000,
            _ => over(87_000_000, 4500) + 310_346_000_000,
        };
        return TOP[n as usize - 1] + (more / 10_000) as i64;
    }
    let w = if m < 1_500_000 { 5_000 } else if m < 3_000_000 { 10_000 } else { 20_000 };
    let a = m / w * w + w / 2;
    let y = a * 12;
    let earned = match y {
        ..=5_000_000 => pct(y, 7000),
        5_000_001..=15_000_000 => pct(3_500_000, 10_000) + pct(y - 5_000_000, 4000),
        15_000_001..=45_000_000 => pct(7_500_000, 10_000) + pct(y - 15_000_000, 1500),
        45_000_001..=100_000_000 => pct(12_000_000, 10_000) + pct(y - 45_000_000, 500),
        _ => pct(14_750_000, 10_000) + pct(y - 100_000_000, 200),
    };
    // 4.5% and 4,490,000 are what the table was made with, not the rates of today.
    let pension = floor10((a / 1000 * 1000).min(4_490_000) * 45 / 1000) * 12;
    let (base, by) = match (n, y) {
        (1, ..=45_000_000) => (3_100_000, 400),
        (2, ..=45_000_000) => (3_600_000, 400),
        (_, ..=45_000_000) => (5_000_000, 700),
        (1, ..=70_000_000) => (3_100_000, 150),
        (2, ..=70_000_000) => (3_600_000, 200),
        (_, ..=70_000_000) => (5_000_000, 500),
        (1, _) => (3_100_000, 50),
        (2, _) => (3_600_000, 100),
        _ => (5_000_000, 300),
    };
    let mut special = pct(base, 10_000) + pct(y, by);
    if y > 30_000_000 && y <= 45_000_000 {
        special -= pct(y - 30_000_000, 500);
    }
    if n >= 3 && y > 40_000_000 {
        special += pct(y - 40_000_000, 400);
    }
    let b = (i128::from(y - 1_500_000 * n - pension) * S - earned - special).max(0);
    let won = |n: i128| n * S;
    let t = if b <= won(14_000_000) {
        b * 6 / 100
    } else if b <= won(50_000_000) {
        b * 15 / 100 - won(1_260_000)
    } else if b <= won(88_000_000) {
        b * 24 / 100 - won(5_760_000)
    } else {
        b * 35 / 100 - won(15_440_000)
    };
    let credit = if t <= won(500_000) { t * 55 / 100 } else { won(275_000) + (t - won(500_000)) * 30 / 100 };
    let most = match y {
        ..=55_000_000 => won(660_000),
        55_000_001..=70_000_000 => won(630_000).max(won(660_000) - i128::from(y - 55_000_000) * S / 2),
        _ => won(500_000).max(won(630_000) - i128::from(y - 70_000_000) * S / 2),
    };
    let tax = ((t - credit.min(most)) / (won(120))) as i64 * 10;
    if tax < 1000 { 0 } else { tax }
}

/// What children of 8 to 20 take off, by the day of payment.
pub fn children(kids: i64, pay_day: &str) -> i64 {
    let (one, two, more) = if pay_day < "2026-03-01" { (12_500, 29_160, 25_000) } else { (20_830, 45_830, 33_330) };
    match kids {
        ..=0 => 0,
        1 => one,
        n => two + (n - 2) * more,
    }
}

/// `share` is 80, 100 or 120 percent.
pub fn withheld(taxable: i64, family: i64, kids: i64, share: i64, pay_day: &str) -> i64 {
    let m = taxable.max(0);
    let mut tax = table(m, family);
    if family > 11 {
        tax = (tax - (table(m, 10) - tax) * (family - 11)).max(0);
    }
    let tax = (tax - children(kids, pay_day)).max(0);
    let tax = floor10(tax * share / 100);
    if tax < 1000 { 0 } else { tax }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn follows_the_table() {
        let rows = [
            (1_055_000, [0, 0, 0, 0, 0]),
            (1_060_000, [1_040, 0, 0, 0, 0]),
            (1_500_000, [8_920, 4_420, 0, 0, 0]),
            (2_500_000, [35_600, 28_600, 16_530, 13_150, 0]),
            (3_000_000, [74_350, 56_850, 31_940, 26_690, 0]),
            (3_500_000, [127_220, 102_220, 62_460, 49_340, 10_640]),
            (3_750_000, [156_560, 131_560, 81_230, 68_110, 15_460]),
            (4_580_000, [276_560, 248_120, 183_670, 164_920, 49_900]),
            (5_000_000, [335_470, 306_710, 237_850, 219_100, 87_850]),
            (5_840_000, [470_380, 441_000, 372_100, 353_350, 222_100]),
            (7_000_000, [732_700, 684_290, 557_350, 527_350, 377_720]),
            (8_340_000, [1_036_740, 986_720, 840_480, 810_480, 600_480]),
            (9_240_000, [1_251_470, 1_196_240, 1_037_040, 1_007_040, 797_040]),
            (9_980_000, [1_503_990, 1_428_170, 1_198_650, 1_168_650, 958_650]),
        ];
        for (m, want) in rows {
            assert_eq!([1, 2, 3, 4, 11].map(|n| table(m, n)), want, "{m}");
        }
        for (m, want) in [(14_000_000, 2_904_400), (20_000_000, 5_138_800), (30_000_000, 8_902_000), (50_000_000, 17_002_000), (90_000_000, 33_892_000)] {
            assert_eq!(withheld(m, 1, 0, 100, "2026-12-31"), want, "{m}");
        }
    }

    #[test]
    fn takes_off_children_and_large_families() {
        let of = |m, n, kids, share| withheld(m, n, kids, share, "2026-03-01");
        assert_eq!((of(5_000_000, 12, 0, 100), of(5_000_000, 13, 0, 100)), (69_100, 50_350));
        assert_eq!([100, 80, 120].map(|s| of(3_500_000, 3, 1, s)), [41_630, 33_300, 49_950]);
        assert_eq!((of(3_500_000, 4, 2, 100), of(5_000_000, 5, 3, 100), of(2_500_000, 3, 1, 100)), (3_510, 121_190, 0));
        assert_eq!((children(3, "2026-02-28"), children(3, "2026-03-01")), (54_160, 79_160));
    }
}
