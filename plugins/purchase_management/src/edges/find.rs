//! Numbers, days and words for quantities in a text of any of the seven languages.
use crate::dates;
use chrono::{Datelike, NaiveDate};

/// A number in millionths.
pub const MILLION: i128 = 1_000_000;

/// Whether the text writes decimals behind a comma, as in `1.234,50`.
pub fn comma_decimals(text: &str) -> bool {
    let chars: Vec<char> = text.chars().collect();
    let ends = |sign: char| {
        (1..chars.len()).filter(|i| {
            let digits = chars[i + 1..].iter().take_while(|c| c.is_ascii_digit()).count();
            let more = chars.get(i + 1 + digits).is_some_and(|c| matches!(c, '.' | ',') && chars.get(i + 2 + digits).is_some_and(char::is_ascii_digit));
            chars[*i] == sign && chars[i - 1].is_ascii_digit() && matches!(digits, 1 | 2) && !more
        }).count()
    };
    ends(',') > ends('.')
}

/// What digits with points and commas in them can mean, the likelier first.
fn meanings(token: &str, comma: bool) -> Vec<i128> {
    let value = |point: Option<usize>| -> Option<i128> {
        let (whole, rest) = point.map_or((token, ""), |p| (&token[..p], &token[p + 1..]));
        let whole: String = whole.chars().filter(char::is_ascii_digit).collect();
        if whole.len() > 18 || rest.len() > 6 {
            return None;
        }
        Some(whole.parse::<i128>().unwrap_or(0) * MILLION + format!("{rest:0<6}").parse::<i128>().ok()?)
    };
    let marks: Vec<(usize, char)> = token.char_indices().filter(|(_, c)| matches!(c, '.' | ',')).collect();
    let groups_of_three = token.split(['.', ',']).skip(1).all(|g| g.len() == 3);
    let Some((last, sign)) = marks.last().copied() else { return value(None).into_iter().collect() };
    if marks.iter().any(|(_, c)| *c != sign) {
        return value(Some(last)).into_iter().collect();
    }
    if marks.len() > 1 {
        return if groups_of_three { value(None).into_iter().collect() } else { vec![] };
    }
    if !groups_of_three || token.starts_with('0') || last > 3 {
        return value(Some(last)).into_iter().collect();
    }
    let decimals = (sign == ',') == comma;
    [if decimals { Some(last) } else { None }, if decimals { None } else { Some(last) }].into_iter().filter_map(value).collect()
}

/// Every number of a line with what it can mean and where it begins and ends.
pub fn numbers(line: &str, comma: bool) -> Vec<(Vec<i128>, usize, usize)> {
    let chars: Vec<(usize, char)> = line.char_indices().collect();
    let mut out = vec![];
    let mut i = 0;
    while i < chars.len() {
        if !chars[i].1.is_ascii_digit() {
            i += 1;
            continue;
        }
        let begin = i;
        let mut token = String::new();
        while i < chars.len() {
            let c = chars[i].1;
            let digits = chars[i + 1..].iter().take_while(|(_, c)| c.is_ascii_digit()).count();
            if c.is_ascii_digit() || (matches!(c, '.' | ',') && digits > 0) {
                token.push(c);
            } else if !(matches!(c, '\u{a0}' | '\u{202f}' | '\'') && digits == 3) {
                break;
            }
            i += 1;
        }
        let end = chars.get(i).map_or(line.len(), |c| c.0);
        let before = line[..chars[begin].0].trim_end_matches(['₩', '$', '€', '¥', '£', '￥', ' ']);
        // In `A-1201` and `12-30` the line belongs to a number of a paper or a day.
        let minus = before.ends_with(['-', '−']) && !before.trim_end_matches(['-', '−']).ends_with(char::is_alphanumeric);
        let negative = minus || before.ends_with(['△', '▲']) || (before.ends_with('(') && line[end..].starts_with(')') && token.contains(','));
        let all: Vec<i128> = meanings(&token, comma).into_iter().map(|n| if negative { -n } else { n }).collect();
        if !all.is_empty() {
            out.push((all, chars[begin].0, end));
        }
    }
    out
}

/// The likelier meaning of the first number.
pub fn first_number(text: &str, comma: bool) -> Option<i128> {
    numbers(text, comma).first().map(|n| n.0[0])
}

