//! Papers made from questions and answers: which clauses stand, their numbers, and the words the answers become.
use crate::app::Cx;
use crate::dates;
use crate::db;
use crate::doc::{Block, Doc, Span, gaps, short};
use crate::rpc::{Out, Rpc, s, user};
use chrono::{Datelike, NaiveDate};
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

static FORMS: LazyLock<Value> = LazyLock::new(|| serde_json::from_str(include_str!("forms.json")).unwrap_or_default());

pub struct Filled {
    pub doc: Doc,
    pub groups: Value,
    /// `[{ f, x }]`: answers the paper still waits for.
    pub gaps: Value,
    /// `[{ f, x }]`: answers that do not fit together.
    pub notes: Value,
    /// Field of a contract: its value, what goes with it, and the paragraph it stands in.
    pub vals: BTreeMap<String, (String, Value, String)>,
    /// `clause.paragraph` and the block it became.
    pub spots: Vec<(String, usize)>,
}

pub fn form(id: &str) -> Option<&'static Value> {
    FORMS.get(id).filter(|f| f.is_object())
}

pub fn name(x: &Cx, id: &str) -> String {
    if form(id).is_some() { x.t(&format!("form.{id}.name"), &[]) } else { String::new() }
}

// ---------- words of numbers and days ----------
const MONTHS: [(&str, [&str; 12]); 4] = [
    ("en", ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"]),
    ("es", ["enero", "febrero", "marzo", "abril", "mayo", "junio", "julio", "agosto", "septiembre", "octubre", "noviembre", "diciembre"]),
    ("fr", ["janvier", "février", "mars", "avril", "mai", "juin", "juillet", "août", "septembre", "octobre", "novembre", "décembre"]),
    ("pt-BR", ["janeiro", "fevereiro", "março", "abril", "maio", "junho", "julho", "agosto", "setembro", "outubro", "novembro", "dezembro"]),
];

/// Number of a month by its name in any of the languages, whole or cut to three letters and more.
pub fn month(word: &str) -> Option<u32> {
    let w = word.trim_end_matches('.').to_lowercase();
    if w.chars().count() < 3 {
        return None;
    }
    MONTHS.iter().find_map(|(_, m)| m.iter().position(|m| m.to_lowercase() == w || m.to_lowercase().starts_with(&w) && w.chars().count() <= 5).map(|n| n as u32 + 1))
}

pub fn day_text(lang: &str, d: NaiveDate) -> String {
    let (y, m, day) = (d.year(), d.month(), d.day());
    let name = |l: &str| MONTHS.iter().find(|k| k.0 == l).map_or("", |k| k.1[d.month0() as usize]);
    match lang {
        "ko" => format!("{y}년 {m}월 {day}일"),
        "ja" | "zh-Hans" => format!("{y}年{m}月{day}日"),
        "es" | "pt-BR" => format!("{day} de {} de {y}", name(lang)),
        "fr" => format!("{} {} {y}", if day == 1 { "1er".into() } else { day.to_string() }, name("fr")),
        _ => format!("{} {day}, {y}", name("en")),
    }
}

/// `1234567.5` with the marks of the language.
pub fn number_text(lang: &str, value: &str) -> String {
    let (group, point) = match lang {
        "es" | "pt-BR" => (".", ","),
        "fr" => ("\u{202f}", ","),
        _ => (",", "."),
    };
    let (sign, value) = value.strip_prefix('-').map_or(("", value), |v| ("-", v));
    let (whole, part) = value.split_once('.').unwrap_or((value, ""));
    let mut out = String::new();
    for (n, c) in whole.chars().enumerate() {
        if n > 0 && (whole.len() - n).is_multiple_of(3) {
            out.push_str(group);
        }
        out.push(c);
    }
    if part.is_empty() { format!("{sign}{out}") } else { format!("{sign}{out}{point}{part}") }
}

fn sign_of(lang: &str, cur: &str) -> &'static str {
    match (lang, cur) {
        ("ko", "KRW") => "원",
        ("ja", "JPY") => "円",
        ("zh-Hans", "CNY") => "元",
        (_, "KRW") => "₩",
        (_, "USD") => "$",
        (_, "EUR") => "€",
        (_, "JPY" | "CNY") => "¥",
        (_, "GBP") => "£",
        (_, "BRL") => "R$",
        (_, "CAD") => "CA$",
        (_, "AUD") => "A$",
        (_, "SGD") => "S$",
        _ => "",
    }
}

pub fn money_text(lang: &str, cur: &str, value: &str) -> String {
    let n = number_text(lang, value);
    let own = matches!((lang, cur), ("ko", "KRW") | ("ja", "JPY") | ("zh-Hans", "CNY"));
    match lang {
        _ if own => format!("{n}{}", sign_of(lang, cur)),
        "en" if !sign_of(lang, cur).is_empty() && cur != "CNY" => format!("{}{n}", sign_of(lang, cur)),
        "es" | "fr" if cur == "EUR" => format!("{n}\u{a0}€"),
        "es" | "fr" => format!("{n}\u{a0}{cur}"),
        "pt-BR" if cur == "BRL" => format!("R$\u{a0}{n}"),
        _ => format!("{cur} {n}"),
    }
}

