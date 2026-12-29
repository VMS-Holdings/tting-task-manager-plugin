//! Days that a text names, in the seven languages. A text comes as `plain` makes it, letter by letter.
use crate::amount;
use crate::day::{Ctx, shift, weekday};
use chrono::{Datelike, NaiveDate};

/// Lower case, with full-width digits and marks as plain ones. Every letter keeps its place.
pub fn plain(text: &str) -> Vec<char> {
    let one = |c: char| match c {
        '０'..='９' | '：' | '．' | '，' | '／' | '％' | '－' => char::from_u32(c as u32 - 0xFEE0).unwrap_or(c),
        '’' | '‘' => '\'',
        _ => {
            let mut low = c.to_lowercase();
            low.next().filter(|_| low.next().is_none()).unwrap_or(c)
        }
    };
    text.chars().map(one).collect()
}

/// A Latin letter or a digit goes on with the word next to it. The other scripts put endings right behind a word.
pub fn joins(c: char) -> bool {
    c.is_ascii_digit() || (c.is_alphabetic() && u32::from(c) < 0x250)
}

pub fn starts(text: &[char], at: usize, word: &str) -> bool {
    text.get(at..).is_some_and(|t| word.chars().eq(t.iter().take(word.chars().count()).copied()))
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
pub fn longest<T: Copy>(text: &[char], at: usize, words: &[(T, &[&str])]) -> Option<(T, usize)> {
    words.iter().flat_map(|(is, all)| all.iter().map(move |w| (*is, w))).filter_map(|(is, w)| Some((is, word_at(text, at, w)?))).max_by_key(|x| x.1)
}

/// The first of `words` in the text.
pub fn any_word(text: &[char], words: &[&str]) -> Option<usize> {
    (0..text.len()).find(|at| words.iter().any(|w| word_at(text, *at, w).is_some()))
}

pub fn skip_spaces(text: &[char], at: usize) -> usize {
    at + text.get(at..).map_or(0, |t| t.iter().take_while(|c| c.is_whitespace()).count())
}

/// Days that stand at one place of the text.
#[derive(Clone, Debug, PartialEq)]
pub struct Named {
    pub at: usize,
    pub end: usize,
    /// Empty: it names a day in a way that is not read here.
    pub days: Vec<NaiveDate>,
    /// "A while ago", which can be before midnight.
    pub loose: bool,
}

#[derive(Clone, PartialEq, Debug)]
enum Tok {
    On(NaiveDate),
    /// Days before today.
    Ago(i64),
    Loose,
    Weekday(u8),
    MonthDay(u32),
    /// Weeks from this one.
    Week(i64),
    WholeWeek,
    Every,
    /// "Last", beside a weekday.
    Last,
    Many(Vec<NaiveDate>),
    Unread,
}

const DAYS: [(i64, &[&str]); 7] = [
    (0, &["오늘", "방금", "지금", "今日", "きょう", "たった今", "今朝", "今夜", "今晩", "今天", "今早", "今晚", "刚刚", "today", "tonight", "just now", "this morning", "this afternoon", "this evening", "hoy", "esta mañana", "esta tarde", "esta noche", "ahora mismo", "aujourd'hui", "ce matin", "cet après-midi", "ce soir", "à l'instant", "hoje", "esta manhã", "esta noite", "agora mesmo"]),
    (1, &["어제", "어저께", "어젯밤", "엊저녁", "昨日", "きのう", "昨夜", "昨晩", "ゆうべ", "昨天", "昨晚", "yesterday", "last night", "ayer", "anoche", "hier", "ontem"]),
    (2, &["그저께", "그제", "엊그제", "엊그저께", "이틀 전", "一昨日", "おととい", "前天", "the day before yesterday", "day before yesterday", "anteayer", "antes de ayer", "antier", "avant-hier", "anteontem"]),
    (3, &["그끄저께", "사흘 전", "さきおととい", "大前天"]),
    (4, &["나흘 전"]),
    (7, &["일주일 전"]),
    (-1, &["내일", "明日", "あした", "明天", "tomorrow", "mañana", "demain", "amanhã"]),
];
const AFTER_TOMORROW: [&str; 10] = ["모레", "내일모레", "明後日", "あさって", "后天", "day after tomorrow", "the day after tomorrow", "pasado mañana", "après-demain", "depois de amanhã"];
const LOOSE: [&str; 13] = ["아까", "좀 전에", "さっき", "先ほど", "刚才", "earlier", "a while ago", "hace un rato", "hace rato", "tout à l'heure", "plus tôt", "mais cedo", "agora há pouco"];
/// "In the morning", not tomorrow.
const MORNINGS: [&str; 3] = ["la mañana", "de mañana", "por la mañana"];

const WEEKS: [(i64, &[&str]); 4] = [
    (0, &["이번 주", "이번주", "금주", "今週", "这周", "這週", "本周", "这星期", "这个星期", "这礼拜", "this week", "esta semana", "cette semaine", "nesta semana", "desta semana", "essa semana"]),
    (-1, &["지난주", "지난 주", "저번 주", "저번주", "先週", "上周", "上週", "上星期", "上个星期", "上礼拜", "last week", "la semana pasada", "semana pasada", "la semaine dernière", "semaine dernière", "a semana passada", "semana passada", "na semana passada"]),
    (-2, &["지지난주", "지지난 주", "저저번주", "저저번 주", "先々週", "先先週", "上上周", "上上星期", "the week before last", "week before last"]),
    (1, &["다음 주", "다음주", "来週", "下周", "下星期", "next week", "la semana que viene", "próxima semana", "la semaine prochaine", "semana que vem"]),
];
const WHOLE_WEEK: [&str; 11] = ["이번 주 내내", "이번주 내내", "今週ずっと", "整周", "一整周", "这一周", "all week", "toda la semana", "toute la semaine", "a semana toda", "a semana inteira"];
const EVERY: [&str; 16] = ["매일", "날마다", "하루도 빠짐없이", "내내", "毎日", "ずっと", "每天", "天天", "every day", "everyday", "daily", "todos los días", "cada día", "tous les jours", "chaque jour", "todos os dias"];
const LAST: [&str; 7] = ["지난", "저번", "last", "pasado", "dernier", "passado", "passada"];
const UNREAD: [&str; 19] = ["주말", "지난달", "저번 달", "작년", "週末", "先月", "去年", "周末", "上个月", "weekend", "last month", "last year", "fin de semana", "mes pasado", "week-end", "mois dernier", "fim de semana", "mês passado", "todo dia"];

const WEEKDAYS: [(u8, &[&str]); 7] = [
    (0, &["월요일", "월욜", "月曜日", "月曜", "周一", "星期一", "礼拜一", "monday", "mon", "lunes", "lundi", "segunda-feira"]),
    (1, &["화요일", "화욜", "火曜日", "火曜", "周二", "星期二", "礼拜二", "tuesday", "tue", "tues", "martes", "mardi", "terça-feira"]),
    (2, &["수요일", "수욜", "水曜日", "水曜", "周三", "星期三", "礼拜三", "wednesday", "wed", "miércoles", "mercredi", "quarta-feira"]),
    (3, &["목요일", "목욜", "木曜日", "木曜", "周四", "星期四", "礼拜四", "thursday", "thu", "thurs", "jueves", "jeudi", "quinta-feira"]),
    (4, &["금요일", "금욜", "金曜日", "金曜", "周五", "星期五", "礼拜五", "friday", "fri", "viernes", "vendredi", "sexta-feira"]),
    (5, &["토요일", "토욜", "土曜日", "土曜", "周六", "星期六", "礼拜六", "saturday", "sábado", "samedi"]),
    (6, &["일요일", "일욜", "日曜日", "日曜", "周日", "周天", "星期日", "星期天", "礼拜天", "sunday", "domingo", "dimanche"]),
];
/// Also "second" and "fourth" elsewhere.
const PT_WEEKDAYS: [(u8, &[&str]); 5] = [(0, &["segunda"]), (1, &["terça"]), (2, &["quarta"]), (3, &["quinta"]), (4, &["sexta"])];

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
            to = skip_spaces(text, to);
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
            Any(words) => to += words.iter().filter(|w| starts(text, to, w)).map(|w| w.chars().count()).max()?,
        }
    }
    Some((found, to))
}

