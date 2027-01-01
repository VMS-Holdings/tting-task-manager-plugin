//! Days and times as card statements and receipts write them. Nothing is moved to another time zone.
use chrono::{Datelike, Days, Local, NaiveDate};

pub fn today() -> NaiveDate {
    Local::now().date_naive()
}

pub fn iso(day: NaiveDate) -> String {
    day.format("%Y-%m-%d").to_string()
}

/// Only `YYYY-MM-DD` of a day there is.
pub fn day(text: &str) -> Option<NaiveDate> {
    let shape = text.len() == 10
        && text.bytes().enumerate().all(|(n, b)| {
            if n == 4 || n == 7 {
                b == b'-'
            } else {
                b.is_ascii_digit()
            }
        });
    if shape {
        NaiveDate::parse_from_str(text, "%Y-%m-%d").ok()
    } else {
        None
    }
}

/// Only `HH:MM`.
pub fn is_time(text: &str) -> bool {
    text.len() == 5
        && text.as_bytes()[2] == b':'
        && read_time(text).is_some_and(|(t, next)| t == text && !next)
}

pub fn plus(day: NaiveDate, days: i64) -> NaiveDate {
    let by = Days::new(days.unsigned_abs());
    if days < 0 {
        day.checked_sub_days(by)
    } else {
        day.checked_add_days(by)
    }
    .unwrap_or(day)
}

/// Minutes since the beginning of the calendar, to compare two uses of a card.
pub fn minutes(on: &str, time: &str) -> Option<i64> {
    let (h, m) = time.split_once(':')?;
    Some(
        i64::from(day(on)?.num_days_from_ce()) * 1440
            + h.parse::<i64>().ok()? * 60
            + m.parse::<i64>().ok()?,
    )
}

fn groups(text: &str) -> Vec<&str> {
    text.split(|c: char| !c.is_ascii_digit())
        .filter(|g| !g.is_empty())
        .collect()
}

/// `2:20 PM`, `오후 2:20`, `142033`, `14시 20분`, or the part of a day a sheet keeps. The flag says that `24:00` is of the next day.
pub fn read_time(text: &str) -> Option<(String, bool)> {
    let low = text.trim().to_lowercase();
    if let Ok(part) = low.parse::<f64>()
        && low.contains('.')
        && (0.0..1.0).contains(&part)
    {
        let all = (part * 1440.0).round() as u32 % 1440;
        return Some((format!("{:02}:{:02}", all / 60, all % 60), false));
    }
    let has = |words: &[&str]| words.iter().any(|w| low.contains(w));
    let (after, before) = (
        has(&["오후", "pm", "p.m", "午後", "下午"]),
        has(&["오전", "am", "a.m", "午前", "上午"]),
    );
    let found = groups(&low);
    let (h, m): (u32, u32) = match found.as_slice() {
        [one] => {
            // A sheet drops the zero before 9 o'clock.
            let full = match one.len() {
                3 | 5 => format!("0{one}"),
                4 | 6 => (*one).to_string(),
                _ => return None,
            };
            (full[..2].parse().ok()?, full[2..4].parse().ok()?)
        }
        [h, m, ..] if h.len() <= 2 && m.len() <= 2 => (h.parse().ok()?, m.parse().ok()?),
        _ => return None,
    };
    if found
        .get(2)
        .is_some_and(|s| s.parse::<u32>().map_or(true, |s| s > 59))
        || m > 59
    {
        return None;
    }
    if (h, m) == (24, 0) {
        return Some(("00:00".into(), true));
    }
    let h = match h {
        1..=11 if after => h + 12,
        12 if before => 0,
        _ => h,
    };
    (h < 24).then(|| (format!("{h:02}:{m:02}"), false))
}

/// Takes the time off a text that holds a day and a time.
pub fn apart(text: &str) -> (&str, &str) {
    let text = text.trim();
    let digits = text.bytes().take_while(u8::is_ascii_digit).count();
    if digits == text.len() && matches!(digits, 12 | 14) {
        return text.split_at(8);
    }
    let Some(colon) = text.find(':') else {
        return (text, "");
    };
    let before = text[..colon].trim_end_matches(|c: char| c.is_ascii_digit());
    // The word for the half of the day stands before the hour in Korean, Japanese and Chinese.
    let bare = before.trim_end();
    let word = ["오전", "오후", "午前", "午後", "上午", "下午"]
        .iter()
        .find(|w| bare.ends_with(**w))
        .map_or(before.len(), |w| bare.len() - w.len());
    let (day, time) = text.split_at(word.min(before.len()));
    (day.trim().trim_end_matches('T'), time.trim())
}