pub fn currency(x: &Cx) -> String {
    let kept = db::setting(x.c, "currency").ok().and_then(|v| v.as_str().map(String::from)).filter(|c| c.len() == 3);
    kept.unwrap_or_else(|| {
        match x.env.lang.as_str() {
            "ko" => "KRW",
            "ja" => "JPY",
            "zh-Hans" => "CNY",
            "es" | "fr" => "EUR",
            "pt-BR" => "BRL",
            _ => "USD",
        }
        .into()
    })
}

/// `1,234.50` as `1234.5`. None when it is no number of up to 15 digits that is 0 or more.
pub fn number(text: &str) -> Option<String> {
    let t: String = text.chars().filter(|c| !c.is_whitespace() && *c != ',').collect();
    let (whole, part) = t.split_once('.').unwrap_or((&t, ""));
    if (whole.is_empty() && part.is_empty()) || !whole.chars().chain(part.chars()).all(|c| c.is_ascii_digit()) {
        return None;
    }
    let (whole, part) = (whole.trim_start_matches('0'), part.trim_end_matches('0'));
    if whole.len() + part.len() > 15 || part.len() > 4 {
        return None;
    }
    let whole = if whole.is_empty() { "0" } else { whole };
    Some(if part.is_empty() { whole.into() } else { format!("{whole}.{part}") })
}

/// Ten-thousandths, so that sums stay exact.
const ONE: i128 = 10_000;
fn exact(v: &str) -> Option<i128> {
    let v = number(v)?;
    let (whole, part) = v.split_once('.').unwrap_or((&v, ""));
    let part: String = part.chars().chain("0000".chars()).take(4).collect();
    Some(whole.parse::<i128>().ok()? * ONE + part.parse::<i128>().ok()?)
}
fn told(n: i128) -> String {
    let t = format!("{}.{:04}", n / ONE, n % ONE);
    t.trim_end_matches('0').trim_end_matches('.').to_string()
}
/// `a / b` to the nearest whole `step`, halves up.
fn near(a: i128, b: i128, step: i128) -> i128 {
    let by = b * step;
    if by == 0 { 0 } else { (2 * a + by) / (2 * by) * step }
}
fn small(cur: &str) -> i128 {
    if matches!(cur, "KRW" | "JPY") { ONE } else { ONE / 100 }
}

/// Price, tax and sum: `(supply, vat, total)`.
fn taxed(price: i128, tax: &str, rate: Option<i128>, cur: &str) -> Option<(i128, i128, i128)> {
    let all = 100 * ONE;
    match tax {
        "none" => Some((price, 0, price)),
        "inside" => {
            let supply = near(price * all, all + rate?, small(cur));
            Some((supply, price - supply, price))
        }
        _ => {
            let vat = near(price * rate?, all, small(cur));
            Some((price, vat, price + vat))
        }
    }
}

/// What an hour is worth, what is added for one more, and the hours the allowance already pays: `(hourly, extra, hours)`.
fn hourly(base: i128, allow: i128, hours: i128, cur: &str) -> (i128, i128, i128) {
    let step = if cur == "KRW" { 10 * ONE } else { small(cur) };
    let hour = near(base * ONE, hours, step);
    let extra = near(hour, 2, if cur == "KRW" { ONE } else { small(cur) });
    (hour, extra, near(allow * ONE * 2, hour * 3, ONE))
}

// ---------- endings after a value ----------
const PAIRS: [(&str, &str, &str); 11] = [
    ("은(는)", "은", "는"),
    ("는(은)", "은", "는"),
    ("이(가)", "이", "가"),
    ("가(이)", "이", "가"),
    ("을(를)", "을", "를"),
    ("를(을)", "을", "를"),
    ("과(와)", "과", "와"),
    ("와(과)", "과", "와"),
    ("(으)로", "으로", "로"),
    ("(이)", "이", ""),
    ("(으)", "으", ""),
];

/// The last sound of a word: 0 none, 8 is `ㄹ`, else another final letter.
fn last_sound(word: &str) -> Option<u32> {
    let c = word.chars().rev().find(|c| c.is_alphanumeric() || matches!(c, '%' | '㎡'))?;
    Some(match c {
        '가'..='힣' => (c as u32 - '가' as u32) % 28,
        '0' | '3' | '6' => 1,
        '1' | '7' | '8' => 8,
        'l' | 'L' | 'r' | 'R' => 8,
        'm' | 'M' | 'n' | 'N' => 4,
        _ => 0,
    })
}

/// Korean endings follow the last sound of the word before them.
fn ending(before: &str, rest: &str) -> Option<(&'static str, usize)> {
    let (written, with, without) = PAIRS.iter().find(|p| rest.starts_with(p.0))?;
    let sound = last_sound(before)?;
    let closed = sound > 0 && !(sound == 8 && written.starts_with("(으)"));
    Some((if closed { with } else { without }, written.len()))
}

// ---------- answers ----------
type Answers = Map<String, Value>;

fn blank(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => true,
        Some(Value::String(s)) => s.trim().is_empty(),
        Some(Value::Array(a)) => a.is_empty(),
        _ => false,
    }
}

/// A value given for each language, or one for all.
fn of_lang<'a>(v: &'a Value, lang: &str) -> &'a Value {
    if v.is_object() { v.get(lang).or(v.get("*")).unwrap_or(&Value::Null) } else { v }
}

fn fields(form: &Value) -> impl Iterator<Item = &Value> {
    form["groups"].as_array().into_iter().flatten().flat_map(|g| g["fields"].as_array().into_iter().flatten())
}

