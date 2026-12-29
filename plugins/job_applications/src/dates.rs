//! Reads the days and times people write in a posting, in the seven languages of the app.
use chrono::{Datelike, Days, Months, NaiveDate, NaiveDateTime, Weekday};
use std::ops::Range;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Day {
    Unread,
    /// Written, but there is no such day.
    Wrong,
    On(NaiveDate),
    Always,
    UntilFilled,
}

/// `check` is the end of a `check.*` key: why a person should look at the value.
#[derive(Debug, Clone, PartialEq)]
pub struct When {
    pub day: Day,
    pub time: Option<String>,
    /// Until when or how long an event goes on, as it is written.
    pub note: Option<String>,
    pub check: Option<&'static str>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Half {
    Am,
    Pm,
    Noon,
    Night,
}
use Half::{Am, Night, Noon, Pm};

#[derive(Debug, Clone, Copy, PartialEq)]
struct Clock {
    h: u32,
    min: u32,
    half: Option<Half>,
    digits: usize,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Tok {
    Day { y: Option<i32>, m: Option<u32>, d: u32, guess: bool },
    MonthEnd { y: Option<i32>, m: Option<u32>, plus: u32 },
    Plus(u64),
    Week { day: u32, short: bool },
    NextWeek,
    Time(Clock),
    Span,
    To,
    Always,
    Filled,
    Skip,
}

struct Hit {
    tok: Tok,
    at: Range<usize>,
}

/// Words are in lower case without accents; `|` parts them and a space stands for any space.
struct Words {
    lang: &'static str,
    months: [&'static str; 12],
    week: [&'static str; 7],
    week_short: [&'static str; 7],
    /// Today, tomorrow and the day after.
    plus: [&'static str; 3],
    before: &'static [(&'static str, Half)],
    after: &'static [(&'static str, Half)],
    noon: &'static str,
    midnight: &'static str,
    /// Follow the hour. `h` and its like name a length as well.
    hour: &'static str,
    /// Stand before an hour of the day, and before a length.
    at: &'static str,
    during: &'static str,
    span: &'static str,
    to: &'static str,
    next_week: &'static str,
    end_of: &'static str,
    this_end: &'static str,
    next_end: &'static str,
    always: &'static str,
    filled: &'static str,
    until: &'static str,
}

const NONE: [&str; 12] = [""; 12];
const WORDS: [Words; 7] = [
    Words {
        lang: "ko",
        months: NONE,
        week: ["월요일", "화요일", "수요일", "목요일", "금요일", "토요일", "일요일"],
        week_short: ["월", "화", "수", "목", "금", "토", "일"],
        plus: ["오늘|금일", "내일|명일", "모레|내일모레"],
        before: &[("오전|아침|새벽", Am), ("오후|저녁", Pm), ("낮", Noon), ("밤", Night)],
        after: &[],
        noon: "정오",
        midnight: "자정",
        hour: "",
        at: "",
        during: "",
        span: "시간|분간|분",
        to: "부터|에서",
        next_week: "다음 주|다다음 주|차주|내주",
        end_of: "",
        this_end: "이달 말|이달 말일|이번 달 말|이번 달 말일|금월 말|금월 말일|월말|말일",
        next_end: "다음 달 말|다음 달 말일|내달 말|내달 말일|익월 말|익월 말일",
        always: "상시|수시 채용|수시 모집",
        filled: "채용 시 마감|채용 시까지|채용 완료 시|채용될 때까지|충원 시 마감|충원 시까지|충원 완료 시|충원될 때까지",
        until: "{}까지",
    },
    Words {
        lang: "en",
        months: [
            "january|jan", "february|feb", "march|mar", "april|apr", "may", "june|jun", "july|jul", "august|aug",
            "september|sept|sep", "october|oct", "november|nov", "december|dec",
        ],
        week: ["monday", "tuesday", "wednesday", "thursday", "friday", "saturday", "sunday"],
        week_short: ["mon", "tue|tues", "wed", "thu|thur|thurs", "fri", "sat", "sun"],
        plus: ["today|tonight", "tomorrow", "the day after tomorrow|day after tomorrow"],
        before: &[("am", Am), ("pm", Pm)],
        after: &[
            ("am|a.m.|a.m|in the morning", Am),
            ("pm|p.m.|p.m|in the afternoon|in the evening", Pm),
            ("noon", Noon),
            ("midnight|at night", Night),
        ],
        noon: "noon|midday",
        midnight: "midnight",
        hour: "o'clock|h",
        at: "at|by|from|before",
        during: "for|lasts",
        span: "hours|hour|hrs|hr|h|minutes|minute|mins|min",
        to: "to|until|till|through|thru",
        next_week: "next week|next monday|next tuesday|next wednesday|next thursday|next friday|next saturday|next sunday",
        end_of: "end of|the end of",
        this_end: "end of the month|end of this month|end of month|month end|month-end",
        next_end: "end of next month",
        always: "always open|always hiring|rolling basis|rolling|ongoing|year-round|open all year|no deadline",
        filled: "until filled|until it is filled|until the position is filled|until the role is filled|until positions are filled|when filled|once filled|closes when filled",
        until: "until {}",
    },
    Words {
        lang: "ja",
        months: NONE,
        week: ["月曜日|月曜", "火曜日|火曜", "水曜日|水曜", "木曜日|木曜", "金曜日|金曜", "土曜日|土曜", "日曜日|日曜"],
        week_short: ["月", "火", "水", "木", "金", "土", "日"],
        plus: ["今日|本日", "明日|あす", "明後日|あさって"],
        before: &[("午前|朝|早朝|未明", Am), ("午後|夕方", Pm), ("昼|お昼", Noon), ("夜|深夜", Night)],
        after: &[],
        noon: "正午",
        midnight: "真夜中",
        hour: "",
        at: "",
        during: "",
        span: "時間|分間|分",
        to: "から|より",
        next_week: "来週|再来週|翌週",
        end_of: "",
        this_end: "今月末|今月末日|月末|末日|今月の終わり",
        next_end: "来月末|来月末日|翌月末",
        always: "随時|通年",
        filled: "採用決定次第|採用者決定次第|採用が決まり次第|採用次第|決まり次第|充足次第|定員に達し次第|定員になり次第|採用決定まで",
        until: "{}まで",
    },
    Words {
        lang: "zh-Hans",
        months: NONE,
        week: ["星期一|周一|礼拜一", "星期二|周二|礼拜二", "星期三|周三|礼拜三", "星期四|周四|礼拜四", "星期五|周五|礼拜五", "星期六|周六|礼拜六", "星期日|星期天|周日|周天|礼拜天"],
        week_short: ["一", "二", "三", "四", "五", "六", "日"],
        plus: ["今天|今日", "明天|明日", "后天"],
        before: &[("上午|早上|凌晨|清晨|早晨", Am), ("下午|傍晚", Pm), ("中午", Noon), ("晚上|晚|夜里|半夜|深夜", Night)],
        after: &[],
        noon: "正午|中午",
        midnight: "午夜|零点|半夜",
        hour: "",
        at: "",
        during: "",
        span: "个小时|小时|分钟",
        to: "至|到|起至|起到|从",
        next_week: "下周|下星期|下礼拜",
        end_of: "",
        this_end: "本月底|本月末|这个月底|月底|月末",
        next_end: "下月底|下月末|下个月底|下个月末",
        always: "长期招聘|长期有效|长期|常年|全年|随时|不限时间",
        filled: "招满为止|招满即止|招满截止|招到为止|招聘完成即止|额满为止|满员为止|招完为止",
        until: "到{}",
    },
    Words {
        lang: "es",
        months: [
            "enero|ene", "febrero|feb", "marzo|mar", "abril|abr", "mayo|may", "junio|jun", "julio|jul", "agosto|ago",
            "septiembre|setiembre|sept|sep", "octubre|oct", "noviembre|nov", "diciembre|dic",
        ],
        week: ["lunes", "martes", "miercoles", "jueves", "viernes", "sabado", "domingo"],
        week_short: ["lun", "mar", "mie", "jue", "vie", "sab", "dom"],
        plus: ["hoy", "manana", "pasado manana"],
        before: &[],
        after: &[
            ("am|a.m.|a. m.|de la manana|por la manana|de la madrugada", Am),
            ("pm|p.m.|p. m.|de la tarde|por la tarde", Pm),
            ("del mediodia", Noon),
            ("de la noche|por la noche", Night),
        ],
        noon: "mediodia",
        midnight: "medianoche",
        hour: "horas|hora|h|hs|hrs",
        at: "a las|a la|las|desde las|hasta las",
        during: "durante|por|duracion|duracion de",
        span: "horas|hora|h|minutos|minuto|min",
        to: "a|al|hasta",
        next_week: "la semana que viene|la proxima semana|semana proxima",
        end_of: "fin de|fines de|finales de|final de|a finales de",
        this_end: "fin de mes|fin de este mes|final de mes|final de este mes|finales de mes|finales de este mes|ultimo dia del mes|ultimo dia de este mes",
        next_end: "fin del mes que viene|final del mes que viene|finales del mes que viene|fin del proximo mes|final del proximo mes|finales del proximo mes",
        always: "convocatoria abierta|convocatoria permanente|abierto todo el ano|abierta todo el ano|todo el ano|proceso continuo|plazo abierto|sin fecha limite|de forma continua|de forma permanente|permanente",
        filled: "hasta cubrir la vacante|hasta cubrir la plaza|hasta cubrir el puesto|hasta cubrir las vacantes|hasta cubrir vacante|hasta cubrir|hasta que se cubra|al cubrir la vacante",
        until: "hasta las {}",
    },
    Words {
        lang: "fr",
        months: [
            "janvier|janv|jan", "fevrier|fevr|fev", "mars", "avril|avr", "mai", "juin", "juillet|juil", "aout",
            "septembre|sept|sep", "octobre|oct", "novembre|nov", "decembre|dec",
        ],
        week: ["lundi", "mardi", "mercredi", "jeudi", "vendredi", "samedi", "dimanche"],
        week_short: ["lun", "mar", "mer", "jeu", "ven", "sam", "dim"],
        plus: ["aujourd'hui", "demain", "apres-demain|apres demain"],
        before: &[],
        after: &[("du matin", Am), ("de l'apres-midi|du soir", Pm)],
        noon: "midi",
        midnight: "minuit",
        hour: "heures|heure|h",
        at: "a|des|vers|avant|jusqu'a|de",
        during: "pendant|duree|duree de|durant",
        span: "heures|heure|h|minutes|minute|min|mn",
        to: "a|au|jusqu'au|jusqu'a",
        next_week: "la semaine prochaine|semaine prochaine",
        end_of: "fin|fin de|la fin de|la fin",
        this_end: "fin du mois|fin de ce mois|fin de mois|la fin du mois",
        next_end: "fin du mois prochain|la fin du mois prochain",
        always: "en continu|toute l'annee|candidatures permanentes|recrutement permanent|sans date limite|en permanence",
        filled: "jusqu'a pourvoi du poste|jusqu'a pourvoi|jusqu'a ce que le poste soit pourvu|jusqu'au recrutement|des que le poste est pourvu|des que le poste sera pourvu|une fois le poste pourvu",
        until: "jusqu’à {}",
    },
    Words {
        lang: "pt-BR",
        months: [
            "janeiro|jan", "fevereiro|fev", "marco|mar", "abril|abr", "maio|mai", "junho|jun", "julho|jul", "agosto|ago",
            "setembro|set", "outubro|out", "novembro|nov", "dezembro|dez",
        ],
        week: [
            "segunda-feira|segunda", "terca-feira|terca", "quarta-feira|quarta", "quinta-feira|quinta", "sexta-feira|sexta", "sabado", "domingo",
        ],
        week_short: ["seg", "ter", "qua", "qui", "sex", "sab", "dom"],
        plus: ["hoje", "amanha", "depois de amanha"],
        before: &[],
        after: &[("da manha|de manha|da madrugada", Am), ("da tarde|de tarde|a tarde", Pm), ("da noite|a noite", Night)],
        noon: "meio-dia|meio dia",
        midnight: "meia-noite|meia noite",
        hour: "horas|hora|h|hs|hrs",
        at: "as|a|das|desde as|ate as|ate",
        during: "durante|por|duracao|duracao de",
        span: "horas|hora|h|minutos|minuto|min",
        to: "a|ao|ate|as",
        next_week: "semana que vem|na proxima semana|proxima semana",
        end_of: "fim de|final de|o fim de|o final de",
        this_end: "fim do mes|fim deste mes|final do mes|final deste mes|ultimo dia do mes",
        next_end: "fim do mes que vem|final do mes que vem|fim do proximo mes|final do proximo mes",
        always: "fluxo continuo|processo continuo|o ano todo|ano inteiro|sem prazo|permanente|continuamente|inscricoes sempre abertas",
        filled: "ate o preenchimento da vaga|ate o preenchimento das vagas|ate o preenchimento|ate preencher a vaga|ate preencher|ate a vaga ser preenchida",
        until: "até {}",
    },
];

/// One letter for one letter: lower case, no accents, plain digits, dashes and brackets.
pub fn fold(c: char) -> char {
    match c {
        '\u{ff01}'..='\u{ff5e}' => fold(char::from_u32(c as u32 - 0xfee0).unwrap_or(c)),
        '〜' | '∼' => '~',
        '–' | '—' | '−' | '‐' | '‑' | '‒' => '-',
        '’' | '‘' | 'ʼ' => '\'',
        '【' | '〔' => '[',
        '】' | '〕' => ']',
        c if c.is_whitespace() => ' ',
        c => match c.to_lowercase().next().unwrap_or(c) {
            'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            'ñ' => 'n',
            c => c,
        },
    }
}

fn wide(c: Option<&char>) -> bool {
    c.is_some_and(|c| !c.is_ascii())
}

pub fn skip_spaces(c: &[char], from: usize) -> usize {
    (from..c.len()).find(|i| c[*i] != ' ').unwrap_or(c.len().max(from))
}

/// Where `word` ends when it stands at `i` of a folded text. Latin words are found whole.
fn word_at(c: &[char], i: usize, word: &str) -> Option<usize> {
    let w: Vec<char> = word.chars().collect();
    let letter = |c: Option<&char>| c.is_some_and(char::is_ascii_alphabetic);
    if w.is_empty() || (letter(w.first()) && i > 0 && letter(c.get(i - 1))) {
        return None;
    }
    let mut at = i;
    for (k, x) in w.iter().enumerate() {
        if *x == ' ' {
            let next = skip_spaces(c, at);
            if next == at && !(wide(w.get(k - 1)) || wide(w.get(k + 1))) {
                return None;
            }
            at = next;
        } else if c.get(at) == Some(x) {
            at += 1;
        } else {
            return None;
        }
    }
    (!(letter(w.last()) && letter(c.get(at)))).then_some(at)
}

/// The end of the longest of the words parted by `|`.
pub fn any_at(c: &[char], i: usize, words: &str) -> Option<usize> {
    words.split('|').filter_map(|w| word_at(c, i, w)).max()
}

/// The app's language comes first, then Korean and English: a posting can be in another language than the app.
pub fn order(lang: &str) -> Vec<&str> {
    let mut out = vec![lang, "ko", "en"];
    out.dedup();
    if out[0] == "en" {
        out.truncate(2);
    }
    out
}

pub fn day_first(lang: &str) -> bool {
    matches!(lang, "es" | "fr" | "pt-BR")
}

/// Day and month as the app's language writes them.
pub fn short(d: NaiveDate, lang: &str) -> String {
    if day_first(lang) { format!("{}/{}", d.day(), d.month()) } else { format!("{}/{}", d.month(), d.day()) }
}

struct Scan {
    c: Vec<char>,
    words: Vec<&'static Words>,
    day_first: bool,
    english: bool,
}

impl Scan {
    fn new(text: &str, lang: &str) -> Self {
        let words = order(lang).into_iter().filter_map(|l| WORDS.iter().find(|w| w.lang == l)).collect();
        Scan { c: text.chars().map(fold).collect(), words, day_first: day_first(lang), english: lang == "en" }
    }

