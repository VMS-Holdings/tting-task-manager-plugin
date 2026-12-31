//! Days in a text as people write them: `1/15`, `이번 주 금요일`, `3일 안에`, `end of next month`, `1/5~1/10`.
use crate::dates;
use chrono::{Datelike, Months, NaiveDate, Weekday};
use regex_lite::{Captures, Regex};
use std::ops::Range;
use std::sync::OnceLock;

/// Which year or week a day belongs to when the text does not say it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Near {
    /// From today on: when something is due.
    Next,
    /// Until today: when something came in.
    Last,
    /// Whichever is closer to today.
    Closest,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    pub at: Range<usize>,
    /// None: there is no such day, as in `2/30`.
    pub day: Option<NaiveDate>,
    /// The end of `1/5~1/10`, or so many days from the day of the document.
    pub ends: bool,
}

pub struct Asked<'a> {
    pub today: NaiveDate,
    /// The day of the document, for `3일 안에`.
    pub base: NaiveDate,
    pub lang: &'a str,
    pub near: Near,
}

const MONTH: &str = r"(january|february|march|april|may|june|july|august|september|october|november|december|jan|feb|mar|apr|jun|jul|aug|sept|sep|oct|nov|dec|enero|febrero|marzo|abril|mayo|junio|julio|agosto|septiembre|octubre|noviembre|diciembre|janvier|f[ée]vrier|mars|avril|mai|juin|juillet|ao[ûu]t|septembre|octobre|novembre|d[ée]cembre|janeiro|fevereiro|mar[çc]o|maio|junho|julho|setembro|outubro|novembro|dezembro)";

fn month(name: &str) -> Option<u32> {
    let name = crate::bank::names::plain(name);
    if name.starts_with("juil") || name.starts_with("jul") {
        return Some(7);
    }
    if name.starts_with("juin") || name.starts_with("jun") {
        return Some(6);
    }
    let all: [(&str, u32); 21] = [
        ("jan", 1), ("ene", 1), ("feb", 2), ("fev", 2), ("mar", 3), ("apr", 4), ("abr", 4), ("avr", 4), ("may", 5), ("mai", 5), ("aug", 8), ("ago", 8), ("aou", 8), ("sep", 9), ("set", 9), ("oct", 10), ("out", 10),
        ("nov", 11), ("dec", 12), ("dic", 12), ("dez", 12),
    ];
    all.iter().find(|(p, _)| name.starts_with(p)).map(|(_, n)| *n)
}

#[derive(Clone, Copy)]
enum How {
    YearFirst,
    Short,
    Digits,
    MonthDay,
    NameDay,
    DayName,
    Slash,
    Loose,
    OnlyDay,
    NextMonthDay,
    ThisMonthDay,
    MonthEnd,
    NextMonthEnd,
    NamedMonthEnd,
    YearEnd,
    Shift(i64),
    AsianWeekday,
    ChineseWeekday,
    Weekday,
    Within,
}