/// The answers with the first values of those never given.
pub fn answers(form: &Value, lang: &str, given: &Value) -> Answers {
    let mut out: Answers = given.as_object().cloned().unwrap_or_default();
    for f in fields(form) {
        let key = s(f, "key");
        let first = of_lang(&f["default"], lang);
        if !out.contains_key(&key) && !blank(Some(first)) {
            out.insert(key, first.clone());
        }
    }
    out
}

/// Answers of a screen or an assistant: only what the form asks, in the shapes it knows.
pub fn tame(form: &Value, given: &Value) -> Answers {
    let mut out = Answers::new();
    for f in fields(form) {
        let key = s(f, "key");
        let Some(v) = given.get(&key) else { continue };
        let text = |v: &Value, n: usize| match v {
            Value::String(s) => short(s, n),
            Value::Number(n) => n.to_string(),
            Value::Bool(b) => if *b { "1" } else { "0" }.into(),
            _ => String::new(),
        };
        let known = |o: &str| f["options"].as_array().is_some_and(|l| l.iter().any(|k| k == o));
        out.insert(
            key,
            match f["kind"].as_str().unwrap_or_default() {
                "checks" => v.as_array().into_iter().flatten().filter(|o| o.as_str().is_some_and(known)).cloned().collect(),
                "items" => v.as_array().into_iter().flatten().take(200).map(|i| json!({ "name": text(&i["name"], 200), "n": text(&i["n"], 20), "price": text(&i["price"], 20) })).collect(),
                "radio" => Value::String(Some(text(v, 40)).filter(|o| known(o)).unwrap_or_default()),
                "long" => Value::String(text(v, 4000)),
                _ => Value::String(text(v, 300)),
            },
        );
    }
    out
}

fn fits(when: &Value, a: &Answers) -> bool {
    when.as_object().into_iter().flatten().all(|(key, want)| {
        let have = a.get(key);
        let one = |w: &str| match have {
            Some(Value::Array(l)) => l.iter().any(|v| v == w),
            v => v.and_then(Value::as_str) == Some(w),
        };
        match want {
            Value::Array(l) => l.iter().filter_map(Value::as_str).any(one),
            Value::String(w) if w == "*" => !blank(have),
            Value::String(w) if w.is_empty() => blank(have),
            Value::String(w) => one(w),
            _ => true,
        }
    })
}

struct Maker<'a> {
    x: &'a Cx<'a>,
    id: &'a str,
    form: &'a Value,
    lang: &'a str,
    cur: String,
    /// Checked answers of the questions that are shown, and what is counted from them.
    a: Answers,
    /// How they read in the paper.
    said: BTreeMap<String, String>,
    /// A counted value that is not there yet waits for this answer.
    waits: BTreeMap<&'static str, String>,
    numbers: BTreeMap<String, usize>,
    notes: Vec<(String, String)>,
    /// Where each answer stands.
    seen: Vec<(String, usize)>,
    b: Vec<Block>,
}

