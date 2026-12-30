//! Dates as people write them. Kept as `2023-03`, `2023`, `now`, or the words as they were typed.
use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Date {
    Now,
    At(i32, Option<u32>),
}

/// After every real month.
const NOW: i32 = 1_000_000_000;

const NOW_WORDS: [&str; 21] = [
    "now", "present", "current", "현재", "지금", "재직 중", "재직중", "現在", "在職中", "至今", "现在", "actualidad", "actual", "presente", "présent", "en cours", "atual",
    "atualmente", "até o momento", "a la fecha", "à ce jour",
];

const EN: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
const ES: [&str; 12] = ["enero", "febrero", "marzo", "abril", "mayo", "junio", "julio", "agosto", "septiembre", "octubre", "noviembre", "diciembre"];
const FR: [&str; 12] = ["janvier", "février", "mars", "avril", "mai", "juin", "juillet", "août", "septembre", "octobre", "novembre", "décembre"];
const PT: [&str; 12] = ["janeiro", "fevereiro", "março", "abril", "maio", "junho", "julho", "agosto", "setembro", "outubro", "novembro", "dezembro"];

fn at(y: i32, m: Option<u32>) -> Option<Date> {
    ((1900..=2099).contains(&y) && m.is_none_or(|m| (1..=12).contains(&m))).then_some(Date::At(y, m))
}

/// The digits at the start, when there are `least` to `most` of them, and what comes after.
fn digits(s: &str, least: usize, most: usize) -> Option<(i32, &str)> {
    let n = s.bytes().take_while(u8::is_ascii_digit).count();
    (least..=most).contains(&n).then(|| (s[..n].parse().unwrap_or(0), &s[n..]))
}

fn sep(s: &str) -> Option<&str> {
    s.trim_start().strip_prefix(['-', '.', '/']).map(str::trim_start)
}

fn year_first(s: &str) -> Option<Date> {
    let (y, rest) = digits(s, 4, 4)?;
    let rest = rest.trim_start();
    if let Some(rest) = rest.strip_prefix(['년', '年']) {
        let rest = rest.trim_start();
        if rest.is_empty() {
            return at(y, None);
        }
        let (m, rest) = digits(rest, 1, 2)?;
        let rest = rest.trim_start().strip_prefix(['월', '月'])?.trim_start();
        let day = || digits(rest, 1, 2).is_some_and(|(_, r)| matches!(r.trim(), "일" | "日"));
        return if rest.is_empty() || day() { at(y, Some(m as u32)) } else { None };
    }
    if rest.is_empty() {
        return at(y, None);
    }
    let (m, rest) = digits(sep(rest)?, 1, 2)?;
    if rest.is_empty() || rest == "." {
        return at(y, Some(m as u32));
    }
    let (d, rest) = digits(sep(rest)?, 1, 2)?;
    if (1..=31).contains(&d) && (rest.is_empty() || rest == ".") { at(y, Some(m as u32)) } else { None }
}

fn month_first(s: &str) -> Option<Date> {
    let (m, rest) = digits(s, 1, 2)?;
    let (y, rest) = digits(sep(rest)?, 4, 4)?;
    if rest.is_empty() { at(y, Some(m as u32)) } else { None }
}

fn bare(s: &str) -> String {
    s.nfd().filter(|c| !is_combining_mark(*c)).collect::<String>().to_lowercase()
}

fn month(word: &str) -> Option<u32> {
    let word = bare(word);
    if word == "sept" {
        return Some(9);
    }
    let full = [EN, ES, FR, PT].iter().find_map(|names| names.iter().position(|n| bare(n) == word));
    full.or_else(|| EN.iter().position(|n| n[..3].eq_ignore_ascii_case(&word))).map(|n| n as u32 + 1)
}