/// The latest such day that is not after `upto`. Eight years hold a 29 February in every century.
fn month_day(upto: NaiveDate, month: u32, day: u32) -> Option<NaiveDate> {
    (0..=8).filter_map(|n| NaiveDate::from_ymd_opt(upto.year() - n, month, day)).find(|d| *d <= upto)
}

/// The latest day with that number that is not after `upto`. Months without it are passed over.
fn day_of_month(upto: NaiveDate, day: u32) -> Option<NaiveDate> {
    (0..62).map(|n| shift(upto, -n)).find(|d| d.day() == day)
}

/// The latest such weekday that is not after `upto`.
fn last_weekday(upto: NaiveDate, n: u8) -> NaiveDate {
    shift(upto, -(i64::from(weekday(upto)) - i64::from(n)).rem_euclid(7))
}

const DAY: Is = Any(&["일", "日", "号", "號"]);
const NOT_A_DATE: [&str; 17] = ["동안", "간", "째", "차", "마다", "연속", "치", "만에", "내내", "間", "目", "ごと", "連続", "分", "day", "time", "page"];

/// `3일 전`, `hace dos días`, `a week ago`.
fn ago(text: &[char], at: usize, lang: &str) -> Option<(Tok, usize)> {
    const SIZES: [(i64, &[&str]); 2] = [
        (1, &["일", "日", "天", "day", "days", "día", "días", "dia", "dias", "jour", "jours"]),
        (7, &["주", "주일", "週間", "周", "星期", "个星期", "week", "weeks", "semana", "semanas", "semaine", "semaines"]),
    ];
    let before = longest(text, at, &[((), &["hace", "il y a", "há"])]).map(|(_, n)| skip_spaces(text, at + n));
    let number = amount::number(text, before.unwrap_or(at), lang)?;
    let n = number.value.filter(|n| n.fract() == 0.0 && (0.0..4000.0).contains(n))? as i64;
    let unit = skip_spaces(text, number.end);
    let sizes = SIZES.iter().flat_map(|(size, words)| words.iter().map(move |w| (*size, *w)));
    let (size, len) = sizes.filter(|(_, w)| starts(text, unit, w)).map(|(size, w)| (size, w.chars().count())).max_by_key(|x| x.1)?;
    let end = unit + len;
    if text.get(end).is_some_and(|c| joins(*c) && joins(text[end - 1])) {
        return None;
    }
    let back = skip_spaces(text, end);
    let behind = ["전", "前", "之前", "以前", "ago", "atrás"].iter().filter(|w| starts(text, back, w)).map(|w| w.chars().count()).max();
    let end = if before.is_some() { end } else { back + behind? };
    Some((Tok::Ago(n * size), end))
}