    fn any(&self, i: usize, pick: impl Fn(&Words) -> &str) -> Option<usize> {
        self.words.iter().find_map(|w| any_at(&self.c, i, pick(w)))
    }

    fn cjk(&self, i: usize, words: &str) -> Option<usize> {
        any_at(&self.c, i, words)
    }

    /// The longest of a list of words, with its place in the list.
    fn pick(&self, i: usize, list: impl Fn(&'static Words) -> &'static [&'static str]) -> Option<(usize, usize)> {
        self.words.iter().find_map(|w| {
            let hits = list(w).iter().enumerate().filter_map(|(n, x)| Some((n, any_at(&self.c, i, x)?)));
            hits.max_by_key(|h| h.1)
        })
    }

    fn half(&self, i: usize, list: impl Fn(&Words) -> &'static [(&'static str, Half)]) -> Option<(Half, usize)> {
        self.words.iter().find_map(|w| list(w).iter().filter_map(|(x, h)| Some((*h, any_at(&self.c, i, x)?))).max_by_key(|h| h.1))
    }

    fn ws(&self, i: usize) -> usize {
        skip_spaces(&self.c, i)
    }

    fn is(&self, i: usize, x: char) -> bool {
        self.c.get(i) == Some(&x)
    }

    /// Value, number of digits and end.
    fn num(&self, i: usize) -> Option<(u32, usize, usize)> {
        let digits = self.c.get(i..)?.iter().take_while(|c| c.is_ascii_digit()).count();
        let value = self.c[i..i + digits].iter().collect::<String>().parse().ok()?;
        Some((value, digits, i + digits))
    }