fn named(s: &str) -> Option<Date> {
    let end = s.find(|c: char| !c.is_alphabetic()).unwrap_or(s.len());
    if end > 0 {
        let m = month(&s[..end])?;
        let rest = &s[end..];
        let rest = rest.strip_prefix('.').unwrap_or(rest);
        let rest = rest.strip_prefix(',').unwrap_or(rest).trim_start();
        let rest = rest.strip_prefix("de ").map_or(rest, str::trim_start);
        let (y, rest) = digits(rest, 4, 4)?;
        return if rest.is_empty() { at(y, Some(m)) } else { None };
    }
    let (y, rest) = digits(s, 4, 4)?;
    let word = rest.strip_prefix(char::is_whitespace)?.trim_start();
    at(y, Some(month(word.strip_suffix('.').unwrap_or(word))?))
}

fn tidy(s: &str) -> String {
    s.nfkc().collect::<String>().trim().to_string()
}

pub fn read(text: &str) -> Option<Date> {
    let s = tidy(text);
    if NOW_WORDS.contains(&s.to_lowercase().as_str()) {
        return Some(Date::Now);
    }
    year_first(&s).or_else(|| month_first(&s)).or_else(|| named(&s))
}

/// What is kept of what was typed.
pub fn value(text: &str) -> String {
    match read(text) {
        Some(Date::Now) => "now".into(),
        Some(Date::At(y, Some(m))) => format!("{y}-{m:02}"),
        Some(Date::At(y, None)) => y.to_string(),
        None => text.trim().to_string(),
    }
}

/// On paper, in the language of the resume. What cannot be read stays as it was typed.
pub fn shown(value: &str, lang: &str) -> String {
    let Some(date) = read(value) else { return value.trim().to_string() };
    let Date::At(y, m) = date else {
        return match lang {
            "ko" => "현재",
            "ja" => "現在",
            "zh-Hans" => "至今",
            "es" => "Actualidad",
            "fr" => "Présent",
            "pt-BR" => "Atual",
            _ => "Present",
        }
        .into();
    };
    let Some(m) = m else { return y.to_string() };
    let name = |names: [&str; 12]| names[m as usize - 1].to_string();
    match lang {
        "ko" => format!("{y}년 {m}월"),
        "ja" | "zh-Hans" => format!("{y}年{m}月"),
        "es" => format!("{} de {y}", name(ES)),
        "pt-BR" => format!("{} de {y}", name(PT)),
        "fr" => format!("{} {y}", name(FR)),
        _ => format!("{} {y}", name(EN)),
    }
}

pub fn range(start: &str, end: &str, lang: &str) -> String {
    let (a, b) = (shown(start, lang), shown(end, lang));
    match (a.is_empty(), b.is_empty()) {
        (false, false) if a != b => format!("{a} - {b}"),
        (true, _) => b,
        _ => a,
    }
}

/// A whole period written in one place, as its start and end. All of it is the start when there is nowhere to part it.
pub fn split(text: &str) -> (String, String) {
    let s = tidy(text);
    let dashes = || s.char_indices().filter(|(_, c)| matches!(c, '-' | '–' | '—' | '~' | '〜'));
    let part = |(i, c): (usize, char)| (s[..i].trim(), s[i + c.len_utf8()..].trim());
    let both = dashes().map(part).find(|(a, b)| read(a).is_some() && read(b).is_some());
    let apart = |(i, c): &(usize, char)| *c != '-' || (s[..*i].ends_with(char::is_whitespace) && s[i + 1..].starts_with(char::is_whitespace));
    let (a, b) = both.or_else(|| dashes().find(apart).map(part)).unwrap_or((&s, ""));
    (a.to_string(), b.to_string())
}

/// Months since year 0. `now` for the running month.
fn count(d: Date, now: i32) -> i32 {
    match d {
        Date::Now => now,
        Date::At(y, m) => y * 12 + m.unwrap_or(1) as i32,
    }
}