/// A day written with numbers.
fn numbered(text: &[char], at: usize, today: NaiveDate, lang: &str) -> Option<(Tok, usize)> {
    const DASH: Is = Any(&["-", "/", "."]);
    let on = |day: Option<NaiveDate>| day.map_or(Tok::Unread, Tok::On);
    // 12/5 is 5 December in English and in Asia, and 12 May in most of Europe and South America.
    let month_first = |a: u32, b: u32| match lang {
        _ if a > 12 => (b, a),
        "es" | "fr" | "pt-BR" if b <= 12 => (b, a),
        _ => (a, b),
    };
    for pattern in [&[Number, DASH, Number, DASH, Number][..], &[Number, Any(&["년", "年"]), Number, Any(&["월", "月"]), Number, DAY]] {
        if let Some((n, end)) = reads(text, at, pattern) {
            let (month, day) = month_first(n[0], n[1]);
            return Some((on(if n[0] >= 1000 { NaiveDate::from_ymd_opt(n[0] as i32, n[1], n[2]) } else { NaiveDate::from_ymd_opt(n[2] as i32, month, day).filter(|_| n[2] >= 1000) }), end));
        }
    }
    if let Some((n, end)) = reads(text, at, &[Number, Any(&["월", "月"]), Number, DAY]) {
        return Some((on(month_day(today, n[0], n[1])), end));
    }
    if let Some((n, end)) = reads(text, at, &[Number, Any(&["de ", "º de ", "er ", "th ", "st ", "nd ", "rd ", "th of ", "st of ", "nd of ", "rd of ", ""]), Month]) {
        return Some((on(month_day(today, n[1], n[0])), end));
    }
    if let Some((n, end)) = reads(text, at, &[Month, Number]) {
        // "May 7:00" and "may 5 pages" have no day.
        let end = end + ["st", "nd", "rd", "th"].iter().find(|w| starts(text, end, w)).map_or(0, |_| 2);
        return (text.get(end) != Some(&':') && !amount::has_unit(text, end)).then(|| (on(month_day(today, n[0], n[1])), end));
    }
    if let Some((n, end)) = reads(text, at, &[Number, Any(&["/"]), Number]) {
        // "1/2 cup" is a half.
        if n[0] < n[1] && n[1] < 10 && amount::has_unit(text, end) {
            return None;
        }
        let (month, day) = month_first(n[0], n[1]);
        return Some((on(month_day(today, month, day)), end));
    }
    let alone = |n: u32, end: usize| {
        let next = skip_spaces(text, end);
        let free = (1..=31).contains(&n) && !NOT_A_DATE.iter().any(|w| starts(text, next, w));
        free.then_some((Tok::MonthDay(n), end))
    };
    if let Some((n, end)) = reads(text, at, &[Number, DAY]) {
        return alone(n[0], end);
    }
    let before: &[&str] = match lang {
        "en" => &["the"],
        "es" => &["el", "el día", "día"],
        "fr" => &["le"],
        "pt-BR" => &["dia"],
        _ => return None,
    };
    let (_, n) = longest(text, at, &[((), before)])?;
    let from = skip_spaces(text, at + n);
    let (n, mut end) = reads(text, from, &[Number])?;
    if lang == "en" {
        end = reads(text, from, &[Number, Any(&["st", "nd", "rd", "th"])])?.1;
    }
    let open = text.get(end).is_none_or(|c| !joins(*c) && !":/%.,".contains(*c) || (".,".contains(*c) && !text.get(end + 1).is_some_and(char::is_ascii_digit)));
    let more = reads(text, from, &[Number, Any(&["de ", ""]), Month]).is_some() || amount::has_unit(text, end);
    if open && !more { alone(n[0], end) } else { None }
}