    fn small(&self, i: usize, top: u32) -> Option<(u32, usize, usize)> {
        self.num(i).filter(|(v, digits, _)| *digits <= 2 && *v <= top)
    }

    fn year(&self, i: usize) -> Option<(i32, usize)> {
        let (v, digits, e) = self.num(i)?;
        (digits == 4 && (2000..2100).contains(&v) && !self.is(e, ':')).then_some((v as i32, e))
    }

    fn to(&self, i: usize) -> Option<usize> {
        if self.is(i, '~') || self.is(i, '-') { Some(i + 1) } else { self.any(i, |w| w.to) }
    }

    fn month_name(&self, i: usize) -> Option<(u32, usize)> {
        let (m, e) = self.pick(i, |w| &w.months)?;
        Some((m as u32 + 1, e + usize::from(self.is(e, '.'))))
    }

    /// A year after a day and a month, with or without a comma or `de`.
    fn year_after(&self, e: usize) -> (Option<i32>, usize) {
        let mut j = self.ws(e + usize::from(self.is(e, ',')));
        j = self.ws(any_at(&self.c, j, "de|del|of").unwrap_or(j));
        self.year(j).map_or((None, e), |(y, k)| (Some(y), k))
    }

    /// `8 January 2027`, `8 de enero de 2027`, `1er janvier`.
    fn day_month(&self, i: usize) -> Option<(Tok, usize)> {
        let (d, _, e) = self.small(i, 99)?;
        let j = self.ws(self.ordinal(e));
        let (m, k) = self.month_name(self.ws(any_at(&self.c, j, "de|of|do").unwrap_or(j)))?;
        let (y, end) = self.year_after(k);
        Some((Tok::Day { y, m: Some(m), d, guess: false }, end))
    }

