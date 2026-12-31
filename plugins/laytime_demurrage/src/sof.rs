//! Reads a statement of facts by rules: one line, one event. Answers of the model are held against the same reading.
use crate::num::{DAY, at_text, day_of, day_text};
use chrono::Datelike;
use plugin_kit::serde_json::{Value, json};

// ---------- words, in seven languages, without accents

/// The end of a stoppage names the stoppage too, so these come first.
const RESUMED: &[&str] = &[
    "resum", "rain stopped", "rain ceased", "rain ended", "재개", "그침", "그쳤", "再開", "雨停", "恢复", "复工", "雨上", "reanud", "reprise", "repris", "retom", "reinici",
];
const STOP: &[&str] = &[
    "rain", "strike", "breakdown", "break down", "broke down", "stopp", "stop", "suspen", "storm", "swell", "weather", "wind", "snow", "fog", "typhoon", "shutdown", "shut down", "out of order", "repair",
    "power failure", "no work", "not work", "강우", "우천", "호우", "고장", "파업", "중단", "정지", "태풍", "강풍", "악천후", "안개", "수리", "정전", "雨", "故障", "スト", "中断", "停止", "荒天", "強風", "台風",
    "修理", "罢工", "停工", "暂停", "台风", "大风", "维修", "lluvia", "huelga", "averia", "paro", "parad", "interrup", "tormenta", "viento", "mal tiempo", "pluie", "greve", "panne", "arret", "orage",
    "tempete", "vent", "intemper", "chuva", "avaria", "quebra", "paralis", "tempestad", "temporal",
];
const DELAY: &[&str] = &[
    "delay", "wait", "await", "대기", "지연", "待機", "待ち", "遅延", "遅れ", "等待", "等候", "延误", "延迟", "espera", "retras", "demora", "attente", "attend", "retard", "aguard", "atras",
];
const WORK: &[&str] = &[
    "load", "discharg", "unload", "cargo oper", "cargo work", "적하", "양하", "하역", "선적", "작업", "荷役", "積荷", "揚荷", "積込", "荷揚", "装货", "卸货", "装卸", "作业", "carga", "cargando", "descarg",
    "chargement", "dechargement", "carreg", "descarreg", "operac",
];
const NOR: &[&str] = &["nor", "notice of readiness", "n.o.r", "하역준비", "荷役準備", "装卸准备", "alistamiento", "avis de pret", "prontidao"];
const ACCEPTED: &[&str] = &["accept", "접수", "수락", "受理", "受諾", "接受", "acept", "aceit"];
const ARRIVED: &[&str] = &["arriv", "end of sea passage", "eosp", "도착", "입항", "到着", "入港", "到港", "抵达", "抵港", "llegad", "arrib", "chegad"];
const LAYTIME: &[&str] = &["laytime", "lay time", "정박시간", "정박 시간", "정박기간", "停泊時間", "碇泊時間", "碇泊期間", "装卸时间", "plancha", "estadia", "staries", "planche"];
const BEGINS: &[&str] = &["commenc", "start", "beg", "시작", "개시", "開始", "开始", "起算", "inici", "comienz", "comenz", "debut", "comec"];
const ENDS: &[&str] = &["end", "complet", "ceas", "stop", "expir", "finish", "끝", "종료", "완료", "終了", "完了", "结束", "终止", "完成", "fin", "termin", "encerr", "conclu", "acab"];
const LOAD_PORT: &[&str] = &["load port", "loading port", "loadport", "port of loading", "적하항", "선적항", "積港", "積地", "装货港", "装港", "puerto de carga", "port de chargement", "porto de carga", "porto de carregamento"];
const DIS_PORT: &[&str] = &["discharge port", "discharging port", "disport", "port of discharge", "양하항", "하역항", "揚港", "揚地", "卸货港", "卸港", "puerto de descarga", "port de dechargement", "porto de descarga"];
const PORT: &[&str] = &["port", "항구", "港", "港口", "puerto", "porto"];
const MONTHS: [&[&str]; 12] = [
    &["jan", "ene"],
    &["feb", "fev"],
    &["mar"],
    &["apr", "abr", "avr"],
    &["may", "mai"],
    &["jun", "juin"],
    &["jul", "juil"],
    &["aug", "ago", "aou"],
    &["sep", "set"],
    &["oct", "out"],
    &["nov"],
    &["dec", "dic", "dez"],
];
const MONTH_REST: &[&str] = &[
    "", "uary", "ruary", "ch", "il", "e", "y", "ust", "t", "tember", "ober", "ember", "ero", "rero", "zo", "yo", "io", "osto", "tiembre", "iembre", "ubre", "vier", "rier", "s", "let", "tembre", "obre", "embre", "eiro",
    "ereiro", "co", "ho", "embro", "ubro", "tembro", "o", "ril", "n",
];
const HOURS: &[&str] = &["hour", "hours", "hr", "hrs", "hora", "horas", "heure", "heures", "시간", "時間", "小时", "小時", "个小时"];
const MINUTES: &[&str] = &["minute", "minutes", "min", "mins", "minuto", "minutos", "분", "分", "分钟", "分間"];
const UNITS: &[&str] = &["mt", "mts", "t", "ton", "tons", "tonnes", "tonnage", "톤", "トン", "吨", "cbm", "m3", "kg", "pct", "bbl", "usd"];
const AFTER_TIME: &[&str] = &["hrs", "hr", "h", "hs", "lt", "uhr", "부터", "까지", "에", "から", "まで", "より", "至", "到"];
const LINKS: &[&str] = &["from", "to", "until", "till", "at", "and", "between", "on", "for", "부터", "까지", "동안", "から", "まで", "至", "到", "从", "de", "a", "desde", "hasta", "du", "au", "das", "as", "ate"];
const WEEKDAYS: &[&str] = &[
    "mon", "monday", "tue", "tues", "tuesday", "wed", "wednesday", "thu", "thur", "thurs", "thursday", "fri", "friday", "sat", "saturday", "sun", "sunday", "월요일", "화요일", "수요일", "목요일", "금요일", "토요일", "일요일", "월",
    "화", "수", "목", "금", "토", "일", "月", "火", "水", "木", "金", "土", "日",
];

