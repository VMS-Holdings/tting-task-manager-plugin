//! Days, times and how long, read from words in seven languages without a model. What cannot be read is left empty, never guessed.
use crate::clock;
use chrono::{Datelike, Duration, NaiveDate, NaiveDateTime, Timelike, Weekday};

#[derive(Debug, Default, Clone, PartialEq)]
pub struct When {
    pub start: Option<NaiveDateTime>,
    pub end: Option<NaiveDateTime>,
    /// False when a part was guessed or could not be read, so that the person looks at it.
    pub sure: bool,
    /// The words ask for longer than the permit may last.
    pub over: bool,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Part {
    Dawn,
    Morning,
    Midday,
    Afternoon,
    Night,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Clock {
    hour: i64,
    minute: i64,
    /// Written as `02:00`, which is never the afternoon.
    exact: bool,
    /// The time something ends.
    until: bool,
    /// "around two", "after two".
    about: bool,
}

#[derive(Debug, Clone, PartialEq)]
enum What {
    Day(i64),
    On(Option<NaiveDate>),
    /// A day of a month that is not named.
    Date(i64),
    Month(i64),
    Week(Weekday),
    Weeks(i64),
    /// `next Friday`, which people mean in two ways.
    Next,
    InWeeks(i64),
    /// The day after the one the work begins.
    Following,
    /// A day that already was. Only what happened then is told, not when to work.
    Past,
    /// A day that is not one day, such as `next month`.
    Someday,
    /// The part of the day, and whether it can stand behind the hour.
    Part(Part, bool),
    Clock(Clock),
    /// `3h` with nothing that tells whether it is a time or how long.
    Either(i64, i64),
    Now,
    /// Minutes from now.
    Ahead(i64),
    /// Minutes.
    Long(i64),
    /// A word for `until`. True when it can only mean time.
    Till(bool),
    /// How long, or until when, in words that name no time.
    Loose,
    /// Nothing around this can be trusted.
    Unread,
}

impl What {
    fn is_day(&self) -> bool {
        use What::*;
        matches!(self, Day(_) | On(_) | Date(_) | Month(_) | Week(_) | Weeks(_) | Next | InWeeks(_) | Following | Past | Someday)
    }
}

#[derive(Debug, Clone)]
struct Bit {
    from: usize,
    to: usize,
    what: What,
}

const DAY: i64 = 24 * 60;

// ---------- words ----------

const DAYS: &[(i64, &[&str])] = &[
    (4, &["그글피"]),
    (3, &["글피", "しあさって", "明々後日", "大后天"]),
    (2, &["내일모레", "내일 모레", "모레", "day after tomorrow", "明後日", "あさって", "后天", "後天", "pasado mañana", "après-demain", "après demain", "depois de amanhã"]),
    (1, &["내일", "명일", "tomorrow", "明日", "あした", "明天", "明早", "mañana", "demain", "amanhã"]),
    (0, &["오늘", "금일", "today", "本日", "今日", "今天", "hoy", "aujourd'hui", "aujourd’hui", "hoje"]),
];

const FOLLOWING: &[&str] = &["다음 날", "다음날", "이튿날", "익일", "next day", "following day", "翌日", "翌朝", "第二天", "次日", "día siguiente", "lendemain", "dia seguinte"];

const PAST: &[&str] = &[
    "어제", "그저께", "그제", "엊그제", "지난주", "지난 주", "지난달", "지난 달", "yesterday", "last week", "last month", "昨日", "一昨日", "先週", "先月", "昨天", "前天", "上周", "上星期", "上个月", "ayer", "anteayer", "semana pasada", "mes pasado", "hier", "avant-hier", "semaine dernière",
    "mois dernier", "ontem", "anteontem", "semana passada", "mês passado",
];

/// A day and a part of it in one.
const TODAY_PARTS: &[(Part, &[&str])] = &[
    (Part::Night, &["tonight", "今夜", "今晩", "今晚", "esta noche", "ce soir", "cette nuit", "esta noite", "hoje à noite"]),
    (Part::Morning, &["this morning", "今朝", "今早", "esta mañana", "ce matin", "esta manhã", "hoje de manhã"]),
    (Part::Afternoon, &["this afternoon", "this evening", "esta tarde", "cet après-midi", "cet aprem", "hoje à tarde"]),
];

const WEEK: [(Weekday, &[&str]); 7] = [
    (Weekday::Mon, &["월요일", "monday", "月曜日", "月曜", "周一", "星期一", "礼拜一", "lunes", "lundi", "segunda-feira", "segunda feira"]),
    (Weekday::Tue, &["화요일", "tuesday", "火曜日", "火曜", "周二", "星期二", "礼拜二", "martes", "mardi", "terça-feira", "terça feira"]),
    (Weekday::Wed, &["수요일", "wednesday", "水曜日", "水曜", "周三", "星期三", "礼拜三", "miércoles", "mercredi", "quarta-feira", "quarta feira"]),
    (Weekday::Thu, &["목요일", "thursday", "木曜日", "木曜", "周四", "星期四", "礼拜四", "jueves", "jeudi", "quinta-feira", "quinta feira"]),
    (Weekday::Fri, &["금요일", "friday", "金曜日", "金曜", "周五", "星期五", "礼拜五", "viernes", "vendredi", "sexta-feira", "sexta feira"]),
    (Weekday::Sat, &["토요일", "saturday", "土曜日", "土曜", "周六", "星期六", "礼拜六", "sábado", "samedi"]),
    (Weekday::Sun, &["일요일", "sunday", "日曜日", "日曜", "周日", "周天", "星期日", "星期天", "礼拜天", "domingo", "dimanche"]),
];

type ByLanguage = &'static [(&'static str, &'static [&'static str])];

/// Short names are also other words, so they count only right before a time.
const SHORT_WEEK: [(Weekday, ByLanguage); 7] = [
    (Weekday::Mon, &[("en", &["mon"]), ("es", &["lun"]), ("fr", &["lun"]), ("pt-BR", &["segunda", "seg"])]),
    (Weekday::Tue, &[("en", &["tue", "tues"]), ("es", &["mar"]), ("fr", &["mar"]), ("pt-BR", &["terça", "ter"])]),
    (Weekday::Wed, &[("en", &["wed"]), ("es", &["mié"]), ("fr", &["mer"]), ("pt-BR", &["quarta", "qua"])]),
    (Weekday::Thu, &[("en", &["thu", "thur", "thurs"]), ("es", &["jue"]), ("fr", &["jeu"]), ("pt-BR", &["quinta", "qui"])]),
    (Weekday::Fri, &[("en", &["fri"]), ("es", &["vie"]), ("fr", &["ven"]), ("pt-BR", &["sexta", "sex"])]),
    (Weekday::Sat, &[("en", &["sat"]), ("es", &["sáb"]), ("fr", &["sam"]), ("pt-BR", &["sáb"])]),
    (Weekday::Sun, &[("en", &["sun"]), ("es", &["dom"]), ("fr", &["dim"]), ("pt-BR", &["dom"])]),
];

const WEEKS: &[(i64, &[&str])] = &[
    (2, &["다다음 주", "다다음주", "week after next", "再来週", "下下周", "下下个星期", "下下星期"]),
    (
        1,
        &[
            "다음 주", "다음주", "담주", "내주", "차주", "next week", "来週", "翌週", "下周", "下个星期", "下星期", "下礼拜", "下个周", "próxima semana", "semana próxima", "semana que viene", "semaine prochaine", "semana que vem",
        ],
    ),
    (0, &["이번 주", "이번주", "금주", "this week", "今週", "本周", "这周", "这个星期", "这星期", "本星期", "esta semana", "cette semaine"]),
];

const MONTH_WORDS: &[(i64, &[&str])] = &[
    (1, &["다음 달", "다음달", "내달", "next month", "来月", "下个月", "下月", "próximo mes", "mes que viene", "mes próximo", "mois prochain", "próximo mês", "mês que vem"]),
    (0, &["이번 달", "이번달", "이달", "this month", "今月", "本月", "这个月", "este mes", "ce mois", "este mês"]),
];

const NEXT: &[&str] = &["다음", "next", "次の", "次", "próximo", "próxima", "prochain", "prochaine", "que viene", "que vem"];

const SOMEDAY: &[&str] = &[
    "월말", "말일", "연말", "연초", "주말", "며칠", "weekend", "end of the month", "end of month", "month-end", "月末", "週末", "数日", "月底", "周末", "几天", "fin de semana", "fin de mes", "unos días", "week-end", "fin du mois", "quelques jours", "fim de semana", "fim do mês", "alguns dias",
    "few days",
];

