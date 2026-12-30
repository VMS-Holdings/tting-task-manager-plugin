//! Days and times out of words, in the seven languages. Days are always read here and never taken from the model as they are.
use chrono::{Datelike, Days, Months, NaiveDate, Weekday};
use regex_lite::{Captures, Regex};
use std::ops::Range;
use std::sync::LazyLock;

/// Where a day without a year lies: from today on, or up to today.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Way {
    Next,
    Past,
}

/// What the words around a day make of it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Role {
    From,
    Until,
    Plain,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Found {
    /// `YYYY-MM-DD`. None for a day that does not exist, such as February 30.
    pub day: Option<String>,
    pub at: Range<usize>,
    pub role: Role,
}

struct Ask<'a> {
    today: NaiveDate,
    lang: &'a str,
    way: Way,
}

/// `Some(None)`: these words mean a day, and there is no such day. `None`: they do not mean a day.
type Read = Option<Option<NaiveDate>>;

const MONTHS: &[(u32, &str)] = &[
    (1, "january jan janvier janv enero ene janeiro"),
    (2, "february feb février fevrier févr fevr fév febrero fevereiro fev"),
    (3, "march mar mars marzo março marco"),
    (4, "april apr avril avr abril abr"),
    (5, "may mai mayo maio"),
    (6, "june jun juin junio junho"),
    (7, "july jul juillet juil julio julho"),
    (8, "august aug août aout agosto ago"),
    (9, "september sept sep septembre septiembre setiembre setembro set"),
    (10, "october oct octobre octubre outubro out"),
    (11, "november nov novembre noviembre novembro"),
    (12, "december dec décembre decembre déc diciembre dic dezembro dez"),
];
/// Short names that are also common words: `10 set screws`, `6 out of 10`.
const DOUBTFUL: &[&str] = &["set", "out", "ago", "may", "mar", "mai", "ene", "dic", "fev"];

const WEEKDAYS: &[&str] = &[
    "월요일 月曜日 月曜 monday lunes lundi segunda-feira",
    "화요일 火曜日 火曜 tuesday martes mardi terça-feira",
    "수요일 水曜日 水曜 wednesday miércoles miercoles mercredi quarta-feira",
    "목요일 木曜日 木曜 thursday jueves jeudi quinta-feira",
    "금요일 金曜日 金曜 friday viernes vendredi sexta-feira",
    "토요일 土曜日 土曜 saturday sábado sabado samedi",
    "일요일 日曜日 日曜 sunday domingo dimanche",
];

fn num(text: &str) -> Option<u32> {
    text.trim_start_matches(['\'', '’']).chars().map(|c| c.to_digit(10).or_else(|| (c as u32).checked_sub(0xff10).filter(|n| *n < 10))).try_fold(0u32, |n, d| n.checked_mul(10)?.checked_add(d?))
}

fn month_named(word: &str) -> Option<u32> {
    let low = word.to_lowercase();
    MONTHS.iter().find(|(_, names)| names.split(' ').any(|n| n == low)).map(|(n, _)| *n)
}

fn weekday(word: &str) -> Option<Weekday> {
    let low = word.to_lowercase();
    let low = low.as_str();
    let hit = |names: &str| names.split(' ').any(|n| n == low || n.strip_suffix("-feira").is_some_and(|n| n == low));
    let n = WEEKDAYS.iter().position(|names| hit(names)).or_else(|| "一二三四五六日".chars().position(|c| low.ends_with(c)).or(low.ends_with('天').then_some(6)))?;
    Weekday::try_from(n as u8).ok()
}