/// Small letters without accents, digits and marks of full width made plain. One letter stays one letter.
fn plain(c: char) -> char {
    let c = match c {
        '\u{ff01}'..='\u{ff5e}' => char::from_u32(c as u32 - 0xfee0).unwrap_or(c),
        '\u{3000}' | '\u{a0}' => ' ',
        c => c,
    };
    match c.to_lowercase().next().unwrap_or(c) {
        'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'í' | 'ì' | 'î' | 'ï' => 'i',
        'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
        'ú' | 'ù' | 'û' | 'ü' => 'u',
        'ç' => 'c',
        'ñ' => 'n',
        c => c,
    }
}

pub fn fold(s: &str) -> String {
    s.chars().map(plain).collect()
}

/// Letters and digits only, to find a quotation whatever its spaces and marks.
pub fn bare(s: &str) -> String {
    s.chars().map(plain).filter(|c| c.is_alphanumeric()).collect()
}

fn cjk(c: char) -> bool {
    c as u32 >= 0x1100
}

/// Whether one of the words stands in `line` (folded). Latin words match at the start of a word.
fn says(line: &str, words: &[&str]) -> bool {
    words.iter().any(|w| line.match_indices(w).any(|(at, _)| w.chars().next().is_some_and(cjk) || !line[..at].chars().next_back().is_some_and(|c| c.is_alphanumeric() && !cjk(c))))
}

/// `비` alone is rain, inside another word it is not.
fn korean_rain(line: &str) -> bool {
    line.match_indices('비').any(|(at, w)| {
        let hangul = |c: char| ('가'..='힣').contains(&c);
        !line[..at].chars().next_back().is_some_and(hangul) && line[at + w.len()..].chars().next().is_none_or(|c| !hangul(c) || "가로와때는".contains(c))
    })
}

fn word_nor(line: &str) -> bool {
    says(line, &NOR[1..]) || line.split(|c: char| !c.is_ascii_alphanumeric()).any(|w| w == "nor")
}

