//! Reading a day and a time out of what people write in their plans: `2027-01-05 19:00`, `1월 5일 오후 7시`, `5 Jan`, `1/3~1/5`.
use chrono::{Datelike, NaiveDate, NaiveTime};

/// Languages that write the day before the month.
const DAY_FIRST: [&str; 3] = ["es", "fr", "pt-BR"];
const YEAR_FIRST: [&str; 3] = ["ko", "ja", "zh-Hans"];
const MONTHS: [&[&str]; 12] = [
    &["january", "enero", "janvier", "janeiro"],
    &["february", "febrero", "février", "fevrier", "fevereiro"],
    &["march", "marzo", "mars", "março", "marco"],
    &["april", "abril", "avril"],
    &["may", "mayo", "mai", "maio"],
    &["june", "junio", "juin", "junho"],
    &["july", "julio", "juillet", "julho"],
    &["august", "agosto", "août", "aout"],
    &["september", "septiembre", "septembre", "setembro"],
    &["october", "octubre", "octobre", "outubro"],
    &["november", "noviembre", "novembre", "novembro"],
    &["december", "diciembre", "décembre", "decembre", "dezembro"],
];
const MORNING: [&str; 7] = ["am", "오전", "아침", "새벽", "午前", "上午", "早上"];
const EVENING: [&str; 7] = ["pm", "오후", "저녁", "밤", "午後", "下午", "晚上"];
const DAYS: [&str; 58] = [
    "월", "화", "수", "목", "금", "토", "일", "월요일", "화요일", "수요일", "목요일", "금요일", "토요일", "일요일", "月", "火", "水", "木", "金", "土", "日", "月曜日", "火曜日", "水曜日", "木曜日", "金曜日", "土曜日", "日曜日", "mon",
    "tue", "wed", "thu", "fri", "sat", "sun", "monday", "tuesday", "wednesday", "thursday", "friday", "saturday", "sunday", "lunes", "martes", "miércoles", "jueves", "viernes", "sábado", "domingo", "lundi", "mardi",
    "mercredi", "jeudi", "vendredi", "samedi", "dimanche", "tues", "thur",
];
/// Words between a day and a time that say nothing.
const FILLERS: [&str; 10] = ["at", "de", "del", "a", "à", "às", "las", "le", "t", "에"];

#[derive(Debug, Clone, PartialEq, Default)]
pub struct When {
    pub date: Option<NaiveDate>,
    pub time: Option<NaiveTime>,
    /// `date` or `time`, when a person should look at it.
    pub check: Vec<&'static str>,
    /// There was something else in the text.
    pub loose: bool,
}

#[derive(Debug, Clone, PartialEq)]
enum Bit {
    Num(u32, usize),
    Word(String),
    Sign(char),
}

fn bits(text: &str) -> Vec<Bit> {
    let mut out = vec![];
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        let mut run = String::from(c);
        let same = |n: &char| if c.is_ascii_digit() { n.is_ascii_digit() } else { n.is_alphabetic() };
        if c.is_ascii_digit() || c.is_alphabetic() {
            while let Some(n) = chars.next_if(same) {
                run.push(n);
            }
            out.push(if c.is_ascii_digit() { Bit::Num(run.parse().unwrap_or(u32::MAX), run.len()) } else { Bit::Word(run) });
        } else if !c.is_whitespace() {
            out.push(Bit::Sign(c));
        }
    }
    out
}

fn word<'a>(all: &'a [Bit], i: usize) -> &'a str {
    if let Some(Bit::Word(w)) = all.get(i) { w } else { "" }
}

fn number(all: &[Bit], i: usize) -> Option<(u32, usize)> {
    if let Some(Bit::Num(n, len)) = all.get(i) { Some((*n, *len)) } else { None }
}

fn month(word: &str) -> Option<u32> {
    let known = |m: &&[&str]| m.iter().any(|n| *n == word || (word.chars().count() >= 3 && n.starts_with(word)) || (word == "sept" && *n == "september"));
    MONTHS.iter().position(|m| known(&m)).map(|i| i as u32 + 1)
}

