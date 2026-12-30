//! Reads days, cycles, lengths of time and running hours out of free text in the seven languages of the app. Used when the model
//! does not answer, and to check what it answers.
use chrono::{Datelike, Days, Months, NaiveDate};
use serde_json::{Value, json};

/// One character stays one character, so a place found here is the same place in the original.
pub fn plain(text: &str) -> Vec<char> {
    text.chars().map(fold).collect()
}

/// Full-width forms to ASCII, small letters, no accents.
fn fold(c: char) -> char {
    let c = match c {
        '\u{ff01}'..='\u{ff5e}' => char::from_u32(c as u32 - 0xfee0).unwrap_or(c),
        '\u{3000}' => ' ',
        _ => c,
    };
    match c.to_lowercase().next().unwrap_or(c) {
        'á' | 'à' | 'â' | 'ä' | 'ã' | 'å' => 'a',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'í' | 'ì' | 'î' | 'ï' => 'i',
        'ó' | 'ò' | 'ô' | 'ö' | 'õ' => 'o',
        'ú' | 'ù' | 'û' | 'ü' => 'u',
        'ç' => 'c',
        'ñ' => 'n',
        c => c,
    }
}

fn hangul(c: char) -> bool {
    ('가'..='힣').contains(&c)
}

fn skip(t: &[char], mut i: usize) -> usize {
    while t.get(i).is_some_and(|c| c.is_whitespace() && *c != '\n') {
        i += 1;
    }
    i
}

/// The longest of `words` that stands at `i`. A Latin word must be a whole word.
fn word(t: &[char], i: usize, words: &[&str]) -> Option<usize> {
    let whole = |w: &str, end: usize| {
        let first = w.chars().next().is_some_and(|c| c.is_ascii_alphabetic());
        let last = w.chars().last().is_some_and(|c| c.is_ascii_alphabetic());
        !(first && i > 0 && t[i - 1].is_ascii_alphabetic()) && !(last && t.get(end).is_some_and(char::is_ascii_alphabetic))
    };
    let ends = words.iter().filter_map(|w| {
        let n = w.chars().count();
        (t.get(i..i + n)?.iter().copied().eq(w.chars()) && whole(w, i + n)).then_some(i + n)
    });
    ends.max()
}

/// Where one of `words` stands anywhere in the text.
pub fn has(t: &[char], words: &[&str]) -> bool {
    (0..t.len()).any(|i| word(t, i, words).is_some())
}

/// The sentences of a text. A dot inside a number ends nothing, nor does the one of `1. `.
pub fn sentences(text: &str) -> Vec<String> {
    let c: Vec<char> = text.chars().collect();
    let mut all = vec![String::new()];
    for (i, now) in c.iter().enumerate() {
        let last = all.last().map(|l| l.trim()).unwrap_or_default();
        let numbered = !last.is_empty() && last.chars().all(|c| c.is_ascii_digit());
        let stop = matches!(now, '.' | '!') && c.get(i + 1).is_none_or(|n| n.is_whitespace()) && !numbered;
        if stop || matches!(now, '\n' | '。' | ';' | '；') {
            all.push(String::new());
        } else if let Some(last) = all.last_mut() {
            last.push(*now);
        }
    }
    all.into_iter().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect()
}

/// Pieces between commas and the signs of `also`, but not inside `8,420`.
pub fn pieces(text: &str, also: &[char]) -> Vec<String> {
    let c: Vec<char> = text.chars().collect();
    let digit = |i: Option<usize>| i.and_then(|i| c.get(i)).is_some_and(char::is_ascii_digit);
    let mut all = vec![String::new()];
    for (i, now) in c.iter().enumerate() {
        let thousands = *now == ',' && digit(i.checked_sub(1)) && (1..4).all(|n| digit(Some(i + n))) && !digit(Some(i + 4));
        if (matches!(now, ',' | '，' | '、') && !thousands) || also.contains(now) {
            all.push(String::new());
        } else if let Some(last) = all.last_mut() {
            last.push(*now);
        }
    }
    all.into_iter().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect()
}

// ---- Numbers ----

/// The number that starts at `i`, and where it ends: `2,000`, `2.000`, `12240.5`.
fn number(t: &[char], i: usize) -> Option<(f64, usize)> {
    let digit = |i: Option<usize>| i.and_then(|i| t.get(i)).is_some_and(char::is_ascii_digit);
    if !digit(Some(i)) || digit(i.checked_sub(1)) || (i > 0 && matches!(t[i - 1], '.' | ',') && digit(i.checked_sub(2))) {
        return None;
    }
    let mut end = i;
    while end < t.len() && (t[end].is_ascii_digit() || (matches!(t[end], '.' | ',') && t.get(end + 1).is_some_and(char::is_ascii_digit))) {
        end += 1;
    }
    let run: String = t[i..end].iter().collect();
    let groups: Vec<&str> = run.split(['.', ',']).collect();
    let thousands = groups.len() > 1 && groups[0].len() <= 3 && groups[0] != "0" && groups[1..].iter().all(|g| g.len() == 3);
    let mixed = run.contains('.') && run.contains(',');
    let value = if thousands && !mixed {
        groups.concat().parse().ok()?
    } else if groups.len() > 1 {
        let (whole, part) = groups.split_at(groups.len() - 1);
        format!("{}.{}", whole.concat(), part[0]).parse().ok()?
    } else {
        // `2 000 heures`: a blank between groups of three is only read before the French unit.
        let next = t.get(end + 1..end + 4).filter(|g| t[end].is_whitespace() && run.len() <= 3 && g.iter().all(char::is_ascii_digit));
        if let Some(g) = next.filter(|_| word(t, skip(t, end + 4), &["heures", "h"]).is_some()) {
            return Some((format!("{run}{}", g.iter().collect::<String>()).parse().ok()?, end + 4));
        }
        run.parse().ok()?
    };
    Some((value, end))
}

const ONE_TO_TEN: [&[&str]; 10] = [
    &["one", "한", "一", "un", "una", "une", "um", "uma"],
    &["two", "두", "二", "两", "兩", "dos", "deux", "dois", "duas"],
    &["three", "세", "석", "三", "tres", "trois"],
    &["four", "네", "넉", "四", "cuatro", "quatre", "quatro"],
    &["five", "다섯", "五", "cinco", "cinq"],
    &["six", "여섯", "六", "seis"],
    &["seven", "일곱", "七", "siete", "sept", "sete"],
    &["eight", "여덟", "八", "ocho", "huit", "oito"],
    &["nine", "아홉", "九", "nueve", "neuf", "nove"],
    &["ten", "열", "十", "diez", "dix", "dez"],
];