/// One of the five times, a kind of record, or nothing known.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum What {
    Time(&'static str),
    Kind(&'static str),
    Unknown,
}

pub fn what(text: &str) -> What {
    let l = fold(text);
    if word_nor(&l) {
        return What::Time(if says(&l, ACCEPTED) { "nor_ok" } else { "nor" });
    }
    if says(&l, LAYTIME) && says(&l, BEGINS) {
        return What::Time("start");
    }
    let ends = says(&l, ENDS);
    if says(&l, LAYTIME) && ends {
        return What::Time("end");
    }
    if says(&l, RESUMED) {
        return What::Kind("work");
    }
    if says(&l, STOP) || korean_rain(&l) {
        return What::Kind("stop");
    }
    if says(&l, DELAY) {
        return What::Kind("delay");
    }
    if says(&l, WORK) {
        return if ends { What::Time("end") } else { What::Kind("work") };
    }
    if says(&l, ARRIVED) { What::Time("arrived") } else { What::Unknown }
}

// ---------- dates and times of a line

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Day {
    /// Year if written, month, day.
    Known(Option<i64>, i64, i64),
    /// `03/04`: month and day either way around.
    Either(Option<i64>, i64, i64),
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Part {
    Day(Day),
    /// Minutes from midnight, up to 24:00.
    Time(i64),
    Length(i64),
    /// `13h`: a time, or a length when the line has a time already.
    Hour(i64),
    /// `10.12`: a date when the line has times, else a time.
    Pair(i64, i64),
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Class {
    Num,
    Word,
    Mark,
}

#[derive(Debug, Clone)]
struct Tok {
    class: Class,
    s: String,
    n: i64,
    from: usize,
    to: usize,
}

fn tokens(line: &[char]) -> Vec<Tok> {
    let class = |c: char| if c.is_ascii_digit() { Class::Num } else if c.is_alphabetic() { Class::Word } else { Class::Mark };
    let mut out: Vec<Tok> = vec![];
    for (i, c) in line.iter().enumerate().filter(|(_, c)| !c.is_whitespace()) {
        let k = class(*c);
        match out.last_mut() {
            Some(t) if t.to == i && t.class == k && k != Class::Mark && (k == Class::Num || t.s.chars().next_back().is_some_and(cjk) == cjk(*c)) => {
                t.s.push(*c);
                t.to = i + 1;
            }
            _ => out.push(Tok { class: k, s: c.to_string(), n: 0, from: i, to: i + 1 }),
        }
    }
    for t in out.iter_mut().filter(|t| t.class == Class::Num) {
        t.n = t.s.parse().unwrap_or(-1);
    }
    out
}

struct Line<'a> {
    t: &'a [Tok],
    /// A number near it is a year, not a time.
    year: i64,
}

fn month(word: &str) -> Option<i64> {
    let named = |names: &&[&str]| names.iter().any(|m| word.strip_prefix(m).is_some_and(|rest| MONTH_REST.contains(&rest)));
    MONTHS.iter().position(named).map(|m| m as i64 + 1)
}

fn full_year(n: i64, len: usize) -> i64 {
    if len == 2 { 2000 + n } else { n }
}

impl Line<'_> {
    fn num(&self, i: usize, lens: &[usize]) -> Option<i64> {
        self.t.get(i).filter(|t| t.class == Class::Num && lens.contains(&t.s.len())).map(|t| t.n)
    }

    fn is(&self, i: usize, words: &[&str]) -> bool {
        self.t.get(i).is_some_and(|t| t.class != Class::Num && words.contains(&t.s.as_str()))
    }

    fn starts(&self, i: usize, with: &[&str]) -> bool {
        self.t.get(i).is_some_and(|t| t.class == Class::Word && with.iter().any(|w| t.s.starts_with(w)))
    }

    fn close(&self, i: usize) -> bool {
        i > 0 && self.t.get(i).is_some_and(|t| t.from == self.t[i - 1].to)
    }

    /// A year after a month: written as one, or near the year this is about. `5 Nov 1930` is half past seven.
    fn year_at(&self, i: usize, marked: bool) -> Option<i64> {
        self.num(i, &[4]).filter(|y| (y - self.year).abs() <= 2 && !self.is(i + 1, &["hrs", ":"])).or_else(|| if marked { self.num(i, &[2]).map(|y| 2000 + y) } else { None })
    }

    fn day(&self, i: usize) -> Option<(Part, usize)> {
        let known = |y: Option<i64>, m: i64, d: i64, n: usize| Some((Part::Day(Day::Known(y, m, d)), n));
        // 2026-11-05
        if let (Some(y), Some(m), Some(d)) = (self.num(i, &[4]), self.num(i + 2, &[1, 2]), self.num(i + 4, &[1, 2])) {
            let marks = self.is(i + 1, &["-", "/", "."]) && self.is(i + 3, &["-", "/", "."]);
            if marks || (self.is(i + 1, &["년", "年"]) && self.is(i + 3, &["월", "月"])) {
                return known(Some(y), m, d, if self.starts(i + 5, &["일", "日", "号"]) { 6 } else { 5 });
            }
        }
        // 11월 5일
        if let (Some(m), Some(d)) = (self.num(i, &[1, 2]), self.num(i + 2, &[1, 2]))
            && self.is(i + 1, &["월", "月"])
            && self.starts(i + 3, &["일", "日", "号"])
        {
            return known(None, m, d, 4);
        }
        // 5 Nov 2026, 05-Nov-26, 5 de noviembre de 2026
        if let Some(d) = self.num(i, &[1, 2]) {
            let mut at = i + 1;
            while self.is(at, &["st", "nd", "rd", "th", "er", "o", "º", "ª", "°", "-", "/", ".", "de", "of"]) {
                at += 1;
            }
            if let Some(m) = self.t.get(at).filter(|t| t.class == Class::Word).and_then(|t| month(&t.s)) {
                let mut next = at + 1;
                while self.is(next, &["-", "/", ".", ",", "'", "’", "de", "of"]) {
                    next += 1;
                }
                let marked = next > at + 1 && self.is(next - 1, &["-", "/", "'", "’"]) && !self.is(next + 1, &[":"]);
                return match self.year_at(next, marked) {
                    Some(y) => known(Some(y), m, d, next + 1 - i),
                    None => known(None, m, d, at + 1 - i),
                };
            }
        }
        // Nov 5, 2026
        if let Some(m) = self.t.get(i).filter(|t| t.class == Class::Word).and_then(|t| month(&t.s)) {
            let at = if self.is(i + 1, &["."]) { i + 2 } else { i + 1 };
            if let Some(d) = self.num(at, &[1, 2]).filter(|_| !self.is(at + 1, &[":"])) {
                let mut next = at + 1;
                while self.is(next, &["st", "nd", "rd", "th", ","]) {
                    next += 1;
                }
                return match self.year_at(next, false) {
                    Some(y) => known(Some(y), m, d, next + 1 - i),
                    None => known(None, m, d, next - i),
                };
            }
        }
        // 05/11/2026, 05/11
        let (a, b) = (self.num(i, &[1, 2])?, self.num(i + 2, &[1, 2])?);
        let mark = self.t[i + 1].s.as_str();
        if !matches!(mark, "/" | "-" | ".") {
            return None;
        }
        if self.is(i + 3, &[mark])
            && let Some(y) = self.num(i + 4, &[2, 4]).filter(|_| !self.is(i + 5, &[":"]))
        {
            return Some((Part::Day(Day::Either(Some(full_year(y, self.t[i + 4].s.len())), a, b)), 5));
        }
        if self.is(i + 3, &[":"]) || !self.close(i + 1) || !self.close(i + 2) {
            return None;
        }
        Some((if mark == "/" { Part::Day(Day::Either(None, a, b)) } else { Part::Pair(a, b) }, 3))
    }

    fn afternoon(&self, i: usize, after: usize) -> Option<(bool, usize)> {
        let before = |words: &[&str]| i > 0 && self.t[i - 1].class == Class::Word && words.iter().any(|w| self.t[i - 1].s.ends_with(w));
        if before(&["오후", "午後", "下午"]) {
            return Some((true, 0));
        }
        if before(&["오전", "午前", "上午"]) {
            return Some((false, 0));
        }
        let dotted = |letter: &str| self.is(after, &[letter]) && self.is(after + 1, &["."]) && self.is(after + 2, &["m"]);
        match () {
            () if self.is(after, &["pm"]) => Some((true, 1)),
            () if self.is(after, &["am"]) => Some((false, 1)),
            () if dotted("p") => Some((true, 3)),
            () if dotted("a") => Some((false, 3)),
            () => None,
        }
    }

    /// `n` tokens hold hour and minute.
    fn clock(&self, i: usize, h: i64, m: i64, n: usize) -> Option<(Part, usize)> {
        let (h, more) = match self.afternoon(i, i + n) {
            Some((true, more)) if h < 12 => (h + 12, more),
            Some((false, more)) if h == 12 => (0, more),
            Some((_, more)) => (h, more),
            None => (h, 0),
        };
        ((0..24).contains(&h) && (0..60).contains(&m) || (h, m) == (24, 0)).then_some((Part::Time(h * 60 + m), n + more))
    }

    fn time(&self, i: usize) -> Option<(Part, usize)> {
        if let Some(n) = self.num(i, &[4]) {
            let part_of_number = self.close(i) && self.is(i - 1, &[",", "."]) || (self.is(i + 1, &[",", "."]) && self.close(i + 1) && self.close(i + 2) && self.num(i + 2, &[1, 2, 3]).is_some());
            let a_year = (n - self.year).abs() <= 1 && !self.is(i + 1, &["hrs", "hr", "h", "-", "~", "–"]) && !(i > 0 && self.is(i - 1, &["-", "~", "–"]));
            let unit = self.t.get(i + 1).is_some_and(|t| t.s == "%" || UNITS.contains(&t.s.as_str()));
            return if part_of_number || a_year || unit { None } else { self.clock(i, n / 100, n % 100, 1) };
        }
        let h = self.num(i, &[1, 2])?;
        if self.is(i + 1, &[":"]) {
            let m = self.num(i + 2, &[2])?;
            let seconds = self.is(i + 3, &[":"]) && self.num(i + 4, &[2]).is_some();
            return self.clock(i, h, m, if seconds { 5 } else { 3 });
        }
        if self.is(i + 1, &["h"]) && self.close(i + 1) {
            return match self.num(i + 2, &[2]).filter(|_| self.close(i + 2)) {
                Some(m) => self.clock(i, h, m, 3),
                None => Some((Part::Hour(h), 2)),
            };
        }
        if self.starts(i + 1, &["시", "時", "点", "點"]) && !self.starts(i + 1, &["시간", "時間"]) {
            return match self.num(i + 2, &[1, 2]).filter(|_| self.starts(i + 3, &["분", "分"])) {
                Some(m) => self.clock(i, h, m, 4),
                None => self.clock(i, h, 0, 2),
            };
        }
        self.afternoon(i, i + 1).filter(|(_, n)| *n > 0).and_then(|_| self.clock(i, h, 0, 1))
    }

    fn length(&self, i: usize) -> Option<(Part, usize)> {
        let n = self.num(i, &[1, 2, 3])?;
        let tenths = (self.is(i + 1, &[".", ","]) && self.close(i + 1) && self.close(i + 2)).then(|| self.num(i + 2, &[1, 2])).flatten();
        let (minutes, at) = match tenths {
            Some(d) => (n * 60 + d * 60 / 10_i64.pow(self.t[i + 2].s.len() as u32), i + 3),
            None => (n * 60, i + 1),
        };
        let word = |i: usize, of: &[&str]| self.t.get(i).is_some_and(|t| of.iter().any(|w| t.s == *w || (w.chars().all(cjk) && t.s.starts_with(w))));
        if word(at, HOURS) {
            let next = if self.is(at + 1, &["and", "y", "et", "e"]) { at + 2 } else { at + 1 };
            return match self.num(next, &[1, 2]).filter(|_| word(next + 1, MINUTES)) {
                Some(m) => Some((Part::Length(minutes + m), next + 2 - i)),
                None => Some((Part::Length(minutes), at + 1 - i)),
            };
        }
        (tenths.is_none() && word(i + 1, MINUTES)).then_some((Part::Length(n), 2))
    }
}

/// What a line says: its dates, times and lengths in order, and the words left over.
#[derive(Debug, Clone, Default)]
pub struct Read {
    parts: Vec<Part>,
    pub rest: String,
}

impl Read {
    pub fn times(&self) -> Vec<i64> {
        self.parts.iter().filter_map(|p| if let Part::Time(t) = p { Some(*t) } else { None }).collect()
    }

    pub fn days(&self) -> Vec<Day> {
        self.parts.iter().filter_map(|p| if let Part::Day(d) = p { Some(*d) } else { None }).collect()
    }

    pub fn length(&self) -> Option<i64> {
        self.parts.iter().find_map(|p| if let Part::Length(m) = p { Some(*m) } else { None })
    }
}

/// `year` is about when this was.
pub fn read(line: &str, year: i64) -> Read {
    let chars: Vec<char> = line.chars().collect();
    let folded: Vec<char> = chars.iter().map(|c| plain(*c)).collect();
    let t = tokens(&folded);
    let l = Line { t: &t, year };
    let (mut parts, mut kept) = (vec![], vec![true; t.len()]);
    let mut i = 0;
    while i < t.len() {
        let Some((part, n)) = l.length(i).or_else(|| l.day(i)).or_else(|| l.time(i)) else {
            i += 1;
            continue;
        };
        kept[i..i + n].fill(false);
        if matches!(part, Part::Time(_) | Part::Hour(_)) && i > 0 && ["오전", "오후", "午前", "午後", "上午", "下午"].contains(&t[i - 1].s.as_str()) {
            kept[i - 1] = false;
        }
        parts.push(part);
        let day = matches!(part, Part::Day(_) | Part::Pair(..));
        i += n;
        // What belongs to a time or a date and says nothing by itself.
        let marks = usize::from(day && l.is(i, &["(", ","]));
        if day && t.get(i + marks).is_some_and(|w| WEEKDAYS.contains(&w.s.as_str())) {
            let end = i + marks + 1 + usize::from(l.is(i + marks + 1, &[")"]));
            kept[i..end].fill(false);
            i = end;
        }
        while !day && l.is(i, AFTER_TIME) {
            kept[i] = false;
            i += 1;
        }
    }
    let timed = parts.iter().any(|p| matches!(p, Part::Time(_)));
    let clocks = parts.iter().all(|p| !matches!(p, Part::Pair(h, m) if !((0..24).contains(h) && (0..60).contains(m))));
    let parts = parts
        .into_iter()
        .filter_map(|p| match p {
            Part::Hour(h) if timed => Some(Part::Length(h * 60)),
            Part::Hour(h) => (h <= 24).then_some(Part::Time(h * 60)),
            Part::Pair(a, b) if timed => Some(Part::Day(Day::Either(None, a, b))),
            Part::Pair(a, b) => clocks.then_some(Part::Time(a * 60 + b)),
            p => Some(p),
        })
        .collect();
    let mut words: Vec<usize> = (0..t.len()).filter(|i| kept[*i]).collect();
    let empty = |i: &usize| t[*i].class == Class::Mark && !matches!(t[*i].s.as_str(), "(" | "#") || LINKS.contains(&t[*i].s.as_str());
    while words.first().is_some_and(empty) {
        words.remove(0);
    }
    while words.last().is_some_and(|i| empty(i) && t[*i].s != ")" && t[*i].s != "%") {
        words.pop();
    }
    let mut rest = String::new();
    for (n, i) in words.iter().enumerate() {
        if n > 0 && (t[*i].from > t[words[n - 1]].to || words[n - 1] + 1 != *i) {
            rest.push(' ');
        }
        rest.extend(&chars[t[*i].from..t[*i].to]);
    }
    Read { parts, rest }
}

// ---------- the calendar

/// Which way around `03/04` is, for a whole text.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Order {
    day_first: bool,
    /// Both ways fit, so a person has to look.
    doubt: bool,
}