fn written_month(text: &str) -> Option<u32> {
    let low = text.to_lowercase();
    let names = [
        "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
    ];
    names
        .iter()
        .position(|m| {
            low.split(|c: char| !c.is_alphabetic())
                .any(|w| w.starts_with(m))
        })
        .map(|n| n as u32 + 1)
}

/// `None` for a day that is not in the calendar: it is never moved to one that is.
pub fn read_day(text: &str, lang: &str, today: NaiveDate) -> Option<NaiveDate> {
    let text = text.split('(').next().unwrap_or_default().trim();
    let found = groups(text);
    let number = |n: usize| found.get(n).and_then(|g| g.parse::<i32>().ok());
    let make = |y: i32, m: i32, d: i32| {
        NaiveDate::from_ymd_opt(
            if y < 100 { y + 2000 } else { y },
            u32::try_from(m).ok()?,
            u32::try_from(d).ok()?,
        )
    };
    let day_first = matches!(lang, "es" | "fr" | "pt-BR");
    if let Some(m) = written_month(text) {
        let (a, b) = (number(0)?, number(1));
        return match b {
            Some(y) if found[0].len() == 4 => make(a, m as i32, y),
            Some(y) => make(y, m as i32, a),
            None => latest(m as i32, a, today),
        };
    }
    match found.as_slice() {
        [one, ..] if one.len() == 5 && text.parse::<f64>().is_ok() => {
            // What a sheet keeps for a day: days since the end of 1899.
            let days = one
                .parse::<u64>()
                .ok()
                .filter(|n| (30_000..80_000).contains(n))?;
            NaiveDate::from_ymd_opt(1899, 12, 30)?.checked_add_days(Days::new(days))
        }
        [one] if one.len() == 8 => make(
            one[..4].parse().ok()?,
            one[4..6].parse().ok()?,
            one[6..].parse().ok()?,
        ),
        [one] if one.len() == 6 => make(
            one[..2].parse().ok()?,
            one[2..4].parse().ok()?,
            one[4..].parse().ok()?,
        ),
        [m, d] if m.len() <= 2 && d.len() <= 2 => {
            let (a, b) = (number(0)?, number(1)?);
            if day_first {
                latest(b, a, today)
            } else {
                latest(a, b, today)
            }
        }
        [y, m, d, ..]
            if m.len() <= 2 && (y.len() == 4 || d.len() == 4 || y.len().max(d.len()) <= 2) =>
        {
            let (a, b, c) = (number(0)?, number(1)?, number(2)?);
            if y.len() == 4 {
                return make(a, b, c);
            }
            let year_first =
                d.len() <= 2 && (!text.contains('/') || matches!(lang, "ko" | "ja" | "zh-Hans"));
            if year_first {
                make(a, b, c)
            } else if a > 12 || (day_first && b <= 12) {
                make(c, b, a)
            } else {
                make(c, a, b)
            }
        }
        _ => None,
    }
}

/// Without a year: the last such day up to today.
fn latest(m: i32, d: i32, today: NaiveDate) -> Option<NaiveDate> {
    let on = |y| NaiveDate::from_ymd_opt(y, u32::try_from(m).ok()?, u32::try_from(d).ok()?);
    on(today.year())
        .filter(|x| *x <= today)
        .or_else(|| on(today.year() - 1))
}