/// A number in digits or as a small word: `three`, `세`, `三`.
fn amount(t: &[char], i: usize) -> Option<(f64, usize)> {
    if let Some(n) = number(t, i) {
        return Some(n);
    }
    if let Some(end) = word(t, i, &["twelve", "열두", "十二", "doce", "douze", "doze"]) {
        return Some((12.0, end));
    }
    if i > 0 && t.get(i).is_some_and(|c| hangul(*c)) && hangul(t[i - 1]) {
        return None;
    }
    ONE_TO_TEN.iter().enumerate().find_map(|(n, words)| Some((n as f64 + 1.0, word(t, i, words)?)))
}

/// The numbers a text states in digits.
pub fn figures(text: &str) -> Vec<f64> {
    let t = plain(text);
    (0..t.len()).filter_map(|i| Some(number(&t, i)?.0)).collect()
}

/// Every number a text can bear out, also the parts of a day or a time and small words.
pub fn numbers(text: &str) -> Vec<f64> {
    let t = plain(text);
    let mut all = figures(text);
    all.extend((0..t.len()).filter_map(|i| Some(amount(&t, i)?.0)));
    let digits: String = t.iter().map(|c| if c.is_ascii_digit() { *c } else { ' ' }).collect();
    all.extend(digits.split_whitespace().filter_map(|d| d.parse::<f64>().ok()));
    all
}

pub fn holds(all: &[f64], n: f64) -> bool {
    all.iter().any(|x| (x - n).abs() < 0.001)
}

// ---- Days ----

const MONTHS: [&[&str]; 12] = [
    &["january", "jan", "enero", "ene", "janvier", "janv", "janeiro"],
    &["february", "feb", "febrero", "fevrier", "fevr", "fev", "fevereiro"],
    &["march", "mar", "marzo", "mars", "marco"],
    &["april", "apr", "abril", "abr", "avril", "avr"],
    &["may", "mayo", "mai", "maio"],
    &["june", "jun", "junio", "juin", "junho"],
    &["july", "jul", "julio", "juillet", "juil", "julho"],
    &["august", "aug", "agosto", "ago", "aout"],
    &["september", "sept", "sep", "septiembre", "septembre", "setembro"],
    &["october", "oct", "octubre", "octobre", "outubro"],
    &["november", "nov", "noviembre", "novembre", "novembro"],
    &["december", "dec", "diciembre", "dic", "decembre", "dezembro", "dez"],
];

fn month(t: &[char], i: usize) -> Option<(u32, usize)> {
    let (m, mut end) = MONTHS.iter().enumerate().find_map(|(m, words)| Some((m as u32 + 1, word(t, i, words)?)))?;
    if t.get(end) == Some(&'.') {
        end += 1;
    }
    Some((m, end))
}

/// What a text says about a day. Without a year it is the nearest such day that is not after today.
#[derive(Clone, Copy, PartialEq)]
struct Said {
    year: Option<i32>,
    month: u32,
    day: u32,
}

impl Said {
    fn on(self, today: NaiveDate) -> Option<NaiveDate> {
        match self.year {
            Some(y) => NaiveDate::from_ymd_opt(y, self.month, self.day),
            None => (0..9).filter_map(|back| NaiveDate::from_ymd_opt(today.year() - back, self.month, self.day)).find(|d| *d <= today),
        }
    }
}

fn small(t: &[char], i: usize, most: usize) -> Option<(u32, usize)> {
    let n = t.get(i..)?.iter().take_while(|c| c.is_ascii_digit()).count();
    let run: String = t[i..i + n].iter().collect();
    (1..=most).contains(&n).then(|| Some((run.parse().ok()?, i + n)))?
}

fn full_year(y: u32, digits: usize) -> Option<i32> {
    match digits {
        2 => Some(2000 + y as i32),
        4 if (1990..2100).contains(&y) => Some(y as i32),
        _ => None,
    }
}

/// `day_first`: 3/4 is the third of April.
fn said(t: &[char], i: usize, day_first: bool) -> Option<(Said, usize)> {
    let valid = |s: Said| NaiveDate::from_ymd_opt(s.year.unwrap_or(2028), s.month, s.day).map(|_| s);
    if i > 0 && (t[i - 1].is_ascii_alphanumeric() || matches!(t[i - 1], '/' | '.')) {
        return None;
    }
    if let Some((m, end)) = month(t, i) {
        let (day, mut end) = small(t, skip(t, end), 2)?;
        end = word(t, end, &["st", "nd", "rd", "th"]).unwrap_or(end);
        let comma = if t.get(end) == Some(&',') { end + 1 } else { end };
        let year = small(t, skip(t, comma), 4).and_then(|(y, e)| Some((full_year(y, 4).filter(|_| y > 999)?, e)));
        return Some((valid(Said { year: year.map(|y| y.0), month: m, day })?, year.map_or(end, |y| y.1)));
    }
    let (a, a_end) = small(t, i, 8)?;
    if a_end - i == 8 {
        return Some((valid(Said { year: full_year(a / 10000, 4), month: a / 100 % 100, day: a % 100 }).filter(|s| s.year.is_some())?, a_end));
    }
    if a_end - i == 4 {
        let year = full_year(a, 4)?;
        let next = skip(t, a_end);
        let sep = *t.get(next)?;
        if matches!(sep, '-' | '/' | '.') {
            let (month, end) = small(t, skip(t, next + 1), 2)?;
            let (day, end) = small(t, skip(t, end + 1), 2).filter(|_| t.get(end) == Some(&sep))?;
            return Some((valid(Said { year: Some(year), month, day })?, end));
        }
        let (rest, end) = matches!(sep, '년' | '年').then(|| said_cjk(t, skip(t, next + 1)))??;
        return Some((valid(Said { year: Some(year), ..rest })?, end));
    }
    if a_end - i > 2 {
        return None;
    }
    if let Some((rest, end)) = said_cjk(t, i) {
        return Some((valid(rest)?, end));
    }
    // 28 Dec 2026, 28 de diciembre de 2026, 1er mars
    let mut at = word(t, a_end, &["st", "nd", "rd", "th", "er"]).unwrap_or(a_end);
    if t.get(at) == Some(&'-') {
        at += 1;
    }
    at = skip(t, at);
    at = word(t, at, &["de", "of"]).map_or(at, |e| skip(t, e));
    if let Some((m, end)) = month(t, at).or_else(|| day_first.then(|| Some((word(t, at, &["set"]).map_or(10, |_| 9), word(t, at, &["set", "out"])?)))?) {
        let y = if t.get(end) == Some(&'-') { end + 1 } else { skip(t, end) };
        let y = word(t, y, &["de", "del", "of"]).map_or(y, |e| skip(t, e));
        let year = small(t, y, 4).and_then(|(n, e)| Some((full_year(n, 4)?, e)));
        return Some((valid(Said { year: year.map(|y| y.0), month: m, day: a })?, year.map_or(end, |y| y.1)));
    }
    let sep = *t.get(a_end)?;
    let starts_line = t[..i].iter().rev().take_while(|c| **c != '\n').all(|c| c.is_whitespace());
    // `12. 28.`, the short day of Korean. Its last point tells it from the number of a list.
    if sep == '.' && starts_line && t.get(a_end + 1) == Some(&' ') {
        let (day, end) = small(t, skip(t, a_end + 1), 2).filter(|(_, e)| t.get(*e) == Some(&'.'))?;
        return Some((valid(Said { year: None, month: a, day })?, end + 1));
    }
    let (b, b_end) = small(t, a_end + 1, 2).filter(|_| matches!(sep, '/' | '.' | '-'))?;
    let year = if t.get(b_end) == Some(&sep) { small(t, b_end + 1, 4).and_then(|(y, e)| Some((full_year(y, e - b_end - 1)?, e))) } else { None };
    // `12.28` is a day only at the start of a line, `12-28` only with its year: elsewhere they are a value and a range.
    if year.is_none() && (sep == '-' || (sep == '.' && !starts_line)) {
        return None;
    }
    let (month, day) = if (day_first && b <= 12) || a > 12 { (b, a) } else { (a, b) };
    Some((valid(Said { year: year.map(|y| y.0), month, day })?, year.map_or(b_end, |y| y.1)))
}