/// A day and whether it is unsure. `Err`: there is no such date.
type OnDay = Result<(i64, bool), ()>;
/// The day, the minute of it, and whether the day was written for this time.
type Stamp = (Option<OnDay>, i64, bool);

/// `near`: the year of a date without one is the one closest to this day.
fn resolve(d: Day, order: Order, near: i64) -> OnDay {
    let (y, m, d, doubt) = match d {
        Day::Known(y, m, d) => (y, m, d, false),
        Day::Either(y, a, b) if a == b => (y, a, b, false),
        Day::Either(y, a, b) => {
            let day_first = if a > 12 { true } else if b > 12 { false } else { order.day_first };
            let (d, m) = if day_first { (a, b) } else { (b, a) };
            (y, m, d, order.doubt && a <= 12 && b <= 12)
        }
    };
    let on = |y: i64| day_of(&format!("{y:04}-{m:02}-{d:02}"));
    let day = match y {
        Some(y) => on(y),
        None => {
            let about = year_of(near);
            // 29 February belongs to the closest year even when that year has none.
            let place = |y: i64| on(y).or_else(|| on_eve(y, m, d));
            [about - 1, about, about + 1].into_iter().filter_map(|y| Some((y, (place(y)? - near).abs()))).min_by_key(|x| x.1).and_then(|x| on(x.0))
        }
    };
    day.map(|d| (d, doubt)).ok_or(())
}

