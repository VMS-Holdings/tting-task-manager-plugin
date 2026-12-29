//! Days, times of day and lengths. Everything is a moment in seconds; days and times are those of the computer's time zone.
use crate::text::Texts;
use chrono::{DateTime, Datelike, Days, Local, LocalResult, NaiveDate, NaiveDateTime, NaiveTime, TimeZone, Timelike, Utc};
use serde_json::{Value, json};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

pub const MINUTE: i64 = 60;
pub const HOUR: i64 = 3600;
pub const DAY: i64 = 86_400;

/// The moment, the language and the settings that one call works with.
pub struct Ctx {
    pub now: i64,
    pub lang: String,
    pub texts: Texts,
    pub sunday_first: bool,
}

impl Ctx {
    pub fn today(&self) -> NaiveDate {
        day_of(self.now)
    }

    /// Now, without the seconds.
    pub fn minute(&self) -> i64 {
        floor(self.now)
    }

    pub fn week_from(&self, day: NaiveDate) -> NaiveDate {
        let n = if self.sunday_first { day.weekday().num_days_from_sunday() } else { day.weekday().num_days_from_monday() };
        shift(day, -i64::from(n))
    }

    pub fn t(&self, key: &str, vars: &[(&str, String)]) -> String {
        self.texts.t(&self.lang, key, vars)
    }

    /// A length as people read it. What is left under a minute is dropped, only here and never before adding up.
    pub fn dur(&self, secs: i64) -> String {
        let secs = secs.max(0);
        let (h, m) = (secs / HOUR, secs % HOUR / MINUTE);
        let vars = [("h", h.to_string()), ("m", m.to_string()), ("s", secs.to_string())];
        let key = match (h, m) {
            (0, 0) => "dur.s",
            (0, _) => "dur.m",
            (_, 0) => "dur.h",
            _ => "dur.hm",
        };
        self.t(key, &vars)
    }

    /// A length for an assistant: a number to work with and the words of the screen.
    pub fn time(&self, secs: i64) -> Value {
        json!({ "minutes": secs / MINUTE, "time": self.dur(secs) })
    }
}

pub fn now() -> i64 {
    since_1970().as_secs() as i64
}

fn since_1970() -> std::time::Duration {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default()
}

/// Unlike any name before, in this process or another.
pub fn batch() -> String {
    static SEQ: AtomicU64 = AtomicU64::new(0);
    format!("{:x}-{:x}-{}", since_1970().as_millis(), std::process::id(), SEQ.fetch_add(1, Ordering::Relaxed) + 1)
}

pub fn floor(at: i64) -> i64 {
    at - at.rem_euclid(MINUTE)
}

pub fn ceil(at: i64) -> i64 {
    floor(at + MINUTE - 1)
}

pub fn shift(day: NaiveDate, days: i64) -> NaiveDate {
    let by = Days::new(days.unsigned_abs());
    if days < 0 { day.checked_sub_days(by) } else { day.checked_add_days(by) }.unwrap_or(day)
}

fn local(at: i64) -> NaiveDateTime {
    DateTime::from_timestamp(at, 0).unwrap_or_default().with_timezone(&Local).naive_local()
}

pub fn day_of(at: i64) -> NaiveDate {
    local(at).date()
}

pub fn minute_of(at: i64) -> i64 {
    let t = local(at);
    i64::from(t.hour() * 60 + t.minute())
}

pub fn hm(at: i64) -> String {
    let m = minute_of(at);
    format!("{:02}:{:02}", m / 60, m % 60)
}

/// The moment of a time of day.
pub fn at(day: NaiveDate, minute: i64) -> i64 {
    let time = NaiveTime::from_num_seconds_from_midnight_opt((minute.clamp(0, 1439) * MINUTE) as u32, 0).unwrap_or_default();
    settle(day.and_time(time), |t| Local.from_local_datetime(&t).map(|d| d.timestamp()))
}