/// The start is after the end. A year without a month is only compared as a year.
pub fn late(start: &str, end: &str) -> bool {
    match (read(start), read(end)) {
        (Some(Date::Now), Some(Date::At(..))) => true,
        (Some(Date::At(a, None)), Some(Date::At(b, _))) | (Some(Date::At(a, _)), Some(Date::At(b, None))) => a > b,
        (Some(Date::At(a, m)), Some(Date::At(b, n))) => (a, m) > (b, n),
        _ => false,
    }
}

/// The last year written in a text that is no date.
fn last_year(s: &str) -> Option<i32> {
    let s: Vec<char> = tidy(s).chars().collect();
    let year = |w: &[char]| w.iter().collect::<String>().parse::<i32>().ok().filter(|y| w.iter().all(char::is_ascii_digit) && (1900..=2099).contains(y));
    s.windows(4).rev().find_map(year)
}

fn key(s: &str) -> Option<i32> {
    read(s).map(|d| count(d, NOW)).or_else(|| Some(last_year(s)? * 12 + 1))
}

/// The later end first, then the later start. Entries without a date go last and the rest keep their order.
pub fn sort<T>(items: &mut [T], dates: impl Fn(&T) -> (String, String)) {
    items.sort_by_cached_key(|e| {
        let (start, end) = dates(e);
        let (a, b) = if end.trim().is_empty() { split(&start) } else { (start, end) };
        let last = if b.is_empty() { key(&a) } else { key(&b) };
        std::cmp::Reverse((last, key(&a)))
    });
}

/// This year and month on this computer's clock.
pub fn today() -> (i32, u32) {
    use chrono::Datelike;
    let d = chrono::Local::now();
    (d.year(), d.month())
}

/// Months worked, both ends counted, no month twice, none after `today`.
pub fn worked(periods: &[(String, String)], today: (i32, u32)) -> i32 {
    let now = today.0 * 12 + today.1 as i32;
    let mut spans: Vec<(i32, i32)> = periods
        .iter()
        .filter_map(|(a, b)| {
            let start = read(a).filter(|d| *d != Date::Now)?;
            let end = read(if b.trim().is_empty() { a } else { b })?;
            let (from, to) = (count(start, now), count(end, now));
            (from <= to && from <= now).then_some((from, to.min(now)))
        })
        .collect();
    spans.sort_unstable();
    let (mut months, mut end) = (0, -1);
    for (from, to) in spans {
        months += (to - from.max(end + 1) + 1).max(0);
        end = end.max(to);
    }
    months
}

#[cfg(test)]
mod tests {
    use super::*;

    fn whole(s: &str, lang: &str) -> String {
        let (a, b) = split(s);
        range(&a, &b, lang)
    }

