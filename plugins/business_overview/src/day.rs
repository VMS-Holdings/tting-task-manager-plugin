//! Days and months. A month is `YYYY-MM`.
use chrono::{Datelike, Duration, Local, Months, NaiveDate};

pub fn today() -> NaiveDate {
    Local::now().date_naive()
}

pub fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

/// `YYYY-MM-DD` only, in the years a person writes about.
pub fn read(s: &str) -> Option<NaiveDate> {
    let d = NaiveDate::parse_from_str(s, "%Y-%m-%d").ok()?;
    (s.len() == 10 && (2000..2100).contains(&d.year())).then_some(d)
}

pub fn write(d: NaiveDate) -> String {
    d.format("%Y-%m-%d").to_string()
}

pub fn month_of(d: NaiveDate) -> String {
    d.format("%Y-%m").to_string()
}

pub fn first(month: &str) -> Option<NaiveDate> {
    (month.len() == 7).then(|| read(&format!("{month}-01"))).flatten()
}

pub fn shift(month: &str, by: i32) -> String {
    let Some(d) = first(month) else { return month.to_string() };
    let n = Months::new(by.unsigned_abs());
    let moved = if by < 0 { d.checked_sub_months(n) } else { d.checked_add_months(n) };
    month_of(moved.unwrap_or(d))
}

/// The last day of the month, or today while the month goes on.
pub fn end(month: &str, today: NaiveDate) -> Option<NaiveDate> {
    let last = first(month)?.checked_add_months(Months::new(1))? - Duration::days(1);
    Some(if month == month_of(today) { today } else { last })
}

/// A day as a report writes it. `Err` holds the month when only that is written.
pub fn read_any(s: &str, lang: &str, today: NaiveDate) -> Option<Result<NaiveDate, String>> {
    let s = s.trim();
    let digits: String = s.chars().take_while(char::is_ascii_digit).collect();
    if digits.len() == 8 && (s.len() == 8 || s[8..].starts_with([' ', '-'])) {
        return read(&format!("{}-{}-{}", &digits[..4], &digits[4..6], &digits[6..])).map(Ok);
    }
    // A time after the day is left out.
    let mut parts: Vec<u32> = vec![];
    let mut now = String::new();
    let mut marks = String::new();
    for c in s.chars().chain(['\n']) {
        if c.is_ascii_digit() {
            now.push(c);
            continue;
        }
        if !now.is_empty() {
            parts.push(now.parse().ok()?);
            now.clear();
        }
        if c == ':' {
            parts.pop();
            break;
        }
        if !c.is_whitespace() {
            if !"-./年月日년월일".contains(c) {
                break;
            }
            marks.push(c);
        }
    }
    let make = |y: u32, m: u32, d: u32| {
        let y = if y < 100 { y + 2000 } else { y };
        read(&format!("{y:04}-{m:02}-{d:02}")).map(Ok)
    };
    let worded = marks.contains(['월', '月']);
    let day_first = ["es", "fr", "pt-BR"].contains(&lang) || (marks.starts_with('.') && lang != "ko");
    // Without a year it is the latest such day that is not after today.
    let near = |m: u32, d: u32| (0..2).filter_map(|back| NaiveDate::from_ymd_opt(today.year() - back, m, d)).find(|x| *x <= today).map(Ok);
    match parts[..] {
        [y, m, d, ..] if y > 31 || worded => make(y, m, d),
        [y, m, d, ..] if d <= 31 && ["ko", "ja", "zh-Hans"].contains(&lang) => make(y, m, d),
        [a, b, y, ..] => {
            let swap = day_first || a > 12;
            if swap { make(y, b, a) } else { make(y, a, b) }
        }
        [y, m] if y >= 2000 => first(&format!("{y:04}-{m:02}")).map(|d| Err(month_of(d))),
        [a, b] => if day_first && !worded { near(b, a) } else { near(a, b) },
        [m] if worded => near(m, 1).and_then(Result::ok).map(|d| Err(month_of(d))),
        _ => None,
    }
}

/// The first and last day of `1 January ~ 31 March` as a title writes it.
pub fn period(text: &str, lang: &str, today: NaiveDate) -> Option<(NaiveDate, NaiveDate)> {
    // `(월)` after a day is left out.
    let mut text = text.to_string();
    while let Some((open, close)) = text.find('(').and_then(|o| Some((o, o + text[o..].find(')')?))) {
        text.replace_range(open..=close, "");
    }
    let part = |c: char| c.is_ascii_digit() || c.is_whitespace() || "-./年月日년월일".contains(c);
    let groups = |s: &str| s.split(|c: char| !c.is_ascii_digit()).filter(|x| !x.is_empty()).count();
    let marks = ["~", "〜", "～", "–", "—", " - ", " to ", " a ", " au ", " até ", "至", "から", "부터", "-"];
    for (at, mark) in marks.iter().flat_map(|m| text.match_indices(m)) {
        let left = &text[..at];
        let left = &left[left.char_indices().rev().take_while(|(_, c)| part(*c)).last().map_or(at, |(i, _)| i)..];
        let right = text[at + mark.len()..].trim_start();
        let right = &right[..right.find(|c| !part(c)).unwrap_or(right.len())];
        // Without spaces it may be a dash inside a day.
        if mark == "-" && (left.contains('-') || groups(left) != 3 || groups(right) != 3) {
            continue;
        }
        let Some(from) = read_any(left, lang, today) else { continue };
        let Some(from) = from.map_or_else(|m| first(&m), Some) else { continue };
        // The second day may leave out the year.
        let to = if groups(right) < groups(left) { read_any(&format!("{}-{}", from.year(), right.trim()), "ko", today) } else { read_any(right, lang, today) };
        let to = to.and_then(|x| x.map_or_else(|m| end(&m, today), Some));
        if let Some(to) = to.filter(|to| *to > from && from <= today) {
            return Some((from, to.min(today)));
        }
    }
    None
}