const COUNTS: &[(i128, &[&str])] = &[
    (500_000, &["반", "half", "medio", "media", "demi", "meio", "meia", "半"]),
    (1_000_000, &["한", "하나", "one", "一", "un", "una", "uno", "une", "um", "uma"]),
    (2_000_000, &["두", "둘", "two", "二", "两", "dos", "deux", "dois", "duas"]),
    (3_000_000, &["세", "셋", "three", "三", "tres", "trois", "três"]),
    (4_000_000, &["네", "넷", "four", "四", "cuatro", "quatre", "quatro"]),
    (5_000_000, &["다섯", "five", "五", "cinco", "cinq"]),
    (6_000_000, &["여섯", "six", "六", "seis"]),
    (7_000_000, &["일곱", "seven", "七", "siete", "sept", "sete"]),
    (8_000_000, &["여덟", "eight", "八", "ocho", "huit", "oito"]),
    (9_000_000, &["아홉", "nine", "九", "nueve", "neuf", "nove"]),
    (10_000_000, &["열", "ten", "十", "diez", "dix", "dez"]),
    (12_000_000, &["열두", "twelve", "dozen", "docena", "douzaine", "dúzia"]),
    (20_000_000, &["스무", "twenty", "veinte", "vingt", "vinte"]),
];
/// What is counted, right behind a word for a number in Korean, Japanese and Chinese.
const COUNTED: &[&str] = &["상자", "박스", "개", "봉", "병", "팩", "통", "장", "권", "롤", "세트", "묶음", "포대", "자루", "캔", "키로", "킬로", "箱", "個", "个", "本", "袋", "瓶", "枚", "套", "盒", "包", "つ", "缶"];

/// Numbers written as words, such as `두 상자`, with where the word begins and ends.
pub fn counted(line: &str) -> Vec<(i128, usize, usize)> {
    let mut out = vec![];
    for (from, word) in words(line) {
        let low = word.to_lowercase();
        for (n, names) in COUNTS {
            for name in *names {
                let rest = low.strip_prefix(name);
                let glued = !name.is_ascii() && rest.is_some_and(|r| COUNTED.iter().any(|c| r.starts_with(c)));
                if rest == Some("") || glued {
                    out.push((*n, from, from + name.len()));
                }
            }
        }
    }
    out
}

/// Runs of letters, with where each begins.
fn words(line: &str) -> Vec<(usize, &str)> {
    let mut out = vec![];
    let mut from = None;
    for (i, c) in line.char_indices().chain([(line.len(), ' ')]) {
        match (from, c.is_alphabetic()) {
            (None, true) => from = Some(i),
            (Some(f), false) => {
                out.push((f, &line[f..i]));
                from = None;
            }
            _ => {}
        }
    }
    out
}

/// Which year a day without one is in.
#[derive(Clone, Copy, PartialEq)]
pub enum Side {
    Past,
    Coming,
    Nearest,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Day {
    On(NaiveDate),
    /// Its day and month cannot be told apart.
    Unclear,
}

#[derive(Clone, PartialEq, Debug)]
enum Token {
    /// Its value and how many digits it has.
    Number(u32, usize),
    Word(String),
    Sign(char),
}

fn tokens(line: &str) -> Vec<Token> {
    let mut out: Vec<Token> = vec![];
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        if c.is_ascii_digit() {
            let mut digits = c.to_string();
            while let Some(d) = chars.next_if(char::is_ascii_digit) {
                digits.push(d);
            }
            out.push(Token::Number(digits.parse().unwrap_or(u32::MAX), digits.len()));
        } else if "년월일年月日号".contains(c) && matches!(out.last(), Some(Token::Number(..))) {
            out.push(Token::Sign(match c { '년' | '年' => 'y', '월' | '月' => 'm', _ => 'd' }));
        } else if c.is_alphabetic() {
            let mut word: String = c.to_lowercase().collect();
            while let Some(d) = chars.next_if(|d| d.is_alphabetic()) {
                word.extend(d.to_lowercase());
            }
            out.push(Token::Word(word));
        } else if !c.is_whitespace() {
            out.push(Token::Sign(c));
        } else if out.last() == Some(&Token::Sign('.')) {
            // `12. 28.` is a day and `12.28` may be a price.
            *out.last_mut().expect("just looked at") = Token::Sign('·');
        }
    }
    out
}

