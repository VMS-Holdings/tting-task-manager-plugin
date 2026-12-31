//! Checks of what comes in, and the small things every part needs.
use plugin_kit::rpc::{Fault, Out, user};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Map, Value};
use plugin_kit::{App, Env, db};

/// What the work needs to know besides the storage: texts in the person's language, the folder, and the day.
pub struct Ctx {
    pub env: Env,
    pub today: String,
    pub now: String,
}

impl Ctx {
    pub fn new(app: &App, c: &Connection) -> Out<Self> {
        let (today, now) = clock(c)?;
        Ok(Ctx { env: app.env(), today, now })
    }

    pub fn t(&self, key: &str, vars: &[(&str, String)]) -> String {
        self.env.texts.t(&self.env.lang, key, vars)
    }

    pub fn say(&self, key: &str) -> String {
        self.t(key, &[])
    }

    /// A text that lists several things, such as the names of the sample.
    pub fn list(&self, key: &str) -> Vec<String> {
        self.say(key).split('|').map(|s| s.trim().to_string()).collect()
    }
}

/// Day and time of this computer. The standard library knows no time zone, SQLite does.
pub fn clock(c: &Connection) -> Out<(String, String)> {
    Ok(db::one(c, "SELECT date('now', 'localtime'), strftime('%H:%M', 'now', 'localtime')", [], |r| Ok((r.get(0)?, r.get(1)?)))?.unwrap_or_default())
}

// ---------- texts ----------
/// Letters of the full width of East Asian keyboards as plain ones.
pub fn half(c: char) -> char {
    match c {
        '\u{FF01}'..='\u{FF5E}' => char::from_u32(c as u32 - 0xFEE0).unwrap_or(c),
        '\u{3000}' | '\u{A0}' => ' ',
        _ => c,
    }
}

pub fn halves(s: &str) -> String {
    s.chars().map(half).collect::<String>().trim().to_string()
}

/// Puts Korean syllables together that a Mac file name or paste holds in parts, so that they compare equal.
fn whole(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut last = 0u32;
    for c in s.chars() {
        let n = c as u32;
        let joined = match n {
            0x1161..=0x1175 if (0x1100..=0x1112).contains(&last) => Some(0xAC00 + ((last - 0x1100) * 21 + n - 0x1161) * 28),
            0x11A8..=0x11C2 if (0xAC00..=0xD7A3).contains(&last) && (last - 0xAC00).is_multiple_of(28) => Some(last + n - 0x11A7),
            _ => None,
        };
        match joined.and_then(char::from_u32) {
            Some(j) => {
                out.pop();
                out.push(j);
                last = j as u32;
            }
            None => {
                out.push(c);
                last = n;
            }
        }
    }
    out
}

/// One line without control characters.
pub fn line(s: &str) -> String {
    let flat: String = whole(s).chars().map(|c| if c.is_control() { ' ' } else { c }).filter(|c| !matches!(c, '\u{200B}' | '\u{FEFF}')).collect();
    flat.trim().to_string()
}

/// Several lines. Numbers of residents and phones are taken out, wherever the text comes from.
pub fn prose(s: &str) -> String {
    let kept: String = whole(&s.replace("\r\n", "\n").replace('\r', "\n")).chars().filter(|c| (!c.is_control() || matches!(c, '\n' | '\t')) && !matches!(c, '\u{200B}' | '\u{FEFF}')).collect();
    scrub(&kept).trim().to_string()
}

/// For looking a text up in another one whatever the spaces and the case are.
pub fn squeeze(s: &str) -> String {
    s.chars().map(half).filter(|c| !c.is_whitespace()).flat_map(char::to_lowercase).collect()
}

/// Length of a resident number or a phone number that begins at `at`, or 0.
fn private(s: &[char], at: usize) -> usize {
    let digits = |from: usize| s[from.min(s.len())..].iter().take_while(|c| c.is_ascii_digit()).count();
    let gap = |from: usize, marks: &str| s[from.min(s.len())..].iter().take(3).take_while(|c| marks.contains(**c)).count();
    let run = digits(at);
    if run == 6 {
        let g = gap(at + 6, " -–—");
        let next = at + 6 + g;
        let hidden = s[next.min(s.len())..].iter().take_while(|c| c.is_ascii_digit() || **c == '*').count();
        if g > 0 && hidden == 7 {
            return 6 + g + 7;
        }
    }
    let two = |i: usize| s[at + i].to_digit(10).unwrap_or(0) * 10 + s[at + i + 1].to_digit(10).unwrap_or(0);
    if run == 13 && (1..=12).contains(&two(2)) && (1..=31).contains(&two(4)) && ('1'..='8').contains(&s[at + 6]) {
        return 13;
    }
    if s[at] == '+' {
        let all = s[at + 1..].iter().take_while(|c| c.is_ascii_digit() || " -.()".contains(**c)).count();
        let count = s[at + 1..at + 1 + all].iter().filter(|c| c.is_ascii_digit()).count();
        return if (8..=15).contains(&count) { 1 + all } else { 0 };
    }
    if s[at] != '0' {
        return 0;
    }
    if (10..=11).contains(&run) && s[at + 1] == '1' {
        return run;
    }
    if !(2..=4).contains(&run) {
        return 0;
    }
    let g = gap(at + run, " -.)–");
    let middle = digits(at + run + g);
    let g2 = gap(at + run + g + middle, " -.–");
    let end = digits(at + run + g + middle + g2);
    if g > 0 && g2 > 0 && (3..=4).contains(&middle) && end == 4 { run + g + middle + g2 + end } else { 0 }
}

