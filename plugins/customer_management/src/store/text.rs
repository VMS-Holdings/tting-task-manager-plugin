//! Values as people read them, in the same form as the screen's `ui/values.js`.
use super::settings::{currency, decimals};
use super::stages;
use crate::cx::{self, Cx, day_of};
use crate::fields::{self, Type};
use chrono::{Datelike, NaiveDate};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::Value;

/// `None` when nothing is left after the space around it.
pub fn filled(s: &str) -> Option<String> {
    Some(s.trim()).filter(|s| !s.is_empty()).map(String::from)
}

pub fn value_text(cx: &Cx, c: &Connection, kind: &str, field: &str, value: &Value) -> String {
    let none = || cx.t("none", &[]);
    let whole = super::int(value);
    match fields::get(kind, field).map_or(Type::Text, |f| f.ty) {
        _ if value.is_null() => none(),
        Type::Money => whole.map_or_else(none, |n| money_text(cx, c, n)),
        Type::Date => value.as_str().and_then(cx::day).map_or_else(none, |d| day_text(cx, d)),
        Type::Moment => whole.map_or_else(none, |at| day_text(cx, day_of(at))),
        Type::Choice(_) => cx.t(&format!("opt.{field}.{}", value.as_str().unwrap_or_default()), &[]),
        Type::Stage => stages::stages(c).unwrap_or_default().into_iter().find(|s| Some(s.id) == whole).map_or_else(none, |s| s.name),
        Type::Percent => cx.t("percent", &[("n", value.to_string())]),
        Type::Flag => cx.t(if value == &Value::Bool(true) { "flag.yes" } else { "flag.no" }, &[]),
        Type::Int => whole.map_or_else(none, |n| grouped(&cx.env.lang, n, 0)),
        _ => value.as_str().or_else(|| value["name"].as_str()).map_or_else(|| value.to_string(), String::from),
    }
}

/// A value of an activity, for telling the person what it is now.
pub fn act_text(cx: &Cx, kind: &str, key: &str, value: &Value) -> String {
    let word = value.as_str().unwrap_or_default();
    match key {
        _ if value.is_null() => cx.t("none", &[]),
        "outcome" | "priority" | "task_type" | "channel" => cx.t(&format!("opt.{key}.{word}"), &[]),
        "direction" => cx.t(&format!("opt.{}.{word}", if kind == "call" { "direction_call" } else { key }), &[]),
        "due" => cx::day(word).map_or_else(String::new, |d| day_text(cx, d)),
        "at" | "end_at" => super::int(value).map_or_else(String::new, |at| format!("{} {}", day_text(cx, day_of(at)), cx::local(at).format("%H:%M"))),
        _ => value.as_str().map_or_else(|| value.to_string(), String::from),
    }
}

pub fn money_text(cx: &Cx, c: &Connection, amount: i64) -> String {
    money_in(cx, &currency(cx, c), amount)
}

pub fn money_in(cx: &Cx, currency: &str, amount: i64) -> String {
    cx.t(&format!("money.{currency}"), &[("n", grouped(&cx.env.lang, amount, decimals(currency)))])
}

/// Decimals that are all zero are left out.
fn grouped(lang: &str, n: i64, decimals: u32) -> String {
    let (comma, point) = match lang {
        "es" | "pt-BR" => (".", ","),
        "fr" => ("\u{202f}", ","),
        _ => (",", "."),
    };
    let unit = 10_i64.pow(decimals);
    let (whole, rest) = ((n / unit).abs().to_string(), (n % unit).abs());
    let alone = lang == "es" && whole.len() <= 4;
    let mut out = String::from(if n < 0 { "-" } else { "" });
    for (i, ch) in whole.chars().enumerate() {
        if i > 0 && (whole.len() - i).is_multiple_of(3) && !alone {
            out.push_str(comma);
        }
        out.push(ch);
    }
    if rest > 0 { format!("{out}{point}{rest:0width$}", width = decimals as usize) } else { out }
}

/// Today, tomorrow and yesterday by name.
pub fn day_text(cx: &Cx, d: NaiveDate) -> String {
    let near = match (d - cx.today()).num_days() {
        -1 => "when.yesterday",
        0 => "when.today",
        1 => "when.tomorrow",
        _ => "",
    };
    if !near.is_empty() {
        return cx.t(near, &[]);
    }
    date_text(cx, d)
}

/// The year only for a day of another year that is far away.
pub fn date_text(cx: &Cx, d: NaiveDate) -> String {
    let months = cx.t("day.months", &[]);
    let month = months.split(' ').nth(d.month0() as usize).unwrap_or_default().to_string();
    let key = if d.year() == cx.today().year() || (d - cx.today()).num_days().abs() <= 180 { "day.short" } else { "day.year" };
    cx.t(key, &[("y", d.year().to_string()), ("m", month), ("d", d.day().to_string())])
}

/// A person's name in the order of the language. Latin names keep theirs everywhere.
pub fn full_name(lang: &str, last: Option<&str>, first: Option<&str>) -> Option<String> {
    let (last, first) = (last.unwrap_or_default().trim(), first.unwrap_or_default().trim());
    let latin = !last.is_empty() && !first.is_empty() && format!("{last}{first}").chars().filter(|c| c.is_alphabetic()).all(|c| c < '\u{250}');
    let name = if ["ko", "ja", "zh-Hans"].contains(&lang) && !latin { format!("{last}{first}") } else { format!("{first} {last}") };
    filled(&name)
}

/// Letters and digits only, in lower case.
pub fn bare(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

pub fn digits(s: &str) -> String {
    s.chars().filter(char::is_ascii_digit).collect()
}

/// At most `max` characters of the first line.
pub fn first_line(s: &str, max: usize) -> String {
    s.trim().lines().next().unwrap_or_default().chars().take(max).collect()
}
