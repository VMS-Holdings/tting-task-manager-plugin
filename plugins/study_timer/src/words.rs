//! Words of a text that tell the day and the part of the day, in the seven languages. Text comes in lower case, letter by letter.
use crate::clock;
use chrono::{Datelike, NaiveDate};

/// What a text says about the day.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Day {
    On(NaiveDate),
    /// Still to come: a plan, not study that was done.
    Later,
    /// It names a day in a way that is not read here.
    Unread,
}

/// A word and the place where it stands.
#[derive(Clone, Copy)]
pub struct Found<T> {
    pub at: usize,
    pub end: usize,
    pub is: T,
}

/// A Latin letter or a digit goes on with the word next to it. The other scripts put endings right behind a word.
fn joins(c: char) -> bool {
    c.is_ascii_digit() || (c.is_alphabetic() && u32::from(c) < 0x250)
}

/// How many letters `word` takes at `at`. A Latin word has to be whole.
pub fn word_at(text: &[char], at: usize, word: &str) -> Option<usize> {
    let n = word.chars().count();
    let here = text.get(at..at + n)?;
    let cut = |inside: char, beside: Option<&char>| joins(inside) && beside.is_some_and(|c| joins(*c));
    let whole = n > 0 && !cut(here[0], at.checked_sub(1).and_then(|i| text.get(i))) && !cut(here[n - 1], text.get(at + n));
    (whole && word.chars().eq(here.iter().copied())).then_some(n)
}

/// The longest of `words` at `at`.
fn longest<T: Copy>(text: &[char], at: usize, words: &[(T, &[&str])]) -> Option<(T, usize)> {
    words.iter().flat_map(|(is, all)| all.iter().map(move |w| (*is, w))).filter_map(|(is, w)| Some((is, word_at(text, at, w)?))).max_by_key(|x| x.1)
}

// ---- the part of the day

/// First and last minute of the part of the day.
pub type Part = (i64, i64);

const DAWN: Part = (0, 360);
const NIGHT: Part = (1200, 1440);
const EVENING: Part = (1080, 1440);
const AFTERNOON: Part = (720, 1080);

const PARTS: [(Part, &[&str]); 5] = [
    (DAWN, &["새벽", "未明", "明け方", "凌晨", "madrugada", "dawn"]),
    ((360, 720), &["아침", "오전", "朝", "午前", "早上", "上午", "morning", "la mañana", "esta mañana", "matin", "manhã"]),
    (AFTERNOON, &["점심", "낮", "오후", "昼", "午後", "中午", "下午", "noon", "afternoon", "mediodía", "tarde", "midi", "après-midi", "meio-dia"]),
    (EVENING, &["저녁", "夕方", "夜", "晚上", "昨晚", "今晚", "傍晚", "evening", "noche", "anoche", "soir", "soirée", "noite"]),
    (NIGHT, &["밤", "深夜", "night", "tonight", "nuit"]),
];
/// "Later", not the afternoon.
const NOT_PARTS: [&str; 2] = ["más tarde", "mais tarde"];

/// The part of the day that a text names. Nothing when it names two.
pub fn part(text: &[char]) -> Option<Part> {
    let (mut found, mut at) = (None, 0);
    while at < text.len() {
        if let Some(n) = NOT_PARTS.iter().find_map(|w| word_at(text, at, w)) {
            at += n;
        } else if let Some((part, n)) = longest(text, at, &PARTS) {
            if found.is_some_and(|was| was != part) {
                return None;
            }
            (found, at) = (Some(part), at + n);
        } else {
            at += 1;
        }
    }
    found
}

/// Whether `hour` of a 12-hour clock is after noon in that part of the day.
pub fn is_pm(part: Part, hour: i64) -> bool {
    match part {
        AFTERNOON => (1..=6).contains(&hour),
        EVENING => (4..=11).contains(&hour),
        NIGHT => (6..=11).contains(&hour),
        _ => false,
    }
}