const MONTHS: [&[&str]; 12] = [
    &["january", "jan", "enero", "ene", "janvier", "janv", "janeiro"], &["february", "feb", "febrero", "février", "févr", "fevereiro", "fev"], &["march", "mar", "marzo", "mars", "março"],
    &["april", "apr", "abril", "abr", "avril", "avr"], &["may", "mayo", "mai", "maio"], &["june", "jun", "junio", "juin", "junho"], &["july", "jul", "julio", "juillet", "juil", "julho"],
    &["august", "aug", "agosto", "ago", "août"], &["september", "sep", "sept", "septiembre", "septembre", "setembro", "set"], &["october", "oct", "octubre", "octobre", "outubro", "out"],
    &["november", "nov", "noviembre", "novembre", "novembro"], &["december", "dec", "diciembre", "dic", "décembre", "déc", "dezembro", "dez"],
];

fn month_of(t: Option<&Token>) -> Option<u32> {
    let Some(Token::Word(w)) = t else { return None };
    MONTHS.iter().position(|names| names.contains(&w.as_str())).map(|n| n as u32 + 1)
}

/// A year of a paper, not any number of four digits.
fn is_year(n: u32, digits: usize) -> bool {
    digits == 4 && (1990..=2100).contains(&n)
}

fn in_year(month: u32, day: u32, today: NaiveDate, side: Side) -> Option<NaiveDate> {
    let of = |year: i32| NaiveDate::from_ymd_opt(year, month, day);
    let all: Vec<NaiveDate> = (-1..=1).filter_map(|n| of(today.year() + n)).collect();
    let far = |d: &&NaiveDate| (**d - today).num_days().abs();
    let fits = |d: &&NaiveDate| match side {
        Side::Past => **d <= today,
        Side::Coming => **d >= today,
        Side::Nearest => true,
    };
    all.iter().filter(fits).min_by_key(far).copied()
}

/// The days a line names. `east`: the text is Korean, Japanese or Chinese, where the month comes first.
pub fn days(line: &str, today: NaiveDate, side: Side, east: bool) -> Vec<Day> {
    use Token::{Number, Sign};
    let t = tokens(line);
    let mut out = vec![];
    let sure = |out: &mut Vec<Day>, d: Option<NaiveDate>| out.extend(d.map(Day::On));
    let mut i = 0;
    while i < t.len() {
        let at = |n: usize| t.get(i + n);
        let used = match (at(0), at(1), at(2), at(3), at(4)) {
            (Some(Number(y, 4)), Some(Sign('-' | '/' | '.' | '·' | 'y')), Some(Number(m, ..=2)), Some(Sign('-' | '/' | '.' | '·' | 'm')), Some(Number(d, ..=2))) if is_year(*y, 4) => {
                sure(&mut out, NaiveDate::from_ymd_opt(*y as i32, *m, *d));
                5
            }
            (Some(Number(all, 8)), ..) if is_year(all / 10_000, 4) => {
                sure(&mut out, NaiveDate::from_ymd_opt((all / 10_000) as i32, all / 100 % 100, all % 100));
                1
            }
            (Some(Number(m, ..=2)), Some(Sign('m')), Some(Number(d, ..=2)), ..) => {
                sure(&mut out, in_year(*m, *d, today, side));
                3
            }
            (Some(Number(a, ..=2)), Some(Sign(s1 @ ('-' | '/' | '.'))), Some(Number(b, ..=2)), Some(Sign(s2)), Some(Number(y, digits))) if s1 == s2 && (is_year(*y, *digits) || *digits == 2) => {
                let year = if *digits == 2 { 2000 + *y as i32 } else { *y as i32 };
                if *digits == 2 && east {
                    sure(&mut out, NaiveDate::from_ymd_opt(2000 + *a as i32, *b, *y));
                } else if *s1 == '.' || *a > 12 || a == b {
                    sure(&mut out, NaiveDate::from_ymd_opt(year, *b, *a));
                } else if *b > 12 {
                    sure(&mut out, NaiveDate::from_ymd_opt(year, *a, *b));
                } else {
                    out.push(Day::Unclear);
                }
                5
            }
            (Some(Number(a, ..=2)), Some(Sign(sign @ ('/' | '·'))), Some(Number(b, ..=2)), next, _) if (*a > 0 && *b > 0) && (*sign == '/' || (east && matches!(next, Some(Sign('.' | '·'))))) => {
                if east || *b > 12 {
                    sure(&mut out, in_year(*a, *b, today, side));
                } else if *a > 12 || a == b {
                    sure(&mut out, in_year(*b, *a, today, side));
                } else {
                    out.push(Day::Unclear);
                }
                3
            }
            _ => {
                // `January 4, 2027`, `4 de enero de 2027`, `1er janvier`.
                let skip = |mut n: usize| {
                    while matches!(t.get(n), Some(Sign('.' | '·' | ','))) || matches!(t.get(n), Some(Token::Word(w)) if ["de", "of", "er", "st", "nd", "rd", "th", "the"].contains(&w.as_str())) {
                        n += 1;
                    }
                    n
                };
                let year = |n: usize| match t.get(skip(n)) {
                    Some(Number(y, digits)) if is_year(*y, *digits) => Some((*y as i32, skip(n) + 1)),
                    _ => None,
                };
                let found = if let Some(m) = month_of(at(0)) {
                    match t.get(skip(i + 1)) {
                        Some(Number(d, ..=2)) => Some((m, *d, skip(i + 1) + 1)),
                        _ => None,
                    }
                } else if let Some(Number(d, ..=2)) = at(0) {
                    month_of(t.get(skip(i + 1))).map(|m| (m, *d, skip(i + 1) + 1))
                } else {
                    None
                };
                match found {
                    Some((m, d, next)) => {
                        let (day, next) = year(next).map_or_else(|| (in_year(m, d, today, side), next), |(y, next)| (NaiveDate::from_ymd_opt(y, m, d), next));
                        sure(&mut out, day);
                        next - i
                    }
                    None => 1,
                }
            }
        };
        i += used.max(1);
    }
    out.extend(relative(&line.to_lowercase(), today).map(Day::On));
    out
}

