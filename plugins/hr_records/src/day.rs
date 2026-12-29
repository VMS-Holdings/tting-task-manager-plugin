//! Days are written `YYYY-MM-DD` everywhere. Only text for people is written in their language.
#[cfg(not(test))]
use chrono::Local;
use chrono::{Datelike, Days, Months, NaiveDate};

pub type Day = NaiveDate;

#[cfg(test)]
thread_local! {
    /// Tests run side by side, each on its own thread. This day unless one sets another.
    pub static TODAY: std::cell::Cell<Day> = const { std::cell::Cell::new(NaiveDate::from_ymd_opt(2026, 12, 29).unwrap()) };
}

/// This computer's date. `HR_RECORDS_TODAY` replaces it in pictures.
pub fn today() -> Day {
    #[cfg(test)]
    return TODAY.get();
    #[cfg(not(test))]
    std::env::var("HR_RECORDS_TODAY").ok().and_then(|d| read(&d)).unwrap_or_else(|| Local::now().date_naive())
}

pub fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

/// `YYYY-MM-DD` only, in the years a person writes about.
pub fn read(s: &str) -> Option<Day> {
    let d = NaiveDate::parse_from_str(s, "%Y-%m-%d").ok()?;
    (s.len() == 10 && (1900..2200).contains(&d.year())).then_some(d)
}

pub fn write(d: Day) -> String {
    d.format("%Y-%m-%d").to_string()
}

pub fn plus(d: Day, days: i64) -> Day {
    let n = Days::new(days.unsigned_abs());
    (if days < 0 { d.checked_sub_days(n) } else { d.checked_add_days(n) }).unwrap_or(d)
}

/// A day that the month does not have becomes its last day.
pub fn plus_months(d: Day, months: i32) -> Day {
    let n = Months::new(months.unsigned_abs());
    (if months < 0 { d.checked_sub_months(n) } else { d.checked_add_months(n) }).unwrap_or(d)
}

pub fn last_of_month(d: Day) -> Day {
    plus(plus_months(d.with_day(1).unwrap_or(d), 1), -1)
}

/// Whole months from `a` to `b`: the most that can be added to `a` without passing `b`.
pub fn months_between(a: Day, b: Day) -> i32 {
    let n = (b.year() - a.year()) * 12 + b.month() as i32 - a.month() as i32;
    if n > 0 && plus_months(a, n) > b { n - 1 } else { n.max(0) }
}

const EN: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
const ES: [&str; 12] = ["enero", "febrero", "marzo", "abril", "mayo", "junio", "julio", "agosto", "septiembre", "octubre", "noviembre", "diciembre"];
const FR: [&str; 12] = ["janvier", "février", "mars", "avril", "mai", "juin", "juillet", "août", "septembre", "octobre", "novembre", "décembre"];
const PT: [&str; 12] = ["janeiro", "fevereiro", "março", "abril", "maio", "junho", "julho", "agosto", "setembro", "outubro", "novembro", "dezembro"];
/// From Monday.
const WEEK: [(&str, [&str; 7]); 7] = [
    ("en", ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"]),
    ("ko", ["월요일", "화요일", "수요일", "목요일", "금요일", "토요일", "일요일"]),
    ("ja", ["月曜日", "火曜日", "水曜日", "木曜日", "金曜日", "土曜日", "日曜日"]),
    ("zh-Hans", ["星期一", "星期二", "星期三", "星期四", "星期五", "星期六", "星期日"]),
    ("es", ["lunes", "martes", "miércoles", "jueves", "viernes", "sábado", "domingo"]),
    ("fr", ["lundi", "mardi", "mercredi", "jeudi", "vendredi", "samedi", "dimanche"]),
    ("pt-BR", ["segunda-feira", "terça-feira", "quarta-feira", "quinta-feira", "sexta-feira", "sábado", "domingo"]),
];

pub fn weekday(lang: &str, d: Day) -> &'static str {
    let names = WEEK.iter().find(|(l, _)| *l == lang).map_or(&WEEK[0].1, |(_, n)| n);
    names[d.weekday().num_days_from_monday() as usize]
}

/// `1월 4일`, `January 4`.
pub fn short(lang: &str, d: Day) -> String {
    let (m, n) = (d.month(), d.day());
    let i = d.month0() as usize;
    match lang {
        "ko" => format!("{m}월 {n}일"),
        "ja" | "zh-Hans" => format!("{m}月{n}日"),
        "es" => format!("{n} de {}", ES[i]),
        "fr" => format!("{} {}", if n == 1 { "1er".into() } else { n.to_string() }, FR[i]),
        "pt-BR" => format!("{} de {}", if n == 1 { "1º".into() } else { n.to_string() }, PT[i]),
        _ => format!("{} {n}", EN[i]),
    }
}

/// `2027년 1월 4일`, `January 4, 2027`.
pub fn long(lang: &str, d: Day) -> String {
    let y = d.year();
    match lang {
        "ko" => format!("{y}년 {}", short(lang, d)),
        "ja" | "zh-Hans" => format!("{y}年{}", short(lang, d)),
        "es" | "pt-BR" => format!("{} de {y}", short(lang, d)),
        "fr" => format!("{} {y}", short(lang, d)),
        _ => format!("{}, {y}", short(lang, d)),
    }
}

/// `2027년 1월`, `January 2027`.
pub fn month(lang: &str, d: Day) -> String {
    let (y, m, i) = (d.year(), d.month(), d.month0() as usize);
    match lang {
        "ko" => format!("{y}년 {m}월"),
        "ja" | "zh-Hans" => format!("{y}年{m}月"),
        "es" => format!("{} de {y}", ES[i]),
        "fr" => format!("{} {y}", FR[i]),
        "pt-BR" => format!("{} de {y}", PT[i]),
        _ => format!("{} {y}", EN[i]),
    }
}