/// When clocks go back a time comes twice: the first one is taken. When they go forward some times never come: the next quarter that does is taken.
pub fn settle(time: NaiveDateTime, find: impl Fn(NaiveDateTime) -> LocalResult<i64>) -> i64 {
    let quarter = 15 * MINUTE;
    let up = quarter - i64::from(time.num_seconds_from_midnight()) % quarter;
    let tries = std::iter::once(0).chain((0..100).map(|n| up + n * quarter));
    // chrono does not always name the earlier one first.
    let first = |of: LocalResult<i64>| if let LocalResult::Ambiguous(a, b) = of { Some(a.min(b)) } else { of.single() };
    let found = tries.filter_map(|s| first(find(time.checked_add_signed(chrono::Duration::seconds(s))?))).next();
    found.unwrap_or_else(|| Utc.from_utc_datetime(&time).timestamp())
}

/// `YYYY-MM-DD`.
pub fn read_day(text: &str) -> Option<NaiveDate> {
    let text = text.trim();
    let day = NaiveDate::parse_from_str(text, "%Y-%m-%d").ok()?;
    (text.len() == 10 && (1970..=2999).contains(&day.year())).then_some(day)
}

/// `H:MM` of a 24-hour clock, as minutes of the day.
pub fn read_time(text: &str) -> Option<i64> {
    let text = plain(text);
    let (h, m) = text.split_once(':')?;
    let read = |s: &str| (matches!(s.len(), 1 | 2) && s.bytes().all(|b| b.is_ascii_digit())).then(|| s.parse::<i64>().ok()).flatten();
    let (h, m) = (read(h)?, read(m).filter(|_| m.len() == 2)?);
    (h < 24 && m < 60).then_some(h * 60 + m)
}

/// Lower case, with the full-width digits and marks of Asian keyboards as plain ones.
pub fn plain(text: &str) -> String {
    let one = |c: char| match c {
        '０'..='９' | '：' | '．' | '，' => char::from_u32(c as u32 - 0xFEE0).unwrap_or(c),
        _ => c,
    };
    text.trim().chars().map(one).collect::<String>().to_lowercase()
}

/// Units of a length in the seven languages, by their size in seconds.
const UNITS: [(i64, &[&str]); 3] = [
    (HOUR, &["h", "hr", "hrs", "hour", "hours", "hora", "horas", "heure", "heures", "시간", "時間", "小时", "小時", "个小时", "個小時"]),
    (MINUTE, &["m", "min", "mins", "minute", "minutes", "minuto", "minutos", "분", "分", "分钟", "分鐘"]),
    (1, &["s", "sec", "secs", "second", "seconds", "segundo", "segundos", "seconde", "secondes", "초", "秒"]),
];

fn digits(text: &[char]) -> Option<(i64, usize)> {
    let n = text.iter().take_while(|c| c.is_ascii_digit()).count();
    let value = text[..n].iter().collect::<String>().parse().ok()?;
    (n <= 6).then_some((value, n))
}

fn spaces(text: &[char]) -> usize {
    text.iter().take_while(|c| c.is_whitespace()).count()
}

/// The unit at the start of `text`. The longest wins, and a Latin one has to end where its word ends.
fn unit(text: &[char]) -> Option<(i64, usize)> {
    let fits = |word: &str| {
        let n = word.chars().count();
        let latin = word.is_ascii();
        text.len() >= n && word.chars().eq(text[..n].iter().copied()) && !(latin && text.get(n).is_some_and(|c| c.is_ascii_alphabetic()))
    };
    let all = UNITS.iter().flat_map(|(size, words)| words.iter().filter(|w| fits(w)).map(|w| (*size, w.chars().count())));
    all.max_by_key(|(_, n)| *n)
}

/// "And a half", behind an hour.
const HALF: [&str; 7] = ["반", "半", "and a half", "y media", "et demie", "et demi", "e meia"];
/// 반 and 半 also begin other words. These may follow 반, and those make 半 another word.
const AFTER_BAN: [&str; 16] = ["이 ", "도 ", "동안", "정도", "쯤", "가량", "을", "은", "만", "씩", "이나", "이상", "넘", "했", "공부", "걸"];
const OTHER_HALF: &str = "导導径徑分角";