fn token(text: &[char], at: usize, today: NaiveDate, lang: &str) -> Option<(Tok, usize)> {
    if at > 0 && joins(text[at]) && (joins(text[at - 1]) || (text[at].is_ascii_digit() && matches!(text[at - 1], '.' | ':' | '/' | '-'))) {
        return None;
    }
    let pt: &[(u8, &[&str])] = if lang == "pt-BR" { &PT_WEEKDAYS } else { &[] };
    let word = |tok: Tok, words: &[&str]| longest(text, at, &[((), words)]).map(|(_, n)| (tok, n));
    let named = [
        longest(text, at, &DAYS).map(|(n, len)| (Tok::Ago(n), len)),
        longest(text, at, &WEEKS).map(|(n, len)| (Tok::Week(n), len)),
        longest(text, at, &WEEKDAYS).or_else(|| longest(text, at, pt)).map(|(n, len)| (Tok::Weekday(n), len)),
        word(Tok::Ago(-2), &AFTER_TOMORROW),
        word(Tok::Loose, &LOOSE),
        word(Tok::WholeWeek, &WHOLE_WEEK),
        word(Tok::Every, &EVERY),
        word(Tok::Unread, &UNREAD),
        word(Tok::Last, &LAST),
    ];
    let named = named.into_iter().flatten().max_by_key(|x| x.1).map(|(tok, n)| (tok, at + n));
    named.or_else(|| ago(text, at, lang)).or_else(|| numbered(text, at, today, lang))
}

struct Piece {
    at: usize,
    end: usize,
    is: Tok,
}

/// The words between two parts of one day, such as "last week" and "Monday".
const GLUE: [&str; 16] = ["", "에", "에는", "의", "の", "は", "に", "的", "of", "on", "de", "de la", "da", "do", "el", "le"];
const TO: [&str; 30] = [
    "부터", "에서", "~", "～", "〜", "-", "–", "—", "から", "到", "至", "to", "through", "thru", "until", "till", "a", "al", "hasta", "hasta el", "à", "au", "jusqu'à", "jusqu'au", "ao", "até", "até a", "até o", "to the", "through the",
];
const AND: [&str; 12] = ["와", "과", "이랑", "랑", "하고", "と", "和", "and", "y", "et", "e", "&"];

fn one(tok: &Tok, today: NaiveDate) -> Option<NaiveDate> {
    match tok {
        Tok::On(day) => Some(*day),
        Tok::Ago(n) => Some(shift(today, -n)),
        Tok::Loose => Some(today),
        Tok::Weekday(n) => Some(last_weekday(today, *n)),
        Tok::MonthDay(n) => day_of_month(today, *n),
        _ => None,
    }
}

/// Every day from `from` to `to`, none after today unless all of them are.
fn stretch(from: NaiveDate, to: NaiveDate, today: NaiveDate) -> Tok {
    let days: Vec<_> = (0..=31).map(|n| shift(from, n)).take_while(|d| *d <= to.min(today)).collect();
    if days.is_empty() && from <= to { Tok::On(from) } else if days.is_empty() { Tok::Unread } else { Tok::Many(days) }
}