impl Ask<'_> {
    fn full(&self, y: u32, m: u32, d: u32) -> Read {
        let y = if y < 100 { y + 2000 } else { y };
        ((1900..=2999).contains(&y)).then(|| NaiveDate::from_ymd_opt(y as i32, m, d))
    }

    /// Without a year: the nearest such day on the side of `way`, today counted.
    fn near(&self, m: u32, d: u32) -> Read {
        // February 29 is a day only in some years.
        NaiveDate::from_ymd_opt(2028, m, d).map_or(Some(None), |_| {
            let y = self.today.year();
            let years = (0..=8).map(|n| if self.way == Way::Next { y + n } else { y - n });
            Some(years.filter_map(|y| NaiveDate::from_ymd_opt(y, m, d)).find(|day| self.fits(*day)))
        })
    }

    fn fits(&self, day: NaiveDate) -> bool {
        if self.way == Way::Next { day >= self.today } else { day <= self.today }
    }

    /// Only the day of a month is written.
    fn day_only(&self, d: u32) -> Read {
        if !(1..=31).contains(&d) {
            return None;
        }
        let first = self.today.with_day(1)?;
        let of = |n: u32| {
            let month = if self.way == Way::Next { first.checked_add_months(Months::new(n)) } else { first.checked_sub_months(Months::new(n)) };
            month?.with_day(d)
        };
        Some((0..=2).filter_map(of).find(|day| self.fits(*day)))
    }

    /// `d` 0 is the last day.
    fn month_off(&self, off: i32, d: u32) -> Read {
        let first = self.today.with_day(1)?;
        let step = Months::new(off.unsigned_abs());
        let month = if off < 0 { first.checked_sub_months(step) } else { first.checked_add_months(step) }?;
        Some(if d == 0 { month_end(month) } else { month.with_day(d) })
    }

    fn end_of(&self, y: Option<u32>, m: u32) -> Read {
        if !(1..=12).contains(&m) {
            return Some(None);
        }
        let end = |y: i32| NaiveDate::from_ymd_opt(y, m, 1).and_then(month_end);
        if let Some(y) = y {
            return self.full(y, m, 1).map(|d| d.and_then(month_end));
        }
        let y = self.today.year();
        Some([y, if self.way == Way::Next { y + 1 } else { y - 1 }].into_iter().filter_map(end).find(|d| self.fits(*d)))
    }

    /// Weeks begin on Monday.
    fn week_off(&self, off: i64, day: Weekday) -> Read {
        let monday = self.today.checked_sub_days(Days::new(self.today.weekday().num_days_from_monday().into()))?;
        Some(add(monday, off * 7 + i64::from(day.num_days_from_monday())))
    }

    fn near_weekday(&self, day: Weekday) -> Read {
        let step = if self.way == Way::Next { 1 } else { -1 };
        Some((0..7).filter_map(|n| add(self.today, n * step)).find(|d| d.weekday() == day))
    }

    fn year_off(&self, word: &str) -> Option<u32> {
        let off = match word.to_lowercase().as_str() {
            "내년" | "来年" | "明年" => 1,
            "올해" | "금년" | "今年" => 0,
            "작년" | "昨年" | "去年" => -1,
            _ => return None,
        };
        u32::try_from(self.today.year() + off).ok()
    }
}

fn add(day: NaiveDate, n: i64) -> Option<NaiveDate> {
    if n < 0 { day.checked_sub_days(Days::new(n.unsigned_abs())) } else { day.checked_add_days(Days::new(n as u64)) }
}

fn month_end(first: NaiveDate) -> Option<NaiveDate> {
    first.checked_add_months(Months::new(1))?.pred_opt()
}

type Rule = (Regex, fn(&Ask, &Captures) -> Read);

/// How far a word is from now: months, weeks and days share their words.
fn off(word: &str) -> i32 {
    let w = word.to_lowercase();
    let any = |all: &[&str]| all.iter().any(|a| w.contains(a));
    if any(&["다다음", "再来", "下下"]) {
        2
    } else if any(&["다음", "내달", "来", "翌", "下", "next", "próxim", "proxim", "prochain", "que viene", "que vem"]) {
        1
    } else if any(&["지난", "저번", "先", "上", "last", "pasad", "dernier", "passad"]) {
        -1
    } else {
        0
    }
}