/// 12월 28일, 12月28日, 12月28号
fn said_cjk(t: &[char], i: usize) -> Option<(Said, usize)> {
    let (month, end) = small(t, i, 2)?;
    let end = word(t, skip(t, end), &["월", "月"])?;
    let (day, end) = small(t, skip(t, end), 2)?;
    let end = word(t, skip(t, end), &["일", "日", "号", "號"])?;
    Some((Said { year: None, month, day }, end))
}

const TODAY: [&str; 7] = ["today", "오늘", "今日", "今天", "hoy", "aujourd'hui", "hoje"];
const YESTERDAY: [&str; 7] = ["yesterday", "어제", "昨日", "昨天", "ayer", "hier", "ontem"];

/// One day in the text. A range is its last day.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Day {
    pub at: usize,
    pub end: usize,
    pub first: NaiveDate,
    pub on: NaiveDate,
    pub year: bool,
}

pub fn days(t: &[char], today: NaiveDate, day_first: bool) -> Vec<Day> {
    let mut all = vec![];
    let mut i = 0;
    while i < t.len() {
        let near = |words, back| word(t, i, words).map(|end| Day { at: i, end, first: today - Days::new(back), on: today - Days::new(back), year: true });
        let found = near(&TODAY, 0).or_else(|| near(&YESTERDAY, 1)).or_else(|| {
            let (s, end) = said(t, i, day_first)?;
            let first = s.on(today)?;
            let (on, end) = last_day(t, end, s, first, today, day_first).unwrap_or((first, end));
            Some(Day { at: i, end, first, on, year: s.year.is_some() })
        });
        i = found.map_or(i + 1, |d| d.end.max(i + 1));
        all.extend(found);
    }
    all
}

const TO: [&str; 11] = ["~", "〜", "～", "–", "—", "-", "부터", "から", "至", "到", "to"];

/// `12/28~29`, `12/28 - 1/3`: the day after the sign.
fn last_day(t: &[char], end: usize, from: Said, first: NaiveDate, today: NaiveDate, day_first: bool) -> Option<(NaiveDate, usize)> {
    let to = word(t, skip(t, end), &TO)?;
    let at = skip(t, to);
    if let Some((s, end)) = said(&t[at..], 0, day_first) {
        let on = Said { year: s.year.or(from.year), ..s }.on(today)?;
        let on = if on < first && s.year.is_none() { on.checked_add_months(Months::new(12))? } else { on };
        return (on >= first).then_some((on, at + end));
    }
    let (day, stop) = small(t, at, 2)?;
    let stop = word(t, stop, &["일", "日", "号", "號"]).unwrap_or(stop);
    let clear = t.get(stop).is_none_or(|c| !c.is_alphanumeric() && !matches!(c, ':' | '.' | '/'));
    let on = first.with_day(day).filter(|d| *d > first && clear)?;
    Some((on, stop))
}

// ---- Times of the day and lengths of time ----

/// Minutes from midnight, and whether the half of the day is known.
fn clock(t: &[char], i: usize) -> Option<(i64, bool, usize)> {
    let half = |i: usize| {
        let early = word(t, i, &["오전", "午前", "上午", "am", "a.m."]).map(|e| (0, e));
        early.or_else(|| word(t, i, &["오후", "午後", "下午", "pm", "p.m."]).map(|e| (12, e)))
    };
    let before = half(i);
    let (h, end) = small(t, skip(t, before.map_or(i, |b| b.1)), 2).filter(|(h, _)| *h <= 24)?;
    let colon = t.get(end) == Some(&':');
    let unit = if colon { Some(end + 1) } else { word(t, end, &["시", "時", "点", "點", "h"]).filter(|e| t.get(*e) != Some(&'간') && t.get(*e) != Some(&'間')) };
    let after = |e: usize| half(skip(t, e));
    let Some(at) = unit else {
        let (add, e) = after(end)?;
        return Some((i64::from(h % 12 + add) * 60, true, e));
    };
    let minute = small(t, if colon { at } else { skip(t, at) }, 2).filter(|(m, _)| *m < 60);
    let minute = minute.map(|(m, e)| (m, word(t, e, &["분", "分"]).unwrap_or(e))).filter(|(_, e)| colon || t.get(e - 1).is_some_and(|c| matches!(c, '분' | '分')));
    if colon && minute.is_none() {
        return None;
    }
    let (m, end) = minute.unwrap_or((0, at));
    let known = before.or_else(|| after(end));
    let end = if before.is_none() { known.map_or(end, |k| k.1) } else { end };
    let h = known.map_or(h, |(add, _)| h % 12 + add);
    Some((i64::from(h * 60 + m), known.is_some() || h > 12, end))
}

/// How many minutes a stretch like `23시~02시` lasts, and whether it runs past midnight.
pub fn stretch(t: &[char]) -> Option<(i64, bool)> {
    (0..t.len()).filter(|i| *i == 0 || !t[i - 1].is_ascii_alphanumeric()).find_map(|i| {
        let (from, known, end) = clock(t, i)?;
        let to = word(t, skip(t, end), &TO)?;
        let (until, known_until, _) = clock(t, skip(t, to))?;
        let half = 12 * 60;
        // 11 to 2 without the half of the day is around noon, not through the night.
        let past = until < from && (known || known_until);
        let long = if past { until + 2 * half - from } else if until < from { until + half - from } else { until - from };
        Some((long, past))
    })
}