/// How many letters "and a half" takes at the start of `text`, the spaces before it included.
fn half(text: &[char]) -> Option<usize> {
    let from = spaces(text);
    let here = &text[from..];
    let starts = |of: &[char], word: &str| word.chars().eq(of.iter().take(word.chars().count()).copied());
    let word = HALF.iter().find(|w| starts(here, w))?;
    let n = word.chars().count();
    let next = here.get(n);
    let whole = match *word {
        "반" => next.is_none_or(|c| !c.is_alphanumeric()) || AFTER_BAN.iter().any(|w| starts(&here[n..], w)),
        "半" => next.is_none_or(|c| !OTHER_HALF.contains(*c)),
        _ => next.is_none_or(|c| !c.is_alphanumeric()),
    };
    whole.then_some(from + n)
}

/// A length with units at the start of `text`, largest unit first, and how many letters it takes: `1h 20m`, `1.5시간`, `1h30`, `1시간 반`.
pub fn units(text: &[char]) -> Option<(i64, usize)> {
    let (mut sum, mut used, mut above) = (0, 0, i64::MAX);
    loop {
        let from = used + spaces(&text[used..]);
        let Some((whole, n)) = digits(&text[from..]) else { break };
        let mut to = from + n;
        let mut part = 0.0;
        if matches!(text.get(to), Some('.' | ','))
            && let Some((_, n)) = digits(&text[to + 1..])
        {
            part = format!("0.{}", text[to + 1..to + 1 + n].iter().collect::<String>()).parse().unwrap_or(0.0);
            to += 1 + n;
        }
        let gap = spaces(&text[to..]);
        // Chinese puts the half inside: `1个半小时`.
        if above == i64::MAX && ["个半小时", "個半小時"].iter().any(|w| w.chars().eq(text[to + gap..].iter().take(4).copied())) {
            return Some((whole * HOUR + HOUR / 2, to + gap + 4));
        }
        let Some((size, n)) = unit(&text[to + gap..]) else {
            // Minutes without a unit stand right behind the hour or at the end: "1 hour 20 problems" has none.
            let ends = text[to..].iter().all(|c| !c.is_alphanumeric());
            let joined = from == used && text.get(to).is_none_or(|c| !c.is_alphanumeric() && *c != ':');
            if above == HOUR && part == 0.0 && whole < 60 && (ends || joined) {
                (sum, used) = (sum + whole * MINUTE, to);
            }
            break;
        };
        if size >= above || (above != i64::MAX && whole >= 60) || (part > 0.0 && size != HOUR) {
            return None;
        }
        sum += whole * size + (part * size as f64).round() as i64;
        (used, above) = (to + gap + n, size);
        if let Some(n) = half(&text[used..]).filter(|_| size == HOUR) {
            return Some((sum + HOUR / 2, used + n));
        }
    }
    (above != i64::MAX).then_some((sum, used))
}

/// What a person typed as a length, in seconds: `45` is minutes, `1:30` hours and minutes, or with units.
pub fn read_length(text: &str) -> Option<i64> {
    let text = plain(text);
    let letters: Vec<char> = text.chars().collect();
    let secs = match units(&letters) {
        Some((secs, used)) if used == letters.len() => secs,
        Some(_) => return None,
        None => {
            let parts = text.split(':').map(|p| digits(&p.trim().chars().collect::<Vec<_>>()).filter(|(_, n)| *n == p.trim().len()).map(|(v, _)| v));
            match parts.collect::<Option<Vec<i64>>>()?[..] {
                [m] => m * MINUTE,
                [h, m] if m < 60 => h * HOUR + m * MINUTE,
                [h, m, s] if m < 60 && s < 60 => h * HOUR + m * MINUTE + s,
                _ => return None,
            }
        }
    };
    (secs > 0).then_some(secs)
}