static RULES: LazyLock<Vec<Rule>> = LazyLock::new(|| {
    let mut names: Vec<&str> = MONTHS.iter().flat_map(|(_, n)| n.split(' ')).collect();
    names.sort_by_key(|n| std::cmp::Reverse(n.len()));
    let months = names.join("|");
    let mut days: Vec<&str> = WEEKDAYS.iter().flat_map(|n| n.split(' ')).collect();
    days.sort_by_key(|n| std::cmp::Reverse(n.len()));
    let days = days.join("|");
    let d = "([0-9０-９]{1,2})";
    let y = "([0-9０-９]{4})";
    // `26년`, `'26`
    let short_y = "([0-9０-９]{4}|['’]?[0-9０-９]{2})";
    let late_y = "([0-9]{4}|['’][0-9]{2})";
    let ko_month = "(이번\\s*달|이달|금월|다다음\\s*달|다음\\s*달|내달|지난\\s*달|저번\\s*달|今月|来月|翌月|再来月|先月|本月|这个月|下个月|下月|下下个月|上个月|上月)";
    let next_month = "(?:de |del |du |do )?(this month|next month|last month|este mes|próximo mes|proximo mes|mes que viene|mes pasado|mois prochain|ce mois|mois dernier|próximo mês|proximo mês|mês que vem|este mês|mês passado)";
    let rule = |text: String, f: fn(&Ask, &Captures) -> Read| -> Rule { (Regex::new(&format!("(?i){text}")).expect("a rule of dates"), f) };
    vec![
        // 2027-01-06, 2027. 1. 6.
        rule(format!("{y}\\s?[-./]\\s?{d}\\s?[-./]\\s?{d}"), |a, c| a.full(num(&c[1])?, num(&c[2])?, num(&c[3])?)),
        // 06.01.2027, 1/6/2027
        rule(format!("{d}[-./]{d}[-./]{y}"), |a, c| {
            let (p, q, y) = (num(&c[1])?, num(&c[2])?, num(&c[3])?);
            let month_first = !["es", "fr", "pt-BR"].contains(&a.lang) && c[0].contains('/');
            let (m, d) = if (month_first && p <= 12) || q > 12 { (p, q) } else { (q, p) };
            a.full(y, m, d)
        }),
        // 27.01.06, and 6/1/27 where the year comes last
        rule(format!("{d}([-./]){d}([-./]){d}"), |a, c| {
            let (p, q, r) = (num(&c[1])?, num(&c[3])?, num(&c[5])?);
            if c[2] != c[4] {
                return None;
            }
            let read = match a.lang {
                "ko" | "ja" | "zh-Hans" => (p, q, r),
                "en" => (r, p, q),
                _ => (r, q, p),
            };
            // Three small numbers are as likely a version or a size.
            (20..=60).contains(&read.0).then(|| a.full(read.0, read.1, read.2)).flatten().filter(Option::is_some)
        }),
        // 1월 말일, 2027年1月末
        rule(format!("(?:{short_y}\\s*[년年]\\s*|(내년|올해|금년|작년|来年|今年|昨年|明年|去年)\\s*)?{d}\\s*[월月]\\s*(?:말일|말|末日|末|底)"), |a, c| {
            a.end_of(c.get(1).and_then(|m| num(m.as_str())).or_else(|| a.year_off(c.get(2)?.as_str())), num(&c[3])?)
        }),
        // 1월 6일, 2027年1月6日
        rule(format!("(?:{short_y}\\s*[년年]\\s*|(내년|올해|금년|작년|来年|今年|昨年|明年|去年)\\s*)?{d}\\s*[월月]\\s*{d}\\s*[일日号]"), |a, c| {
            let (m, d) = (num(&c[3])?, num(&c[4])?);
            match c.get(1).and_then(|m| num(m.as_str())).or_else(|| a.year_off(c.get(2)?.as_str())) {
                Some(y) => a.full(y, m, d),
                None => a.near(m, d),
            }
        }),
        // 다음 달 1일, 来月末
        rule(format!("{ko_month}\\s*의?\\s*(?:{d}\\s*[일日号]|(말일|말|末日|末|底))"), |a, c| a.month_off(off(&c[1]), c.get(2).map_or(Some(0), |m| num(m.as_str()).filter(|d| *d > 0))?)),
        rule("월말|月末|月底|말일".into(), |a, _| a.month_off(0, 0)),
        // 다음 주 월요일, 下周一
        rule("(이번\\s*주|금주|다다음\\s*주|다음\\s*주|차주|지난\\s*주|저번\\s*주|今週|来週|翌週|再来週|先週)\\s*의?の?\\s*([월화수목금토일]요일|[月火水木金土日]曜日?)".into(), |a, c| {
            a.week_off(if &c[1] == "차주" { 1 } else { off(&c[1]) }.into(), weekday(&c[2])?)
        }),
        rule("(下下|下|上|这|本)个?(?:周|星期|礼拜)([一二三四五六日天])".into(), |a, c| a.week_off(off(&c[1]).into(), weekday(&c[2])?)),
        rule("(?:周|星期|礼拜)([一二三四五六日天])".into(), |a, c| a.near_weekday(weekday(&c[1])?)),
        // the 1st of next month, le 1er du mois prochain
        rule(format!("{d}(?:st|nd|rd|th|er|º|°)?\\s+(?:of |de |del |du |do )?{next_month}"), |a, c| a.month_off(off(&c[2]), num(&c[1]).filter(|d| *d > 0)?)),
        rule(format!("(?:end of|fin de|fin del|finales de|final de|fin|fim de|fim do|final do)\\s+(?:the |l[ea] )?(?:{next_month}|month|mes|mois|mês)"), |a, c| a.month_off(c.get(1).map_or(0, |m| off(m.as_str())), 0)),
        // January 6th, 2027
        rule(format!("({months})\\.?\\s+{d}(?:st|nd|rd|th)?(?:,?\\s+{late_y})?"), |a, c| {
            let word = &c[1];
            let english = "january jan february feb march mar april apr may june jun july jul august aug september sept sep october oct november nov december dec";
            if !english.split(' ').any(|n| n == word.to_lowercase()) || (["may", "mar"].contains(&word)) {
                return None;
            }
            let m = month_named(word)?;
            c.get(3).and_then(|y| num(y.as_str())).map_or_else(|| a.near(m, num(&c[2])?), |y| a.full(y, m, num(&c[2])?))
        }),
        // 6 janv. 2027, 6 de enero de 2027, 6th of January
        rule(format!("{d}(?:st|nd|rd|th|er|º|°)?\\s+(de |of )?({months})(\\.)?(?:,?\\s+(?:de |of )?{late_y})?"), |a, c| {
            let word = &c[3];
            let sure = c.get(2).is_some() || c.get(4).is_some() || c.get(5).is_some();
            let capital = word.starts_with(char::is_uppercase) && ["May", "Mar"].contains(&word);
            if DOUBTFUL.contains(&word.to_lowercase().as_str()) && !sure && !capital && !(word == "mai" && a.lang == "fr") {
                return None;
            }
            let m = month_named(word)?;
            c.get(5).and_then(|y| num(y.as_str())).map_or_else(|| a.near(m, num(&c[1])?), |y| a.full(y, m, num(&c[1])?))
        }),
        // next Monday, lundi prochain, lunes de la próxima semana
        rule(format!("(next|this|last|coming|próxim[oa]|proxim[oa]|est[ea]|ce)\\s+({days}|segunda|terça|quarta|quinta|sexta)"), |a, c| {
            let day = weekday(&c[2])?;
            match (c[1].to_lowercase().as_str(), off(&c[1])) {
                ("next", _) => a.week_off(1, day),
                (_, -1) => Ask { today: a.today.pred_opt()?, lang: a.lang, way: Way::Past }.near_weekday(day),
                (_, 1) => Ask { today: a.today.succ_opt()?, lang: a.lang, way: Way::Next }.near_weekday(day),
                _ => a.week_off(0, day),
            }
        }),
        rule(format!("({days})\\s+(?:de la semana que viene|de la próxima semana|de la semaine prochaine|da próxima semana|da semana que vem|of next week|next week)"), |a, c| a.week_off(1, weekday(&c[1])?)),
        rule(format!("({days}|segunda|terça|quarta|quinta|sexta)\\s+(próximo|proximo|prochain|que viene|que vem|pasado|dernier|passad[oa])"), |a, c| {
            let day = weekday(&c[1])?;
            let (today, way) = if off(&c[2]) < 0 { (a.today.pred_opt()?, Way::Past) } else { (a.today.succ_opt()?, Way::Next) };
            Ask { today, lang: a.lang, way }.near_weekday(day)
        }),
        rule(format!("({days})"), |a, c| a.near_weekday(weekday(&c[1])?)),
        // 3일 뒤, in 3 days
        rule(format!("{d}\\s*(?:일|日|天)\\s*(뒤|후|後|后|전|前)"), |a, c| Some(add(a.today, i64::from(num(&c[1])?) * if ["전", "前"].contains(&&c[2]) { -1 } else { 1 }))),
        rule(format!("(?:in|dans|en|em|dentro de|daqui a)\\s+{d}\\s+(?:days?|jours?|días?|dias?)"), |a, c| Some(add(a.today, num(&c[1])?.into()))),
        rule("(그저께|그제|一昨日|おととい|前天|avant-hier|anteayer|anteontem)".into(), |a, _| Some(add(a.today, -2))),
        rule("(내일모레|모레|明後日|明后日|あさって|后天|day after tomorrow|pasado mañana|après-demain|depois de amanhã)".into(), |a, _| Some(add(a.today, 2))),
        rule("(어제|昨日|昨天|きのう|yesterday|ayer|hier|ontem)".into(), |a, _| Some(add(a.today, -1))),
        rule("(내일|明日|明天|あした|tomorrow|demain|amanhã)".into(), |a, _| Some(add(a.today, 1))),
        // `por la mañana` is the morning.
        rule("(la|esta)?\\s*\\bmañana".into(), |a, c| if c.get(1).is_some() { None } else { Some(add(a.today, 1)) }),
        rule("(오늘|今日|今天|本日|today|hoy|aujourd['’]hui|hoje)".into(), |a, _| Some(Some(a.today))),
        // 1/6
        rule(format!("{d}/{d}"), |a, c| {
            let (p, q) = (num(&c[1])?, num(&c[2])?);
            let day_first = ["es", "fr", "pt-BR"].contains(&a.lang);
            let (m, d) = if (day_first && q <= 12) || p > 12 { (q, p) } else { (p, q) };
            if (1..=12).contains(&m) && (1..=31).contains(&d) { a.near(m, d) } else { None }
        }),
        // 6일부터, 15日まで
        rule(format!("{d}\\s*[일日号]\\s*(?:부터|까지|에|자로|から|まで|に|起|开始|为止|之前)"), |a, c| a.day_only(num(&c[1])?)),
        // 29일 오후, 29日15時
        rule(format!("{d}\\s*[일日号]\\s*(?:오전|오후|새벽|아침|저녁|밤|낮|午前|午後|朝|夜|夕方|上午|下午|早上|晚上|中午|[0-9]{{1,2}}\\s*(?::[0-9]{{2}}|시(?:\\s|에|쯤|경|반|[0-9]{{1,2}}|$)|時(?:\\s|に|頃|半|[0-9]{{1,2}}|$)|点(?:\\s|半|[0-9]{{1,2}}|$)))"), |a, c| a.day_only(num(&c[1])?)),
        rule(format!("(?:on the|from the|until the|by the)\\s+{d}(?:st|nd|rd|th)"), |a, c| a.day_only(num(&c[1])?)),
    ]
});