const HOURS: [&str; 14] = ["hours", "hour", "hrs", "hr", "h", "시간", "時間", "小时", "小時", "个小时", "horas", "hora", "heures", "heure"];
const MINUTES: [&str; 9] = ["minutes", "minute", "mins", "min", "분", "分", "分钟", "分鐘", "minutos"];
/// Words that make hours the reading of a counter.
const RUNNING: [&str; 27] = [
    "running hours", "running hour", "run hours", "running hrs", "rh", "r/h", "hour meter", "counter", "운전 시간", "운전시간", "계기", "적산", "運転時間", "稼働時間", "アワーメーター", "运行小时", "運行小時",
    "运转小时", "运行时间", "计时器", "horas de funcionamiento", "horas de marcha", "horometro", "heures de marche", "heures de fonctionnement", "horas de operacao", "horimetro",
];
/// Longer than this, hours are counted on a meter, not spent on a job.
const LONG: f64 = 50.0;

/// How long a job takes, in minutes.
pub fn took(t: &[char]) -> Option<i64> {
    let said = (0..t.len()).find_map(|i| {
        let (n, end) = amount(t, i)?;
        let at = skip(t, end);
        if let Some(e) = word(t, at, &HOURS) {
            if n >= LONG || word(t, e, &["마다", "ごと", "每"]).is_some() {
                return None;
            }
            let e = skip(t, e);
            let more = if word(t, e, &["반", "半"]).is_some() { 30.0 } else { number(t, e).filter(|(m, x)| *m < 60.0 && (word(t, skip(t, *x), &MINUTES).is_some() || t[e - 1] == 'h')).map_or(0.0, |m| m.0) };
            return Some((n * 60.0 + more).round() as i64);
        }
        let e = word(t, at, &MINUTES)?;
        t.get(e).is_none_or(|c| *c != '기').then_some(n.round() as i64)
    });
    said.or_else(|| Some(stretch(t)?.0)).filter(|m| *m > 0)
}

/// What a line of a work log says about when it was done.
#[derive(Debug, PartialEq)]
pub struct Done {
    pub on: Option<NaiveDate>,
    pub check: bool,
}

/// `None`: the line has no day.
pub fn done_on(t: &[char], today: NaiveDate, day_first: bool) -> Option<Done> {
    let day = *days(t, today, day_first).first()?;
    if day.on > today {
        return Some(Done { on: None, check: true });
    }
    let next = day.on + Days::new(u64::from(day.first == day.on && stretch(&t[day.end..]).is_some_and(|s| s.1)));
    Some(Done { on: Some(next.min(today)), check: next > today })
}

/// The reading of a counter. `last` is the last known one: a number above it that is large enough needs no word next to it.
pub fn running(t: &[char], last: Option<f64>, today: NaiveDate, day_first: bool) -> Option<f64> {
    let dates = days(t, today, day_first);
    let free: Vec<(f64, usize, usize)> = (0..t.len())
        .filter(|i| !dates.iter().any(|d| (d.at..d.end).contains(i)))
        .filter(|i| *i == 0 || !(t[i - 1].is_ascii_alphanumeric() || matches!(t[i - 1], '-' | '.' | ',')))
        .filter_map(|i| number(t, i).map(|(n, end)| (n, i, end)))
        .collect();
    let named = (0..t.len()).filter_map(|i| word(t, i, &RUNNING).map(|end| (i, end)));
    let mut near = named.filter_map(|(at, end)| {
        let after = free.iter().find(|(_, i, _)| *i >= end && !t[end..*i].contains(&'\n'));
        let after = after.filter(|(n, i, e)| i - end <= 3 || (i - end <= 14 && (*n >= 1000.0 || word(t, skip(t, *e), &HOURS).is_some())));
        let before = free.iter().rev().find(|(_, _, e)| *e <= at && at - e <= 6);
        after.or(before).map(|f| f.0)
    });
    // `2시간 걸림` next to the word stays a length of time.
    let spent = |n: f64| n < LONG && last.is_none_or(|l| n < l);
    near.rfind(|n| !spent(*n)).or_else(|| free.iter().map(|f| f.0).find(|n| *n >= 1000.0 && last.is_some_and(|l| *n >= l)))
}

// ---- Cycles ----

const DAY: [&str; 12] = ["days", "day", "일", "日", "日間", "日间", "天", "dias", "dia", "jours", "jour", "個日"];
const WEEK: [&str; 17] = ["weeks", "week", "wks", "wk", "주", "주일", "週", "週間", "週间", "周", "星期", "个星期", "semanas", "semana", "semaines", "semaine", "个周"];
const MONTH: [&str; 21] = ["months", "month", "mths", "mth", "mos", "mo", "개월", "달", "か月", "ヶ月", "ケ月", "カ月", "ヵ月", "箇月", "个月", "個月", "meses", "mes", "mois", "月間", "か月間"];
const YEAR: [&str; 17] = ["years", "year", "yrs", "yr", "년", "해", "年", "年間", "anos", "ano", "ans", "an", "annees", "annee", "년간", "个年", "年间"];

fn unit(t: &[char], i: usize) -> Option<(&'static str, usize)> {
    let units: [(&str, &[&str]); 5] = [("hours", &HOURS), ("day", &DAY), ("week", &WEEK), ("month", &MONTH), ("year", &YEAR)];
    let (kind, end) = units.iter().filter_map(|(k, words)| Some((*k, word(t, i, words)?))).max_by_key(|x| x.1)?;
    // The first syllable of another word, as in 주기관, is not a unit.
    let goes_on = kind != "hours" && hangul(t[end - 1]) && t.get(end).is_some_and(|c| hangul(*c));
    (!goes_on || word(t, end, &["마다", "에", "간", "단위", "씩", "주기", "이내", "또는", "이나"]).is_some()).then_some((kind, end))
}

const EACH: [&str; 26] = [
    "every", "each", "per", "매", "每", "毎", "每隔", "cada", "a cada", "chaque", "tous les", "toutes les", "todos los", "todas las", "todos os", "todas as", "todo", "toda", "par", "por", "al", "a la", "ao", "every other", "every second", "隔",
];
const AFTER: [&str; 13] = ["마다", "간격", "주기", "ごと", "毎", "おき", "一次", "间隔", "cycle", "interval", "intervals", "에 한 번", "에 1회"];