/// Takes the time out of `all`.
fn take_time(all: &mut Vec<Bit>, check: &mut Vec<&'static str>) -> Option<NaiveTime> {
    let half = all.iter().position(|b| matches!(b, Bit::Word(w) if MORNING.contains(&w.as_str()) || EVENING.contains(&w.as_str())));
    let evening = half.map(|i| EVENING.contains(&word(all, i)));
    let (mut found, mut colon) = (None, false);
    for i in 0..all.len() {
        let Some((h, len)) = number(all, i) else { continue };
        let mark = |i: usize| all.get(i) == Some(&Bit::Sign(':'));
        let next = word(all, i + 1);
        if mark(i + 1) && let Some((m, _)) = number(all, i + 2) {
            let end = if mark(i + 3) && number(all, i + 4).is_some() { i + 5 } else { i + 3 };
            found = Some((h, len, m, i, end));
            colon = true;
        } else if next.starts_with(['시', '時', '点', '點']) {
            let minutes = number(all, i + 2).filter(|_| word(all, i + 3).starts_with(['분', '分']));
            let rest = if next.ends_with(['반', '半']) || matches!(word(all, i + 2), "반" | "半") { 30 } else { 0 };
            let end = if minutes.is_some() { i + 4 } else if word(all, i + 2) == "반" || word(all, i + 2) == "半" { i + 3 } else { i + 2 };
            found = Some((h, len, minutes.map_or(rest, |m| m.0), i, end));
        } else if next == "h" {
            let minutes = number(all, i + 2).filter(|m| m.1 == 2);
            found = Some((h, len, minutes.map_or(0, |m| m.0), i, if minutes.is_some() { i + 3 } else { i + 2 }));
        } else if matches!(next, "am" | "pm") {
            found = Some((h, len, 0, i, i + 1));
        }
        if found.is_some() {
            break;
        }
    }
    let (h, len, m, from, to) = found?;
    let hour = match evening {
        Some(true) if h < 12 => h + 12,
        Some(false) if h == 12 => 0,
        _ => h,
    };
    // `09:00` and `10:00` are how 24 hours are written; `9:00` and `10시` can be the evening.
    if evening.is_none() && (1..=11).contains(&h) && !(len == 2 && colon) {
        check.push("time");
    }
    let mut at = 0;
    all.retain(|b| {
        at += 1;
        !(from + 1..=to).contains(&at) && !matches!(b, Bit::Word(w) if MORNING.contains(&w.as_str()) || EVENING.contains(&w.as_str()))
    });
    let time = NaiveTime::from_hms_opt(hour, m, 0);
    if time.is_none() && !check.contains(&"time") {
        check.push("time");
    }
    time
}

/// Year (0 when not said), month and day, taken out of `all`.
fn take_date(all: &mut Vec<Bit>, lang: &str) -> Option<(u32, u32, u32)> {
    let year = |n: u32, len: usize| if len == 2 { 2000 + n } else { n };
    // With a mark after each number: 2027년 1월 5일.
    let marked = |marks: &[char]| (0..all.len()).find(|i| number(all, *i).is_some() && word(all, i + 1).starts_with(marks));
    if let Some(m) = marked(&['월', '月']) {
        let y = marked(&['년', '年']).filter(|y| *y < m);
        let d = number(all, m + 2)?;
        let out = (y.and_then(|y| number(all, y)).map_or(0, |(n, len)| year(n, len)), number(all, m)?.0, d.0);
        let end = if word(all, m + 3).starts_with(['일', '日', '号']) { m + 4 } else { m + 3 };
        all.drain(y.unwrap_or(m)..end.min(all.len()));
        return Some(out);
    }
    if let Some((i, m)) = (0..all.len()).find_map(|i| Some((i, month(word(all, i))?))) {
        let numbers: Vec<(u32, usize)> = (0..all.len()).filter_map(|i| number(all, i)).collect();
        let day = numbers.iter().find(|n| n.1 <= 2)?.0;
        let y = numbers.iter().find(|n| n.1 == 4).map_or(0, |n| n.0);
        let mut at = 0;
        all.retain(|b| {
            at += 1;
            at != i + 1 && !matches!(b, Bit::Num(..)) && !matches!(b, Bit::Word(w) if matches!(w.as_str(), "st" | "nd" | "rd" | "th" | "er"))
        });
        return Some((y, m, day));
    }
    let sep = |i: usize| matches!(all.get(i), Some(Bit::Sign('-' | '/' | '.')));
    let i = (0..all.len()).find(|i| number(all, *i).is_some() && sep(i + 1) && number(all, i + 2).is_some())?;
    let (a, b) = (number(all, i)?, number(all, i + 2)?);
    let c = number(all, i + 4).filter(|_| sep(i + 3));
    let two = |a: u32, b: u32| {
        let day_first = if a > 12 { true } else if b > 12 { false } else { DAY_FIRST.contains(&lang) };
        if day_first { (b, a) } else { (a, b) }
    };
    let out = match c {
        Some(c) if a.1 == 4 || (c.1 <= 2 && YEAR_FIRST.contains(&lang)) => (year(a.0, a.1), b.0, c.0),
        Some(c) => {
            let (m, d) = two(a.0, b.0);
            (year(c.0, c.1), m, d)
        }
        None => {
            let (m, d) = two(a.0, b.0);
            (0, m, d)
        }
    };
    let mut end = if c.is_some() { i + 5 } else { i + 3 };
    if sep(end) {
        end += 1;
    }
    all.drain(i..end.min(all.len()));
    Some(out)
}

