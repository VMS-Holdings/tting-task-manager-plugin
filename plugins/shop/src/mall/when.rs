//! Times as files write them, whatever country they come from.
use crate::util::{digits, from_local, stamp};
use chrono::{DateTime, Duration, NaiveDate, Utc};

/// What comes first when a date has no four-digit year at the front.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Order {
    Day,
    Month,
    Year,
}

/// The order of `03/04/2026` in one column: a number past 12 or 31 tells it, else the money the shop sells in.
pub fn order<'a>(cells: impl Iterator<Item = &'a str>, currency: &str) -> Order {
    let near = matches!(currency, "KRW" | "JPY" | "CNY" | "TWD" | "HKD");
    let (mut day, mut month, mut year) = (false, false, false);
    for s in cells {
        let Some(([a, b, c], false)) = Parts::read(s).map(|p| (p.n, p.month.is_some())) else { continue };
        if a >= 100 || a == 0 {
            continue;
        }
        year |= c < 100 && a > 31;
        // 26.12.26 in Korea, Japan and China begins with the year.
        year |= near && c < 100 && a > 12 && b <= 12;
        day |= a > 12 && b <= 12;
        month |= b > 12 && a <= 12;
    }
    if year {
        Order::Year
    } else if day != month {
        if day { Order::Day } else { Order::Month }
    } else if near || matches!(currency, "USD" | "PHP") {
        Order::Month
    } else {
        Order::Day
    }
}

const MONTHS: [&[&str]; 12] = [
    &["jan", "ene"],
    &["feb", "fév", "fev"],
    &["mar"],
    &["apr", "abr", "avr"],
    &["may", "mai"],
    &["jun", "juin"],
    &["jul", "juil"],
    &["aug", "ago", "août", "aout"],
    &["sep", "set"],
    &["oct", "out"],
    &["nov"],
    &["dec", "dic", "déc", "dez"],
];

struct Parts {
    /// The numbers of the day as they stand; 0 where the month is a word or nothing is written.
    n: [u32; 3],
    month: Option<u32>,
    /// Seconds into the day.
    clock: Option<u32>,
    /// Minutes east of UTC.
    zone: Option<i32>,
}

impl Parts {
    fn read(s: &str) -> Option<Self> {
        let low = s.trim().to_lowercase();
        let half = [("오전", 0), ("오후", 12), ("午前", 0), ("午後", 12), ("上午", 0), ("下午", 12), ("a.m.", 0), ("p.m.", 12), ("am", 0), ("pm", 12)];
        let marked = |w: &str| {
            low.match_indices(w).any(|(i, _)| {
                let edge = |c: Option<char>| c.is_none_or(|c| !c.is_ascii_alphabetic());
                !w.is_ascii() || (edge(low[..i].chars().last()) && edge(low[i + w.len()..].chars().next()))
            })
        };
        let half = half.iter().find(|(w, _)| marked(w)).map(|x| x.1);
        let (mut n, mut month, mut clock, mut zone) = (vec![], None, vec![], None);
        let c: Vec<char> = low.chars().collect();
        let mut i = 0;
        while i < c.len() {
            let from = i;
            while i < c.len() && c[i].is_ascii_digit() {
                i += 1;
            }
            if i > from {
                let word: String = c[from..i].iter().collect();
                let before = from.checked_sub(1).map(|k| c[k]);
                let sign = matches!(before, Some('+' | '-')) && !clock.is_empty() && (word.len() == 4 || (word.len() == 2 && c.get(i) == Some(&':')) || (word.len() == 2 && i == c.len()));
                if sign {
                    let mut all = word;
                    if c.get(i) == Some(&':') {
                        all.extend(c[i + 1..].iter().take_while(|x| x.is_ascii_digit()));
                        i = c.len();
                    }
                    let all = format!("{all:0<4}");
                    let east = all.get(..2)?.parse::<i32>().ok()? * 60 + all.get(2..4)?.parse::<i32>().ok()?;
                    zone = Some(if before == Some('-') { -east } else { east });
                    continue;
                }
                let next = c.get(i).copied();
                let hour = matches!(next, Some(':' | '시' | '時' | '时')) || (matches!(next, Some('h')) && c.get(i + 1).is_some_and(char::is_ascii_digit));
                if clock.is_empty() && hour || !clock.is_empty() && clock.len() < 3 && matches!(before, Some(':' | 'h' | ' ' | '시' | '時' | '时' | '분' | '分')) {
                    clock.push(word.parse::<u32>().ok()?);
                } else if clock.is_empty() {
                    n.push(word);
                } else if before != Some('.') {
                    n.push(word);
                }
                continue;
            }
            while i < c.len() && c[i].is_alphabetic() {
                i += 1;
            }
            if i > from {
                let word: String = c[from..i].iter().collect();
                let found = MONTHS.iter().position(|m| m.iter().any(|m| word.starts_with(m)));
                if word.is_ascii() || word.chars().all(|c| c < '\u{250}') {
                    month = month.or(found.map(|m| m as u32 + 1));
                    // `2026-12-26t10:41:02z`
                    if matches!(word.as_str(), "z" | "utc" | "gmt") && !clock.is_empty() {
                        zone = zone.or(Some(0));
                    }
                }
                continue;
            }
            i += 1;
        }
        if n.iter().any(|w| w.len() == 4 && w.starts_with('0')) {
            return None;
        }
        if n.len() == 1 && n[0].len() == 8 && month.is_none() {
            n = vec![n[0][..4].into(), n[0][4..6].into(), n[0][6..].into()];
        }
        let n: Vec<u32> = n.iter().map(|w| w.parse().ok()).collect::<Option<_>>()?;
        let n = match (n[..].len(), month) {
            (3.., None) => [n[0], n[1], n[2]],
            (2.., Some(_)) => [n[0], n[1], 0],
            _ => return None,
        };
        let clock = match clock[..] {
            [] => None,
            [h, ref rest @ ..] => {
                let h = match half {
                    Some(12) if h < 12 => h + 12,
                    Some(0) if h == 12 => 0,
                    _ => h,
                };
                let (m, s) = (rest.first().copied().unwrap_or(0), rest.get(1).copied().unwrap_or(0));
                (h < 24 && m < 60 && s < 60).then_some(h * 3600 + m * 60 + s)
            }
        };
        Some(Parts { n, month, clock, zone })
    }
}