/// Words that are a whole cycle.
const WORDS: [(&[&str], i64, &str); 12] = [
    (&["daily", "매일", "毎日", "每天", "每日", "diario", "diaria", "diariamente", "quotidien", "quotidienne", "journalier"], 1, "day"),
    (&["weekly", "매주", "주간", "毎週", "週次", "每周", "每週", "每星期", "semanal", "semanalmente", "hebdomadaire"], 1, "week"),
    (&["biweekly", "bi-weekly", "fortnightly", "격주", "隔週", "隔周", "quincenal", "quinzenal"], 2, "week"),
    (&["monthly", "매달", "매월", "월간", "毎月", "月次", "每月", "mensual", "mensualmente", "mensuel", "mensuelle", "mensal", "mensalmente"], 1, "month"),
    (&["bimonthly", "bi-monthly", "격월", "隔月", "bimestral", "bimestriel"], 2, "month"),
    (&["quarterly", "every quarter", "분기마다", "매 분기", "매분기", "분기별", "분기", "四半期", "四半期ごと", "每季度", "每季", "季度", "trimestral", "trimestre", "trimestriel", "trimestrielle"], 3, "month"),
    (&["semiannual", "semi-annual", "semiannually", "semi-annually", "half-yearly", "half yearly", "반기", "반기마다", "반년마다", "반년", "半年", "半年ごと", "每半年", "semestral", "semestre", "semestriel", "semestrielle"], 6, "month"),
    (&["yearly", "annual", "annually", "매년", "연간", "해마다", "毎年", "年次", "每年", "anual", "anualmente", "annuel", "annuelle", "annuellement"], 1, "year"),
    (&["biennial", "격년", "隔年", "bienal", "bisannuel"], 2, "year"),
    (&["달마다", "月ごと"], 1, "month"),
    (&["주마다", "週ごと"], 1, "week"),
    (&["년마다", "年ごと"], 1, "year"),
];

const WEEKDAYS: [&[&str]; 7] = [
    &["monday", "mondays", "mon", "lunes", "lundi", "lundis", "segunda", "segundas", "segunda-feira", "segundas-feiras"],
    &["tuesday", "tuesdays", "tue", "tues", "martes", "mardi", "mardis", "terca", "tercas", "terca-feira", "tercas-feiras"],
    &["wednesday", "wednesdays", "wed", "miercoles", "mercredi", "mercredis", "quarta", "quartas", "quarta-feira", "quartas-feiras"],
    &["thursday", "thursdays", "thu", "thur", "thurs", "jueves", "jeudi", "jeudis", "quinta", "quintas", "quinta-feira", "quintas-feiras"],
    &["friday", "fridays", "fri", "viernes", "vendredi", "vendredis", "sexta", "sextas", "sexta-feira", "sextas-feiras"],
    &["saturday", "saturdays", "sat", "sabado", "sabados", "samedi", "samedis"],
    &["sunday", "sundays", "sun", "domingo", "domingos", "dimanche", "dimanches"],
];
const WEEKDAY_SIGNS: [&str; 3] = ["월화수목금토일", "月火水木金土日", "一二三四五六日"];

/// The days of the week named from `i` on: `월·목`, `月曜日`, `Monday and Thursday`.
fn weekdays(t: &[char], i: usize) -> Option<(Vec<i64>, usize)> {
    let between = ["and", "y", "e", "et", "과", "와", "on", "·", ",", "/", "、", "・", "&", "周", "星期", "礼拜", "los", "les", "os", "as"];
    let one = |i: usize| -> Option<(i64, usize)> {
        if let Some(found) = WEEKDAYS.iter().enumerate().find_map(|(n, words)| Some((n as i64 + 1, word(t, i, words)?))) {
            return Some(found);
        }
        let n = WEEKDAY_SIGNS.iter().find_map(|s| s.chars().position(|c| t.get(i) == Some(&c)))? as i64 + 1;
        let end = word(t, i + 1, &["요일", "曜日", "曜"]).unwrap_or(i + 1);
        let stops = end > i + 1 || t.get(end).is_none_or(|c| !c.is_alphanumeric() || WEEKDAY_SIGNS.iter().any(|s| s.contains(*c)));
        stops.then_some((n, end))
    };
    let mut found = vec![];
    let (mut at, mut end) = (i, i);
    loop {
        at = skip(t, at);
        if let Some((n, e)) = one(at) {
            found.push(n);
            (at, end) = (e, e);
        } else if let Some(e) = word(t, at, &between) {
            at = e;
        } else {
            break;
        }
    }
    found.sort_unstable();
    found.dedup();
    (!found.is_empty()).then_some((found, end))
}

/// So many times in a unit of time, as a cycle: twice a year is every 6 months.
fn times(n: f64, unit: &str) -> Option<(i64, &'static str)> {
    let n = n as i64;
    let whole = |top: i64| (n > 0 && n <= top).then(|| (top / n).max(1));
    match unit {
        "year" if n == 1 => Some((1, "year")),
        "year" if n > 0 && 12 % n == 0 => Some((12 / n, "month")),
        "year" => Some((whole(365)?, "day")),
        "month" if n == 1 => Some((1, "month")),
        "month" => Some((whole(30)?, "day")),
        "week" if n == 1 => Some((1, "week")),
        "week" => Some((whole(7)?, "day")),
        "day" => Some((1, "day")),
        _ => None,
    }
}

