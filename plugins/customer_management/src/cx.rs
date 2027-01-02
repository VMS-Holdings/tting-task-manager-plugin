//! What a piece of work knows besides the data: the language and settings, the moment, and who asked for it.
use chrono::{DateTime, Datelike, Duration, Local, LocalResult, Months, NaiveDate, NaiveDateTime, NaiveTime, TimeZone};
use plugin_kit::{App, Env};

/// Who changed a value, as `history.how` keeps it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum How {
    Person,
    /// A suggestion of the plugin's own AI that the person took.
    Ai,
    /// The app's assistant, through a tool.
    Assistant,
    Import,
    Auto,
}

impl How {
    pub fn key(self) -> &'static str {
        match self {
            How::Person => "person",
            How::Ai => "ai",
            How::Assistant => "assistant",
            How::Import => "import",
            How::Auto => "auto",
        }
    }
}

pub struct Cx {
    pub env: Env,
    /// Milliseconds, UTC.
    pub now: i64,
    pub how: How,
}

impl Cx {
    pub fn new(app: &App, how: How) -> Self {
        Cx { env: app.env(), now: now(), how }
    }

    pub fn t(&self, key: &str, vars: &[(&str, String)]) -> String {
        self.env.texts.t(&self.env.lang, key, vars)
    }

    pub fn today(&self) -> NaiveDate {
        day_of(self.now)
    }
}

#[cfg(test)]
thread_local!(pub static NOW: std::cell::Cell<Option<i64>> = const { std::cell::Cell::new(None) });

/// Tests set the clock with `NOW`.
pub fn now() -> i64 {
    #[cfg(test)]
    if let Some(at) = NOW.get() {
        return at;
    }
    plugin_kit::now_ms()
}

pub fn local(ms: i64) -> DateTime<Local> {
    Local.timestamp_millis_opt(ms).single().unwrap_or_else(Local::now)
}

pub fn day_of(ms: i64) -> NaiveDate {
    local(ms).date_naive()
}

/// A time that daylight saving skips is an hour later, one that comes twice is the first.
pub fn moment(day: NaiveDate, time: NaiveTime) -> i64 {
    let at = NaiveDateTime::new(day, time);
    match Local.from_local_datetime(&at) {
        LocalResult::Single(t) | LocalResult::Ambiguous(t, _) => t.timestamp_millis(),
        LocalResult::None => Local.from_local_datetime(&(at + Duration::hours(1))).earliest().map_or(0, |t| t.timestamp_millis()),
    }
}

pub fn midnight(day: NaiveDate) -> i64 {
    moment(day, NaiveTime::MIN)
}

pub fn day(s: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(s, "%Y-%m-%d").ok().filter(|d| (1900..=2200).contains(&d.year()) && s.len() == 10)
}

pub fn time(s: &str) -> Option<NaiveTime> {
    NaiveTime::parse_from_str(s, "%H:%M").ok().filter(|_| s.len() == 5)
}

pub fn iso(d: NaiveDate) -> String {
    d.format("%Y-%m-%d").to_string()
}

pub fn month_end(d: NaiveDate) -> NaiveDate {
    let first = d.with_day(1).unwrap_or(d);
    first.checked_add_months(Months::new(1)).map_or(d, |n| n - Duration::days(1))
}

/// The same day `n` months later, or the last day of that month.
pub fn months_on(d: NaiveDate, n: u32) -> NaiveDate {
    d.checked_add_months(Months::new(n)).unwrap_or(d)
}

pub fn monday(d: NaiveDate) -> NaiveDate {
    d - Duration::days(d.weekday().num_days_from_monday().into())
}