/// A time in a file, stored form. `None` when it cannot be told: `order` settles `03/04/2026`.
pub fn when(s: &str, order: Order) -> Option<String> {
    if let Ok(t) = DateTime::parse_from_rfc3339(s.trim()) {
        return Some(stamp(t.with_timezone(&Utc)));
    }
    let p = Parts::read(s)?;
    let [a, b, c] = p.n;
    let (y, m, d) = match p.month {
        Some(m) if a > 31 => (a, m, b),
        Some(m) => (b, m, a),
        None if a > 31 || (c < 100 && order == Order::Year) => (a, b, c),
        None if order == Order::Day => (c, b, a),
        None => (c, a, b),
    };
    let y = if y < 100 { y + 2000 } else { y };
    let day = NaiveDate::from_ymd_opt(y as i32, m, d)?.and_hms_opt(0, 0, 0)? + Duration::seconds(p.clock.unwrap_or(0).into());
    match p.zone {
        Some(east) => from_local(day).map(|_| stamp(day.and_utc() - Duration::minutes(east.into()))),
        None => from_local(day),
    }
}

/// The day many shops start an order number with.
pub fn day_in(no: &str) -> Option<String> {
    let day = no.get(..8).filter(|d| d.starts_with("20") && digits(d).len() == 8)?;
    when(day, Order::Year)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::util::local;

    fn read(s: &str, order: Order) -> String {
        when(s, order).map(|t| local(&t)).unwrap_or_default()
    }

    #[test]
    fn reads_times_of_many_countries() {
        for s in [
            "2026-12-26 10:41:02",
            "2026-12-26T10:41:02",
            "2026. 12. 26. 10:41",
            "2026.12.26 10:41",
            "2026/12/26 10:41",
            "2026-12-26 오전 10:41:02",
            "2026년 12월 26일 10시 41분",
            "2026年12月26日 10:41",
            "2026年12月26日 10時41分",
            "2026-12-26 09:00:00.0",
            "Dec 26, 2026 10:41 AM",
            "December 26, 2026, 10:41:02 am",
            "Sat, 26 Dec 2026 10:41:02",
            "26 déc. 2026 10:41",
            "26 de dezembro de 2026 10:41",
            "26 dic 2026 10h41",
            "12/26/26 10:41",
            "12/26/2026 10:41",
        ] {
            let want = if s.contains("09:00") { "2026-12-26 09:00" } else { "2026-12-26 10:41" };
            assert_eq!(read(s, Order::Month), want, "{s}");
        }
        assert_eq!(read("2026-12-26 오후 1:05:00", Order::Day), "2026-12-26 13:05");
        assert_eq!(read("2026-12-26 오전 12:05:00", Order::Day), "2026-12-26 00:05");
        assert_eq!(read("2026-12-26 12:05 PM", Order::Day), "2026-12-26 12:05");
        assert_eq!(read("26/12/2026", Order::Day), "2026-12-26 00:00");
        assert_eq!(read("26.12.26 10:41", Order::Year), "2026-12-26 10:41");
        assert_eq!(read("20261226", Order::Day), "2026-12-26 00:00");
        for s in ["2026-12-26 10:41:02 +0900", "2026-12-26 10:41:02+09:00", "2026-12-26T01:41:02Z", "2026-12-26 01:41:02 UTC", "Sat, 26 Dec 2026 10:41:02 +0900"] {
            assert_eq!(when(s, Order::Day).as_deref(), Some("2026-12-26T01:41:02Z"), "{s}");
        }
        for s in ["", "hello", "0012-04-26", "31/02/2026", "12", "10:41", "26/13/2026"] {
            assert_eq!(read(s, Order::Day), "", "{s}");
        }
    }

    #[test]
    fn tells_the_order_of_a_column() {
        let of = |cells: &[&str], cur: &str| order(cells.iter().copied(), cur);
        assert_eq!(of(&["03/04/2026", "26/04/2026"], "USD"), Order::Day);
        assert_eq!(of(&["03/04/2026", "04/26/2026"], "EUR"), Order::Month);
        assert_eq!(of(&["03/04/2026"], "USD"), Order::Month);
        assert_eq!(of(&["03/04/2026"], "EUR"), Order::Day);
        assert_eq!(of(&["26.12.26", "26.12.03"], "KRW"), Order::Year);
        assert_eq!(of(&["26/12/26"], "GBP"), Order::Day);
        assert_eq!(of(&["2026-12-26", "26 Dec 2026"], "EUR"), Order::Day);
    }
}