/// A day as a sentence of that language writes it.
pub fn show(on: &str, lang: &str, with_year: bool) -> String {
    let Some(at) = day(on) else {
        return on.to_string();
    };
    let (y, m, d) = (at.year(), at.month(), at.day());
    let named = |names: [&str; 12]| names[m as usize - 1].to_string();
    let after = |name: String| {
        if with_year {
            format!("{d} {name} {y}")
        } else {
            format!("{d} {name}")
        }
    };
    match lang {
        "ko" if with_year => format!("{y}년 {m}월 {d}일"),
        "ko" => format!("{m}월 {d}일"),
        "ja" | "zh-Hans" if with_year => format!("{y}年{m}月{d}日"),
        "ja" | "zh-Hans" => format!("{m}月{d}日"),
        "es" => after(named([
            "ene", "feb", "mar", "abr", "may", "jun", "jul", "ago", "sept", "oct", "nov", "dic",
        ])),
        "fr" => after(named([
            "janv.", "févr.", "mars", "avr.", "mai", "juin", "juil.", "août", "sept.", "oct.",
            "nov.", "déc.",
        ])),
        "pt-BR" => after(named([
            "jan.", "fev.", "mar.", "abr.", "mai.", "jun.", "jul.", "ago.", "set.", "out.", "nov.",
            "dez.",
        ])),
        _ => {
            let name = named([
                "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
            ]);
            if with_year {
                format!("{name} {d}, {y}")
            } else {
                format!("{name} {d}")
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str, lang: &str, today: &str) -> Option<String> {
        read_day(text, lang, day(today).unwrap()).map(iso)
    }

    #[test]
    fn reads_the_days_statements_write() {
        for text in [
            "2026-12-30",
            "2026.12.30",
            "26.12.30",
            "20261230",
            "46386",
            "2026. 12. 30.",
            "2026년 12월 30일",
            "2026/12/30(수)",
            "12/30",
            "Dec 30, 2026",
            "30 Dec 2026",
        ] {
            assert_eq!(
                read(text, "ko", "2027-01-02").as_deref(),
                Some("2026-12-30"),
                "{text}"
            );
        }
        assert_eq!(
            read("12/30/2026", "en", "2027-01-02").as_deref(),
            Some("2026-12-30")
        );
        assert_eq!(
            read("30/12/26", "fr", "2027-01-02").as_deref(),
            Some("2026-12-30")
        );
        assert_eq!(
            read("30/12", "es", "2027-01-02").as_deref(),
            Some("2026-12-30")
        );
        assert_eq!(
            read("03/04/2026", "en", "2027-01-02").as_deref(),
            Some("2026-03-04")
        );
        assert_eq!(
            read("03/04/2026", "pt-BR", "2027-01-02").as_deref(),
            Some("2026-04-03")
        );
        assert_eq!(
            read("1/2", "ko", "2027-01-02").as_deref(),
            Some("2027-01-02")
        );
        assert_eq!(
            read("1/3", "ko", "2027-01-02").as_deref(),
            Some("2026-01-03")
        );
    }

    #[test]
    fn a_day_that_is_not_there_stays_wrong() {
        for text in [
            "2026-02-29",
            "2026-13-01",
            "",
            "어제",
            "123",
            "20260230",
            "가맹점 3",
        ] {
            assert_eq!(read(text, "ko", "2027-01-02"), None, "{text}");
        }
        assert_eq!(
            read("2028-02-29", "ko", "2028-03-01").as_deref(),
            Some("2028-02-29")
        );
    }

    #[test]
    fn reads_times() {
        let time = |t: &str| read_time(t);
        for (text, want) in [
            ("2:20", "02:20"),
            ("오후 2:20", "14:20"),
            ("2:20 PM", "14:20"),
            ("오전 12:05", "00:05"),
            ("14:20:33", "14:20"),
            ("142033", "14:20"),
            ("93015", "09:30"),
            ("0.5", "12:00"),
            ("14시 20분", "14:20"),
        ] {
            assert_eq!(time(text), Some((want.to_string(), false)), "{text}");
        }
        assert_eq!(time("24:00"), Some(("00:00".to_string(), true)));
        for text in ["24:01", "12:60", "", "abc", "99"] {
            assert_eq!(time(text), None, "{text}");
        }
    }

    #[test]
    fn takes_day_and_time_apart() {
        assert_eq!(apart("2026-12-30 14:20:11"), ("2026-12-30", "14:20:11"));
        assert_eq!(apart("2026-12-30T14:20"), ("2026-12-30", "14:20"));
        assert_eq!(apart("12/30 오후 2:20"), ("12/30", "오후 2:20"));
        assert_eq!(apart("20261230142011"), ("20261230", "142011"));
        assert_eq!(apart("2026-12-30"), ("2026-12-30", ""));
    }

    #[test]
    fn minutes_go_over_midnight_and_the_year() {
        let at = |d, t| minutes(d, t).unwrap();
        assert_eq!(at("2027-01-01", "00:20") - at("2026-12-31", "23:50"), 30);
        assert_eq!(iso(plus(day("2026-12-31").unwrap(), 7)), "2027-01-07");
    }

    #[test]
    fn writes_days() {
        assert_eq!(show("2027-01-04", "ko", true), "2027년 1월 4일");
        assert_eq!(show("2026-12-24", "ko", false), "12월 24일");
        assert_eq!(show("2027-01-04", "en", true), "Jan 4, 2027");
        assert!(is_time("09:05") && !is_time("9:05") && !is_time("24:00"));
    }
}