/// Whether 12 o'clock is midnight in that part of the day.
pub fn has_midnight(part: Part) -> bool {
    matches!(part, DAWN | EVENING | NIGHT)
}

/// Whether the part of the day goes on after midnight: the night of the 1st at 0:30 is the 2nd.
pub fn ends_tomorrow(part: Part) -> bool {
    matches!(part, EVENING | NIGHT)
}

// ---- the week

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Week {
    This,
    Last,
    /// Further back, in a way that is not read here.
    Unread,
}

/// Without spaces.
const WEEKS: [(Week, &[&str]); 3] = [
    (Week::This, &["이번주", "今週", "这周", "這週", "本周", "这星期", "thisweek", "estasemana", "cettesemaine", "nestasemana"]),
    (Week::Last, &["지난주", "저번주", "先週", "上周", "上週", "上星期", "上个星期", "上個星期", "上礼拜", "lastweek", "semanapasada", "semainedernière", "semanapassada"]),
    (Week::Unread, &["지지난주", "저저번주", "2주전", "이주전", "先々週", "先先週", "上上周", "上上星期", "weekbeforelast", "weeksago"]),
];

/// The week that a text names last. The text comes in lower case, without spaces.
pub fn week(text: &str) -> Option<Week> {
    let places = WEEKS.iter().flat_map(|(week, words)| words.iter().filter_map(move |w| Some((text.rfind(w)? + w.len(), w.len(), *week))));
    places.max_by_key(|(end, len, _)| (*end, *len)).map(|x| x.2)
}

// ---- the day

/// Days before today; -1 is a day to come, and nothing a day that is not read.
const DAYS: [(Option<i64>, &[&str]); 6] = [
    (Some(0), &["오늘", "今日", "きょう", "今天", "today", "tonight", "this morning", "this afternoon", "this evening", "hoy", "esta mañana", "esta tarde", "esta noche", "aujourd'hui", "aujourd’hui", "ce matin", "ce soir", "hoje"]),
    (Some(1), &["어제", "어젯밤", "昨日", "きのう", "昨夜", "昨天", "昨晚", "yesterday", "last night", "ayer", "anoche", "hier", "ontem"]),
    (Some(2), &["그저께", "그제", "이틀 전", "一昨日", "おととい", "前天", "day before yesterday", "anteayer", "antes de ayer", "avant-hier", "anteontem"]),
    (Some(3), &["그끄저께", "사흘 전", "大前天", "さきおととい"]),
    (Some(-1), &["내일", "모레", "明日", "あした", "明後日", "明天", "后天", "tomorrow", "mañana", "demain", "après-demain", "amanhã"]),
    (None, &["엊그제", "매일", "날마다", "지난주", "저번 주", "이번 주", "지난달", "주말", "毎日", "先週", "今週", "先月", "週末", "每天", "上周", "上星期", "这周", "上个月", "周末", "every day", "last week", "this week", "last month", "weekend",
        "todos los días", "semana pasada", "esta semana", "fin de semana", "tous les jours", "semaine dernière", "cette semaine", "week-end", "todos os dias", "semana passada", "nesta semana", "fim de semana"]),
];
/// "In the morning", not tomorrow.
const MORNINGS: [&str; 2] = ["la mañana", "de mañana"];

/// From Monday.
const WEEKDAYS: [(i64, &[&str]); 7] = [
    (0, &["월요일", "月曜", "周一", "星期一", "monday", "lunes", "lundi", "segunda-feira"]),
    (1, &["화요일", "火曜", "周二", "星期二", "tuesday", "martes", "mardi", "terça-feira"]),
    (2, &["수요일", "水曜", "周三", "星期三", "wednesday", "miércoles", "mercredi", "quarta-feira"]),
    (3, &["목요일", "木曜", "周四", "星期四", "thursday", "jueves", "jeudi", "quinta-feira"]),
    (4, &["금요일", "金曜", "周五", "星期五", "friday", "viernes", "vendredi", "sexta-feira"]),
    (5, &["토요일", "土曜", "周六", "星期六", "saturday", "sábado", "samedi"]),
    (6, &["일요일", "日曜", "周日", "周天", "星期日", "星期天", "sunday", "domingo", "dimanche"]),
];