    fn ordinal(&self, e: usize) -> usize {
        ["st", "nd", "rd", "th", "er", "º", "°"].iter().find(|x| self.c[e..].starts_with(&x.chars().collect::<Vec<_>>())).map_or(e, |x| e + x.chars().count())
    }

    /// `월`, `月` with a day or the end of the month after it.
    fn month_mark(&self, i: usize, y: Option<i32>) -> Option<(Tok, usize)> {
        let (m, _, e) = self.small(i, 99)?;
        let j = self.ws(self.cjk(self.ws(e), "월|月")?);
        if let Some(end) = self.cjk(j, "말일|말|末日|末|底") {
            return Some((Tok::MonthEnd { y, m: Some(m), plus: 0 }, end));
        }
        let (d, _, e) = self.small(j, 99)?;
        let marked = self.cjk(self.ws(e), "일|日|号");
        (marked.is_some() || self.to(self.ws(e)).is_some()).then(|| (Tok::Day { y, m: Some(m), d, guess: false }, marked.unwrap_or(e)))
    }

    /// Which of two numbers is the month: the app's language says, unless only the other way round is a day.
    fn month_day(&self, a: u32, b: u32) -> (u32, u32, bool) {
        let (m, d) = if self.day_first { (b, a) } else { (a, b) };
        if m > 12 && d <= 12 && m <= 31 { (d, m, true) } else { (m, d, false) }
    }