/// None when there is neither a day nor a time in it.
pub fn read(text: &str, lang: &str, today: NaiveDate) -> Option<When> {
    let mut low = text.trim().to_lowercase();
    for (from, to) in [("a. m.", "am"), ("p. m.", "pm"), ("a.m.", "am"), ("p.m.", "pm")] {
        low = low.replace(from, to);
    }
    let mut out = When::default();
    let span = ["~", "〜", "～", "–", "—", " - ", " to ", "부터"].iter().filter_map(|m| low.find(m).filter(|at| *at > 0).map(|at| (at, m.len()))).min();
    if let Some((at, len)) = span {
        // Only a day or a time after the mark makes it a span.
        if bits(&low[at + len..]).iter().any(|b| matches!(b, Bit::Num(..))) && bits(&low[..at]).iter().any(|b| matches!(b, Bit::Num(..))) {
            low.truncate(at);
            out.check.push("date");
        }
    }
    let mut all = bits(&low);
    out.time = take_time(&mut all, &mut out.check);
    let said = take_date(&mut all, lang);
    if said.is_none() && out.time.is_none() {
        return None;
    }
    if let Some((y, m, d)) = said {
        out.date = if y > 0 {
            NaiveDate::from_ymd_opt(y as i32, m, d).filter(|d| (2000..=2100).contains(&d.year()))
        } else {
            [0, 1].iter().filter_map(|n| NaiveDate::from_ymd_opt(today.year() + n, m, d)).find(|d| *d >= today)
        };
    }
    if out.date.is_none() && !out.check.contains(&"date") {
        out.check.push("date");
    }
    out.loose = all.iter().any(|b| match b {
        Bit::Num(..) => true,
        Bit::Word(w) => !DAYS.contains(&w.as_str()) && !FILLERS.contains(&w.as_str()),
        Bit::Sign(c) => !"()[],.:/-".contains(*c),
    });
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ask(text: &str, lang: &str) -> String {
        let today = NaiveDate::from_ymd_opt(2026, 12, 30).unwrap();
        let Some(w) = read(text, lang, today) else { return "none".into() };
        let date = w.date.map_or("-".into(), |d| d.to_string());
        let time = w.time.map_or("-".into(), |t| t.format("%H:%M").to_string());
        format!("{date} {time} {}", w.check.join(",")).trim().into()
    }

    #[test]
    fn reads_days_and_times() {
        for (text, lang, want) in [
            ("2027-01-05 19:00", "ko", "2027-01-05 19:00"),
            ("2027-01-05T09:00:00", "en", "2027-01-05 09:00"),
            ("2027. 1. 5.", "ko", "2027-01-05 -"),
            ("1/5", "ko", "2027-01-05 -"),
            ("12/30", "ko", "2026-12-30 -"),
            ("12/29", "ko", "2027-12-29 -"),
            ("1/5 7:00", "ko", "2027-01-05 07:00 time"),
            ("2027-01-20 10:00", "en", "2027-01-20 10:00"),
            ("1/5 10시", "ko", "2027-01-05 10:00 time"),
            ("1/5 7:00 PM", "en", "2027-01-05 19:00"),
            ("1/3~1/5", "ko", "2027-01-03 - date"),
            ("5/1", "fr", "2027-01-05 -"),
            ("5/1", "ko", "2027-05-01 -"),
            ("1/25", "es", "2027-01-25 -"),
            ("25/1", "en", "2027-01-25 -"),
            ("25/01/2027 19h30", "pt-BR", "2027-01-25 19:30"),
            ("2/30", "ko", "- - date"),
            ("2027년 1월 5일(화) 오후 7시 30분", "ko", "2027-01-05 19:30"),
            ("1월 5일 7시 반", "ko", "2027-01-05 07:30 time"),
            ("1月5日 午後7時", "ja", "2027-01-05 19:00"),
            ("5 Jan 2027 at 7 p.m.", "en", "2027-01-05 19:00"),
            ("January 5th", "en", "2027-01-05 -"),
            ("mardi 5 janvier 2027 à 12h", "fr", "2027-01-05 12:00"),
            ("12:30 AM 1/5", "en", "2027-01-05 00:30"),
            ("19:00", "ko", "- 19:00 date"),
            ("1/5 25:00", "ko", "2027-01-05 - time"),
            ("수업 소식", "ko", "none"),
            ("", "ko", "none"),
        ] {
            assert_eq!(ask(text, lang), want, "{text}");
        }
    }

    #[test]
    fn tells_a_date_from_a_line_with_a_date() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 30).unwrap();
        assert!(!read("1/5 (화) 19:00", "ko", today).unwrap().loose);
        assert!(read("1/5 식빵 수업", "ko", today).unwrap().loose);
    }
}