const MONTHS: [(u32, &[&str]); 12] = [
    (1, &["january", "jan", "enero", "janvier", "janeiro"]),
    (2, &["february", "feb", "febrero", "février", "fevereiro"]),
    (3, &["march", "mar", "marzo", "mars", "março"]),
    (4, &["april", "apr", "abril", "avril"]),
    (5, &["may", "mayo", "mai", "maio"]),
    (6, &["june", "jun", "junio", "juin", "junho"]),
    (7, &["july", "jul", "julio", "juillet", "julho"]),
    (8, &["august", "aug", "agosto", "août"]),
    (9, &["september", "sep", "sept", "septiembre", "septembre", "setembro"]),
    (10, &["october", "oct", "octubre", "octobre", "outubro"]),
    (11, &["november", "nov", "noviembre", "novembre", "novembro"]),
    (12, &["december", "dec", "diciembre", "décembre", "dezembro"]),
];

/// The parts of a pattern for `reads`.
enum Is {
    Number,
    Month,
    /// Any of these, right there or after spaces.
    Any(&'static [&'static str]),
}
use Is::{Any, Month, Number};

/// Reads a pattern at `at`: its numbers and where it ends.
fn reads(text: &[char], at: usize, pattern: &[Is]) -> Option<(Vec<u32>, usize)> {
    let (mut found, mut to) = (vec![], at);
    for (n, is) in pattern.iter().enumerate() {
        if n > 0 {
            to += text[to..].iter().take_while(|c| c.is_whitespace()).count();
        }
        match is {
            Number => {
                let n = text[to..].iter().take_while(|c| c.is_ascii_digit()).count();
                found.push(text[to..to + n].iter().collect::<String>().parse().ok().filter(|_| n <= 4)?);
                to += n;
            }
            Month => {
                let (month, n) = longest(text, to, &MONTHS)?;
                found.push(month);
                to += n;
            }
            Any(words) => to += words.iter().filter(|w| w.chars().eq(text[to..].iter().take(w.chars().count()).copied())).map(|w| w.chars().count()).max()?,
        }
    }
    Some((found, to))
}

/// The latest such day that is not after today. Eight years hold a 29 February in every century.
pub fn month_day(today: NaiveDate, month: u32, day: u32) -> Option<NaiveDate> {
    (0..=8).filter_map(|n| NaiveDate::from_ymd_opt(today.year() - n, month, day)).find(|d| *d <= today)
}

/// The latest such weekday, counted from Monday, today included.
pub fn weekday(today: NaiveDate, n: i64) -> NaiveDate {
    clock::shift(today, -(i64::from(today.weekday().num_days_from_monday()) - n).rem_euclid(7))
}