    /// `2027-01-08`, `2027. 1. 8.`, `1/8/2027`, `1/8`, `1.8`, `01-08`.
    fn numeric(&self, i: usize) -> Option<(Tok, usize)> {
        let (a, a_digits, e) = self.num(i)?;
        let sep = *self.c.get(e).filter(|c| matches!(c, '/' | '.' | '-'))?;
        let after = |e: usize| if sep == '.' { self.ws(e + 1) } else { e + 1 };
        let (b, b_digits, e2) = self.small(after(e), 99)?;
        let third = self.is(e2, sep).then(|| self.num(after(e2))).flatten().filter(|t| t.1 <= 2 || t.1 == 4);
        let full = |y: u32| if y < 100 { y as i32 + 2000 } else { y as i32 };
        if a_digits == 4 {
            let (d, digits, end) = third.filter(|_| (2000..2100).contains(&a))?;
            let end = end + usize::from(sep == '.' && self.is(end, '.'));
            return (digits <= 2).then_some((Tok::Day { y: Some(full(a)), m: Some(b), d, guess: false }, end));
        }
        if a_digits > 2 {
            return None;
        }
        if let Some((c, digits, end)) = third.filter(|t| t.1 == 4 || t.1 == 2 || a_digits == 2) {
            let year_first = digits < 4 && a_digits == 2 && !self.day_first && !self.english;
            let (y, (m, d, guess)) = if year_first { (full(a), (b, c, false)) } else { (full(c), self.month_day(a, b)) };
            return Some((Tok::Day { y: Some(y), m: Some(m), d, guess }, end));
        }
        let hyphen_day = a_digits == 2 && b_digits == 2 && self.clock(e + 1).is_none() && self.day_month(e + 1).is_none();
        let other = self.c.get(e2).is_some_and(|c| c.is_ascii_alphabetic() || "%:/배점만억천시개년명차".contains(*c));
        if other || (sep == '-' && !hyphen_day) {
            return None;
        }
        let (m, d, guess) = self.month_day(a, b);
        let dotted = sep == '.' && self.is(e2, '.');
        Some((Tok::Day { y: None, m: Some(m), d, guess }, e2 + usize::from(dotted)))
    }

    /// An hour of the day, its end, and whether the same words can name a length.
    fn clock(&self, i: usize) -> Option<(Clock, usize, bool)> {
        let (h, digits, e) = self.small(i, 24)?;
        let (mut min, mut end, mut loose, mut plain) = (0, e, false, false);
        if self.is(e, ':') {
            let (m, _, e) = self.small(e + 1, 59).filter(|m| m.1 == 2)?;
            (min, end) = (m, e);
            if let Some((_, 2, e)) = self.is(end, ':').then(|| self.small(end + 1, 59)).flatten() {
                end = e;
            }
            end = self.any(self.ws(end), |w| w.hour).unwrap_or(end);
        } else if let Some(k) = self.cjk(self.ws(e), "시|時|点|时") {
            if self.cjk(k, "간|間").is_some() {
                return None;
            }
            end = k;
            if let Some(k) = self.cjk(self.ws(k), "반|半") {
                (min, end) = (30, k);
            } else if let Some((m, _, e)) = self.small(self.ws(k), 59)
                && let Some(k) = self.cjk(self.ws(e), "분|分")
            {
                (min, end) = (m, k);
            }
        } else if let Some(k) = self.hour_mark(self.ws(e)) {
            (end, loose) = (k, true);
            if let Some((m, 2, e)) = self.small(self.ws(k), 59).filter(|m| !self.c.get(m.2).is_some_and(|c| ":/".contains(*c))) {
                (min, end) = (m, e);
            }
        } else {
            plain = true;
        }
        let half = self.half(self.ws(end), |w| w.after);
        if plain && half.is_none() {
            return None;
        }
        end = half.map_or(end, |h| h.1);
        Some((Clock { h, min, half: half.map(|h| h.0), digits }, end, loose && half.is_none()))
    }

    /// `h` is followed by minutes in `18h30`.
    fn hour_mark(&self, i: usize) -> Option<usize> {
        self.any(i, |w| w.hour)
    }

    /// `2` of `2-4pm` and of `10~18시`.
    fn hour_before(&self, i: usize) -> Option<(Clock, usize)> {
        let (h, digits, e) = self.small(i, 24)?;
        let to = self.to(self.ws(e))?;
        let (last, ..) = self.clock(self.ws(to))?;
        Some((Clock { h, min: 0, half: last.half.filter(|_| h <= last.h && last.h < 12), digits }, e))
    }

    fn span(&self, i: usize) -> Option<usize> {
        let (_, _, mut e) = self.num(i)?;
        if self.c.get(e).is_some_and(|c| ".,".contains(*c)) {
            e = self.num(e + 1).map_or(e, |n| n.2);
        }
        let end = self.any(self.ws(e), |w| w.span)?;
        if let Some(k) = self.cjk(self.ws(end), "반|半") {
            return Some(k);
        }
        let more = self.num(self.ws(end)).and_then(|n| self.any(self.ws(n.2), |w| w.span));
        Some(more.unwrap_or(end))
    }

    /// Does a word of the list stand right before `i`?
    fn led_by(&self, i: usize, pick: impl Fn(&Words) -> &str) -> bool {
        let e = (0..i).rfind(|k| !" :".contains(self.c[*k])).map_or(0, |k| k + 1);
        (0..e).rev().take(14).any(|k| self.any(k, &pick) == Some(e))
    }

