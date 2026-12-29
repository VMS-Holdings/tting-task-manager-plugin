//! Finds numbers, money, amounts of things, dates and times in text that people write, in seven languages.
use crate::fmt;
use chrono::{Datelike, Months, NaiveDate};
use regex_lite::{Captures, Regex};
use std::ops::Range;
use std::sync::LazyLock;

/// Quantities and money are counted in thousandths here.
pub const PLACES: u32 = 3;
const ONE: i128 = 1000;

macro_rules! re {
    ($text:expr) => {{
        static RE: std::sync::LazyLock<regex_lite::Regex> = std::sync::LazyLock::new(|| regex_lite::Regex::new($text).expect("a fixed pattern"));
        &*RE
    }};
}
pub(crate) use re;

/// Wide letters and digits, special spaces, dashes and signs become the plain ones.
pub fn tidy(text: &str) -> String {
    let plain = |c: char| match c {
        '\u{ff01}'..='\u{ff5e}' => char::from_u32(c as u32 - 0xfee0).unwrap_or(c),
        '\u{a0}' | '\u{2007}' | '\u{2009}' | '\u{202f}' | '\u{3000}' | '\t' => ' ',
        '\u{2010}'..='\u{2015}' | '\u{2212}' => '-',
        '〜' | '∼' | '〰' => '~',
        '✕' | '✖' | '⨯' => '×',
        '￥' => '¥',
        '￦' => '₩',
        _ => c,
    };
    text.chars().filter(|c| *c != '\r').map(plain).collect()
}

/// Puts spaces in place of a part that is already understood, so the rest keeps its places.
pub fn blank(text: &mut String, range: Range<usize>) {
    let spaces = " ".repeat(range.len());
    text.replace_range(range, &spaces);
}