fn on_eve(y: i64, m: i64, d: i64) -> Option<i64> {
    ((m, d) == (2, 29)).then(|| day_of(&format!("{y:04}-02-28"))).flatten()
}

pub fn year_of(day: i64) -> i64 {
    crate::num::date(&day_text(day)).map_or(2000, |d| i64::from(d.year()))
}

pub fn order(days: &[Day], hint: i64) -> Order {
    let sure = |first: bool| days.iter().any(|d| matches!(d, Day::Either(_, a, b) if if first { *a > 12 } else { *b > 12 }));
    match (sure(true), sure(false)) {
        (true, false) => return Order { day_first: true, doubt: false },
        (false, true) => return Order { day_first: false, doubt: false },
        _ => {}
    }
    // Neither shows: the way in which the dates follow each other, and of two the one with the shorter stay.
    let span = |day_first: bool| {
        let (mut near, mut first, mut fits) = (hint, None, true);
        for d in days {
            let Ok((day, _)) = resolve(*d, Order { day_first, doubt: false }, near) else {
                fits = false;
                continue;
            };
            fits &= first.is_none() || day >= near;
            first = first.or(Some(day));
            near = day;
        }
        (fits, first.map_or(0, |f| (near - f).abs()))
    };
    let (dm, md) = (span(true), span(false));
    match (dm.0, md.0) {
        (true, false) => Order { day_first: true, doubt: false },
        (false, true) => Order { day_first: false, doubt: false },
        _ => Order { day_first: dm.1 <= md.1, doubt: true },
    }
}