/// `연 2회`, `年1回`, `每周一次`, `twice a year`, `una vez al año`, `2 fois par an`, `1회/월`
fn times_a(t: &[char], i: usize) -> Option<((i64, &'static str), usize)> {
    let a_unit: [(&[&str], &str); 4] = [
        (&["연", "년", "매년", "해마다", "年", "年に", "毎年", "每年"], "year"),
        (&["월", "매월", "매달", "月", "月に", "毎月", "每月"], "month"),
        (&["주", "매주", "週", "週に", "毎週", "周", "每周", "每週", "每星期"], "week"),
        (&["일", "매일", "하루", "日", "毎日", "每天", "每日"], "day"),
    ];
    let count = &["회", "번", "回", "次"];
    let starts = i == 0 || !t[i - 1].is_alphanumeric() || matches!(t[i], '每' | '毎' | '매');
    if let Some((unit, end)) = a_unit.iter().filter(|_| starts).filter_map(|(words, u)| Some((*u, word(t, i, words)?))).max_by_key(|x| x.1) {
        let (n, end) = amount(t, skip(t, end))?;
        return Some((times(n, unit)?, word(t, skip(t, end), count)?));
    }
    let (n, end) = if let Some(e) = word(t, i, &["once"]) {
        (1.0, e)
    } else if let Some(e) = word(t, i, &["twice"]) {
        (2.0, e)
    } else {
        let (n, e) = amount(t, i)?;
        (n, word(t, skip(t, e), &["times", "time", "x", "회", "번", "回", "次", "vez", "veces", "vezes", "fois"])?)
    };
    let at = word(t, skip(t, end), &["a", "an", "per", "each", "every", "/", "al", "a la", "por", "cada", "par", "ao"])?;
    let at = skip(t, at);
    let (unit, end) = unit(t, at).or_else(|| Some(("month", word(t, at, &["월", "月"])?)))?;
    Some((times(n, unit)?, end))
}

fn every(n: i64, unit: &str) -> Value {
    json!({ "kind": "every", "n": n, "unit": unit, "base": "done" })
}

fn one_cycle(t: &[char], i: usize, blank: &[Day]) -> Option<(Value, usize)> {
    if let Some(end) = word(t, i, &["기항 때", "기항마다", "기항 시", "입항 때", "입항마다", "every port call", "each port call", "at port call", "寄港時", "寄港ごと", "每次靠港", "每次停靠", "cada escala", "en cada puerto", "chaque escale", "a cada escala"]) {
        return Some((json!({ "kind": "call" }), end));
    }
    if let Some(((n, unit), end)) = times_a(t, i) {
        return Some((every(n, unit), end));
    }
    let each = word(t, i, &EACH);
    let at = skip(t, each.unwrap_or(i));
    if let Some((n, end)) = amount(t, at).filter(|_| each.is_some() || i == at) {
        let end = skip(t, end);
        let end = word(t, end, &["running", "operating", "운전"]).map_or(end, |e| skip(t, e));
        if let Some((u, end)) = unit(t, end).or_else(|| Some(("month", word(t, end, &["月"]).filter(|_| each.is_some())?))) {
            let marked = each.is_some() || word(t, skip(t, end), &AFTER).is_some();
            let last = word(t, skip(t, end), &AFTER).unwrap_or(end);
            let sure = match u {
                "hours" => n >= LONG || marked,
                "day" => n >= 7.0 || marked,
                _ => true,
            };
            let whole = n.fract() == 0.0 && (1.0..=1000.0).contains(&n);
            return match u {
                _ if !sure => None,
                "hours" => (0.1..=1e6).contains(&n).then(|| (json!({ "kind": "hours", "n": if n.fract() == 0.0 { json!(n as i64) } else { json!((n * 10.0).round() / 10.0) } }), last)),
                _ => whole.then(|| (every(n as i64, u), last)),
            };
        }
    }
    let whole = WORDS.iter().filter_map(|(words, n, u)| Some((*n, *u, word(t, i, words)?))).max_by_key(|x| x.2);
    if let Some(end) = each.filter(|_| whole.is_none()) {
        let twice = word(t, i, &["every other", "every second", "隔"]).is_some();
        if let Some((days, end)) = weekdays(t, skip(t, end)).filter(|_| !twice) {
            return Some((json!({ "kind": "weekday", "days": days }), end));
        }
        let more = word(t, skip(t, end), &["los", "les", "os", "las", "as"]).unwrap_or(end);
        if let Some((u, end)) = unit(t, skip(t, more)).filter(|(u, _)| *u != "hours") {
            return Some((every(1 + i64::from(twice), u), end));
        }
    }
    let (n, u, end) = whole?;
    if u == "week" && n == 1 && let Some((days, end)) = weekdays(t, end) {
        return Some((json!({ "kind": "weekday", "days": days }), end));
    }
    if u == "year" && n == 1 {
        let mut dates: Vec<String> = blank.iter().filter(|d| !d.year).map(|d| d.on.format("%m-%d").to_string()).collect();
        dates.sort();
        if !dates.is_empty() {
            return Some((json!({ "kind": "yearly", "dates": dates }), end));
        }
    }
    Some((every(n, u), end))
}

/// Up to four cycles, in the order they are written.
pub fn cycles(t: &[char], today: NaiveDate, day_first: bool) -> Vec<Value> {
    let dates = days(t, today, day_first);
    let once = ["한 번만", "일회성", "one-time", "one-off", "once only", "一回のみ", "一次性", "una sola vez", "une seule fois", "uma unica vez"];
    if let Some(day) = dates.first().filter(|_| has(t, &once)) {
        return vec![json!({ "kind": "once", "on": day.on })];
    }
    let mut t = t.to_vec();
    for d in &dates {
        t[d.at..d.end].fill('\u{1}');
    }
    let mut found: Vec<Value> = vec![];
    let mut i = 0;
    while i < t.len() {
        match one_cycle(&t, i, &dates) {
            Some((cycle, end)) => {
                if !found.contains(&cycle) {
                    found.push(cycle);
                }
                i = end.max(i + 1);
            }
            None => i += number(&t, i).map_or(1, |(_, end)| end - i),
        }
    }
    if has(&t, &["fixed", "고정", "固定", "fijo", "fija", "fixe", "fixo", "fixa"]) {
        found.iter_mut().filter(|c| c["kind"] == "every").for_each(|c| c["base"] = json!("fixed"));
    }
    found.truncate(4);
    found
}

/// The unit a column head names: `Interval (hours)`, `주기(개월)`.
pub fn head_unit(head: &str) -> Option<&'static str> {
    let t = plain(head);
    let inside = t.iter().position(|c| *c == '(' || *c == '[').map_or(0, |i| i + 1);
    if (inside..t.len()).any(|i| word(&t, i, &["월", "月"]).is_some()) {
        return Some("month");
    }
    (inside..t.len()).find_map(|i| unit(&t, i).or_else(|| Some(("minute", word(&t, i, &MINUTES)?))).map(|u| u.0))
}

// ---- Names ----

const FAIR: [&str; 7] = ["보통", "fair", "普通", "一般", "regular", "moyen", "razoavel"];
const GOOD: [&str; 16] = ["양호", "좋음", "정상", "good", "good condition", "良好", "正常", "異常なし", "이상 없음", "이상없음", "buen estado", "bueno", "bon etat", "bom estado", "normal", "ok"];
const BAD: [&str; 12] = ["나쁨", "불량", "bad", "poor", "不良", "損傷", "损坏", "mal estado", "mauvais etat", "mau estado", "ruim", "손상"];
const NOT: [&str; 7] = ["없음", "없고", "없이", "없었", "なし", "없다", "없어"];