const WEEKDAYS: [&[&str]; 7] = [
    &["월요일", "월욜", "monday", "月曜", "周一", "星期一", "礼拜一", "lunes", "lundi", "segunda-feira", "segunda"], &["화요일", "화욜", "tuesday", "火曜", "周二", "星期二", "礼拜二", "martes", "mardi", "terça"],
    &["수요일", "수욜", "wednesday", "水曜", "周三", "星期三", "礼拜三", "miércoles", "mercredi", "quarta"], &["목요일", "목욜", "thursday", "木曜", "周四", "星期四", "礼拜四", "jueves", "jeudi", "quinta"],
    &["금요일", "금욜", "friday", "金曜", "周五", "星期五", "礼拜五", "viernes", "vendredi", "sexta"], &["토요일", "토욜", "saturday", "土曜", "周六", "星期六", "礼拜六", "sábado", "samedi"],
    &["일요일", "일욜", "sunday", "日曜", "周日", "星期日", "星期天", "礼拜天", "domingo", "dimanche"],
];
const NEXT_WEEK: &[&str] = &["다음 주", "다음주", "담주", "내주", "next", "来週", "翌週", "下周", "下星期", "下礼拜", "próxim", "que viene", "que vem", "prochain"];
const THIS_WEEK: &[&str] = &["이번 주", "이번주", "금주", "this", "今週", "这周", "本周", "este ", "esta ", "ce ", "cette "];
/// The longer words first: one may hold another.
const NEAR: &[(i64, &[&str])] = &[
    (2, &["모레", "day after tomorrow", "明後日", "あさって", "后天", "pasado mañana", "après-demain", "depois de amanhã"]),
    (1, &["내일", "tomorrow", "明日", "明天", "mañana", "demain", "amanhã"]),
    (0, &["오늘", "금일", "today", "今日", "本日", "今天", "hoy", "aujourd'hui", "aujourd’hui", "hoje"]),
    (-1, &["어제", "yesterday", "昨日", "昨天", "ayer", "hier", "ontem"]),
];
const MONTH_END: &[&str] = &["월말", "이달 말", "이번 달 말", "end of the month", "end of this month", "month end", "月末", "月底", "fin de mes", "fin du mois", "fim do mês"];

/// `다음 주 금요일`: the Friday of the week that begins next Monday.
fn relative(line: &str, today: NaiveDate) -> Option<NaiveDate> {
    let has = |all: &[&str]| all.iter().any(|w| line.contains(w));
    let monday = dates::plus(today, -i64::from(today.weekday().num_days_from_monday()));
    if let Some(n) = WEEKDAYS.iter().position(|names| has(names)) {
        let day = dates::plus(monday, n as i64);
        return Some(if has(NEXT_WEEK) { dates::plus(day, 7) } else if has(THIS_WEEK) || day >= today { day } else { dates::plus(day, 7) });
    }
    if has(MONTH_END) {
        return Some(dates::last_of(today));
    }
    NEAR.iter().find(|(_, names)| has(names)).map(|(n, _)| dates::plus(today, *n))
}