    fn number(&self, i: usize, hits: &[Hit]) -> Option<(Tok, usize)> {
        if let Some((y, e)) = self.year(i)
            && let Some(k) = self.cjk(self.ws(e), "년|年")
        {
            return self.month_mark(self.ws(k), Some(y));
        }
        if let Some(hit) = self.month_mark(i, None).or_else(|| self.day_month(i)).or_else(|| self.numeric(i)) {
            return Some(hit);
        }
        let (v, _, e) = self.small(i, 99)?;
        let bare = Tok::Day { y: None, m: None, d: v, guess: false };
        let before_day = self.to(self.ws(self.ordinal(e))).and_then(|k| self.day_month(self.ws(k)));
        if (1..=31).contains(&v) && before_day.is_some() {
            return Some((bare, self.ordinal(e)));
        }
        if let Some((clock, end, loose)) = self.clock(i) {
            let after_to = hits.last().is_some_and(|h| h.tok == Tok::To && self.ws(h.at.end) == i);
            let timed = hits.iter().any(|h| matches!(h.tok, Tok::Time(_)));
            let day_hour = clock.h >= 8 || after_to || (!timed && !self.led_by(i, |w| w.during)) || self.led_by(i, |w| w.at);
            return if !loose || (day_hour && !self.led_by(i, |w| w.during)) { Some((Tok::Time(clock), end)) } else { Some((Tok::Span, self.span(i)?)) };
        }
        if let Some((clock, end)) = self.hour_before(i) {
            return Some((Tok::Time(clock), end));
        }
        if let Some(end) = self.span(i) {
            return Some((Tok::Span, end));
        }
        let marked = self.cjk(self.ws(e), "일|日|号").filter(|k| self.cjk(self.ws(*k), "간|間|동안|이내|以内|内|전|후|차").is_none());
        let after_day = hits.last().is_some_and(|h| h.tok == Tok::To && self.ws(h.at.end) == i) && hits.iter().any(|h| is_day(&h.tok));
        ((1..=31).contains(&v) && (marked.is_some() || (after_day && !self.is(e, '%')))).then_some((bare, marked.unwrap_or(self.ordinal(e))))
    }

    fn word(&self, i: usize, hits: &[Hit]) -> Option<(Tok, usize)> {
        if let Some((half, e)) = self.half(i, |w| w.before) {
            let j = self.ws(e);
            if let Some((clock, end)) = self.clock(j).map(|c| (c.0, c.1)).or_else(|| self.hour_before(j)) {
                return Some((Tok::Time(Clock { half: Some(half), ..clock }), end));
            }
        }
        if let Some((_, e)) = self.half(i, |w| w.after).filter(|h| h.1 - i > 4 && self.any(i, |w| w.midnight).is_none()) {
            return Some((Tok::Skip, e));
        }
        let at = |h, half| Tok::Time(Clock { h, min: 0, half: Some(half), digits: 2 });
        let simple = [
            (self.any(i, |w| w.filled), Tok::Filled),
            (self.any(i, |w| w.always), Tok::Always),
            (self.any(i, |w| w.next_week), Tok::NextWeek),
            (self.any(i, |w| w.next_end), Tok::MonthEnd { y: None, m: None, plus: 1 }),
            (self.any(i, |w| w.this_end), Tok::MonthEnd { y: None, m: None, plus: 0 }),
            (self.any(i, |w| w.midnight), at(12, Night)),
            (self.any(i, |w| w.noon), at(12, Noon)),
        ];
        if let Some((e, tok)) = simple.into_iter().find_map(|(e, tok)| Some((e?, tok))) {
            return Some((tok, e));
        }
        if let Some((m, e)) = self.any(i, |w| w.end_of).and_then(|e| self.month_name(self.ws(e))) {
            let (y, e) = self.year_after(e);
            return Some((Tok::MonthEnd { y, m: Some(m), plus: 0 }, e));
        }
        if let Some((n, e)) = self.pick(i, |w| &w.plus) {
            return Some((Tok::Plus(n as u64), e));
        }
        if let Some((m, e)) = self.month_name(i)
            && let Some((d, _, k)) = self.small(self.ws(e), 99)
            && self.month_name(self.ws(any_at(&self.c, self.ws(k), "de").unwrap_or(k))).is_none()
        {
            let (y, end) = self.year_after(self.ordinal(k));
            return Some((Tok::Day { y, m: Some(m), d, guess: false }, end));
        }
        if let Some((day, e)) = self.pick(i, |w| &w.week) {
            return Some((Tok::Week { day: day as u32, short: false }, e));
        }
        if let Some((day, e)) = self.pick(i, |w| &w.week_short) {
            let beside = hits.last().is_some_and(|h| is_day(&h.tok) && self.plain(h.at.end, i));
            let next = self.c.get(self.ws(e + usize::from(self.is(e, '.')))).is_some_and(char::is_ascii_digit);
            let latin = self.c[i].is_ascii();
            let whole = latin || !self.c.get(e).is_some_and(|c| c.is_alphabetic());
            if whole && (beside || (latin && next)) {
                return Some((Tok::Week { day: day as u32, short: true }, e));
            }
        }
        self.to(i).map(|e| (Tok::To, e))
    }

    fn plain(&self, from: usize, to: usize) -> bool {
        self.c.get(from..to).is_some_and(|gap| gap.iter().all(|c| " (),.[]/".contains(*c)))
    }

