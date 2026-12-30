//! Days, times and lengths as people write them in the plugin's languages. What is not written is not made up here.
use crate::time::{self, Day};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Half {
    Am,
    Pm,
    /// 밤, 夜, noche: before midnight or after it.
    Night,
    /// 낮: around noon.
    Mid,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Clock {
    pub minute: i32,
    /// Written with a colon or a leading zero: a 24-hour time, taken as it is.
    pub exact: bool,
    pub half: Option<Half>,
}

impl Clock {
    /// Minutes since midnight, as far as what is written says.
    fn told(&self) -> i32 {
        let h = self.minute / 60;
        match self.half {
            Some(Half::Am) if h == 12 => self.minute - 720,
            Some(Half::Pm) if h < 12 => self.minute + 720,
            Some(Half::Night) if h == 12 => self.minute - 720,
            Some(Half::Night) if (6..12).contains(&h) => self.minute + 720,
            Some(Half::Mid) if h < 7 => self.minute + 720,
            _ => self.minute,
        }
    }

    /// Could be the same time, one of them said with less.
    pub fn like(&self, other: &Clock) -> bool {
        self.same(other) || ((self.told() - other.told()) % 720 == 0 && !(self.fixed() && other.fixed()))
    }

    pub fn same(&self, other: &Clock) -> bool {
        self.told() == other.told()
    }

    /// Nothing is left open about morning or afternoon.
    fn fixed(&self) -> bool {
        self.exact || self.half.is_some() || !(60..780).contains(&self.minute)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum What {
    /// `true`: guessed, as for a name of a weekday.
    Day(Day, bool),
    Weekday(usize),
    NextDay,
    Clock(Clock),
    /// Minutes.
    Length(i32),
    /// Value and digits.
    Number(i32, usize),
    Half(Half),
    More,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Mark {
    pub at: usize,
    pub end: usize,
    pub what: What,
}

/// One stretch of work as written.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hours {
    pub from: Option<Clock>,
    pub to: Option<Clock>,
    pub minutes: Option<i32>,
    pub next_day: bool,
}

/// How a text is read.
#[derive(Clone, Copy)]
pub struct Way<'a> {
    pub lang: &'a str,
    pub today: Day,
    /// A weekday is the next one, not the last one.
    pub ahead: bool,
    /// The month a heading names, for days without one.
    pub month: Option<Day>,
}

impl Way<'_> {
    fn day_first(&self) -> bool {
        matches!(self.lang, "es" | "fr" | "pt-BR")
    }
    fn year_first(&self) -> bool {
        matches!(self.lang, "ko" | "ja" | "zh-Hans")
    }
}

/// One plain character for each: lower case, narrow digits and signs, no accents.
pub fn fold(c: char) -> char {
    let c = match c {
        '\u{ff01}'..='\u{ff5e}' => char::from_u32(c as u32 - 0xfee0).unwrap_or(c),
        '〜' | '∼' => '~',
        '–' | '—' | '−' | '‐' | '‑' | '―' => '-',
        '’' | '‘' => '\'',
        '\u{3000}' | '\u{a0}' => ' ',
        c => c,
    };
    let c = c.to_lowercase().next().unwrap_or(c);
    match c {
        'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'í' | 'î' | 'ï' => 'i',
        'ó' | 'ô' | 'õ' | 'ö' => 'o',
        'ú' | 'û' | 'ù' | 'ü' => 'u',
        'ç' => 'c',
        'ñ' => 'n',
        c => c,
    }
}

pub fn folded(s: &str) -> Vec<char> {
    s.chars().map(fold).collect()
}

fn latin(c: char) -> bool {
    c.is_ascii_alphabetic()
}

/// `word` stands at `i`. A word of letters does not stand inside another.
pub fn word_at(s: &[char], i: usize, word: &str) -> Option<usize> {
    let n = word.chars().count();
    let end = i + n;
    if end > s.len() || !s[i..end].iter().copied().eq(word.chars()) {
        return None;
    }
    let first = word.chars().next().is_some_and(latin);
    let last = word.chars().last().is_some_and(latin);
    let open = !first || i == 0 || !s[i - 1].is_ascii_alphabetic();
    let shut = !last || end == s.len() || !s[end].is_ascii_alphabetic();
    (open && shut).then_some(end)
}

fn longest<T: Copy>(s: &[char], i: usize, list: &[(&str, T)]) -> Option<(usize, T)> {
    list.iter().filter_map(|(w, v)| Some((word_at(s, i, w)?, *v))).max_by_key(|x| x.0)
}

// All words below are written as `fold` leaves them.
const DAYS: &[(&str, (Day, Option<Half>))] = &[
    ("그끄저께", (-3, None)), ("그저께", (-2, None)), ("엊그제", (-2, None)), ("그제", (-2, None)), ("어저께", (-1, None)), ("어젯밤", (-1, Some(Half::Night))), ("간밤", (-1, Some(Half::Night))), ("어제", (-1, None)), ("작일", (-1, None)),
    ("오늘", (0, None)), ("금일", (0, None)), ("내일", (1, None)), ("명일", (1, None)), ("모레", (2, None)), ("글피", (3, None)),
    ("一昨日", (-2, None)), ("おととい", (-2, None)), ("昨日", (-1, None)), ("きのう", (-1, None)), ("昨夜", (-1, Some(Half::Night))), ("昨晩", (-1, Some(Half::Night))), ("今日", (0, None)), ("本日", (0, None)), ("きょう", (0, None)),
    ("今夜", (0, Some(Half::Night))), ("今晩", (0, Some(Half::Night))), ("今朝", (0, Some(Half::Am))), ("明日", (1, None)), ("あした", (1, None)), ("明後日", (2, None)), ("あさって", (2, None)),
    ("前天", (-2, None)), ("昨天", (-1, None)), ("昨晚", (-1, Some(Half::Night))), ("今天", (0, None)), ("今晚", (0, Some(Half::Night))), ("今早", (0, Some(Half::Am))), ("明天", (1, None)), ("后天", (2, None)),
    ("the day before yesterday", (-2, None)), ("day before yesterday", (-2, None)), ("yesterday", (-1, None)), ("last night", (-1, Some(Half::Night))), ("today", (0, None)), ("this morning", (0, Some(Half::Am))), ("tonight", (0, Some(Half::Night))),
    ("tomorrow", (1, None)), ("the day after tomorrow", (2, None)), ("day after tomorrow", (2, None)),
    ("anteayer", (-2, None)), ("ayer", (-1, None)), ("anoche", (-1, Some(Half::Night))), ("hoy", (0, None)), ("esta noche", (0, Some(Half::Night))), ("manana", (1, None)), ("pasado manana", (2, None)),
    ("avant-hier", (-2, None)), ("hier", (-1, None)), ("hier soir", (-1, Some(Half::Pm))), ("aujourd'hui", (0, None)), ("ce soir", (0, Some(Half::Pm))), ("ce matin", (0, Some(Half::Am))), ("demain", (1, None)), ("apres-demain", (2, None)),
    ("anteontem", (-2, None)), ("ontem", (-1, None)), ("ontem a noite", (-1, Some(Half::Night))), ("hoje", (0, None)), ("hoje a noite", (0, Some(Half::Night))), ("amanha", (1, None)), ("depois de amanha", (2, None)),
];

const NEXT_DAY: &[(&str, ())] = &[
    ("다음 날", ()), ("다음날", ()), ("익일", ()), ("翌日", ()), ("翌朝", ()), ("翌", ()), ("次日", ()), ("第二天", ()), ("the next day", ()), ("next day", ()), ("+1", ()), ("del dia siguiente", ()), ("dia siguiente", ()), ("le lendemain", ()), ("lendemain", ()),
    ("do dia seguinte", ()), ("dia seguinte", ()),
];

const HALVES: &[(&str, Half)] = &[
    ("오전", Half::Am), ("새벽", Half::Am), ("아침", Half::Am), ("오후", Half::Pm), ("저녁", Half::Pm), ("밤", Half::Night), ("낮", Half::Mid),
    ("午前", Half::Am), ("早朝", Half::Am), ("未明", Half::Am), ("朝", Half::Am), ("午後", Half::Pm), ("夕方", Half::Pm), ("深夜", Half::Night), ("夜", Half::Night), ("昼", Half::Mid),
    ("上午", Half::Am), ("凌晨", Half::Am), ("早上", Half::Am), ("清晨", Half::Am), ("下午", Half::Pm), ("傍晚", Half::Pm), ("晚上", Half::Night), ("中午", Half::Mid),
    ("am", Half::Am), ("a.m.", Half::Am), ("a.m", Half::Am), ("pm", Half::Pm), ("p.m.", Half::Pm), ("p.m", Half::Pm), ("in the morning", Half::Am), ("in the afternoon", Half::Pm), ("in the evening", Half::Pm), ("at night", Half::Night),
    ("de la manana", Half::Am), ("por la manana", Half::Am), ("de la madrugada", Half::Am), ("de la tarde", Half::Pm), ("por la tarde", Half::Pm), ("de la noche", Half::Night), ("por la noche", Half::Night),
    ("du matin", Half::Am), ("de l'apres-midi", Half::Pm), ("l'apres-midi", Half::Pm), ("cet apres-midi", Half::Pm), ("du soir", Half::Pm),
    ("da manha", Half::Am), ("de manha", Half::Am), ("da madrugada", Half::Am), ("da tarde", Half::Pm), ("a tarde", Half::Pm), ("da noite", Half::Night), ("a noite", Half::Night),
];

const POINTS: &[(&str, i32)] = &[
    ("정오", 720), ("자정", 0), ("正午", 720), ("真夜中", 0), ("午夜", 0), ("noon", 720), ("midday", 720), ("midnight", 0), ("mediodia", 720), ("medianoche", 0), ("midi", 720), ("minuit", 0), ("meio-dia", 720), ("meio dia", 720), ("meia-noite", 0), ("meia noite", 0),
];

const MORE: &[(&str, ())] = &[
    ("추가", ()), ("연장", ()), ("초과", ()), ("잔업", ()), ("残業", ()), ("追加", ()), ("延長", ()), ("さらに", ()), ("加班", ()), ("额外", ()), ("延长", ()), ("extra", ()), ("more", ()), ("additional", ()), ("overtime", ()), ("another", ()),
    ("mas", ()), ("adicional", ()), ("adicionales", ()), ("de plus", ()), ("en plus", ()), ("supplementaire", ()), ("supplementaires", ()), ("mais", ()), ("a mais", ()), ("adicionais", ()),
];

const WEEKDAYS: &[(&str, usize)] = &[
    ("월요일", 0), ("화요일", 1), ("수요일", 2), ("목요일", 3), ("금요일", 4), ("토요일", 5), ("일요일", 6), ("月曜", 0), ("火曜", 1), ("水曜", 2), ("木曜", 3), ("金曜", 4), ("土曜", 5), ("日曜", 6),
    ("星期一", 0), ("星期二", 1), ("星期三", 2), ("星期四", 3), ("星期五", 4), ("星期六", 5), ("星期日", 6), ("星期天", 6), ("周一", 0), ("周二", 1), ("周三", 2), ("周四", 3), ("周五", 4), ("周六", 5), ("周日", 6),
    ("monday", 0), ("tuesday", 1), ("wednesday", 2), ("thursday", 3), ("friday", 4), ("saturday", 5), ("sunday", 6), ("lunes", 0), ("martes", 1), ("miercoles", 2), ("jueves", 3), ("viernes", 4), ("sabado", 5), ("domingo", 6),
    ("lundi", 0), ("mardi", 1), ("mercredi", 2), ("jeudi", 3), ("vendredi", 4), ("samedi", 5), ("dimanche", 6), ("segunda-feira", 0), ("terca-feira", 1), ("quarta-feira", 2), ("quinta-feira", 3), ("sexta-feira", 4),
];

/// The first letters of the months in English, Spanish, French and Portuguese.
const MONTHS: &[(&str, u32)] = &[
    ("jan", 1), ("ene", 1), ("feb", 2), ("fev", 2), ("mar", 3), ("apr", 4), ("abr", 4), ("avr", 4), ("may", 5), ("mai", 5), ("jun", 6), ("juin", 6), ("jul", 7), ("juil", 7), ("aug", 8), ("ago", 8), ("aou", 8), ("sep", 9), ("set", 9), ("oct", 10), ("okt", 10), ("out", 10), ("nov", 11), ("dec", 12), ("dic", 12), ("dez", 12),
];

const RANGE: &[&str] = &["-", "~", "to", "until", "till", "부터", "에서", "から", "より", "到", "至", "a", "as", "al", "a las", "hasta", "hasta las", "ate", "ate as", "au", "jusqu'a", "h-", "h -", "->", "→"];

fn digits(s: &[char], i: usize) -> Option<(i32, usize)> {
    let i = i.min(s.len());
    let n = s[i..].iter().take_while(|c| c.is_ascii_digit()).count();
    if n == 0 || n > 8 {
        return None;
    }
    s[i..i + n].iter().collect::<String>().parse().ok().map(|v| (v, i + n))
}

fn skip(s: &[char], mut i: usize) -> usize {
    while i < s.len() && s[i] == ' ' {
        i += 1;
    }
    i
}

/// The year is not written: the one that brings the day closest to today.
fn nearest(m: u32, d: u32, today: Day) -> Option<Day> {
    let y = time::ymd(today).0;
    (y - 1..=y + 1).filter_map(|y| time::from_ymd(y, m, d)).min_by_key(|x| (x - today).abs())
}

/// A month written without a day: `12월 근무`.
pub fn month_named(text: &str, today: Day) -> Option<Day> {
    let s = folded(text);
    (0..s.len()).find_map(|i| {
        if i > 0 && s[i - 1].is_ascii_digit() {
            return None;
        }
        let (m, p) = digits(&s, i)?;
        if !matches!(s.get(p), Some('월' | '月')) || s.get(p + 1) == Some(&'曜') || !(1..=12).contains(&m) {
            return None;
        }
        let day = digits(&s, skip(&s, p + 1)).filter(|(_, e)| matches!(s.get(*e), Some('일' | '日' | '号')));
        day.is_none().then(|| nearest(m as u32, 1, today))?
    })
}

fn month_at(s: &[char], i: usize) -> Option<(u32, usize)> {
    let n = s[i..].iter().take_while(|c| latin(**c)).count();
    if n < 3 || (i > 0 && latin(s[i - 1])) {
        return None;
    }
    let word: String = s[i..i + n].iter().collect();
    // Only what can be the name of a month: `mar`, `mars`, `marzo`, not `marine`.
    let full = ["january", "february", "march", "april", "may", "june", "july", "august", "september", "october", "november", "december", "enero", "febrero", "marzo", "abril", "mayo", "junio", "julio", "agosto", "septiembre", "octubre", "noviembre",
        "diciembre", "janvier", "fevrier", "mars", "avril", "mai", "juin", "juillet", "aout", "septembre", "octobre", "novembre", "decembre", "janeiro", "fevereiro", "marco", "maio", "junho", "julho", "setembro", "outubro", "novembro", "dezembro", "sept", "juil"];
    if n > 3 && !full.contains(&word.as_str()) {
        return None;
    }
    let m = MONTHS.iter().filter(|(p, _)| word.starts_with(p)).max_by_key(|(p, _)| p.len())?.1;
    Some((m, i + n + (s.get(i + n) == Some(&'.')) as usize))
}

/// Two numbers with a slash or a dot between: which is the month depends on the language and on what is possible.
fn month_and_day(a: i32, b: i32, w: &Way) -> Option<(u32, u32, bool)> {
    let ok = |m: i32, d: i32| (1..=12).contains(&m) && (1..=31).contains(&d);
    let (first, second) = ((a, b), (b, a));
    let order = if w.day_first() { [second, first] } else { [first, second] };
    let (m, d) = order.into_iter().find(|(m, d)| ok(*m, *d))?;
    Some((m as u32, d as u32, w.lang == "en" && a != b && ok(a, b) && ok(b, a)))
}

fn full_year(y: i32) -> i32 {
    if y < 100 { 2000 + y } else { y }
}

fn date_at(s: &[char], i: usize, w: &Way) -> Option<(usize, Day, bool)> {
    let (a, p) = digits(s, i)?;
    let width = p - i;
    if width == 8 {
        return Some((p, time::from_ymd(a / 10000, (a / 100 % 100) as u32, (a % 100) as u32)?, false));
    }
    let next = |p: usize| s.get(p).copied().unwrap_or(' ');
    // 2026-12-30, 2026/12/30, 2026. 12. 30, 2026년 12월 30일
    if width == 4 && matches!(next(skip(s, p)), '-' | '/' | '.' | '년' | '年') {
        let (m, q) = digits(s, skip(s, skip(s, p) + 1))?;
        if !matches!(next(skip(s, q)), '-' | '/' | '.' | '월' | '月') {
            return None;
        }
        let (d, r) = digits(s, skip(s, skip(s, q) + 1))?;
        let end = r + matches!(next(r), '일' | '日' | '号') as usize;
        return Some((end, time::from_ymd(a, m as u32, d as u32)?, false));
    }
    if width > 2 {
        return None;
    }
    let q = skip(s, p);
    if matches!(next(q), '월' | '月') && next(q + 1) != '曜' {
        let (d, r) = digits(s, skip(s, q + 1))?;
        return Some((r + matches!(next(r), '일' | '日' | '号') as usize, nearest(a as u32, d as u32, w.today)?, false));
    }
    if matches!(next(p), '/' | '.' | '-')
        && let Some((b, r)) = digits(s, p + 1)
    {
        // 30/12/2026, 26-12-30
        if next(r) == next(p)
            && let Some((c, e)) = digits(s, r + 1)
            && matches!(e - r - 1, 2 | 4)
        {
            if e - r - 1 == 2 && w.year_first() {
                return Some((e, time::from_ymd(full_year(a), b as u32, c as u32)?, false));
            }
            let (m, d, guess) = month_and_day(a, b, w)?;
            return Some((e, time::from_ymd(full_year(c), m, d)?, guess));
        }
        let whole = i == 0 && r + (next(r) == '.') as usize == s.len();
        let slash = next(p) == '/';
        // 12-30 can only be a day. 08-12 are hours.
        let dash = next(p) == '-' && b > 24 && r - p == 3 && next(r) != ':';
        if slash || dash || (whole && next(p) == '.') {
            let (m, d, guess) = month_and_day(a, b, w)?;
            return Some((r, nearest(m, d, w.today)?, guess));
        }
        return None;
    }
    // 30 Dec, 30 de diciembre de 2026, 30-Dec
    let mut m = skip(s, p + (next(p) == '-') as usize);
    for word in ["de ", "of ", "st ", "nd ", "rd ", "th "] {
        if s[m..].iter().copied().take(3).eq(word.chars()) {
            m += 3;
        }
    }
    if (1..=31).contains(&a)
        && let Some((month, e)) = month_at(s, m)
    {
        return with_year(s, e, month, a as u32, w);
    }
    // 30일, 30日: this month or one beside it
    if matches!(next(p), '일' | '日' | '号') && !matches!(next(p + 1), '간' | '間' | '间' | '째' | '目') && (1..=31).contains(&a) {
        let of = |first: Day| {
            let (y, m, _) = time::ymd(first);
            time::from_ymd(y, m, a as u32)
        };
        if let Some(d) = w.month.and_then(of) {
            return Some((p + 1, d, false));
        }
        let first = time::month(w.today).0;
        let near = [-1, 0, 1].into_iter().filter_map(|n| of(time::months_on(first, n)));
        // What was done is behind, a job is ahead.
        let d = near.min_by_key(|x| ((*x < w.today) == w.ahead && *x != w.today, (x - w.today).abs()))?;
        return Some((p + 1, d, time::month(d).0 != first));
    }
    None
}

fn with_year(s: &[char], e: usize, m: u32, d: u32, w: &Way) -> Option<(usize, Day, bool)> {
    let mut y = e;
    while y < s.len() && matches!(s[y], ' ' | ',' | '-' | '/') {
        y += 1;
    }
    if s[y.min(s.len())..].iter().copied().take(3).eq("de ".chars()) {
        y += 3;
    }
    if y < s.len()
        && let Some((year, end)) = digits(s, y)
        && end - y == 4
        && (2000..2100).contains(&year)
    {
        return Some((end, time::from_ymd(year, m, d)?, false));
    }
    Some((e, nearest(m, d, w.today)?, false))
}

fn compact(v: i32) -> Option<i32> {
    (v / 100 <= 24 && v % 100 < 60 && v <= 2400).then_some(v / 100 * 60 + v % 100)
}

/// A time or a length that begins with a number.
fn amount_at(s: &[char], i: usize, w: &Way) -> Option<(usize, What)> {
    let (a, p) = digits(s, i)?;
    let width = p - i;
    let next = |p: usize| s.get(p).copied().unwrap_or(' ');
    let clock = |h: i32, m: i32, exact: bool| (h * 60 + m <= 1440 && m < 60).then_some(What::Clock(Clock { minute: h * 60 + m, exact, half: None }));
    if next(p) == ':'
        && let Some((m, e)) = digits(s, p + 1)
        && e - p == 3
    {
        // 08:00:00
        let e = if next(e) == ':' { digits(s, e + 1).map_or(e, |x| x.1) } else { e };
        return Some((e, clock(a, m, true)?));
    }
    let q = skip(s, p);
    // 08.30-12.00
    if next(p) == '.'
        && let Some((m, e)) = digits(s, p + 1)
        && e - p == 3
        && (matches!(next(skip(s, e)), '-' | '~') || s[..i].iter().rev().find(|c| **c != ' ').is_some_and(|c| matches!(c, '-' | '~')))
    {
        return Some((e, clock(a, m, true)?));
    }
    let unit = |list: &[&str]| list.iter().filter_map(|u| word_at_unit(s, q, u)).max();
    // 2.5시간, 1,5 h
    let (mut value, mut u) = (a * 60, q);
    if matches!(next(p), '.' | ',')
        && let Some((f, e)) = digits(s, p + 1)
        && e - p <= 3
        && [&["시간", "時間", "小时", "hours", "hour", "hrs", "hr", "h", "horas", "hora", "heures", "heure"][..]].iter().any(|l| l.iter().any(|x| word_at_unit(s, skip(s, e), x).is_some()))
    {
        value = a * 60 + (f as f32 / 10f32.powi((e - p - 1) as i32) * 60.0).round() as i32;
        u = skip(s, e);
    }
    let hours = |list: &[&str]| list.iter().filter_map(|x| word_at_unit(s, u, x)).max();
    if let Some(e) = hours(&["시간", "時間", "个小时", "小时", "hours", "hour", "hrs", "hr"]) {
        return Some(rest_of_length(s, e, value));
    }
    if let Some(e) = unit(&["시", "時", "点", "點"]) {
        if let Some(e) = ["반", "半"].iter().find_map(|x| word_at(s, skip(s, e), x)) {
            return Some((e, clock(a, 30, width == 2 && a < 10)?));
        }
        if let Some((m, r)) = s.get(skip(s, e)).and_then(|_| digits(s, skip(s, e)))
            && let Some(r) = ["분", "分"].iter().find_map(|x| word_at(s, skip(s, r), x)).or((r == e + 2 && s[q] == '点').then_some(r))
        {
            return Some((r, clock(a, m, width == 2 && a < 10)?));
        }
        return Some((e, clock(a, 0, width == 2 && a < 10)?));
    }
    if let Some(e) = hours(&["h", "horas", "hora", "heures", "heure", "hs"]) {
        // 8h30
        if e == p + 1
            && let Some((m, r)) = s.get(e).and_then(|_| digits(s, e))
            && r - e == 2
        {
            return Some((r, clock(a, m, true)?));
        }
        let before: String = s[..i].iter().collect();
        let before = before.trim_end();
        let after: String = s[e..].iter().collect();
        let after = after.trim_start();
        let ends = |l: &[&str]| l.iter().any(|x| before.ends_with(x));
        let starts = |l: &[&str]| l.iter().any(|x| after.starts_with(x));
        let ranged = ends(&["-", "~"]) || starts(&["-", "~"]);
        let by_word = !word_starts(s, u, &["h", "hs"]) && !matches!(w.lang, "fr");
        let length = if ends(&["pour", "pendant", "durant", "por", "durante", "for", "+", "mas", "mais"]) || starts(&["de plus", "en plus", "suppl", "a mais", "extra", "mas", "mais", "adicion", "de trabajo", "de trabalho", "de travail"]) {
            true
        } else if ranged || ends(&[" las", " la", " as", " a", " das", " desde", " vers", " de", " des", "from", " to", " at", "until"]) {
            false
        } else {
            by_word || !matches!(w.lang, "fr" | "pt-BR" | "es")
        };
        return Some(if length { rest_of_length(s, e, value) } else { (e, clock(a, 0, width == 2 && a < 10)?) });
    }
    if let Some(e) = unit(&["분", "分", "分钟", "min", "mins", "minutes", "minute", "minutos"]) {
        return Some((e, What::Length(a)));
    }
    Some((p, What::Number(a, width)))
}

fn word_starts(s: &[char], i: usize, list: &[&str]) -> bool {
    list.iter().any(|x| word_at_unit(s, i, x).is_some())
}

/// Like `word_at`, but a unit may touch the number before it, and a number after it.
fn word_at_unit(s: &[char], i: usize, unit: &str) -> Option<usize> {
    let end = i + unit.chars().count();
    let fits = end <= s.len() && s[i..end].iter().copied().eq(unit.chars());
    let shut = !unit.is_ascii() || end >= s.len() || !s[end].is_ascii_alphabetic();
    (fits && shut).then_some(end)
}

/// 2시간 30분, 2시간 반
fn rest_of_length(s: &[char], e: usize, minutes: i32) -> (usize, What) {
    let q = skip(s, e);
    if let Some(r) = ["반", "半"].iter().find_map(|x| word_at(s, q, x)) {
        return (r, What::Length(minutes + 30));
    }
    if q < s.len()
        && let Some((m, r)) = digits(s, q)
        && let Some(r) = ["분", "分钟", "分", "min", "minutes", "minutos"].iter().find_map(|x| word_at_unit(s, skip(s, r), x))
    {
        return (r, What::Length(minutes + m));
    }
    (e, What::Length(minutes))
}

/// Everything in a text that is a day, a time or a length, in order.
pub fn scan(text: &str, w: &Way) -> Vec<Mark> {
    let s = folded(text.trim());
    let mut out: Vec<Mark> = vec![];
    let mut i = 0;
    while i < s.len() {
        // A telephone number is nothing here.
        let run = s[i..].iter().take_while(|c| c.is_ascii_digit()).count();
        if run > 8 {
            i += run;
            continue;
        }
        let found = if s[i].is_ascii_digit() {
            date_at(&s, i, w).map(|(e, d, guess)| (e, What::Day(d, guess))).or_else(|| amount_at(&s, i, w))
        } else {
            word(&s, i, w, &mut out)
        };
        match found {
            Some((end, what)) if end > i => {
                out.push(Mark { at: i, end, what });
                i = end;
            }
            _ => i += 1,
        }
    }
    join_halves(&s, out)
}

fn word(s: &[char], i: usize, w: &Way, out: &mut Vec<Mark>) -> Option<(usize, What)> {
    let half = longest(s, i, HALVES).filter(|h| longest(s, i, DAYS).is_none_or(|d| h.0 >= d.0));
    if let Some((e, h)) = half {
        return Some((e, What::Half(h)));
    }
    if let Some((e, _)) = longest(s, i, NEXT_DAY) {
        return Some((e, What::NextDay));
    }
    if let Some((e, (n, half))) = longest(s, i, DAYS) {
        if let Some(h) = half {
            // Of no width: it goes with the next time, however far.
            out.push(Mark { at: i, end: i, what: What::Half(h) });
        }
        return Some((e, What::Day(w.today + n, false)));
    }
    if let Some((e, minute)) = longest(s, i, POINTS) {
        return Some((e, What::Clock(Clock { minute, exact: true, half: None })));
    }
    if let Some((e, d)) = longest(s, i, WEEKDAYS) {
        return Some((e, What::Weekday(d)));
    }
    if let Some((e, _)) = longest(s, i, MORE) {
        return Some((e, What::More));
    }
    // A word of its own, not the end of another: 더 일함, 더함
    if s[i] == '더' && (i == 0 || !('가'..='힣').contains(&s[i - 1])) && s.get(i + 1).is_none_or(|c| !('가'..='힣').contains(c) || matches!(c, '해' | '함')) {
        return Some((i + 1, What::More));
    }
    // Dec 30, 2026
    let (m, e) = month_at(s, i)?;
    let (d, r) = s.get(skip(s, e)).and_then(|_| digits(s, skip(s, e)))?;
    if !(1..=31).contains(&d) || s.get(r) == Some(&':') {
        return None;
    }
    let (end, d, guess) = with_year(s, r, m, d as u32, w)?;
    Some((end, What::Day(d, guess)))
}

fn as_clock(what: &What) -> Option<Clock> {
    match what {
        What::Clock(c) => Some(*c),
        What::Number(v, n @ (1 | 2)) if *v <= 24 => Some(Clock { minute: v * 60, exact: *n == 2 && *v < 10, half: None }),
        _ => None,
    }
}

/// 오후 9시, 9 pm: the word goes with the time beside it.
fn join_halves(s: &[char], marks: Vec<Mark>) -> Vec<Mark> {
    let mut out: Vec<Mark> = vec![];
    let mut held: Option<Mark> = None;
    let close = |a: usize, b: usize| b >= a && s[a..b].iter().all(|c| *c == ' ' || *c == ',') && b - a <= 2;
    for m in marks {
        if let What::Half(h) = m.what {
            // After the time only in the languages that put it there.
            if let Some(last) = out.last_mut()
                && !matches!(h, Half::Mid)
                && s[m.at].is_ascii()
                && close(last.end, m.at)
                && let Some(c) = as_clock(&last.what).filter(|c| c.half.is_none())
            {
                last.what = What::Clock(Clock { half: Some(h), ..c });
                last.end = m.end;
            } else {
                held = Some(m);
            }
            continue;
        }
        let far = held.as_ref().is_some_and(|h| h.at == h.end);
        let time = as_clock(&m.what);
        if far && time.is_none() {
            out.push(m);
            continue;
        }
        out.push(match (held.take(), time) {
            (Some(Mark { at, end, what: What::Half(h) }), Some(c)) if far || close(end, m.at) => Mark { at: if far { m.at } else { at }, end: m.end, what: What::Clock(Clock { half: c.half.or(Some(h)), ..c }) },
            _ => m,
        });
    }
    out
}

fn between(s: &[char], a: &Mark, b: &Mark) -> String {
    s[a.end.min(b.at)..b.at].iter().collect::<String>().trim().to_string()
}

fn is_range(gap: &str) -> bool {
    RANGE.contains(&gap)
}

/// The stretches of work a text tells of.
pub fn hours(text: &str, marks: &[Mark]) -> Vec<Hours> {
    let s = folded(text.trim());
    // A bare number is a time only as one end of a range. A longer one is 0800.
    let ends: Vec<usize> = (0..marks.len()).filter(|i| !matches!(marks[*i].what, What::Day(..) | What::NextDay | What::More | What::Weekday(_))).collect();
    let time = |m: &Mark| match m.what {
        What::Number(v, 4) => compact(v).map(|minute| Clock { minute, exact: true, half: None }),
        ref x => as_clock(x),
    };
    let mut out: Vec<Hours> = vec![];
    let mut k = 0;
    while k < ends.len() {
        let i = ends[k];
        let a = &marks[i];
        if let (Some(from), Some(&j)) = (time(a), ends.get(k + 1)) {
            let b = &marks[j];
            let next_day = marks[i + 1..j].iter().any(|m| m.what == What::NextDay);
            // A day may stand between: 12/30 22:00 - 12/31 02:00
            let mut gap = String::new();
            let mut last = a;
            for m in &marks[i + 1..=j] {
                gap.push_str(&between(&s, last, m));
                last = m;
            }
            if let Some(to) = time(b).filter(|_| is_range(gap.trim())) {
                let day_of = |m: &[Mark]| m.iter().rev().find_map(|m| if let What::Day(d, _) = m.what { Some(d) } else { None });
                let crossed = matches!((day_of(&marks[..i]), day_of(&marks[i + 1..j])), (Some(x), Some(y)) if y == x + 1);
                out.push(Hours { from: Some(from), to: Some(to), minutes: None, next_day: next_day || crossed });
                k += 2;
                continue;
            }
        }
        if let What::Clock(c) = a.what {
            out.push(Hours { from: Some(c), to: None, minutes: None, next_day: false });
        } else if let What::Length(n) = a.what {
            out.push(Hours { from: None, to: None, minutes: Some(n), next_day: false });
        }
        k += 1;
    }
    pair_up(&mut out);
    out
}

/// A start and a length, in either order; or a start and an end in cells of their own.
pub fn pair_up(out: &mut Vec<Hours>) {
    let mut i = 0;
    while i + 1 < out.len() {
        let (a, b) = (out[i], out[i + 1]);
        let open = |h: &Hours| h.from.is_some() && h.to.is_none() && h.minutes.is_none();
        let bare = |h: &Hours| h.from.is_none() && h.minutes.is_some();
        let one = if open(&a) && bare(&b) {
            Some(Hours { minutes: b.minutes, ..a })
        } else if bare(&a) && open(&b) {
            Some(Hours { minutes: a.minutes, ..b })
        } else if open(&a) && open(&b) {
            Some(Hours { to: b.from, ..a })
        } else {
            None
        };
        if let Some(one) = one {
            out[i] = one;
            out.remove(i + 1);
        }
        i += 1;
    }
}

/// The days a text names. Two with a sign between are all the days from one to the other.
pub fn days(text: &str, marks: &[Mark], w: &Way) -> Vec<(Day, bool)> {
    let s = folded(text.trim());
    let named: Vec<&Mark> = marks.iter().filter(|m| matches!(m.what, What::Day(..))).collect();
    if let [a, b, ..] = named[..]
        && let (What::Day(x, g), What::Day(y, h)) = (&a.what, &b.what)
        && is_range(&between(&s, a, b))
        && (1..=62).contains(&(y - x))
    {
        return (*x..=*y).map(|d| (d, *g || *h)).collect();
    }
    if let Some(m) = named.first()
        && let What::Day(d, guess) = m.what
    {
        return vec![(d, guess)];
    }
    let weekday = marks.iter().find_map(|m| if let What::Weekday(n) = m.what { Some(n as i32) } else { None });
    weekday
        .map(|n| {
            let back = (time::weekday(w.today) as i32 - n).rem_euclid(7);
            vec![(if w.ahead { w.today + (7 - back) % 7 } else { w.today - back }, true)]
        })
        .unwrap_or_default()
}

/// One time by itself, as the model copies it out of the text.
pub fn clock(text: &str, w: &Way) -> Option<Clock> {
    let text = text.trim().replace('.', if text.chars().all(|c| c.is_ascii_digit() || c == '.') { ":" } else { "." });
    let marks = scan(&text, w);
    let found = marks.iter().find_map(|m| match m.what {
        What::Number(v, 3 | 4) => compact(v).map(|minute| Clock { minute, exact: true, half: None }),
        ref x => as_clock(x),
    });
    // `18h` by itself looks like a length.
    found.or_else(|| match marks[..] {
        [Mark { what: What::Length(minute @ 0..=1440), .. }] if text.contains(['h', 'H']) => Some(Clock { minute, exact: true, half: None }),
        _ => None,
    })
}

/// Cells of a stretch: from 0 to 95, and to at most 192, past 96 being the next day. `true`: morning or afternoon was guessed.
/// None: the start or the end is not written.
pub fn cells(h: &Hours) -> Option<(i32, i32, bool)> {
    let from = h.from?;
    let mut f = from.told();
    let mut guess = false;
    let mut t = match (h.to, h.minutes) {
        (Some(to), _) => {
            let mut t = to.told();
            let loose = !from.exact && !to.exact;
            if h.next_day {
                t + 1440
            } else {
                // 1-5pm: the start is in the afternoon too.
                if loose && from.half.is_none() && to.half.is_some_and(|h| h != Half::Am) && f < 720 && t > 720 && f + 720 < t {
                    f += 720;
                    guess = true;
                }
                // 10-6am: it was the evening before.
                if loose && from.half.is_none() && to.half == Some(Half::Am) && f < 720 && t <= f {
                    f += 720;
                    guess = true;
                }
                // 오후 8시부터 10시: so is the end.
                if loose && to.half.is_none() && t <= 720 && t > 0 && f >= 720 && from.half.is_some() && t + 720 > f {
                    t += 720;
                }
                if t > f {
                    t
                } else if t > 0 && loose && to.half.is_none() && !matches!(from.half, Some(Half::Pm | Half::Night | Half::Mid)) && f <= 720 && t + 720 > f {
                    guess = true;
                    t + 720
                } else {
                    t + 1440
                }
            }
        }
        (None, Some(n)) if (1..=1440).contains(&n) => f + n,
        _ => return None,
    };
    if f >= 1440 {
        return None;
    }
    t = t.min(2880);
    Some((f / 15, (t + 14) / 15, guess))
}