fn patterns() -> &'static [(How, Regex)] {
    static ALL: OnceLock<Vec<(How, Regex)>> = OnceLock::new();
    ALL.get_or_init(|| {
        let all: &[(How, &str)] = &[
            (How::YearFirst, r"(\d{4})\s*[-./년年]\s*(\d{1,2})\s*[-./월月]\s*(\d{1,2})(?:\s*[일日号號])?"),
            (How::Short, r"'?(\d{1,2})([-./])(\d{1,2})[-./](\d{4}|\d{2})"),
            (How::Short, r"'?(\d{2})(년|年)\s*(\d{1,2})[월月]\s*(\d{1,2})[일日]?"),
            (How::Digits, r"(20\d{2})(\d{2})(\d{2})"),
            (How::MonthDay, r"(\d{1,2})\s*[월月]\s*(\d{1,2})(?:\s*[일日号號])?"),
            (How::NameDay, &format!(r"(?i){MONTH}\.?\s+(\d{{1,2}})(?:st|nd|rd|th)?(?:,?\s+(\d{{4}}))?")),
            (How::DayName, &format!(r"(?i)(\d{{1,2}})(?:st|nd|rd|th|er|º)?\s+(?:de\s+|of\s+)?{MONTH}\.?(?:,?\s+(?:de\s+)?(\d{{4}}))?")),
            (How::Slash, r"(\d{1,2})/(\d{1,2})"),
            (How::Loose, r"(\d{1,2})[-.](\d{1,2})"),
            (How::NextMonthDay, r"(?:다음\s*달|내달|익월|차월|来月|翌月|下个?月)の?\s*(\d{1,2})\s*[일日号]"),
            (How::ThisMonthDay, r"(?:이번\s*달|이달|금월|当月|今月|本月|这个?月)の?\s*(\d{1,2})\s*[일日号]"),
            (How::OnlyDay, r"(\d{1,2})\s*일\s*(?:까지|자|날|에|전)"),
            (How::OnlyDay, r"(\d{1,2})\s*(?:日まで|日之前|号之前|日前|号前|日締め)"),
            (How::OnlyDay, r"(?i)(?:\bd[ií]a|\bthe)\s+(\d{1,2})(?:st|nd|rd|th)?"),
            (How::NextMonthEnd, r"(?:다음\s*달|내달|익월|차월)\s*말(?:일)?|来月末|翌月末|下个?月底|下月末|下个月末"),
            (How::NextMonthEnd, r"(?i)end of next month|(?:fin|finales|final) del? (?:pr[óo]ximo mes|mes (?:que viene|pr[óo]ximo))|fin du mois prochain|(?:fim|final) do (?:pr[óo]ximo m[êe]s|m[êe]s que vem)"),
            (How::NamedMonthEnd, r"(\d{1,2})\s*[월月]\s*[말末底]일?"),
            (How::MonthEnd, r"(?:이번\s*달|이달|금월|당월)\s*말(?:일)?|월말|말일|今月末|当月末|月末|本月底|这个?月底|月底"),
            (How::MonthEnd, r"(?i)end of (?:this |the )?month|month[- ]end|(?:fin|finales|final) de(?:l| este)? mes|fin (?:du|de ce) mois|(?:fim|final) d(?:o|este) m[êe]s"),
            (How::YearEnd, r"(?i)연말|올해\s*말|年末|年底|end of (?:the |this )?year|fin(?:ales)? de(?:l)? a[ñn]o|fin (?:de l'|d')ann[ée]e|(?:fim|final) d[oe] ano"),
            (How::Shift(2), r"(?i)모레|明後日|后天|後天|day after tomorrow|pasado ma[ñn]ana|apr[èe]s-demain|depois de amanh[ãa]"),
            (How::Shift(1), r"(?i)내일|명일|明日|翌日|明天|\btomorrow\b|\bpara ma[ñn]ana\b|\bdemain\b|\bamanh[ãa]"),
            (How::Shift(0), r"(?i)오늘|금일|今日|本日|今天|\btoday\b|\bhoy\b|aujourd'hui|\bhoje\b"),
            (How::Shift(-1), r"(?i)어제|昨日|昨天|\byesterday\b|\bayer\b|\bhier\b|\bontem\b"),
            (How::AsianWeekday, r"(?:(이번\s*주|금주|다음\s*주|차주|내주|다다음\s*주|今週|来週|再来週)の?\s*)?([월화수목금토일])요일"),
            (How::AsianWeekday, r"(?:(今週|来週|再来週)の?\s*)?([月火水木金土日])曜日?"),
            (How::AsianWeekday, r"(今週|来週|再来週)の?\s*([月火水木金土日])"),
            (How::ChineseWeekday, r"(下下|下|这|這|本)?个?(?:周|週|星期|礼拜)([一二三四五六日天])"),
            (How::Weekday, r"(?i)\b(?:(this|next|este|pr[óo]ximo|esta|pr[óo]xima|ce)\s+)?(monday|tuesday|wednesday|thursday|friday|saturday|sunday|lunes|martes|mi[ée]rcoles|jueves|viernes|s[áa]bado|domingo|lundi|mardi|mercredi|jeudi|vendredi|samedi|dimanche|segunda-feira|ter[çc]a-feira|quarta-feira|quinta-feira|sexta-feira|sexta)\b"),
            (How::Within, r"()(일주일|한\s*주|한\s*달|보름)\s*(?:안|이내|내|후|뒤)(?:에|로)?"),
            (How::Within, r"(\d{1,3})\s*(일|주일|주|개월|달)\s*(?:안|이내|내|후|뒤)(?:에|로)?"),
            (How::Within, r"유효\s*기간\D{0,6}(\d{1,3})\s*(일|주일|주|개월|달)"),
            (How::Within, r"(\d{1,3})\s*(日|週間|か月|ヶ月|カ月)(?:以内|後)"),
            (How::Within, r"(\d{1,3})\s*(天|日|周|个月)(?:之内|以内|内|后)"),
            (How::Within, r"(?i)\b(?:within|in|valid for|net)\s+(\d{1,3})(?:\s*(days?|weeks?|months?))?\b"),
            (How::Within, r"(?i)\b(?:en|dentro de|en un plazo de|dans|sous|sous un d[ée]lai de|d'ici|em|em at[ée])\s+(\d{1,3})\s+(d[ií]as?|semanas?|mes(?:es)?|jours?|semaines?|mois)"),
        ];
        all.iter().map(|(how, p)| (*how, Regex::new(p).expect("a pattern of this file"))).collect()
    })
}