fn wordy(c: char) -> bool {
    c.is_ascii_alphanumeric() || ('\u{c0}'..='\u{24f}').contains(&c)
}

/// Not in the middle of a part number, a size or a longer word.
fn stands_alone(text: &str, at: &Range<usize>) -> bool {
    let (before, after) = (text[..at.start].chars().next_back(), text[at.end..].chars().next());
    let (first, last) = (text[at.clone()].chars().next(), text[at.clone()].chars().next_back());
    let joined = |c: char| wordy(c) || "-/_#".contains(c);
    let left = first.is_some_and(wordy) && before.is_some_and(joined);
    let right = last.is_some_and(wordy) && (after.is_some_and(|c| wordy(c) || "/_\"″”".contains(c)) || text[at.end..].trim_start().starts_with("inch") || text[at.end..].trim_start().starts_with("인치"));
    let decimal = last.is_some_and(|c| c.is_ascii_digit()) && after == Some('.') && text[at.end + 1..].starts_with(|c: char| c.is_ascii_digit());
    !left && !right && !decimal
}

pub fn role(text: &str, at: &Range<usize>) -> Role {
    let after = text[at.end..].trim_start_matches(|c: char| c.is_whitespace() || ")）".contains(c));
    let after = after.strip_prefix(['(', '（']).and_then(|r| r.split_once([')', '）'])).map_or(after, |r| r.1.trim_start());
    let own = &text[at.clone()];
    let before = text[..at.start].to_lowercase();
    let before = before.trim_end();
    let ends = |words: &[&str]| words.iter().any(|w| before.strip_suffix(w).is_some_and(|b| !b.ends_with(wordy)));
    let starts = |words: &[&str]| words.iter().any(|w| after.starts_with(w) || own.ends_with(w));
    if starts(&["까지", "まで", "为止", "截止", "之前"]) || ends(&["until", "until the", "till", "through", "up to", "hasta", "hasta el", "jusqu'au", "jusqu’au", "jusqu'à", "até", "até o", "até dia", "直到", "到", "截至"]) {
        return Role::Until;
    }
    let from = ["from", "from the", "since", "starting", "starting on", "as of", "effective", "beginning", "desde", "desde el", "a partir de", "a partir del", "a partir do", "a partir da", "à partir de", "à partir du", "dès", "dès le", "从", "自"];
    if starts(&["부터", "から", "より", "以降", "起", "开始", "이후"]) || ends(&from) { Role::From } else { Role::Plain }
}

