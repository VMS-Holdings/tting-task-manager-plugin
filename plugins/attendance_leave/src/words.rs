//! Names, days and times as people write them.
use crate::book::Staff;
use chrono::{Datelike, NaiveDate};

const TITLES: [&str; 8] = ["님", "씨", "대리", "과장", "차장", "부장", "팀장", "대표"];

// ---------- names ----------

/// The name without spaces, in lower case.
pub fn key(name: &str) -> String {
    name.split_whitespace().collect::<String>().to_lowercase()
}

/// The name without the titles at its end. A name that would be left with one letter keeps them.
pub fn bare(name: &str) -> &str {
    let mut out = name.trim();
    while let Some(rest) = TITLES.iter().find_map(|t| out.strip_suffix(t)).map(str::trim_end).filter(|r| r.chars().count() > 1) {
        out = rest;
    }
    out
}

pub fn person<'a>(staff: &'a [Staff], name: &str) -> Option<&'a Staff> {
    let find = |name: &str| staff.iter().find(|s| key(&s.name) == key(name));
    let mut name = name.trim();
    loop {
        if let Some(s) = find(name) {
            return Some(s);
        }
        name = TITLES.iter().find_map(|t| name.strip_suffix(t))?.trim_end();
    }
}

// ---------- days ----------

/// The numbers of a text with what stands after each.
fn numbers(s: &str) -> Vec<(&str, &str)> {
    let mut out = vec![];
    let mut rest = s;
    while let Some(at) = rest.find(|c: char| c.is_ascii_digit()) {
        let from = &rest[at..];
        let end = from.find(|c: char| !c.is_ascii_digit()).unwrap_or(from.len());
        let after = &from[end..];
        let stop = after.find(|c: char| c.is_ascii_digit()).unwrap_or(after.len());
        out.push((&from[..end], &after[..stop]));
        rest = after;
    }
    out
}

fn ymd(y: i64, m: i64, d: i64) -> Option<NaiveDate> {
    NaiveDate::from_ymd_opt(i32::try_from(y).ok()?, u32::try_from(m).ok()?, u32::try_from(d).ok()?).filter(|d| (1950..2100).contains(&d.year()))
}

/// The last day a date without a year can be, so that it is the one nearest to `base` and not after today.
pub fn year_until(base: NaiveDate, today: NaiveDate) -> NaiveDate {
    base.max(today.min(crate::day::plus(base, 182)))
}

/// A day and what was written after it. Without a year it is the last such day up to `base`.
pub fn date_and_rest<'a>(s: &'a str, base: NaiveDate, lang: &str) -> Option<(NaiveDate, &'a str)> {
    let s = s.trim();
    if !s.starts_with(|c: char| c.is_ascii_digit()) {
        return None;
    }
    let found = numbers(s);
    let n = |i: usize| found.get(i).and_then(|x| x.0.parse::<i64>().ok());
    let long = |i: usize| found.get(i).is_some_and(|x| x.0.len() == 4);
    let short = |i: usize| found.get(i).is_some_and(|x| x.0.len() <= 2);
    // What stands between the numbers of one day.
    let joined = |i: usize| found.get(i).is_some_and(|x| ["-", ".", "/", "년", "年", "월", "月"].contains(&x.1.trim()));
    let after = |i: usize| found.get(i).map(|x| &s[x.1.as_ptr() as usize - s.as_ptr() as usize..]);
    let day_first = ["es", "fr", "pt-BR"].contains(&lang);
    let month_day = |a: i64, b: i64| if a > 12 || (day_first && b <= 12) { (b, a) } else { (a, b) };
    let (date, rest) = if found.first()?.0.len() == 8 {
        let whole = n(0)?;
        (ymd(whole / 10000, whole / 100 % 100, whole % 100)?, after(0)?)
    } else if long(0) && short(1) && short(2) && joined(0) && joined(1) {
        (ymd(n(0)?, n(1)?, n(2)?)?, after(2)?)
    } else if short(0) && short(1) && joined(0) {
        let named = ["월", "月"].contains(&found[0].1.trim());
        if !named && joined(1) && long(2) {
            let (m, d) = month_day(n(0)?, n(1)?);
            (ymd(n(2)?, m, d)?, after(2)?)
        } else if !named && short(2) && joined(1) && found[0].1.trim() == found[1].1.trim() {
            // Two digits for the year: first in East Asia, last elsewhere.
            let (y, m, d) = if ["ko", "ja", "zh-Hans"].contains(&lang) {
                (n(0)?, n(1)?, n(2)?)
            } else {
                let (m, d) = month_day(n(0)?, n(1)?);
                (n(2)?, m, d)
            };
            (ymd(2000 + y, m, d)?, after(2)?)
        } else {
            let (m, d) = if named { (n(0)?, n(1)?) } else { month_day(n(0)?, n(1)?) };
            let year = i64::from(base.year());
            ((0..9).filter_map(|back| ymd(year - back, m, d)).find(|x| *x <= base)?, after(1)?)
        }
    } else {
        return None;
    };
    let rest = rest.trim_start_matches(['일', '日', '.']);
    (rest.is_empty() || rest.starts_with(|c: char| c.is_whitespace() || "(（T,".contains(c))).then_some((date, rest))
}