#[derive(Debug, Clone, PartialEq)]
pub enum Kind {
    /// With its currency when one is written.
    Money(&'static str),
    Count(String),
    Percent,
    Bare,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Token {
    pub range: Range<usize>,
    pub value: i128,
    pub kind: Kind,
    /// Written as "2~3": the value is the larger one.
    pub span: bool,
    pub minus: bool,
}

/// "1,200,000", "1.200,50", "2.5" as thousandths. A lone mark before three digits is read the way the language writes numbers.
fn decimal(lang: &str, text: &str) -> Option<i128> {
    let text = text.replace(' ', "");
    let comma_part = matches!(lang, "es" | "fr" | "pt-BR");
    let mark = |c: char| {
        let count = text.matches(c).count();
        let last = text.rsplit(c).next().map_or(0, str::len);
        (count, last)
    };
    let ((commas, after_comma), (dots, after_dot)) = (mark(','), mark('.'));
    let part = match (commas, dots) {
        (0, 0) => None,
        (0, 1) if after_dot != 3 || !comma_part || text.starts_with('0') => Some('.'),
        (1, 0) if after_comma != 3 || comma_part || text.starts_with('0') => Some(','),
        (0, _) | (_, 0) => None,
        _ => if text.rfind(',') > text.rfind('.') { Some(',') } else { Some('.') },
    };
    let clean: String = match part {
        Some(p) => {
            let (whole, rest) = text.rsplit_once(p)?;
            format!("{}.{rest}", whole.replace([',', '.'], ""))
        }
        None => text.replace([',', '.'], ""),
    };
    fmt::units(&clean, PLACES)
}

/// 만, 千 and the like, the longest first.
const BIG: [(&str, i128); 16] = [
    ("천만", 10_000_000), ("백만", 1_000_000), ("십만", 100_000), ("억", 100_000_000), ("億", 100_000_000), ("亿", 100_000_000), ("만", 10_000), ("万", 10_000),
    ("천", 1000), ("千", 1000), ("백", 100), ("百", 100), ("k", 1000), ("K", 1000), ("mil", 1000), ("m", 0),
];

fn big(rest: &str) -> Option<(usize, i128)> {
    let trimmed = rest.trim_start_matches(' ');
    let gap = rest.len() - trimmed.len();
    let (word, times) = BIG.iter().find(|(w, t)| *t > 0 && trimmed.starts_with(w))?;
    let next = trimmed[word.len()..].chars().next();
    let latin = word.is_ascii();
    if latin && (next.is_some_and(char::is_alphanumeric) || (gap > 0 && *word != "mil")) || gap > 1 {
        return None;
    }
    Some((gap + word.len(), *times))
}

/// A number with its 만 and 천: `(end, value, whether such a word was there)`.
fn number(lang: &str, text: &str, digits: Range<usize>) -> Option<(usize, i128, bool)> {
    let raw = text[digits.clone()].trim_end_matches(['.', ',']);
    let mut end = digits.start + raw.len();
    let mut value = decimal(lang, raw)?;
    let Some((len, times)) = big(&text[end..]) else { return Some((end, value, false)) };
    value *= times;
    end += len;
    // 1만 5천, 1억 2천만, 1만5000
    while let Some(m) = re!(r"^ ?(\d[\d,]*)").captures(&text[end..]) {
        let digits = m.get(1)?;
        let more = decimal(lang, digits.as_str().trim_end_matches(','))?;
        match big(&text[end + digits.end()..]) {
            Some((len, times)) if more * times < value => {
                value += more * times;
                end += digits.end() + len;
            }
            _ => {
                if digits.start() == 0 && more < 10_000 * ONE {
                    value += more;
                    end += digits.end();
                }
                break;
            }
        }
    }
    Some((end, value, true))
}

const SIGNS_BEFORE: [(&str, &str); 24] = [
    ("US$", "USD"), ("R$", "BRL"), ("NT$", "TWD"), ("HK$", "HKD"), ("CA$", "CAD"), ("A$", "AUD"), ("S$", "SGD"), ("$", "USD"), ("€", "EUR"), ("£", "GBP"), ("₩", "KRW"), ("¥", "¥"),
    ("₹", "INR"), ("₫", "VND"), ("฿", "THB"), ("USD", "USD"), ("EUR", "EUR"), ("KRW", "KRW"), ("JPY", "JPY"), ("CNY", "CNY"), ("RMB", "CNY"), ("GBP", "GBP"), ("BRL", "BRL"), ("CHF", "CHF"),
];
const WORDS_AFTER: [(&str, &str); 29] = [
    ("원", "KRW"), ("달러", "USD"), ("불", "USD"), ("유로", "EUR"), ("엔", "JPY"), ("위안", "CNY"), ("円", "JPY"), ("日元", "JPY"), ("美元", "USD"), ("欧元", "EUR"), ("元", "CNY"), ("块", "CNY"),
    ("€", "EUR"), ("$", "USD"), ("£", "GBP"), ("₩", "KRW"), ("USD", "USD"), ("EUR", "EUR"), ("KRW", "KRW"), ("JPY", "JPY"), ("CNY", "CNY"), ("RMB", "CNY"), ("GBP", "GBP"), ("BRL", "BRL"), ("CHF", "CHF"),
    ("dollar", "USD"), ("euro", "EUR"), ("reais", "BRL"), ("yen", "JPY"),
];

static UNIT: LazyLock<Regex> = LazyLock::new(|| {
    let asian = "시간|페이지|개월|세트|박스|주일|장|개|회|건|쪽|일|명|부|곳|분|번|식|권|편|컷|벌|대|통|종|면|점|팀|곡|주|달|자|\
        時間|ページ|カット|セット|週間|ヶ月|か月|カ月|枚|点|個|回|本|件|名|式|冊|部|人|分|日|\
        个小时|小时|分钟|个月|张|个|页|次|套|天|份|条|周|款|幅|篇|场|件";
    let latin = "hours?|hrs?|h|heures?|horas?|pages?|p[áa]ginas?|pcs?|pieces?|pi[èe]ces?|piezas?|pe[çc]as?|units?|unit[ée]s?|unidad(?:e?s)?|unidades?|\
        days?|jours?|d[íi]as?|items?|sets?|juegos?|photos?|fotos?|images?|im[áa]gene?s?|sessions?|s[ée]ances?|sesi[óo]n(?:es)?|sess[ãa]o|sess[õo]es|rounds?|rondas?|rodadas?|tours?|revisions?|\
        weeks?|semaines?|semanas?|months?|mois|mes(?:es)?|m[êe]s|minutes?|mins?|minutos?|people|persons?|personas?|personnes?|pessoas?|words?|mots|palabras?|palavras?|copies|copy|times|fois|ve[cz]es|vez";
    Regex::new(&format!(r"^ ?(?:({asian})|((?i:{latin}))(?:$|[^\p{{L}}\d]))").replace(r"\p{L}", "A-Za-zÀ-ÿ")).expect("a fixed pattern")
});

/// Letters that may follow a Korean unit: particles, not the rest of another word.
fn ends_word(rest: &str) -> bool {
    rest.chars().next().is_none_or(|c| !('가'..='힣').contains(&c) || "이을를은는에씩만으로정도당과와의짜입해고요까".contains(c))
}

fn counted(rest: &str) -> Option<(usize, String)> {
    let m = UNIT.captures(rest)?;
    let unit = m.get(1).or_else(|| m.get(2))?;
    (m.get(2).is_some() || ends_word(&rest[unit.end()..])).then(|| (unit.end(), unit.as_str().to_string()))
}

/// Every number of the text with what it counts. `¥` is Chinese money where the language is, and `$` stays the person's own dollar.
pub fn tokens(lang: &str, currency: &str, text: &str) -> Vec<Token> {
    let digits = if lang == "fr" { re!(r"\d{1,3}(?: \d{3})+(?:,\d+)?(?:\D|$)|\d[\d.,]*") } else { re!(r"\d[\d.,]*") };
    let own = |code: &'static str| match code {
        "¥" => if lang == "zh-Hans" || currency == "CNY" { "CNY" } else { "JPY" },
        "USD" => match currency {
            "CAD" => "CAD", "AUD" => "AUD", "SGD" => "SGD", "HKD" => "HKD", "TWD" => "TWD", "NZD" => "NZD", "MXN" => "MXN", "CLP" => "CLP", "ARS" => "ARS", "COP" => "COP",
            _ => "USD",
        },
        other => other,
    };
    let mut out: Vec<Token> = Vec::new();
    let mut at = 0;
    while let Some(found) = digits.find_at(text, at) {
        let raw = found.as_str().trim_end_matches(|c: char| !c.is_ascii_digit());
        let Some((end, value, with_big)) = number(lang, text, found.start()..found.start() + raw.len()) else {
            at = found.end();
            continue;
        };
        let (before, after) = (&text[..found.start()], &text[end..]);
        let mut range = found.start()..end;
        let mut kind = Kind::Bare;
        let near = before.trim_end_matches(' ');
        let sign = SIGNS_BEFORE.iter().find(|(s, _)| {
            near.ends_with(s) && (!s.starts_with(char::is_alphabetic) || !near[..near.len() - s.len()].ends_with(|c: char| c.is_ascii_alphabetic()))
        });
        let word = || {
            let rest = after.trim_start_matches(' ');
            let gap = after.len() - rest.len();
            WORDS_AFTER.iter().find(|(w, _)| gap < 2 && rest.get(..w.len()).is_some_and(|r| r.eq_ignore_ascii_case(w))).map(|(w, code)| (gap + w.len(), *code))
        };
        if let Some((s, code)) = sign {
            range.start = near.len() - s.len();
            kind = Kind::Money(own(code));
        } else if let Some((len, code)) = word() {
            range.end += len;
            kind = Kind::Money(own(code));
        } else if after.trim_start_matches(' ').starts_with('%') {
            range.end += after.len() - after.trim_start_matches(' ').len() + 1;
            kind = Kind::Percent;
        } else if let Some((len, unit)) = counted(after) {
            range.end += len;
            kind = Kind::Count(unit);
        } else if with_big {
            kind = Kind::Money("");
        }
        let lead = text[..range.start].trim_end_matches(' ');
        let minus = lead.ends_with('-') && !lead[..lead.len() - 1].ends_with(|c: char| c.is_alphanumeric());
        at = range.end.max(found.start() + raw.len());
        out.push(Token { range, value, kind, span: false, minus });
    }
    // 2~3회, $100-150: one number with two ends
    let mut joined: Vec<Token> = Vec::new();
    for mut t in out {
        if let Some(last) = joined.last() {
            let between = text[last.range.end..t.range.start].trim();
            if (last.kind == Kind::Bare || last.kind == t.kind || t.kind == Kind::Bare) && matches!(between, "~" | "-" | "to" | "に" | "至" | "到") && last.value < t.value.max(last.value + 1) && !last.span {
                if t.kind == Kind::Bare {
                    t.kind = last.kind.clone();
                }
                t = Token { range: last.range.start..t.range.end, value: t.value.max(last.value), span: true, minus: last.minus, ..t };
                joined.pop();
            }
        }
        joined.push(t);
    }
    joined
}

#[derive(Debug, Clone, PartialEq)]
pub struct Day {
    pub range: Range<usize>,
    /// "YYYY-MM-DD"
    pub date: String,
    pub doubt: bool,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Near {
    /// A day without a year is today or the nearest one after it.
    Next,
    /// A day without a year is today or the nearest one before it.
    Last,
}

pub fn parse_day(text: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(text, "%Y-%m-%d").ok()
}

/// The day this year, or in the nearest year that has it on the asked side of today; in doubt when that is far away.
fn without_year(today: NaiveDate, near: Near, month: u32, day: u32) -> Option<(NaiveDate, bool)> {
    let years = 0..9;
    let found = match near {
        Near::Next => years.map(|n| today.year() + n).filter_map(|y| NaiveDate::from_ymd_opt(y, month, day)).find(|d| *d >= today)?,
        Near::Last => years.map(|n| today.year() - n).filter_map(|y| NaiveDate::from_ymd_opt(y, month, day)).find(|d| *d <= today)?,
    };
    let far = match near {
        Near::Next => (found - today).num_days() > 366,
        Near::Last => (today - found).num_days() > 300,
    };
    Some((found, far))
}

fn month_end(day: NaiveDate, later: u32) -> Option<NaiveDate> {
    day.with_day(1)?.checked_add_months(Months::new(later + 1))?.pred_opt()
}

fn month_named(word: &str) -> Option<u32> {
    let word = word.to_lowercase();
    let word = word.trim_end_matches('.');
    if word.chars().count() < 3 {
        return None;
    }
    // Four letters tell juin from juillet; three are enough elsewhere.
    ["en", "es", "fr", "pt-BR"].iter().find_map(|l| fmt::months(l).iter().position(|m| m.to_lowercase() == word || (word.chars().count() <= 4 && m.to_lowercase().starts_with(word)))).map(|i| i as u32 + 1)
}

/// "금요일", "다음 주 금요일", "Friday": group 1 says next week, groups 2 to 8 are Monday to Sunday.
static WEEKDAY: LazyLock<Regex> = LazyLock::new(|| {
    let names = [
        "월요일|月曜日?|(?:周|星期)一|monday|lunes|lundi|segunda-feira", "화요일|火曜日?|(?:周|星期)二|tuesday|martes|mardi|ter[çc]a-feira", "수요일|水曜日?|(?:周|星期)三|wednesday|mi[ée]rcoles|mercredi|quarta-feira",
        "목요일|木曜日?|(?:周|星期)四|thursday|jueves|jeudi|quinta-feira", "금요일|金曜日?|(?:周|星期)五|friday|viernes|vendredi|sexta-feira", "토요일|土曜日?|(?:周|星期)六|saturday|s[áa]bado|samedi",
        "일요일|日曜日?|(?:周|星期)[日天]|sunday|domingo|dimanche",
    ];
    let all = names.map(|n| format!("({n})")).join("|");
    Regex::new(&format!("(?i)(다음 ?주 ?|来週の?|下个?)?(?:{all})")).expect("a fixed pattern")
});

pub fn days(lang: &str, today: NaiveDate, near: Near, text: &str) -> Vec<Day> {
    let mut out: Vec<Day> = Vec::new();
    let mut rest = text.to_string();
    let day_first = matches!(lang, "es" | "fr" | "pt-BR");
    let n = |c: &Captures, i: usize| c.get(i).and_then(|m| m.as_str().parse::<u32>().ok());
    let mut take = |re: &Regex, read: &dyn Fn(&Captures) -> Option<(NaiveDate, bool)>| {
        let day = |c: Captures| read(&c).and_then(|(date, doubt)| Some(Day { range: c.get(0)?.range(), date: date.to_string(), doubt }));
        let found: Vec<Day> = re.captures_iter(&rest).filter_map(day).collect();
        for d in found {
            blank(&mut rest, d.range.clone());
            out.push(d);
        }
    };
    let sure = |y: i32, m: u32, d: u32| NaiveDate::from_ymd_opt(y, m, d).map(|x| (x, false));
    let short = |m: u32, d: u32| without_year(today, near, m, d);
    let year = |y: u32| if y < 100 { 2000 + y as i32 } else { y as i32 };

    take(re!(r"\b((?:19|20)\d\d) ?[-./年년] ?(\d{1,2}) ?[-./月월] ?(\d{1,2})(?: ?[일日号]|\.|\b)"), &|c| sure(year(n(c, 1)?), n(c, 2)?, n(c, 3)?));
    take(re!(r"\b(\d{1,2})([-./])(\d{1,2})[-./]((?:20)?\d\d)\b"), &|c| {
        let (a, b, z) = (n(c, 1)?, n(c, 3)?, n(c, 4)?);
        if z < 100 && matches!(lang, "ko" | "ja" | "zh-Hans") {
            return sure(year(a), b, z);
        }
        let (m, d) = if (day_first && b <= 12) || a > 12 { (b, a) } else { (a, b) };
        sure(year(z), m, d)
    });
    take(re!(r"(\d{1,2}) ?[월月] ?(\d{1,2}) ?[일日号]?"), &|c| short(n(c, 1)?, n(c, 2)?));
    take(re!(r"(?i)\b([a-zà-ÿ]{3,10})\.? (\d{1,2})(?:st|nd|rd|th)?\b(?:,? (20\d\d)\b)?"), &|c| {
        let (m, d) = (month_named(c.get(1)?.as_str())?, n(c, 2)?);
        n(c, 3).map_or_else(|| short(m, d), |y| sure(year(y), m, d))
    });
    take(re!(r"(?i)\b(\d{1,2})(?:er|st|nd|rd|th|º)? (?:de |of )?([a-zà-ÿ]{3,10})\.?(?:,? (?:de )?(20\d\d)\b)?"), &|c| {
        let (d, m) = (n(c, 1)?, month_named(c.get(2)?.as_str())?);
        n(c, 3).map_or_else(|| short(m, d), |y| sure(year(y), m, d))
    });
    let end_of = |m: u32| {
        let year = today.year() + i32::from(m < today.month());
        Some((month_end(NaiveDate::from_ymd_opt(year, m, 1)?, 0)?, false))
    };
    if near == Near::Next {
        take(re!(r"(\d{1,2}) ?[월月] ?(?:말일?|末日?|底)"), &|c| end_of(n(c, 1)?));
        take(re!(r"(?i)(?:end of|fin(?:ales)? de|fin|fim de) ([a-zà-ÿ]{3,10})\b"), &|c| end_of(month_named(&c[1])?));
    }
    take(re!(r"\b(\d{1,2})/(\d{1,2})\b"), &|c| {
        let (a, b) = (n(c, 1)?, n(c, 2)?);
        let (m, d) = if (day_first && b <= 12) || a > 12 { (b, a) } else { (a, b) };
        short(m, d)
    });
    if near == Near::Last {
        take(re!(r"\b(\d\d)[-.](\d\d)\b"), &|c| if day_first { short(n(c, 2)?, n(c, 1)?) } else { short(n(c, 1)?, n(c, 2)?) });
    } else {
        take(re!(r"(?i)다음 ?달 ?말일?|내달 ?말일?|来月末|翌月末|下个?月底|下个?月末|end of next month|fin(?:ales)? del? (?:mes que viene|pr[óo]ximo mes)|fin du mois prochain|fim do (?:pr[óo]ximo m[êe]s|m[êe]s que vem)"), &|_| Some((month_end(today, 1)?, false)));
        take(re!(r"(?i)이번 ?달 ?말일?|이달 ?말일?|월말|今月末|当月末|月末|本月底|月底|end of (?:the|this) month|month[- ]end|fin(?:ales)? de(?:l| este)? mes|fin du mois|fim do m[êe]s"), &|_| Some((month_end(today, 0)?, false)));
        take(re!(r"모레|明後日|后天|(?i:day after tomorrow|pasado mañana|après-demain|depois de amanhã)"), &|_| Some((today + chrono::Days::new(2), false)));
        take(re!(r"내일|明日|明天|(?i:\btomorrow\b|\bdemain\b|\bamanhã)"), &|_| Some((today.succ_opt()?, false)));
        take(re!(r"오늘|今日|今天|(?i:\btoday\b|\bhoy\b|aujourd'hui|\bhoje\b)"), &|_| Some((today, false)));
        take(&WEEKDAY, &|c| {
            let day = (2..9).find(|i| c.get(*i).is_some())? as i64 - 2;
            let monday = today - chrono::Days::new(today.weekday().num_days_from_monday().into());
            let that = monday + chrono::Duration::days(day);
            Some((if c.get(1).is_some() || that < today { that + chrono::Days::new(7) } else { that }, false))
        });
        // Only a day: the next month that has it.
        take(re!(r"(\d{1,2}) ?(?:일 ?까지|日 ?(?:まで|前|之前)|号 ?(?:前|之前))"), &|c| {
            let d = n(c, 1)?;
            (0..3).filter_map(|m| today.with_day(1)?.checked_add_months(Months::new(m))?.with_day(d)).find(|x| *x >= today).map(|x| (x, false))
        });
    }
    out.sort_by_key(|d| d.range.start);
    out
}

#[derive(Debug, Clone, PartialEq)]
pub struct Hours {
    pub range: Range<usize>,
    pub value: i128,
}

/// "오후 2시~5시", "22:00~02:00", "2-5pm" as a number of hours.
pub fn hours(text: &str) -> Vec<Hours> {
    const HALF: &str = r"(오전|오후|아침|저녁|밤|午前|午後|上午|下午|晚上)? ?(\d{1,2})(?:(?::(\d\d))|(?:[시時点](?: ?(\d{1,2}) ?[분分]| ?(반|半))?))? ?((?i:a\.?m\.?|p\.?m\.?))?";
    static RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(&format!(r"{HALF} ?(?:~|-|부터|から|到|至|to|until) ?{HALF}")).expect("a fixed pattern"));
    struct Time {
        at: i128,
        half: Option<bool>,
        full: bool,
    }
    let read = |c: &Captures, i: usize| {
        let word = |k: usize| c.get(i + k).map(|m| m.as_str().to_lowercase());
        let hour: i128 = word(1)?.parse().ok()?;
        let minute: i128 = if word(4).is_some() { 30 } else { word(2).or_else(|| word(3)).map_or(Some(0), |m| m.parse().ok())? };
        let half = word(0).map(|w| !matches!(w.as_str(), "오전" | "아침" | "午前" | "上午")).or_else(|| word(5).map(|w| w.starts_with('p')));
        let full = hour > 12 || (word(2).is_some() && word(1)?.starts_with('0'));
        let turn = if hour <= 12 && half.is_some() { hour % 12 + if half == Some(true) { 12 } else { 0 } } else { hour };
        (hour <= 24 && minute < 60).then_some(Time { at: turn * 60 + minute, half, full })
    };
    let clocked = |c: &Captures| [3, 4, 5, 6, 9, 10, 11, 12].iter().any(|i| c.get(*i).is_some()) || re!("[시時点]").is_match(&c[0]);
    let one = |c: &Captures| {
        if !clocked(c) {
            return None;
        }
        let (mut a, mut b) = (read(c, 1)?, read(c, 7)?);
        // "2-5pm": the first time belongs to the same half of the day when that keeps the order.
        if a.half.is_none() && !a.full && b.half == Some(true) && a.at < 720 && a.at + 720 < b.at {
            a.at += 720;
        }
        let exact = b.half.is_some() || b.full || (a.full && c.get(9).is_some());
        while b.at <= a.at {
            b.at += if exact { 1440 } else { 720 };
        }
        Some(Hours { range: c.get(0)?.range(), value: fmt::div((b.at - a.at) * ONE, 60) })
    };
    RE.captures_iter(text).filter_map(|c| one(&c)).collect()
}

/// Small numbers written as words before a thing that is counted: "두 장", "three pages".
pub fn worded(text: &str) -> Vec<i128> {
    const WORDS: [&[&str]; 10] = [
        &["한", "하나", "one", "一", "un", "una", "une", "um", "uma"], &["두", "둘", "two", "二", "两", "dos", "deux", "dois", "duas"], &["세", "셋", "three", "三", "tres", "trois", "três"],
        &["네", "넷", "four", "四", "cuatro", "quatre", "quatro"], &["다섯", "five", "五", "cinco", "cinq"], &["여섯", "six", "六", "seis"], &["일곱", "seven", "七", "siete", "sept", "sete"],
        &["여덟", "eight", "八", "ocho", "huit", "oito"], &["아홉", "nine", "九", "nueve", "neuf", "nove"], &["열", "ten", "十", "diez", "dix", "dez"],
    ];
    let low = text.to_lowercase();
    let there = |w: &str| {
        low.match_indices(w).any(|(at, _)| {
            let (before, after) = (low[..at].chars().next_back(), low[at + w.len()..].chars().next());
            // Chinese and Japanese write no spaces; elsewhere a number is a word of its own.
            !w.is_ascii() && !('가'..='힣').contains(&w.chars().next().unwrap_or(' ')) || (before.is_none_or(|c| !c.is_alphabetic()) && after.is_none_or(|c| !c.is_alphabetic()))
        })
    };
    WORDS.iter().enumerate().filter(|(_, all)| all.iter().any(|w| there(w))).map(|(i, _)| (i as i128 + 1) * ONE).collect()
}

/// Letters and digits only, small: how names are compared.
pub fn key(name: &str) -> String {
    tidy(name).to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn today() -> NaiveDate {
        parse_day("2026-12-29").unwrap()
    }

    fn first(lang: &str, text: &str) -> (i128, Kind) {
        let t = tokens(lang, "", &tidy(text)).swap_remove(0);
        (t.value, t.kind)
    }

    #[test]
    fn money_in_seven_languages() {
        let money = |lang: &str, text: &str, value: i128, code: &'static str| assert_eq!(first(lang, text), (value * ONE / 100, Kind::Money(code)), "{text}");
        money("ko", "120만원", 120_000_000, "KRW");
        money("ko", "8만", 8_000_000, "");
        money("ko", "1만 5천원", 1_500_000, "KRW");
        money("ko", "1억 2천만 원", 12_000_000_000, "KRW");
        money("ko", "1.5만", 1_500_000, "");
        money("ko", "2백만원", 200_000_000, "KRW");
        money("ko", "1만5000원", 1_500_000, "KRW");
        money("en", "$1,250.50", 125_050, "USD");
        money("en", "1.5k", 150_000, "");
        money("en", "USD 60", 6_000, "USD");
        money("ja", "15万円", 15_000_000, "JPY");
        money("ja", "￥3,000", 300_000, "JPY");
        money("zh-Hans", "¥1,200", 120_000, "CNY");
        money("zh-Hans", "3千元", 300_000, "CNY");
        money("es", "1.200,50 €", 120_050, "EUR");
        money("es", "1.500 €", 150_000, "EUR");
        money("fr", "1 200,50 €", 120_050, "EUR");
        money("pt-BR", "R$ 1.500", 150_000, "BRL");
    }

    #[test]
    fn things_are_counted_with_their_unit() {
        let count = |lang: &str, text: &str, value: i128, unit: &str| assert_eq!(first(lang, text), (value, Kind::Count(unit.into())), "{text}");
        count("ko", "3장", 3000, "장");
        count("ko", "3개월", 3000, "개월");
        count("en", "2.5h", 2500, "h");
        count("en", "12 pages", 12000, "pages");
        count("ja", "3枚", 3000, "枚");
        count("zh-Hans", "2个小时", 2000, "个小时");
        count("es", "4 horas", 4000, "horas");
        count("fr", "2,5 heures", 2500, "heures");
        count("pt-BR", "10 páginas", 10000, "páginas");
        assert_eq!(first("ko", "10%"), (10_000, Kind::Percent));
        assert_eq!(first("en", "3 kg"), (3000, Kind::Bare));
        let span = tokens("ko", "", "2~3회");
        assert_eq!((span.len(), span[0].value, span[0].span, &span[0].kind), (1, 3000, true, &Kind::Count("회".into())));
    }

    #[test]
    fn days_without_a_year_are_the_nearest() {
        let next = |lang: &str, text: &str| days(lang, today(), Near::Next, text).into_iter().map(|d| (d.date, d.doubt)).collect::<Vec<_>>();
        let sure = |d: &str| vec![(d.to_string(), false)];
        assert_eq!(next("ko", "1월 15일까지"), sure("2027-01-15"));
        assert_eq!(next("ko", "12월 29일"), sure("2026-12-29"));
        assert_eq!(next("ko", "이달 말일"), sure("2026-12-31"));
        assert_eq!(next("ko", "다음 달 말"), sure("2027-01-31"));
        assert_eq!(next("ko", "2월 29일까지"), vec![("2028-02-29".into(), true)]);
        assert_eq!(next("ko", "2월 30일"), vec![]);
        // 2026-12-29 is a Tuesday.
        assert_eq!(next("ko", "금요일까지"), sure("2027-01-01"));
        assert_eq!(next("ko", "다음 주 월요일"), sure("2027-01-04"));
        assert_eq!(next("en", "by Monday"), sure("2027-01-04"));
        assert_eq!(next("zh-Hans", "下周五之前"), sure("2027-01-08"));
        assert_eq!(next("ja", "1月末まで"), sure("2027-01-31"));
        assert_eq!(next("en", "end of February"), sure("2027-02-28"));
        assert_eq!(next("ko", "15일까지"), sure("2027-01-15"));
        assert_eq!(next("ko", "2027. 3. 2."), sure("2027-03-02"));
        assert_eq!(next("en", "by Jan 15"), sure("2027-01-15"));
        assert_eq!(next("en", "1/15"), sure("2027-01-15"));
        assert_eq!(next("en", "15th of March, 2027"), sure("2027-03-15"));
        assert_eq!(next("es", "antes del 15 de enero"), sure("2027-01-15"));
        assert_eq!(next("fr", "avant le 1er février"), sure("2027-02-01"));
        assert_eq!(next("pt-BR", "até 15/01"), sure("2027-01-15"));
        assert_eq!(next("ja", "1月15日まで"), sure("2027-01-15"));
        assert_eq!(next("zh-Hans", "下个月底之前"), sure("2027-01-31"));
        let last = |text: &str| days("ko", today(), Near::Last, text).into_iter().map(|d| (d.date, d.doubt)).collect::<Vec<_>>();
        assert_eq!(last("12/30"), vec![("2025-12-30".into(), true)]);
        assert_eq!(last("12/28"), sure("2026-12-28"));
        assert_eq!(last("12.28"), sure("2026-12-28"));
    }

    #[test]
    fn hours_between_two_times() {
        let span = |text: &str| hours(text).first().map(|h| h.value);
        assert_eq!(span("촬영 오후 2시~5시"), Some(3000));
        assert_eq!(span("11시~2시"), Some(3000));
        assert_eq!(span("22:00~02:00"), Some(4000));
        assert_eq!(span("오전 11시~2시"), Some(3000));
        assert_eq!(span("10시~10시"), Some(12000));
        assert_eq!(span("09:00~09:00"), Some(24000));
        assert_eq!(span("오후 2시~오후 2시"), Some(24000));
        assert_eq!(span("9:00-18:30"), Some(9500));
        assert_eq!(span("2-5pm"), Some(3000));
        assert_eq!(span("오후 2시 반부터 4시"), Some(1500));
        assert_eq!(span("2-3회"), None);
    }

    #[test]
    fn numbers_in_words() {
        assert_eq!(worded("메뉴판 두 장"), [2000]);
        assert_eq!(worded("three pages"), [3000]);
        assert_eq!(worded("세금"), Vec::<i128>::new());
    }
}