// ---------- a whole text

#[derive(Debug, Clone, Default)]
pub struct Found {
    pub what: Option<What>,
    pub from: Option<i64>,
    pub to: Option<i64>,
    pub why: String,
    pub quote: String,
    pub doubt: Option<&'static str>,
}

#[derive(Debug, Clone, Default)]
pub struct Section {
    pub name: String,
    pub kind: Option<&'static str>,
    pub found: Vec<Found>,
}

/// `Load port: Busan` begins a new port.
fn heading(line: &str, r: &Read) -> Option<(Option<&'static str>, String)> {
    if !r.times().is_empty() || !r.days().is_empty() {
        return None;
    }
    let f = fold(line);
    let (head, name) = match line.char_indices().find(|(_, c)| matches!(c, ':' | '：' | '\t')) {
        Some((at, c)) => (fold(&line[..at]), line[at + c.len_utf8()..].trim()),
        None => (f, ""),
    };
    let head = head.trim_matches(|c: char| !c.is_alphanumeric());
    let short = head.chars().count() <= 28;
    let kind = if says(head, DIS_PORT) { Some("dis") } else if says(head, LOAD_PORT) { Some("load") } else { None };
    let named = kind.is_some() && short || (PORT.contains(&head) && !name.is_empty());
    let name = name.trim_matches(|c: char| c.is_whitespace() || matches!(c, '-' | '|' | '*')).chars().take(120).collect();
    named.then_some((kind, name))
}