/// What two parts side by side mean.
fn beside(a: &Tok, b: &Tok, ctx: &Ctx) -> Tok {
    let (today, week) = (ctx.today(), |n: i64| shift(ctx.week_of(ctx.today()), 7 * n));
    match (a, b) {
        (Tok::Week(w), Tok::Every) | (Tok::Every, Tok::Week(w)) => stretch(week(*w), shift(week(*w), 6), today),
        (Tok::Week(w), Tok::Weekday(n)) | (Tok::Weekday(n), Tok::Week(w)) => Tok::On(last_weekday(shift(week(*w), 6), *n)),
        (Tok::Last, Tok::Weekday(n)) | (Tok::Weekday(n), Tok::Last) => Tok::On(last_weekday(shift(today, -1), *n)),
        (Tok::Week(_) | Tok::Last | Tok::Every, other) | (other, Tok::Week(_) | Tok::Last | Tok::Every) => other.clone(),
        (Tok::Weekday(n), other) | (other, Tok::Weekday(n)) if one(other, today).is_some_and(|d| weekday(d) == *n) => other.clone(),
        _ => match (one(a, today), one(b, today)) {
            (Some(x), Some(y)) if x == y => Tok::On(x),
            _ => Tok::Unread,
        },
    }
}

/// From one day to another. A weekday or a number of a month is the one nearest to the other end.
fn from_to(a: &Tok, b: &Tok, today: NaiveDate) -> Option<Tok> {
    if *b == Tok::Every {
        return Some(stretch(one(a, today)?, today, today));
    }
    let fixed = matches!(a, Tok::On(_) | Tok::Ago(_)).then(|| one(a, today)).flatten();
    let next = |fits: &dyn Fn(NaiveDate) -> bool| fixed.and_then(|from| (0..62).map(|n| shift(from, n)).find(|d| fits(*d)));
    let to = match b {
        Tok::Weekday(n) if fixed.is_some() => next(&|d| weekday(d) == *n)?,
        Tok::MonthDay(n) if fixed.is_some() => next(&|d| d.day() == *n)?,
        _ => one(b, today)?,
    };
    let from = match a {
        Tok::Weekday(n) => last_weekday(to, *n),
        Tok::MonthDay(n) => day_of_month(to, *n)?,
        _ => one(a, today)?,
    };
    Some(stretch(from, to, today))
}

/// The days that a text names, in its order.
pub fn days(text: &[char], ctx: &Ctx) -> Vec<Named> {
    let today = ctx.today();
    let between = |a: usize, b: usize| text[a..b].iter().collect::<String>().trim().to_string();
    let (mut parts, mut at): (Vec<Piece>, usize) = (vec![], 0);
    while at < text.len() {
        if let Some(n) = MORNINGS.iter().find_map(|w| word_at(text, at, w)) {
            at += n;
            continue;
        }
        let Some((is, mut end)) = token(text, at, today, &ctx.lang) else {
            at += 1;
            continue;
        };
        if matches!(is, Tok::Week(_)) {
            // `上周一` is `上周` and `周一`.
            end = (at + 1..end).find(|i| longest(text, *i, &WEEKDAYS).is_some_and(|(_, n)| i + n > end)).unwrap_or(end);
        }
        match parts.last_mut().filter(|p| GLUE.contains(&between(p.end, at).as_str())) {
            Some(p) => (p.end, p.is) = (end, beside(&p.is, &is, ctx)),
            None => parts.push(Piece { at, end, is }),
        }
        at = end;
    }
    let mut out: Vec<Piece> = vec![];
    for p in parts {
        if let Some(last) = out.last_mut() {
            let words = between(last.end, p.at);
            let joined = if TO.contains(&words.as_str()) {
                from_to(&last.is, &p.is, today)
            } else if AND.contains(&words.as_str()) {
                one(&last.is, today).zip(one(&p.is, today)).filter(|(a, b)| a != b).map(|(a, b)| Tok::Many(vec![a, b]))
            } else {
                None
            };
            if let Some(is) = joined {
                (last.end, last.is) = (p.end, is);
                continue;
            }
        }
        out.push(p);
    }
    // "Every day" says nothing more beside a day or a stretch of days.
    let told = out.iter().any(|p| !matches!(p.is, Tok::Every | Tok::Last));
    let kept = out.into_iter().filter(|p| p.is != Tok::Last && !(told && p.is == Tok::Every));
    kept.map(|p| {
        let days = match &p.is {
            Tok::Many(days) => days.clone(),
            Tok::WholeWeek => (0..7).map(|n| shift(ctx.week_of(today), n)).filter(|d| *d <= today).collect(),
            is => one(is, today).into_iter().collect(),
        };
        Named { at: p.at, end: p.end, days, loose: p.is == Tok::Loose }
    })
    .collect()
}