const LOOSE: &[&str] = &[
    "하루 종일", "하루종일", "온종일", "종일", "반나절", "한나절", "몇 시간", "몇시간", "수 시간", "여러 시간", "퇴근", "점심", "all day", "whole day", "half day", "half a day", "few hours", "several hours", "some hours", "couple of hours", "lunch", "終日", "一日中", "半日", "数時間", "昼休み", "昼食",
    "全天", "整天", "一整天", "半天", "几个小时", "几小时", "午饭", "午休", "下班", "todo el día", "medio día", "unas horas", "varias horas", "algunas horas", "almuerzo", "toute la journée", "demi-journée", "quelques heures", "plusieurs heures", "déjeuner", "o dia todo", "dia inteiro",
    "algumas horas", "várias horas", "almoço",
];

const MONTHS: [&[&str]; 12] = [
    &["january", "jan", "enero", "ene", "janvier", "janv", "janeiro"],
    &["february", "feb", "febrero", "février", "févr", "fevereiro", "fev"],
    &["march", "mar", "marzo", "mars", "março"],
    &["april", "apr", "abril", "abr", "avril", "avr"],
    &["may", "mayo", "mai", "maio"],
    &["june", "jun", "junio", "juin", "junho"],
    &["july", "jul", "julio", "juillet", "juil", "julho"],
    &["august", "aug", "agosto", "ago", "août"],
    &["september", "sep", "sept", "septiembre", "septembre", "setembro", "set"],
    &["october", "oct", "octubre", "octobre", "outubro", "out"],
    &["november", "nov", "noviembre", "novembre", "novembro"],
    &["december", "dec", "diciembre", "dic", "décembre", "déc", "dezembro", "dez"],
];

/// `de la mañana` is a part of the day, `mañana` alone is tomorrow.
const PARTS: &[(Part, &[&str])] = &[
    (Part::Dawn, &["새벽", "早朝", "未明", "凌晨", "de la madrugada", "da madrugada", "de madrugada"]),
    (
        Part::Morning,
        &["오전", "아침", "午前", "朝", "上午", "早上", "de la mañana", "por la mañana", "a la mañana", "da manhã", "de manhã", "pela manhã", "du matin", "in the morning", "a.m.", "am"],
    ),
    (Part::Midday, &["낮", "昼", "中午"]),
    (
        Part::Afternoon,
        &[
            "오후", "저녁", "午後", "夕方", "下午", "傍晚", "de la tarde", "por la tarde", "a la tarde", "da tarde", "à tarde", "de l'après-midi", "de l’après-midi", "du soir", "in the afternoon", "in the evening", "p.m.", "pm",
        ],
    ),
    (Part::Night, &["밤", "夜", "深夜", "晚上", "夜里", "晩", "de la noche", "por la noche", "a la noche", "da noite", "à noite", "de la nuit", "at night"]),
];

/// Only right behind a day: `tomorrow night`, but not `the night crew`.
const PLAIN_PARTS: &[(Part, &[&str])] = &[
    (Part::Morning, &["morning", "matin"]),
    (Part::Afternoon, &["afternoon", "evening", "après-midi", "soir"]),
    (Part::Night, &["night", "nuit"]),
];

const NOON: &[&str] = &["정오", "noon", "正午", "mediodía", "midi", "meio-dia", "meio dia"];
const MIDNIGHT: &[&str] = &["자정", "midnight", "午夜", "零点", "medianoche", "minuit", "meia-noite", "meia noite"];

const NOW: &[&str] = &[
    "지금부터", "이제부터", "今から", "从现在", "现在开始", "desde ahora", "a partir de ahora", "dès maintenant", "à partir de maintenant", "a partir de agora", "desde agora", "starting now", "from now", "right now",
];

const TILL: &[&str] = &["until", "till", "til", "hasta", "jusqu'à", "jusqu’à", "jusqu'au", "jusqu’au", "até", "直到"];
const TILL_WEAK: &[&str] = &["by", "before", "through", "ending at", "ends at", "antes de", "antes das", "avant", "termina a las", "termina às", "到", "至"];

const HALF_HOUR: &[&str] = &["half an hour", "half hour", "half-hour", "半時間", "半小时", "半个小时", "media hora", "demi-heure", "meia hora"];

/// In front of how long.
const LONG_BEFORE: &[&str] = &["for", "during", "por", "durante", "pendant", "durant", "pour", "sur"];
/// In front of a time.
const AT_BEFORE: &[&str] = &["at", "las", "la", "à", "às", "as", "das", "dès", "desde", "jusqu'à", "jusqu’à", "until", "till", "til", "to", "from", "até", "by", "before", "after", "avant", "après", "vers"];
/// The same, for a number with nothing behind it.
const AT_ALONE: &[&str] = &["at", "las", "às", "das", "from", "until", "till", "til", "by", "before", "after", "até"];
const EVERY: &[&str] = &["every", "each", "cada", "toutes", "tous", "todas", "todos"];
const EVERY_AFTER: &[&str] = &["마다", "간격", "ごと", "おき", "毎", "間隔", "间隔", "一次"];
const IN_BEFORE: &[&str] = &["in", "dans", "after", "dentro", "daqui"];
const LATER: &[&str] = &["뒤", "후", "있다가", "이따가", "後", "之后", "以后", "后", "later", "from now", "después", "más tarde", "plus tard", "depois", "mais tarde"];
const AGO: &[&str] = &["전", "前", "之前", "以前", "ago", "earlier", "before", "antes", "plus tôt", "atrás"];
/// No more and no less than what is said would be a guess.
const ABOUT_LONG: &[&str] = &["이상", "이내", "미만", "넘게", "以上", "以内", "以下", "未満", "or more", "o más", "ou plus", "ou mais", "之内", "内", "안에", "내에"];
const LASTING: &[&str] = &["동안", "간", "짜리", "間"];

const HALF: &[&str] = &["반", "半", "and a half", "y media", "et demie", "et demi", "e meia"];
const AND: &[&str] = &["and", "y", "et", "e", "과", "と", "、", "又"];

/// Between the first and the second time.
const LINK_SIGNS: &[char] = &['~', '-', '→'];
const LINKS: &[&str] = &["to", "until", "till", "til", "through", "a", "à", "às", "al", "hasta", "até", "jusqu'à", "jusqu’à", "and", "y", "et", "e", "by"];
const LINKS_GLUED: &[&str] = &["부터", "에서", "까지", "から", "より", "まで", "到", "至", "开始"];
/// What may stand between the pieces of one time.
const GLUE: &[&str] = &[
    "at", "on", "the", "of", "from", "between", "las", "la", "los", "el", "a", "à", "às", "as", "das", "de", "del", "des", "les", "le", "du", "o", "no", "na", "do", "da", "entre", "desde", "por", "around", "about", "after", "vers", "après", "dès", "에", "의", "은", "는", "엔", "에는", "부터",
    "은요", "약", "の", "は", "に", "から", "的", "从", "在", "约", "開始", "in", "para",
];

// ---------- letters ----------

/// Letters of languages that write spaces between words. Korean ones are not among them.
fn spaced(c: char) -> bool {
    c.is_alphabetic() && (c as u32) < 0x2e80
}

fn hangul(c: char) -> bool {
    ('가'..='힣').contains(&c)
}

fn first(s: &str) -> Option<char> {
    s.chars().next()
}

/// What follows the longest of the words, with a space before it or not. A word of letters must end there.
fn after<'a>(s: &'a str, words: &[&str]) -> Option<&'a str> {
    let s = s.trim_start_matches(' ');
    let ends = |w: &str, rest: &str| !w.chars().next_back().is_some_and(spaced) || !first(rest).is_some_and(spaced);
    words.iter().filter_map(|w| s.strip_prefix(w).filter(|rest| ends(w, rest))).min_by_key(|rest| rest.len())
}

fn one<'a, T: Copy>(s: &'a str, of: &[(T, &[&str])]) -> Option<(T, &'a str)> {
    of.iter().filter_map(|(x, words)| Some((*x, after(s, words)?))).min_by_key(|(_, rest)| rest.len())
}

fn last_word(s: &str) -> &str {
    let s = s.trim_end_matches(' ');
    let from = s.char_indices().rev().take_while(|(_, c)| spaced(*c) || *c == '\'' || *c == '’').last().map_or(s.len(), |(i, _)| i);
    &s[from..]
}

/// Another way to write the same signs, one letter for one.
fn plain(c: char) -> char {
    match c {
        '０'..='９' => char::from(b'0' + (c as u32 - '０' as u32) as u8),
        '：' => ':',
        '〜' | '～' | '∼' => '~',
        '–' | '—' | '−' | '‐' | '‑' | '－' => '-',
        '\u{a0}' | '\u{202f}' | '\u{3000}' | '\t' => ' ',
        c => c,
    }
}