/// The state a line gives a part: `good`, `fair`, `bad`, or nothing. The worst one counts.
pub fn condition(t: &[char]) -> &'static str {
    let said = |words: &[&str]| (0..t.len()).any(|i| word(t, i, words).is_some_and(|end| word(t, skip(t, end), &NOT).is_none()));
    if said(&BAD) { "bad" } else if said(&FAIR) { "fair" } else if said(&GOOD) { "good" } else { "" }
}

/// The words of a name. Digits stand alone, so 1호 and 2호 are told apart.
fn parts_of(name: &[char]) -> Vec<Vec<char>> {
    let kind = |c: &char| if c.is_ascii_digit() { 1 } else if c.is_alphanumeric() { 2 } else { 0 };
    name.chunk_by(|a, b| kind(a) == kind(b)).filter(|w| kind(&w[0]) > 0).map(<[char]>::to_vec).collect()
}

/// How much of a name is found in a text, from 0 to 1. Words of a language without blanks count by their pairs of letters.
pub fn found(name: &str, text: &[char]) -> f64 {
    let words = parts_of(&plain(name));
    let total: usize = words.iter().map(Vec::len).sum();
    if total == 0 {
        return 0.0;
    }
    let one = |w: &Vec<char>| -> f64 {
        let at = |i: usize| text.get(i..i + w.len()) == Some(w.as_slice());
        let digits = w[0].is_ascii_digit();
        let latin = w[0].is_ascii_alphabetic();
        let whole = |i: usize| {
            let near = |c: Option<&char>| c.is_some_and(|c| if digits { c.is_ascii_digit() || matches!(c, ',' | '.' | '/') } else { latin && c.is_ascii_alphabetic() });
            !near(i.checked_sub(1).and_then(|i| text.get(i))) && (!near(text.get(i + w.len())) || (latin && w.len() >= 5))
        };
        if (0..text.len()).any(|i| at(i) && whole(i)) {
            return 1.0;
        }
        if digits || latin || w.len() < 3 {
            return 0.0;
        }
        let pairs = w.windows(2).filter(|p| text.windows(2).any(|q| q == *p)).count() as f64 / (w.len() - 1) as f64;
        if pairs >= 0.5 { pairs } else { 0.0 }
    };
    words.iter().map(|w| one(w) * w.len() as f64).sum::<f64>() / total as f64
}

/// What names a job in a text: its own name and the name of its part.
pub struct Named<'a> {
    pub id: i64,
    pub name: &'a str,
    pub part: &'a str,
}

/// How sure it is that a text means this job, from 0 to 2.
pub fn score(job: &Named, text: &[char]) -> f64 {
    found(job.name, text) + found(job.part, text)
}