fn at(year: i32, month: u32, day: u32) -> Option<NaiveDate> {
    NaiveDate::from_ymd_opt(year, month, day)
}

impl Asked<'_> {
    /// A month and a day without a year. None: that year has no such day.
    fn in_year(&self, month: u32, day: u32) -> Option<NaiveDate> {
        let (this, now) = (self.today.year(), (self.today.month(), self.today.day()));
        match self.near {
            Near::Next => at(if (month, day) >= now { this } else { this + 1 }, month, day),
            Near::Last => at(if (month, day) <= now { this } else { this - 1 }, month, day),
            Near::Closest => [this - 1, this, this + 1].iter().filter_map(|y| at(*y, month, day)).min_by_key(|d| (*d - self.today).num_days().abs()),
        }
    }

    fn in_month(&self, day: u32) -> Option<NaiveDate> {
        let now = self.today.day();
        let by = match self.near {
            Near::Next if day < now => 1,
            Near::Last if day > now => -1,
            _ => 0,
        };
        self.month(by)?.with_day(day)
    }

    /// The first day of the month so many months away.
    fn month(&self, by: i32) -> Option<NaiveDate> {
        let first = self.today.with_day(1)?;
        if by < 0 { first.checked_sub_months(Months::new(by.unsigned_abs())) } else { first.checked_add_months(Months::new(by.unsigned_abs())) }
    }

    /// `weeks` from this week, which begins on Monday. None: the closest one on the side of `near`.
    fn weekday(&self, day: Weekday, weeks: Option<i64>) -> NaiveDate {
        let monday = dates::plus(self.today, -i64::from(self.today.weekday().num_days_from_monday()));
        let here = dates::plus(monday, i64::from(day.num_days_from_monday()));
        match (weeks, self.near) {
            (Some(n), _) => dates::plus(here, n * 7),
            (None, Near::Last) => if here > self.today { dates::plus(here, -7) } else { here },
            (None, _) => if here < self.today { dates::plus(here, 7) } else { here },
        }
    }

    fn pair(&self, a: u32, b: u32) -> (u32, u32) {
        let day_first = ["es", "fr", "pt-BR"].contains(&self.lang);
        let (month, day) = if day_first { (b, a) } else { (a, b) };
        if month > 12 && day <= 12 { (day, month) } else { (month, day) }
    }

    fn read(&self, how: How, c: &Captures) -> Option<Option<NaiveDate>> {
        let text = |n: usize| c.get(n).map_or("", |m| m.as_str());
        let n = |k: usize| text(k).parse::<u32>().ok();
        Some(match how {
            How::YearFirst | How::Digits => at(text(1).parse().ok()?, n(2)?, n(3)?),
            How::Short => {
                let (a, b, last) = (n(1)?, n(3)?, n(4)?);
                let year_first = text(4).len() == 2 && ["ko", "ja", "zh-Hans"].contains(&self.lang);
                if year_first || matches!(text(2), "년" | "年") {
                    at(2000 + a as i32, b, last)
                } else {
                    let (month, day) = self.pair(a, b);
                    at(if last < 100 { 2000 + last as i32 } else { last as i32 }, month, day)
                }
            }
            How::MonthDay => self.in_year(n(1)?, n(2)?),
            How::NameDay | How::DayName => {
                let (name, day) = if matches!(how, How::NameDay) { (1, 2) } else { (2, 1) };
                let (month, day) = (month(text(name))?, n(day)?);
                match n(3) {
                    Some(year) => at(year as i32, month, day),
                    None => self.in_year(month, day),
                }
            }
            How::Slash => {
                let (month, day) = self.pair(n(1)?, n(2)?);
                self.in_year(month, day)
            }
            // "1.5" and "1-2" are days only where nothing else is expected.
            How::Loose => {
                if self.near != Near::Last || (text(1).len(), text(2).len()) != (2, 2) {
                    return None;
                }
                let (month, day) = self.pair(n(1)?, n(2)?);
                Some(self.in_year(month, day)?)
            }
            How::OnlyDay => self.in_month(n(1)?),
            How::NextMonthDay => self.month(1)?.with_day(n(1)?),
            How::ThisMonthDay => self.month(0)?.with_day(n(1)?),
            How::MonthEnd => Some(dates::month_end(self.today)),
            How::NextMonthEnd => Some(dates::month_end(self.month(1)?)),
            How::NamedMonthEnd => {
                let first = at(self.today.year(), n(1)?, 1);
                first.map(dates::month_end).map(|d| if self.near == Near::Next && d < self.today { dates::month_end(at(d.year() + 1, d.month(), 1).unwrap_or(d)) } else { d })
            }
            How::YearEnd => at(self.today.year(), 12, 31),
            How::Shift(by) => Some(dates::plus(self.today, by)),
            How::AsianWeekday => {
                let day = week(text(2), &["월月", "화火", "수水", "목木", "금金", "토土", "일日"])?;
                let which: String = text(1).split_whitespace().collect();
                let weeks = match which.as_str() {
                    "" => None,
                    "이번주" | "금주" | "今週" => Some(0),
                    "다다음주" | "再来週" => Some(2),
                    _ => Some(1),
                };
                Some(self.weekday(day, weeks))
            }
            How::ChineseWeekday => {
                let day = week(text(2), &["一", "二", "三", "四", "五", "六", "日天"])?;
                Some(self.weekday(day, match text(1) {
                    "" => None,
                    "下" => Some(1),
                    "下下" => Some(2),
                    _ => Some(0),
                }))
            }
            How::Weekday => {
                let name = crate::bank::names::plain(text(2));
                let head: String = name.chars().take(3).collect();
                let day = match head.as_str() {
                    "mon" | "lun" | "seg" => Weekday::Mon,
                    "tue" | "mar" | "ter" => Weekday::Tue,
                    "wed" | "mie" | "mer" | "qua" => Weekday::Wed,
                    "thu" | "jue" | "jeu" | "qui" => Weekday::Thu,
                    "fri" | "vie" | "ven" | "sex" => Weekday::Fri,
                    "sat" | "sab" | "sam" => Weekday::Sat,
                    _ => Weekday::Sun,
                };
                Some(self.weekday(day, match text(1).to_ascii_lowercase().as_str() {
                    "next" => Some(1),
                    "this" => Some(0),
                    _ => None,
                }))
            }
            How::Within => {
                let unit = text(2).to_lowercase();
                let count: u32 = n(1).unwrap_or(if unit == "보름" { 15 } else { 1 });
                let months = ["개월", "달", "か月", "ヶ月", "カ月", "个月", "mes", "mois"].iter().any(|w| unit.ends_with(w)) || unit.starts_with("month") || unit.starts_with("mes");
                let weeks = ["주", "週", "周", "week", "sem"].iter().any(|w| unit.contains(w));
                if months { self.base.checked_add_months(Months::new(count)) } else { Some(dates::plus(self.base, i64::from(count) * if weeks { 7 } else { 1 })) }
            }
        })
    }
}