/// Every day `text` names, in its order.
pub fn find(text: &str, today: &str, lang: &str, way: Way) -> Vec<Found> {
    let Ok(today) = NaiveDate::parse_from_str(today, "%Y-%m-%d") else { return vec![] };
    let ask = Ask { today, lang, way };
    let mut out: Vec<(Found, bool)> = vec![];
    for (words, read) in RULES.iter() {
        for c in words.captures_iter(text) {
            let Some(at) = c.get(0).map(|m| m.range()) else { continue };
            if !stands_alone(text, &at) || out.iter().any(|(f, _)| f.at.start < at.end && at.start < f.at.end) {
                continue;
            }
            if let Some(day) = read(&ask, &c) {
                let role = role(text, &at);
                let bare = weekday(&text[at.clone()]).is_some_and(|_| !text[at.clone()].contains(' '));
                out.push((Found { day: day.map(|d| d.format("%Y-%m-%d").to_string()), at, role }, bare));
            }
        }
    }
    out.sort_by_key(|(f, _)| f.at.start);
    // `January 6, Wednesday` is one day: the weekday only says it again.
    let mut one: Vec<(Found, bool)> = vec![];
    for (f, bare) in out {
        if let Some((last, was_bare)) = one.last_mut().filter(|(l, b)| *b != bare && text[l.at.end..f.at.start].chars().all(|c| " ,(".contains(c))) {
            let role = if f.role == Role::Plain { last.role } else { f.role };
            let at = last.at.start..f.at.end;
            *last = Found { day: if bare { last.day.clone() } else { f.day }, at, role };
            *was_bare = false;
            continue;
        }
        one.push((f, bare));
    }
    one.into_iter().map(|(f, _)| f).collect()
}