/// `hint`: a day near which this happened, for dates without a year.
pub fn rules(text: &str, hint: i64) -> Vec<Section> {
    let lines: Vec<&str> = text.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    let year = year_of(hint);
    let reads: Vec<Read> = lines.iter().map(|l| read(l, year)).collect();
    let days: Vec<Day> = reads.iter().flat_map(Read::days).collect();
    let order = order(&days, hint);
    let mut out = vec![Section::default()];
    // The day the next line is on when it names none: `Err` after a day that does not exist.
    let mut day: Option<OnDay> = None;
    let mut near = hint;
    let mut last = i64::MIN;
    for (line, r) in lines.iter().zip(&reads) {
        if let Some((kind, name)) = heading(line, r) {
            if out.last().is_some_and(|s| s.found.is_empty() && s.name.is_empty()) {
                out.pop();
            }
            out.push(Section { name, kind, found: vec![] });
            last = i64::MIN;
            continue;
        }
        // Each time goes with the date before it, or after it when the line begins with a time.
        let time_first = matches!(r.parts.iter().find(|p| !matches!(p, Part::Length(_))), Some(Part::Time(_)));
        let on: Vec<OnDay> = r
            .days()
            .into_iter()
            .map(|d| {
                let got = resolve(d, order, near);
                near = got.map_or(near, |g| g.0);
                got
            })
            .collect();
        let mut stamps: Vec<Stamp> = vec![];
        let (mut now, mut nth, mut fresh) = (day, 0, false);
        for p in &r.parts {
            match p {
                Part::Day(_) => {
                    if !time_first {
                        (now, fresh) = (Some(on[nth]), true);
                    }
                    nth += 1;
                }
                Part::Time(t) => {
                    if time_first && !on.is_empty() {
                        (now, fresh) = (Some(on[stamps.len().min(on.len() - 1)]), stamps.len() < on.len());
                    }
                    stamps.push((now, *t, fresh));
                    fresh = false;
                }
                _ => {}
            }
        }
        day = on.last().copied().map(Some).unwrap_or(day);
        if stamps.is_empty() {
            continue;
        }
        let what = what(line);
        let section = out.last_mut().expect("there is always one");
        // A line that only gives the time a record before it was left open to.
        let one = |a: Stamp, b: Option<Stamp>| -> Option<Found> {
            let mut f = Found { what: Some(what), why: r.rest.chars().take(300).collect(), quote: line.chars().take(1000).collect(), ..Found::default() };
            let (from, unsure) = match a.0 {
                None if what == What::Unknown => return None,
                None | Some(Err(())) => {
                    f.doubt = Some("no_date");
                    return Some(f);
                }
                Some(Ok((d, unsure))) => (d * DAY + a.1, unsure),
            };
            f.from = Some(from);
            f.to = match b {
                Some((Some(Err(())), ..)) => {
                    (f.from, f.doubt) = (None, Some("no_date"));
                    return Some(f);
                }
                Some((Some(Ok((d, _))), t, own_day)) => {
                    let to = d * DAY + t;
                    Some(if !own_day && to < from { to + DAY } else { to })
                }
                _ => r.length().map(|m| from + m),
            };
            f.doubt = unsure.then_some("day");
            Some(f)
        };
        if let What::Time(_) = what {
            section.found.extend(one(stamps[0], None));
            if let Some(from) = section.found.last().and_then(|f| f.from) {
                day = Some(Ok((from.div_euclid(DAY), section.found.last().is_some_and(|f| f.doubt == Some("day")))));
            }
            continue;
        }
        for pair in stamps.chunks(2) {
            let Some(mut f) = one(pair[0], pair.get(1).copied()) else { continue };
            if let Some(from) = f.from {
                let to = f.to.unwrap_or(from);
                let trouble = if to < from || from < last { Some("order") } else if f.to == Some(from) { Some("zero") } else if what == What::Unknown { Some("kind") } else { None };
                f.doubt = f.doubt.or(trouble);
                last = from.max(last);
                // The next line without a date goes on where this one ended.
                day = Some(Ok((to.max(from).div_euclid(DAY), f.doubt == Some("day"))));
            }
            section.found.push(f);
        }
    }
    out.iter_mut().for_each(close);
    out.retain(|s| !s.found.is_empty());
    out
}