/// Only spaces, signs and small words.
fn clean(gap: &str) -> bool {
    gap.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).all(|w| GLUE.contains(&w))
}

fn is_link(gap: &str) -> bool {
    gap.contains(LINK_SIGNS) || LINKS_GLUED.iter().any(|w| gap.contains(w)) || gap.split(|c: char| !(c.is_alphanumeric() || c == '\'' || c == '’')).any(|w| LINKS.contains(&w))
}

/// Latin letters say nothing about the language, but a few words do.
fn language(text: &str, lang: &str) -> &'static str {
    let any = |from: char, to: char| text.chars().any(|c| (from..=to).contains(&c));
    if text.chars().any(hangul) {
        return "ko";
    }
    if any('ぁ', 'ヿ') {
        return "ja";
    }
    if any('\u{4e00}', '\u{9fff}') {
        return if lang == "ja" { "ja" } else { "zh-Hans" };
    }
    let known: [(&'static str, &[&str]); 4] = [
        ("en", &["tomorrow", "today", "tonight", "at", "the", "for", "from", "until", "next"]),
        ("es", &["mañana", "hoy", "las", "hasta", "el", "próximo", "próxima"]),
        ("fr", &["demain", "aujourd", "à", "heures", "le", "prochaine", "prochain", "pendant"]),
        ("pt-BR", &["amanhã", "hoje", "às", "até", "das", "duas", "uma", "dia"]),
    ];
    let words: Vec<&str> = text.split(|c: char| !c.is_alphabetic()).collect();
    let hits = |l: &(&'static str, &[&str])| (words.iter().filter(|w| l.1.contains(w)).count(), l.0 == lang);
    known.iter().rev().max_by_key(|l| hits(l)).map_or("en", |l| l.0)
}

// ---------- numbers ----------

struct Figure<'a> {
    n: i64,
    /// Digits behind a point.
    part: Option<&'a str>,
    /// Written with digits.
    digits: bool,
    rest: &'a str,
}

const SPELLED: &[(i64, &[&str])] = &[
    (1, &["one", "un", "una", "une", "um", "uma"]),
    (2, &["two", "dos", "deux", "dois", "duas"]),
    (3, &["three", "tres", "trois", "três"]),
    (4, &["four", "cuatro", "quatre", "quatro"]),
    (5, &["five", "cinco", "cinq"]),
    (6, &["six", "seis"]),
    (7, &["seven", "siete", "sept", "sete"]),
    (8, &["eight", "ocho", "huit", "oito"]),
    (9, &["nine", "nueve", "neuf", "nove"]),
    (10, &["ten", "diez", "dix", "dez"]),
    (11, &["eleven", "once", "onze"]),
    (12, &["twelve", "doce", "douze", "doze"]),
    (15, &["fifteen", "quince", "quinze"]),
    (20, &["twenty", "veinte", "vingt", "vinte"]),
    (30, &["thirty", "treinta", "trente", "trinta"]),
    (45, &["forty-five", "cuarenta y cinco", "quarante-cinq", "quarenta e cinco"]),
];

const COUNTED: &[(i64, &[&str])] = &[
    (12, &["열두"]), (11, &["열한"]), (20, &["스무"]), (10, &["열"]), (1, &["한"]), (2, &["두"]), (3, &["세"]), (4, &["네"]), (5, &["다섯"]), (6, &["여섯"]), (7, &["일곱"]), (8, &["여덟"]), (9, &["아홉"]),
];

const DAY_COUNTS: &[(i64, &[&str])] = &[
    (1, &["하루"]), (2, &["이틀"]), (3, &["사흘"]), (4, &["나흘"]), (5, &["닷새"]), (6, &["엿새"]), (7, &["이레"]), (10, &["열흘"]), (15, &["보름"]),
];

/// `三十一`, `이십`: a number below a hundred in signs.
fn signs<'a>(s: &'a str, ones: &str, ten: char) -> Option<(i64, &'a str)> {
    let digit = |c: char| if c == '两' { Some(2) } else { ones.chars().position(|x| x == c).map(|i| i as i64 + 1) };
    let end = s.find(|c: char| digit(c).is_none() && c != ten).unwrap_or(s.len());
    let (word, rest) = s.split_at(end);
    let n = match word.split_once(ten) {
        Some((a, b)) => (if a.is_empty() { Some(1) } else { single(a, digit) })? * 10 + if b.is_empty() { 0 } else { single(b, digit)? },
        None => single(word, digit)?,
    };
    Some((n, rest))
}

fn single(s: &str, digit: impl Fn(char) -> Option<i64>) -> Option<i64> {
    let mut all = s.chars();
    let c = all.next()?;
    all.next().is_none().then(|| digit(c)).flatten()
}

fn digits(s: &str) -> Option<(i64, &str)> {
    let end = s.find(|c: char| !c.is_ascii_digit()).unwrap_or(s.len());
    (1..=4).contains(&end).then(|| (s[..end].parse().unwrap_or(0), &s[end..]))
}

/// The number that begins here, with digits or in words. `before` is what stands in front.
fn figure<'a>(s: &'a str, before: &str) -> Option<Figure<'a>> {
    let previous = before.chars().next_back();
    if first(s)?.is_ascii_digit() {
        let (n, rest) = digits(s)?;
        let part = rest.strip_prefix(['.', ',']).map(|r| &r[..r.find(|c: char| !c.is_ascii_digit()).unwrap_or(r.len())]).filter(|p| !p.is_empty());
        let rest = part.map_or(rest, |p| &rest[1 + p.len()..]);
        return Some(Figure { n, part, digits: true, rest });
    }
    let word = |n: i64, rest: &'a str| Some(Figure { n, part: None, digits: false, rest });
    if first(s).is_some_and(spaced) {
        if let Some((n, rest)) = one(s, SPELLED) {
            return word(n, rest);
        }
        let rest = after(s, &["a", "an"])?;
        return after(rest, &["hour", "week"]).and_then(|_| word(1, rest));
    }
    let next = |rest: &str, units: &[&str]| units.iter().any(|u| rest.trim_start().starts_with(u));
    if hangul(first(s)?) {
        if previous.is_some_and(hangul) {
            return None;
        }
        if let Some((n, rest)) = one(s, COUNTED).filter(|(_, rest)| next(rest, &["시", "주 ", "주일"])) {
            return word(n, rest);
        }
        let (n, rest) = signs(s, "일이삼사오육칠팔구", '십')?;
        let lasting = |unit: &str| rest.trim_start().strip_prefix(unit).is_some_and(|r| next(r, &["뒤", "후", "간", "동안"]));
        return (n >= 10 && next(rest, &["시", "분"]) || lasting("일") || lasting("주") || next(rest, &["주일"])).then(|| word(n, rest)).flatten();
    }
    if previous == Some('第') {
        return None;
    }
    let (n, rest) = signs(s, "一二三四五六七八九", '十')?;
    word(n, rest)
}

// ---------- reading ----------

struct Reader<'a> {
    text: &'a str,
    lang: &'static str,
    today: NaiveDate,
    bits: Vec<Bit>,
    /// Where the piece that is being read began.
    begun: usize,
}

impl<'a> Reader<'a> {
    fn at(&self, rest: &str) -> usize {
        self.text.len() - rest.len()
    }

    fn push(&mut self, what: What, rest: &str) {
        self.bits.push(Bit { from: self.begun, to: self.at(rest), what });
    }