pub fn date(s: &str, base: NaiveDate, lang: &str) -> Option<NaiveDate> {
    date_and_rest(s, base, lang).map(|x| x.0)
}

/// Whether the line says which day the lines under it are about, and little else.
pub fn is_day_line(line: &str) -> bool {
    let found = numbers(line);
    let small = |s: &str| s.len() <= 2 && s.parse::<i64>().is_ok_and(|n| (1..=31).contains(&n));
    let year = found.iter().position(|x| x.0.len() == 4 && x.0.parse::<i64>().is_ok_and(|n| (1950..2100).contains(&n)));
    if found.first().is_some_and(|x| x.0.len() == 8 && x.0.starts_with("20")) {
        return true;
    }
    if year.is_some() && found.iter().any(|x| small(x.0)) {
        return true;
    }
    found.len() == 2 && small(found[0].0) && small(found[1].0) && ["/", ".", "-", "월", "月"].contains(&found[0].1.trim()) && line.chars().filter(|c| c.is_alphabetic()).count() <= 12
}

// ---------- times ----------

const MORNING: [&str; 6] = ["오전", "午前", "上午", "a.m.", "am", "a. m."];
const AFTERNOON: [&str; 6] = ["오후", "午後", "下午", "p.m.", "pm", "p. m."];

/// Minutes from midnight, up to 29:59: `9:05`, `09:05:30`, `0905`, `오전 9:05`, `9:05 PM`.
pub fn time(s: &str) -> Option<i64> {
    let low = s.trim().to_lowercase();
    let mark = |all: [&'static str; 6]| all.into_iter().find(|m| low.starts_with(m) || low.ends_with(m));
    let (am, pm) = (mark(MORNING), mark(AFTERNOON));
    let bare = am.or(pm).map_or(low.clone(), |m| low.replacen(m, "", 1));
    let bare = bare.trim();
    let two = |s: &str| (!s.is_empty() && s.len() <= 2).then(|| s.parse::<i64>().ok()).flatten();
    let (h, m) = if bare.bytes().all(|b| b.is_ascii_digit()) {
        match bare.len() {
            3 | 4 => (two(&bare[..bare.len() - 2])?, two(&bare[bare.len() - 2..])?),
            1 | 2 if am.or(pm).is_some() => (two(bare)?, 0),
            _ => return None,
        }
    } else {
        let bare = bare.replace(['시', '時', '时', '点', '：'], ":").replace(['분', '分'], "");
        let parts: Vec<&str> = bare.split(':').map(str::trim).collect();
        match parts[..] {
            [h, ""] => (two(h)?, 0),
            [h, "반"] => (two(h)?, 30),
            [h, m] => (two(h)?, two(m)?),
            [h, m, s] if two(s)? < 60 => (two(h)?, two(m)?),
            _ => return None,
        }
    };
    let h = match h {
        12 if am.is_some() => 0,
        1..12 if pm.is_some() => h + 12,
        _ => h,
    };
    (h < 30 && m < 60).then_some(h * 60 + m)
}

/// A length in minutes: `60`, `60분`, `1:00`.
pub fn length(s: &str) -> Option<i64> {
    let s = s.trim().trim_end_matches("minutes").trim_end_matches("min").trim_end_matches(['분', '分']).trim();
    match s.split_once(':') {
        Some((h, m)) => Some(h.parse::<i64>().ok().filter(|h| (0..24).contains(h))? * 60 + m.get(..2)?.parse::<i64>().ok().filter(|m| (0..60).contains(m))?),
        None => s.parse().ok(),
    }
}

/// Without any space, and with plain quotation marks, as models write them: what a quote and its text are compared by.
pub fn squeezed(s: &str) -> String {
    let plain = |c| match c {
        '’' | '‘' | 'ʼ' => '\'',
        '“' | '”' | '„' => '"',
        _ => c,
    };
    s.chars().filter(|c| !c.is_whitespace()).map(plain).collect()
}