static BARE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^(?:on |the |le |el |o |día |dia |am )*([0-9０-９]{1,2})\s*(?:일|日|号|st|nd|rd|th|er|º)?(?:에|날|に)?$").expect("a rule of dates"));

/// Words somebody already took for a day that hold only its number, such as `29일`. The inner None: there is no such day.
pub fn bare(words: &str, today: &str, lang: &str, way: Way) -> Option<Option<String>> {
    let today = NaiveDate::parse_from_str(today, "%Y-%m-%d").ok()?;
    let c = BARE.captures(words.trim())?;
    let day = Ask { today, lang, way }.day_only(num(&c[1])?)?;
    Some(day.map(|d| d.format("%Y-%m-%d").to_string()))
}

/// A day as it is stored, or None when there is no such day.
pub fn valid(day: &str) -> Option<String> {
    let read = NaiveDate::parse_from_str(day.trim(), "%Y-%m-%d").ok()?;
    let text = read.format("%Y-%m-%d").to_string();
    (text == day.trim()).then_some(text)
}

pub fn week_day(day: &str) -> &'static str {
    let names = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];
    NaiveDate::parse_from_str(day, "%Y-%m-%d").map_or("", |d| names[d.weekday().num_days_from_monday() as usize])
}

static CLOCK: LazyLock<Regex> = LazyLock::new(|| {
    let before = "오전|오후|새벽|아침|저녁|밤|낮|午前|午後|朝|夜|夕方|早朝|凌晨|早上|上午|中午|下午|晚上";
    let after = "a\\.?m\\b\\.?|p\\.?m\\b\\.?|de la mañana|de la tarde|de la noche|du matin|de l['’]après-midi|du soir|da manhã|da tarde|da noite";
    Regex::new(&format!("(?i)(?:({before})\\s*)?(\\d{{1,2}})(?:\\s?(?::|h|시|時|点)\\s*(?:(\\d{{1,2}})\\s*[분分]?|(반|半))?)?(?:\\s*({after}))?")).expect("a rule of times")
});