impl Maker<'_> {
    fn t(&self, key: &str) -> Option<String> {
        let v = self.x.t(key, &[]);
        (v != key).then_some(v)
    }

    fn name_of(&self, key: &str) -> String {
        self.t(&format!("form.{}.f.{key}", self.id)).or_else(|| self.t(&format!("form.f.{key}"))).unwrap_or_else(|| key.into())
    }

    fn note(&mut self, key: &str, name: &str, vars: &[(&str, String)]) {
        if !self.notes.iter().any(|n| n.0 == key) {
            self.notes.push((key.into(), self.x.t(&format!("srv2.note.{name}"), vars)));
        }
    }

    /// Keeps the answers that can be read, with how each reads.
    fn take(&mut self, given: &Answers) {
        for f in fields(self.form) {
            let (key, kind) = (s(f, "key"), s(f, "kind"));
            let Some(v) = given.get(&key).filter(|v| !blank(Some(v)) && fits(&f["when"], &self.a)) else { continue };
            let text = v.as_str().unwrap_or_default().trim().to_string();
            let option = |o: &str| self.x.t(&format!("form.o.{key}.{o}"), &[]);
            let (kept, said) = match kind.as_str() {
                "date" => match dates::parse(&text) {
                    Some(d) => (json!(text), day_text(self.lang, d)),
                    None => {
                        self.note(&key, "date", &[]);
                        continue;
                    }
                },
                "money" | "number" | "percent" => {
                    let Some(n) = number(&text) else {
                        self.note(&key, "number", &[]);
                        continue;
                    };
                    let value: f64 = n.parse().unwrap_or(0.0);
                    let (min, max) = (f["min"].as_f64().unwrap_or(0.0), f["max"].as_f64().unwrap_or(f64::MAX));
                    if value < min || value > max {
                        self.note(&key, if max == f64::MAX { "least" } else { "range" }, &[("min", min.to_string()), ("max", max.to_string())]);
                    }
                    let said = match kind.as_str() {
                        "money" => money_text(self.lang, &self.cur, &n),
                        "percent" if matches!(self.lang, "fr" | "es") => format!("{}\u{a0}%", number_text(self.lang, &n)),
                        "percent" => format!("{}%", number_text(self.lang, &n)),
                        _ => number_text(self.lang, &n),
                    };
                    (json!(n), said)
                }
                "radio" => (json!(text), option(&text)),
                "checks" => (v.clone(), v.as_array().into_iter().flatten().filter_map(Value::as_str).map(option).collect::<Vec<_>>().join(if matches!(self.lang, "ja" | "zh-Hans") { "、" } else { ", " })),
                "items" => (v.clone(), String::new()),
                _ => (json!(text), text),
            };
            self.a.insert(key.clone(), kept);
            self.said.insert(key, said);
        }
    }

    fn text_of(&self, key: &str) -> &str {
        self.a.get(key).and_then(Value::as_str).unwrap_or_default()
    }

    fn money(&mut self, key: &str, n: i128) {
        self.a.insert(key.into(), json!(told(n)));
        self.said.insert(key.into(), money_text(self.lang, &self.cur, &told(n)));
    }

    /// Each thing with a number and a price, and what they come to.
    fn items(&self) -> Vec<(String, String, String, Option<i128>)> {
        let list = self.a.get("items").and_then(Value::as_array);
        let row = |i: &Value| {
            let (n, price) = (number(&s(i, "n")), number(&s(i, "price")));
            let sum = n.as_deref().and_then(exact).zip(price.as_deref().and_then(exact)).map(|(n, p)| near(n * p, ONE, 1));
            (s(i, "name"), n.unwrap_or_default(), price.unwrap_or_default(), sum)
        };
        list.into_iter().flatten().map(row).filter(|r| !(r.0.is_empty() && r.1.is_empty() && r.2.is_empty())).collect()
    }

    fn count(&mut self) {
        let get = |m: &Self, k: &str| exact(m.text_of(k));
        match self.form["calc"].as_str() {
            Some(kind @ ("work" | "supply")) => {
                let source = if kind == "work" { "price" } else { "items" };
                let price = if kind == "work" {
                    get(self, "price")
                } else {
                    let rows = self.items();
                    rows.iter().map(|r| r.3).collect::<Option<Vec<_>>>().filter(|r| !r.is_empty()).map(|r| r.iter().sum())
                };
                let done = price.and_then(|p| taxed(p, self.text_of("tax"), get(self, "rate"), &self.cur));
                match done {
                    Some((supply, vat, total)) => [("supply", supply), ("vat", vat), ("total", total)].into_iter().for_each(|(k, n)| self.money(k, n)),
                    None => ["supply", "vat", "total"].iter().for_each(|k| {
                        self.waits.insert(k, if price.is_none() { source } else { "rate" }.into());
                    }),
                }
            }
            Some("labor") => {
                let (base, allow, hours) = (get(self, "base"), get(self, "allow").unwrap_or(0), get(self, "month_hours"));
                match base {
                    Some(b) => self.money("year", (b + allow) * 12),
                    None => _ = self.waits.insert("year", "base".into()),
                }
                if let (Some(b), Some(h)) = (base.filter(|b| *b > 0), hours.filter(|h| *h > 0)) {
                    let (hour, extra, n) = hourly(b, allow, h, &self.cur);
                    self.money("hourly", hour);
                    self.money("extra", extra);
                    self.a.insert("hours".into(), json!(told(n)));
                    self.said.insert("hours".into(), number_text(self.lang, &told(n)));
                } else {
                    let what = if base.is_none_or(|b| b == 0) { "base" } else { "month_hours" };
                    ["hourly", "extra", "hours"].iter().for_each(|k| _ = self.waits.insert(k, what.into()));
                }
            }
            _ => {}
        }
    }

    /// Answers that are fine alone but not together.
    fn compare(&mut self) {
        let day = |m: &Self, k: &str| m.form["maps"][k].as_str().and_then(|k| Some((k.to_string(), dates::parse(m.text_of(k))?)));
        if let (Some((_, from)), Some((key, to))) = (day(self, "starts"), day(self, "ends"))
            && to < from
        {
            self.note(&key, "order", &[]);
        }
        // Shares that appear together under one choice make up the whole.
        let mut sets: Vec<(&Value, Vec<String>)> = vec![];
        for f in fields(self.form).filter(|f| f["kind"] == "percent" && f["when"].as_object().is_some_and(|w| !w.is_empty()) && fits(&f["when"], &self.a)) {
            match sets.iter_mut().find(|s| s.0 == &f["when"]) {
                Some(set) => set.1.push(s(f, "key")),
                None => sets.push((&f["when"], vec![s(f, "key")])),
            }
        }
        for (_, keys) in sets.into_iter().filter(|s| s.1.len() > 1) {
            let parts: Vec<Option<i128>> = keys.iter().map(|k| exact(self.text_of(k))).collect();
            let sum: i128 = parts.iter().flatten().sum();
            if (parts.iter().all(Option::is_some) && sum != 100 * ONE) || sum > 100 * ONE {
                let last = keys[keys.len() - 1].clone();
                self.notes.retain(|n| n.0 != last);
                self.note(&last, "sum", &[("sum", number_text(self.lang, &told(sum)))]);
            }
        }
    }

    fn gap(&self, key: &str) -> Span {
        Span { x: self.x.t("doc.gap", &[("name", self.name_of(key))]), f: key.into(), gap: true, ..Span::default() }
    }

    fn spans(&mut self, text: &str, block: usize) -> Vec<Span> {
        let mut out: Vec<Span> = vec![];
        let mut rest = text;
        let words = |out: &mut Vec<Span>, t: &str| {
            if !t.is_empty() {
                out.push(Span { x: t.into(), ..Span::default() });
            }
        };
        while let Some(open) = rest.find('{') {
            let Some(close) = rest[open..].find('}').map(|c| open + c) else { break };
            words(&mut out, &rest[..open]);
            let key = &rest[open + 1..close];
            let span = if let Some(clause) = key.strip_prefix("ref_") {
                Span { x: self.numbers.get(clause).map(|n| self.x.t("doc.ref", &[("n", n.to_string())])).unwrap_or_default(), ..Span::default() }
            } else if let Some(said) = self.said.get(key) {
                let asked = fields(self.form).any(|f| f["key"] == key);
                self.seen.push((key.into(), block));
                Span { x: said.clone(), f: if asked { key.into() } else { String::new() }, ..Span::default() }
            } else {
                self.gap(&self.waits.get(key).cloned().unwrap_or_else(|| key.into()))
            };
            rest = &rest[close + 1..];
            let told = span.x.clone();
            out.push(span);
            if self.lang == "ko"
                && let Some((right, len)) = ending(&told, rest)
            {
                words(&mut out, right);
                rest = &rest[len..];
            }
        }
        words(&mut out, rest);
        let mut tidy: Vec<Span> = vec![];
        for s in out {
            match tidy.last_mut() {
                Some(l) if l.f.is_empty() && !l.gap && s.f.is_empty() && !s.gap => l.x.push_str(&s.x),
                _ => tidy.push(s),
            }
        }
        tidy
    }

    /// One paragraph. An answer of several lines makes several.
    fn put(&mut self, like: Block, text: &str) {
        let spans = self.spans(text, self.b.len());
        let mut lines: Vec<Vec<Span>> = vec![vec![]];
        for s in spans {
            for (n, bit) in s.x.lines().filter(|l| !l.trim().is_empty()).enumerate() {
                if n > 0 {
                    lines.push(vec![]);
                }
                if let Some(l) = lines.last_mut() {
                    l.push(Span { x: bit.into(), ..s.clone() });
                }
            }
        }
        self.b.extend(lines.into_iter().filter(|l| !l.is_empty()).map(|s| Block { s, ..like.clone() }));
    }

    fn table(&mut self) {
        let rows = self.items();
        if rows.is_empty() {
            let gap = self.gap("items");
            self.b.push(Block { t: "p".into(), s: vec![gap], ..Block::default() });
            return;
        }
        let cell = |x: String| vec![Span { x, f: "items".into(), ..Span::default() }];
        let head = |k: &str| vec![Span { x: self.x.t(&format!("srv2.items.{k}"), &[]), b: true, ..Span::default() }];
        let money = |v: String| if v.is_empty() { v } else { money_text(self.lang, &self.cur, &v) };
        let mut out = vec![["name", "n", "price", "sum"].map(head).to_vec()];
        let mut all = Some(0i128);
        for (name, n, price, sum) in rows {
            all = all.zip(sum).map(|(a, b)| a + b);
            out.push(vec![cell(name), cell(number_text(self.lang, &n)), cell(money(price)), cell(sum.map(told).map(money).unwrap_or_default())]);
        }
        if let Some(all) = all {
            out.push(vec![head("total"), vec![], vec![], cell(money(told(all)))]);
        }
        self.b.push(Block { t: "table".into(), rows: out, ..Block::default() });
    }

    fn write(&mut self) -> Vec<(String, usize)> {
        let (id, form) = (self.id, self.form);
        let base = format!("form.{id}");
        let mut spots = vec![];
        let p = || Block { t: "p".into(), ..Block::default() };
        let title = self.x.t(&format!("{base}.title"), &[]);
        self.put(Block { t: "h1".into(), ..Block::default() }, &title);
        for l in self.t(&format!("{base}.intro")).unwrap_or_default().lines() {
            self.put(p(), l);
        }
        let shown: Vec<(&Value, Vec<&Value>)> = form["clauses"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|c| fits(&c["when"], &self.a))
            .map(|c| (c, c["paras"].as_array().into_iter().flatten().filter(|p| fits(&p["when"], &self.a)).collect::<Vec<_>>()))
            .filter(|c| !c.1.is_empty())
            .collect();
        self.numbers = shown.iter().enumerate().map(|(n, c)| (s(c.0, "key"), n + 1)).collect();
        for (n, (clause, paras)) in shown.into_iter().enumerate() {
            let key = s(clause, "key");
            let title = self.x.t(&format!("{base}.c.{key}.t"), &[]);
            self.b.push(Block::new("h2", &self.x.t("doc.clause", &[("n", (n + 1).to_string()), ("title", title)])));
            let many = paras.iter().filter(|p| p["as"].is_null()).count() > 1;
            let mut item = 0;
            for para in paras {
                let name = s(para, "key");
                spots.push((format!("{key}.{name}"), self.b.len()));
                let text = self.x.t(&format!("{base}.c.{key}.{name}"), &[]);
                match para["as"].as_str() {
                    Some("items") => self.table(),
                    Some(_) => self.put(Block { t: "li".into(), list: "num".into(), ..Block::default() }, &text),
                    None => {
                        item += 1;
                        let mark = match self.lang {
                            _ if !many => String::new(),
                            "ko" | "ja" if item <= 20 => format!("{} ", char::from_u32('①' as u32 + item - 1).unwrap_or('①')),
                            _ => format!("{}.{item} ", n + 1),
                        };
                        self.put(p(), &format!("{mark}{text}"));
                    }
                }
            }
        }
        for l in self.t(&format!("{base}.sign")).unwrap_or_default().lines() {
            self.put(p(), l);
        }
        spots
    }

    /// An answer that only brings a clause may stay empty.
    fn free(&self) -> BTreeSet<String> {
        let (mut brings, mut needed) = (BTreeSet::new(), BTreeSet::new());
        for c in self.form["clauses"].as_array().into_iter().flatten() {
            for w in std::iter::once(c).chain(c["paras"].as_array().into_iter().flatten()).filter_map(|p| p["when"].as_object()).flatten() {
                match w.1.as_str() {
                    Some("*") => _ = brings.insert(w.0.clone()),
                    Some("") => _ = needed.insert(w.0.clone()),
                    _ => {}
                }
            }
        }
        &brings - &needed
    }

    fn groups(&self) -> Value {
        let free = self.free();
        let group = |g: &Value| {
            let mut done = true;
            let fields: Vec<Value> = g["fields"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|f| {
                    let (key, kind) = (s(f, "key"), s(f, "kind"));
                    let show = fits(&f["when"], &self.a);
                    done &= !show || !blank(self.a.get(&key)) || free.contains(&key);
                    let options: Vec<Value> = f["options"].as_array().into_iter().flatten().filter_map(Value::as_str).map(|o| json!({ "value": o, "name": self.x.t(&format!("form.o.{key}.{o}"), &[]) })).collect();
                    let unit = match kind.as_str() {
                        "money" => Some(sign_of(self.lang, &self.cur)).filter(|s| !s.is_empty()).unwrap_or(&self.cur).to_string(),
                        "percent" => "%".into(),
                        "number" => self.t(&format!("form.unit.{key}")).unwrap_or_default(),
                        _ => String::new(),
                    };
                    let hint = self.t(&format!("form.hint.{key}")).unwrap_or_default();
                    let note = self.notes.iter().find(|n| n.0 == key).map(|n| n.1.clone()).unwrap_or_default();
                    json!({ "key": key, "name": self.name_of(&key), "kind": kind, "options": options, "unit": unit, "hint": hint, "show": show, "nest": f["nest"] == true, "note": note })
                })
                .collect();
            json!({ "key": g["key"], "name": self.x.t(&format!("form.g.{}", s(g, "key")), &[]), "done": done, "fields": fields })
        };
        self.form["groups"].as_array().into_iter().flatten().map(group).collect()
    }

    fn vals(&self) -> BTreeMap<String, (String, Value, String)> {
        let mut out = BTreeMap::new();
        let quote = |key: &str| {
            // The line of the signature says less than the clause.
            let at = self.seen.iter().filter(|s| s.0 == key).map(|s| s.1).next();
            at.and_then(|n| self.b.get(n)).map(Block::text).unwrap_or_default()
        };
        let maps = &self.form["maps"];
        for (field, key) in maps.as_object().into_iter().flatten() {
            let key = key.as_str().unwrap_or_default();
            let value = self.text_of(key).to_string();
            if value.is_empty() || field == "notice_n" {
                continue;
            }
            let more = if field == "amount" { json!({ "cur": self.cur }) } else { json!({}) };
            // An amount is kept with two places; what a form counts has no more.
            let value = if field == "amount" { exact(&value).map(|n| told(near(n, 1, ONE / 100))).unwrap_or_default() } else { value };
            out.insert(field.clone(), (value, more, quote(key)));
        }
        let n = maps["notice_n"].as_str().and_then(|k| Some((k, self.text_of(k).parse::<i64>().ok()?)));
        if let Some((key, n)) = n.filter(|_| out.get("auto").is_some_and(|a| a.0 == "1"))
            && let Some(day) = out.get("ends").and_then(|e| dates::parse(&e.0)).and_then(|e| dates::notice(e, n, "m"))
        {
            out.insert("notice".into(), (dates::iso(day), json!({ "n": n, "unit": "m" }), quote(key)));
        }
        if let Some(a) = out.get_mut("auto").filter(|a| a.2.is_empty() && a.0 == "1") {
            a.2 = n.map(|(k, _)| quote(k)).unwrap_or_default();
        }
        out
    }
}