/// A record without an end goes on until the next time that is written.
pub fn close(s: &mut Section) {
    let starts: Vec<Option<i64>> = s.found.iter().map(|f| f.from).collect();
    for (i, f) in s.found.iter_mut().enumerate() {
        if let (Some(What::Kind(_) | What::Unknown), Some(from), None) = (f.what, f.from, f.to) {
            f.to = starts[i + 1..].iter().flatten().find(|t| **t > from).copied();
            f.doubt = f.doubt.or(Some("open_end"));
        }
    }
}

/// Doubts a person only has to look at. With the others the line is left out until they decide.
pub fn ok(f: &Found) -> bool {
    f.from.is_some() && match f.what {
        Some(What::Time(_)) => f.doubt.is_none(),
        _ => f.to.is_some() && matches!(f.doubt, None | Some("open_end")),
    }
}

impl Section {
    /// `port` is the port of the calculation it goes to.
    pub fn json(&self, port: Option<&str>) -> Value {
        let mut times: Vec<Value> = vec![];
        for key in crate::doc::TIMES {
            // Several holds finish one after another, and the last one ends the laytime. Of the others the first counts.
            let mut all = self.found.iter().filter(|f| f.what == Some(What::Time(key)));
            let one = if *key == "end" { all.next_back() } else { all.next() };
            times.extend(one.map(|f| json!({ "ok": ok(f), "quote": f.quote, "doubt": f.doubt, "key": key, "at": f.from.map(at_text) })));
        }
        let kind = |f: &Found| if let Some(What::Kind(k)) = f.what { Some(k) } else { None };
        let record = |f: &Found| json!({ "ok": ok(f), "quote": f.quote, "doubt": f.doubt, "kind": kind(f), "from": f.from.map(at_text), "to": f.to.map(at_text), "why": f.why });
        let records: Vec<Value> = self.found.iter().filter(|f| !matches!(f.what, Some(What::Time(_)))).map(record).collect();
        json!({ "name": self.name, "port": port, "times": times, "records": records })
    }
}

// ---------- answers of the model

/// The text an answer is held against.
pub struct Source {
    bare: String,
    times: Vec<i64>,
    days: Vec<i64>,
    order: Order,
    year: i64,
}

impl Source {
    pub fn of(text: &str, hint: i64) -> Self {
        let year = year_of(hint);
        let reads: Vec<Read> = text.lines().map(|l| read(l, year)).collect();
        let written: Vec<Day> = reads.iter().flat_map(Read::days).collect();
        let order = order(&written, hint);
        let mut near = hint;
        let mut days = vec![];
        for d in written {
            for day_first in [order.day_first, !order.day_first] {
                if let Ok((day, _)) = resolve(d, Order { day_first, doubt: false }, near) {
                    days.push(day);
                }
            }
            near = days.last().copied().unwrap_or(near);
        }
        Source { bare: bare(text), times: reads.iter().flat_map(Read::times).collect(), days, order, year }
    }

    pub fn has(&self, words: &str) -> bool {
        let words = bare(words);
        !words.is_empty() && self.bare.contains(&words)
    }

    fn clock(t: i64, times: &[i64]) -> bool {
        let m = t.rem_euclid(DAY);
        times.contains(&m) || (m == 0 && times.contains(&DAY))
    }

    /// The doubt a line of the model is shown with. `from` and `to` are what it said.
    pub fn doubt(&self, quote: &str, from: i64, to: Option<i64>) -> Option<&'static str> {
        let r = read(&quote.replace('\n', " "), self.year);
        let times = r.times();
        // A night, a length or a line without a date may lead to the day after a written one.
        let written = |t: i64| self.days.iter().any(|d| (0..=1).contains(&(t.div_euclid(DAY) - d)));
        if !self.has(quote) || !Self::clock(from, &times) || !written(from) {
            return Some("missing");
        }
        if let Some(to) = to {
            if to < from {
                return Some("order");
            }
            if to == from {
                return Some("zero");
            }
            let by_length = r.length().is_some_and(|m| to == from + m);
            if !(times.len() > 1 && Self::clock(to, &times) && to - from <= 31 * DAY || by_length) {
                return Some(if Self::clock(to, &self.times) { "open_end" } else { "missing" });
            }
        }
        (self.order.doubt && r.days().iter().any(|d| matches!(d, Day::Either(_, a, b) if a != b && *a <= 12 && *b <= 12))).then_some("day")
    }
}