/// `HH:MM`. None as well when the words leave open whether it is morning or afternoon, as `3시` does.
pub fn clock(text: &str) -> Option<String> {
    CLOCK.captures_iter(text).find_map(|c| {
        let whole = c.get(0)?;
        let told = c[0][c.get(2)?.end() - whole.start()..].starts_with(|c: char| ":h시時点H ".contains(c));
        if text[whole.end()..].starts_with(['간', '間']) {
            return None;
        }
        let half = c.get(1).or(c.get(5)).map(|m| m.as_str().to_lowercase());
        // A bare number is no time, and neither is a part of a longer one.
        if (!told && half.is_none()) || !stands_alone(text, &whole.range()) || (c.get(1).is_some() && c.get(5).is_none() && !told) {
            return None;
        }
        let marked = c[0].contains([':', 'h', 'H', '시', '時', '点']) || c.get(5).is_some();
        let hour: u32 = c[2].parse().ok()?;
        let minute: u32 = if c.get(4).is_some() { 30 } else { c.get(3).map_or(Some(0), |m| m.as_str().parse().ok())? };
        if !marked || hour > 23 || minute > 59 {
            return None;
        }
        let late = ["오후", "저녁", "밤", "낮", "午後", "夜", "夕方", "中午", "下午", "晚上", "p.m", "pm", "tarde", "noche", "après-midi", "soir", "noite"];
        let hour = match half {
            Some(h) if late.iter().any(|l| h.contains(l)) => match hour {
                12 if ["밤", "夜", "晚上", "noche", "noite"].iter().any(|l| h.contains(l)) => 0,
                // Late at night, after midnight: which day it is stays as written.
                1..=4 if ["밤", "夜"].iter().any(|l| h.contains(l)) => hour,
                1..=11 if !(h == "낮" || h == "中午") || hour < 6 => hour + 12,
                _ => hour,
            },
            Some(_) if hour == 12 => 0,
            Some(_) => hour,
            None if hour >= 13 || c[2].starts_with('0') => hour,
            None => return None,
        };
        Some(format!("{hour:02}:{minute:02}"))
    })
}