    fn hits(&self) -> Vec<Hit> {
        let mut hits = vec![];
        let mut i = 0;
        while i < self.c.len() {
            let number = self.c[i].is_ascii_digit();
            let found = if number { self.number(i, &hits) } else { self.word(i, &hits) };
            let end = match (&found, number) {
                (Some((_, e)), _) => *e,
                (None, true) => self.c[i..].iter().take_while(|c| c.is_ascii_digit()).count() + i,
                _ => i + 1,
            };
            if let Some((tok, _)) = found.filter(|f| f.0 != Tok::Skip) {
                hits.push(Hit { tok, at: i..end });
            }
            i = end;
        }
        hits
    }
}

fn is_day(tok: &Tok) -> bool {
    matches!(tok, Tok::Day { .. } | Tok::MonthEnd { .. } | Tok::Plus(_))
}

fn month_end(y: i32, m: u32) -> Option<NaiveDate> {
    NaiveDate::from_ymd_opt(y, m, 1)?.checked_add_months(Months::new(1))?.pred_opt()
}

/// The one such day of the year that starts 30 days before today.
fn near(today: NaiveDate, make: impl Fn(i32) -> Option<NaiveDate>) -> Option<NaiveDate> {
    let from = today - Days::new(30);
    let to = from + Months::new(12);
    (from.year()..=to.year()).filter_map(make).find(|d| *d >= from && *d < to)
}

#[derive(Clone, Copy)]
struct Dated {
    hit: usize,
    day: Day,
    check: Option<&'static str>,
}

fn dates(scan: &Scan, hits: &[Hit], today: NaiveDate) -> Vec<Dated> {
    let day_at = |k: usize| hits.get(k).is_some_and(|h| is_day(&h.tok));
    let beside = |a: usize, b: usize| scan.plain(hits[a].at.end, hits[b].at.start);
    let to_between = |a: usize, b: usize| hits[a..b].iter().any(|h| h.tok == Tok::To);
    let next_week = hits.iter().any(|h| h.tok == Tok::NextWeek);
    let of_month = |m: u32, d: u32| move |y: i32| NaiveDate::from_ymd_opt(y, m, d);
    let mut out: Vec<Dated> = vec![];
    let mut year: Option<i32> = None;
    for (k, hit) in hits.iter().enumerate() {
        let last = out.last().and_then(|p| if let Day::On(d) = p.day { Some((p.hit, d)) } else { None });
        let from = last.filter(|(p, _)| to_between(*p, k)).map(|p| p.1);
        let later = hits.iter().enumerate().skip(k + 1).find_map(|(n, h)| match h.tok {
            Tok::Day { y, m: Some(m), d, .. } => Some((n, y, m, d)),
            _ => None,
        });
        let found = match hit.tok {
            Tok::Day { y: Some(y), m: Some(m), d, .. } => {
                year = Some(y);
                of_month(m, d)(y)
            }
            Tok::Day { y: None, m: Some(m), d, .. } => match (year.zip(last), later) {
                (Some((y, (_, p))), _) => of_month(m, d)(y).and_then(|x| if x < p { of_month(m, d)(y + 1) } else { Some(x) }),
                (None, Some((_, Some(y), lm, ld))) => of_month(m, d)(if (m, d) > (lm, ld) { y - 1 } else { y }),
                _ => near(today, of_month(m, d)),
            },
            Tok::Day { m: None, d, .. } => {
                if let Some(p) = from {
                    let next = p + Months::new(1);
                    p.with_day(d).filter(|x| *x >= p).or_else(|| of_month(next.month(), d)(next.year()))
                } else if let Some((_, y, m, last)) = later.filter(|l| to_between(k, l.0)) {
                    let end = y.map_or_else(|| near(today, of_month(m, last)), of_month(m, last));
                    end.and_then(|e| e.with_day(d).filter(|x| *x <= e).or_else(|| (e - Months::new(1)).with_day(d)))
                } else {
                    continue;
                }
            }
            Tok::MonthEnd { y, m: Some(m), .. } => match y {
                Some(y) => month_end(y, m),
                None => near(today, |y| month_end(y, m)),
            },
            Tok::MonthEnd { m: None, plus, .. } => {
                let base = today + Months::new(plus);
                let end = month_end(base.year(), base.month());
                from.filter(|p| end.is_some_and(|e| e < *p)).map_or(end, |p| month_end(p.year(), p.month()))
            }
            Tok::Plus(n) => Some(today + Days::new(n)),
            Tok::Week { day, short } => {
                let named = (k > 0 && day_at(k - 1) && beside(k - 1, k)) || (day_at(k + 1) && beside(k, k + 1));
                if named || short {
                    continue;
                }
                let wait = (day + 7 - today.weekday().num_days_from_monday()) % 7;
                if next_week { None } else { Some(today + Days::new(wait.into())) }
            }
            _ => continue,
        };
        year = year.and(found.map(|d| d.year()).or(year));
        let unread = matches!(hit.tok, Tok::Week { .. }) && found.is_none();
        let day = found.map_or(if unread { Day::Unread } else { Day::Wrong }, Day::On);
        let beside_week = [k.checked_sub(1).filter(|p| beside(*p, k)), (k + 1 < hits.len() && beside(k, k + 1)).then_some(k + 1)];
        let said = beside_week.into_iter().flatten().rev().find_map(|n| if let Tok::Week { day, .. } = hits[n].tok { Weekday::try_from(day as u8).ok() } else { None });
        let guess = matches!(hit.tok, Tok::Day { guess: true, .. });
        let check = match found {
            Some(d) if is_day(&hit.tok) && said.is_some_and(|w| w != d.weekday()) => Some("weekday"),
            _ => guess.then_some("date_guessed"),
        };
        out.push(Dated { hit: k, day, check });
    }
    for n in 1..out.len() {
        let (a, b) = (out[n - 1], out[n]);
        if let (Day::On(start), Day::On(end), Tok::Day { y: None, .. }) = (a.day, b.day, hits[a.hit].tok)
            && start > end
            && to_between(a.hit, b.hit)
        {
            out[n - 1].day = start.checked_sub_months(Months::new(12)).map_or(a.day, Day::On);
        }
    }
    out
}

/// The hour and the minute of the day, and what to look at.
fn settle(c: Clock) -> Option<(u32, u32, Option<&'static str>)> {
    let end = (23, 59, None);
    if c.h == 24 {
        return (c.min == 0).then_some(end);
    }
    let (h, check) = match c.half {
        _ if c.h > 12 => (c.h, None),
        Some(Pm | Noon) if matches!(c.h, 0 | 12) => (12, None),
        Some(Night) if c.h == 12 && c.min == 0 => return Some(end),
        Some(Am) if c.h == 12 => (0, Some("midnight")),
        _ if c.h == 0 => (0, Some("midnight")),
        Some(Pm) => (c.h + 12, None),
        Some(Noon) if c.h <= 5 => (c.h + 12, None),
        Some(Night) if (6..12).contains(&c.h) => (c.h + 12, None),
        None if c.digits == 1 && c.h <= 7 => (c.h + 12, Some("half_day")),
        _ => (c.h, None),
    };
    Some((h, c.min, check))
}

struct Reading {
    text: Vec<char>,
    hits: Vec<Hit>,
    dates: Vec<Dated>,
}

impl Reading {
    fn new(text: &str, lang: &str, now: NaiveDateTime) -> Self {
        let scan = Scan::new(text, lang);
        let hits = scan.hits();
        let dates = dates(&scan, &hits, now.date());
        Reading { text: text.chars().collect(), hits, dates }
    }