    #[test]
    fn reads_and_writes_dates() {
        for (text, lang, want) in [
            ("2015-01 - 2016-06", "en", "January 2015 - June 2016"),
            ("Jan 2015 - Present", "en", "January 2015 - Present"),
            ("2020년 3월 ~ 현재", "en", "March 2020 - Present"),
            ("2015 - 2016", "en", "2015 - 2016"),
            ("2015-2016", "en", "2015 - 2016"),
            ("2015-01-2016-06", "en", "January 2015 - June 2016"),
            ("Spring 2020", "en", "Spring 2020"),
            ("Expected 2027", "en", "Expected 2027"),
            ("2015-13 - 2016-01", "en", "2015-13 - January 2016"),
            ("Jan 2015 - Present", "ko", "2015년 1월 - 현재"),
            ("2019.10-현재", "ko", "2019년 10월 - 현재"),
            ("2019.10 - 2020.3", "ja", "2019年10月 - 2020年3月"),
            ("2015-01 - Present", "zh-Hans", "2015年1月 - 至今"),
            ("2015-01 - 2016-06", "es", "enero de 2015 - junio de 2016"),
            ("2015-08 - 2016-12", "fr", "août 2015 - décembre 2016"),
            ("2015-03 - Atual", "pt-BR", "março de 2015 - Atual"),
            ("Sept. 2018 – 2019", "en", "September 2018 - 2019"),
            ("2020-02 - 2020-02", "en", "February 2020"),
            ("2020.02.29", "ko", "2020년 2월"),
            ("3/2021", "en", "March 2021"),
            ("1850", "en", "1850"),
            ("", "en", ""),
        ] {
            assert_eq!(whole(text, lang), want, "{text}");
        }
        for (text, want) in [
            ("2015", "2015"), ("2015-01", "2015-01"), ("2015.1", "2015-01"), ("2015/01", "2015-01"), ("2015-01-31", "2015-01"), ("01/2015", "2015-01"),
            ("2015년 1월", "2015-01"), ("2015年1月", "2015-01"), ("２０１５年１月５日", "2015-01"), ("enero de 2015", "2015-01"), ("Février 2015", "2015-02"),
            ("fevrier 2015", "2015-02"), ("março de 2015", "2015-03"), ("Mar, 2015", "2015-03"), ("2015 March", "2015-03"), ("재직 중", "now"), ("2027 예정", "2027 예정"),
        ] {
            assert_eq!(value(text), want, "{text}");
        }
        for text in ["", "2015-13", "1850", "15.3", "2015-01-32", "봄학기", "Marching 2020"] {
            assert_eq!(read(text), None, "{text}");
        }
        for (lang, month, now) in [("en", "January 2015", "Present"), ("ko", "2015년 1월", "현재"), ("ja", "2015年1月", "現在"), ("zh-Hans", "2015年1月", "至今"), ("es", "enero de 2015", "Actualidad"), ("fr", "janvier 2015", "Présent"), ("pt-BR", "janeiro de 2015", "Atual")] {
            assert_eq!((shown("2015-01", lang).as_str(), shown("now", lang).as_str()), (month, now));
        }
    }

    #[test]
    fn parts_a_period() {
        for (text, a, b) in [("2020년 3월 ~ 현재", "2020년 3월", "현재"), ("2015-01-2016-06", "2015-01", "2016-06"), ("2019.10-현재", "2019.10", "현재"), ("2015-13 - 2016-01", "2015-13", "2016-01"), ("Expected 2027", "Expected 2027", "")] {
            assert_eq!(split(text), (a.to_string(), b.to_string()));
        }
        assert!(late("2020-05", "2020-01") && late("2021", "2020-01") && !late("2020-05", "2020") && !late("2020-05", "now") && !late("봄", "2020"));
    }

    fn sorted(rows: &[(&'static str, &str)]) -> String {
        let mut rows = rows.to_vec();
        sort(&mut rows, |r| split(r.1));
        rows.iter().map(|r| r.0).collect::<Vec<_>>().join(",")
    }

    #[test]
    fn sorts_by_the_end_then_the_start() {
        assert_eq!(sorted(&[("A", "2017.6 - 2018.6"), ("B", "2021.6 - 현재"), ("C", "2019.6 - 2020.6"), ("D", ""), ("E", "2020.1 - 2020.6"), ("F", "2010.1 - 현재")]), "B,F,E,C,A,D");
        assert_eq!(sorted(&[("학사", "2014"), ("석사", "Expected 2027"), ("고교", "봄학기"), ("교환", "2012.12 - 2013.1")]), "석사,학사,교환,고교");
        assert_eq!(sorted(&[("x", "2020.5"), ("y", "2019.1 - 2020.6")]), "y,x");
    }

    #[test]
    fn counts_the_months_worked() {
        let worked = |rows: &[(&str, &str)]| worked(&rows.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect::<Vec<_>>(), (2026, 12));
        assert_eq!(worked(&[("2019-10", "now")]), 87);
        assert_eq!(worked(&[("2015-01", "2016-06"), ("2016-01", "2017-12")]), 36);
        assert_eq!(worked(&[("2015", "2016")]), 13);
        assert_eq!(worked(&[("2020-05", "2020-01")]), 0);
        assert_eq!(worked(&[("2027-03", "now")]), 0);
        assert_eq!(worked(&[]), 0);
    }
}