/// The one job a text means. Nothing when none is close enough or when two are as close as each other.
pub fn pick(jobs: &[Named], text: &[char]) -> Option<i64> {
    let sure = |j: &Named| found(j.name, text) >= 0.7 && (found(j.part, text) >= 0.5 || found(j.name, text) >= 0.95);
    let mut close: Vec<(f64, i64)> = jobs.iter().filter(|j| sure(j)).map(|j| (score(j, text), j.id)).collect();
    close.sort_by(|a, b| b.0.total_cmp(&a.0));
    let clear = close.len() < 2 || close[0].0 - close[1].0 > 0.1;
    close.first().filter(|_| clear).map(|c| c.1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn today() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 12, 30).unwrap()
    }

    fn cycle(text: &str) -> Vec<Value> {
        cycles(&plain(text), today(), false)
    }

    fn hours(n: i64) -> Value {
        json!({ "kind": "hours", "n": n })
    }

    fn done(text: &str) -> (String, bool) {
        let d = done_on(&plain(text), today(), false).unwrap_or(Done { on: Some(today()), check: true });
        (d.on.map(|d| d.to_string()).unwrap_or_default(), d.check)
    }

    #[test]
    fn reads_cycles_of_running_hours() {
        for text in ["every 250 hours", "250시간마다", "250 hrs", "250시간 마다 점검", "250時間ごと", "每250小时", "cada 250 horas", "toutes les 250 heures", "a cada 250 horas", "every 250 running hours"] {
            assert_eq!(cycle(text), [hours(250)], "{text}");
        }
        assert_eq!(cycle("tous les 2 000 heures"), [hours(2000)]);
        assert_eq!(cycle("cada 2.000 horas"), [hours(2000)]);
    }

    #[test]
    fn reads_two_cycles() {
        for text in ["2,000 hours or 12 months", "2,000 시간 또는 12개월", "2,000時間または12か月", "2000小时或12个月", "2.000 horas o 12 meses", "2 000 heures ou 12 mois", "2.000 horas ou 12 meses"] {
            assert_eq!(cycle(text), [hours(2000), every(12, "month")], "{text}");
        }
    }

    #[test]
    fn reads_cycles_of_the_calendar() {
        let all: [(&[&str], i64, &str); 11] = [
            (&["daily", "매일", "毎日", "每天", "diario", "quotidien", "every day"], 1, "day"),
            (&["weekly", "매주", "주 1회", "1주마다", "毎週", "每周", "每周一次", "semanal", "hebdomadaire", "every week", "cada semana", "toutes les semaines", "toda semana", "once a week"], 1, "week"),
            (&["every 2 weeks", "격주", "2주마다", "隔週", "隔周", "quincenal", "quinzenal", "every other week"], 2, "week"),
            (&["monthly", "매달", "매월", "한 달마다", "毎月", "每月", "mensual", "mensuel", "mensal", "every month", "월 1회", "月1回", "cada mes", "tous les mois", "todo mês"], 1, "month"),
            (&["every 3 months", "3개월마다", "세 달마다", "3か月ごと", "3ヶ月毎", "每3个月", "每三个月", "cada 3 meses", "tous les 3 mois", "a cada 3 meses", "quarterly", "분기마다", "四半期ごと", "每季度", "trimestral", "trimestriel", "every three months"], 3, "month"),
            (&["semi-annual", "연 2회", "년 2회", "年2回", "每年两次", "半年ごと", "每半年", "twice a year", "dos veces al año", "2 fois par an", "2 vezes por ano", "반기마다"], 6, "month"),
            (&["yearly", "annually", "연 1회", "매년", "1년마다", "毎年", "年1回", "每年", "anual", "annuel", "once a year", "una vez al año", "1 fois par an", "uma vez por ano", "tous les ans"], 1, "year"),
            (&["5 years", "5년마다", "5年ごと", "每5年", "cada 5 años", "tous les 5 ans", "a cada 5 anos"], 5, "year"),
            (&["90 days", "90일마다", "90日ごと", "每90天", "cada 90 días", "tous les 90 jours", "a cada 90 dias"], 90, "day"),
            (&["12 months", "12개월"], 12, "month"),
            (&["3일마다", "every 3 days"], 3, "day"),
        ];
        for (texts, n, unit) in all {
            for text in texts {
                assert_eq!(cycle(text), [every(n, unit)], "{text}");
            }
        }
    }

    #[test]
    fn reads_days_of_the_week_and_of_the_year() {
        for text in ["매주 월요일", "every Monday", "weekly on Monday", "毎週月曜日", "每周一", "每星期一", "cada lunes", "tous les lundis", "toda segunda-feira"] {
            assert_eq!(cycle(text), [json!({ "kind": "weekday", "days": [1] })], "{text}");
        }
        for text in ["매주 월·목", "매주 월요일, 목요일", "every Monday and Thursday", "毎週月・木", "每周一、四"] {
            assert_eq!(cycle(text), [json!({ "kind": "weekday", "days": [1, 4] })], "{text}");
        }
        assert_eq!(cycle("매년 3월 31일, 9월 30일"), [json!({ "kind": "yearly", "dates": ["03-31", "09-30"] })]);
        assert_eq!(cycle("yearly on 31 March"), [json!({ "kind": "yearly", "dates": ["03-31"] })]);
        assert_eq!(cycle("2027-02-10 한 번만"), [json!({ "kind": "once", "on": "2027-02-10" })]);
        assert_eq!(cycle("기항 때"), [json!({ "kind": "call" })]);
        assert_eq!(cycle("3개월마다 고정")[0]["base"], "fixed");
    }

    #[test]
    fn a_length_of_time_or_a_name_is_no_cycle() {
        for text in ["1시간", "4 hours", "30분", "2 주기관 점검", "2026-12-28", "2026년 12월 28일", "이등 기관사", "No. 3 pump"] {
            assert_eq!(cycle(text), [] as [Value; 0], "{text}");
        }
        assert_eq!(cycle("실린더 헤드 누설 확인, 매달, 이등 기관사, 1시간"), [every(1, "month")]);
    }

    #[test]
    fn reads_the_day_a_job_was_done() {
        for text in ["12/28 점검", "28 Dec", "Dec 28", "12월 28일", "12月28日", "12月28号", "28 de diciembre", "28 décembre", "28 de dezembro", "28 dez", "2026-12-28", "2026.12.28", "2026년 12월 28일", "28/12", "28 Dec 2026", "20261228", "12.28 점검"] {
            assert_eq!(done(text), ("2026-12-28".into(), false), "{text}");
        }
        assert_eq!(done("1/3"), ("2026-01-03".into(), false));
        assert_eq!(done_on(&plain("3/4"), today(), true), Some(Done { on: NaiveDate::from_ymd_opt(2026, 4, 3), check: false }));
        assert_eq!(done("밸브 점검"), ("2026-12-30".into(), true));
        assert_eq!(done("어제 점검"), ("2026-12-29".into(), false));
    }

    #[test]
    fn a_range_ends_on_its_last_day() {
        for text in ["12/28~29", "12/28-29", "12/28 ~ 12/29", "12월 28일~29일", "28-29 Dec", "12月28日〜29日"] {
            assert_eq!(done(text), ("2026-12-29".into(), false), "{text}");
        }
        assert_eq!(done("12/28~1/3"), (String::new(), true));
    }

    #[test]
    fn a_night_ends_on_the_next_day() {
        for text in ["12/28 23시~02시", "12/28 23:00-02:00", "12/28 오후 11시~오전 2시", "12/28 11pm to 2am"] {
            assert_eq!(done(text), ("2026-12-29".into(), false), "{text}");
        }
        assert_eq!(done("12/30 23시~02시"), ("2026-12-30".into(), true));
        assert_eq!(done("12/28 9시~11시"), ("2026-12-28".into(), false));
        assert_eq!(done("12/28 11시~2시"), ("2026-12-28".into(), false));
        assert_eq!(took(&plain("12/28 9시~11시")), Some(120));
        assert_eq!(took(&plain("12/28 23시~02시")), Some(180));
    }

    #[test]
    fn a_day_to_come_is_left_empty() {
        assert_eq!(done("2027-01-05 완료"), (String::new(), true));
    }

    #[test]
    fn tells_time_spent_from_running_hours() {
        let running = |text: &str, last| running(&plain(text), last, today(), false);
        for text in ["2시간 걸림", "took 2 hours", "2時間", "2小时"] {
            assert_eq!((took(&plain(text)), running(text, Some(12240.0))), (Some(120), None), "{text}");
        }
        for text in ["운전 시간 8,420", "운전시간은 8420", "running hours 8,420", "RH 8420", "계기 8,420", "8,420 running hours", "運転時間 8420", "运行小时 8420", "horas de marcha: 8.420", "heures de marche 8420", "horímetro 8.420"] {
            assert_eq!(running(text, None), Some(8420.0), "{text}");
        }
        assert_eq!(running("12/30 윤활유 교환 12,300", Some(12240.0)), Some(12300.0));
        assert_eq!(running("12/30 윤활유 교환 12,000", Some(12240.0)), None);
        assert_eq!(running("압력 900", Some(800.0)), None);
        assert_eq!(running("운전 시간 확인, 베어링 62도", None), None);
        assert_eq!(took(&plain("1시간 30분")), Some(90));
        assert_eq!(took(&plain("1h30")), Some(90));
        assert_eq!(took(&plain("2,000 시간마다, 45분")), Some(45));
    }

    #[test]
    fn reads_the_state_of_a_part() {
        for (text, state) in [("유압 정상, 줄 상태 양호", "good"), ("상태 보통", "fair"), ("베어링 불량", "bad"), ("불량 없음", ""), ("poor condition", "bad"), ("여과기 교체", "")] {
            assert_eq!(condition(&plain(text)), state, "{text}");
        }
    }

    #[test]
    fn picks_a_job_only_when_it_is_sure() {
        let jobs = [
            Named { id: 1, name: "윤활유 교환", part: "발전기 1호" },
            Named { id: 2, name: "윤활유 교환", part: "발전기 2호" },
            Named { id: 3, name: "이탈 장치 점검", part: "구명정" },
            Named { id: 4, name: "Oil change", part: "Generator 1" },
        ];
        let pick = |text: &str| pick(&jobs, &plain(text));
        assert_eq!(pick("12/30 발전기 1호 윤활유 교환"), Some(1));
        assert_eq!(pick("2호 발전기 윤활유 교환함"), Some(2));
        assert_eq!(pick("윤활유 교환"), None);
        assert_eq!(pick("구명정 청소"), None);
        assert_eq!(pick("구명정 이탈 장치 점검 끝"), Some(3));
        assert_eq!(pick("oil change on generator 1 done"), Some(4));
    }
}