fn week(name: &str, days: &[&str]) -> Option<Weekday> {
    let n = days.iter().position(|d| d.contains(name))?;
    Weekday::try_from(n as u8).ok()
}

/// Not cut out of a longer number, such as an amount or a phone number.
fn whole(text: &str, at: &Range<usize>) -> bool {
    let (before, after) = (&text[..at.start], &text[at.end..]);
    let digit = |c: Option<char>| c.is_some_and(|c| c.is_ascii_digit());
    let mut back = before.chars().rev();
    let last = back.next();
    let mut ahead = after.chars();
    let next = ahead.next();
    let starts = text[at.clone()].starts_with(|c: char| c.is_ascii_digit());
    let ends = text[at.clone()].ends_with(|c: char| c.is_ascii_digit());
    !(starts && (digit(last) || (matches!(last, Some('-' | '.' | '/' | ',' | '*')) && digit(back.next())) || last.is_some_and(|c| c.is_ascii_alphabetic())))
        && !(ends && (digit(next) || (matches!(next, Some('-' | '/' | ',' | '*')) && digit(ahead.next()))))
}

const TO: &[&str] = &["~", "-", "–", "—", "부터", "から", "到", "至", "to", "until", "through", "a", "al", "au", "à", "até"];

/// The days of the text, in its order.
pub fn all(text: &str, asked: &Asked) -> Vec<Found> {
    let mut found: Vec<Found> = vec![];
    for (how, pattern) in patterns() {
        for c in pattern.captures_iter(text) {
            let Some(at) = c.get(0).map(|m| m.range()).filter(|at| whole(text, at)) else { continue };
            if let Some(day) = asked.read(*how, &c) {
                found.push(Found { at, day, ends: matches!(how, How::Within) });
            }
        }
    }
    found.sort_by_key(|f| (f.at.start, std::cmp::Reverse(f.at.end)));
    let mut out: Vec<Found> = vec![];
    for mut f in found {
        if let Some(last) = out.last_mut() {
            if f.at.start < last.at.end {
                continue;
            }
            let between = text[last.at.end..f.at.start].trim().to_lowercase();
            if last.day.is_some() && f.day >= last.day && TO.contains(&between.as_str()) {
                f.at.start = last.at.start;
                f.ends = true;
                out.pop();
            }
        }
        out.push(f);
    }
    for f in &mut out {
        until_day(text, f);
    }
    out
}