/// A day written with numbers at `at`.
fn numbered(text: &[char], at: usize, today: NaiveDate, lang: &str) -> Option<(Day, usize)> {
    const DASH: Is = Any(&["-", "/", "."]);
    const DAY: Is = Any(&["일", "日", "号", "號"]);
    let on = |day: Option<NaiveDate>| day.map_or(Day::Unread, |d| if d > today { Day::Later } else { Day::On(d) });
    for pattern in [&[Number, DASH, Number, DASH, Number][..], &[Number, Any(&["년", "年"]), Number, Any(&["월", "月"]), Number, DAY]] {
        if let Some((n, end)) = reads(text, at, pattern) {
            return Some((if n[0] >= 1000 { on(NaiveDate::from_ymd_opt(n[0] as i32, n[1], n[2])) } else { Day::Unread }, end));
        }
    }
    let ago: [&[Is]; 5] = [
        &[Number, Any(&["일", "日", "天"]), Any(&["전", "前"])],
        &[Number, Any(&["days ago", "day ago"])],
        &[Any(&["hace"]), Number, Any(&["días", "día"])],
        &[Any(&["il y a"]), Number, Any(&["jours", "jour"])],
        &[Any(&["há"]), Number, Any(&["dias", "dia"])],
    ];
    if let Some((n, end)) = ago.iter().find_map(|p| reads(text, at, p)) {
        return Some((Day::On(clock::shift(today, -i64::from(n[0]))), end));
    }
    if let Some((n, end)) = reads(text, at, &[Number, Any(&["월", "月"]), Number, DAY]) {
        return Some((month_day(today, n[0], n[1]).map_or(Day::Unread, Day::On), end));
    }
    if let Some((n, end)) = reads(text, at, &[Number, Any(&["de ", "º de ", "er ", "th ", "st ", "nd ", "rd ", "th of ", ""]), Month]) {
        return Some((month_day(today, n[1], n[0]).map_or(Day::Unread, Day::On), end));
    }
    if let Some((n, end)) = reads(text, at, &[Month, Number]) {
        // "May 7:00" has no day.
        return (text.get(end) != Some(&':')).then(|| (month_day(today, n[0], n[1]).map_or(Day::Unread, Day::On), end));
    }
    if let Some((n, end)) = reads(text, at, &[Number, Any(&["/"]), Number]) {
        // 3/4 is 4 March in Asia and 3 April in most of Europe and South America. In English it is either.
        let day = match (lang, n[0], n[1]) {
            (_, a, b) if a > 12 => Some((b, a)),
            (_, a, b) if b > 12 => Some((a, b)),
            ("ko" | "ja" | "zh-Hans", a, b) => Some((a, b)),
            ("es" | "fr" | "pt-BR", a, b) => Some((b, a)),
            _ => None,
        };
        return Some((day.and_then(|(m, d)| month_day(today, m, d)).map_or(Day::Unread, Day::On), end));
    }
    // A day of the month alone, but not how many days.
    let (_, end) = reads(text, at, &[Number, DAY])?;
    (!["동안", "간", "째", "차", "間", "目"].iter().any(|w| reads(text, at, &[Number, DAY]).is_some() && w.chars().eq(text[end..].iter().skip_while(|c| c.is_whitespace()).take(w.chars().count()).copied()))).then_some((Day::Unread, end))
}

fn day_at(text: &[char], at: usize, today: NaiveDate, lang: &str) -> Option<(Day, usize)> {
    if at > 0 && joins(text[at]) && (joins(text[at - 1]) || (text[at].is_ascii_digit() && matches!(text[at - 1], '.' | ':' | '/' | '-'))) {
        return None;
    }
    let ago = longest(text, at, &DAYS).map(|(ago, n)| {
        let day = match ago {
            Some(n) if n < 0 => Day::Later,
            Some(n) => Day::On(clock::shift(today, -n)),
            None => Day::Unread,
        };
        (day, at + n)
    });
    ago.or_else(|| longest(text, at, &WEEKDAYS).map(|(n, len)| (Day::On(weekday(today, n)), at + len))).or_else(|| numbered(text, at, today, lang))
}

/// The days that a text names. Words side by side, such as `어제 12월 28일`, are one; when they do not agree it is not read.
pub fn days(text: &[char], today: NaiveDate, lang: &str) -> Vec<Found<Day>> {
    let mut found: Vec<Found<Day>> = vec![];
    let mut at = 0;
    while at < text.len() {
        if let Some(n) = MORNINGS.iter().filter(|_| longest(text, at, &DAYS).is_none()).find_map(|w| word_at(text, at, w)) {
            at += n;
            continue;
        }
        let Some((is, end)) = day_at(text, at, today, lang) else {
            at += 1;
            continue;
        };
        match found.last_mut().filter(|f| text[f.end..at].iter().all(|c| !c.is_alphanumeric())) {
            Some(f) => (f.end, f.is) = (end, if f.is == is { is } else { Day::Unread }),
            None => found.push(Found { at, end, is }),
        }
        at = end;
    }
    found
}
