//! What may be saved in a field, and in which form.
use super::settings::{currency, decimals};
use super::text::{digits, filled};
use super::{int, stages};
use crate::cx::{self, Cx};
use crate::fields::{self, AMOUNT_TOP, Edit, Type};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Value, json};

const TEXT: usize = 300;
const LONG: usize = 5_000;
const OWNER: usize = 80;
const INT_TOP: i64 = 999_999_999;

/// The first word of an address that anyone can have, such as `yahoo` in `yahoo.co.jp`.
const OPEN_MAIL: &[&str] = &[
    "gmail", "naver", "daum", "hanmail", "kakao", "nate", "outlook", "hotmail", "live", "yahoo", "icloud", "me", "qq", "163", "proton", "gmx",
    "orange", "uol",
];

pub fn field(cx: &Cx, c: &Connection, kind: &str, key: &str, value: &Value) -> Result<Value, &'static str> {
    let f = fields::get(kind, key).filter(|f| f.edit != Edit::No).ok_or("bad.field")?;
    let text = match value {
        Value::Null => return Ok(Value::Null),
        Value::String(s) => match filled(s) {
            Some(s) => s,
            None => return Ok(Value::Null),
        },
        Value::Number(n) => n.to_string(),
        _ => return Err("bad.choice"),
    };
    let ok = match f.ty {
        Type::Text => return plain(&text.split_whitespace().collect::<Vec<_>>().join(" "), TEXT).map(Value::from),
        Type::Long => return plain(&text, LONG).map(Value::from),
        Type::Owner => return owner(&text).map(Value::from),
        Type::Email => return email(&text).map(Value::from),
        Type::Domain => return domain(&text).map(Value::from),
        Type::Url => return url(&text).map(Value::from),
        Type::Phone => return phone(&text).map(Value::from),
        Type::Choice(all) => return if all.contains(&text.as_str()) { Ok(json!(text)) } else { Err("bad.choice") },
        Type::Date => return cx::day(&text).map(|_| json!(text)).ok_or("bad.date"),
        Type::Money => (0, AMOUNT_TOP * 10_i64.pow(decimals(&currency(cx, c))), "bad.amount"),
        Type::Int => (0, INT_TOP, "bad.number"),
        Type::Percent => (0, 100, "bad.percent"),
        Type::Stage => {
            let id = int(value).filter(|id| stages::stages(c).is_ok_and(|all| all.iter().any(|s| s.id == *id)));
            return id.map(Value::from).ok_or("bad.stage");
        }
        Type::Moment | Type::Tied | Type::Flag => return Err("bad.field"),
    };
    let n = int(value).ok_or("bad.number")?;
    if (ok.0..=ok.1).contains(&n) { Ok(json!(n)) } else { Err(ok.2) }
}

pub fn plain(s: &str, max: usize) -> Result<String, &'static str> {
    if s.chars().count() > max { Err("bad.long") } else { Ok(s.to_string()) }
}

pub fn owner(s: &str) -> Result<String, &'static str> {
    plain(&s.split_whitespace().collect::<Vec<_>>().join(" "), OWNER).map_err(|_| "bad.owner")
}

pub fn email(s: &str) -> Result<String, &'static str> {
    let s = s.trim().to_lowercase();
    let fits = s.len() <= 254 && !s.contains(|c: char| c.is_whitespace() || c.is_control() || "<>(),;:\"[]\\".contains(c));
    match s.split_once('@') {
        Some((name, host)) if fits && !name.is_empty() && !name.starts_with('.') && !name.ends_with('.') && is_host(host) => Ok(s),
        _ => Err("bad.email"),
    }
}

/// `https://www.Example.com/about` is `example.com`.
pub fn domain(s: &str) -> Result<String, &'static str> {
    let s = s.trim().to_lowercase();
    let s = s.split_once("://").map_or(s.as_str(), |(_, rest)| rest);
    let host = s.split(['/', '?', '#', ':']).next().unwrap_or_default();
    let host = host.strip_prefix("www.").unwrap_or(host).trim_end_matches('.');
    if is_host(host) { Ok(host.to_string()) } else { Err("bad.domain") }
}

fn is_host(s: &str) -> bool {
    let label =
        |l: &str| !l.is_empty() && l.len() <= 63 && !l.starts_with('-') && !l.ends_with('-') && l.chars().all(|c| c.is_alphanumeric() || c == '-');
    s.len() <= 253 && s.contains('.') && s.split('.').all(label)
}

fn url(s: &str) -> Result<String, &'static str> {
    let whole = if s.contains("://") { s.to_string() } else { format!("https://{s}") };
    let web = ["https://", "http://"].iter().any(|p| whole.to_lowercase().starts_with(p));
    if web && whole.chars().count() <= 2_000 && !whole.contains(char::is_whitespace) && domain(&whole).is_ok() { Ok(whole) } else { Err("bad.url") }
}

fn phone(s: &str) -> Result<String, &'static str> {
    let known = |c: char| c.is_ascii_digit() || " +-().#*,/~extEXT".contains(c);
    if s.len() <= 40 && s.chars().all(known) && (3..=20).contains(&digits(s).len()) { Ok(s.to_string()) } else { Err("bad.phone") }
}

/// Whether anyone can have an address there, so that it says nothing about the company.
pub fn is_open_mail(domain: &str) -> bool {
    let mut parts = domain.split('.');
    let first = parts.next().unwrap_or_default();
    domain == "web.de" || (OPEN_MAIL.contains(&first) && parts.all(|p| p.len() <= 3))
}