pub fn fill(x: &Cx, form_id: &str, given: &Value) -> Out<Filled> {
    let form = form(form_id).ok_or_else(|| user("error.gone"))?;
    let lang = x.env.lang.as_str();
    let mut m = Maker {
        x,
        id: form_id,
        form,
        lang,
        cur: currency(x),
        a: Answers::new(),
        said: BTreeMap::new(),
        waits: BTreeMap::new(),
        numbers: BTreeMap::new(),
        notes: vec![],
        seen: vec![],
        b: vec![],
    };
    m.take(&answers(form, lang, given));
    m.count();
    m.compare();
    let today = dates::parse(&s(given, "today")).unwrap_or(x.today);
    m.a.insert("today".into(), json!(dates::iso(today)));
    m.said.insert("today".into(), day_text(lang, today));
    let spots = m.write();
    let (groups, vals) = (m.groups(), m.vals());
    let doc = Doc { b: m.b };
    let gaps = gaps(&doc).into_iter().map(|(f, x, _)| json!({ "f": f, "x": x })).collect();
    let notes = m.notes.iter().map(|(f, x)| json!({ "f": f, "x": x })).collect();
    Ok(Filled { doc, groups, gaps, notes, vals, spots })
}

fn row(x: &Cx, id: &str, f: &Value) -> Value {
    let group = s(f, "group");
    json!({ "id": id, "name": name(x, id), "about": x.t(&format!("form.{id}.about"), &[]), "group": group, "group_name": x.t(&format!("form.group.{group}"), &[]) })
}