/// Takes out what looks like a resident number or a phone number.
pub fn scrub(text: &str) -> String {
    let s: Vec<char> = text.chars().collect();
    let plain: Vec<char> = s.iter().map(|c| half(*c)).collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < s.len() {
        let begins = (plain[i].is_ascii_digit() || plain[i] == '+') && (i == 0 || !plain[i - 1].is_ascii_digit());
        let n = if begins { private(&plain, i) } else { 0 };
        if n == 0 {
            out.push(s[i]);
            i += 1;
        } else {
            i += n;
        }
    }
    out
}

// ---------- arguments ----------
/// `new` over `old`: what is not sent stays as it is.
pub fn over(old: &Value, new: &Value) -> Value {
    let mut all: Map<String, Value> = old.as_object().cloned().unwrap_or_default();
    all.extend(new.as_object().cloned().unwrap_or_default());
    Value::Object(all)
}

fn raw(v: &Value, key: &str) -> Out<String> {
    match &v[key] {
        Value::Null => Ok(String::new()),
        Value::String(s) => Ok(s.clone()),
        Value::Number(n) => Ok(n.to_string()),
        _ => Err(user("error.kind")),
    }
}

fn within(s: String, most: usize) -> Out<String> {
    if s.chars().count() > most { Err(user("error.too_long")) } else { Ok(s) }
}

pub fn text(v: &Value, key: &str, most: usize) -> Out<String> {
    within(line(&raw(v, key)?), most)
}

pub fn long(v: &Value, key: &str, most: usize) -> Out<String> {
    within(prose(&raw(v, key)?), most)
}

/// A name that has to be there.
pub fn name(v: &Value, key: &str) -> Out<String> {
    let s = text(v, key, usize::MAX)?;
    if s.is_empty() || s.chars().count() > 100 { Err(user("error.name")) } else { Ok(s) }
}

/// `first` when nothing is sent.
pub fn one_of(v: &Value, key: &str, all: &[&'static str], first: &'static str) -> Out<&'static str> {
    match &v[key] {
        Value::Null => Ok(first),
        Value::String(s) if s.is_empty() => Ok(first),
        Value::String(s) => all.iter().find(|a| *a == s).copied().ok_or_else(|| user("error.kind")),
        _ => Err(user("error.kind")),
    }
}

pub fn flag(v: &Value, key: &str) -> Out<bool> {
    match &v[key] {
        Value::Null => Ok(false),
        Value::Bool(b) => Ok(*b),
        _ => Err(user("error.kind")),
    }
}

pub fn date(v: &Value, key: &str) -> Out<Option<String>> {
    let s = raw(v, key).map_err(|_| user("error.date"))?;
    if s.trim().is_empty() {
        return Ok(None);
    }
    if crate::dates::days(s.trim()).is_some() { Ok(Some(s.trim().to_string())) } else { Err(user("error.date")) }
}

pub fn time(v: &Value, key: &str) -> Out<Option<String>> {
    let s = raw(v, key).map_err(|_| user("error.time"))?;
    let s = s.trim();
    if s.is_empty() {
        return Ok(None);
    }
    let two = |p: &str, top: u32| p.len() == 2 && p.bytes().all(|b| b.is_ascii_digit()) && p.parse::<u32>().is_ok_and(|n| n < top);
    if s.split_once(':').is_some_and(|(h, m)| two(h, 24) && two(m, 60)) { Ok(Some(s.to_string())) } else { Err(user("error.time")) }
}

/// A whole number, also when a field of the screen sends it as text. Null and an empty text are none.
pub fn int(v: &Value, key: &str) -> Result<Option<i64>, ()> {
    match &v[key] {
        Value::Null => Ok(None),
        Value::Number(n) => n.as_i64().map(Some).ok_or(()),
        Value::String(s) if s.trim().is_empty() => Ok(None),
        Value::String(s) => halves(s).replace(',', "").parse().map(Some).map_err(|_| ()),
        _ => Err(()),
    }
}

pub fn id(v: &Value, key: &str) -> Out<i64> {
    int(v, key).ok().flatten().ok_or_else(|| user("error.gone"))
}

pub fn ids(v: &Value, key: &str) -> Vec<i64> {
    let mut all: Vec<i64> = vec![];
    for n in v[key].as_array().into_iter().flatten().filter_map(Value::as_i64) {
        if !all.contains(&n) {
            all.push(n);
        }
    }
    all
}

pub fn json(s: &str) -> Value {
    plugin_kit::serde_json::from_str(s).unwrap_or(Value::Null)
}

pub fn failed(what: &str, e: impl std::fmt::Display) -> Fault {
    eprintln!("{what}: {e}");
    user("error.failed")
}