/// `1/5~10`, `1월 5일~10일`: the second day is of the same month.
fn until_day(text: &str, f: &mut Found) {
    static REST: OnceLock<Regex> = OnceLock::new();
    let rest = REST.get_or_init(|| Regex::new(r"^\s*[~–—]\s*(\d{1,2})(?:\s*[일日号])?").expect("a pattern of this file"));
    let Some(c) = rest.captures(&text[f.at.end..]) else { return };
    let (Some(first), Some(all), Some(day)) = (f.day, c.get(0), c.get(1).and_then(|m| m.as_str().parse().ok())) else { return };
    if text[f.at.end + all.end()..].starts_with(['/', '.', '월', '月', '-']) {
        return;
    }
    let month = if day >= first.day() { Some(first) } else { first.with_day(1).and_then(|d| d.checked_add_months(Months::new(1))) };
    f.day = month.and_then(|m| m.with_day(day));
    f.ends = true;
    f.at.end += all.end();
}

/// The one day a piece of text is about.
pub fn one(text: &str, asked: &Asked) -> Option<Found> {
    all(text, asked).into_iter().last()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(today: &str, lang: &str, near: Near, text: &str) -> String {
        let today = dates::parse(today).unwrap();
        let found = all(text, &Asked { today, base: today, lang, near });
        found.iter().map(|f| f.day.map_or("none".into(), dates::text)).collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn a_day_without_a_year_is_the_closest_on_its_side() {
        assert_eq!(read("2027-01-02", "ko", Near::Last, "12/30 14:22 입금"), "2026-12-30");
        assert_eq!(read("2026-12-30", "ko", Near::Next, "1/15까지"), "2027-01-15");
        assert_eq!(read("2026-12-30", "ko", Near::Next, "12월 30일"), "2026-12-30");
        assert_eq!(read("2027-01-02", "ko", Near::Closest, "12/30"), "2026-12-30");
        assert_eq!(read("2026-12-31", "ko", Near::Next, "2월 30일"), "none");
        assert_eq!(read("2026-12-31", "ko", Near::Next, "15일까지"), "2027-01-15");
    }

    #[test]
    fn words_count_from_today() {
        // 2026-12-31 is a Thursday.
        for (text, want) in [
            ("이번 주 금요일까지", "2027-01-01"), ("다음 주 월요일", "2027-01-04"), ("금요일", "2027-01-01"), ("수요일", "2027-01-06"), ("다음 달 말", "2027-01-31"), ("이달 말", "2026-12-31"), ("월말까지", "2026-12-31"),
            ("다음달 15일", "2027-01-15"), ("2월 말", "2027-02-28"), ("3일 안에", "2027-01-03"), ("2주 이내", "2027-01-14"), ("견적 유효기간: 30일", "2027-01-30"), ("내일", "2027-01-01"), ("모레까지", "2027-01-02"), ("한 달 안에", "2027-01-31"),
            ("연말", "2026-12-31"),
        ] {
            assert_eq!(read("2026-12-31", "ko", Near::Next, text), want, "{text}");
        }
        for (lang, text, want) in [
            ("en", "by next Friday", "2027-01-08"), ("en", "January 15th, 2027", "2027-01-15"), ("en", "15 Jan", "2027-01-15"), ("en", "end of next month", "2027-01-31"), ("en", "within 10 days", "2027-01-10"), ("en", "net 30", "2027-01-30"),
            ("ja", "来週の金曜日まで", "2027-01-08"), ("ja", "来月末", "2027-01-31"), ("ja", "1月15日", "2027-01-15"), ("ja", "7日以内", "2027-01-07"), ("zh-Hans", "下周五", "2027-01-08"), ("zh-Hans", "下个月底", "2027-01-31"), ("zh-Hans", "3天内", "2027-01-03"),
            ("es", "15 de enero", "2027-01-15"), ("es", "fin de mes", "2026-12-31"), ("es", "próximo viernes", "2027-01-01"), ("fr", "15 janvier 2027", "2027-01-15"), ("fr", "dans 5 jours", "2027-01-05"), ("fr", "15/01", "2027-01-15"),
            ("pt-BR", "sexta-feira", "2027-01-01"), ("pt-BR", "10 de março", "2027-03-10"), ("pt-BR", "05/02/2027", "2027-02-05"), ("en", "02/05/2027", "2027-02-05"), ("ko", "27.1.15", "2027-01-15"),
        ] {
            assert_eq!(read("2026-12-31", lang, Near::Next, text), want, "{text}");
        }
    }

    #[test]
    fn a_range_is_its_last_day() {
        for text in ["1/5~1/10", "1월 5일 ~ 1월 10일", "1월 5일~10일", "1/5부터 1/10까지", "2027-01-05 - 2027-01-10"] {
            assert_eq!(read("2026-12-31", "ko", Near::Next, text), "2027-01-10", "{text}");
        }
        assert_eq!(read("2026-12-31", "en", Near::Next, "Jan 5 to Jan 10"), "2027-01-10");
    }

    #[test]
    fn other_numbers_are_no_days() {
        assert_eq!(read("2026-12-31", "ko", Near::Next, "010-1234-5678 의자 8개 450,000원 1.5 2시간 000-00-00000 110-12-345678"), "");
    }
}