const ORDER: [&str; 6] = ["nda", "work", "supply", "lease", "labor", "loan"];

/// The forms a person can choose.
pub fn listed(x: &Cx) -> Vec<Value> {
    let mut all: Vec<(&String, &Value)> = FORMS.as_object().into_iter().flatten().filter(|f| f.1["hidden"] != true).collect();
    all.sort_by_key(|f| ORDER.iter().position(|o| o == f.0).unwrap_or(ORDER.len()));
    all.into_iter().map(|(id, f)| row(x, id, f)).collect()
}

pub fn call(x: &Cx, name: &str, a: &Value) -> Rpc {
    match name {
        "forms.list" => Ok(Value::Array(listed(x))),
        _ => {
            let id = s(a, "id");
            let f = form(&id).ok_or_else(|| user("error.gone"))?;
            let mut out = row(x, &id, f);
            out["doc"] = fill(x, &id, &json!({}))?.doc.json();
            Ok(out)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::App;

    fn made(form: &str, given: Value) -> Filled {
        let app = App::test("ko");
        let mut out = None;
        app.read(|x| {
            out = Some(fill(x, form, &given)?);
            Ok(Value::Null)
        })
        .unwrap();
        out.unwrap()
    }

    #[test]
    fn counts_tax_and_pay() {
        let m = |s: &str| exact(s).unwrap();
        let tax = |p, t, r: &str, c| taxed(m(p), t, exact(r), c).map(|(a, b, c)| [told(a), told(b), told(c)]);
        assert_eq!(tax("9000000", "extra", "10", "KRW").unwrap(), ["9000000", "900000", "9900000"]);
        assert_eq!(tax("9900000", "inside", "10", "KRW").unwrap(), ["9000000", "900000", "9900000"]);
        assert_eq!(tax("100", "inside", "10", "KRW").unwrap(), ["91", "9", "100"]);
        assert_eq!(tax("10.05", "extra", "10", "USD").unwrap(), ["10.05", "1.01", "11.06"]);
        assert_eq!(tax("5", "none", "", "KRW").unwrap(), ["5", "0", "5"]);
        assert!(tax("5", "extra", "", "KRW").is_none());
        let pay = |b, a, h, c| {
            let (x, y, z) = hourly(m(b), m(a), m(h), c);
            [told(x), told(y), told(z)]
        };
        assert_eq!(pay("3000000", "200000", "209", "KRW"), ["14350", "7175", "9"]);
        assert_eq!(pay("1500000", "0", "209", "KRW"), ["7180", "3590", "0"]);
        assert_eq!(pay("3000", "200", "160", "USD"), ["18.75", "9.38", "7"]);
        let year = |b: &str, a: &str| made("labor", json!({ "base": b, "allow": a })).vals["amount"].0.clone();
        assert_eq!([year("3000000", "200000"), year("1500000", "0"), year("1500000", "")], ["38400000", "18000000", "18000000"]);
    }

    #[test]
    fn leaves_out_what_cannot_be_counted() {
        let text = |a| made("labor", a).doc.text();
        assert!(text(json!({ "base": "3000000", "allow": "200000" })).contains("14,350원"));
        for a in [json!({}), json!({ "base": "0" }), json!({ "base": "3000000", "month_hours": "" })] {
            assert!(!text(a).contains("통상시급"));
        }
    }

    #[test]
    fn writes_for_seven_languages() {
        let d = dates::parse("2027-01-04").unwrap();
        let day = |l| day_text(l, d);
        assert_eq!(["ko", "ja", "en", "es", "fr", "pt-BR"].map(day), ["2027년 1월 4일", "2027年1月4日", "January 4, 2027", "4 de enero de 2027", "4 janvier 2027", "4 de janeiro de 2027"]);
        assert_eq!(day_text("fr", dates::parse("2027-08-01").unwrap()), "1er août 2027");
        for (l, c, want) in [("ko", "KRW", "1,234,567원"), ("ja", "JPY", "1,234,567円"), ("zh-Hans", "CNY", "1,234,567元"), ("en", "USD", "$1,234,567"), ("es", "EUR", "1.234.567\u{a0}€"), ("fr", "EUR", "1\u{202f}234\u{202f}567\u{a0}€"), ("pt-BR", "BRL", "R$\u{a0}1.234.567"), ("ko", "USD", "USD 1,234,567")] {
            assert_eq!(money_text(l, c, "1234567"), want);
        }
        assert_eq!(money_text("pt-BR", "BRL", "10.5"), "R$\u{a0}10,5");
        assert_eq!([month("Sept."), month("févr."), month("March"), month("ab")], [Some(9), Some(2), Some(3), None]);
    }

    #[test]
    fn endings_follow_the_last_sound() {
        let e = |w: &str, r: &str| ending(w, r).map(|e| e.0).unwrap_or("-");
        assert_eq!([e("모아디자인", "은(는)"), e("새벽소프트", "은(는)"), e("9,000원", "을(를)"), e("서울", "(으)로"), e("부산", "(으)로"), e("10%", "(으)로")], ["은", "는", "을", "로", "으로", "로"]);
        assert_eq!([e("[ 끝나는 날 ]", "이(가)"), e("누리(주)", "과(와)"), e("Acme", "은(는)"), e("모아", "은 ")], ["이", "와", "는", "-"]);
    }

    #[test]
    fn clauses_come_and_go() {
        let base = json!({ "a_name": "주식회사 누리상사", "b_name": "모아디자인", "job": "디자인\n편집", "start": "2027-01-04", "end": "2027-12-31", "price": "9,000,000", "auto": "1", "notice_n": "3" });
        let f = made("work", base.clone());
        let text = f.doc.text();
        assert!(text.contains("주식회사 누리상사(이하 “갑”)") && text.contains("9,900,000원") && !text.contains("{") && !text.contains("(는)"), "{text}");
        let heads = |f: &Filled| crate::doc::heads(&f.doc).into_iter().map(|h| h.1.parse::<usize>().unwrap()).collect::<Vec<_>>();
        let first = heads(&f);
        assert_eq!(first, (1..=first.len()).collect::<Vec<_>>());
        let v = |k: &str| f.vals[k].0.as_str();
        assert_eq!([v("party"), v("amount"), v("starts"), v("ends"), v("auto"), v("notice")], ["모아디자인", "9900000", "2027-01-04", "2027-12-31", "1", "2027-09-30"]);
        assert_eq!(f.vals["notice"].1, json!({ "n": 3, "unit": "m" }));
        for (k, v) in &f.vals {
            assert!(!v.2.is_empty() && !crate::doc::find(&f.doc, &v.2, "").is_empty(), "{k}");
        }
        let mut more = base.clone();
        more["late"] = json!("0.1");
        let g = made("work", more);
        assert_eq!(heads(&g).len(), first.len() + 1);
        assert!(crate::doc::refs(&g.doc).iter().all(|r| r.2 || heads(&g).contains(&r.0.parse().unwrap())));
    }

    #[test]
    fn says_what_does_not_fit() {
        let f = made("work", json!({ "split": "parts", "p1": "30", "p2": "30", "p3": "30", "start": "2027-02-01", "end": "2027-01-01", "price": "12a", "check_days": "0" }));
        let note = |k: &str| f.notes.as_array().unwrap().iter().find(|n| n["f"] == k).map(|n| n["x"].as_str().unwrap().to_string()).unwrap_or_default();
        assert!(note("p3").contains("90") && !note("end").is_empty() && !note("price").is_empty() && !note("check_days").is_empty(), "{}", f.notes);
        assert!(f.gaps.as_array().unwrap().iter().any(|g| g["f"] == "price") && f.doc.text().contains("잔금 30%"));
        assert_eq!(made("work", json!({ "split": "parts", "p1": "30", "p2": "30", "p3": "40" })).notes, json!([]));
    }

    #[test]
    fn items_come_to_a_sum() {
        let f = made("supply", json!({ "items": [{ "name": "가방", "n": "1,000", "price": "12000" }, { "name": "컵", "n": "500", "price": "16000" }] }));
        let t = f.doc.b.iter().find(|b| b.t == "table").unwrap();
        assert_eq!((t.rows.len(), t.rows[3][3][0].x.as_str(), f.vals["amount"].0.as_str()), (4, "20,000,000원", "22000000"));
        let f = made("supply", json!({ "items": [{ "name": "가방", "n": "", "price": "12000" }] }));
        assert!(!f.vals.contains_key("amount") && f.gaps.as_array().unwrap().iter().any(|g| g["f"] == "items"));
    }

    #[test]
    fn takes_only_what_the_form_asks() {
        let a = tame(form("work").unwrap(), &json!({ "tax": "half", "split": "parts", "price": 5000, "evil": "x", "job": "가".repeat(5000) }));
        assert_eq!((a["tax"].as_str(), a["split"].as_str(), a["price"].as_str(), a.contains_key("evil"), a["job"].as_str().unwrap().chars().count()), (Some(""), Some("parts"), Some("5000"), false, 4000));
    }

    /// Prints every form for a person to read: `cargo test shows_every_form -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn shows_every_form() {
        for (id, f) in FORMS.as_object().unwrap() {
            for full in [false, true] {
                let mut a = Map::new();
                for q in fields(f).filter(|_| full) {
                    let o = |n: usize| q["options"][n].clone();
                    let v = match q["kind"].as_str().unwrap() {
                        "date" => json!(if q["key"] == "end" || q["key"] == "repay" { "2027-12-31" } else { "2027-01-04" }),
                        "money" => json!("1200000"),
                        "number" => json!("6"),
                        "percent" => json!("25"),
                        "radio" => if o(0) == "both" || o(0) == "yes" || o(0) == "1" { o(0) } else { o(1) },
                        "checks" => json!([o(0), o(1)]),
                        "items" => json!([{ "name": "책상", "n": "3", "price": "120000" }]),
                        _ => json!(["한빛타워", "모아디자인", "누리"][a.len() % 3]),
                    };
                    a.insert(q["key"].as_str().unwrap().into(), v);
                }
                let m = made(id, Value::Object(a));
                println!("\n######## {id} {full}\n{}\nnotes {}\nvals {:?}", m.doc.text(), m.notes, m.vals.iter().map(|v| (v.0, &v.1.0)).collect::<Vec<_>>());
            }
        }
    }
}