    fn time(&self, k: usize) -> Option<(String, Option<&'static str>)> {
        let clock = |k: usize| if let Tok::Time(c) = self.hits.get(k)?.tok { Some(c) } else { None };
        let c = clock(k)?;
        let (mut h, m, mut check) = settle(c)?;
        let start = (k >= 2 && self.hits[k - 1].tok == Tok::To && c.half.is_none()).then(|| clock(k - 2)).flatten();
        if let Some((from, (sh, sm, _))) = start.and_then(|s| Some((s, settle(s)?)))
            && from.half.is_some()
        {
            if (h, m) < (sh, sm) && h + 12 < 24 && (h + 12, m) > (sh, sm) {
                h += 12;
            }
            check = check.filter(|_| from.half == Some(Am));
        }
        Some((format!("{h:02}:{m:02}"), check))
    }

    fn times(&self, at: Range<usize>) -> Vec<usize> {
        at.filter(|k| matches!(self.hits.get(*k), Some(Hit { tok: Tok::Time(_), .. }))).collect()
    }

    fn when(&self, date: Option<Dated>, time: Option<usize>) -> When {
        let kind = |tok: Tok, day: Day| self.hits.iter().any(|h| h.tok == tok).then_some(day);
        let day = date.map(|d| d.day).or_else(|| kind(Tok::Filled, Day::UntilFilled)).or_else(|| kind(Tok::Always, Day::Always));
        let time = time.and_then(|k| self.time(k));
        let check = date.and_then(|d| d.check).or(time.as_ref().and_then(|t| t.1));
        When { day: day.unwrap_or(Day::Unread), time: time.map(|t| t.0), note: None, check }
    }
}

/// The end of the period the text names: its last day, and the last time of that day.
pub fn deadline(text: &str, lang: &str, now: NaiveDateTime) -> When {
    let r = Reading::new(text, lang, now);
    let all = r.hits.len();
    let date = r.dates.iter().rfind(|d| d.day != Day::Unread).copied();
    let time = date.map_or_else(|| r.times(0..all), |d| {
        let after = r.times(d.hit..all);
        let to = (0..d.hit).rfind(|k| r.hits[*k].tok == Tok::To).filter(|_| r.dates.len() > 1);
        if after.is_empty() { r.times(to.unwrap_or(0)..d.hit) } else { after }
    });
    r.when(date, time.last().copied())
}

/// The start of an event: its first day and the first time of it. The rest of that day goes into the note.
pub fn event(text: &str, lang: &str, now: NaiveDateTime) -> When {
    let r = Reading::new(text, lang, now);
    let all = r.hits.len();
    let first = r.dates.iter().position(|d| d.day != Day::Unread);
    let date = first.map(|n| r.dates[n]);
    let from = date.map_or(0, |d| d.hit);
    let to = first.and_then(|n| r.dates.get(n + 1)).map_or(all, |d| d.hit);
    let time = r.times(from..to).first().or(r.times(0..from).first()).copied();
    let mut when = r.when(date, time);
    let written = |k: usize| r.text[r.hits[k].at.clone()].iter().collect::<String>();
    if let Some(start) = time {
        let ends = start + 2 < all && r.hits[start + 1].tok == Tok::To && start + 2 != to;
        let end = r.times(if ends { start + 2..start + 3 } else { 0..0 });
        let span = (start..to.max(start)).find(|k| r.hits[*k].tok == Tok::Span);
        let until = WORDS.iter().find(|w| w.lang == lang).map_or("{}", |w| w.until);
        when.note = end.first().map(|k| until.replace("{}", &written(*k))).or(span.map(written));
    }
    when
}