pub fn is_east(text: &str) -> bool {
    text.chars().any(|c| matches!(c as u32, 0x3041..=0x30FF | 0x4E00..=0x9FFF | 0xAC00..=0xD7A3))
}

/// Letters and digits alone, small: how names and codes are compared.
pub fn bare(text: &str) -> String {
    super::fonts::tidy(text).chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn n(line: &str) -> Vec<i128> {
        let comma = comma_decimals(line);
        numbers(line, comma).iter().map(|n| n.0[0]).collect()
    }

    fn d(line: &str, side: Side) -> Vec<String> {
        days(line, dates::parse("2026-12-31").unwrap(), side, is_east(line)).iter().map(|d| match d { Day::On(d) => dates::text(*d), Day::Unclear => "?".into() }).collect()
    }

    #[test]
    fn numbers_mean_what_the_text_means() {
        assert_eq!(n("₩1,254,000 3.5kg 0.125"), [1_254_000 * MILLION, 3_500_000, 125_000]);
        assert_eq!(n("1.234,50 € · 12,5"), [1_234_500_000, 12_500_000]);
        assert_eq!(n("-300 △500 (1,200) A-1201 (3)"), [-300 * MILLION, -500 * MILLION, -1_200 * MILLION, 1_201 * MILLION, 3 * MILLION]);
        assert_eq!(n("1\u{a0}000,50"), [1_000_500_000]);
        assert_eq!(numbers("1,720", false)[0].0, [1_720 * MILLION, 1_720_000]);
    }

    #[test]
    fn words_for_quantities_count() {
        let c = |t: &str| counted(t).iter().map(|c| c.0 / MILLION).collect::<Vec<_>>();
        assert_eq!([c("컵 두 상자"), c("우유 세상자"), c("two boxes"), c("세제 하나"), c("뚜껑 두꺼운 것")], [vec![2], vec![3], vec![2], vec![1], vec![]]);
    }

    #[test]
    fn days_are_read_in_every_language() {
        for t in ["2027-01-04", "2027.1.4", "2027년 1월 4일까지", "2027年1月4日", "January 4, 2027", "4 de enero de 2027", "4 janvier 2027", "4 de janeiro de 2027", "20270104", "2027. 1. 4."] {
            assert_eq!(d(t, Side::Coming), ["2027-01-04"], "{t}");
        }
        assert_eq!(d("03/04/2027", Side::Coming), ["?"]);
        assert_eq!([d("25/12/2026", Side::Past), d("12/25/2026", Side::Past), d("26.12.25 발행", Side::Past)], [["2026-12-25"], ["2026-12-25"], ["2026-12-25"]]);
        assert_eq!(d("unit price 3.5, 12.28", Side::Coming), Vec::<String>::new());
    }

    #[test]
    fn a_day_without_a_year_is_on_the_side_it_is_asked_for() {
        assert_eq!([d("1월 4일", Side::Coming), d("1월 4일", Side::Past), d("12/28", Side::Nearest)], [["2027-01-04"], ["2026-01-04"], ["2026-12-28"]]);
        assert_eq!([d("12월 30일 도착", Side::Nearest), d("1/4 出荷", Side::Nearest)], [["2026-12-30"], ["2027-01-04"]]);
    }

    #[test]
    fn next_friday_is_in_the_week_that_begins_next_monday() {
        // 2026-12-31 is a Thursday.
        for t in ["다음 주 금요일까지", "next Friday", "来週の金曜", "下周五", "el próximo viernes", "vendredi prochain", "próxima sexta"] {
            assert_eq!(d(t, Side::Coming), ["2027-01-08"], "{t}");
        }
        assert_eq!([d("금요일", Side::Coming), d("월요일에", Side::Coming), d("내일", Side::Coming), d("모레", Side::Coming), d("월말", Side::Coming)], [["2027-01-01"], ["2027-01-04"], ["2027-01-01"], ["2027-01-02"], ["2026-12-31"]]);
    }
}