    fn day(&mut self, what: What, rest: &'a str) -> &'a str {
        match after(rest, &["까지", "まで", "为止"]) {
            // `until tomorrow` with no hour: neither the end nor the day of the start.
            Some(r) => {
                self.push(What::Unread, r);
                r
            }
            None => {
                self.push(what, rest);
                rest
            }
        }
    }

    /// The gap from the last piece to here holds only a word such as `to`.
    fn follows_clock(&self, from: usize) -> bool {
        let last = self.bits.iter().rev().find(|b| !matches!(b.what, What::Part(..) | What::Till(_)));
        let end = self.bits.iter().rev().find(|b| !matches!(b.what, What::Till(_))).map_or(0, |b| b.to);
        last.is_some_and(|b| matches!(b.what, What::Clock(_) | What::Either(..))) && {
            let gap = &self.text[end.min(from)..from];
            is_link(gap) && gap.split(|c: char| !(c.is_alphanumeric() || c == '\'' || c == '’')).filter(|w| !w.is_empty()).all(|w| LINKS.contains(&w) || LINKS_GLUED.contains(&w) || GLUE.contains(&w))
        }
    }

    fn read(mut self) -> Vec<Bit> {
        let mut rest = self.text;
        while let Some(c) = first(rest) {
            let before = &self.text[..self.at(rest)];
            self.begun = before.len();
            let previous = before.chars().next_back();
            let glued = spaced(c) && previous.is_some_and(spaced) || hangul(c) && previous.is_some_and(hangul) && self.bits.last().is_none_or(|b| b.to != before.len());
            let read = if glued || c == ' ' { None } else { self.word(rest, before).or_else(|| self.number(rest, before)) };
            rest = match read {
                Some(r) => r,
                // The rest of a number is not a number of its own.
                None if c.is_ascii_digit() => rest.trim_start_matches(|c: char| c.is_ascii_digit()),
                None => &rest[c.len_utf8()..],
            };
        }
        self.bits
    }

    // ---------- words ----------

    fn word(&mut self, s: &'a str, before: &str) -> Option<&'a str> {
        if let Some((part, r)) = one(s, TODAY_PARTS) {
            self.push(What::Day(0), r);
            self.push(What::Part(part, false), r);
            return Some(r);
        }
        if let Some((n, r)) = one(s, DAY_COUNTS) {
            let what = if let Some(r) = after(r, LATER) {
                return Some(self.day(What::Day(n), r));
            } else if after(r, AGO).is_some() || after(r, ABOUT_LONG).is_some() {
                What::Someday
            } else if n > 1 || after(r, LASTING).is_some() {
                What::Long(n * DAY)
            } else {
                What::Loose
            };
            self.push(what, r);
            return Some(r);
        }
        let found = [(What::Loose, LOOSE), (What::Someday, SOMEDAY), (What::Past, PAST), (What::Now, NOW), (What::Long(30), HALF_HOUR)];
        if let Some((what, r)) = found.into_iter().filter_map(|(what, words)| Some((what, after(s, words)?))).min_by_key(|x| x.1.len()) {
            self.push(what, r);
            return Some(r);
        }
        if let Some(r) = after(s, &["now"]).filter(|r| after(r, &["until", "till", "to"]).is_some()) {
            self.push(What::Now, r);
            return Some(r);
        }
        if let Some((part, r)) = one(s, PARTS).filter(|(_, r)| !s.starts_with(['낮', '밤', '아', '저']) || !first(r).is_some_and(hangul) || after(r, &["에", "부터", "까지", "의"]).is_some()) {
            return Some(self.part(part, s, r));
        }
        if self.bits.last().is_some_and(|b| b.what.is_day() && clean(&self.text[b.to..before.len()]))
            && let Some((part, r)) = one(s, PLAIN_PARTS)
        {
            return Some(self.part(part, s, r));
        }
        let every = EVERY.contains(&last_word(before)) || ["每", "毎週", "매주", "매주 "].iter().any(|w| before.ends_with(w));
        if let Some((n, r)) = one(s, WEEKS) {
            self.push(What::Weeks(n), r);
            // `下周五` shares one sign between the week and the day.
            let day = "一二三四五六日天".chars().position(|c| r.starts_with(c)).filter(|_| self.lang == "zh-Hans");
            return Some(match day {
                Some(i) => {
                    let r = &r['一'.len_utf8()..];
                    self.push(What::Week(WEEK[i.min(6)].0), r);
                    r
                }
                None => r,
            });
        }
        if let Some((n, r)) = one(s, MONTH_WORDS) {
            self.push(What::Month(n), r);
            return Some(r);
        }
        if let Some(r) = after(s, FOLLOWING) {
            return Some(self.day(What::Following, r));
        }
        if let Some((n, r)) = one(s, DAYS) {
            return Some(self.day(What::Day(n), r));
        }
        if let Some((d, r)) = one(s, &WEEK) {
            return Some(self.day(if every { What::Someday } else { What::Week(d) }, r));
        }
        if let Some((d, r)) = self.short_week(s) {
            return Some(self.day(What::Week(d), r));
        }
        if let Some(r) = after(s, NOON) {
            return Some(self.clock(12, 0, true, r));
        }
        if let Some(r) = after(s, MIDNIGHT) {
            return Some(self.clock(24, 0, true, r));
        }
        if let Some(r) = after(s, TILL) {
            self.push(What::Till(true), r);
            return Some(r);
        }
        if let Some(r) = after(s, TILL_WEAK) {
            self.push(What::Till(false), r);
            return Some(r);
        }
        if let Some(r) = after(s, NEXT) {
            self.push(What::Next, r);
            return Some(r);
        }
        // `Dec 31`. A short name of a month alone is any other word.
        let (m, r) = self.month(s)?;
        let (d, r) = digits(r.trim_start()).filter(|(d, _)| (1..=31).contains(d))?;
        let r = after(r, &["st", "nd", "rd", "th"]).unwrap_or(r);
        Some(self.dated(m, d, r))
    }

    fn part(&mut self, part: Part, word: &str, rest: &'a str) -> &'a str {
        if let Some(r) = after(rest, &["까지", "まで"]) {
            self.push(What::Loose, r);
            return r;
        }
        self.push(What::Part(part, first(word).is_some_and(spaced)), rest);
        rest
    }

    fn short_week<'s>(&self, s: &'s str) -> Option<(Weekday, &'s str)> {
        SHORT_WEEK.iter().find_map(|(d, of)| {
            let words = of.iter().find(|(l, _)| *l == self.lang)?.1;
            let r = after(s, words)?;
            let next = r.trim_start_matches(['.', ',', ' ']);
            (first(next).is_some_and(|c| c.is_ascii_digit()) || after(next, &["at", "from", "a las", "de las", "às", "das", "à", "de", "que vem", "da próxima", "da semana"]).is_some()).then_some((*d, r))
        })
    }

    fn month<'s>(&self, s: &'s str) -> Option<(i64, &'s str)> {
        let other = |w: &&str| match self.lang {
            "pt-BR" => false,
            "es" => ["set", "out"].contains(w),
            _ => ["set", "out", "ago", "ene", "dez", "abr"].contains(w),
        };
        MONTHS.iter().enumerate().find_map(|(i, names)| {
            let names: Vec<&str> = names.iter().copied().filter(|w| !other(w)).collect();
            Some((i as i64 + 1, after(s, &names)?.trim_start_matches('.')))
        })
    }

    /// A day of a month, with the year when it stands behind. Without one it is the next such day.
    fn dated(&mut self, month: i64, day: i64, rest: &'a str) -> &'a str {
        let behind = rest.trim_start_matches([',', ' ']);
        let behind = after(behind, &["de", "del"]).unwrap_or(behind).trim_start();
        if let Some((y, r)) = digits(behind).filter(|(y, r)| (2000..2100).contains(y) && !r.starts_with(':')) {
            return self.day(What::On(date(y, month, day)), r);
        }
        let this = i64::from(self.today.year());
        let next = date(this, month, day).and_then(|d| if d < self.today { date(this + 1, month, day).or(Some(d)) } else { Some(d) });
        self.day(What::On(next), rest)
    }

    // ---------- numbers ----------

    fn number(&mut self, s: &'a str, before: &str) -> Option<&'a str> {
        let f = figure(s, before)?;
        if f.digits
            && let Some(r) = self.calendar(s, &f, before)
        {
            return Some(r);
        }
        if let Some((d, r)) = f.digits.then(|| self.month(after(f.rest, &["de", "of", "st", "nd", "rd", "th", "er"]).map_or(f.rest, |r| after(r, &["of"]).unwrap_or(r)))).flatten().filter(|_| (1..=31).contains(&f.n)) {
            return Some(self.dated(d, f.n, r));
        }
        let previous = last_word(before);
        if f.part.is_none() {
            // `le 5 à 14h` is a day and a time, not from five to two.
            let ordinal = after(f.rest, &["st", "nd", "rd", "th"]);
            let named = ["día", "dia"].contains(&previous) || self.lang == "es" && previous == "el" || self.lang == "fr" && previous == "le";
            if (1..=31).contains(&f.n) && (named || ordinal.is_some()) && self.closes(ordinal.unwrap_or(f.rest)) {
                return Some(self.day(What::Date(f.n), ordinal.unwrap_or(f.rest)));
            }
            if let Some(r) = self.range(&f, before) {
                return Some(r);
            }
        }
        self.unit(s, &f, before)
    }

    /// Days written with digits.
    fn calendar(&mut self, s: &'a str, f: &Figure<'a>, before: &str) -> Option<&'a str> {
        let (n, rest) = digits(s)?;
        if n > 999 {
            let full = |sep: char| {
                let (m, r) = digits(rest.strip_prefix(sep)?.trim_start())?;
                let (d, r) = digits(r.strip_prefix(sep)?.trim_start())?;
                Some((m, d, r))
            };
            let named = || {
                let (m, r) = digits(after(rest, &["년", "年"])?.trim_start())?;
                let (d, r) = digits(after(r, &["월", "月"])?.trim_start())?;
                Some((m, d, after(r, &["일", "日", "号"])?))
            };
            if let Some((m, d, r)) = ['-', '/', '.'].into_iter().find_map(full).or_else(named) {
                return Some(self.day(What::On(date(n, m, d)), r.strip_prefix('t').unwrap_or(r)));
            }
            if after(f.rest, &["h", "hrs", "hours", "시"]).is_some() {
                self.push(What::Unread, f.rest);
            }
            return Some(rest);
        }
        let coded = before.ends_with('-') || before.chars().next_back().is_some_and(spaced);
        for sep in ['/', '.', '-'] {
            let Some((b, r)) = rest.strip_prefix(sep).and_then(digits).filter(|_| !coded) else { continue };
            let (m, d) = if matches!(self.lang, "es" | "fr" | "pt-BR") { (b, n) } else { (n, b) };
            if let Some((y, r)) = r.strip_prefix(sep).and_then(digits).filter(|(y, _)| *y >= 20) {
                return Some(self.day(What::On(date(if y < 100 { y + 2000 } else { y }, m, d)), r));
            }
            let r = r.strip_prefix('.').filter(|r| !first(r).is_some_and(|c| c.is_ascii_digit())).unwrap_or(r);
            let next = r.trim_start();
            let timed = || {
                let behind = next.split_once(')').filter(|(day, _)| day.starts_with('(') && day.chars().count() < 6).map_or(next, |x| x.1.trim_start());
                r.len() > next.len() && (digits(behind).is_some_and(|(_, r)| after(r, &["시", "時", "点", "h", "am", "pm"]).is_some() || r.starts_with(':')) || one(behind, PARTS).is_some()) || next.len() > behind.len()
            };
            let fits = (1..=12).contains(&m) && (1..=31).contains(&d);
            if fits && if sep == '/' { self.closes(r) } else { timed() } {
                return Some(self.dated(m, d, r));
            }
            if sep == '/' {
                return Some(r);
            }
        }
        None
    }

    /// Nothing that is counted stands behind the number: `at 2, `, not `at 2 places`.
    fn closes(&self, rest: &str) -> bool {
        const ON: &[&str] = &[
            "to", "until", "till", "and", "for", "from", "on", "at", "in the", "of", "with", "between", "a", "à", "às", "y", "et", "e", "hasta", "jusqu'à", "jusqu’à", "até", "por", "durante", "pendant", "desde", "dès", "entre", "del", "du", "do", "de la", "da", "das", "de las", "con", "com", "avec",
            "까지", "부터", "에", "から", "まで", "に", "の", "は", "到", "至", "开始", "之前",
        ];
        let r = rest.trim_start();
        let Some(c) = first(r) else { return true };
        if !c.is_alphanumeric() {
            return !(['%', '°', '"', '/', '\'', '#', '×', '*'].contains(&c) || ['.', ','].contains(&c) && r[1..].starts_with(|c: char| c.is_ascii_digit()));
        }
        // `el 5 de 14 a 17`.
        let hours = after(r, &["de"]).is_some_and(|r| first(r.trim_start()).is_some_and(|c| c.is_ascii_digit()));
        c.is_ascii_digit() && r.len() < rest.len() || hours || after(r, ON).is_some() || after(r, NEXT).is_some() || one(r, PARTS).is_some() || one(r, DAYS).is_some() || one(r, &WEEK).is_some() || one(r, TODAY_PARTS).is_some() || one(r, WEEKS).is_some()
    }

    /// `14~17시`, `2-5pm`, `de 14 a 17 h`: the unit stands only behind the second.
    fn range(&mut self, f: &Figure<'a>, before: &str) -> Option<&'a str> {
        let head = before.trim_end();
        let coded = f.digits && before.len() > 1 && before.ends_with('-') || before.chars().next_back().is_some_and(spaced);
        if coded || f.n > 31 {
            return None;
        }
        let previous = last_word(head);
        let between = ["between", "entre"].iter().any(|w| head.ends_with(w) || head.strip_suffix(previous).is_some_and(|h| ["las", "la", "as"].contains(&previous) && h.trim_end().ends_with(w)));
        let s = f.rest.trim_start();
        let mut r = match s.strip_prefix(['~', '-']) {
            Some(r) => r,
            None => after(s, &["에서", "부터", "から", "到", "至", "to", "until", "till", "a las", "a", "à", "al", "às", "hasta las", "até as", "até às"]).or_else(|| if between { after(s, &["and", "y las", "y", "et", "e as", "e"]) } else { None })?,
        }
        .trim_start();
        let mut ahead = None;
        if let Some((part, behind)) = one(r, PARTS) {
            ahead = Some((part, Bit { from: self.at(r), to: self.at(behind), what: What::Part(part, false) }));
            r = behind.trim_start();
        }
        let start = self.at(r);
        let second = figure(r, &self.text[..start])?;
        let (kept, begun) = (self.bits.len(), self.begun);
        self.begun = start;
        let lasting = LONG_BEFORE.contains(&previous) || self.bits.iter().any(|b| matches!(b.what, What::Clock(_)));
        let led = ["from", "de", "das", "las", "desde", "às"].contains(&previous) || between || self.bits.last().is_some_and(|b| b.what.is_day() && clean(&self.text[b.to..begun]));
        let mut end = self.unit(r, &second, "to ");
        let mut got: Vec<Bit> = self.bits.drain(kept..).collect();
        self.begun = begun;
        if got.is_empty() && (led || ahead.is_some()) && second.part.is_none() && second.n <= 24 && self.closes(second.rest) {
            got.push(Bit { from: start, to: self.at(second.rest), what: What::Clock(Clock { hour: second.n, minute: 0, exact: false, until: false, about: false }) });
            end = Some(second.rest);
        }
        let end = end?;
        let what = match got.first()?.what.clone() {
            What::Clock(c) if !(lasting && r[..r.len() - end.len()].contains(['h']) && f.n <= 12 && c.hour <= 12 && !between && !led) && f.n <= 24 => {
                let first_end = self.at(f.rest);
                self.bits.push(Bit { from: begun, to: first_end, what: What::Clock(Clock { hour: f.n, minute: 0, exact: false, until: false, about: false }) });
                self.bits.extend(ahead.map(|x| x.1));
                self.bits.extend(got);
                return Some(end);
            }
            What::Clock(_) | What::Long(_) | What::Loose | What::Ahead(_) | What::Either(..) => What::Loose,
            what if what.is_day() => What::Someday,
            _ => What::Unread,
        };
        self.push(what, end);
        Some(end)
    }

    /// What the number counts.
    fn unit(&mut self, s: &'a str, f: &Figure<'a>, before: &str) -> Option<&'a str> {
        let (n, rest) = (f.n, f.rest);
        let previous = last_word(before);
        let cjk_word = !f.digits && !first(s).is_some_and(spaced) && !first(s).is_some_and(hangul);
        let joined = rest.strip_prefix('-').unwrap_or(rest);

        if let Some((d, r)) = after(rest, &["월", "月"]).and_then(|r| figure(r.trim_start(), "")).filter(|d| d.part.is_none()).map(|d| (d.n, d.rest)) {
            return Some(match after(r, &["일", "日", "号", "號"]) {
                Some(r) => self.dated(n, d, r),
                None => {
                    self.push(What::Someday, r);
                    r
                }
            });
        }
        if let Some(r) = after(rest, &["개월", "か月", "ヶ月", "个月", "months", "month", "meses", "mes", "mois", "mês", "월", "月"]) {
            self.push(What::Someday, r);
            return Some(r);
        }
        // `two and a half hours`, `两个半小时`.
        if let Some(r) = after(rest, &["and a half", "1/2", "½", "个半", "個半"]).and_then(|r| after(r, &["hours", "hour", "小时", "小時", "钟头"])) {
            return Some(self.long(n * 60 + 30, r, before));
        }
        if let Some(r) = after(joined, &["시간", "時間", "个小时", "個小時", "小时", "hours", "hour", "hrs", "hr"]) {
            return Some(self.long(minutes(f), r, before));
        }
        if let Some(r) = after(rest, &["heures", "heure", "horas", "hora", "h"]).or_else(|| rest.strip_prefix('h').filter(|r| digits(r).is_some())) {
            return Some(self.hours(f, r, before));
        }
        if let Some(r) = after(rest, &["시", "時", "时", "点", "點", "o'clock", "o’clock"]).filter(|_| f.part.is_none()) {
            let particles = ["부터", "까지", "에", "쯤", "경", "반", "정각", "이", "전", "후", "엔", "와", "과", "사이", "종료", "시작", "끝", "마감", "로"];
            if first(r).is_some_and(hangul) && !particles.iter().any(|p| r.starts_with(p)) {
                return Some(r);
            }
            // `一点` and `一時停止` are other words; a time in signs has a day, a part of it, or `from` beside it.
            let told = self.bits.last().is_some_and(|b| clean(&self.text[b.to..self.begun]) && !matches!(b.what, What::Loose)) || self.follows_clock(self.begun);
            if cjk_word && !told && after(r, &["から", "に", "半", "まで", "~", "-", "到", "至", "开始", "钟", "前", "頃", "ごろ"]).is_none() {
                return Some(r);
            }
            return Some(self.clock(n, 0, false, after(r, &["钟"]).unwrap_or(r)));
        }
        if let Some(r) = after(joined, &["분", "分钟", "分", "minutes", "minutos", "minute", "mins", "min"]) {
            return Some(self.long(if f.part.is_none() { n } else { minutes(f) / 60 }, r, before));
        }
        if let Some(r) = after(rest, &["주일", "주간", "주", "週間", "週", "周", "个星期", "星期", "weeks", "week", "semanas", "semana", "semaines", "semaine"]) {
            return Some(self.counted(n, 7, r, before));
        }
        if let Some(r) = after(joined, &["일", "日", "天", "days", "day", "días", "día", "dias", "dia", "jours", "jour"]) {
            return Some(self.counted(n, 1, r, before));
        }
        if let Some(r) = after(rest, &["号", "號"]) {
            // `2号锅炉` is a boiler.
            let next = r.trim_start();
            if self.lang == "zh-Hans" && (1..=31).contains(&n) && (next.is_empty() || figure(next, "").is_some() || one(next, PARTS).is_some() || after(next, &["从", "开始", ",", "，", "。", "("]).is_some()) {
                return Some(self.day(What::Date(n), r));
            }
            return Some(r);
        }
        if let Some((m, r)) = digits(rest.strip_prefix(':').unwrap_or_default()).filter(|(m, r)| *m < 60 && rest.len() - r.len() == 3) {
            let r = r.strip_prefix(':').and_then(digits).map_or(r, |x| x.1);
            return Some(self.clock(n, m, s.starts_with('0'), after(r, &["h", "uhr"]).unwrap_or(r)));
        }
        if f.part.is_some() {
            return None;
        }
        if after(rest, &["am", "pm", "a.m.", "p.m."]).is_some() {
            return Some(self.clock(n, 0, false, rest));
        }
        let from = self.at(s);
        let alone = AT_ALONE.contains(&previous) || self.lang == "pt-BR" && previous == "as" || n == 1 && previous == "la" && before.trim_end().ends_with(" la") || self.bits.last().is_some_and(|b| matches!(b.what, What::Till(_)) && clean(&self.text[b.to..from]));
        let half = after(rest, HALF).is_some();
        if (alone || self.follows_clock(from)) && n <= 24 && (half || self.closes(rest)) {
            return Some(self.clock(n, 0, false, rest));
        }
        None
    }

    /// `14h`, `3 horas`: a time, or how long.
    fn hours(&mut self, f: &Figure<'a>, rest: &'a str, before: &str) -> &'a str {
        let previous = last_word(before);
        let head = before.trim_end().strip_suffix(previous).unwrap_or_default().trim_end();
        let word = f.rest.trim_start().starts_with("hora");
        let ahead = IN_BEFORE.contains(&previous) && previous != "after" || previous == "de" && head.ends_with("dentro") || previous == "a" && head.ends_with("daqui");
        if ahead || LONG_BEFORE.contains(&previous) || EVERY.contains(&previous) || self.lang == "en" && f.n <= 12 || ["en", "em"].contains(&previous) {
            return self.long(minutes(f), rest, before);
        }
        let (minute, r) = digits(rest.trim_start()).filter(|(m, r)| *m < 60 && !r.starts_with([':', 'h']) && rest.len() - r.len() <= 3).unwrap_or_else(|| (f.part.filter(|p| p.len() == 2).and_then(|p| p.parse().ok()).unwrap_or(0), rest));
        if AT_BEFORE.contains(&previous) || self.follows_clock(self.begun) || ["entre", "between"].contains(&previous) || ["y", "et", "e"].contains(&previous) && self.bits.iter().any(|b| matches!(b.what, What::Clock(_) | What::Either(..))) {
            // `de 14h à 16h`: the second tells what the first is.
            if self.follows_clock(self.begun) || ["y", "et", "e"].contains(&previous) {
                for b in &mut self.bits {
                    if let What::Either(hour, minute) = b.what {
                        b.what = What::Clock(Clock { hour, minute, exact: false, until: false, about: false });
                    }
                }
            }
            return self.clock(f.n, minute, false, r);
        }
        if word && f.n <= 12 {
            return self.long(minutes(f), rest, before);
        }
        if let Some(r) = after(r, HALF) {
            self.push(What::Either(f.n, 30), r);
            return r;
        }
        self.push(What::Either(f.n, minute), r);
        r
    }

    /// How long, how often, or how far from now.
    fn long(&mut self, mut minutes: i64, rest: &'a str, before: &str) -> &'a str {
        let mut r = rest;
        if let Some(x) = after(r, HALF) {
            (minutes, r) = (minutes + 30, x);
        } else {
            let more = after(r, AND).unwrap_or(r).trim_start();
            let part = figure(more, " ").filter(|f| f.part.is_none() && f.n < 60).and_then(|f| Some((f.n, after(f.rest, &["분", "分钟", "分", "minutes", "minutos", "minute", "mins", "min"])?)));
            let glued = digits(r).filter(|(m, x)| *m < 60 && r.len() - x.len() == 2);
            if let Some((m, x)) = part.or(glued) {
                (minutes, r) = (minutes + m, x);
            }
        }
        let previous = last_word(before);
        let head = before.trim_end().strip_suffix(previous).unwrap_or_default().trim_end();
        let every = EVERY.contains(&previous) || previous == "les" && ["toutes", "tous"].iter().any(|w| head.ends_with(w)) || before.trim_end().ends_with(['每', '隔', '毎']);
        if every || after(r, EVERY_AFTER).is_some() {
            return r;
        }
        let later = after(r, LATER).filter(|x| !hangul_goes_on(r, x));
        let ahead = later.is_some() || IN_BEFORE.contains(&previous) || previous == "de" && head.ends_with("dentro") || previous == "a" && head.ends_with("daqui");
        let what = if after(r, AGO).is_some_and(|x| !hangul_goes_on(r, x)) || after(r, ABOUT_LONG).is_some() || matches!((self.lang, previous), ("es", "en") | (_, "em")) {
            What::Loose
        } else if ahead {
            r = later.unwrap_or(r);
            What::Ahead(minutes)
        } else {
            What::Long(minutes)
        };
        self.push(what, r);
        r
    }

    /// Days and weeks: `3일 뒤`, `for two weeks`, or in Korean, Japanese and Chinese also a day of the month.
    fn counted(&mut self, n: i64, days: i64, rest: &'a str, before: &str) -> &'a str {
        let unit = &self.text[..self.at(rest)];
        let previous = last_word(before);
        let head = before.trim_end().strip_suffix(previous).unwrap_or_default().trim_end();
        if EVERY.contains(&previous) || after(rest, EVERY_AFTER).is_some() || before.trim_end().ends_with(['每', '隔', '毎']) || unit.ends_with('주') && ["년", "차", "말"].iter().any(|w| rest.starts_with(w)) {
            return rest;
        }
        // `1일 2회`.
        if digits(rest.trim_start()).is_some_and(|(_, r)| ["회", "번", "回", "次"].iter().any(|w| r.starts_with(w))) {
            return rest;
        }
        let ahead = |n: i64| if days == 7 { What::InWeeks(n) } else { What::Day(n) };
        if let Some(r) = after(rest, LATER).filter(|x| !hangul_goes_on(rest, x)) {
            return self.day(ahead(n), r);
        }
        if before.ends_with('过') {
            return self.day(ahead(n), rest);
        }
        // `a week from Friday`.
        if after(rest, &["from"]).is_some() {
            self.push(What::Unread, rest);
            return rest;
        }
        if after(rest, AGO).is_some_and(|x| !hangul_goes_on(rest, x)) {
            self.push(What::Past, rest);
            return rest;
        }
        if after(rest, ABOUT_LONG).is_some() || previous == "within" {
            self.push(What::Someday, rest);
            return rest;
        }
        if IN_BEFORE.contains(&previous) || ["en", "em"].contains(&previous) || previous == "de" && head.ends_with("dentro") || previous == "a" && head.ends_with("daqui") {
            return self.day(ahead(n), rest);
        }
        if days == 1 && unit.ends_with(['일', '日']) && after(rest, LASTING).is_none() {
            if first(rest).is_some_and(|c| c == '째' || c == '目' || c == '치') {
                return rest;
            }
            return self.day(What::Date(n), rest);
        }
        self.push(What::Long(n * days * DAY), rest);
        rest
    }

    /// A time with what stands right behind it: minutes, "until", "around".
    fn clock(&mut self, hour: i64, minute: i64, exact: bool, rest: &'a str) -> &'a str {
        let mut c = Clock { hour, minute, exact, until: false, about: false };
        let mut r = rest;
        let minutes = || digits(rest.trim_start()).filter(|(m, r)| *m < 60 && (after(r, &["분", "分"]).is_some() || !rest.starts_with(' ') && self.at(rest) > 0 && self.text[..self.at(rest)].ends_with(['시', '時', '点', '时']) && after(r, &["시", "時", "点"]).is_none()));
        if minute == 0 && !exact {
            if let Some(x) = after(r, HALF) {
                (c.minute, r) = (30, x);
            } else if let Some((m, x)) = one(r, &[(15, &["一刻", "y cuarto", "et quart", "e quinze"][..]), (45, &["三刻"][..]), (-15, &["menos cuarto", "moins le quart"][..])]) {
                (c.hour, c.minute, r) = if m < 0 { (hour - 1, 60 + m, x) } else { (hour, m, x) };
            } else if let Some((m, x)) = minutes() {
                (c.minute, r) = (m, after(x, &["분", "分"]).unwrap_or(x));
            }
        }
        if !(0..=24).contains(&c.hour) || c.hour == 24 && c.minute > 0 {
            self.push(What::Unread, r);
            return r;
        }
        let end = ["까지", "전까지", "이전", "전에", "전", "에 종료", "종료", "에 끝", "끝", "마감", "まで", "までに", "終了", "前", "之前", "以前", "为止", "结束"];
        let near = ["쯤", "경", "이후", "후", "정도", "前後", "頃", "ごろ", "以降", "過ぎ", "すぎ", "左右", "以后", "之后", "后", "过"];
        if let Some(x) = after(r, &near).filter(|x| !hangul_goes_on(r, x) && !(r.starts_with(' ') && r.trim_start().starts_with('경'))) {
            (c.about, r) = (true, x);
        }
        if let Some(x) = after(r, &end).filter(|x| !hangul_goes_on(r, x) && !x.starts_with('往')) {
            (c.until, r) = (true, x);
        }
        let mut head = self.text[..self.begun].trim_end();
        while let Some(h) = ["las", "la", "das", "às", "as", "de", "the"].iter().find_map(|w| (last_word(head) == *w).then(|| head[..head.len() - w.len()].trim_end())) {
            head = h;
        }
        c.about |= ["after", "around", "about", "hacia", "sobre", "después", "depois", "vers", "après", "volta"].contains(&last_word(head)) || ["약", "大約", "约", "대략"].iter().any(|w| head.ends_with(w));
        self.push(What::Clock(c), r);
        r
    }
}

/// `전` of `전원`: the word is only the beginning of another. A particle may follow.
fn hangul_goes_on(from: &str, rest: &str) -> bool {
    let word = &from[..from.len() - rest.len()];
    word.chars().next_back().is_some_and(hangul) && first(rest).is_some_and(hangul) && !["에", "까지", "부터", "으로", "로", "이", "인", "해", "예정", "됨", "합", "할", "하"].iter().any(|p| rest.starts_with(p))
}

fn minutes(f: &Figure) -> i64 {
    f.n * 60 + f.part.and_then(|p| format!("0.{p}").parse::<f64>().ok()).map_or(0, |x| (x * 60.0).round() as i64)
}

fn date(y: i64, m: i64, d: i64) -> Option<NaiveDate> {
    NaiveDate::from_ymd_opt(y as i32, m as u32, d as u32)
}

// ---------- what it comes to ----------

/// Minutes from the beginning of the day, days to add, and whether nothing was guessed.
fn settle(c: &Clock, part: Option<Part>) -> (i64, i64, bool) {
    let hour = c.hour;
    let at = |h: i64| h * 60 + c.minute;
    match part {
        Some(Part::Dawn | Part::Morning) => (at(hour % 12 + if hour > 12 { 12 } else { 0 }), 0, true),
        Some(Part::Midday) => (at(if hour < 6 { hour + 12 } else { hour }), 0, true),
        Some(Part::Afternoon) => (at(if hour < 12 { hour + 12 } else { hour }), 0, true),
        Some(Part::Night) if hour == 12 || hour == 24 => (at(0), 1, true),
        Some(Part::Night) if hour < 6 => (at(hour), 1, true),
        Some(Part::Night) => (at(if hour < 12 { hour + 12 } else { hour }), 0, true),
        None if hour == 24 => (at(0), 1, true),
        None if (1..=6).contains(&hour) && !c.exact => (at(hour + 12), 0, false),
        None => (at(hour), 0, true),
    }
}

/// The one day the words name: none when they name no day, an error when it is not one day.
fn named_day(all: &[&What], today: NaiveDate) -> Result<Option<NaiveDate>, ()> {
    let monday = today - Duration::days(i64::from(today.weekday().num_days_from_monday()));
    let of = |f: fn(&What) -> Option<i64>| all.iter().find_map(|w| f(w));
    let weeks = of(|w| if let What::Weeks(n) | What::InWeeks(n) = w { Some(*n) } else { None });
    let month = of(|w| if let What::Month(n) = w { Some(*n) } else { None });
    let mut found: Vec<Option<NaiveDate>> = vec![];
    let mut weekday = None;
    for w in all {
        match w {
            What::Day(n) => found.push(Some(today + Duration::days(*n))),
            What::Following => found.push(Some(today + Duration::days(1))),
            What::On(d) => found.push(*d),
            What::Date(d) => {
                let ahead = month.unwrap_or(i64::from(*d < i64::from(today.day())));
                let m = i64::from(today.month0()) + ahead;
                found.push(date(i64::from(today.year()) + m / 12, m % 12 + 1, *d));
            }
            What::Week(d) if weekday.is_some_and(|x| x != *d) => return Err(()),
            What::Week(d) => weekday = Some(*d),
            _ => {}
        }
    }
    if let Some(d) = weekday {
        let on = i64::from(d.num_days_from_monday());
        let coming = monday + Duration::days(if on < i64::from(today.weekday().num_days_from_monday()) { on + 7 } else { on });
        match (weeks, found.first()) {
            (Some(n), _) => found.push(Some(monday + Duration::days(7 * n + on)).filter(|d| *d >= today)),
            (None, Some(Some(x))) if x.weekday() != d => return Err(()),
            (None, Some(_)) => {}
            // This week's or the one after it: only the same day when this week's is over.
            (None, None) if all.contains(&&What::Next) => found.push(Some(coming).filter(|d| *d > monday + Duration::days(6))),
            (None, None) => found.push(Some(coming)),
        }
    } else if found.is_empty()
        && let Some(n) = of(|w| if let What::InWeeks(n) = w { Some(*n) } else { None })
    {
        found.push(Some(today + Duration::days(7 * n)));
    }
    match found.first() {
        None if all.iter().any(|w| !matches!(w, What::Next)) => Err(()),
        None => Ok(None),
        Some(d) if d.is_none() || found.iter().any(|x| x != d) => Err(()),
        Some(d) => Ok(*d),
    }
}

/// `until` belongs to the next time, also when a day stands between them.
fn give_ends(bits: &mut Vec<Bit>, text: &str) {
    for i in 0..bits.len() {
        let What::Till(strong) = bits[i].what else { continue };
        let mut j = i + 1;
        while j < bits.len() && (bits[j].what.is_day() || matches!(bits[j].what, What::Part(..))) && clean(&text[bits[j - 1].to.min(bits[j].from)..bits[j].from]) {
            j += 1;
        }
        let near = j < bits.len() && clean(&text[bits[j - 1].to.min(bits[j].from)..bits[j].from]);
        if near && let What::Clock(c) = &mut bits[j].what {
            c.until = true;
        } else if j > i + 1 && bits[i + 1].what.is_day() {
            bits[i].what = What::Unread;
        } else if strong {
            bits[i].what = What::Loose;
        }
    }
    bits.retain(|b| !matches!(b.what, What::Till(_)));
}

struct Time {
    clock: Clock,
    part: Option<Part>,
    from: usize,
    to: usize,
}

/// The times with the part of the day each has beside it.
fn times(bits: &[Bit], text: &str) -> Vec<Time> {
    let gap = |a: usize, b: usize| clean(&text[bits[a].to.min(bits[b].from)..bits[b].from]);
    let mut used = vec![false; bits.len()];
    let mut out: Vec<Time> = vec![];
    for (i, b) in bits.iter().enumerate() {
        let What::Clock(clock) = b.what else { continue };
        let behind = match bits.get(i + 1).map(|b| &b.what) {
            Some(What::Part(p, true)) if gap(i, i + 1) => {
                used[i + 1] = true;
                Some(*p)
            }
            _ => None,
        };
        let mut before = None;
        let mut j = i;
        while j > 0 && gap(j - 1, j) {
            j -= 1;
            match &bits[j].what {
                What::Part(p, _) if !used[j] => {
                    before = Some(*p);
                    used[j] = true;
                    break;
                }
                w if w.is_day() => {}
                _ => break,
            }
        }
        // `tonight at 1 am` is still tonight.
        let part = match (before, behind) {
            (Some(Part::Night), Some(Part::Morning)) if clock.hour < 6 || clock.hour == 12 => before,
            _ => behind.or(before),
        };
        let time = Time { clock, part, from: b.from, to: if behind.is_some() { bits[i + 1].to } else { b.to } };
        // `14:00 (오후 2시)` is said twice.
        if let Some(last) = out.last_mut().filter(|l| settle(&l.clock, l.part).0 == settle(&clock, part).0 && !is_link(&text[l.to..b.from])) {
            last.clock.until |= clock.until;
            last.part = last.part.or(part);
            last.to = time.to;
            continue;
        }
        out.push(time);
    }
    // `2 to 5 pm`: what stands behind the second is meant for both, unless the first would then be later.
    if let [a, b] = &mut out[..]
        && a.part.is_none() && a.clock.hour <= 12 && !a.clock.exact && b.part.is_some() && b.to > b.from && is_link(&text[a.to..b.from])
        && bits.iter().any(|x| x.to == b.to && matches!(x.what, What::Part(_, true)) && x.from > b.from)
        && settle(&a.clock, b.part).0 < settle(&b.clock, b.part).0 + settle(&b.clock, b.part).1 * DAY
    {
        a.part = b.part;
    }
    out
}

/// Reads when and how long from words. `usual`: the hours it lasts when nobody says so. `most`: the hours it may last.
pub fn when(text: &str, now: i64, lang: &str, usual: i64, most: i64) -> When {
    let low: String = text.to_lowercase().chars().map(plain).collect();
    let now = clock::local(now).naive_local();
    let today = now.date();
    let mut bits = Reader { text: &low, lang: language(&low, lang), today, bits: vec![], begun: 0 }.read();
    give_ends(&mut bits, &low);
    let told = bits.iter().any(|b| matches!(b.what, What::Clock(_)));
    if let Some(b) = bits.iter_mut().find(|b| !told && matches!(b.what, What::Either(..)))
        && let What::Either(hour, minute) = b.what
    {
        b.what = What::Clock(Clock { hour, minute, exact: false, until: false, about: false });
    }
    for b in &mut bits {
        if let What::Either(h, m) = b.what {
            b.what = What::Long(h * 60 + m);
        }
    }
    let nothing = When::default();
    if bits.iter().any(|b| b.what == What::Unread) {
        return nothing;
    }
    let longs: Vec<i64> = bits.iter().filter_map(|b| if let What::Long(n) = b.what { Some(n) } else { None }).collect();
    let too_long = |minutes: i64| minutes > most * 60;
    let mut times = times(&bits, &low);
    let begins_now = bits.iter().any(|b| b.what == What::Now);
    let ahead = bits.iter().find_map(|b| if let What::Ahead(n) = b.what { Some(n) } else { None });
    if times.len() + usize::from(begins_now) > 2 {
        return nothing;
    }
    if let [a, b] = &times[..] {
        match (a.clock.until, b.clock.until) {
            (true, true) => return nothing,
            (true, false) => times.swap(0, 1),
            _ => {}
        }
    }
    let swapped = times.len() == 2 && times[0].from > times[1].from;

    // Which day belongs to the start and which to the end.
    let (mut early, mut late): (Vec<&What>, Vec<&What>) = (vec![], vec![]);
    for b in bits.iter().filter(|b| b.what.is_day()) {
        let to_end = match &times[..] {
            [_] if begins_now => true,
            [a, z] if !swapped => {
                let between = b.from >= a.to && b.from < z.from;
                between && is_link(&low[a.to..b.from]) || b.from >= z.to && !early.is_empty() && ["", "on", "el", "le"].contains(&low[z.to..b.from].trim())
            }
            _ => false,
        };
        if to_end { late.push(&b.what) } else { early.push(&b.what) }
    }
    // What was yesterday or is next month does not matter beside a day that can be read.
    let day_of = |mut all: Vec<&What>| {
        if all.iter().any(|w| matches!(w, What::Day(_) | What::On(_) | What::Date(_) | What::Week(_) | What::Following)) {
            all.retain(|w| !matches!(w, What::Past | What::Someday));
        }
        named_day(&all, today)
    };
    let bare_week = !early.is_empty() && early.iter().all(|w| matches!(w, What::Week(_)));
    let follows = late.contains(&&What::Following);
    let (Ok(day), Ok(last_day)) = (day_of(early), day_of(late)) else { return nothing };
    let on = |d: NaiveDate, minutes: i64| d.and_hms_opt(0, 0, 0).map(|t| t + Duration::minutes(minutes));

    let mut sure = true;
    let (begin, second) = match &times[..] {
        [] if begins_now => (now.with_second(0).and_then(|t| t.with_nanosecond(0)), None),
        [] => match ahead.filter(|_| day.is_none()) {
            Some(n) => ((now + Duration::minutes(n)).with_second(0).and_then(|t| t.with_nanosecond(0)), None),
            None => return When { sure: bits.is_empty(), over: longs.iter().any(|n| too_long(*n)), ..nothing },
        },
        [z] if begins_now => (now.with_second(0).and_then(|t| t.with_nanosecond(0)), Some(z)),
        [z] if z.clock.until => {
            let (minutes, later, _) = settle(&z.clock, z.part);
            return When { end: on(day.unwrap_or(today), minutes + later * DAY), ..nothing };
        }
        [a, more @ ..] => {
            let (minutes, later, known) = settle(&a.clock, a.part);
            sure &= known && !a.clock.about;
            let start = match day {
                None => [0, 1].into_iter().filter_map(|n| on(today + Duration::days(n), minutes)).find(|t| *t > now),
                // Said after midnight, tonight is not a day away.
                Some(d) if later > 0 && d == today && now.hour() < 6 && on(d, minutes).is_some_and(|t| t > now) => on(d, minutes),
                Some(d) => on(d, minutes + later * DAY).map(|t| if bare_week && t <= now { t + Duration::days(7) } else { t }),
            };
            sure &= start.is_some_and(|t| t > now);
            (start, more.first())
        }
    };
    let Some(begin) = begin else { return nothing };
    let loose = ahead.is_some() && !times.is_empty() || longs.len() > 1 || bits.iter().any(|b| b.what == What::Loose);
    let end = match second {
        Some(z) => {
            sure &= !z.clock.about;
            if let [a, z] = &times[..] {
                sure &= swapped || z.clock.until || is_link(&low[a.to..z.from]);
            }
            let (c, (minutes, later, _)) = (&z.clock, settle(&z.clock, z.part));
            let day = begin.date();
            // Beside its own day an hour is what it says.
            let own = if z.part.is_some() { minutes + later * DAY } else { c.hour * 60 + c.minute };
            let end = if follows {
                on(day, own + DAY)
            } else if let Some(d) = last_day {
                on(d, own).filter(|e| *e > begin)
            } else if z.part.is_some() {
                [0, DAY].into_iter().filter_map(|n| on(day, minutes + n)).find(|e| *e > begin)
            } else {
                // `9 to 5` ends in the afternoon, and what still ends before it begins ends the next day.
                let plain = c.hour * 60 + c.minute;
                let half = (c.hour <= 12 && !c.exact).then_some(plain + DAY / 2);
                let end = [Some(plain), half, Some(plain + DAY)].into_iter().flatten().filter_map(|m| on(day, m)).find(|e| *e > begin);
                // Whoever writes 14 for the start may mean five in the morning with 5.
                sure &= !(times.first().is_some_and(|a| a.clock.hour > 12) && half.is_some() && end == half.and_then(|m| on(day, m)));
                end
            };
            end.filter(|e| longs.iter().all(|n| begin + Duration::minutes(*n) == *e))
        }
        None if loose => None,
        None => Some(begin + Duration::minutes(longs.first().copied().unwrap_or(usual * 60))),
    };
    let over = end.is_some_and(|e| too_long((e - begin).num_minutes())) || second.is_none() && longs.iter().any(|n| too_long(*n));
    let end = end.filter(|e| !over && *e > begin);
    When { start: Some(begin), end, sure: sure && (end.is_some() || over), over }
}

#[cfg(test)]
#[path = "times_tests.rs"]
mod tests;
