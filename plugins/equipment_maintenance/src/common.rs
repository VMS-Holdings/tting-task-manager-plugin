//! What every part of the server uses: the connection with the time of the call, numbers kept as integers, days and shared lookups.
use chrono::{DateTime, Days, Local, LocalResult, NaiveDate, NaiveDateTime, NaiveTime, TimeZone};
use plugin_kit::rpc::{Out, user};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Number, Value, json};
use plugin_kit::{Env, db};

pub const HOUR: i64 = 3_600_000;
pub const DAY: i64 = 24 * HOUR;
pub const QTY: i64 = 100;
pub const PRICE: i64 = 10_000;
pub const READING: i64 = 10_000;

/// One call: every method takes this and its arguments.
pub struct Cx<'a> {
    pub c: &'a Connection,
    pub env: &'a Env,
    pub now: i64,
}

impl Cx<'_> {
    /// A text in the person's language.
    pub fn t(&self, key: &str, vars: &[(&str, String)]) -> String {
        self.env.texts.t(&self.env.lang, key, vars)
    }

    pub fn today(&self) -> NaiveDate {
        day_of(self.now)
    }

    /// The next number of `kind` (request, work, order). A number is never used twice.
    pub fn number(&self, kind: &str) -> Out<i64> {
        let sql = "INSERT INTO numbers (kind, last) VALUES (?1, 1) ON CONFLICT (kind) DO UPDATE SET last = last + 1 RETURNING last";
        Ok(self.c.query_row(sql, [kind], |r| r.get(0))?)
    }
}

// ---------- numbers ----------
/// Whole units of `1 / scale`, a half rounded up. None when there is no number or it is out of reach.
pub fn units(v: &Value, scale: i64) -> Option<i64> {
    let n = v.as_f64().or_else(|| v.as_str()?.trim().parse().ok())?;
    let whole = (n * scale as f64 + 1e-6 * n.signum()).round();
    (whole.abs() < 1e15).then_some(whole as i64)
}

/// Like `units`, but a number with more places than are kept is refused and not rounded.
pub fn exact(v: &Value, scale: i64) -> Option<i64> {
    let given = v.as_f64().or_else(|| v.as_str()?.trim().parse().ok())?;
    units(v, scale).filter(|n| (given * scale as f64 - *n as f64).abs() <= 1e-4)
}

pub fn number(n: i64, scale: i64) -> Value {
    if n % scale == 0 { json!(n / scale) } else { Number::from_f64(n as f64 / scale as f64).map_or(Value::Null, Value::Number) }
}

pub fn number_or_null(n: Option<i64>, scale: i64) -> Value {
    n.map_or(Value::Null, |n| number(n, scale))
}

/// `a / b` with a half rounded up, also below zero.
pub fn divide(a: i128, b: i128) -> i64 {
    (a * 2 + b).div_euclid(b * 2) as i64
}

pub fn digits(currency: &str) -> u32 {
    if matches!(currency, "KRW" | "JPY" | "VND" | "CLP") { 0 } else { 2 }
}

/// How many smallest units one main unit of the currency has.
pub fn minor(currency: &str) -> i64 {
    10_i64.pow(digits(currency))
}

/// Quantity times unit price, in the smallest unit of the currency.
pub fn amount(qty: i64, price: i64, currency: &str) -> i64 {
    divide(i128::from(qty) * i128::from(price) * i128::from(minor(currency)), i128::from(QTY * PRICE))
}

/// Minutes at a price for an hour, in the smallest unit of the currency.
pub fn labor(minutes: i64, rate: i64, currency: &str) -> i64 {
    divide(i128::from(minutes) * i128::from(rate) * i128::from(minor(currency)), i128::from(60 * PRICE))
}

// ---------- days ----------
/// The moment of a local time. In the hour a clock skips, the first moment after it.
pub fn moment(at: NaiveDateTime) -> i64 {
    let mut at = at;
    loop {
        match Local.from_local_datetime(&at) {
            LocalResult::Single(t) | LocalResult::Ambiguous(t, _) => return t.timestamp_millis(),
            LocalResult::None => at += chrono::Duration::minutes(1),
        }
    }
}

pub fn local(ms: i64) -> NaiveDateTime {
    DateTime::from_timestamp_millis(ms).unwrap_or_default().with_timezone(&Local).naive_local()
}

pub fn day_of(ms: i64) -> NaiveDate {
    local(ms).date()
}

pub fn start_of(day: NaiveDate) -> i64 {
    moment(day.and_time(NaiveTime::MIN))
}

pub fn plus(day: NaiveDate, days: i64) -> NaiveDate {
    if days >= 0 { day.checked_add_days(Days::new(days as u64)) } else { day.checked_sub_days(Days::new(days.unsigned_abs())) }.unwrap_or(day)
}

pub fn day(v: &Value) -> Option<NaiveDate> {
    v.as_str()?.trim().parse().ok()
}

// ---------- arguments ----------
pub fn id(a: &Value, key: &str) -> Out<i64> {
    a[key].as_i64().ok_or_else(|| user("error.gone"))
}

pub fn ids(v: &Value) -> Vec<i64> {
    let mut out = vec![];
    for id in v.as_array().into_iter().flatten().filter_map(Value::as_i64) {
        if !out.contains(&id) {
            out.push(id);
        }
    }
    out
}

/// Ids kept as a JSON array in a column.
pub fn kept_ids(text: &str) -> Vec<i64> {
    plugin_kit::serde_json::from_str(text).unwrap_or_default()
}

pub fn keep_ids(ids: &[i64]) -> String {
    json!(ids).to_string()
}

/// A text of at most `max` letters. A longer one is an error and not cut.
pub fn text(a: &Value, key: &str, max: usize) -> Out<String> {
    let s = a[key].as_str().unwrap_or_default().trim().to_string();
    if s.chars().count() > max { Err(user(format!("bad.{key}"))) } else { Ok(s) }
}

/// One of `of`, or `bad.<key>`.
pub fn choice(a: &Value, key: &str, of: &[&str]) -> Out<String> {
    a[key].as_str().filter(|v| of.contains(v)).map(String::from).ok_or_else(|| user(format!("bad.{key}")))
}

// ---------- preferences ----------
pub struct Prefs {
    pub me: Option<i64>,
    pub currency: String,
    pub rate: Option<i64>,
    pub goal_between: Option<f64>,
    pub goal_repair: Option<f64>,
    pub notices: bool,
    /// The screen that was open last.
    pub view: String,
}

pub fn prefs(x: &Cx) -> Out<Prefs> {
    let p = db::setting(x.c, "prefs")?;
    let own = match x.env.lang.as_str() {
        "ko" => "KRW",
        "ja" => "JPY",
        "zh-Hans" => "CNY",
        "es" | "fr" => "EUR",
        "pt-BR" => "BRL",
        _ => "USD",
    };
    Ok(Prefs {
        me: p["me"].as_i64(),
        currency: p["currency"].as_str().unwrap_or(own).to_string(),
        rate: units(&p["rate"], PRICE),
        goal_between: p["goal_between"].as_f64(),
        goal_repair: p["goal_repair"].as_f64(),
        notices: p["notices"].as_bool().unwrap_or(true),
        view: p["view"].as_str().unwrap_or("requests").to_string(),
    })
}
